use crate::{
    fan,
    layout::{Control, Layout},
};
use msi_argb::{
    Channel, Device, Effect, Setting, Snapshot, Target, Zone, color_hex, msi_running, parse_color,
};
use std::{sync::mpsc, time::Instant};

pub const BASE: u32 = 0x101318;
pub const PANEL: u32 = 0x171b21;
pub const BUTTON: u32 = 0x262c35;
pub const LINE: u32 = 0x343c47;
pub const TEXT: u32 = 0xecf0f5;
pub const DIM: u32 = 0xa5b1c1;
pub const ACCENT: u32 = 0x5ee6c8;
pub const WARN: u32 = 0xf8bf75;
pub const ERROR: u32 = 0xff8b8a;

#[derive(Clone, Copy)]
pub enum Action {
    Refresh,
    Apply(Target, Setting),
    Power(Option<bool>),
    Cycle,
}

enum Outcome {
    Settings(Box<Snapshot>, Option<bool>),
    Power(bool),
}

impl Outcome {
    fn settings(report: Snapshot, power: Option<bool>) -> Self {
        Self::Settings(Box::new(report), power)
    }
}
impl Action {
    fn run(self) -> Result<Outcome, String> {
        let device = Device::open()?;
        match self {
            Self::Refresh => {
                let report = device.read()?;
                let power = if report.power_supported {
                    // A simultaneous query by LEDKeeper can consume a reply.
                    // Only retry a status query, never repeat a change.
                    device
                        .power(None)
                        .or_else(|_| {
                            std::thread::sleep(std::time::Duration::from_millis(90));
                            device.power(None)
                        })
                        .ok()
                } else {
                    None
                };
                Ok(Outcome::settings(report, power))
            }
            Self::Apply(target, setting) => Ok(Outcome::settings(
                device.apply(target, setting)?,
                device.power(None).ok(),
            )),
            Self::Power(change) => device.power(change).map(Outcome::Power),
            Self::Cycle => Ok(Outcome::settings(device.cycle_power()?, Some(true))),
        }
    }
}

pub struct Pending {
    action: Action,
    rx: mpsc::Receiver<Result<Outcome, String>>,
}

pub struct Panel {
    execute: fn(Action) -> Result<Outcome, String>,
    pub report: Option<Snapshot>,
    pub dirty: bool,
    pub clock: f64,
    pub model: String,
    pub power: Option<bool>,
    pub msi: bool,
    pub pending: Option<Pending>,
    pub message: (String, u32),
    pub target: Target,
    pub draft: Setting,
    pub hex: String,
    observer: Option<mpsc::Receiver<Result<Snapshot, String>>>,
    last_observed: Instant,
    pub rotor_degrees: f32,
    pub hover: Option<Control>,
    pub pressed: Option<Control>,
    pub focus: Option<Control>,
    pub keyboard: bool,
    pub picker: bool,
    pub hsv: [f32; 3],
    pub caret: usize,
    pub anchor: usize,
    pub active: bool,
}

impl Drop for Panel {
    fn drop(&mut self) {
        // Finish in-flight writes, especially the ON half of a power cycle.
        if let Some(pending) = &self.pending
            && !matches!(pending.action, Action::Refresh | Action::Power(None))
        {
            let _ = pending.rx.recv();
        }
    }
}

impl Panel {
    pub fn new() -> Self {
        let color = [0x4c, 0xe4, 0xc0];
        Self {
            execute: Action::run,
            report: None,
            dirty: false,
            clock: 0.,
            model: msi_argb::board_name().unwrap_or_default(),
            power: None,
            msi: false,
            pending: None,
            message: (String::new(), DIM),
            target: Target::Argb,
            draft: Setting {
                effect: Effect::RainbowWave,
                color,
                brightness: 8,
                speed: 1,
            },
            hex: color_hex(color),
            observer: None,
            last_observed: Instant::now(),
            rotor_degrees: 0.,
            hover: None,
            pressed: None,
            focus: None,
            keyboard: false,
            picker: false,
            hsv: fan::to_hsv(color),
            caret: 0,
            anchor: 0,
            active: true,
        }
    }

    pub fn start(&mut self, action: Action) {
        if self.pending.is_some() {
            return;
        }
        self.observer = None;
        self.last_observed = Instant::now();
        self.msi = msi_running();
        let (tx, rx) = mpsc::channel();

        let execute = self.execute;
        self.pending = Some(Pending { action, rx });
        std::thread::spawn(move || {
            let _ = tx.send(execute(action));
        });
    }

    pub fn poll(&mut self) {
        let Some(pending) = &self.pending else { return };
        let result = match pending.rx.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err("设备任务意外终止，请刷新".into()),
        };
        let action = pending.action;
        self.pending = None;
        self.message = match result {
            Ok(Outcome::Settings(report, power)) => {
                let report = *report;
                self.model.clone_from(&report.model);
                let changed = self
                    .report
                    .as_ref()
                    .is_none_or(|r| !r.zones().eq(report.zones()));
                self.report = Some(report);
                if changed || !self.targets().contains(&self.target) {
                    let first = self
                        .channels()
                        .iter()
                        .find(|c| {
                            c.setting
                                .is_some_and(|s| s.effect != Effect::Off && s.brightness > 0)
                        })
                        .unwrap_or(&self.channels()[0])
                        .zone;
                    self.target = Target::One(first);
                }
                if !matches!(action, Action::Cycle) || changed {
                    self.select_target(self.target);
                }
                if let Action::Apply(target, s) = action {
                    if power.is_some() {
                        self.power = power;
                    }
                    (format!("{target} · {}设置已回读", s.effect.label()), ACCENT)
                } else if matches!(action, Action::Cycle) {
                    self.power = power;
                    ("总开关已先关后开，分区配置未变".into(), ACCENT)
                } else {
                    self.power = power;
                    ("已读取各接口设置，点击风扇可单独调色".into(), DIM)
                }
            }
            Ok(Outcome::Power(on)) => {
                self.power = Some(on);
                if on {
                    ("LED 总开关已开启".into(), ACCENT)
                } else {
                    ("LED 总开关已关闭，分区灯效不会点亮".into(), WARN)
                }
            }
            Err(e) => {
                if matches!(action, Action::Power(_)) {
                    self.power = None;
                } else if matches!(action, Action::Apply(..)) {
                    // Keep the draft and previous snapshot available for retry. A partial
                    // write is never rendered as a confirmed color.
                    self.dirty = true;
                } else {
                    self.report = None;
                    self.power = None;
                    self.picker = false;
                    self.dirty = false;
                }
                (e, ERROR)
            }
        };
    }

    pub fn advance(&mut self, seconds: f32) {
        // The impeller runs independently of the LEDs and their speed setting.
        let dt = seconds.min(0.1);
        self.clock += f64::from(dt);
        self.rotor_degrees = (self.rotor_degrees + 78. * dt) % 360.;
    }

    // Only call from visible frames. A passive refresh uses a read-only
    // feature handle. No global power commands or SDK sessions here.
    pub fn observe(&mut self) -> bool {
        if self.pending.is_some() || self.picker || self.pressed.is_some() {
            return false;
        }
        if let Some(rx) = &self.observer {
            let snapshot = match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return false,
                Ok(Ok(snapshot)) => Some(snapshot),
                _ => None,
            };
            self.observer = None;
            self.last_observed = Instant::now();
            if let Some(snapshot) = snapshot {
                return self.update_from(snapshot);
            }
            return false;
        }
        if self.last_observed.elapsed().as_secs() >= 5
            && self.report.as_ref().is_some_and(|r| !r.is_sdk())
        {
            let (tx, rx) = mpsc::channel();
            self.observer = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(Device::open().and_then(|d| d.read()));
            });
        }
        false
    }
    fn update_from(&mut self, r: Snapshot) -> bool {
        let Some(old) = &self.report else {
            return false;
        };
        if old.model != r.model || !old.zones().eq(r.zones()) || old.channels == r.channels {
            return false;
        }
        self.report = Some(r);
        if !self.dirty {
            self.select_target(self.target);
            self.message = ("检测到设备设置变化，已更新各接口灯效".into(), DIM);
        }
        true
    }
    pub fn level_step(&self) -> i32 {
        if self
            .report
            .as_ref()
            .and_then(|r| r.raw())
            .is_some_and(|raw| raw.len() == 290)
        {
            2
        } else {
            1
        }
    }
    pub fn channels(&self) -> &[Channel] {
        self.report.as_ref().map_or(&[], |r| r.channels.as_slice())
    }
    pub fn targets(&self) -> Vec<Target> {
        let ports = self.channels();
        let mut targets = vec![];
        if ports.len() > 1 {
            targets.push(Target::All);
        }
        let n = ports.iter().filter(|c| c.zone.argb()).count();
        if n > 1 && n < ports.len() {
            targets.push(Target::Argb);
        }
        if ports.len() <= 4 {
            targets.extend(ports.iter().map(|p| Target::One(p.zone)));
        } else if let Target::One(z) = self.target
            && ports.iter().any(|c| c.zone == z)
        {
            targets.push(self.target);
        }
        targets
    }
    pub fn targeted(&self) -> impl Iterator<Item = &Channel> {
        self.channels()
            .iter()
            .filter(|c| self.target.contains(c.zone))
    }
    pub fn mixed(&self) -> bool {
        if self.dirty {
            return false;
        }
        let mut it = self.targeted();
        let current = it.next().and_then(|c| c.setting);
        it.any(|c| c.setting != current)
    }
    fn select_target(&mut self, t: Target) {
        self.target = t;
        self.dirty = false;
        let initial = self.targeted().find_map(|c| c.setting);
        if let Some(s) = initial {
            self.draft = Setting {
                brightness: s.brightness.min(10),
                speed: s.speed.min(2),
                ..s
            };
            if !s.effect.uses_color() && s.color == [0; 3] {
                self.draft.color = [0x4c, 0xe4, 0xc0];
            }
            if s.effect == Effect::Off && s.brightness == 0 {
                self.draft.brightness = 8
            }
        }
        if let Some(r) = &self.report
            && !r.supports(t, self.draft.effect)
        {
            self.draft.effect = crate::layout::EFFECTS
                .into_iter()
                .find(|&e| r.supports(t, e))
                .unwrap_or(Effect::Off);
        }
        self.hex = color_hex(self.draft.color);
        self.caret = self.hex.len();
        self.anchor = self.caret;
        self.hsv = fan::to_hsv(self.draft.color);
    }
    pub fn previewing(&self, z: Zone) -> bool {
        self.dirty && self.target.contains(z) && !self.invalid_hex()
    }
    pub fn visible_light(&self, c: &Channel) -> Option<Setting> {
        if self.power == Some(false) {
            return None;
        }
        if self.previewing(c.zone) {
            return Some(self.draft);
        }
        if c.auto_color {
            return None;
        }
        c.setting
    }
    pub fn has_power(&self) -> bool {
        self.report.as_ref().is_some_and(|r| r.power_supported)
    }
    pub fn invalid_hex(&self) -> bool {
        self.draft.effect.uses_color() && parse_color(&self.hex).is_err()
    }

    pub fn busy_cycle(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|task| matches!(task.action, Action::Cycle))
    }

    pub fn enabled(&self, c: Control) -> bool {
        let ready = self.pending.is_none() && self.report.is_some();
        match c {
            Control::Popup | Control::Message => false,
            Control::Refresh => self.pending.is_none(),
            Control::Power => ready && self.has_power(),
            Control::Cycle => ready && self.has_power() && self.power.is_some(),
            Control::Apply => {
                ready
                    && !self.invalid_hex()
                    && self
                        .report
                        .as_ref()
                        .is_some_and(|r| r.supports(self.target, self.draft.effect))
                    && (self.dirty
                        || (!self.mixed()
                            && self.targeted().all(|c| {
                                c.setting.is_some_and(|s| s.effect == self.draft.effect)
                                    && !c.auto_color
                            })))
            }
            _ if !ready => false,
            Control::Effect(e) => self
                .report
                .as_ref()
                .is_some_and(|r| r.supports(self.target, e)),
            Control::Speed(_) => self.draft.effect.uses_speed() && self.targeted().all(|p| p.speed),
            Control::Level => {
                self.draft.effect != Effect::Off && self.targeted().all(|p| p.brightness)
            }
            Control::Target(t) => self.report.as_ref().is_some_and(|r| r.contains(t)),
            Control::Read(z) => self.channels().iter().any(|c| c.zone == z),
            _ => self.draft.effect.uses_color(),
        }
    }

    pub fn edited(&mut self) {
        if self.report.is_some() {
            self.dirty = true;
            self.message = if self.power == Some(false) {
                ("LED 总开关已关闭，开启后才能看到灯效".into(), WARN)
            } else {
                ("正在预览，修改尚未应用到设备".into(), DIM)
            };
        }
    }
    pub fn activate(&mut self, c: Control) {
        if !self.enabled(c) {
            return;
        }
        match c {
            Control::Refresh => self.start(Action::Refresh),
            Control::Power => self.start(Action::Power(self.power.map(|v| !v))),
            Control::Cycle => self.start(Action::Cycle),
            Control::Apply => self.start(Action::Apply(self.target, self.draft)),
            Control::Read(z) | Control::Target(Target::One(z)) => {
                self.select_target(Target::One(z));
                self.message = (format!("{z} · 已载入设备回读设置"), DIM);
            }
            Control::Target(t) => {
                self.select_target(t);
                self.message = (
                    if self.mixed() {
                        "各接口灯效不同，选择灯效后可统一应用".into()
                    } else {
                        format!("{t} · 已载入设备回读设置")
                    },
                    DIM,
                );
            }
            Control::Effect(e) => {
                if e != self.draft.effect || !self.dirty {
                    self.draft.effect = e;
                    self.edited();
                }
            }
            Control::Speed(v) => {
                self.draft.speed = v;
                self.edited();
            }
            Control::Preset(v) => {
                let [_, r, g, b] = v.to_be_bytes();
                self.draft.color = [r, g, b];
                self.hsv = fan::to_hsv(self.draft.color);
                self.sync_color();
            }
            Control::Picker | Control::ClosePicker => {
                self.picker = !self.picker;
                self.focus = Some(Control::Picker);
            }
            _ => (),
        }
    }

    fn sync_color(&mut self) {
        self.hex = color_hex(self.draft.color);
        self.caret = self.hex.len();
        self.anchor = self.caret;
        self.edited();
    }
    pub fn selection(&self) -> std::ops::Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.hex.len();
    }
    pub fn edit(&mut self, insert: &str) {
        // Accept ASCII only so a byte offset is always a valid caret index.
        let range = self.selection();
        if insert.len() + self.hex.len() - range.len() > 7
            || !insert.is_ascii()
            || insert.bytes().any(|b| b.is_ascii_control())
        {
            return;
        }
        self.caret = range.start + insert.len();
        self.anchor = self.caret;
        self.hex.replace_range(range, &insert.to_ascii_uppercase());
        if let Ok(color) = parse_color(&self.hex) {
            self.draft.color = color;
            self.hsv = fan::to_hsv(color);
        }
        self.edited();
    }
    pub fn adjust_picker(&mut self) {
        let [h, s, v] = self.hsv.map(|value| value.clamp(0., 1.));
        self.hsv = [h, s, v];
        self.draft.color = fan::hsv(h, s, v);
        self.sync_color();
    }
    pub fn drag(&mut self, layout: &Layout, x: f32, y: f32) {
        let Some(c) = self.pressed else {
            return;
        };
        let r = layout.area(c);
        match c {
            Control::Level => {
                let pos = ((x - r.x - 9.) / (r.w - 18.)).clamp(0., 1.);
                let step = self.level_step() as f32;
                self.draft.brightness = ((10. * pos / step).round() * step) as u8;
                self.edited();
            }
            Control::Hue | Control::Saturation => {
                if c == Control::Hue {
                    self.hsv[0] = (y - r.y) / r.h;
                } else {
                    self.hsv[1] = (x - r.x) / r.w;
                    self.hsv[2] = 1. - (y - r.y) / r.h;
                }
                self.adjust_picker();
            }
            Control::Hex => {
                self.caret = (((x - r.x - 12.) / 9.35).round() as usize).min(self.hex.len())
            }
            _ => (),
        }
    }
    pub fn hint(&self) -> Option<String> {
        let c = if self.keyboard {
            self.focus
        } else {
            self.hover
        }?;
        let msg = match c {
            Control::Read(z) | Control::Target(Target::One(z)) => {
                return self
                    .report
                    .as_ref()?
                    .channel(z)
                    .map(|c| format!("{z}   设备回读 · {}", c.describe()));
            }
            Control::Target(Target::All) => "统一设置当前主板的所有可控灯光接口",
            Control::Target(Target::Argb) => "统一设置 ARGB，保留其余接口的灯效",
            Control::Effect(Effect::RainbowWave) if !self.enabled(c) => {
                "彩虹波需要选择 ARGB 或全部接口"
            }
            Control::Picker => "打开调色板，拖动选色可实时预览",
            Control::Preset(rgb) => return Some(format!("#{rgb:06X}")),
            Control::Power | Control::Cycle if !self.has_power() => {
                "此控制器未开放总开关，可选择全部接口再应用关闭"
            }
            Control::Cycle => "关闭所有灯光 3 秒再开启，保留各接口原有灯效",
            Control::Power => "立即操作总开关，独立于应用灯效",
            Control::Apply => "仅写入所选灯效，保持 LED 总开关状态",
            _ => return None,
        };
        Some(msg.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{EFFECTS, MIN_H, MIN_W};
    use std::time::Duration;

    fn snapshot() -> Snapshot {
        let mut data = [0u8; 185];
        data[0] = 0x52;
        data[41] = 100;
        data[52] = 100;
        Snapshot::from_report("test", msi_argb::Report::decode(&data).unwrap())
    }
    fn simulated() -> Panel {
        let mut p = Panel::new();
        p.execute = |action| match action {
            Action::Refresh => Ok(Outcome::settings(snapshot(), Some(true))),
            Action::Apply(target, s) => Ok(Outcome::settings(snapshot().preview(target, s)?, None)),
            Action::Power(change) => Ok(Outcome::Power(change.unwrap_or(true))),
            Action::Cycle => Ok(Outcome::settings(snapshot(), Some(true))),
        };
        p.report = Some(snapshot());
        p.power = Some(true);
        p
    }
    fn complete(p: &mut Panel) {
        for _ in 0..100 {
            p.poll();
            if p.pending.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("simulated command timed out");
    }
    fn click(p: &mut Panel, c: Control) {
        let l = Layout::new(956., 666., p);
        let r = l.area(c);
        assert_eq!(l.hit(r.cx(), r.cy()), Some(c));
        p.mouse_down(&l, r.cx(), r.cy(), false);
        p.mouse_up(&l, r.cx(), r.cy());
    }

    #[test]
    fn panel_controls_remain_reachable_at_every_size() {
        for (w, h) in [(MIN_W, MIN_H), (956., 666.), (1920., 1080.), (880., 1200.)] {
            for count in 1..=Zone::ALL.len() {
                let mut p = simulated();
                p.report = Some(
                    Snapshot::from_channels(
                        "test",
                        Zone::ALL[..count]
                            .iter()
                            .map(|&z| Channel::new(z, None, false))
                            .collect(),
                    )
                    .unwrap(),
                );
                p.target = Target::One(Zone::Jrainbow1);
                p.draft.effect = Effect::Static;
                let l = Layout::new(w, h, &p);
                assert_eq!(
                    l.controls
                        .iter()
                        .flatten()
                        .filter(|(c, _)| matches!(c, Control::Read(_)))
                        .count(),
                    count
                );
                for &(control, r) in l.controls.iter().flatten() {
                    assert!(
                        r.x >= 0. && r.y >= 0. && r.right() <= w && r.y + r.h <= h,
                        "{r:?} {control:?}"
                    );
                    assert_eq!(l.hit(r.cx(), r.cy()), Some(control));
                    if let Control::Read(_) = control {
                        let (square, _) = l.fan(r);
                        assert!(
                            r.has(square.x, square.y) && r.has(square.right(), square.y + square.h),
                            "{r:?} {square:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn only_edited_fans_preview_and_other_ports_retain_their_colors() {
        let mut p = simulated();
        let red = Setting {
            effect: Effect::Breathing,
            color: [255, 0, 0],
            brightness: 10,
            speed: 1,
        };
        let blue = Setting {
            effect: Effect::Static,
            color: [0, 0, 255],
            ..red
        };
        let first = Zone::Jrainbow1;
        let second = Zone::Jrainbow2;
        p.report = Some(
            snapshot()
                .preview(Target::One(first), red)
                .unwrap()
                .preview(Target::One(second), blue)
                .unwrap(),
        );
        click(&mut p, Control::Read(first));
        assert_eq!(p.draft, red);
        click(&mut p, Control::Preset(0x40beff));
        let light = |p: &Panel, z: Zone| {
            p.visible_light(p.report.as_ref().unwrap().channel(z).unwrap())
                .unwrap()
        };
        assert_eq!(light(&p, first).color, [0x40, 0xbe, 0xff]);
        assert_eq!(light(&p, second), blue);
        assert_eq!(light(&p, Zone::Jrgb1).effect, Effect::Off);
        let external = Setting {
            color: [0, 255, 0],
            ..blue
        };
        let reported = p
            .report
            .as_ref()
            .unwrap()
            .preview(Target::One(second), external)
            .unwrap();
        assert!(p.update_from(reported));
        assert_eq!(light(&p, first).color, [0x40, 0xbe, 0xff]);
        assert_eq!(light(&p, second), external);
        let blue = external;
        click(&mut p, Control::Read(second));
        assert_eq!(p.draft, blue);
        assert!(!p.dirty);
        assert_eq!(light(&p, first), red);
        click(&mut p, Control::Target(Target::Argb));
        assert!(p.mixed() && !p.enabled(Control::Apply));
        click(&mut p, Control::Effect(Effect::Static));
        assert_eq!(light(&p, first), light(&p, second));
        assert_eq!(light(&p, Zone::Jrgb1).effect, Effect::Off);
        p.power = Some(false);
        assert!(p.channels().iter().all(|c| p.visible_light(c).is_none()));
        let before = p.rotor_degrees;
        p.advance(0.05);
        assert!(p.rotor_degrees > before);
    }

    #[test]
    fn all_target_effect_combinations_are_valid_and_preview_only() {
        let mut p = simulated();
        for t in p.targets() {
            click(&mut p, Control::Target(t));
            for e in EFFECTS {
                let allowed = !(t == Target::One(Zone::Jrgb1) && e == Effect::RainbowWave);
                assert_eq!(p.enabled(Control::Effect(e)), allowed);
                click(&mut p, Control::Effect(e));
                if allowed {
                    assert_eq!(p.draft.effect, e);
                }
                assert!(p.draft.validate(t).is_ok());
                assert!(p.pending.is_none());
            }
        }
        click(&mut p, Control::Target(Target::All));
        click(&mut p, Control::Effect(Effect::RainbowWave));
        click(&mut p, Control::Target(Target::One(Zone::Jrgb1)));
        assert_eq!(p.draft.effect, Effect::Off);
    }

    #[test]
    fn power_cycle_and_apply_use_separate_actions() {
        let mut p = simulated();
        p.report = None;
        assert!(!p.enabled(Control::Apply));
        click(&mut p, Control::Refresh);
        complete(&mut p);
        click(&mut p, Control::Power);
        complete(&mut p);
        assert_eq!(p.power, Some(false));
        click(&mut p, Control::Target(Target::Argb));
        click(&mut p, Control::Effect(Effect::Breathing));
        click(&mut p, Control::Preset(0xff535c));
        click(&mut p, Control::Speed(2));
        let draft = p.draft;
        click(&mut p, Control::Cycle);
        assert!(p.busy_cycle() && !p.enabled(Control::Power) && !p.enabled(Control::Apply));
        complete(&mut p);
        assert_eq!(p.power, Some(true));
        assert_eq!(p.report, Some(snapshot()));
        assert_eq!(p.draft, draft);
        click(&mut p, Control::Apply);
        complete(&mut p);
        assert_eq!(p.power, Some(true));
        for z in [Zone::Jrainbow1, Zone::Jrainbow2] {
            assert_eq!(p.report.as_ref().unwrap().setting(z), Some(draft));
        }
        assert_eq!(
            p.report.as_ref().unwrap().setting(Zone::Jrgb1),
            snapshot().setting(Zone::Jrgb1)
        );
    }

    #[test]
    fn color_entry_and_drag_update_the_same_draft() {
        let mut p = simulated();
        p.report = Some(snapshot());
        click(&mut p, Control::Effect(Effect::Static));
        click(&mut p, Control::Hex);
        p.edit("bad");
        assert!(!p.enabled(Control::Apply));
        p.select_all();
        p.edit("#aabbcc");
        assert_eq!(p.draft.color, [0xaa, 0xbb, 0xcc]);
        assert!(p.enabled(Control::Apply));
        click(&mut p, Control::Picker);
        let l = Layout::new(956., 666., &p);
        let r = l.area(Control::Saturation);
        p.mouse_down(&l, r.cx(), r.cy(), false);
        p.mouse_move(&l, r.right() + 50., r.y - 10.);
        p.mouse_up(&l, r.right() + 50., r.y - 10.);
        assert_eq!(p.hsv[1..], [1., 1.]);
        let r = l.area(Control::Hue);
        p.mouse_down(&l, r.cx(), r.y, false);
        p.mouse_up(&l, r.cx(), r.y);
        assert_eq!(p.hex, "#FF0000");
        click(&mut p, Control::Power);
        assert!(!p.picker && p.pending.is_none());
    }

    #[test]
    fn preview_autoplays_on_start_and_when_selecting_each_dynamic_effect() {
        let mut p = simulated();
        p.advance(0.02);
        assert!(p.clock > 0.);
        for effect in EFFECTS {
            click(&mut p, Control::Effect(effect));
            let phase = p.clock;
            p.advance(0.04);
            assert!(p.clock > phase);
            assert_eq!(
                fan::light(Some(p.draft), p.clock) == fan::Light::Dark,
                effect == Effect::Off
            );
        }
    }

    #[test]
    fn zero_brightness_hides_only_the_light() {
        let mut p = simulated();
        p.advance(0.02);
        let phase = p.clock;
        let angle = p.rotor_degrees;
        p.level_delta(-20);
        p.advance(0.04);
        assert!(p.clock > phase);
        assert!(p.rotor_degrees > angle);
        assert_eq!(fan::intensity(p.draft, p.clock as f32), 0.);
        p.level_delta(20);
        assert_eq!(p.draft.brightness, 10);
        p.advance(0.04);
        assert_ne!(fan::light(Some(p.draft), p.clock), fan::Light::Dark);
    }

    #[test]
    fn rotor_keeps_moving_across_effect_cycles() {
        let mut p = simulated();
        p.clock = 7.49;
        p.advance(0.02);
        assert!(p.clock > 7.5);
        let first = p.rotor_degrees;
        click(&mut p, Control::Effect(Effect::Breathing));
        p.advance(0.02);
        let second = p.rotor_degrees;
        assert!(second > first);
    }

    #[test]
    fn static_and_off_keep_the_rotor_spinning_at_the_same_rate() {
        let mut p = simulated();
        p.advance(0.05);
        let step = p.rotor_degrees;
        assert!(step > 0.);
        for effect in [Effect::Static, Effect::Off, Effect::Static] {
            let before = p.rotor_degrees;
            click(&mut p, Control::Effect(effect));
            assert_eq!(p.rotor_degrees, before);
            let light = if effect == Effect::Static { 0.8 } else { 0. };
            for _ in 0..3 {
                let angle = p.rotor_degrees;
                p.advance(0.05);
                assert!((p.rotor_degrees - angle - step).abs() < 0.0001);
                assert_eq!(fan::intensity(p.draft, p.clock as f32), light);
            }
            assert_eq!(p.enabled(Control::Level), effect != Effect::Off);
            assert!(!p.enabled(Control::Speed(1)));
        }
    }

    #[test]
    fn closing_waits_for_global_power_recovery() {
        let mut p = simulated();
        let (tx, rx) = mpsc::channel();
        p.pending = Some(Pending {
            action: Action::Cycle,
            rx,
        });
        let worker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(8));
            tx.send(Ok(Outcome::settings(snapshot(), Some(true))))
                .is_ok()
        });
        drop(p);
        assert!(worker.join().unwrap());
    }
}
