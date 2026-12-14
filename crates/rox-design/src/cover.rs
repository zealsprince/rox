//! The colours a cover is made of: its pixels clustered in Oklab, each cluster kept with the share
//! of the cover it covers. Greys and black count as parts too, so a grade that reads these can
//! tell a black and white cover from a colourful one. What to paint with them is left to the
//! reader.

use gpui::Rgba;

use crate::palette;

pub const PARTS: usize = 8;

/// Under this many opaque samples there's no cover worth reading, only a margin.
const MIN_SAMPLES: usize = 64;

const ROUNDS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Part {
    pub lightness: f32,
    pub chroma: f32,
    pub hue: f32,
    /// The share of the cover, all parts summing to one.
    pub area: f32,
}

impl Part {
    const NONE: Part = Part {
        lightness: 0.5,
        chroma: 0.0,
        hue: 0.0,
        area: 0.0,
    };
}

/// Biggest first. Empty when there was no cover, or too little of one to read.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parts {
    parts: [Part; PARTS],
    count: usize,
}

impl Default for Parts {
    fn default() -> Parts {
        Parts {
            parts: [Part::NONE; PARTS],
            count: 0,
        }
    }
}

impl Parts {
    pub fn new(parts: &[Part]) -> Parts {
        let count = parts.len().min(PARTS);
        let mut held = [Part::NONE; PARTS];
        held[..count].copy_from_slice(&parts[..count]);

        Parts { parts: held, count }
    }

    pub fn as_slice(&self) -> &[Part] {
        &self.parts[..self.count]
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }
}

/// `rgba` is straight-alpha sRGB RGBA8, any size. Transparent pixels are margin and don't count.
pub fn parts(rgba: &[u8]) -> Parts {
    let mut samples = Vec::with_capacity(rgba.len() / 4);
    for pixel in rgba.as_chunks::<4>().0 {
        if pixel[3] < 128 {
            continue;
        }

        let lab = oklab(Rgba {
            r: f32::from(pixel[0]) / 255.0,
            g: f32::from(pixel[1]) / 255.0,
            b: f32::from(pixel[2]) / 255.0,
            a: 1.0,
        });
        // Shadow is the least of what a cover shows: it counts, but less than what's lit.
        let weight = 0.4 + 0.6 * smoothstep(0.08, 0.3, lab[0]);
        samples.push((lab, weight));
    }
    if samples.len() < MIN_SAMPLES {
        return Parts::default();
    }

    let total: f32 = samples.iter().map(|s| s.1).sum();
    let parts: Vec<Part> = kmeans(&samples, PARTS)
        .into_iter()
        .map(|(lab, weight)| Part {
            lightness: lab[0],
            chroma: lab[1].hypot(lab[2]),
            hue: lab[2].atan2(lab[1]),
            area: weight / total,
        })
        .collect();
    Parts::new(&parts)
}

type Lab = [f32; 3];

fn oklab(color: Rgba) -> Lab {
    let (l, c, h) = palette::rgba_to_oklch(color);
    [l, c * h.cos(), c * h.sin()]
}

fn distance(a: Lab, b: Lab) -> f32 {
    (a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)
}

fn scaled(lab: Lab, by: f32) -> Lab {
    [lab[0] * by, lab[1] * by, lab[2] * by]
}

fn added(a: Lab, b: Lab) -> Lab {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// Seeded farthest-first from the weighted mean, so a small vivid patch gets a centre of its own
/// instead of being averaged into the field around it.
fn kmeans(samples: &[(Lab, f32)], k: usize) -> Vec<(Lab, f32)> {
    let total: f32 = samples.iter().map(|s| s.1).sum();
    let mean = scaled(
        samples
            .iter()
            .fold([0.0; 3], |sum, (lab, w)| added(sum, scaled(*lab, *w))),
        1.0 / total,
    );

    let mut centres = vec![mean];
    while centres.len() < k {
        let farthest = samples
            .iter()
            .map(|(lab, w)| {
                let near = centres
                    .iter()
                    .map(|c| distance(*lab, *c))
                    .fold(f32::MAX, f32::min);
                (near * w.sqrt(), *lab)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match farthest {
            Some((apart, lab)) if apart > 1e-6 => centres.push(lab),
            _ => break,
        }
    }

    let mut weights = vec![0.0; centres.len()];
    for _ in 0..ROUNDS {
        let mut sums = vec![[0.0f32; 3]; centres.len()];
        weights.fill(0.0);

        for (lab, w) in samples {
            let nearest = (0..centres.len())
                .min_by(|&a, &b| distance(*lab, centres[a]).total_cmp(&distance(*lab, centres[b])))
                .unwrap_or(0);
            sums[nearest] = added(sums[nearest], scaled(*lab, *w));
            weights[nearest] += w;
        }

        for ((centre, sum), weight) in centres.iter_mut().zip(&sums).zip(&weights) {
            if *weight > 0.0 {
                *centre = scaled(*sum, 1.0 / weight);
            }
        }
    }

    let mut clusters: Vec<(Lab, f32)> = centres
        .into_iter()
        .zip(weights)
        .filter(|(_, weight)| *weight > 0.0)
        .collect();
    clusters.sort_by(|a, b| b.1.total_cmp(&a.1));
    clusters
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(rgba: [u8; 4]) -> Vec<u8> {
        rgba.repeat(128 * 128)
    }

    #[test]
    fn a_solid_cover_is_one_part_of_its_colour() {
        let parts = parts(&solid([30, 70, 220, 255]));
        assert_eq!(parts.as_slice().len(), 1, "{parts:?}");

        let part = parts.as_slice()[0];
        let (_, chroma, hue) = palette::rgba_to_oklch(gpui::rgb(0x1e46dc));
        assert!((part.area - 1.0).abs() < 1e-4);
        assert!((part.chroma - chroma).abs() < 1e-3);
        assert!((part.hue - hue).abs() < 1e-3);
    }

    #[test]
    fn a_transparent_cover_has_no_parts() {
        assert!(parts(&solid([200, 30, 30, 0])).is_empty());
        assert!(parts(&[]).is_empty());
    }

    #[test]
    fn halves_come_out_as_two_parts_by_their_share() {
        let mut rgba = Vec::new();
        for i in 0..128 * 128 {
            // A quarter red, three quarters a light grey.
            let pixel = if i % 4 == 0 {
                [220, 30, 30, 255]
            } else {
                [200, 200, 200, 255]
            };
            rgba.extend_from_slice(&pixel);
        }

        let parts = parts(&rgba);
        assert_eq!(parts.as_slice().len(), 2, "{parts:?}");
        let [big, small] = [parts.as_slice()[0], parts.as_slice()[1]];
        assert!(big.chroma < 0.01, "the grey covers the most: {big:?}");
        assert!(small.chroma > 0.15, "then the red: {small:?}");
        assert!((big.area + small.area - 1.0).abs() < 1e-4);
        assert!(big.area > 0.7 && small.area < 0.3);
    }

    #[test]
    fn a_vivid_speck_keeps_a_part_of_its_own() {
        let mut rgba = Vec::new();
        for i in 0..128 * 128 {
            let pixel = if i % 50 == 0 {
                [250, 200, 0, 255]
            } else {
                [20, 30, 60, 255]
            };
            rgba.extend_from_slice(&pixel);
        }

        let parts = parts(&rgba);
        let gold = palette::rgba_to_oklch(gpui::rgb(0xfac800)).2;
        assert!(
            parts
                .as_slice()
                .iter()
                .any(|p| p.chroma > 0.1 && (p.hue - gold).abs() < 0.05),
            "{parts:?}"
        );
    }
}
