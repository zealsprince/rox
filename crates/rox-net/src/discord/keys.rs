pub const APPLICATION_ID: &str = match option_env!("DISCORD_APPLICATION_ID") {
    Some(id) => id,
    None => "",
};
