//! What a cached split or tab group watches: gpui only redraws a cached view when it or a
//! descendant notifies, and the tab bar reads state that lives above it.

use std::collections::HashMap;
use std::sync::Arc;

use gpui::{App, Entity, EntityId, Subscription};

use crate::PanelView;

pub(crate) trait Watched {
    fn watched_id(&self) -> EntityId;
    fn watch(&self, watcher: EntityId, cx: &mut App) -> Subscription;
}

impl<T: 'static> Watched for Entity<T> {
    fn watched_id(&self) -> EntityId {
        self.entity_id()
    }

    fn watch(&self, watcher: EntityId, cx: &mut App) -> Subscription {
        cx.observe(self, move |_, cx| cx.notify(watcher))
    }
}

impl Watched for Arc<dyn PanelView> {
    fn watched_id(&self) -> EntityId {
        self.view().entity_id()
    }

    fn watch(&self, watcher: EntityId, cx: &mut App) -> Subscription {
        self.notify_on_change(watcher, cx)
    }
}

#[derive(Default)]
pub(crate) struct Watch(HashMap<EntityId, Subscription>);

impl Watch {
    pub(crate) fn sync(&mut self, watcher: EntityId, targets: &[&dyn Watched], cx: &mut App) {
        self.0
            .retain(|id, _| targets.iter().any(|target| target.watched_id() == *id));

        for target in targets {
            self.0
                .entry(target.watched_id())
                .or_insert_with(|| target.watch(watcher, cx));
        }
    }
}
