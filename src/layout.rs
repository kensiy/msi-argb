use crate::panel::Panel;
use msi_argb::{Effect, Language, Target, Zone};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
pub fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}
impl Rect {
    pub fn cx(self) -> f32 {
        self.x + self.w / 2.
    }
    pub fn cy(self) -> f32 {
        self.y + self.h / 2.
    }
    pub fn right(self) -> f32 {
        self.x + self.w
    }
    pub fn inset(self, p: f32) -> Self {
        rect(self.x + p, self.y + p, self.w - 2. * p, self.h - 2. * p)
    }
    pub fn has(self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.y + self.h
    }
}

pub const MIN_W: f32 = 850.;
pub const MIN_H: f32 = 570.;
pub const PALETTE: [u32; 8] = [
    0xff535c, 0xff983e, 0xffde63, 0x4ce4c0, 0x40beff, 0x796bff, 0xf16bcb, 0xffffff,
];
pub const EFFECTS: [Effect; 7] = [
    Effect::Static,
    Effect::Breathing,
    Effect::RainbowWave,
    Effect::Flashing,
    Effect::DoubleFlash,
    Effect::Lightning,
    Effect::Off,
];

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Control {
    SwitchLanguage,
    Refresh,
    Read(Zone),
    Target(Target),
    Effect(Effect),
    Picker,
    Hex,
    Preset(u32),
    Level,
    Speed(u8),
    Cycle,
    Power,
    Apply,
    Saturation,
    Hue,
    ClosePicker,
    Popup,
    Message,
}

#[derive(Clone, Copy)]
pub struct Layout {
    pub w: f32,
    pub split: f32,
    pub x: f32,
    pub width: f32,
    pub footer: f32,
    pub columns: usize,
    pub rows: [f32; 5],

    pub color: Rect,
    pub popup: Rect,
    pub controls: [Option<(Control, Rect)>; 56],
}

impl Layout {
    pub fn new(w: f32, h: f32, p: &Panel) -> Self {
        use Control::*;
        let open = p.picker;
        let colors = p.draft.effect.uses_color();
        let split = (w * 0.368).clamp(306., 520.);
        let x = split + 30.;
        let width = w - x - 30.;
        let footer = h - 80.;
        let top = 91.;
        let step = (footer - top - 65.) / 4.;
        let rows = std::array::from_fn(|i| top + i as f32 * step);
        let color = rect(x, rows[2] + 30., width, 36.);
        let popup = rect(x, color.y - 196., 280., 188.);
        let levels = rect(x, rows[3] + 30., width * 0.48, 36.);
        let channels = p.channels();
        let count = channels.len();
        let columns = match count {
            0..=3 => 1,
            4..=8 => 2,
            _ => 3,
        };
        let mut controls = [None; 56];
        let mut i = 0;
        let mut add = |c, r| {
            controls[i] = Some((c, r));
            i += 1
        };
        add(SwitchLanguage, rect(w - 224., 18., 82., 34.));
        add(Refresh, rect(w - 132., 18., 102., 34.));
        if count > 0 {
            let rows_n = count.div_ceil(columns);
            let slot_w = (split - 32.) / columns as f32;
            let slot_h =
                ((footer - 126.) / rows_n as f32).min(if count == 1 { 414. } else { 250. });
            let start_y = 114. + (footer - 126. - rows_n as f32 * slot_h) / 2.;
            for (idx, port) in channels.iter().enumerate() {
                let last_cols = (count - idx / columns * columns).min(columns);
                let offset = (columns - last_cols) as f32 * slot_w / 2.;
                let cell = rect(
                    16. + offset + (idx % columns) as f32 * slot_w,
                    start_y + (idx / columns) as f32 * slot_h,
                    slot_w,
                    slot_h,
                )
                .inset(4.);
                add(Read(port.zone), cell);
            }
            let targets = p.targets();
            let widths: Vec<_> = targets
                .iter()
                .map(|t| match t {
                    msi_argb::Target::All => 0.67,
                    msi_argb::Target::Argb => 1.08,
                    msi_argb::Target::One(z) if !z.argb() => 0.85,
                    _ => 1.17,
                })
                .collect();
            let unit = (width - 6. * (targets.len() - 1) as f32) / widths.iter().sum::<f32>();
            let mut left = x;
            for (target, weight) in targets.into_iter().zip(widths) {
                let size = unit * weight;
                add(Target(target), rect(left, rows[0] + 30., size, 37.));
                left += size + 6.;
            }
        }
        // Give longer English names space while keeping the same seven actions
        // in a single row even at the minimum client width.
        let weights = match p.lang {
            Language::Chinese => [1.; 7],
            Language::English => [50., 70., 95., 58., 84., 68., 40.],
        };
        let unit = (width - 36.) / weights.iter().sum::<f32>();
        let mut left = x;
        for (e, weight) in EFFECTS.into_iter().zip(weights) {
            let size = unit * weight;
            add(Effect(e), rect(left, rows[1] + 30., size, 37.));
            left += size + 6.;
        }
        if colors {
            add(Picker, rect(x, color.y, 48., 36.));
            add(Hex, rect(x + 56., color.y, 109., 36.));
            let gap = (width - 180.) / 8.;
            for (i, c) in PALETTE.into_iter().enumerate() {
                add(
                    Preset(c),
                    rect(x + 180. + gap * i as f32, color.y, gap, 36.),
                );
            }
        }
        add(Level, levels);
        let group = width * 0.435;
        let sw = (group - 12.) / 3.;
        for i in 0..3 {
            add(
                Speed(i),
                rect(
                    w - 30. - group + (sw + 6.) * i as f32,
                    levels.y,
                    sw,
                    levels.h,
                ),
            );
        }
        let y = rows[4] + 7.;
        add(Cycle, rect(w - 280., y, 116., 37.));
        add(Power, rect(w - 154., y, 124., 37.));
        add(Apply, rect(w - 242., footer + 17., 212., 46.));
        add(Message, rect(26., footer + 6., w - 286., 68.));
        if open {
            add(Popup, popup);
            add(
                ClosePicker,
                rect(popup.right() - 68., popup.y + 5., 58., 30.),
            );
            add(Saturation, rect(x + 14., popup.y + 39., 223., 135.));
            add(Hue, rect(x + 247., popup.y + 39., 19., 135.));
        }
        Self {
            w,

            split,
            x,
            width,
            footer,
            columns,
            rows,

            color,
            popup,
            controls,
        }
    }

    pub fn fan(&self, cell: Rect) -> (Rect, bool) {
        let vertical = self.columns > 1 || cell.h > cell.w * 0.95;
        let side = if vertical {
            (cell.h - 51.).min(cell.w - 10.)
        } else {
            (cell.h - 10.).min(cell.w - 143.)
        }
        .max(26.);
        let x = if vertical {
            cell.cx() - side / 2.
        } else {
            cell.x + 7.
        };
        let y = cell.cy() - side / 2. - if vertical { 21. } else { 0. };
        (rect(x, y, side, side), vertical)
    }
    pub fn area(&self, control: Control) -> Rect {
        self.controls
            .iter()
            .flatten()
            .find(|(c, _)| *c == control)
            .map(|(_, r)| *r)
            .unwrap_or_default()
    }
    pub fn hit(&self, x: f32, y: f32) -> Option<Control> {
        self.controls
            .iter()
            .rev()
            .flatten()
            .find(|(_, r)| r.has(x, y))
            .map(|&(c, _)| c)
    }
    pub fn tab(&self, model: &Panel, backward: bool) -> Option<Control> {
        let choices: Vec<_> = self
            .controls
            .iter()
            .flatten()
            .map(|&(c, _)| c)
            .filter(|&c| {
                model.enabled(c)
                    && (!model.picker
                        || matches!(
                            c,
                            Control::Saturation
                                | Control::Hue
                                | Control::ClosePicker
                                | Control::Picker
                        ))
            })
            .collect();
        let n = choices.len();
        if n == 0 {
            return None;
        }
        let pos = choices.iter().position(|&c| Some(c) == model.focus);
        Some(
            choices[match (pos, backward) {
                (None, false) => 0,
                (None, true) => n - 1,
                (Some(i), true) => (i + n - 1) % n,
                (Some(i), false) => (i + 1) % n,
            }],
        )
    }
}
