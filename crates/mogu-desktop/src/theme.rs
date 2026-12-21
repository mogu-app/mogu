use gpui_kit::{
    Font, FontFallbacks, FontFeatures, FontWeight, Rgba, Styled, WindowAppearance, font, px, rgb,
};
use std::sync::LazyLock;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Accent {
    #[default]
    ButterYellow,
    TangerineOrange,
    CoralPink,
    Lime,
    Lavender,
    Monochrome,
    Custom(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Highlight {
    pub fill: Rgba,
    pub foreground: Rgba,
    pub stroke: Rgba,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub surface: Rgba,
    pub subtle: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub holiday: Rgba,
    pub saturday: Rgba,
    pub adjacent_saturday: Rgba,
    pub card: Rgba,
    pub adjacent: Rgba,
    pub adjacent_text: Rgba,
    pub adjacent_holiday: Rgba,
    pub divider: Rgba,
    pub warning: Rgba,
    pub error: Rgba,
    pub focus: Rgba,
    pub logo: Rgba,
    pub accent: Highlight,
}

// Mix toward the theme's text ink, keeping the original hue as far as possible.
// The bounded steps also allow pure black and white to be selected as fills.
fn visible_ink<const N: usize>(
    color: Rgba,
    text: Rgba,
    backgrounds: [Rgba; N],
    minimum: f32,
) -> Rgba {
    let luminances = backgrounds.map(luminance);
    for step in 0..20 {
        let ink = color.blend(text.alpha(step as f32 / 20.));
        let light = luminance(ink);
        if luminances.iter().all(|&bg| ratio(light, bg) >= minimum) {
            return ink;
        }
    }
    text
}

fn selected_surface(surface: Rgba, fill: Rgba) -> Rgba {
    let opacity = if luminance(surface) > 0.5 { 0.06 } else { 0.17 };
    surface.blend(fill.alpha(opacity))
}

impl Palette {
    /// Keep both ordinary and drop-target dates readable, including holidays.
    pub fn day_tint(self, current: bool) -> Rgba {
        if current {
            selected_surface(self.surface, self.accent.fill)
        } else {
            self.adjacent
        }
    }

    pub fn active_filter(self) -> (Rgba, Rgba) {
        let amount = if luminance(self.surface) > 0.5 {
            0.09
        } else {
            0.20
        };
        let tint = self.surface.blend(self.accent.fill.alpha(amount));
        let ink = visible_ink(self.accent.stroke, self.text, [tint, self.divider], 4.5);
        (tint, ink)
    }
}

impl Highlight {
    fn custom<const N: usize>(fill: Rgba, text: Rgba, dark: bool, backgrounds: [Rgba; N]) -> Self {
        let foreground = if contrast(fill, rgb(0xffffff)) >= contrast(fill, rgb(0)) {
            rgb(0xffffff)
        } else {
            rgb(0)
        };
        Self {
            fill,
            foreground,
            // A thin selection outline needs a lighter variant on dark gray.
            stroke: visible_ink(fill, text, backgrounds, if dark { 6. } else { 3. }),
        }
    }

    pub fn apply(self, cx: &mut gpui_kit::App) {
        gpui_kit::component::Theme::update(cx, |theme| {
            theme.primary = self.fill.into();
            theme.primary_foreground = self.foreground.into();
            theme.button_primary = theme.primary;
            theme.button_primary_foreground = theme.primary_foreground;
            theme.accent = theme.primary;
            theme.accent_foreground = theme.primary_foreground;
            theme.ring = self.stroke.into();
        });
    }
}

impl Mode {
    pub fn resolve(self, system: WindowAppearance, accent: Accent) -> Palette {
        let dark = match self {
            Self::System => matches!(
                system,
                WindowAppearance::Dark | WindowAppearance::VibrantDark
            ),
            Self::Light => false,
            Self::Dark => true,
        };
        let color = |light, night| rgb(if dark { night } else { light });
        let (fill, stroke) = match accent {
            Accent::ButterYellow => (0xffd84d, 0x886700),
            Accent::TangerineOrange => (0xff6b35, 0xb33c12),
            Accent::CoralPink => (0xff6b81, 0xba3050),
            Accent::Lime => (0xc1f45c, 0x51741a),
            Accent::Lavender => (0xb8a1ff, 0x7051ad),
            Accent::Monochrome => (if dark { 0xffffff } else { 0 }, 0),
            Accent::Custom(value) => (value, value),
        };
        let text = color(0x222322, 0xf7f7f5);
        let surface = color(0xffffff, 0x1b1c1e);
        let subtle = color(0xf5f5f3, 0x292a2d);
        let adjacent = color(0xf6f7f5, 0x232427);
        let card = color(0xf2f4f5, 0x2b2d31);
        let highlight = match accent {
            Accent::Custom(_) => Highlight::custom(
                rgb(fill),
                text,
                dark,
                [
                    surface,
                    subtle,
                    adjacent,
                    card,
                    selected_surface(surface, rgb(fill)),
                ],
            ),
            _ => Highlight {
                fill: rgb(fill),
                foreground: rgb(if fill == 0 { 0xffffff } else { 0x161616 }),
                stroke: color(stroke, fill),
            },
        };
        Palette {
            surface,
            subtle,
            text,
            muted: color(0x676966, 0xb6b7ba),
            holiday: color(0xc5343c, 0xff9397),
            saturday: color(0x3969b2, 0x8cb9ff),
            adjacent_saturday: color(0x536a8b, 0x98aecf),
            card,
            adjacent,
            adjacent_text: color(0x6d6f6c, 0xa4a5a8),
            adjacent_holiday: color(0x995e5e, 0xce9999),
            divider: color(0xe9eae7, 0x36373a),
            warning: color(0x805400, 0xffcb70),
            error: color(0xad292f, 0xff979b),
            focus: text,
            logo: color(0, 0xffffff),
            accent: highlight,
        }
    }
}

pub fn system_font() -> Font {
    let (family, fallback) = if cfg!(windows) {
        ("Segoe UI", "Malgun Gothic")
    } else {
        (".SystemUIFont", "Apple SD Gothic Neo")
    };
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![fallback.into()])),
        ..font(family)
    }
}

pub const GAP: f32 = 8.;
pub const INSET: f32 = 2.;
pub const DAY_PADDING: f32 = 4.;
pub const BUTTON: f32 = 36.;
pub const DAY: f32 = 28.;

pub enum Type {
    Month,
    Body,
    Button,
    Date,
    Caption,
}

impl Type {
    pub fn apply<T: Styled>(self, element: T) -> T {
        let element = if matches!(self, Self::Month) {
            static TABULAR: LazyLock<FontFeatures> =
                LazyLock::new(|| FontFeatures(vec![("tnum".into(), 1)].into()));
            element.font_features(TABULAR.clone())
        } else {
            element
        };
        let (size, line, weight) = match self {
            Self::Month => (26., 34., FontWeight::BOLD),
            Self::Body => (14., 20., FontWeight::NORMAL),
            Self::Button => (14., 20., FontWeight::SEMIBOLD),
            Self::Date => (14., 20., FontWeight::SEMIBOLD),
            Self::Caption => (12., 18., FontWeight::MEDIUM),
        };
        element
            .text_size(px(size))
            .line_height(px(line))
            .font_weight(weight)
    }
}

fn luminance(rgb: Rgba) -> f32 {
    let linear = |v: f32| {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
}
pub(super) fn contrast(a: Rgba, b: Rgba) -> f32 {
    ratio(luminance(a), luminance(b))
}

fn ratio(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}
