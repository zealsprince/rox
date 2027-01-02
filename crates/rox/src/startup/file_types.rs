//! The installer (`scripts/rox.iss`) writes the same ProgIDs and scheme: change them together.
//! The audio formats are the installer's alone, since their icons only exist where it put them and
//! only its uninstaller takes their keys out again.

use std::path::Path;

const DOCUMENTS: [(&str, &str, &str); 4] = [
    (".roxw", "rox.workspace", "rox workspace"),
    (".roxp", "rox.plugin", "rox plugin"),
    (".roxr", "rox.renderer", "rox renderer"),
    (".roxo", "rox.object", "rox object"),
];

#[derive(Debug, PartialEq, Eq)]
struct Entry {
    key: String,
    name: &'static str,
    data: String,
}

fn entry(key: &str, name: &'static str, data: &str) -> Entry {
    Entry {
        key: key.to_string(),
        name,
        data: data.to_string(),
    }
}

fn entries(exe: &Path) -> Vec<Entry> {
    let exe = exe.display();
    let icon = format!("{exe},0");
    let open = format!("\"{exe}\" \"%1\"");
    let mut out = Vec::new();

    for (extension, prog_id, type_name) in DOCUMENTS {
        out.push(entry(extension, "", prog_id));
        out.push(entry(prog_id, "", type_name));
        out.push(entry(&format!("{prog_id}\\DefaultIcon"), "", &icon));
        out.push(entry(
            &format!("{prog_id}\\shell\\open\\command"),
            "",
            &open,
        ));
    }

    out.push(entry("rox", "", "URL:rox"));
    out.push(entry("rox", "URL Protocol", ""));
    out.push(entry("rox\\shell\\open\\command", "", &open));
    out
}

#[cfg(windows)]
pub fn heal() {
    if rox_core::settings::portable() {
        return;
    }

    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(e) => {
            log::warn!("file types: no path for the running exe: {e}");
            return;
        }
    };

    let mut written = 0;
    for entry in entries(&exe) {
        if registry::read(&entry).as_deref() == Some(entry.data.as_str()) {
            continue;
        }

        match registry::write(&entry) {
            Ok(()) => written += 1,
            Err(code) => log::warn!(
                "file types: writing {}\\{} failed with error {code}",
                entry.key,
                entry.name
            ),
        }
    }

    if written > 0 {
        registry::notify_shell();
        log::info!(
            "file types: wrote {written} registry values for {}",
            exe.display()
        );
    }
}

#[cfg(windows)]
mod registry {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW,
    };
    use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
    use windows::core::PCWSTR;

    use super::Entry;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn subkey(entry: &Entry) -> Vec<u16> {
        wide(&format!("Software\\Classes\\{}", entry.key))
    }

    fn name(entry: &Entry, buffer: &[u16]) -> PCWSTR {
        if entry.name.is_empty() {
            PCWSTR::null()
        } else {
            PCWSTR(buffer.as_ptr())
        }
    }

    pub(super) fn read(entry: &Entry) -> Option<String> {
        let subkey = subkey(entry);
        let value_name = wide(entry.name);

        // Two spare units, so an equal-length prefix of a longer value can't pass as a match.
        let mut buffer = vec![0u16; entry.data.encode_utf16().count() + 2];
        let mut bytes = (buffer.len() * 2) as u32;

        // SAFETY: both names are NUL-terminated and outlive the call; `bytes` is `buffer`'s size.
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                name(entry, &value_name),
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }

        let units = (bytes as usize / 2).saturating_sub(1);
        Some(String::from_utf16_lossy(&buffer[..units]))
    }

    pub(super) fn write(entry: &Entry) -> Result<(), u32> {
        let subkey = subkey(entry);
        let value_name = wide(entry.name);
        let data = wide(&entry.data);

        // SAFETY: every pointer is NUL-terminated and outlives the call; the count covers `data`.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                name(entry, &value_name),
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                (data.len() * 2) as u32,
            )
        };

        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(status.0)
        }
    }

    pub(super) fn notify_shell() {
        // SAFETY: SHCNE_ASSOCCHANGED takes no items.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value<'a>(entries: &'a [Entry], key: &str, name: &str) -> Option<&'a str> {
        entries
            .iter()
            .find(|e| e.key == key && e.name == name)
            .map(|e| e.data.as_str())
    }

    #[test]
    fn every_document_points_at_the_exe() {
        let exe = Path::new(r"C:\Users\Some One\AppData\Local\Programs\rox\rox.exe");
        let entries = entries(exe);
        let open = r#""C:\Users\Some One\AppData\Local\Programs\rox\rox.exe" "%1""#;

        for (extension, prog_id, type_name) in DOCUMENTS {
            assert_eq!(value(&entries, extension, ""), Some(prog_id));
            assert_eq!(value(&entries, prog_id, ""), Some(type_name));
            assert_eq!(
                value(&entries, &format!("{prog_id}\\DefaultIcon"), ""),
                Some(r"C:\Users\Some One\AppData\Local\Programs\rox\rox.exe,0")
            );
            assert_eq!(
                value(&entries, &format!("{prog_id}\\shell\\open\\command"), ""),
                Some(open)
            );
        }

        assert_eq!(
            DOCUMENTS.map(|(extension, prog_id, _)| (extension, prog_id)),
            [
                (".roxw", "rox.workspace"),
                (".roxp", "rox.plugin"),
                (".roxr", "rox.renderer"),
                (".roxo", "rox.object"),
            ]
        );

        for kind in rox_plugins::Kind::ALL {
            let ext = format!(".{}", kind.ext());
            assert!(
                DOCUMENTS.iter().any(|(extension, ..)| *extension == ext),
                "{ext}"
            );
        }
    }

    /// The installer's `Audio` table as (extension, ProgID, type name).
    fn installer_audio() -> Vec<[&'static str; 3]> {
        let script = include_str!("../../../../scripts/rox.iss");
        let (_, table) = script.split_once("#dim Audio[").unwrap();
        let (size, table) = table.split_once("] {").unwrap();
        let (table, _) = table.split_once('}').unwrap();

        let cells: Vec<&str> = table.split('"').skip(1).step_by(2).collect();
        assert_eq!(size, cells.len().to_string(), "the array's size");

        let (rows, rest) = cells.as_chunks::<3>();
        assert!(rest.is_empty(), "every row has three cells");
        rows.to_vec()
    }

    #[test]
    fn the_installer_registers_every_format_the_scanner_takes() {
        let rows = installer_audio();

        let extensions: Vec<&str> = rows.iter().map(|[extension, ..]| *extension).collect();
        assert_eq!(extensions, rox_library::scanner::EXTENSIONS);

        for [extension, prog_id, type_name] in &rows {
            assert!(
                DOCUMENTS.iter().all(|(_, own, _)| own != prog_id),
                "{extension} takes one of rox's own ProgIDs"
            );

            // The icon goes in once per run of a ProgID, so a split run installs it twice.
            let of_type: Vec<usize> = (0..rows.len())
                .filter(|&ix| rows[ix][1] == *prog_id)
                .collect();
            assert!(
                of_type.windows(2).all(|pair| pair[0] + 1 == pair[1]),
                "{prog_id}'s extensions sit together"
            );
            assert!(of_type.iter().all(|&ix| rows[ix][2] == *type_name));
        }
    }

    #[test]
    fn the_scheme_is_a_url_protocol() {
        let entries = entries(Path::new(r"C:\rox\rox.exe"));

        assert_eq!(value(&entries, "rox", ""), Some("URL:rox"));
        assert_eq!(value(&entries, "rox", "URL Protocol"), Some(""));
        assert_eq!(
            value(&entries, "rox\\shell\\open\\command", ""),
            Some(r#""C:\rox\rox.exe" "%1""#)
        );
    }

    #[test]
    fn no_value_is_listed_twice() {
        let entries = entries(Path::new(r"C:\rox\rox.exe"));

        for (i, a) in entries.iter().enumerate() {
            assert!(
                !entries[i + 1..]
                    .iter()
                    .any(|b| b.key == a.key && b.name == a.name),
                "{a:?}"
            );
        }
    }
}
