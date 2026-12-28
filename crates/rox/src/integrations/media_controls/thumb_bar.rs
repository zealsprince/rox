//! Previous, play or pause, and next under the main window's preview in the Windows taskbar.

use gpui::{App, Image, ImageFormat, SharedString};
use rox_design::assets::{Assets, icons};

use super::MediaCommand;

#[cfg(target_os = "windows")]
mod shell;
#[cfg(target_os = "windows")]
pub(super) use shell::ThumbBar;

/// `THBN_CLICKED`: the high word of the `WM_COMMAND` a button sends, over the button's id.
const CLICKED: usize = 0x1800;

const PREVIOUS: u16 = 1;
const TOGGLE: u16 = 2;
const NEXT: u16 = 3;

/// The buttons, in the order they stand.
const IDS: [u16; 3] = [PREVIOUS, TOGGLE, NEXT];

/// What a `WM_COMMAND` asks for, when one of the buttons sent it.
fn command(wparam: usize) -> Option<MediaCommand> {
    if (wparam >> 16) & 0xffff != CLICKED {
        return None;
    }

    match (wparam & 0xffff) as u16 {
        PREVIOUS => Some(MediaCommand::Prev),
        TOGGLE => Some(MediaCommand::Toggle),
        NEXT => Some(MediaCommand::Next),
        _ => None,
    }
}

struct Face {
    icon: &'static str,
    tip: SharedString,
    enabled: bool,
}

/// How a button looks: `playing` is None with nothing loaded.
fn face(id: u16, playing: Option<bool>) -> Face {
    let (icon, tip) = match id {
        PREVIOUS => (icons::SKIP_BACK, rox_i18n::t!("keymap-previous-track")),
        NEXT => (icons::SKIP_FORWARD, rox_i18n::t!("keymap-next-track")),
        _ if playing == Some(true) => (icons::PAUSE, rox_i18n::t!("tray-pause")),
        _ => (icons::PLAY, rox_i18n::t!("tray-play")),
    };

    Face {
        icon,
        tip,
        enabled: playing.is_some(),
    }
}

/// White for a dark taskbar, near black for a light one.
fn ink(light_taskbar: bool) -> u8 {
    if light_taskbar { 0x1a } else { 0xff }
}

/// One of rox's own icons as `side` by `side` BGRA pixels in one gray, filled in: an outline
/// is too thin to read at 16 pixels.
fn pixels(icon: &str, side: u32, ink: u8, cx: &App) -> Option<Vec<u8>> {
    let file = Assets::get(icon)?;
    let svg = std::str::from_utf8(&file.data)
        .ok()?
        .replace(
            r#"width="24" height="24""#,
            &format!(r#"width="{side}" height="{side}""#),
        )
        .replace(r#"fill="none""#, r#"fill="currentColor""#);

    let image = Image::from_bytes(ImageFormat::Svg, svg.into_bytes())
        .to_image_data(cx.svg_renderer())
        .ok()?;
    let drawn = image.as_bytes(0)?;

    // CreateIcon reads this many bytes whatever the length is.
    if drawn.len() != (side * side * 4) as usize {
        return None;
    }

    Some(
        drawn
            .as_chunks()
            .0
            .iter()
            .flat_map(|&[_, _, _, alpha]| [ink, ink, ink, alpha])
            .collect(),
    )
}

/// A tooltip in the fixed field a button has for it, cut to leave the closing NUL.
fn tip_field(text: &str) -> [u16; 260] {
    let mut field = [0; 260];
    let mut at = 0;

    for letter in text.chars() {
        if at + letter.len_utf16() >= field.len() {
            break;
        }
        at += letter.encode_utf16(&mut field[at..]).len();
    }

    field
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_names_its_button_and_other_commands_pass_by() {
        let click = |id: u16| command(CLICKED << 16 | usize::from(id));

        assert!(matches!(click(PREVIOUS), Some(MediaCommand::Prev)));
        assert!(matches!(click(TOGGLE), Some(MediaCommand::Toggle)));
        assert!(matches!(click(NEXT), Some(MediaCommand::Next)));
        assert!(click(9).is_none());
        assert!(command(usize::from(TOGGLE)).is_none(), "a menu's command");
    }

    #[test]
    fn the_middle_button_follows_the_player_and_all_rest_with_nothing_loaded() {
        assert_eq!(face(TOGGLE, Some(true)).icon, icons::PAUSE);
        assert_eq!(face(TOGGLE, Some(false)).icon, icons::PLAY);
        assert_eq!(face(TOGGLE, None).icon, icons::PLAY);

        assert_ne!(face(TOGGLE, Some(true)).tip, face(TOGGLE, None).tip);

        assert!(IDS.iter().all(|&id| face(id, Some(false)).enabled));
        assert!(IDS.iter().all(|&id| !face(id, None).enabled));
    }

    #[gpui::test]
    fn every_icon_draws_at_every_size_in_the_ink_it_is_given(cx: &mut gpui::TestAppContext) {
        cx.update(|cx| {
            for icon in [
                icons::PLAY,
                icons::PAUSE,
                icons::SKIP_BACK,
                icons::SKIP_FORWARD,
            ] {
                for side in [16, 20, 24, 28, 32, 40, 48] {
                    let drawn = pixels(icon, side, ink(false), cx).expect(icon);
                    let (dots, _) = drawn.as_chunks::<4>();
                    let solid = dots.iter().filter(|p| p[3] == 0xff).count();

                    assert!(solid > (side * side / 10) as usize, "{icon} at {side}");
                    assert!(dots.iter().all(|p| p[..3] == [0xff; 3]));
                    assert_eq!(drawn[3], 0, "the corner is clear");
                }
            }
        });
    }

    #[test]
    fn a_long_tooltip_is_cut_between_letters() {
        let field = tip_field(&"\u{1d11e}".repeat(200));
        let end = field.iter().position(|&unit| unit == 0).unwrap();

        assert_eq!(end, 258);
        assert!(String::from_utf16(&field[..end]).is_ok());
    }
}
