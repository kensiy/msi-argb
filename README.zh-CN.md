# MSI-ARGB

[English](README.md) · **简体中文**

MSI-ARGB 是用 Rust 编写的微星主板灯效控制器，运行于 Windows。你可以在 Direct2D 和 DirectWrite 桌面界面中分别预览、调节各路 RGB 和 ARGB 灯光，也可以使用命令行。原生 HID 模式无需安装 MSI Center、OpenRGB、额外驱动或后台服务。

这是独立社区项目，未获微星官方认证。首次使用请先查看 [主板兼容性清单](MSI-ARGB-Models.csv)，核对完整型号及接口。清单中的大多数型号仅通过模拟测试。

## 快速开始

从[最新发布页](https://github.com/kensiy/msi-argb/releases/latest)下载对应的 ZIP 并解压。双击 **`msi-argb-gui.exe`** 打开图形界面。命令行工具 `msi-argb.exe` 位于同一目录。

| Windows 系统类型 | 压缩包文件名后缀 | 灯控方式 |
| --- | --- | --- |
| **64 位 Intel 或 AMD**（大多数电脑） | `Windows-x64.zip` | 原生 HID、可选微星 SDK |
| 32 位 Intel 或 AMD | `Windows-x86.zip` | 原生 HID |
| 64 位 ARM | `Windows-arm64.zip` | 原生 HID，实验性 |

可在“设置 → 系统 → 关于 → 系统类型”中查看架构。ARM64 版通过交叉编译生成，尚未在 ARM 设备上实测。各版本都需要兼容的主板和灯控芯片。下载后可用 `Get-FileHash .\<文件名>.zip -Algorithm SHA256` 与发布页的 `SHA256SUMS.txt` 核对。

### 从源码构建

在装好 Git、Rust 1.89 或更新版本和相应 Windows 链接工具后，在 PowerShell 中运行以下命令。

```powershell
git clone https://github.com/kensiy/msi-argb.git
cd msi-argb
.\build.ps1
.\dist\msi-argb.exe status
.\dist\msi-argb-gui.exe
```

`status` 只读取配置。界面会显示可控接口和各路设置，修改灯效后点击“应用”才会写入。总开关和“重新点亮”按钮会立即操作设备。

## 切换语言

首次启动时，中文 Windows 显示中文，其他系统语言显示英文。点击窗口右上角的 **English** 或 **中文** 即可切换，也可以用 Tab 选中该按钮后按 Enter 或空格键。切换会保留所选接口、预览和未应用的编辑，不会向设备写入设置。

桌面版和命令行共用 `%LOCALAPPDATA%\MSI-ARGB\language.txt` 中的语言偏好。要临时指定语言，在命令前加 `--lang en` 或 `--lang zh`。这个参数不会修改已保存的偏好，和 `--sdk` 可按任意顺序放在命令前。

以下示例均在 EXE 所在目录中运行。从源码构建后，请先执行 `cd .\dist`。

```powershell
.\msi-argb-gui.exe --lang en
.\msi-argb.exe --lang zh status
.\msi-argb.exe --lang en --help
```

接口名、十六进制色值、命令参数及 `models` 输出在两种语言下相同。

## 主板范围

本版收录 **183 个完整主板型号**。其中 181 个配置有可控 ARGB，另外 2 个只有普通 RGB。发行包中的 [MSI-ARGB-Models.csv](MSI-ARGB-Models.csv) 列出每个型号的报文长度、风扇预览数量、ARGB 数量、接口名及验证状态。命令行 `msi-argb.exe models` 也可查看。表内配置经过模拟报文测试，目前只有 **MAG B550M MORTAR MAX WIFI (MS-7C94)** 做过本机硬件验证。不同固件可能返回其他布局，无法保证任一系列的所有版本都能使用。

| 原生控制器 | 型号数 | 控制范围 |
| --- | ---: | --- |
| 112 字节，0x52 | 2 | B360、H370 的指定型号 |
| 162 字节，0x52 | 9 | 部分 Z390、B450、X399 |
| 185 字节，0x52 | 124 | 部分 B550、X570、Z490、Z690、B650、Z790 等 |
| 双 185 字节，0x52 | 3 | MEG Z690 GODLIKE、MEG X670E GODLIKE、MEG Z790 GODLIKE |
| 290 字节，0x50 | 45 | 部分 Z890、B860、X870、X870E、B850、B840 |

程序核对主板厂商、完整型号、USB 标识、HID 用途、报文 ID 与实际长度。通用 USB 标识 `0DB0:0076` 还要核对序列号前四位。双控制器型号需同时匹配指定的主、副 HID。没有原生配置的主板可以尝试下方的官方 SDK 方案。报文结构不符时停止操作。

## 使用界面

![中文界面中的三路独立灯效和右上角的 English 按钮](preview.png)

1. 打开 `msi-argb-gui.exe`。**每个可控灯光接口显示一个风扇**。一拖多集线器和串联风扇共用一个主板输出时仅显示一个。空接口也有控制器设置，程序无法判断实际接了几个风扇。
2. 点击左侧风扇或右侧接口名，载入该接口设置。需要同时调色时选“全部”或“全部 ARGB”。仅在分组有意义时才显示相应按钮。若所选各路灯效不同，先选定要统一应用的效果。
3. 选择灯效，通过色块、调色板或六位色值调整颜色。只有本次选中的接口会显示待应用预览。点击其他风扇、再次选择范围或按 F5 会重新载入对应的设备设置，放弃未应用的改动。
4. 点击“应用到…”后查看回读结果。原生模式使用临时设置，不请求保存到控制器闪存。若显示回读不一致，请刷新后确认。软件不会自动重发修改命令。
5. 总开关关闭时所有灯环保持熄灭。支持总开关查询的单控 185 和 290 字节配置需先通过 64 字节状态校验，才会执行开关命令。旧款、双控和 SDK 模式未开放总开关。可选“全部”并应用“关闭”来熄灭各路，此操作会改变灯效设置。

启动、手动刷新和应用后从控制器回读。窗口可见时，原生模式每约 5 秒只读一次分区设置，保留正在编辑的预览。总开关通过单独的请求查询，其他软件切换电源后可按 F5 更新。指向风扇可查看回读详情。多个灯控软件同时运行时，后写入的设置可能覆盖前一次修改。

**预览的含义**　程序显示控制器回报的颜色、灯效、速度和亮度。呼吸、闪烁和彩虹波按照各路参数模拟，无法测量灯珠实际颜色或跟踪硬件动画的瞬时相位。固件自动配色或未知灯效没有可靠单色值时显示文字提示，灯环保持暗色。扇叶持续匀速旋转，与灯光是否关闭无关。最小化后停绘并在 1.5 秒后释放图形缓存。程序不读取或调节实际风扇转速。

## 接口和控制限制

- JRAINBOW 和 JARGB_V2 对应可寻址灯光接口。JARGB_V2 使用常规 Gen1 兼容灯效。不会切换 Gen2 模式、重配灯珠数量或发送逐灯数据。Gen2 专用设备可能无法响应常规报文。
- JRGB 是普通 RGB 接口。单独选择 JRGB 时不能应用彩虹波。部分型号的两个 JRGB 共用同步开关，程序会尝试保留另一路的有效灯效。无法保留时会拒绝解除同步。
- 单控 185 字节的“全部”使用主板同步组，可能影响已跟随同步组的其他灯光。其他原生协议按已配置的外接接口分别更新，保留隐藏区域的数据。双控制器会把副控原有配置随主控一并发送，两路传输无法保证原子性。
- 290 字节协议支持常亮、呼吸、彩虹波、闪电和关闭。亮度按 20% 调节。其他控制器的灯效和档位取决于设备支持情况。
- 原生模式只控制已确认的标准灯光接口。没有为 JAF、JCORSAIR、板载灯区、内存、显卡或其他外设生成虚拟风扇。

## PowerShell 命令行

以下示例仅查询或预演。可用的具体接口名以 `status` 为准。

```powershell
.\msi-argb.exe models
.\msi-argb.exe status
.\msi-argb.exe status --hex
.\msi-argb.exe power
.\msi-argb.exe set jrainbow1 breathing 33CCFF --speed 1 --dry-run
.\msi-argb.exe set argb static FF8800 --brightness 5 --dry-run
```

去掉 `--dry-run` 会申请写入。目标为 `all`、`argb` 或单独接口名，如 `jrainbow2`、`jargb_v2_1`、`jrgb1`。支持的单色效果有 `static`、`breathing`、`flashing`、`double-flash`、`lightning`，需提供 RRGGBB。`rainbow-wave` 和 `off` 无需颜色。亮度 0 至 10，速度 0 至 2。290 字节协议将奇数亮度向上取到最近的偶数档。`power on`、`power off` 和 `power cycle` 会操作整个控制器的灯光电源。退出码 0 表示成功，1 表示设备错误，2 表示参数错误。

## 常见问题

**开机或唤醒后显示已开启，为什么灯仍然全黑？** 按 F5 刷新。若已确认总开关状态，可点击“重新点亮”。程序会关闭所有 LED，等待 3 秒后重新开启并核对各路设置。期间请勿中断。此操作不会应用正在编辑的灯效。

**为什么没有显示接口？** 先运行 `msi-argb.exe status`，将完整型号与兼容性清单核对。主板型号、HID 设备或报文无法确认时，程序会停止操作。未收录的型号可尝试下方的 SDK 模式。

**为什么重启后又回到原来的语言？** 检查用户是否可以写入 `%LOCALAPPDATA%\MSI-ARGB`。保存失败时，本次切换仍然有效。要恢复跟随系统语言，关闭程序后移除该目录中的 `language.txt`。

## 可选的官方 SDK 兼容模式（实验性，仅限 x64 版）

仅在需要测试额外主板时使用。此路径需要 MSI Center 的 Mystic Light 组件和[微星官方 SDK](https://www.msi.com/Landing/mystic-light-rgb-gaming-pc/download)。发行包没有附带微星 DLL。运行 `.\install-sdk.ps1` 会从微星官网下载 1.0.0.08，验证 SHA-256 后把 x64 DLL 放在 EXE 旁，不覆盖已有的其他版本。

表外主板会尝试加载已安装的 SDK。已知型号可用 `.\msi-argb.exe --sdk status` 或 `.\msi-argb-gui.exe --sdk` 单独测试。仅使用 SDK 明确返回的独立接口名，跳过索引 0 和无法确认的灯区。多路设置由 SDK 逐项执行，中途错误可能造成部分生效。此模式的模拟测试通过，本机实际调用在设备枚举时返回超时（-2），未验证其硬件写入能力。原生模式不受影响。

## 实现与验证

- 板型与接口来自微星主板规格及本机 Mystic Light 3.0.39.3 的控制器元数据，结合 [OpenRGB 的 MSI 控制器资料](https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController) 核对。可查阅微星的 [B550M MORTAR MAX WIFI 规格](https://www.msi.com/Motherboard/MAG-B550M-MORTAR-MAX-WIFI/Specification)、[B650 TOMAHAWK WIFI 规格](https://www.msi.com/Motherboard/MAG-B650-TOMAHAWK-WIFI/Specification)、[X870 TOMAHAWK WIFI 规格](https://www.msi.com/Motherboard/MAG-X870-TOMAHAWK-WIFI/Specification) 和 [SDK 开发指南](https://storage-asset.msi.com/files/pdf/Mystic_Light_Software_Development_Kit.pdf)。
- 本机 MS-7C94 使用 1462:7C94，0x52 共 185 字节。JRGB1、JRAINBOW1、JRAINBOW2、同步区分别从字节 1、31、42、74 开始。原生应用先读取最新配置，再发送当前帧和修改帧，保存位均为 0。总开关查询为 01 BA，切换为 01 BB，状态在第 6 字节（从 0 计数）。不会执行升级、重置或固件烧录。
- 测试覆盖型号匹配、接口地址、未选接口保持不变、拒绝异常报文、发送顺序、回读校验、模拟 SDK、动态布局、语言切换和独立动画。实机验证包括本机的 HID 读写、总开关恢复和新版三路界面回读。其他型号尚待硬件验证。

## 源码与构建

在 Windows 下使用 Rust 1.89 或更新版。`.\build.ps1` 会测试、生成两个程序并从实际二进制导出型号清单。亦可运行下列命令。

```powershell
cargo test --release --locked
cargo build --release --locked --bins
cargo build --release --locked --no-default-features --bin msi-argb
```

要在 x64 Windows 上为三种架构打包，请将 [LLVM-MinGW（UCRT）](https://github.com/mstorsjo/llvm-mingw/releases) 的 `bin` 目录加入 `PATH`，使用当前稳定版 Rust，在 PowerShell 中运行以下命令。

```powershell
rustup target add x86_64-pc-windows-gnullvm i686-pc-windows-gnullvm aarch64-pc-windows-gnullvm
.\build.ps1 -ReleasePackages
```

脚本运行 x64 和 x86 测试，编译 ARM64 测试并核对每个包内两个程序的架构，在 `dist\v<版本号>\` 下生成三个 ZIP 和 `SHA256SUMS.txt`。

`profiles.rs`、`modern_models.rs`、`legacy.rs` 和 `dual.rs` 保存各板型映射。`channel.rs` 提供通用接口状态。`windows.rs`、`windows/power.rs`、`protocol.rs`、`modern.rs`、`sdk.rs` 及子模块负责通信。`language.rs` 管理语言偏好、启动选项和双语错误。`panel.rs`、`layout.rs`、`view.rs`、`fan.rs`、`graphics.rs` 和 `window.rs` 负责控制面板与动画。

如果在 Rust 项目中调用本库，注意 0.4.0 的设备和协议函数改为返回 `msi_argb::Error`。用 `error.text(Language::English)` 读取英文错误。默认的 `Display` 仍为中文。需要指定 SDK 时调用 `Device::open_with_sdk(true)`。

## 许可证

项目代码采用 [MIT 许可证](LICENSE)。微星官方 SDK 需单独获取，仓库不包含其二进制文件。MSI 和 Mystic Light 等名称归各自权利人所有。
