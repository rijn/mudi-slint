//! GL Multi-WAN state for the Network map. Nothing here configures a route.
use crate::model::{number, string, Data};
use serde_json::Value;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Uplink {
    Wired,
    Wifi,
    Mobile,
    Usb,
    UsbWan,
}
impl Uplink {
    pub fn name(self) -> &'static str {
        match self {
            Self::Wired => "WAN",
            Self::Wifi => "Wi-Fi",
            Self::Mobile => "Cellular",
            Self::Usb => "USB",
            Self::UsbWan => "USB WAN",
        }
    }
    pub fn on_map(self) -> bool {
        matches!(self, Self::Wired | Self::Wifi | Self::Mobile)
    }
    fn id(self) -> &'static str {
        match self {
            Self::Wired => "wan",
            Self::Wifi => "wwan",
            Self::Mobile => "modem_cpu",
            Self::Usb => "tethering",
            Self::UsbWan => "usbwan",
        }
    }
    fn from_device(dev: &str) -> Option<Self> {
        if dev.starts_with("wlan") || dev.starts_with("sta") || dev.starts_with("apcli") {
            Some(Self::Wifi)
        } else if dev.starts_with("rmnet") || dev.starts_with("wwan") {
            Some(Self::Mobile)
        } else if dev.starts_with("eth") || dev.starts_with("br-wan") {
            Some(Self::Wired)
        } else if dev.starts_with("usb") {
            Some(Self::Usb)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug)]
pub struct Line {
    pub kind: Uplink,
    pub active: bool,
    pub online: Option<bool>,
    pub device: String,
}

#[derive(Clone, Debug, Default)]
pub struct Topology {
    pub mode: String,
    pub lines: Vec<Line>,
    pub link: Option<bool>,
    pub sleeping: bool,
    pub gateway: String,
    pub speed: Option<u32>,
    pub oc_enabled: bool,
    pub lan_guard: bool,
}

impl Topology {
    pub fn parse(cfg: &Value, raw: &str, default_device: &str) -> Self {
        use Uplink::*;
        let mut map = Self {
            mode: string(&cfg["mode"]),
            link: cfg["link"].as_bool(),
            sleeping: cfg["sleeping"] == true,
            gateway: string(&cfg["gateway"]),
            speed: number(&cfg["speed"])
                .filter(|v| (1..100000).contains(v))
                .map(|n| n as u32),
            oc_enabled: cfg["oc_enabled"] == true,
            lan_guard: cfg["lan_guard"] == true,
            ..Self::default()
        };
        let metrics = &cfg["metrics"];
        for kind in [Wifi, Mobile, Wired, Usb, UsbWan] {
            if kind == Wired && cfg["role"] != "wan" {
                continue;
            }
            if !kind.on_map()
                && metrics[kind.id()].is_null()
                && Uplink::from_device(default_device) != Some(kind)
            {
                continue;
            }
            map.lines.push(Line {
                kind,
                active: false,
                online: None,
                device: String::new(),
            });
        }
        map.lines
            .sort_by_key(|l| number(&metrics[l.kind.id()]).unwrap_or(i64::MAX));

        // A health record belongs to the preceding interface, including when
        // that interface is IPv6 or otherwise not represented on the map.
        if !map.mode.is_empty() && map.mode != "off" {
            let mut current = None;
            for row in raw.lines() {
                let cols: Vec<_> = row.split_whitespace().collect();
                if cols.len() >= 5 && cols[2].parse::<u32>().is_ok() {
                    current = map.lines.iter_mut().find(|l| l.kind.id() == cols[0]);
                    if let Some(line) = &mut current {
                        line.device = cols[1].to_string();
                        line.active = cols[3] == "ACTIVE";
                    }
                } else if let Some(line) = &mut current {
                    match cols.first().copied() {
                        Some("online:true") => line.online = Some(true),
                        Some("online:false") => line.online = Some(false),
                        _ => {}
                    }
                }
            }
        }
        let blocked = map.sleeping || map.link == Some(false);
        let fallback = !map.lines.iter().any(|l| l.active || l.online.is_some());
        for line in &mut map.lines {
            if fallback && !default_device.is_empty() {
                line.active = if line.device.is_empty() {
                    Uplink::from_device(default_device) == Some(line.kind)
                } else {
                    line.device == default_device
                };
            }
            if line.online == Some(false) || (line.kind == Wired && blocked) {
                line.active = false;
            }
        }
        if map.mode == "failover"
            && !default_device.is_empty()
            && map
                .lines
                .iter()
                .any(|l| l.active && l.device == default_device)
        {
            for line in &mut map.lines {
                line.active &= line.device == default_device;
            }
        }
        map
    }

    pub fn status(&self, line: &Line, d: &Data) -> &'static str {
        use Uplink::*;
        let active = self.lines.iter().any(|v| v.active);
        match line.kind {
            _ if line.active => "In use",
            Wired if self.sleeping => "Asleep",
            Wired if self.link == Some(false) => "No link",
            Wifi if d.wifi.portal => "Sign in",
            Mobile if d.cell.airplane == Some(true) => "Airplane",
            _ if line.online == Some(false) => "Offline",
            _ if line.online == Some(true) && active => "Standby",
            _ if line.online == Some(true) => "Online",
            Wifi if !d.wifi.repeater.is_empty() => "Linked",
            Mobile
                if d.cell
                    .selected()
                    .is_some_and(|s| s.registration == crate::model::Registration::Registered) =>
            {
                "Ready"
            }
            Mobile if d.cell.slot == 0 => "No SIM",
            Wired if self.link == Some(true) => "Linked",
            _ => "Offline",
        }
    }

    pub fn current(&self, d: &Data) -> String {
        let active: Vec<_> = self
            .lines
            .iter()
            .filter(|l| l.active)
            .map(|l| l.kind)
            .collect();
        let [kind] = active.as_slice() else {
            return active
                .iter()
                .map(|k| k.name())
                .collect::<Vec<_>>()
                .join(" + ");
        };
        let mut parts = vec![kind.name().to_owned()];
        match kind {
            Uplink::Wifi => parts.push(d.wifi.repeater.clone()),
            Uplink::Mobile => parts.extend([d.cell.carrier().to_owned(), d.cell.network.clone()]),
            Uplink::Wired if !self.gateway.is_empty() => parts.push(self.gateway.clone()),
            Uplink::Wired => {
                if let Some(speed) = self.speed {
                    parts.push(format!("{speed} Mbps"));
                }
            }
            _ => {}
        }
        parts.retain(|v| !v.is_empty());
        parts.join(" · ")
    }
}
