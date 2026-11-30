//! Nothing locks across the boundary: the slot's counter, read before and after the copy, says whether it's whole.

use std::ptr;
use std::sync::atomic::{Ordering, fence};

use crate::layout::{SLOTS, load_u32, load_u64, slot};
use crate::map::Mapping;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    Whole {
        seq: u64,
        /// The renderer's stamp, for latency stats only.
        stamp_ns: u64,
        width: u32,
        height: u32,
    },
    Torn,
    Refused(Refusal),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoSuchSlot(u32),
    Empty,
    Writing,
    Size { width: u32, height: u32 },
}

impl Mapping {
    pub fn copy_slot(&self, slot: u32, into: &mut Vec<u8>) -> Read {
        let (width, height) = (self.spec().width(), self.spec().height());
        self.copy_slot_sized(slot, |w, h| (w, h) == (width, height), into)
    }

    /// A size that doesn't fit the mapping is refused whatever `accept` says, so every length comes from rox's spec.
    pub fn copy_slot_sized(
        &self,
        slot: u32,
        accept: impl Fn(u32, u32) -> bool,
        into: &mut Vec<u8>,
    ) -> Read {
        self.copy_slot_between(slot, accept, into, || {})
    }

    pub(crate) fn copy_slot_between(
        &self,
        slot: u32,
        accept: impl Fn(u32, u32) -> bool,
        into: &mut Vec<u8>,
        between: impl FnOnce(),
    ) -> Read {
        let spec = self.spec();
        if slot >= SLOTS {
            return Read::Refused(Refusal::NoSuchSlot(slot));
        }
        let Some(at) = spec.slot_offset(slot) else {
            return Read::Refused(Refusal::NoSuchSlot(slot));
        };

        let base = self.base();

        // SAFETY: `at` is a 4096-aligned slot start inside the view, followed by its 64 byte header.
        // Volatile because the renderer may change the counter at any moment.
        let before = unsafe { load_u64(base, at + slot::SEQ) };
        if before == 0 {
            return Read::Refused(Refusal::Empty);
        }
        if before & 1 == 1 {
            return Read::Refused(Refusal::Writing);
        }

        // Keeps the size words and the copy after the first counter read, on weakly ordered CPUs too.
        fence(Ordering::Acquire);

        // SAFETY: as the counter, inside the slot header and 4-aligned.
        let (width, height) = unsafe {
            (
                load_u32(base, at + slot::WIDTH),
                load_u32(base, at + slot::HEIGHT),
            )
        };
        let fits = (1..=spec.width()).contains(&width) && (1..=spec.height()).contains(&height);
        if !fits || !accept(width, height) {
            return Read::Refused(Refusal::Size { width, height });
        }

        let len = width as usize * height as usize * crate::layout::PIXEL as usize;
        into.resize(len, 0);

        // SAFETY: both lengths are rox's and inside this slot of the view; `into` was just sized to `len`.
        // The renderer may race the source, but the bytes are never interpreted and a torn copy fails the counter check.
        unsafe {
            ptr::copy_nonoverlapping(base.add(at + slot::PIXELS), into.as_mut_ptr(), len);
        }

        between();

        // SAFETY: as the counter.
        let stamp_ns = unsafe { load_u64(base, at + slot::STAMP_NS) };

        // Keeps the copy and the stamp before the second counter read.
        fence(Ordering::Acquire);

        // SAFETY: as the counter.
        let after = unsafe { load_u64(base, at + slot::SEQ) };
        if after != before {
            return Read::Torn;
        }

        Read::Whole {
            seq: before,
            stamp_ns,
            width,
            height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Spec, Writer};

    fn session(width: u32, height: u32) -> (Mapping, Writer) {
        let spec = Spec::new(width, height).unwrap();
        let mapping = Mapping::create(spec).unwrap();

        // SAFETY: the only writer for this mapping in the test.
        let writer = unsafe { Writer::open(mapping.child_handle(), spec) }.unwrap();

        (mapping, writer)
    }

    fn pattern(n: u64) -> impl FnOnce(&mut [u8]) {
        move |pixels| {
            for (i, byte) in pixels.iter_mut().enumerate() {
                *byte = (i as u64).wrapping_add(n) as u8;
            }
        }
    }

    #[test]
    fn a_frame_written_is_the_frame_read() {
        let (mapping, mut writer) = session(32, 16);
        let mut frame = Vec::new();

        for n in [0, 1, 2, 7] {
            let slot = writer.frame(n, pattern(n));
            assert_eq!(slot, (n % 2) as u32);

            let read = mapping.copy_slot(slot, &mut frame);
            let Read::Whole { seq, stamp_ns, .. } = read else {
                panic!("frame {n}: {read:?}");
            };
            assert_eq!(seq % 2, 0);
            assert!(stamp_ns > 0);

            let mut want = vec![0; mapping.spec().pixel_bytes()];
            pattern(n)(&mut want);
            assert_eq!(frame, want);
        }
    }

    #[test]
    fn an_odd_counter_is_refused() {
        let (mapping, mut writer) = session(16, 16);
        let mut frame = Vec::new();

        let mut seen = None;
        writer.frame(4, |_| seen = Some(mapping.copy_slot(0, &mut frame)));

        assert_eq!(seen, Some(Read::Refused(Refusal::Writing)));
        assert_eq!(
            mapping.copy_slot(1, &mut frame),
            Read::Refused(Refusal::Empty)
        );
    }

    #[test]
    fn a_frame_that_moves_under_the_copy_is_torn() {
        let (mapping, mut writer) = session(16, 16);
        let mut frame = Vec::new();

        writer.frame(0, pattern(0));
        let read = mapping.copy_slot_between(
            0,
            |_, _| true,
            &mut frame,
            || {
                writer.frame(2, pattern(2));
            },
        );

        assert_eq!(read, Read::Torn);
        assert!(matches!(
            mapping.copy_slot(0, &mut frame),
            Read::Whole { .. }
        ));
    }

    #[test]
    fn a_slot_claiming_another_size_is_refused() {
        let (mapping, mut writer) = session(16, 16);
        let mut frame = Vec::new();

        let slot = writer.frame_claiming(0, 32, 16, |_| {});

        assert_eq!(
            mapping.copy_slot(slot, &mut frame),
            Read::Refused(Refusal::Size {
                width: 32,
                height: 16
            })
        );
    }

    #[test]
    fn a_frame_drawn_smaller_is_read_at_its_own_size() {
        let (mapping, mut writer) = session(64, 32);
        let mut frame = Vec::new();

        let slot = writer.frame_at(0, 24, 16, pattern(0));
        let read = mapping.copy_slot_sized(slot, |w, h| (w, h) == (24, 16), &mut frame);
        assert!(
            matches!(
                read,
                Read::Whole {
                    width: 24,
                    height: 16,
                    ..
                }
            ),
            "{read:?}"
        );

        let mut want = vec![0; 24 * 16 * 4];
        pattern(0)(&mut want);
        assert_eq!(frame, want);

        assert_eq!(
            mapping.copy_slot(slot, &mut frame),
            Read::Refused(Refusal::Size {
                width: 24,
                height: 16
            })
        );
        let slot = writer.frame_claiming(1, 65, 16, |_| {});
        assert_eq!(
            mapping.copy_slot_sized(slot, |_, _| true, &mut frame),
            Read::Refused(Refusal::Size {
                width: 65,
                height: 16
            })
        );
        let slot = writer.frame_claiming(2, 0, 16, |_| {});
        assert!(matches!(
            mapping.copy_slot_sized(slot, |_, _| true, &mut frame),
            Read::Refused(Refusal::Size { .. })
        ));
    }

    #[test]
    fn a_slot_past_the_second_is_refused() {
        let (mapping, mut writer) = session(16, 16);
        let mut frame = Vec::new();
        writer.frame(0, pattern(0));

        for slot in [2, 3, u32::MAX] {
            assert_eq!(
                mapping.copy_slot(slot, &mut frame),
                Read::Refused(Refusal::NoSuchSlot(slot))
            );
        }
    }
}
