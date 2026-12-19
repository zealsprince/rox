use rox_library::members::PluginTrack;

use super::*;

fn target(id: &str, kind: Option<NodeKind>) -> Target {
    Target {
        id: id.to_string(),
        title: id.to_uppercase(),
        collection: false,
        kind,
    }
}

fn folders(ids: &[&str]) -> Vec<Target> {
    ids.iter()
        .map(|id| target(id, Some(NodeKind::Folder)))
        .collect()
}

/// A tree with `ids` read at the top.
fn topped(ids: &[&str]) -> Tree {
    let mut tree = Tree::default();
    let generation = tree.begin(Under::Top);
    assert!(tree.land(generation, Under::Top, Ok(folders(ids))));
    tree
}

fn ids(tree: &Tree) -> Vec<String> {
    tree.lines()
        .into_iter()
        .map(|line| match line {
            Line::Node(ix) => tree.nodes[ix].target.id.clone(),
            Line::Failed(ix) => format!("!{}", tree.nodes[ix].target.id),
            Line::Cut(ix) => format!("+{}", tree.nodes[ix].target.id),
        })
        .collect()
}

#[test]
fn a_page_gives_its_nodes_and_nothing_else() {
    let track = PluginTrack {
        key: "t1".into(),
        ..PluginTrack::default()
    };
    let entries = vec![
        Entry::Section {
            title: "Folders".into(),
            tiles: false,
        },
        Entry::Node {
            id: "a".into(),
            title: "A".into(),
            subtitle: "sub".into(),
            collection: true,
            kind: Some(NodeKind::Album),
            art: "art".into(),
            home: false,
        },
        Entry::Track(track),
    ];

    let nodes: Vec<Target> = nodes_of(entries).collect();
    assert_eq!(
        nodes,
        [Target {
            id: "a".into(),
            title: "A".into(),
            collection: true,
            kind: Some(NodeKind::Album),
        }]
    );
}

#[test]
fn opening_a_node_reads_it_once_and_lists_its_children_under_it() {
    let mut tree = topped(&["music", "talk"]);
    assert_eq!(ids(&tree), ["music", "talk"]);

    assert!(tree.toggle(0), "an unread node needs reading");
    let generation = tree.begin(Under::Node(0));
    assert_eq!(tree.nodes[0].kids, Kids::Reading);
    assert!(
        !tree.toggle(0) && !tree.toggle(0),
        "a read underway isn't asked again"
    );
    assert!(tree.land(generation, Under::Node(0), Ok(folders(&["rock", "jazz"]))));

    assert_eq!(ids(&tree), ["music", "rock", "jazz", "talk"]);
    assert_eq!(tree.nodes[2].depth, 1);

    assert!(!tree.toggle(0), "closing never reads");
    assert_eq!(ids(&tree), ["music", "talk"]);
    assert!(!tree.toggle(0), "reopening keeps what was read");
    assert_eq!(ids(&tree), ["music", "rock", "jazz", "talk"]);
}

#[test]
fn a_node_read_empty_loses_its_chevron() {
    let mut tree = topped(&["empty"]);
    assert!(tree.nodes[0].opens());

    tree.toggle(0);
    let generation = tree.begin(Under::Node(0));
    tree.land(generation, Under::Node(0), Ok(Vec::new()));

    assert!(!tree.nodes[0].opens());
    assert!(!tree.toggle(0), "it can't be closed or opened again");
}

#[test]
fn albums_and_playlists_never_open() {
    let mut tree = Tree::default();
    let generation = tree.begin(Under::Top);
    tree.land(
        generation,
        Under::Top,
        Ok(vec![
            target("album", Some(NodeKind::Album)),
            target("playlist", Some(NodeKind::Playlist)),
            target("artist", Some(NodeKind::Artist)),
            target("plain", None),
        ]),
    );

    let opens: Vec<bool> = tree.nodes.iter().map(Node::opens).collect();
    assert_eq!(opens, [false, false, true, true]);
    assert!(!tree.toggle(0));
    assert!(!tree.nodes[0].open);
}

#[test]
fn a_failed_read_shows_under_its_node_and_opening_again_retries() {
    let mut tree = topped(&["broken"]);
    tree.toggle(0);
    let generation = tree.begin(Under::Node(0));
    tree.land(generation, Under::Node(0), Err("timed out".into()));

    assert_eq!(ids(&tree), ["broken", "!broken"]);
    assert!(tree.nodes[0].opens(), "a failure isn't an empty node");

    assert!(!tree.toggle(0));
    assert_eq!(ids(&tree), ["broken"]);
    assert!(tree.toggle(0), "opening again reads again");
}

#[test]
fn a_read_from_before_a_reload_is_dropped() {
    let mut tree = topped(&["old"]);
    tree.toggle(0);
    let stale = tree.begin(Under::Node(0));

    tree.reset();
    let generation = tree.begin(Under::Top);
    assert!(!tree.land(stale, Under::Node(0), Ok(folders(&["ghost"]))));
    assert!(tree.land(generation, Under::Top, Ok(folders(&["new"]))));

    assert_eq!(ids(&tree), ["new"]);
}

#[test]
fn a_path_runs_from_the_top_down_to_the_node() {
    let mut tree = topped(&["a", "b"]);
    tree.toggle(1);
    let generation = tree.begin(Under::Node(1));
    tree.land(generation, Under::Node(1), Ok(folders(&["b1", "b2"])));
    tree.toggle(3);
    let generation = tree.begin(Under::Node(3));
    tree.land(generation, Under::Node(3), Ok(folders(&["b2x"])));

    let path: Vec<String> = tree.path(4).into_iter().map(|node| node.id).collect();
    assert_eq!(path, ["b", "b2", "b2x"]);

    assert!(tree.descends(4, 1));
    assert!(tree.descends(4, 3));
    assert!(!tree.descends(4, 0));
    assert!(!tree.descends(1, 1));
}

#[test]
fn a_rooted_path_starts_at_the_root_node() {
    // The tree lists what's under "notes"; the browser walks there from the source's roots.
    let mut tree = topped(&["octave-3", "octave-4"]);
    let generation = tree.generation;
    tree.lift(generation, folders(&["tones", "notes", "chords"]), "notes");

    tree.toggle(1);
    let generation = tree.begin(Under::Node(1));
    tree.land(generation, Under::Node(1), Ok(folders(&["c4"])));

    let path: Vec<String> = tree.path(2).into_iter().map(|node| node.id).collect();
    assert_eq!(path, ["notes", "octave-4", "c4"]);
}

#[test]
fn a_root_read_from_before_a_reload_is_dropped() {
    let mut tree = topped(&["octave-4"]);
    let stale = tree.generation;
    tree.reset();
    tree.lift(stale, folders(&["notes"]), "notes");

    assert!(tree.above.is_empty());
}

#[test]
fn a_node_listing_itself_stops_growing_the_tree_at_the_cap() {
    let mut tree = topped(&["loop"]);
    let page: Vec<Target> = (0..NODE_CAP)
        .map(|_| target("loop", Some(NodeKind::Folder)))
        .collect();

    // Each open reads the same page again under the node it just listed.
    let mut at = 0;
    while tree.nodes.len() < TREE_CAP {
        assert!(tree.toggle(at));
        let generation = tree.begin(Under::Node(at));
        assert!(tree.land(generation, Under::Node(at), Ok(page.clone())));
        at = tree.nodes.len() - 1;
    }

    assert_eq!(tree.nodes.len(), TREE_CAP);
    assert!(tree.toggle(at));
    let generation = tree.begin(Under::Node(at));
    assert!(tree.land(generation, Under::Node(at), Ok(page)));

    assert_eq!(tree.nodes.len(), TREE_CAP);
    assert!(tree.nodes[at].opens());
    assert!(tree.lines().contains(&Line::Cut(at)));
}

#[test]
fn collapsing_all_keeps_what_was_read() {
    let mut tree = topped(&["a"]);
    tree.toggle(0);
    let generation = tree.begin(Under::Node(0));
    tree.land(generation, Under::Node(0), Ok(folders(&["a1"])));

    tree.collapse_all();
    assert_eq!(ids(&tree), ["a"]);
    assert!(matches!(tree.nodes[0].kids, Kids::Read(_)));
}

#[test]
fn the_config_saves_its_source_and_root() {
    let info = rox_dock::PanelInfo::Panel(serde_json::json!({
        "source": "plugin:example-tones",
        "root": "folders",
        "owner": "plugin:example-tones",
    }));
    let config: SourceTreeConfig = rox_panel_api::panel::config_from_info(&info);
    assert_eq!(config.source, "plugin:example-tones");
    assert_eq!(config.root.as_deref(), Some("folders"));
    assert_eq!(config.chrome.owner, "plugin:example-tones");

    let dumped = serde_json::to_value(&config).unwrap();
    assert_eq!(dumped["source"], "plugin:example-tones");
    assert_eq!(dumped["root"], "folders");

    let plain = serde_json::to_value(SourceTreeConfig::default()).unwrap();
    assert!(plain.get("root").is_none(), "no root, no key");
}
