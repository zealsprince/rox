use gpui::{
    AnyElement, BorderStyle, Bounds, Pixels, Window, canvas, point, prelude::*, px, quad, size,
    transparent_black,
};
use rox_design::palette;

pub fn motif(seed: u64, ink: gpui::Rgba) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds: Bounds<Pixels>, _, window, _| {
            let side = f32::from(bounds.size.width.min(bounds.size.height));
            if side <= 0. {
                return;
            }
            let flip_x = (seed >> 33) & 1 == 0;
            let flip_y = (seed >> 34) & 1 == 0;
            let scale = 0.85 + ((seed >> 37) % 32) as f32 / 32.0 * 0.30;

            let passes: &[(bool, bool)] = match (seed >> 42) % 8 {
                0..=4 => &[(false, false)],
                5 => &[(false, false), (true, false)],
                6 => &[(false, false), (false, true)],
                _ => &[(false, false), (true, false), (false, true), (true, true)],
            };
            let ink = palette::alpha(
                ink,
                match passes.len() {
                    1 => 0x1A,
                    2 => 0x14,
                    _ => 0x0F,
                },
            );
            // Bits 13-16, never `% 8` or `% 16` of the raw seed: both divide 360, so same-colored
            // cards would share a motif.
            let pick = (seed >> 13) % 16;

            let theta: f32 = match pick {
                3 | 10 | 11 | 13 => 0.,
                _ => ((seed >> 55) % 24) as f32 * std::f32::consts::PI / 12.,
            };
            let spin = move |cx: f32, cy: f32| -> (f32, f32) {
                if theta == 0. {
                    return (cx, cy);
                }
                let (sin, cos) = theta.sin_cos();
                let (dx, dy) = (cx - 0.5, cy - 0.5);
                (0.5 + dx * cos - dy * sin, 0.5 + dx * sin + dy * cos)
            };

            let shape = |cx: f32, cy: f32, w: f32, h: f32, r: f32, window: &mut Window| {
                let (cx, cy) = spin(cx, cy);
                let (w, h) = (side * w * scale, side * h * scale);
                let origin = point(
                    bounds.origin.x + px(side * cx - w / 2.),
                    bounds.origin.y + px(side * cy - h / 2.),
                );
                window.paint_quad(quad(
                    Bounds::new(origin, size(px(w), px(h))),
                    px(h * r),
                    ink,
                    px(0.),
                    transparent_black(),
                    BorderStyle::default(),
                ));
            };
            let disc = |cx: f32, cy: f32, d: f32, window: &mut Window| {
                shape(cx, cy, d, d, 0.5, window);
            };
            let ring = |cx: f32, cy: f32, d: f32, stroke: f32, window: &mut Window| {
                let (cx, cy) = spin(cx, cy);
                let d = side * d * scale;
                let origin = point(
                    bounds.origin.x + px(side * cx - d / 2.),
                    bounds.origin.y + px(side * cy - d / 2.),
                );
                window.paint_quad(quad(
                    Bounds::new(origin, size(px(d), px(d))),
                    px(d / 2.),
                    transparent_black(),
                    px((side * stroke * scale).max(1.5)),
                    ink,
                    BorderStyle::default(),
                ));
            };

            for &(mx, my) in passes {
                let ex = flip_x != mx;
                let ey = flip_y != my;
                let x = |f: f32| if ex { f } else { 1. - f };
                let y = |f: f32| if ey { f } else { 1. - f };
                match pick {
                    0 => disc(x(0.9), y(0.86), 1.0, window),
                    1 => {
                        ring(x(0.76), y(0.3), 0.66, 0.018, window);
                        ring(x(0.76), y(0.3), 0.36, 0.018, window);
                    }

                    2 => {
                        disc(x(0.8), y(0.22), 0.3, window);
                        disc(x(0.6), y(0.48), 0.18, window);
                        disc(x(0.44), y(0.68), 0.1, window);
                    }

                    3 => {
                        let pill = |cy: f32, len: f32, window: &mut Window| {
                            let cx = if ex { 1.05 - len / 2. } else { len / 2. - 0.05 };
                            shape(cx, cy, len, 0.14, 0.5, window);
                        };
                        pill(y(0.24), 0.75, window);
                        pill(y(0.78), 0.55, window);
                    }

                    4 => ring(x(0.94), y(0.12), 1.1, 0.05, window),
                    5 => {
                        disc(x(0.62), y(0.76), 0.42, window);
                        disc(x(0.86), y(0.76), 0.42, window);
                    }

                    6 => {
                        let (ccx, ccy) = (x(1.0), y(0.0));
                        for i in 0..5 {
                            let angle = std::f32::consts::FRAC_PI_2 * (0.12 + i as f32 * 0.19);
                            let (dx, dy) = (angle.cos() * 0.62, angle.sin() * 0.62);
                            let cx = if ex { ccx - dx } else { ccx + dx };
                            let cy = if ey { ccy + dy } else { ccy - dy };
                            disc(cx, cy, 0.09, window);
                        }
                    }

                    7 => {
                        shape(x(0.78), y(0.2), 0.26, 0.26, 0.2, window);
                        shape(x(0.55), y(0.44), 0.19, 0.19, 0.2, window);
                        shape(x(0.37), y(0.63), 0.13, 0.13, 0.2, window);
                    }

                    8 => {
                        ring(x(0.7), y(0.35), 0.6, 0.02, window);
                        disc(x(0.49), y(0.14), 0.11, window);
                    }

                    9 => {
                        for i in 0..3 {
                            for j in 0..3 {
                                disc(
                                    x(0.62 + i as f32 * 0.16),
                                    y(0.18 + j as f32 * 0.16),
                                    0.07,
                                    window,
                                );
                            }
                        }
                    }

                    10 => {
                        for (i, h) in [(0., 0.38), (1., 0.6), (2., 0.28)] {
                            shape(x(0.22 + i * 0.16), y(1.04 - h / 2.), 0.1, h, 0.5, window);
                        }
                    }

                    11 => {
                        shape(0.5, y(0.24), 1.2, 0.045, 0.5, window);
                        shape(0.5, y(0.4), 1.2, 0.045, 0.5, window);
                        shape(0.5, y(0.56), 1.2, 0.045, 0.5, window);
                    }

                    12 => {
                        ring(x(0.76), y(0.7), 0.5, 0.018, window);
                        disc(x(0.76), y(0.7), 0.16, window);
                    }

                    13 => shape(x(0.88), y(0.84), 0.8, 0.8, 0.18, window),
                    14 => {
                        shape(x(0.25), y(0.25), 0.28, 0.28, 0.2, window);
                        shape(x(0.75), y(0.75), 0.28, 0.28, 0.2, window);
                    }

                    _ => {
                        for i in 0..4 {
                            disc(x(0.2 + i as f32 * 0.2), y(0.9), 0.09, window);
                        }
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}
