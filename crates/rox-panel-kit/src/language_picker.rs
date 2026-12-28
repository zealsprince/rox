use std::sync::Arc;

use gpui::{Context, SharedString, prelude::*};

use crate::search_picker::{PickAction, PickRow, search_picker};

/// `actions` go under the list.
pub fn language_picker<P, A>(
    id: &'static str,
    current: Option<String>,
    actions: Vec<PickAction>,
    apply: A,
    cx: &mut Context<P>,
) -> impl IntoElement + use<P, A>
where
    P: 'static,
    A: Fn(&mut P, Option<String>, &mut Context<P>) + 'static,
{
    let rows = rows();
    let current = current.map(SharedString::from);
    let label = shown(&rows, current.as_ref());

    search_picker(
        id,
        rows,
        label,
        current,
        rox_i18n::t!("settings-language-search"),
        rox_i18n::t!("picker-no-matches"),
        apply,
        cx,
    )
    .actions(actions)
}

/// A saved language this rox doesn't have says so, since the text falls back to English then.
fn shown(rows: &[PickRow], current: Option<&SharedString>) -> SharedString {
    rows.iter()
        .find(|row| row.value.as_ref() == current)
        .map(|row| row.label.clone())
        .unwrap_or_else(|| {
            let language = current.cloned().unwrap_or_default();
            rox_i18n::t!("settings-language-missing", language = language.as_ref())
        })
}

fn rows() -> Arc<Vec<PickRow>> {
    let system = PickRow {
        label: rox_i18n::t!("settings-language-system"),
        value: None,
        terms: Vec::new(),
        icon: None,
    };

    let languages = rox_i18n::languages().into_iter().map(|language| {
        let mut terms: Vec<SharedString> = language
            .aliases
            .iter()
            .map(|alias| (*alias).into())
            .collect();
        terms.push(language.id.to_lowercase().into());
        terms.push(rox_i18n::fold(&language.name).into());

        PickRow {
            label: match language.imported {
                true => rox_i18n::t!("settings-language-imported", name = language.name),
                false => language.name.into(),
            },
            value: Some(language.id.into()),
            terms,
            icon: None,
        }
    });

    Arc::new(std::iter::once(system).chain(languages).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_language_that_is_gone_is_named() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let rows = rows();

        assert_eq!(shown(&rows, None), rows[0].label);
        assert!(shown(&rows, Some(&"de".into())).contains("Deutsch"));
        assert_eq!(shown(&rows, Some(&"kw".into())), "kw (Not Available)");
    }
}
