use gpui::Rgba;
use rox_design::palette;

pub mod ramp;

pub use ramp::{Ramp, RampEase};

/// The slot layout every Milkdrop pass shares.
pub const SLOT_FADE: usize = 0;
pub const SLOT_HUE: usize = 1;
pub const SLOT_TINT: usize = 2;
pub const SLOT_MODE: usize = 3;
pub const SLOT_GROUND: usize = 4;
pub const SLOT_LIGHT: usize = 7;

/// The strip of colours a ramp mode paints with, bound beside the frame.
pub const RAMP_ASSET: &str = "ramp";

/// Mirrors rox-core's on-disk `MilkdropColor` one for one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GradeMode {
    Preset,
    #[default]
    Theme,
    Palette,
    Cover,
}

impl GradeMode {
    pub fn ramps(self) -> bool {
        matches!(self, GradeMode::Palette | GradeMode::Cover)
    }
}

/// A dark theme's ground keeps its colour but no more light or chroma than this, so a glow
/// still reads against it.
const DARK_GROUND: (f32, f32) = (0.25, 0.06);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grade {
    pub mode: GradeMode,
    pub light: bool,
    pub ground: [f32; 3],
}

impl Grade {
    /// A ramp mode with no ramp to read grades as Theme: the frame's own colours on the ground.
    pub fn new(mode: GradeMode, bg: Rgba, ramped: bool) -> Grade {
        let light = is_light(bg);
        let ground = if light {
            bg
        } else {
            let (l, c, h) = palette::rgba_to_oklch(bg);
            palette::oklch_to_rgba(l.min(DARK_GROUND.0), c.min(DARK_GROUND.1), h, 1.0)
        };

        Grade {
            mode: if mode.ramps() && !ramped {
                GradeMode::Theme
            } else {
                mode
            },
            light,
            ground: linear(ground),
        }
    }

    pub fn from_scope(mode: GradeMode, ramped: bool) -> Grade {
        Grade::new(mode, palette::bg_root_opaque(), ramped)
    }

    pub fn tints(&self) -> bool {
        !self.mode.ramps()
    }

    pub fn write(&self, signals: &mut [f32; 16]) {
        signals[SLOT_MODE] = match self.mode {
            GradeMode::Preset => 0.0,
            GradeMode::Theme => 1.0,
            GradeMode::Palette => 2.0,
            GradeMode::Cover => 3.0,
        };
        signals[SLOT_GROUND..SLOT_GROUND + 3].copy_from_slice(&self.ground);
        signals[SLOT_LIGHT] = if self.light { 1.0 } else { 0.0 };
    }
}

pub fn is_light(bg: Rgba) -> bool {
    palette::rgba_to_oklch(bg).0 > 0.5
}

fn linear(color: Rgba) -> [f32; 3] {
    let channel = |c: f32| {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    [channel(color.r), channel(color.g), channel(color.b)]
}

pub fn wgsl(body: &str) -> String {
    format!("{WGSL}\n{body}")
}

pub const WGSL: &str = "
fn linear_to_oklab(rgb: vec3<f32>) -> vec3<f32> {
    let l = dot(rgb, vec3<f32>(0.4122214708, 0.5363325363, 0.0514459929));
    let m = dot(rgb, vec3<f32>(0.2119034982, 0.6806995451, 0.1073969566));
    let s = dot(rgb, vec3<f32>(0.0883024619, 0.2817188376, 0.6299787005));
    let root = pow(max(vec3<f32>(l, m, s), vec3<f32>(0.0)), vec3<f32>(1.0 / 3.0));
    return vec3<f32>(
        dot(root, vec3<f32>(0.2104542553, 0.7936177850, -0.0040720468)),
        dot(root, vec3<f32>(1.9779984951, -2.4285922050, 0.4505937099)),
        dot(root, vec3<f32>(0.0259040371, 0.7827717662, -0.8086757660)),
    );
}

fn oklab_to_linear(lab: vec3<f32>) -> vec3<f32> {
    let l = lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z;
    let m = lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z;
    let s = lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z;
    let cubed = vec3<f32>(l * l * l, m * m * m, s * s * s);
    return vec3<f32>(
        dot(cubed, vec3<f32>(4.0767416621, -3.3077115913, 0.2309699292)),
        dot(cubed, vec3<f32>(-1.2684380046, 2.6097574011, -0.3413193965)),
        dot(cubed, vec3<f32>(-0.0041960863, -0.7034186147, 1.7076147010)),
    );
}

fn in_gamut(rgb: vec3<f32>) -> bool {
    return all(rgb >= vec3<f32>(-0.0001)) && all(rgb <= vec3<f32>(1.0001));
}

fn fit_gamut(lab: vec3<f32>) -> vec3<f32> {
    var out = oklab_to_linear(lab);
    if (!in_gamut(out)) {
        let chroma = length(lab.yz);
        let direction = select(vec2<f32>(0.0, 0.0), lab.yz / max(chroma, 0.0001), chroma > 0.0001);
        var lo = 0.0;
        var hi = chroma;
        for (var i = 0; i < 5; i++) {
            let mid = (lo + hi) * 0.5;
            if (in_gamut(oklab_to_linear(vec3<f32>(lab.x, direction * mid)))) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        out = oklab_to_linear(vec3<f32>(lab.x, direction * lo));
    }
    return clamp(out, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn turn_hue(rgb: vec3<f32>, hue: f32, amount: f32) -> vec3<f32> {
    if (amount <= 0.0) {
        return rgb;
    }
    let lab = linear_to_oklab(rgb);
    let chroma = length(lab.yz);
    if (chroma <= 0.0001) {
        return rgb;
    }
    let start = atan2(lab.z, lab.y);
    // The short way around: fold the difference into a half turn either
    // side, so a red frame against a magenta cover goes the near way and
    // not the long way through green.
    let turned = start + fold_hue(hue - start) * amount;
    return fit_gamut(vec3<f32>(lab.x, vec2<f32>(cos(turned), sin(turned)) * chroma));
}

// The nearest way round the hue circle, in the range of a half turn
// either side.
fn fold_hue(apart: f32) -> f32 {
    return apart - 6.28318530718 * round(apart / 6.28318530718);
}

// Where the frame's hue circle starts along the ramp: Oklab's red, so a
// preset's reds take the ramp's first colours and the cyans opposite take
// its last.
const RAMP_ORIGIN: f32 = 0.5;

// Up to the knee a pixel darkens its stop toward black; past it the stop
// climbs toward white, and the gamut fit pales it on the way.
const RAMP_KNEE: f32 = 0.6;
const RAMP_TOP: f32 = 0.7;

// Row 0 is the colour strip, with how far a coloured pixel reads it in its
// alpha; row 1 is the grey strip.
fn ramp_at(at: f32, row: u32) -> vec4<f32> {
    let width = textureDimensions(ramp).x;
    let x = min(u32(clamp(at, 0.0, 1.0) * f32(width)), width - 1u);
    return textureLoad(ramp, vec2<u32>(x, row), 0);
}

// A straight Oklab blend greys out between two hues, so the chroma is
// blended on its own and put back.
fn mix_lab(a: vec3<f32>, b: vec3<f32>, t: f32) -> vec3<f32> {
    let lab = mix(a, b, t);
    let chroma = mix(length(a.yz), length(b.yz), t);
    let now = length(lab.yz);
    if (now <= 0.0001) {
        return lab;
    }
    return vec3<f32>(lab.x, lab.yz * (chroma / now));
}

// A coloured pixel takes the colour stop its hue lands on, a grey one the
// grey stop its lightness does. Its own lightness then sets how far from
// black its stop is drawn.
fn recolour(rgb: vec3<f32>) -> vec3<f32> {
    let lab = linear_to_oklab(rgb);
    let chroma = length(lab.yz);
    // atan2 of two zeros isn't defined everywhere, and a grey has no hue.
    let turn = select(0.0, fract((atan2(lab.z, lab.y) - RAMP_ORIGIN) / 6.28318530718), chroma > 0.0001);

    // The circle walks the ramp out and back. Read straight through, its
    // ends would meet at the origin and split a preset's reds along a seam.
    let around = 1.0 - abs(2.0 * turn - 1.0);

    // With no colours to paint with, a coloured pixel reads the greys too.
    let grey = linear_to_oklab(ramp_at(lab.x, 1u).rgb);
    let hued = ramp_at(around, 0u);
    let coloured = mix_lab(grey, linear_to_oklab(hued.rgb), hued.a);
    let stop = mix_lab(grey, coloured, smoothstep(0.02, 0.08, chroma));
    let t = clamp(lab.x, 0.0, 1.0);
    if (t < RAMP_KNEE) {
        return fit_gamut(stop * (t / RAMP_KNEE));
    }
    let top = vec3<f32>(mix(stop.x, 1.0, RAMP_TOP), stop.yz);
    return fit_gamut(mix(stop, top, (t - RAMP_KNEE) / (1.0 - RAMP_KNEE)));
}

// Ember's print: light on a light ground goes down as ink. What the light
// lacks of each channel is soaked out of the paper, with a little grey ink
// under it and more where the light runs white.
fn print(lit: vec3<f32>, paper: vec3<f32>) -> vec3<f32> {
    let peak = max(lit.r, max(lit.g, lit.b));
    let strength = pow(peak / (peak + 0.6), 0.7);
    let hue = lit / max(peak, 0.0001);
    let hot = smoothstep(0.6, 1.0, strength);
    let soak = (vec3<f32>(1.0) - hue) * strength * 2.6;
    let colourless = min(lit.r, min(lit.g, lit.b)) / max(peak, 0.0001);
    let neutral = 1.4 * colourless * colourless * strength * (1.0 - hot);
    let grey = strength * 0.12 + 1.6 * hot * hot + neutral;
    return paper * exp(-(soak + vec3<f32>(grey)));
}

// On a dark ground the light adds to it, the way a screen blend does, so
// black comes out as the ground and white stays white.
fn on_ground(lit: vec3<f32>) -> vec3<f32> {
    let ground = params.signals[1].xyz;
    let light = clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0));
    if (params.signals[1].w > 0.5) {
        return print(light, ground);
    }
    return vec3<f32>(1.0) - (vec3<f32>(1.0) - ground) * (vec3<f32>(1.0) - light);
}

// Slot 3 is the mode, 4-6 the ground, 7 the light flag; 1 and 2 are the
// album tint's hue and amount. A ramp mode reads its colours from `ramp`.
fn grade(rgb: vec3<f32>) -> vec3<f32> {
    let mode = params.signals[0].w;
    let lit = turn_hue(rgb, params.signals[0].y, clamp(params.signals[0].z, 0.0, 1.0));
    if (mode < 0.5) {
        return lit;
    }
    if (mode < 1.5) {
        return on_ground(lit);
    }
    return on_ground(recolour(lit));
}
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_grade_fills_its_own_slots_and_no_others() {
        let grade = Grade::new(GradeMode::Palette, gpui::rgb(0xededed), true);
        let mut signals = [0.5f32; 16];
        grade.write(&mut signals);
        assert_eq!(signals[SLOT_FADE], 0.5, "the fade is the caller's");
        assert_eq!(signals[SLOT_HUE], 0.5);
        assert_eq!(signals[SLOT_TINT], 0.5);
        assert_eq!(signals[SLOT_MODE], 2.0);
        assert_eq!(signals[SLOT_LIGHT], 1.0);
        assert!(signals[SLOT_GROUND] > 0.8 && signals[SLOT_GROUND] < 0.86);
        assert_eq!(signals[SLOT_GROUND], signals[SLOT_GROUND + 1]);
        for (slot, value) in signals.iter().enumerate().skip(SLOT_LIGHT + 1) {
            assert_eq!(*value, 0.5, "slot {slot} is the caller's");
        }
    }

    #[test]
    fn the_theme_mode_is_the_default_and_the_ramps_drop_the_tint() {
        assert_eq!(GradeMode::default(), GradeMode::Theme);
        let bg = gpui::rgb(0x121212);
        assert!(Grade::new(GradeMode::Theme, bg, false).tints());
        assert!(Grade::new(GradeMode::Preset, bg, false).tints());
        assert!(!Grade::new(GradeMode::Palette, bg, true).tints());
        assert!(!Grade::new(GradeMode::Cover, bg, true).tints());
    }

    #[test]
    fn a_ramp_mode_with_no_ramp_grades_as_theme() {
        let bg = gpui::rgb(0x121212);
        assert_eq!(
            Grade::new(GradeMode::Cover, bg, false).mode,
            GradeMode::Theme
        );
        assert_eq!(
            Grade::new(GradeMode::Palette, bg, false).mode,
            GradeMode::Theme
        );
        assert_eq!(
            Grade::new(GradeMode::Preset, bg, false).mode,
            GradeMode::Preset
        );
    }

    #[test]
    fn a_light_ground_is_the_background_and_a_dark_one_is_held_dark() {
        let paper = Grade::new(GradeMode::Theme, gpui::rgb(0xededed), false);
        assert!(paper.light);
        assert_eq!(paper.ground, linear(gpui::rgb(0xededed)));

        let shipped = Grade::new(GradeMode::Theme, gpui::rgb(0x121212), false);
        assert!(!shipped.light);
        for (got, want) in shipped.ground.iter().zip(linear(gpui::rgb(0x121212))) {
            assert!((got - want).abs() < 1e-3, "a dark enough ground is kept");
        }

        // A dark theme with a loud background keeps its hue on the ground, quieter.
        let (_, c, h) = palette::rgba_to_oklch(gpui::rgb(0x6a1b9a));
        let loud = Grade::new(GradeMode::Theme, gpui::rgb(0x6a1b9a), false);
        let back = Rgba {
            r: srgb(loud.ground[0]),
            g: srgb(loud.ground[1]),
            b: srgb(loud.ground[2]),
            a: 1.0,
        };
        let (gl, gc, gh) = palette::rgba_to_oklch(back);
        assert!(gl <= DARK_GROUND.0 + 1e-3, "{gl}");
        assert!(gc <= DARK_GROUND.1 + 1e-3 && gc < c, "{gc}");
        assert!((gh - h).abs() < 0.05, "{gh} against {h}");
    }

    fn srgb(c: f32) -> f32 {
        if c <= 0.0031308 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    }

    #[test]
    fn the_two_shipped_backgrounds_land_either_side_of_light() {
        assert!(!is_light(gpui::rgb(0x121212)));
        assert!(is_light(gpui::rgb(0xededed)));
    }
}
