// Both services listen passively. The renderer handles taps and the independent
// procd service handles completed holds, even while GL owns the framebuffer.
use std::{
    fs::File,
    io::{self, Read},
    os::fd::AsRawFd,
    process::Command,
    time::{Duration, Instant},
};

const SETTLE: Duration = Duration::from_millis(220);
const MIN_HOLD: Duration = Duration::from_secs(1);
const MAX_HOLD: Duration = Duration::from_millis(2500);

#[derive(Debug, PartialEq, Eq)]
pub enum Press {
    Tap,
    Switch,
}

#[derive(Default)]
struct Button {
    start: Option<Duration>,
    end: Option<Duration>,
    dropped: bool,
}
impl Button {
    // Use the event timestamps for duration so two readers cannot disagree
    // about a press near the cutoff just because one process was descheduled.
    fn event(&mut self, kind: u16, code: u16, value: i32, timestamp: Duration) {
        match (kind, code, value) {
            (0, 3, _) => {
                *self = Self {
                    dropped: true,
                    ..Self::default()
                }
            } // SYN_DROPPED
            (0, 0, _) => self.dropped = false,
            (1, 116, 1) if !self.dropped => {
                self.start.get_or_insert(timestamp);
                self.end = None;
            }
            (1, 116, 0) if !self.dropped && self.start.is_some() && self.end.is_none() => {
                self.end = Some(timestamp);
            }
            _ => (),
        }
    }

    fn finish(&mut self) -> Option<Press> {
        let end = self.end.take()?;
        let duration = end.checked_sub(self.start.take()?)?;
        if duration < MIN_HOLD {
            Some(Press::Tap)
        } else if duration <= MAX_HOLD {
            Some(Press::Switch)
        } else {
            None
        }
    }
}

pub fn open() -> io::Result<File> {
    File::open("/dev/input/event1")
}

// The PMIC can bounce for ~200 ms. Sleep in poll until a release has been
// quiet for the whole window. Never act while the key is still held down.
pub fn next(input: &mut File) -> io::Result<Press> {
    let mut key = Button::default();
    let mut deadline: Option<Instant> = None;
    let mut fd = libc::pollfd {
        fd: input.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    };
    loop {
        let timeout = deadline.map_or(-1, |t| {
            t.saturating_duration_since(Instant::now())
                .as_micros()
                .div_ceil(1000) as i32
        });
        // SAFETY: fd points to one valid pollfd and input stays open throughout.
        match unsafe { libc::poll(&mut fd, 1, timeout) } {
            -1 => {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(err);
            }
            0 => {
                if let Some(press) = key.finish() {
                    return Ok(press);
                }
                deadline = None;
                continue;
            }
            _ if fd.revents & libc::POLLIN == 0 => {
                return Err(io::Error::other("Power key disconnected"))
            }
            _ => (),
        }
        // Linux input_event on the 64-bit E5800.
        let mut raw = [0u8; 24];
        input.read_exact(&mut raw)?;
        let secs = u64::from_ne_bytes(raw[..8].try_into().unwrap());
        let micros = u64::from_ne_bytes(raw[8..16].try_into().unwrap());
        let stamp = Duration::from_secs(secs).saturating_add(Duration::from_micros(micros));
        let released = key.end.is_some();
        key.event(
            u16::from_ne_bytes([raw[16], raw[17]]),
            u16::from_ne_bytes([raw[18], raw[19]]),
            i32::from_ne_bytes(raw[20..].try_into().unwrap()),
            stamp,
        );
        if key.end.is_none() {
            deadline = None;
        } else if !released {
            deadline = Some(Instant::now() + SETTLE);
        }
    }
}

pub fn run() -> crate::Result<()> {
    crate::check::hardware()?;
    loop {
        let mut input = open()?;
        while next(&mut input)? == Press::Tap {}
        // Don't queue more presses during the handoff. Reopen for the next UI.
        drop(input);
        let status = Command::new("/usr/sbin/mudi-slint-mode")
            .arg("toggle")
            .status()?;
        if !status.success() {
            eprintln!("Display switch failed ({status})");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, os::unix::net::UnixStream};

    #[test]
    fn release_window_reserves_very_long_holds() {
        for (length, expected) in [
            (68, Some(Press::Tap)),
            (999, Some(Press::Tap)),
            (1000, Some(Press::Switch)),
            (2500, Some(Press::Switch)),
            (2501, None),
            (8000, None),
        ] {
            let mut b = Button::default();
            b.event(1, 116, 1, Duration::ZERO);
            b.event(1, 116, 2, Duration::from_millis(10));
            assert_eq!(b.finish(), None);
            b.event(1, 116, 0, Duration::from_millis(length));
            assert_eq!(b.finish(), expected);
            assert_eq!(b.finish(), None);
        }
    }

    #[test]
    fn dropped_or_unrelated_input_does_not_switch() {
        let mut b = Button::default();
        for (kind, code, val, ms) in [
            (1, 116, 1, 0),
            (0, 3, 0, 20),
            (1, 116, 1, 21),
            (0, 0, 0, 24),
            (1, 116, 0, 1200),
            (1, 114, 1, 2000),
            (1, 114, 0, 3200),
        ] {
            b.event(kind, code, val, Duration::from_millis(ms));
        }
        assert_eq!(b.finish(), None);
    }

    #[test]
    fn real_reader_debounces_raw_taps_and_holds() {
        let (mut sender, receiver) = UnixStream::pair().unwrap();
        let mut input = File::from(std::os::fd::OwnedFd::from(receiver));
        for (end, expected) in [(165_u64, Press::Tap), (2190, Press::Switch)] {
            for (ms, value) in [(0, 1_i32), (20, 0), (100, 1), (end, 0)] {
                let mut event = [0u8; 24];
                event[..8].copy_from_slice(&(ms / 1000).to_ne_bytes());
                event[8..16].copy_from_slice(&((ms % 1000) * 1000).to_ne_bytes());
                event[16..18].copy_from_slice(&1_u16.to_ne_bytes());
                event[18..20].copy_from_slice(&116_u16.to_ne_bytes());
                event[20..].copy_from_slice(&value.to_ne_bytes());
                sender.write_all(&event).unwrap();
            }
            assert_eq!(next(&mut input).unwrap(), expected);
        }
    }
}
