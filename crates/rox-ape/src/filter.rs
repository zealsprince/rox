//! The adaptive filters of the levels above Fast. They take nearly all of the time.

use std::cmp::Ordering;
use std::fmt::Debug;
use std::ops::ShrAssign;

/// The integers a stream is computed in: 32 bits for samples of up to 24, else 64. All of it
/// wraps, as the encoder's does.
pub trait Int: Copy + Debug + Default + Ord {
    /// What a filter remembers. The wide one still only holds 16-bit values in its history.
    type Cell: Copy + Debug + Default + From<i16> + ShrAssign<u32>;

    /// Truncates.
    fn new(value: i64) -> Self;
    fn wide(self) -> i64;
    fn add(self, other: Self) -> Self;
    fn sub(self, other: Self) -> Self;
    fn mul(self, other: Self) -> Self;
    fn shr(self, bits: u32) -> Self;

    /// The sum of `weights` times `history`, and moves each weight by its delta, against the
    /// sign of the residual. One pass does both: the weights are in the processor already.
    fn turn(
        weights: &mut [Self::Cell],
        history: &[Self::Cell],
        deltas: &[Self::Cell],
        residual: Ordering,
    ) -> Self;
}

macro_rules! int {
    ($int:ty, $cell:ty) => {
        impl Int for $int {
            type Cell = $cell;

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

            fn turn(
                weights: &mut [$cell],
                history: &[$cell],
                deltas: &[$cell],
                residual: Ordering,
            ) -> Self {
                // Sixteen at a time, in two short loops the compiler turns into SIMD.
                #[inline(always)]
                fn pass(
                    weights: &mut [$cell],
                    history: &[$cell],
                    deltas: &[$cell],
                    moved: impl Fn($cell, $cell) -> $cell,
                ) -> $int {
                    let mut sum: $int = 0;
                    let weights = weights.as_chunks_mut::<16>().0.iter_mut();
                    let history = history.as_chunks::<16>().0;
                    let deltas = deltas.as_chunks::<16>().0;
                    for ((weights, history), deltas) in weights.zip(history).zip(deltas) {
                        let mut part: $int = 0;
                        for (weight, past) in weights.iter().zip(history) {
                            // In 32 bits at either width.
                            let product = i32::from(*weight).wrapping_mul(i32::from(*past));
                            part = part.wrapping_add(product.into());
                        }
                        sum = sum.wrapping_add(part);
                        for (weight, delta) in weights.iter_mut().zip(deltas) {
                            *weight = moved(*weight, *delta);
                        }
                    }
                    sum
                }

                match residual {
                    Ordering::Less => pass(weights, history, deltas, <$cell>::wrapping_add),
                    Ordering::Equal => pass(weights, history, deltas, |weight, _| weight),
                    Ordering::Greater => pass(weights, history, deltas, <$cell>::wrapping_sub),
                }
            }
        }
    };
}

int!(i32, i16);
int!(i64, i32);

/// How many values go by between two moves of the history.
const WINDOW: usize = 512;

#[derive(Clone, Debug)]
pub struct Filter<T: Int> {
    shift: u32,
    /// Before 3.98 the deltas followed another rule.
    old: bool,
    /// Rounds in 64 bits. See `Predictor::set_interim`.
    pub interim: bool,
    /// Whether that has made a difference since `reset`.
    pub forked: bool,
    weights: Box<[T::Cell]>,
    /// The latest outputs, saturated to 16 bits, before `at`.
    history: Box<[T::Cell]>,
    /// What each of them moves its weight by.
    deltas: Box<[T::Cell]>,
    at: usize,
    average: T,
}

impl<T: Int> Filter<T> {
    /// `order` weights, a multiple of 16.
    pub fn new(order: usize, shift: u32, old: bool) -> Self {
        let zeros = |len| vec![T::Cell::default(); len].into_boxed_slice();
        Filter {
            shift,
            old,
            interim: false,
            forked: false,
            weights: zeros(order),
            history: zeros(order + WINDOW),
            deltas: zeros(order + WINDOW),
            at: order,
            average: T::default(),
        }
    }

    /// Back to the state a frame starts in.
    pub fn reset(&mut self) {
        self.forked = false;
        let order = self.weights.len();
        self.weights.fill(T::Cell::default());
        self.history[..order].fill(T::Cell::default());
        self.deltas[..order].fill(T::Cell::default());
        self.at = order;
        self.average = T::default();
    }

    #[inline]
    pub fn undo(&mut self, residual: T) -> T {
        let past = self.at - self.weights.len()..self.at;
        let sum = T::turn(
            &mut self.weights,
            &self.history[past.clone()],
            &self.deltas[past],
            residual.cmp(&T::default()),
        );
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
        self.history[at] = T::Cell::from(clamped as i16);

        let (size, aged): (i16, &[usize]) = match self.old {
            false => (self.size(value), &[1, 2, 8]),
            true => (if value == T::default() { 0 } else { 4 }, &[4, 8]),
        };
        // Bit 31 at either width, which isn't always the sign of 64 bits.
        let negative = (value.wide() as i32) < 0;
        self.deltas[at] = T::Cell::from(if negative { size } else { -size });
        for age in aged {
            self.deltas[at - age] >>= 1;
        }

        self.at += 1;
        if self.at == self.history.len() {
            self.history.copy_within(WINDOW.., 0);
            self.deltas.copy_within(WINDOW.., 0);
            self.at = self.weights.len();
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
