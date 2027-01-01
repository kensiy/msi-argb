//! MSI_7D26Led uses a second HID for onboard lighting. The external
//! headers live on the first MCU. Do not treat these as regular 7B10
//! boards, or send the first frame to both controllers.
use crate::{
    Channel, Effect, Error, Report, Setting, Target,
    profiles::{Profile, product_name},
};

pub(crate) const BOARDS: [(&str, u16, u16); 3] = [
    ("MEG Z690 GODLIKE (MS-7D26)", 0x7d26, 0x77a5),
    ("MEG X670E GODLIKE (MS-7D68)", 0x7d68, 0x0abe),
    ("MEG Z790 GODLIKE (MS-7D85)", 0x7d85, 0xe777),
];

pub(crate) fn lookup(product: &str) -> Option<(Profile, u16)> {
    let (_, id, pid) = *BOARDS
        .iter()
        .find(|(name, _, _)| name.eq_ignore_ascii_case(product_name(product)))?;
    let gen2 = id != 0x7d26;
    Some((
        Profile {
            id,
            rgb: 1,
            argb: if gen2 { 3 } else { 2 },
            gen2,
            common: false,
            power: false,
        },
        pid,
    ))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Dual {
    pub primary: Report,
    pub auxiliary: Report,
}

impl Dual {
    pub fn decode(first: &[u8], second: &[u8], profile: Profile) -> Result<Self, Error> {
        Ok(Self {
            primary: Report::for_board(first, profile)?,
            auxiliary: Report::decode(second)?,
        })
    }
    fn blocked(&self) -> bool {
        self.primary.direct() || self.auxiliary.as_bytes()[74] == 0x25
    }
    pub fn channels(&self) -> Vec<Channel> {
        let mut ports = self.primary.channels();
        for p in &mut ports {
            if self.blocked() {
                p.setting = None;
                p.effects.clear();
            }
            if !p.zone.argb() {
                p.effects.retain(|&e| e != Effect::RainbowWave)
            }
        }
        ports
    }
    pub fn temporary(&self) -> Self {
        Self {
            primary: self.primary.temporary(),
            auxiliary: self.auxiliary.temporary(),
        }
    }
    pub fn preview(&self, t: Target, s: Setting) -> Result<Self, Error> {
        if self.blocked() {
            return Err(Error::new(
                "双控制器处于逐灯直控模式",
                "The dual controller is in per-LED mode.",
            ));
        }
        let mut next = self.temporary();
        if t == Target::All {
            // Leave the global and auxiliary zones intact.
            for z in self.primary.zones() {
                next.primary = next.primary.preview(Target::One(z), s)?;
            }
        } else {
            next.primary = next.primary.preview(t, s)?;
        }
        Ok(next)
    }
    #[cfg(any(windows, test))]
    pub fn matches_output(&self, expected: &Self) -> bool {
        self.primary.matches_output(&expected.primary)
            && self.auxiliary.temporary() == expected.auxiliary.temporary()
    }
}
