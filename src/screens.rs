// Rust navigation, layout and hit testing for the MudiScreen-style Slint surface.
use crate::topology::Uplink;
use crate::{chart, model::*, traffic::*, Glyph, Kind, Panel, Tile};
use slint::{Color, Model, ModelRc};
use std::collections::BTreeMap;
const WHITE: u32 = 0xecf0f6;
const BLUE: u32 = 0x2f8cff;
const VIOLET: u32 = 0xb06af0;
const MINT: u32 = 0x34c759;
const AMBER: u32 = 0xff9f0a;
const RED: u32 = 0xff453a;
const MUTED: u32 = 0x8c98ad;
const DARK: u32 = 0x222e46;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Lock,
    Pin,
    Sim,
    Priority,
    Line(Uplink),
    Router,
    Monitor,
    Mobile,
    Devices,
    Device(String),
    Services,
    Service(String),
    Hosts,
    Connections,
    Protocols,
    Dns,
    Limits,
    Wifi,
    Keyboard(String),
    Settings,
    Power,
    Sms,
    Message(Sms),
    Phone,
    Detail(Entry),
    Clash,
    Tail,
    Exits,
    Groups,
    Nodes(String),
    Confirm(Change),
    Notification,
}
impl Page {
    pub fn title(&self) -> &str {
        match self {
            Self::Home => "Home",
            Self::Lock => "",
            Self::Pin => "Enter passcode",
            Self::Sim => "Network",
            Self::Priority => "Link priority",
            Self::Line(link) => link.name(),
            Self::Router => "Mudi 7",
            Self::Monitor => "Traffic",
            Self::Mobile => "Mobile data",
            Self::Devices => "Devices",
            Self::Device(dev) => dev,
            Self::Services => "Apps & services",
            Self::Service(s) => s,
            Self::Hosts => "Hosts",
            Self::Connections => "Connections",
            Self::Protocols => "Protocols",
            Self::Dns => "DNS",
            Self::Settings | Self::Limits => "Settings",
            Self::Wifi => "Wi-Fi networks",
            Self::Keyboard(_) => "Password",
            Self::Power => "Power",
            Self::Sms => "SMS",
            Self::Message(m) => &m.item.who,
            Self::Phone => "Calls",
            Self::Detail(_) => "Call details",
            Self::Tail => "Tailscale",
            Self::Clash => "OpenClash",
            Self::Exits => "Exit nodes",
            Self::Groups => "Proxy groups",
            Self::Nodes(_) => "Select node",
            Self::Confirm(_) => "Confirm",
            Self::Notification => "Missed call",
        }
    }
    fn header(&self) -> i32 {
        match self {
            Self::Home | Self::Lock => 28,
            Self::Pin => 0,
            _ => 40,
        }
    }
}
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub enum Action {
    #[default]
    None,
    Go(Page),
    Back,
    Ask(Change),
    Apply(Change),
    Range(usize),
    Today(bool),
    Lang(u32),
    Cap(u32),
    Cycle(u32),
    Key(String),
    Unlock,
    Scan,
    Sleep,
    Save,
}
#[derive(Default)]
pub struct Nav {
    pub page: Page,
    pub offset: i32,
    pub busy: bool,
    pub brightness: i32,
    pub timeout: u64,
    pub range: usize,
    pub today: bool,
    pub lang: u32,
    pub cap: u32,
    pub cycle: u32,
    pub nets: Vec<Network>,
    pub scanning: bool,
    pub field: String,
    pub visible: bool,
    pub upper: bool,
    pub symbols: bool,
    pub pin_len: usize,
    pub(crate) stack: Vec<(Page, i32)>,
}
impl Nav {
    pub fn new() -> Self {
        Self {
            brightness: 80,
            timeout: 60,
            cycle: 1,
            pin_len: 4,
            ..Self::default()
        }
    }
    pub fn go(&mut self, page: Page) {
        if matches!(page, Page::Home | Page::Lock) {
            self.stack.clear();
            self.field.clear();
            self.visible = false;
        } else {
            self.stack.push((self.page.clone(), self.offset));
            if matches!(page, Page::Keyboard(_) | Page::Pin) {
                self.field.clear();
                self.visible = false;
                self.upper = false;
                self.symbols = false;
            }
        }
        self.page = page;
        self.offset = 0;
    }
    pub fn back(&mut self) {
        if matches!(self.page, Page::Keyboard(_) | Page::Pin) {
            self.field.clear();
            self.visible = false;
        }
        (self.page, self.offset) = self.stack.pop().unwrap_or_default();
    }
    pub fn handle(&mut self, a: Action) -> Option<Action> {
        match a {
            Action::Go(p) => {
                if self.page == Page::Notification {
                    self.back();
                }
                let scan = p == Page::Wifi && self.nets.is_empty();
                self.go(p);
                if scan {
                    return self.handle(Action::Scan);
                }
            }
            Action::Back => self.back(),
            Action::Ask(c) if !self.busy => self.go(Page::Confirm(c)),
            Action::Apply(ref c) if !self.busy && self.page == Page::Confirm(c.clone()) => {
                self.back();
                if matches!(c, Change::Delete(_)) && matches!(self.page, Page::Message(_)) {
                    self.back();
                }
                self.busy = true;
                return Some(a);
            }
            Action::Scan if !self.scanning => {
                self.scanning = true;
                return Some(a);
            }
            Action::Range(v) => self.range = v,
            Action::Today(v) => self.today = v,
            Action::Cap(n) => {
                self.cap = n;
                return Some(Action::Save);
            }
            Action::Cycle(n) => {
                self.cycle = n;
                return Some(Action::Save);
            }
            Action::Lang(n) => {
                self.lang = n;
                return Some(Action::Save);
            }
            Action::Key(k) => match k.as_str() {
                "erase" => {
                    self.field.pop();
                }
                "shift" => self.upper = !self.upper,
                "symbols" => self.symbols = !self.symbols,
                "show" => self.visible = !self.visible,
                _ => {
                    if self.field.len() + k.len() <= 63 {
                        self.field.push_str(&k);
                    }
                    self.upper = false;
                    if self.page == Page::Pin && self.field.len() >= self.pin_len {
                        return Some(Action::Unlock);
                    }
                }
            },
            Action::Sleep | Action::Unlock => return Some(a),
            _ => (),
        }
        None
    }
}
#[derive(Default)]
pub struct Layout {
    pub tiles: Vec<Tile>,
    pub actions: Vec<Action>,
    y: i32,
    pub limit: i32,
    pub header: i32,
    overlay: Vec<Tile>,
    commands: Vec<Action>,
    modal: String,
    explanation: String,
    top: i32,
    size: i32,
    heading: String,
    locked: bool,
    ru: bool,
}
fn color(rgb: u32) -> Color {
    Color::from_argb_encoded(0xff000000 | rgb)
}
fn show(s: &str) -> &str {
    if s.is_empty() {
        "—"
    } else {
        s
    }
}
fn tile(kind: Kind, title: &str, h: i32) -> Tile {
    Tile {
        kind,
        title: title.into(),
        px: 8,
        wide: 224,
        tall: h,
        tint: color(WHITE),
        ..Tile::default()
    }
}
fn chinese(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c as u32,0x2e80..=0x9fff|0xf900..=0xfaff|0xff00..=0xffef))
}
fn wan(d: &Data) -> &str {
    let iface = d.meter.iface.as_str();
    if iface.starts_with("wlan") || iface.starts_with("sta") || iface.starts_with("apcli") {
        "wifi"
    } else if iface.starts_with("eth") || iface.starts_with("br-wan") {
        "LAN"
    } else if iface.starts_with("usb") {
        "USB"
    } else {
        ""
    }
}
impl Layout {
    fn put(&mut self, mut t: Tile, a: Action) {
        t.py += self.y;
        t.chinese = chinese(&t.title) || chinese(&t.sub) || chinese(&t.value);
        self.tiles.push(t);
        self.actions.push(a);
    }
    fn row(&mut self, t: Tile, a: Action) {
        let h = t.tall;
        self.put(t, a);
        self.y += h + 3;
    }
    fn section(&mut self, name: &str) {
        self.row(
            Tile {
                tint: color(MUTED),
                ..tile(Kind::Section, name, 25)
            },
            Action::None,
        );
    }
    fn info(&mut self, name: &str, val: &str) {
        self.row(
            Tile {
                value: show(val).into(),
                ..tile(Kind::Info, name, 29)
            },
            Action::None,
        );
    }
    fn text(&mut self, name: &str, tint: u32) {
        let size = name
            .split('\n')
            .map(|l| {
                // Multi-line UI notes have explicit breaks for the router font.
                if tint == MUTED && name.contains('\n') {
                    return 1;
                }
                l.chars()
                    .map(|c| if c.is_ascii() { 1 } else { 2 })
                    .sum::<usize>()
                    .div_ceil(34)
                    .max(1)
            })
            .sum::<usize>();
        self.row(
            Tile {
                tint: color(tint),
                ..tile(
                    Kind::Note,
                    name,
                    (if chinese(name) { 26 } else { 18 }) * size as i32 + 5,
                )
            },
            Action::None,
        );
    }
    fn note(&mut self, name: &str) {
        self.text(name, MUTED);
    }
    fn hero(&mut self, label: &str, sub: &str, symbol: Glyph, tint: u32, a: Action) {
        self.put(
            Tile {
                symbol,
                sub: sub.into(),
                tint: color(tint),
                arrow: a != Action::None,
                ..tile(Kind::Hero, label, 60)
            },
            a,
        );
        self.y += 66;
    }
    fn option(&mut self, name: &str, val: &str, sub: &str, icon: Option<Glyph>, a: Action) {
        self.row(
            Tile {
                has_icon: icon.is_some(),
                symbol: icon.unwrap_or_default(),
                tint: color(MUTED),
                sub: sub.into(),
                value: val.into(),
                arrow: a != Action::None,
                ..tile(Kind::Link, name, if sub.is_empty() { 33 } else { 43 })
            },
            a,
        );
    }
    fn link(&mut self, name: &str, sub: &str, a: Action) {
        self.option(name, "", sub, None, a);
    }
    fn toggle(&mut self, name: &str, sub: &str, on: bool, c: Change) {
        self.row(
            Tile {
                active: on,
                sub: sub.into(),
                tint: color(if matches!(c, Change::Airplane(_)) {
                    AMBER
                } else {
                    MINT
                }),
                ..tile(Kind::Switcher, name, if sub.is_empty() { 33 } else { 43 })
            },
            Action::Ask(c),
        );
    }
    fn radio(&mut self, name: &str, value: &str, on: bool, a: Action) {
        self.row(
            Tile {
                value: value.into(),
                active: on,
                ..tile(Kind::Radio, name, 29)
            },
            a,
        );
    }
    fn buttons(&mut self, items: &[(&str, bool, Action)]) {
        self.put(tile(Kind::Group, "", 37), Action::None);
        let width = 218 / items.len() as i32;
        for (i, (label, selected, a)) in items.iter().enumerate() {
            self.put(
                Tile {
                    px: 11 + i as i32 * width,
                    py: 3,
                    wide: width,
                    active: *selected,
                    ..tile(Kind::Segment, label, 31)
                },
                a.clone(),
            );
        }
        self.y += 40;
    }
    fn button(&mut self, label: &str, tint: u32, a: Action) {
        self.row(
            Tile {
                tint: color(tint),
                ..tile(Kind::Button, label, 38)
            },
            a,
        );
        self.y += 3;
    }
    fn stats(&mut self, items: [(&str, String, u32); 3]) {
        self.put(tile(Kind::Group, "", 61), Action::None);
        for (i, (name, val, tint)) in items.into_iter().enumerate() {
            let (num, unit) = val.split_once(' ').unwrap_or((&val, ""));
            self.put(
                Tile {
                    px: 8 + i as i32 * 74,
                    wide: 74,
                    active: i != 0,
                    tint: color(tint),
                    sub: unit.into(),
                    value: num.into(),
                    ..tile(Kind::Stat, name, 61)
                },
                Action::None,
            );
        }
        self.y += 64;
    }
    fn plot(
        &mut self,
        title: &str,
        series: &[Pair],
        span: usize,
        start: &str,
        bars: bool,
        mobile: bool,
    ) {
        let peak = series
            .iter()
            .map(|p| if bars { sum(*p) } else { p.0.max(p.1) })
            .max()
            .unwrap_or(0)
            .max(1);
        let factor = if mobile { 1024. * 1024. } else { 125. };
        let n = peak as f64 / factor;
        let pow = 10f64.powf(n.log10().floor());
        let ceiling = ([1., 2., 5., 10.]
            .iter()
            .find(|&&step| pow * step >= n)
            .unwrap_or(&10.)
            * pow
            * factor)
            .ceil() as u64;
        let scale = if mobile {
            bytes(ceiling)
        } else {
            rate(ceiling)
        }
        .replace(".0 ", " ");
        self.row(
            Tile {
                plot: chart::plot(series, span, ceiling, bars),
                active: !mobile,
                sub: start.into(),
                second: mobile as i32,
                value: scale.into(),
                ..tile(Kind::Chart, title, 137)
            },
            Action::None,
        );
    }
    fn entry(
        &mut self,
        label: &str,
        sub: &str,
        value: &str,
        icon: Option<Glyph>,
        tint: u32,
        a: Action,
    ) {
        self.row(
            Tile {
                has_icon: icon.is_some(),
                symbol: icon.unwrap_or_default(),
                tint: color(tint),
                active: icon.is_some(),
                sub: sub.into(),
                value: value.into(),
                ..tile(Kind::Entry, label, if sub.is_empty() { 29 } else { 41 })
            },
            a,
        );
    }
    fn bar(&mut self, label: &str, sub: &str, val: &str, ratio: (f64, f64), tint: u32, a: Action) {
        let fraction = (ratio.0.clamp(0., 1.) * 224.) as i32;
        self.row(
            Tile {
                fraction,
                second: ((ratio.1.clamp(0., 1.) * 224.) as i32).min(224 - fraction),
                tint: color(tint),
                value: val.into(),
                sub: sub.into(),
                ..tile(Kind::Bar, label, if sub.is_empty() { 29 } else { 41 })
            },
            a,
        );
    }
    fn dialog(
        &mut self,
        title: &str,
        body: &str,
        items: &[(&str, u32, Action)],
        notification: bool,
    ) {
        self.modal = title.into();
        self.explanation = body.into();
        let lines = body
            .split('\n')
            .map(|s| s.chars().count().div_ceil(23))
            .sum::<usize>()
            .min(6);
        self.size =
            55 + 18 * lines as i32 + items.len() as i32 * 48 + if notification { 34 } else { 0 };
        self.top = (320 - self.size) / 2;
        for (i, (label, tint, a)) in items.iter().enumerate() {
            self.overlay.push(Tile {
                active: true,
                tint: color(*tint),
                px: 34,
                py: self.top + self.size - 48 * (items.len() - i) as i32 - 6,
                wide: 172,
                ..tile(Kind::Button, label, 42)
            });
            self.commands.push(a.clone());
        }
        self.limit = 0;
    }
    pub fn hit(&self, nav: &Nav, x: i32, y: i32) -> (i32, Action) {
        let modal = !self.modal.is_empty();
        if !modal && self.locked {
            return (-1, Action::Unlock);
        }
        if !modal && y < self.header {
            return (
                -1,
                if self.header == 40 {
                    Action::Back
                } else {
                    Action::None
                },
            );
        }
        let (tiles, actions, y) = if modal {
            (&self.overlay, &self.commands, y)
        } else {
            (&self.tiles, &self.actions, y - self.header + nav.offset)
        };
        for (i, t) in tiles.iter().enumerate() {
            if (t.px..t.px + t.wide).contains(&x)
                && (t.py..t.py + t.tall).contains(&y)
                && actions[i] != Action::None
            {
                return (i as i32, actions[i].clone());
            }
        }
        (-1, Action::None)
    }
    pub fn paint(&self, ui: &Panel, nav: &Nav, d: &Data) {
        ui.set_heading(self.heading.as_str().into());
        ui.set_clock(d.clock.as_str().into());
        ui.set_date(d.date.as_str().into());
        ui.set_unlock_text(
            if self.ru {
                "Нажмите, чтобы открыть"
            } else {
                "Tap to open"
            }
            .into(),
        );
        ui.set_locked(self.locked);
        ui.set_network(
            if d.cell.airplane == Some(true) {
                ""
            } else {
                &d.cell.network
            }
            .into(),
        );
        ui.set_wan(wan(d).into());
        ui.set_bars(d.cell.bars);
        ui.set_battery_present(d.power.battery_present);
        ui.set_battery(d.power.percent.map_or(-1, i32::from));
        ui.set_plugged(d.power.plugged);
        ui.set_charging(d.power.charging);
        ui.set_header(self.header);
        ui.set_offset(nav.offset);
        ui.set_limit(self.limit);
        ui.set_modal(self.modal.as_str().into());
        ui.set_explanation(self.explanation.as_str().into());
        ui.set_top(self.top);
        ui.set_dialog_size(self.size);
        ui.set_incoming(nav.page == Page::Notification);
        if !self.overlay.is_empty() {
            ui.set_choices(ModelRc::from(self.overlay.as_slice()));
        }
        let model = ui.get_tiles();
        if model.row_count() != self.tiles.len() {
            ui.set_tiles(ModelRc::from(self.tiles.as_slice()));
        } else {
            for (i, t) in self.tiles.iter().enumerate() {
                if model.row_data(i).as_ref() != Some(t) {
                    model.set_row_data(i, t.clone());
                }
            }
        }
    }
}

fn home(l: &mut Layout, d: &Data, nav: &Nav) {
    use Action::Go;
    use Page::*;
    let c = &d.cell;
    let m = &d.meter;
    let speed = speeds(m.rates());
    let (heading, icon, tint) = match wan(d) {
        "wifi" => (
            if d.wifi.repeater.is_empty() {
                "Wi-Fi".into()
            } else {
                format!("Wi-Fi: {}", d.wifi.repeater)
            },
            Glyph::Wifi,
            BLUE,
        ),
        "LAN" => ("Ethernet".into(), Glyph::Globe, BLUE),
        "USB" => ("USB modem".into(), Glyph::Globe, BLUE),
        _ if m.iface.is_empty() => (
            if c.airplane == Some(true) {
                "Airplane mode"
            } else {
                "No internet"
            }
            .into(),
            Glyph::Globe,
            RED,
        ),
        _ if m.iface.starts_with("rmnet") || m.iface.starts_with("wwan") => (
            format!(
                "{} · {}",
                if c.carrier().is_empty() {
                    "Mobile"
                } else {
                    c.carrier()
                },
                c.network
            ),
            Glyph::Signal,
            BLUE,
        ),
        _ => (format!("Via {}", m.iface), Glyph::Globe, BLUE),
    };
    l.y = 2;
    l.hero(
        &heading,
        if m.iface.is_empty() {
            "No route"
        } else {
            &speed
        },
        icon,
        tint,
        Go(Sim),
    );
    l.tiles[0].fraction = c.bars;
    let today = if c.usage.is_some() {
        d.usage.today
    } else {
        d.usage.wan_today
    };
    let (_, used) = d.usage.period(nav.cycle);
    let cap = (nav.cap as u64) << 30;
    let subtitle = if cap != 0 && used >= cap * 8 / 10 {
        format!("{} of {} used", bytes(used), bytes(cap))
    } else {
        speed
    };
    l.hero(
        &format!("Traffic · {}", bytes(today)),
        &subtitle,
        Glyph::Monitor,
        VIOLET,
        Go(Monitor),
    );
    let tiles = [
        (Devices, Glyph::Devices),
        (Sms, Glyph::Messages),
        (Phone, Glyph::Call),
        (Tail, Glyph::Tailscale),
        (Clash, Glyph::Clash),
        (Settings, Glyph::Settings),
    ];
    for (index, (page, symbol)) in tiles.into_iter().enumerate() {
        let mut item = Tile {
            px: 8 + (index % 3) as i32 * 77,
            wide: 70,
            symbol,
            tint: color(MUTED),
            ..tile(Kind::Tile, page.title(), 62)
        };
        match page {
            Devices => item.value = d.clients.to_string().into(),
            Sms => item.badge = d.phone.unread.min(100) as i32,
            Tail if d.ts.connected() => {
                item.active = true;
                item.symbol = Glyph::TailscaleActive;
                item.tint = color(0x50e3b3);
            }
            Clash if d.oc.running => {
                item.active = true;
                item.symbol = Glyph::ClashActive;
                item.tint = color(0x66b8ff);
            }
            _ => (),
        }
        l.put(item, Go(page));
        if index % 3 == 2 {
            l.y += 68;
        }
    }
}
const LIVE: u32 = 0x50e3b3;

fn topology(l: &mut Layout, d: &Data) {
    let map = &d.topology;
    l.row(
        Tile {
            value: "Priority".into(),
            ..tile(Kind::MapHead, "Topology", 32)
        },
        Action::Go(Page::Priority),
    );
    // Keep firmware ranks even when USB is only shown in the priority list.
    let lanes: Vec<_> = map
        .lines
        .iter()
        .enumerate()
        .filter(|(_, v)| v.kind.on_map())
        .collect();
    // Align two inputs with the two services. Three inputs fan out a little
    // further. Paint the live wire last so it owns the join at the router.
    let centers = if lanes.len() == 3 {
        &[22, 74, 126][..]
    } else {
        &[38, 110][..]
    };
    for live in [false, true] {
        for ((_, link), &mid) in lanes
            .iter()
            .zip(centers)
            .filter(|((_, l), _)| l.active == live)
        {
            l.put(
                Tile {
                    px: 78,
                    py: mid.min(74) - 2,
                    wide: 20,
                    active: link.active,
                    wire_dy: 74 - mid,
                    ..tile(Kind::Wire, "", (74i32 - mid).abs() + 4)
                },
                Action::None,
            );
        }
    }
    for ((i, line), &mid) in lanes.iter().zip(centers) {
        let status = map.status(line, d);
        l.put(
            Tile {
                py: mid - 22,
                wide: 70,
                active: line.active,
                tint: color(if line.active {
                    LIVE
                } else if (line.kind == Uplink::Wifi && d.wifi.portal) || line.online == Some(false)
                {
                    AMBER
                } else {
                    MUTED
                }),
                value: (i + 1).to_string().into(),
                sub: status.into(),
                ..tile(Kind::Source, line.kind.name(), 44)
            },
            Action::Go(Page::Line(line.kind)),
        );
    }
    l.put(
        Tile {
            px: 98,
            py: 34,
            wide: 58,
            ..tile(Kind::Hub, "Mudi 7", 80)
        },
        Action::Go(Page::Router),
    );
    let ts = &d.ts;
    let oc = &d.oc;
    let (tail_status, tail_tint) = if map.lan_guard && ts.chosen.is_empty() {
        ("Restricted", AMBER)
    } else if !ts.connected() {
        ("Offline", MUTED)
    } else if ts.chosen.is_empty() {
        ("Online", LIVE)
    } else {
        match ts.exit_online {
            Some(false) => ("Exit down", AMBER),
            Some(true) => ("Exit online", LIVE),
            None => ("Exit set", AMBER),
        }
    };
    let (oc_status, oc_tint) = if !oc.installed {
        ("Not installed", MUTED)
    } else if oc.busy {
        ("Switching", AMBER)
    } else if oc.running {
        ("Running", 0x66b8ff)
    } else if map.oc_enabled {
        ("Waiting", AMBER)
    } else {
        ("Off", MUTED)
    };
    for (py, page, icon, status, tint) in [
        (
            8,
            Page::Tail,
            if ts.connected() {
                Glyph::TailscaleActive
            } else {
                Glyph::Tailscale
            },
            tail_status,
            tail_tint,
        ),
        (
            80,
            Page::Clash,
            if oc.running {
                Glyph::ClashActive
            } else {
                Glyph::Clash
            },
            oc_status,
            oc_tint,
        ),
    ] {
        l.put(
            Tile {
                px: 156,
                py,
                wide: 76,
                symbol: icon,
                sub: status.into(),
                tint: color(tint),
                ..tile(Kind::Service, page.title(), 60)
            },
            Action::Go(page),
        );
    }
    l.y += 154;
    let current = map.current(d);
    l.row(
        Tile {
            sub: if current.is_empty() {
                "No uplink".into()
            } else {
                current.as_str().into()
            },
            tint: color(if current.is_empty() { MUTED } else { LIVE }),
            ..tile(Kind::Current, "Current", 39)
        },
        Action::Go(Page::Priority),
    );
}

fn priority(l: &mut Layout, d: &Data) {
    let map = &d.topology;
    l.info(
        "Mode",
        match map.mode.as_str() {
            "failover" => "Failover",
            "off" => "Off",
            "balance" | "loadbalance" => "Load balance",
            v => v,
        },
    );
    l.section("Uplinks");
    for (i, line) in map.lines.iter().enumerate() {
        l.option(
            &format!("{}. {}", i + 1, line.kind.name()),
            map.status(line, d),
            "",
            None,
            Action::Go(Page::Line(line.kind)),
        );
    }
    if map.lines.is_empty() {
        l.note("No uplink data");
    }
    l.section("Current");
    let current = map.current(d);
    l.text(
        if current.is_empty() {
            "No uplink"
        } else {
            &current
        },
        WHITE,
    );
}

fn line_detail(l: &mut Layout, d: &Data, kind: Uplink) {
    let map = &d.topology;
    let Some((i, line)) = map.lines.iter().enumerate().find(|(_, v)| v.kind == kind) else {
        l.note("Uplink unavailable");
        return;
    };
    l.info("Status", map.status(line, d));
    l.info("Priority", &(i + 1).to_string());
    if !line.device.is_empty() {
        l.info("Interface", &line.device);
    }
    match kind {
        Uplink::Mobile => {
            sim_registration(l, &d.cell);
            cellular(l, d);
        }
        Uplink::Wifi => wireless(l, d),
        Uplink::Wired => {
            l.info("Port", "eth0");
            l.info(
                "Link",
                if map.sleeping {
                    "Asleep"
                } else {
                    match map.link {
                        Some(true) => "Up",
                        Some(false) => "Down",
                        None => "—",
                    }
                },
            );
            if let Some(speed) = map.speed {
                l.info("Speed", &format!("{speed} Mbps"));
            }
            if !map.gateway.is_empty() {
                l.info("Gateway", &map.gateway);
            }
        }
        Uplink::Usb | Uplink::UsbWan => {}
    }
}

fn sim_registration(l: &mut Layout, cell: &Cell) {
    use Registration::*;
    let selected = cell
        .selected()
        .map(|_| format!("SIM {} selected", cell.slot))
        .unwrap_or_default();
    l.row(
        Tile {
            value: selected.into(),
            tint: color(MUTED),
            ..tile(Kind::Section, "SIM registration", 25)
        },
        Action::None,
    );
    for (index, sim) in cell.sims.iter().enumerate() {
        let slot = index as i64 + 1;
        let label = format!("SIM {slot}{}", if sim.esim { " · eSIM" } else { "" });
        l.row(
            Tile {
                symbol: Glyph::Sim,
                active: slot == cell.slot,
                value: sim.registration.label().into(),
                sub: sim.carrier.as_str().into(),
                tint: color(match sim.registration {
                    Registered => LIVE,
                    Registering => 0x64afff,
                    PinLocked | PukLocked | Unregistered => AMBER,
                    _ => MUTED,
                }),
                ..tile(Kind::SimSlot, &label, 44)
            },
            Action::None,
        );
    }
}
fn network(l: &mut Layout, d: &Data) {
    topology(l, d);
    cellular(l, d);
    wireless(l, d);
    internet(l, d);
    router_info(l, d);
}
fn cellular(l: &mut Layout, d: &Data) {
    let c = &d.cell;
    l.section("Cellular");
    if let Some(on) = c.airplane {
        l.toggle(
            "Airplane mode",
            "cellular off; Wi-Fi stays on",
            on,
            Change::Airplane(!on),
        );
    } else {
        l.info("Airplane mode", "—");
    }
    if c.network.is_empty() || c.airplane == Some(true) {
        l.info(
            "Network",
            if c.airplane == Some(true) {
                "Airplane mode"
            } else {
                "—"
            },
        );
    } else {
        l.info("Carrier", c.carrier());
        l.info("Network", &format!("{} · SIM {}", c.network, c.slot));
        l.info("Signal", &c.quality);
        if !c.bands.is_empty() {
            l.info("Bands", &c.bands);
        }
    }
}
fn wireless(l: &mut Layout, d: &Data) {
    l.section("Internet over Wi-Fi");
    l.info(
        "Network",
        if d.wifi.repeater.is_empty() {
            "not used"
        } else {
            &d.wifi.repeater
        },
    );
    if !d.wifi.repeater.is_empty() {
        l.tiles.last_mut().unwrap().tint = color(MINT);
    }
    l.option(
        "Wi-Fi networks",
        "",
        "",
        Some(Glyph::Wifi),
        Action::Go(Page::Wifi),
    );
    if !d.wifi.repeater.is_empty() {
        l.button("Disconnect", WHITE, Action::Ask(Change::Disconnect));
    }
}
fn internet(l: &mut Layout, d: &Data) {
    l.section("Internet");
    l.info("Interface", &d.meter.iface);
    l.info("Speed", &speeds(d.meter.rates()));
    l.info("Devices", &d.clients.to_string());
}
fn router_info(l: &mut Layout, d: &Data) {
    l.section("Router");
    if let Some(b) = d.power.percent {
        l.info(
            "Battery",
            &format!(
                "{b}%{}",
                if d.power.charging {
                    ", charging"
                } else if d.power.plugged {
                    ", plugged in"
                } else {
                    ""
                }
            ),
        );
    }
    if let Some(t) = d.meter.temp {
        l.info("Temperature", &format!("{t} °C"));
    }
    l.info("Uptime", &d.meter.uptime);
    l.info("Firmware", &format!("GL {}", d.firmware));
}
fn traffic(l: &mut Layout, d: &Data, n: &Nav) {
    use Page::*;
    let u = &d.usage;
    let m = &d.meter;
    l.buttons(&[
        ("Live", n.range == 0, Action::Range(0)),
        ("1 hour", n.range == 1, Action::Range(1)),
        ("24 hours", n.range == 2, Action::Range(2)),
    ]);
    let mut series = m.samples.iter().copied().collect::<Vec<_>>();
    let mut peak = series
        .iter()
        .map(|v| v.0.max(v.1))
        .max()
        .unwrap_or_default();
    let mut amounts = m.rates();
    let (left, right, start, span) = if n.range == 0 {
        ("Download", "Upload", "−3 min", 180)
    } else {
        let len = if n.range == 1 { 60 } else { 1440 };
        let mins = u
            .minutes
            .iter()
            .skip(u.minutes.len().saturating_sub(len))
            .copied()
            .collect::<Vec<_>>();
        amounts = mins.iter().copied().fold((0, 0), plus);
        peak = mins.iter().map(|p| p.0.max(p.1) / 60).max().unwrap_or(0);
        let step = if n.range == 1 { 1 } else { 30 };
        series = mins
            .chunks(step)
            .map(|slice| {
                let t = slice.iter().copied().fold((0, 0), plus);
                let duration = (slice.len() as u64) * 60;
                (t.0 / duration, t.1 / duration)
            })
            .collect();
        (
            "Downloaded",
            "Uploaded",
            if n.range == 1 { "−1 h" } else { "−24 h" },
            len / step,
        )
    };
    let format = if n.range == 0 { rate } else { bytes };
    l.stats([
        (left, format(amounts.0), BLUE),
        (right, format(amounts.1), MINT),
        ("Peak", rate(peak), WHITE),
    ]);
    l.plot("Internet", &series, span, start, n.range == 2, false);
    if !m.iface.is_empty() {
        l.info("Interface", &m.iface);
    }
    if d.cell.usage.is_some() {
        l.section("Mobile data");
        let (_, total) = u.period(n.cycle);
        let cap = (n.cap as u64) << 30;
        let sub = format!("Today: {}", bytes(u.today));
        if cap > 0 {
            l.bar(
                "This month",
                &sub,
                &format!("{} of {} GB", bytes(total), n.cap),
                (total as f64 / cap as f64, 0.),
                MINT,
                Action::Go(Mobile),
            );
        } else {
            l.option(
                "This month",
                &bytes(total),
                &sub,
                Some(Glyph::Signal),
                Action::Go(Mobile),
            );
        }
    }
    l.section("Details");
    let top = u.flows.first();
    let hosts = u
        .flows
        .iter()
        .map(|f| &f.host)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    for (dest, icon, val) in [
        (Devices, Glyph::Devices, format!("{} online", d.clients)),
        (
            Services,
            Glyph::Globe,
            top.map(|v| v.app.clone()).unwrap_or_default(),
        ),
        (Hosts, Glyph::Info, hosts.to_string()),
        (Connections, Glyph::Monitor, u.flows.len().to_string()),
        (
            Protocols,
            Glyph::Settings,
            top.map(|v| v.proto.clone()).unwrap_or_default(),
        ),
        (
            Dns,
            Glyph::Check,
            format!("{}/min", u.dns.iter().sum::<u64>()),
        ),
        (Limits, Glyph::Settings, String::new()),
    ] {
        l.option(dest.title(), &val, "", Some(icon), Action::Go(dest.clone()));
    }
}
fn details(l: &mut Layout, d: &Data, n: &Nav) {
    use Action::Go;
    use Page::*;
    let u = &d.usage;
    if matches!(n.page, Devices | Services | Hosts | Protocols) {
        l.buttons(&[
            ("Now", !n.today, Action::Today(false)),
            ("Today", n.today, Action::Today(true)),
        ]);
    }
    let fmt = if n.today { bytes } else { rate };
    match &n.page {
        Mobile => {
            let (start, used) = u.period(n.cycle);
            let cap = (n.cap as u64) << 30;
            l.stats([
                ("Today", bytes(u.today), BLUE),
                ("This month", bytes(used), WHITE),
                ("Cap", if cap == 0 { "—".into() } else { bytes(cap) }, WHITE),
            ]);
            if cap > 0 {
                let frac = used as f64 / cap as f64;
                l.bar(
                    &format!("{:.0}% used", frac * 100.),
                    "",
                    &format!("{} left", bytes(cap.saturating_sub(used))),
                    (frac, 0.),
                    if frac >= 0.9 {
                        RED
                    } else if frac >= 0.8 {
                        AMBER
                    } else {
                        MINT
                    },
                    Action::None,
                );
            }
            let series = u
                .daily
                .values()
                .rev()
                .take(30)
                .map(|&n| (n, 0))
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect::<Vec<_>>();
            l.plot("Per day", &series, 30, &start, true, true);
            l.section("Period");
            l.info("From", &start);
            l.info("Today", &bytes(u.today));
            l.link("Settings", "", Go(Limits));
        }
        Limits => {
            l.section("Monthly mobile data cap");
            for num in [0, 1, 2, 5, 10, 20, 30, 50, 100, 200] {
                l.radio(
                    &if num == 0 {
                        "No cap".into()
                    } else {
                        format!("{num} GB")
                    },
                    "",
                    num == n.cap,
                    Action::Cap(num),
                );
            }
            l.section("The period starts on day");
            for day in [1, 5, 10, 15, 20, 25, 28] {
                l.radio(&day.to_string(), "", n.cycle == day, Action::Cycle(day));
            }
        }
        Devices => {
            let mut rows = u
                .clients
                .iter()
                .filter(|(_, c)| c.online || n.today)
                .map(|(k, c)| (k, c, if n.today { c.total } else { c.rate }))
                .collect::<Vec<_>>();
            rows.sort_by_key(|(_, _, v)| std::cmp::Reverse(sum(*v)));
            let max = rows.first().map_or(1, |v| sum(v.2).max(1)) as f64;
            for (key, dev, v) in rows {
                let count = u.flows.iter().filter(|f| f.client == *key).count();
                let sub = if key == "Router" {
                    "own traffic and VPN tunnels".into()
                } else if n.today {
                    dev.link.clone()
                } else {
                    format!("{} · {} conn.", speeds(v), count)
                };
                l.bar(
                    &dev.name,
                    &sub,
                    &fmt(sum(v)),
                    (v.0 as f64 / max, v.1 as f64 / max),
                    BLUE,
                    Go(Device(key.clone())),
                );
            }
            l.note("Blue: download, green: upload.");
        }
        Device(key) => {
            if let Some(c) = u.clients.get(key) {
                l.heading = c.name.clone();
                l.stats([
                    ("Download", rate(c.rate.0), BLUE),
                    ("Upload", rate(c.rate.1), MINT),
                    ("Today", bytes(sum(c.total)), WHITE),
                ]);
                l.plot(
                    "Speed",
                    &c.history.iter().copied().collect::<Vec<_>>(),
                    60,
                    "−3 min",
                    false,
                    false,
                );
                l.section("Device");
                l.info("Connection", &c.link);
                l.info("Address", key);
                l.section("Apps & services");
                let mut apps = BTreeMap::<&str, Pair>::new();
                for f in u.flows.iter().filter(|f| f.client == *key) {
                    let v = apps.entry(&f.app).or_default();
                    *v = plus(*v, f.rate);
                }
                for (app, p) in apps {
                    l.info(app, &rate(sum(p)));
                }
                l.section("Connections");
                for f in u.flows.iter().filter(|f| f.client == *key).take(80) {
                    l.entry(
                        &f.host,
                        &f.proto,
                        &rate(sum(f.rate)),
                        None,
                        WHITE,
                        Action::None,
                    );
                }
            } else {
                l.note("Device offline");
            }
        }
        Connections | Service(_) => {
            let list = u
                .flows
                .iter()
                .filter(|f| {
                    if let Service(k) = &n.page {
                        f.app == *k
                    } else {
                        true
                    }
                })
                .collect::<Vec<_>>();
            let tcp = list.iter().filter(|f| f.transport == "TCP").count();
            let udp = list.iter().filter(|f| f.transport == "UDP").count();
            l.stats([
                ("Total", list.len().to_string(), WHITE),
                ("TCP", tcp.to_string(), BLUE),
                ("UDP", udp.to_string(), VIOLET),
            ]);
            l.section("Fastest first");
            for f in list.into_iter().take(160) {
                l.entry(
                    &f.host,
                    &format!("{} · {} · {} s", u.client(&f.client), f.proto, f.age),
                    &rate(sum(f.rate)),
                    None,
                    WHITE,
                    Action::None,
                );
            }
        }
        Dns => {
            l.stats([
                ("Queries", u.dns.iter().sum::<u64>().to_string(), BLUE),
                ("Local", u.dns_totals[1].to_string(), MINT),
                ("Unanswered", u.dns_totals[2].to_string(), WHITE),
            ]);
            l.section("DNS queries");
            l.info("Last minute", &u.dns.iter().sum::<u64>().to_string());
            l.info("Forwarded", &u.dns_totals[0].to_string());
            l.info("Local answers", &u.dns_totals[1].to_string());
            l.info("Unanswered", &u.dns_totals[2].to_string());
        }
        Services | Hosts | Protocols => {
            let mut rows = BTreeMap::<String, (Pair, String)>::new();
            let mut add = |host: &str, proto: &str, app: &str, client: &str, p: Pair| {
                let name = match n.page {
                    Hosts => host,
                    Services => app,
                    _ => proto,
                };
                let row = rows.entry(name.to_owned()).or_default();
                row.0 = plus(row.0, p);
                if row.1.is_empty() {
                    row.1 = format!("{app} · {}", u.client(client));
                }
            };
            if n.today {
                for ((h, p, a, c), v) in &u.totals {
                    add(h, p, a, c, *v);
                }
            } else {
                for f in &u.flows {
                    add(&f.host, &f.proto, &f.app, &f.client, f.rate);
                }
            }
            let mut sorted = rows.into_iter().collect::<Vec<_>>();
            sorted.sort_by_key(|v| std::cmp::Reverse(sum(v.1 .0)));
            let total = sorted.iter().map(|v| sum(v.1 .0)).sum::<u64>().max(1);
            if n.page == Services {
                let mut types = BTreeMap::<&str, u64>::new();
                for (name, (v, _)) in &sorted {
                    let category = match name.as_str() {
                        "YouTube" | "Netflix" => "Video",
                        "Instagram" => "Social",
                        "ChatGPT" => "AI",
                        "GitHub" | "SSH" => "Work",
                        "SIP" | "IMAPS" | "SMTP" => "Messaging",
                        "HTTPS" | "HTTP" | "QUIC" => "Web",
                        "DNS" | "NTP" => "Infrastructure",
                        _ => "Other",
                    };
                    *types.entry(category).or_default() += sum(*v);
                }
                l.section("Categories");
                let mut cats = types.into_iter().collect::<Vec<_>>();
                cats.sort_by_key(|v| std::cmp::Reverse(v.1));
                for (k, v) in cats {
                    let frac = v as f64 / total as f64;
                    l.bar(
                        k,
                        &fmt(v),
                        &format!("{:.0}%", frac * 100.),
                        (frac, 0.),
                        match k {
                            "Video" => RED,
                            "AI" => 0xffc40a,
                            "Work" => 0x5ac8fa,
                            "Messaging" => MINT,
                            _ => BLUE,
                        },
                        Action::None,
                    );
                }
                l.section("Apps & services");
            }
            if sorted.is_empty() {
                l.note("No traffic yet");
            }
            for (name, (p, sub)) in sorted.into_iter().take(160) {
                if n.page == Hosts {
                    l.entry(&name, &sub, &fmt(sum(p)), None, WHITE, Action::None);
                } else {
                    l.bar(
                        &name,
                        "",
                        &fmt(sum(p)),
                        (sum(p) as f64 / total as f64, 0.),
                        BLUE,
                        if n.page == Services {
                            Go(Service(name.clone()))
                        } else {
                            Action::None
                        },
                    );
                }
            }
        }
        _ => (),
    }
}

fn keypad(l: &mut Layout, n: &Nav) {
    let center = |label: &str, y: i32, size: i32| Tile {
        py: y,
        fraction: size,
        ..tile(Kind::Center, label, 30)
    };
    if n.page == Page::Pin {
        l.put(center("Enter passcode", 20, 18), Action::None);
        let step = (198 / n.pin_len.max(1) as i32).min(22);
        for i in 0..n.pin_len {
            l.put(
                Tile {
                    px: 114 + (2 * i as i32 + 1 - n.pin_len as i32) * step / 2,
                    py: 64,
                    wide: 12,
                    active: i < n.field.len(),
                    ..tile(Kind::PinDot, "", 12)
                },
                Action::None,
            );
        }
        for (i, k) in [
            "1", "2", "3", "4", "5", "6", "7", "8", "9", "Cancel", "0", "⌫",
        ]
        .iter()
        .enumerate()
        {
            let a = match i {
                9 => Action::Back,
                11 => Action::Key("erase".into()),
                _ => Action::Key(k.to_string()),
            };
            l.put(
                Tile {
                    px: 12 + i as i32 % 3 * 76,
                    py: 118 + i as i32 / 3 * 48,
                    wide: 64,
                    fraction: 15,
                    ..tile(if i == 9 { Kind::Center } else { Kind::Dial }, k, 42)
                },
                a,
            );
        }
        return;
    }
    let Page::Keyboard(ssid) = &n.page else {
        return;
    };
    l.put(
        Tile {
            tint: color(MUTED),
            ..tile(Kind::Note, &format!("Wi-Fi: {ssid}"), 23)
        },
        Action::None,
    );
    let text = if n.visible {
        n.field.clone()
    } else {
        "•".repeat(n.field.len())
    };
    l.put(
        Tile {
            py: 24,
            px: 6,
            wide: 228,
            value: if n.visible { "Hide" } else { "Show" }.into(),
            ..tile(Kind::Field, &text, 34)
        },
        Action::Key("show".into()),
    );
    let rows = if n.symbols {
        ["1234567890", "!@#$%^&*()", "-_=+[]{};", "/?:,~<>"]
    } else {
        ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"]
    };
    for (r, row) in rows.iter().enumerate() {
        let w = 23;
        for (i, c) in row.chars().enumerate() {
            let label = if n.upper { c.to_ascii_uppercase() } else { c }.to_string();
            l.put(
                Tile {
                    px: [7, 7, 18, 41][r] + w * i as i32,
                    py: 64 + 42 * r as i32,
                    wide: 19,
                    ..tile(Kind::Key, &label, 38)
                },
                Action::Key(label),
            );
        }
    }
    for (x, y, w, label, key) in [
        (3, 190, 34, "⇧", "shift"),
        (202, 190, 34, "⌫", "erase"),
        (3, 232, 42, if n.symbols { "abc" } else { "123" }, "symbols"),
        (49, 232, 105, "space", " "),
        (158, 232, 19, ".", "."),
        (181, 232, 56, "Join", "join"),
    ] {
        let action = if key == "join" {
            if n.field.len() >= 8 {
                Action::Ask(Change::Join(ssid.clone()))
            } else {
                Action::None
            }
        } else {
            Action::Key(key.into())
        };
        l.put(
            Tile {
                px: x,
                py: y,
                wide: w,
                active: key != " ",
                fraction: 13,
                tint: color(if key == "join" && n.field.len() >= 8 {
                    BLUE
                } else {
                    DARK
                }),
                ..tile(Kind::Key, label, 38)
            },
            action,
        );
    }
}
fn wifi_page(l: &mut Layout, d: &Data, n: &Nav) {
    l.note("The router takes the internet from\nthe network you join, in place of the\nSIM. Its own Wi-Fi stays as it is.");
    l.option(
        if n.scanning {
            "Searching…"
        } else {
            "Search again"
        },
        "",
        "",
        Some(Glyph::Globe),
        Action::Scan,
    );
    l.section(&format!("Networks: {}", n.nets.len()));
    for net in &n.nets {
        let current = net.ssid == d.wifi.repeater;
        let prefix = if net.saved {
            "saved · "
        } else if !net.encrypted {
            "open · "
        } else if net.enterprise {
            "enterprise · "
        } else {
            ""
        };
        let a = if current || net.enterprise {
            Action::None
        } else if net.encrypted && !net.saved {
            Action::Go(Page::Keyboard(net.ssid.clone()))
        } else {
            Action::Ask(Change::Join(net.ssid.clone()))
        };
        l.entry(
            &net.ssid,
            &format!("{prefix}{} GHz", net.band),
            if current { "Current" } else { "" },
            Some(Glyph::Wifi),
            if current { BLUE } else { MUTED },
            a,
        );
    }
}
fn inbox(l: &mut Layout, d: &Data) {
    let p = &d.phone;
    if p.unread > 0 {
        l.option(
            "Mark all read",
            &format!("{} new", p.unread),
            "",
            Some(Glyph::Check),
            Action::Ask(Change::ReadAll),
        );
        l.tiles.last_mut().unwrap().tint = color(BLUE);
    }
    if p.records.is_empty() {
        l.note(if p.sms_ok {
            "No messages"
        } else {
            "Loading…"
        });
    }
    for sent in [false, true] {
        let rows = p
            .records
            .iter()
            .filter(|r| r.sent == sent)
            .collect::<Vec<_>>();
        if rows.is_empty() {
            continue;
        }
        l.section(&format!(
            "{} ({})",
            if sent { "Sent" } else { "Received" },
            rows.len()
        ));
        for r in rows {
            let stamp = r.item.stamp;
            let fmt = if local_time(stamp, "%F") == d.usage.today_key {
                "%H:%M"
            } else {
                "%d.%m %H:%M"
            };
            l.entry(
                &r.item.who,
                &r.item.body.replace(['\r', '\n'], " "),
                &local_time(stamp, fmt),
                r.unread.then_some(Glyph::Dot),
                BLUE,
                Action::Go(Page::Message(r.clone())),
            );
        }
    }
}
fn translate(s: &str) -> &str {
    match s {
        "Settings" => "Настройки",
        "Language" => "Язык",
        "As in web UI" => "Как в админке",
        "About" => "О программе",
        "Apps" => "Приложения",
        "Power" => "Питание",
        "Network" => "Сеть",
        "Devices" => "Устройства",
        "Carrier" => "Оператор",
        "Cellular" => "Сотовая связь",
        "Airplane mode" => "Авиарежим",
        "Signal" => "Сигнал",
        "Bands" => "Диапазоны",
        "Speed" => "Скорость",
        "Internet" => "Интернет",
        "Interface" => "Интерфейс",
        "Traffic" => "Трафик",
        "Download" => "Загрузка",
        "Upload" => "Отдача",
        "Live" => "Сейчас",
        "Today" => "Сегодня",
        "Peak" => "Пик",
        "Now" => "Сейчас",
        "1 hour" => "1 час",
        "24 hours" => "24 часа",
        "Mobile data" => "Мобильные данные",
        "Details" => "Подробности",
        "Apps & services" => "Приложения",
        "Connections" => "Соединения",
        "Hosts" => "Хосты",
        "Protocols" => "Протоколы",
        "Temperature" => "Температура",
        "Uptime" => "Время работы",
        "Firmware" => "Прошивка",
        "Wi-Fi networks" => "Сети Wi-Fi",
        "Router" => "Роутер",
        "Calls" => "Звонки",
        "No messages" => "Нет сообщений",
        "Message" => "Сообщение",
        "Cancel" => "Отмена",
        "Delete" => "Удалить",
        "Power off" => "Выключить",
        "Reboot" => "Перезагрузить",
        "Search again" => "Искать снова",
        "Disconnect" => "Отключиться",
        "Internet over Wi-Fi" => "Интернет по Wi-Fi",
        "Not installed" => "Не установлено",
        "From" => "От",
        "Date" => "Дата",
        _ => s,
    }
}

pub fn layout(nav: &mut Nav, d: &Data) -> Layout {
    use Action::{Ask, Go, None as Inert};
    use Page::*;
    let ts = &d.ts;
    let oc = &d.oc;
    let overlay = matches!(nav.page, Power | Confirm(_) | Notification);
    let background = if overlay {
        nav.stack
            .iter()
            .rev()
            .find(|(p, _)| !matches!(p, Power | Confirm(_) | Notification))
            .cloned()
            .unwrap_or_default()
    } else {
        (nav.page.clone(), nav.offset)
    };
    let page = &background.0;
    let header = page.header();
    let mut l = Layout {
        header,
        y: 4,
        heading: page.title().into(),
        locked: *page == Lock,
        ru: nav.lang == 2 || nav.lang == 0 && d.web_ru,
        ..Layout::default()
    };
    match page {
        Home => home(&mut l, d, nav),
        Sim => network(&mut l, d),
        Priority => priority(&mut l, d),
        Line(kind) => line_detail(&mut l, d, *kind),
        Router => {
            router_info(&mut l, d);
            l.option(
                "Devices",
                &d.clients.to_string(),
                "",
                Some(Glyph::Devices),
                Go(Devices),
            );
            l.option("Settings", "", "", Some(Glyph::Settings), Go(Settings));
        }
        Monitor => traffic(&mut l, d, nav),
        Mobile | Devices | Device(_) | Services | Service(_) | Hosts | Connections | Protocols
        | Dns | Limits => {
            if overlay {
                let parent = std::mem::replace(&mut nav.page, page.clone());
                details(&mut l, d, nav);
                nav.page = parent;
            } else {
                details(&mut l, d, nav);
            }
        }
        Wifi => wifi_page(&mut l, d, nav),
        Keyboard(_) | Pin => {
            l.y = 0;
            if overlay {
                let parent = std::mem::replace(&mut nav.page, page.clone());
                keypad(&mut l, nav);
                nav.page = parent;
            } else {
                keypad(&mut l, nav);
            }
        }
        Settings => {
            l.option(Power.title(), "", "", Some(Glyph::Power), Go(Power));
            l.section("Language");
            l.radio(
                "As in web UI",
                if d.web_ru {
                    "Русский"
                } else {
                    "English"
                },
                nav.lang == 0,
                Action::Lang(0),
            );
            l.radio("English", "", nav.lang == 1, Action::Lang(1));
            l.radio("Русский", "", nav.lang == 2, Action::Lang(2));
            if l.ru {
                l.note("Приложения сменят язык, как\nтолько ответят, через\nсекунду-две.");
            } else {
                l.note("Apps will switch languages when they next reply, in a few seconds.");
            }
            l.section("About");
            l.info("Mudi Slint", env!("CARGO_PKG_VERSION"));
            l.info("Apps", "4");
            l.note("Traffic, Tailscale, OpenClash, Calls");
        }
        Sms => inbox(&mut l, d),
        Message(msg) => {
            l.info(if msg.sent { "To" } else { "From" }, &msg.item.who);
            l.info("Date", &local_time(msg.item.stamp, "%d.%m.%Y %H:%M"));
            l.section("Message");
            l.text(&msg.item.body, WHITE);
            if !msg.id.is_empty() {
                l.button("Delete", RED, Ask(Change::Delete(msg.clone())));
            }
        }
        Phone => {
            let rows = d.phone.calls();
            l.info("VoLTE", show(&d.phone.state));
            l.section(&format!("Recent calls ({})", rows.len()));
            if rows.is_empty() {
                l.note("No recent calls");
            }
            for e in rows {
                l.entry(
                    &e.who,
                    &e.label,
                    &local_time(e.stamp, "%d.%m %H:%M"),
                    Some(Glyph::Call),
                    if e.label == "Missed" { RED } else { MINT },
                    Go(Detail(e.clone())),
                );
            }
        }
        Detail(e) => {
            l.info("Number", &e.who);
            l.info("Type", &e.label);
            l.info("Date", &local_time(e.stamp, "%d.%m.%Y %H:%M"));
            if !e.body.is_empty() {
                l.text(&e.body, WHITE);
            }
        }
        Tail => {
            let active = ts.connected();
            l.hero(
                show(&ts.state),
                show(&ts.node),
                Glyph::Tailscale,
                if active { MINT } else { MUTED },
                Inert,
            );
            l.info("IPv4", &ts.ip);
            l.info("Peers", &ts.peers);
            l.link("Exit node", ts.selected(), Go(Exits));
            if let Some(on) = ts.advertise {
                l.toggle(
                    "Run as exit node",
                    "Share this connection",
                    on,
                    Change::Advertise(!on),
                );
            } else {
                l.info("Advertise", "Unavailable");
            }
            if ts.forced {
                l.note("Exit advertising is controlled by ts-fix.")
            }
            for msg in &ts.warnings {
                l.note(msg);
            }
        }
        Exits => {
            l.section("Route traffic through");
            l.link(
                "None",
                if ts.chosen.is_empty() {
                    "Selected"
                } else {
                    "Clear selection"
                },
                if ts.chosen.is_empty() {
                    Inert
                } else {
                    Ask(Change::UseExit(String::new()))
                },
            );
            if ts.advertise == Some(true) || ts.forced {
                l.note("Stop advertising this router before using another exit node.");
            }
            for node in &ts.exits {
                let chosen = node.ip == ts.chosen;
                let state = if chosen {
                    "Selected"
                } else if node.online {
                    "Online"
                } else {
                    "Offline"
                };
                let ready = ts.running
                    && node.online
                    && !chosen
                    && ts.advertise == Some(false)
                    && !ts.forced;
                l.link(
                    &node.name,
                    &format!("{state} · {}", node.ip),
                    if ready {
                        Ask(Change::UseExit(node.ip.clone()))
                    } else {
                        Inert
                    },
                );
            }
            if ts.exits.is_empty() {
                l.note("No available exit nodes in this tailnet.")
            }
        }
        Clash if !oc.installed => {
            l.hero("Not installed", "OpenClash", Glyph::Clash, MUTED, Inert);
            l.note("Install and configure OpenClash in LuCI. Controls appear here when it is available.");
        }
        Clash => {
            if oc.busy {
                l.link("OpenClash", "Starting or stopping", Inert);
            } else {
                l.toggle(
                    "OpenClash",
                    if oc.running { "Running" } else { "Stopped" },
                    oc.running,
                    Change::Clash(!oc.running),
                );
            }
            let mode = |key: &'static str| {
                if oc.busy || oc.mode == key {
                    Inert
                } else {
                    Ask(Change::Mode(key))
                }
            };
            l.buttons(&[
                ("Rule", oc.mode == "rule", mode("rule")),
                ("Global", oc.mode == "global", mode("global")),
                ("Direct", oc.mode == "direct", mode("direct")),
            ]);
            if let Some(g) = oc.groups.first() {
                l.link("Proxy groups", &g.now, Go(Groups));
            } else {
                l.link(
                    "Proxy groups",
                    if oc.running {
                        "No selectors available"
                    } else {
                        "Start OpenClash first"
                    },
                    Inert,
                );
            }
            let totals = oc
                .totals
                .map(|(rx, tx)| format!("↓ {}    ↑ {}", bytes(rx), bytes(tx)))
                .unwrap_or_else(|| "Unavailable".into());
            l.link("Session traffic", &totals, Inert);
            l.buttons(&[
                (
                    "Flush DNS",
                    false,
                    if oc.running && !oc.busy {
                        Ask(Change::Flush)
                    } else {
                        Inert
                    },
                ),
                (
                    "Update lists",
                    false,
                    if oc.busy { Inert } else { Ask(Change::Update) },
                ),
            ]);
        }
        Groups => {
            l.section("Select a proxy group");
            for group in &oc.groups {
                l.link(&group.name, &group.now, Go(Nodes(group.name.clone())));
            }
            if oc.groups.is_empty() {
                l.note("No groups available.");
            }
        }
        Nodes(group) => {
            l.section(group);
            if let Some(g) = oc.groups.iter().find(|g| &g.name == group) {
                for name in &g.choices {
                    let selected = g.now == *name;
                    l.link(
                        name,
                        if selected { "Selected" } else { "" },
                        if selected {
                            Inert
                        } else {
                            Ask(Change::Select(group.clone(), name.clone()))
                        },
                    );
                }
            } else {
                l.note("Group no longer available.");
            }
        }
        Lock | Confirm(_) | Power | Notification => (),
    }
    l.limit = (l.y + 4 - (320 - header)).max(0);
    nav.offset = nav.offset.clamp(0, l.limit);
    if overlay {
        nav.offset = background.1.clamp(0, l.limit);
        match &nav.page {
            Power => l.dialog(
                "Power",
                "",
                &[
                    ("Power off", RED, Ask(Change::PowerOff)),
                    ("Reboot", BLUE, Ask(Change::Reboot)),
                    ("Cancel", DARK, Action::Back),
                ],
                false,
            ),
            Confirm(c) => {
                let (title, yes, danger) = match c {
                    Change::PowerOff => ("Power off?", "Power off", true),
                    Change::Reboot => ("Reboot?", "Reboot", false),
                    Change::Delete(_) => ("Delete message?", "Delete", true),
                    Change::Join(_) => ("Join network?", "Join", false),
                    _ => ("Confirm", "OK", false),
                };
                l.dialog(
                    title,
                    &c.prompt(),
                    &[
                        (
                            yes,
                            if danger { RED } else { BLUE },
                            Action::Apply(c.clone()),
                        ),
                        ("Cancel", DARK, Action::Back),
                    ],
                    false,
                );
            }
            Notification => l.dialog(
                "Missed call",
                "1 new",
                &[("Open", BLUE, Go(Phone)), ("OK", DARK, Action::Back)],
                true,
            ),
            _ => (),
        }
    }
    if l.ru {
        if !matches!(page, Message(_) | Device(_) | Service(_)) {
            l.heading = translate(&l.heading).to_owned();
        }
        l.modal = translate(&l.modal).to_owned();
        for t in l.tiles.iter_mut().chain(&mut l.overlay) {
            // Only translate UI labels, never passwords, messages, SSIDs or peer names.
            if !matches!(
                t.kind,
                Kind::Field | Kind::Entry | Kind::Bar | Kind::Note | Kind::Key | Kind::Source
            ) {
                t.title = translate(t.title.as_str()).into();
            }
        }
    }
    l
}
