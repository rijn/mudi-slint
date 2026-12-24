use crate::{demo, input::*, model::*, screens::*, Glyph, Kind};
use serde_json::json;

#[test]
fn home_fits_two_cards_and_six_tiles_without_scrolling() {
    let mut n = Nav::new();
    let d = demo::data();
    let l = layout(&mut n, &d);
    assert_eq!(l.header, 28);
    assert_eq!(l.tiles[0].title.as_str(), "Nimbus · 5G");
    assert_eq!(l.tiles[1].title.as_str(), "Traffic · 1.3 GB");
    assert_eq!(l.tiles[0].sub.as_str(), "↓ 6.0  ↑ 0.2 Mbit/s");
    for (i, (x, y, w, h)) in [
        (8, 30, 224, 60),
        (8, 96, 224, 60),
        (8, 162, 70, 62),
        (85, 162, 70, 62),
        (162, 162, 70, 62),
        (8, 230, 70, 62),
        (85, 230, 70, 62),
        (162, 230, 70, 62),
    ]
    .into_iter()
    .enumerate()
    {
        let t = &l.tiles[i];
        assert_eq!((t.px, t.py + l.header, t.wide, t.tall), (x, y, w, h));
    }
    assert_eq!(l.tiles[2].value.as_str(), "3");
    assert_eq!(l.tiles[3].title.as_str(), "SMS");
    assert!(l.tiles[3].value.is_empty());
    assert_eq!(l.tiles[3].badge, 3);
    assert_eq!(l.hit(&n, 6, 12).1, Action::None);
    assert_eq!(l.limit, 0);
    assert_eq!(l.tiles.len(), 8);
    assert_eq!(l.hit(&n, 120, 60).1, Action::Go(Page::Sim));
    assert_eq!(l.hit(&n, 120, 126).1, Action::Go(Page::Monitor));
    for (x, y, page) in [
        (43, 193, Page::Devices),
        (120, 193, Page::Sms),
        (197, 193, Page::Phone),
        (43, 261, Page::Tail),
        (120, 261, Page::Clash),
        (197, 261, Page::Settings),
    ] {
        let action = l.hit(&n, x, y).1;
        assert_eq!(action, Action::Go(page.clone()));
        assert!(n.handle(action).is_none());
        assert_eq!(n.page, page);
        let detail = layout(&mut n, &d);
        n.handle(detail.hit(&n, 20, 18).1);
        assert_eq!(n.page, Page::Home);
        assert_eq!(n.offset, 0);
    }
}

#[test]
fn sms_badge_tracks_unread_counts_and_taps_open_the_inbox() {
    let mut n = Nav::new();
    let mut d = demo::data();
    for (unread, expected) in [
        (0, 0),
        (1, 1),
        (9, 9),
        (12, 12),
        (99, 99),
        (100, 100),
        (usize::MAX, 100),
        (0, 0),
    ] {
        d.phone.unread = unread;
        let l = layout(&mut n, &d);
        let sms = &l.tiles[3];
        assert_eq!(sms.title.as_str(), "SMS");
        assert!(sms.value.is_empty());
        assert_eq!(sms.badge, expected);
        assert!(l
            .tiles
            .iter()
            .enumerate()
            .all(|(i, t)| i == 3 || t.badge == 0));
        assert_eq!(l.hit(&n, 145, 173).1, Action::Go(Page::Sms));
    }
}

#[test]
fn home_service_icons_track_live_connections_independently() {
    let mut n = Nav::new();
    let mut d = demo::data();
    let initially_active = layout(&mut n, &d);
    let ts_tint = initially_active.tiles[5].tint;
    let oc_tint = initially_active.tiles[6].tint;
    assert_ne!(ts_tint, oc_tint);
    for (online, running) in [(false, false), (true, false), (false, true), (true, true)] {
        d.ts = Tail::parse(&json!({"BackendState":"Running","Self":{"Online":online}}));
        d.oc.running = running;
        let l = layout(&mut n, &d);
        let (ts, oc) = (&l.tiles[5], &l.tiles[6]);
        assert_eq!(ts.active, online);
        assert_eq!(oc.active, running);
        assert_eq!(
            ts.symbol,
            if online {
                Glyph::TailscaleActive
            } else {
                Glyph::Tailscale
            }
        );
        assert_eq!(
            oc.symbol,
            if running {
                Glyph::ClashActive
            } else {
                Glyph::Clash
            }
        );
        assert_eq!(ts.tint, if online { ts_tint } else { l.tiles[7].tint });
        assert_eq!(oc.tint, if running { oc_tint } else { l.tiles[7].tint });
        assert_eq!(l.hit(&n, 43, 261).1, Action::Go(Page::Tail));
        assert_eq!(l.hit(&n, 120, 261).1, Action::Go(Page::Clash));
    }
    let missing = layout(&mut n, &Data::default());
    assert!(!missing.tiles[5].active && !missing.tiles[6].active);
}

#[test]
fn devices_returns_to_the_screen_that_opened_it() {
    let mut n = Nav::new();
    let d = demo::data();
    n.go(Page::Monitor);
    let traffic = layout(&mut n, &d);
    let device_link = traffic
        .actions
        .iter()
        .position(|a| *a == Action::Go(Page::Devices))
        .unwrap();
    n.offset = (traffic.tiles[device_link].py - 60).clamp(0, traffic.limit);
    let y = traffic.header + traffic.tiles[device_link].py - n.offset + 10;
    let offset = n.offset;
    n.handle(traffic.hit(&n, 80, y).1);
    assert_eq!(n.page, Page::Devices);
    n.handle(Action::Back);
    assert_eq!((n.page, n.offset), (Page::Monitor, offset));
}

#[test]
fn settings_power_opens_the_menu_and_preserves_confirmation() {
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Settings);
    let settings = layout(&mut n, &d);
    for p in [Page::Tail, Page::Clash, Page::Phone] {
        assert!(!settings.actions.contains(&Action::Go(p)));
    }
    let action = settings.hit(&n, 110, 60).1;
    assert_eq!(action, Action::Go(Page::Power));
    assert!(n.handle(action).is_none());
    let power = layout(&mut n, &d);
    for (y, change) in [(124, Change::PowerOff), (172, Change::Reboot)] {
        let choice = power.hit(&n, 120, y).1;
        assert_eq!(choice, Action::Ask(change.clone()));
        assert!(n.handle(choice).is_none());
        assert_eq!(n.page, Page::Confirm(change));
        n.handle(Action::Back);
        assert_eq!(n.page, Page::Power);
    }
    n.handle(power.hit(&n, 120, 220).1);
    assert_eq!(n.page, Page::Settings);
}

#[test]
fn settings_can_cancel_or_confirm_a_single_switch_to_stock() {
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Settings);
    let settings = layout(&mut n, &d);
    assert_eq!(settings.limit, 0);
    assert!(!settings.tiles.iter().any(|tile| tile.kind == Kind::Radio));
    let switch = settings.hit(&n, 110, 96).1;
    assert_eq!(switch, Action::Ask(Change::StockUi));
    assert!(n.handle(switch.clone()).is_none());
    assert_eq!(n.page, Page::Confirm(Change::StockUi));
    let confirm = layout(&mut n, &d);
    let cancel = confirm.hit(&n, 120, 232).1;
    assert_eq!(cancel, Action::Back);
    assert!(n.handle(cancel).is_none());
    assert_eq!(n.page, Page::Settings);
    let apply = confirm.hit(&n, 120, 185).1;
    assert_eq!(apply, Action::Apply(Change::StockUi));
    assert!(n.handle(apply.clone()).is_none());
    assert!(n.handle(switch).is_none());
    assert_eq!(n.handle(apply.clone()), Some(apply.clone()));
    assert!(n.handle(apply).is_none());
}

#[test]
fn all_screens_have_non_overlapping_hit_regions() {
    let d = demo::data();
    for (name, page) in demo::screens(&d) {
        let mut nav = Nav::new();
        nav.go(page);
        demo::prepare(&mut nav, name);
        let view = layout(&mut nav, &d);
        let viewport = 320 - view.header;
        if matches!(
            nav.page,
            Page::Power | Page::Confirm(_) | Page::Notification
        ) {
            continue;
        }
        for (i, t) in view.tiles.iter().enumerate() {
            assert!(t.px >= 0 && t.px + t.wide <= 240, "{name} {i}");
            assert!(
                t.py >= 0 && t.py + t.tall <= viewport + view.limit,
                "{name} {i}"
            );
            if view.actions[i] != Action::None {
                let mid = t.py + t.tall / 2;
                nav.offset = (mid - 110).clamp(0, view.limit);
                assert_eq!(
                    view.hit(&nav, t.px + 4, view.header + mid - nav.offset).0,
                    i as i32,
                    "{name} {i}"
                );
            }
        }
    }
}
#[test]
fn actions_need_an_exact_confirmation_and_cannot_repeat() {
    let mut nav = Nav::new();
    let a = Action::Apply(Change::Clash(true));
    assert!(nav.handle(a.clone()).is_none());
    nav.handle(Action::Ask(Change::Clash(true)));
    assert!(nav.handle(Action::Apply(Change::PowerOff)).is_none());
    nav.handle(Action::Back);
    assert!(nav.handle(a.clone()).is_none());
    nav.handle(Action::Ask(Change::Clash(true)));
    assert_eq!(nav.handle(a.clone()), Some(a.clone()));
    assert!(nav.busy);
    assert!(nav.handle(a).is_none());
}
#[test]
fn absent_plugin_has_no_active_controls() {
    let mut nav = Nav::new();
    nav.go(Page::Clash);
    let view = layout(&mut nav, &Data::default());
    assert!(view.actions.iter().all(|a| *a == Action::None));
}
#[test]
fn node_selection_preserves_exact_name_and_group() {
    let mut nav = Nav::new();
    nav.go(Page::Nodes("Streaming".into()));
    let d = demo::data();
    let view = layout(&mut nav, &d);
    assert!(view.actions.contains(&Action::Ask(Change::Select(
        "Streaming".into(),
        "香港 03".into()
    ))));
    assert!(view.tiles.iter().any(|t| t.chinese));
    assert!(!view.actions.contains(&Action::Ask(Change::Select(
        "Streaming".into(),
        "Seattle 01".into()
    ))));
}
#[test]
fn a_swipe_or_scroll_never_becomes_a_tap() {
    let mut drag = Drag::new(135, 120, 0);
    drag.update(32, 130, 400);
    assert_eq!(drag.finish(), Gesture::Cancel);
    let mut drag = Drag::new(135, 210, 15);
    assert_eq!(drag.update(132, 30, 100), 100);
    assert_eq!(drag.finish(), Gesture::Cancel);
    drag.update(132, 210, 100);
    assert_eq!(drag.finish(), Gesture::Cancel);
}
#[test]
fn type_b_keeps_axes_and_ignores_another_contact() {
    let mut f = Finger::default();
    f.event(3, 57, 10);
    f.event(3, 53, 12);
    f.event(3, 54, 83);
    assert_eq!(f.event(0, 0, 0), Some(Touch::Down(12, 83)));
    f.event(3, 47, 1);
    f.event(3, 53, 33);
    f.event(3, 57, -1);
    assert_eq!(f.event(0, 0, 0), None);
    f.event(3, 47, 0);
    f.event(3, 57, -1);
    assert_eq!(f.event(0, 0, 0), Some(Touch::Up));
    f.event(3, 57, 11);
    f.event(3, 54, 95);
    assert_eq!(f.event(0, 0, 0), Some(Touch::Down(12, 95)));
    assert_eq!(f.event(0, 3, 0), Some(Touch::Cancel));
}
#[test]
fn primary_carrier_and_invalid_modem_metrics() {
    let mut c = Cell::default();
    c.read_signal(&json!({"signal":[{"ca":2,"network_type":51,"band":41},{"ca":0,"network_type":4,"band":2,"rsrp":-102,"sinr":-32768,"strength":3}]}));
    assert_eq!(c.network, "5G");
    assert_eq!(c.bands, "B2 + n41");
    assert_eq!(c.quality, "RSRP -102 · SINR --");
}
#[test]
fn call_transition_is_a_single_record_and_missed_calls_are_external() {
    let mut p = Phone::default();
    let call = |dir: &str, phase: &str| json!({"call":{"dir":dir,"phase":phase,"peer":"sample","start":100}});
    p.observe(&call("out", "ringing"));
    p.observe(&call("out", "talking"));
    assert_eq!(p.calls().len(), 1);
    p.observe(&json!({}));
    assert_eq!(p.calls()[0].label, "Outgoing");
    p.observe(&call("in", "ringing"));
    p.observe(&json!({}));
    assert_eq!(p.calls().len(), 1);
    p.observe(&call("internal", "talking"));
    assert_eq!(p.calls().len(), 1);
}
#[test]
fn phone_page_and_details_are_read_only() {
    let d = demo::data();
    let mut nav = Nav::new();
    nav.go(Page::Phone);
    for a in layout(&mut nav, &d).actions {
        assert!(matches!(a, Action::None | Action::Go(Page::Detail(_))));
        if let Action::Go(Page::Detail(e)) = a {
            nav.go(Page::Detail(e));
            assert!(layout(&mut nav, &d)
                .actions
                .iter()
                .all(|a| *a == Action::None));
            nav.back();
        }
    }
}
#[test]
fn monitor_window_is_three_minutes() {
    let mut m = Meter::default();
    for i in 0..210 {
        m.record(i, 0);
    }
    assert_eq!(m.samples.len(), 180);
    assert_eq!(m.samples.front(), Some(&(30, 0)));
}
#[test]
fn titles_pop_one_parent_at_a_time_and_preserve_scroll() {
    let mut nav = Nav::new();
    let d = demo::data();
    for page in [Page::Clash, Page::Groups, Page::Nodes("Streaming".into())] {
        nav.go(page);
    }
    for parent in [Page::Groups, Page::Clash, Page::Home] {
        let v = layout(&mut nav, &d);
        let title = v.hit(&nav, 69, 19).1;
        assert_eq!(title, Action::Back);
        assert_eq!(title, v.hit(&nav, 12, 19).1);
        nav.handle(title);
        assert_eq!(nav.page, parent);
    }
    nav.go(Page::Settings);
    nav.go(Page::Power);
    nav.back();
    assert_eq!(nav.page, Page::Settings);
    nav.go(Page::Home);
    nav.back();
    assert_eq!(nav.page, Page::Home);
    nav.go(Page::Phone);
    nav.offset = 54;
    nav.go(Page::Detail(d.phone.missed[0].clone()));
    nav.back();
    assert_eq!(nav.offset, 54);
}
#[test]
fn network_and_traffic_match_reference_rows() {
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Sim);
    let v = layout(&mut n, &d);
    assert_eq!(v.header, 40);
    let first = v
        .tiles
        .iter()
        .position(|t| t.kind == Kind::Section && t.title == "Cellular")
        .unwrap();
    let rows = &v.tiles[first..];
    assert_eq!(rows[0].py + 40, 275);
    assert_eq!(rows[1].py - rows[0].py, 28);
    assert_eq!(rows[2].py - rows[0].py, 74);
    assert_eq!(rows[5].py - rows[0].py, 170);
    n.go(Page::Monitor);
    let v = layout(&mut n, &d);
    for (kind, y) in [
        (Kind::Group, 44),
        (Kind::Stat, 84),
        (Kind::Chart, 148),
        (Kind::Info, 288),
    ] {
        assert_eq!(v.tiles.iter().find(|t| t.kind == kind).unwrap().py + 40, y);
    }
}
#[test]
fn locked_taps_never_open_content() {
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Lock);
    let v = layout(&mut n, &d);
    assert_eq!(v.hit(&n, 48, 92).1, Action::Unlock);
    assert!(v.tiles.is_empty());
    n.go(Page::Pin);
    n.handle(Action::Key("2".into()));
    n.handle(Action::Back);
    assert_eq!(n.page, Page::Lock);
    assert!(n.field.is_empty());
}
#[test]
fn pin_pad_submits_only_after_four_taps_and_clears_on_unlock() {
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Lock);
    n.go(Page::Pin);
    let v = layout(&mut n, &d);
    for (i, (x, y)) in [(120, 282), (120, 282), (44, 186), (120, 138)]
        .into_iter()
        .enumerate()
    {
        let action = v.hit(&n, x, y).1;
        assert_eq!(n.handle(action), (i == 3).then_some(Action::Unlock));
    }
    assert_eq!(n.field, "0042");
    assert_eq!(n.page, Page::Pin);
    n.go(Page::Home);
    assert!(n.field.is_empty());
    assert!(n.stack.is_empty());
}
#[test]
fn wifi_key_stays_out_of_actions_and_clears_on_exit() {
    let mut n = Nav::new();
    n.go(Page::Keyboard("sample".into()));
    n.field = "example1".into();
    let v = layout(&mut n, &demo::data());
    assert_eq!(
        v.hit(&n, 196, 298).1,
        Action::Ask(Change::Join("sample".into()))
    );
    assert!(!format!("{:?}", v.actions).contains("example1"));
    n.back();
    assert!(n.field.is_empty());
}
#[test]
fn horizontal_drags_in_either_direction_are_inert() {
    for x in [0, 239] {
        let mut drag = Drag::new(120, 100, 42);
        assert_eq!(drag.update(x, 102, 150), 42);
        assert_eq!(drag.finish(), Gesture::Cancel);
    }
}

#[test]
fn wifi_layout_and_user_text_are_preserved() {
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Wifi);
    let l = layout(&mut n, &d);
    assert_eq!(l.header + l.tiles[1].py, 106);
    let mut msg = d.phone.records[0].clone();
    msg.item.who = "Settings".into();
    msg.item.body = "Network".into();
    n.go(Page::Message(msg));
    let l = layout(&mut n, &d);
    assert!(l.tiles.iter().any(|t| t.value == "Settings"));
    assert!(l
        .tiles
        .iter()
        .any(|t| t.kind == Kind::Note && t.title == "Network"));
    n.go(Page::Keyboard("Cafe".into()));
    n.field = "Connections".into();
    n.visible = true;
    let l = layout(&mut n, &d);
    assert!(l
        .tiles
        .iter()
        .any(|t| t.kind == Kind::Field && t.title == "Connections"));
}
#[test]
fn network_map_opens_details_and_returns_without_changing_any_links() {
    use crate::topology::Uplink;
    let d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Sim);
    for (x, y, page) in [
        (195, 56, Page::Priority),
        (34, 101, Page::Line(Uplink::Wired)),
        (36, 153, Page::Line(Uplink::Wifi)),
        (36, 205, Page::Line(Uplink::Mobile)),
        (119, 153, Page::Router),
        (120, 169, Page::Router), // Square button
        (120, 190, Page::Router), // Device label
        (186, 117, Page::Tail),
        (186, 189, Page::Clash),
        (56, 252, Page::Priority),
    ] {
        let map = layout(&mut n, &d);
        let a = map.hit(&n, x, y).1;
        assert_eq!(a, Action::Go(page.clone()));
        assert!(n.handle(a).is_none());
        assert_eq!(n.page, page);
        let back = layout(&mut n, &d).hit(&n, 16, 17).1;
        assert_eq!(back, Action::Back);
        n.handle(back);
        assert_eq!(n.page, Page::Sim);
    }
    let v = layout(&mut n, &d);
    assert_eq!(
        v.tiles
            .iter()
            .filter(|t| t.kind == Kind::Wire && t.active)
            .count(),
        1
    );
    let active = v
        .tiles
        .iter()
        .find(|t| t.kind == Kind::Source && t.active)
        .unwrap();
    assert_eq!(active.title.as_str(), "Cellular");
    assert_eq!(active.value.as_str(), "4"); // USB occupies slot 3 in Priority.
    assert_eq!(active.sub.as_str(), "In use");
    assert_eq!(
        v.tiles
            .iter()
            .find(|t| t.kind == Kind::Current)
            .unwrap()
            .sub
            .as_str(),
        "Cellular · Nimbus · 5G"
    );
}

#[test]
fn network_map_uses_health_and_port_role_before_route_fallback() {
    use crate::topology::{Topology, Uplink::*};
    let mut cfg = json!({"role":"wan","mode":"failover","link":false,
        "metrics":{"modem_cpu":50,"wan":5,"wwan":30,"tethering":40}});
    let raw="wan eth0 3 ACTIVE force\nonline:true\nwwan wlan4 4 ACTIVE force\nonline:true\nwwan6 wlan4 10 ACTIVE force\nonline:false\nmodem_cpu rmnet_data0 2 IDEL passive\nonline:true";
    let m = Topology::parse(&cfg, raw, "eth0");
    assert_eq!(
        m.lines.iter().map(|l| l.kind).collect::<Vec<_>>(),
        [Wired, Wifi, Usb, Mobile]
    );
    assert_eq!(m.status(&m.lines[0], &Data::default()), "No link");
    assert_eq!(m.status(&m.lines[1], &Data::default()), "In use");
    assert_eq!(m.status(&m.lines[3], &Data::default()), "Standby");
    cfg["role"] = json!("lan");
    let hidden = Topology::parse(&cfg, raw, "eth0");
    assert!(hidden.lines.iter().all(|l| l.kind != Wired));
    let m = Topology::parse(&cfg, "wwan wlan4 8 ACTIVE force\nonline:false", "wlan4");
    assert!(m.current(&Data::default()).is_empty());
    let m = Topology::parse(&cfg, "", "usb0");
    assert_eq!(m.current(&Data::default()), "USB");
    let m = Topology::parse(&cfg, "", "eth0");
    assert!(m.current(&Data::default()).is_empty());
}

#[test]
fn priority_distinguishes_failover_balance_and_sleeping_ethernet() {
    use crate::topology::Topology;
    let mut cfg = json!({"role":"wan","mode":"failover","link":true,"gateway":"192.0.2.1","metrics":{"wan":1,"wwan":2}});
    let raw = "wan eth0 4 ACTIVE force\nonline:true\nwwan wlan4 5 ACTIVE force\nonline:true";
    let d = Data::default();
    let primary = Topology::parse(&cfg, raw, "eth0");
    assert_eq!(primary.current(&d), "WAN · 192.0.2.1");
    cfg["mode"] = json!("balance");
    assert_eq!(
        Topology::parse(&cfg, raw, "eth0").current(&d),
        "WAN + Wi-Fi"
    );
    cfg["sleeping"] = json!(true);
    let state = Topology::parse(&cfg, raw, "eth0");
    assert_eq!(state.current(&d), "Wi-Fi");
    assert_eq!(state.status(&state.lines[0], &d), "Asleep");
    cfg["mode"] = json!("off");
    assert_eq!(
        Topology::parse(&cfg, raw, "rmnet_data0").current(&d),
        "Cellular"
    );
}

#[test]
fn map_service_states_are_independent_of_the_uplink() {
    let mut d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Sim);
    for (exit, busy, run, ts, oc) in [
        (true, false, true, "Exit online", "Running"),
        (false, false, false, "Exit down", "Off"),
        (true, true, false, "Exit online", "Switching"),
    ] {
        d.ts.exit_online = Some(exit);
        d.oc.busy = busy;
        d.oc.running = run;
        let map = layout(&mut n, &d);
        assert_eq!(
            map.tiles
                .iter()
                .filter(|t| t.kind == Kind::Service)
                .map(|t| t.sub.as_str())
                .collect::<Vec<_>>(),
            [ts, oc]
        );
        assert_eq!(
            map.tiles
                .iter()
                .filter(|t| t.kind == Kind::Source && t.active)
                .count(),
            1
        );
    }
}

#[test]
fn topology_shows_restricted_forwarding_and_waiting_controller() {
    let mut d = demo::data();
    d.topology.lan_guard = true;
    d.ts.chosen.clear();
    d.topology.oc_enabled = true;
    d.oc.running = false;
    let mut n = Nav::new();
    n.go(Page::Sim);
    let map = layout(&mut n, &d);
    let status: Vec<_> = map
        .tiles
        .iter()
        .filter(|t| t.kind == Kind::Service)
        .map(|t| t.sub.as_str())
        .collect();
    assert_eq!(status, ["Restricted", "Waiting"]);
}

#[test]
fn cellular_shows_two_read_only_sim_states_above_the_fold() {
    use crate::topology::Uplink;
    let mut d = demo::data();
    let mut n = Nav::new();
    n.go(Page::Line(Uplink::Mobile));
    for selected in [1, 2, 0] {
        d.cell.slot = selected;
        let view = layout(&mut n, &d);
        let start = view
            .tiles
            .iter()
            .position(|t| t.title == "SIM registration")
            .unwrap();
        let header = &view.tiles[start];
        let rows = &view.tiles[start + 1..=start + 2];
        assert_eq!(header.value.is_empty(), selected == 0);
        assert_eq!(rows[0].title, "SIM 1");
        assert_eq!(rows[1].title, "SIM 2 · eSIM");
        assert_eq!(rows[0].value, "Registered");
        assert_eq!(rows[1].value, "Not registered");
        assert_eq!(rows[0].sub, "Nimbus");
        assert_eq!(rows[1].sub, "Coast");
        for (i, row) in rows.iter().enumerate() {
            assert_eq!(row.kind, Kind::SimSlot);
            assert_eq!(row.active, selected == i as i64 + 1);
            assert!(row.py + row.tall + view.header <= 320);
            assert_eq!(view.hit(&n, 100, row.py + view.header + 12).1, Action::None);
        }
        assert!(view.actions.contains(&Action::Ask(Change::Airplane(true))));
    }
    d.cell.sims[1].registration = Registration::Registered;
    let view = layout(&mut n, &d);
    assert_eq!(
        view.tiles
            .iter()
            .filter(|r| r.value == "Registered")
            .count(),
        2
    );
    n.go(Page::Sim);
    assert!(!layout(&mut n, &d)
        .tiles
        .iter()
        .any(|t| t.kind == Kind::SimSlot));
}
