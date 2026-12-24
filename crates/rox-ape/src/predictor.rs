//! Predicts each sample from the ones before it and from the other channel.

use crate::filter::{Filter, Int};
use crate::{Format, Level};

/// What the weights of a channel's own past start a frame at.
const START: [i32; 4] = [360, 317, -109, 98];
/// Zero moves no weight, except before 3.95, where it moved them as any positive value did.
const ZERO_SIGN: i32 = -1;

#[derive(Clone, Debug)]
pub struct Predictor<T: Int> {
    /// In the order an encoder applies them.
    filters: Vec<Filter<T>>,
    /// Before 3.95 a channel only looked at its own past.
    old: bool,
    /// Computes in 64 bits whatever `T` is.
    interim: bool,
    /// Whether that has made a difference since `reset`.
    forked: bool,
    own: Stage<T, 4>,
    other: Stage<T, 5>,
    /// The latest value with only the leaky sum left to undo.
    last: T,
    own_leak: Leak,
    other_leak: Leak,
}

impl<T: Int> Predictor<T> {
    pub fn new(Format { level, version, .. }: Format) -> Self {
        let filters: &[(usize, u32)] = match level {
            Level::Fast => &[],
            Level::Normal => &[(16, 11)],
            Level::High => &[(64, 11)],
            Level::ExtraHigh => &[(256, 13), (32, 10)],
            Level::Insane => &[(1024 + 256, 15), (256, 13), (16, 11)],
        };
        let filters = filters.iter();
        let mut predictor = Predictor {
            filters: filters
                .map(|&(order, shift)| Filter::new(order, shift, version < 3980))
                .collect(),
            old: version < 3950,
            interim: false,
            forked: false,
            own: Stage::default(),
            other: Stage::default(),
            last: T::default(),
            own_leak: Leak::default(),
            other_leak: Leak::default(),
        };
        predictor.reset();
        predictor
    }

    /// Versions 5.01 to 8.43 of the encoder computed parts of this in 64 bits for 24-bit samples,
    /// which comes out differently once loud ones overflow 32.
    pub fn set_interim(&mut self, interim: bool) {
        self.interim = interim;
        for filter in &mut self.filters {
            filter.interim = interim;
        }
    }

    pub fn is_forked(&self) -> bool {
        self.forked || self.filters.iter().any(|filter| filter.forked)
    }

    /// Back to the state a frame starts in.
    pub fn reset(&mut self) {
        self.forked = false;
        for filter in &mut self.filters {
            filter.reset();
        }
        self.own = Stage::default();
        self.own.weights = START.map(|weight| T::new(weight.into()));
        if self.old {
            self.own.signs = [ZERO_SIGN; 4];
        }
        self.other = Stage::default();
        self.last = T::default();
        self.own_leak = Leak::default();
        self.other_leak = Leak::default();
    }

    /// The channel's next sample, from its value and the other channel's latest sample.
    #[inline]
    pub fn undo(&mut self, value: i64, other: i32) -> i32 {
        let residual =
            (self.filters.iter_mut().rev()).fold(T::new(value), |value, filter| filter.undo(value));
        let direction = i32::from(residual < T::default()) - i32::from(residual > T::default());

        self.own.push(self.last, self.old);
        let prediction = if self.old {
            T::new(self.own.sum()).shr(9)
        } else {
            let other = self.other_leak.apply(other);
            self.other.push(other, false);
            let (own, other) = (self.own.sum(), self.other.sum());
            let plain = T::new(own).add(T::new(other).shr(1)).shr(10);
            let wide = T::new(own.wrapping_add(other >> 1) >> 10);
            self.forked |= plain != wide;
            if self.interim { wide } else { plain }
        };
        self.own.adapt(direction);
        self.other.adapt(direction);

        self.last = residual.add(prediction);
        self.own_leak.undo(self.last)
    }
}

/// Weighs the latest value of a channel and the steps between the ones before it.
#[derive(Clone, Copy, Debug)]
struct Stage<T: Int, const N: usize> {
    /// Latest first.
    past: [T; N],
    /// Which way each of `past` moves its weight.
    signs: [i32; N],
    weights: [T; N],
}

impl<T: Int, const N: usize> Default for Stage<T, N> {
    fn default() -> Self {
        Stage {
            past: [T::default(); N],
            signs: [0; N],
            weights: [T::default(); N],
        }
    }
}

impl<T: Int, const N: usize> Stage<T, N> {
    #[inline]
    fn push(&mut self, value: T, old: bool) {
        // Bit 31 at either width, which isn't always the sign of 64 bits.
        let sign = |value: T| match value == T::default() {
            true if old => ZERO_SIGN,
            true => 0,
            false => ((value.wide() as i32 >> 30) & 2) - 1,
        };
        let step = value.sub(self.past[0]);
        self.past.copy_within(..N - 1, 1);
        self.past[0] = value;
        self.past[1] = step;
        self.signs.copy_within(..N - 1, 1);
        self.signs[0] = sign(value);
        self.signs[1] = sign(step);
    }

    #[inline]
    fn sum(&self) -> i64 {
        let terms = self.past.iter().zip(&self.weights);
        terms.fold(0, |sum: i64, (value, weight)| {
            sum.wrapping_add(value.wide().wrapping_mul(weight.wide()))
        })
    }

    #[inline]
    fn adapt(&mut self, direction: i32) {
        for (weight, sign) in self.weights.iter_mut().zip(self.signs) {
            *weight = weight.add(T::new((sign * direction).into()));
        }
    }
}

/// Predicts a value as 31/32 of the last.
#[derive(Clone, Copy, Debug, Default)]
struct Leak(i32);

impl Leak {
    #[inline]
    fn apply<T: Int>(&mut self, value: i32) -> T {
        let out = T::new(value.into()).sub(self.prediction());
        self.0 = value;
        out
    }

    #[inline]
    fn undo<T: Int>(&mut self, value: T) -> i32 {
        self.0 = value.add(self.prediction()).wide() as i32;
        self.0
    }

    #[inline]
    fn prediction<T: Int>(&self) -> T {
        T::new(self.0.into()).mul(T::new(31)).shr(5)
    }
}
