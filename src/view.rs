use crate::{
    fan,
    graphics::{Align::*, Canvas, Font, Font::*, rgb},
    layout::{Control, Layout, Rect, rect},
    panel::*,
};

use msi_argb::Language;
use windows::core::Result;

const MUTED: u32 = 0x758090;

pub fn button_font(c: Control, r: Rect, width: f32, lang: Language) -> Font {
    if (matches!(c, Control::Target(_)) && r.w < 111.)
        || (lang == Language::English && matches!(c, Control::Effect(_)) && width < 520.)
    {
        Small
    } else {
        Body
    }
}

const SPECTRUM: [(u32, f32); 7] = [
    (0xff0000, 1.),
    (0xffff00, 1.),
    (0x00ff00, 1.),
    (0x00ffff, 1.),
    (0x0000ff, 1.),
    (0xff00ff, 1.),
    (0xff0000, 1.),
];

pub fn panel(g: &Canvas, l: &Layout, p: &Panel) -> Result<()> {
    use Control::*;
    let lang = p.lang;
    let en = lang == Language::English;
    let w = l.w;
    let x = l.x;
    let f = l.footer;
    let split = l.split;
    let width = l.width;
    g.fill(rect(split, 70., w - split, f - 70.), 0., PANEL);
    g.fill(rect(0., 69., w, 1.), 0., 0x232a33);
    g.fill(rect(0., f, w, 1.), 0., 0x232a33);
    for (i, h) in [14., 25., 32., 18.].into_iter().enumerate() {
        g.fill(rect(26. + 7. * i as f32, 35. - h * 0.5, 4., h), 2., ACCENT);
    }
    let model_x = if en { 222. } else { 172. };
    g.text(
        rect(66., 0., model_x - 72., 70.),
        lang.text("主板灯效", "Board lighting"),
        Title,
        Left,
        TEXT,
    );
    g.text(
        rect(model_x, 1., w - model_x - 361., 70.),
        p.model.split(" (MS-").next().unwrap_or(&p.model),
        Body,
        Left,
        DIM,
    );
    let (status, c) = if p.pending.is_some() {
        (lang.text("通信中", "Working…"), DIM)
    } else if p.report.as_ref().is_some_and(|r| r.is_sdk()) {
        ("MSI SDK", ACCENT)
    } else if p.report.is_some() {
        (lang.text("USB 已连接", "USB connected"), ACCENT)
    } else {
        (lang.text("未连接", "Disconnected"), WARN)
    };
    g.dot(w - 349., 35., 4., c);
    g.text(rect(w - 337., 0., 108., 70.), status, Body, Left, c);
    g.text(
        rect(26., 81., 125., 32.),
        lang.text("接口灯效", "Headers"),
        Label,
        Left,
        TEXT,
    );
    let count = p.channels().len();
    if count == 0 {
        g.text(
            rect(15., (f + 70.) / 2. - 35., split - 30., 30.),
            if p.pending.is_some() {
                lang.text("正在识别灯光接口", "Detecting lighting headers…")
            } else {
                lang.text("暂无接口数据", "No headers detected")
            },
            Label,
            Center,
            DIM,
        );
        g.text(
            rect(15., (f + 70.) / 2. + 2., split - 30., 25.),
            lang.text(
                "读取成功后显示对应的风扇",
                "Fans appear when settings are available.",
            ),
            Small,
            Center,
            MUTED,
        );
    } else {
        let (source, ink) = if p.power == Some(false) {
            (lang.text("总开关已关", "Power off"), WARN)
        } else if p.dirty {
            (lang.text("未应用", "Preview"), WARN)
        } else {
            (lang.text("设备回读", "From device"), DIM)
        };
        g.text(
            rect(130., 81., split - 156., 32.),
            &format!("{count}{}  ·  {source}", lang.text(" 路", "")),
            Small,
            Right,
            ink,
        );
    }
    if p.mixed() {
        g.text(
            rect(x + 87., l.rows[0], width - 87., 24.),
            lang.text(
                "各接口设置不同，选择效果后统一应用",
                "Mixed settings. Select an effect to apply to all.",
            ),
            Small,
            Left,
            WARN,
        );
    } else if count > 4 {
        g.text(
            rect(x + 87., l.rows[0], width - 87., 24.),
            lang.text("点击左侧风扇可单独设置", "Select a fan to edit one header."),
            Small,
            Left,
            DIM,
        );
    }
    for (i, label) in [
        lang.text("控制范围", "Target"),
        lang.text("灯光效果", "Effect"),
        lang.text("颜色", "Color"),
        lang.text("亮度", "Brightness"),
        lang.text("LED 总开关", "LED power"),
    ]
    .into_iter()
    .enumerate()
    {
        let last = i == 4;
        g.text(
            rect(x, l.rows[i] + if last { 13. } else { 0. }, 118., 24.),
            label,
            Label,
            Left,
            TEXT,
        );
    }
    let y = l.rows[2];
    let note = match p.draft.effect {
        msi_argb::Effect::RainbowWave => lang.text("自动光谱", "Spectrum"),
        msi_argb::Effect::Off => {
            lang.text("当前灯效不使用颜色", "No color needed for this effect.")
        }
        _ => lang.text(
            "点击色块选色，或输入色值",
            "Pick a color or enter a hex value.",
        ),
    };
    g.text(
        rect(x + 57., y + 1., width - 57., 23.),
        note,
        Small,
        Left,
        DIM,
    );
    if p.draft.effect == msi_argb::Effect::RainbowWave {
        g.gradient(rect(x, l.color.y + 6., width, 24.), 5., false, &SPECTRUM)?;
    } else if p.draft.effect == msi_argb::Effect::Off {
        g.fill(l.color, 6., BUTTON);
    }
    g.text(
        rect(x + if en { 90. } else { 45. }, l.rows[3], 70., 24.),
        &format!("{}%", p.draft.brightness * 10),
        Body,
        Left,
        if p.enabled(Level) { ACCENT } else { MUTED },
    );
    g.text(
        rect(l.area(Speed(0)).x, l.rows[3], 100., 24.),
        lang.text("速度", "Speed"),
        Label,
        Left,
        TEXT,
    );
    g.fill(rect(x, l.rows[4] - 7., width, 1.), 0., LINE);
    let (state, state_color, action) = match p.power {
        _ if !p.has_power() => (
            lang.text("不可用", "Unavailable"),
            MUTED,
            lang.text("总开关", "LED power"),
        ),
        Some(true) => (
            lang.text("已开启", "On"),
            ACCENT,
            lang.text("关闭总开关", "Turn LEDs off"),
        ),
        Some(false) => (
            lang.text("已关闭", "Off"),
            WARN,
            lang.text("开启总开关", "Turn LEDs on"),
        ),
        None => (
            lang.text("尚未确认", "Unknown"),
            DIM,
            lang.text("查询总开关", "Check power"),
        ),
    };
    g.text(
        rect(x + 103., l.rows[4] + 13., 105., 24.),
        state,
        Body,
        Left,
        state_color,
    );

    for &(c, r) in l.controls.iter().flatten() {
        let active = p.enabled(c);
        let hot = p.hover == Some(c) && active;
        let down = p.pressed == Some(c) && hot;
        let focused = p.active && p.focus == Some(c);
        let selected = match c {
            Target(t) => p.target == t,
            Effect(e) => !p.mixed() && p.draft.effect == e,
            Speed(s) => p.draft.speed == s,
            _ => false,
        };
        let ink = if !active {
            MUTED
        } else if selected || c == Cycle {
            ACCENT
        } else {
            TEXT
        };
        let bg = if down {
            0x3c505b
        } else if selected {
            0x193933
        } else if hot {
            0x343e49
        } else {
            BUTTON
        };
        let border = if selected {
            ACCENT
        } else if hot {
            0x78909e
        } else {
            LINE
        };
        if focused && p.keyboard && active && c != Hex {
            g.outline(r.inset(-2.), 8., TEXT, 1.);
        }
        match c {
            Read(z) => {
                let Some(ch) = p.report.as_ref().and_then(|r| r.channel(z)) else {
                    continue;
                };
                let chosen = p.target.contains(z);
                let (square, vertical) = l.fan(r);
                let draft = p.previewing(z);
                let info = if draft { Some(p.draft) } else { ch.setting };
                let dimmed = p.power == Some(false);
                let auto = ch.auto_color && !draft;
                let light = if dimmed { None } else { info };
                let dot = match light {
                    Some(s) if s.effect == msi_argb::Effect::RainbowWave && s.brightness > 0 => {
                        ACCENT
                    }
                    Some(s) if s.effect.uses_color() && s.brightness > 0 && !auto => rgb(s.color),
                    _ => LINE,
                };
                let effect = info.map_or(lang.text("未识别", "Unknown"), |s| {
                    if en && vertical && r.w < 100. && s.effect == msi_argb::Effect::RainbowWave {
                        "Rainbow"
                    } else {
                        s.effect.label_in(lang)
                    }
                });
                let details = match info {
                    _ if dimmed => lang.text("已熄灯", "Power off").to_owned(),
                    _ if auto => lang.text("自动配色", "Auto color").to_owned(),
                    Some(s) if s.effect.uses_color() => msi_argb::color_hex(s.color),
                    Some(s) if s.effect == msi_argb::Effect::RainbowWave => {
                        lang.text("自动光谱", "Spectrum").to_owned()
                    }
                    Some(_) => lang.text("灯环熄灭", "LEDs off").to_owned(),
                    _ => lang.text("无可用色值", "No color").to_owned(),
                };
                let bg = fan_bg(p, z);
                g.fill(r, 11., bg);
                g.outline(
                    r,
                    11.,
                    if chosen {
                        0x368975
                    } else if hot {
                        0x536570
                    } else {
                        0x252d36
                    },
                    1.,
                );
                let state = if draft {
                    lang.text("预览", "Preview")
                } else if ch.linked {
                    lang.text("同步", "Synced")
                } else {
                    ""
                };
                // The English effect name can fill the line by itself. Move
                // its state to the color line when there is room below it.
                let label = if state.is_empty() || (en && (!vertical || r.w < 165.)) {
                    effect.to_owned()
                } else {
                    format!("{state} · {effect}")
                };
                let details = if en && !vertical && !state.is_empty() {
                    format!("{state} · {details}")
                } else {
                    details
                };
                if vertical {
                    let cy = square.y + square.h + 1.;
                    g.text(
                        rect(r.x, cy, r.w, 20.),
                        z.name(),
                        if r.w < 108. { Small } else { Body },
                        Center,
                        if chosen { ACCENT } else { TEXT },
                    );
                    let caption = if r.w > (if en { 165. } else { 128. })
                        && info.is_some_and(|s| s.effect.uses_color())
                        && !auto
                        && !dimmed
                    {
                        format!("{effect}  {details}")
                    } else {
                        label
                    };
                    g.text(
                        rect(r.x, cy + 20., r.w, 19.),
                        &caption,
                        Small,
                        Center,
                        if draft { WARN } else { DIM },
                    );
                } else {
                    let left = square.right() + 8.;
                    let width = r.right() - left - 6.;
                    let cy = r.cy();
                    g.text(
                        rect(left, cy - 41., width, 26.),
                        z.name(),
                        Label,
                        Left,
                        if chosen { ACCENT } else { TEXT },
                    );
                    g.dot(left + 5., cy + 1., 4., dot);
                    g.text(
                        rect(left + 17., cy - 11., width - 17., 24.),
                        &label,
                        Body,
                        Left,
                        if draft { WARN } else { DIM },
                    );
                    g.text(rect(left, cy + 16., width, 23.), &details, Small, Left, DIM);
                }
            }
            Level => {
                let y = r.cy();
                let start = r.x + 9.;
                let total = r.w - 18.;
                let fill = total * f32::from(p.draft.brightness) / 10.;
                let color = if active { ACCENT } else { MUTED };
                g.fill(rect(start, y - 3., total, 6.), 3., LINE);
                if fill > 0. {
                    g.fill(rect(start, y - 3., fill, 6.), 3., color);
                }
                g.dot(
                    start + fill,
                    y,
                    if hot || p.pressed == Some(c) { 10. } else { 8. },
                    color,
                );
                g.dot(start + fill, y, 3.5, BASE);
            }
            Preset(code) => {
                let radius = 12.5;
                g.dot(r.cx(), r.cy(), radius, code);
                if rgb(p.draft.color) == code || hot {
                    g.ring(r.cx(), r.cy(), radius + 3., TEXT, 1.5);
                }
            }
            Hex => {
                g.fill(r, 6., BASE);
                g.outline(
                    r,
                    6.,
                    if p.invalid_hex() {
                        ERROR
                    } else if focused {
                        ACCENT
                    } else {
                        border
                    },
                    1.,
                );
                let sx = r.x + 12.;
                let sel = p.selection();
                if focused && !sel.is_empty() {
                    g.fill(
                        rect(
                            sx + sel.start as f32 * 9.35,
                            r.y + 6.,
                            sel.len() as f32 * 9.35,
                            24.,
                        ),
                        2.,
                        0x24584f,
                    );
                }
                g.text(rect(sx, r.y, r.w - 16., r.h), &p.hex, Code, Left, TEXT);
                if focused && sel.is_empty() {
                    g.fill(
                        rect(sx + p.caret as f32 * 9.35, r.y + 8., 1., 20.),
                        0.,
                        ACCENT,
                    );
                }
            }
            Picker => {
                g.fill(r, 6., rgb(p.draft.color));
                g.outline(r, 6., if hot || p.picker { TEXT } else { LINE }, 1.);
                g.dot(r.right() - 10., r.y + r.h - 9., 6., 0x202630);
                g.line(
                    (r.right() - 13., r.y + r.h - 10.),
                    (r.right() - 10., r.y + r.h - 7.),
                    TEXT,
                    1.3,
                );
                g.line(
                    (r.right() - 10., r.y + r.h - 7.),
                    (r.right() - 7., r.y + r.h - 10.),
                    TEXT,
                    1.3,
                );
            }
            Apply => {
                g.fill(
                    r,
                    8.,
                    if !active {
                        LINE
                    } else if down {
                        0x44b29b
                    } else if hot {
                        0x82f5da
                    } else {
                        ACCENT
                    },
                );
                g.text(
                    r,
                    &format!(
                        "{} {}",
                        lang.text("应用到", "Apply to"),
                        p.target.label(lang)
                    ),
                    Action,
                    Center,
                    if active { BASE } else { DIM },
                );
            }
            Message => footer(g, r, p),
            Popup => {
                g.fill(r.inset(-4.), 11., 0x0b0f14);
                g.fill(r, 8., 0x222a34);
                g.outline(r, 8., LINE, 1.);
                g.text(
                    rect(r.x + 14., r.y + 4., 150., 30.),
                    lang.text("调整颜色", "Pick a color"),
                    Body,
                    Left,
                    TEXT,
                );
            }
            Saturation | Hue => {
                let [h, s, v] = p.hsv;
                let (x, y) = if c == Hue {
                    g.gradient(r, 2., true, &SPECTRUM)?;
                    (r.cx(), r.y + r.h * h)
                } else {
                    g.gradient(
                        r,
                        2.,
                        false,
                        &[(0xffffff, 1.), (rgb(fan::hsv(h, 1., 1.)), 1.)],
                    )?;
                    g.gradient(r, 2., true, &[(0, 0.), (0, 1.)])?;
                    (r.x + s * r.w, r.y + (1. - v) * r.h)
                };
                g.ring(x, y, 5., BASE, 3.);
                g.ring(x, y, 5., 0xffffff, 1.5);
            }
            _ => {
                let name = match c {
                    SwitchLanguage => lang.text("English", "中文").into(),
                    Refresh => lang.text("刷新设备", "Refresh").into(),
                    Power => action.into(),
                    Cycle => lang.text("重新点亮", "Power cycle").into(),
                    Target(msi_argb::Target::All) => lang.text("全部", "All").into(),
                    Target(msi_argb::Target::Argb) => lang.text("全部 ARGB", "All ARGB").into(),
                    Target(msi_argb::Target::One(z)) if r.w < 96. && z.argb() => {
                        format!("ARGB {}", z.name().chars().last().unwrap_or(' '))
                    }
                    Target(t) => t.label(lang).into(),
                    Effect(e) => e.label_in(lang).into(),
                    Speed(i) => [
                        lang.text("慢", "Slow"),
                        lang.text("中", "Medium"),
                        lang.text("快", "Fast"),
                    ][i as usize]
                        .into(),
                    ClosePicker => lang.text("完成", "Done").into(),
                    _ => unreachable!(),
                };
                g.fill(r, 7., if !active { 0x20252d } else { bg });
                if active {
                    g.outline(r, 7., border, 1.);
                }
                g.text(r, &name, button_font(c, r, width, lang), Center, ink);
            }
        }
    }
    Ok(())
}

fn footer(g: &Canvas, r: Rect, p: &Panel) {
    let lang = p.lang;
    let (message, ink) = p.message();
    let (text, color) = if p.busy_cycle() {
        (
            lang.text(
                "正在重新点亮，关闭总开关 3 秒后自动开启…",
                "Cycling LED power. The LEDs will turn back on after 3 seconds…",
            ),
            ACCENT,
        )
    } else if p.pending.is_some() {
        (
            lang.text("正在与主板通信…", "Communicating with the motherboard…"),
            DIM,
        )
    } else if p.invalid_hex() {
        (
            lang.text(
                "颜色应为六位十六进制数，如 #4CE4C0",
                "Enter a six-digit hex color, such as #4CE4C0.",
            ),
            ERROR,
        )
    } else {
        (message.as_ref(), ink)
    };
    // Keep the last operation's result visible while the pointer is on its button.
    let hint = if p.language_unsaved {
        Some(
            lang.text(
                "无法保存语言设置，本次切换仍然有效。",
                "Could not save the language. This choice is temporary.",
            )
            .to_owned(),
        )
    } else {
        p.hint().filter(|_| p.pending.is_none() && color != ERROR)
    };
    let mut offset = r.y + r.h;
    if p.msi {
        offset -= 21.;
        g.text(
            rect(r.x, offset, r.w, 21.),
            lang.text(
                "LEDKeeper2 正在运行，MSI Center 可能会覆盖灯效。",
                "LEDKeeper2 is running. MSI Center may override these settings.",
            ),
            Small,
            Left,
            WARN,
        );
    }
    if let Some(note) = hint {
        offset -= 23.;
        g.text(
            rect(r.x, offset, r.w, 23.),
            &note,
            Small,
            Left,
            if p.language_unsaved { WARN } else { TEXT },
        );
    }
    g.text(
        rect(r.x, r.y, r.w, offset - r.y),
        text,
        if color == ERROR { Notice } else { Body },
        Left,
        color,
    );
}

fn fan_bg(p: &Panel, z: msi_argb::Zone) -> u32 {
    if p.target.contains(z) {
        0x132524
    } else if p.hover == Some(Control::Read(z)) {
        0x202832
    } else {
        0x151a21
    }
}

pub fn fans(g: &mut Canvas, l: &Layout, p: &Panel) -> Result<()> {
    for c in p.channels() {
        let cell = l.area(Control::Read(c.zone));
        let (square, _) = l.fan(cell);
        g.fan(
            square,
            p.rotor_degrees,
            p.visible_light(c),
            p.clock,
            fan_bg(p, c.zone),
        )?;
    }
    Ok(())
}
