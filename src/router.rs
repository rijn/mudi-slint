// All subprocesses run outside the paint/input loop. Nothing here interpolates a shell command.
use crate::model::*;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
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
fn uci(k: &str) -> String {
    read(&["uci", "-q", "get", k])
}
fn ubus(obj: &str, method: &str, params: Value) -> Value {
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
fn cell() -> Cell {
    let slot = slot();
    let mut c = Cell {
        slot,
        ..Cell::default()
    };
    c.airplane = lua("system", "get_airplane_mode", &json!({}))
        .ok()
        .and_then(|v| v["enable"].as_bool());
    if !matches!(slot, 1 | 2) {
        return c;
    }
    if let Some(id) = sim_id(slot) {
        c.roaming = ubus("cellular.sim", "get_config", json!({"iccid":id}))["roaming"].as_bool();
    }
    let sims = ubus("cellular.sim", "status", json!({"bus":"cpu"}));
    let s = for_slot(&sims["sims"], slot);
    c.carrier = string(&s["carrier"]);
    if c.carrier.is_empty() {
        c.carrier = string(&s["name"]);
    }
    let q = json!({"bus":"cpu","slot":slot});
    c.read_signal(&ubus("cellular.network", "cell_info", q.clone()));
    let net = ubus("cellular.network", "status", q);
    c.usage =
        number(&for_slot(&net["networks"], slot)["traffic_total"]).and_then(|n| n.try_into().ok());
    c.data = ubus("network.interface.modem_cpu", "status", json!({}))["up"].as_bool();
    c
}
fn wifi() -> Wifi {
    let mut w = Wifi::default();
    let v = ubus("repeater", "status", json!({}));
    if v["state_s"] == "connected" {
        w.repeater = string(&v["ssid"]);
        w.ip = string(&v["ipv4"]["ip"]);
    }
    for (i, (iface, _)) in BANDS.iter().enumerate() {
        w.radio[i] = match uci(&format!("wireless.{iface}.disabled")).as_str() {
            "1" => Some(false),
            "0" => Some(true),
            _ => None,
        };
    }
    w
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
fn sim_id(slot: i64) -> Option<String> {
    let data = ubus("cellular.sim", "info", json!({"bus":"cpu"}));
    let id = string(&for_slot(&data["sims"], slot)["iccid"]);
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_digit() || b == b'F')).then_some(id)
}
fn wg() -> Wireguard {
    let v = parse(&run(&["lua", "-"], include_str!("peers.lua"), 4).unwrap_or_default());
    let policy = &v["policy"];
    let mut w = Wireguard {
        rule: string(&policy["id"]),
        ..Wireguard::default()
    };
    for p in list(&v["peers"]) {
        let id = string(&p["id"]);
        if !id.is_empty() && id.bytes().all(|c| c.is_ascii_digit()) {
            w.peers.push((id, string(&p["name"])));
        }
    }
    if policy["enabled"] == true {
        w.selected = string(&policy["current"]);
        if let Some(via) = policy["via"].as_str() {
            w.online = ubus(&format!("network.interface.{via}"), "status", json!({}))["up"] == true;
        }
    }
    w
}
fn set_wg(peer: &str) -> Outcome<&'static str> {
    let w = wg();
    if w.rule.is_empty()
        || !w
            .rule
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
        || uci(&format!("route_policy.{}.via_type", w.rule)) != "wireguard"
    {
        return Err("Check VPN policy in web UI");
    }
    if !run(&["uci", "changes", "route_policy"], "", 4)?.is_empty() {
        return Err("Save pending policies first");
    }
    let mut params = vec![("enabled", if peer.is_empty() { "0" } else { "1" })];
    let group;
    if !peer.is_empty() {
        if !w.peers.iter().any(|(id, _)| id == peer) {
            return Err("Peer unavailable");
        }
        group = uci(&format!("wireguard.peer_{peer}.group_id"));
        if group.is_empty() || !group.bytes().all(|c| c.is_ascii_digit()) {
            return Err("Invalid peer group");
        }
        params.extend([("group_id", group.as_str()), ("peer_id", peer)]);
    }
    for (key, val) in params {
        run(
            &[
                "uci",
                "set",
                &format!("route_policy.{}.{key}={val}", w.rule),
            ],
            "",
            4,
        )?;
    }
    run(&["uci", "commit", "route_policy"], "", 5)?;
    run(&["/etc/init.d/vpn-client", "restart"], "", 45)?;
    Ok("VPN policy applied")
}

pub fn apply(c: Change) -> Outcome<&'static str> {
    match c {
        Change::Advertise(_) | Change::UseExit(_) => set_tail(&c),
        Change::Radio(i, on) => {
            let iface = BANDS.get(i).ok_or("Unknown radio")?.0;
            if uci(&format!("wireless.{iface}")) != "wifi-iface" {
                return Err("Unknown access point");
            }
            lua(
                "wifi",
                "set_config",
                &json!({"init":true,"iface_name":iface,"enabled":on}),
            )?;
            Ok("Wi-Fi change requested")
        }
        Change::Airplane(on) => {
            lua("system", "set_airplane_mode", &json!({"enable":on}))?;
            Ok("Airplane mode requested")
        }
        Change::Vpn(id, _) => set_wg(&id),
        Change::Roam(sim, on) => {
            if slot() != sim {
                return Err("SIM changed. Try again.");
            }
            let id = sim_id(sim).ok_or("SIM unavailable")?;
            let args = json!({"bus":"cpu","slot":sim,"iccid":id});
            let mut cfg = modem("get_sim_config", args.clone())?;
            if !cfg["roaming"].is_boolean() {
                return Err("Incomplete SIM settings");
            }
            for key in ["bus", "slot", "iccid"] {
                cfg[key] = args[key].clone();
            }
            cfg["roaming"] = json!(on);
            if sim_id(sim).as_ref() != Some(&id) {
                return Err("SIM changed. Try again.");
            }
            modem("set_sim_config", cfg)?;
            if ubus("network.interface.modem_cpu", "status", json!({}))["up"] == true {
                modem("set_connect", json!({"bus":"cpu","slot":sim}))?;
            }
            Ok("Roaming setting requested")
        }
        Change::Data(sim, on) => {
            if slot() != sim {
                return Err("SIM changed. Try again.");
            }
            modem(
                if on { "set_connect" } else { "disconnect" },
                json!({"bus":"cpu","slot":sim}),
            )?;
            Ok("Data change requested")
        }
        Change::Sim(n) if matches!(n, 1 | 2) => {
            let body = json!({"bus":"cpu","slot_priority":[n,3-n]});
            let v = run(
                &[
                    "ubus",
                    "call",
                    "cellular.modem",
                    "set_slot_priority_config",
                    &body.to_string(),
                ],
                "",
                15,
            )?;
            if !v.is_empty() && !rpc_ok(&parse(&v)) {
                return Err("Check SIM settings");
            }
            Ok("SIM priority requested")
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
    phone.sms_ok = inbox.is_array();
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
pub fn collect(d: &mut Data, phone_page: bool) {
    d.cell = cell();
    d.wifi = wifi();
    d.wg = wg();
    d.ts = tail();
    d.oc = clash();
    if phone_page {
        messages(&mut d.phone);
    }
    d.battery = None;
    d.plugged = false;
    if let Ok(entries) = fs::read_dir("/sys/class/power_supply") {
        for f in entries.flatten() {
            let get = |k: &str| file(&format!("{}/{k}", f.path().display()));
            match get("type").as_str() {
                "Battery" if get("present") != "0" => {
                    d.battery = get("capacity").parse::<i32>().ok().map(|v| v.clamp(0, 100))
                }
                "USB" | "Mains" if get("online") == "1" => d.plugged = true,
                _ => (),
            }
        }
    }
}
#[derive(Default)]
pub struct Sampler {
    cpu: Option<(u64, u64)>,
    net: Option<(Instant, u64, u64)>,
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
        if let Some((rx, tx)) = counter("rx").zip(counter("tx")) {
            let now = Instant::now();
            if let Some((then, a, b)) = self.net.replace((now, rx, tx)) {
                let dt = now.duration_since(then).as_secs_f64().max(0.01);
                m.record(
                    (rx.saturating_sub(a) as f64 / dt) as u64,
                    (tx.saturating_sub(b) as f64 / dt) as u64,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
