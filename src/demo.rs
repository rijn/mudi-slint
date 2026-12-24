// Deliberately separate from router data. PNG export only uses this fixture.
use crate::{model::*, screens::Page};
pub fn data() -> Data {
    let mut d = Data {
        clock: "10:24".into(),
        battery: Some(86),
        plugged: true,
        cell: Cell {
            slot: 1,
            carrier: "Northstar".into(),
            network: "5G".into(),
            bands: "n41 + B2".into(),
            bars: 3,
            quality: "-92 / 18 dB".into(),
            usage: Some(4_823_124_050),
            data: Some(true),
            airplane: Some(false),
            roaming: Some(false),
        },
        wg: Wireguard {
            rule: "example".into(),
            peers: vec![("1".into(), "Office".into())],
            ..Wireguard::default()
        },
        wifi: Wifi {
            repeater: "Studio Wi-Fi".into(),
            ip: "192.0.2.18".into(),
            radio: [Some(true), Some(true), Some(false)],
        },
        ts: Tail {
            state: "Connected".into(),
            node: "mudi-7".into(),
            ip: "100.64.0.7".into(),
            peers: "4 / 6 online".into(),
            running: true,
            advertise: Some(false),
            chosen: "100.64.0.21".into(),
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
    for i in 0..34 {
        let a = i as f64;
        d.meter.record(
            ((2.3 + (a / 3.0).sin() + 0.7 * (a / 1.4).sin()) * 1_200_000.) as u64,
            ((1.5 + (a / 1.7).cos()) * 178_000.) as u64,
        );
    }
    d.phone.state = "registered".into();
    d.phone.sms_ok = true;
    for (n, label) in ["Incoming", "Missed", "Outgoing", "Incoming"]
        .iter()
        .enumerate()
    {
        let e = Entry {
            stamp: 1765812000 - 2540 * n as i64,
            who: format!("+1 202 555 01{n}0"),
            label: label.to_string(),
            body: String::new(),
        };
        d.phone.missed.push(e.clone());
        d.phone.sms.push(Entry{label:"IMS".into(),body:"Welcome to the network. Your mobile data plan is active.\n\n测试短信 · 你好，世界。".into(),..e});
    }
    d
}
pub fn screens(d: &Data) -> Vec<(&'static str, Page)> {
    use Page::*;
    vec![
        ("home", Home),
        ("sim", Sim),
        ("monitor", Monitor),
        ("openclash", Clash),
        ("tailscale", Tail),
        ("calls", Phone),
        ("pages", Pages),
        ("wifi", Wifi),
        ("settings", Settings),
        ("power", Power),
        ("exits", Exits),
        ("groups", Groups),
        ("nodes", Nodes("Streaming".into())),
        ("sms", Phone),
        ("message", Detail(d.phone.sms[0].clone())),
        ("confirm", Confirm(Change::UseExit("100.64.0.22".into()))),
    ]
}
