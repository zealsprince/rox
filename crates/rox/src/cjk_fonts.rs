//! cosmic-text takes a CJK fallback face only at the exact weight, and variable Noto Sans CJK
//! lists itself at 100. Measured: about 2.5ms per cell against 85µs for Latin.

use rox_library::projection::Projection;
use rox_romanize::CjkScripts;

pub fn library_scripts(projection: &Projection) -> CjkScripts {
    let mut scripts = CjkScripts::default();

    for table in [
        &projection.artists,
        &projection.album_artists,
        &projection.albums,
    ] {
        for name in &table.strings {
            scripts.add(name);
            if scripts.all() {
                return scripts;
            }
        }
    }

    for row in 0..projection.len() {
        if projection.is_dead(row as u32) {
            continue;
        }

        scripts.add(projection.title.get(row));
        if scripts.all() {
            break;
        }
    }

    scripts
}

/// cosmic-text 0.14: "ja" gets Japanese forms, "ja-JP" gets Simplified Chinese.
#[cfg(any(target_os = "linux", test))]
fn han_family(locale: &str) -> &'static str {
    match locale {
        "ja" => "Noto Sans CJK JP",
        "ko" => "Noto Sans CJK KR",
        "zh-HK" => "Noto Sans CJK HK",
        "zh-TW" => "Noto Sans CJK TC",
        _ => "Noto Sans CJK SC",
    }
}

#[cfg(any(target_os = "linux", test))]
fn families(scripts: CjkScripts, locale: &str) -> Vec<&'static str> {
    let mut families = Vec::new();

    if scripts.kana {
        families.push("Noto Sans CJK JP");
    }
    if scripts.hangul {
        families.push("Noto Sans CJK KR");
    }
    if scripts.han {
        families.push(han_family(locale));
    }

    families.sort_unstable();
    families.dedup();
    families
}

#[cfg(target_os = "linux")]
pub fn fallback_missing(scripts: CjkScripts) -> bool {
    use fontdb::{Database, Stretch, Style, Weight};

    if !scripts.any() {
        return false;
    }

    let locale = sys_locale::get_locale().unwrap_or_else(|| "en-US".to_owned());
    let wanted = families(scripts, &locale);

    let mut db = Database::new();
    db.load_system_fonts();

    let usable = |family: &str| {
        db.faces().any(|face| {
            face.weight == Weight::NORMAL
                && face.style == Style::Normal
                && face.stretch == Stretch::Normal
                && face.families.iter().any(|(name, _)| name == family)
        })
    };

    !wanted.iter().all(|family| usable(family))
}

#[cfg(not(target_os = "linux"))]
pub fn fallback_missing(_: CjkScripts) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_script_asks_for_its_own_family() {
        let scripts = CjkScripts::of("ドリーム 서울 東京");
        assert_eq!(
            families(scripts, "en-US"),
            ["Noto Sans CJK JP", "Noto Sans CJK KR", "Noto Sans CJK SC"]
        );
    }

    #[test]
    fn han_follows_the_locale_string_exactly() {
        let han = CjkScripts::of("東京");
        assert_eq!(families(han, "ja"), ["Noto Sans CJK JP"]);
        assert_eq!(families(han, "ja-JP"), ["Noto Sans CJK SC"]);
        assert_eq!(families(han, "zh-TW"), ["Noto Sans CJK TC"]);
    }

    #[test]
    fn a_latin_library_needs_nothing() {
        assert!(families(CjkScripts::of("Daft Punk"), "en-US").is_empty());
        assert!(!fallback_missing(CjkScripts::default()));
    }
}
