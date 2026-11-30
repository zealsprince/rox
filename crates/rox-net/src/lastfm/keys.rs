pub const API_KEY: &str = match option_env!("LASTFM_API_KEY") {
    Some(key) => key,
    None => "",
};

pub const API_SECRET: &str = match option_env!("LASTFM_API_SECRET") {
    Some(secret) => secret,
    None => "",
};
