# Mudi Slint

A Rust and Slint touchscreen dashboard for the GL.iNet Mudi 7 (GL-E5800). It renders directly into the 240 × 320 RGB565 framebuffer using Slint's software renderer. Linux input events drive gestures and the power button. The target needs neither a desktop compositor nor a Python runtime.

| Home | Pages | Monitor |
| :---: | :---: | :---: |
| ![Home](docs/screens/home.png) | ![Navigation](docs/screens/pages.png) | ![Monitor](docs/screens/monitor.png) |
| **Tailscale** | **OpenClash** | **Calls & SMS** |
| ![Tailnet](docs/screens/tailscale.png) | ![Proxy settings](docs/screens/openclash.png) | ![Read-only call history](docs/screens/calls.png) |

These previews use fictional data, including the list of proxy servers. They were rendered on a GL-E5800 with its installed fonts. [All screens](docs/screens)

## Using the display

- Tap a card or icon on Home to open a child screen. Tap the back arrow or the title to return one level. The top-left clock still opens a two-row, three-column shortcut menu.
- Drag vertically to scroll a list. Horizontal drags cancel the tap and keep the current view. Returning from an item restores the parent list position.
- Short-press the power key to sleep or wake. Hold for about a second and release to open Power. The default idle timeout is 60 seconds. Sleep returns to Home. Brightness and idle settings are session preferences.
- Review the confirmation screen before applying changes. Changes to Wi-Fi, mobile data, routing or power can disconnect your management session. Anyone with physical access to the screen can read messages and confirm these actions.

| Page | Features |
| --- | --- |
| Home | Carrier, radio technology, active SIM, aggregated bands, SIM usage and current WAN rates. Shortcuts open the three service pages, Wi-Fi, Settings and Power. |
| Active SIM | Prioritize slot 1 or slot 2/eSIM, control mobile data, airplane mode and roaming when the firmware exposes those settings. See radio quality, SIM usage and IMS status. Slot priority does not provision an eSIM. |
| Monitor | Two series on a shared scale for the last 34 samples, plus CPU, RAM, temperature and uptime. Rates follow the lowest-metric IPv4 default route, which can be a repeater. The SIM counter comes from the modem. |
| OpenClash | Start or stop, switch Rule / Global / Direct, select a group and node, see session totals, flush DNS and fake-IP caches, and update subscriptions. Requires an existing installation, curl and a reachable local controller. Only manual Selector groups can be changed. |
| Tailscale | Show status, device, IPv4, peers and warnings. Choose an online exit, clear the exit or advertise this router. Changes preserve the GL LAN, WAN and masquerade flags. Exit selection and advertisement are mutually exclusive. Initial sign-in and admin approval use the normal web tools. |
| Calls & SMS | Read call details and messages. No dial, reply or delete actions. Missed calls come from MudiVoLTE. Up to 50 observed incoming and outgoing calls live in RAM and disappear on restart. SMS combines MudiVoLTE and the GL modem spool, including UCS2. Calls shorter than the polling interval can be missed. |
| Wi-Fi and Settings | View repeater status, switch existing APs, adjust brightness, timeout and power, or select WireGuard peers. Peer switching requires one unambiguous existing WireGuard policy. |

The legacy dashboard's optional games, travel widgets, repeater setup wizard and full configuration editor are outside this version. Use the router web UI to provision services and create network profiles.

## Build

Use Rust 1.89 or later, Cargo, rustup and Python 3 on the build host. The build uses the bundled Rust linker and the musl standard library. The pinned lockfile and Cargo environment embed the SVG assets at build time.

```sh
rustup target add aarch64-unknown-linux-musl
./scripts/build.sh
(cd dist && shasum -a 256 -c *.sha256)
```

The output is `dist/mudi-slint_0.1.1-1_aarch64_cortex-a53.ipk` and a checksum. The files are local build products. The package contains the ARM64 executable, a procd service, a watchdog, the screen selector and the dashboard attribution. Router fonts are loaded in place from `/etc/gl_screen/language/ttf`.

## Install and switch

Tested on GL-E5800 firmware 4.10.4. Check the target first. Copy the IPK to the router's `/tmp` folder using your existing trusted SSH connection. Run these commands as root **on the router**.

```sh
opkg install /tmp/mudi-slint_0.1.1-1_aarch64_cortex-a53.ipk
mudi-slint --check
```

Installation alone leaves the active screen in place. The check verifies hardware identifiers, samples available data and renders in memory. It prints availability flags and timing. It does not export live screen contents or change network settings.

Choose one activation mode. Both stop the previous display and its button watcher. This clears their in-memory call history. Persistent messages and missed calls are retained.

| Command | Effect |
| --- | --- |
| `mudi-slint-mode try` | Run for 90 seconds, then restore the previous UI. Leave the session open during the trial. |
| `mudi-slint-mode enable` | Save the previous screen configuration, activate Slint and enable it at boot after the first frame. |
| `mudi-slint-mode restore` | Stop Slint and restore previous services, autostart flags and brightness. |
| `/etc/init.d/mudi-slint running` | Check the active procd service. |

Do not start two framebuffer writers or use the legacy toggle script while Slint is active. The selector manages `gl_screen`, `citydash` and `homebutton`. It waits for asynchronous procd stops and restores the previous state if the first frame fails. A watchdog attempts the same recovery on unexpected exit. The saved permanent state lives in `/etc/mudi-slint.previous`. Keep SSH access available during initial testing.

For upgrades, restore first, install the new package, check it and enable it again. To uninstall after restoring, run `opkg remove mudi-slint`. A vendor firmware upgrade may require reinstallation.

## Development

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 tests/test_modes.py
cargo run --locked -- --demo target/previews
```

The demo always uses built-in fixtures. Set `SLINT_DEFAULT_FONT` to a local font directory if needed for host previews. Fonts vary by host. The Slint surface is also usable headlessly on the target through `mudi-slint --demo /tmp/previews`.

The UI model and hit regions are built together in [screens.rs](src/screens.rs). [main.slint](ui/main.slint) defines the visual components. [runtime.rs](src/runtime.rs) handles display updates and input. Sampling and confirmed changes run outside the rendering thread. [router.rs](src/router.rs) holds the firmware adapters. OpenClash credentials are passed to local curl through stdin. This dashboard starts no network listener.

The validation suite covers navigation, gestures, confirmations, subscription selectors, Tailscale settings, SMS decoding, phone history and service rollback. Live network-changing commands should be tested separately with a recovery connection. The OpenClash UI and parser were exercised with fixtures on a router without the plugin installed.

## Credits

The visual direction is inspired by [MudiScreen](https://github.com/xarvel/MudiScreen). The Slint layouts and SVG artwork were written for this project. The page set and router integrations follow [gl-e5800-dashboard](https://github.com/robavionix/gl-e5800-dashboard). The GL Lua compatibility adapter was adapted from that project under its [MIT license](docs/dashboard-LICENSE). Calls and messages integrate with [MudiVoLTE](https://github.com/rijn/MudiVoLTE).
