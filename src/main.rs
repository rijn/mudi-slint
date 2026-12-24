mod buttons;
mod chart;
mod check;
mod demo;
mod input;
mod model;
mod router;
mod runtime;
mod screens;
mod topology;
mod traffic;

use screens::{layout, Nav};
use slint::{
    platform::{
        self,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel},
    },
    ComponentHandle,
};
use std::{error::Error, fs, path::Path, rc::Rc};
slint::slint! {export {Panel, Kind, Glyph, Tile} from "ui/main.slint";}
type Result<T> = std::result::Result<T, Box<dyn Error>>;
const WIDTH: usize = 240;
const HEIGHT: usize = 320;
struct Host(Rc<MinimalSoftwareWindow>);
impl platform::Platform for Host {
    fn create_window_adapter(
        &self,
    ) -> std::result::Result<Rc<dyn platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}
struct Display {
    w: Rc<MinimalSoftwareWindow>,
    ui: Panel,
    buf: Vec<Rgb565Pixel>,
}
impl Display {
    fn new() -> Result<Self> {
        // A clipped repeater moves as one layer. Rebuild the full in-memory
        // surface on damage so a scroll cannot expose pixels of the old row.
        // The framebuffer writer still skips unchanged rows.
        let w = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        platform::set_platform(Box::new(Host(w.clone())))?;
        let ui = Panel::new()?;
        w.set_size(slint::PhysicalSize::new(WIDTH as u32, HEIGHT as u32));
        ui.show()?;
        Ok(Self {
            w,
            ui,
            buf: vec![Rgb565Pixel(0); WIDTH * HEIGHT],
        })
    }
    fn render(&mut self) -> bool {
        platform::update_timers_and_animations();
        self.w.draw_if_needed(|r| {
            r.render(&mut self.buf, WIDTH);
        })
    }
    fn png(&self, path: &Path) -> Result<()> {
        let mut rgb = Vec::with_capacity(self.buf.len() * 3);
        for p in &self.buf {
            let r = (p.0 >> 11) as u8;
            let g = ((p.0 >> 5) & 63) as u8;
            let b = (p.0 & 31) as u8;
            rgb.extend_from_slice(&[r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
        }
        let mut enc = png::Encoder::new(fs::File::create(path)?, WIDTH as u32, HEIGHT as u32);
        enc.set_color(png::ColorType::Rgb);
        enc.write_header()?.write_image_data(&rgb)?;
        Ok(())
    }
}
fn preview(folder: &Path) -> Result<()> {
    fs::create_dir_all(folder)?;
    let mut display = Display::new()?;
    for (file, target) in [("switch-slint", "Mudi Slint"), ("switch-stock", "GL.iNet")] {
        display.ui.set_switching(target.into());
        display.render();
        display.png(&folder.join(format!("{file}.png")))?;
    }
    display.ui.set_switching("".into());
    let d = demo::data();
    let mut nav = Nav::new();
    for (name, page) in demo::screens(&d) {
        nav.go(screens::Page::Home);
        match page {
            screens::Page::Notification => nav.go(screens::Page::Lock),
            screens::Page::Power | screens::Page::Confirm(model::Change::StockUi) => {
                nav.go(screens::Page::Settings)
            }
            _ => (),
        }
        nav.go(page);
        demo::prepare(&mut nav, name);
        layout(&mut nav, &d).paint(&display.ui, &nav, &d);
        display.render();
        display.png(&folder.join(format!("{name}.png")))?;
    }
    let mut network = d.clone();
    network.ts.chosen.clear();
    network.oc.running = false;
    nav.go(screens::Page::Sim);
    for (name, role) in [("network-wifi", "wan"), ("network-lan", "lan")] {
        network.topology = topology::Topology::parse(
            &serde_json::json!({"role":role, "mode":"failover","link":false,"metrics":{"wan":10,"wwan":20,"tethering":30,"modem_cpu":40}}),
            "wwan wlan4 38 ACTIVE force\nonline:true\nmodem_cpu rmnet_data0 27 IDEL passive\nonline:true", "wlan4");
        layout(&mut nav, &network).paint(&display.ui, &nav, &network);
        display.render();
        display.png(&folder.join(format!("{name}.png")))?;
    }
    nav.go(screens::Page::Home);
    let mut powered = d.clone();
    powered.meter.iface = "wlan4".into();
    for (name, power) in [
        (
            "home-usb",
            model::PowerStatus {
                plugged: true,
                ..Default::default()
            },
        ),
        (
            "home-battery",
            model::PowerStatus {
                battery_present: true,
                percent: Some(63),
                ..Default::default()
            },
        ),
        (
            "home-low",
            model::PowerStatus {
                battery_present: true,
                percent: Some(10),
                ..Default::default()
            },
        ),
    ] {
        powered.power = power;
        layout(&mut nav, &powered).paint(&display.ui, &nav, &powered);
        display.render();
        display.png(&folder.join(format!("{name}.png")))?;
    }
    let mut home = d;
    for (name, tailscale, clash, unread) in [
        ("home-idle", false, false, 0),
        ("home-tailscale", true, false, 12),
        ("home-openclash", false, true, 100),
    ] {
        home.ts.running = tailscale;
        home.ts.state = if tailscale { "Connected" } else { "Stopped" }.into();
        home.oc.running = clash;
        home.phone.unread = unread;
        layout(&mut nav, &home).paint(&display.ui, &nav, &home);
        display.render();
        display.png(&folder.join(format!("{name}.png")))?;
    }
    Ok(())
}
fn main() -> Result<()> {
    let fonts = "/etc/gl_screen/language/ttf";
    if Path::new(fonts).is_dir() && std::env::var_os("SLINT_DEFAULT_FONT").is_none() {
        std::env::set_var("SLINT_DEFAULT_FONT", fonts);
    }
    if let Ok(tz) = fs::read_to_string("/etc/TZ") {
        std::env::set_var("TZ", tz.trim());
    }
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    match args.as_slice() {
        [flag, target, pid] if flag == "--transition" => runtime::transition(target, pid.parse()?),
        [flag] if flag == "--wait-stock" => runtime::wait_stock(),
        [flag] if flag == "--buttons" => buttons::run(),
        [flag] if flag == "--check-display" => {
            check::hardware()?;
            router::lock_len()?;
            Ok(())
        }
        [flag] if flag == "--run" => runtime::run(),
        [flag] if flag == "--check" => check::check(),
        [flag, dir] if flag == "--demo" => preview(Path::new(dir)),
        _ => Err("Use --demo DIRECTORY | --check | --check-display | --run | --buttons".into()),
    }
}

#[cfg(test)]
mod tests;
