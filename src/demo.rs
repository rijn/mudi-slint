// Deliberately separate from router data. PNG export only uses this fixture.
use crate::{model::*, screens::Page, topology::Uplink};
pub fn data() -> Data {
    let mut d = Data {
        clock: "15:07".into(),
        date: "Saturday, November 21.".into(),
        clients: 3,
        firmware: "4.10.4".into(),
        power: PowerStatus { battery_present: true, percent: Some(92), charging: true, plugged: true },
        wifi: Wifi { repeater: "Loft".into(), portal: false },
        topology: crate::topology::Topology::parse(
            &serde_json::json!({"mode":"failover","role":"wan","link":false,
                "metrics":{"wan":10,"wwan":20,"tethering":30,"modem_cpu":40}}),
            "wwan wlan4 38 IDEL force\nonline:true\nmodem_cpu rmnet_data0 27 ACTIVE passive\nonline:true",
            "rmnet_data0",
        ),
        cell: Cell {
            sims: [
                SimSlot { registration: Registration::Registered, esim: false, carrier: "Nimbus".into() },
                SimSlot { registration: Registration::Unregistered, esim: true, carrier: "Coast".into() },
            ],
            slot: 1,
            network: "5G".into(),
            bands: "n78 + B3".into(),
            bars: 3,
            quality: "RSRP -98 · SINR 13".into(),
            usage: Some(14_811_000_000),
            airplane: Some(false),
        },
        ts: Tail {
            state: "Connected".into(),
            node: "mudi-7".into(),
            ip: "100.64.0.7".into(),
            peers: "4 / 6 online".into(),
            running: true,
            advertise: Some(false),
            chosen: "100.64.0.21".into(),
            exit_online: Some(true),
            exits: vec![
                Exit {
                    name: "studio".into(),
                    ip: "100.64.0.21".into(),
                    online: true,
                },
                Exit {
                    name: "west-coast".into(),
                    ip: "100.64.0.22".into(),
                    online: true,
                },
                Exit {
                    name: "office".into(),
                    ip: "100.64.0.25".into(),
                    online: false,
                },
            ],
            ..Tail::default()
        },
        oc: Clash {
            hostnames: Default::default(),
            installed: true,
            running: true,
            busy: false,
            mode: "rule".into(),
            totals: Some((1423000000, 243000000)),
            groups: vec![
                Group {
                    name: "Streaming".into(),
                    now: "Seattle 01".into(),
                    choices: vec![
                        "Seattle 01".into(),
                        "Tokyo 02".into(),
                        "香港 03".into(),
                        "DIRECT".into(),
                    ],
                },
                Group {
                    name: "Work".into(),
                    now: "DIRECT".into(),
                    choices: vec!["DIRECT".into(), "Auto".into()],
                },
            ],
        },
        meter: Meter {
            iface: "rmnet_data0".into(),
            cpu: Some(14),
            ram: "384 / 960 MB".into(),
            temp: Some(46),
            uptime: "2d 03h 48m".into(),
            ..Meter::default()
        },
        ..Data::default()
    };
    for i in 0..180 {
        let a = std::f64::consts::PI * 2. * (i as f64 - 179.) / 90.;
        d.meter
            .record(((6. + 3.2 * a.sin()) * 125_000.) as u64, 29250);
    }
    d.meter.samples.pop_back();
    d.meter.record(750_000, 29_250);
    d.usage.today = 1_395_000_000;
    d.usage.today_key = "2026-11-21".into();
    for (i, n) in [
        12, 3, 2, 5, 8, 10, 5, 2, 3, 7, 13, 5, 6, 9, 12, 9, 1, 3, 4, 8,
    ]
    .iter()
    .enumerate()
    {
        d.usage
            .daily
            .insert(format!("2026-11-{:02}", i + 1), n * 105_850_000);
    }
    d.usage
        .daily
        .insert(d.usage.today_key.clone(), d.usage.today);
    for (i, (name, down, up)) in [
        ("phone", 537500, 11125),
        ("laptop", 147000, 17000),
        ("tablet", 74000, 1100),
        ("Router", 4600, 150),
    ]
    .into_iter()
    .enumerate()
    {
        d.usage.clients.insert(
            name.into(),
            crate::traffic::Client {
                name: name.into(),
                link: "Wi-Fi 5 GHz".into(),
                rate: (down, up),
                online: true,
                total: (10381000, 0),
                history: d
                    .meter
                    .samples
                    .iter()
                    .step_by(3)
                    .map(|(d, u)| (*d / (1 + i as u64), *u))
                    .collect(),
            },
        );
    }
    for (i, (host, app, device, down)) in [
        ("media.example", "YouTube", "phone", 537500),
        ("video.example", "Netflix", "laptop", 123250),
        ("social.example", "Instagram", "tablet", 42625),
        ("ai.example", "ChatGPT", "laptop", 15900),
        ("code.example", "GitHub", "phone", 13625),
        ("mail.example", "IMAPS", "phone", 3400),
    ]
    .into_iter()
    .enumerate()
    {
        d.usage.flows.push(crate::traffic::Flow {
            source_port: String::new(),
            host: host.into(),
            client: device.into(),
            app: app.into(),
            proto: if i == 0 { "QUIC" } else { "HTTPS" }.into(),
            transport: if i == 0 { "UDP" } else { "TCP" }.into(),
            rate: (down, 0),
            age: i as u64,
        });
    }
    d.phone.state = "registered".into();
    d.phone.sms_ok = true;
    d.phone.unread = 3;
    for (i, name) in [
        "Parcel Center",
        "Bistro Lumen",
        "+1 202 555 0100",
        "Bank",
        "Operator",
    ]
    .iter()
    .enumerate()
    {
        let stamp = 1795285080 - 2570 * i as i64;
        let item = Entry {
            stamp,
            who: name.to_string(),
            body: [
                "Your delivery is on the way.",
                "Your table for two tonight at 19:30 is confirmed. Reply C to cancel.",
                "See you at the station.",
                "Card payment approved.",
                "Your data plan is active.",
            ][i]
                .into(),
            label: "Modem".into(),
        };
        d.phone.records.push(Sms {
            item,
            id: i.to_string(),
            unread: i < 3,
            sent: false,
        });
        d.phone.missed.push(Entry {
            stamp,
            who: format!("+1 202 555 01{i}0"),
            label: ["Incoming", "Missed", "Outgoing", "Incoming", "Missed"][i].into(),
            body: String::new(),
        });
    }
    d
}
pub fn prepare(n: &mut crate::screens::Nav, name: &str) {
    n.cap = 50;
    n.lang = if name == "settings-ru" { 2 } else { 0 };
    n.offset = if name == "settings-about" {
        i32::MAX
    } else {
        0
    };
    n.nets = [
        "Harbor Loft",
        "Bistro Lumen Guest",
        "Nimbus-5G-82A",
        "Library access",
        "Studio",
    ]
    .iter()
    .enumerate()
    .map(|(i, k)| Network {
        ssid: k.to_string(),
        band: if i < 2 { "2.4 + 5" } else { "5" }.into(),
        saved: i == 0,
        encrypted: i != 1,
        enterprise: false,
    })
    .collect();
    if name == "keyboard" {
        n.field = "sample123".into();
        n.visible = true;
    }
    if name == "passcode" {
        n.field = "00".into();
    }
}
pub fn screens(d: &Data) -> Vec<(&'static str, Page)> {
    use Page::*;
    vec![
        ("home", Home),
        ("network", Sim),
        ("priority", Priority),
        ("wired", Line(Uplink::Wired)),
        ("wireless", Line(Uplink::Wifi)),
        ("cellular", Line(Uplink::Mobile)),
        ("router", Router),
        ("traffic", Monitor),
        ("mobile", Mobile),
        ("devices", Devices),
        ("device", Device("phone".into())),
        ("services", Services),
        ("hosts", Hosts),
        ("connections", Connections),
        ("dns", Dns),
        ("protocols", Protocols),
        ("limits", Limits),
        ("settings", Settings),
        ("settings-about", Settings),
        ("settings-ru", Settings),
        ("sms", Sms),
        ("message", Message(d.phone.records[1].clone())),
        ("lock", Lock),
        ("passcode", Pin),
        ("wifi", Wifi),
        ("keyboard", Keyboard("Bistro Lumen".into())),
        ("power", Power),
        ("notification", Notification),
        ("openclash", Clash),
        ("tailscale", Tail),
        ("calls", Phone),
        ("exits", Exits),
        ("groups", Groups),
        ("nodes", Nodes("Streaming".into())),
        ("confirm", Confirm(Change::UseExit("100.64.0.22".into()))),
    ]
}
