use msi_argb::{Device, Effect, Setting, Snapshot, Target, Zone, msi_running, parse_color};
use std::{env, process::ExitCode};

const HELP: &str = "MSI-ARGB  ·  微星主板灯效

  msi-argb models   列出已配置的原生控制器及完整主板型号

  msi-argb status [--hex]
  msi-argb --sdk status  使用可选的官方 SDK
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

fn number(value: Option<&str>, option: &str, max: u8) -> Result<u8, String> {
    value
        .and_then(|s| s.parse().ok())
        .filter(|&n| n <= max)
        .ok_or_else(|| format!("{option} 需要 0 到 {max} 之间的整数"))
}

fn parse(args: &[&str]) -> Result<Command, String> {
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
        _ => return Err("命令或参数不完整，请查看 msi-argb --help".into()),
    };
    let target = match zone.to_ascii_lowercase().as_str() {
        "all" => Target::All,
        "argb" => Target::Argb,
        _ => Target::One(Zone::parse(zone).ok_or_else(|| format!("未知接口 {zone}"))?),
    };
    let effect = Effect::ALL
        .iter()
        .copied()
        .find(|e| e.key().eq_ignore_ascii_case(mode))
        .ok_or_else(|| format!("未知灯效 {mode}"))?;
    let mut options = rest.iter().copied();
    let color = if effect.uses_color() {
        parse_color(options.next().ok_or("此灯效需要 RRGGBB 颜色")?)?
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
            _ => return Err(format!("{mode} 的参数重复或不适用：{flag}")),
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

fn show(report: &Snapshot) {
    println!(
        "{}  ·  {}  ·  {} 个接口",
        report.model,
        report.raw().map_or("MSI SDK".to_owned(), |r| format!(
            "原生 HID {} 字节",
            r.len()
        )),
        report.channels.len()
    );
    for port in &report.channels {
        println!("{}  {}", port.zone, port.describe());
    }
}

fn open() -> Result<Device, String> {
    let device = Device::open()?;
    if msi_running() {
        eprintln!("检测到 MSI 灯控程序正在运行，它可能会覆盖临时设置。");
    }
    Ok(device)
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Help => println!("{HELP}"),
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
            println!("LED 总开关{}", if on { "已开启" } else { "已关闭" });
        }
        Command::Cycle => {
            let device = open()?;
            if !device.read()?.power_supported {
                return Err("此型号暂未开放总开关".into());
            }
            println!("正在关闭 LED 总开关，3 秒后重新开启，请勿中断。");
            let report = device.cycle_power()?;
            println!("已确认总开关先关后开，分区配置未变。");
            show(&report);
        }
        Command::Status { hex } => {
            let report = open()?.read()?;
            show(&report);
            if hex {
                let primary = report.raw().ok_or("SDK 模式无原始报文")?;
                for raw in [Some(primary), report.secondary()].into_iter().flatten() {
                    println!("HID 0x{:02X} · {} 字节", raw[0], raw.len());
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
            println!(
                "预览 {target} 的{}效果，未写入设备。",
                setting.effect.label()
            );
            show(&after);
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
            println!("已应用到 {target}，以下为设备回读结果。");
            show(&report);
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    let args: Vec<_> = args.iter().map(String::as_str).collect();
    let args = args.strip_prefix(&["--sdk"]).unwrap_or(&args);
    let command = match parse(args) {
        Ok(command) => command,
        Err(error) => {
            eprintln!("参数错误：{error}");
            return ExitCode::from(2);
        }
    };
    match run(command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("设备错误：{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
