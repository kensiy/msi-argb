# MSI-ARGB

**English** · [简体中文](README.zh-CN.md)

MSI-ARGB controls RGB and ARGB lighting on MSI motherboards running Windows. Preview and change individual headers in a native Direct2D and DirectWrite interface, or use the command line. The app is written in Rust. Native HID mode works without MSI Center, OpenRGB, extra drivers or a background service.

This is an independent community project, unaffiliated with MSI. Check your exact board name and headers in the [compatibility list](MSI-ARGB-Models.csv) before use. Most profiles have only been tested with simulated reports.

## Quick start

Download a ZIP from the [latest release](https://github.com/kensiy/msi-argb/releases/latest) and extract it. Run **`msi-argb-gui.exe`** for the desktop app or `msi-argb.exe` for the command line.

| Windows system type | ZIP suffix | Lighting control |
| --- | --- | --- |
| **64-bit Intel or AMD** (most PCs) | `Windows-x64.zip` | Native HID and optional MSI SDK |
| 32-bit Intel or AMD | `Windows-x86.zip` | Native HID |
| 64-bit ARM | `Windows-arm64.zip` | Native HID, experimental |

Check **Settings → System → About → System type** if unsure. The ARM64 build is cross-compiled and has not been tested on an ARM device. All builds require a compatible board and controller. To verify the download, compare `Get-FileHash .\<file>.zip -Algorithm SHA256` with `SHA256SUMS.txt` on the release page.

### Build from source

Install Git, Rust 1.89 or newer and a Windows linker for your Rust toolchain. Then run these commands in PowerShell.

```powershell
git clone https://github.com/kensiy/msi-argb.git
cd msi-argb
.\build.ps1
.\dist\msi-argb.exe status
.\dist\msi-argb-gui.exe
```

`status` only reads settings. In the GUI, edit a header and click **Apply to** to write the effect. The LED power and **Power cycle** buttons act immediately.

## Change language

On first launch, the app uses Simplified Chinese if the Windows display language is Chinese. Otherwise it uses English. Click **English** or **中文** in the upper-right corner to switch. You can also focus the button with Tab and press Enter or Space. Your selection, preview and unsaved edits stay in place. Switching languages does not write to the controller.

The GUI and CLI share the preference in `%LOCALAPPDATA%\MSI-ARGB\language.txt`. To override it for one run, place `--lang en` or `--lang zh` before the command. This leaves the saved preference unchanged. You can combine `--lang` and `--sdk` in either order before the command.

Run the following examples in the folder containing the executables. If you built from source, run `cd .\dist` first.

```powershell
.\msi-argb-gui.exe --lang en
.\msi-argb.exe --lang zh status
.\msi-argb.exe --lang en --help
```

Header names, hex colors, command arguments and the output of `models` stay the same in both languages.

## Motherboard coverage

The native profiles cover **183 exact motherboard models**. Of these, 181 have controllable ARGB headers and two have RGB only. The [model list](MSI-ARGB-Models.csv) shows report size, fan preview count, ARGB count, header names and verification status. Run `msi-argb.exe models` for the list of native profiles.

All profiles have simulation coverage. Only **MAG B550M MORTAR MAX WIFI (MS-7C94)** has been tested on physical hardware. Firmware revisions may use different layouts, even within the same series.

| Native controller | Models | Coverage |
| --- | ---: | --- |
| 112 bytes, 0x52 | 2 | Selected B360 and H370 boards |
| 162 bytes, 0x52 | 9 | Selected Z390, B450 and X399 boards |
| 185 bytes, 0x52 | 124 | Selected B550, X570, Z490, Z690, B650, Z790 and other boards |
| Dual 185 bytes, 0x52 | 3 | MEG Z690 GODLIKE, MEG X670E GODLIKE, MEG Z790 GODLIKE |
| 290 bytes, 0x50 | 45 | Selected Z890, B860, X870, X870E, B850 and B840 boards |

The app checks the manufacturer, exact board model, USB IDs, HID usage, report ID and actual length. The generic USB ID `0DB0:0076` also requires a matching four-character serial prefix. Dual-controller boards must match both HID devices. The app stops if the report layout is incompatible. Boards without a native profile can try the optional SDK mode below.

## Using the GUI

![English view with three independent header effects and the language button at the top right](preview.en.png)

1. Open `msi-argb-gui.exe`. **Each controllable lighting header has one fan preview.** Multiple fans on a hub or daisy chain share one output. Even an unused header has settings. The app cannot count physical fans.
2. Select a fan on the left or a header name on the right. Use **All** or **All ARGB** to edit a group. These options appear only when the grouping is useful. If the settings differ, choose an effect before applying it to the group.
3. Select an effect, then use a swatch, the color picker or a six-digit hex value. Only the selected headers preview your changes. Selecting another fan, reselecting a target or pressing F5 reloads device settings and discards pending edits.
4. Click **Apply to** and check the result. Native mode uses temporary settings and does not request a write to controller flash. If the returned values differ, refresh and check them. The app does not automatically repeat a write.
5. Turning **LED power** off darkens all rings. Supported single-controller 185-byte and 290-byte boards must pass a 64-byte status check before a change. Legacy, dual-controller and SDK modes lack master power control. To turn off all headers there, select **All** and apply **Off**. This changes their effects.

The app reads the controller on startup, refresh and after applying changes. While visible, native mode checks header settings about every five seconds and preserves any preview you are editing. Power uses a separate request. Press F5 if another app changed it. Hover over a fan to see the reported values. Other lighting apps can overwrite your changes.

**What the preview shows.** Each ring uses its header’s reported effect, color, speed and brightness. Breathing, flashing and rainbow effects are simulated. The app cannot measure LED output or match the hardware animation phase. Automatic colors and unknown effects may have no reliable color value, so the ring stays dark with a text label. The blades keep spinning at a constant speed even when the LEDs are off. Minimizing pauses drawing and releases the graphics cache after 1.5 seconds. The app does not read or adjust physical fan speed.

## Header and controller limits

- JRAINBOW and JARGB_V2 are addressable headers. JARGB_V2 uses Gen1-compatible effects. The app does not switch Gen2 modes, change LED counts or send per-LED data. Gen2-only devices may ignore these reports.
- JRGB is a conventional RGB header. Rainbow Wave is unavailable on a single JRGB output. Where two JRGB headers share a sync bit, the app preserves the other output’s effective settings or refuses to unlink them if it cannot.
- On single-controller 185-byte boards, **All** uses the motherboard sync group. This may also change other lights linked to that group. Other native protocols update the configured external headers and retain hidden areas. Dual controllers resend the unchanged secondary settings along with the primary report. The two transfers are not atomic.
- The 290-byte protocol supports Static, Breathing, Rainbow Wave, Lightning and Off. Brightness changes in 20% steps. Other controllers vary in their effects and adjustment ranges.
- Native mode only controls identified standard lighting headers. It does not create previews for JAF, JCORSAIR, onboard zones, memory, graphics cards or other peripherals.

## PowerShell CLI

These examples only read settings or preview a change. Use `status` to find the available header names.

```powershell
.\msi-argb.exe models
.\msi-argb.exe status
.\msi-argb.exe status --hex
.\msi-argb.exe power
.\msi-argb.exe set jrainbow1 breathing 33CCFF --speed 1 --dry-run
.\msi-argb.exe set argb static FF8800 --brightness 5 --dry-run
```

Removing `--dry-run` requests a write. Target `all`, `argb` or a header such as `jrainbow2`, `jargb_v2_1` or `jrgb1`. The effects `static`, `breathing`, `flashing`, `double-flash` and `lightning` require an RRGGBB color. The effects `rainbow-wave` and `off` take no color. Brightness ranges from 0 to 10 and speed from 0 to 2. The 290-byte protocol rounds odd brightness levels up to the next even level.

`power on`, `power off` and `power cycle` affect the entire controller. Exit codes are 0 for success, 1 for a device error and 2 for an argument error.

## Troubleshooting

**LED power is on, but the lights stay dark after startup or resume.** Press F5 to refresh. If the power state is confirmed, click **Power cycle**. The app turns the LEDs off for three seconds, turns them back on and verifies the header settings. Let it finish. It leaves pending edits unapplied.

**No headers appear.** Run `msi-argb.exe status` and compare the full model name with the compatibility list. The app stops if it cannot verify the board, HID device or report. For unlisted boards, try SDK mode below.

**The language changes back after a restart.** Check write access to `%LOCALAPPDATA%\MSI-ARGB`. If saving fails, your selection still works for this session. To follow Windows again, close the app and remove `language.txt` from that folder.

## Optional MSI SDK mode (experimental, x64 build only)

This mode is for testing additional boards. It requires the Mystic Light component of MSI Center and the [official MSI SDK](https://www.msi.com/Landing/mystic-light-rgb-gaming-pc/download). The MSI DLL is distributed separately. Run `.\install-sdk.ps1` to download SDK 1.0.0.08 from MSI, verify its SHA-256 digest and place the x64 DLL beside the executables. The script will not overwrite a different version.

Unlisted boards try the installed SDK. For a known board, run `.\msi-argb.exe --sdk status` or `.\msi-argb-gui.exe --sdk` to test this path. The app uses only individually named headers reported by the SDK, skipping index 0 and ambiguous zones. The SDK applies changes sequentially, so a failure can leave a group partly updated. Simulations passed, but physical enumeration timed out locally with code `-2`. Hardware writes via the SDK remain unverified. Native mode is independent of the SDK.

## Implementation and verification

- Board and header data comes from MSI specifications and local Mystic Light 3.0.39.3 controller metadata, cross-checked against the [OpenRGB MSI controller implementation](https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController). References include MSI’s [B550M MORTAR MAX WIFI](https://www.msi.com/Motherboard/MAG-B550M-MORTAR-MAX-WIFI/Specification), [B650 TOMAHAWK WIFI](https://www.msi.com/Motherboard/MAG-B650-TOMAHAWK-WIFI/Specification) and [X870 TOMAHAWK WIFI](https://www.msi.com/Motherboard/MAG-X870-TOMAHAWK-WIFI/Specification) specifications and the [SDK developer guide](https://storage-asset.msi.com/files/pdf/Mystic_Light_Software_Development_Kit.pdf).
- The tested MS-7C94 uses USB `1462:7C94` and a 185-byte `0x52` report. JRGB1, JRAINBOW1, JRAINBOW2 and the sync group start at offsets 1, 31, 42 and 74. Native writes read the latest settings and send the current and modified reports with both save flags cleared. Master power uses `01 BA` to query, `01 BB` to switch and byte 6 (zero-based) for the state. The app performs no firmware updates, resets or flashing.
- Tests cover model matching, header addresses, untouched outputs, malformed reports, send order, readback, the mock SDK, dynamic layouts, language switching and independent animations. Physical checks on the local board covered HID reads and writes, power recovery and three-header readback. Other models still need hardware testing.

## Source and builds

On Windows with Rust 1.89 or newer, `.\build.ps1` runs the tests, builds both programs and exports the model list from the CLI. You can also build directly with Cargo.

```powershell
cargo test --release --locked
cargo build --release --locked --bins
cargo build --release --locked --no-default-features --bin msi-argb
```

To build all three release packages on x64 Windows, add the `bin` directory of [LLVM-MinGW (UCRT)](https://github.com/mstorsjo/llvm-mingw/releases) to `PATH`. With a current stable Rust toolchain, run the following in PowerShell.

```powershell
rustup target add x86_64-pc-windows-gnullvm i686-pc-windows-gnullvm aarch64-pc-windows-gnullvm
.\build.ps1 -ReleasePackages
```

The script runs the x64 and x86 tests, compiles the ARM64 tests, checks both executables in each package for the correct architecture and writes three ZIPs and `SHA256SUMS.txt` to `dist\v<version>\`.

`profiles.rs`, `modern_models.rs`, `legacy.rs` and `dual.rs` hold the board mappings. `channel.rs` describes header state. `windows.rs`, `windows/power.rs`, `protocol.rs`, `modern.rs`, `sdk.rs` and their submodules handle communication. `language.rs` manages preferences, launch options and bilingual errors. `panel.rs`, `layout.rs`, `view.rs`, `fan.rs`, `graphics.rs` and `window.rs` implement the UI and animations.

If you use the Rust library, version 0.4.0 changes the error type of device and protocol functions to `msi_argb::Error`. Use `error.text(Language::English)` to read an English error. The default `Display` implementation still uses Chinese. Call `Device::open_with_sdk(true)` to request the SDK explicitly.

## License

The project code is available under the [MIT License](LICENSE). Obtain the optional MSI SDK separately. This repository does not include MSI binaries. MSI and Mystic Light are trademarks of their respective owners.
