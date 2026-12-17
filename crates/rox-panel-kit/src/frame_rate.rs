//! The frame rate readout a visual panel can show in its corner. It reads counters the frame path
//! keeps anyway, a few times a second on a timer of its own, so a panel with it off pays nothing
//! and one with it on never touches a frame for it.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use gpui::{Context, Div, SharedString, Task, div, prelude::*, px};
use rox_design::{palette, tokens};

/// Often enough to follow a change, seldom enough that the digits can be read.
pub const TICK: Duration = Duration::from_millis(250);

/// What one rate averages over, so a single late frame doesn't swing the digits.
const SPAN: Duration = Duration::from_secs(1);

/// A counter's rate over the last [`SPAN`].
#[derive(Default)]
pub struct Rate {
    samples: VecDeque<(Instant, u64)>,
}

impl Rate {
    /// Takes the counter as it stands. A count below the last one is a counter that started over,
    /// and the span starts over with it. There's no rate until a second sample lands.
    pub fn sample(&mut self, at: Instant, count: u64) -> Option<f32> {
        if self.samples.back().is_some_and(|&(_, last)| count < last) {
            self.samples.clear();
        }
        self.samples.push_back((at, count));

        while self.samples.len() > 2 && at.saturating_duration_since(self.samples[1].0) >= SPAN {
            self.samples.pop_front();
        }

        let &(from, first) = self.samples.front()?;
        let span = at.saturating_duration_since(from).as_secs_f32();
        (span > 0.0).then(|| (count - first) as f32 / span)
    }
}

/// The numbers a readout shows: whole rates first, then running totals as given.
#[derive(Default)]
pub struct Readout {
    rates: Vec<Rate>,
    values: Option<Vec<u64>>,
}

impl Readout {
    /// True when what the readout shows changed, which is the only time the panel needs drawing.
    pub fn sample(&mut self, at: Instant, counters: &[u64], totals: &[u64]) -> bool {
        self.rates.resize_with(counters.len(), Rate::default);

        // Every rate takes its sample before any is missed, or one would fall a tick behind.
        let rates: Vec<Option<f32>> = self
            .rates
            .iter_mut()
            .zip(counters)
            .map(|(rate, &count)| rate.sample(at, count))
            .collect();

        let values = rates
            .into_iter()
            .map(|rate| rate.map(|per_second| per_second.round() as u64))
            .collect::<Option<Vec<u64>>>()
            .map(|mut values| {
                values.extend_from_slice(totals);
                values
            });

        let changed = values != self.values;
        self.values = values;
        changed
    }

    pub fn values(&self) -> Option<&[u64]> {
        self.values.as_deref()
    }
}

/// Runs `read` every [`TICK`] for as long as the task is held.
pub fn ticking<V: 'static>(
    cx: &mut Context<V>,
    read: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            cx.background_executor().timer(TICK).await;
            if this.update(cx, |this, cx| read(this, cx)).is_err() {
                break;
            }
        }
    })
}

/// Top left, clear of the preset banner and the controls a Milkdrop panel keeps at the bottom.
/// `held` names the limit holding the rate, when one does.
pub fn chip(head: SharedString, detail: SharedString, held: Option<SharedString>) -> Div {
    div()
        .absolute()
        .left(tokens::SPACE_MD)
        .top(tokens::SPACE_MD)
        .flex()
        .flex_col()
        .px(tokens::SPACE_SM)
        .py(px(2.))
        .rounded(tokens::RADIUS)
        // Opaque and bordered, as the cue labels are: a panel's surface opacity would
        // let a light frame show through and wash the chip out.
        .bg(palette::bg_menu_opaque())
        .border_1()
        .border_color(palette::border())
        .text_xs()
        .text_color(palette::text())
        .child(head)
        .child(div().text_color(palette::text_muted()).child(detail))
        .children(held.map(|held| div().text_color(palette::text_muted()).child(held)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_steady_counter_reads_as_its_rate_once_a_second_sample_lands() {
        let start = Instant::now();
        let mut rate = Rate::default();

        assert_eq!(rate.sample(start, 0), None, "one sample is no rate");
        for tick in 1..=12u64 {
            let at = after(start, tick * 250);
            let read = rate.sample(at, tick * 15).unwrap();
            assert!((read - 60.0).abs() < 1e-3, "tick {tick}: {read}");
        }
    }

    #[test]
    fn the_rate_follows_a_change_within_its_span() {
        let start = Instant::now();
        let mut rate = Rate::default();
        let mut count = 0;

        for tick in 0..=8u64 {
            rate.sample(after(start, tick * 250), count);
            count += 15;
        }

        // Down to 30 a second: half the span in, the rate is between the two.
        count -= 15;
        let mut reads = Vec::new();
        for tick in 9..=16u64 {
            count += 7;
            reads.push(rate.sample(after(start, tick * 250), count).unwrap());
        }
        assert!(reads[1] > 28.0 && reads[1] < 60.0, "{reads:?}");
        let settled = *reads.last().unwrap();
        assert!((settled - 28.0).abs() < 1e-3, "{settled}");
    }

    #[test]
    fn a_counter_that_starts_over_starts_the_span_over() {
        let start = Instant::now();
        let mut rate = Rate::default();
        rate.sample(start, 500);
        rate.sample(after(start, 250), 515);

        assert_eq!(rate.sample(after(start, 500), 3), None);
        let read = rate.sample(after(start, 750), 18).unwrap();
        assert!((read - 60.0).abs() < 1e-3, "{read}");
    }

    #[test]
    fn a_stopped_counter_reads_zero() {
        let start = Instant::now();
        let mut rate = Rate::default();
        rate.sample(start, 40);

        for tick in 1..=6u64 {
            assert_eq!(rate.sample(after(start, tick * 250), 40), Some(0.0));
        }
    }

    #[test]
    fn a_readout_rounds_its_rates_and_says_when_it_changed() {
        let start = Instant::now();
        let mut readout = Readout::default();

        assert!(!readout.sample(start, &[0, 0], &[0]), "nothing to show yet");
        assert_eq!(readout.values(), None);

        assert!(readout.sample(after(start, 250), &[15, 10], &[0]));
        assert_eq!(readout.values(), Some(&[60, 40, 0][..]));

        assert!(
            !readout.sample(after(start, 500), &[30, 20], &[0]),
            "the same digits"
        );
        assert!(
            readout.sample(after(start, 750), &[45, 30], &[2]),
            "a total moved"
        );
        assert_eq!(readout.values(), Some(&[60, 40, 2][..]));
    }

    #[test]
    fn every_rate_samples_even_when_an_earlier_one_has_none() {
        let start = Instant::now();
        let mut readout = Readout::default();
        readout.sample(start, &[100, 0], &[]);
        readout.sample(after(start, 250), &[115, 15], &[]);

        // The first counter starts over and has no rate this tick. The second still samples.
        assert!(readout.sample(after(start, 500), &[0, 30], &[]));
        assert_eq!(readout.values(), None);
        readout.sample(after(start, 750), &[15, 45], &[]);
        assert_eq!(readout.values(), Some(&[60, 60][..]));
    }
}
