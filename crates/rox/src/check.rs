//! No settings file is read or written: the data dir is pinned to the scratch folder first.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use rox_core::settings::{self, PluginRecord, roxo, roxw};
use rox_net::sources::addons as wire;
use rox_package::preview::{self, Preview};
use rox_plugins::sandbox::{Gaps, Support, Tier};
use rox_plugins::{Kind, LoadError, Loaded, package};
use rox_services::plugins::{self as host, Grant};

use crate::enable_card::{self, EnableCard, Mark, Model, ORDER, Part, Row, Section, Tone};

const USAGE: &str = "\
usage: rox --check <file> [--since <older file>] [--previews <dir>]
       rox --check-addons <site dir>

--check reads a .roxp, .roxr, .roxw or .roxo the way rox's own import does and
prints what it found as JSON. --since words the consent card as an update
from the older file. --previews writes the pictures that passed into a new
folder. --check-addons reads <site dir>/v1/ with rox's Add-ons parser.
Exit 0 passes, 1 is refused, 2 is a usage error.";

const FULL_ABI: u32 = 6;

pub(crate) fn from_args() -> Option<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let verb = args.first()?.as_str();
    if !is_check(verb) {
        return None;
    }

    Some(match parse(&args) {
        Ok(asked) => run(asked),
        Err(why) => {
            eprintln!("rox: {why}\n\n{USAGE}");
            2
        }
    })
}

// A check verb this build doesn't know still has to be answered here. Left to fall
// through it starts the app, and the build script that asked waits on a window.
fn is_check(verb: &str) -> bool {
    verb.starts_with("--check")
}

#[derive(Debug, PartialEq)]
enum Asked {
    File {
        file: PathBuf,
        since: Option<PathBuf>,
        previews: Option<PathBuf>,
    },
    Addons(PathBuf),
}

fn parse(args: &[String]) -> Result<Asked, String> {
    let mut args = args.iter();
    let verb = args.next().map(String::as_str);

    if verb == Some("--check-addons") {
        return match (args.next(), args.next()) {
            (Some(dir), None) => Ok(Asked::Addons(dir.into())),
            _ => Err("--check-addons takes one folder".into()),
        };
    }

    if let Some(unknown) = verb.filter(|verb| *verb != "--check") {
        return Err(format!("{unknown} isn't a check this rox has"));
    }

    let file = args.next().ok_or("--check takes a file")?;
    let mut since = None;
    let mut previews = None;

    while let Some(flag) = args.next() {
        let value = args.next().ok_or_else(|| format!("{flag} takes a path"))?;
        match flag.as_str() {
            "--since" => since = Some(value.into()),
            "--previews" => previews = Some(value.into()),
            _ => return Err(format!("{flag} isn't a --check option")),
        }
    }

    Ok(Asked::File {
        file: file.into(),
        since,
        previews,
    })
}

fn run(asked: Asked) -> i32 {
    rox_i18n::set_locale(Some(rox_i18n::SOURCE_LOCALE));

    let report = match asked {
        Asked::Addons(dir) => check_addons(&dir),
        Asked::File {
            file,
            since,
            previews,
        } => {
            let scratch = Scratch::new("run");
            if !settings::use_data_dir(scratch.join("data")) {
                eprintln!("rox: the data dir was read before the check started");
                return 2;
            }

            let checked = check_file(&scratch, &file, since.as_deref(), previews.as_deref());
            drop(scratch);
            checked
        }
    };

    let ok = report["ok"] == json!(true);
    match serde_json::to_string_pretty(&report) {
        Ok(text) => println!("{text}"),
        Err(e) => {
            eprintln!("rox: {e}");
            return 2;
        }
    }

    if ok { 0 } else { 1 }
}

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("rox-check-{tag}-{}", std::process::id()));
        let _ = rox_package::fresh::dir(&dir);

        Scratch(dir)
    }

    fn join(&self, rel: &str) -> PathBuf {
        self.0.join(rel)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

// ── One file ──

fn check_file(scratch: &Scratch, file: &Path, since: Option<&Path>, out: Option<&Path>) -> Value {
    let name = file
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let refused = |why: String| json!({ "ok": false, "file": name, "refused": why });

    let ext = file
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let (bytes, sha256) = match measure(file) {
        Ok(measured) => measured,
        Err(why) => return refused(why),
    };

    let checked = match (Kind::of_ext(&ext), ext.as_str()) {
        (Some(_), _) => check_package(scratch, file, since),
        (None, roxw::EXT) => check_workspace(scratch, file),
        (None, roxo::EXT) => check_object(scratch, file),
        _ => Err("it isn't a .roxp, .roxr, .roxw or .roxo file".into()),
    };
    let found = match checked {
        Ok(found) => found,
        Err(why) => return refused(why),
    };

    let unpacked = match unpacked(file, &ext) {
        Ok(unpacked) => unpacked,
        Err(why) => return refused(why),
    };

    if let (Some(out), Some(pictures)) = (out, found.get("previews"))
        && let Err(why) = write_previews(file, &ext, pictures, scratch, out)
    {
        return refused(why);
    }

    let mut report = json!({
        "ok": true,
        "file": name,
        "format": ext,
        "bytes": bytes,
        "sha256": sha256,
        "unpacked_bytes": unpacked.0,
        "entries": unpacked.1,
    });
    if let (Some(report), Value::Object(found)) = (report.as_object_mut(), found) {
        report.extend(found);
    }

    report
}

fn measure(file: &Path) -> Result<(u64, String), String> {
    let mut reader = std::fs::File::open(file).map_err(|e| format!("{}: {e}", file.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut total = 0u64;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| format!("{}: {e}", file.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }

    Ok((total, format!("{:x}", hasher.finalize())))
}

fn unpacked(file: &Path, ext: &str) -> Result<(u64, usize), String> {
    let limits = match (Kind::of_ext(ext), ext) {
        (Some(_), _) => package::LIMITS,
        (None, roxw::EXT) => roxw::LIMITS,
        _ => roxo::LIMITS,
    };
    let entries = rox_package::list(file, &limits)?;

    Ok((entries.iter().map(|entry| entry.bytes).sum(), entries.len()))
}

// ── Plugins and renderers ──

fn scan_package(scratch: &Scratch, file: &Path, slot: &str) -> Result<Loaded, String> {
    let peek = package::peek(file)?;
    let kind = peek.manifest.kind();

    let folder = scratch.join(&format!("{slot}/{}", kind.folder()));
    let cache = scratch.join(&format!("{slot}/cache"));
    rox_package::fresh::dir(&folder).map_err(|e| e.to_string())?;

    let copy = folder.join(format!("{}.{}", peek.manifest.id, kind.ext()));
    rox_package::fresh::copy(file, &copy).map_err(|e| e.to_string())?;

    let loaded = rox_plugins::loader::scan(&[(kind, &folder)], &cache)
        .into_iter()
        .find(|loaded| loaded.id == peek.manifest.id)
        .ok_or_else(|| format!("{} didn't scan", peek.manifest.id))?;

    let Some(read) = loaded.manifest.as_ref() else {
        return Err(match &loaded.error {
            Some(why) => why.to_string(),
            None => format!("{} doesn't load", loaded.id),
        });
    };

    match &loaded.error {
        None => Ok(loaded),

        // What this machine has installed is no fact about the file, and a list of add-ons is
        // built on one machine for all of them. The loader stops at this, so what it checks
        // after it is checked here.
        Some(why) if not_here(why) => {
            rox_plugins::manifest::entries_present(read, &loaded.dir).map_err(|e| e.to_string())?;
            rox_plugins::manifest::icon_for(read, &loaded.dir).map_err(|e| e.to_string())?;
            rox_plugins::manifest::action_icons_for(read, &loaded.dir)
                .map_err(|e| e.to_string())?;

            Ok(loaded)
        }

        Some(why) => Err(why.to_string()),
    }
}

/// A package that loads on a machine with the interpreter it names, or on a platform it has a
/// build for.
fn not_here(why: &LoadError) -> bool {
    matches!(
        why,
        LoadError::NoInterpreter { .. } | LoadError::NoBuild { .. }
    )
}

fn here(loaded: &Loaded) -> Value {
    match loaded.error.as_ref().filter(|why| not_here(why)) {
        Some(why) => json!({ "runs": false, "why": why.to_string() }),
        None => json!({ "runs": true }),
    }
}

fn declared_tier(loaded: &Loaded) -> Option<Tier> {
    let caps = &loaded.manifest.as_ref()?.capabilities;
    let full = Support::Sandbox {
        abi: FULL_ABI,
        gaps: Gaps::default(),
    };

    let (unconfined, access) = match &caps.renderer {
        Some(cap) => (cap.unconfined, cap.access.clone()),
        None => rox_plugins::sandbox::plugin_asks(caps)?,
    };

    Some(Tier::of(unconfined, &access, &full, Vec::new))
}

fn as_reviewed(mut loaded: Loaded) -> Loaded {
    for (_, found) in &mut loaded.programs {
        *found = false;
    }

    loaded
}

fn check_package(scratch: &Scratch, file: &Path, since: Option<&Path>) -> Result<Value, String> {
    let loaded = as_reviewed(scan_package(scratch, file, "now")?);
    let manifest = loaded
        .manifest
        .clone()
        .ok_or("the package has no manifest")?;
    // rox shows a package with a bad translation, but a reviewer is never handed one.
    if !manifest.translated.left_out.is_empty() {
        return Err(manifest.translated.left_out.join("; "));
    }
    let tier = declared_tier(&loaded);

    let record = match since {
        Some(older) => {
            let was = as_reviewed(
                scan_package(scratch, older, "since")
                    .map_err(|why| format!("the older file: {why}"))?,
            );
            if was.id != loaded.id {
                return Err(format!(
                    "the older file holds {}, not {}",
                    was.id, loaded.id
                ));
            }

            Some(PluginRecord {
                id: was.id.clone(),
                hash: was.hash.clone(),
                approved_manifest: was.document.clone(),
                sandbox: declared_tier(&was)
                    .map(|tier| tier.key())
                    .unwrap_or_default(),
                ..PluginRecord::default()
            })
        }
        None => None,
    };

    let card = EnableCard::with_tier(loaded.clone(), record.as_ref(), tier.clone())
        .ok_or("the package has no manifest")?;
    let model = card.model();

    let pictures = plugin_previews(&loaded, &manifest.meta.previews);
    let grants = host::grants(&manifest);
    let asks: Vec<&str> = grants
        .iter()
        .filter(|grant| enable_card::is_ask(**grant))
        .map(|grant| grant_key(*grant))
        .collect();
    let caps = &manifest.capabilities;
    let access = match &caps.renderer {
        Some(cap) => Some(&cap.access),
        None => caps.sandbox.as_ref(),
    };
    let folders: Vec<&str> = access
        .map(|access| access.folders().into_iter().map(|f| f.key()).collect())
        .unwrap_or_default();

    let hosts: Option<Vec<String>> = access.and_then(|access| access.hosts.clone());
    let picked: Vec<String> = access.map(|access| access.picked()).unwrap_or_default();

    let kind = match manifest.is_renderer() {
        true => "renderer",
        false => "plugin",
    };
    let sandbox = match &tier {
        Some(tier) => tier.key(),
        None => "plugin".to_string(),
    };

    let mut report = json!({
        "kind": kind,
        "id": manifest.id,
        "name": manifest.name,
        "author": manifest.meta.author,
        "version": manifest.version,
        "license": manifest.meta.license,
        "website": manifest.meta.website,
        "description": manifest.meta.description,
        "previews": pictures.0,
        "previews_skipped": pictures.1,
        "requires": [],
        "api": manifest.api,
        "entry": entry_json(&manifest.entry),
        "here": here(&loaded),
        "programs": manifest.programs,
        "sandbox": sandbox,
        "sandboxed": tier.as_ref().is_some_and(Tier::sandboxed),
        "grants": grants.iter().map(|grant| grant_key(*grant)).collect::<Vec<_>>(),
        "asks": asks,
        "folders": folders,
        "network": match access {
            Some(access) if access.network => json!("any"),
            Some(access) if access.hosts.is_some() => json!("hosts"),
            _ => json!("none"),
        },
        "picked_folders": picked,
        "card": model_json(&model, &pictures.0),
        "card_text": model_text(&model, &pictures.0),
        "update": record.is_some(),
        "languages": manifest.translated.languages,
        "strings": strings_json(&manifest),
    });

    if let Some(hosts) = hosts {
        report["hosts"] = json!(hosts);
    }

    Ok(report)
}

/// Every string rox translates, as the package's row and menus show it, beside its translations.
fn strings_json(manifest: &rox_plugins::Manifest) -> Vec<Value> {
    let mut out = Vec::new();

    let picked = manifest
        .capabilities
        .sandbox
        .as_ref()
        .map(|access| access.picked())
        .unwrap_or_default();
    let config = manifest.config_schema["properties"].as_object();
    for (key, property) in config.into_iter().flatten() {
        if !picked.contains(key) {
            let texts = manifest.translated.config.get(key);
            out.extend(field_json(&format!("config.{key}"), property, texts));
        }
    }

    let actions = manifest.capabilities.source.iter().flat_map(|s| &s.actions);
    for action in actions {
        let at = format!("actions.{}", action.id);
        out.extend(string_json(
            format!("{at}.label"),
            &action.label,
            &action.labels,
        ));
        for (key, property) in action.param_fields() {
            let texts = action.fields.get(&key);
            out.extend(field_json(&format!("{at}.params.{key}"), &property, texts));
        }
    }

    let settings = manifest
        .capabilities
        .renderer
        .iter()
        .flat_map(|r| &r.settings);
    for setting in settings {
        let at = format!("settings.{}", setting.key);
        out.extend(string_json(
            format!("{at}.title"),
            &setting.title,
            &setting.titles,
        ));
        for choice in &setting.choices {
            let at = format!("{at}.choices.{}", choice.value);
            out.extend(string_json(at, &choice.label, &choice.labels));
        }
    }

    out
}

fn field_json(
    at: &str,
    property: &Value,
    texts: Option<&rox_plugins::translations::FieldText>,
) -> Vec<Value> {
    let none = rox_plugins::translations::Translated::default();
    let parts = [
        ("title", texts.map_or(&none, |texts| &texts.title)),
        (
            "description",
            texts.map_or(&none, |texts| &texts.description),
        ),
    ];

    parts
        .into_iter()
        .filter_map(|(part, texts)| {
            let plain = property[part].as_str().unwrap_or_default();
            string_json(format!("{at}.{part}"), plain, texts)
        })
        .collect()
}

fn string_json(
    at: String,
    plain: &str,
    texts: &rox_plugins::translations::Translated,
) -> Option<Value> {
    if plain.is_empty() && texts.is_empty() {
        return None;
    }

    let translations: serde_json::Map<String, Value> = texts
        .iter()
        .map(|(tag, text)| (tag.to_string(), json!(text)))
        .collect();

    Some(json!({ "at": at, "plain": plain, "translations": translations }))
}

fn entry_json(entry: &rox_plugins::manifest::Entry) -> Value {
    match entry {
        rox_plugins::manifest::Entry::Script(script) => json!({
            "script": { "path": script.path, "interpreter": script.interpreter, "args": script.args },
        }),
        rox_plugins::manifest::Entry::Native(platforms) => json!({ "native": platforms }),
    }
}

fn grant_key(grant: Grant) -> &'static str {
    match grant {
        Grant::MusicSignals => "music-signals",
        Grant::Pointer => "pointer",
        Grant::WantedSignals => "wanted-signals",
        Grant::Palette => "palette",
        Grant::Cover => "cover",
        Grant::Spectrum => "spectrum",
        Grant::Tags => "tags",
        Grant::Network => "network",
        Grant::ReadLibrary => "read-library",
        Grant::ReadFolders => "read-folders",
        Grant::Hosts => "hosts",
        Grant::PickedFolder => "picked-folder",
    }
}

fn plugin_previews(loaded: &Loaded, declared: &[Preview]) -> (Vec<Value>, Vec<String>) {
    pictures(declared, |preview| preview::read_file(&loaded.dir, preview))
}

fn pictures(
    declared: &[Preview],
    read: impl Fn(&Preview) -> Result<Vec<u8>, String>,
) -> (Vec<Value>, Vec<String>) {
    let (usable, mut skipped) = preview::sorted(declared);
    let mut out = Vec::new();

    for preview in usable {
        let checked = read(&preview).and_then(|bytes| {
            preview::check(&preview.file, &bytes).map(|picture| (picture, bytes.len()))
        });

        match checked {
            Ok((picture, bytes)) => out.push(json!({
                "file": preview.file,
                "caption": preview.caption,
                "theme": preview.theme.map(|theme| match theme {
                    preview::Theme::Light => "light",
                    preview::Theme::Dark => "dark",
                }),
                "format": format!("{:?}", picture.format).to_lowercase(),
                "width": picture.width,
                "height": picture.height,
                "bytes": bytes,
            })),
            Err(why) => skipped.push(why),
        }
    }

    (out, skipped)
}

fn write_previews(
    file: &Path,
    ext: &str,
    pictures: &Value,
    scratch: &Scratch,
    out: &Path,
) -> Result<(), String> {
    if out.symlink_metadata().is_ok() {
        return Err(format!("{} already exists", out.display()));
    }
    std::fs::create_dir_all(out).map_err(|e| format!("{}: {e}", out.display()))?;

    let unpacked = match Kind::of_ext(ext) {
        Some(_) => Some(scan_package(scratch, file, "previews")?.dir),
        None => None,
    };

    for picture in pictures.as_array().into_iter().flatten() {
        let Some(path) = picture["file"].as_str() else {
            continue;
        };
        let preview = Preview {
            file: path.to_string(),
            ..Preview::default()
        };

        let bytes = match (&unpacked, ext) {
            (Some(dir), _) => preview::read_file(dir, &preview)?,
            (None, roxw::EXT) => roxw::read_preview(file, &preview)?,
            (None, _) => roxo::read_preview(file, &preview)?,
        };
        preview::check(path, &bytes)?;

        let leaf = path.strip_prefix(preview::DIR).unwrap_or(path);
        rox_package::fresh::write(&out.join(leaf), &bytes)
            .map_err(|e| format!("{}: {e}", out.display()))?;
    }

    Ok(())
}

// ── Workspaces and objects ──

fn check_workspace(scratch: &Scratch, file: &Path) -> Result<Value, String> {
    let dir = scratch.join("workspaces");
    let bundle = crate::workspaces::import_file_in(&dir, file)?;

    let card = roxw::read_bundle(file)?;
    let pictures = pictures(&card.meta.previews, |preview| {
        roxw::read_preview(file, preview)
    });
    let shaders = crate::workspaces::unapproved_shaders(&bundle);

    Ok(json!({
        "kind": "workspace",
        "id": null,
        "name": card.name,
        "author": bundle.meta.author,
        "version": bundle.meta.version,
        "license": bundle.meta.license,
        "website": bundle.meta.website,
        "description": bundle.meta.description,
        "previews": pictures.0,
        "previews_skipped": pictures.1,
        "requires": crate::workspaces::required(&bundle),
        "shaders": shaders_json(&shaders),
        "wears_shaders": crate::workspaces::wears_shaders(&bundle),
        "assets": bundle.assets.len(),
    }))
}

fn check_object(scratch: &Scratch, file: &Path) -> Result<Value, String> {
    let dir = scratch.join("objects");
    crate::objects::install_in(&dir, file)?;

    let bundle = roxo::read_bundle(file)?;
    for asset in &bundle.assets {
        roxo::read_asset(file, asset)?;
    }

    let pictures = pictures(&bundle.meta.previews, |preview| {
        roxo::read_preview(file, preview)
    });
    let shaders: Vec<Value> = bundle
        .shaders
        .iter()
        .filter(|shader| !rox_panel_api::panel::shader::approved(&shader.source))
        .map(|shader| shader_json(&shader.name, &shader.source))
        .collect();

    Ok(json!({
        "kind": "object",
        "id": null,
        "name": bundle.name,
        "author": bundle.meta.author,
        "version": bundle.meta.version,
        "license": bundle.meta.license,
        "website": bundle.meta.website,
        "description": bundle.meta.description,
        "previews": pictures.0,
        "previews_skipped": pictures.1,
        "requires": crate::objects::required(&bundle),
        "shaders": shaders,
        "assets": bundle.assets.len(),
    }))
}

fn shaders_json(shaders: &[crate::workspaces::PendingShader]) -> Vec<Value> {
    shaders
        .iter()
        .map(|shader| shader_json(&shader.label, &shader.source))
        .collect()
}

fn shader_json(label: &str, source: &str) -> Value {
    json!({
        "label": label,
        "fingerprint": rox_panel_api::panel::shader::fingerprint(source),
        "lines": source.trim().lines().count(),
    })
}

// ── The card as data and as text ──

fn mark_key(mark: Mark) -> &'static str {
    match mark {
        Mark::New => "settings-plugins-card-mark-new",
        Mark::Removed => "settings-plugins-card-mark-removed",
        Mark::Changed => "settings-plugins-card-mark-changed",
    }
}

fn tone_name(tone: Tone) -> &'static str {
    match tone {
        Tone::Calm => "calm",
        Tone::Caution => "caution",
        Tone::Strong => "strong",
    }
}

fn row_json(row: &Row) -> Value {
    json!({
        "text": row.text.as_ref(),
        "note": row.note.as_ref().map(|note| note.to_string()),
        "detail": row.detail.as_ref().map(|detail| json!({
            "summary": detail.summary.as_ref(),
            "lines": detail.lines.iter().map(|line| line.to_string()).collect::<Vec<_>>(),
        })),
        "sends": row.sends.as_ref().map(|sends| sends.to_string()),
    })
}

fn section_json(section: &Section) -> Value {
    json!({
        "heading": section.heading.as_ref(),
        "rows": section.rows.iter().map(row_json).collect::<Vec<_>>(),
    })
}

fn model_json(model: &Model, previews: &[Value]) -> Value {
    json!({
        "title": model.title.as_ref(),
        "kind": model.kind.as_ref(),
        "byline": model.byline.as_ref(),
        "purpose": model.purpose.as_ref().map(|purpose| purpose.to_string()),
        "changed": model.why.iter().map(|item| json!({
            "mark": item.mark.map(|mark| rox_i18n::t!(mark_key(mark)).to_string()),
            "text": item.text.as_ref(),
        })).collect::<Vec<_>>(),
        "description": model.description.as_ref().map(|text| text.to_string()),
        "previews": previews.iter().map(|picture| picture["file"].clone()).collect::<Vec<_>>(),
        "runs": {
            "tone": tone_name(model.runs.tone),
            "lines": model.runs.lines.iter().map(|line| line.to_string()).collect::<Vec<_>>(),
            "asks": model.runs.asks.as_ref().map(section_json),
            "gaps": model.runs.gaps.as_ref().map(section_json),
        },
        "sections": model.sections.iter().map(section_json).collect::<Vec<_>>(),
    })
}

fn rows_text(section: &Section, out: &mut Vec<String>) {
    out.push(section.heading.to_string());

    for row in &section.rows {
        out.push(format!("- {}", row.text));
        if let Some(note) = &row.note {
            out.push(format!("  {note}"));
        }
        if let Some(detail) = &row.detail {
            out.push(format!("  {}: {}", detail.summary, detail.lines.join(", ")));
        }
        if let Some(sends) = &row.sends {
            out.push(format!("  {sends}"));
        }
    }
}

fn model_text(model: &Model, previews: &[Value]) -> String {
    let mut blocks: Vec<Vec<String>> = Vec::new();

    for part in ORDER {
        let mut out = Vec::new();

        match part {
            Part::Head => {
                out.push(model.title.to_string());
                out.push(model.kind.to_string());
                out.push(model.byline.to_string());
                out.extend(model.purpose.iter().map(|purpose| purpose.to_string()));
            }

            Part::Why if !model.why.is_empty() => {
                out.push(rox_i18n::t!("settings-plugins-card-changed").to_string());
                for item in &model.why {
                    match item.mark {
                        Some(mark) => {
                            out.push(format!("- {}: {}", rox_i18n::t!(mark_key(mark)), item.text))
                        }
                        None => out.push(format!("- {}", item.text)),
                    }
                }
            }

            Part::Authors => {
                if let Some(text) = &model.description {
                    blocks.push(
                        std::iter::once(
                            rox_i18n::t!("settings-plugins-card-description").to_string(),
                        )
                        .chain(text.lines().map(|line| format!("> {line}")))
                        .collect(),
                    );
                }

                for picture in previews {
                    let file = picture["file"].as_str().unwrap_or_default();
                    match picture["caption"]
                        .as_str()
                        .filter(|caption| !caption.is_empty())
                    {
                        Some(caption) => out.push(format!("[{file}] {caption}")),
                        None => out.push(format!("[{file}]")),
                    }
                }
            }

            Part::Runs => {
                out.extend(model.runs.lines.iter().map(|line| line.to_string()));
                for section in [&model.runs.asks, &model.runs.gaps].into_iter().flatten() {
                    rows_text(section, &mut out);
                }
            }

            Part::Sections => {
                for section in &model.sections {
                    rows_text(section, &mut out);
                }
            }

            Part::Why => {}
        }

        if !out.is_empty() {
            blocks.push(out);
        }
    }

    blocks
        .into_iter()
        .map(|block| block.join("\n"))
        .collect::<Vec<_>>()
        .join("\n\n")
}

// ── A built add-ons site ──

fn check_addons(site: &Path) -> Value {
    let root = site.join("v1");
    let mut problems: Vec<String> = Vec::new();

    let index = match read_capped(&root.join("index.json"), wire::INDEX_MAX)
        .and_then(|text| wire::parse_index(&text))
    {
        Ok(index) => index,
        Err(why) => return json!({ "ok": false, "problems": [why] }),
    };
    problems.extend(index.dropped.iter().map(|why| format!("index: {why}")));

    let newest = format!("{}.0.0", u64::MAX);

    for summary in &index.packages {
        let id = &summary.key();

        if let Some(path) = &summary.preview
            && let Err(why) = check_picture(&root, path)
        {
            problems.push(format!("{id}: {why}"));
        }

        // parse_index kept only known kinds and slug ids, so the path stays under packages/.
        let path = wire::record_path(summary.kind.key().unwrap_or_default(), &summary.id);
        let record = match read_capped(&root.join(path), wire::RECORD_MAX)
            .and_then(|text| wire::parse_record(&summary.id, &text))
        {
            Ok(record) => record,
            Err(why) => {
                problems.push(format!("{id}: {why}"));
                continue;
            }
        };
        problems.extend(
            record
                .dropped
                .iter()
                .map(|why| format!("{id}: record {why}")),
        );

        let latest = &summary.latest;
        match record.versions.first() {
            Some(first)
                if first.version == latest.version
                    && first.file == latest.file
                    && first.bytes == latest.bytes
                    && first.sha256 == latest.sha256
                    && first.min_rox == latest.min_rox => {}
            Some(_) => problems.push(format!(
                "{id}: the record's newest version isn't the index's latest"
            )),
            None => problems.push(format!("{id}: the record lists no version")),
        }

        for version in &record.versions {
            if let Err(why) = crate::addons::runs_here(&version.min_rox, &newest) {
                problems.push(format!("{id} {}: {why}", version.version));
            }
            // A linked file isn't in the folder, and this check asks no network.
            if wire::file_host(&version.file).is_none()
                && let Err(why) =
                    check_published(&root, &version.file, version.bytes, &version.sha256)
            {
                problems.push(format!("{id} {}: {why}", version.version));
            }
        }

        for picture in &record.previews {
            if let Err(why) = check_picture(&root, &picture.file) {
                problems.push(format!("{id}: {why}"));
            }
        }
    }

    json!({
        "ok": problems.is_empty(),
        "packages": index.packages.len(),
        "problems": problems,
    })
}

fn read_capped(path: &Path, cap: u64) -> Result<String, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(cap + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;

    if bytes.len() as u64 > cap {
        return Err(format!(
            "{} is past the client's {cap} byte cap",
            path.display()
        ));
    }

    String::from_utf8(bytes).map_err(|_| format!("{} isn't UTF-8", path.display()))
}

fn check_published(root: &Path, file: &str, bytes: u64, sha256: &str) -> Result<(), String> {
    let (found, hash) = measure(&root.join(file))?;
    if found != bytes {
        return Err(format!(
            "{file} is {found} bytes, and Add-ons lists {bytes}"
        ));
    }
    if hash != sha256 {
        return Err(format!("{file} doesn't match its sha256"));
    }

    Ok(())
}

fn check_picture(root: &Path, path: &str) -> Result<(), String> {
    let bytes = std::fs::read(root.join(path)).map_err(|e| format!("{path}: {e}"))?;
    if bytes.len() as u64 > wire::PREVIEW_MAX {
        return Err(format!("{path} is past the client's preview cap"));
    }

    let picture = preview::sniff(&bytes).map_err(|why| format!("{path}: {why}"))?;
    if preview::Format::of_name(path) != Some(picture.format) {
        return Err(format!("{path} holds another format than its name says"));
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    use rox_core::settings::WorkspaceBundle;
    use rox_core::settings::roxo::ObjectBundle;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| arg.to_string()).collect()
    }

    fn write(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn renderer(scratch: &Scratch, id: &str, version: &str, renderer: Value) -> PathBuf {
        translated(scratch, id, version, renderer, Value::Null)
    }

    fn translated(
        scratch: &Scratch,
        id: &str,
        version: &str,
        renderer: Value,
        translations: Value,
    ) -> PathBuf {
        let folder = scratch.join(&format!("src/{version}/{id}"));
        let manifest = json!({
            "id": id,
            "name": "Glow",
            "version": version,
            "api": 1,
            "entry": { "native": { rox_plugins::manifest::platform(): "bin/glow" } },
            "meta": { "author": "someone", "license": "MIT" },
            "capabilities": { "renderer": renderer },
            "translations": translations,
        });
        write(
            &folder.join("renderer.json"),
            manifest.to_string().as_bytes(),
        );
        write(&folder.join("bin/glow"), b"binary");

        let archive = scratch.join(&format!("{id}-{version}.roxr"));
        package::pack(&folder, Kind::Renderer, &archive).expect("the renderer packs");

        archive
    }

    #[test]
    fn the_options_read() {
        assert_eq!(
            parse(&args(&["--check", "a.roxp", "--since", "old.roxp"])).unwrap(),
            Asked::File {
                file: "a.roxp".into(),
                since: Some("old.roxp".into()),
                previews: None,
            }
        );
        assert_eq!(
            parse(&args(&["--check-addons", "_site"])).unwrap(),
            Asked::Addons("_site".into())
        );

        for bad in [
            &["--check"][..],
            &["--check", "a.roxp", "--since"],
            &["--check", "a.roxp", "--approve", "x"],
            &["--check-addons"],
            &["--check-addons", "a", "b"],
            &["--check-catalog", "_site"],
            &["--checks", "a.roxp"],
        ] {
            assert!(parse(&args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_check_this_build_doesnt_know_is_answered_and_never_starts_the_app() {
        for verb in [
            "--check",
            "--check-addons",
            "--check-catalog",
            "--check-later",
        ] {
            assert!(is_check(verb), "{verb}");
        }

        for verb in [
            "--fresh",
            "--new-instance",
            "--portable",
            "track.flac",
            "check",
        ] {
            assert!(!is_check(verb), "{verb}");
        }

        assert_eq!(
            parse(&args(&["--check-catalog", "_site"])).unwrap_err(),
            "--check-catalog isn't a check this rox has"
        );
    }

    #[test]
    fn a_renderer_reports_its_tier_its_asks_and_its_card() {
        let scratch = Scratch::new("test-renderer");
        let file = renderer(
            &scratch,
            "glow",
            "1.0",
            json!({ "label": "Glow", "palette": true, "access": { "network": true, "read": ["music"] } }),
        );

        let report = check_file(&scratch, &file, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(report["kind"], "renderer");
        assert_eq!(report["format"], "roxr");
        assert_eq!(report["id"], "glow");
        assert_eq!(report["sandbox"], "sandboxed network read:music");
        assert_eq!(report["asks"], json!(["network", "read-folders"]));
        assert_eq!(report["folders"], json!(["music"]));
        assert_eq!(report["sha256"].as_str().unwrap().len(), 64);

        let text = report["card_text"].as_str().unwrap();
        assert!(
            text.starts_with("Switch on \"Glow\"?\nRenderer\n"),
            "{text}"
        );
        let banner = text
            .find("Sandboxed: it reads only the folders listed below. It can reach any computer")
            .unwrap();
        let asks = text.find("It asks for\n- The network").unwrap();
        let gets = text.find("It will have access to").unwrap();
        assert!(banner < asks && asks < gets, "{text}");
        assert_eq!(report["card"]["runs"]["tone"], "caution");
    }

    #[test]
    fn an_update_words_what_it_newly_asks_for() {
        let scratch = Scratch::new("test-update");
        let older = renderer(&scratch, "glow", "1.0", json!({ "label": "Glow" }));
        let newer = renderer(
            &scratch,
            "glow",
            "2.0",
            json!({ "label": "Glow", "cover": true, "access": { "network": true } }),
        );

        let report = check_file(&scratch, &newer, Some(&older), None);
        assert_eq!(report["update"], json!(true), "{report}");

        let changed: Vec<&str> = report["card"]["changed"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|item| item["text"].as_str())
            .collect();
        assert!(
            changed.contains(&"Network") && changed.contains(&"Cover art"),
            "{changed:?}"
        );
    }

    #[test]
    fn a_renderer_reports_its_languages_and_refuses_a_bad_translation() {
        let scratch = Scratch::new("test-translations");
        let settings = json!({ "label": "Glow", "settings": [{
            "key": "look", "type": "enum", "title": "Look",
            "choices": [{ "value": "ice", "label": "Ice" }, { "value": "ember", "label": "Ember" }]
        }] });

        let file = translated(
            &scratch,
            "glow",
            "1.0",
            settings.clone(),
            json!({ "de": { "settings": { "look": { "title": "Aussehen", "choices": { "ice": "Eis" } } } } }),
        );
        let report = check_file(&scratch, &file, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(report["languages"], json!(["de"]));
        assert_eq!(
            report["strings"],
            json!([
                { "at": "settings.look.title", "plain": "Look", "translations": { "de": "Aussehen" } },
                { "at": "settings.look.choices.ice", "plain": "Ice", "translations": { "de": "Eis" } },
                { "at": "settings.look.choices.ember", "plain": "Ember", "translations": {} },
            ])
        );
        assert_eq!(report["name"], "Glow", "identity is reported as written");

        let hostile = translated(
            &scratch,
            "glow",
            "2.0",
            settings,
            json!({ "de": { "settings": { "look": { "title": "Aus\u{202e}sehen" } } } }),
        );
        let report = check_file(&scratch, &hostile, None, None);
        assert_eq!(report["ok"], json!(false));
        assert_eq!(
            report["refused"],
            "renderer.json: translations.de.settings.look.title has a control or direction character"
        );
    }

    #[test]
    fn an_unconfined_renderer_says_so() {
        let scratch = Scratch::new("test-unconfined");
        let file = renderer(
            &scratch,
            "loose",
            "1.0",
            json!({ "label": "Loose", "unconfined": true }),
        );

        let report = check_file(&scratch, &file, None, None);
        assert_eq!(report["sandbox"], "unconfined");
        assert_eq!(report["sandboxed"], json!(false));
        assert_eq!(report["card"]["runs"]["tone"], "strong");
    }

    fn folder_as(scratch: &Scratch, id: &str, entry: Value, files: &[&str]) -> PathBuf {
        let folder = scratch.join(&format!("src/{id}"));
        let manifest = json!({
            "id": id,
            "name": "Far",
            "version": "1",
            "api": 1,
            "entry": entry,
            "meta": { "author": "someone", "license": "MIT" },
            "capabilities": { "renderer": { "label": "Far" } },
        });
        write(
            &folder.join("renderer.json"),
            manifest.to_string().as_bytes(),
        );
        for file in files {
            write(&folder.join(file), b"bytes");
        }

        // The packer refuses what this machine can't run, so the archive is made without it.
        let mut entries = vec![("renderer.json".to_string(), folder.join("renderer.json"))];
        entries.extend(
            files
                .iter()
                .map(|file| (file.to_string(), folder.join(file))),
        );
        let archive = scratch.join(&format!("{id}.roxr"));
        rox_package::pack(&archive, &entries).unwrap();

        archive
    }

    #[test]
    fn a_package_this_machine_cant_run_passes_and_says_so() {
        let scratch = Scratch::new("test-not-here");

        let here = renderer(&scratch, "glow", "1.0", json!({ "label": "Glow" }));
        let report = check_file(&scratch, &here, None, None);
        assert_eq!(report["here"], json!({ "runs": true }), "{report}");

        let script =
            json!({ "script": { "path": "run.js", "interpreter": "rox-no-such-interpreter" } });
        let unheard = folder_as(&scratch, "unheard", script, &["run.js"]);
        let report = check_file(&scratch, &unheard, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(
            report["here"],
            json!({ "runs": false, "why": "interpreter rox-no-such-interpreter not found" })
        );

        let elsewhere = match rox_plugins::manifest::platform().as_str() {
            "linux-x86_64" => "windows-x86_64",
            _ => "linux-x86_64",
        };
        let abroad = folder_as(
            &scratch,
            "abroad",
            json!({ "native": { elsewhere: "bin/far" } }),
            &["bin/far"],
        );
        let report = check_file(&scratch, &abroad, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(report["here"]["runs"], json!(false));
        assert!(
            report["here"]["why"]
                .as_str()
                .unwrap()
                .starts_with("no build for "),
            "{report}"
        );

        // A build the manifest names and the package doesn't hold is the file's own fault.
        let hollow = folder_as(
            &scratch,
            "hollow",
            json!({ "native": { elsewhere: "bin/far" } }),
            &[],
        );
        let report = check_file(&scratch, &hollow, None, None);
        assert_eq!(report["ok"], json!(false), "{report}");
        assert!(
            report["refused"].as_str().unwrap().contains("missing"),
            "{report}"
        );
    }

    #[test]
    fn a_package_that_doesnt_load_is_refused() {
        let scratch = Scratch::new("test-refused");

        let manifest = json!({
            "id": "broken",
            "name": "Broken",
            "version": "1",
            "api": 1,
            "entry": { "native": { rox_plugins::manifest::platform(): "bin/missing" } },
        });
        let source = scratch.join("broken/plugin.json");
        write(&source, manifest.to_string().as_bytes());
        let archive = scratch.join("broken.roxp");
        rox_package::pack(&archive, &[("plugin.json".into(), source)]).unwrap();

        let report = check_file(&scratch, &archive, None, None);
        assert_eq!(report["ok"], json!(false));
        assert!(
            report["refused"].as_str().unwrap().contains("missing"),
            "{report}"
        );

        let renderer = renderer(&scratch, "glow", "1.0", json!({ "label": "Glow" }));
        let as_plugin = scratch.join("glow-1.0.roxp");
        std::fs::copy(&renderer, &as_plugin).unwrap();
        let report = check_file(&scratch, &as_plugin, None, None);
        assert_eq!(report["ok"], json!(false));
        assert_eq!(
            report["refused"],
            "This is a renderer. A renderer ships as a .roxr file with a renderer.json manifest."
        );

        let fake = scratch.join("fake.roxw");
        write(&fake, b"<html></html>");
        assert_eq!(check_file(&scratch, &fake, None, None)["ok"], json!(false));
    }

    #[test]
    fn a_workspace_and_an_object_read_as_their_import_does() {
        let scratch = Scratch::new("test-formats");

        let mut bundle = WorkspaceBundle {
            name: "Plain".into(),
            ..WorkspaceBundle::default()
        };
        bundle.meta.author = "someone\u{202E}".into();
        bundle.meta.license = "CC0-1.0".into();
        let look = scratch.join("plain.roxw");
        std::fs::create_dir_all(scratch.join("empty")).unwrap();
        roxw::write(&look, &bundle, &scratch.join("empty")).unwrap();

        let report = check_file(&scratch, &look, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(report["kind"], "workspace");
        assert_eq!(report["name"], "Plain");

        assert_eq!(report["author"], "someone");

        let object = ObjectBundle {
            name: "Line".into(),
            item: json!({ "id": "a", "name": "", "content": { "kind": "text", "text": "hi", "size": 12, "color": "text" } }),
            ..ObjectBundle::default()
        };
        let file = scratch.join("line.roxo");
        roxo::write(&file, &object, &[]).unwrap();
        let report = check_file(&scratch, &file, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(report["kind"], "object");

        let empty = ObjectBundle {
            name: "Nothing".into(),
            ..ObjectBundle::default()
        };
        let file = scratch.join("nothing.roxo");
        roxo::write(&file, &empty, &[]).unwrap();
        assert_eq!(check_file(&scratch, &file, None, None)["ok"], json!(false));
    }

    #[test]
    fn a_workspace_reports_what_it_needs_by_kind_and_id() {
        let scratch = Scratch::new("test-requires");
        let bundle = WorkspaceBundle {
            name: "Aero".into(),
            layouts: vec![rox_core::settings::NamedLayout {
                name: "Main".into(),
                size: None,
                dump: json!({
                    "panel_name": "source browser",
                    "children": [],
                    "info": { "panel": { "source": "plugin:aero", "owner": "plugin:aero" } },
                }),
            }],
            backdrop_renderer: Some(rox_core::settings::BackdropRendererConfig {
                enabled: true,
                owner: "plugin:aero".into(),
                ..Default::default()
            }),
            requires: vec!["aero".into()],
            ..WorkspaceBundle::default()
        };
        let look = scratch.join("aero.roxw");
        std::fs::create_dir_all(scratch.join("empty")).unwrap();
        roxw::write(&look, &bundle, &scratch.join("empty")).unwrap();

        let report = check_file(&scratch, &look, None, None);
        assert_eq!(report["ok"], json!(true), "{report}");
        assert_eq!(report["requires"], json!(["plugin/aero", "renderer/aero"]));
    }

    #[test]
    fn addons_are_held_to_the_clients_rules() {
        let scratch = Scratch::new("test-addons");
        let site = scratch.join("site");
        let file = renderer(&scratch, "glow", "1.0", json!({ "label": "Glow" }));
        let published = site.join("v1/files/glow-1.0.roxr");
        write(&published, &std::fs::read(&file).unwrap());
        let (bytes, sha256) = measure(&published).unwrap();

        let version = json!({
            "version": "1.0",
            "file": "files/glow-1.0.roxr",
            "bytes": bytes,
            "sha256": sha256,
            "min_rox": "2.0.0",
        });
        let index = json!({
            "version": 1,
            "generated": "2026-11-28T00:00:00Z",
            "packages": [{
                "id": "glow", "kind": "renderer", "name": "Glow", "author": "someone",
                "summary": "A glow.", "latest": version, "source": "forge:someone/glow",
            }],
        });
        let record = json!({ "id": "glow", "versions": [version] });
        write(&site.join("v1/index.json"), index.to_string().as_bytes());
        write(
            &site.join("v1/packages/glow.json"),
            record.to_string().as_bytes(),
        );

        let report = check_addons(&site);
        assert_eq!(
            report["ok"],
            json!(false),
            "a record has to sit under its kind"
        );
        assert!(
            report["problems"][0]
                .as_str()
                .unwrap()
                .starts_with("renderer/glow: "),
            "{report}"
        );

        write(
            &site.join("v1/packages/renderer/glow.json"),
            record.to_string().as_bytes(),
        );
        let report = check_addons(&site);
        assert_eq!(report["ok"], json!(true), "{report}");

        let linked = |text: String| {
            text.replace(
                "files/glow-1.0.roxr",
                "https://forge.example/someone/glow/glow.roxr",
            )
        };
        let index_file = site.join("v1/index.json");
        let record_file = site.join("v1/packages/renderer/glow.json");
        write(&index_file, linked(index.to_string()).as_bytes());
        write(&record_file, linked(record.to_string()).as_bytes());
        let report = check_addons(&site);
        assert_eq!(report["ok"], json!(true), "{report}");

        write(&index_file, index.to_string().as_bytes());
        write(&record_file, record.to_string().as_bytes());
        write(&published, b"something else");
        let report = check_addons(&site);
        assert_eq!(report["ok"], json!(false));
        assert!(
            report["problems"][0].as_str().unwrap().contains("glow"),
            "{report}"
        );
    }

    #[test]
    fn the_report_names_a_script_entrys_arguments() {
        let manifest = rox_plugins::manifest::parse(
            r#"{ "id": "bars", "name": "Bars", "version": "1", "api": 1,
                 "entry": { "script": { "path": "draw.js", "interpreter": "deno", "args": ["run", "--deny-net"] } } }"#,
        )
        .unwrap();

        assert_eq!(
            entry_json(&manifest.entry),
            json!({ "script": { "path": "draw.js", "interpreter": "deno", "args": ["run", "--deny-net"] } })
        );
    }
}
