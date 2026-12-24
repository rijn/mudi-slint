use crate::{
    check,
    input::{Drag, Finger, Gesture, PowerKey, Touch},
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
    Power(bool),
    Lost,
    Data(Box<Data>),
    Done(&'static str),
}
fn read_events(mut f: File, power: bool, tx: Sender<Event>) {
    let mut finger = Finger::default();
    let mut raw = [0u8; 24];
    while f.read_exact(&mut raw).is_ok() {
        let kind = u16::from_ne_bytes([raw[16], raw[17]]);
        let code = u16::from_ne_bytes([raw[18], raw[19]]);
        let value = i32::from_ne_bytes(raw[20..24].try_into().unwrap());
        let msg = if power {
            (kind == 1 && code == 116 && matches!(value, 0 | 1)).then_some(Event::Power(value == 1))
        } else {
            finger.event(kind, code, value).map(Event::Touch)
        };
        if let Some(event) = msg {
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
    fn paint(&mut self, display: &mut Display) -> Result<()> {
        if !display.render() && !self.prev.is_empty() {
            return Ok(());
        }
        for (p, px) in display.buf.iter().zip(self.pixels.chunks_exact_mut(2)) {
            px.copy_from_slice(&p.0.to_le_bytes());
        }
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
        last = phone;
        if !asleep {
            sample.update(&mut d);
        }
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
    flags
        .phone
        .store(nav.page == Page::Phone, Ordering::Relaxed);
    flags.asleep.store(screen.asleep, Ordering::Relaxed);
}

pub fn run() -> Result<()> {
    check::hardware()?;
    let mut display = Display::new()?;
    let mut nav = Nav::new();
    let mut screen = Screen::open(&mut nav)?;
    let (tx, rx) = mpsc::channel();
    for (path, power) in [("/dev/input/event0", false), ("/dev/input/event1", true)] {
        let f = File::open(path)?;
        let tx = tx.clone();
        thread::spawn(move || read_events(f, power, tx));
    }
    let flags = Arc::new(Flags::default());
    {
        let flags = flags.clone();
        let tx = tx.clone();
        thread::spawn(move || sample(tx, flags));
    }
    let mut data = Data {
        clock: "--:--".into(),
        ..Data::default()
    };
    let mut view = layout(&mut nav, &data);
    let mut contact: Option<(Drag, Action)> = None;
    let mut key = PowerKey::default();
    let mut last = Instant::now();
    let mut toast = None;
    let mut dirty = true;
    screen.sleep(false, &nav)?;
    let mut ready = false;
    loop {
        if !screen.asleep {
            if dirty && contact.is_none() {
                view = layout(&mut nav, &data);
                view.paint(&display.ui, &nav, &data);
                dirty = false;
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
            Some(Event::Data(d)) => {
                data = *d;
                dirty = true;
            }
            Some(Event::Done(msg)) => {
                nav.busy = false;
                flags.refresh.store(true, Ordering::Relaxed);
                display.ui.set_notice(msg.into());
                toast = Some(now + Duration::from_secs(3));
            }
            Some(Event::Power(down)) => key.edge(down, now),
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
                                    Gesture::Swipe(left) => {
                                        nav.swipe(left);
                                        dirty = true;
                                    }
                                    Gesture::Cancel => (),
                                }
                            }
                        }
                    }
                }
            }
            _ => (),
        }
        if let Some(held) = key.poll(now) {
            last = now;
            contact = None;
            action = Action::None;
            display.ui.set_pressed(-1);
            if screen.asleep {
                screen.sleep(false, &nav)?;
                flags.refresh.store(true, Ordering::Relaxed);
                display.ui.window().request_redraw();
                dirty = true;
            } else if held {
                nav.go(Page::Home);
                nav.go(Page::Settings);
                dirty = true;
            } else {
                action = Action::Sleep;
            }
        }
        if !screen.asleep && last.elapsed() >= Duration::from_secs(nav.timeout) {
            action = Action::Sleep;
        }
        if action != Action::None {
            dirty = true;
            match nav.handle(action) {
                Some(Action::Sleep) => {
                    screen.sleep(true, &nav)?;
                    contact = None;
                    nav.go(Page::Home);
                    display.ui.set_pressed(-1);
                }
                Some(Action::Bright(pct)) => screen.backlight(pct)?,
                Some(Action::Apply(c)) => {
                    let tx = tx.clone();
                    display.ui.set_notice("Applying change…".into());
                    toast = None;
                    thread::spawn(move || {
                        let result = router::apply(c).unwrap_or_else(|e| e);
                        let _ = tx.send(Event::Done(result));
                    });
                }
                _ => (),
            }
        }
        update_flags(&flags, &nav, &screen);
    }
}
