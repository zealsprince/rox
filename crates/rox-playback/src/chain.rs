//! The DSP chain: runs on the decode thread before the ring push, never in the RT callback.

/// Allocate at construction and reset, never in `process`.
/// Zero-latency only: no lookahead or group delay, or the position clock lies.
pub trait Node: Send {
    fn reset(&mut self, rate: u32);
    fn process(&mut self, buf: &mut [f32]);
}

pub struct Chain {
    nodes: Vec<Box<dyn Node>>,
    rate: u32,
}

impl Chain {
    pub fn new() -> Self {
        Chain {
            nodes: Vec::new(),
            rate: 0,
        }
    }

    pub fn reset(&mut self, rate: u32) {
        self.rate = rate;
        for node in &mut self.nodes {
            node.reset(rate);
        }
    }

    pub fn push(&mut self, mut node: Box<dyn Node>) {
        node.reset(self.rate);
        self.nodes.push(node);
    }

    pub fn process(&mut self, buf: &mut [f32]) {
        for node in &mut self.nodes {
            node.process(buf);
        }
    }
}

impl Default for Chain {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Affine {
        gain: f32,
        offset: f32,
        rate: u32,
    }

    impl Node for Affine {
        fn reset(&mut self, rate: u32) {
            self.rate = rate;
        }
        fn process(&mut self, buf: &mut [f32]) {
            for s in buf {
                *s = *s * self.gain + self.offset;
            }
        }
    }

    #[test]
    fn empty_chain_is_bit_exact_passthrough() {
        let mut chain = Chain::new();
        chain.reset(48000);
        let original = vec![0.1f32, -0.5, 1.0, f32::MIN_POSITIVE];
        let mut buf = original.clone();
        chain.process(&mut buf);
        assert_eq!(buf, original, "bypass rule: empty chain changes nothing");
    }

    #[test]
    fn nodes_process_in_chain_order() {
        let mut chain = Chain::new();
        chain.reset(48000);

        chain.push(Box::new(Affine {
            gain: 1.0,
            offset: 1.0,
            rate: 0,
        }));
        chain.push(Box::new(Affine {
            gain: 2.0,
            offset: 0.0,
            rate: 0,
        }));
        let mut buf = vec![0.0f32, 0.5];
        chain.process(&mut buf);
        assert_eq!(buf, vec![2.0, 3.0]);
    }

    #[test]
    fn push_resets_arriving_node_to_chain_rate() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering};

        struct RateProbe(Arc<AtomicU32>);
        impl Node for RateProbe {
            fn reset(&mut self, rate: u32) {
                self.0.store(rate, Ordering::Relaxed);
            }
            fn process(&mut self, _buf: &mut [f32]) {}
        }

        let seen = Arc::new(AtomicU32::new(0));
        let mut chain = Chain::new();
        chain.reset(44100);

        chain.push(Box::new(RateProbe(seen.clone())));
        assert_eq!(seen.load(Ordering::Relaxed), 44100);
        chain.reset(96000);
        assert_eq!(seen.load(Ordering::Relaxed), 96000);
    }
}
