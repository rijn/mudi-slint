use crate::{
    model::Data,
    router,
    screens::{self, Nav, Page},
    Display, Result,
};
use std::{path::Path, time::Instant};
pub fn hardware() -> Result<()> {
    if !cfg!(all(
        target_os = "linux",
        target_arch = "aarch64",
        target_endian = "little"
    )) || !router::file("/tmp/sysinfo/model").contains("GL.iNet E5800")
        || router::file("/sys/class/graphics/fb0/virtual_size") != "240,320"
        || router::file("/sys/class/graphics/fb0/bits_per_pixel") != "16"
        || router::file("/sys/class/graphics/fb0/stride") != "480"
        || router::file("/sys/class/input/event0/device/name") != "chsc_cap_touch"
        || router::file("/sys/class/input/event1/device/name") != "pmic_pwrkey"
        || !Path::new("/etc/gl_screen/language/ttf/default_medium.ttf").is_file()
    {
        return Err("Unsupported display, inputs or fonts. Expected GL-E5800.".into());
    }
    Ok(())
}
pub fn check() -> Result<()> {
    hardware()?;
    let pin_required = router::lock_len()? > 0;
    let mut display = Display::new()?;
    let mut d = Data::default();
    let mut sampler = router::Sampler::default();
    sampler.update(&mut d);
    router::collect(&mut d, true);
    router::calls(&mut d.phone);
    sampler.update(&mut d);
    let mut nav = Nav::new();
    println!("GL-E5800 240x320 RGB565 + touch + power button OK");
    println!("GL display passcode required={pin_required}");
    println!(
        "Battery present={} external={} charging={}",
        d.power.battery_present, d.power.plugged, d.power.charging
    );
    println!("SIM={} signal={} usage={} WAN={} Tailscale={} OpenClash installed={} VoLTE={} SMS={} clients={} DNS={}",
        d.cell.slot!=0,!d.cell.network.is_empty(),d.cell.usage.is_some(), !d.meter.iface.is_empty(),d.ts.running,d.oc.installed,!d.phone.state.is_empty(),d.phone.sms_ok,!d.usage.clients.is_empty(),!d.usage.dns.is_empty());
    for (i, sim) in d.cell.sims.iter().enumerate() {
        println!(
            "SIM {} registration={} selected={}",
            i + 1,
            sim.registration.label(),
            d.cell.slot == i as i64 + 1
        );
    }
    for line in &d.topology.lines {
        println!(
            "Uplink {}: {}",
            line.kind.name(),
            d.topology.status(line, &d)
        );
    }
    let mut elapsed = vec![];
    for _ in 0..3 {
        for p in [
            Page::Home,
            Page::Sim,
            Page::Priority,
            Page::Line(crate::topology::Uplink::Wifi),
            Page::Line(crate::topology::Uplink::Mobile),
            Page::Line(crate::topology::Uplink::Wired),
            Page::Router,
            Page::Monitor,
            Page::Devices,
            Page::Services,
            Page::Hosts,
            Page::Connections,
            Page::Mobile,
            Page::Settings,
            Page::Wifi,
            Page::Tail,
            Page::Clash,
            Page::Phone,
            Page::Sms,
            Page::Lock,
            Page::Pin,
            Page::Power,
        ] {
            nav.go(Page::Home);
            nav.go(p);
            let start = Instant::now();
            screens::layout(&mut nav, &d).paint(&display.ui, &nav, &d);
            display.render();
            elapsed.push(start.elapsed().as_micros());
            if display.buf.iter().all(|p| p.0 == display.buf[0].0) {
                return Err("Empty frame".into());
            }
        }
    }
    elapsed.sort_unstable();
    println!(
        "{} off-screen frames, median {} us (layout + render only)",
        elapsed.len(),
        elapsed[elapsed.len() / 2]
    );
    Ok(())
}
