use std::sync::Arc;

use crate::{Error, Frame, Picture, SenderId, Status};

pub(crate) const AVAILABLE: bool = false;

pub(crate) fn own_app() -> String {
    String::new()
}

pub(crate) const LISTS_OWN: bool = false;

pub(crate) struct Directory;

impl Directory {
    pub(crate) fn watch() -> Self {
        Self
    }

    pub(crate) fn senders(&self) -> Vec<SenderId> {
        Vec::new()
    }

    pub(crate) fn generation(&self) -> u64 {
        0
    }
}

pub(crate) struct Sender;

impl Sender {
    pub(crate) fn start(_name: &str) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn publish(&self, _picture: Picture) {}

    pub(crate) fn status(&self) -> Status {
        Status::Stopped(Error::Unsupported)
    }
}

pub(crate) struct Receiver;

impl Receiver {
    pub(crate) fn open(_id: &SenderId, _adapter_luid: Option<[u8; 8]>) -> Result<Self, Error> {
        Err(Error::Unsupported)
    }

    pub(crate) fn frame(&self, _after: u64) -> Option<Arc<Frame>> {
        None
    }

    pub(crate) fn status(&self) -> Status {
        Status::Stopped(Error::Unsupported)
    }
}
