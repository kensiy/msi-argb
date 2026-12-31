//! Cached, procedurally drawn fan. No frame-by-frame triangulation.
use msi_argb::{Effect, Setting};
use std::f32::consts::{PI, TAU};

// The whole panel shares these textures. A small grid of fans should not
// allocate a full-sized image for every socket or every resize notification.
pub fn texture_side(physical_side: f32) -> u32 {
    if physical_side <= 160. {
        160
    } else if physical_side <= 256. {
        256
    } else if physical_side <= 352. {
        352
    } else {
        512
    }
}

#[derive(Clone, Copy)]
pub enum Layer {
    Frame,
    Rotor,
    Spectrum,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    Dark,
    Solid { color: [u8; 3], opacity: f32 },
    Spectrum { degrees: f32, opacity: f32 },
}

// Use the same wall clock for every header. A preview edit or a stopped
// light on one port must never pause or re-time another port's animation.
pub fn light(setting: Option<Setting>, elapsed: f64) -> Light {
    let Some(s) = setting else {
        return Light::Dark;
    };
    if s.brightness == 0 || s.effect == Effect::Off {
        return Light::Dark;
    }
    let period = match s.effect {
        Effect::RainbowWave => 7.5,
        Effect::Breathing => 3.7,
        Effect::Flashing => 1.5,
        Effect::DoubleFlash => 2.3,
        Effect::Lightning => 3.1,
        Effect::Off | Effect::Static => 1.,
    };
    let speed = [0.68, 1., 1.35][usize::from(s.speed.min(2))];
    let phase = ((elapsed * speed) % period) as f32;
    let opacity = intensity(s, phase);
    if s.effect == Effect::RainbowWave {
        Light::Spectrum {
            degrees: phase * 48.,
            opacity,
        }
    } else if s.color == [0; 3] {
        Light::Dark
    } else {
        Light::Solid {
            color: s.color,
            opacity,
        }
    }
}

pub fn intensity(setting: Setting, time: f32) -> f32 {
    let pulse = |x: f32, width: f32| 0.5 + 0.5 * (PI * (x / width).clamp(-1.0, 1.0)).cos();
    let gain = match setting.effect {
        Effect::Off => 0.0,
        Effect::Static | Effect::RainbowWave => 1.0,
        Effect::Breathing => 0.56 + 0.44 * (TAU * time / 3.7).cos(),
        Effect::Flashing => 0.12 + 0.88 * pulse(time % 1.5 - 0.75, 0.53),
        Effect::DoubleFlash => {
            let t = time % 2.3;
            0.12 + 0.88 * (pulse(t - 0.5, 0.31) + pulse(t - 1.23, 0.31))
        }
        Effect::Lightning => {
            let t = time % 3.1;
            0.10 + 0.48 * pulse(t - 0.4, 0.26)
                + 0.9 * pulse(t - 1.05, 0.34)
                + 0.28 * pulse(t - 2.0, 0.53)
        }
    };
    gain * f32::from(setting.brightness.min(10)) / 10.0
}

pub fn hsv(h: f32, s: f32, v: f32) -> [u8; 3] {
    [5., 3., 1.].map(|offset| {
        let k = (6. * h + offset) % 6.;
        (255. * v * (1. - s * k.min(4. - k).clamp(0., 1.))).round() as u8
    })
}

pub fn to_hsv([r, g, b]: [u8; 3]) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(f32::from);
    let max = r.max(g).max(b);
    let d = max - r.min(g).min(b);
    let hue = if d == 0. {
        0.
    } else if max == r {
        ((g - b) / d).rem_euclid(6.)
    } else if max == g {
        2. + (b - r) / d
    } else {
        4. + (r - g) / d
    };
    [hue / 6., d / max.max(1.), max / 255.]
}

fn curve(stops: &[(f32, f32)], x: f32) -> f32 {
    for pair in stops.windows(2) {
        let [(a, s), (b, t)] = [pair[0], pair[1]];
        if x <= b {
            return s + (t - s) * ((x - a) / (b - a)).clamp(0., 1.);
        }
    }
    stops[stops.len() - 1].1
}

fn metal(r: f32, a: f32) -> f32 {
    let key = (a + 2.2).cos() * 0.5 + 0.5;
    if r < 0.312 {
        let face = 22. + 12. * key + 23. * (a + 0.95).cos().powi(6);
        return curve(
            &[
                (0., 34.),
                (0.03, face),
                (0.222, face),
                (0.228, face * 0.57),
                (0.235, face * 1.2),
                (0.255, face * 0.88),
                (0.263, 48. + 65. * key + 40. * (a + 0.95).cos().powi(6)),
                (0.272, 19.),
                (0.289, 12.),
                (0.296, 30. + 36. * key),
                (0.312, 10.),
            ],
            r,
        );
    }
    if r >= 0.90 {
        return curve(
            &[
                (0.90, 9.),
                (0.925, 9.),
                (0.932, 51.),
                (0.944, 30.),
                (0.954, 20. + 8. * key),
                (0.99, 27. + 14. * key),
                (1.03, 18. + 8. * key),
                (1.04, 7.),
                (1.059, 13.),
                (1.065, 41.),
                (1.077, 18.),
            ],
            r,
        );
    }
    let sweep = (r - 0.25) / 0.65;
    let arc = TAU / 9.;
    let width = 0.59 - 0.11 * sweep + 0.09 * (PI * sweep).sin();
    let u = (a + 0.68 * sweep * sweep + arc * 0.5)
        .rem_euclid(arc)
        .mul_add(1., -arc * 0.5)
        / width
        + 0.5;
    let tip = 0.896 - 0.14 * (u - 0.25).powi(2) - 0.035 * (2. * u - 1.).powi(8);
    if r > tip || !(0.0..=1.).contains(&u) {
        return 8.;
    }
    let t = (r - 0.25) / (tip - 0.25);
    let light = 1.18 * (0.56 + 0.52 * (PI * 0.68 * t).sin());
    curve(
        &[
            (0., 10.),
            (0.018, 95.),
            (0.045, 63.),
            (0.13, 50.),
            (0.36, 37.),
            (0.65, 25.),
            (0.90, 16.),
            (0.96, 20.),
            (0.98, 32.),
            (1., 9.),
        ],
        u,
    ) * light
        * ((1. - t) * 36.).clamp(0.32, 1.)
}

// The three layers share one coordinate system. Premultiplied BGRA is
// uploaded once to Direct2D. The frame shades the moving blades from above.
pub const DIFFUSER: [(f32, f32); 16] = [
    (0.30, 0.),
    (0.60, 0.025),
    (0.77, 0.069),
    (0.88, 0.17),
    (0.93, 0.31),
    (0.95, 0.55),
    (0.96, 0.96),
    (0.98, 1.),
    (1.01, 1.),
    (1.03, 0.94),
    (1.04, 0.48),
    (1.06, 0.26),
    (1.09, 0.15),
    (1.13, 0.073),
    (1.19, 0.022),
    (1.25, 0.),
];

fn sample(layer: Layer, x: f32, y: f32) -> [u8; 4] {
    let r = (x * x + y * y).sqrt();
    match layer {
        Layer::Spectrum if (0.30..1.25).contains(&r) => {
            let gain = curve(&DIFFUSER, r);
            let spec = ((0.04 - (r - 0.99).abs()).max(0.) * 5.).powi(2) * 5.;
            let rgb = hsv((y.atan2(x) / TAU + 0.09).rem_euclid(1.), 0.985, 1.);
            let peak = f32::from(rgb[0].max(rgb[1]).max(rgb[2]));
            let [r, g, b] = rgb.map(|c| ((f32::from(c) + spec * peak).min(255.) * gain) as u8);
            [b, g, r, (gain * 255.) as u8]
        }
        Layer::Frame if (0.312..0.90).contains(&r) => {
            let shadow = 0.24 * (1. - (y.atan2(x) + 2.2).cos()) / 1.18;
            [0, 0, 0, (shadow * 255.) as u8]
        }
        Layer::Rotor if !(0.30..0.91).contains(&r) => [0; 4],
        Layer::Frame | Layer::Rotor if r < 1.077 => {
            let k = metal(r, y.atan2(x));
            [(k * 1.16) as u8, k as u8, (k * 0.88) as u8, 255]
        }
        _ => [0; 4],
    }
}

pub fn pixels(layer: Layer, side: u32) -> Vec<u32> {
    let mut out = Vec::with_capacity((side * side) as usize);
    let step = 2.5 / side as f32;
    let d = step * 0.25;
    for y in 0..side {
        for x in 0..side {
            let [x, y] = [x, y].map(|i| (i as f32 + 0.5) * step - 1.25);
            // Smooth thin blade edges before they rotate. Average premultiplied
            // samples only when building small cached textures.
            let pixel = if side <= 256 && !matches!(layer, Layer::Spectrum) {
                let mut sum = [0u16; 4];
                for (dx, dy) in [(-d, -d), (d, -d), (-d, d), (d, d)] {
                    for (channel, value) in sum.iter_mut().zip(sample(layer, x + dx, y + dy)) {
                        *channel += u16::from(value);
                    }
                }
                sum.map(|v| ((v + 2) / 4) as u8)
            } else {
                sample(layer, x, y)
            };
            out.push(u32::from_le_bytes(pixel));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Setting = Setting {
        effect: Effect::Static,
        color: [255, 0, 0],
        brightness: 6,
        speed: 1,
    };

    #[test]
    fn mixed_headers_keep_their_own_color_and_brightness() {
        let blue = Setting {
            color: [0, 0, 255],
            brightness: 9,
            ..RED
        };
        let dark = Setting {
            effect: Effect::Off,
            ..RED
        };
        let zero = Setting {
            brightness: 0,
            ..RED
        };
        let black = Setting {
            color: [0; 3],
            ..RED
        };
        for t in [0., 0.3, 2.9, 9200.] {
            assert_eq!(
                light(Some(RED), t),
                Light::Solid {
                    color: RED.color,
                    opacity: 0.6
                }
            );
            for setting in [Some(dark), Some(zero), Some(black), None] {
                assert_eq!(light(setting, t), Light::Dark);
            }
            assert_eq!(
                light(Some(blue), t),
                Light::Solid {
                    color: blue.color,
                    opacity: 0.9
                }
            );
        }
    }

    #[test]
    fn rainbow_uses_its_own_speed_and_keeps_fractional_frames_after_days() {
        let rainbow = |speed, t| {
            let s = Setting {
                effect: Effect::RainbowWave,
                speed,
                color: [0; 3],
                ..RED
            };
            let Light::Spectrum { degrees, .. } = light(Some(s), t) else {
                panic!()
            };
            degrees
        };
        assert!(rainbow(0, 1.) < rainbow(1, 1.));
        assert!(rainbow(1, 1.) < rainbow(2, 1.));
        assert_eq!(rainbow(3, 1.), rainbow(2, 1.));
        assert_eq!(rainbow(1, 1.), rainbow(1, 8.5));
        let days = 7. * 86400.;
        assert!((rainbow(1, days + 1. / 60.) - 0.8).abs() < 0.0001);
    }

    #[test]
    fn small_cached_layers_are_premultiplied_and_clear_at_the_edges() {
        let side = texture_side(120.);
        assert_eq!(side, 160);
        for layer in [Layer::Frame, Layer::Rotor, Layer::Spectrum] {
            let image = pixels(layer, side);
            assert_eq!(image.len(), (side * side) as usize);
            assert_eq!(image[0], 0);
            assert!(image.iter().any(|&v| v != 0));
            for pixel in image {
                let [b, g, r, a] = pixel.to_le_bytes();
                assert!(r.max(g).max(b) <= a);
            }
        }
    }

    #[test]
    fn picker_does_not_change_rgb_on_open() {
        for rgb in [
            [255, 0, 0],
            [0, 255, 255],
            [76, 228, 192],
            [127, 127, 127],
            [0, 0, 0],
            [255, 0, 220],
        ] {
            let [h, s, v] = to_hsv(rgb);
            assert_eq!(hsv(h, s, v), rgb);
        }
    }
    #[test]
    fn brightness_bounds() {
        for effect in Effect::ALL {
            for i in 0..500 {
                let s = Setting {
                    effect,
                    color: [255; 3],
                    brightness: 10,
                    speed: 1,
                };
                let gain = intensity(s, i as f32 / 60.);
                assert!((0.0..=1.).contains(&gain));
                assert_eq!(intensity(Setting { brightness: 0, ..s }, 0.), 0.);
            }
        }
    }
}
