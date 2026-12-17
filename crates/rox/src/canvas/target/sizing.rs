use super::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) owner: String,
    pub(crate) size: Sizing,
    /// The density a follow size draws at, in hundredths, so a change starts the session again
    /// at a ceiling to match. Zero for a fixed size, which no density moves.
    pub(crate) density: u32,
}

impl Key {
    pub(crate) fn new(owner: String, size: Sizing, device: f32) -> Key {
        let density = match size {
            Sizing::Fixed(_) => 0,
            Sizing::Follow(_) => (device * 100.).round().max(0.) as u32,
        };
        Key {
            owner,
            size,
            density,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sizing {
    Fixed([u32; 2]),
    Follow(u32),
}

pub(crate) const SCALES: [u32; 5] = [50, 75, 100, 150, 200];

const SIZE_STEP: u32 = 16;

pub(super) const SETTLE: Duration = Duration::from_millis(250);

const NO_DISPLAY: [f32; 2] = [1920., 1080.];

pub(super) fn key_of(content: &Content, device: f32) -> Option<Key> {
    match content {
        Content::Target {
            owner,
            width,
            height,
            sizing,
            scale,
            ..
        } => Some(Key::new(
            owner.clone(),
            match sizing {
                TargetSize::Fixed => Sizing::Fixed([*width, *height]),
                TargetSize::Follow => Sizing::Follow(*scale),
            },
            device,
        )),
        _ => None,
    }
}

pub(super) fn within_limits([width, height]: [u32; 2]) -> [u32; 2] {
    [
        width.clamp(*renderers::WIDTHS.start(), *renderers::WIDTHS.end()),
        height.clamp(*renderers::HEIGHTS.start(), *renderers::HEIGHTS.end()),
    ]
}

pub(crate) fn ceiling(cx: &App, device: f32, percent: u32) -> [u32; 2] {
    let largest = cx
        .displays()
        .iter()
        .map(|display| display.bounds().size)
        .fold(None, |most: Option<[f32; 2]>, size| {
            let size = [f32::from(size.width), f32::from(size.height)];
            Some(most.map_or(size, |most| [most[0].max(size[0]), most[1].max(size[1])]))
        })
        .map(|logical| logical.map(|side| side * device))
        .unwrap_or(NO_DISPLAY);

    let scale = percent as f32 / 100.;
    within_limits(largest.map(|side| (side * scale).ceil().max(0.) as u32))
}

pub(super) fn follow_size(room: [f32; 2], percent: u32, ceiling: [u32; 2]) -> [u32; 2] {
    let scale = percent as f32 / 100.;
    let wanted = room.map(|side| (side * scale).max(1.));

    let k = (ceiling[0] as f32 / wanted[0])
        .min(ceiling[1] as f32 / wanted[1])
        .min(1.);
    let step = |side: f32, most: u32| {
        let steps = (side * k / SIZE_STEP as f32).round().max(1.) as u32;
        (steps * SIZE_STEP).min(most)
    };

    within_limits([step(wanted[0], ceiling[0]), step(wanted[1], ceiling[1])])
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fitted {
    pub(crate) rect: [f32; 4],
    pub(crate) crop: gpui::Bounds<f32>,
}

pub(super) const WHOLE_BOX: [f32; 4] = [0., 0., 1., 1.];

pub(crate) fn fit_box(fit: ImageFit, picture: [u32; 2], room: [f32; 2]) -> Fitted {
    let whole = Fitted {
        rect: WHOLE_BOX,
        crop: WHOLE,
    };
    if picture[0] == 0 || picture[1] == 0 || room[0] <= 0. || room[1] <= 0. {
        return whole;
    }

    let shape = picture[0] as f32 / picture[1] as f32;
    let space = room[0] / room[1];

    match fit {
        ImageFit::Stretch => whole,

        ImageFit::Contain if space > shape => {
            let width = shape / space;
            Fitted {
                rect: [(1. - width) / 2., 0., width, 1.],
                crop: WHOLE,
            }
        }

        ImageFit::Contain => {
            let height = space / shape;
            Fitted {
                rect: [0., (1. - height) / 2., 1., height],
                crop: WHOLE,
            }
        }

        ImageFit::Cover if space > shape => {
            let shown = shape / space;
            Fitted {
                rect: WHOLE_BOX,
                crop: gpui::Bounds::new(gpui::point(0., (1. - shown) / 2.), gpui::size(1., shown)),
            }
        }

        ImageFit::Cover => {
            let shown = space / shape;
            Fitted {
                rect: WHOLE_BOX,
                crop: gpui::Bounds::new(gpui::point((1. - shown) / 2., 0.), gpui::size(shown, 1.)),
            }
        }
    }
}

impl Fitted {
    pub(crate) fn surface(&self, at: [f32; 2]) -> Option<[f32; 2]> {
        let [left, top, width, height] = self.rect;
        if width <= 0. || height <= 0. {
            return None;
        }

        let across = [(at[0] - left) / width, (at[1] - top) / height];
        if !(0. ..=1.).contains(&across[0]) || !(0. ..=1.).contains(&across[1]) {
            return None;
        }

        let crop = self.crop;
        Some([
            crop.origin.x + across[0] * crop.size.width,
            crop.origin.y + across[1] * crop.size.height,
        ])
    }

    pub(super) fn on(&self, face: Projected) -> Projected {
        if self.rect == WHOLE_BOX {
            return face;
        }

        let [left, top, width, height] = self.rect;
        let units = [
            [left, top],
            [left + width, top],
            [left + width, top + height],
            [left, top + height],
        ];

        let mut corners = face.corners;
        for (out, unit) in corners.iter_mut().zip(units) {
            match rox_canvas::quad_point(&face.corners, unit) {
                Some(point) => *out = point,
                None => return face,
            }
        }
        Projected { corners, ..face }
    }
}
