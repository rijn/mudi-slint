// All subprocesses run outside the paint/input loop. Nothing here interpolates a shell command.
use crate::model::*;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    os::unix::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

type Outcome<T> = Result<T, &'static str>;
const OC: &str = "/etc/init.d/openclash";
const TIMEOUT: &str = "Command failed or timed out";
pub fn file(path: &str) -> String {
    fs::read_to_string(path).unwrap_or_default().trim().into()
}
fn exists(p: &str) -> bool {
    Path::new(p).exists()
}
fn run(args: &[&str], input: &str, timeout: u32) -> Outcome<String> {
    let mut cmd = Command::new("timeout");
    cmd.arg(timeout.to_string())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if args.first() == Some(&"/www/cgi-bin/glc") {
        cmd.env("REQUEST_METHOD", "POST")
            .env("REQUEST_URI", "/rpc")
            .env("CONTENT_TYPE", "application/json")
            .env("CONTENT_LENGTH", input.len().to_string());
    }
    let mut child = cmd.spawn().map_err(|_| "Tool unavailable")?;
    let result = child.stdin.take().unwrap().write_all(input.as_bytes());
    let out = child.wait_with_output().map_err(|_| TIMEOUT)?;
    if !out.status.success() || result.is_err() {
        return Err(TIMEOUT);
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().into())
}
fn read(args: &[&str]) -> String {
    run(args, "", 4).unwrap_or_default()
}
fn parse(s: &str) -> Value {
    serde_json::from_str(s).unwrap_or_default()
}
pub(crate) fn uci(k: &str) -> String {
    read(&["uci", "-q", "get", k])
}
pub(crate) fn ubus(obj: &str, method: &str, params: Value) -> Value {
    parse(&read(&["ubus", "call", obj, method, &params.to_string()]))
}
fn rpc_ok(v: &Value) -> bool {
    v.is_object()
        && (v["err_code"].is_null() || number(&v["err_code"]) == Some(0))
        && string(&v["err_msg"]).is_empty()
}
fn lua(module: &str, method: &str, args: &Value) -> Outcome<Value> {
    let out = run(
        &[
            "lua",
            "-",
            &format!("/usr/lib/oui-httpd/rpc/{module}"),
            method,
            &args.to_string(),
        ],
        include_str!("gl.lua"),
        if method == "get_config" { 6 } else { 80 },
    )?;
    let v = parse(out.lines().last().unwrap_or_default());
    if rpc_ok(&v) {
        Ok(v)
    } else {
        Err("Firmware rejected change")
    }
}
fn slot() -> i64 {
    number(&ubus("cellular.modem", "status", json!({"bus":"cpu"}))["current_sim_slot"])
        .unwrap_or_default()
}
fn for_slot(items: &Value, slot: i64) -> &Value {
    list(items)
        .iter()
        .find(|s| number(&s["slot"]) == Some(slot))
        .unwrap_or(&Value::Null)
}
fn sim_slots(sims: &Value, airplane: Option<bool>) -> [SimSlot; 2] {
    [1, 2].map(|slot| SimSlot::parse(for_slot(&sims["sims"], slot), airplane))
}
fn cell() -> Cell {
    let slot = slot();
    let mut c = Cell {
        slot,
        ..Cell::default()
    };
    c.airplane = lua("system", "get_airplane_mode", &json!({}))
        .ok()
        .and_then(|v| v["enable"].as_bool());
    let sims = ubus("cellular.sim", "status", json!({"bus":"cpu"}));
    c.sims = sim_slots(&sims, c.airplane);
    if c.selected().is_none() {
        return c;
    }
    let q = json!({"bus":"cpu","slot":slot});
    c.read_signal(&ubus("cellular.network", "cell_info", q.clone()));
    let net = ubus("cellular.network", "status", q);
    c.usage =
        number(&for_slot(&net["networks"], slot)["traffic_total"]).and_then(|n| n.try_into().ok());
    let raw = ubus("cellular.collect", "get_traffic", json!({"bus":"cpu"}));
    let totals = list(&raw["traffic"])
        .iter()
        .filter(|v| number(&v["slot"]) == Some(slot))
        .filter_map(|v| number(&v["traffic_total"]).and_then(|n| u64::try_from(n).ok()))
        .collect::<Vec<_>>();
    if !totals.is_empty() {
        c.usage = Some(totals.iter().sum());
    }
    c
}
fn wifi() -> Wifi {
    let v = ubus("repeater", "status", json!({}));
    Wifi {
        portal: v["portal"] == true,
        repeater: if v["state_s"] == "connected" {
            string(&v["ssid"])
        } else {
            String::new()
        },
    }
}
fn tail() -> Tail {
    let mut t = Tail::parse(&parse(&read(&["tailscale", "status", "--json"])));
    t.advertise = match uci("tailscale.settings.run_exit_node").as_str() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    };
    t.forced = uci("ts-fix.settings.advertise_exit_node") == "1";
    if t.chosen.is_empty() {
        t.chosen = uci("tailscale.settings.exit_node_ip");
    }
    t
}
fn tail_config(cfg: &Value, t: &Tail, c: &Change) -> Outcome<Value> {
    let mut next = json!({});
    for key in [
        "enabled",
        "lan_enabled",
        "wan_enabled",
        "masq",
        "run_exit_node",
    ] {
        if !cfg[key].is_boolean() {
            return Err("Incomplete Tailscale settings");
        }
        next[key] = cfg[key].clone();
    }
    let ip = string(&cfg["exit_node_ip"]);
    next["exit_node_ip"] = json!(ip);
    let ready = cfg["enabled"] == true && t.running;
    match c {
        Change::UseExit(ip) => {
            if !ip.is_empty() {
                if cfg["run_exit_node"] == true || t.forced || t.advertise != Some(false) {
                    return Err("Stop advertising first");
                }
                if !ready || !t.exits.iter().any(|e| e.ip == *ip && e.online) {
                    return Err("Exit node unavailable");
                }
            }
            next["exit_node_ip"] = json!(ip);
        }
        Change::Advertise(on) => {
            if *on && (!ready || !ip.is_empty() || !t.chosen.is_empty()) {
                return Err("Connect and clear exit first");
            }
            if t.forced && !*on {
                return Err("Managed by ts-fix");
            }
            next["run_exit_node"] = json!(on);
        }
        _ => return Err("Invalid action"),
    }
    Ok(next)
}
fn set_tail(c: &Change) -> Outcome<&'static str> {
    let cfg = lua("tailscale", "get_config", &json!({}))?;
    let params = tail_config(&cfg, &tail(), c)?;
    lua("tailscale", "set_config", &params)?;
    let saved = match c {
        Change::UseExit(ip) => uci("tailscale.settings.exit_node_ip") == *ip,
        Change::Advertise(on) => {
            uci("tailscale.settings.run_exit_node") == if *on { "1" } else { "0" }
        }
        _ => false,
    };
    if saved {
        Ok("Saved. Check Tailscale status.")
    } else {
        Err("Could not verify settings")
    }
}

struct Controller {
    port: u16,
    header: String,
}
impl Controller {
    fn new() -> Outcome<Self> {
        let port = uci("openclash.config.cn_port");
        let port = if port.is_empty() {
            9090
        } else {
            port.parse::<u16>().map_err(|_| "Invalid controller port")?
        };
        let secret = uci("openclash.config.dashboard_password");
        if secret.chars().any(char::is_control) {
            return Err("Invalid API secret");
        }
        let header = if secret.is_empty() {
            String::new()
        } else {
            format!("Authorization: Bearer {secret}\n")
        };
        Ok(Self { port, header })
    }
    fn api(&self, method: &str, path: &str, body: Option<Value>) -> Outcome<Value> {
        let url = format!("http://127.0.0.1:{}{path}", self.port);
        let mut args = vec![
            "curl",
            "-q",
            "--noproxy",
            "*",
            "-fsS",
            "--max-time",
            "3",
            "--path-as-is",
            "-X",
            method,
            "-H",
            "@-",
        ];
        let data = body.map(|b| b.to_string());
        if let Some(s) = &data {
            args.extend(["-H", "Content-Type: application/json", "--data-binary", s]);
        }
        args.push(&url);
        let out = run(&args, &self.header, 5).map_err(|_| "Controller unavailable")?;
        if out.is_empty() {
            Ok(Value::Null)
        } else {
            serde_json::from_str(&out).map_err(|_| "Invalid controller reply")
        }
    }
    fn groups(&self) -> Outcome<Vec<Group>> {
        Ok(Clash::parse_groups(&self.api("GET", "/proxies", None)?))
    }
}
fn segment(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn clash() -> Clash {
    if !exists(OC) {
        return Clash::default();
    }
    let mut o = Clash {
        installed: true,
        running: !read(&["pidof", "clash"]).is_empty(),
        busy: !read(&["pgrep", "-f", "[/]etc/init.d/openclash"]).is_empty(),
        mode: uci("openclash.config.proxy_mode"),
        ..Clash::default()
    };
    if o.running {
        if let Ok(api) = Controller::new() {
            o.groups = api.groups().unwrap_or_default();
            if let Ok(v) = api.api("GET", "/connections", None) {
                o.totals = v["downloadTotal"].as_u64().zip(v["uploadTotal"].as_u64());
                // Use only names already resolved for the matching local connection.
                for connection in list(&v["connections"]).iter().take(2048) {
                    let m = &connection["metadata"];
                    let host = string(&m["host"]);
                    if host.is_empty() || host.len() > 253 {
                        continue;
                    }
                    let key = (
                        string(&m["sourceIP"]),
                        string(&m["destinationIP"]),
                        number(&m["sourcePort"]).unwrap_or_default().to_string(),
                    );
                    o.hostnames.insert(key, host);
                }
            }
        }
    }
    o
}
fn configure_oc(key: &str, val: &str, service: Option<&str>) -> Outcome<&'static str> {
    if !run(&["uci", "changes", "openclash"], "", 3)?.is_empty() {
        return Err("Save pending LuCI changes first");
    }
    run(
        &["uci", "set", &format!("openclash.config.{key}={val}")],
        "",
        4,
    )?;
    run(&["uci", "commit", "openclash"], "", 6)?;
    if let Some(s) = service {
        run(&[OC, s], "", 120)?;
    }
    Ok("Saved. Check OpenClash status.")
}
fn apply_oc(c: &Change) -> Outcome<&'static str> {
    if !exists(OC) {
        return Err("OpenClash not installed");
    }
    if !read(&["pgrep", "-f", "[/]etc/init.d/openclash"]).is_empty() {
        return Err("OpenClash is busy");
    }
    match c {
        Change::Clash(on) => configure_oc(
            "enable",
            if *on { "1" } else { "0" },
            Some(if *on { "start" } else { "stop" }),
        ),
        Change::Mode(m) if matches!(*m, "global" | "rule" | "direct") => configure_oc(
            "proxy_mode",
            m,
            (uci("openclash.config.enable") == "1").then_some("restart"),
        ),
        Change::Select(g, n) => {
            let api = Controller::new()?;
            if !api
                .groups()?
                .iter()
                .any(|v| v.name == *g && v.choices.contains(n))
            {
                return Err("Node no longer available");
            }
            api.api(
                "PUT",
                &format!("/proxies/{}", segment(g)),
                Some(json!({"name":n})),
            )?;
            if !api.groups()?.iter().any(|v| v.name == *g && v.now == *n) {
                return Err("Could not verify node");
            }
            Ok("Proxy updated")
        }
        Change::Update => {
            run(&["/usr/share/openclash/openclash.sh"], "", 180)?;
            Ok("Subscription task finished")
        }
        Change::Flush => {
            let api = Controller::new()?;
            for p in ["/cache/fakeip/flush", "/cache/dns/flush"] {
                api.api("POST", p, None)?;
            }
            Ok("DNS caches flushed")
        }
        _ => Err("Unsupported action"),
    }
}
fn modem(method: &str, args: Value) -> Outcome<Value> {
    let body = json!({"object":"modem","method":method,"args":args});
    let out = run(&["/www/cgi-bin/glc"], &body.to_string(), 45)?;
    let payload = out.replace("\r\n", "\n");
    let payload = payload
        .split_once("\n\n")
        .map_or(payload.as_str(), |(_, s)| s)
        .trim();
    let Some(rest) = payload.strip_prefix('0') else {
        return Err("Modem rejected change");
    };
    if rest.trim().is_empty() {
        return Ok(json!({}));
    }
    let v = parse(rest.trim());
    if !rpc_ok(&v) {
        return Err("Check modem settings");
    }
    Ok(v)
}
pub fn apply(c: Change) -> Outcome<&'static str> {
    match c {
        Change::Advertise(_) | Change::UseExit(_) => set_tail(&c),
        Change::Airplane(on) => {
            lua("system", "set_airplane_mode", &json!({"enable":on}))?;
            Ok("Airplane mode requested")
        }
        Change::Disconnect => {
            gl("repeater", "disconnect", json!({}))?;
            Ok("Disconnected")
        }
        Change::ReadAll => {
            modem("set_sms", json!({"bus":"cpu","status":6}))?;
            Ok("Messages marked as read")
        }
        Change::Delete(msg) => {
            if msg.id.is_empty() || !modem_sms()?.contains(&msg) {
                return Err("Inbox changed. Open it again.");
            }
            modem("remove_sms", json!({"bus":"cpu","scope":10,"name":msg.id}))?;
            Ok("Message deleted")
        }
        Change::Join(_) => Err("Select a network first"),
        Change::StockUi => {
            // The selector stops this renderer. Give it its own process group
            // and no pipes back to us so it can finish the handoff or roll back.
            let status = Command::new("/usr/sbin/mudi-slint-mode")
                .arg("stock")
                .process_group(0)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map_err(|_| "Screen selector unavailable")?;
            if !status.success() {
                return Err("Could not switch screens");
            }
            Ok("Stock UI active")
        }
        Change::Reboot => {
            run(&["/sbin/reboot"], "", 10)?;
            Ok("Restarting")
        }
        Change::PowerOff => {
            run(&["/sbin/poweroff"], "", 10)?;
            Ok("Powering off")
        }
        _ => apply_oc(&c),
    }
}

fn spool(bytes: &[u8]) -> Option<Entry> {
    let (p, len) = bytes
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|p| (p, 4))
        .or_else(|| bytes.windows(2).position(|w| w == b"\n\n").map(|p| (p, 2)))?;
    let h = std::str::from_utf8(&bytes[..p]).ok()?;
    let field = |k: &str| {
        h.lines()
            .filter_map(|l| l.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case(k))
            .map(|(_, s)| s.trim())
            .unwrap_or("")
    };
    let body = &bytes[p + len..];
    let body = if field("Alphabet").eq_ignore_ascii_case("UCS2") {
        String::from_utf16_lossy(
            &body
                .chunks_exact(2)
                .map(|b| u16::from_be_bytes([b[0], b[1]]))
                .collect::<Vec<_>>(),
        )
    } else {
        String::from_utf8_lossy(body).into_owned()
    };
    let parsed = chrono::NaiveDateTime::parse_from_str(field("Sent"), "%y-%m-%d %H:%M:%S").ok();
    let stamp = parsed
        .map(|t| unsafe {
            let mut tm: libc::tm = std::mem::zeroed();
            let raw = t.and_utc().timestamp();
            libc::gmtime_r(&raw, &mut tm);
            tm.tm_isdst = -1;
            libc::mktime(&mut tm)
        })
        .unwrap_or_default();
    Some(Entry {
        stamp,
        who: field("From").into(),
        label: "Modem".into(),
        body: body.trim().into(),
    })
}
fn messages(phone: &mut Phone) {
    let inbox = parse(&read(&["/usr/sbin/mudi-volte", "sms", "--json"]));
    phone.sms_ok |= inbox.is_array();
    let mut items: Vec<Entry> = list(&inbox)
        .iter()
        .filter_map(|v| Entry::parse(v, true))
        .collect();
    for folder in ["/etc/spool/sms/incoming", "/etc/spool/sms/checked"] {
        let Ok(dir) = fs::read_dir(folder) else {
            continue;
        };
        for f in dir.flatten() {
            if !f.file_type().is_ok_and(|t| t.is_file())
                || !f.metadata().is_ok_and(|m| m.len() < 65536)
            {
                continue;
            }
            if let Some(e) = fs::read(f.path()).ok().and_then(|b| spool(&b)) {
                if !items.iter().any(|a| {
                    a.who.trim_start_matches('+') == e.who.trim_start_matches('+')
                        && a.body.trim() == e.body
                }) {
                    items.push(e);
                }
            }
        }
    }
    items.sort_by_key(|e| std::cmp::Reverse(e.stamp));
    phone.sms = items;
}
pub fn calls(phone: &mut Phone) {
    let raw = file("/var/run/mudi-volte/state.json");
    let v = parse(&raw);
    if v.is_object() || raw.is_empty() {
        phone.observe(&v);
    }
    phone.missed = file("/etc/mudi-volte/missed.jsonl")
        .lines()
        .rev()
        .filter_map(|l| Entry::parse(&parse(l), false))
        .take(100)
        .collect();
}
pub fn sample_sim(d: &mut Data) {
    let which = slot();
    if which != d.cell.slot {
        d.cell.slot = which;
        d.cell.usage = None;
    }
    let raw = ubus("cellular.collect", "get_traffic", json!({"bus":"cpu"}));
    let mut vals = list(&raw["traffic"])
        .iter()
        .filter(|v| number(&v["slot"]) == Some(which))
        .filter_map(|v| number(&v["traffic_total"]).and_then(|n| u64::try_from(n).ok()))
        .peekable();
    if vals.peek().is_some() {
        d.cell.usage = Some(vals.sum());
    }
}
fn topology() -> crate::topology::Topology {
    let raw = run(&["lua", "-"], include_str!("topology.lua"), 3).unwrap_or_default();
    let mut cfg = parse(&raw);
    if !cfg.is_object() {
        cfg = json!({"role": uci("eth_ports_config_map.wan.mode")});
    }
    if cfg["role"] == "wan" {
        match file("/sys/class/net/eth0/carrier").as_str() {
            "0" => cfg["link"] = json!(false),
            "1" => {
                cfg["link"] = json!(true);
                cfg["sleeping"] = json!(false);
                cfg["speed"] = json!(file("/sys/class/net/eth0/speed"));
            }
            _ => {}
        }
    }
    crate::topology::Topology::parse(
        &cfg,
        &file("/proc/gl-kmwan/status"),
        &primary(&file("/proc/net/route")),
    )
}
pub fn collect(d: &mut Data, phone_page: bool) {
    d.cell = cell();
    d.wifi = wifi();
    d.topology = topology();
    let counts = ubus("gl-clients", "status", json!({}));
    d.clients = ["wireless_total", "cable_total", "usbeth_total"]
        .iter()
        .filter_map(|k| number(&counts[*k]))
        .sum::<i64>()
        .max(0) as usize;
    d.firmware = file("/etc/glversion");
    if let Ok(rows) = modem_sms() {
        d.phone.sms_ok = true;
        d.phone.unread = rows.iter().filter(|m| m.unread).count();
        d.phone.records = rows;
    }
    d.ts = tail();
    d.oc = clash();
    if phone_page {
        messages(&mut d.phone);
        for e in &d.phone.sms {
            if !d.phone.records.iter().any(|s| {
                s.item.who.trim_start_matches('+') == e.who.trim_start_matches('+')
                    && s.item.body.trim() == e.body.trim()
            }) {
                d.phone.records.push(Sms {
                    item: e.clone(),
                    ..Sms::default()
                });
            }
        }
        d.phone
            .records
            .sort_by_key(|m| std::cmp::Reverse(m.item.stamp));
    }
    d.power = power_status();
}

// An unpopulated E5800 battery gauge still reports capacity=0. Check
// presence before trusting capacity, independently of the USB supply.
fn read_supply(power: &mut PowerStatus, get: impl Fn(&str) -> String) {
    match get("type").as_str() {
        "Battery" if get("present") != "0" => {
            power.battery_present = true;
            power.percent = get("capacity").parse::<u8>().ok().filter(|v| *v <= 100);
            power.charging |= get("status") == "Charging";
        }
        kind if kind == "Mains" || kind == "USB" || kind.starts_with("USB_") => {
            if get("online") == "1" {
                power.plugged = true;
                power.charging |= get("status") == "Charging";
            }
        }
        _ => (),
    }
}
pub fn power_status() -> PowerStatus {
    let mut power = PowerStatus::default();
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for f in entries.flatten() {
            let path = f.path();
            read_supply(&mut power, |key| file(&format!("{}/{key}", path.display())));
        }
    }
    power.charging &= power.battery_present;
    power
}
#[derive(Default)]
pub struct Sampler {
    cpu: Option<(u64, u64)>,
    net: Option<(Instant, u64, u64)>,
    stats: crate::traffic::Collector,
}
fn numbers(line: &str) -> Vec<u64> {
    line.split_whitespace()
        .filter_map(|s| s.parse().ok())
        .collect()
}
fn primary(route: &str) -> String {
    route
        .lines()
        .filter_map(|l| {
            let words = l.split_whitespace().collect::<Vec<_>>();
            if words.get(1) != Some(&"00000000") {
                return None;
            }
            Some((words.get(6)?.parse::<u64>().ok()?, words[0]))
        })
        .min_by_key(|v| v.0)
        .map(|v| v.1.to_string())
        .unwrap_or_default()
}
impl Sampler {
    pub fn update(&mut self, d: &mut Data) {
        d.clock = local_time(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
            "%H:%M",
        );
        d.date = local_time(now_secs(), "%A, %B %-d.");

        let m = &mut d.meter;
        let stat = numbers(file("/proc/stat").lines().next().unwrap_or_default());
        if stat.len() >= 5 {
            let total = stat.iter().take(8).sum::<u64>();
            let idle = stat[3] + stat[4];
            if let Some((prev, rest)) = self.cpu.replace((total, idle)) {
                let ticks = total.saturating_sub(prev).max(1);
                m.cpu =
                    Some((ticks.saturating_sub(idle.saturating_sub(rest)) * 100 / ticks) as i32);
            }
        }
        let mem = file("/proc/meminfo");
        let kb = |s: &str| {
            mem.lines()
                .find(|l| l.starts_with(s))
                .and_then(|l| numbers(l).first().copied())
        };
        if let Some((total, avail)) = kb("MemTotal:").zip(kb("MemAvailable:")) {
            m.ram = format!(
                "{} / {} MB",
                total.saturating_sub(avail) / 1024,
                total / 1024
            );
        }
        m.temp = file("/sys/class/thermal/thermal_zone15/temp")
            .parse::<i32>()
            .ok()
            .map(|v| v / 1000);
        if let Some(min) = file("/proc/uptime")
            .split('.')
            .next()
            .and_then(|s| s.parse::<u64>().ok())
            .map(|s| s / 60)
        {
            m.uptime = format!("{}d {:02}h {:02}m", min / 1440, min / 60 % 24, min % 60);
        }
        let iface = primary(&file("/proc/net/route"));
        if m.iface != iface {
            self.net = None;
            m.samples.clear();
            m.iface = iface;
        }
        let counter = |k: &str| {
            file(&format!("/sys/class/net/{}/statistics/{k}_bytes", m.iface))
                .parse::<u64>()
                .ok()
        };
        let mut increment = (0, 0);
        if let Some((rx, tx)) = counter("rx").zip(counter("tx")) {
            let now = Instant::now();
            if let Some((then, a, b)) = self.net.replace((now, rx, tx)) {
                increment = (rx.saturating_sub(a), tx.saturating_sub(b));
                let dt = now.duration_since(then).as_secs_f64().max(0.01);
                m.record(
                    (rx.saturating_sub(a) as f64 / dt) as u64,
                    (tx.saturating_sub(b) as f64 / dt) as u64,
                );
            }
        }
        self.stats.tick(d, increment);
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn gl(module: &str, method: &str, args: Value) -> Outcome<Value> {
    let q = json!({"jsonrpc":"2.0","id":1,"method":"call","params":["",module,method,args]});
    let raw = run(
        &[
            "curl",
            "-q",
            "--noproxy",
            "*",
            "-fsS",
            "-m",
            "32",
            "-H",
            "glinet: 1",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "http://127.0.0.1/rpc",
        ],
        &q.to_string(),
        35,
    )?;
    let mut v = parse(&raw);
    if !v["error"].is_null()
        || v["result"].is_null()
        || number(&v["result"]["err_code"]).is_some_and(|n| n != 0)
    {
        return Err("Firmware rejected request");
    }
    Ok(v["result"].take())
}
pub fn scan() -> Outcome<Vec<Network>> {
    let v = gl("repeater", "scan", json!({"refresh":true}))?;
    let mut nets = Vec::<Network>::new();
    let mut rows = list(&v["res"]).to_vec();
    rows.sort_by_key(|v| std::cmp::Reverse(number(&v["signal"])));
    for n in &rows {
        let ssid = string(&n["ssid"]);
        if ssid.is_empty() {
            continue;
        }
        let band = match n["band"].as_str() {
            Some("2g") => "2.4",
            Some("5g") => "5",
            Some("6g") => "6",
            _ => "?",
        };
        let description = string(&n["encryption"]["description"]).to_uppercase();
        let enterprise = description.contains("EAP")
            || description.contains("802.1X")
            || description.contains("ENTERPRISE");
        let encrypted = n["encryption"]["enabled"] == true;
        if let Some(row) = nets
            .iter_mut()
            .find(|p| p.ssid == ssid && p.encrypted == encrypted && p.enterprise == enterprise)
        {
            if !row.band.contains(band) {
                row.band.push_str(" + ");
                row.band.push_str(band);
            }
        } else {
            nets.push(Network {
                ssid,
                band: band.into(),
                saved: n["saved"] == true,
                encrypted,
                enterprise,
            });
        }
    }
    Ok(nets)
}
pub fn join(ssid: String, key: String) -> Outcome<&'static str> {
    let mut body = json!({"ssid":ssid,"remember":true});
    if !key.is_empty() {
        body["key"] = Value::String(key);
    }
    gl("repeater", "connect", body)?;
    Ok("Connection requested")
}
fn modem_sms() -> Outcome<Vec<Sms>> {
    let result = modem("get_sms_list", json!({"bus":"cpu"}))?;
    let mut out = vec![];
    for m in list(&result["list"]) {
        let date = string(&m["date"]);
        let stamp = chrono::NaiveDateTime::parse_from_str(&date, "%y-%m-%d %H:%M:%S")
            .or_else(|_| chrono::NaiveDateTime::parse_from_str(&date, "%Y-%m-%d %H:%M:%S"))
            .map(local_stamp)
            .unwrap_or_default();
        let status = number(&m["status"]).unwrap_or(1);
        let who = string(&m["phone_number"]);
        out.push(Sms {
            item: Entry {
                stamp,
                who: if who.is_empty() { "Hidden".into() } else { who },
                label: "Modem".into(),
                body: string(&m["body"]),
            },
            id: string(&m["name"]),
            unread: status == 0,
            sent: status > 1,
        });
    }
    out.sort_by_key(|m| std::cmp::Reverse(m.item.stamp));
    Ok(out)
}
fn local_stamp(t: chrono::NaiveDateTime) -> i64 {
    // Convert the modem's wall clock in the router's POSIX timezone.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        let raw = t.and_utc().timestamp();
        libc::gmtime_r(&raw, &mut tm);
        tm.tm_isdst = -1;
        libc::mktime(&mut tm)
    }
}

// Let the same RPC as GL Display Management apply firmware defaults.
// On 4.10.4 ENABLE_PASSCODE can be absent even when the PIN is enabled.
// The RPC decodes the quoted UCI string and preserves leading zeroes.
fn display_settings() -> Outcome<Value> {
    lua("screen", "get_config", &json!({})).map_err(|_| "Display settings unavailable")
}
fn display_pin(settings: &Value) -> Outcome<Option<&str>> {
    match settings["enable_passcode"].as_bool() {
        Some(false) => Ok(None),
        Some(true) => settings["passcode"]
            .as_str()
            .filter(|s| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()))
            .map(Some)
            .ok_or("Check display settings"),
        None => Err("Display settings unavailable"),
    }
}
pub fn lock_len() -> Outcome<usize> {
    Ok(display_pin(&display_settings()?)?.map_or(0, str::len))
}
fn verify_pin(settings: &Value, pin: &str) -> Outcome<bool> {
    let code = display_pin(settings)?.ok_or("Tap Cancel to refresh")?;
    Ok(code.len() == pin.len()
        && pin
            .bytes()
            .zip(code.bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0)
}
pub fn unlock(pin: &str) -> Outcome<bool> {
    // Re-read at submission in case the PIN changed while the keypad was open.
    verify_pin(&display_settings()?, pin)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn power_distinguishes_empty_gauge_from_a_discharged_battery() {
        let mut power = PowerStatus::default();
        let supply =
            |p: &mut PowerStatus, values: Value| read_supply(p, |key| string(&values[key]));
        supply(
            &mut power,
            json!({"type":"USB","online":"1","status":"Not charging"}),
        );
        supply(
            &mut power,
            json!({"type":"Battery","present":"0","capacity":"0"}),
        );
        supply(&mut power, json!({"type":"Mains","online":"0"}));
        assert_eq!(
            power,
            PowerStatus {
                plugged: true,
                ..Default::default()
            }
        );
        supply(
            &mut power,
            json!({"type":"Battery","present":"1","capacity":"0"}),
        );
        assert!(power.battery_present && power.plugged && !power.charging);
        assert_eq!(power.percent, Some(0));
    }
    #[test]
    fn battery_presence_survives_missing_capacity_and_usb_charging() {
        let mut power = PowerStatus::default();
        read_supply(&mut power, |k| {
            string(&json!({"type":"Battery","present":"1"})[k])
        });
        assert!(power.battery_present && !power.plugged);
        assert_eq!(power.percent, None);
        read_supply(&mut power, |k| {
            string(&json!({"type":"USB","online":"1","status":"Charging"})[k])
        });
        assert!(power.battery_present && power.plugged && power.charging);
        read_supply(&mut power, |k| {
            string(&json!({"type":"Battery","present":"1","capacity":"72"})[k])
        });
        assert_eq!(power.percent, Some(72));
        assert!(power.charging);
    }
    #[test]
    fn sim_rows_are_keyed_by_slot_and_register_independently() {
        use Registration::*;
        let raw = json!({"sims":[
            {"slot":"2", "status":"6", "type":1, "name":"Blue"},
            {"slot":3, "status":5},
            {"slot":1, "status":6, "type":0, "carrier":"North"}
        ]});
        let mut cell = Cell {
            sims: sim_slots(&raw, Some(false)),
            ..Cell::default()
        };
        assert_eq!(cell.carrier(), "");
        assert!(cell.sims.iter().all(|s| s.registration == Registered));
        assert!(!cell.sims[0].esim);
        assert!(cell.sims[1].esim);
        cell.slot = 1;
        assert_eq!(cell.carrier(), "North");
        cell.slot = 2;
        assert_eq!(cell.carrier(), "Blue");
        cell.sims = sim_slots(
            &json!({"sims":[{"slot":1,"status":0,"carrier":"Stale"}]}),
            None,
        );
        assert_eq!(cell.sims[0].registration, Absent);
        assert_eq!(cell.sims[0].carrier, "");
        assert_eq!(cell.sims[1].registration, Unknown);
        assert_eq!(cell.carrier(), "");
    }
    #[test]
    fn sim_registration_preserves_lock_and_missing_states() {
        use Registration::*;
        for (code, state) in [
            (0, Absent),
            (1, NotReady),
            (2, Registering),
            (3, PinLocked),
            (4, PukLocked),
            (5, Unregistered),
            (6, Registered),
            (9, Unknown),
            (99, Unknown),
        ] {
            let raw = json!({"status":code});
            assert_eq!(SimSlot::parse(&raw, None).registration, state);
            let off = if matches!(code, 2 | 5 | 6) {
                RadioOff
            } else {
                state
            };
            assert_eq!(SimSlot::parse(&raw, Some(true)).registration, off);
        }
    }
    #[test]
    fn stock_screen_pin_preserves_leading_zeroes_and_follows_changes() {
        let mut cfg = json!({"enable_passcode":true, "passcode":"0042"});
        assert_eq!(display_pin(&cfg).unwrap().map(str::len), Some(4));
        assert!(verify_pin(&cfg, "0042").unwrap());
        assert!(!verify_pin(&cfg, "42").unwrap());
        assert!(!verify_pin(&cfg, "0043").unwrap());
        cfg["passcode"] = json!("0850");
        assert!(!verify_pin(&cfg, "0042").unwrap());
        assert!(verify_pin(&cfg, "0850").unwrap());
        cfg["enable_passcode"] = json!(false);
        assert!(display_pin(&cfg).unwrap().is_none());
        assert!(verify_pin(&cfg, "0850").is_err());
    }
    #[test]
    fn stock_screen_only_explicit_disable_can_skip_pin() {
        for cfg in [
            json!({}),
            json!({"passcode":"0042"}),
            json!({"enable_passcode":"false"}),
            json!({"enable_passcode":true}),
            json!({"enable_passcode":true, "passcode": 1234}),
            json!({"enable_passcode":true, "passcode":"****"}),
            json!({"enable_passcode":true, "passcode":"001"}),
            json!({"enable_passcode":true, "passcode":""}),
        ] {
            assert!(display_pin(&cfg).is_err());
            assert!(verify_pin(&cfg, "").is_err());
        }
        assert!(display_pin(&json!({"enable_passcode":false}))
            .unwrap()
            .is_none());
    }
    #[test]
    fn parse_tailscale_and_keep_other_flags() {
        let d = json!({"BackendState":"Running","Self":{"Online":true,"TailscaleIPs":["::1","100.64.0.7"]},
           "Peer":{"a":{"ID":"exit","Online":true,"ExitNodeOption":true,"DNSName":"studio.example.","TailscaleIPs":["100.64.0.11/32"]},
                   "b":{"Online":false,"HostName":"office","ExitNodeOption":true,"TailscaleIPs":["100.64.0.12"]}},
           "ExitNodeStatus":{"ID":"exit"}});
        let mut t = Tail::parse(&d);
        t.advertise = Some(false);
        assert_eq!(t.ip, "100.64.0.7");
        assert_eq!(t.selected(), "studio");
        assert_eq!(t.peers, "1 / 2 online");
        let cfg = json!({"enabled":true,"lan_enabled":true,"wan_enabled":false,"masq":false,"run_exit_node":false});
        let use_exit = Change::UseExit("100.64.0.11".into());
        let next = tail_config(&cfg, &t, &use_exit).unwrap();
        for (k, v) in cfg.as_object().unwrap() {
            assert_eq!(next[k], *v);
        }
        assert_eq!(next["exit_node_ip"], "100.64.0.11");
        assert!(tail_config(&cfg, &t, &Change::UseExit("100.64.0.12".into())).is_err());
        assert!(tail_config(&cfg, &t, &Change::Advertise(true)).is_err());
        t.forced = true;
        assert!(tail_config(&cfg, &t, &use_exit).is_err());
        assert!(tail_config(&cfg, &t, &Change::UseExit(String::new())).is_ok());
        assert!(tail_config(&json!({}), &t, &use_exit).is_err());
    }
    #[test]
    fn only_manual_groups_can_be_changed() {
        let groups = Clash::parse_groups(
            &json!({"proxies":{"A/B":{"type":"Selector","now":"Seattle","all":["Seattle","DIRECT"]},
            "automatic":{"type":"URLTest","all":["xyz"]},"node":{"type":"Direct"}}}),
        );
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].name, "A/B");
        assert_eq!(groups[0].choices.len(), 2);
        assert_eq!(segment("A/B ?#%"), "A%2FB%20%3F%23%25");
        assert_eq!(segment("港"), "%E6%B8%AF");
        assert_eq!(segment(".."), "%2E%2E");
    }
    #[test]
    fn spool_and_ims_support_chinese() {
        let m = spool(
            b"From: 100\r\nAlphabet: UCS2\r\nSent: 26-01-01 02:10:11\r\n\r\n\x4f\x60\x59\x7d",
        )
        .unwrap();
        assert_eq!(m.body, "你好");
        assert_ne!(m.stamp, 0);
        assert!(Entry::parse(&json!({"time":"bogus","text":"ignored"}), true).is_none());
        let ims = Entry::parse(
            &json!({"from":"100","time":"2026-01-01T00:00:00Z","via":"ims","text":"你好"}),
            true,
        )
        .unwrap();
        assert_eq!(ims.body, m.body);
    }
    #[test]
    fn route_metric_beats_file_order() {
        let raw =
            "rmnet_data0 00000000 0 3 0 0 40\nwlan4 00000000 0 3 0 0 20\neth0 00FFFF00 0 0 0 0 0";
        assert_eq!(primary(raw), "wlan4");
    }
}
