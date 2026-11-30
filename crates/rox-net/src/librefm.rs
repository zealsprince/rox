use std::collections::BTreeMap;

use crate::lastfm::{self, ApiError};

const API_ROOT: &str = "https://libre.fm/2.0/";

pub const AUTH_URL: &str = "https://libre.fm/api/auth/";

pub const API_KEY: &str = "5am5ijte60yp01u33a0xnvxx3tsjb4m3";
const API_SECRET: &str = "92vhtr86swzvnhonisiikwgbb403nutl";

pub fn call(method: &str, params: BTreeMap<String, String>) -> Result<serde_json::Value, ApiError> {
    lastfm::call_at(API_ROOT, method, API_SECRET, params)
}
