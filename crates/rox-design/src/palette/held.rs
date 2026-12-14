use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use gpui::{
    AnyElement, App, Bounds, Deferred, Element, GlobalElementId, InspectorElementId, IntoElement,
    LayoutId, Pixels, Window,
};

use super::{
    BACKDROPPED, REM_SCALES, SCOPES, Scope, ScopeColor, TINT_STACK, Tint, backdropped, rem_scaled,
    scoped, tinted,
};

/// The palette a draw is built under: the window's tint, the panel's scope, and the two flags
/// that ride with them.
#[derive(Clone)]
pub struct Held {
    tint: Option<Tint>,
    scope: Option<Scope>,
    backdropped: bool,
    rem_scale: Option<f32>,
}

impl Held {
    pub fn here() -> Held {
        Held {
            tint: TINT_STACK.with(|stack| stack.borrow().last().copied()),
            scope: SCOPES.with(|scopes| scopes.borrow().last().cloned()),
            backdropped: BACKDROPPED.with(std::cell::Cell::get),
            rem_scale: REM_SCALES.with(|scales| scales.borrow().last().copied()),
        }
    }

    pub fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        let f = || match &self.scope {
            Some(scope) => scoped(scope, f),
            None => f(),
        };
        let f = || match self.rem_scale {
            Some(scale) => rem_scaled(scale, f),
            None => f(),
        };
        let f = || match self.tint {
            Some(tint) => tinted(tint, f),
            None => f(),
        };
        backdropped(self.backdropped, f)
    }

    /// Differs whenever the scope, font scale or backdrop flag differ, so a cached view can tell
    /// it's drawn under different ones. The tint is left out: it moves by refreshing every window.
    pub fn key(&self) -> u64 {
        let mut hasher = DefaultHasher::new();
        if let Some(scope) = &self.scope {
            for (role, color) in scope.colors.iter() {
                role.hash(&mut hasher);
                match color {
                    ScopeColor::Literal(c) => {
                        [c.r, c.g, c.b, c.a].map(f32::to_bits).hash(&mut hasher)
                    }
                    ScopeColor::Reference(get) => (*get as usize).hash(&mut hasher),
                }
            }
            scope.surface_opacity.map(f32::to_bits).hash(&mut hasher);
            scope.slider_rounding.map(f32::to_bits).hash(&mut hasher);
            scope.slider_knob.hash(&mut hasher);
        }
        self.scope.is_some().hash(&mut hasher);
        self.backdropped.hash(&mut hasher);
        self.rem_scale.map(f32::to_bits).hash(&mut hasher);
        hasher.finish()
    }
}

/// gpui's `deferred`, painting in the palette it was built under. A deferred draw prepaints and
/// paints after the whole window, by which time the window's tint and the panel's scope are
/// gone, and anything reading the palette at paint time falls back to the stock theme.
pub fn deferred(child: impl IntoElement) -> Deferred {
    gpui::deferred(InPalette {
        held: Held::here(),
        child: child.into_any_element(),
    })
}

pub struct InPalette {
    held: Held,
    child: AnyElement,
}

impl Element for InPalette {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let child = &mut self.child;
        (self.held.enter(|| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let child = &mut self.child;
        self.held.enter(|| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        _prepaint: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let child = &mut self.child;
        self.held.enter(|| child.paint(window, cx));
    }
}

impl IntoElement for InPalette {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}
