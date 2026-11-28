//! Previews: the screenshots a plugin, a renderer, a workspace or an object
//! carries of itself, and the one set of rules every format holds them to.
//! A package declares them in its card's `previews` list, each naming a
//! picture under `previews/` inside the package. The catalog's record uses
//! the same shape, with the path on its origin.
//!
//! A preview is the package's own claim about itself, like its description:
//! it can show anything. These rules only bound what reading one costs. The
//! bytes are a stranger's, so the count, the size and the pixel count are
//! checked at pack time with an error the author reads, and again at every
//! read, since a package from elsewhere can ignore the packer. A read that
//! fails a rule skips that picture and nothing else.
//!
//! Decoding goes through the `image` crate, the decoder rox already runs on
//! cover art from arbitrary music files, held to PNG, JPEG and WebP. The
//! header is read first, and a picture past [`MAX_SIDE`] or [`MAX_PIXELS`]
//! is refused before its body is decoded. Callers decode off the UI thread.

use std::io::{Cursor, Read};
use std::path::Path;

use serde::{Deserialize, Deserializer, Serialize};

use crate::Limits;

/// The folder every preview sits in, inside its package.
pub const DIR: &str = "previews/";

/// More than this many and a strip stops being a glance.
pub const MAX_COUNT: usize = 6;

/// Per picture, the catalog's own cap on a preview it fetches. A 1440 by
/// 900 PNG of a busy look runs to about 1.7 MB; a JPEG or WebP of the same
/// is a fraction of that.
pub const MAX_BYTES: u64 = 2 << 20;

/// A 4K frame. Decoded, the largest picture is about 33 MB, and only the
/// viewer ever holds one at full size.
pub const MAX_SIDE: u32 = 3840;
pub const MAX_PIXELS: u64 = 3840 * 2160;

/// How long a caption can run on screen, in characters.
pub const CAPTION_MAX: usize = 120;

/// One screenshot as a card declares it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Preview {
    /// The picture: `previews/<name>` ending in `.png`, `.jpg`, `.jpeg` or
    /// `.webp`.
    pub file: String,
    /// A line shown under the picture.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// The theme it was taken in, `light` or `dark`, so rox can show the one
    /// that suits its own. Anything else counts as either.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "theme"
    )]
    pub theme: Option<Theme>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Light,
    Dark,
}

/// A theme this build doesn't know costs only the hint.
fn theme<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Theme>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;

    Ok(serde_json::from_value(value).ok())
}

/// A `previews` list read leniently: an entry that doesn't read costs only
/// itself, and a list that isn't one is no list. A card is free text
/// throughout, so its pictures never refuse the package they're on.
pub fn lenient<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Preview>, D::Error> {
    let value = serde_json::Value::deserialize(d)?;
    let serde_json::Value::Array(items) = value else {
        log::info!("preview: a previews key that isn't a list is skipped");
        return Ok(Vec::new());
    };

    let mut out = Vec::new();
    for item in items {
        match serde_json::from_value::<Preview>(item) {
            Ok(preview) => out.push(preview),
            Err(e) => log::info!("preview: skipping an entry that doesn't read: {e}"),
        }
    }

    Ok(out)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
    WebP,
}

impl Format {
    /// By the name's extension, without case.
    pub fn of_name(file: &str) -> Option<Format> {
        let (_, ext) = file.rsplit_once('.')?;

        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(Format::Png),
            "jpg" | "jpeg" => Some(Format::Jpeg),
            "webp" => Some(Format::WebP),
            _ => None,
        }
    }

    fn image(self) -> image::ImageFormat {
        match self {
            Format::Png => image::ImageFormat::Png,
            Format::Jpeg => image::ImageFormat::Jpeg,
            Format::WebP => image::ImageFormat::WebP,
        }
    }
}

/// What a checked picture is, off its header.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture {
    pub format: Format,
    pub width: u32,
    pub height: u32,
}

/// A declared file's name: `previews/` and one plain name of a format rox
/// shows. The archive rules still apply on top, so this only has to keep
/// a preview inside its folder.
pub fn check_name(file: &str) -> Result<Format, String> {
    let Some(name) = file.strip_prefix(DIR) else {
        return Err(format!("{file} isn't inside {DIR}"));
    };

    let plain = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(crate::text::misleads)
        && name.len() <= 255;
    if !plain {
        return Err(format!("{file:?} isn't a plain name inside {DIR}"));
    }

    Format::of_name(name).ok_or_else(|| format!("{file} isn't a .png, .jpg or .webp file"))
}

/// The format and size off the header alone, refused past the caps. Only
/// the three formats count, whatever else the decoder could read.
pub fn sniff(bytes: &[u8]) -> Result<Picture, String> {
    let reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;

    let format = match reader.format() {
        Some(image::ImageFormat::Png) => Format::Png,
        Some(image::ImageFormat::Jpeg) => Format::Jpeg,
        Some(image::ImageFormat::WebP) => Format::WebP,
        _ => return Err("it isn't a PNG, JPEG or WebP picture".into()),
    };

    let (width, height) = reader.into_dimensions().map_err(|e| e.to_string())?;
    fits(width, height)?;

    Ok(Picture {
        format,
        width,
        height,
    })
}

fn fits(width: u32, height: u32) -> Result<(), String> {
    if width == 0 || height == 0 {
        return Err("it has no pixels".into());
    }

    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_SIDE || height > MAX_SIDE || pixels > MAX_PIXELS {
        return Err(format!(
            "{width} by {height} is past the {MAX_SIDE} by 2160 a preview may be"
        ));
    }

    Ok(())
}

/// Every rule on one picture's bytes: the size, the name, the header, and
/// a format that matches the name, so a file renamed to `.png` is refused.
pub fn check(file: &str, bytes: &[u8]) -> Result<Picture, String> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(over(file, bytes.len() as u64));
    }

    let named = check_name(file)?;
    let picture = sniff(bytes).map_err(|e| format!("{file}: {e}"))?;
    if picture.format != named {
        return Err(format!(
            "{file} holds a {:?} picture under another format's name",
            picture.format
        ));
    }

    Ok(picture)
}

fn over(file: &str, len: u64) -> String {
    format!(
        "{file} is {}, over the {} a preview may be",
        megabytes(len),
        megabytes(MAX_BYTES)
    )
}

/// One decimal place in MB, for messages an author reads.
pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_000_000.0)
}

/// What a reader shows: the first [`MAX_COUNT`] entries with a usable name,
/// each file once. See [`sorted`] for why the rest were left out.
pub fn usable(list: &[Preview]) -> Vec<Preview> {
    sorted(list).0
}

/// [`usable`], with a reason for each entry it left out, for a caller to
/// log once rather than at every read.
pub fn sorted(list: &[Preview]) -> (Vec<Preview>, Vec<String>) {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    let mut skipped = Vec::new();

    for preview in list {
        if out.len() == MAX_COUNT {
            skipped.push(format!(
                "{} and any after it are past the {MAX_COUNT} a card shows",
                preview.file
            ));
            break;
        }
        if let Err(e) = check_name(&preview.file) {
            skipped.push(e);
            continue;
        }
        if !seen.insert(preview.file.to_lowercase()) {
            skipped.push(format!("{} is named twice", preview.file));
            continue;
        }

        out.push(preview.clone());
    }

    (out, skipped)
}

/// The one to show when there's room for one: the first taken in the theme
/// asked for, else the first with no theme, else the first.
pub fn pick(list: &[Preview], theme: Theme) -> Option<usize> {
    list.iter()
        .position(|preview| preview.theme == Some(theme))
        .or_else(|| list.iter().position(|preview| preview.theme.is_none()))
        .or_else(|| (!list.is_empty()).then_some(0))
}

/// A picture from a folder: a plain file under the folder's `previews/`,
/// never a link, read no further than [`MAX_BYTES`] and checked.
pub fn read_file(dir: &Path, preview: &Preview) -> Result<Vec<u8>, String> {
    check_name(&preview.file)?;
    let path = dir.join(&preview.file);

    // The previews folder itself could be a link out of the package.
    let folder = dir.join(DIR.trim_end_matches('/'));
    let plain_dir = folder
        .symlink_metadata()
        .is_ok_and(|meta| meta.file_type().is_dir());
    let meta = path.symlink_metadata().ok();
    let plain_file = meta.as_ref().is_some_and(|meta| meta.file_type().is_file());
    if !plain_dir || !plain_file {
        return Err(format!(
            "{} isn't a plain file in the package",
            preview.file
        ));
    }
    let len = meta.map(|meta| meta.len()).unwrap_or_default();
    if len > MAX_BYTES {
        return Err(over(&preview.file, len));
    }

    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", preview.file))?;

    check(&preview.file, &bytes)?;
    Ok(bytes)
}

/// A picture from an archive, after the archive passes its format's limits.
pub fn read_archive(archive: &Path, limits: &Limits, preview: &Preview) -> Result<Vec<u8>, String> {
    check_name(&preview.file)?;
    crate::list(archive, limits)?;

    let bytes = crate::read(archive, &preview.file, MAX_BYTES).map_err(|e| {
        match e.contains("larger than") {
            true => format!(
                "{} is over the {} a preview may be",
                preview.file,
                megabytes(MAX_BYTES)
            ),
            false => e,
        }
    })?;

    check(&preview.file, &bytes)?;
    Ok(bytes)
}

/// What a packer reports for each picture it took.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Packed {
    pub file: String,
    pub bytes: u64,
    pub picture: Picture,
}

/// The strict check an author's packer runs over a folder: every declared
/// picture has to pass, or the pack stops with the reason. A reader is
/// lenient where this isn't, since a reader can't ask anyone to fix it.
pub fn check_folder(dir: &Path, list: &[Preview]) -> Result<Vec<Packed>, String> {
    if list.len() > MAX_COUNT {
        return Err(format!(
            "{} previews are declared, and a package holds at most {MAX_COUNT}",
            list.len()
        ));
    }

    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::with_capacity(list.len());

    for preview in list {
        if !seen.insert(preview.file.to_lowercase()) {
            return Err(format!("{} is declared twice", preview.file));
        }
        if preview.caption.chars().count() > CAPTION_MAX {
            return Err(format!(
                "{}'s caption runs past {CAPTION_MAX} characters",
                preview.file
            ));
        }

        let bytes = read_file(dir, preview)?;
        let picture = check(&preview.file, &bytes)?;
        out.push(Packed {
            file: preview.file.clone(),
            bytes: bytes.len() as u64,
            picture,
        });
    }

    Ok(out)
}

/// Decoded to RGBA under the caps, and shrunk to `fit` on its longer side
/// when it's larger. The header is held to the caps before the body is
/// read, and the decoder to the same sides and an allocation ceiling, in
/// case the header lied.
pub fn decode(bytes: &[u8], fit: Option<u32>) -> Result<image::RgbaImage, String> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(format!(
            "over the {} a preview may be",
            megabytes(MAX_BYTES)
        ));
    }
    let picture = sniff(bytes)?;

    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_PIXELS * 4 + (16 << 20));

    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), picture.format.image());
    reader.limits(limits);
    let image = reader.decode().map_err(|e| e.to_string())?;

    let image = match fit {
        Some(side) if picture.width.max(picture.height) > side => image.thumbnail(side, side),
        _ => image,
    };

    Ok(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn png(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        image::RgbaImage::new(width, height)
            .write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png)
            .unwrap();
        out
    }

    /// A real PNG whose header claims another size: the shape of a
    /// decompression bomb, a few bytes declaring a picture no one can hold.
    fn claims(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = png(1, 1);
        bytes[16..20].copy_from_slice(&width.to_be_bytes());
        bytes[20..24].copy_from_slice(&height.to_be_bytes());

        // The chunk's CRC covers its type and data, so it's redone to keep
        // the header itself well formed.
        let crc = crc32(&bytes[12..29]);
        bytes[29..33].copy_from_slice(&crc.to_be_bytes());
        bytes
    }

    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = !0u32;
        for byte in bytes {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = match crc & 1 {
                    1 => (crc >> 1) ^ 0xEDB8_8320,
                    _ => crc >> 1,
                };
            }
        }
        !crc
    }

    fn named(file: &str) -> Preview {
        Preview {
            file: file.to_string(),
            ..Preview::default()
        }
    }

    #[test]
    fn a_name_has_to_stay_inside_the_previews_folder() {
        assert_eq!(check_name("previews/a.png"), Ok(Format::Png));
        assert_eq!(check_name("previews/b.JPEG"), Ok(Format::Jpeg));
        assert_eq!(check_name("previews/c.webp"), Ok(Format::WebP));

        for bad in [
            "a.png",
            "previews/",
            "previews/../plugin.json",
            "previews/sub/a.png",
            "previews/..",
            "previews\\a.png",
            "previews/a.gif",
            "previews/a",
            "/previews/a.png",
        ] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_picture_passes_with_its_size() {
        let bytes = png(64, 40);
        let picture = check("previews/a.png", &bytes).unwrap();

        assert_eq!(picture.format, Format::Png);
        assert_eq!((picture.width, picture.height), (64, 40));
    }

    #[test]
    fn a_text_file_named_like_a_picture_is_refused() {
        let error = check("previews/a.png", b"just some words, not a picture").unwrap_err();
        assert!(error.contains("isn't a PNG, JPEG or WebP"), "{error}");
    }

    #[test]
    fn a_picture_under_another_formats_name_is_refused() {
        let error = check("previews/a.jpg", &png(4, 4)).unwrap_err();
        assert!(error.contains("another format's name"), "{error}");
    }

    #[test]
    fn a_huge_declared_size_is_refused_before_decoding() {
        let bomb = claims(100_000, 100_000);
        assert!(bomb.len() < 200);

        let error = check("previews/a.png", &bomb).unwrap_err();
        assert!(error.contains("past the"), "{error}");
        assert!(decode(&bomb, None).is_err());
    }

    #[test]
    fn a_picture_past_the_pixel_count_is_refused() {
        assert!(fits(3840, 2160).is_ok());
        assert!(fits(3840, 2161).is_err());
        assert!(fits(3841, 10).is_err());
        assert!(fits(0, 10).is_err());
    }

    #[test]
    fn a_file_over_the_byte_cap_is_refused() {
        let big = vec![0u8; MAX_BYTES as usize + 1];
        let error = check("previews/a.png", &big).unwrap_err();
        assert!(error.contains("over the"), "{error}");
    }

    #[test]
    fn a_truncated_picture_fails_its_decode_without_a_panic() {
        let mut bytes = png(32, 32);
        bytes.truncate(bytes.len() / 2);

        assert!(decode(&bytes, None).is_err());
    }

    #[test]
    fn decoding_shrinks_to_the_fit_asked_for() {
        let full = decode(&png(800, 400), None).unwrap();
        assert_eq!(full.dimensions(), (800, 400));

        let thumb = decode(&png(800, 400), Some(200)).unwrap();
        assert_eq!(thumb.dimensions(), (200, 100));

        let small = decode(&png(50, 40), Some(200)).unwrap();
        assert_eq!(small.dimensions(), (50, 40));
    }

    #[test]
    fn a_list_reads_leniently() {
        #[derive(Deserialize)]
        struct Card {
            #[serde(default, deserialize_with = "lenient")]
            previews: Vec<Preview>,
        }

        let card: Card = serde_json::from_str(
            r#"{ "previews": [
                { "file": "previews/a.png", "caption": "One", "theme": "dark" },
                { "file": "previews/b.png", "theme": "sepia" },
                { "caption": "no file" },
                "previews/c.png"
            ] }"#,
        )
        .unwrap();
        assert_eq!(card.previews.len(), 2);
        assert_eq!(card.previews[0].theme, Some(Theme::Dark));
        assert_eq!(card.previews[1].theme, None);

        let card: Card = serde_json::from_str(r#"{ "previews": "previews/a.png" }"#).unwrap();
        assert!(card.previews.is_empty());
    }

    #[test]
    fn a_reader_keeps_the_first_six_usable_ones() {
        let mut list: Vec<Preview> = (0..9)
            .map(|n| named(&format!("previews/{n}.png")))
            .collect();
        list.insert(1, named("../escape.png"));
        list.insert(2, named("previews/0.PNG"));

        let kept = usable(&list);
        assert_eq!(kept.len(), MAX_COUNT);
        assert_eq!(kept[0].file, "previews/0.png");
        assert_eq!(kept[1].file, "previews/1.png");
    }

    #[test]
    fn the_theme_picks_its_own_then_a_neutral_one() {
        let themed = |file: &str, theme| Preview {
            theme,
            ..named(file)
        };
        let list = vec![
            themed("previews/light.png", Some(Theme::Light)),
            themed("previews/any.png", None),
            themed("previews/dark.png", Some(Theme::Dark)),
        ];

        assert_eq!(pick(&list, Theme::Dark), Some(2));
        assert_eq!(pick(&list, Theme::Light), Some(0));
        assert_eq!(pick(&list[..1], Theme::Dark), Some(0));
        assert_eq!(pick(&list[1..2], Theme::Light), Some(0));
        assert_eq!(pick(&[], Theme::Light), None);
    }

    #[test]
    fn a_folder_check_is_strict_and_reports_sizes() {
        let dir = std::env::temp_dir().join(format!("rox-preview-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("previews")).unwrap();
        std::fs::write(dir.join("previews/a.png"), png(20, 10)).unwrap();
        std::fs::write(dir.join("previews/fake.png"), b"not a picture").unwrap();

        let packed = check_folder(&dir, &[named("previews/a.png")]).unwrap();
        assert_eq!(packed[0].picture.width, 20);
        assert!(packed[0].bytes > 0);

        assert!(check_folder(&dir, &[named("previews/fake.png")]).is_err());
        assert!(check_folder(&dir, &[named("previews/gone.png")]).is_err());
        assert!(check_folder(&dir, &[named("previews/a.png"), named("previews/A.png")]).is_err());

        let seven: Vec<Preview> = (0..7).map(|_| named("previews/a.png")).collect();
        let error = check_folder(&dir, &seven).unwrap_err();
        assert!(error.contains("at most"), "{error}");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_picture_is_never_followed() {
        let dir = std::env::temp_dir().join(format!("rox-preview-link-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("previews")).unwrap();
        std::fs::write(dir.join("outside.png"), png(4, 4)).unwrap();
        std::os::unix::fs::symlink(dir.join("outside.png"), dir.join("previews/a.png")).unwrap();

        assert!(read_file(&dir, &named("previews/a.png")).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }
}
