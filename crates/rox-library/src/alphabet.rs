//! Which alphabet a tag's text is in, when nothing says and it isn't UTF-8.
//!
//! Old taggers wrote the bytes of the system they ran on. The same byte is `è` in France, `č` in
//! Prague and `и` in Moscow, so one word can't tell. A whole tag nearly always can, because each
//! language uses some letters far more than others. The guess is the reading that takes the fewest
//! bits to write down that way. It only shows text, and is never saved.

use std::borrow::Cow;

use encoding_rs::*;

/// How old systems stored a language, and its letters from the most used on.
/// `scripts/tag-alphabets.py` makes these rows from wordfreq's word lists, and says how.
type Language = (&'static Encoding, &'static str);

/// Written with ASCII letters and a few others.
#[rustfmt::skip]
const LATIN: [Language; 24] = [
    (WINDOWS_1252, "eainrtsoldumcgpkvhfbjyäzéwöðóxåæqíáøçúàèüãþêòýñõâôïëîûìùœß"), // The West
    (WINDOWS_1252, "eirasntoulcémpdvgfbhqxyèjzkêwçôâîàûïœ"), // French
    (WINDOWS_1252, "aeoirsnctdlumpbgvfóhjízáyqéxñkúw¡¿"), // Spanish
    (WINDOWS_1252, "aeorisntdcmlupvgbfhçãáqzjxíéóyêkõwúâôà"), // Portuguese
    (WINDOWS_1252, "iaeotrnsclmpdugvfbzhqàykwòjxèéìù"), // Italian
    (WINDOWS_1252, "enrtisahlgucodmbfkpwzväüöyjxqß"), // German
    (WINDOWS_1252, "aerntsildkogmvpäufböhåcyjxwzéq"), // Swedish
    (WINDOWS_1252, "aitenslkuoämrvphyjdögbcfwxz"), // Finnish
    (WINDOWS_1252, "erntsialdogkmvfubphæyøjcåwxzéq"), // Danish
    (WINDOWS_1252, "erntsialkodgmpvufbhjyøåcæwxzéq"), // Norwegian
    (WINDOWS_1252, "anristleugmkfðdhovjbáópyæöíþúécýwxz"), // Icelandic
    (WINDOWS_1252, "aeirstnoclumpdgbvfxóàhqjèíyòzéçkúwïüá"), // Catalan
    (WINDOWS_1252, "enaritosldgkmuhvcpbjwfzyxëéqï"), // Dutch
    (WINDOWS_1250, "oenatlisrvkdpumícházybjěřéčýšžůgfúxwňťóď"), // Czech
    (WINDOWS_1250, "oeanirtvslkdpmucházyjbíýčšéúžťgfľóôňxwäďĺŕ"), // Slovak
    (WINDOWS_1250, "aieonzrcwsytkpdmuljłbghąęóśżćfńźvx"), // Polish
    (WINDOWS_1250, "etalsnkriozámégdbvyhjupföcóőíüúűwx"), // Hungarian
    (WINDOWS_1250, "ieartnluocsmpădgvbţfzhşîâjxykwq"), // Romanian
    (WINDOWS_1250, "aioenrtsjluvkmpdzgbcčšhžćfđywx"), // Croatian
    (WINDOWS_1250, "aeoinrltsjvpkdmuzbgčhcšžfywx"), // Slovenian
    (WINDOWS_1254, "aeinrlıkmdtsyuobüşzghcğpçvöfjwâx"), // Turkish
    (WINDOWS_1257, "iastoenrukmlpdvgjėybšųžącįūčfzęhwx"), // Lithuanian
    (WINDOWS_1257, "aisetrunāmokldpvjīzēbgcšūņļfžhķģčywx"), // Latvian
    (WINDOWS_1257, "ainersoukltmdgbhpvjšfõžäcüzywöéqå"), // Estonian
];

/// Written with letters of their own.
#[rustfmt::skip]
const OTHER: [Language; 12] = [
    (WINDOWS_1251, "оаеинтрслвкпмдуяыьзгбйчхжюшцфщэёъ"), // Russian
    (KOI8_R, "оаеинтрслвкпмдуяыьзгбйчхжюшцфщэёъ"), // Russian
    (IBM866, "оаеинтрслвкпмдуяыьзгбйчхжюшцфщэёъ"), // Russian
    (WINDOWS_1251, "оаниіртвесклудпмзяьгбчйхюцжшїєфщы"), // Ukrainian
    (WINDOWS_1251, "аиеотнрсвлкпдмзяъбугчжцхшйщфюь"), // Bulgarian
    (WINDOWS_1251, "аиоетнрсвклпдмузбјгчшцжњфхќѓџљѕ"), // Macedonian
    (WINDOWS_1251, "аиоенртсувкмлпдјзгбцчшхњљжћфђџ"), // Serbian
    (WINDOWS_1253, "αεοιτνρσκπμλςυηάίγέδόήωχύθφβώξζψϊ"), // Greek
    (WINDOWS_1255, "יוהתרלמבשנאםעחדקפכסגטצןזךףץ"), // Hebrew
    (WINDOWS_1256, "اليموترنبةدعسهقفكحأجصشطخزضإثغئذىءظؤآ"), // Arabic
    (WINDOWS_1256, "ايرنمودهتبسلشکزفگخعقجپحآصطچغضذظثئكژأىءؤ"), // Persian
    (WINDOWS_874, "าเนรอกีิลมตยโ์ัซวบสดคูงแชปะหจุทฟไ่ฮ้พืใณ็ษฐธฤศญถภขฝฉฑฏฯำึ๊๋ฬ"), // Thai
];

/// Written with thousands, two bytes each.
struct Wide {
    encoding: &'static Encoding,
    /// The first bytes of the common ones, and how many bits one of them takes.
    common: (u8, u8),
    bits: f32,
    /// A few of the most used, which another encoding hardly ever makes of the same bytes.
    most_used: &'static str,
    kana: (u8, u8),
    signs: (u8, u8),
}

const fn wide(
    encoding: &'static Encoding,
    common: (u8, u8),
    bits: f32,
    most_used: &'static str,
) -> Wide {
    Wide {
        encoding,
        common,
        bits,
        most_used,
        kana: (0, 0),
        signs: (0xa1, 0xa3),
    }
}

const KANJI: &str = "人日大一愛心花恋夢夜空君風歌月海雨星夏春";
const HANGUL: &str = "이다의에는가을사고나리지하그너랑아한인기도내로어";
const HANZI: &str = "的一我你不是了爱人在有天心大来风花月上中国小生日好夜无情";
const OLD_HANZI: &str = "的一我你不是了愛人在有天心大來風花月上中國小生日好夜無情";

const WIDE: [Wide; 5] = [
    Wide {
        kana: (0x82, 0x83),
        signs: (0x81, 0x81),
        ..wide(SHIFT_JIS, (0x88, 0x97), 12.0, KANJI)
    },
    Wide {
        kana: (0xa4, 0xa5),
        ..wide(EUC_JP, (0xb0, 0xcf), 13.0, KANJI)
    },
    wide(EUC_KR, (0xb0, 0xc8), 11.0, HANGUL),
    wide(GBK, (0xb0, 0xd7), 12.0, HANZI),
    wide(BIG5, (0xa4, 0xc6), 12.5, OLD_HANZI),
];

// The costs below are in bits. They're set by trial, on the names of countries and languages in 40
// languages, stored as their old systems did, and on 1,800 texts of real tags, nearly all Western.
// A lower one for what is rarer reads more of the other alphabets right and more of the West wrong.

/// What a guess that isn't Western has to make up for by reading better: most files are Western,
/// and some of their names are in no language of the list.
const RARER_LATIN: f32 = 9.0;
const RARER: f32 = 10.0;

/// Signs most of these alphabets have in the same place.
const SIGNS: &str = "’‘“”„‹›–—…«»°·•©®™´¨†‡‰€±×÷µ\u{a0}";
/// Signs with a letter in their place in some: `£` is the Polish `Ł`, and `º` the Romanian `ş`.
const RARER_SIGNS: &str = "£¥¢§¶¬¦¼½¾¹²³ªº";
const SIGN: f32 = 7.0;
/// Something no such text would have.
const ODD: f32 = 14.0;
/// Bytes that are nothing in an encoding.
const BROKEN: f32 = 30.0;

/// How much better a text has to read in another encoding than in its tag's to be in that one.
const APART: f32 = 18.0;
/// The most a text that is UTF-8 can say against a language.
const VOTE: f32 = 14.0;
/// How many bytes of a long text are enough to tell.
const ENOUGH: usize = 400;
/// How many of a tag's texts are enough to tell. The rest take the encoding of the whole tag.
const TEXTS: usize = 64;

/// The encoding of each of a tag's texts that aren't UTF-8. `known` are its other ones, which tell
/// the language too: an edit writes UTF-8 beside what it leaves alone.
pub(crate) fn guess(texts: &[&[u8]], known: &[&str]) -> Vec<&'static Encoding> {
    if texts.is_empty() {
        return Vec::new();
    }

    let count = texts.len();
    let languages: Vec<(&'static Encoding, f32)> = languages().collect();
    let texts = texts.iter().take(TEXTS).map(|text| {
        let text = start(text);
        let read = |encoding: &'static Encoding| encoding.decode_without_bom_handling(text).0;
        costs(read, |_| text.into())
    });
    let texts: Vec<Vec<f32>> = texts.collect();
    let known: Vec<Vec<f32>> = known.iter().take(TEXTS).map(|text| votes(text)).collect();
    let whole = |language: &usize| {
        let bits = texts.iter().chain(&known).map(|text| text[*language]);
        bits.sum::<f32>() + languages[*language].1
    };
    let shared = (0..languages.len()).min_by(|a, b| whole(a).total_cmp(&whole(b)));

    let encoding = |text: &Vec<f32>| {
        let bits = |language: &usize| text[*language] + languages[*language].1;
        let own = (0..languages.len()).min_by(|a, b| bits(a).total_cmp(&bits(b)))?;
        let found = match bits(&own) + APART < bits(&shared?) {
            true => own,
            false => shared?,
        };
        Some(languages[found].0)
    };
    let encodings = texts.iter().map(encoding);
    let mut encodings: Vec<_> = encodings
        .map(|found| found.unwrap_or(WINDOWS_1252))
        .collect();
    encodings.resize(
        count,
        shared.map_or(WINDOWS_1252, |shared| languages[shared].0),
    );
    encodings
}

/// Each language's encoding, and what it has to make up for.
fn languages() -> impl Iterator<Item = (&'static Encoding, f32)> {
    let latin = LATIN
        .iter()
        .map(|&(encoding, _)| match encoding == WINDOWS_1252 {
            true => (encoding, 0.0),
            false => (encoding, RARER_LATIN),
        });
    let other = OTHER.iter().map(|&(encoding, _)| (encoding, RARER));
    let wide = WIDE.iter().map(|wide| (wide.encoding, RARER));
    latin.chain(other).chain(wide)
}

/// As much of a text as it takes to tell. What is ahead of its first letter that isn't ASCII says
/// little, and lyrics can have a lot of it.
fn start(text: &[u8]) -> &[u8] {
    let first = text.iter().position(|byte| !byte.is_ascii()).unwrap_or(0);
    let text = &text[first.saturating_sub(ENOUGH / 4)..];
    &text[..text.len().min(ENOUGH)]
}

/// How many more bits than its best language each one takes for a text that is UTF-8. Only the
/// letters count, and a language whose encoding can't hold them is out.
fn votes(text: &str) -> Vec<f32> {
    let letters = text.chars();
    let letters = letters.filter(|letter| letter.is_ascii() || letter.is_alphabetic());
    let text: String = letters.take(ENOUGH).collect();

    let bits = costs(|_| (&text).into(), |encoding| encoding.encode(&text).0);
    let bits = bits.iter().zip(languages());
    let bits = bits.map(|(bits, (encoding, _))| match encoding.encode(&text) {
        (_, _, true) => f32::INFINITY,
        _ => *bits,
    });
    let bits: Vec<f32> = bits.collect();
    let best = bits.iter().copied().fold(f32::INFINITY, f32::min);
    match best.is_finite() && !text.is_ascii() {
        true => bits.iter().map(|bits| (bits - best).min(VOTE)).collect(),
        false => vec![0.0; bits.len()],
    }
}

/// How many bits each language takes for a text, as its encoding reads it and as that stored it.
fn costs<'t>(
    read: impl Fn(&'static Encoding) -> Cow<'t, str>,
    stored: impl Fn(&'static Encoding) -> Cow<'t, [u8]>,
) -> Vec<f32> {
    let latin = LATIN.iter();
    let latin = latin.map(|&(encoding, letters)| narrow(&read(encoding), letters, true));
    let other = OTHER.iter();
    let other = other.map(|&(encoding, letters)| narrow(&read(encoding), letters, false));
    let wide = WIDE.iter().map(|wide| wide.cost(&stored(wide.encoding)));
    latin.chain(other).chain(wide).collect()
}

/// How many bits it takes to write the text down, with what is out of place.
fn narrow(text: &str, letters: &str, latin: bool) -> f32 {
    let mut cost = 0.0;
    let mut before = ' ';
    let mut rest = text.chars();
    while let Some(letter) = rest.next() {
        let small = letter.to_lowercase().next().unwrap_or(letter);
        cost += match letters.chars().position(|known| known == small) {
            // How often the letters of these languages are used, one after the other, as
            // `scripts/tag-alphabets.py` has it.
            Some(rank) => 3.0 + 0.17 * rank as f32 + 0.05 * rank.saturating_sub(22) as f32,
            None if letter.is_ascii() => ascii(letter),
            None if SIGNS.contains(letter) => SIGN,
            None if RARER_SIGNS.contains(letter) && stands_alone(before, rest.as_str()) => SIGN,
            None if letter.is_control() || letter == '\u{fffd}' => BROKEN,
            None => ODD,
        };
        // A capital inside a word, letters of two alphabets in one, or two accents in a row.
        let (plain, both) = (letter.is_ascii(), before.is_ascii());
        let word = |letter: char| letter.is_alphanumeric() || letters.contains(letter);
        if word(letter) && word(before) {
            if !(plain && both) && letter.is_uppercase() && before.is_lowercase() {
                cost += 6.0;
            }
            cost += match latin {
                true if !plain && !both => 3.0,
                false if plain != both && !(letter.is_numeric() || before.is_numeric()) => 14.0,
                _ => 0.0,
            };
        }
        before = letter;
    }
    cost
}

/// Whether no letter touches what is between the two. One does with nearly every letter, and only
/// with the sign of `Nº 1`.
fn stands_alone(before: char, after: &str) -> bool {
    let free = |letter: char| !letter.is_alphabetic();
    (free(before) || before == 'N' || before == 'n') && after.chars().next().is_none_or(free)
}

/// What an ASCII letter takes among those of another alphabet.
fn ascii(letter: char) -> f32 {
    if letter.is_alphabetic() { 4.7 } else { 0.0 }
}

impl Wide {
    fn cost(&self, text: &[u8]) -> f32 {
        // The others keep the common ones where neither byte is ASCII.
        let mixes = self.encoding == SHIFT_JIS || self.encoding == BIG5;
        let mut cost = 0.0;
        let mut before = 0;
        let mut rest = text;
        while let Some((&first, after)) = rest.split_first() {
            rest = after;
            if first < 0x80 {
                cost += ascii(first.into());
                before = first;
                continue;
            }
            // Katakana half as wide.
            if self.encoding == SHIFT_JIS && (0xa1..=0xdf).contains(&first) {
                cost += 8.0;
                continue;
            }
            let Some((&second, after)) = rest.split_first() else {
                // A long text is cut anywhere.
                return cost + if text.len() < ENOUGH { BROKEN } else { 0.0 };
            };
            rest = after;
            // More likely an accent inside a word.
            if before.is_ascii_alphabetic() && second.is_ascii_alphabetic() {
                cost += 12.0;
            }
            before = 0;

            let pair = [first, second];
            let decoded =
                (self.encoding).decode_without_bom_handling_and_without_replacement(&pair);
            let holds = |(from, to)| (from..=to).contains(&first) && (mixes || second > 0xa0);
            cost += match decoded {
                None => BROKEN,
                Some(sign) if self.most_used.contains(&*sign) => 6.0,
                Some(_) if holds(self.kana) || holds(self.signs) => 7.0,
                Some(_) if holds(self.common) => self.bits,
                Some(_) => 17.0,
            };
        }
        cost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tags of a file: some words of one language, as its system stored them.
    const TAGS: &[(&Encoding, &[&str])] = &[
        (WINDOWS_1252, &["à Bercy"]),
        (WINDOWS_1252, &["Wombéré", "Forè-Foté"]),
        (WINDOWS_1252, &["Lindo Yambú (Beautiful Yambú)"]),
        (WINDOWS_1252, &["Tes nuits pâles"]),
        (EUC_KR, &["한국인이 좋아하는 샹송 50"]),
        (GBK, &["美丽的你"]),
        (WINDOWS_1252, &["Mylène Farmer", "Désenchantée", "L’Autre…"]),
        (WINDOWS_1252, &["Édith Piaf", "Non, je ne regrette rien"]),
        (WINDOWS_1252, &["Où sont les cœurs ?"]),
        (WINDOWS_1252, &["Die Ärzte", "Männer sind Schweine"]),
        (WINDOWS_1252, &["Größenwahn", "Übermut"]),
        (WINDOWS_1252, &["Weiß", "Fuß"]),
        (WINDOWS_1252, &["Spaß"]),
        (WINDOWS_1252, &["Rosenstolz", "Blaue Flecken", "Heiß"]),
        (
            WINDOWS_1252,
            &["Joan Manuel Serrat", "Mediterráneo", "Señora"],
        ),
        (WINDOWS_1252, &["¿Dónde estás, corazón?"]),
        (WINDOWS_1252, &["José González", "Mañana"]),
        (
            WINDOWS_1252,
            &["João Gilberto", "Canções", "Coração vagabundo"],
        ),
        (
            WINDOWS_1252,
            &["Città vuota", "Perché no", "Più bella cosa"],
        ),
        (
            WINDOWS_1252,
            &["Sigur Rós", "Ágætis byrjun", "Svefn-g-englar"],
        ),
        (WINDOWS_1252, &["Björk", "Jóga"]),
        (WINDOWS_1252, &["Møtet", "Kjærlighet på pinne"]),
        (WINDOWS_1252, &["Värttinä", "Äijö"]),
        (
            WINDOWS_1252,
            &["Motörhead", "Beyoncé", "Señor Coconut", "Für Elise"],
        ),
        (
            WINDOWS_1252,
            &["Lluís Llach", "L’estaca", "Cançó sense nom"],
        ),
        (WINDOWS_1250, &["Ťažký týždeň", "Elán"]),
        (
            WINDOWS_1250,
            &["Antonín Dvořák", "Rusalka: Měsíčku na nebi hlubokém"],
        ),
        (WINDOWS_1250, &["Leoš Janáček", "Příhody lišky Bystroušky"]),
        (WINDOWS_1250, &["Czesław Niemen", "Dziwny jest ten świat"]),
        (
            WINDOWS_1250,
            &["Fryderyk Chopin", "Życzenie", "Śliczny chłopiec"],
        ),
        (
            WINDOWS_1250,
            &["Ismerős Arcok", "Nélküled", "Örökség szőlő"],
        ),
        (WINDOWS_1250, &["Đorđe Balašević", "Priča o Vasi Ladačkom"]),
        (WINDOWS_1250, &["Maria Tănase", "Cine iubeşte şi lasă"]),
        (WINDOWS_1251, &["Кино", "Группа крови", "Виктор Цой"]),
        (WINDOWS_1251, &["Песня"]),
        (WINDOWS_1251, &["АЛЛА ПУГАЧЁВА", "МИЛЛИОН АЛЫХ РОЗ"]),
        (WINDOWS_1251, &["Океан Ельзи", "Без бою", "Обійми"]),
        (KOI8_R, &["Аквариум", "Город золотой"]),
        (IBM866, &["Машина времени", "Поворот"]),
        (WINDOWS_1253, &["Μίκης Θεοδωράκης", "Ο χορός του Ζορμπά"]),
        (WINDOWS_1253, &["ΜΑΝΟΣ ΧΑΤΖΙΔΑΚΙΣ", "ΤΑ ΠΑΙΔΙΑ ΤΟΥ ΠΕΙΡΑΙΑ"]),
        (WINDOWS_1254, &["Barış Manço", "Dağlar dağlar", "Gülpembe"]),
        (WINDOWS_1255, &["עפרה חזה", "ירושלים של זהב"]),
        (WINDOWS_1256, &["أم كلثوم", "إنت عمري", "الأطلال"]),
        (
            WINDOWS_1257,
            &["Arvo Pärt", "Žemaitės šviesa", "Kūčių vakarėlis"],
        ),
        (WINDOWS_874, &["คาราบาว", "เมดอินไทยแลนด์"]),
        (SHIFT_JIS, &["坂本龍一", "戦場のメリークリスマス"]),
        (SHIFT_JIS, &["宇多田ヒカル"]),
        (EUC_JP, &["喜多郎", "シルクロード"]),
        (EUC_KR, &["조용필", "돌아와요 부산항에"]),
        (GBK, &["邓丽君", "月亮代表我的心"]),
        (GBK, &["王菲", "红豆"]),
        (BIG5, &["鄧麗君", "月亮代表我的心"]),
    ];

    #[test]
    fn a_text_that_makes_no_sense_among_the_others_is_read_by_itself() {
        let (title, ..) = WINDOWS_1252.encode("Mélodies");
        let (album, ..) = SHIFT_JIS.encode("メロディ");
        assert_eq!(guess(&[&title, &album], &[]), [WINDOWS_1252, SHIFT_JIS]);
        assert!(guess(&[], &[]).is_empty());
    }

    #[test]
    fn a_sign_among_ascii_letters_stays_a_sign() {
        for text in [
            "÷ (Deluxe)",
            "µ-Ziq",
            "††† (Crosses)",
            "100€",
            "•",
            "×",
            "2 × 4",
            "±1",
            "£100",
            "The £1 Song",
            "§",
            "§ 5",
            "½ Mensch",
            "8½",
            "Nº 1",
            "2ª",
            "3º",
            "10²",
        ] {
            let (stored, _, lost) = WINDOWS_1252.encode(text);
            assert!(!lost, "{text}");
            let found = guess(&[&stored], &[])[0];
            assert_eq!(found.decode(&stored).0, text);
        }
        // The same bytes in words.
        for text in ["Łódź", "Są takie słowa", "Iubeşte-mă şi mâine"] {
            let (stored, ..) = WINDOWS_1250.encode(text);
            assert_eq!(guess(&[&stored], &[]), [WINDOWS_1250], "{text}");
        }
    }

    /// An edit leaves such a text beside one in UTF-8.
    #[test]
    fn a_text_that_is_utf_8_tells_the_language_of_the_others() {
        let (title, ..) = WINDOWS_1250.encode("Včelka Mája");
        assert_eq!(guess(&[&title], &[]), [WINDOWS_1252], "too short by itself");
        assert_eq!(guess(&[&title], &["Leoš Janáček"]), [WINDOWS_1250]);

        // One in another language doesn't take the rest along.
        let (title, ..) = WINDOWS_1252.encode("Désenchantée");
        for other in ["Новая", "Leoš Janáček", "月亮代表我的心", "I ♥ 🎵"] {
            assert_eq!(guess(&[&title], &[other]), [WINDOWS_1252], "{other}");
        }
        // Nor does a long one in the same.
        for (encoding, text) in [
            (WINDOWS_874, "คาราบาว"),
            (EUC_KR, "돌아와요 부산항에"),
            (SHIFT_JIS, "戦場のメリークリスマス"),
            (WINDOWS_1256, "الأطلال"),
        ] {
            let (title, ..) = encoding.encode(text);
            assert_eq!(guess(&[&title], &[&text.repeat(9)]), [encoding], "{text}");
        }
    }

    #[test]
    fn a_long_text_is_read_from_where_its_letters_start() {
        let ascii = "[00:12.00] la la la\n".repeat(50_000);
        for (encoding, text) in [
            (WINDOWS_1250, "Příhody lišky Bystroušky "),
            (WINDOWS_1251, "Группа крови на рукаве "),
            (SHIFT_JIS, "戦場のメリークリスマス"),
            (GBK, "月亮代表我的心"),
        ] {
            let (stored, ..) = encoding.encode(text);
            for ahead in ["", "a", &ascii] {
                let long = [ahead.as_bytes(), &stored.repeat(1_000)].concat();
                assert_eq!(guess(&[&long], &[]), [encoding], "{text}");
            }
        }
    }

    #[test]
    fn a_tag_of_many_texts_takes_the_encoding_of_its_first_ones() {
        let (stored, ..) = WINDOWS_1251.encode("Группа крови");
        let texts = vec![&*stored; TEXTS * 50];
        assert_eq!(guess(&texts, &[]), vec![WINDOWS_1251; TEXTS * 50]);
    }

    #[test]
    fn it_reads_each_alphabet() {
        for (encoding, tag) in TAGS {
            let stored: Vec<_> = tag.iter().map(|text| encoding.encode(text)).collect();
            assert!(stored.iter().all(|(.., lost)| !lost), "{tag:?}");
            // ASCII is the same in all of them.
            let texts = stored.iter().map(|(bytes, ..)| &**bytes);
            let texts: Vec<&[u8]> = texts.filter(|text| !text.is_ascii()).collect();
            let read = texts.iter().zip(guess(&texts, &[]));
            let read: Vec<_> = read.map(|(text, found)| found.decode(text).0).collect();
            let tag: Vec<_> = tag
                .iter()
                .copied()
                .filter(|text| !text.is_ascii())
                .collect();
            assert_eq!(read, tag);
        }
    }
}
