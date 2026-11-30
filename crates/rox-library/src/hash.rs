pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x100_0000_01b3);
    }
    hash
}

pub fn album_group(album_artist: &str, album: &str) -> Option<u64> {
    if album.is_empty() {
        return None;
    }
    let mut key = Vec::with_capacity(album_artist.len() + album.len() + 1);
    key.extend_from_slice(album_artist.as_bytes());

    key.push(0x1f);
    key.extend_from_slice(album.as_bytes());
    Some(fnv1a(&key))
}
