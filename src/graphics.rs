//! All Direct2D resources live on the window thread and die together on
//! minimization or device loss. Drawing uses logical (96 DPI) coordinates.
use crate::{
    fan,
    layout::{Layout, Rect},
    panel::{BASE, Panel},
    view,
};
use msi_argb::{Language, Setting};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
        },
    },
    core::{Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy)]
pub enum Font {
    Body,
    Small,
    Label,
    Title,
    Code,
    Action,
    Notice,
}
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
    Right,
}

fn color(rgb: u32, a: f32) -> D2D1_COLOR_F {
    let [_, r, g, b] = rgb.to_be_bytes().map(|k| f32::from(k) / 255.);
    D2D1_COLOR_F { r, g, b, a }
}
fn bounds(r: Rect) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.y + r.h,
    }
}
fn round(r: Rect, k: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: bounds(r),
        radiusX: k,
        radiusY: k,
    }
}
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn circle(x: f32, y: f32, r: f32) -> D2D1_ELLIPSE {
    D2D1_ELLIPSE {
        point: pt(x, y),
        radiusX: r,
        radiusY: r,
    }
}
pub fn rgb([r, g, b]: [u8; 3]) -> u32 {
    u32::from_be_bytes([0, r, g, b])
}

struct FanLayers {
    side: u32,
    housing: ID2D1Bitmap,
    rotor: ID2D1Bitmap,
    rainbow: Option<ID2D1Bitmap>,
}

struct Halo {
    color: u32,
    brush: ID2D1RadialGradientBrush,
    used: bool,
}

pub struct Canvas {
    target: ID2D1HwndRenderTarget,
    brush: ID2D1SolidColorBrush,
    fonts: Vec<IDWriteTextFormat>,
    layers: Option<FanLayers>,
    halos: Vec<Halo>,
    write: IDWriteFactory,
    language: Language,
    _factory: ID2D1Factory,
    size: (u32, u32),
    dpi: f32,
}

fn bitmap(target: &ID2D1HwndRenderTarget, layer: fan::Layer, side: u32) -> Result<ID2D1Bitmap> {
    let pixels = fan::pixels(layer, side);
    let size = D2D_SIZE_U {
        width: side,
        height: side,
    };
    let props = D2D1_BITMAP_PROPERTIES {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
        },
        dpiX: 96.,
        dpiY: 96.,
    };
    // SAFETY: the vector owns side rows of side BGRA pixels through the call.
    unsafe { target.CreateBitmap(size, Some(pixels.as_ptr().cast()), 4 * side, &props) }
}

#[test]
fn english_effect_names_fit_at_minimum_width_and_font_transition() -> Result<()> {
    use crate::layout::{Control, EFFECTS, MIN_H, MIN_W};

    let language = Language::English;
    let panel = Panel::new(msi_argb::Options {
        language,
        sdk: false,
    });
    // Measure the actual UI typeface. No window, GPU context or HID required.
    let write: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    let fonts = text_formats(&write, language)?;
    for w in [MIN_W, 917., 918., 956.] {
        let layout = Layout::new(w, MIN_H, &panel);
        for effect in EFFECTS {
            let ctrl = Control::Effect(effect);
            let r = layout.area(ctrl);
            let font = view::button_font(ctrl, r, layout.width, language);
            let label = effect.label_in(language);
            let text: Vec<_> = label.encode_utf16().collect();
            let mut metrics = DWRITE_TEXT_METRICS::default();
            // SAFETY: text, font, and output metrics are live throughout the calls.
            unsafe {
                write
                    .CreateTextLayout(&text, &fonts[font as usize], r.w, r.h)?
                    .GetMetrics(&mut metrics)?;
            }
            assert!(
                metrics.width <= r.w && metrics.height <= r.h,
                "{label} at {w}"
            );
        }
    }
    Ok(())
}

fn text_formats(write: &IDWriteFactory, lang: Language) -> Result<Vec<IDWriteTextFormat>> {
    // SAFETY: the factory is live and both font and locale names are static.
    unsafe {
        let mut fonts = Vec::with_capacity(7);
        let (family, locale) = match lang {
            Language::Chinese => (w!("Microsoft YaHei UI"), w!("zh-CN")),
            Language::English => (w!("Segoe UI"), w!("en-US")),
        };
        for (i, (points, bold)) in [
            (14., false),
            (13., false),
            (15., true),
            (21., true),
            (17., false),
            (16., true),
            (13., false),
        ]
        .into_iter()
        .enumerate()
        {
            let family = if i == Font::Code as usize {
                w!("Consolas")
            } else {
                family
            };
            let f = write.CreateTextFormat(
                family,
                None,
                if bold {
                    DWRITE_FONT_WEIGHT_SEMI_BOLD
                } else {
                    DWRITE_FONT_WEIGHT_NORMAL
                },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                points,
                locale,
            )?;
            f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            if i != Font::Notice as usize {
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
            fonts.push(f);
        }
        Ok(fonts)
    }
}

impl Canvas {
    pub fn new(
        hwnd: windows_sys::Win32::Foundation::HWND,
        size: (u32, u32),
        dpi: f32,
        language: Language,
    ) -> Result<Self> {
        // SAFETY: the UI thread owns this live HWND. All interfaces are RAII
        // wrappers, and every borrowed parameter lives through its call.
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let target = factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    dpiX: dpi,
                    dpiY: dpi,
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: HWND(hwnd),
                    pixelSize: D2D_SIZE_U {
                        width: size.0,
                        height: size.1,
                    },
                    presentOptions: D2D1_PRESENT_OPTIONS_RETAIN_CONTENTS,
                },
            )?;
            let brush = target.CreateSolidColorBrush(&color(0, 1.), None)?;
            let fonts = text_formats(&write, language)?;
            Ok(Self {
                target,
                brush,
                fonts,
                layers: None,
                halos: Vec::new(),
                write,
                language,
                _factory: factory,
                size,
                dpi,
            })
        }
    }
    pub fn occluded(&self) -> bool {
        unsafe { self.target.CheckWindowState() == D2D1_WINDOW_STATE_OCCLUDED }
    }
    pub fn draw(
        &mut self,
        l: &Layout,
        p: &Panel,
        size: (u32, u32),
        dpi: f32,
        mut full: bool,
    ) -> Result<()> {
        if self.language != p.lang {
            // Retain the render target, fan layers and animation timeline.
            self.fonts = text_formats(&self.write, p.lang)?;
            self.language = p.lang;
            full = true;
        }
        unsafe {
            if self.size != size || self.dpi != dpi {
                self.target.Resize(&D2D_SIZE_U {
                    width: size.0,
                    height: size.1,
                })?;
                self.target.SetDpi(dpi, dpi);
                self.dpi = dpi;
                self.size = size;
                full = true;
            }
            self.target.BeginDraw();
            let result = (|| {
                if full {
                    self.target.Clear(Some(&color(BASE, 1.)));
                    view::panel(self, l, p)?;
                }
                view::fans(self, l, p)
            })();
            self.target.EndDraw(None, None)?;
            // A distinct brush per visible color keeps mixed-color grids
            // allocation-free during animation without retaining picker history.
            self.halos.retain_mut(|halo| std::mem::take(&mut halo.used));
            result
        }
    }
    fn ink(&self, c: u32) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&color(c, 1.)) };
        &self.brush
    }
    pub fn fill(&self, r: Rect, k: f32, c: u32) {
        unsafe {
            if k == 0. {
                self.target.FillRectangle(&bounds(r), self.ink(c));
            } else {
                self.target.FillRoundedRectangle(&round(r, k), self.ink(c));
            }
        }
    }
    pub fn outline(&self, r: Rect, k: f32, c: u32, width: f32) {
        unsafe {
            self.target
                .DrawRoundedRectangle(&round(r, k), self.ink(c), width, None)
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: u32) {
        unsafe { self.target.FillEllipse(&circle(x, y, r), self.ink(c)) }
    }
    pub fn ring(&self, x: f32, y: f32, r: f32, c: u32, width: f32) {
        unsafe {
            self.target
                .DrawEllipse(&circle(x, y, r), self.ink(c), width, None)
        }
    }
    pub fn line(&self, a: (f32, f32), b: (f32, f32), c: u32, width: f32) {
        unsafe {
            self.target
                .DrawLine(pt(a.0, a.1), pt(b.0, b.1), self.ink(c), width, None)
        }
    }
    pub fn text(&self, r: Rect, s: &str, font: Font, align: Align, c: u32) {
        let format = &self.fonts[font as usize];
        let wide: Vec<_> = s.encode_utf16().collect();
        unsafe {
            let _ = format.SetTextAlignment(match align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            self.target.DrawText(
                &wide,
                format,
                &bounds(r),
                self.ink(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    pub fn gradient(&self, r: Rect, k: f32, vertical: bool, colors: &[(u32, f32)]) -> Result<()> {
        let steps: Vec<_> = colors
            .iter()
            .enumerate()
            .map(|(i, &(c, a))| D2D1_GRADIENT_STOP {
                position: i as f32 / (colors.len() - 1) as f32,
                color: color(c, a),
            })
            .collect();
        unsafe {
            let stops = self.target.CreateGradientStopCollection(
                &steps,
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = self.target.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: pt(r.x, r.y),
                    endPoint: if vertical {
                        pt(r.x, r.y + r.h)
                    } else {
                        pt(r.right(), r.y)
                    },
                },
                None,
                &stops,
            )?;
            self.target.FillRoundedRectangle(&round(r, k), &brush);
        }
        Ok(())
    }

    /// Draw one channel inside its square, including the diffuse glow.
    /// The rotor is always animated, even without a readable lighting state.
    pub fn fan(
        &mut self,
        r: Rect,
        rotor_degrees: f32,
        setting: Option<Setting>,
        elapsed: f64,
        bg: u32,
    ) -> Result<()> {
        let radius = r.w.min(r.h) * 0.5;
        if radius <= 0. {
            return Ok(());
        }
        let center = pt(r.cx(), r.cy());
        let square = Rect {
            x: center.X - radius,
            y: center.Y - radius,
            w: 2. * radius,
            h: 2. * radius,
        };
        let dest = bounds(square);
        self.fill(square, 0., bg);
        let side = fan::texture_side(square.w * self.dpi / 96.);
        // Share the largest needed resolution. Growing in tiers avoids
        // regenerating the textures continuously as a window is resized.
        if self.layers.as_ref().is_none_or(|layers| layers.side < side) {
            self.layers = Some(FanLayers {
                side,
                housing: bitmap(&self.target, fan::Layer::Frame, side)?,
                rotor: bitmap(&self.target, fan::Layer::Rotor, side)?,
                rainbow: None,
            });
        }
        let layers = self.layers.as_mut().unwrap();
        let draw = |image: &ID2D1Bitmap, degrees: f32, opacity: f32| unsafe {
            if degrees != 0. {
                self.target
                    .SetTransform(&Matrix3x2::rotation_around(degrees, center));
            }
            self.target.DrawBitmap(
                image,
                Some(&dest),
                opacity,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
            if degrees != 0. {
                self.target.SetTransform(&Matrix3x2::identity());
            }
        };
        draw(&layers.rotor, -rotor_degrees, 1.);
        draw(&layers.housing, 0., 1.);
        match fan::light(setting, elapsed) {
            fan::Light::Dark => {}
            fan::Light::Spectrum { degrees, opacity } => {
                if layers.rainbow.is_none() {
                    layers.rainbow = Some(bitmap(&self.target, fan::Layer::Spectrum, layers.side)?);
                }
                draw(layers.rainbow.as_ref().unwrap(), degrees, opacity);
            }
            fan::Light::Solid { color, opacity } => {
                self.glow(&dest, center, radius, rgb(color), opacity)?;
            }
        }
        Ok(())
    }

    fn glow(
        &mut self,
        dest: &D2D_RECT_F,
        center: Vector2,
        radius: f32,
        c: u32,
        opacity: f32,
    ) -> Result<()> {
        unsafe {
            let halo = if let Some(halo) = self.halos.iter_mut().find(|h| h.color == c) {
                halo
            } else {
                let stops = fan::DIFFUSER.map(|(r, strength)| D2D1_GRADIENT_STOP {
                    position: r / 1.25,
                    color: color(c, strength),
                });
                let gradient = self.target.CreateGradientStopCollection(
                    &stops,
                    D2D1_GAMMA_2_2,
                    D2D1_EXTEND_MODE_CLAMP,
                )?;
                let brush = self.target.CreateRadialGradientBrush(
                    &D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center,
                        gradientOriginOffset: pt(0., 0.),
                        radiusX: radius,
                        radiusY: radius,
                    },
                    None,
                    &gradient,
                )?;
                self.halos.push(Halo {
                    color: c,
                    brush,
                    used: false,
                });
                self.halos.last_mut().unwrap()
            };
            halo.used = true;
            halo.brush.SetCenter(center);
            halo.brush.SetRadiusX(radius);
            halo.brush.SetRadiusY(radius);
            halo.brush.SetOpacity(opacity);
            self.target.FillRectangle(dest, &halo.brush);
        }
        Ok(())
    }
}
