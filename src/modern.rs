//! MSI 800-series Gen1 settings. LEDKeeper2 3.0.39.3, MSI_800sLed's
//! Gen1_GetBoardSetting / Gen1_ApplyBoard / Struct_Gen1AreaSetting and
//! Enum_LedArea describe a 0x50 report with eighteen 16-byte areas.
//! Gen2 and direct control have separate protocols. Never switch them here.

use crate::{Channel, Effect, Error, Setting, Target, Zone, modern_models, profiles::Profile};

const AREA_SIZE: usize = 16;
const SYNC_AREA: usize = 17;
const SAVE: usize = 1 + 18 * AREA_SIZE;
const COLOR_COUNT: usize = 13;
const OPTIONS: usize = 14;
const LINKED: u8 = 0x80;
const DIRECTION: u8 = 0x40;
const CUSTOM: u8 = 0x20;
const DIRECT: u8 = 9;

// These codes differ from the 0x52 family. A wave with user colors is
// a custom palette, which cannot be represented by the single RGB picker.
const MODES: [(Effect, u8); 5] = [
    (Effect::Static, 2),
    (Effect::Breathing, 4),
    (Effect::RainbowWave, 1),
    (Effect::Lightning, 6),
    (Effect::Off, 0),
];

fn ports(profile: Profile) -> impl Iterator<Item = (Zone, usize)> {
    [
        (Zone::JargbV2_1, 0),
        (Zone::JargbV2_2, 1),
        (Zone::JargbV2_3, 2),
    ]
    .into_iter()
    .take(profile.argb as usize)
    .chain(
        [(Zone::Jrgb1, 9), (Zone::Jrgb2, 10)]
            .into_iter()
            .take(profile.rgb as usize),
    )
}

fn block(area: usize) -> std::ops::Range<usize> {
    let start = 1 + AREA_SIZE * area;
    start..start + AREA_SIZE
}

fn setting(row: &[u8]) -> Option<Setting> {
    let effect = MODES.iter().find(|(_, id)| *id == row[0])?.0;
    let flags = row[OPTIONS];
    let brightness = ((flags >> 2) & 7) * 2;
    let speed = flags & 3;
    if brightness > 10 || speed > 2 || (effect == Effect::RainbowWave && flags & CUSTOM != 0) {
        return None;
    }
    Some(Setting {
        effect,
        color: [row[1], row[2], row[3]],
        brightness,
        speed,
    })
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Modern {
    bytes: Vec<u8>,
    profile: Profile,
}

impl Modern {
    pub fn decode(bytes: &[u8], profile: Profile) -> Result<Self, Error> {
        if !modern_models::models().any(|(_, p)| p == profile) {
            return Err(Error::new(
                "主板配置与 290 字节灯效协议不匹配",
                "The board profile does not match the 290-byte protocol.",
            ));
        }
        if bytes.len() != SAVE + 1 || bytes[0] != 0x50 {
            return Err(Error::new(
                "该主板需要 290 字节的 0x50 灯效报文",
                "This board requires a 290-byte 0x50 report.",
            ));
        }
        let data = &bytes[1..SAVE];
        if data.iter().all(|&b| b == 0) || data.iter().all(|&b| b == 0xff) {
            return Err(Error::new(
                "0x50 灯效报文为空，已停止操作",
                "Empty 0x50 report. Operation stopped.",
            ));
        }
        Ok(Self {
            bytes: bytes.to_vec(),
            profile,
        })
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    pub fn temporary(&self) -> Self {
        let mut next = self.clone();
        next.bytes[SAVE] = 0;
        next
    }

    fn direct(&self) -> bool {
        self.bytes[1..SAVE]
            .as_chunks::<AREA_SIZE>()
            .0
            .iter()
            .any(|r| r[0] == DIRECT)
    }

    pub fn channels(&self) -> Vec<Channel> {
        let direct = self.direct();
        ports(self.profile)
            .map(|(zone, area)| {
                let local = &self.bytes[block(area)];
                let linked = local[OPTIONS] & LINKED != 0;
                let active = if linked {
                    &self.bytes[block(SYNC_AREA)]
                } else {
                    local
                };
                let mut port = Channel::new(zone, setting(active), linked);
                if direct {
                    port.setting = None;
                    port.effects.clear();
                } else {
                    port.effects.retain(|&effect| {
                        (effect != Effect::RainbowWave || zone.argb())
                            && MODES.iter().any(|&(e, _)| effect == e)
                    });
                    port.auto_color = port.setting.is_some_and(|s| s.effect.uses_color())
                        && active[OPTIONS] & CUSTOM == 0;
                }
                port
            })
            .collect()
    }

    pub fn preview(&self, target: Target, s: Setting) -> Result<Self, Error> {
        s.validate(target)?;
        if self.direct() {
            return Err(Error::new(
                "请先退出逐灯直控，再设置灯效",
                "Exit per-LED mode before setting an effect.",
            ));
        }
        let mut selected = ports(self.profile)
            .filter(|&(zone, _)| target.contains(zone))
            .peekable();
        if selected.peek().is_none() {
            return Err(Error::missing_header(target));
        }
        if s.effect == Effect::RainbowWave && target == Target::All && self.profile.rgb != 0 {
            return Err(Error::new(
                "该主板的彩虹波仅可应用到 ARGB 接口",
                "This board supports Rainbow Wave on ARGB headers only.",
            ));
        }
        let (_, mode) = MODES.iter().find(|(e, _)| *e == s.effect).ok_or_else(|| {
            Error::new(
                format!("该主板不支持{}", s.effect.label()),
                format!(
                    "This board does not support {}.",
                    s.effect.label_in(crate::Language::English)
                ),
            )
        })?;

        // Even All means all exposed headers. Writing the shared SelectAll
        // area could silently recolor onboard LEDs, JAF and JPIPE.
        let mut next = self.temporary();
        for (_, area) in selected {
            let row = &mut next.bytes[block(area)];
            row[0] = *mode;
            if s.effect.uses_color() {
                for rgb in row[1..13].as_chunks_mut::<3>().0 {
                    rgb.copy_from_slice(&s.color);
                }
            }
            // ColorCount stores number of colors minus one. Wave uses four
            // firmware colors. Preserve reserved bits, direction and cycle.
            let count = if s.effect == Effect::RainbowWave {
                3
            } else {
                0
            };
            row[COLOR_COUNT] = (row[COLOR_COUNT] & !3) | count;
            let selection = if s.effect.uses_color() { CUSTOM } else { 0 };
            row[OPTIONS] =
                (row[OPTIONS] & DIRECTION) | selection | (s.brightness.div_ceil(2) << 2) | s.speed;
        }
        Ok(next)
    }

    pub fn matches_output(&self, expected: &Self) -> bool {
        // Compare all areas, including the untouched ones. The final byte is
        // a write instruction and may not be echoed by the controller.
        self.profile == expected.profile && self.bytes[..SAVE] == expected.bytes[..SAVE]
    }
}
