use crate::{Error, Language};
use std::fmt;

pub(crate) const REPORT_SIZE: usize = 185;
pub(crate) const REPORT_ID: u8 = 0x52;
const SYNC: usize = 74;
const SAVE: usize = REPORT_SIZE - 1;
const DIRECT: u8 = 0x25;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Zone {
    Jrainbow1,
    Jrainbow2,
    Jrainbow3,
    Jrainbow4,
    JargbV2_1,
    JargbV2_2,
    JargbV2_3,
    JargbV2_4,
    Jrgb1,
    Jrgb2,
    Jcorsair1,
}
impl Zone {
    pub const ALL: [Self; 11] = [
        Self::Jrainbow1,
        Self::Jrainbow2,
        Self::Jrainbow3,
        Self::Jrainbow4,
        Self::JargbV2_1,
        Self::JargbV2_2,
        Self::JargbV2_3,
        Self::JargbV2_4,
        Self::Jrgb1,
        Self::Jrgb2,
        Self::Jcorsair1,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Jrgb1 => "JRGB1",
            Self::Jrgb2 => "JRGB2",
            Self::Jrainbow1 => "JRAINBOW1",
            Self::Jrainbow2 => "JRAINBOW2",
            Self::Jrainbow3 => "JRAINBOW3",
            Self::Jrainbow4 => "JRAINBOW4",
            Self::JargbV2_1 => "JARGB_V2_1",
            Self::JargbV2_2 => "JARGB_V2_2",
            Self::JargbV2_3 => "JARGB_V2_3",
            Self::JargbV2_4 => "JARGB_V2_4",
            Self::Jcorsair1 => "JCORSAIR1",
        }
    }
    pub fn parse(name: &str) -> Option<Self> {
        let norm = |s: &str| s.replace([' ', '-', '_'], "").to_ascii_uppercase();
        let key = norm(name);
        Self::ALL.into_iter().find(|z| norm(z.name()) == key)
    }
    pub fn argb(self) -> bool {
        !matches!(self, Self::Jrgb1 | Self::Jrgb2 | Self::Jcorsair1)
    }

    // The third ARGB block is shared with JCORSAIR on other board layouts.
    fn field(self) -> Option<(usize, usize, u8)> {
        match self {
            Self::Jrgb1 => Some((1, SYNC + 4, 0x80)),
            Self::Jrgb2 => Some((174, SYNC + 4, 0x80)),
            Self::Jrainbow1 | Self::JargbV2_1 => Some((31, SYNC + 8, 2)),
            Self::Jrainbow2 | Self::JargbV2_2 => Some((42, SYNC + 8, 4)),
            Self::Jrainbow3 | Self::JargbV2_3 => Some((53, SYNC + 8, 8)),
            _ => None,
        }
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    All,
    Argb,
    One(Zone),
}

impl Target {
    pub fn label(self, lang: Language) -> &'static str {
        match self {
            Self::All => lang.text("全部接口", "all headers"),
            Self::Argb => lang.text("全部 ARGB", "all ARGB headers"),
            Self::One(zone) => zone.name(),
        }
    }
    pub fn contains(self, zone: Zone) -> bool {
        match self {
            Self::All => true,
            Self::Argb => zone.argb(),
            Self::One(z) => zone == z,
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label(Language::Chinese))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Effect {
    Off = 0,
    Static = 1,
    Breathing = 2,
    Flashing = 3,
    DoubleFlash = 4,
    Lightning = 5,
    RainbowWave = 26,
}

impl Effect {
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::Static,
        Self::Breathing,
        Self::Flashing,
        Self::DoubleFlash,
        Self::Lightning,
        Self::RainbowWave,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Static => "static",
            Self::Breathing => "breathing",
            Self::Flashing => "flashing",
            Self::DoubleFlash => "double-flash",
            Self::Lightning => "lightning",
            Self::RainbowWave => "rainbow-wave",
        }
    }
    pub fn label(self) -> &'static str {
        self.label_in(Language::Chinese)
    }
    pub fn label_in(self, lang: Language) -> &'static str {
        match self {
            Self::Off => lang.text("关闭", "Off"),
            Self::Static => lang.text("常亮", "Static"),
            Self::Breathing => lang.text("呼吸", "Breathing"),
            Self::Flashing => lang.text("闪烁", "Flashing"),
            Self::DoubleFlash => lang.text("双闪", "Double Flash"),
            Self::Lightning => lang.text("闪电", "Lightning"),
            Self::RainbowWave => lang.text("彩虹波", "Rainbow Wave"),
        }
    }
    pub fn uses_color(self) -> bool {
        !matches!(self, Self::Off | Self::RainbowWave)
    }
    pub fn uses_speed(self) -> bool {
        !matches!(self, Self::Off | Self::Static)
    }
}

pub fn parse_color(text: &str) -> Result<[u8; 3], Error> {
    let hex = text.strip_prefix('#').unwrap_or(text);
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::new(
            "颜色应为六位十六进制数，如 38BDF8",
            "Enter a six-digit hex color, such as 38BDF8.",
        ));
    }
    let [_, r, g, b] = u32::from_str_radix(hex, 16).unwrap().to_be_bytes();
    Ok([r, g, b])
}

pub fn color_hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setting {
    pub effect: Effect,
    pub color: [u8; 3],
    pub brightness: u8,
    pub speed: u8,
}

impl Setting {
    pub fn validate(self, target: Target) -> Result<(), Error> {
        if self.brightness > 10 || self.speed > 2 {
            return Err(Error::new(
                "亮度范围为 0–10，速度范围为 0–2",
                "Brightness must be 0–10 and speed must be 0–2.",
            ));
        }
        if self.effect == Effect::RainbowWave && matches!(target,Target::One(z) if !z.argb()) {
            return Err(Error::new(
                "所选接口不支持独立彩虹波",
                "Rainbow Wave is unavailable on this header alone.",
            ));
        }
        Ok(())
    }
}

/// A known-size HID feature. Unknown bytes (including the two strip lengths)
/// must survive a read/modify/write cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Report([u8; REPORT_SIZE], u16);

fn port_mask(ports: impl IntoIterator<Item = Zone>) -> u16 {
    ports.into_iter().fold(0, |m, z| m | (1 << z as u8))
}

impl Report {
    pub fn decode(data: &[u8]) -> Result<Self, Error> {
        let bytes: [u8; REPORT_SIZE] = data.try_into().map_err(|_| {
            Error::new(
                format!("0x52 实际返回 {} 字节，预期 {REPORT_SIZE} 字节", data.len()),
                format!(
                    "0x52 returned {} bytes. Expected {REPORT_SIZE}.",
                    data.len()
                ),
            )
        })?;
        if bytes[0] != REPORT_ID {
            return Err(Error::new(
                format!("无效的报告 ID 0x{:02X}", bytes[0]),
                format!("Invalid report ID 0x{:02X}.", bytes[0]),
            ));
        }
        if bytes[1..SAVE].iter().all(|&b| b == 0) || bytes[1..SAVE].iter().all(|&b| b == 255) {
            return Err(Error::new(
                "0x52 报告内容为空，已停止操作",
                "Empty 0x52 report. Operation stopped.",
            ));
        }
        Ok(Self(
            bytes,
            port_mask([Zone::Jrgb1, Zone::Jrainbow1, Zone::Jrainbow2]),
        ))
    }
    pub(crate) fn for_board(data: &[u8], profile: crate::profiles::Profile) -> Result<Self, Error> {
        let mut frame = Self::decode(data)?;
        if profile.argb > 3 || profile.rgb > 2 || profile.argb + profile.rgb == 0 {
            return Err(Error::new(
                "未识别的 185 字节接口布局",
                "Unknown header layout for the 185-byte report.",
            ));
        }
        frame.1 = port_mask(profile.zones());
        Ok(frame)
    }
    pub fn zones(&self) -> impl Iterator<Item = Zone> + use<> {
        let mask = self.1;
        Zone::ALL
            .into_iter()
            .filter(move |&z| mask & (1 << z as u8) != 0)
    }
    pub(crate) fn direct(&self) -> bool {
        self.0[SYNC] == DIRECT
            || self
                .zones()
                .filter_map(Zone::field)
                .any(|(i, _, _)| self.0[i] == DIRECT)
    }
    pub(crate) fn channels(&self) -> Vec<crate::Channel> {
        self.zones()
            .map(|z| {
                let mut port = crate::Channel::new(z, self.setting(z), self.linked(z));
                port.auto_color = port.setting.is_some_and(|s| s.effect.uses_color())
                    && self.0[self.offset(z) + 8] & 0x80 == 0;
                if self.direct() {
                    port.setting = None;
                    port.effects.clear();
                }
                port
            })
            .collect()
    }

    pub fn as_bytes(&self) -> &[u8; REPORT_SIZE] {
        &self.0
    }

    pub(crate) fn temporary(mut self) -> Self {
        self.0[SAVE] = 0;
        self
    }

    pub fn linked(&self, zone: Zone) -> bool {
        let Some((_, flag, mask)) = zone.field() else {
            return false;
        };
        self.0[flag] & mask != 0
    }

    fn offset(&self, zone: Zone) -> usize {
        if self.linked(zone) {
            SYNC
        } else {
            zone.field().map_or(0, |a| a.0)
        }
    }

    pub fn setting(&self, zone: Zone) -> Option<Setting> {
        if !self.zones().any(|z| z == zone) {
            return None;
        }
        let i = self.offset(zone);
        let raw = &self.0[i..];
        let effect = Effect::ALL.into_iter().find(|&e| e as u8 == raw[0])?;
        Some(Setting {
            effect,
            color: [raw[1], raw[2], raw[3]],
            brightness: (raw[4] & 0x7c) >> 2,
            speed: raw[4] & 3,
        })
    }

    pub fn describe(&self, zone: Zone) -> String {
        self.describe_in(zone, Language::Chinese)
    }

    pub fn describe_in(&self, zone: Zone, lang: Language) -> String {
        let Some(setting) = self.setting(zone) else {
            let state = crate::channel::link_label(self.linked(zone), lang);
            let mode = lang.text("其他模式", "Unknown mode");
            return format!("{state}  {mode} 0x{:02X}", self.0[self.offset(zone)]);
        };
        let mut port = crate::Channel::new(zone, Some(setting), self.linked(zone));
        port.auto_color = self.0[self.offset(zone) + 8] & 0x80 == 0;
        port.describe_in(lang)
    }

    fn encode(&mut self, i: usize, s: Setting) {
        let raw = &mut self.0[i..i + 9];
        let rgb = if s.effect.uses_color() {
            s.color
        } else {
            [0; 3]
        };
        raw[0] = s.effect as u8;
        raw[1..4].copy_from_slice(&rgb);
        raw[4] = (raw[4] & 0x80) | (s.brightness << 2) | s.speed;
        raw[5..8].copy_from_slice(&rgb);
        // Rainbow Wave uses the firmware palette on this board (observed in 0x52).
        if s.effect == Effect::RainbowWave {
            raw[8] &= !0x80;
        } else {
            raw[8] |= 0x80;
        }
    }

    pub fn preview(&self, target: Target, setting: Setting) -> Result<Self, Error> {
        setting.validate(target)?;
        if self.direct() {
            return Err(Error::new(
                "设备正处于逐灯直控模式，请先退出直控并切回普通灯效",
                "Exit per-LED mode and switch back to standard effects first.",
            ));
        }
        if !self.zones().any(|z| target.contains(z)) {
            return Err(Error::missing_header(target));
        }
        let mut next = self.temporary();
        // Both 12V outputs share a link bit. Detaching either makes the other
        // independent too. Materialize the sibling's effective state first.
        if let Target::One(z @ (Zone::Jrgb1 | Zone::Jrgb2)) = target
            && self.linked(z)
        {
            for other in self.zones().filter(|&v| !v.argb() && v != z) {
                if self
                    .setting(other)
                    .is_none_or(|s| s.effect == Effect::RainbowWave)
                {
                    return Err(Error::new(
                        format!(
                            "两路 JRGB 共用同步开关，无法单独保留 {other} 的同步效果。请先对全部接口设置单色效果"
                        ),
                        format!(
                            "The JRGB headers share a sync switch. To preserve {other}, apply a single-color effect to all headers first."
                        ),
                    ));
                }
                let i = other.field().unwrap().0;
                next.0[i..i + 8].copy_from_slice(&self.0[SYNC..SYNC + 8]);
                next.0[i + 4] = (self.0[i + 4] & 0x80) | (self.0[SYNC + 4] & 0x7f);
                next.0[i + 8] = (self.0[i + 8] & 0x7f) | (self.0[SYNC + 8] & 0x80);
            }
        }
        if target == Target::All {
            // Use the board's own sync group. Keep the previous independent settings.
            next.encode(SYNC, setting);
            next.0[SYNC + 8] |= 1;
        }
        for zone in self.zones().filter(|&z| target.contains(z)) {
            let (i, flag, mask) = zone.field().ok_or(Error::new(
                "该接口没有可用的报文布局",
                "No known report layout for this header.",
            ))?;
            if target == Target::All {
                next.0[flag] |= mask;
            } else {
                next.0[flag] &= !mask;
                next.encode(i, setting);
                if i == 53 && next.0[62] == 0 {
                    next.0[62] = 4;
                }
            }
        }
        Ok(next)
    }

    #[cfg(any(windows, test))]
    pub(crate) fn matches_output(&self, expected: &Self) -> bool {
        self.1 == expected.1
            && self.zones().all(|z| {
                let i = expected.offset(z);
                self.linked(z) == expected.linked(z) && self.0[i..i + 9] == expected.0[i..i + 9]
            })
    }
}
