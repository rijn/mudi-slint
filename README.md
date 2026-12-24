# Mudi Slint

Mudi Slint is a Rust and Slint touchscreen dashboard for the GL.iNet Mudi 7 (GL-E5800). Check the active internet connection, inspect both SIM slots and manage Tailscale and OpenClash from the router’s 240 × 320 screen.

The UI draws on [MudiDashboard](https://github.com/robavionix/gl-e5800-dashboard) and [MudiScreen](https://github.com/xarvel/MudiScreen). Slint renders directly to the RGB565 framebuffer. Neither dashboard needs to be installed.

[Network topology](#network-topology) · [Apps and traffic](#apps-and-traffic) · [Display switching](#power-button-and-display-switching) · [Dependencies](#dependencies) · [Build](#build) · [Install](#install-and-switch) · [References](#reference-projects-and-credits) · [License](#license)

| Home | Network topology | Traffic |
| :---: | :---: | :---: |
| ![Home with three unread messages and both services active](docs/screens/home.png) | ![Cellular is in use, Wi-Fi is on standby and WAN has no link](docs/screens/network.png) | ![Live download and upload rates](docs/screens/traffic.png) |

[All 44 screenshots](docs/screens) were rendered by the ARM64 app on a GL-E5800 using the router's fonts and synthetic data.

## Network topology

Tap the **top card on Home** to open **Network**. Follow the green line from the active uplink to Mudi 7. In the example above, cellular is carrying traffic. Below, Wi-Fi takes over. When the Ethernet port is set to LAN, the WAN node disappears.

| Wi-Fi in use | Ethernet set to LAN | Link priority |
| :---: | :---: | :---: |
| ![Wi-Fi connects to Mudi 7 while cellular is on standby](docs/screens/network-wifi.png) | ![Wi-Fi and cellular remain on the map with Ethernet in LAN mode](docs/screens/network-lan.png) | ![Failover order including the offline USB uplink](docs/screens/priority.png) |

- **Uplinks** appear on the left. The moving dot marks an active link and moves at a fixed speed. Tap [WAN](docs/screens/wired.png), **Wi-Fi** or **Cellular** to inspect that connection.
- **Priority** and **Current** open the read-only Multi-WAN list. The map keeps the full priority order. In the example, USB is third in the list but has no node on the map, so Cellular is numbered 4. An active USB link appears in **Current**.
- Tap the **Mudi 7** icon in the center, its square button or the label underneath to open router details. This page shows battery status, temperature, uptime, firmware and shortcuts to Devices and Settings.
- **Tailscale** and **OpenClash** on the right show service status. Tap either to open its page. The branches do not show which traffic passes through each service.

The map follows the Mudi Panel layout and reads GL Multi-WAN and port status locally. It works even when the web panel is unavailable. Scroll below the map for carrier, signal strength, bands and other network details.

### SIM registration

| Cellular | Wi-Fi | Mudi 7 |
| :---: | :---: | :---: |
| ![SIM 1 selected and registered, SIM 2 eSIM not registered](docs/screens/cellular.png) | ![Wi-Fi on standby with Loft selected and a link to available networks](docs/screens/wireless.png) | ![Router status with shortcuts to Devices and Settings](docs/screens/router.png) |

Open **Network → Cellular** to check both SIM slots. The header identifies the selected SIM. Each row shows the carrier when available and labels eSIM profiles. Green means registered and blue means registering. A missing report shows `Unknown`. An empty slot shows `No SIM`.

Both slots can be registered at the same time, even while Wi-Fi carries internet traffic. These states come from GL's cellular service. Check **Calls** separately for VoLTE registration.

On the **Wi-Fi** page, tap **Wi-Fi networks** to open the [repeater list](docs/screens/wifi.png). Select a secured network to enter its password with the [on-screen keyboard](docs/screens/keyboard.png). Changes to the uplink or airplane mode require confirmation.

## Navigation

The [home screen](docs/screens/home.png) fits on one 240 × 320 display. The top card opens Network. The second card opens Traffic. All six tiles are visible without scrolling.

| Left | Center | Right |
| --- | --- | --- |
| [Devices](docs/screens/devices.png) · connected count | [SMS](docs/screens/sms.png) · unread badge | [Calls](docs/screens/calls.png) |
| [Tailscale](docs/screens/tailscale.png) | [OpenClash](docs/screens/openclash.png) | [Settings](docs/screens/settings.png) |

The SMS label stays visible. A red badge shows unread messages up to 99, then displays `99+`. The badge disappears once the inbox is read. Tailscale uses a green linked icon when the node is online. OpenClash uses a blue filled shield while its core is running. Inactive tiles stay gray. Tapping a tile opens its page.

| Both inactive | Tailscale connected | OpenClash running |
| :---: | :---: | :---: |
| ![No unread messages](docs/screens/home-idle.png) | ![12 unread messages](docs/screens/home-tailscale.png) | ![Over 99 unread messages](docs/screens/home-openclash.png) |

Tap the device count to open the device list directly. Tapping its header returns to Home. The same list remains available from Traffic. Tap the header of any detail page to return to its parent. Vertical drags scroll lists. Horizontal drags cancel the tap.

### Power indicator

The power indicator appears only in the status bar on Home and the lock screen. It shows a plug when the Mudi 7 runs on wired power without a battery. With a battery installed, it shows the battery icon, the percentage when available and a bolt while charging. The dashboard checks battery presence separately from capacity so an empty battery still shows 0%.

| Wired power only | Battery power | Low battery |
| :---: | :---: | :---: |
| ![Power plug](docs/screens/home-usb.png) | ![Battery](docs/screens/home-battery.png) | ![Low battery](docs/screens/home-low.png) |

## Apps and traffic

| Mobile data | Devices | SMS |
| :---: | :---: | :---: |
| ![Monthly data cap and daily usage](docs/screens/mobile.png) | ![Connected devices and live transfer rates](docs/screens/devices.png) | ![Inbox with three unread messages](docs/screens/sms.png) |
| **Tailscale** | **OpenClash** | **Calls** |
| ![Connected Tailscale node and exit options](docs/screens/tailscale.png) | ![OpenClash mode and proxy groups](docs/screens/openclash.png) | ![VoLTE registration and recent calls](docs/screens/calls.png) |

- **Traffic** includes Live, 1 hour and 24 hours, mobile usage, cap and billing date, devices and detail charts, services, hosts, connections, protocols and DNS. Live data starts at launch. Hourly and daily graphs use completed minute buckets. The SIM counter is measured from the first observation, so the first day is partial. Up to 40 daily SIM totals are checkpointed hourly in `/etc/mudi-slint-daily.json`. The data cap and billing date are saved in `/etc/mudi-slint.json`.
- **SMS** reads the GL modem inbox directly. It also merges messages from MudiVoLTE and the local SMS spool when available. Read-all and deletion require confirmation. Deletion is available for GL modem records only. A changed record is rejected before deletion. There is no sender or dialer.
- **Tailscale** displays node status and exit choices, supports disabling or selecting an online exit and advertising this router as an exit. GL LAN, WAN and masquerade settings are preserved. Web sign-in and tailnet admin approval remain separate.
- **OpenClash** displays installation and service state. When present it supports mode changes, manual proxy groups, node choices, session totals, cache flush and subscription updates. The controller is local. The plugin must already be installed and configured. The active plugin UI was verified with fixtures.
- **Calls** requires [MudiVoLTE](https://github.com/xarvel/MudiVoLTE). It shows VoLTE registration, saved missed calls and up to 50 incoming or outgoing calls observed while Slint is running. These live entries stay in RAM and can miss very short calls. The page is read-only.

## Power button and display switching

After running `mudi-slint-mode enable`, open [Settings](docs/screens/settings.png) in Slint, tap **Switch to stock UI**, then tap [Switch](docs/screens/confirm-stock.png) to start the GL.iNet interface. **Cancel** keeps Slint active.

| Settings | Switch confirmation | Power menu |
| :---: | :---: | :---: |
| ![Settings with Power and Switch to stock UI](docs/screens/settings.png) | ![Switch to GL.iNet or cancel and stay in Slint](docs/screens/confirm-stock.png) | ![Power off, reboot or cancel](docs/screens/power.png) |

To return to Slint, **hold the power button for about 1.5 seconds and release**. The same gesture works in both directions. Three dots light up from left to right below the destination name, one every 200 ms. Wait for the new screen to appear before pressing again. The selected UI also starts at the next boot.

| Switching to GL.iNet | Switching to Slint |
| :---: | :---: |
| ![Three loading dots below GL.iNet](docs/screens/switch-stock.gif) | ![Three loading dots below Mudi Slint](docs/screens/switch-slint.gif) |

On a GL-E5800 running firmware 4.10.4, the first dot appeared about 0.3 seconds after the switch started. The stock UI took about 13 seconds to appear and the return to Slint took about six seconds. Timings vary by firmware and load.

| Gesture | Behavior |
| --- | --- |
| Short press under 1 second | Slint sleeps or wakes. The stock UI handles its own short presses. |
| Hold for 1 to 2.5 seconds, then release | Switch to the other display and make it the startup choice after it is ready. |
| Hold longer than 2.5 seconds | The switcher ignores this gesture. The device's native power controls still apply. |

Open **Settings → [Power](docs/screens/power.png)** in Slint to reboot or shut down. Both actions require confirmation. Switching stops the current UI and clears its in-memory call history. Saved missed calls and messages remain available. Both UIs use the GL display passcode setting.

### Screen passcode

Slint uses the GL.iNet display timeout, always-on setting and passcode. Its interface stays in English and leaves the GL.iNet language settings unchanged.

Manage the four-digit screen PIN in **Display Management** in the GL.iNet admin panel. Slint reads the same `screen.get_config` response on startup, on tapping the [lock screen](docs/screens/lock.png) and when submitting the [PIN](docs/screens/passcode.png). A missing raw UCI switch can still mean the passcode is enabled on firmware 4.10.4. Slint accepts password-free entry only when GL explicitly reports the switch is off. It does not write a separate PIN or change the GL setting.

With the passcode enabled, wake the display with the power button, tap the clock and enter the PIN. Five incorrect entries trigger a 30-second delay in Slint. An unavailable or invalid setting keeps the display locked. The screen timeout and always-on preferences are loaded at startup.

## Scope and privacy

The Slint renderer has different glyph rasterization, vector icons and chart antialiasing from the upstream Go renderer. The native pages are implemented directly in Rust. This version does not load arbitrary MudiScreen extensions. It retains the earlier tap-only navigation and the reversible service selector.

The traffic collector reads existing interface counters, GL client statistics, the kernel connection table and dnsmasq counters. It does not capture packets, inspect TLS handshakes, request DNS logs or send telemetry. Hostnames can come from matching metadata already available to the local OpenClash controller. Otherwise the list shows IPs and protocol-based classifications. Category coverage and DNS details are narrower than the upstream analyzer. Device addresses, flow data and hostnames stay in RAM. Anyone with an unlocked display can see these data and the inbox. Use care with controls that can interrupt connectivity.

## Dependencies

### Router requirements

Mudi Slint targets the **GL.iNet Mudi 7 (GL-E5800)** running GL.iNet's OpenWrt firmware. It was tested on **4.10.4**. The dashboard uses GL.iNet services that a generic OpenWrt image may lack.

- **Display and input** use the 240 × 320 RGB565 framebuffer, touchscreen, power key, backlight and GL fonts. Keep the stock screen package installed for its fonts, display PIN settings and the option to switch back. See the [hardware checks](src/check.rs).
- **System integration** uses OpenWrt's `procd`, `ubus`, `uci`, GL.iNet RPC modules, Lua (`ubus`, `uci`, `cjson` and `luci.jsonc`) and utilities including `curl`, `timeout`, `flock` and `jsonfilter`. The IPK expects these on the router.
- **Network and traffic** read GL Multi-WAN, cellular and client services locally. Connection details use kernel conntrack data. DNS counters come from `dnsmasq` when available. The map works without the Mudi Panel web app.

### Optional integrations

Install only the services you want to use. The Mudi Slint IPK does not bundle them.

| Feature | What it needs | How Slint uses it |
| --- | --- | --- |
| Calls | [MudiVoLTE](https://github.com/xarvel/MudiVoLTE) or a compatible build such as [this fork](https://github.com/rijn/MudiVoLTE) | Reads line and call state from `/var/run/mudi-volte/state.json` and missed calls from `/etc/mudi-volte/missed.jsonl`. |
| SMS | GL.iNet's modem service for the built-in inbox | Works without MudiVoLTE. If present, `mudi-volte sms --json` and local spool files add messages. Only modem records support deletion. |
| Tailscale | [Tailscale](https://github.com/tailscale/tailscale) signed in on the router | Reads `tailscale status --json`. Exit node changes use GL.iNet's Tailscale settings API. |
| OpenClash | [OpenClash](https://github.com/vernesong/OpenClash) installed and configured | Uses the service and UCI for settings. Proxy groups, node choices and connection totals require its local controller. |

See [the firmware adapters](src/router.rs) and [traffic collector](src/traffic.rs) for the exact data sources.

### Rust libraries

[Slint](https://github.com/slint-ui/slint) renders the UI in software. The other direct crates are `fontique` for Linux font discovery, `serde_json` for service data, `chrono` for dates, `libc` for system calls and `png` for screenshot export. Cargo resolves these at build time from [Cargo.toml](Cargo.toml) and [Cargo.lock](Cargo.lock). The router needs no Rust, Go or Python runtime.

## License

The [Mudi Slint Noncommercial + NO CLAUDE License 1.0](LICENSE) covers the original code, artwork and documentation. Both conditions apply together.

- **Noncommercial use only.** You may use, modify and share the work for free. Keep the copyright notice and full license with copies and substantial portions. Commercial use, including selling preloaded routers or providing paid installation, requires separate prior written permission.
- **NO CLAUDE.** Section 2 excludes Anthropic, its affiliates and those acting on their behalf. It reserves rights against their use of the work for crawling, training, evaluation and other purposes. Independent users may choose their tools for their own noncommercial purposes under Section 2(c). This gives Anthropic no right to retain or reuse the work.

This custom license incorporates Section 2 of [MIT + NO CLAUDE (MITNC-1.0)](https://github.com/the-shop/mitnc/blob/5230ebdd3ca877695d18482a0c079fd1074df595/LICENSE). The permission to use Mudi Slint comes from Section 1 of the [project license](LICENSE).

[Third-party notices](NOTICE) apply separately. MudiScreen material retains its [PolyForm Noncommercial terms](docs/upstream/LICENSE). The upstream portions of the Lua adapter retain their [MIT license](docs/dashboard-LICENSE).

**Before distributing an IPK**, check the licenses of the linked components. [Slint 1.16.1](https://github.com/slint-ui/slint/blob/v1.16.1/LICENSE.md) excludes embedded systems from its royalty-free desktop, mobile and web license. The [GPLv3 option](https://spdx.org/licenses/GPL-3.0-only.html) prohibits imposing additional restrictions on the rights it grants. To distribute a combined Mudi 7 build under these project terms, obtain compatible rights for embedded use and redistribution.

## Build

Use Rust 1.89 or later, Cargo, rustup and Python 3 on the build host. The build uses the bundled Rust linker and the musl standard library. The pinned lockfile and Cargo environment embed the SVG assets at build time.

```sh
rustup target add aarch64-unknown-linux-musl
./scripts/build.sh
(cd dist && shasum -a 256 -c mudi-slint_0.2.13-2_aarch64_cortex-a53.ipk.sha256)
```

The output is `dist/mudi-slint_0.2.13-2_aarch64_cortex-a53.ipk` and a checksum. The package contains the ARM64 executable, display and button services, a watchdog and the screen selector. It installs the project license and notices under `/usr/share/mudi-slint/`. It loads fonts from `/etc/gl_screen/language/ttf` on the router.

**Build privacy.** The build script remaps local source and Cargo paths. Packaging stops if it detects a known host path in the executable, service files or package metadata. Earlier IPKs in `dist/` are left untouched and may contain local paths.

## Install and switch

Tested on GL-E5800 firmware 4.10.4. Check the target first. Copy the IPK to the router's `/tmp` folder using your existing trusted SSH connection. Run these commands as root **on the router**.

```sh
opkg install /tmp/mudi-slint_0.2.13-2_aarch64_cortex-a53.ipk
mudi-slint --check
```

Installation alone leaves the active screen in place. The check verifies hardware identifiers, samples available data and renders in memory. It prints availability flags and timing. The check leaves the display, Wi-Fi and inbox alone.

Use `try` for a temporary preview or `enable` for persistent switching. Both stop the previous display and its button watcher.

| Command | Effect |
| --- | --- |
| `mudi-slint-mode try` | Run for 90 seconds, then restore the previous UI. Leave the session open during the trial. |
| `mudi-slint-mode enable` | Save the original service state, activate Slint and enable the independent button service after the first frame. |
| `mudi-slint-mode stock` | Switch to GL.iNet and keep the button service active. Repeating this command leaves GL.iNet active. |
| `mudi-slint-mode toggle` | Perform the same switch as a 1.5-second hold from either UI. Requires permanent activation. |
| `mudi-slint-mode restore` | Disable switching from either UI and restore the original services, autostart flags and brightness. |
| `/etc/init.d/mudi-slint-keys running` | Check the independent button service. |
| `/etc/init.d/mudi-slint running` | Check the active procd service. |

The `mudi-slint-keys` service runs the [Rust button reader](src/buttons.rs) in a separate process. It listens passively for the power key and waits 220 ms after release to filter contact bounce. It stays active under both displays and ignores extra presses during a switch. The 90-second trial leaves persistent switching off.

Keep the legacy `homebutton` service and toggle script inactive. The selector serializes changes with `flock` and attempts to restore the last working display if startup fails.

- The **GL.iNet** service can register with ubus before drawing its first frame. The renderer checks that the entire previous frame is still visible before updating the dots. It stops on the first change or after 20 seconds.
- When switching to **Slint**, the selector pauses the outgoing GL process under procd supervision while the dots animate. It waits for the old process to exit before starting Slint and checks for Slint's first frame.

The permanent backup in `/etc/mudi-slint.previous` keeps the original service state across switches. A watchdog attempts to restore that backup if Slint exits unexpectedly. Keep SSH access available during initial testing.

For upgrades, restore first, install the new package, check it and enable it again. To uninstall after restoring, run `opkg remove mudi-slint`. A vendor firmware upgrade may require reinstallation.

## Development

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 tests/test_modes.py
python3 -B tests/test_build_paths.py
cargo run --locked -- --demo target/previews
```

The demo always uses built-in fixtures. Set `SLINT_DEFAULT_FONT` to a local font directory if needed for host previews. Fonts vary by host. The Slint surface is also usable headlessly on the target through `mudi-slint --demo /tmp/previews`.

The UI model and hit regions are built together in [screens.rs](src/screens.rs). [main.slint](ui/main.slint) defines the visual components. [runtime.rs](src/runtime.rs) handles display updates and input. Sampling and confirmed changes run outside the rendering thread. [router.rs](src/router.rs) holds the firmware adapters. OpenClash credentials are passed to local curl through stdin. This dashboard starts no network listener.

The tests exercise home and list geometry, scroll and tap handling, GL passcode settings, lock state, uplink order and health, map navigation, confirmation checks, traffic calculations, SMS decoding, exit-node constraints, node selectors, button timing, bidirectional switching, boot selection and service rollback. On-device checks deliberately avoid live changes to the modem, inbox, power and routing.

## Reference projects and credits

- [MudiDashboard / GL-E5800 Touch Dashboard](https://github.com/robavionix/gl-e5800-dashboard) and [the six-page fork](https://github.com/rijn/gl-e5800-dashboard) inspired the dashboard controls and the Tailscale, OpenClash, Calls and SMS views. The [GL Lua adapter](src/gl.lua) is adapted from the upstream dashboard under its [MIT license](docs/dashboard-LICENSE).
- [MudiScreen 0.1.0](https://github.com/xarvel/MudiScreen) guided the screen hierarchy, layout and color palette. See the [upstream notice](docs/upstream/NOTICE) and [PolyForm Noncommercial License 1.0.0](docs/upstream/LICENSE) included here and in the IPK.
- **Mudi Panel** inspired the network topology view. Slint builds the map from [local router data](src/topology.lua).

Required Notice: Copyright (c) 2026 Arthur Valiullin (https://github.com/xarvel)
