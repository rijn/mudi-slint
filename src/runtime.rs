use crate::{
    buttons::{self, Press},
    check,
    input::{Drag, Finger, Gesture, Touch},
    model::Data,
    router,
    screens::{layout, Action, Nav, Page},
    Display, Result, HEIGHT, WIDTH,
};
use slint::ComponentHandle;
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

enum Event {
    Touch(Touch),
    PowerTap,
    Lost,
    Data(Box<Data>),
    Scan(std::result::Result<Vec<crate::model::Network>, &'static str>),
    Done(&'static str),
}
fn read_touch(mut f: File, tx: Sender<Event>) {
    let mut finger = Finger::default();
    let mut raw = [0u8; 24];
    while f.read_exact(&mut raw).is_ok() {
        let kind = u16::from_ne_bytes([raw[16], raw[17]]);
        let code = u16::from_ne_bytes([raw[18], raw[19]]);
        let value = i32::from_ne_bytes(raw[20..24].try_into().unwrap());
        if let Some(touch) = finger.event(kind, code, value) {
            let event = Event::Touch(touch);
            if tx.send(event).is_err() {
                return;
            }
        }
    }
    let _ = tx.send(Event::Lost);
}

const BL: &str = "/sys/class/backlight/soc:backlight/brightness";
const BLANK: &str = "/sys/class/graphics/fb0/blank";
struct Screen {
    fb: File,
    prev: Vec<u8>,
    pixels: Vec<u8>,
    max: i32,
    asleep: bool,
}
impl Screen {
    fn open(nav: &mut Nav) -> Result<Self> {
        let max = router::file("/sys/class/backlight/soc:backlight/max_brightness")
            .parse::<i32>()?
            .max(1);
        let now = router::file(BL).parse::<i32>()?;
        if now > 0 {
            nav.brightness = ((now * 100 + max / 2) / max).clamp(1, 100);
        }
        let fb = OpenOptions::new().read(true).write(true).open("/dev/fb0")?;
        Ok(Self {
            fb,
            prev: vec![],
            pixels: vec![0; WIDTH * HEIGHT * 2],
            max,
            asleep: false,
        })
    }
    fn backlight(&mut self, pct: i32) -> Result<()> {
        fs::write(
            BL,
            format!("{}\n", (self.max * pct / 100).clamp(1, self.max)),
        )?;
        Ok(())
    }
    fn sleep(&mut self, asleep: bool, nav: &Nav) -> Result<()> {
        if asleep {
            fs::write(BLANK, "1\n")?;
            fs::write(BL, "0\n")?;
        } else {
            self.backlight(nav.brightness)?;
            fs::write(BLANK, "0\n")?;
            self.prev.clear();
        }
        self.asleep = asleep;
        Ok(())
    }
    fn rasterize(&mut self, display: &mut Display) -> bool {
        if !display.render() && !self.prev.is_empty() {
            return false;
        }
        for (p, px) in display.buf.iter().zip(self.pixels.chunks_exact_mut(2)) {
            px.copy_from_slice(&p.0.to_le_bytes());
        }
        true
    }
    fn paint(&mut self, display: &mut Display) -> Result<()> {
        if self.rasterize(display) {
            self.flush()?;
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<()> {
        let stride = WIDTH * 2;
        let (first, last) = if self.prev.is_empty() {
            (0, HEIGHT)
        } else {
            let mut rows = self
                .prev
                .chunks_exact(stride)
                .zip(self.pixels.chunks_exact(stride));
            let Some(i) = rows.clone().position(|(a, b)| a != b) else {
                return Ok(());
            };
            (i, rows.rposition(|(a, b)| a != b).unwrap() + 1)
        };
        self.fb.seek(SeekFrom::Start((first * stride) as u64))?;
        self.fb
            .write_all(&self.pixels[first * stride..last * stride])?;
        self.prev.clone_from(&self.pixels);
        Ok(())
    }
}

const DOT_STEP: Duration = Duration::from_millis(200);
const STOCK_NAME: &str = "GL.iNet";
fn dot_phase(step: u128) -> f32 {
    (step % 3) as f32 / 3.0
}

// GL registers with ubus before drawing. Reconstruct the frame left by
// --transition, then update only the dot rows while that exact frame remains.
// Never adopt an unknown framebuffer as our starting image.
pub fn wait_stock() -> Result<()> {
    check::hardware()?;
    let mut display = Display::new()?;
    display.ui.set_switching(STOCK_NAME.into());
    display.ui.set_phase(dot_phase(0));
    let mut screen = Screen::open(&mut Nav::new())?;
    screen.rasterize(&mut display);
    screen.prev.clone_from(&screen.pixels);
    let mut observed = vec![0; screen.prev.len()];
    let start = Instant::now();
    let mut step = 1;
    while start.elapsed() < Duration::from_secs(20) {
        display.ui.set_phase(dot_phase(step));
        if screen.rasterize(&mut display) {
            if !still_visible(&mut screen.fb, &screen.prev, &mut observed)? {
                break;
            }
            screen.flush()?;
        }
        thread::sleep(DOT_STEP);
        step += 1;
    }
    Ok(())
}

fn still_visible(
    fb: &mut (impl Read + Seek),
    expected: &[u8],
    observed: &mut [u8],
) -> std::io::Result<bool> {
    fb.rewind()?;
    fb.read_exact(observed)?;
    Ok(observed == expected)
}

// During procd's stop grace period the old GL process may still own fb0.
// Only paint after it has stopped drawing. No preferences, PIN or user data
// are loaded into this short-lived renderer.
pub fn transition(target: &str, pid: u32) -> Result<()> {
    let name = match target {
        "gl_screen" if pid == 0 => STOCK_NAME,
        "mudi-slint" => "Mudi Slint",
        _ => return Err("Unknown display".into()),
    };
    check::hardware()?;
    let mut display = Display::new()?;
    display.ui.set_switching(name.into());
    let mut nav = Nav::new();
    let mut screen = Screen::open(&mut nav)?;
    let status = format!("/proc/{pid}/status");
    let start = Instant::now();
    let mut painted = false;
    loop {
        let elapsed = start.elapsed();
        let previous = if pid > 0 {
            fs::read_to_string(&status).ok()
        } else {
            None
        };
        let paused = previous.as_ref().is_some_and(|s| {
            s.lines().any(|line| {
                line.starts_with("State:") && line.split_whitespace().nth(1) == Some("T")
            })
        });
        if !paused && previous.is_some() {
            if painted || elapsed >= Duration::from_millis(150) {
                break;
            }
            thread::sleep(Duration::from_millis(10));
            continue;
        }
        // Stop animating when GL exits. Keep the notice legible even on
        // firmware that accepts the stop request immediately.
        if (painted && !paused && elapsed >= Duration::from_millis(300))
            || elapsed >= Duration::from_secs(6)
        {
            break;
        }
        display
            .ui
            .set_phase(dot_phase(elapsed.as_millis() / DOT_STEP.as_millis()));
        screen.paint(&mut display)?;
        if !painted {
            screen.sleep(false, &nav)?;
            // Let the selector start GL. --wait-stock continues from dot zero.
            if target == "gl_screen" {
                return Ok(());
            }
            painted = true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    if !painted {
        return Err("Display still busy".into());
    }
    Ok(())
}

#[derive(Default)]
struct Flags {
    phone: AtomicBool,
    asleep: AtomicBool,
    refresh: AtomicBool,
}
fn sample(tx: Sender<Event>, flags: Arc<Flags>) {
    let mut d = Data::default();
    let mut sample = router::Sampler::default();
    let mut next = Instant::now();
    let mut last = false;
    // Only daily totals survive restarts. No addresses, hostnames or messages
    // are persisted by the dashboard.
    let daily = "/etc/mudi-slint-daily.json";
    d.usage.daily = serde_json::from_str(&router::file(daily)).unwrap_or_default();
    let mut checkpoint = Instant::now();
    let mut sim_poll = Instant::now();
    loop {
        let phone = flags.phone.load(Ordering::Relaxed);
        let asleep = flags.asleep.load(Ordering::Relaxed);
        let now = Instant::now();
        if !asleep
            && (flags.refresh.swap(false, Ordering::Relaxed) || now >= next || phone && !last)
        {
            router::collect(&mut d, phone);
            next = Instant::now() + Duration::from_secs(5);
        }
        if asleep && sim_poll.elapsed() >= Duration::from_secs(60) {
            router::sample_sim(&mut d);
            sim_poll = now;
        }
        if checkpoint.elapsed() >= Duration::from_secs(3600) {
            if let Ok(bytes) = serde_json::to_vec(&d.usage.daily) {
                let tmp = format!("{daily}.new");
                let _ = fs::write(&tmp, bytes).and_then(|_| fs::rename(&tmp, daily));
            }
            checkpoint = now;
        }
        last = phone;
        sample.update(&mut d);
        router::calls(&mut d.phone);
        if !asleep && tx.send(Event::Data(Box::new(d.clone()))).is_err() {
            return;
        }
        thread::sleep(
            Duration::from_secs(1)
                .saturating_sub(now.elapsed())
                .max(Duration::from_millis(100)),
        );
    }
}
fn update_flags(flags: &Flags, nav: &Nav, screen: &Screen) {
    flags.phone.store(nav.page == Page::Sms, Ordering::Relaxed);
    flags.asleep.store(screen.asleep, Ordering::Relaxed);
}

pub fn run() -> Result<()> {
    check::hardware()?;
    let mut display = Display::new()?;
    let mut nav = Nav::new();
    let prefs: serde_json::Value =
        serde_json::from_str(&router::file("/etc/mudi-slint.json")).unwrap_or_default();
    nav.cap = prefs["cap"].as_u64().unwrap_or(0).min(200) as u32;
    nav.cycle = prefs["cycle"].as_u64().unwrap_or(1).clamp(1, 28) as u32;
    nav.timeout = if router::uci("gl_screen.generic.ALWAYS_ON") == "1" {
        u64::MAX
    } else {
        router::uci("gl_screen.generic.AUTO_LOCK_TIME")
            .parse::<u64>()
            .ok()
            .filter(|v| *v > 0)
            .unwrap_or(60)
    };
    let mut attempts = 0u32;
    let mut blocked = Instant::now();
    if router::lock_len().unwrap_or(1) > 0 {
        nav.go(Page::Lock);
    }
    let mut screen = Screen::open(&mut nav)?;
    let (tx, rx) = mpsc::channel();
    {
        let touch = File::open("/dev/input/event0")?;
        let tx = tx.clone();
        thread::spawn(move || read_touch(touch, tx));
    }
    {
        let mut input = buttons::open()?;
        let tx = tx.clone();
        thread::spawn(move || {
            while let Ok(press) = buttons::next(&mut input) {
                if press == Press::Tap && tx.send(Event::PowerTap).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::Lost);
        });
    }
    let flags = Arc::new(Flags::default());
    {
        let flags = flags.clone();
        let tx = tx.clone();
        thread::spawn(move || sample(tx, flags));
    }
    let mut data = Data {
        power: router::power_status(),
        clock: crate::model::local_time(router::now_secs(), "%H:%M"),
        date: crate::model::local_time(router::now_secs(), "%A, %B %-d."),
        ..Data::default()
    };
    let mut view = layout(&mut nav, &data);
    let mut contact: Option<(Drag, Action)> = None;
    let mut last = Instant::now();
    let mut toast = None;
    let mut dirty = true;
    screen.sleep(false, &nav)?;
    let mut ready = false;
    let flow_clock = Instant::now();
    loop {
        if !screen.asleep {
            if dirty && contact.is_none() {
                view = layout(&mut nav, &data);
                view.paint(&display.ui, &nav, &data);
                dirty = false;
            }
            // Keep the flow marker local to the visible map. The link
            // animation never drives the router sampler or wakes the display.
            if nav.page == Page::Sim && nav.offset < 180 && contact.is_none() {
                let tick = flow_clock.elapsed().as_millis() / 100;
                display.ui.set_phase((tick % 14) as f32 / 14.0);
            }
            screen.paint(&mut display)?;
            if !ready {
                if let Ok(path) = std::env::var("MUDI_SLINT_READY") {
                    fs::write(path, "ready\n")?;
                }
                ready = true;
            }
        }
        let event = rx.recv_timeout(Duration::from_millis(50)).ok();
        let now = Instant::now();
        let mut action = Action::None;
        if toast.is_some_and(|t| now >= t) {
            display.ui.set_notice("".into());
            toast = None;
        }
        match event {
            Some(Event::Lost) => return Err("Input device disconnected".into()),
            Some(Event::Scan(result)) => {
                nav.scanning = false;
                match result {
                    Ok(list) => nav.nets = list,
                    Err(msg) => {
                        display.ui.set_notice(msg.into());
                        toast = Some(now + Duration::from_secs(3));
                    }
                }
                dirty = true;
            }
            Some(Event::Data(d)) => {
                if !data.firmware.is_empty()
                    && d.phone.missed.first() != data.phone.missed.first()
                    && !d.phone.missed.is_empty()
                    && nav.page == Page::Home
                    && contact.is_none()
                {
                    nav.go(Page::Notification);
                }
                data = *d;
                dirty = true;
            }
            Some(Event::Done(msg)) => {
                nav.busy = false;
                flags.refresh.store(true, Ordering::Relaxed);
                display.ui.set_notice(msg.into());
                toast = Some(now + Duration::from_secs(3));
            }
            Some(Event::PowerTap) => {
                last = now;
                contact = None;
                action = Action::None;
                display.ui.set_pressed(-1);
                if screen.asleep {
                    data.power = router::power_status();
                    data.clock = crate::model::local_time(router::now_secs(), "%H:%M");
                    data.date = crate::model::local_time(router::now_secs(), "%A, %B %-d.");
                    screen.sleep(false, &nav)?;
                    flags.refresh.store(true, Ordering::Relaxed);
                    display.ui.window().request_redraw();
                    dirty = true;
                } else {
                    action = Action::Sleep;
                }
            }
            Some(Event::Touch(t)) if !screen.asleep => {
                last = now;
                match t {
                    Touch::Down(x, y) => {
                        if display.ui.get_notice().is_empty() || y < 255 {
                            let (idx, a) = view.hit(&nav, x, y);
                            contact = Some((Drag::new(x, y, nav.offset), a));
                            display.ui.set_pressed(idx);
                        }
                    }
                    Touch::Move(x, y) => {
                        if let Some((drag, _)) = &mut contact {
                            nav.offset = drag.update(x, y, view.limit);
                            display.ui.set_offset(nav.offset);
                            if drag.finish() != Gesture::Tap {
                                display.ui.set_pressed(-1);
                            }
                        }
                    }
                    Touch::Up | Touch::Cancel => {
                        display.ui.set_pressed(-1);
                        if let Some((drag, a)) = contact.take() {
                            if t == Touch::Up {
                                match drag.finish() {
                                    Gesture::Tap => action = a,
                                    Gesture::Cancel => (),
                                }
                            }
                        }
                    }
                }
            }
            _ => (),
        }
        if !screen.asleep && last.elapsed() >= Duration::from_secs(nav.timeout) {
            action = Action::Sleep;
        }
        if action != Action::None {
            dirty = true;
            match nav.handle(action) {
                Some(Action::Sleep) => {
                    contact = None;
                    nav.go(Page::Lock);
                    display.ui.set_notice("".into());
                    view = layout(&mut nav, &data);
                    view.paint(&display.ui, &nav, &data);
                    screen.paint(&mut display)?;
                    screen.sleep(true, &nav)?;
                    display.ui.set_pressed(-1);
                }
                Some(Action::Unlock) => {
                    if now < blocked {
                        display.ui.set_notice("Try again later".into());
                        toast = Some(now + Duration::from_secs(2));
                        nav.field.clear();
                    } else if nav.page == Page::Pin {
                        let result = router::unlock(&nav.field);
                        nav.field.clear();
                        match result {
                            Ok(true) => {
                                attempts = 0;
                                nav.go(Page::Home);
                            }
                            Ok(false) => {
                                attempts += 1;
                                if attempts >= 5 {
                                    blocked = now + Duration::from_secs(30);
                                }
                                display.ui.set_notice("Wrong passcode".into());
                                toast = Some(now + Duration::from_secs(1));
                            }
                            Err(msg) => {
                                display.ui.set_notice(msg.into());
                                toast = Some(now + Duration::from_secs(2));
                            }
                        }
                    } else if nav.page == Page::Lock {
                        match router::lock_len() {
                            Ok(0) => nav.go(Page::Home),
                            Ok(len) => {
                                nav.pin_len = len;
                                nav.go(Page::Pin);
                            }
                            Err(msg) => {
                                display.ui.set_notice(msg.into());
                                toast = Some(now + Duration::from_secs(2));
                            }
                        }
                    }
                }
                Some(Action::Save) => {
                    let s = serde_json::json!({"cap":nav.cap,"cycle":nav.cycle});
                    if fs::write("/etc/mudi-slint.json.new", s.to_string())
                        .and_then(|_| {
                            fs::rename("/etc/mudi-slint.json.new", "/etc/mudi-slint.json")
                        })
                        .is_err()
                    {
                        display.ui.set_notice("Settings not saved".into());
                        toast = Some(now + Duration::from_secs(2));
                    }
                }
                Some(Action::Scan) => {
                    let tx = tx.clone();
                    thread::spawn(move || {
                        let _ = tx.send(Event::Scan(router::scan()));
                    });
                }
                Some(Action::Apply(c)) => {
                    let tx = tx.clone();
                    display.ui.set_notice("Applying change…".into());
                    toast = None;
                    let mut key = String::new();
                    if matches!(c, crate::model::Change::Join(_))
                        && matches!(nav.page, Page::Keyboard(_))
                    {
                        key = std::mem::take(&mut nav.field);
                        nav.back();
                    }
                    thread::spawn(move || {
                        let result = match c {
                            crate::model::Change::Join(ssid) => router::join(ssid, key),
                            other => router::apply(other),
                        }
                        .unwrap_or_else(|e| e);
                        let _ = tx.send(Event::Done(result));
                    });
                }
                _ => (),
            }
        }
        update_flags(&flags, &nav, &screen);
    }
}

#[cfg(test)]
mod transition_tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn loading_dots_repeat_in_order() {
        let phases = (0..6)
            .map(|i| (dot_phase(i) * 3.0).floor() as u8)
            .collect::<Vec<_>>();
        assert_eq!(phases, [0, 1, 2, 0, 1, 2]);
    }

    #[test]
    fn stock_takeover_or_short_read_stops_animation() {
        let expected = [4, 5, 6, 7];
        let mut fb = Cursor::new(expected.to_vec());
        let mut observed = [0; 4];
        assert!(still_visible(&mut fb, &expected, &mut observed).unwrap());
        fb.get_mut()[0] = 9;
        assert!(!still_visible(&mut fb, &expected, &mut observed).unwrap());
        fb.get_mut().clear();
        assert!(still_visible(&mut fb, &expected, &mut observed).is_err());
    }
}
