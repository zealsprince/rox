pub mod keys;

// Clippy const-evals the baked id and calls this a constant condition.
#[allow(clippy::const_is_empty)]
pub fn has_builtin_application_id() -> bool {
    !keys::APPLICATION_ID.is_empty()
}
