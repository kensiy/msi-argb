//! Optional fallback for MSI boards whose native report layout is unknown.
//! Only explicit motherboard headers offered by Mystic Light can be addressed.
//! Never call SetLed* on index 0, the all-device entry, or an inferred index.
mod ffi;

use crate::{Effect, Error, Setting, Target, Zone};
use ffi::{Api, Board};
use std::{thread, time::Duration};

pub(crate) struct Sdk(Api);

#[derive(Debug)]
pub(crate) struct SdkZone {
    pub zone: Zone,
    pub setting: Option<Setting>,
    pub effects: Vec<Effect>,
    pub brightness: bool,
    pub speed: bool,
}

fn select_board(types: &[String], counts: &[String]) -> Result<(String, u32), Error> {
    if types.len() != counts.len() {
        return Err(Error::new(
            "SDK 设备和灯区数量不匹配",
            "SDK device and lighting zone counts do not match.",
        ));
    }
    let mut matches = types.iter().zip(counts).filter(|(t, _)| {
        matches!(
            t.to_ascii_uppercase().as_str(),
            "MSI_MB" | "MB" | "MOTHERBOARD" | "MSI_MOTHERBOARD"
        )
    });
    let (name, n) = matches.next().ok_or(Error::new(
        "SDK 未识别到微星主板",
        "The SDK did not detect an MSI motherboard.",
    ))?;
    if matches.next().is_some() {
        return Err(Error::new(
            "SDK 检测到多个主板设备，无法安全选择",
            "The SDK found multiple motherboards. Cannot safely choose one.",
        ));
    }
    let count = n
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&n| n <= 256)
        .ok_or(Error::new(
            "SDK 返回的主板灯区数量无效",
            "The SDK returned an invalid zone count.",
        ))?;
    Ok((name.clone(), count))
}

fn effect(name: &str) -> Option<Effect> {
    match name
        .replace([' ', '-', '_'], "")
        .to_ascii_lowercase()
        .as_str()
    {
        "off" | "关闭" => Some(Effect::Off),
        "steady" | "static" | "常亮" => Some(Effect::Static),
        "breathing" | "呼吸" => Some(Effect::Breathing),
        "flashing" | "flash" | "闪烁" => Some(Effect::Flashing),
        "doubleflash" | "doubleflashing" | "双闪" => Some(Effect::DoubleFlash),
        "lightning" | "闪电" => Some(Effect::Lightning),
        "rainbowwave" | "彩虹波" => Some(Effect::RainbowWave),
        _ => None,
    }
}

fn scale(value: u32, from: u32, to: u32) -> u32 {
    // Both the UI and SDK ranges are inclusive. The caller checked value <= from.
    ((u64::from(value) * u64::from(to) + u64::from(from / 2)) / u64::from(from)) as u32
}

#[derive(Debug)]
struct Header {
    index: u32,
    zone: Zone,
    styles: Vec<String>,
}

fn headers(
    count: u32,
    mut info: impl FnMut(u32) -> Result<(String, Vec<String>), Error>,
) -> Result<Vec<Header>, Error> {
    let mut list = Vec::<Header>::new();
    for index in 1..count {
        let (name, styles) = info(index)?;
        let Some(zone) = Zone::parse(&name) else {
            continue;
        };
        if list.iter().any(|h| h.zone == zone) {
            return Err(Error::new(
                format!("SDK 重复列出 {zone}，无法确认接口"),
                format!("The SDK listed {zone} more than once. Cannot identify the header."),
            ));
        }
        list.push(Header {
            index,
            zone,
            styles,
        });
    }
    if list.is_empty() {
        return Err(Error::new(
            "SDK 没有提供可单独识别的主板灯光接口",
            "The SDK exposed no individually identifiable motherboard headers.",
        ));
    }
    Ok(list)
}

impl Header {
    fn style_for(&self, requested: Effect) -> Option<&str> {
        if requested == Effect::RainbowWave && !self.zone.argb() {
            return None;
        }
        self.styles
            .iter()
            .find(|name| effect(name) == Some(requested))
            .map(String::as_str)
    }

    fn read(&self, board: &Board<'_>) -> Result<SdkZone, Error> {
        let i = self.index;
        let current = board.style(i)?;
        let brightness = board.level(i, false)?;
        let speed = board.level(i, true)?;
        let mut setting = None;
        if let Some(e) = current.as_deref().and_then(effect) {
            let rgb = if e.uses_color() {
                board.color(i)?
            } else {
                Some([0; 3])
            };
            if let Some(color) = rgb {
                setting = Some(Setting {
                    effect: e,
                    color,
                    brightness: brightness.map_or(10, |(n, max)| scale(n, max, 10) as u8),
                    speed: speed.map_or(1, |(n, max)| scale(n, max, 2) as u8),
                });
            }
        }
        let effects = Effect::ALL
            .into_iter()
            .filter(|e| self.style_for(*e).is_some())
            .collect();
        Ok(SdkZone {
            zone: self.zone,
            setting,
            effects,
            brightness: brightness.is_some(),
            speed: speed.is_some(),
        })
    }

    fn write(&self, board: &Board<'_>, style: &str, s: Setting) -> Result<Expected, Error> {
        // Re-check the name directly before writing. The SDK does not guarantee a
        // stable index across a device hotplug or a change of the sync mode.
        let (name, styles) = board.info(self.index)?;
        if Zone::parse(&name) != Some(self.zone) || !styles.iter().any(|x| x == style) {
            return Err(Error::new(
                "SDK 灯区或可用灯效已变化",
                "SDK zones or available effects have changed.",
            ));
        }
        let i = self.index;
        board.set_style(i, style)?;
        if s.effect.uses_color() {
            board.set_color(i, s.color)?;
        }
        let mut expected = Expected {
            zone: self.zone,
            setting: s,
            brightness: None,
            speed: None,
        };
        // Capabilities can change when switching effects, so read them again
        // before changing any optional property. Do not simulate a missing slider.
        for (is_speed, wanted, range) in [(false, s.brightness, 10), (true, s.speed, 2)] {
            if s.effect == Effect::Off || (is_speed && !s.effect.uses_speed()) {
                continue;
            }
            if let Some((current, max)) = board.level(i, is_speed)? {
                let encoded = scale(wanted.into(), range, max);
                if encoded != current {
                    board.set_level(i, is_speed, encoded)?;
                }
                let decoded = scale(encoded, max, range) as u8;
                if is_speed {
                    expected.speed = Some(decoded)
                } else {
                    expected.brightness = Some(decoded)
                }
            }
        }
        Ok(expected)
    }
}

fn plan(headers: &[Header], target: Target, s: Setting) -> Result<Vec<(&Header, &str)>, Error> {
    s.validate(target)?;
    let mut plan = vec![];
    for h in headers.iter().filter(|h| target.contains(h.zone)) {
        let style = h.style_for(s.effect).ok_or_else(|| {
            Error::new(
                format!("SDK 未提供 {} 的{}灯效", h.zone, s.effect.label()),
                format!(
                    "The SDK does not offer {} on {}.",
                    s.effect.label_in(crate::Language::English),
                    h.zone
                ),
            )
        })?;
        plan.push((h, style));
    }
    if plan.is_empty() {
        return Err(Error::new(
            format!("SDK 未找到可控制的 {target}"),
            format!(
                "The SDK found no controllable header for {}.",
                target.label(crate::Language::English)
            ),
        ));
    }
    Ok(plan)
}

struct Expected {
    zone: Zone,
    setting: Setting,
    brightness: Option<u8>,
    speed: Option<u8>,
}
impl Expected {
    fn matches(&self, ports: &[SdkZone]) -> bool {
        let Some(port) = ports.iter().find(|p| p.zone == self.zone) else {
            return false;
        };
        let Some(actual) = port.setting else {
            return false;
        };
        actual.effect == self.setting.effect
            && (!actual.effect.uses_color() || actual.color == self.setting.color)
            && self
                .brightness
                .is_none_or(|v| port.brightness && actual.brightness == v)
            && self.speed.is_none_or(|v| port.speed && actual.speed == v)
    }
}

impl Sdk {
    pub fn open() -> Result<Self, Error> {
        Api::open().map(Self)
    }

    fn enumerate(&self) -> Result<(Board<'_>, Vec<Header>), Error> {
        let (types, counts) = self.0.devices()?;
        let (name, count) = select_board(&types, &counts)?;
        let board = self.0.board(&name)?;
        let ports = headers(count, |i| board.info(i))?;
        Ok((board, ports))
    }

    pub fn read(&self) -> Result<Vec<SdkZone>, Error> {
        let (board, ports) = self.enumerate()?;
        ports
            .iter()
            .map(|h| {
                h.read(&board)
                    .map_err(|e| e.context(&format!("{} ", h.zone), h.zone.name()))
            })
            .collect()
    }

    pub fn apply(&self, target: Target, s: Setting) -> Result<Vec<SdkZone>, Error> {
        let (board, ports) = self.enumerate()?;
        // Validate the whole group before the first write. MLAPI has no atomic
        // multi-header update, and its global sync also affects unrelated LEDs.
        let todo = plan(&ports, target, s)?;
        let mut expected = Vec::with_capacity(todo.len());
        for (h, style) in todo {
            expected.push(h.write(&board, style, s).map_err(|msg| {
                msg.context(
                    &format!("{} 设置未完成，可能已部分生效，请刷新。", h.zone),
                    &format!("{} may be partially updated. Refresh the device.", h.zone),
                )
            })?);
        }
        // Some SDK versions publish cached state after a short delay. Only retry
        // the read, never the write. Match by physical name, not Vec position.
        for delay in [80, 160, 320] {
            thread::sleep(Duration::from_millis(delay));
            let actual = self.read().map_err(|msg| {
                msg.context(
                    "已发送，SDK 回读失败。",
                    "Settings sent, but SDK readback failed.",
                )
            })?;
            if expected.iter().all(|e| e.matches(&actual)) {
                return Ok(actual);
            }
        }
        Err(Error::new(
            "已发送，SDK 回读与目标不符，请刷新并检查其他灯控软件",
            "Settings sent, but the SDK returned different values. Refresh and check other lighting apps.",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Setting {
        Setting {
            effect: Effect::Static,
            color: [7, 8, 9],
            brightness: 7,
            speed: 2,
        }
    }

    #[test]
    fn choose_only_one_motherboard_with_valid_count() {
        let names = ["MSI_GPU".into(), "MSI_MB".into(), "MSI_KB".into()];
        let counts = ["7".into(), "4".into(), "1".into()];
        assert_eq!(select_board(&names, &counts).unwrap(), ("MSI_MB".into(), 4));
        assert!(select_board(&names[..1], &counts[..1]).is_err());
        assert!(select_board(&names, &counts[..2]).is_err());
        assert!(select_board(&["MSI_MB".into(), "MB".into()], &counts[..2]).is_err());
        assert!(select_board(&names[1..2], &["1024".into()]).is_err());
    }

    #[test]
    fn only_physical_headers_are_retained_at_their_real_indices() {
        let names = [
            "JRGB1",
            "All Sync",
            "JRAINBOW 1",
            "JRGB2",
            "Onboard LED",
            "JARGB_V2_3",
            "JCORSAIR1",
        ];
        let ports = headers(names.len() as u32, |i| {
            assert_ne!(i, 0);
            Ok((
                names[i as usize].into(),
                vec!["Steady".into(), "Direct All Sync".into()],
            ))
        })
        .unwrap();
        let task = plan(&ports, Target::Argb, sample()).unwrap();
        assert_eq!(
            task.iter().map(|(h, _)| h.index).collect::<Vec<_>>(),
            [2, 5]
        );
        assert_eq!(task[0].1, "Steady");
        assert_eq!(ports.len(), 4);
        assert!(plan(&ports, Target::One(Zone::Jrgb1), sample()).is_err());
        assert!(headers(3, |_| Ok(("JRGB2".into(), vec![]))).is_err());
        assert!(headers(1, |_| unreachable!()).is_err());
    }

    #[test]
    fn group_preflight_rejects_partial_support() {
        let ports = headers(3, |i| {
            Ok((
                format!("JRAINBOW{i}"),
                vec![if i == 1 { "Static" } else { "Off" }.into()],
            ))
        })
        .unwrap();
        assert!(plan(&ports, Target::All, sample()).is_err());
        assert!(plan(&ports, Target::One(Zone::Jrainbow1), sample()).is_ok());
        assert_eq!(effect("Direct Lighting Control"), None);
        assert_eq!(effect("Rainbow Wave"), Some(Effect::RainbowWave));
        assert_eq!(effect("Double Flashing"), Some(Effect::DoubleFlash));
    }

    #[test]
    fn compare_effect_color_and_quantized_supported_levels_only() {
        assert_eq!(scale(7, 10, 4), 3);
        assert_eq!(scale(3, 4, 10), 8);
        let expected = Expected {
            zone: Zone::Jrgb2,
            setting: sample(),
            brightness: Some(8),
            speed: None,
        };
        let mut read = [SdkZone {
            zone: Zone::Jrgb2,
            setting: Some(Setting {
                brightness: 8,
                speed: 0,
                ..sample()
            }),
            effects: vec![],
            brightness: true,
            speed: false,
        }];
        assert!(expected.matches(&read));
        read[0].setting.as_mut().unwrap().color[1] = 23;
        assert!(!expected.matches(&read));
        read[0].setting = None;
        assert!(!expected.matches(&read));
    }
}
