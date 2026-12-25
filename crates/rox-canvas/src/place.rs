//! A position in units saves as a bare number, so an old canvas round-trips to the same bytes.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::mat::Mat4;
use crate::state::{Anchor, Length, Place};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Position {
    pub xy: [Length; 2],
    pub z: f32,
}

impl Default for Position {
    fn default() -> Self {
        Position::units([0.; 3])
    }
}

impl Position {
    pub const fn units([x, y, z]: [f32; 3]) -> Position {
        Position {
            xy: [Length::Units(x), Length::Units(y)],
            z,
        }
    }

    pub fn resolve(&self, parent: [f32; 2]) -> [f32; 3] {
        [
            self.xy[0].resolve(parent[0]),
            self.xy[1].resolve(parent[1]),
            self.z,
        ]
    }

    pub fn shifted(self, by: [f32; 2], parent: [f32; 2]) -> Position {
        Position {
            xy: [
                self.xy[0].shifted(by[0], parent[0]),
                self.xy[1].shifted(by[1], parent[1]),
            ],
            z: self.z,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LengthKind {
    Units,
    Stage,
    Mixed,
}

impl Length {
    pub fn with_units(self, units: f32, parent_axis: f32) -> Length {
        match self {
            Length::Units(_) => Length::Units(units),
            Length::Stage(_) if parent_axis > 0. => Length::Stage(units / parent_axis),
            Length::Stage(f) => Length::Stage(f),
            Length::Mixed { stage, .. } => Length::Mixed {
                stage,
                units: units - stage * parent_axis,
            },
        }
    }

    pub fn shifted(self, by: f32, parent_axis: f32) -> Length {
        self.with_units(self.resolve(parent_axis) + by, parent_axis)
    }

    pub fn zeroed(self) -> Length {
        match self {
            Length::Units(_) => Length::Units(0.),
            Length::Stage(_) => Length::Stage(0.),
            Length::Mixed { .. } => Length::Mixed {
                stage: 0.,
                units: 0.,
            },
        }
    }

    pub fn is_fraction(self) -> bool {
        matches!(self, Length::Stage(_) | Length::Mixed { .. })
    }

    pub fn kind(self) -> LengthKind {
        match self {
            Length::Units(_) => LengthKind::Units,
            Length::Stage(_) => LengthKind::Stage,
            Length::Mixed { .. } => LengthKind::Mixed,
        }
    }

    pub fn with_kind(self, kind: LengthKind, parent_axis: f32) -> Length {
        let resolved = self.resolve(parent_axis);

        match (kind, self) {
            (LengthKind::Units, _) => Length::Units(resolved),

            (LengthKind::Stage, Length::Stage(_)) => self,
            (LengthKind::Stage, _) if parent_axis > 0. => Length::Stage(resolved / parent_axis),
            (LengthKind::Stage, _) => self,

            (LengthKind::Mixed, Length::Units(units)) => Length::Mixed { stage: 0., units },
            (LengthKind::Mixed, Length::Stage(stage)) => Length::Mixed { stage, units: 0. },
            (LengthKind::Mixed, Length::Mixed { .. }) => self,
        }
    }
}

impl Serialize for Length {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap;

        let (stage, units) = match *self {
            Length::Units(n) => (None, Some(n)),
            Length::Stage(f) => (Some(f), None),
            Length::Mixed { stage, units } => (Some(stage), Some(units)),
        };

        let mut map = serializer.serialize_map(None)?;
        if let Some(stage) = stage {
            map.serialize_entry("stage", &stage)?;
        }
        if let Some(units) = units {
            map.serialize_entry("units", &units)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Length {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_map(LengthVisitor)
    }
}

struct LengthVisitor;

impl<'de> serde::de::Visitor<'de> for LengthVisitor {
    type Value = Length;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(r#"a length: {"units": n}, {"stage": f}, or both"#)
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Length, A::Error> {
        use serde::de::Error;

        let (mut stage, mut units) = (None, None);
        while let Some(key) = map.next_key::<String>()? {
            let slot = match key.as_str() {
                "stage" => &mut stage,
                "units" => &mut units,
                _ => return Err(A::Error::unknown_field(&key, &["stage", "units"])),
            };
            if slot.is_some() {
                return Err(A::Error::custom(format!("`{key}` twice in one length")));
            }
            *slot = Some(map.next_value::<f32>()?);
        }

        match (stage, units) {
            (Some(stage), Some(units)) => Ok(Length::Mixed { stage, units }),
            (Some(stage), None) => Ok(Length::Stage(stage)),
            (None, Some(units)) => Ok(Length::Units(units)),
            (None, None) => Err(A::Error::custom(
                "a length with neither `stage` nor `units`",
            )),
        }
    }
}

impl Place {
    pub fn size_in(&self, parent: [f32; 2]) -> [f32; 2] {
        let space = self.space_in(parent);
        match self.aspect() {
            Some(aspect) => shaped(space, aspect, self.fill),
            None => space,
        }
    }

    /// Whether the box can hang over the space it's given. What hangs over the parent is cut off.
    pub fn fills(&self) -> bool {
        self.fill && self.aspect().is_some()
    }

    /// The room the item's width and height ask for, which its shape then sits in or covers.
    /// The limits hold this room, so a covering box can pass a maximum on the side that hangs
    /// over, and never falls under a minimum.
    pub fn space_in(&self, parent: [f32; 2]) -> [f32; 2] {
        [0, 1].map(|axis| self.limited(axis, self.size[axis].resolve(parent[axis])))
    }

    pub fn aspect(&self) -> Option<f32> {
        self.aspect.filter(|a| a.is_finite() && *a > 0.)
    }

    /// Max then min, so a minimum over its maximum wins as in CSS. `clamp` would panic there.
    pub fn limited(&self, axis: usize, units: f32) -> f32 {
        let mut units = units;
        if let Some(max) = self.max_size[axis] {
            units = units.min(max);
        }
        if let Some(min) = self.min_size[axis] {
            units = units.max(min);
        }
        units
    }

    pub fn offset_in(&self, parent: [f32; 2]) -> [f32; 3] {
        self.position.resolve(parent)
    }

    /// A pivot that isn't a number reads as the centre.
    pub fn pivot(&self) -> [f32; 2] {
        [0, 1].map(|axis| {
            let at = self.pivot[axis];
            if at.is_finite() { at } else { CENTRE[axis] }
        })
    }

    /// The pivot moved to `pivot` and the position moved with it, so the item draws where it
    /// did under its own turn and scale. `size` is the box the item draws, `parent` its parent's.
    pub fn with_pivot(&self, pivot: [f32; 2], size: [f32; 2], parent: [f32; 2]) -> Place {
        let was = self.pivot();
        let gap = [
            (was[0] - pivot[0]) * size[0],
            (was[1] - pivot[1]) * size[1],
            0.,
        ];
        let turned = (Mat4::rotate_x(self.rotation[0])
            * Mat4::rotate_y(self.rotation[1])
            * Mat4::rotate_z(self.rotation[2])
            * Mat4::scale(self.scale))
        .vector(gap);

        // A point of the box draws at the pivot plus its turned reach from the pivot. Moving the
        // pivot by `gap` moves every point by `turned - gap`, so the position takes it back.
        let by = [0, 1, 2].map(|axis| gap[axis] - turned[axis]);
        let mut place = *self;
        place.pivot = pivot;
        place.position = place.position.shifted([by[0], by[1]], parent);
        place.position.z += by[2];
        place
    }

    /// The size with `axis` set to `length` and, while linked, the other side scaled to keep
    /// the ratio the two lengths have in `parent` now. Each side keeps its own kind, so a ratio
    /// between a fraction and units holds at this stage size only.
    pub fn linked_size(&self, axis: usize, length: Length, parent: [f32; 2]) -> [Length; 2] {
        let mut size = self.size;
        size[axis] = length;
        if !self.linked {
            return size;
        }

        let other = 1 - axis;
        let was = [0, 1].map(|axis| self.size[axis].resolve(parent[axis]));
        if !(was[0] > 0. && was[1] > 0.) {
            return size;
        }

        let now = length.resolve(parent[axis]);
        let units = (was[other] * now / was[axis]).max(0.);
        size[other] = self.size[other].with_units(units, parent[other]);
        size
    }
}

/// The largest box of the shape inside `space`, or with `fill` the smallest one that covers it.
pub fn shaped(space: [f32; 2], aspect: f32, fill: bool) -> [f32; 2] {
    let [width, height] = space;
    if !(width > 0. && height > 0.) {
        return space;
    }

    let wider = width / height > aspect;
    if wider != fill {
        [height * aspect, height]
    } else {
        [width, width / aspect]
    }
}

pub(crate) fn no_limits(limits: &[Option<f32>; 2]) -> bool {
    limits.iter().all(Option::is_none)
}

pub(crate) fn no_growth(grow: &f32) -> bool {
    *grow == 0.
}

pub(crate) fn no_margin(margin: &[f32; 2]) -> bool {
    *margin == [0.; 2]
}

pub(crate) fn is_off(flag: &bool) -> bool {
    !*flag
}

pub(crate) const CENTRE: [f32; 2] = [0.5, 0.5];

pub(crate) fn centred(pivot: &[f32; 2]) -> bool {
    *pivot == CENTRE
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlaceOverride {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Anchor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<[Length; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_size: Option<[Option<f32>; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_size: Option<[Option<f32>; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub aspect: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation: Option<[f32; 3]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pivot: Option<[f32; 2]>,
}

impl PlaceOverride {
    pub fn over(&self, place: Place) -> Place {
        Place {
            anchor: self.anchor.unwrap_or(place.anchor),
            position: self.position.unwrap_or(place.position),
            size: self.size.unwrap_or(place.size),
            min_size: self.min_size.unwrap_or(place.min_size),
            max_size: self.max_size.unwrap_or(place.max_size),
            aspect: self.aspect.or(place.aspect),
            fill: self.fill.unwrap_or(place.fill),
            rotation: self.rotation.unwrap_or(place.rotation),
            scale: self.scale.unwrap_or(place.scale),
            pivot: self.pivot.unwrap_or(place.pivot),
            ..place
        }
    }

    pub fn take(&mut self, was: &Place, now: &Place) {
        if now.anchor != was.anchor {
            self.anchor = Some(now.anchor);
        }
        if now.position != was.position {
            self.position = Some(now.position);
        }
        if now.size != was.size {
            self.size = Some(now.size);
        }
        if now.min_size != was.min_size {
            self.min_size = Some(now.min_size);
        }
        if now.max_size != was.max_size {
            self.max_size = Some(now.max_size);
        }
        if now.aspect != was.aspect {
            // None would mean the item's own lock, so an unlock saves as 0.
            self.aspect = Some(now.aspect.unwrap_or(0.));
        }
        if now.fill != was.fill {
            self.fill = Some(now.fill);
        }
        if now.rotation != was.rotation {
            self.rotation = Some(now.rotation);
        }
        if now.scale != was.scale {
            self.scale = Some(now.scale);
        }
        if now.pivot != was.pivot {
            self.pivot = Some(now.pivot);
        }
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Axis {
    Bare(f32),
    Tagged(Length),
}

impl From<Axis> for Length {
    fn from(axis: Axis) -> Length {
        match axis {
            Axis::Bare(n) => Length::Units(n),
            Axis::Tagged(length) => length,
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum AxisOut {
    Bare(f32),
    Tagged(Length),
}

impl Serialize for Position {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let axis = |length: Length| match length {
            Length::Units(n) => AxisOut::Bare(n),
            fraction => AxisOut::Tagged(fraction),
        };

        (axis(self.xy[0]), axis(self.xy[1]), self.z).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Position {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let (x, y, z) = <(Axis, Axis, f32)>::deserialize(deserializer)?;

        Ok(Position {
            xy: [x.into(), y.into()],
            z,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::state::CanvasItem;

    #[test]
    fn a_position_in_units_saves_as_it_always_did() {
        let position = Position::units([10., -4.5, 30.]);
        let saved = serde_json::to_value(position).unwrap();

        assert_eq!(saved, json!([10.0, -4.5, 30.0]));
        assert_eq!(serde_json::from_value::<Position>(saved).unwrap(), position);
    }

    #[test]
    fn a_fraction_reads_and_writes_the_way_a_size_does() {
        let position = Position {
            xy: [Length::Stage(0.25), Length::Units(12.)],
            z: 0.,
        };
        let text = serde_json::to_string(&position).unwrap();
        assert_eq!(text, r#"[{"stage":0.25},12.0,0.0]"#);

        let back: Position = serde_json::from_str(r#"[{"stage":0.25},{"units":12},0]"#).unwrap();
        assert_eq!(back, position);
    }

    #[test]
    fn a_fractional_depth_doesnt_parse() {
        assert!(serde_json::from_value::<Position>(json!([0, 0, { "stage": 0.5 }])).is_err());
        assert!(serde_json::from_value::<Position>(json!([0, 0])).is_err());
    }

    #[test]
    fn a_fraction_resolves_against_its_own_axis() {
        let position = Position {
            xy: [Length::Stage(0.5), Length::Stage(0.1)],
            z: 7.,
        };

        assert_eq!(position.resolve([800., 600.]), [400., 60., 7.]);
        assert_eq!(position.resolve([1600., 900.]), [800., 90., 7.]);
    }

    #[test]
    fn a_shift_keeps_each_axis_in_its_unit() {
        let position = Position {
            xy: [Length::Stage(0.5), Length::Units(10.)],
            z: 3.,
        };
        let moved = position.shifted([80., 5.], [800., 600.]);

        assert_eq!(moved.xy, [Length::Stage(0.6), Length::Units(15.)]);
        assert_eq!(moved.z, 3.);

        assert_eq!(
            Length::Stage(0.3).shifted(40., 0.),
            Length::Stage(0.3),
            "a parent with no width"
        );
    }

    #[test]
    fn limits_hold_a_fractional_size_and_a_minimum_wins_a_tie() {
        let mut place = Place {
            size: [Length::Stage(0.5), Length::Stage(0.25)],
            min_size: [Some(300.), None],
            max_size: [Some(600.), Some(100.)],
            ..Place::default()
        };

        assert_eq!(place.size_in([400., 800.]), [300., 100.]);
        assert_eq!(place.size_in([1000., 200.]), [500., 50.]);
        assert_eq!(place.size_in([2000., 800.]), [600., 100.]);

        place.min_size[0] = Some(700.);
        assert_eq!(place.size_in([2000., 800.])[0], 700.);
    }

    #[test]
    fn a_place_without_limits_saves_without_them() {
        let saved = serde_json::to_value(Place::default()).unwrap();
        assert!(saved.get("min_size").is_none(), "{saved}");
        assert!(saved.get("max_size").is_none(), "{saved}");

        let limited = Place {
            min_size: [Some(120.), None],
            ..Place::default()
        };
        let saved = serde_json::to_value(limited).unwrap();
        assert_eq!(saved["min_size"], json!([120.0, null]));
        assert!(saved.get("max_size").is_none());
        assert_eq!(serde_json::from_value::<Place>(saved).unwrap(), limited);
    }

    #[test]
    fn a_locked_box_is_the_largest_of_its_shape_inside_the_sizes() {
        let place = Place {
            size: [Length::Stage(0.5), Length::Stage(0.5)],
            aspect: Some(1.),
            ..Place::default()
        };

        assert_eq!(place.size_in([1600., 900.]), [450., 450.]);
        assert_eq!(place.size_in([1000., 1000.]), [500., 500.]);
        assert_eq!(place.size_in([600., 1200.]), [300., 300.]);
        assert_eq!(place.space_in([600., 1200.]), [300., 600.]);

        assert_eq!(shaped([400., 400.], 2., false), [400., 200.]);
        assert_eq!(shaped([1000., 100.], 2., false), [200., 100.]);

        assert_eq!(shaped([0., 300.], 1., false), [0., 300.]);
    }

    #[test]
    fn the_limits_bound_the_space_and_the_shape_fits_inside_them() {
        let place = Place {
            size: [Length::Stage(0.5), Length::Stage(0.9)],
            max_size: [None, Some(460.)],
            min_size: [Some(300.), None],
            aspect: Some(1.),
            ..Place::default()
        };

        assert_eq!(place.size_in([2000., 1000.]), [460., 460.]);

        assert_eq!(place.space_in([400., 200.]), [300., 180.]);
        assert_eq!(place.size_in([400., 200.]), [180., 180.]);
    }

    fn filling(size: [Length; 2]) -> Place {
        Place {
            size,
            aspect: Some(16. / 9.),
            fill: true,
            ..Place::default()
        }
    }

    #[test]
    fn a_filling_box_covers_a_wide_and_a_tall_parent() {
        let place = filling([Length::Stage(1.); 2]);

        for parent in [[3440., 1440.], [1080., 1920.], [1920., 1080.]] {
            let [width, height] = place.size_in(parent);
            assert!(
                width > parent[0] - 1e-2 && height > parent[1] - 1e-2,
                "{parent:?}"
            );
            assert!((width / height - 16. / 9.).abs() < 1e-4, "{parent:?}");

            let snug = (width - parent[0]).abs() < 1e-2 || (height - parent[1]).abs() < 1e-2;
            assert!(snug, "one side meets the parent: {parent:?}");
        }
    }

    #[test]
    fn the_limits_bound_the_space_a_filling_box_covers() {
        let mut place = filling([Length::Stage(1.); 2]);
        place.aspect = Some(1.);
        place.max_size = [Some(300.), Some(200.)];
        assert_eq!(place.size_in([2000., 2000.]), [300., 300.]);

        place.max_size = [None; 2];
        place.min_size = [Some(300.), Some(200.)];
        assert_eq!(place.size_in([100., 100.]), [300., 300.]);
    }

    #[test]
    fn filling_needs_a_held_shape_and_saves_only_when_its_on() {
        let mut place = filling([Length::Units(400.), Length::Units(100.)]);
        let saved = serde_json::to_value(place).unwrap();
        assert_eq!(saved["fill"], json!(true));
        assert_eq!(serde_json::from_value::<Place>(saved).unwrap(), place);

        place.aspect = None;
        assert!(!place.fills());
        assert_eq!(place.size_in([800., 600.]), [400., 100.]);

        let saved = serde_json::to_value(Place::default()).unwrap();
        assert!(saved.get("fill").is_none(), "{saved}");

        let old: Place = serde_json::from_value(json!({
            "size": [{ "stage": 1.0 }, { "stage": 1.0 }],
            "aspect": 2.0,
        }))
        .unwrap();
        assert!(!old.fills());
        assert_eq!(old.size_in([1000., 1000.]), [1000., 500.]);
    }

    #[test]
    fn a_case_can_fill_and_can_stop_filling() {
        let fit = Place {
            fill: false,
            ..filling([Length::Stage(1.); 2])
        };
        let fill = Place { fill: true, ..fit };

        for (own, wanted) in [(fit, fill), (fill, fit)] {
            let mut taken = PlaceOverride::default();
            taken.take(&own, &wanted);
            assert_eq!(taken.fill, Some(wanted.fill));
            assert_eq!(taken.over(own), wanted);

            let saved = serde_json::to_value(taken).unwrap();
            assert_eq!(saved, json!({ "fill": wanted.fill }));
        }

        assert_eq!(PlaceOverride::default().over(fill), fill);
    }

    #[test]
    fn an_aspect_that_cant_be_drawn_reads_as_no_lock() {
        for junk in [0., -1., f32::NAN, f32::INFINITY] {
            let place = Place {
                aspect: Some(junk),
                ..Place::default()
            };
            assert_eq!(place.aspect(), None);
            assert_eq!(place.size_in([800., 600.]), [480., 320.]);
        }
    }

    #[test]
    fn a_locked_place_saves_its_aspect_and_an_unlocked_one_doesnt() {
        let saved = serde_json::to_value(Place::default()).unwrap();
        assert!(saved.get("aspect").is_none(), "{saved}");

        let locked = Place {
            aspect: Some(1.5),
            ..Place::default()
        };
        let saved = serde_json::to_value(locked).unwrap();
        assert_eq!(saved["aspect"], json!(1.5));
        assert_eq!(serde_json::from_value::<Place>(saved).unwrap(), locked);
    }

    #[test]
    fn a_mixed_length_reads_and_writes_both_terms() {
        let saved = r#"{"id":"frame","name":"","place":{"anchor":"center","position":[{"stage":-0.44,"units":-17.0},90.0,-60.0],"size":[{"stage":1.0,"units":48.0},{"stage":1.0,"units":-214.0}],"rotation":[0.0,0.0,0.0],"scale":1.0},"visible":true,"locked":false,"opacity":1.0,"content":{"kind":"image","asset":"x","fit":"stretch"}}"#;
        let item: CanvasItem = serde_json::from_str(saved).unwrap();

        assert_eq!(
            item.place.position.xy[0],
            Length::Mixed {
                stage: -0.44,
                units: -17.
            }
        );
        assert_eq!(
            item.place.size,
            [
                Length::Mixed {
                    stage: 1.,
                    units: 48.
                },
                Length::Mixed {
                    stage: 1.,
                    units: -214.
                }
            ]
        );
        assert_eq!(serde_json::to_string(&item).unwrap(), saved);

        let back: Length = serde_json::from_str(r#"{"units":0,"stage":1}"#).unwrap();
        assert_eq!(
            back,
            Length::Mixed {
                stage: 1.,
                units: 0.
            }
        );
        assert_eq!(
            serde_json::to_string(&back).unwrap(),
            r#"{"stage":1.0,"units":0.0}"#
        );
    }

    #[test]
    fn a_length_with_a_key_it_doesnt_know_or_none_doesnt_parse() {
        for junk in [
            json!({}),
            json!({ "stage": 0.5, "pixels": 3 }),
            json!({ "percent": 50 }),
            json!({ "units": "wide" }),
            json!(12),
        ] {
            assert!(
                serde_json::from_value::<Length>(junk.clone()).is_err(),
                "{junk}"
            );
        }
    }

    #[test]
    fn a_mixed_length_follows_the_parent_by_its_fraction_and_keeps_its_units() {
        let frame = Length::Mixed {
            stage: 1.,
            units: 48.,
        };

        for parent in [1100., 1920., 900.] {
            assert_eq!(frame.resolve(parent) - parent, 48.);
        }

        let moved = frame.shifted(-8., 1000.);
        assert_eq!(
            moved,
            Length::Mixed {
                stage: 1.,
                units: 40.
            }
        );
        assert_eq!(
            frame.with_units(1000., 1000.),
            Length::Mixed {
                stage: 1.,
                units: 0.
            },
            "zero units keep the form"
        );

        assert_eq!(
            frame.with_units(30., 0.),
            Length::Mixed {
                stage: 1.,
                units: 30.
            }
        );
        assert!(frame.is_fraction());
    }

    #[test]
    fn switching_form_keeps_the_length() {
        let parent = 800.;
        let forms = [
            Length::Units(200.),
            Length::Stage(0.25),
            Length::Mixed {
                stage: 0.2,
                units: 40.,
            },
        ];

        for length in forms {
            for kind in [LengthKind::Units, LengthKind::Stage, LengthKind::Mixed] {
                let switched = length.with_kind(kind, parent);
                assert_eq!(switched.kind(), kind, "{length:?} to {kind:?}");
                assert!(
                    (switched.resolve(parent) - 200.).abs() < 1e-3,
                    "{length:?} to {kind:?}: {switched:?}"
                );
            }
        }

        assert_eq!(
            Length::Units(48.).with_kind(LengthKind::Mixed, parent),
            Length::Mixed {
                stage: 0.,
                units: 48.
            }
        );
        assert_eq!(
            Length::Stage(1.).with_kind(LengthKind::Mixed, parent),
            Length::Mixed {
                stage: 1.,
                units: 0.
            }
        );

        assert_eq!(
            Length::Units(5.).with_kind(LengthKind::Stage, 0.),
            Length::Units(5.)
        );
    }

    #[test]
    fn limits_and_aspect_hold_a_mixed_size() {
        let place = Place {
            size: [
                Length::Mixed {
                    stage: 0.5,
                    units: -20.,
                },
                Length::Mixed {
                    stage: 1.,
                    units: -100.,
                },
            ],
            max_size: [Some(500.), None],
            aspect: Some(1.),
            ..Place::default()
        };

        assert_eq!(place.space_in([800., 600.]), [380., 500.]);
        assert_eq!(place.size_in([800., 600.]), [380., 380.]);
        assert_eq!(place.space_in([2000., 600.]), [500., 500.]);
        assert_eq!(place.size_in([2000., 400.]), [300., 300.]);
    }

    fn linked(size: [Length; 2]) -> Place {
        Place {
            size,
            linked: true,
            ..Place::default()
        }
    }

    fn ratio(size: [Length; 2], parent: [f32; 2]) -> f32 {
        size[0].resolve(parent[0]) / size[1].resolve(parent[1])
    }

    #[test]
    fn a_linked_side_scales_the_other_by_the_current_ratio() {
        let parent = [1600., 900.];
        let place = linked([Length::Units(400.), Length::Units(100.)]);

        assert_eq!(
            place.linked_size(0, Length::Units(200.), parent),
            [Length::Units(200.), Length::Units(50.)]
        );
        assert_eq!(
            place.linked_size(1, Length::Units(300.), parent),
            [Length::Units(1200.), Length::Units(300.)]
        );

        let free = Place {
            linked: false,
            ..place
        };
        assert_eq!(
            free.linked_size(0, Length::Units(200.), parent),
            [Length::Units(200.), Length::Units(100.)]
        );
    }

    #[test]
    fn a_link_keeps_each_side_in_its_own_kind() {
        let parent = [1600., 900.];

        // Both fractions: the ratio holds at any stage size.
        let place = linked([Length::Stage(0.5), Length::Stage(0.25)]);
        let size = place.linked_size(0, Length::Stage(0.25), parent);
        assert_eq!(size[1].kind(), LengthKind::Stage);
        for stage in [parent, [800., 800.], [1920., 1080.]] {
            let want = ratio(place.size, stage);
            assert!((ratio(size, stage) - want).abs() < 1e-4, "{stage:?}");
        }

        // A fraction beside units: the ratio holds at the stage size it was set at.
        let place = linked([Length::Stage(0.5), Length::Units(300.)]);
        let size = place.linked_size(0, Length::Stage(0.25), parent);
        assert_eq!(size[1], Length::Units(150.));
        assert!((ratio(size, parent) - ratio(place.size, parent)).abs() < 1e-4);

        let place = linked([Length::Units(800.), Length::Stage(0.5)]);
        let size = place.linked_size(0, Length::Units(400.), parent);
        assert_eq!(size[1], Length::Stage(0.25));

        // A mixed side moves its units and keeps its fraction.
        let place = linked([
            Length::Units(400.),
            Length::Mixed {
                stage: 0.5,
                units: -50.,
            },
        ]);
        let size = place.linked_size(0, Length::Units(800.), parent);
        assert_eq!(
            size[1],
            Length::Mixed {
                stage: 0.5,
                units: 350.
            }
        );
        assert!((ratio(size, parent) - ratio(place.size, parent)).abs() < 1e-4);
    }

    #[test]
    fn a_link_with_a_side_at_zero_sets_only_the_one_typed() {
        let place = linked([Length::Units(0.), Length::Units(100.)]);
        assert_eq!(
            place.linked_size(0, Length::Units(50.), [800., 600.]),
            [Length::Units(50.), Length::Units(100.)]
        );
    }

    #[test]
    fn a_link_saves_only_while_its_on() {
        let saved = serde_json::to_value(Place::default()).unwrap();
        assert!(saved.get("linked").is_none(), "{saved}");

        let place = linked(Place::default().size);
        let saved = serde_json::to_value(place).unwrap();
        assert_eq!(saved["linked"], json!(true));
        assert_eq!(serde_json::from_value::<Place>(saved).unwrap(), place);
    }

    #[test]
    fn an_item_saved_before_fractions_reads_and_saves_byte_for_byte() {
        let saved = r#"{"id":"a","name":"","place":{"anchor":"top_left","position":[12.5,-3.0,40.0],"size":[{"stage":0.5},{"units":200.0}],"rotation":[0.0,10.0,0.0],"scale":1.0},"visible":true,"locked":false,"opacity":1.0,"content":{"kind":"image","asset":"x","fit":"stretch"}}"#;
        let item: CanvasItem = serde_json::from_str(saved).unwrap();

        assert_eq!(item.place.position, Position::units([12.5, -3., 40.]));
        assert_eq!(serde_json::to_string(&item).unwrap(), saved);
    }

    #[test]
    fn a_pivot_saves_only_off_the_centre_and_an_old_turned_item_keeps_its_bytes() {
        let saved = r#"{"id":"a","name":"","place":{"anchor":"bottom","position":[0.0,-40.0,10.0],"size":[{"units":300.0},{"units":200.0}],"rotation":[10.0,-20.0,30.0],"scale":1.5},"visible":true,"locked":false,"opacity":1.0,"content":{"kind":"image","asset":"x","fit":"stretch"}}"#;
        let item: CanvasItem = serde_json::from_str(saved).unwrap();
        assert_eq!(item.place.pivot(), [0.5, 0.5]);
        assert_eq!(serde_json::to_string(&item).unwrap(), saved);

        let mut pinned = item.place;
        pinned.pivot = [0., 1.];
        let written = serde_json::to_value(pinned).unwrap();
        assert_eq!(written["pivot"], json!([0.0, 1.0]));
        assert_eq!(serde_json::from_value::<Place>(written).unwrap(), pinned);
    }

    #[test]
    fn a_pivot_that_isnt_a_number_reads_as_the_centre() {
        let place = Place {
            pivot: [f32::NAN, 0.2],
            ..Place::default()
        };
        assert_eq!(place.pivot(), [0.5, 0.2]);
    }
}
