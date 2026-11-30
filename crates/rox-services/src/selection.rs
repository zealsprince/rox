use gpui::{Context, EntityId, EventEmitter};

pub struct SelectionEvent {
    pub source: EntityId,
}

pub struct Selection {
    tracks: Vec<i64>,
    source: EntityId,
}

impl EventEmitter<SelectionEvent> for Selection {}

impl Selection {
    pub fn new(cx: &Context<Self>) -> Self {
        Selection {
            tracks: Vec::new(),
            source: cx.entity_id(),
        }
    }

    pub fn tracks(&self) -> &[i64] {
        &self.tracks
    }

    pub fn source(&self) -> EntityId {
        self.source
    }

    pub fn set(&mut self, tracks: Vec<i64>, source: EntityId, cx: &mut Context<Self>) {
        self.tracks = tracks;
        self.source = source;
        cx.emit(SelectionEvent { source });
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    use gpui::{AppContext as _, TestAppContext};

    struct Panel;

    #[gpui::test]
    fn repeating_a_pick_still_fires(cx: &mut TestAppContext) {
        let selection = cx.new(|cx| Selection::new(cx));
        let panel = cx.new(|_| Panel);
        let source = panel.entity_id();

        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        let _sub = cx.update(|cx| {
            cx.subscribe(&selection, move |_, event: &SelectionEvent, _| {
                sink.lock().unwrap().push(event.source);
            })
        });

        selection.update(cx, |s, cx| s.set(vec![1, 2, 3], source, cx));
        selection.update(cx, |s, cx| s.set(vec![1, 2, 3], source, cx));

        assert_eq!(seen.lock().unwrap().len(), 2);
        assert_eq!(
            selection.read_with(cx, |s, _| s.tracks().to_vec()),
            [1, 2, 3]
        );
    }

    #[gpui::test]
    fn a_pick_names_its_publisher(cx: &mut TestAppContext) {
        let selection = cx.new(|cx| Selection::new(cx));
        let (wall, list) = (cx.new(|_| Panel), cx.new(|_| Panel));

        selection.update(cx, |s, cx| s.set(vec![7], wall.entity_id(), cx));
        assert_eq!(selection.read_with(cx, |s, _| s.source()), wall.entity_id());

        selection.update(cx, |s, cx| s.set(vec![7], list.entity_id(), cx));
        assert_eq!(selection.read_with(cx, |s, _| s.source()), list.entity_id());

        let fresh = cx.new(|cx| Selection::new(cx));
        assert_ne!(fresh.read_with(cx, |s, _| s.source()), wall.entity_id());
    }
}
