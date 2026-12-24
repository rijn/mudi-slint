use crate::{
    model::*,
    router::{file, now_secs, ubus},
};
use serde_json::json;
use std::collections::{BTreeMap, HashMap, VecDeque};

pub type Pair = (u64, u64);
#[derive(Clone, Debug, Default)]
pub struct Client {
    pub name: String,
    pub link: String,
    pub rate: Pair,
    pub total: Pair,
    pub online: bool,
    pub history: VecDeque<Pair>,
}
#[derive(Clone, Debug, Default)]
pub struct Flow {
    pub source_port: String,
    pub host: String,
    pub client: String,
    pub app: String,
    pub proto: String,
    pub transport: String,
    pub rate: Pair,
    pub age: u64,
}
#[derive(Clone, Debug, Default)]
pub struct Usage {
    pub minutes: VecDeque<Pair>,
    pub daily: BTreeMap<String, u64>,
    pub today: u64,
    pub wan_today: u64,
    pub clients: BTreeMap<String, Client>,
    pub flows: Vec<Flow>,
    pub dns: VecDeque<u64>,
    pub dns_totals: [u64; 3],
    pub totals: BTreeMap<(String, String, String, String), Pair>,
    pub today_key: String,
}
pub fn sum(p: Pair) -> u64 {
    p.0.saturating_add(p.1)
}
pub fn plus(a: Pair, b: Pair) -> Pair {
    (a.0.saturating_add(b.0), a.1.saturating_add(b.1))
}
pub fn delta(a: Pair, b: Pair) -> Pair {
    (a.0.saturating_sub(b.0), a.1.saturating_sub(b.1))
}
pub fn append<T>(v: &mut VecDeque<T>, t: T, n: usize) {
    v.push_back(t);
    if v.len() > n {
        v.pop_front();
    }
}
#[derive(Default)]
pub struct Collector {
    prev: HashMap<String, (Pair, i64)>,
    sim: Option<(i64, u64)>,
    minute: i64,
    bucket: Pair,
    queries: Option<u64>,
    tick: i64,
    sampled: bool,
    clients: HashMap<String, Pair>,
}
fn parse_flow(line: &str) -> Option<(String, Flow, Pair)> {
    let mut words = line.split_whitespace();
    let transport = words.nth(2)?.to_uppercase();
    let mut source = None;
    let mut dest = None;
    let mut port = "";
    let mut sp = "";
    let mut counts = vec![];
    for word in words {
        if let Some((k, v)) = word.split_once('=') {
            match k {
                "src" if source.is_none() => source = Some(v),
                "dst" if dest.is_none() => dest = Some(v),
                "sport" if sp.is_empty() => sp = v,
                "dport" if port.is_empty() => port = v,
                "bytes" => counts.push(v.parse().ok()?),
                _ => (),
            }
        }
    }
    let host = dest?.parse::<std::net::IpAddr>().ok()?;
    if host.is_loopback() || host.is_multicast() || host.is_unspecified() {
        return None;
    }
    let client = source?.to_string();
    let proto = match port {
        "443" if transport == "UDP" => "QUIC",
        "443" => "HTTPS",
        "80" => "HTTP",
        "853" => "DoT",
        "53" => "DNS",
        "123" => "NTP",
        "22" => "SSH",
        "993" => "IMAPS",
        "587" | "465" => "SMTP",
        "51820" => "WireGuard",
        "5060" | "5061" => "SIP",
        _ => &transport,
    };
    let key = format!("{transport} {client} {host} {sp} {port}");
    let flow = Flow {
        source_port: sp.to_string(),
        host: host.to_string(),
        client,
        app: proto.into(),
        proto: proto.into(),
        transport,
        ..Flow::default()
    };
    Some((
        key,
        flow,
        (*counts.get(1).unwrap_or(&0), *counts.first().unwrap_or(&0)),
    ))
}
impl Collector {
    pub fn tick(&mut self, d: &mut Data, increment: Pair) {
        let now = now_secs();
        let day = local_time(now, "%Y-%m-%d");
        let u = &mut d.usage;
        if day != u.today_key {
            u.today_key = day.clone();
            u.totals.clear();
            u.today = *u.daily.get(&day).unwrap_or(&0);
            u.wan_today = 0;
            u.clients.clear();
            self.clients.clear();
            self.sim = None;
            while u.daily.len() > 40 {
                u.daily.pop_first();
            }
        }
        if let Some(n) = d.cell.usage {
            if let Some((slot, prev)) = self.sim.replace((d.cell.slot, n)) {
                if slot == d.cell.slot {
                    u.today += n.saturating_sub(prev);
                }
            }
            u.daily.insert(day, u.today);
        }
        if self.minute != now / 60 {
            if self.minute != 0 {
                append(&mut u.minutes, self.bucket, 1440);
            }
            self.minute = now / 60;
            self.bucket = (0, 0);
        }
        u.wan_today += sum(increment);
        self.bucket = plus(self.bucket, increment);
        if now - self.tick < 3 {
            return;
        }
        let secs = (now - self.tick).max(1) as u64;
        self.tick = now;
        let data = ubus("gl-clients", "list", json!({}));
        for c in u.clients.values_mut() {
            c.online = false;
            c.rate = (0, 0);
        }
        if let Some(rows) = data["clients"].as_object() {
            for v in rows.values().filter(|v| v["online"] == true).take(256) {
                let ip = string(&v["ip"]);
                if ip.is_empty() {
                    continue;
                }
                let c = u.clients.entry(ip.clone()).or_default();
                c.online = true;
                c.name = string(&v["name"]);
                if c.name.is_empty() {
                    c.name = ip.clone();
                }
                c.link = string(&v["iface"]);
                let n = |key: &str| number(&v[key]).unwrap_or_default().max(0) as u64;
                let bytes = (n("total_tx"), n("total_rx"));
                if let Some(last) = self.clients.insert(ip, bytes) {
                    let inc = delta(bytes, last);
                    c.total = plus(c.total, inc);
                    c.rate = (inc.0 / secs, inc.1 / secs);
                }
                append(&mut c.history, c.rate, 60);
            }
        }
        let mut map = HashMap::new();
        u.flows.clear();
        for line in file("/proc/net/nf_conntrack").lines().take(2048) {
            let Some((id, mut flow, total)) = parse_flow(line) else {
                continue;
            };
            let (prev, first) = self
                .prev
                .get(&id)
                .copied()
                .unwrap_or((if self.sampled { (0, 0) } else { total }, now));
            let inc = delta(total, prev);
            flow.rate = (inc.0 / secs, inc.1 / secs);
            flow.age = now.saturating_sub(first).max(0) as u64;
            if let Some(host) = d.oc.hostnames.get(&(
                flow.client.clone(),
                flow.host.clone(),
                flow.source_port.clone(),
            )) {
                flow.host = host.clone();
                flow.app = service_name(host, &flow.proto).to_owned();
            }
            if !u.clients.contains_key(&flow.client) {
                flow.client = "Router".into();
            }
            let key = (
                flow.host.clone(),
                flow.proto.clone(),
                flow.app.clone(),
                flow.client.clone(),
            );
            if sum(inc) > 0 && (u.totals.len() < 4096 || u.totals.contains_key(&key)) {
                let p = u.totals.entry(key).or_default();
                *p = plus(*p, inc);
            }
            map.insert(id, (total, first));
            u.flows.push(flow);
        }
        let router = u.clients.entry("Router".to_string()).or_default();
        router.name = "Router".into();
        router.link = "Local traffic".into();
        router.online = u.flows.iter().any(|f| f.client == "Router");
        router.rate = u
            .flows
            .iter()
            .filter(|f| f.client == "Router")
            .map(|f| f.rate)
            .fold((0, 0), plus);
        router.total = u
            .totals
            .iter()
            .filter(|((_, _, _, k), _)| k == "Router")
            .map(|(_, v)| *v)
            .fold((0, 0), plus);
        append(&mut router.history, router.rate, 60);
        self.prev = map;
        self.sampled = true;
        u.flows.sort_by_key(|f| std::cmp::Reverse(sum(f.rate)));
        let dns = ubus("dnsmasq", "metrics", json!({}));
        u.dns_totals = [
            "dns_queries_forwarded",
            "dns_local_answered",
            "dns_unanswered",
        ]
        .map(|k| number(&dns[k]).unwrap_or_default().max(0) as u64);
        let queries = u.dns_totals[0] + u.dns_totals[1];
        append(
            &mut u.dns,
            queries.saturating_sub(self.queries.replace(queries).unwrap_or(queries)),
            20,
        );
    }
}
impl Usage {
    pub fn client(&self, key: &str) -> String {
        self.clients
            .get(key)
            .map_or_else(|| key.to_owned(), |c| c.name.clone())
    }
    pub fn period(&self, start: u32) -> (String, u64) {
        let Ok(date) = chrono::NaiveDate::parse_from_str(&self.today_key, "%Y-%m-%d") else {
            return ("--".into(), self.today);
        };
        use chrono::Datelike;
        let mut first = date.with_day(start.clamp(1, 28)).unwrap();
        if first > date {
            first = first.checked_sub_months(chrono::Months::new(1)).unwrap();
        }
        let used = self
            .daily
            .range(first.to_string()..=self.today_key.clone())
            .map(|(_, n)| n)
            .sum();
        (first.format("%d.%m").to_string(), used)
    }
}

fn service_name<'a>(host: &str, fallback: &'a str) -> &'a str {
    let h = host.trim_end_matches('.').to_lowercase();
    for (suffix, app) in [
        ("youtube.com", "YouTube"),
        ("googlevideo.com", "YouTube"),
        ("netflix.com", "Netflix"),
        ("nflxvideo.net", "Netflix"),
        ("instagram.com", "Instagram"),
        ("cdninstagram.com", "Instagram"),
        ("chatgpt.com", "ChatGPT"),
        ("openai.com", "ChatGPT"),
        ("github.com", "GitHub"),
        ("githubusercontent.com", "GitHub"),
        ("whatsapp.com", "WhatsApp"),
        ("telegram.org", "Telegram"),
        ("apple.com", "Apple"),
        ("icloud.com", "iCloud"),
        ("spotify.com", "Spotify"),
        ("cloudflare.com", "Cloudflare"),
    ] {
        if h == suffix
            || h.strip_suffix(suffix)
                .is_some_and(|head| head.ends_with('.'))
        {
            return app;
        }
    }
    fallback
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn source_and_response_counters_stay_in_their_directions() {
        let sample="ipv4 2 tcp 6 123 ESTABLISHED src=192.0.2.4 dst=203.0.113.35 sport=12345 dport=443 packets=9 bytes=1024 src=203.0.113.35 dst=192.0.2.4 sport=443 dport=12345 packets=16 bytes=4000";
        let (_, f, count) = parse_flow(sample).unwrap();
        assert_eq!(f.host, "203.0.113.35");
        assert_eq!(f.client, "192.0.2.4");
        assert_eq!(f.proto, "HTTPS");
        assert_eq!(count, (4000, 1024));
        assert_eq!(delta((0, 1200), count), (0, 176));
        assert!(parse_flow("invalid").is_none());
    }
    #[test]
    fn traffic_period_can_cross_the_year_boundary() {
        let mut u = Usage {
            today_key: "2027-01-04".into(),
            ..Usage::default()
        };
        for (day, n) in [("2026-12-27", 9), ("2026-12-28", 10), ("2027-01-02", 22)] {
            u.daily.insert(day.into(), n);
        }
        assert_eq!(u.period(28), ("28.12".into(), 32));
        assert_eq!(u.period(1), ("01.01".into(), 22));
    }
    #[test]
    fn service_labels_require_a_hostname_boundary() {
        assert_eq!(service_name("api.github.com.", "TLS"), "GitHub");
        assert_eq!(service_name("notgithub.com", "TLS"), "TLS");
    }
}
