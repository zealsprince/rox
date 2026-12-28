use gpui::{Div, SharedString, div, prelude::*};
use rox_core::fmt::{fmt_ago, fmt_ms, fmt_num, fmt_track_no};
use rox_library::extra_tags::ExtraTag;
use rox_library::projection::Projection;
use rox_library::text_tags::TextTag;

use crate::design::palette;
use crate::group_head;
use crate::panel;
use crate::settings::GainModeSetting;
use crate::track_ui::track_columns;

/// The place in `TextTag::SHOWN` of the tag a column key names.
pub(super) fn text_slot(key: &str) -> Option<usize> {
    TextTag::SHOWN.iter().position(|tag| tag.column() == key)
}

/// The cell of a column that only shows what the library knows of a track. `None` for a column
/// that takes more than that to draw, like a rating or a cover. `now` is in Unix seconds.
pub fn text_cell(
    key: &str,
    row: u32,
    projection: &Projection,
    now: i64,
    readings: bool,
) -> Option<Div> {
    let v = projection.resolve(row);
    let cell = div().truncate();

    Some(match key {
        "track" => cell
            .text_color(palette::text_muted())
            .child(fmt_track_no(v.track_no)),

        "artist" => cell
            .text_color(palette::text_secondary())
            .child(panel::named(v.artist, v.artist_sort, readings)),
        "album_artist" => cell
            .text_color(palette::text_secondary())
            .child(panel::named(v.album_artist, v.album_artist_sort, readings)),
        "album" => cell
            .text_color(palette::text_secondary())
            .child(panel::named(v.album, v.album_sort, readings)),

        "title_sort" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(v.title_sort.to_string())),
        "artist_sort" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(v.artist_sort.to_string())),
        "album_artist_sort" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(v.album_artist_sort.to_string())),
        "album_sort" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(v.album_sort.to_string())),
        "genre" => cell
            .text_color(palette::text_secondary())
            .child(SharedString::from(v.genre.to_string())),

        "comment" => cell
            .text_color(palette::text_secondary())
            .child(SharedString::from(v.comment.replace(['\r', '\n'], " "))),
        "composer" => cell
            .text_color(palette::text_secondary())
            .child(SharedString::from(v.composer.to_string())),
        key if let Some(at) = text_slot(key) => cell
            .text_color(palette::text_secondary())
            .child(SharedString::from(v.texts[at].to_string())),
        "year" => cell
            .text_color(palette::text_muted())
            .child(fmt_num(v.year)),
        "date" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(track_columns::date_text(
                v.year, v.month, v.day,
            ))),
        "original_date" => {
            let date = v.original_date;

            cell.text_color(palette::text_muted())
                .child(SharedString::from(track_columns::date_text(
                    date.year, date.month, date.day,
                )))
        }
        "codec" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(v.codec.to_string())),
        "bitrate" => cell
            .text_color(palette::text_muted())
            .child(fmt_num(v.bitrate_kbps)),
        "sample_rate" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(group_head::khz(v.sample_rate_hz))),
        "bit_depth" => cell
            .text_color(palette::text_muted())
            .child(fmt_num(v.bit_depth as u16)),
        "duration" => cell
            .text_color(palette::text_muted())
            .child(SharedString::from(fmt_ms(v.duration_ms))),
        // The tag as written. Don't fold in the preamp or the peak clamp, or the file's own
        // number moves with a slider.
        "gain" => match projection.gain_db(
            row,
            rox_core::settings::gain_mode() == GainModeSetting::Album,
        ) {
            Some(db) => {
                let sign = if db.is_sign_negative() { "-" } else { "+" };
                let magnitude = rox_i18n::format::format_float(f64::from(db.abs()), 2);
                cell.text_color(palette::text_muted())
                    .child(SharedString::from(format!("{sign}{magnitude}")))
            }
            None => cell,
        },

        "bpm" => match v.bpm {
            Some(bpm) => cell
                .text_color(palette::text_muted())
                .child(SharedString::from(rox_i18n::format::format_int(
                    bpm.round() as i64,
                ))),
            None => cell,
        },
        "plays" => cell
            .text_color(palette::text_muted())
            .child(if v.plays == 0 {
                SharedString::default()
            } else {
                SharedString::from(rox_i18n::format::format_int(v.plays as i64))
            }),
        "last_played" => {
            let at =
                projection.last_played[row as usize].load(std::sync::atomic::Ordering::Relaxed);
            cell.text_color(palette::text_muted()).child(if at == 0 {
                SharedString::default()
            } else {
                SharedString::from(fmt_ago(now - i64::from(at)))
            })
        }
        "added" => cell
            .text_color(palette::text_muted())
            .child(if v.added <= 0 {
                SharedString::default()
            } else {
                SharedString::from(fmt_ago(now - v.added))
            }),
        "modified" | "intake" => cell.text_color(palette::text_muted()).child(
            match if key == "modified" {
                v.modified
            } else {
                v.intake
            } {
                0 => SharedString::default(),
                at => rox_core::fmt::fmt_date(at).into(),
            },
        ),
        "lyrics" => cell
            .text_color(palette::text_muted())
            .child(match v.lyrics {
                Some(true) => rox_i18n::t!("metadata-details-yes"),
                Some(false) => rox_i18n::t!("metadata-details-no"),
                None => SharedString::default(),
            }),

        key => cell
            .text_color(palette::text_secondary())
            .child(SharedString::from(
                projection.extra(ExtraTag::of_key(key)?, row).to_string(),
            )),
    })
}
