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
    (cdb != NO_GAIN).then(|| cdb as f32 / 100.)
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
    (cbpm != NO_BPM).then(|| cbpm as f32 / 100.)
}
