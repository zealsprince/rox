use std::path::Path;

use gpui::{App, SharedString};
use rox_core::settings::{Asset, AssetKind, assets};

pub(crate) enum Refusal {
    UnknownKind,
    TooManyFonts,
    FontTooLarge,
}

impl Refusal {
    pub(crate) fn reason(&self) -> SharedString {
        match self {
            Refusal::UnknownKind => rox_i18n::t!("settings-workspace-assets-unknown-kind"),
            Refusal::TooManyFonts => rox_i18n::t!("settings-workspace-assets-too-many-fonts"),
            Refusal::FontTooLarge => rox_i18n::t!(
                "settings-workspace-assets-font-too-large",
                size = (crate::workspace_fonts::MAX_FONT_BYTES / 1_000_000).to_string()
            ),
        }
    }

    pub(crate) fn english(&self) -> String {
        match self {
            Refusal::UnknownKind => "not an image or a font rox reads".to_string(),
            Refusal::TooManyFonts => format!(
                "the workspace already holds {} fonts",
                crate::workspace_fonts::MAX_FONTS
            ),
            Refusal::FontTooLarge => format!(
                "a font can be at most {} MB",
                crate::workspace_fonts::MAX_FONT_BYTES / 1_000_000
            ),
        }
    }
}

pub(crate) fn refusal(path: &Path, file: &str) -> Option<Refusal> {
    // An SVG comes in only as an icon replacement, which names the icon it stands in for.
    let kind = match assets::kind_for(file) {
        None | Some(AssetKind::Svg) => return Some(Refusal::UnknownKind),
        Some(kind) => kind,
    };
    if kind != AssetKind::Font {
        return None;
    }

    let fonts = assets::all()
        .iter()
        .filter(|asset| asset.kind == AssetKind::Font)
        .count();
    if fonts >= crate::workspace_fonts::MAX_FONTS {
        return Some(Refusal::TooManyFonts);
    }

    let bytes = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
    if bytes > crate::workspace_fonts::MAX_FONT_BYTES {
        return Some(Refusal::FontTooLarge);
    }

    None
}

/// Checked on the bytes read, so a file that grows after [`refusal`] still stops.
pub(crate) fn max_bytes(file: &str) -> u64 {
    match assets::kind_for(file) {
        Some(AssetKind::Font) => crate::workspace_fonts::MAX_FONT_BYTES,
        _ => u64::MAX,
    }
}

pub(crate) fn commit(staged: assets::Staged, cx: &mut App) -> Result<Asset, String> {
    let asset = assets::commit_staged(staged)?;
    if asset.kind == AssetKind::Font {
        crate::workspace_fonts::register(cx);
    }

    Ok(asset)
}
