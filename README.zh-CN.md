# MSI-ARGB

[English](README.md) · **简体中文**

在 Windows 上控制微星主板的 RGB 和 ARGB 灯效。可单独预览每个接口，也可批量设置。原生 HID 模式无需安装 MSI Center 或后台服务。

## 快速开始

1. 在[兼容性清单](MSI-ARGB-Models.csv)中核对主板完整型号和灯光接口。
2. 从[最新发布页](https://github.com/kensiy/msi-argb/releases/latest)下载对应系统的压缩包，解压后双击 **`msi-argb-gui.exe`**。

| Windows 系统类型 | 文件名后缀 |
| --- | --- |
| 64 位 Intel 或 AMD（大多数电脑） | `Windows-x64.zip` |
| 32 位 Intel 或 AMD | `Windows-x86.zip` |
| ARM64（未实机验证） | `Windows-arm64.zip` |

在“设置 → 系统 → 关于”中查看系统类型。如需校验下载文件，可将 `Get-FileHash .\<文件名>.zip -Algorithm SHA256` 的结果与发布页的 `SHA256SUMS.txt` 比对。

## 调节灯效

![三个主板接口各自的灯效预览](preview.png)

每个灯光接口对应一个风扇预览，空接口也会显示。接在同一接口上的风扇共用灯效。动画仅模拟灯效，扇叶转速与实际风扇无关。

1. 点击风扇或接口名。若界面显示“全部”或“全部 ARGB”，可选中相应分组批量设置。
2. 选择常亮、呼吸、彩虹波等灯效，按需调整颜色、亮度或速度。
3. 点击“应用到…”写入设置。切换接口、重新选择同一接口或按 **F5** 刷新都会放弃未应用的修改。

“总开关”和“重新点亮”立即生效，不会应用预览中的修改。若总开关不可用，可选择“关闭”并应用，这会替换所选接口的原有灯效。

点击右上角的 **English** 或 **中文** 可切换界面和命令行的语言。

## 兼容性

原生模式收录 **183 款主板**，其中 181 款有 ARGB 接口，2 款仅有 RGB 接口。目前仅 **MAG B550M MORTAR MAX WIFI (MS-7C94)** 通过实机验证，其余型号只做过模拟测试。

- **JRAINBOW / JARGB_V2** 支持 ARGB 灯效。JARGB_V2 使用 Gen1 兼容模式，仅支持 Gen2 的设备可能不响应。暂不支持逐灯控制。
- **JRGB** 支持普通 RGB 灯效，单个 JRGB 接口不支持彩虹波。
- 部分主板上，选择“全部”也会影响主板同步组中的其他灯光。

## 常见问题

- **开机或唤醒后灯不亮。** 按 **F5** 刷新。若总开关显示已开启，点击“重新点亮”，等待程序关灯 3 秒后自动开启。各接口的灯效设置会保留。
- **没有显示接口。** 运行 `.\msi-argb.exe status`，对照兼容性清单核对主板型号。未收录的型号可在 x64 版尝试下方的 SDK 模式。
- **灯效恢复原样。** 原生模式的设置只临时生效，请检查是否有其他灯控软件覆盖了设置。

## PowerShell 命令行

在程序所在目录运行。目标可填写 `status` 列出的接口名、`argb`（所有 ARGB 接口）或 `all`（全部接口）。

```powershell
.\msi-argb.exe status
.\msi-argb.exe power
.\msi-argb.exe set jrainbow1 breathing 33CCFF --speed 1 --dry-run
.\msi-argb.exe set argb static FF8800 --brightness 5 --dry-run
```

去掉 `--dry-run` 即可应用灯效。亮度范围为 0–10，动态灯效的速度范围为 0–2。运行 `.\msi-argb.exe --help` 查看完整命令和灯效列表。

## 微星 SDK（实验性，仅限 x64）

在 MSI Center 中安装 Mystic Light。将 [`install-sdk.ps1`](https://github.com/kensiy/msi-argb/raw/refs/heads/main/install-sdk.ps1) 下载到程序目录，运行 `.\install-sdk.ps1` 安装[微星 SDK](https://www.msi.com/Landing/mystic-light-rgb-gaming-pc/download)。用 `.\msi-argb.exe --sdk status` 检测设备，或用 `.\msi-argb-gui.exe --sdk` 启动界面。

SDK 写入尚未通过实机验证。批量设置中途失败时，部分接口可能已生效。

## 从源码构建

在 Windows 上安装 Git、Rust 1.89 或更新版本及配套链接器。在 PowerShell 中执行以下命令，测试通过后可在 `dist\` 目录找到程序。

```powershell
git clone https://github.com/kensiy/msi-argb.git
cd msi-argb
.\build.ps1
```

如需在 x64 Windows 上为三种架构打包，使用当前稳定版 Rust，并将 [LLVM-MinGW（UCRT）](https://github.com/mstorsjo/llvm-mingw/releases) 的 `bin` 目录加入 `PATH`。

```powershell
rustup target add x86_64-pc-windows-gnullvm i686-pc-windows-gnullvm aarch64-pc-windows-gnullvm
.\build.ps1 -ReleasePackages
```

## 致谢与许可

主板配置来自微星规格和 Mystic Light 数据，并参考了 [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController) 的控制器实现。

[MIT 许可证](LICENSE) · 本项目由社区独立开发，未获微星官方认证。
