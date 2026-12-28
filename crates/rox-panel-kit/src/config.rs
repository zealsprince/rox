pub fn default_true() -> bool {
    true
}

/// For `skip_serializing_if` on a switch that is on unless a config says otherwise.
pub fn is_true(on: &bool) -> bool {
    *on
}

/// For `skip_serializing_if` on a switch that is off unless a config says otherwise.
pub fn is_false(on: &bool) -> bool {
    !*on
}

pub fn is_zero(n: &usize) -> bool {
    *n == 0
}
