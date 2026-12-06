pub use rox_genre::*;

pub fn has(s: &str, value: &str, fold: bool) -> bool {
    if value.is_empty() {
        return split(s).next().is_none();
    }
    let value = resolve(value);
    split(s).any(|part| crate::value_eq(&resolve(part), &value, fold))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[test]
    fn compound_separators_follow_the_setting() {
        let parts: Vec<&str> = split("Dubstep, Trap, Grime").collect();
        assert_eq!(parts, ["Dubstep", "Trap", "Grime"]);
        let parts: Vec<&str> = split("Drum & Bass / Neurofunk").collect();
        assert_eq!(parts, ["Drum & Bass", "Neurofunk"]);
        assert_eq!(canonical("Dubstep/Grime"), "Dubstep; Grime");

        set_split_compounds(false);
        let parts: Vec<&str> = split("Dubstep, Trap; Grime").collect();
        assert_eq!(parts, ["Dubstep, Trap", "Grime"], "only ';' splits now");
        assert!(has("Rock/Pop; Jazz", "Rock/Pop", false));
        set_split_compounds(true);

        assert!(has("Rock/Pop; Jazz", "Pop", false));
        assert!(!has("Rock/Pop; Jazz", "Rock/Pop", false));
    }

    #[test]
    fn aliases_route_matching_and_resolution() {
        set_aliases(HashMap::from([(
            "dnb-test".to_string(),
            "Drum & Bass Test".to_string(),
        )]));
        assert_eq!(resolve("DNB-Test"), "Drum & Bass Test");
        assert_eq!(resolve("House"), "House");
        assert!(has("Rock; dnb-test", "Drum & Bass Test", false));
        assert!(has("Rock; DNB-TEST", "drum & bass test", true));
        assert!(!has("Rock", "Drum & Bass Test", false));
        set_aliases(HashMap::new());
        assert_eq!(resolve("dnb-test"), "dnb-test");
    }

    #[test]
    fn has_matches_whole_values_only() {
        assert!(has("Rock; Shoegaze", "Rock", false));
        assert!(has("Rock; Shoegaze", "Shoegaze", false));
        assert!(!has("Rock; Shoegaze", "Rock; Shoegaze", false));
        assert!(!has("Progressive Rock", "Rock", false));
        assert!(has("", "", false));
        assert!(has(" ; ", "", false));
        assert!(!has("Rock", "", false));
        assert!(!has("rock; shoegaze", "Rock", false));
        assert!(has("rock; shoegaze", "Rock", true));
        assert!(!has("progressive rock", "Rock", true));
    }
}
