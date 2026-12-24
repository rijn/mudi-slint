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
    let mut display = Display::new()?;
    let mut d = Data::default();
    let mut sampler = router::Sampler::default();
    sampler.update(&mut d);
    router::collect(&mut d, true);
    router::calls(&mut d.phone);
    sampler.update(&mut d);
    let mut nav = Nav::new();
    println!("GL-E5800 240x320 RGB565 + touch + power button OK");
    println!(
        "SIM={} carrier={} signal={} usage={} APs={} repeater={} WAN={} CPU={} temperature={}",
        d.cell.slot != 0,
        !d.cell.carrier.is_empty(),
        !d.cell.network.is_empty(),
        d.cell.usage.is_some(),
        d.wifi.radio.iter().flatten().count(),
        !d.wifi.repeater.is_empty(),
        !d.meter.iface.is_empty(),
        d.meter.cpu.is_some(),
        d.meter.temp.is_some()
    );
    println!(
        "Tailscale running={} config={} OpenClash installed={} VoLTE state={} SMS reader={}",
        d.ts.running,
        d.ts.advertise.is_some(),
        d.oc.installed,
        !d.phone.state.is_empty(),
        d.phone.sms_ok
    );
    println!(
        "Airplane setting={} roaming setting={} WireGuard policy={}",
        d.cell.airplane.is_some(),
        d.cell.roaming.is_some(),
        !d.wg.rule.is_empty()
    );
    let mut elapsed = vec![];
    for _ in 0..3 {
        for p in screens::SHORTCUTS.into_iter().chain([
            Page::Pages,
            Page::Wifi,
            Page::Settings,
            Page::Power,
            Page::Exits,
        ]) {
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
