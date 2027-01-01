//! Older 0x52 controllers. LEDKeeper2 3.0.39.3's Nuvoton_7B16_MCU and
//! Nuvoton_7B12_MCU issue a single SetFeature, with the save byte last.
//! Cross-checks for packet sizes, port offsets and tested USB identities:
//! https://github.com/CalcProgrammer1/OpenRGB/tree/master/Controllers/MSIMotherboardController
//! Physical JRGB and JRAINBOW counts are from MSI's internal connector
//! specifications for each named board. No JCORSAIR or onboard LED writes.

use crate::{Channel, Effect, Error, Setting, Target, Zone, profiles::product_name};

const MASTER: usize = 41;
const CUSTOM: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LegacyProfile {
    /// The USB PID, which can differ from the model suffix.
    pub id: u16,
    pub len: usize,
}

const PRODUCTS: &[(&str, u16)] = &[
    ("B360 GAMING PRO CARBON (MS-7B16)", 0x7b16),
    ("H370 GAMING PRO CARBON (MS-7B16)", 0x7b16),
    ("MEG Z390 ACE (MS-7B12)", 0x7b12),
    ("MPG Z390 GAMING PRO CARBON (MS-7B17)", 0x7b17),
    ("MPG Z390 GAMING PRO CARBON AC (MS-7B17)", 0x7b17),
    // 7B17 revision 2 uses the 1720 HID controller.
    ("MPG Z390 GAMING EDGE AC (MS-7B17)", 0x1720),
    ("MAG Z390 TOMAHAWK (MS-7B18)", 0x7b18),
    ("MPG Z390M GAMING EDGE AC (MS-7B50)", 0x7b50),
    ("B450 GAMING PRO CARBON AC (MS-7B85)", 0x7b85),
    ("B450 GAMING PRO CARBON MAX WIFI (MS-7B85)", 0x7b85),
    ("MEG X399 CREATION (MS-7B92)", 0x7b92),
];

pub(crate) fn models() -> impl Iterator<Item = (&'static str, LegacyProfile)> {
    PRODUCTS.iter().map(|&(name, id)| {
        let len = if id == 0x7b16 { 112 } else { 162 };
        (name, LegacyProfile { id, len })
    })
}

pub(crate) fn lookup(product: &str) -> Option<LegacyProfile> {
    let product = product_name(product);
    models()
        .find(|(name, _)| name.eq_ignore_ascii_case(product))
        .map(|(_, p)| p)
}

#[derive(Clone, Copy)]
struct Port {
    zone: Zone,
    start: usize,
    link: usize,
    mask: u8,
}

impl LegacyProfile {
    pub fn zones(self) -> impl Iterator<Item = Zone> {
        self.ports().map(|p| p.zone)
    }
    fn ports(self) -> impl Iterator<Item = Port> {
        // Only the Z390M routes the last onboard slot to JRAINBOW2.
        [
            Port {
                zone: Zone::Jrainbow1,
                start: 11,
                link: MASTER + 8,
                mask: 2,
            },
            Port {
                zone: Zone::Jrainbow2,
                start: 141,
                link: MASTER + 8,
                mask: 4,
            },
            Port {
                zone: Zone::Jrgb1,
                start: 1,
                link: MASTER + 4,
                mask: 0x80,
            },
            Port {
                zone: Zone::Jrgb2,
                start: 151,
                link: MASTER + 4,
                mask: 0x80,
            },
        ]
        .into_iter()
        .filter(move |p| match p.zone {
            Zone::Jrainbow2 => self.id == 0x7b50,
            Zone::Jrgb2 => self.len == 162,
            _ => true,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Legacy {
    bytes: Vec<u8>,
    profile: LegacyProfile,
}

impl Legacy {
    pub fn decode(bytes: &[u8], profile: LegacyProfile) -> Result<Self, Error> {
        if !models().any(|(_, p)| profile == p) {
            return Err(Error::new(
                "旧款主板控制器和报文长度不匹配",
                "The report length does not match this legacy controller.",
            ));
        }
        if bytes.len() != profile.len || bytes[0] != 0x52 {
            return Err(Error::new(
                format!("该主板需要 {} 字节的 0x52 灯效报文", profile.len),
                format!("This board requires a {}-byte 0x52 report.", profile.len),
            ));
        }
        let payload = &bytes[1..profile.len - 1];
        if payload.iter().all(|&x| x == 0) || payload.iter().all(|&x| x == 0xff) {
            return Err(Error::new(
                "灯效报文为空，请检查灯控器",
                "Empty lighting report. Check the controller.",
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
        let mut frame = self.clone();
        frame.bytes[self.profile.len - 1] = 0;
        frame
    }

    fn linked(&self, p: Port) -> bool {
        self.bytes[p.link] & p.mask != 0
    }

    fn block(&self, p: Port) -> &[u8] {
        let i = if self.linked(p) { MASTER } else { p.start };
        &self.bytes[i..i + 9]
    }

    fn setting(&self, p: Port) -> Option<Setting> {
        let b = self.block(p);
        let effect = Effect::ALL.into_iter().find(|&e| e as u8 == b[0])?;
        Some(Setting {
            effect,
            color: [b[1], b[2], b[3]],
            brightness: (b[4] >> 2) & 0x1f,
            speed: b[4] & 3,
        })
    }

    fn direct(&self) -> bool {
        self.bytes[MASTER] == 0x25 || self.profile.ports().any(|p| self.bytes[p.start] == 0x25)
    }

    pub fn channels(&self) -> Vec<Channel> {
        let direct = self.direct();
        self.profile
            .ports()
            .map(|p| {
                let mut c = Channel::new(p.zone, self.setting(p), self.linked(p));
                if direct {
                    c.setting = None;
                    c.effects.clear();
                } else if !p.zone.argb() {
                    c.effects.retain(|&e| e != Effect::RainbowWave);
                }
                c.auto_color = c.setting.is_some_and(|s| s.effect.uses_color())
                    && self.block(p)[8] & CUSTOM == 0;
                c
            })
            .collect()
    }

    fn encode(&mut self, p: Port, s: Setting) {
        let b = &mut self.bytes[p.start..p.start + 9];
        let color = if s.effect.uses_color() {
            s.color
        } else {
            [0; 3]
        };
        b[0] = s.effect as u8;
        b[1..4].copy_from_slice(&color);
        b[4] = (b[4] & 0x80) | (s.brightness << 2) | s.speed;
        b[5..8].copy_from_slice(&color);
        if s.effect == Effect::RainbowWave {
            b[8] &= !CUSTOM;
        } else {
            b[8] |= CUSTOM;
        }
    }

    pub fn preview(&self, target: Target, setting: Setting) -> Result<Self, Error> {
        setting.validate(target)?;
        if self.direct() {
            return Err(Error::new(
                "请先退出逐灯直控，再设置灯效",
                "Exit per-LED mode before setting an effect.",
            ));
        }
        if !self.profile.ports().any(|p| target.contains(p.zone)) {
            return Err(Error::missing_header(target));
        }
        if setting.effect == Effect::RainbowWave && target == Target::All {
            return Err(Error::new(
                "该主板的彩虹波仅可应用到 ARGB 接口",
                "This board supports Rainbow Wave on ARGB headers only.",
            ));
        }
        let mut next = self.temporary();
        // Write only the requested header blocks. A board-wide sync command
        // would also recolor onboard lighting and unrelated accessories.
        for p in self.profile.ports().filter(|p| target.contains(p.zone)) {
            next.bytes[p.link] &= !p.mask;
            next.encode(p, setting);
        }
        // The two JRGB headers share a single link bit. Preserve a linked
        // sibling's visible color when detaching the requested header.
        for p in self.profile.ports().filter(|p| !target.contains(p.zone)) {
            if self.linked(p) && !next.linked(p) {
                if self
                    .setting(p)
                    .is_none_or(|s| s.effect == Effect::RainbowWave)
                {
                    return Err(Error::new(
                        format!("两路 JRGB 共用同步位，无法单独保留 {} 的效果", p.zone),
                        format!(
                            "The JRGB headers share a sync bit. Cannot preserve the effect on {}.",
                            p.zone
                        ),
                    ));
                }
                let src = self.block(p);
                let dst = &mut next.bytes[p.start..p.start + 9];
                dst[..4].copy_from_slice(&src[..4]);
                dst[4] = (dst[4] & 0x80) | (src[4] & 0x7f);
                dst[5..8].copy_from_slice(&src[5..8]);
                dst[8] = (dst[8] & !CUSTOM) | (src[8] & CUSTOM);
            }
        }
        Ok(next)
    }

    #[cfg(any(windows, test))]
    pub fn matches_output(&self, expected: &Self) -> bool {
        self.profile == expected.profile
            && self
                .profile
                .ports()
                .all(|p| self.linked(p) == expected.linked(p) && self.block(p) == expected.block(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEN: Setting = Setting {
        effect: Effect::Static,
        color: [0, 255, 0],
        brightness: 7,
        speed: 2,
    };

    fn sample(id: u16) -> Legacy {
        let (_, profile) = models().find(|(_, p)| p.id == id).unwrap();
        let mut bytes = vec![0; profile.len];
        bytes[0] = 0x52;
        for offset in (1..profile.len - 1).step_by(10) {
            bytes[offset..offset + 10].copy_from_slice(&[2, 255, 0, 0, 21, 255, 0, 0, 128, 68]);
        }
        bytes[profile.len - 1] = 1;
        Legacy::decode(&bytes, profile).unwrap()
    }

    #[test]
    fn legacy_profiles_need_an_exact_product_and_matching_length() {
        assert!(lookup("MS-7B16").is_none());
        assert!(lookup("UNKNOWN (MS-7B85)").is_none());
        assert_eq!(
            lookup("MSI MPG Z390 GAMING EDGE AC (MS-7B17)").unwrap().id,
            0x1720
        );
        for (name, profile) in models() {
            assert_eq!(lookup(name), Some(profile));
            let frame = sample(profile.id);
            let mut bytes = frame.as_bytes().to_vec();
            bytes[0] = 0x53;
            assert!(Legacy::decode(&bytes, profile).is_err());
            bytes.fill(0);
            bytes[0] = 0x52;
            assert!(Legacy::decode(&bytes, profile).is_err());
            assert!(Legacy::decode(&frame.as_bytes()[..profile.len - 1], profile).is_err());
            let count = match profile.id {
                0x7b16 => 2,
                0x7b50 => 4,
                _ => 3,
            };
            assert_eq!(frame.channels().len(), count);
            let changed = frame.preview(Target::All, GREEN).unwrap();
            assert!(changed.channels().iter().all(|c| c.setting == Some(GREEN)));
            assert!(changed.matches_output(&changed));
            assert!(!changed.matches_output(&frame));
        }
    }

    #[test]
    fn legacy_headers_use_their_own_blocks_and_clear_the_flash_flag() {
        for (id, zone, start) in [
            (0x7b16, Zone::Jrainbow1, 11),
            (0x7b16, Zone::Jrgb1, 1),
            (0x7b50, Zone::Jrainbow2, 141),
            (0x7b85, Zone::Jrgb2, 151),
        ] {
            let base = sample(id);
            let next = base.preview(Target::One(zone), GREEN).unwrap();
            let mut expected = base.temporary();
            expected.bytes[start..start + 9].copy_from_slice(&[1, 0, 255, 0, 30, 0, 255, 0, 128]);
            assert_eq!(next, expected);
            assert_eq!(next.as_bytes().last(), Some(&0));
            assert_eq!(base.as_bytes().last(), Some(&1));
        }
        for id in [0x7b16, 0x7b85] {
            assert!(
                sample(id)
                    .preview(Target::One(Zone::Jrainbow2), GREEN)
                    .is_err()
            );
        }
    }

    #[test]
    fn legacy_unlink_preserves_the_sibling_and_checks_readback() {
        let mut base = sample(0x7b50);
        base.bytes[45] |= 0x80;
        base.bytes[42..45].copy_from_slice(&[1, 2, 3]);
        let prior = base.channels();
        let mut changed = base.preview(Target::One(Zone::Jrgb1), GREEN).unwrap();
        let current = changed.channels();
        assert_eq!(prior[3].setting, current[3].setting);
        assert_eq!(current[3].setting.unwrap().color, [1, 2, 3]);
        assert!(prior[3].linked && !current[3].linked);
        assert_eq!(current[2].setting, Some(GREEN));
        assert_eq!(&prior[..2], &current[..2]);
        let expected = changed.clone();
        changed.bytes[152] ^= 1;
        assert!(!changed.matches_output(&expected));
        base.bytes[41] = 0x25;
        assert!(base.channels().iter().all(|c| c.effects.is_empty()));
        assert!(base.preview(Target::All, GREEN).is_err());
    }

    #[test]
    fn legacy_rainbow_is_limited_to_present_argb_headers() {
        let s = Setting {
            effect: Effect::RainbowWave,
            ..GREEN
        };
        let base = sample(0x7b50);
        let next = base.preview(Target::Argb, s).unwrap();
        assert_eq!(next.bytes[11], 26);
        assert_eq!(next.bytes[141], 26);
        assert_eq!(next.bytes[19] & 0x80, 0);
        assert_eq!(next.bytes[149] & 0x80, 0);
        assert_eq!(&next.bytes[21..141], &base.bytes[21..141]);
        assert!(base.preview(Target::All, s).is_err());
        assert!(base.preview(Target::One(Zone::Jrgb2), s).is_err());
    }
}
