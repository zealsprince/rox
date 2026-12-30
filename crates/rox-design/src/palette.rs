use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, LazyLock, RwLock};
use std::time::{Duration, Instant};

use gpui::{App, EntityId, Rgba, WindowBackgroundAppearance, px, rgb};
use gpui_component::{Theme, ThemeColor, ThemeMode};
use serde::{Deserialize, Serialize};

use super::cover::Parts;
use super::tokens::EASE_SECS;

mod held;
mod trace;

pub use held::{Held, InPalette, deferred};
pub use trace::{Sources, sources, trace};

pub fn alpha(color: Rgba, a: u8) -> Rgba {
    Rgba {
        a: a as f32 / 255.0,
        ..color
    }
}

pub fn genre_color(name: &str) -> Rgba {
    match genre_hash(name) {
        Some(hash) => {
            let dark = matches!(mode(), Mode::Dark);
            let (saturation, lightness): (f32, f32) =
                if dark { (0.42, 0.34) } else { (0.52, 0.74) };

            let jitter = ((hash >> 9) % 16) as f32 / 16.0 * 0.12 - 0.06;
            Rgba::from(gpui::hsla(
                hue_of(hash),
                saturation,
                (lightness + jitter).clamp(0.15, 0.85),
                1.0,
            ))
        }
        None => untagged_color(),
    }
}

pub fn genre_color_pair(name: &str) -> (Rgba, Rgba) {
    let base = genre_color(name);
    let Some(hash) = genre_hash(name) else {
        return (base, mix(base, rgb(0x808088), 0.25));
    };
    let dark = matches!(mode(), Mode::Dark);
    let (saturation, lightness): (f32, f32) = if dark { (0.42, 0.34) } else { (0.52, 0.74) };

    let drift = 0.07 + ((hash >> 17) % 64) as f32 / 64.0 * 0.10;
    let signed = if (hash >> 23) & 1 == 0 { drift } else { -drift };
    let partner_hue = (hue_of(hash) + signed).rem_euclid(1.0);

    let jitter = ((hash >> 9) % 16) as f32 / 16.0 * 0.12 - 0.06;
    let step = if (hash >> 29) & 1 == 0 { 0.07 } else { -0.07 };
    let partner = Rgba::from(gpui::hsla(
        partner_hue,
        saturation,
        (lightness + jitter + step).clamp(0.15, 0.85),
        1.0,
    ));
    (base, partner)
}

pub fn genre_seed(name: &str) -> u64 {
    genre_hash(name).unwrap_or(0)
}

/// Bits: lightness 9-12, motif 13-16, drift 17-29, placement 33-41, symmetry 42-44, angle 45-53,
/// rotation 55-59. Never `% 8` or `% 16` of the raw value: both divide 360, so it would track the
/// hue.
fn genre_hash(name: &str) -> Option<u64> {
    let key = rox_genre::resolve(name).to_lowercase();
    if key.is_empty() {
        return None;
    }
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in key.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash = (hash ^ (hash >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hash = (hash ^ (hash >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    Some(hash ^ (hash >> 31))
}

fn hue_of(hash: u64) -> f32 {
    (hash % 360) as f32 / 360.0
}

fn untagged_color() -> Rgba {
    if matches!(mode(), Mode::Dark) {
        rgb(0x3c3c40)
    } else {
        rgb(0xc8c8cc)
    }
}

pub fn text_on(color: Rgba) -> Rgba {
    if reads_light(color) {
        rgb(0x1c1c1e)
    } else {
        rgb(0xf3f3f5)
    }
}

pub fn reads_light(color: Rgba) -> bool {
    0.2126 * color.r + 0.7152 * color.g + 0.0722 * color.b > 0.55
}

pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let mixed = Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    };
    trace::mixed(a, b, t, mixed)
}

fn scaled(color: Rgba, opacity: f32) -> Rgba {
    Rgba {
        a: color.a * opacity,
        ..color
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[allow(clippy::excessive_precision)]
pub fn rgba_to_oklch(color: Rgba) -> (f32, f32, f32) {
    let r = srgb_to_linear(color.r);
    let g = srgb_to_linear(color.g);
    let b = srgb_to_linear(color.b);
    let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    let lightness = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let b = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    (lightness, (a * a + b * b).sqrt(), b.atan2(a))
}

#[allow(clippy::excessive_precision)]
fn oklch_to_linear(lightness: f32, chroma: f32, hue: f32) -> (f32, f32, f32) {
    let ok_a = chroma * hue.cos();
    let ok_b = chroma * hue.sin();
    let l = lightness + 0.3963377774 * ok_a + 0.2158037573 * ok_b;
    let m = lightness - 0.1055613458 * ok_a - 0.0638541728 * ok_b;
    let s = lightness - 0.0894841775 * ok_a - 1.2914855480 * ok_b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    (
        4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
        -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
        -0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s,
    )
}

fn in_gamut((r, g, b): (f32, f32, f32)) -> bool {
    const EPS: f32 = 1e-4;
    let fits = |c: f32| (-EPS..=1.0 + EPS).contains(&c);
    fits(r) && fits(g) && fits(b)
}

/// Out of gamut the chroma shrinks: clipping channels would shift lightness.
pub fn oklch_to_rgba(lightness: f32, chroma: f32, hue: f32, a: f32) -> Rgba {
    let mut linear = oklch_to_linear(lightness, chroma, hue);
    if !in_gamut(linear) {
        let (mut lo, mut hi) = (0.0, chroma);
        for _ in 0..12 {
            let mid = (lo + hi) / 2.0;
            if in_gamut(oklch_to_linear(lightness, mid, hue)) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        linear = oklch_to_linear(lightness, lo, hue);
    }
    Rgba {
        r: linear_to_srgb(linear.0.clamp(0.0, 1.0)),
        g: linear_to_srgb(linear.1.clamp(0.0, 1.0)),
        b: linear_to_srgb(linear.2.clamp(0.0, 1.0)),
        a,
    }
}

/// `name` keys the settings map and stays stable.
pub struct Role {
    pub name: &'static str,
    pub group: &'static str,
    pub get: fn(&Palette) -> Rgba,
    pub set: fn(&mut Palette, Rgba),
}

pub fn role_key(name: &str) -> String {
    format!("palette-role-{}", name.replace('_', "-"))
}

pub fn group_key(group: &str) -> String {
    format!("palette-group-{group}")
}

const INK: Rgba = Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};

const GROUND: Rgba = Rgba {
    r: 0.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

macro_rules! tokens {
    (
        $( $(#[$doc:meta])* $role:ident: $default:literal; )*
        @surfaces {
            $( $(#[$sdoc:meta])* $srole:ident: $sdefault:literal; )*
        }
        @tints {
            $( $(#[$tdoc:meta])* $trole:ident: $tdefault:literal; )*
        }
        @ink {
            $( $(#[$idoc:meta])* $irole:ident: $idefault:literal; )*
        }
    ) => {
        #[derive(Clone, Copy)]
        pub struct Palette {
            $( $(#[$doc])* pub $role: Rgba, )*
            $( $(#[$sdoc])* pub $srole: Rgba, )*
            $( $(#[$tdoc])* pub $trole: Rgba, )*
            $( $(#[$idoc])* pub $irole: Rgba, )*
        }

        impl Default for Palette {
            fn default() -> Self {
                Palette {
                    $( $role: rgb($default), )*
                    $( $srole: rgb($sdefault), )*
                    $( $trole: rgb($tdefault), )*
                    $( $irole: rgb($idefault), )*
                }
            }
        }

        const INK_MASK: Palette = Palette {
            $( $role: INK, )*
            $( $srole: GROUND, )*
            $( $trole: GROUND, )*
            $( $irole: INK, )*
        };

        impl Palette {
            fn blended(from: &Palette, to: &Palette, ground: f32, ink: f32) -> Palette {
                Palette {
                    $( $role: mix(from.$role, to.$role, ink), )*
                    $( $srole: mix(from.$srole, to.$srole, ground), )*
                    $( $trole: mix(from.$trole, to.$trole, ground), )*
                    $( $irole: mix(from.$irole, to.$irole, ink), )*
                }
            }

            fn map(&self, f: impl Fn(Rgba) -> Rgba) -> Palette {
                Palette {
                    $( $role: f(self.$role), )*
                    $( $srole: f(self.$srole), )*
                    $( $trole: f(self.$trole), )*
                    $( $irole: f(self.$irole), )*
                }
            }
        }

        $(
            $(#[$doc])*
            #[allow(dead_code)]
            pub fn $role() -> Rgba {
                let color = scope_color(stringify!($role))
                    .unwrap_or_else(|| active_role(|p| p.$role));
                trace::role(stringify!($role), contrasted(stringify!($role), color))
            }
        )*

        $(
            $(#[$sdoc])*
            #[allow(dead_code)]
            pub fn $srole() -> Rgba {
                let color = scope_color(stringify!($srole))
                    .unwrap_or_else(|| active_role(|p| p.$srole));
                let opacity = effective_opacity();
                trace::role(stringify!($srole), scaled(color, opacity))
            }
        )*

        $(
            $(#[$tdoc])*
            #[allow(dead_code)]
            pub fn $trole() -> Rgba {
                let color = scope_color(stringify!($trole))
                    .unwrap_or_else(|| active_role(|p| p.$trole));
                let opacity = effective_opacity();
                trace::role(stringify!($trole), scaled(color, opacity * opacity))
            }
        )*

        $(
            $(#[$idoc])*
            #[allow(dead_code)]
            pub fn $irole() -> Rgba {
                let color = scope_color(stringify!($irole))
                    .unwrap_or_else(|| active_role(|p| p.$irole));
                let bright = scope_color("text_bright")
                    .unwrap_or_else(|| active_role(|p| p.text_bright));
                let opacity = ink_opacity();
                let color = contrasted(stringify!($irole), mix(color, bright, 1.0 - opacity));
                trace::role(stringify!($irole), color)
            }
        )*

        pub const ROLES: &[Role] = &[
            $( Role { name: stringify!($role), group: "core", get: |p| p.$role, set: |p, c| p.$role = c }, )*
            $( Role { name: stringify!($srole), group: "surfaces", get: |p| p.$srole, set: |p, c| p.$srole = c }, )*
            $( Role { name: stringify!($trole), group: "tints", get: |p| p.$trole, set: |p, c| p.$trole = c }, )*
            $( Role { name: stringify!($irole), group: "ink", get: |p| p.$irole, set: |p, c| p.$irole = c }, )*
        ];
    };
}

tokens! {
    accent: 0xffb300;

    accent_hover: 0xfed840;

    highlight: 0xfacc15;

    border: 0x333333;
    border_light: 0x3a3a3a;

    text_bright: 0xe0e0e0;

    text_on_accent: 0x121212;

    @surfaces {
        bg_root: 0x121212;
        bg_panel: 0x181818;
        bg_elevated: 0x1c1c1c;

        bg_header: 0x1c1c1c;
        bg_menubar: 0x242424;
        bg_menu: 0x262626;
        bg_control: 0x2a2a2a;
        bg_menu_hover: 0x2f2f2f;
        bg_control_active: 0x333333;
        bg_control_hover: 0x3a3a3a;
    }

    @tints {
        bg_input: 0x141414;
        bg_toolbar: 0x1f1f1f;
    }

    @ink {
        text: 0xc0c0c0;
        text_secondary: 0xa0a0a0;
        text_dim: 0x9a9a9a;
        text_muted: 0x808080;
        text_faint: 0x707070;
        gridline: 0x6e6e6e;
    }
}

pub fn parse_hex(hex: &str) -> Option<Rgba> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().map(rgb)
}

pub fn to_hex(c: Rgba) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (c.r * 255.0).round() as u8,
        (c.g * 255.0).round() as u8,
        (c.b * 255.0).round() as u8
    )
}

impl Palette {
    pub fn to_map(self) -> BTreeMap<String, String> {
        ROLES
            .iter()
            .map(|role| (role.name.to_string(), to_hex((role.get)(&self))))
            .collect()
    }

    pub fn from_map(map: &BTreeMap<String, String>) -> Palette {
        Palette::from_map_over(Palette::default(), map)
    }

    pub fn from_map_over(anchor: Palette, map: &BTreeMap<String, String>) -> Palette {
        let mut palette = anchor;
        for role in ROLES {
            if let Some(color) = map.get(role.name).and_then(|hex| parse_hex(hex)) {
                (role.set)(&mut palette, color);
            }
        }
        // A palette naming only `bg_elevated`, `bg_header`'s old name, keeps its look.
        if !map.contains_key("bg_header")
            && let Some(color) = map.get("bg_elevated").and_then(|hex| parse_hex(hex))
        {
            palette.bg_header = color;
        }
        palette
    }
}

/// The case text draws in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterCase {
    #[default]
    AsWritten,
    Upper,
}

/// What song theming tints with the cover's colour.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ArtTint {
    /// Every role takes the cover's hue, the accent and the text included.
    #[default]
    Palette,
    /// The surfaces and borders lean toward the cover's hue and the accent and highlight take
    /// it. The text keeps the look's own colours.
    Surfaces,
}

impl LetterCase {
    pub fn text_case(self) -> gpui::TextCase {
        match self {
            LetterCase::AsWritten => gpui::TextCase::AsWritten,
            LetterCase::Upper => gpui::TextCase::Upper,
        }
    }
}

#[derive(Clone, Default, PartialEq, Serialize)]
pub struct PanelTheme {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub colors: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface_opacity: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub margin: Option<Sides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub padding: Option<Sides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rounding: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border: Option<Sides>,
    /// Only on a theme without a border of its own. The app border isn't known where a theme is
    /// read, so this mask can't fold into widths and masks the app border at render instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub border_edges: Option<BorderEdges>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<f32>,
    /// Unset follows the text around the panel, so a group's children take the group's case.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter_case: Option<LetterCase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slider_rounding: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slider_knob: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_shadow: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_strength: Option<f32>,
    /// `black`, a hex, or unset for the panel's background.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_color: Option<String>,
    /// Unset fades a scrolling edge that has more past it. Only `false` is ever saved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_fade: Option<bool>,
    /// How far the fade reaches into the box, in pixels. Unset is [`EDGE_FADE_SIZE`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_fade_size: Option<f32>,
    /// Unset is [`EdgeFadeStyle::Overlay`] on a solid panel and [`EdgeFadeStyle::Items`] on a
    /// see-through one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_fade_style: Option<EdgeFadeStyle>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EdgeFadeStyle {
    /// The panel's color painted over the edge. On a see-through panel that covers the
    /// backdrop there too.
    Overlay,
    /// Each row and tile dimmed itself, so whatever is behind the panel stays as it was. It
    /// steps from one item to the next.
    Items,
}

pub const EDGE_FADE_SIZE: f32 = 28.;
pub const EDGE_FADE_SIZE_MIN: f32 = 8.;
pub const EDGE_FADE_SIZE_MAX: f32 = 160.;

#[derive(Default, Deserialize)]
#[serde(default)]
struct PanelThemeRepr {
    colors: BTreeMap<String, String>,
    surface_opacity: Option<f32>,
    margin: Option<Sides>,
    padding: Option<Sides>,
    rounding: Option<f32>,
    border: Option<Sides>,
    border_edges: Option<BorderEdges>,
    font: Option<String>,
    font_scale: Option<f32>,
    letter_case: Option<LetterCase>,
    slider_rounding: Option<f32>,
    slider_knob: Option<bool>,
    text_shadow: Option<bool>,
    shadow_strength: Option<f32>,
    shadow_color: Option<String>,
    edge_fade: Option<bool>,
    edge_fade_size: Option<f32>,
    edge_fade_style: Option<EdgeFadeStyle>,
}

impl<'de> Deserialize<'de> for PanelTheme {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<PanelTheme, D::Error> {
        let repr = PanelThemeRepr::deserialize(deserializer)?;

        // A mask over the theme's own border folds into its widths, so a save writes per-side.
        let edges = repr.border_edges.filter(|edges| *edges != BorderEdges::ALL);
        let (border, border_edges) = match (repr.border, edges) {
            (Some(border), Some(edges)) => (Some(border.masked(edges)), None),
            (border, edges) => (border, edges),
        };

        Ok(PanelTheme {
            colors: repr.colors,
            surface_opacity: repr.surface_opacity,
            margin: repr.margin,
            padding: repr.padding,
            rounding: repr.rounding,
            border,
            border_edges,
            font: repr.font,
            font_scale: repr.font_scale,
            letter_case: repr.letter_case,
            slider_rounding: repr.slider_rounding,
            slider_knob: repr.slider_knob,
            text_shadow: repr.text_shadow,
            shadow_strength: repr.shadow_strength,
            shadow_color: repr.shadow_color,
            edge_fade: repr.edge_fade.filter(|on| !on),
            edge_fade_size: repr.edge_fade_size,
            edge_fade_style: repr.edge_fade_style,
        })
    }
}

impl PanelTheme {
    pub fn border_sides(&self, app: Sides) -> Sides {
        let sides = self.border.unwrap_or(app);
        match self.border_edges {
            Some(edges) => sides.masked(edges),
            None => sides,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
            && self.surface_opacity.is_none()
            && self.margin.is_none()
            && self.padding.is_none()
            && self.rounding.is_none()
            && self.border.is_none()
            && self.border_edges.is_none()
            && self.font.is_none()
            && self.font_scale.is_none()
            && self.letter_case.is_none()
            && self.slider_rounding.is_none()
            && self.slider_knob.is_none()
            && self.text_shadow.is_none()
            && self.shadow_strength.is_none()
            && self.shadow_color.is_none()
            && self.edge_fade.is_none()
            && self.edge_fade_size.is_none()
            && self.edge_fade_style.is_none()
    }

    pub fn fades_edges(&self) -> bool {
        self.edge_fade != Some(false)
    }

    pub fn edge_fade_size(&self) -> f32 {
        self.edge_fade_size
            .filter(|size| size.is_finite())
            .map_or(EDGE_FADE_SIZE, |size| {
                size.clamp(EDGE_FADE_SIZE_MIN, EDGE_FADE_SIZE_MAX)
            })
    }

    pub fn shadow_strength(&self) -> f32 {
        self.shadow_strength
            .filter(|s| s.is_finite())
            .map_or(1.0, |s| s.clamp(SHADOW_STRENGTH_MIN, SHADOW_STRENGTH_MAX))
    }

    pub fn shadow_pick(&self) -> ShadowPick {
        match self.shadow_color.as_deref().map(str::trim) {
            None => ShadowPick::Background,
            Some(value) if value.eq_ignore_ascii_case(SHADOW_BLACK) => ShadowPick::Black,
            Some(value) => match parse_hex(value) {
                Some(color) => ShadowPick::Custom(color),
                None => ShadowPick::Background,
            },
        }
    }

    /// The shadow this panel's text paints, or a transparent one that switches off a shadow
    /// cascading from an enclosing panel. Read it under the panel's scope: Background follows it.
    pub fn text_shadow(&self) -> gpui::TextShadow {
        if self.text_shadow != Some(true) {
            return gpui::TextShadow::default();
        }

        let color = match self.shadow_pick() {
            ShadowPick::Background => bg_root_solid(),
            ShadowPick::Black => gpui::rgb(0x000000),
            ShadowPick::Custom(color) => color,
        };

        // Past full opacity the strength turns into gain, which thickens the blurred core.
        let strength = self.shadow_strength();
        gpui::TextShadow {
            color: gpui::Hsla::from(color).opacity(strength.min(1.0)),
            offset: gpui::point(SHADOW_OFFSET, SHADOW_OFFSET),
            blur: SHADOW_BLUR,
            gain: strength.max(1.0),
        }
    }

    pub fn color(&self, role: &str) -> Option<Rgba> {
        let value = self.colors.get(role)?;
        if let Some(color) = parse_hex(value) {
            return Some(color);
        }
        reference_role(value).map(|get| get(&resolved()))
    }

    pub fn set_color(&mut self, role: &str, color: Option<Rgba>) {
        match color {
            Some(color) => {
                self.colors.insert(role.to_string(), to_hex(color));
            }
            None => {
                self.colors.remove(role);
            }
        }
    }

    pub fn reference(&self, role: &str) -> Option<&'static str> {
        let value = self.colors.get(role)?;
        if parse_hex(value).is_some() {
            return None;
        }
        let value = value.trim();
        ROLES
            .iter()
            .find(|role| role.name == value)
            .map(|role| role.name)
    }

    pub fn set_reference(&mut self, role: &str, target: &str) {
        self.colors.insert(role.to_string(), target.to_string());
    }

    pub fn scope(&self) -> Option<Scope> {
        if self.colors.is_empty()
            && self.surface_opacity.is_none()
            && self.slider_rounding.is_none()
            && self.slider_knob.is_none()
        {
            return None;
        }
        let colors: Vec<(&'static str, ScopeColor)> = ROLES
            .iter()
            .filter_map(|role| {
                let value = self.colors.get(role.name)?;
                let entry = match parse_hex(value) {
                    Some(color) => ScopeColor::Literal(color),
                    None => ScopeColor::Reference(reference_role(value)?),
                };
                Some((role.name, entry))
            })
            .collect();
        Some(Scope {
            colors: colors.into(),
            surface_opacity: self.surface_opacity.map(|o| o.clamp(0.0, 1.0)),
            slider_rounding: self.slider_rounding,
            slider_knob: self.slider_knob,
        })
    }
}

fn reference_role(name: &str) -> Option<fn(&Palette) -> Rgba> {
    let name = name.trim();
    ROLES
        .iter()
        .find(|role| role.name == name)
        .map(|role| role.get)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    pub const ALL: [Side; 4] = [Side::Top, Side::Right, Side::Bottom, Side::Left];
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sides {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Sides {
    pub const ZERO: Sides = Sides::all(0.0);

    pub const fn all(value: f32) -> Sides {
        Sides {
            top: value,
            right: value,
            bottom: value,
            left: value,
        }
    }

    pub fn uniform(self) -> Option<f32> {
        (self.top == self.right && self.right == self.bottom && self.bottom == self.left)
            .then_some(self.top)
    }

    pub fn any(self) -> bool {
        self.top > 0.0 || self.right > 0.0 || self.bottom > 0.0 || self.left > 0.0
    }

    pub fn max(self) -> f32 {
        self.top.max(self.right).max(self.bottom).max(self.left)
    }

    pub fn get(self, side: Side) -> f32 {
        match side {
            Side::Top => self.top,
            Side::Right => self.right,
            Side::Bottom => self.bottom,
            Side::Left => self.left,
        }
    }

    pub fn with(mut self, side: Side, value: f32) -> Sides {
        match side {
            Side::Top => self.top = value,
            Side::Right => self.right = value,
            Side::Bottom => self.bottom = value,
            Side::Left => self.left = value,
        }
        self
    }

    pub fn positive(self) -> Sides {
        self.clamped(f32::INFINITY)
    }

    pub fn edited(self, side: Option<Side>, value: f32) -> Sides {
        match side {
            Some(side) => self.with(side, value),
            None => Sides::all(value),
        }
    }

    pub fn linked(self) -> Sides {
        Sides::all(self.max())
    }

    pub fn clamped(self, max: f32) -> Sides {
        let hold = |value: f32| {
            if value.is_finite() {
                value.clamp(0.0, max)
            } else {
                0.0
            }
        };
        Sides {
            top: hold(self.top),
            right: hold(self.right),
            bottom: hold(self.bottom),
            left: hold(self.left),
        }
    }

    pub fn masked(self, edges: BorderEdges) -> Sides {
        Sides {
            top: if edges.top { self.top } else { 0.0 },
            right: if edges.right { self.right } else { 0.0 },
            bottom: if edges.bottom { self.bottom } else { 0.0 },
            left: if edges.left { self.left } else { 0.0 },
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct SidesRepr {
    top: f32,
    right: f32,
    bottom: f32,
    left: f32,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum SidesIn {
    All(f32),
    Each(SidesRepr),
}

impl Serialize for Sides {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self.uniform() {
            Some(value) => value.serialize(serializer),
            None => SidesRepr {
                top: self.top,
                right: self.right,
                bottom: self.bottom,
                left: self.left,
            }
            .serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for Sides {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Sides, D::Error> {
        Ok(match SidesIn::deserialize(deserializer)? {
            SidesIn::All(value) => Sides::all(value),
            SidesIn::Each(each) => Sides {
                top: each.top,
                right: each.right,
                bottom: each.bottom,
                left: each.left,
            },
        })
    }
}

/// Hand-written: the derive would miss the bare-number form, so the schema would flag unsplit
/// knobs.
impl schemars::JsonSchema for Sides {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "Sides".into()
    }

    fn json_schema(_generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "description": "A frame knob's four sides in px: one number while linked, per-side once split",
            "anyOf": [
                { "type": "number" },
                {
                    "type": "object",
                    "properties": {
                        "top": { "type": "number" },
                        "right": { "type": "number" },
                        "bottom": { "type": "number" },
                        "left": { "type": "number" },
                    },
                },
            ],
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BorderEdges {
    #[serde(default = "edge_on")]
    pub top: bool,
    #[serde(default = "edge_on")]
    pub right: bool,
    #[serde(default = "edge_on")]
    pub bottom: bool,
    #[serde(default = "edge_on")]
    pub left: bool,
}

fn edge_on() -> bool {
    true
}

impl BorderEdges {
    pub const ALL: BorderEdges = BorderEdges {
        top: true,
        right: true,
        bottom: true,
        left: true,
    };
}

#[derive(Clone, Copy)]
enum ScopeColor {
    Literal(Rgba),
    Reference(fn(&Palette) -> Rgba),
}

#[derive(Clone)]
pub struct Scope {
    colors: Arc<[(&'static str, ScopeColor)]>,
    surface_opacity: Option<f32>,
    slider_rounding: Option<f32>,
    slider_knob: Option<bool>,
}

impl Scope {
    /// A scope that draws the named roles in the given colours, on surfaces that stay solid
    /// whatever the look's opacity is. A name that isn't a role's is left out, and the first
    /// colour given for a role is the one it takes.
    pub fn solid(colors: impl IntoIterator<Item = (&'static str, Rgba)>) -> Scope {
        let colors: Vec<(&'static str, ScopeColor)> = colors
            .into_iter()
            .filter(|(name, _)| ROLES.iter().any(|role| role.name == *name))
            .map(|(name, color)| (name, ScopeColor::Literal(color)))
            .collect();

        Scope {
            colors: colors.into(),
            surface_opacity: Some(1.0),
            slider_rounding: None,
            slider_knob: None,
        }
    }
}

thread_local! {
    static SCOPES: RefCell<Vec<Scope>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn scope_slider() -> (Option<f32>, Option<bool>) {
    SCOPES.with(|scopes| {
        scopes.borrow().last().map_or((None, None), |scope| {
            (scope.slider_rounding, scope.slider_knob)
        })
    })
}

fn scope_color(role: &str) -> Option<Rgba> {
    SCOPES.with(|scopes| {
        scopes.borrow().last().and_then(|scope| {
            scope
                .colors
                .iter()
                .find(|(name, _)| *name == role)
                .map(|(_, color)| match color {
                    ScopeColor::Literal(color) => *color,
                    ScopeColor::Reference(get) => active_role(get),
                })
        })
    })
}

/// The colors the panel around this draw sets for itself, by role, for a card that floats away
/// from it and still has to match. A named reference comes back as the color it stands for.
pub fn scope_colors() -> BTreeMap<String, String> {
    SCOPES.with(|scopes| {
        scopes
            .borrow()
            .last()
            .into_iter()
            .flat_map(|scope| scope.colors.iter())
            .map(|(role, color)| {
                let color = match color {
                    ScopeColor::Literal(color) => *color,
                    ScopeColor::Reference(get) => active_role(get),
                };
                (role.to_string(), to_hex(color))
            })
            .collect()
    })
}

thread_local! {
    static BACKDROPPED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn backdropped<R>(on: bool, f: impl FnOnce() -> R) -> R {
    BACKDROPPED.with(|flag| {
        let prior = flag.replace(on);
        let out = f();
        flag.set(prior);
        out
    })
}

thread_local! {
    static CLEARED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Surfaces drawn inside `f` are fully transparent: a panel sent out of rox keeps only what it
/// shows, never its background. Ink keeps the colors it has in rox.
pub fn cleared<R>(f: impl FnOnce() -> R) -> R {
    CLEARED.with(|flag| {
        let prior = flag.replace(true);
        let out = f();
        flag.set(prior);
        out
    })
}

pub fn is_cleared() -> bool {
    CLEARED.with(std::cell::Cell::get)
}

const CHILD_SURFACE_FLOOR: f32 = 0.75;

fn effective_opacity() -> f32 {
    if CLEARED.with(std::cell::Cell::get) {
        return 0.0;
    }

    ink_opacity()
}

/// The opacity ink lifts against. `cleared` doesn't count: lifted all the way, every lyric line
/// is as bright as the one being sung.
fn ink_opacity() -> f32 {
    window_opacity(
        BACKDROPPED.with(std::cell::Cell::get),
        BASE.read().unwrap().backdrop_all_windows,
        scope_opacity(),
        base_surface_opacity(),
    )
}

fn window_opacity(backdropped: bool, all_windows: bool, panel: Option<f32>, look: f32) -> f32 {
    if backdropped {
        panel.unwrap_or(look)
    } else if all_windows {
        panel.unwrap_or(look.max(CHILD_SURFACE_FLOOR))
    } else {
        1.0
    }
}

fn scope_opacity() -> Option<f32> {
    SCOPES.with(|scopes| {
        scopes
            .borrow()
            .last()
            .and_then(|scope| scope.surface_opacity)
    })
}

thread_local! {
    static REM_SCALES: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

fn panel_rem_scale() -> f32 {
    REM_SCALES.with(|scales| scales.borrow().last().copied().unwrap_or(1.0))
}

pub fn rem_scaled<R>(scale: f32, f: impl FnOnce() -> R) -> R {
    REM_SCALES.with(|scales| scales.borrow_mut().push(scale));
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            REM_SCALES.with(|scales| {
                scales.borrow_mut().pop();
            });
        }
    }
    let _pop = Pop;
    f()
}

pub fn scoped<R>(scope: &Scope, f: impl FnOnce() -> R) -> R {
    SCOPES.with(|scopes| scopes.borrow_mut().push(scope.clone()));
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            SCOPES.with(|scopes| {
                scopes.borrow_mut().pop();
            });
        }
    }
    let _pop = Pop;
    f()
}

pub fn floored<R>(f: impl FnOnce() -> R) -> R {
    let opacity = effective_opacity().max(CHILD_SURFACE_FLOOR);
    let scope = SCOPES.with(|scopes| match scopes.borrow().last() {
        Some(inner) => Scope {
            surface_opacity: Some(opacity),
            ..inner.clone()
        },
        None => Scope {
            colors: Arc::from([]),
            surface_opacity: Some(opacity),
            slider_rounding: None,
            slider_knob: None,
        },
    });

    scoped(&scope, f)
}

#[derive(Clone, Copy)]
pub struct Seed {
    pub primary: Option<Rgba>,
    pub secondary: Option<Rgba>,
    pub lightness: f32,
    pub parts: Parts,
}

impl Seed {
    fn same(&self, other: &Seed) -> bool {
        let key = |c: Option<Rgba>| c.map(|c| (c.r, c.g, c.b));
        key(self.primary) == key(other.primary)
            && key(self.secondary) == key(other.secondary)
            && self.lightness == other.lightness
            && self.parts == other.parts
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Dark,
    Light,
}

#[derive(Clone, Copy)]
struct Base {
    dark: Palette,
    light: Palette,
    mode: Mode,
    art_theming: bool,
    art_tint: ArtTint,
    keep_theme: bool,
    surface_opacity: f32,
    backdrop_strength: f32,
    backdrop_all_windows: bool,
    window_background: WindowBackground,
    font_size: f32,
}

impl Base {
    fn active(&self) -> &Palette {
        match self.mode {
            Mode::Dark => &self.dark,
            Mode::Light => &self.light,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Tint {
    seed: Option<Seed>,
    from: Palette,
    target: Palette,
    eased_at: Instant,
    length: f32,
    ink: Option<(f32, f32)>,
}

const INK_SPAN: f32 = 0.12;

const INK_SLOW_SHARE: f32 = 0.06;

const INK_SHARE: f32 = 0.4;

fn smooth(u: f32) -> f32 {
    let u = u.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

fn unsmooth(y: f32) -> f32 {
    0.5 - ((1.0 - 2.0 * y.clamp(0.0, 1.0)).asin() / 3.0).sin()
}

impl Tint {
    fn settled(palette: Palette) -> Tint {
        Tint {
            seed: None,
            from: palette,
            target: palette,
            eased_at: Instant::now(),
            length: EASE_SECS,
            ink: None,
        }
    }

    fn elapsed(&self) -> f32 {
        self.eased_at.elapsed().as_secs_f32()
    }

    fn progress_at(&self, at: f32) -> (f32, f32) {
        if self.length <= 0.0 {
            return (1.0, 1.0);
        }

        let ground = smooth(at / self.length);
        let ink = match self.ink {
            Some((start, span)) => smooth((at - start) / span),
            None => ground,
        };
        (ground, ink)
    }

    fn progress(&self) -> f32 {
        self.progress_at(self.elapsed()).0
    }

    fn role(&self, pick: impl Fn(&Palette) -> Rgba) -> Rgba {
        let (ground, ink) = self.progress_at(self.elapsed());
        let u = if pick(&INK_MASK).r > 0.5 { ink } else { ground };
        self.picked(pick, u)
    }

    fn ink_paced(&self, pick: impl Fn(&Palette) -> Rgba) -> Rgba {
        let (_, ink) = self.progress_at(self.elapsed());
        self.picked(pick, ink)
    }

    fn picked(&self, pick: impl Fn(&Palette) -> Rgba, u: f32) -> Rgba {
        if u >= 1.0 {
            pick(&self.target)
        } else {
            mix(pick(&self.from), pick(&self.target), u)
        }
    }

    fn snapshot_at(&self, at: f32) -> Palette {
        let (ground, ink) = self.progress_at(at);
        if ground >= 1.0 && ink >= 1.0 {
            self.target
        } else {
            Palette::blended(&self.from, &self.target, ground, ink)
        }
    }

    fn snapshot(&self) -> Palette {
        self.snapshot_at(self.elapsed())
    }

    fn stock_light(&self) -> bool {
        self.stock_light_at(self.elapsed())
    }

    fn stock_light_at(&self, at: f32) -> bool {
        let (_, ink) = self.progress_at(at);
        Palette::blended(&self.from, &self.target, ink, ink).mean_surface_lightness() > LIGHT_COVER
    }

    fn retarget(&mut self, base: &Base, length: Duration) {
        let at = self.elapsed();
        let (_, ink) = self.progress_at(at);
        let turning = self.ink.is_some() && ink > 0.0 && ink < 1.0;

        self.from = self.snapshot_at(at);
        let seed = if base.art_theming { self.seed } else { None };
        self.target = derive(base, seed);
        self.eased_at = Instant::now();
        self.length = length.as_secs_f32();
        self.ink = ink_turn(&self.from, &self.target, self.length, turning);
    }
}

fn luminance(color: Rgba) -> f32 {
    0.2126 * srgb_to_linear(color.r)
        + 0.7152 * srgb_to_linear(color.g)
        + 0.0722 * srgb_to_linear(color.b)
}

fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn dark_on_light(palette: &Palette) -> bool {
    luminance(palette.text) < luminance(palette.bg_panel)
}

fn ink_turn(from: &Palette, to: &Palette, length: f32, turning: bool) -> Option<(f32, f32)> {
    if length <= 0.0 {
        return None;
    }

    let span = INK_SPAN
        .max(length * INK_SLOW_SHARE)
        .min(length * INK_SHARE);
    if turning {
        return Some((0.0, span));
    }
    if dark_on_light(from) == dark_on_light(to) {
        return None;
    }

    let edge = |g: f32| {
        let ground = mix(from.bg_panel, to.bg_panel, g);
        contrast(from.text, ground) - contrast(to.text, ground)
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if edge(mid) > 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }

    let centre = unsmooth((lo + hi) / 2.0) * length;
    Some(((centre - span / 2.0).clamp(0.0, length - span), span))
}

static BASE_TINT: LazyLock<RwLock<Tint>> =
    LazyLock::new(|| RwLock::new(Tint::settled(Palette::default())));

fn base_tint() -> Tint {
    *BASE_TINT.read().unwrap()
}

pub const THEME_EASE_MAX_MS: u32 = 5000;

pub const THEME_EASE_DEFAULT: Duration = Duration::from_millis((EASE_SECS * 1000.0) as u64);

static THEME_EASE: RwLock<Duration> = RwLock::new(THEME_EASE_DEFAULT);

pub fn set_theme_ease(ms: Option<u32>) {
    let ease = match ms {
        Some(ms) => Duration::from_millis(u64::from(ms.min(THEME_EASE_MAX_MS))),
        None => THEME_EASE_DEFAULT,
    };
    *THEME_EASE.write().unwrap() = ease;
}

pub fn theme_ease() -> Duration {
    *THEME_EASE.read().unwrap()
}

// rox-core owns Reduce Motion and mirrors it here, since this crate sits below it.
static STILL: AtomicBool = AtomicBool::new(false);

pub fn set_still(still: bool) {
    STILL.store(still, Ordering::Relaxed);
    gpui_component::set_still(still);
}

fn tint_ease() -> Duration {
    ease_for(STILL.load(Ordering::Relaxed))
}

fn ease_for(still: bool) -> Duration {
    if still {
        Duration::ZERO
    } else {
        Duration::from_secs_f32(EASE_SECS)
    }
}

static BASE: LazyLock<RwLock<Base>> = LazyLock::new(|| {
    RwLock::new(Base {
        dark: Palette::default(),
        light: Palette::light(),
        mode: Mode::Dark,
        art_theming: false,
        art_tint: ArtTint::Palette,
        keep_theme: false,
        surface_opacity: 1.0,
        backdrop_strength: 1.0,
        backdrop_all_windows: true,
        window_background: WindowBackground::Solid,
        font_size: FONT_SIZE_DEFAULT,
    })
});

static TINTS: LazyLock<RwLock<HashMap<EntityId, Tint>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

static FOCUSED: LazyLock<RwLock<Option<EntityId>>> = LazyLock::new(|| RwLock::new(None));

pub fn focused_player() -> Option<EntityId> {
    *FOCUSED.read().unwrap()
}

thread_local! {
    static TINT_STACK: RefCell<Vec<Tint>> = const { RefCell::new(Vec::new()) };
}

fn active_role(pick: impl Fn(&Palette) -> Rgba) -> Rgba {
    TINT_STACK.with(|stack| match stack.borrow().last() {
        Some(tint) => tint.role(&pick),
        None => base_tint().role(&pick),
    })
}

pub fn eased() -> Palette {
    let palette = TINT_STACK.with(|stack| match stack.borrow().last() {
        Some(tint) => tint.snapshot(),
        None => base_tint().snapshot(),
    });
    trace::app_palette(contrasted_palette(palette))
}

fn base_surface_opacity() -> f32 {
    BASE.read().unwrap().surface_opacity
}

/// What a window shows behind the backdrop and every surface.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum WindowBackground {
    /// The theme's own color.
    #[default]
    Solid,
    /// The desktop.
    Clear,
    /// The desktop, blurred by the system where it can.
    Frosted,
}

pub fn window_background() -> WindowBackground {
    BASE.read().unwrap().window_background
}

pub fn set_window_background(background: WindowBackground, cx: &mut App) {
    BASE.write().unwrap().window_background = background;
    cx.refresh_windows();
}

/// What the system puts behind a window. A child window shows the desktop only while All Windows
/// lets its surfaces go see-through.
pub fn window_appearance(workspace: bool) -> WindowBackgroundAppearance {
    let base = BASE.read().unwrap();
    appearance_of(base.window_background, workspace, base.backdrop_all_windows)
}

fn appearance_of(
    background: WindowBackground,
    workspace: bool,
    all_windows: bool,
) -> WindowBackgroundAppearance {
    if !workspace && !all_windows {
        return WindowBackgroundAppearance::Opaque;
    }

    match background {
        WindowBackground::Solid => WindowBackgroundAppearance::Opaque,
        WindowBackground::Clear => WindowBackgroundAppearance::Transparent,
        WindowBackground::Frosted => WindowBackgroundAppearance::Blurred,
    }
}

/// Whether the window being drawn has the desktop behind it.
pub fn shows_desktop() -> bool {
    let workspace = BACKDROPPED.with(std::cell::Cell::get);
    window_appearance(workspace) != WindowBackgroundAppearance::Opaque
}

pub fn backdrop_floor() -> Rgba {
    Rgba {
        a: if shows_desktop() { 0.0 } else { 1.0 },
        ..trace::app_role("bg_elevated", active_role(|p| p.bg_elevated))
    }
}

pub fn backdrop_wash() -> Rgba {
    Rgba {
        a: 1.0 - BASE.read().unwrap().backdrop_strength,
        ..trace::app_role("bg_elevated", active_role(|p| p.bg_elevated))
    }
}

pub fn tone_good() -> Rgba {
    tone(0x4ade80, 0x15803d)
}

pub fn tone_warn() -> Rgba {
    tone(0xfbbf24, 0xb45309)
}

pub fn tone_bad() -> Rgba {
    tone(0xf87171, 0xb91c1c)
}

/// The bright amber measures 1.35:1 on the stock light panel, the deep one 4.06:1.
fn tone(bright: u32, deep: u32) -> Rgba {
    let panel = TINT_STACK.with(|stack| match stack.borrow().last() {
        Some(tint) => tint.ink_paced(|p| p.bg_panel),
        None => base_tint().ink_paced(|p| p.bg_panel),
    });
    if reads_light(panel) {
        rgb(deep)
    } else {
        rgb(bright)
    }
}

fn retarget_all(tinted: Duration, untinted: Duration) {
    let base = *BASE.read().unwrap();
    let mut tints = TINTS.write().unwrap();
    for tint in tints.values_mut() {
        tint.retarget(&base, tinted);
    }
    BASE_TINT.write().unwrap().retarget(&base, untinted);
}

fn retarget_edit() {
    retarget_all(tint_ease(), Duration::ZERO);
}

pub fn set(palette: Palette, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        match base.mode {
            Mode::Dark => base.dark = palette,
            Mode::Light => base.light = palette,
        }
    }
    retarget_edit();
    drive(cx);
}

pub fn set_palettes(dark: Palette, light: Palette, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        base.dark = dark;
        base.light = light;
    }
    retarget_edit();
    drive(cx);
}

pub fn set_mode(mode: Mode, ease: Duration, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        if base.mode == mode {
            return;
        }
        base.mode = mode;
    }
    let ease = if cx.windows().is_empty() {
        Duration::ZERO
    } else {
        ease
    };
    retarget_all(ease, ease);
    drive(cx);
}

pub fn mode() -> Mode {
    BASE.read().unwrap().mode
}

pub fn theme_palette(mode: Mode) -> Palette {
    let base = BASE.read().unwrap();
    match mode {
        Mode::Dark => base.dark,
        Mode::Light => base.light,
    }
}

pub fn set_scalars(surface_opacity: f32, backdrop_strength: f32, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        base.surface_opacity = surface_opacity.clamp(0.0, 1.0);
        base.backdrop_strength = backdrop_strength.clamp(0.0, 1.0);
    }
    apply(cx);
}

pub fn backdrop_all_windows() -> bool {
    BASE.read().unwrap().backdrop_all_windows
}

pub fn set_backdrop_all_windows(on: bool, cx: &mut App) {
    BASE.write().unwrap().backdrop_all_windows = on;
    apply(cx);
}

pub const FONT_SIZE_MIN: f32 = 12.0;
pub const FONT_SIZE_MAX: f32 = 20.0;
pub const FONT_SIZE_DEFAULT: f32 = 16.0;

pub fn set_app_font_size(size: f32, cx: &mut App) {
    let size = if size.is_finite() {
        size.clamp(FONT_SIZE_MIN, FONT_SIZE_MAX)
    } else {
        FONT_SIZE_DEFAULT
    };
    {
        let mut base = BASE.write().unwrap();
        if base.font_size == size {
            return;
        }
        base.font_size = size;
    }
    apply(cx);
}

pub fn font_scale() -> f32 {
    BASE.read().unwrap().font_size / FONT_SIZE_DEFAULT
}

pub fn app_font_size() -> f32 {
    BASE.read().unwrap().font_size
}

/// The window rem over 16, so sizes derived here match the vendored table's.
pub fn row_scale() -> f32 {
    font_scale() * panel_rem_scale()
}

pub fn scaled_px(length: f32) -> gpui::Pixels {
    px(length * row_scale())
}

pub const PANEL_FONT_SCALE_MIN: f32 = 0.75;
pub const PANEL_FONT_SCALE_MAX: f32 = 1.5;

pub fn set_seed(player: EntityId, seed: Option<Seed>, cx: &mut App) {
    let base = *BASE.read().unwrap();
    {
        let mut tints = TINTS.write().unwrap();
        let tint = tints.entry(player).or_insert_with(base_tint);

        let unchanged = match (&tint.seed, &seed) {
            (None, None) => true,
            (Some(a), Some(b)) => a.same(b),
            _ => false,
        };
        if unchanged {
            return;
        }
        tint.seed = seed;

        if !base.art_theming {
            return;
        }
        tint.retarget(&base, tint_ease());
    }
    drive(cx);
}

pub fn set_art_theming(on: bool, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        if base.art_theming == on {
            return;
        }
        base.art_theming = on;
    }
    retarget_edit();
    drive(cx);
}

pub fn art_theming() -> bool {
    BASE.read().unwrap().art_theming
}

pub fn set_art_tint(tint: ArtTint, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        if base.art_tint == tint {
            return;
        }
        base.art_tint = tint;
    }
    retarget_edit();
    drive(cx);
}

pub fn art_tint() -> ArtTint {
    BASE.read().unwrap().art_tint
}

pub fn set_keep_theme(on: bool, cx: &mut App) {
    {
        let mut base = BASE.write().unwrap();
        if base.keep_theme == on {
            return;
        }
        base.keep_theme = on;
    }
    retarget_edit();
    drive(cx);
}

pub fn app_surface_opacity() -> f32 {
    BASE.read().unwrap().surface_opacity
}

pub fn app_backdrop_strength() -> f32 {
    BASE.read().unwrap().backdrop_strength
}

pub fn keep_theme() -> bool {
    BASE.read().unwrap().keep_theme
}

pub fn resolved() -> Palette {
    if let Some(tint) = TINT_STACK.with(|stack| stack.borrow().last().copied()) {
        return tint.target;
    }
    let tints = TINTS.read().unwrap();
    if let Some(tint) = FOCUSED
        .read()
        .unwrap()
        .and_then(|id| tints.get(&id).copied())
    {
        return tint.target;
    }
    *BASE.read().unwrap().active()
}

pub fn settled() -> Palette {
    let tint = TINT_STACK
        .with(|stack| stack.borrow().last().copied())
        .unwrap_or_else(base_tint);
    let mut palette = tint.target;

    SCOPES.with(|scopes| {
        let scopes = scopes.borrow();
        let Some(scope) = scopes.last() else {
            return;
        };

        for (name, color) in scope.colors.iter() {
            let color = match color {
                ScopeColor::Literal(color) => *color,
                ScopeColor::Reference(get) => get(&tint.target),
            };
            if let Some(role) = ROLES.iter().find(|role| role.name == *name) {
                (role.set)(&mut palette, color);
            }
        }
    });

    palette
}

pub fn surfaces_opaque() -> bool {
    effective_opacity() >= 1.0
}

pub fn window_tint(player: EntityId) -> Tint {
    match TINTS.read().unwrap().get(&player) {
        Some(tint) => *tint,
        None => base_tint(),
    }
}

pub fn seed(player: EntityId) -> Option<Seed> {
    TINTS
        .read()
        .unwrap()
        .get(&player)
        .and_then(|tint| tint.seed)
}

pub fn tinted<R>(tint: Tint, f: impl FnOnce() -> R) -> R {
    TINT_STACK.with(|stack| stack.borrow_mut().push(tint));
    struct Pop;
    impl Drop for Pop {
        fn drop(&mut self) {
            TINT_STACK.with(|stack| {
                stack.borrow_mut().pop();
            });
        }
    }
    let _pop = Pop;
    f()
}

pub fn note_focus(player: EntityId, active: bool, cx: &mut App) {
    if !active {
        return;
    }
    let changed = {
        let mut focused = FOCUSED.write().unwrap();
        if *focused == Some(player) {
            false
        } else {
            *focused = Some(player);
            true
        }
    };
    if changed {
        cx.defer(apply);
    }
}

pub fn forget(player: EntityId, cx: &mut App) {
    let removed = TINTS.write().unwrap().remove(&player).is_some();
    let unfocused = {
        let mut focused = FOCUSED.write().unwrap();
        if *focused == Some(player) {
            *focused = None;
            true
        } else {
            false
        }
    };
    if removed || unfocused {
        apply(cx);
    }
}

pub fn bg_menu_opaque() -> Rgba {
    trace::app_role("bg_menu", active_role(|p| p.bg_menu))
}

/// The ground Settings draws on, kept opaque for a panel that floats over a canvas. Controls
/// read against it, where on `bg_menu` they sit only a shade apart.
pub fn bg_elevated_opaque() -> Rgba {
    trace::app_role("bg_elevated", active_role(|p| p.bg_elevated))
}

pub fn bg_root_opaque() -> Rgba {
    trace::app_role("bg_root", active_role(|p| p.bg_root))
}

pub fn bg_control_hover_opaque() -> Rgba {
    trace::app_role("bg_control_hover", active_role(|p| p.bg_control_hover))
}

/// What high contrast changes. The user's own setting: no look or workspace has a say in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HighContrast {
    #[default]
    Off,
    /// Buttons, switches and sliders draw an edge.
    Controls,
    /// The theme's text, borders and accent stand further off its panels.
    Colors,
    Both,
}

impl HighContrast {
    pub fn controls(self) -> bool {
        matches!(self, HighContrast::Controls | HighContrast::Both)
    }

    pub fn colors(self) -> bool {
        matches!(self, HighContrast::Colors | HighContrast::Both)
    }
}

static HIGH_CONTRAST: AtomicU8 = AtomicU8::new(0);

pub fn high_contrast() -> HighContrast {
    match HIGH_CONTRAST.load(Ordering::Relaxed) {
        1 => HighContrast::Controls,
        2 => HighContrast::Colors,
        3 => HighContrast::Both,
        _ => HighContrast::Off,
    }
}

pub fn set_high_contrast(choice: HighContrast, cx: &mut App) {
    HIGH_CONTRAST.store(choice as u8, Ordering::Relaxed);
    apply(cx);
    cx.refresh_windows();
}

/// The line drawn around a control, none unless high contrast covers controls.
pub fn control_edge() -> Option<Rgba> {
    high_contrast()
        .controls()
        .then(|| alpha(text_muted(), CONTROL_EDGE))
}

const CONTROL_EDGE: u8 = 0xb0;

/// The contrast each role keeps with the panel under it, or for the ink on the accent with the
/// accent. The steps between them keep quiet text quieter than the rest.
fn contrast_floor(role: &str) -> Option<f32> {
    Some(match role {
        "text_bright" => 13.0,
        "text" => 11.0,
        "text_secondary" => 9.0,
        "text_dim" => 8.0,
        "text_muted" | "text_on_accent" => 7.0,
        "text_faint" => 5.5,
        "accent" | "accent_hover" | "highlight" => 4.5,
        "border" | "border_light" | "gridline" => 3.0,
        _ => return None,
    })
}

type Lift = (&'static str, [u32; 2]);

thread_local! {
    // Every colour on screen asks each frame, and the answer only moves while a theme eases.
    static LIFTED: RefCell<HashMap<Lift, Rgba>> = RefCell::new(HashMap::new());
}

const LIFTED_MAX: usize = 1024;

/// A role's colour as high contrast has it. Only what's drawn goes through here: a theme that's
/// read to be edited or exported stays as it was written.
fn contrasted(role: &'static str, color: Rgba) -> Rgba {
    // A colour that's fully clear is one a theme took out.
    if !high_contrast().colors() || color.a <= 0.0 {
        return color;
    }
    let Some(floor) = contrast_floor(role) else {
        return color;
    };

    let ground = match role {
        "text_on_accent" => accent(),
        _ => scope_color("bg_panel").unwrap_or_else(|| active_role(|p| p.bg_panel)),
    };
    let key = (role, [u32::from(color), u32::from(ground)]);
    if let Some(lifted) = LIFTED.with(|held| held.borrow().get(&key).copied()) {
        return lifted;
    }

    let lifted = lift(color, ground, floor);
    LIFTED.with(|held| {
        let mut held = held.borrow_mut();
        if held.len() >= LIFTED_MAX {
            held.clear();
        }
        held.insert(key, lifted);
    });
    lifted
}

/// The whole of a palette as high contrast has it, for what reads one at once.
fn contrasted_palette(plain: Palette) -> Palette {
    if !high_contrast().colors() {
        return plain;
    }

    let on = |role: &str, color: Rgba, ground: Rgba| match contrast_floor(role) {
        Some(floor) if color.a > 0.0 => lift(color, ground, floor),
        _ => color,
    };
    let accent = on("accent", plain.accent, plain.bg_panel);

    let mut palette = plain;
    for role in ROLES {
        let ground = match role.name {
            "text_on_accent" => accent,
            _ => plain.bg_panel,
        };
        (role.set)(&mut palette, on(role.name, (role.get)(&plain), ground));
    }
    palette
}

/// `color` moved toward white or black, whichever the ground is further from, only as far as it
/// takes to reach `floor` against it.
fn lift(color: Rgba, ground: Rgba, floor: f32) -> Rgba {
    let ground = Rgba { a: 1.0, ..ground };
    let shown = Rgba {
        a: 1.0,
        ..mix(ground, Rgba { a: 1.0, ..color }, color.a)
    };
    if contrast(shown, ground) >= floor {
        return color;
    }

    let (white, black) = (rgb(0xffffff), rgb(0x000000));
    let pole = match contrast(white, ground) >= contrast(black, ground) {
        true => white,
        false => black,
    };

    let (mut near, mut far) = (0.0f32, 1.0f32);
    for _ in 0..12 {
        let mid = (near + far) / 2.0;
        match contrast(mix(shown, pole, mid), ground) >= floor {
            true => far = mid,
            false => near = mid,
        }
    }
    mix(shown, pole, far)
}

// Ink lifts to text_bright as the surface clears, so a contrast against bright text needs this.
pub fn text_muted_opaque() -> Rgba {
    let color = scope_color("text_muted").unwrap_or_else(|| active_role(|p| p.text_muted));
    trace::role("text_muted", color)
}

pub const SHADOW_STRENGTH_MIN: f32 = 0.1;
pub const SHADOW_STRENGTH_MAX: f32 = 4.0;
pub const SHADOW_BLACK: &str = "black";

const SHADOW_OFFSET: f32 = 0.08;
const SHADOW_BLUR: f32 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShadowPick {
    Background,
    Black,
    Custom(Rgba),
}

// The panel's background with no surface fade: a text shadow needs it solid even on a clear panel.
pub fn bg_root_solid() -> Rgba {
    let color = scope_color("bg_root").unwrap_or_else(|| active_role(|p| p.bg_root));
    trace::role("bg_root", color)
}

const TINT_STRENGTH: f32 = 0.35;
const TINT_CAP: f32 = 0.045;

const CHROMATIC: f32 = 0.05;

const BORDER_TINT: f32 = 0.6;

const SURFACE_PULL: f32 = 0.6;
const SURFACE_CHROMA_DARK: f32 = 0.034;
const SURFACE_CHROMA_LIGHT: f32 = 0.022;
/// Covers below the first chroma move nothing, and from the second on the pull is full.
const SURFACE_COVER_CHROMA: (f32, f32) = (0.04, 0.14);

/// A cover under this chroma reads as grey, so the accent keeps the look's own hue.
const ACCENT_COVER_CHROMA: f32 = 0.06;
/// WCAG's floor for UI parts and large text, held against the panel and the raised surface.
const ACCENT_ON_GROUND: f32 = 3.0;
/// WCAG's floor for body text, held by the ink drawn on the accent.
const INK_ON_ACCENT: f32 = 4.5;
const ACCENT_STEP: f32 = 0.005;
const ACCENT_STEPS: usize = 160;

const LIGHT_COVER: f32 = 0.70;

const HIGHLIGHT_DARK_BAND: (f32, f32) = (0.60, 0.85);
const HIGHLIGHT_LIGHT_BAND: (f32, f32) = (0.30, 0.55);

impl Palette {
    pub fn light() -> Palette {
        Palette {
            accent: rgb(0xb07d00),
            accent_hover: rgb(0x976a00),
            highlight: rgb(0x1f1f1f),
            border: rgb(0xb3b3b3),
            border_light: rgb(0xa9a9a9),
            text_bright: rgb(0x1a1a1a),
            text_on_accent: rgb(0xfafafa),
            bg_root: rgb(0xededed),
            bg_panel: rgb(0xe7e7e7),
            bg_elevated: rgb(0xe3e3e3),
            bg_header: rgb(0xe3e3e3),
            bg_menubar: rgb(0xdbdbdb),
            bg_menu: rgb(0xd9d9d9),
            bg_control: rgb(0xd5d5d5),
            bg_menu_hover: rgb(0xd0d0d0),
            bg_control_active: rgb(0xcccccc),
            bg_control_hover: rgb(0xc5c5c5),
            bg_input: rgb(0xebebeb),
            bg_toolbar: rgb(0xe0e0e0),
            text: rgb(0x3f3f3f),
            text_secondary: rgb(0x5f5f5f),
            text_dim: rgb(0x656565),
            text_muted: rgb(0x7f7f7f),
            text_faint: rgb(0x8f8f8f),
            gridline: rgb(0x919191),
        }
    }

    fn mean_surface_lightness(&self) -> f32 {
        let (sum, count) = ROLES
            .iter()
            .filter(|role| role.group == "surfaces")
            .map(|role| rgba_to_oklch((role.get)(self)).0)
            .fold((0.0, 0), |(sum, count), lightness| {
                (sum + lightness, count + 1)
            });
        sum / count.max(1) as f32
    }

    pub fn inverse(&self) -> Palette {
        let dark = Palette::default();
        let light = Palette::light();
        let midpoint = (dark.mean_surface_lightness() + light.mean_surface_lightness()) / 2.0;
        let (near, far) = if self.mean_surface_lightness() <= midpoint {
            (&dark, &light)
        } else {
            (&light, &dark)
        };
        let mut out = *far;
        for role in ROLES {
            let color = (role.get)(self);
            let (self_l, self_c, self_h) = rgba_to_oklch(color);
            let (near_l, near_c, near_h) = rgba_to_oklch((role.get)(near));
            let (far_l, far_c, far_h) = rgba_to_oklch((role.get)(far));
            let lightness = (far_l + (self_l - near_l)).clamp(0.0, 1.0);
            let chroma = (far_c + (self_c - near_c)).max(0.0);
            let hue = far_h + (self_h - near_h);
            (role.set)(&mut out, oklch_to_rgba(lightness, chroma, hue, color.a));
        }
        out
    }
}

fn derive(base: &Base, seed: Option<Seed>) -> Palette {
    let Some(seed) = seed else {
        return *base.active();
    };
    let mode = if base.keep_theme {
        base.mode
    } else if seed.lightness > LIGHT_COVER {
        Mode::Light
    } else {
        Mode::Dark
    };
    let light = mode == Mode::Light;
    let ladder = match mode {
        Mode::Dark => base.dark,
        Mode::Light => base.light,
    };
    if base.art_tint == ArtTint::Surfaces {
        return match seed.primary {
            Some(primary) => turn_accent(lean_surfaces(&ladder, primary), &ladder, primary),
            None => ladder,
        };
    }
    let Some(primary) = seed.primary else {
        return ladder.map(|color| {
            let (lightness, chroma, hue) = rgba_to_oklch(color);
            if chroma > CHROMATIC {
                oklch_to_rgba(lightness, 0.0, hue, color.a)
            } else {
                color
            }
        });
    };
    let (_, seed_chroma, seed_hue) = rgba_to_oklch(primary);
    let mut derived = ladder.map(|color| {
        let (lightness, chroma, _) = rgba_to_oklch(color);
        let chroma = if chroma > CHROMATIC {
            chroma
        } else {
            (chroma + seed_chroma * TINT_STRENGTH).min(TINT_CAP)
        };
        oklch_to_rgba(lightness, chroma, seed_hue, color.a)
    });
    for (derived_border, ladder_border) in [
        (&mut derived.border, ladder.border),
        (&mut derived.border_light, ladder.border_light),
    ] {
        let (lightness, ..) = rgba_to_oklch(ladder_border);
        *derived_border = oklch_to_rgba(
            lightness,
            seed_chroma * BORDER_TINT,
            seed_hue,
            ladder_border.a,
        );
    }

    if let Some(secondary) = seed.secondary {
        let (lightness, chroma, hue) = rgba_to_oklch(secondary);
        let (lo, hi) = if light {
            HIGHLIGHT_LIGHT_BAND
        } else {
            HIGHLIGHT_DARK_BAND
        };
        derived.highlight = oklch_to_rgba(lightness.clamp(lo, hi), chroma, hue, ladder.highlight.a);
    }
    derived
}

/// Pulls each surface and border toward the cover's hue at a chroma a dark or a light surface
/// can carry, so a coloured cover clearly changes the room. The pull runs in OKLab, so a cover
/// across the wheel passes through grey on the way rather than spinning the look's hue round.
/// Lightness never moves, so the contrast stays the look's. A grey cover moves nothing.
fn lean_surfaces(ladder: &Palette, primary: Rgba) -> Palette {
    let (_, seed_chroma, seed_hue) = rgba_to_oklch(primary);
    let (low, high) = SURFACE_COVER_CHROMA;
    let t = ((seed_chroma - low) / (high - low)).clamp(0.0, 1.0);
    let pull = SURFACE_PULL * t * t * (3.0 - 2.0 * t);
    if pull <= 0.0 {
        return *ladder;
    }

    let mut leaned = *ladder;
    for role in ROLES {
        let leans = matches!(role.group, "surfaces" | "tints")
            || matches!(role.name, "border" | "border_light");
        if !leans {
            continue;
        }

        let color = (role.get)(ladder);
        let (lightness, chroma, hue) = rgba_to_oklch(color);
        let carried = if lightness < 0.6 {
            SURFACE_CHROMA_DARK
        } else {
            SURFACE_CHROMA_LIGHT
        };
        let target = chroma.max(carried);

        let (a, b) = (chroma * hue.cos(), chroma * hue.sin());
        let a = a + (target * seed_hue.cos() - a) * pull;
        let b = b + (target * seed_hue.sin() - b) * pull;
        (role.set)(
            &mut leaned,
            oklch_to_rgba(lightness, a.hypot(b), b.atan2(a), color.a),
        );
    }
    leaned
}

/// Gives the accent, its hover, the highlight and the ink on the accent the cover's hue. Each
/// keeps the look's lightness and chroma, and the accent and its hover leave that lightness only
/// as far as their contrast floors need, so a dark, pale or vivid cover still reads as an accent
/// on the look's surfaces. A near-grey cover leaves the look's own.
fn turn_accent(leaned: Palette, ladder: &Palette, primary: Rgba) -> Palette {
    let (_, cover_chroma, hue) = rgba_to_oklch(primary);
    if cover_chroma < ACCENT_COVER_CHROMA {
        return leaned;
    }

    let rehue = |color: Rgba| {
        let (lightness, chroma, _) = rgba_to_oklch(color);
        oklch_to_rgba(lightness, chroma, hue, color.a)
    };
    let mut turned = leaned;
    turned.text_on_accent = rehue(ladder.text_on_accent);
    turned.highlight = rehue(ladder.highlight);

    let grounds = [turned.bg_panel, turned.bg_elevated];
    let (accent_l, accent_c, _) = rgba_to_oklch(ladder.accent);
    turned.accent = legible_accent(
        oklch_to_rgba(accent_l, accent_c, hue, ladder.accent.a),
        &grounds,
        turned.text_on_accent,
    );

    // The hover sits as far from the accent as the look puts it, then meets the same floors.
    let (hover_l, hover_c, _) = rgba_to_oklch(ladder.accent_hover);
    let (settled_l, ..) = rgba_to_oklch(turned.accent);
    turned.accent_hover = legible_accent(
        oklch_to_rgba(
            settled_l + hover_l - accent_l,
            hover_c,
            hue,
            ladder.accent_hover.a,
        ),
        &grounds,
        turned.text_on_accent,
    );
    turned
}

/// The lightness nearest `color`'s that holds the accent at [`ACCENT_ON_GROUND`] against every
/// ground and the ink on it at [`INK_ON_ACCENT`]. When no lightness holds both, the one that
/// comes closest.
fn legible_accent(color: Rgba, grounds: &[Rgba], ink: Rgba) -> Rgba {
    let (lightness, chroma, hue) = rgba_to_oklch(color);
    let margin = |candidate: Rgba| {
        grounds
            .iter()
            .map(|&ground| contrast(candidate, ground) / ACCENT_ON_GROUND)
            .fold(contrast(candidate, ink) / INK_ON_ACCENT, f32::min)
    };

    let mut best = (margin(color), color);
    for step in 0..=ACCENT_STEPS {
        for sign in [1.0, -1.0] {
            let at = lightness + sign * step as f32 * ACCENT_STEP;
            if !(0.0..=1.0).contains(&at) {
                continue;
            }

            let candidate = oklch_to_rgba(at, chroma, hue, color.a);
            let held = margin(candidate);
            if held >= 1.0 {
                return candidate;
            }
            if held > best.0 {
                best = (held, candidate);
            }
        }
    }
    best.1
}

static PUMP: AtomicU64 = AtomicU64::new(0);

fn any_tint_easing() -> bool {
    base_tint().progress() < 1.0 || TINTS.read().unwrap().values().any(|t| t.progress() < 1.0)
}

fn drive(cx: &mut App) {
    apply(cx);
    let generation = PUMP.fetch_add(1, Ordering::Relaxed) + 1;
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            if PUMP.load(Ordering::Relaxed) != generation {
                return;
            }
            let settled = !any_tint_easing();
            if cx.update(apply).is_err() {
                return;
            }

            if settled {
                return;
            }
        }
    })
    .detach();
}

fn apply(cx: &mut App) {
    let base = *BASE.read().unwrap();

    TINTS
        .write()
        .unwrap()
        .retain(|_, tint| tint.seed.is_some() || tint.progress() < 1.0);
    let focused_tint = {
        let tints = TINTS.read().unwrap();
        FOCUSED
            .read()
            .unwrap()
            .and_then(|id| tints.get(&id).copied())
    };
    let tint = focused_tint.unwrap_or_else(base_tint);
    let palette = trace::app_palette(contrasted_palette(tint.snapshot()));
    let opacity = base.surface_opacity;

    let light = tint.stock_light();
    let mode = if light {
        ThemeMode::Light
    } else {
        ThemeMode::Dark
    };
    Theme::change(mode, None, cx);
    let theme = Theme::global_mut(cx);
    // `Theme::change` reset the font size and family, so reproject them.
    theme.font_size = px(base.font_size);
    theme.font_family = crate::fonts::family();
    theme.table_active = alpha(palette.accent, 0x26).into();
    theme.table_active_border = palette.accent.into();
    theme.list_active = alpha(palette.accent, 0x26).into();
    theme.list_active_border = palette.accent.into();

    theme.border = palette.border.into();
    theme.sidebar_border = palette.border.into();
    theme.title_bar_border = palette.border.into();
    theme.table_row_border = palette.border.into();
    theme.scrollbar_thumb = alpha(palette.text_faint, 0xe6).into();
    theme.scrollbar_thumb_hover = palette.text_faint.into();
    theme.input = match high_contrast().controls() {
        true => alpha(palette.text_muted, CONTROL_EDGE).into(),
        false => palette.border.into(),
    };
    theme.ring = palette.accent.into();

    let colors: &mut ThemeColor = theme;
    // gpui-component's `accent` is its highlight surface, not our brand accent.
    colors.popover = palette.bg_menu.into();
    colors.popover_foreground = palette.text.into();
    colors.foreground = palette.text.into();
    colors.accent = palette.bg_menu_hover.into();
    colors.accent_foreground = palette.text_bright.into();
    // The completion menu highlights matches with the stock `blue`.
    colors.blue = palette.accent.into();

    colors.tab_active_foreground = palette.text_bright.into();
    colors.primary = palette.accent.into();
    colors.primary_hover = palette.accent_hover.into();
    colors.primary_active = palette.accent_hover.into();
    colors.primary_foreground = palette.text_on_accent.into();
    colors.secondary_hover = scaled(palette.bg_control_hover, opacity).into();
    colors.secondary_active = scaled(palette.bg_control_active, opacity).into();
    colors.caret = palette.text.into();
    colors.muted = scaled(palette.bg_control, opacity).into();
    colors.link = palette.text.into();
    colors.link_hover = palette.text_bright.into();
    colors.link_active = palette.text.into();
    colors.tab_bar = scaled(palette.bg_panel, opacity).into();
    colors.tab_active = scaled(palette.bg_root, opacity).into();
    colors.secondary = scaled(palette.bg_panel, opacity).into();
    colors.table_hover = scaled(palette.bg_menu, opacity).into();

    let stripe = alpha(palette.bg_elevated, 0x80);
    colors.table_even = stripe.into();
    colors.table_head = stripe.into();

    let structural = if opacity < 1.0 { 0.0 } else { 1.0 };
    colors.background = scaled(palette.bg_root, structural).into();
    colors.table = scaled(palette.bg_root, structural).into();

    colors.tab_foreground = palette.text.into();
    colors.muted_foreground = palette.text_muted.into();
    colors.secondary_foreground = palette.text_bright.into();
    colors.table_head_foreground = palette.text_faint.into();
    let lift = 1.0 - opacity;
    for token in [
        &mut colors.tab_foreground,
        &mut colors.muted_foreground,
        &mut colors.secondary_foreground,
        &mut colors.table_head_foreground,
    ] {
        *token = mix((*token).into(), palette.text_bright, lift).into();
    }
    for window in cx.windows() {
        window.update(cx, |_, window, _| window.refresh()).ok();
    }
}

#[cfg(test)]
mod tests;
