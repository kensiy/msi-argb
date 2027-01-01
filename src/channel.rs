use crate::{Effect, Error, Language, Report, Setting, Target, Zone, color_hex, legacy::Legacy};

pub(crate) fn link_label(linked: bool, lang: Language) -> &'static str {
    if linked {
        lang.text("同步", "Synced")
    } else {
        lang.text("独立", "Independent")
    }
}

/// A physical, independently addressable header. No entry for the board-wide
/// sync group or the virtual "all LEDs" index used by the SDK.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Channel {
    pub zone: Zone,
    pub setting: Option<Setting>,
    pub linked: bool,
    pub auto_color: bool,
    pub effects: Vec<Effect>,
    pub brightness: bool,
    pub speed: bool,
}
impl Channel {
    pub fn new(zone: Zone, setting: Option<Setting>, linked: bool) -> Self {
        Self {
            zone,
            setting,
            linked,
            auto_color: false,
            effects: Effect::ALL.to_vec(),
            brightness: true,
            speed: true,
        }
    }
    pub fn describe(&self) -> String {
        self.describe_in(Language::Chinese)
    }
    pub fn describe_in(&self, lang: Language) -> String {
        let mut out = vec![link_label(self.linked, lang).to_owned()];
        if let Some(s) = self.setting {
            out.push(s.effect.label_in(lang).into());
            if s.effect.uses_color() {
                out.push(if self.auto_color {
                    lang.text("自动配色", "Auto color").into()
                } else {
                    color_hex(s.color)
                });
            }
            if self.brightness && s.effect != Effect::Off {
                out.push(format!(
                    "{} {}/10",
                    lang.text("亮度", "Brightness"),
                    s.brightness
                ));
            }
            if self.speed && s.effect.uses_speed() {
                out.push(format!("{} {}", lang.text("速度", "Speed"), s.speed));
            }
        } else {
            out.push(lang.text("未识别灯效", "Unknown effect").into());
        }
        out.join("  ")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Frame {
    Standard(Report),
    Legacy(Legacy),
    Dual(Box<crate::dual::Dual>),
    Modern(crate::modern::Modern),
}
impl Frame {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Self::Standard(r) => r.as_bytes(),
            Self::Dual(r) => r.primary.as_bytes(),
            Self::Legacy(r) => r.as_bytes(),
            Self::Modern(r) => r.as_bytes(),
        }
    }
    fn channels(&self) -> Vec<Channel> {
        match self {
            Self::Standard(r) => r.channels(),
            Self::Dual(r) => r.channels(),
            Self::Legacy(r) => r.channels(),
            Self::Modern(r) => r.channels(),
        }
    }
    fn preview(&self, t: Target, s: Setting) -> Result<Self, Error> {
        Ok(match self {
            Self::Standard(r) => Self::Standard(r.preview(t, s)?),
            Self::Dual(r) => Self::Dual(Box::new(r.preview(t, s)?)),
            Self::Legacy(r) => Self::Legacy(r.preview(t, s)?),
            Self::Modern(r) => Self::Modern(r.preview(t, s)?),
        })
    }
    #[cfg(any(windows, test))]
    pub(crate) fn temporary(&self) -> Self {
        match self {
            Self::Standard(r) => Self::Standard(r.temporary()),
            Self::Dual(r) => Self::Dual(Box::new(r.temporary())),
            Self::Legacy(r) => Self::Legacy(r.temporary()),
            Self::Modern(r) => Self::Modern(r.temporary()),
        }
    }
    #[cfg(any(windows, test))]
    pub(crate) fn matches_output(&self, expected: &Self) -> bool {
        match (self, expected) {
            (Self::Standard(a), Self::Standard(b)) => a.matches_output(b),
            (Self::Dual(a), Self::Dual(b)) => a.matches_output(b),
            (Self::Legacy(a), Self::Legacy(b)) => a.matches_output(b),
            (Self::Modern(a), Self::Modern(b)) => a.matches_output(b),
            _ => false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub model: String,
    pub channels: Vec<Channel>,
    pub power_supported: bool,
    pub(crate) frame: Option<Frame>,
}
impl Snapshot {
    pub(crate) fn native(model: &str, frame: Frame, power_supported: bool) -> Self {
        Self {
            model: model.to_owned(),
            channels: frame.channels(),
            power_supported,
            frame: Some(frame),
        }
    }
    pub fn from_report(model: &str, report: Report) -> Self {
        Self::native(model, Frame::Standard(report), true)
    }
    pub fn from_channels(model: &str, mut channels: Vec<Channel>) -> Result<Self, Error> {
        channels.sort_by_key(|c| c.zone);
        if channels.is_empty() {
            return Err(Error::new(
                "未识别到可控制的主板灯光接口",
                "No controllable motherboard lighting headers were detected.",
            ));
        }
        if channels.windows(2).any(|c| c[0].zone == c[1].zone) {
            return Err(Error::new(
                "灯光接口名称重复，无法确认对应关系",
                "Duplicate lighting header names. Cannot identify individual headers.",
            ));
        }
        Ok(Self {
            model: model.to_owned(),
            channels,
            power_supported: false,
            frame: None,
        })
    }
    pub fn raw(&self) -> Option<&[u8]> {
        self.frame.as_ref().map(Frame::bytes)
    }
    pub fn secondary(&self) -> Option<&[u8]> {
        if let Some(Frame::Dual(pair)) = &self.frame {
            Some(pair.auxiliary.as_bytes())
        } else {
            None
        }
    }
    pub fn is_sdk(&self) -> bool {
        self.frame.is_none()
    }
    pub fn zones(&self) -> impl Iterator<Item = Zone> + '_ {
        self.channels.iter().map(|c| c.zone)
    }
    pub fn channel(&self, z: Zone) -> Option<&Channel> {
        self.channels.iter().find(|c| c.zone == z)
    }
    pub fn setting(&self, z: Zone) -> Option<Setting> {
        self.channel(z)?.setting
    }
    pub fn contains(&self, t: Target) -> bool {
        self.zones().any(|z| t.contains(z))
    }
    pub fn supports(&self, t: Target, e: Effect) -> bool {
        self.contains(t)
            && self
                .channels
                .iter()
                .filter(|c| t.contains(c.zone))
                .all(|c| c.effects.contains(&e))
            && (e != Effect::RainbowWave
                || match t {
                    Target::One(z) => z.argb(),
                    Target::All => self.zones().any(Zone::argb),
                    Target::Argb => true,
                })
    }
    pub fn preview(&self, t: Target, s: Setting) -> Result<Self, Error> {
        s.validate(t)?;
        if !self.contains(t) {
            return Err(Error::missing_header(t));
        }
        if !self.supports(t, s.effect) {
            return Err(Error::new(
                format!("{t} 暂不支持{}，请检查接口或退出逐灯控制", s.effect.label()),
                format!(
                    "{} is unavailable for {}. Check the header or exit per-LED mode.",
                    s.effect.label_in(Language::English),
                    t.label(Language::English)
                ),
            ));
        }
        if let Some(frame) = &self.frame {
            return Ok(Self::native(
                &self.model,
                frame.preview(t, s)?,
                self.power_supported,
            ));
        }
        let mut next = self.clone();
        for port in next.channels.iter_mut().filter(|p| t.contains(p.zone)) {
            let mut setting = s;
            if let Some(current) = port.setting {
                if !port.speed {
                    setting.speed = current.speed
                }
                if !port.brightness {
                    setting.brightness = current.brightness
                }
            }
            port.setting = Some(setting);
            port.linked = false;
            port.auto_color = false;
        }
        Ok(next)
    }
}
