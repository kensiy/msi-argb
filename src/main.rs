use msi_argb::{
    Device, Effect, Error, Language, Options, Setting, Snapshot, Target, Zone, msi_running,
    parse_color,
};
use std::{env, process::ExitCode};

const HELP_ZH: &str = "MSI-ARGB  ·  微星主板灯效

  msi-argb [--lang zh|en] [--sdk] <命令>
  --lang 仅本次使用中文 (zh) 或英文 (en)。默认沿用界面选择或 Windows 显示语言。

  msi-argb models   列出已配置的原生控制器及完整主板型号

  msi-argb status [--hex]
  msi-argb --sdk status  使用可选的官方 SDK（仅限 x64 版）
  msi-argb power [on|off|cycle]
  msi-argb set <接口> <灯效> [RRGGBB] [--brightness 0..10] [--speed 0..2] [--dry-run]

接口    all 全部，argb 全部 ARGB，单独控制请用 status 列出的接口名（如 jrgb2、jargb_v2_1）
单色    static 常亮，breathing 呼吸，flashing 闪烁，double-flash 双闪，lightning 闪电
无颜色  off 关闭，rainbow-wave 彩虹波（不能单独用于 JRGB）

单色灯效需要六位十六进制颜色。亮度默认 5，动态灯效速度 0 慢、1 中（默认）、2 快。
status 只读，--hex 附带原始报告。set 会临时写入设备，--dry-run 仅读取并预览变化。
power 单独查询 LED 总开关，加 on 或 off 会直接切换总开关。
若开机或唤醒后显示已开启却不亮，使用 power cycle 关灯 3 秒再开启，保留分区配置。

  msi-argb status
  msi-argb set jrainbow1 breathing 33CCFF --speed 1 --dry-run
  msi-argb set argb static FF8800 --brightness 5
  msi-argb set all off";

const HELP_EN: &str = "MSI-ARGB  ·  MSI motherboard lighting

  msi-argb [--lang en|zh] [--sdk] <command>

  --lang en|zh    Use English or Chinese for this run. Defaults to the app
                  preference or the Windows display language.
  --sdk           Use the optional MSI Mystic Light SDK (x64 build only).

  msi-argb models
  msi-argb status [--hex]
  msi-argb power [on|off|cycle]
  msi-argb set <target> <effect> [RRGGBB] [--brightness 0..10] [--speed 0..2] [--dry-run]

Targets   all, argb or a header from status, such as jrgb2 or jargb_v2_1
Color     static, breathing, flashing, double-flash, lightning
No color  off, rainbow-wave (unavailable on a single JRGB header)

Use six hexadecimal digits for a color. Brightness defaults to 5.
Speed options are 0 (slow), 1 (medium, default) and 2 (fast).
models lists native profiles. status reads settings. --hex adds raw HID reports.
set writes temporary settings. Add --dry-run to preview without writing.
power reads the master LED switch. on and off change it immediately.
If the LEDs stay dark after startup or resume, power cycle turns them off for
three seconds, then back on, keeping the individual header settings.

  msi-argb status
  msi-argb set jrainbow1 breathing 33CCFF --speed 1 --dry-run
  msi-argb set argb static FF8800 --brightness 5
  msi-argb set all off";

#[derive(Debug, PartialEq, Eq)]
enum Command {
    Help,
    Models,
    Power(Option<bool>),
    Cycle,
    Status {
        hex: bool,
    },
    Set {
        target: Target,
        setting: Setting,
        dry_run: bool,
    },
}

fn number(value: Option<&str>, option: &str, max: u8) -> Result<u8, Error> {
    value
        .and_then(|s| s.parse().ok())
        .filter(|&n| n <= max)
        .ok_or_else(|| {
            Error::new(
                format!("{option} 需要 0 到 {max} 之间的整数"),
                format!("{option} requires an integer from 0 to {max}."),
            )
        })
}

fn parse(args: &[&str]) -> Result<Command, Error> {
    let (zone, mode, rest) = match args {
        [] | ["-h" | "--help" | "help"] => return Ok(Command::Help),
        ["models"] => return Ok(Command::Models),
        ["status"] => return Ok(Command::Status { hex: false }),
        ["status", "--hex"] => return Ok(Command::Status { hex: true }),
        ["power"] => return Ok(Command::Power(None)),
        ["power", "on"] => return Ok(Command::Power(Some(true))),
        ["power", "off"] => return Ok(Command::Power(Some(false))),
        ["power", "cycle"] => return Ok(Command::Cycle),
        ["set", zone, mode, rest @ ..] => (zone, mode, rest),
        _ => {
            return Err(Error::new(
                "命令或参数不完整，请查看 msi-argb --help",
                "Invalid command or arguments. See msi-argb --help.",
            ));
        }
    };
    let target = match zone.to_ascii_lowercase().as_str() {
        "all" => Target::All,
        "argb" => Target::Argb,
        _ => Target::One(Zone::parse(zone).ok_or_else(|| {
            Error::new(
                format!("未知接口 {zone}"),
                format!("Unknown header {zone}."),
            )
        })?),
    };
    let effect = Effect::ALL
        .iter()
        .copied()
        .find(|e| e.key().eq_ignore_ascii_case(mode))
        .ok_or_else(|| {
            Error::new(
                format!("未知灯效 {mode}"),
                format!("Unknown effect {mode}."),
            )
        })?;
    let mut options = rest.iter().copied();
    let color = if effect.uses_color() {
        parse_color(options.next().ok_or(Error::new(
            "此灯效需要 RRGGBB 颜色",
            "This effect requires an RRGGBB color.",
        ))?)?
    } else {
        [0; 3]
    };
    let (mut brightness, mut speed, mut dry_run) = (None, None, false);
    while let Some(flag) = options.next() {
        match flag {
            "--dry-run" if !dry_run => dry_run = true,
            "--brightness" if brightness.is_none() && effect != Effect::Off => {
                brightness = Some(number(options.next(), flag, 10)?);
            }
            "--speed" if speed.is_none() && effect.uses_speed() => {
                speed = Some(number(options.next(), flag, 2)?);
            }
            _ => {
                return Err(Error::new(
                    format!("{mode} 的参数重复或不适用：{flag}"),
                    format!("Duplicate or unsupported option {flag} for {mode}."),
                ));
            }
        }
    }
    let setting = Setting {
        effect,
        color,
        brightness: brightness.unwrap_or(5),
        speed: speed.unwrap_or(1),
    };
    setting.validate(target)?;
    Ok(Command::Set {
        target,
        setting,
        dry_run,
    })
}

fn summary(report: &Snapshot, lang: Language) -> String {
    let backend = report.raw().map_or_else(
        || "MSI SDK".to_owned(),
        |r| match lang {
            Language::Chinese => format!("原生 HID {} 字节", r.len()),
            Language::English => format!("Native HID, {} bytes", r.len()),
        },
    );
    let n = report.channels.len();
    let unit = lang.text("个接口", if n == 1 { "header" } else { "headers" });
    format!("{}  ·  {backend}  ·  {n} {unit}", report.model)
}

fn show(report: &Snapshot, lang: Language) {
    println!("{}", summary(report, lang));
    for port in &report.channels {
        println!("{}  {}", port.zone, port.describe_in(lang));
    }
}

fn run(command: Command, options: Options) -> Result<(), Error> {
    let lang = options.language;
    let open = || {
        let device = Device::open_with_sdk(options.sdk)?;
        if msi_running() {
            eprintln!(
                "{}",
                lang.text(
                    "检测到 MSI 灯控程序正在运行，它可能会覆盖临时设置。",
                    "MSI lighting software is running and may override temporary settings."
                )
            );
        }
        Ok::<_, Error>(device)
    };
    match command {
        Command::Help => println!("{}", lang.text(HELP_ZH, HELP_EN)),
        Command::Models => {
            for (model, len) in msi_argb::native_models() {
                let headers = msi_argb::native_headers(model)
                    .into_iter()
                    .map(Zone::name)
                    .collect::<Vec<_>>()
                    .join(" ");
                println!("{model}\t{len}\t{headers}")
            }
        }
        Command::Power(change) => {
            let on = open()?.power(change)?;
            println!(
                "{}",
                if on {
                    lang.text("LED 总开关已开启", "LED power is on.")
                } else {
                    lang.text("LED 总开关已关闭", "LED power is off.")
                }
            );
        }
        Command::Cycle => {
            let device = open()?;
            if !device.read()?.power_supported {
                return Err(Error::new(
                    "此型号暂未开放总开关",
                    "Master LED control is unavailable for this board.",
                ));
            }
            println!(
                "{}",
                lang.text(
                    "正在关闭 LED 总开关，3 秒后重新开启，请勿中断。",
                    "Turning off all LEDs for three seconds. Do not interrupt."
                )
            );
            let report = device.cycle_power()?;
            println!(
                "{}",
                lang.text(
                    "已确认总开关先关后开，分区配置未变。",
                    "LED power cycled. Header settings are unchanged."
                )
            );
            show(&report, lang);
        }
        Command::Status { hex } => {
            let report = open()?.read()?;
            show(&report, lang);
            if hex {
                let primary = report.raw().ok_or(Error::new(
                    "SDK 模式无原始报文",
                    "Raw reports are unavailable in SDK mode.",
                ))?;
                for raw in [Some(primary), report.secondary()].into_iter().flatten() {
                    println!(
                        "HID 0x{:02X} · {} {}",
                        raw[0],
                        raw.len(),
                        lang.text("字节", "bytes")
                    );
                    for (i, row) in raw.chunks(16).enumerate() {
                        println!("{:03}  {row:02X?}", i * 16);
                    }
                }
            }
        }
        Command::Set {
            target,
            setting,
            dry_run: true,
        } => {
            let before = open()?.read()?;
            let after = before.preview(target, setting)?;
            let effect = setting.effect.label_in(lang);
            let label = target.label(lang);
            match lang {
                Language::Chinese => println!("预览 {label} 的{effect}效果，未写入设备。"),
                Language::English => {
                    println!("Previewing {effect} on {label}. No settings written.")
                }
            }
            show(&after, lang);
            for (offset, (a, b)) in before
                .raw()
                .unwrap_or_default()
                .iter()
                .zip(after.raw().unwrap_or_default())
                .enumerate()
            {
                if a != b {
                    println!("[{offset:03}]  {a:02X} → {b:02X}");
                }
            }
        }
        Command::Set {
            target,
            setting,
            dry_run: false,
        } => {
            let report = open()?.apply(target, setting)?;
            match lang {
                Language::Chinese => println!("已应用到 {target}，以下为设备回读结果。"),
                Language::English => println!(
                    "Applied to {}. Current device settings follow.",
                    target.label(lang)
                ),
            }
            show(&report, lang);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let (options, args) = match Options::parse(&args, Language::preferred()) {
        Ok(parsed) => parsed,
        Err(message) => {
            eprintln!("{message}");
            return ExitCode::from(2);
        }
    };
    let lang = options.language;
    let command = match parse(args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!(
                "{}{}",
                lang.text("参数错误：", "Argument error: "),
                error.text(lang)
            );
            return ExitCode::from(2);
        }
    };
    match run(command, options) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "{}{}",
                lang.text("设备错误：", "Device error: "),
                error.text(lang)
            );
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_cli_keeps_hardware_values_and_option_errors() {
        let channel = msi_argb::Channel::new(Zone::Jrainbow2, None, false);
        let report = Snapshot::from_channels("Test Board", vec![channel]).unwrap();
        assert_eq!(
            summary(&report, Language::English),
            "Test Board  ·  MSI SDK  ·  1 header"
        );
        assert_eq!(
            summary(&report, Language::Chinese),
            "Test Board  ·  MSI SDK  ·  1 个接口"
        );
        let e = parse(&["set", "jrgb1", "rainbow-wave", "--dry-run"]).unwrap_err();
        assert!(e.text(Language::English).contains("Rainbow Wave"));
        assert!(e.text(Language::Chinese).contains("彩虹波"));
        let e = parse(&["set", "argb", "static", "11Z233"]).unwrap_err();
        assert!(e.text(Language::English).contains("six-digit hex"));
        assert!(e.text(Language::Chinese).contains("六位十六进制"));
    }

    #[test]
    fn read_only_commands() {
        assert_eq!(parse(&[]), Ok(Command::Help));
        assert_eq!(parse(&["models"]), Ok(Command::Models));
        for z in Zone::ALL {
            assert!(parse(&["set", z.name(), "off", "--dry-run"]).is_ok());
        }
        assert_eq!(parse(&["status"]), Ok(Command::Status { hex: false }));
        assert_eq!(
            parse(&["status", "--hex"]),
            Ok(Command::Status { hex: true })
        );
    }

    #[test]
    fn global_power_requires_an_explicit_value_to_change() {
        assert_eq!(parse(&["power"]), Ok(Command::Power(None)));
        assert_eq!(parse(&["power", "on"]), Ok(Command::Power(Some(true))));
        assert_eq!(parse(&["power", "off"]), Ok(Command::Power(Some(false))));
        assert_eq!(parse(&["power", "cycle"]), Ok(Command::Cycle));
        assert!(parse(&["power", "cycle", "--dry-run"]).is_err());
        assert!(parse(&["power", "on", "--dry-run"]).is_err());
        assert!(parse(&["power", "toggle"]).is_err());
    }

    #[test]
    fn parse_preview_and_defaults() {
        assert_eq!(
            parse(&["set", "JRAINBOW2", "Static", "00fFa0", "--dry-run"]),
            Ok(Command::Set {
                target: Target::One(Zone::Jrainbow2),
                setting: Setting {
                    effect: Effect::Static,
                    color: [0, 255, 160],
                    brightness: 5,
                    speed: 1,
                },
                dry_run: true,
            })
        );
    }

    #[test]
    fn parse_dynamic_effect_and_off() {
        let args = [
            "set",
            "argb",
            "breathing",
            "123456",
            "--speed",
            "2",
            "--brightness",
            "10",
        ];
        assert!(matches!(
            parse(&args),
            Ok(Command::Set {
                target: Target::Argb,
                setting: Setting {
                    brightness: 10,
                    speed: 2,
                    ..
                },
                dry_run: false,
            })
        ));
        assert!(parse(&["set", "all", "off"]).is_ok());
        assert!(parse(&["set", "argb", "rainbow-wave", "--speed", "0"]).is_ok());
    }

    #[test]
    fn reject_ambiguous_or_invalid_commands() {
        for args in [
            "status --dry-run",
            "set all",
            "set jrgb3 off",
            "set jrgb1 rainbow-wave",
            "set all unknown",
            "set all static",
            "set all static 12zz34",
            "set jrgb1 static 112233 --speed 1",
            "set all off 112233",
            "set all off --dryrun",
            "set all off --dry-run --dry-run",
            "set argb breathing 010203 --brightness 11",
            "set argb breathing 010203 --speed 3",
            "set argb breathing 010203 --speed",
            "set argb breathing 010203 --speed 1 --speed 2",
        ] {
            assert!(
                parse(&args.split_whitespace().collect::<Vec<_>>()).is_err(),
                "{args}"
            );
        }
    }
}
