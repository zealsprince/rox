use std::cmp::Ordering;

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    fn magnitude(digits: &[u8]) -> &[u8] {
        let mut k = 0;
        while k + 1 < digits.len() && digits[k] == b'0' {
            k += 1;
        }
        &digits[k..]
    }

    let (a, b) = (a.as_bytes(), b.as_bytes());
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let (da, db) = (magnitude(&a[si..i]), magnitude(&b[sj..j]));
            let ord = da.len().cmp(&db.len()).then_with(|| da.cmp(db));
            if ord != Ordering::Equal {
                return ord;
            }

            let ord = (i - si).cmp(&(j - sj));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            let ord = a[i].cmp(&b[j]);
            if ord != Ordering::Equal {
                return ord;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// The letter a name is filed under: its first, in upper case, or "#" when it starts with
/// a digit, a sign or nothing.
pub fn initial(name: &str) -> String {
    match name.chars().next() {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase().to_string(),

        Some(c) if !c.is_ascii() => c.to_uppercase().to_string(),

        _ => "#".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_sort_orders_track_numbers() {
        let mut names = vec![
            "10 moonbeam.mp3",
            "2 never ever.mp3",
            "1 lost.mp3",
            "12 emerald.mp3",
        ];
        names.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(
            names,
            [
                "1 lost.mp3",
                "2 never ever.mp3",
                "10 moonbeam.mp3",
                "12 emerald.mp3"
            ]
        );
        assert_eq!(natural_cmp("02 x.mp3", "2 x.mp3"), Ordering::Greater);
        assert_eq!(natural_cmp("03 a.mp3", "10 a.mp3"), Ordering::Less);
    }
}
