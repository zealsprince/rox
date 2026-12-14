use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gpui::{App, Context, SharedString, prelude::*};
use rox_design::fonts;

use crate::search_picker::{PickRow, search_picker};

/// `default` names the unset row: what an unset choice draws in.
pub fn font_picker<P, A>(
    id: &'static str,
    current: Option<String>,
    default: SharedString,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, A>
where
    P: 'static,
    A: Fn(&mut P, Option<String>, &mut Context<P>) + 'static,
{
    let label = shown(current.as_deref(), &default);
    search_picker(
        id,
        families(default, cx),
        label,
        current.map(SharedString::from),
        rox_i18n::t!("picker-font-search"),
        rox_i18n::t!("picker-no-matches"),
        apply,
        cx,
    )
}

fn shown(current: Option<&str>, default: &SharedString) -> SharedString {
    match current {
        None => default.clone(),
        Some(fonts::SYSTEM) => rox_i18n::t!("picker-font-system"),
        Some(family) => SharedString::from(family.to_string()),
    }
}

static FONTS_REV: AtomicU64 = AtomicU64::new(0);

pub fn fonts_changed() {
    FONTS_REV.fetch_add(1, Ordering::Relaxed);
}

struct Families {
    rev: u64,
    locale: &'static str,
    default: SharedString,
    rows: Arc<Vec<PickRow>>,
}

fn families(default: SharedString, cx: &mut App) -> Arc<Vec<PickRow>> {
    static FONTS: Mutex<Vec<Families>> = Mutex::new(Vec::new());

    let rev = FONTS_REV.load(Ordering::Relaxed);
    let locale = rox_i18n::locale();
    let mut cache = FONTS.lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|held| held.rev == rev && held.locale == locale);
    if let Some(held) = cache.iter().find(|held| held.default == default) {
        return held.rows.clone();
    }

    // gpui lists its own dot-names (".SystemUIFont", ".ZedSans") among the families. The system
    // one gets a row of its own, and the rest only stand in for fonts that may not be installed.
    let mut names = cx.text_system().all_font_names();
    names.retain(|name| !name.starts_with('.'));
    names.sort();
    names.dedup();

    let mut rows = vec![
        PickRow {
            label: default.clone(),
            value: None,
            terms: Vec::new(),
            icon: None,
        },
        PickRow {
            label: rox_i18n::t!("picker-font-system"),
            value: Some(SharedString::new_static(fonts::SYSTEM)),
            terms: vec!["system".into(), "os".into(), "native".into()],
            icon: None,
        },
    ];
    rows.extend(names.into_iter().map(|name| {
        let name = SharedString::from(name);
        PickRow {
            label: name.clone(),
            value: Some(name),
            terms: Vec::new(),
            icon: None,
        }
    }));

    let rows = Arc::new(rows);
    cache.push(Families {
        rev,
        locale,
        default,
        rows: rows.clone(),
    });

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn the_os_font_is_a_row_of_its_own(cx: &mut gpui::TestAppContext) {
        let default = SharedString::from("Default (Inter)");
        let rows = cx.update(|cx| families(default.clone(), cx));

        assert_eq!(rows[0].value, None);
        assert_eq!(rows[0].label, default);
        assert_eq!(
            rows[1].value.as_ref().map(|v| v.as_ref()),
            Some(fonts::SYSTEM)
        );
        assert_eq!(rows[1].label, rox_i18n::t!("picker-font-system"));
        assert!(
            rows[2..]
                .iter()
                .all(|row| !row.label.starts_with('.') && row.value.is_some()),
            "gpui's dot-names stay out of the list"
        );
    }

    #[test]
    fn a_saved_choice_shows_as_its_family() {
        let default = SharedString::from("Default (Inter)");
        assert_eq!(shown(None, &default), default);
        assert_eq!(shown(Some("Noto Sans"), &default).as_ref(), "Noto Sans");
        assert_eq!(
            shown(Some(fonts::SYSTEM), &default),
            rox_i18n::t!("picker-font-system")
        );
    }
}
