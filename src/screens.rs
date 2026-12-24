use crate::{model::*, Glyph, Kind, Panel, Tile};
use slint::{Color, Model, ModelRc};

pub const HEADER: i32 = 35;
pub const VIEWPORT: i32 = crate::HEIGHT as i32 - HEADER;
const WHITE: u32 = 0xe8f0ff;
const BLUE: u32 = 0x469fff;
const VIOLET: u32 = 0xc291ff;
const MINT: u32 = 0x47dcb1;
const AMBER: u32 = 0xffb565;
const RED: u32 = 0xff808e;
const MUTED: u32 = 0x93a8c5;
const PRIMARY: u32 = 0x2168c5;

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    Home,
    Sim,
    Monitor,
    Clash,
    Tail,
    Phone,
    Pages,
    Wifi,
    Settings,
    Power,
    Vpn,
    Exits,
    Groups,
    Nodes(String),
    Detail(Entry),
    Confirm(Change),
}
pub const SHORTCUTS: [Page; 6] = [
    Page::Home,
    Page::Sim,
    Page::Monitor,
    Page::Clash,
    Page::Tail,
    Page::Phone,
];
impl Page {
    pub fn title(&self) -> &str {
        match self {
            Self::Home => "Home",
            Self::Sim => "Active SIM",
            Self::Monitor => "Monitor",
            Self::Clash => "OpenClash",
            Self::Tail => "Tailscale",
            Self::Phone => "Calls & SMS",
            Self::Pages => "Pages",
            Self::Wifi => "Wi-Fi",
            Self::Settings => "Settings",
            Self::Power => "Power",
            Self::Vpn => "WireGuard",
            Self::Exits => "Exit nodes",
            Self::Groups => "Proxy groups",
            Self::Nodes(_) => "Select node",
            Self::Detail(e) => {
                if matches!(e.label.as_str(), "Modem" | "IMS") {
                    "Message"
                } else {
                    "Call details"
                }
            }
            Self::Confirm(_) => "Confirm",
        }
    }
    fn glyph(&self) -> (Glyph, u32) {
        match self {
            Self::Home => (Glyph::Home, BLUE),
            Self::Sim => (Glyph::Sim, MINT),
            Self::Monitor => (Glyph::Monitor, VIOLET),
            Self::Clash => (Glyph::Clash, AMBER),
            Self::Tail => (Glyph::Tailscale, BLUE),
            Self::Phone => (Glyph::Messages, MINT),
            Self::Wifi => (Glyph::Wifi, BLUE),
            Self::Power => (Glyph::Power, RED),
            _ => (Glyph::Settings, MUTED),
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
    Tab(bool),
    Bright(i32),
    Timeout(u64),
    Sleep,
}
#[derive(Default)]
pub struct Nav {
    pub page: Page,
    pub offset: i32,
    pub sms: bool,
    pub brightness: i32,
    pub timeout: u64,
    pub busy: bool,
    stack: Vec<(Page, i32)>,
}
impl Nav {
    pub fn new() -> Self {
        Self {
            brightness: 80,
            timeout: 60,
            ..Self::default()
        }
    }
    pub fn go(&mut self, page: Page) {
        if page == Page::Home {
            self.stack.clear();
        } else {
            self.stack.push((self.page.clone(), self.offset));
        }
        self.page = page;
        self.offset = 0;
    }
    pub fn back(&mut self) {
        (self.page, self.offset) = self.stack.pop().unwrap_or_default();
    }
    pub fn handle(&mut self, action: Action) -> Option<Action> {
        match action {
            Action::Go(p) => self.go(p),
            Action::Back => self.back(),
            Action::Ask(change) if !self.busy => self.go(Page::Confirm(change)),
            Action::Apply(ref c) if !self.busy && self.page == Page::Confirm(c.clone()) => {
                self.back();
                self.busy = true;
                return Some(action);
            }
            Action::Tab(sms) => {
                self.sms = sms;
                self.offset = 0;
            }
            Action::Timeout(t) => self.timeout = t,
            Action::Bright(b) => {
                self.brightness = b;
                return Some(action);
            }
            Action::Sleep => return Some(action),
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
}
fn color(rgb: u32) -> Color {
    Color::from_argb_encoded(0xff000000 | rgb)
}
fn show(value: &str) -> &str {
    if value.is_empty() {
        "--"
    } else {
        value
    }
}
fn title(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|x| x.to_uppercase().to_string() + c.as_str())
        .unwrap_or_default()
}
fn tile(kind: Kind, label: &str, h: i32) -> Tile {
    Tile {
        kind,
        title: label.into(),
        px: 8,
        tall: h,
        wide: 224,
        tint: color(WHITE),
        ..Tile::default()
    }
}
impl Layout {
    fn put(&mut self, mut cell: Tile, action: Action) {
        cell.chinese = [&cell.title, &cell.sub, &cell.value].iter().any(|s| {
            s.chars()
                .any(|c| matches!(c as u32,0x2e80..=0x9fff|0xf900..=0xfaff|0xff00..=0xffef))
        });
        cell.py = self.y;
        self.tiles.push(cell);
        self.actions.push(action);
    }
    fn row(&mut self, cell: Tile, a: Action) {
        let h = cell.tall;
        self.put(cell, a);
        self.y += h + 5;
    }
    fn section(&mut self, name: &str) {
        self.put(tile(Kind::Section, name, 24), Action::None);
        self.y += 24;
    }
    fn info(&mut self, name: &str, value: &str) {
        self.row(
            Tile {
                value: show(value).into(),
                ..tile(Kind::Info, name, 31)
            },
            Action::None,
        );
    }
    fn note(&mut self, body: &str) {
        // Conservative line count for full-width characters and explicit breaks.
        let lines = body
            .split('\n')
            .map(|l| {
                l.chars()
                    .map(|c| if c.is_ascii() { 1 } else { 2 })
                    .sum::<usize>()
                    .div_ceil(26)
                    .max(1)
            })
            .sum::<usize>();
        self.row(tile(Kind::Note, body, 22 + lines as i32 * 26), Action::None);
    }
    fn hero(&mut self, name: &str, sub: &str, icon: Glyph, tint: u32, a: Action) {
        self.row(
            Tile {
                symbol: icon,
                sub: sub.into(),
                tint: color(tint),
                arrow: a != Action::None,
                ..tile(Kind::Hero, name, 60)
            },
            a,
        );
    }
    fn link(&mut self, name: &str, sub: &str, a: Action) {
        self.row(
            Tile {
                sub: sub.into(),
                arrow: a != Action::None,
                ..tile(Kind::Link, name, if sub.is_empty() { 40 } else { 49 })
            },
            a,
        );
    }
    fn toggle(&mut self, name: &str, sub: &str, on: bool, c: Change) {
        self.row(
            Tile {
                active: on,
                sub: sub.into(),
                ..tile(Kind::Switcher, name, if sub.is_empty() { 40 } else { 49 })
            },
            Action::Ask(c),
        );
    }
    fn buttons(&mut self, items: &[(&str, bool, Action)]) {
        let w = 230 / items.len() as i32;
        for (i, (s, active, a)) in items.iter().enumerate() {
            self.put(
                Tile {
                    active: *active,
                    px: 8 + i as i32 * w,
                    wide: w - 6,
                    tint: color(PRIMARY),
                    ..tile(Kind::Button, s, 38)
                },
                a.clone(),
            );
        }
        self.y += 43;
    }
    fn grid(&mut self, pages: &[Page], height: i32, highlight: Option<&Page>) {
        for row in pages.chunks(3) {
            for (i, p) in row.iter().enumerate() {
                let (symbol, tint) = p.glyph();
                self.put(
                    Tile {
                        px: 8 + i as i32 * 77,
                        wide: 70,
                        symbol,
                        tint: color(tint),
                        active: Some(p) == highlight,
                        ..tile(Kind::Tile, p.title(), height)
                    },
                    Action::Go(p.clone()),
                );
            }
            self.y += 6 + height;
        }
    }
    pub fn hit(&self, nav: &Nav, x: i32, y: i32) -> (i32, Action) {
        if y < HEADER {
            return (
                -1,
                if x >= 148 {
                    Action::None
                } else if nav.page == Page::Home {
                    Action::Go(Page::Pages)
                } else {
                    Action::Back
                },
            );
        }
        let y = y - HEADER + nav.offset;
        for (i, t) in self.tiles.iter().enumerate() {
            if (t.px..t.px + t.wide).contains(&x)
                && (t.py..t.py + t.tall).contains(&y)
                && self.actions[i] != Action::None
            {
                return (i as i32, self.actions[i].clone());
            }
        }
        (-1, Action::None)
    }
    pub fn paint(&self, ui: &Panel, nav: &Nav, d: &Data) {
        ui.set_heading(
            if nav.page == Page::Home {
                d.clock.as_str()
            } else {
                nav.page.title()
            }
            .into(),
        );
        ui.set_network(d.cell.network.as_str().into());
        ui.set_bars(d.cell.bars);
        ui.set_battery(d.battery.unwrap_or(-1));
        ui.set_plugged(d.plugged);
        ui.set_at_home(nav.page == Page::Home);
        ui.set_offset(nav.offset);
        ui.set_limit(self.limit);
        // Keep the Slint model in place on periodic refreshes. A rate change
        // should not invalidate the entire grid or a long list of peers.
        let model = ui.get_tiles();
        if model.row_count() != self.tiles.len() {
            ui.set_tiles(ModelRc::from(self.tiles.as_slice()));
        } else {
            for (idx, next) in self.tiles.iter().enumerate() {
                if model.row_data(idx).as_ref() != Some(next) {
                    model.set_row_data(idx, next.clone());
                }
            }
        }
        if nav.page == Page::Monitor {
            let (down, up) = d.meter.graph();
            ui.set_down(ModelRc::from(down.as_slice()));
            ui.set_up(ModelRc::from(up.as_slice()));
        }
    }
}

pub fn layout(nav: &mut Nav, d: &Data) -> Layout {
    use Action::{Ask, Go, None as Inert};
    use Page::*;
    let mut l = Layout::default();
    let c = &d.cell;
    let m = &d.meter;
    let ts = &d.ts;
    let oc = &d.oc;
    let (rx, tx) = m.rates();
    match &nav.page {
        Home => {
            let carrier = if c.carrier.is_empty() {
                "Cellular"
            } else {
                &c.carrier
            };
            let band = if c.bands.is_empty() {
                "No signal"
            } else {
                &c.bands
            };
            let ty = if c.network.is_empty() {
                String::new()
            } else {
                format!(" · {}", c.network)
            };
            let sim = if c.slot > 0 {
                format!("SIM {}  ·  {band}", c.slot)
            } else {
                "No active SIM".into()
            };
            l.hero(
                &format!("{carrier}{ty}"),
                &sim,
                Glyph::Signal,
                BLUE,
                Go(Sim),
            );
            let total = c
                .usage
                .map_or_else(|| "Traffic".into(), |n| format!("Traffic · {}", bytes(n)));
            l.hero(
                &total,
                &format!("↓ {}   ↑ {} bit/s", rate(rx), rate(tx)),
                Glyph::Monitor,
                VIOLET,
                Go(Monitor),
            );
            l.grid(&[Tail, Clash, Phone, Wifi, Settings, Power], 71, None);
        }
        Pages => {
            l.section("Jump to page");
            l.grid(&SHORTCUTS, 115, nav.stack.last().map(|p| &p.0));
        }
        Sim => {
            l.hero(
                show(&c.carrier),
                &format!("{}   {}", c.network, c.bands),
                Glyph::Sim,
                BLUE,
                Inert,
            );
            if matches!(c.slot, 1 | 2) {
                l.buttons(&[
                    (
                        "SIM 1",
                        c.slot == 1,
                        if c.slot == 1 {
                            Inert
                        } else {
                            Ask(Change::Sim(1))
                        },
                    ),
                    (
                        "SIM 2 / eSIM",
                        c.slot == 2,
                        if c.slot == 2 {
                            Inert
                        } else {
                            Ask(Change::Sim(2))
                        },
                    ),
                ]);
                if let Some(on) = c.data {
                    l.toggle("Mobile data", "", on, Change::Data(c.slot, !on));
                }
            }
            l.info("RSRP / SINR", &c.quality);
            l.info("SIM usage", &c.usage.map(bytes).unwrap_or_default());
            l.info("IMS", &title(&d.phone.state));
            if let Some(on) = c.airplane {
                l.toggle("Airplane mode", "", on, Change::Airplane(!on));
            }
            if let Some(on) = c.roaming {
                l.toggle("Data roaming", "", on, Change::Roam(c.slot, !on));
            }
        }
        Monitor => {
            l.row(
                Tile {
                    sub: format!("↑ {}bit/s", rate(tx)).into(),
                    value: format!("Live  ·  {}", show(&m.iface)).into(),
                    ..tile(Kind::Chart, &format!("↓ {}bit/s", rate(rx)), 117)
                },
                Inert,
            );
            l.info("CPU", &m.cpu.map(|n| format!("{n}%")).unwrap_or_default());
            l.info("Memory", &m.ram);
            l.info(
                "SoC temp",
                &m.temp.map(|n| format!("{n} °C")).unwrap_or_default(),
            );
            l.info("Uptime", &m.uptime);
        }
        Tail => {
            let active = ts.state == "Connected";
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
        Phone => {
            let calls = d.phone.calls();
            l.buttons(&[
                ("Calls", !nav.sms, Action::Tab(false)),
                ("SMS", nav.sms, Action::Tab(true)),
            ]);
            let list = if nav.sms { &d.phone.sms } else { &calls };
            if list.is_empty() {
                l.note(if nav.sms && !d.phone.sms_ok {
                    "SMS unavailable"
                } else if nav.sms {
                    "No messages"
                } else {
                    "No recent calls"
                });
            }
            for e in list {
                let (symbol, tint) = if nav.sms {
                    (Glyph::Messages, BLUE)
                } else {
                    (Glyph::Call, if e.label == "Missed" { RED } else { MINT })
                };
                let sub = format!("{} · {}", e.label, local_time(e.stamp, "%b %d  %H:%M"));
                l.row(
                    Tile {
                        symbol,
                        tint: color(tint),
                        sub: sub.into(),
                        arrow: true,
                        ..tile(Kind::Entry, &e.who, 51)
                    },
                    Go(Detail(e.clone())),
                );
            }
        }
        Detail(e) => {
            l.note(&e.who);
            l.info("Type", &e.label);
            l.info("Time", &local_time(e.stamp, "%b %d  %H:%M"));
            if !e.body.is_empty() {
                l.note(&e.body);
            }
        }
        Wifi => {
            l.hero(
                "Repeater",
                if d.wifi.repeater.is_empty() {
                    "Not connected"
                } else {
                    &d.wifi.repeater
                },
                Glyph::Wifi,
                BLUE,
                Inert,
            );
            l.info("Address", &d.wifi.ip);
            l.section("Access points");
            for (i, (_, name)) in BANDS.iter().enumerate() {
                if let Some(on) = d.wifi.radio[i] {
                    l.toggle(name, "", on, Change::Radio(i, !on));
                } else {
                    l.info(name, "Unavailable");
                }
            }
        }
        Vpn => {
            let w = &d.wg;
            if w.rule.is_empty() {
                l.note("Configure a single WireGuard policy in the web UI to enable switching.");
            } else if !w.selected.is_empty() {
                l.link(
                    "Disconnect",
                    if w.online {
                        "Connected"
                    } else {
                        "Connecting or offline"
                    },
                    Ask(Change::Vpn(String::new(), String::new())),
                );
            }
            l.section("Configured peers");
            if w.peers.is_empty() {
                l.note("No WireGuard peers configured.");
            }
            for (id, name) in &w.peers {
                let current = *id == w.selected;
                l.link(
                    name,
                    if current { "Selected" } else { "" },
                    if current || w.rule.is_empty() {
                        Inert
                    } else {
                        Ask(Change::Vpn(id.clone(), name.clone()))
                    },
                );
            }
        }
        Settings => {
            l.section("Brightness");
            l.buttons(&[25, 50, 80, 100].map(|p| {
                (
                    match p {
                        25 => "25%",
                        50 => "50%",
                        80 => "80%",
                        _ => "100%",
                    },
                    nav.brightness == p,
                    Action::Bright(p),
                )
            }));
            l.section("Sleep after");
            l.buttons(&[
                ("30 s", nav.timeout == 30, Action::Timeout(30)),
                ("1 min", nav.timeout == 60, Action::Timeout(60)),
                ("5 min", nav.timeout == 300, Action::Timeout(300)),
            ]);
            l.link("WireGuard", "", Go(Vpn));
            l.link("Power", "", Go(Power));
        }
        Power => {
            l.hero(
                "Sleep display",
                "Power button to wake",
                Glyph::Power,
                BLUE,
                Action::Sleep,
            );
            l.section("Router");
            l.hero(
                "Restart",
                "Disconnects all clients",
                Glyph::Power,
                AMBER,
                Ask(Change::Reboot),
            );
            l.hero(
                "Power off",
                "Shut down the router",
                Glyph::Power,
                RED,
                Ask(Change::PowerOff),
            );
        }
        Confirm(change) => {
            l.hero(
                "Apply change?",
                "Check before continuing",
                Glyph::Settings,
                AMBER,
                Inert,
            );
            l.note(&change.prompt());
            l.buttons(&[
                ("Cancel", false, Action::Back),
                ("Confirm", true, Action::Apply(change.clone())),
            ]);
        }
    }
    l.limit = (l.y - VIEWPORT).max(0);
    nav.offset = nav.offset.clamp(0, l.limit);
    l
}
