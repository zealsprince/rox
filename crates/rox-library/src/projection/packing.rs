pub const NO_GAIN: i16 = i16::MIN;

pub(super) fn pack_gain(db: Option<f32>) -> i16 {
    match db {
        Some(db) if db.is_finite() => {
            let cdb = (db * 100.).round();
            if cdb <= NO_GAIN as f32 + 1. || cdb >= i16::MAX as f32 {
                NO_GAIN
            } else {
                cdb as i16
            }
        }
        _ => NO_GAIN,
    }
}

pub fn unpack_gain(cdb: i16) -> Option<f32> {
    (cdb != NO_GAIN).then_some(cdb as f32 / 100.)
}

pub const NO_BPM: u16 = 0;

pub(super) fn pack_bpm(bpm: Option<f32>) -> u16 {
    match bpm {
        Some(bpm) if (crate::tempo::SLOWEST..=crate::tempo::FASTEST).contains(&bpm) => {
            (bpm * 100.).round() as u16
        }
        _ => NO_BPM,
    }
}

pub fn unpack_bpm(cbpm: u16) -> Option<f32> {
    (cbpm != NO_BPM).then_some(cbpm as f32 / 100.)
}

/// A date with no year packs to 0, the same as no date.
pub(super) fn pack_original(date: crate::year::Date) -> u32 {
    match date.year {
        0 => 0,
        year => (year as u32) << 16 | (date.month as u32) << 8 | date.day as u32,
    }
}

pub(super) fn unpack_original(packed: u32) -> crate::year::Date {
    crate::year::Date {
        year: (packed >> 16) as u16,
        month: (packed >> 8) as u8,
        day: packed as u8,
    }
}
