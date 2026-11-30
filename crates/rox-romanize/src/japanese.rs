use std::borrow::Cow;
use std::path::Path;

use lindera::dictionary::load_dictionary;
use lindera::mode::Mode;
use lindera::segmenter::Segmenter;

use crate::kana;

const READING: &str = "reading";

const PART_OF_SPEECH: &str = "part_of_speech";

const PARTICLE: &str = "助詞";

fn spoken(surface: &str) -> Option<&'static str> {
    Some(match surface {
        "は" | "ハ" => "wa",
        "へ" | "ヘ" => "e",
        "を" | "ヲ" => "o",
        _ => return None,
    })
}

fn joins_left(surface: &str) -> bool {
    let Some(c) = surface.chars().next() else {
        return true;
    };
    kana::binds_left(c)
        || matches!(c, '々' | 'ヽ' | 'ヾ' | 'ゝ' | 'ゞ')
        || !(kana::is_kana(c) || crate::han::is_han(c))
}

pub struct Japanese {
    segmenter: Segmenter,
}

impl Japanese {
    pub fn open() -> Result<Self, String> {
        Self::load(&crate::dictionary::IPADIC.path())
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let uri = path
            .to_str()
            .ok_or_else(|| format!("{} is not valid UTF-8", path.display()))?;

        let dictionary = load_dictionary(uri).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(Japanese {
            segmenter: Segmenter::new(Mode::Normal, dictionary, None),
        })
    }

    pub(crate) fn read(&self, text: &str, out: &mut String) -> bool {
        let Ok(tokens) = self.segmenter.segment(Cow::Borrowed(text)) else {
            return false;
        };
        let mut first = true;
        for mut token in tokens {
            let surface = token.surface.to_string();
            let particle = token
                .get(PART_OF_SPEECH)
                .is_some_and(|class| class == PARTICLE);

            let reading = match token.get(READING) {
                Some(reading) if reading != "*" && !reading.is_empty() => reading.to_string(),
                _ => surface.clone(),
            };
            if !first && !joins_left(&surface) {
                out.push(' ');
            }
            first = false;
            match particle.then(|| spoken(&surface)).flatten() {
                Some(said) => out.push_str(said),
                None => {
                    if !kana::romaji(&reading, out) {
                        return false;
                    }
                }
            }
        }
        true
    }
}
