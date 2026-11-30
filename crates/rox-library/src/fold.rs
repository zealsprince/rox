//! A copy of rox_i18n::fold, which this leaf crate can't depend on. Keep the two in agreement.

use std::sync::OnceLock;

pub fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    static NFD: OnceLock<icu_normalizer::DecomposingNormalizerBorrowed<'static>> = OnceLock::new();
    let nfd = NFD.get_or_init(icu_normalizer::DecomposingNormalizerBorrowed::new_nfd);

    let lowered = text.to_lowercase().replace('ß', "ss");
    nfd.normalize(&lowered)
        .chars()
        .filter(|c| {
            !icu_properties::CodePointMapData::<icu_properties::props::GeneralCategory>::new()
                .get(*c)
                .eq(&icu_properties::props::GeneralCategory::NonspacingMark)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::fold;

    #[test]
    fn accents_fold_to_their_base_letter() {
        assert_eq!(fold("Beyoncé"), "beyonce");
        assert_eq!(fold("Émilie Simon"), "emilie simon");
        assert_eq!(fold("Sigur Rós"), "sigur ros");
    }

    #[test]
    fn sharp_s_spells_itself_out() {
        assert_eq!(fold("Straße"), "strasse");
    }

    #[test]
    fn plain_ascii_is_only_lowercased() {
        assert_eq!(fold("Daft Punk"), "daft punk");
        assert_eq!(fold("R.E.M."), "r.e.m.");
    }

    #[test]
    fn folding_is_idempotent() {
        for s in ["Beyoncé", "Straße", "米津玄師", "ΟΔΥΣΣΕΥΣ"] {
            assert_eq!(fold(&fold(s)), fold(s));
        }
    }

    #[test]
    fn a_script_without_marks_is_left_alone() {
        assert_eq!(fold("米津玄師"), "米津玄師");
    }
}
