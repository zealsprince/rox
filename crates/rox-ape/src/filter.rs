//! The adaptive filters of the levels above Fast. They take nearly all of the time.

use std::cmp::Ordering;
use std::fmt::Debug;

use crate::{Format, Level};

/// The integers a stream is computed in: 32 bits for samples of up to 24, else 64. All of it
/// wraps, as the encoder's does.
pub trait Int: Copy + Debug + Default + From<i32> + Ord + Send {
    type Weights: Weights<Self>;

    /// Truncates.
    fn new(value: i64) -> Self;
    fn wide(self) -> i64;
    fn add(self, other: Self) -> Self;
    fn sub(self, other: Self) -> Self;
    fn mul(self, other: Self) -> Self;
    fn shr(self, bits: u32) -> Self;
}

macro_rules! int {
    ($int:ty, $weights:ty) => {
        impl Int for $int {
            type Weights = $weights;

            #[inline]
            fn new(value: i64) -> Self {
                value as Self
            }
            #[inline]
            fn wide(self) -> i64 {
                self as i64
            }
            #[inline]
            fn add(self, other: Self) -> Self {
                self.wrapping_add(other)
            }
            #[inline]
            fn sub(self, other: Self) -> Self {
                self.wrapping_sub(other)
            }
            #[inline]
            fn mul(self, other: Self) -> Self {
                self.wrapping_mul(other)
            }
            #[inline]
            fn shr(self, bits: u32) -> Self {
                self >> bits
            }
        }
    };
}

int!(i32, Narrow);
int!(i64, Wide);

/// The weights of a filter, a multiple of 16, all zero at first.
pub trait Weights<T>: Clone + Debug + Send {
    fn new(order: usize) -> Self;
    fn reset(&mut self);

    /// The sum of the weights times `history`, and moves each weight by its delta, against the
    /// sign of the residual. One pass does both: the weights are in the processor already.
    fn turn(&mut self, history: &[i16], deltas: &[i16], residual: Ordering) -> T;
}

/// Not inlined: on its own, the compiler knows that the three slices are apart.
#[inline(never)]
fn turn<W: Weight<T>, T: Int>(
    weights: &mut [W],
    history: &[i16],
    deltas: &[i16],
    residual: Ordering,
) -> T {
    // Sixteen at a time, in two short loops the compiler turns into SIMD.
    #[inline(always)]
    fn pass<W: Weight<T>, T: Int>(
        weights: &mut [W],
        history: &[i16],
        deltas: &[i16],
        moved: impl Fn(W, i16) -> W,
    ) -> T {
        let mut sum = T::default();
        let weights = weights.as_chunks_mut::<16>().0.iter_mut();
        let history = history.as_chunks::<16>().0;
        let deltas = deltas.as_chunks::<16>().0;
        for ((weights, history), deltas) in weights.zip(history).zip(deltas) {
            sum = sum.add(W::products(weights, history));
            for (weight, delta) in weights.iter_mut().zip(deltas) {
                *weight = moved(*weight, *delta);
            }
        }
        sum
    }

    match residual {
        Ordering::Less => pass(weights, history, deltas, W::add),
        Ordering::Equal => pass(weights, history, deltas, |weight, _| weight),
        Ordering::Greater => pass(weights, history, deltas, W::sub),
    }
}

trait Weight<T>: Copy {
    fn products(weights: &[Self; 16], history: &[i16; 16]) -> T;
    fn add(self, delta: i16) -> Self;
    fn sub(self, delta: i16) -> Self;
}

impl<T: Int> Weight<T> for i16 {
    /// Their sum in 32 bits.
    #[inline(always)]
    fn products(weights: &[i16; 16], history: &[i16; 16]) -> T {
        let products = weights.iter().zip(history);
        let sum = products.fold(0i32, |sum, (weight, past)| {
            sum.wrapping_add(i32::from(*weight) * i32::from(*past))
        });
        T::from(sum)
    }

    #[inline(always)]
    fn add(self, delta: i16) -> i16 {
        self.wrapping_add(delta)
    }

    #[inline(always)]
    fn sub(self, delta: i16) -> i16 {
        self.wrapping_sub(delta)
    }
}

impl Weight<i64> for i32 {
    /// Each in 32 bits, and their sum in 64.
    #[inline(always)]
    fn products(weights: &[i32; 16], history: &[i16; 16]) -> i64 {
        let products = weights.iter().zip(history);
        let products = products.map(|(weight, past)| weight.wrapping_mul((*past).into()));
        products.map(i64::from).sum()
    }

    #[inline(always)]
    fn add(self, delta: i16) -> i32 {
        self.wrapping_add(delta.into())
    }

    #[inline(always)]
    fn sub(self, delta: i16) -> i32 {
        self.wrapping_sub(delta.into())
    }
}

/// For samples of up to 24 bits.
#[derive(Clone, Debug)]
pub struct Narrow(Box<[i16]>);

impl Weights<i32> for Narrow {
    fn new(order: usize) -> Self {
        Narrow(vec![0; order].into())
    }

    fn reset(&mut self) {
        self.0.fill(0);
    }

    fn turn(&mut self, history: &[i16], deltas: &[i16], residual: Ordering) -> i32 {
        turn(&mut self.0, history, deltas, residual)
    }
}

/// For 32-bit samples. The weights have 32 bits and the sum 64, which takes four times as long. But
/// they're hardly ever above 16 bits, nor sixteen products above 32, save for those of the latest
/// outputs. So the weights before `split` are in `small`, summed as fast as above, and the
/// others in `large`.
#[derive(Clone, Debug)]
pub struct Wide {
    small: Box<[i16]>,
    large: Box<[i32]>,
    split: usize,
    /// How many turns until the split is looked at again.
    left: i32,
}

impl Wide {
    const TURNS: i32 = 128;

    #[cold]
    fn settle(&mut self) {
        let small = self.small[..self.split].iter();
        for (large, small) in self.large.iter_mut().zip(small) {
            *large = (*small).into();
        }

        // A turn moves the latest weights by 32, 16 and six times 8, and the others by 4.
        const ONE: i32 = i16::MAX as i32 - 32 * Wide::TURNS;
        const SIXTEEN: i32 = u16::MAX as i32 - 128 * Wide::TURNS;
        let fits = |weights: &[i32; 16]| {
            let within = weights.iter().all(|weight| (-ONE..=ONE).contains(weight));
            within && weights.iter().map(|weight| weight.abs()).sum::<i32>() <= SIXTEEN
        };
        let chunks = self.large.as_chunks::<16>().0;
        self.split = 16 * chunks.iter().take_while(|weights| fits(weights)).count();
        self.left = Self::TURNS;

        let small = self.small[..self.split].iter_mut();
        for (small, large) in small.zip(&self.large) {
            *small = *large as i16;
        }
    }
}

impl Weights<i64> for Wide {
    fn new(order: usize) -> Self {
        Wide {
            small: vec![0; order].into(),
            large: vec![0; order].into(),
            split: 0,
            left: 0,
        }
    }

    fn reset(&mut self) {
        self.large.fill(0);
        (self.split, self.left) = (0, 0);
    }

    fn turn(&mut self, history: &[i16], deltas: &[i16], residual: Ordering) -> i64 {
        if self.left == 0 {
            self.settle();
        }
        self.left -= 1;
        let (old_history, history) = history.split_at(self.split);
        let (old_deltas, deltas) = deltas.split_at(self.split);
        let small = &mut self.small[..self.split];
        let large = &mut self.large[self.split..];
        let sum: i64 = turn(small, old_history, old_deltas, residual);
        sum + turn::<_, i64>(large, history, deltas, residual)
    }
}

/// How many values go by between two moves of the history.
const WINDOW: usize = 512;

/// Those of one channel, in the order an encoder applies them.
pub fn filters<T: Int>(Format { level, version, .. }: Format) -> Vec<Filter<T>> {
    let filters: &[(usize, u32)] = match level {
        Level::Fast => &[],
        Level::Normal => &[(16, 11)],
        Level::High => &[(64, 11)],
        Level::ExtraHigh => &[(256, 13), (32, 10)],
        Level::Insane => &[(1024 + 256, 15), (256, 13), (16, 11)],
    };
    let filter = |&(order, shift)| Filter::new(order, shift, version < 3980);
    filters.iter().map(filter).collect()
}

/// Turns the channel's next values back into what the encoder put through `filters`, and says
/// whether one of them is forked.
pub fn undo<T: Int>(filters: &mut [Filter<T>], values: &mut [T]) -> bool {
    for filter in filters.iter_mut().rev() {
        for value in &mut *values {
            *value = filter.undo(*value);
        }
    }
    filters.iter().any(|filter| filter.forked)
}

#[derive(Clone, Debug)]
pub struct Filter<T: Int> {
    shift: u32,
    /// Before 3.98 the deltas followed another rule.
    old: bool,
    /// Rounds in 64 bits. See `Predictor::set_interim`.
    pub interim: bool,
    /// Whether that has made a difference since `reset`.
    forked: bool,
    order: usize,
    weights: T::Weights,
    /// The latest outputs, saturated to 16 bits, before `at`.
    history: Box<[i16]>,
    /// What each of them moves its weight by.
    deltas: Box<[i16]>,
    at: usize,
    average: T,
}

impl<T: Int> Filter<T> {
    /// `order` weights, a multiple of 16.
    fn new(order: usize, shift: u32, old: bool) -> Self {
        Filter {
            shift,
            old,
            interim: false,
            forked: false,
            order,
            weights: Weights::new(order),
            history: vec![0; order + WINDOW].into(),
            deltas: vec![0; order + WINDOW].into(),
            at: order,
            average: T::default(),
        }
    }

    /// Back to the state a frame starts in.
    pub fn reset(&mut self) {
        self.forked = false;
        self.weights.reset();
        self.history[..self.order].fill(0);
        self.deltas[..self.order].fill(0);
        self.at = self.order;
        self.average = T::default();
    }

    #[inline]
    fn undo(&mut self, residual: T) -> T {
        let past = self.at - self.order..self.at;
        let (history, deltas) = (&self.history[past.clone()], &self.deltas[past]);
        let sum = (self.weights).turn(history, deltas, residual.cmp(&T::default()));
        let half = 1 << (self.shift - 1);
        let plain = sum.add(T::new(half)).shr(self.shift);
        let wide = T::new(sum.wide().wrapping_add(half) >> self.shift);
        self.forked |= plain != wide;
        let prediction = if self.interim { wide } else { plain };
        let value = residual.add(prediction);
        self.push(value);
        value
    }

    #[inline]
    fn push(&mut self, value: T) {
        let at = self.at;
        let clamped = value.wide().clamp(i16::MIN.into(), i16::MAX.into());
        self.history[at] = clamped as i16;

        let (size, aged): (i16, &[usize]) = match self.old {
            false => (self.size(value), &[1, 2, 8]),
            true => (if value == T::default() { 0 } else { 4 }, &[4, 8]),
        };
        // Bit 31 at either width, which isn't always the sign of 64 bits.
        let negative = (value.wide() as i32) < 0;
        self.deltas[at] = if negative { size } else { -size };
        for age in aged {
            self.deltas[at - age] >>= 1;
        }

        self.at += 1;
        if self.at == self.history.len() {
            self.history.copy_within(WINDOW.., 0);
            self.deltas.copy_within(WINDOW.., 0);
            self.at = self.order;
        }
    }

    /// How large a value is next to the running average, which it updates.
    #[inline]
    fn size(&mut self, value: T) -> i16 {
        let average = self.average;
        let size = match value < T::default() {
            true => T::default().sub(value),
            false => value,
        };
        // Rounding toward zero.
        self.average = average.add(T::new(size.sub(average).wide() / 16));

        if size > average.mul(T::new(3)) {
            32
        } else if size > T::new(average.mul(T::new(4)).wide() / 3) {
            16
        } else if size > T::default() {
            8
        } else {
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `Wide` splits its weights between two sizes, which nothing may tell from the outside.
    #[test]
    fn weights_of_32_bits_sum_and_move_as_if_they_were_all_large() {
        let mut seed = 7u32;
        let mut random = move || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as i32
        };
        const ORDER: usize = 64;
        let mut weights = <Wide as Weights<i64>>::new(ORDER);
        let mut plain = [0i32; ORDER];
        let mut splits = Vec::new();
        for turn in 0..40_000 {
            // Loud for a while, then not. The weights drift one way, then back.
            let loud = turn / 5_000 % 2 == 0;
            let history: [i16; ORDER] = std::array::from_fn(|_| match loud {
                true => [i16::MIN, i16::MAX][random() as usize % 2],
                false => random() as i16,
            });
            let deltas: [i16; ORDER] = std::array::from_fn(|at| {
                let most = match ORDER - at {
                    1 => 32,
                    2 => 16,
                    3..=8 => 8,
                    _ => 4,
                };
                if random() % 8 == 0 { -most } else { most }
            });
            let residual = match turn / 10_000 % 2 {
                _ if random() % 64 == 0 => Ordering::Equal,
                0 => Ordering::Less,
                _ => Ordering::Greater,
            };

            let products = plain.iter().zip(&history);
            let sum: i64 = products
                .map(|(weight, past)| i64::from(weight.wrapping_mul((*past).into())))
                .sum();
            for (weight, delta) in plain.iter_mut().zip(&deltas) {
                *weight = match residual {
                    Ordering::Less => *weight + i32::from(*delta),
                    Ordering::Equal => *weight,
                    Ordering::Greater => *weight - i32::from(*delta),
                };
            }
            assert_eq!(weights.turn(&history, &deltas, residual), sum, "{turn}");
            splits.push(weights.split);
        }
        splits.sort_unstable();
        splits.dedup();
        assert!(splits.len() > 2 && splits.contains(&ORDER), "{splits:?}");
    }
}
