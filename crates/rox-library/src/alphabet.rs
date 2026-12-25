//! Which alphabet a tag's text is in, when nothing says and it isn't UTF-8.
//!
//! Old taggers wrote the bytes of the system they ran on. The same byte is `è` in France, `č` in
//! Prague and `и` in Moscow, so one word can't tell. A whole tag nearly always can, because each
//! language uses some letters far more than others. The guess is the reading that takes the fewest
//! bits to write down that way. It only shows text, and is never saved.

use encoding_rs::*;

/// The letters of a language from the most used on, and how old systems stored them. The order is
/// that of the wordfreq lists.
type Language = (&'static Encoding, &'static str);

/// Written with ASCII letters and a few others.
#[rustfmt::skip]
const LATIN: [Language; 24] = [
    // Names from all over the West.
    (WINDOWS_1252, "eaiortnslducmpghbvfkyzjwqxéèáóíñüöäçàêãåøæôîâúõùòìëïûßœðþýÿ"),
    (WINDOWS_1252, "eirasntoulcémpdvgfbhqxyèjzkêwçôâîàûïœÿæüñ"),
    (WINDOWS_1252, "aeoirsnctdlumpbgvfóhjízáyqéxñkúwç¡¿"),
    (WINDOWS_1252, "aeorisntdcmlupvgbfhçãáqzjxíéóyêkõwúâôàü"),
    (WINDOWS_1252, "iaeotrnsclmpdugvfbzhqàykwòjxèéìùî"),
    (WINDOWS_1252, "enrtisahlgucodmbfkpwzväüöyjxq"),
    (WINDOWS_1252, "aerntsildkogmvpäufböhåcyjxwzéqü"),
    (WINDOWS_1252, "aitenslkuoämrvphyjdögbcfwxzéš"),
    (WINDOWS_1252, "erntsialdogkmvfubphæyøjcåwxzéqó"),
    (WINDOWS_1252, "erntsialkodgmpvufbhjyøåcæwxzéó"),
    (WINDOWS_1252, "anristleugmkfðdhovjbáópyæöíþúécýwxz"),
    (WINDOWS_1252, "aeirstnoclumpdgbvfxóàhqjèíyòzéçkúwïüá·"),
    (WINDOWS_1252, "enaritosldgkmuhvcpbjwfzyxëéqïê"),
    (WINDOWS_1250, "oenatlisrvkdpumícházybjěřéčýšžůgfúxwňťóď"),
    (WINDOWS_1250, "oeanirtvslkdpmucházyjbíýčšéúžťgfľóôňxwäďĺŕř"),
    (WINDOWS_1250, "aieonzrcwsytkpdmuljłbghąęóśżćfńźvx"),
    (WINDOWS_1250, "etalsnkriozámégdbvyhjupföcóőíüúűwx"),
    (WINDOWS_1250, "ieartnluocsmpădgvbţfzhşîâjxykw"),
    (WINDOWS_1250, "aioenrtsjluvkmpdzgbcčšhžćfđywx"),
    (WINDOWS_1250, "aeoinrltsjvpkdmuzbgčhcšžfywx"),
    (WINDOWS_1254, "aeinrlıkmdtsyuobüşzghcğpçvöfjwâxîû"),
    (WINDOWS_1257, "iastoenrukmlpdvgjėybšųžącįūčfzęhwx"),
    (WINDOWS_1257, "aisetrunāmokldpvjīzēbgcšūņļfžhķģčywx"),
    (WINDOWS_1257, "aiestlnukmrdoõvägjhüpöbfšžyczwxq"),
];

/// Written with letters of their own.
#[rustfmt::skip]
const OTHER: [Language; 10] = [
    (WINDOWS_1251, "оаеинтрслвкпмдуяыьзгбйчхжюшцфщэёъ"),
    (KOI8_R, "оаеинтрслвкпмдуяыьзгбйчхжюшцфщэёъ"),
    (IBM866, "оаеинтрслвкпмдуяыьзгбйчхжюшцфщэёъ"),
    (WINDOWS_1251, "оаниіртвесклудпмзяьгбчйхюцжшїєфщыґў"),
    (WINDOWS_1251, "аиоетнрсвклпдмузбјгчшцжњфхќѓџљѕћђ"),
    (WINDOWS_1253, "ασεοιτνρκπμλυηάίγέδόήωχύθφβώξζψϊΐΰς"),
    (WINDOWS_1255, "יוהתרלמבשנאםעחדקפכסגטצןזךףץ"),
    (WINDOWS_1256, "اليموترنبةدعسهقفكحأجصشطخزضإثغئذىءظؤآ"),
    (WINDOWS_1256, "ایرنمودهتبسلشکزفگخعقجپحيآصطچغضذظثئكژأىءؤ"),
    (WINDOWS_874, "านรอกเง่ม้ยลวดทสัีตะิปบคห์ุูแจพชืขใไ็โผธำศณซภฉฝฟถฐษ๊๋ญฎฏฌฒฬฮฆ"),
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

/// What a guess has to make up for by reading better, in bits, when it isn't Western: most files
/// are, and some of their names are in no language of the list.
const RARER_LATIN: f32 = 10.0;
const RARER: f32 = 8.0;
/// Signs every one of these alphabets has.
const SIGNS: &str = "’‘“”„–—…«»°·©®™´¨\u{a0}";
const SIGN: f32 = 5.0;
/// Something no such text would have.
const ODD: f32 = 14.0;
const BROKEN: f32 = 30.0;

/// How much better a text has to read in another encoding than in its tag's to be in that one.
const APART: f32 = 18.0;

/// A text as one language would have it.
struct Reading {
    encoding: &'static Encoding,
    rarer: f32,
    bits: f32,
}

/// The encoding of each of a tag's texts, which aren't UTF-8.
pub(crate) fn guess(texts: &[&[u8]]) -> Vec<&'static Encoding> {
    let readings: Vec<Vec<Reading>> = texts.iter().map(|text| readings(text)).collect();
    let languages = readings.first().map_or(0, Vec::len);
    let whole = |language: &usize| {
        let bits = readings.iter().map(|text| text[*language].bits);
        bits.sum::<f32>() + readings[0][*language].rarer
    };
    let best = (0..languages).min_by(|a, b| whole(a).total_cmp(&whole(b)));

    let encoding = |text: &Vec<Reading>| {
        let bits = |reading: &Reading| reading.bits + reading.rarer;
        let shared = &text[best?];
        let own = text.iter().min_by(|a, b| bits(a).total_cmp(&bits(b)))?;
        Some(match bits(own) + APART < bits(shared) {
            true => own.encoding,
            false => shared.encoding,
        })
    };
    let encodings = readings.iter().map(encoding);
    encodings
        .map(|found| found.unwrap_or(WINDOWS_1252))
        .collect()
}

fn readings(text: &[u8]) -> Vec<Reading> {
    let latin = LATIN.iter().map(|&(encoding, letters)| Reading {
        encoding,
        rarer: match encoding == WINDOWS_1252 {
            true => 0.0,
            false => RARER_LATIN,
        },
        bits: narrow(text, encoding, letters, true),
    });
    let other = OTHER.iter().map(|&(encoding, letters)| Reading {
        encoding,
        rarer: RARER,
        bits: narrow(text, encoding, letters, false),
    });
    let wide = WIDE.iter().map(|wide| Reading {
        encoding: wide.encoding,
        rarer: RARER,
        bits: wide.cost(text),
    });
    latin.chain(other).chain(wide).collect()
}

/// How many bits it takes to write the text down, with what is out of place.
fn narrow(text: &[u8], encoding: &'static Encoding, letters: &str, latin: bool) -> f32 {
    let (text, _) = encoding.decode_without_bom_handling(text);
    let mut cost = 0.0;
    let mut before = ' ';
    for letter in text.chars() {
        let small = letter.to_lowercase().next().unwrap_or(letter);
        cost += match letters.chars().position(|known| known == small) {
            // About how often the letters of these languages are used, one after the other.
            Some(rank) => 3.0 + 0.17 * rank as f32 + 0.05 * rank.saturating_sub(22) as f32,
            None if letter.is_ascii() => ascii(letter),
            None if SIGNS.contains(letter) => SIGN,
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
                return cost + BROKEN;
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
        assert_eq!(guess(&[&title, &album]), [WINDOWS_1252, SHIFT_JIS]);
        assert!(guess(&[]).is_empty());
    }

    #[test]
    fn it_reads_each_alphabet() {
        for (encoding, tag) in TAGS {
            let stored: Vec<_> = tag.iter().map(|text| encoding.encode(text)).collect();
            assert!(stored.iter().all(|(.., lost)| !lost), "{tag:?}");
            // ASCII is the same in all of them.
            let texts = stored.iter().map(|(bytes, ..)| &**bytes);
            let texts: Vec<&[u8]> = texts.filter(|text| !text.is_ascii()).collect();
            let read = texts.iter().zip(guess(&texts));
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
