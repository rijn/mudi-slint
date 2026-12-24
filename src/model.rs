use serde_json::Value;
use std::collections::VecDeque;

#[derive(Clone, Debug, Default)]
pub struct Data {
    pub cell: Cell,
    pub topology: crate::topology::Topology,
    pub meter: Meter,
    pub wifi: Wifi,
    pub usage: crate::traffic::Usage,
    pub clients: usize,
    pub date: String,
    pub firmware: String,
    pub power: PowerStatus,
    pub ts: Tail,
    pub oc: Clash,
    pub phone: Phone,
    pub clock: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PowerStatus {
    pub battery_present: bool,
    pub percent: Option<u8>,
    pub plugged: bool,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Registration {
    #[default]
    Unknown,
    Absent,
    NotReady,
    Registering,
    PinLocked,
    PukLocked,
    Unregistered,
    Registered,
    RadioOff,
}
impl Registration {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Absent => "No SIM",
            Self::NotReady => "Not ready",
            Self::Registering => "Registering",
            Self::PinLocked => "PIN locked",
            Self::PukLocked => "PUK locked",
            Self::Unregistered => "Not registered",
            Self::Registered => "Registered",
            Self::RadioOff => "Radio off",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct SimSlot {
    pub registration: Registration,
    pub esim: bool,
    pub carrier: String,
}
impl SimSlot {
    // GL cellular.sim reports registration per slot. The selected data
    // slot and the current Multi-WAN route are independent of this state.
    pub fn parse(row: &Value, airplane: Option<bool>) -> Self {
        use Registration::*;
        let registration = match number(&row["status"]) {
            Some(0) => Absent,
            Some(1) => NotReady,
            Some(3) => PinLocked,
            Some(4) => PukLocked,
            Some(2 | 5 | 6) if airplane == Some(true) => RadioOff,
            Some(2) => Registering,
            Some(5) => Unregistered,
            Some(6) => Registered,
            _ => Unknown,
        };
        let mut carrier = string(&row["carrier"]);
        if carrier.is_empty() {
            carrier = string(&row["name"]);
        }
        if matches!(registration, Absent | Unknown) {
            carrier.clear();
        }
        Self {
            registration,
            esim: number(&row["type"]) == Some(1),
            carrier,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cell {
    pub sims: [SimSlot; 2],
    pub slot: i64,
    pub network: String,
    pub bands: String,
    pub bars: i32,
    pub quality: String,
    pub usage: Option<u64>,
    pub airplane: Option<bool>,
}

pub fn number(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
pub fn string(v: &Value) -> String {
    v.as_str().unwrap_or_default().trim().into()
}
pub fn list(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

impl Cell {
    pub fn selected(&self) -> Option<&SimSlot> {
        match self.slot {
            1 => Some(&self.sims[0]),
            2 => Some(&self.sims[1]),
            _ => None,
        }
    }
    pub fn carrier(&self) -> &str {
        self.selected().map_or("", |sim| &sim.carrier)
    }
    pub fn read_signal(&mut self, raw: &Value) {
        let mut bands = vec![];
        let mut signal = list(&raw["signal"])
            .iter()
            .filter(|s| number(&s["band"]).is_some_and(|n| n > 0))
            .collect::<Vec<_>>();
        signal.sort_by_key(|s| number(&s["ca"]).unwrap_or_default());
        for s in &signal {
            let nr = matches!(number(&s["network_type"]), Some(5 | 51));
            let b = format!(
                "{}{}",
                if nr { "n" } else { "B" },
                number(&s["band"]).unwrap()
            );
            if !bands.contains(&b) {
                bands.push(b);
            }
        }
        if let Some(p) = signal.first() {
            self.network = if bands.iter().any(|b| b.starts_with('n')) {
                "5G"
            } else if matches!(number(&p["network_type"]), Some(4 | 41)) {
                "4G"
            } else {
                "3G"
            }
            .into();
            self.bands = bands.join(" + ");
            self.bars = number(&p["strength"]).unwrap_or_default().clamp(0, 4) as i32;
            let metric = |k: &str| {
                number(&p[k])
                    .filter(|v| (-180..=100).contains(v))
                    .map_or_else(|| "--".into(), |n| n.to_string())
            };
            self.quality = format!("RSRP {} · SINR {}", metric("rsrp"), metric("sinr"));
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Wifi {
    pub portal: bool,
    pub repeater: String,
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Network {
    pub ssid: String,
    pub band: String,
    pub saved: bool,
    pub encrypted: bool,
    pub enterprise: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Meter {
    pub iface: String,
    pub samples: VecDeque<(u64, u64)>,
    pub cpu: Option<i32>,
    pub ram: String,
    pub temp: Option<i32>,
    pub uptime: String,
}
impl Meter {
    pub fn record(&mut self, down: u64, up: u64) {
        self.samples.push_back((down, up));
        if self.samples.len() > 180 {
            self.samples.pop_front();
        }
    }
    pub fn rates(&self) -> (u64, u64) {
        self.samples.back().copied().unwrap_or_default()
    }
}

pub fn bytes(n: u64) -> String {
    let mut x = n as f64;
    for (i, unit) in ["B", "KB", "MB", "GB", "TB"].iter().enumerate() {
        if x < 1024. || i == 4 {
            return if i > 0 && (x < 10. || i >= 3 && x < 1000.) {
                format!("{x:.1} {unit}")
            } else {
                format!("{x:.0} {unit}")
            };
        }
        x /= 1024.;
    }
    unreachable!()
}
fn digits(x: f64) -> String {
    if x < 0.05 {
        "0".into()
    } else if x < 10. {
        format!("{x:.1}")
    } else {
        format!("{x:.0}")
    }
}
pub fn rate(n: u64) -> String {
    let (scale, unit) = if n >= 125_000_000 {
        (125_000_000., "Gbit/s")
    } else if n >= 125_000 {
        (125_000., "Mbit/s")
    } else {
        (125., "kbit/s")
    };
    format!("{} {}", digits(n as f64 / scale), unit)
}
pub fn speeds((a, b): (u64, u64)) -> String {
    let (scale, unit) = if a.max(b) >= 125_000 {
        (125_000., "Mbit/s")
    } else {
        (125., "kbit/s")
    };
    format!(
        "↓ {}  ↑ {} {}",
        digits(a as f64 / scale),
        digits(b as f64 / scale),
        unit
    )
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Exit {
    pub name: String,
    pub ip: String,
    pub online: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Tail {
    pub state: String,
    pub node: String,
    pub ip: String,
    pub peers: String,
    pub exits: Vec<Exit>,
    pub chosen: String,
    pub exit_online: Option<bool>,
    pub running: bool,
    pub advertise: Option<bool>,
    pub forced: bool,
    pub warnings: Vec<String>,
}
fn v4(ips: &Value) -> Option<String> {
    list(ips).iter().find_map(|v| {
        v.as_str()?
            .split('/')
            .next()?
            .parse::<std::net::Ipv4Addr>()
            .ok()
            .map(|i| i.to_string())
    })
}
impl Tail {
    pub fn connected(&self) -> bool {
        self.running && self.state == "Connected"
    }

    pub fn parse(d: &Value) -> Self {
        let me = &d["Self"];
        let status = &d["ExitNodeStatus"];
        let backend = string(&d["BackendState"]);
        let mut t = Self {
            node: string(&me["HostName"]),
            running: backend == "Running",
            state: match backend.as_str() {
                "Running" if me["Online"] == true => "Connected",
                "Running" => "Offline",
                "NeedsLogin" => "Sign in on web",
                "NeedsMachineAuth" => "Approval needed",
                "" => "Unavailable",
                s => s,
            }
            .into(),
            ip: v4(&d["TailscaleIPs"])
                .or_else(|| v4(&me["TailscaleIPs"]))
                .unwrap_or_default(),
            chosen: v4(&status["TailscaleIPs"]).unwrap_or_default(),
            exit_online: status["Online"].as_bool(),
            warnings: list(&d["Health"]).iter().map(string).collect(),
            ..Self::default()
        };
        if let Some(peers) = d["Peer"].as_object() {
            t.peers = format!(
                "{} / {} online",
                peers.values().filter(|v| v["Online"] == true).count(),
                peers.len()
            );
            for p in peers.values() {
                let Some(ip) = v4(&p["TailscaleIPs"]) else {
                    continue;
                };
                if p["ExitNode"] == true || (!status["ID"].is_null() && status["ID"] == p["ID"]) {
                    t.chosen = ip.clone();
                    t.exit_online = t.exit_online.or_else(|| p["Online"].as_bool());
                }
                if p["ExitNodeOption"] == true {
                    let name = string(&p["DNSName"])
                        .split('.')
                        .next()
                        .unwrap_or_default()
                        .to_string();
                    t.exits.push(Exit {
                        name: if name.is_empty() {
                            string(&p["HostName"])
                        } else {
                            name
                        },
                        ip,
                        online: p["Online"] == true,
                    });
                }
            }
            t.exits
                .sort_by_cached_key(|p| (!p.online, p.name.to_lowercase()));
        }
        t
    }
    pub fn selected(&self) -> &str {
        if self.chosen.is_empty() {
            "None"
        } else {
            self.exits
                .iter()
                .find(|e| e.ip == self.chosen)
                .map(|e| e.name.as_str())
                .unwrap_or(&self.chosen)
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Group {
    pub name: String,
    pub now: String,
    pub choices: Vec<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Clash {
    pub hostnames: std::collections::HashMap<(String, String, String), String>,
    pub installed: bool,
    pub running: bool,
    pub mode: String,
    pub groups: Vec<Group>,
    pub totals: Option<(u64, u64)>,
    pub busy: bool,
}
impl Clash {
    pub fn parse_groups(d: &Value) -> Vec<Group> {
        let mut groups = vec![];
        if let Some(proxies) = d["proxies"].as_object() {
            for (name, p) in proxies {
                if p["type"] != "Selector" {
                    continue;
                }
                let choices = list(&p["all"])
                    .iter()
                    .filter_map(Value::as_str)
                    .map(String::from)
                    .collect::<Vec<_>>();
                if !choices.is_empty() {
                    groups.push(Group {
                        name: name.clone(),
                        now: string(&p["now"]),
                        choices,
                    });
                }
            }
        }
        groups
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    pub stamp: i64,
    pub who: String,
    pub label: String,
    pub body: String,
}
pub fn local_time(stamp: i64, pattern: &str) -> String {
    let Some(time) = chrono::DateTime::from_timestamp(stamp, 0) else {
        return "--".into();
    };
    let raw = stamp;
    // TZ on this OpenWrt build is a POSIX string, not a zoneinfo name.
    let mut tm = std::mem::MaybeUninit::<libc::tm>::uninit();
    let offset = unsafe {
        if libc::localtime_r(&raw, tm.as_mut_ptr()).is_null() {
            return "--".into();
        }
        tm.assume_init().tm_gmtoff
    };
    time.checked_add_signed(chrono::Duration::seconds(offset))
        .map(|t| t.format(pattern).to_string())
        .unwrap_or_default()
}
impl Entry {
    pub fn parse(v: &Value, sms: bool) -> Option<Self> {
        let stamp = chrono::DateTime::parse_from_rfc3339(v["time"].as_str()?)
            .ok()?
            .timestamp();
        let label = if sms {
            if v["via"] == "ims" {
                "IMS"
            } else {
                "Modem"
            }
        } else {
            "Missed"
        };
        let body = if sms {
            v["text"].as_str()?.to_owned()
        } else {
            string(&v["reason"]).replace('-', " ")
        };
        Some(Self {
            stamp,
            who: peer(&v["from"]),
            label: label.into(),
            body,
        })
    }
}
fn peer(v: &Value) -> String {
    let name = string(v);
    if name.is_empty() {
        "Private".into()
    } else {
        name.chars().take(128).collect()
    }
}
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sms {
    pub item: Entry,
    pub id: String,
    pub unread: bool,
    pub sent: bool,
}
#[derive(Clone, Debug, Default)]
pub struct Phone {
    pub state: String,
    pub sms: Vec<Entry>,
    pub records: Vec<Sms>,
    pub unread: usize,
    pub sms_ok: bool,
    pub missed: Vec<Entry>,
    pub observed: VecDeque<Entry>,
    live: Option<(Entry, bool)>,
}
impl Phone {
    pub fn observe(&mut self, state: &Value) {
        self.state = string(&state["phase"]);
        let c = &state["call"];
        let incoming = c["dir"] == "in";
        let talking = c["phase"] == "talking";
        let new = number(&c["start"])
            .filter(|_| (incoming || c["dir"] == "out") && (talking || c["phase"] == "ringing"))
            .map(|stamp| {
                (
                    Entry {
                        stamp,
                        who: peer(&c["peer"]),
                        label: if talking {
                            "In call"
                        } else if incoming {
                            "Ringing"
                        } else {
                            "Dialing"
                        }
                        .into(),
                        body: String::new(),
                    },
                    incoming,
                )
            });
        if let Some((mut prev, was_in)) = self.live.take() {
            let same = new.as_ref().is_some_and(|(next, inc)| {
                *inc == was_in
                    && prev.who == next.who
                    && (prev.stamp == next.stamp || next.label == "In call")
            });
            if !same && (prev.label == "In call" || !was_in) {
                prev.label = if was_in { "Incoming" } else { "Outgoing" }.into();
                self.observed.push_front(prev);
                self.observed.truncate(50);
            }
        }
        self.live = new;
    }
    pub fn calls(&self) -> Vec<Entry> {
        let mut items: Vec<_> = self.missed.iter().chain(&self.observed).cloned().collect();
        items.sort_by_key(|e| std::cmp::Reverse(e.stamp));
        if let Some((entry, _)) = &self.live {
            items.insert(0, entry.clone());
        }
        items
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Airplane(bool),
    Join(String),
    Disconnect,
    ReadAll,
    Delete(Sms),
    Advertise(bool),
    UseExit(String),
    Clash(bool),
    Mode(&'static str),
    Select(String, String),
    Flush,
    Update,
    StockUi,
    Reboot,
    PowerOff,
}
impl Change {
    pub fn prompt(&self) -> String {
        let verb = |on: bool| if on { "Enable" } else { "Disable" };
        match self {
            Self::Airplane(on) => format!(
                "{} airplane mode? This changes calls, SMS and mobile data.",
                verb(*on)
            ),
            Self::Join(name) => format!("Join {name}? This replaces the current uplink."),
            Self::Disconnect => "Disconnect from the Wi-Fi network?".into(),
            Self::ReadAll => "Mark all received messages as read?".into(),
            Self::Delete(_) => "Delete this message from the modem?".into(),
            Self::Advertise(on) => format!(
                "{} this router as an exit node? Approval may be required.",
                verb(*on)
            ),
            Self::UseExit(ip) if ip.is_empty() => {
                "Stop using the exit node? Existing routing rules still apply.".into()
            }
            Self::UseExit(ip) => {
                format!("Route traffic through {ip}? This may change your public IP.")
            }
            Self::Clash(on) => format!("{} OpenClash? Active connections may drop.", verb(*on)),
            Self::Mode(mode) => format!("Change to {mode} mode? This can restart OpenClash."),
            Self::Select(g, n) => format!("Switch proxy?\n{g}\n{n}"),
            Self::Flush => "Flush the DNS and fake-IP caches?".into(),
            Self::Update => "Refresh all subscriptions? OpenClash may restart.".into(),
            Self::StockUi => {
                "To return to Slint, hold the power button for 1.5 seconds and release.".into()
            }
            Self::Reboot => "Restart this router? All devices will disconnect.".into(),
            Self::PowerOff => "Power off this router? All devices will disconnect.".into(),
        }
    }
}
