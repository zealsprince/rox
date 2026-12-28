//! Which roles a drawn color came from, for the picker of design mode.
//!
//! While it's on, every role hands out its color a hair off, by an amount no other role shares.
//! Two roles set to the same color can then be told apart in what the window painted. Off, a
//! role read costs one flag check.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use gpui::{App, Hsla, Rgba};

use super::{Palette, ROLES};

/// Eight millionths of a channel per role: a tenth of a step of an 8-bit color at the most, and
/// many times what a trip through HSL and back rounds away.
const NUDGE_CELLS: i32 = 4;
const CELL: f32 = 2e-6;

/// The app's own reads are nudged past every panel role's.
const APP_OFFSET: usize = 32;
const _: () = assert!(ROLES.len() <= APP_OFFSET);

/// Easing colors land here with every frame, so the table has a ceiling.
const COLORS_MAX: usize = 1 << 16;

/// The roles behind a color, one bit each in the order of [`ROLES`]. A blend has more than one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// Read through the panel's own colors, so an override there changes them.
    pub panel: u32,
    /// Read straight from the app's colors, past any panel's.
    pub app: u32,
}

impl Sources {
    pub fn roles(mask: u32) -> impl Iterator<Item = usize> {
        (0..ROLES.len()).filter(move |ix| mask & (1 << ix) != 0)
    }

    fn with(self, other: Sources) -> Sources {
        Sources {
            panel: self.panel | other.panel,
            app: self.app | other.app,
        }
    }
}

type Key = [i32; 3];

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static COLORS: RefCell<HashMap<Key, Sources>> = RefCell::new(HashMap::new());
}

/// Starts or stops the trace and redraws every window in the colors that go with it.
pub fn trace(on: bool, cx: &mut App) {
    if ON.replace(on) == on {
        return;
    }

    COLORS.with_borrow_mut(HashMap::clear);
    cx.defer(super::apply);
}

fn key(color: Rgba) -> Key {
    [color.r, color.g, color.b].map(|channel| (channel / CELL).round() as i32)
}

fn note(color: Rgba, sources: Sources) {
    COLORS.with_borrow_mut(|colors| {
        if colors.len() >= COLORS_MAX {
            colors.clear();
        }
        colors.insert(key(color), sources);
    });
}

fn nudged(color: Rgba, by: usize) -> Rgba {
    let by = (by as i32 * NUDGE_CELLS) as f32 * CELL;
    let shift = |channel: f32| match channel > 0.5 {
        true => channel - by,
        false => channel + by,
    };

    Rgba {
        r: shift(color.r),
        g: shift(color.g),
        b: shift(color.b),
        a: color.a,
    }
}

pub(super) fn role(name: &'static str, color: Rgba) -> Rgba {
    if !ON.get() {
        return color;
    }
    let Some(ix) = ROLES.iter().position(|role| role.name == name) else {
        return color;
    };

    let color = nudged(color, ix + 1);
    note(
        color,
        Sources {
            panel: 1 << ix,
            app: 0,
        },
    );
    color
}

/// A role read past the panel's own colors.
pub(super) fn app_role(name: &'static str, color: Rgba) -> Rgba {
    if !ON.get() {
        return color;
    }
    let Some(ix) = ROLES.iter().position(|role| role.name == name) else {
        return color;
    };

    let color = nudged(color, APP_OFFSET + ix);
    note(
        color,
        Sources {
            panel: 0,
            app: 1 << ix,
        },
    );
    color
}

pub(super) fn app_palette(mut palette: Palette) -> Palette {
    if ON.get() {
        for role in ROLES {
            let color = app_role(role.name, (role.get)(&palette));
            (role.set)(&mut palette, color);
        }
    }
    palette
}

pub(super) fn mixed(a: Rgba, b: Rgba, t: f32, out: Rgba) -> Rgba {
    if !ON.get() || t <= 0.0 || t >= 1.0 {
        return out;
    }

    let sources = COLORS.with_borrow(|colors| {
        [a, b]
            .into_iter()
            .filter_map(|color| colors.get(&key(color)).copied())
            .reduce(Sources::with)
    });
    if let Some(sources) = sources {
        note(out, sources);
    }
    out
}

/// The roles a painted color came from, whatever its alpha. None for one no role had a part in.
pub fn sources(color: Hsla) -> Option<Sources> {
    let [r, g, b] = key(color.into());

    COLORS.with_borrow(|colors| {
        if let Some(found) = colors.get(&[r, g, b]) {
            return Some(*found);
        }

        // HSL and back can round a channel into the next cell.
        let near = [0, -1, 1];
        near.iter()
            .flat_map(|x| near.iter().map(move |y| (x, y)))
            .flat_map(|(x, y)| near.iter().map(move |z| [r + x, g + y, b + z]))
            .find_map(|key| colors.get(&key).copied())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{self, PanelTheme, alpha, mix, scoped, to_hex};

    fn tracing(f: impl FnOnce()) {
        ON.set(true);
        f();
        ON.set(false);
        COLORS.with_borrow_mut(HashMap::clear);
    }

    fn bit(name: &str) -> u32 {
        1 << ROLES.iter().position(|role| role.name == name).unwrap()
    }

    #[test]
    fn roles_that_share_a_color_are_told_apart() {
        let mut theme = PanelTheme::default();
        for role in ROLES {
            theme.set_color(role.name, Some(gpui::rgb(0x804020)));
        }
        let scope = theme.scope().unwrap();

        tracing(|| {
            scoped(&scope, || {
                let (text, border, menu) = (palette::text(), palette::border(), palette::bg_menu());
                assert_eq!(to_hex(text), "#804020", "the nudge never shows");

                for (color, name) in [(text, "text"), (border, "border"), (menu, "bg_menu")] {
                    let found = sources(alpha(color, 0x40).into()).unwrap();
                    assert_eq!(found.panel, bit(name), "{name}");
                    assert_eq!(found.app, 0);
                }
            });
        });
    }

    #[test]
    fn every_role_survives_the_trip_through_hsl() {
        for base in [0x000000, 0xffffff, 0x808080, 0x7f7f7f, 0xffb300, 0x123456] {
            tracing(|| {
                let drawn: Vec<Hsla> = ROLES
                    .iter()
                    .map(|each| role(each.name, gpui::rgb(base)).into())
                    .collect();
                let app: Vec<Hsla> = ROLES
                    .iter()
                    .map(|each| app_role(each.name, gpui::rgb(base)).into())
                    .collect();

                for (ix, (panel, app)) in drawn.iter().zip(&app).enumerate() {
                    let back = Hsla::from(Rgba::from(*panel));
                    assert_eq!(sources(back).unwrap().panel, 1 << ix, "{base:06x}");
                    assert_eq!(sources(*app).unwrap().app, 1 << ix, "{base:06x}");
                }
            });
        }
    }

    #[test]
    fn a_blend_names_both_its_roles() {
        tracing(|| {
            let (accent, ground) = (palette::accent(), palette::bg_panel());
            let found = sources(mix(accent, ground, 0.5).into()).unwrap();
            assert_eq!(found.panel, bit("accent") | bit("bg_panel"));

            assert_eq!(sources(gpui::rgb(0x00ff7f).into()), None);
        });
    }

    #[test]
    fn a_role_is_left_exact_while_nothing_traces() {
        let plain = gpui::rgb(0x336699);
        assert_eq!(role("text", plain), plain);
        assert_eq!(sources(plain.into()), None);
    }
}
