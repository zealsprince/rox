//! A new item from Add to Canvas: what it holds, what it's called, and where it lands. Nothing
//! here draws or reaches a panel, so a panel picked into a grid is the caller's to place.

use rox_canvas::{
    CanvasItem, CanvasState, Content, Frame, ImageFit, Length, Live, Viewport, project,
};
use serde_json::Value;

use super::{TARGET_PIXELS, TARGET_UNITS, empty_dock, suggests_rest};
use crate::canvas::{self, edit, text};
use rox_panel_api::panel;

#[derive(Clone)]
pub(crate) enum NewItem {
    Grid,
    Group,
    Image(String),
    Shader,
    Text,
    Target(String),
    /// A grid made to hold a picked panel, named for it. The caller puts the panel in once the
    /// grid is built.
    Panel(String),
}

/// Where a pick from Add to Canvas goes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Land {
    Stage,
    Group(String),
}

/// A picked panel fills the selected empty grid only from the inspector's +, which has no
/// spot of its own. A pick made at the pointer or into a group goes where it was asked.
pub(crate) fn fills_selected(land: &Land, at: Option<[f32; 2]>, selected_empty: bool) -> bool {
    selected_empty && at.is_none() && *land == Land::Stage
}

/// An empty grid takes the name of the panel put in it unless the user named it: one with no
/// name or a stock one (Grid, or the panel kind it held before) follows the panel.
pub(crate) fn takes_panel_name(name: &str, stock: impl Fn(&str) -> bool) -> bool {
    name.is_empty() || stock(name)
}

/// An image item's name: its file's, without the extension.
pub(crate) fn image_name(file: &str) -> String {
    let stem = std::path::Path::new(file)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();

    match stem.is_empty() {
        true => file.to_string(),
        false => stem,
    }
}

/// A new item's name: what it holds, so the inspector list reads as the stage does. `file`
/// finds an image asset's file and `renderer` a target's renderer label.
pub(crate) fn name_for(
    what: &NewItem,
    file: impl FnOnce(&str) -> Option<String>,
    renderer: impl FnOnce(&str) -> Option<String>,
) -> String {
    match what {
        NewItem::Grid => rox_i18n::t!("canvas-new-grid").to_string(),
        NewItem::Group => rox_i18n::t!("canvas-new-group").to_string(),
        NewItem::Shader => rox_i18n::t!("canvas-new-shader").to_string(),
        NewItem::Text => rox_i18n::t!("canvas-new-text").to_string(),
        NewItem::Panel(name) => name.clone(),
        NewItem::Image(asset) => file(asset)
            .map(|file| image_name(&file))
            .unwrap_or_default(),
        NewItem::Target(owner) => renderer(owner).unwrap_or_default(),
    }
}

pub(crate) fn made(what: &NewItem, name: String, canvas: &CanvasState) -> CanvasItem {
    let (stem, content, size) = match what {
        NewItem::Grid | NewItem::Panel(_) => ("grid", Content::Grid { dock: empty_dock() }, None),
        NewItem::Group => ("group", Content::Group { items: Vec::new() }, None),
        NewItem::Image(asset) => (
            "image",
            Content::Image {
                asset: asset.clone(),
                fit: ImageFit::Contain,
                slice: None,
                pixelated: false,
            },
            Some([400., 300.]),
        ),
        NewItem::Shader => (
            "shader",
            Content::Shader {
                shader: serde_json::to_value(panel::PanelShader::default()).unwrap_or(Value::Null),
            },
            Some([400., 300.]),
        ),
        NewItem::Text => (
            "text",
            Content::Text {
                text: text::NEW_TEXT.to_string(),
                font: None,
                size: 32.,
                color: "text".to_string(),
                align: rox_canvas::Align::Center,
            },
            Some([480., 64.]),
        ),
        NewItem::Target(owner) => (
            "target",
            Content::Target {
                rests: suggests_rest(owner),
                owner: owner.clone(),
                width: TARGET_PIXELS[0],
                height: TARGET_PIXELS[1],
                config: Value::Null,
                aside: Default::default(),
                sizing: rox_canvas::TargetSize::Follow,
                scale: 100,
                fit: rox_canvas::ImageFit::Cover,
                prompt: true,
                max_fps: None,
            },
            Some(TARGET_UNITS),
        ),
    };

    let mut item = CanvasItem {
        id: canvas.fresh_id(stem),
        name,
        content,
        ..CanvasItem::default()
    };
    if let Some([w, h]) = size {
        item.place.size = [Length::Units(w), Length::Units(h)];
    }
    item
}

/// Puts `item` on the stage centred on `at`, or in the middle of where it lands, stepped off
/// any item already sitting there. False when it can't go there: a group past the nesting cap,
/// or a group that's gone.
pub(crate) fn put(
    canvas: &mut CanvasState,
    mut item: CanvasItem,
    land: &Land,
    at: Option<[f32; 2]>,
    viewport: Viewport,
    levels_left: usize,
) -> bool {
    let group = match land {
        Land::Stage => None,
        Land::Group(id) => Some(id.as_str()),
    };

    let parent = match group {
        Some(id) => match edit::group_frame(canvas, id, viewport) {
            Some(frame) => frame,
            None => return false,
        },
        None => Frame::stage(&canvas.stage, viewport),
    };

    // A stack lays its children out itself, so an offset there would only push one aside.
    let stacked = group
        .and_then(|id| canvas.find(id))
        .is_some_and(|group| group.stack.is_some());

    if let (Some(at), None) = (at, group) {
        item.place.position = centred_on(&item, &parent, canvas, viewport, at);
    }

    let before = canvas.clone();
    let siblings = match group {
        Some(id) => match canvas.find_mut(id).map(|group| &mut group.content) {
            Some(Content::Group { items }) => items,
            _ => return false,
        },
        None => &mut canvas.items,
    };

    if at.is_none() && !stacked {
        item.place.position = edit::cascaded(siblings, &item.place, parent.size);
    }
    siblings.push(item);

    if !edit::fits(canvas, levels_left) {
        *canvas = before;
        return false;
    }
    true
}

fn centred_on(
    item: &CanvasItem,
    stage: &Frame,
    canvas: &CanvasState,
    viewport: Viewport,
    at: [f32; 2],
) -> rox_canvas::Position {
    let camera = canvas.camera;
    let flat = edit::is_flat(&item.content);
    let Some(projected) = project(item, stage, &camera, viewport, None, flat, &Live::default())
    else {
        return item.place.position;
    };

    let (origin, extent) = canvas::bbox(&projected.corners);
    let shift = [
        at[0] - (origin[0] + extent[0] / 2.),
        at[1] - (origin[1] + extent[1] / 2.),
    ];
    edit::moved(
        item,
        stage,
        &camera,
        viewport,
        item.place.position,
        shift,
        flat,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Viewport = Viewport {
        width: 1600.,
        height: 900.,
    };

    fn centre(canvas: &CanvasState, id: &str) -> [f32; 2] {
        let item = canvas.find(id).expect("the item is on the canvas");
        let stage = Frame::stage(&canvas.stage, VIEW);
        let flat = edit::is_flat(&item.content);
        let projected = project(
            item,
            &stage,
            &canvas.camera,
            VIEW,
            None,
            flat,
            &Live::default(),
        )
        .expect("the item projects");
        let (origin, extent) = canvas::bbox(&projected.corners);
        [origin[0] + extent[0] / 2., origin[1] + extent[1] / 2.]
    }

    fn near(a: [f32; 2], b: [f32; 2]) -> bool {
        (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5
    }

    fn panel_grid(canvas: &CanvasState) -> CanvasItem {
        let what = NewItem::Panel("Cover Art".into());
        made(&what, name_for(&what, |_| None, |_| None), canvas)
    }

    #[test]
    fn a_picked_panel_becomes_a_grid_named_for_it() {
        let canvas = CanvasState::default();
        let item = panel_grid(&canvas);

        assert!(matches!(item.content, Content::Grid { .. }));
        assert_eq!(item.name, "Cover Art");
        assert!(item.id.starts_with("grid"), "{}", item.id);
    }

    #[test]
    fn a_pick_from_the_plus_lands_at_the_stage_centre() {
        let mut canvas = CanvasState::default();
        let item = panel_grid(&canvas);
        let id = item.id.clone();

        assert!(put(&mut canvas, item, &Land::Stage, None, VIEW, 4));
        assert!(
            near(centre(&canvas, &id), [800., 450.]),
            "{:?}",
            centre(&canvas, &id)
        );
    }

    #[test]
    fn a_pick_from_a_right_click_lands_on_the_pointer() {
        let mut canvas = CanvasState::default();
        let item = panel_grid(&canvas);
        let id = item.id.clone();

        assert!(put(
            &mut canvas,
            item,
            &Land::Stage,
            Some([300., 200.]),
            VIEW,
            4
        ));
        assert!(
            near(centre(&canvas, &id), [300., 200.]),
            "{:?}",
            centre(&canvas, &id)
        );
    }

    #[test]
    fn a_second_pick_steps_off_the_first() {
        let mut canvas = CanvasState::default();
        let first = panel_grid(&canvas);
        let first_id = first.id.clone();
        assert!(put(&mut canvas, first, &Land::Stage, None, VIEW, 4));

        let second = panel_grid(&canvas);
        let second_id = second.id.clone();
        assert!(put(&mut canvas, second, &Land::Stage, None, VIEW, 4));

        assert_ne!(first_id, second_id);
        assert!(!near(
            centre(&canvas, &first_id),
            centre(&canvas, &second_id)
        ));
    }

    #[test]
    fn a_pick_into_a_group_lands_inside_it() {
        let mut canvas = CanvasState::default();
        let group = made(&NewItem::Group, "Group".into(), &canvas);
        let group_id = group.id.clone();
        assert!(put(&mut canvas, group, &Land::Stage, None, VIEW, 4));

        let item = panel_grid(&canvas);
        let id = item.id.clone();
        assert!(put(
            &mut canvas,
            item,
            &Land::Group(group_id.clone()),
            None,
            VIEW,
            4
        ));

        let Some(Content::Group { items }) = canvas.find(&group_id).map(|g| &g.content) else {
            panic!("the group is still a group");
        };
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].id, id);
        assert_eq!(canvas.items.len(), 1);
    }

    #[test]
    fn a_pick_into_a_missing_group_changes_nothing() {
        let mut canvas = CanvasState::default();
        let item = panel_grid(&canvas);

        assert!(!put(
            &mut canvas,
            item,
            &Land::Group("gone".into()),
            None,
            VIEW,
            4
        ));
        assert!(canvas.items.is_empty());
    }

    #[test]
    fn only_the_inspector_plus_fills_the_selected_empty_grid() {
        assert!(fills_selected(&Land::Stage, None, true));
        assert!(!fills_selected(&Land::Stage, None, false));
        assert!(!fills_selected(&Land::Stage, Some([10., 10.]), true));
        assert!(!fills_selected(&Land::Group("g".into()), None, true));
    }

    #[test]
    fn a_stock_or_blank_grid_name_gives_way_to_the_panel() {
        let stock = |name: &str| ["Grid", "Cover Art"].contains(&name);

        assert!(takes_panel_name("", stock));
        assert!(takes_panel_name("Grid", stock));
        assert!(takes_panel_name("Cover Art", stock));
        assert!(!takes_panel_name("Backdrop", stock));
    }

    #[test]
    fn new_items_are_named_for_what_they_hold() {
        let image = NewItem::Image("a1".into());
        let named = name_for(&image, |_| Some("covers/sunset.png".into()), |_| None);
        assert_eq!(named, "sunset");

        let target = NewItem::Target("milkdrop".into());
        assert_eq!(
            name_for(&target, |_| None, |_| Some("Milkdrop".into())),
            "Milkdrop"
        );

        for stock in [
            NewItem::Grid,
            NewItem::Group,
            NewItem::Shader,
            NewItem::Text,
        ] {
            assert!(!name_for(&stock, |_| None, |_| None).is_empty());
        }
    }

    #[test]
    fn an_image_name_is_its_file_without_the_extension() {
        assert_eq!(image_name("sunset.png"), "sunset");
        assert_eq!(image_name("a/b/c.tar.gz"), "c.tar");
        assert_eq!(image_name(".hidden"), ".hidden");
    }
}
