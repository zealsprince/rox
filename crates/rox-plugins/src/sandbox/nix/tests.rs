use std::cell::RefCell;

use super::*;

fn path(letter: char, name: &str) -> String {
    format!("{}-{name}", letter.to_string().repeat(32))
}

fn set(names: &[&String]) -> BTreeSet<String> {
    names.iter().map(|name| name.to_string()).collect()
}

/// A store written as who refers to what, answering as nix-store does.
#[derive(Default)]
struct Fake {
    refs: Vec<(String, Vec<String>)>,
    down: bool,
    asked: RefCell<Vec<Vec<String>>>,
}

impl Fake {
    fn with(mut self, name: &str, refs: &[&String]) -> Fake {
        let refs = refs.iter().map(|name| name.to_string()).collect();
        self.refs.push((name.to_string(), refs));
        self
    }

    fn knows(&self, name: &str) -> bool {
        self.refs.iter().any(|(known, _)| known == name)
    }
}

impl Nix for Fake {
    fn graph(&self, roots: &[&str]) -> Result<String, String> {
        let asked = roots.iter().map(|root| root.to_string()).collect();
        self.asked.borrow_mut().push(asked);
        if self.down || !roots.iter().all(|root| self.knows(root)) {
            return Err("nix-store failed".into());
        }

        let mut text = String::from("digraph G {\n");
        for (name, refs) in &self.refs {
            text += &format!(
                "\"{name}\" [label = \"x\", shape = box, style = filled, fillcolor = \"#ff0000\"];\n"
            );
            for to in refs {
                text += &format!("\"{to}\" -> \"{name}\" [color = \"black\"];\n");
            }
        }
        Ok(text + "}\n")
    }

    fn unknown(&self, names: &[&str]) -> Result<String, String> {
        if self.down {
            return Err("nix-store failed".into());
        }
        Ok(names
            .iter()
            .filter(|name| !self.knows(name))
            .map(|name| format!("{STORE}/{name}\n"))
            .collect())
    }
}

fn whole(system: &[&String], nix: &Fake) -> BTreeSet<String> {
    let start = Start {
        package: Path::new("/nowhere"),
        programs: &[],
        system: set(system),
    };
    seen(&start, &mut Closures::default(), nix).unwrap().0.whole
}

#[test]
fn a_profile_gives_what_its_programs_are_made_of_and_no_dotfile() {
    let (profile, packages) = (
        path('a', "user-environment"),
        path('b', "home-manager-path"),
    );
    let (git, glibc) = (path('c', "git-2.51"), path('d', "glibc-2.42"));
    let vars = path('f', "hm-session-vars.sh");
    let (source, only_there) = (path('g', "source"), path('h', "theme"));
    let files = path('i', "home-manager-files");
    let config = path('j', "hm_gitconfig");

    let nix = Fake::default()
        .with(&profile, &[&packages])
        .with(&packages, &[&git, &vars, &files])
        .with(&git, &[&glibc, &config])
        .with(&glibc, &[&glibc])
        .with(&vars, &[&source, &glibc])
        .with(&source, &[&only_there])
        .with(&only_there, &[])
        .with(&files, &[&config])
        .with(&config, &[]);

    assert_eq!(
        whole(&[&profile], &nix),
        set(&[&profile, &packages, &git, &glibc])
    );
}

#[test]
fn a_generation_or_the_systems_etc_gives_nothing_even_as_a_root() {
    let generation = path('a', "home-manager-generation");
    let etc = path('b', "etc");
    let files = path('c', "home-manager-files");
    let nix = Fake::default()
        .with(&generation, &[&files])
        .with(&etc, &[&generation])
        .with(&files, &[]);

    assert!(whole(&[&generation, &etc], &nix).is_empty());
}

#[test]
fn a_path_nix_doesnt_know_is_given_alone_and_the_rest_still_whole() {
    let (known, needed, built) = (path('a', "sh"), path('b', "libc"), path('c', "mine"));
    let nix = Fake::default().with(&known, &[&needed]).with(&needed, &[]);

    assert_eq!(
        whole(&[&known, &built], &nix),
        set(&[&known, &needed, &built])
    );
}

#[test]
fn a_nix_that_doesnt_answer_is_an_error_and_never_an_empty_store() {
    let known = path('a', "sh");
    let nix = Fake {
        down: true,
        ..Fake::default().with(&known, &[])
    };
    let start = Start {
        package: Path::new("/nowhere"),
        programs: &[],
        system: set(&[&known]),
    };

    assert!(seen(&start, &mut Closures::default(), &nix).is_err());
}

#[test]
fn a_root_missing_from_the_answer_is_an_error() {
    struct Mute;
    impl Nix for Mute {
        fn graph(&self, _: &[&str]) -> Result<String, String> {
            Ok("digraph G {\n}\n".into())
        }
        fn unknown(&self, _: &[&str]) -> Result<String, String> {
            Ok(String::new())
        }
    }

    let roots = set(&[&path('a', "sh")]);
    assert!(Closures::default().learn(&roots, &Mute).is_err());
}

#[test]
fn a_closure_is_asked_for_once_and_again_only_for_a_new_profile() {
    let (old, new, git) = (
        path('a', "system-path"),
        path('b', "system-path"),
        path('c', "git"),
    );
    let nix = Fake::default()
        .with(&old, &[&git])
        .with(&new, &[&git])
        .with(&git, &[]);
    let mut closures = Closures::default();

    assert_eq!(closures.learn(&set(&[&old]), &nix), Ok(true));
    assert_eq!(closures.learn(&set(&[&old]), &nix), Ok(false));
    assert_eq!(closures.learn(&set(&[&old, &new]), &nix), Ok(true));
    assert_eq!(*nix.asked.borrow(), [vec![old], vec![new]]);
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rox-nix-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

#[test]
fn what_was_learned_is_read_back_and_a_link_or_a_shared_file_isnt() {
    use std::os::unix::fs::PermissionsExt;

    let dir = scratch("cache");
    let (profile, git) = (path('a', "system-path"), path('b', "git"));
    let nix = Fake::default().with(&profile, &[&git]).with(&git, &[]);
    let mut closures = Closures::default();
    closures.learn(&set(&[&profile]), &nix).unwrap();
    closures.save(&dir);

    let read = Closures::load(&dir).unwrap();
    assert_eq!(read.known, closures.known);

    let file = dir.join(CACHE_FILE);
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o666)).unwrap();
    assert!(
        Closures::load(&dir).is_none(),
        "anyone could have written it"
    );

    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::rename(&file, dir.join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(dir.join("elsewhere"), &file).unwrap();
    assert!(Closures::load(&dir).is_none(), "a link");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_saved_name_that_isnt_a_plain_store_path_spoils_the_file() {
    let (root, git) = (path('a', "system-path"), path('b', "git"));
    let saved = |paths: &[&str], at: &[usize]| {
        serde_json::json!({
            "version": CACHE_VERSION,
            "paths": paths,
            "closures": { &root: at },
        })
        .to_string()
    };

    assert!(Closures::parse(&saved(&[&root, &git], &[0, 1])).is_some());
    for bad in [
        "..",
        "../../home/someone",
        "",
        &format!("{git}/../../../home"),
        &path('c', "home-manager-files"),
        &path('c', "hm_zshrc"),
    ] {
        assert!(
            Closures::parse(&saved(&[&root, bad], &[0, 1])).is_none(),
            "{bad}"
        );
    }

    assert!(
        Closures::parse(&saved(&[&root], &[0, 7])).is_none(),
        "out of range"
    );
    assert!(
        Closures::parse(&saved(&[&root, &git], &[1])).is_none(),
        "not its own"
    );
    assert!(Closures::parse("{}").is_none());
}

#[test]
fn only_a_store_path_is_taken_from_a_path() {
    let git = path('a', "git-2.51");
    let at = |text: &str| name_of(Path::new(text)).map(str::to_string);

    assert_eq!(at(&format!("{STORE}/{git}/bin/git")), Some(git.clone()));
    assert_eq!(at(STORE), None);
    assert_eq!(at(&format!("{STORE}/.links")), None);
    assert_eq!(at(&format!("{STORE}/../../home")), None);
    assert_eq!(at(&format!("/home/someone/{git}")), None);
}

#[test]
fn the_environment_names_libraries_but_never_a_source_or_a_dotfile() {
    let (vulkan, mesa) = (path('a', "vulkan-loader"), path('b', "mesa"));
    let (source, files) = (path('c', "source"), path('d', "home-manager-files"));
    let value = format!(
        "/usr/lib:{STORE}/{vulkan}/lib:{STORE}/{mesa}/share:{STORE}/{source}/x:{STORE}/{files}/y:{STORE}"
    );

    assert_eq!(
        named_in([OsStr::new(&value)].into_iter()),
        set(&[&vulkan, &mesa])
    );
}

/// The least a dynamic program has: a loader, a runpath and the segments that place them.
fn program(loader: &str, runpath: &str) -> Vec<u8> {
    let strings = 64 + 56 * 3;
    let interp = strings + runpath.len() + 1;
    let dynamic = interp + loader.len() + 1;
    let size = dynamic + 48;

    let mut out = vec![0u8; 64];
    out[..6].copy_from_slice(b"\x7fELF\x02\x01");
    out[32..40].copy_from_slice(&64u64.to_le_bytes());
    out[54..56].copy_from_slice(&56u16.to_le_bytes());
    out[56..58].copy_from_slice(&3u16.to_le_bytes());

    let base = 0x40_0000usize;
    for (kind, at, len) in [
        (1u32, 0, size),
        (3, interp, loader.len() + 1),
        (2, dynamic, 48),
    ] {
        let mut header = [0u8; 56];
        header[..4].copy_from_slice(&kind.to_le_bytes());
        header[8..16].copy_from_slice(&(at as u64).to_le_bytes());
        header[16..24].copy_from_slice(&((base + at) as u64).to_le_bytes());
        header[32..40].copy_from_slice(&(len as u64).to_le_bytes());
        out.extend(header);
    }

    out.extend(runpath.as_bytes());
    out.push(0);
    out.extend(loader.as_bytes());
    out.push(0);
    for (tag, value) in [(5u64, base + strings), (29, 0), (0, 0)] {
        out.extend(tag.to_le_bytes());
        out.extend((value as u64).to_le_bytes());
    }
    out
}

#[test]
fn a_program_names_its_loader_and_its_library_folders() {
    let dir = scratch("elf");
    let file = dir.join("program");
    let whole = program("/nix/store/x/ld.so", "$ORIGIN/lib:/nix/store/y/lib");

    std::fs::write(&file, &whole).unwrap();
    assert_eq!(
        elf::named(&file),
        ["/nix/store/x/ld.so", "$ORIGIN/lib", "/nix/store/y/lib"].map(PathBuf::from)
    );

    // Cut short or scrambled, it names nothing or less, and never panics.
    for len in 0..whole.len() {
        std::fs::write(&file, &whole[..len]).unwrap();
        elf::named(&file);
    }
    for at in 4..whole.len() {
        let mut broken = whole.clone();
        broken[at] = 0xff;
        std::fs::write(&file, &broken).unwrap();
        elf::named(&file);
    }

    std::fs::write(&file, "#! /nix/store/z/bin/python3 -E\nprint()\n").unwrap();
    assert_eq!(
        elf::named(&file),
        [PathBuf::from("/nix/store/z/bin/python3")]
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_a_packages_own_program_names_is_never_given_whole() {
    let dir = scratch("own");
    let file = dir.join("program");
    let (known, stranger) = (path('a', "libthing"), path('b', "gone"));
    let files = path('c', "home-manager-files");
    std::fs::write(
        &file,
        program(
            &format!("{STORE}/{known}/lib/ld.so"),
            &format!("{STORE}/{stranger}/lib:{STORE}/{files}/lib"),
        ),
    )
    .unwrap();

    let nix = Fake::default().with(&known, &[]).with(&files, &[]);
    let programs = [file.clone()];
    let start = |package| Start {
        package,
        programs: &programs,
        system: BTreeSet::new(),
    };

    let (own, _) = seen(&start(&dir), &mut Closures::default(), &nix).unwrap();
    assert!(own.whole.is_empty(), "{own:?}");
    let note = own.note().unwrap();
    assert!(note.contains(&stranger) && note.contains(&files), "{note}");

    // The same program where the user installed it is theirs, and Nix's word is enough.
    let (installed, _) = seen(
        &start(Path::new("/nowhere")),
        &mut Closures::default(),
        &nix,
    )
    .unwrap();
    assert_eq!(installed.whole, set(&[&known, &stranger]));

    let _ = std::fs::remove_dir_all(&dir);
}

fn shell(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]);
    command
}

#[test]
fn a_query_that_hangs_floods_or_fails_is_an_error() {
    let brief = Duration::from_millis(300);
    let long = Duration::from_secs(20);

    assert_eq!(ask(shell("echo hi"), long, 100), Ok("hi\n".into()));
    assert!(ask(shell("echo hi; exit 1"), long, 100).is_err());
    assert!(ask(shell("while :; do echo flood; done"), long, 100).is_err());

    let began = Instant::now();
    assert!(ask(shell("exec sleep 30"), brief, 100).is_err());
    assert!(ask(shell("exec >&-; sleep 30"), brief, 100).is_err());
    assert!(began.elapsed() < Duration::from_secs(10));
}

/// This machine's own profiles, where it has any.
#[test]
fn no_profile_here_leads_to_a_dotfile() {
    let home = std::env::home_dir();
    let Some(nix) = Installed::find(home.as_deref()).filter(|_| present()) else {
        return;
    };
    let user = std::env::var("USER").ok();
    let roots = system_roots(
        user.as_deref(),
        home.as_deref(),
        &["/etc/fonts", "/etc/ssl"],
    );
    let mut closures = Closures::default();
    if closures.learn(&roots, &nix).is_err() {
        return;
    }

    let given: BTreeSet<&String> = roots.iter().flat_map(|root| closures.of(root)).collect();
    assert!(!given.is_empty());
    for name in given {
        assert!(!name.contains("home-manager-files"), "{name}");
        assert!(!name.contains("home-manager-generation"), "{name}");
        assert!(!name.contains("-hm"), "{name}");
    }
}
