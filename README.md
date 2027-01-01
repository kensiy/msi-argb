# MSI-ARGB

**English** · [简体中文](README.zh-CN.md)

MSI-ARGB controls RGB and ARGB lighting on MSI motherboards running Windows. Preview each header separately or apply one effect to a group. Native HID mode works without MSI Center or a background service.

## Quick start

1. Check your exact motherboard and headers in the [compatibility list](MSI-ARGB-Models.csv).
2. Download the [latest release](https://github.com/kensiy/msi-argb/releases/latest) for your Windows system type, extract the ZIP and run **`msi-argb-gui.exe`**.

| Windows system type | ZIP suffix |
| --- | --- |
| 64-bit Intel or AMD (most PCs) | `Windows-x64.zip` |
| 32-bit Intel or AMD | `Windows-x86.zip` |
| ARM64 (untested on hardware) | `Windows-arm64.zip` |

Find your system type under **Settings → System → About**. To verify a download, compare `Get-FileHash .\<file>.zip -Algorithm SHA256` with `SHA256SUMS.txt` on the release page.

## Lighting controls

![Three motherboard headers with independent lighting previews](preview.en.png)

Each fan preview represents a lighting header, including unused headers. Fans connected to the same header share one effect. The animation does not indicate actual fan speed.

1. Select a fan or header. For group changes, choose **All** or **All ARGB** when available.
2. Choose an effect such as Static, Breathing or Rainbow Wave. Adjust the available color, brightness and speed controls.
3. Click **Apply to…** to send the settings. Reselecting a header, switching targets or pressing **F5** discards pending edits.

**LED power** and **Power cycle** act immediately without applying your preview. If these controls are unavailable, you can turn the lights off by applying **Off**. This replaces the selected effects.

Use the upper-right **English** or **中文** button to set the language for both the app and CLI.

## Compatibility

Native mode has profiles for **183 motherboard models** (181 with ARGB, 2 with RGB only). Only the **MAG B550M MORTAR MAX WIFI (MS-7C94)** has been tested on hardware. Testing for the other models is limited to simulation.

- **JRAINBOW / JARGB_V2** support ARGB effects. JARGB_V2 uses Gen1 compatibility mode. Gen2-only devices may not respond. Per-LED control is unavailable.
- **JRGB** supports conventional RGB. A single JRGB header cannot display Rainbow Wave.
- **All** can also affect other lights in the motherboard sync group on some boards.

## Troubleshooting

- **Lights stay dark after startup or resume.** Press **F5**. If **LED power** is already on, click **Power cycle**. The app switches the LEDs off for three seconds and back on without changing header settings.
- **No headers appear.** Run `.\msi-argb.exe status` and check the reported model against the compatibility list. Unlisted boards can try the experimental SDK on x64.
- **Settings revert.** Native settings are temporary. Check whether another lighting app is overriding them.

## PowerShell

Run these commands from the app folder. Use a header name from `status`, `argb` for all ARGB headers, or `all` for every header.

```powershell
.\msi-argb.exe status
.\msi-argb.exe power
.\msi-argb.exe set jrainbow1 breathing 33CCFF --speed 1 --dry-run
.\msi-argb.exe set argb static FF8800 --brightness 5 --dry-run
```

Remove `--dry-run` to apply an effect. Brightness ranges from 0 to 10 and speed from 0 to 2 for animated effects. Run `.\msi-argb.exe --help` for all commands and effects.

## MSI SDK (experimental, x64 only)

Install Mystic Light in MSI Center. Save [`install-sdk.ps1`](https://github.com/kensiy/msi-argb/raw/refs/heads/main/install-sdk.ps1) beside the executables and run `.\install-sdk.ps1` to install the [MSI SDK](https://www.msi.com/Landing/mystic-light-rgb-gaming-pc/download). Test detection with `.\msi-argb.exe --sdk status` or launch `.\msi-argb-gui.exe --sdk`.

SDK writes are unverified on hardware. A failed group update can leave some headers changed.

## Build from source

Install Git, Rust 1.89 or newer and a compatible Windows linker. Run these commands in PowerShell to test the app and build it in `dist\`.

```powershell
git clone https://github.com/kensiy/msi-argb.git
cd msi-argb
.\build.ps1
```

To build all three architectures on x64 Windows, use the current stable Rust toolchain and add the `bin` directory of [LLVM-MinGW (UCRT)](https://github.com/mstorsjo/llvm-mingw/releases) to `PATH`.

```powershell
rustup target add x86_64-pc-windows-gnullvm i686-pc-windows-gnullvm aarch64-pc-windows-gnullvm
.\build.ps1 -ReleasePackages
```

## Credits and license

Board profiles draw on MSI specifications and Mystic Light data, cross-checked against [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController).

[MIT License](LICENSE) · Independent project, unaffiliated with MSI.
