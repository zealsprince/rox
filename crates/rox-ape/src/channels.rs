//! The encoder codes a pair of channels as their middle and their difference. This undoes it.

use crate::Error;

/// `block` holds a value per channel, and comes out as samples in the order WAV has them, signed
/// at 8 bits too. A 16-bit sample that doesn't fit is damage.
#[inline]
pub fn unpair(block: &mut [i32], bits: u16) -> Result<(), Error> {
    match bits {
        8 => {
            unpair_stereo(block);
            for value in block {
                *value = i32::from(*value as i8);
            }
        }

        16 => {
            unpair_surround(block);
            let mut fits = true;
            for value in block {
                let sample = i32::from(*value as i16);
                fits &= sample == *value;
                *value = sample;
            }
            if !fits {
                return Err(Error::Frame);
            }
        }

        24 => {
            unpair_surround(block);
            for value in block {
                *value = *value << 8 >> 8;
            }
        }

        _ => unpair_stereo(block),
    }
    Ok(())
}

/// At 8 and 32 bits, more than two channels aren't paired.
#[inline]
fn unpair_stereo(block: &mut [i32]) {
    if let [x, y] = block {
        unpair_two(x, y);
    }
}

/// Front, surround and rear channels are paired. The centre and the subwoofer aren't.
#[inline]
fn unpair_surround(block: &mut [i32]) {
    match block {
        [x, y] => unpair_two(x, y),
        [x0, y0, x1, y1] => {
            unpair_two(x0, y0);
            unpair_two(x1, y1);
        }
        [x0, y0, _, _, x1, y1, rest @ ..] => {
            unpair_two(x0, y0);
            unpair_two(x1, y1);
            if let [x2, y2, ..] = rest {
                unpair_two(x2, y2);
            }
        }
        _ => {}
    }
}

#[inline]
fn unpair_two(x: &mut i32, y: &mut i32) {
    let first = x.wrapping_sub(*y / 2);
    *y = first.wrapping_add(*y);
    *x = first;
}
