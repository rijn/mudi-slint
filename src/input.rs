// Linux type-B multitouch. The controller reports unchanged axes only once.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Touch {
    Down(i32, i32),
    Move(i32, i32),
    Up,
    Cancel,
}
#[derive(Default)]
pub struct Finger {
    slot: i32,
    active: bool,
    sent: bool,
    x: Option<i32>,
    y: Option<i32>,
    changed: bool,
}
impl Finger {
    pub fn event(&mut self, kind: u16, code: u16, v: i32) -> Option<Touch> {
        match (kind, code) {
            (3, 47) => self.slot = v,
            (3, 57) if self.slot == 0 => {
                self.active = v >= 0;
                self.changed = true;
            }
            (3, 53) if self.slot == 0 => {
                self.x = Some(v.clamp(0, 239));
                self.changed = true;
            }
            (3, 54) if self.slot == 0 => {
                self.y = Some(v.clamp(0, 319));
                self.changed = true;
            }
            (0, 3) => {
                *self = Self::default();
                return Some(Touch::Cancel);
            }
            (0, 0) if self.changed => {
                self.changed = false;
                if !self.active {
                    if std::mem::take(&mut self.sent) {
                        return Some(Touch::Up);
                    }
                } else if let (Some(x), Some(y)) = (self.x, self.y) {
                    return Some(if std::mem::replace(&mut self.sent, true) {
                        Touch::Move(x, y)
                    } else {
                        Touch::Down(x, y)
                    });
                }
            }
            _ => (),
        }
        None
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    Tap,
    Swipe(bool),
    Cancel,
}
pub struct Drag {
    start: (i32, i32),
    delta: (i32, i32),
    moved: bool,
    offset: i32,
}
impl Drag {
    pub fn new(x: i32, y: i32, offset: i32) -> Self {
        Self {
            start: (x, y),
            delta: (0, 0),
            moved: false,
            offset,
        }
    }
    pub fn update(&mut self, x: i32, y: i32, limit: i32) -> i32 {
        let (dx, dy) = (x - self.start.0, y - self.start.1);
        self.delta = (dx, dy);
        self.moved |= dx.abs().max(dy.abs()) >= 10;
        if self.moved && dy.abs() > dx.abs() {
            (self.offset - dy).clamp(0, limit)
        } else {
            self.offset
        }
    }
    pub fn finish(&self) -> Gesture {
        let (x, y) = self.delta;
        if !self.moved {
            Gesture::Tap
        } else if x.abs() >= 44 && x.abs() > y.abs() {
            Gesture::Swipe(x < 0)
        } else {
            Gesture::Cancel
        }
    }
}

#[derive(Default)]
pub struct PowerKey {
    press: Option<std::time::Instant>,
    release: Option<std::time::Instant>,
}
impl PowerKey {
    pub fn edge(&mut self, down: bool, now: std::time::Instant) {
        if down {
            self.press.get_or_insert(now);
            self.release = None;
        } else if self.press.is_some() {
            self.release = Some(now);
        }
    }
    // PMIC contacts can bounce for ~200 ms on this model.
    pub fn poll(&mut self, now: std::time::Instant) -> Option<bool> {
        let end = self.release?;
        if now.duration_since(end).as_millis() < 220 {
            return None;
        }
        self.release = None;
        let ms = end.duration_since(self.press.take()?).as_millis();
        (ms < 4000).then_some(ms >= 800)
    }
}
