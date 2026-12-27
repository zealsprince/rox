//! The built-in catalog is the whole set a saved value can name. Never render user-supplied bytes
//! as a glyph: an [`OwnIcon`]'s path comes from the host, which hands over only icons the plugin
//! loader has already checked.

use std::sync::{Arc, OnceLock};

use gpui::{Context, Pixels, SharedString, prelude::*};

use rox_design::assets::icons;

use crate::search_picker::{PickRow, SearchPicker, picker};

pub fn icon_picker<P, A>(
    id: &'static str,
    current: &str,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, A>
where
    P: 'static,
    A: Fn(&mut P, SharedString, &mut Context<P>) + Clone + 'static,
{
    build(id, current, None, apply, cx)
}

/// An [`icon_picker`] that can also be set to no icon, which `apply` gets as an empty string.
pub fn icon_picker_or_none<P, A>(
    id: &'static str,
    current: &str,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, A>
where
    P: 'static,
    A: Fn(&mut P, SharedString, &mut Context<P>) + Clone + 'static,
{
    let none = OwnIcon {
        label: rox_i18n::t!("picker-icon-none"),
        value: SharedString::default(),
        path: icons::BAN.into(),
    };
    build(id, current, Some(none), apply, cx)
}

/// A choice offered above the catalog for an icon the host already holds as an asset, such as
/// a running plugin's own. Its path comes from the host, never from `current`, so a saved value
/// still can't name a glyph outside the catalog.
#[derive(Clone)]
pub struct OwnIcon {
    pub label: SharedString,
    /// What `apply` receives and `current` matches against, a token rather than a path.
    pub value: SharedString,
    pub path: SharedString,
}

/// A narrow picker that shows the glyph alone, with `own` as its first row.
pub fn compact_icon_picker<P, A>(
    id: &'static str,
    current: &str,
    own: Option<OwnIcon>,
    width: Pixels,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, A>
where
    P: 'static,
    A: Fn(&mut P, SharedString, &mut Context<P>) + Clone + 'static,
{
    build(id, current, own, apply, cx)
        .label(SharedString::default())
        .width(width)
}

fn build<P, A>(
    id: &'static str,
    current: &str,
    own: Option<OwnIcon>,
    apply: A,
    cx: &mut Context<P>,
) -> SearchPicker
where
    P: 'static,
    A: Fn(&mut P, SharedString, &mut Context<P>) + Clone + 'static,
{
    let (rows, current, glyph) = offered(current, own);

    let label = rows
        .iter()
        .find(|row| row.value == current)
        .map(|row| row.label.clone())
        .unwrap_or_else(|| rox_i18n::t!("picker-icon-none"));

    picker(
        id,
        rows,
        label,
        current,
        rox_i18n::t!("picker-icon-search"),
        rox_i18n::t!("picker-no-matches"),
        move |this, value, cx| {
            if let Some(value) = value {
                apply(this, value.into(), cx);
            }
        },
        cx,
    )
    .glyph(glyph)
}

/// The rows, and the value and glyph `current` resolves to. A value that's neither a catalog
/// path nor `own`'s token resolves to nothing.
fn offered(
    current: &str,
    own: Option<OwnIcon>,
) -> (
    Arc<Vec<PickRow>>,
    Option<SharedString>,
    Option<SharedString>,
) {
    let catalog = icons::CATALOG
        .iter()
        .find(|path| **path == current)
        .map(|path| SharedString::from(*path));
    let Some(own) = own else {
        return (rows(), catalog.clone(), catalog);
    };

    let mine = own.value == current;
    let mut offered = vec![PickRow {
        label: own.label,
        value: Some(own.value.clone()),
        terms: Vec::new(),
        icon: Some(own.path.clone()),
    }];
    offered.extend(rows().iter().cloned());

    match mine {
        true => (Arc::new(offered), Some(own.value), Some(own.path)),
        false => (Arc::new(offered), catalog.clone(), catalog),
    }
}

fn rows() -> Arc<Vec<PickRow>> {
    static ROWS: OnceLock<Arc<Vec<PickRow>>> = OnceLock::new();

    ROWS.get_or_init(|| Arc::new(icons::CATALOG.iter().copied().map(row).collect()))
        .clone()
}

fn row(path: &'static str) -> PickRow {
    let file = path.rsplit('/').next().unwrap_or(path);
    let stem = file.strip_suffix(".svg").unwrap_or(file);

    let mut terms: Vec<SharedString> = vec![stem.to_lowercase().into()];
    terms.extend(
        stem.split('-')
            .filter(|word| *word != stem)
            .map(|word| SharedString::from(word.to_lowercase())),
    );

    PickRow {
        label: stem.replace('-', " ").into(),
        value: Some(path.into()),
        terms,
        icon: Some(path.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_for(rows: &[PickRow], path: &'static str) -> PickRow {
        rows.iter()
            .find(|row| row.value == Some(SharedString::from(path)))
            .unwrap_or_else(|| panic!("{path} is in the catalog"))
            .clone()
    }

    #[test]
    fn every_catalog_icon_becomes_a_row() {
        assert_eq!(rows().len(), icons::CATALOG.len());
    }

    #[test]
    fn labels_are_readable() {
        let rows = rows();

        assert_eq!(row_for(&rows, icons::SKIP_BACK).label, "skip back");

        for row in rows.iter() {
            let label: &str = row.label.as_ref();
            assert!(!label.contains(".svg"), "{label} kept its extension");
            assert!(!label.contains('/'), "{label} kept its folder");
        }
    }

    fn own() -> OwnIcon {
        OwnIcon {
            label: "Tones's icon".into(),
            value: "plugin:tones".into(),
            path: "plugin-icons/tones-0123456789abcdef.svg".into(),
        }
    }

    #[test]
    fn an_own_icon_leads_the_catalog_and_resolves_by_its_token() {
        let (rows, current, glyph) = offered("plugin:tones", Some(own()));

        assert_eq!(rows.len(), icons::CATALOG.len() + 1);
        assert_eq!(rows[0].value, Some("plugin:tones".into()));
        assert_eq!(current, Some("plugin:tones".into()));
        assert_eq!(
            glyph,
            Some("plugin-icons/tones-0123456789abcdef.svg".into())
        );

        let (_, current, glyph) = offered(icons::SKIP_BACK, Some(own()));
        assert_eq!(current, Some(icons::SKIP_BACK.into()));
        assert_eq!(glyph, Some(icons::SKIP_BACK.into()));
    }

    #[test]
    fn a_saved_path_outside_the_catalog_draws_nothing() {
        let path = "plugin-icons/tones-0123456789abcdef.svg";
        assert_eq!(offered(path, Some(own())).2, None);
        assert_eq!(offered(path, None).2, None);
        assert_eq!(
            offered("plugin:tones", None).2,
            None,
            "no own icon, no token"
        );
    }

    #[test]
    fn terms_cover_each_word() {
        let back = row_for(&rows(), icons::SKIP_BACK);

        let terms: Vec<&str> = back.terms.iter().map(|term| term.as_ref()).collect();
        assert!(terms.contains(&"skip"), "{terms:?} lost the first word");
        assert!(terms.contains(&"back"), "{terms:?} lost the second word");
    }

    #[test]
    fn values_round_trip_to_catalog_paths() {
        for row in rows().iter() {
            let value: &str = row
                .value
                .as_ref()
                .expect("every icon row sets a value")
                .as_ref();

            assert!(
                icons::CATALOG.contains(&value),
                "{value} is not a catalog path"
            );
        }
    }
}
