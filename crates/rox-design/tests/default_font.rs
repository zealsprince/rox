//! The app font's family as gpui-component's theme and gpui's own default see it. A process of its
//! own: the family it sets is gpui's default for every window, and a test drawing text beside it
//! would see it move.

use gpui::{TestAppContext, TextStyle};
use gpui_component::Theme;
use rox_design::{fonts, palette};

fn seen(cx: &mut TestAppContext) -> (String, String) {
    cx.update(|cx| {
        (
            Theme::global(cx).font_family.to_string(),
            TextStyle::default().font_family.to_string(),
        )
    })
}

#[gpui::test]
fn the_app_font_reaches_the_theme_and_gpuis_default(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        fonts::publish(cx);
    });
    assert_eq!(seen(cx), (fonts::SYSTEM.into(), fonts::SYSTEM.into()));

    cx.update(|cx| fonts::set_chosen(Some(fonts::INTER.into()), cx));
    assert_eq!(seen(cx), (fonts::INTER.into(), fonts::INTER.into()));

    // A theme switch rebuilds gpui-component's theme from its stock one.
    cx.update(|cx| palette::set_backdrop_all_windows(false, cx));
    assert_eq!(seen(cx).0, fonts::INTER);

    cx.update(|cx| fonts::set_chosen(Some("Noto Sans".into()), cx));
    assert_eq!(seen(cx), ("Noto Sans".into(), "Noto Sans".into()));

    cx.update(|cx| fonts::set_chosen(None, cx));
    assert_eq!(seen(cx), (fonts::SYSTEM.into(), fonts::SYSTEM.into()));
}
