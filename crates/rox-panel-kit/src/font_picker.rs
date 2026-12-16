use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use gpui::{App, Context, SharedString, prelude::*};
use rox_design::fonts;

use crate::search_picker::{PickRow, search_picker};

pub fn font_picker<P, A>(
    id: &'static str,
    current: Option<String>,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, A>
where
    P: 'static,
    A: Fn(&mut P, Option<String>, &mut Context<P>) + 'static,
{
    // The OS font saved by name is what Default draws, so it shows as Default.
    let current = current.filter(|family| family != fonts::SYSTEM);
    let label = shown(current.as_deref());
    search_picker(
        id,
        families(cx),
        label,
        current.map(SharedString::from),
        rox_i18n::t!("picker-font-search"),
        rox_i18n::t!("picker-no-matches"),
        apply,
        cx,
    )
}

fn shown(current: Option<&str>) -> SharedString {
    match current {
        None | Some(fonts::SYSTEM) => rox_i18n::t!("picker-font-default"),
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
    rows: Arc<Vec<PickRow>>,
}

fn families(cx: &mut App) -> Arc<Vec<PickRow>> {
    static FONTS: Mutex<Option<Families>> = Mutex::new(None);

    let rev = FONTS_REV.load(Ordering::Relaxed);
    let locale = rox_i18n::locale();
    let mut cache = FONTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(held) = cache.as_ref()
        && held.rev == rev
        && held.locale == locale
    {
        return held.rows.clone();
    }

    // gpui lists its own dot-names (".SystemUIFont", ".ZedSans") among the families. The system
    // one is what Default draws, and the rest only stand in for fonts that may not be installed.
    let mut names = cx.text_system().all_font_names();
    names.retain(|name| !name.starts_with('.'));
    names.sort();
    names.dedup();

    let mut rows = vec![PickRow {
        label: rox_i18n::t!("picker-font-default"),
        value: None,
        terms: vec!["system".into(), "os".into(), "native".into()],
        icon: None,
    }];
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
    *cache = Some(Families {
        rev,
        locale,
        rows: rows.clone(),
    });

    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[gpui::test]
    fn default_is_the_only_row_without_a_family(cx: &mut gpui::TestAppContext) {
        let rows = cx.update(families);

        assert_eq!(rows[0].value, None);
        assert_eq!(rows[0].label, rox_i18n::t!("picker-font-default"));
        assert!(
            rows[1..]
                .iter()
                .all(|row| !row.label.starts_with('.') && row.value.is_some()),
            "gpui's dot-names stay out of the list"
        );
    }

    #[test]
    fn a_saved_choice_shows_as_its_family() {
        let default = rox_i18n::t!("picker-font-default");
        assert_eq!(shown(None), default);
        assert_eq!(
            shown(Some(fonts::SYSTEM)),
            default,
            "the OS font saved by name"
        );
        assert_eq!(shown(Some("Inter")).as_ref(), "Inter");
        assert_eq!(shown(Some("Noto Sans")).as_ref(), "Noto Sans");
    }
}
