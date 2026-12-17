//! The renderer's side, behind the `writer` feature rox's own build never turns on.
//! It checks the file's size and header against its spec before it writes.

use std::sync::atomic::{Ordering, fence};

use crate::layout::{self, slot};
use crate::map::{Handle, os};
use crate::{Error, Spec, clock_ns};

pub struct Writer {
    view: os::View,
    spec: Spec,
}

// SAFETY: the view is a raw region written only through `&mut self`.
unsafe impl Send for Writer {}

impl Writer {
    /// # Safety
    ///
    /// No other writer, in this process or another, maps the same file for the writer's life.
    pub unsafe fn open(handle: Handle<'_>, spec: Spec) -> Result<Writer, Error> {
        // SAFETY: the caller's contract.
        let view = unsafe { os::map_writable(handle, &spec)? };

        // SAFETY: the view is `spec.bytes()` long, which is more than the
        // header, and page-aligned.
        if !unsafe { layout::header_matches(view.base(), &spec) } {
            return Err(Error::Mismatch);
        }

        Ok(Writer { view, spec })
    }

    /// Seqlock: the counter goes odd, `draw` fills the pixels, the stamp goes in, the counter goes even.
    pub fn frame(&mut self, n: u64, draw: impl FnOnce(&mut [u8])) -> u32 {
        let (width, height) = (self.spec.width(), self.spec.height());
        self.frame_claiming(n, width, height, draw)
    }

    pub fn frame_at(
        &mut self,
        n: u64,
        width: u32,
        height: u32,
        draw: impl FnOnce(&mut [u8]),
    ) -> u32 {
        let width = width.clamp(1, self.spec.width());
        let height = height.clamp(1, self.spec.height());
        let len = width as usize * height as usize * layout::PIXEL as usize;

        self.frame_claiming(n, width, height, |pixels| draw(&mut pixels[..len]))
    }

    pub(crate) fn frame_claiming(
        &mut self,
        n: u64,
        width: u32,
        height: u32,
        draw: impl FnOnce(&mut [u8]),
    ) -> u32 {
        let slot = u32::from(n % 2 == 1);
        let at = self.spec.slot_offset(slot).unwrap_or(layout::HEADER_BYTES);
        let len = self.spec.pixel_bytes();
        let base = self.view.base_mut();

        let writing = n.wrapping_mul(2).wrapping_add(1);
        let whole = writing.wrapping_add(1);

        // SAFETY: `at` is a 4096-aligned slot start inside the view, so the header fields are in bounds.
        unsafe {
            layout::store_u64(base, at + slot::SEQ, writing);
        }

        // Keeps the odd counter ahead of every write to the slot.
        fence(Ordering::Release);

        // SAFETY: the pixels lie inside the slot by the spec's arithmetic, and `open`'s contract makes
        // this the only writer, so the `&mut` is unique.
        unsafe {
            layout::store_u32(base, at + slot::WIDTH, width);
            layout::store_u32(base, at + slot::HEIGHT, height);
            draw(std::slice::from_raw_parts_mut(
                base.add(at + slot::PIXELS),
                len,
            ));
            layout::store_u64(base, at + slot::STAMP_NS, clock_ns());
        }

        // Keeps every write to the slot ahead of the even counter.
        fence(Ordering::Release);

        // SAFETY: as the first counter store.
        unsafe {
            layout::store_u64(base, at + slot::SEQ, whole);
        }

        slot
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Mapping;

    #[test]
    fn a_writer_told_another_size_refuses() {
        let mapping = Mapping::create(Spec::new(32, 32).unwrap()).unwrap();

        for other in [Spec::new(16, 32).unwrap(), Spec::new(32, 48).unwrap()] {
            // SAFETY: nothing maps the file for writing, and the open fails.
            let opened = unsafe { Writer::open(mapping.child_handle(), other) };
            assert!(matches!(opened, Err(Error::Mismatch)));
        }
    }

    #[test]
    fn a_block_short_of_whole_pages_opens() {
        // 20,480 bytes. macOS hands back the next 16 KiB up on Apple silicon.
        let spec = Spec::new(32, 32).unwrap();
        let mapping = Mapping::create(spec).unwrap();

        // SAFETY: nothing else maps the file for writing.
        let opened = unsafe { Writer::open(mapping.child_handle(), spec) };
        assert!(opened.is_ok());
    }
}
