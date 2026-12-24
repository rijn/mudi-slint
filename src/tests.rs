use crate::{demo, input::*, model::*, screens::*, Kind};
use serde_json::json;
use std::time::{Duration, Instant};

#[test]
fn home_title_opens_two_rows_of_three_destinations() {
    let mut nav = Nav::new();
    let d = demo::data();
    let home = layout(&mut nav, &d);
    assert_eq!(home.limit, 0);
    nav.handle(home.hit(&nav, 50, 12).1);
    assert_eq!(nav.page, Page::Pages);
    let menu = layout(&mut nav, &d);
    let tiles = menu
        .tiles
        .iter()
        .filter(|t| t.kind == Kind::Tile)
        .collect::<Vec<_>>();
    assert_eq!(tiles.len(), 6);
    for (i, c) in tiles.iter().enumerate() {
        assert_eq!(c.py, tiles[3 * (i / 3)].py);
        assert_eq!(c.px, tiles[i % 3].px);
        assert_eq!(
            menu.hit(&nav, c.px + c.wide / 2, HEADER + c.py + c.tall / 2)
                .1,
            Action::Go(SHORTCUTS[i].clone())
        );
    }
    nav.back();
    assert_eq!(nav.page, Page::Home);
}
#[test]
fn all_screens_have_non_overlapping_hit_regions() {
    let d = demo::data();
    for (_, page) in demo::screens(&d) {
        let mut nav = Nav::new();
        nav.go(page);
        let view = layout(&mut nav, &d);
        let viewport = VIEWPORT;
        for (i, t) in view.tiles.iter().enumerate() {
            assert!(t.px >= 0 && t.px + t.wide <= 240);
            assert!(t.py >= 0 && t.py + t.tall <= viewport + view.limit);
            if view.actions[i] != Action::None {
                let mid = t.py + t.tall / 2;
                nav.offset = (mid - 110).clamp(0, view.limit);
                assert_eq!(
                    view.hit(&nav, t.px + 4, HEADER + mid - nav.offset).0,
                    i as i32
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
fn power_key_bounce_is_one_tap() {
    let mut key = PowerKey::default();
    let t = Instant::now();
    let at = |n| t + Duration::from_millis(n);
    key.edge(true, t);
    key.edge(false, at(20));
    assert_eq!(key.poll(at(35)), None);
    key.edge(true, at(100));
    key.edge(false, at(165));
    assert_eq!(key.poll(at(401)), Some(false));
    assert_eq!(key.poll(at(402)), None);
    key.edge(true, at(550));
    key.edge(false, at(1700));
    assert_eq!(key.poll(at(2000)), Some(true));
}
#[test]
fn primary_carrier_and_invalid_modem_metrics() {
    let mut c = Cell::default();
    c.read_signal(&json!({"signal":[{"ca":2,"network_type":51,"band":41},{"ca":0,"network_type":4,"band":2,"rsrp":-102,"sinr":-32768,"strength":3}]}));
    assert_eq!(c.network, "5G");
    assert_eq!(c.bands, "B2 + n41");
    assert_eq!(c.quality, "-102 / -- dB");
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
    for sms in [false, true] {
        nav.sms = sms;
        let v = layout(&mut nav, &d);
        for a in v.actions {
            assert!(matches!(a, Action::Tab(_) | Action::Go(Page::Detail(_))));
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
}
#[test]
fn monitor_uses_a_shared_scale_and_a_rolling_window() {
    let mut m = Meter::default();
    for i in 0..50 {
        m.record(i, 0);
    }
    m.record(200, 100);
    assert_eq!(m.samples.len(), 34);
    let (a, b) = m.graph();
    assert_eq!((a[33], b[33]), (64, 32));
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
    nav.go(Page::Detail(d.phone.sms[0].clone()));
    nav.back();
    assert_eq!(nav.offset, 54);
}
#[test]
fn shortcut_entry_returns_through_the_picker() {
    let mut nav = Nav::new();
    nav.go(Page::Pages);
    nav.go(Page::Tail);
    nav.go(Page::Exits);
    for parent in [Page::Tail, Page::Pages, Page::Home] {
        nav.back();
        assert_eq!(nav.page, parent);
    }
}
#[test]
fn horizontal_drags_in_either_direction_are_inert() {
    for x in [0, 239] {
        let mut drag = Drag::new(120, 100, 42);
        assert_eq!(drag.update(x, 102, 150), 42);
        assert_eq!(drag.finish(), Gesture::Cancel);
    }
}
