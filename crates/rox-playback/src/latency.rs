use std::sync::atomic::{AtomicUsize, Ordering};

/// Above a 10-40 ms shared-mode period plus the decode loop's nap; below the ~150 ms where a slider stops feeling attached.
pub const LOW_LATENCY_MS: usize = 120;
/// Behind a track read straight from disk, a station or a plugin stream.
pub const STEADY_MS: usize = 500;
/// Behind a track read into memory, where a stall before the gate opens is covered this long.
/// The cost is an effect change landing up to this late.
pub const DEEP_MS: usize = 1000;
/// The longest preview through a pause. It plays off the ring without emptying it, so the ring is
/// allocated this deep.
pub const AUDITION_MS: usize = 5000;

static HOLDS: AtomicUsize = AtomicUsize::new(0);

pub struct LatencyHold {
    _private: (),
}

pub fn hold() -> LatencyHold {
    HOLDS.fetch_add(1, Ordering::Relaxed);
    LatencyHold { _private: () }
}

impl Drop for LatencyHold {
    fn drop(&mut self) {
        HOLDS.fetch_sub(1, Ordering::Relaxed);
    }
}

pub fn held() -> bool {
    HOLDS.load(Ordering::Relaxed) > 0
}

/// How many samples the decode thread lets into the ring. A hold wins over depth.
pub fn fill_limit(capacity: usize, device_rate: u32, deep: bool) -> usize {
    let ms = match (held(), deep) {
        (true, _) => LOW_LATENCY_MS,
        (false, true) => DEEP_MS,
        (false, false) => STEADY_MS,
    };
    let frames = device_rate as usize * ms / 1000;

    (frames * 2).min(capacity)
}

pub fn push_room(capacity: usize, free: usize, device_rate: u32, deep: bool) -> usize {
    fill_limit(capacity, device_rate, deep).saturating_sub(capacity - free)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    static HOLDS_LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn holds_refcount_rather_than_flag() {
        let _serial = HOLDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(!held(), "nothing held to start");
        let first = hold();
        let second = hold();
        assert!(held());

        drop(first);
        assert!(held(), "the second hold still stands");
        drop(second);
        assert!(!held(), "the last drop releases");
    }

    /// The deepest fill: a second of interleaved stereo.
    const CAPACITY: usize = 48_000 * 2;
    const HALF_SECOND: usize = 48_000;

    #[test]
    fn the_steady_fill_is_the_half_second_the_ring_used_to_hold() {
        let _serial = HOLDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        for rate in [
            11_025, 22_050, 44_100, 48_000, 88_200, 96_000, 176_400, 192_000,
        ] {
            let old_ring = (rate as f64 * 0.5) as usize * 2;
            let new_ring = (rate as f64 * DEEP_MS as f64 / 1000.0) as usize * 2;
            assert_eq!(fill_limit(new_ring, rate, false), old_ring, "{rate} Hz");
        }
    }

    #[test]
    fn fill_limit_follows_depth_and_a_hold_wins() {
        let _serial = HOLDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        assert_eq!(fill_limit(CAPACITY, 48_000, false), HALF_SECOND);
        assert_eq!(fill_limit(CAPACITY, 48_000, true), CAPACITY);

        let editor = hold();
        let held = 48_000 * 120 / 1000 * 2;
        assert_eq!(fill_limit(CAPACITY, 48_000, false), held);
        assert_eq!(fill_limit(CAPACITY, 48_000, true), held, "deep or not");

        assert_eq!(
            fill_limit(64, 48_000, true),
            64,
            "never past the allocation"
        );
        drop(editor);
        assert_eq!(fill_limit(CAPACITY, 48_000, true), CAPACITY);
    }

    #[test]
    fn push_room_stops_at_the_target_and_waits_out_a_drop() {
        let _serial = HOLDS_LOCK.lock().unwrap_or_else(|e| e.into_inner());

        assert_eq!(push_room(CAPACITY, CAPACITY, 48_000, false), HALF_SECOND);
        assert_eq!(push_room(CAPACITY, CAPACITY, 48_000, true), CAPACITY);
        assert_eq!(
            push_room(CAPACITY, CAPACITY - HALF_SECOND / 2, 48_000, false),
            HALF_SECOND / 2
        );

        // A full ring when the target drops: nothing goes in until it drains to the half second.
        assert_eq!(push_room(CAPACITY, 0, 48_000, false), 0);
        assert_eq!(push_room(CAPACITY, HALF_SECOND - 2, 48_000, false), 0);
        assert_eq!(push_room(CAPACITY, HALF_SECOND + 2, 48_000, false), 2);

        let editor = hold();
        let target = 48_000 * 120 / 1000 * 2;
        assert_eq!(push_room(CAPACITY, CAPACITY, 48_000, true), target);
        assert_eq!(
            push_room(CAPACITY, CAPACITY - target / 2, 48_000, true),
            target / 2
        );
        assert_eq!(push_room(CAPACITY, CAPACITY - target * 2, 48_000, true), 0);
        drop(editor);
    }
}
