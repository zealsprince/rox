use std::sync::Arc;

use gpui::{App, AppContext as _, SharedString, WeakEntity, Window};
use rox_core::settings::PanelPreset;
use rox_dock::PanelView;
use rox_plugins::manifest::{DeclaredPanel, SOURCE_PREFIX};

use crate::panels::canvas::{CanvasConfig, CanvasPanel};
use crate::panels::controls::{ControlsConfig, ControlsPanel};
use crate::panels::drawer::{DrawerConfig, DrawerPanel};
use crate::panels::group::{GroupConfig, GroupPanel};
use crate::panels::menu::{MenuConfig, MenuPanel};
use crate::panels::navigation::{NavigationConfig, NavigationPanel};
use crate::panels::overlay::{OverlayConfig, OverlayPanel};
use crate::panels::popover::{PopoverConfig, PopoverPanel};
use crate::panels::queue_widget::{QueueWidgetConfig, QueueWidgetPanel};
use crate::panels::renderer::{RendererConfig, RendererPanel};
use crate::panels::slide::{SlideConfig, SlidePanel};
use crate::panels::window_controls::{WindowControlsConfig, WindowControlsPanel};
use crate::workspace::Workspace;
use rox_design::assets::icons;
use rox_panel_api::panel::AppState;
use rox_panels::art::{ArtConfig, ArtPanel};
use rox_panels::artist_grid::{ArtistGridConfig, ArtistGridPanel};
use rox_panels::biography::{BiographyConfig, BiographyPanel};
use rox_panels::bookmarks::{BookmarksConfig, BookmarksPanel};
use rox_panels::cover::{CoverArtPanel, CoverConfig};
use rox_panels::drag_anchor::{DragAnchorConfig, DragAnchorPanel};
use rox_panels::eq_widget::{EqWidgetConfig, EqWidgetPanel};
use rox_panels::filter::{FilterConfig, FilterPanel};
use rox_panels::folder_tree::{FolderTreeConfig, FolderTreePanel};
use rox_panels::genre_grid::{GenreGridConfig, GenreGridPanel};
use rox_panels::greeting::{GreetingConfig, GreetingPanel};
use rox_panels::grid::{GridConfig, GridPanel};
use rox_panels::health_widget::{HealthWidgetConfig, HealthWidgetPanel};
use rox_panels::history::{HistoryConfig, HistoryPanel};
use rox_panels::library::{LibraryConfig, LibraryPanel};
use rox_panels::lyrics::{LyricsConfig, LyricsPanel};
use rox_panels::metadata::{MetadataConfig, MetadataPanel};
use rox_panels::milkdrop::{MilkdropConfig, MilkdropPanel};
use rox_panels::oscilloscope::{OscilloscopeConfig, OscilloscopePanel};
use rox_panels::output::{OutputConfig, OutputPanel};
use rox_panels::playlists::{PlaylistsConfig, PlaylistsPanel};
use rox_panels::queue::{QueueConfig, QueuePanel};
use rox_panels::search::{SearchConfig, SearchPanel};
use rox_panels::shader::{ShaderConfig, ShaderPanel};
use rox_panels::source_browser::{SourceBrowserConfig, SourceBrowserPanel};
use rox_panels::source_tree::{SourceTreeConfig, SourceTreePanel};
use rox_panels::spacer::{SpacerConfig, SpacerPanel};
use rox_panels::spectrogram::{SpectrogramConfig, SpectrogramPanel};
use rox_panels::spectrum::{SpectrumConfig, SpectrumPanel};
use rox_panels::stations::{StationsConfig, StationsPanel};
use rox_panels::stats_widget::{StatsWidgetConfig, StatsWidgetPanel};
use rox_panels::status::{StatusConfig, StatusPanel};
use rox_panels::transport::{
    SeekConfig, SeekStripPanel, TrackInfoConfig, TrackInfoPanel, TransportConfig, TransportPanel,
    VolumeConfig, VolumePanel,
};
use rox_panels::vu::{VuConfig, VuPanel};
use rox_panels::waveform::{WaveformConfig, WaveformPanel};

#[derive(Clone, Copy)]
pub(crate) enum PanelPlacement {
    Center,
    Bottom,
    Top,
}

pub(crate) struct PanelDef {
    pub label: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    pub placement: PanelPlacement,
    pub build: fn(&AppState, WeakEntity<Workspace>, &mut Window, &mut App) -> Arc<dyn PanelView>,
}

pub(crate) struct PanelSection {
    pub group: Option<(&'static str, &'static str)>,
    pub panels: &'static [PanelDef],
}

pub(crate) static CATALOGUE: PanelSection =
    PanelSection {
        group: Some(("panel-catalog-group-catalogue", icons::DISC)),
        panels: &[
            PanelDef {
                label: "panel-title-library",
                name: "library",
                icon: icons::LIST_MUSIC,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        LibraryPanel::new(state.clone(), LibraryConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-title-search",
                name: "search",
                icon: icons::SEARCH,
                placement: PanelPlacement::Top,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        SearchPanel::new(state.clone(), SearchConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-filter",
                name: "filter",
                icon: icons::FUNNEL,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        FilterPanel::new(state.clone(), FilterConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-folder-tree",
                name: "folder tree",
                icon: icons::FOLDER,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        FolderTreePanel::new(state.clone(), FolderTreeConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-title-album-grid",
                name: "album grid",
                icon: icons::LAYOUT_GRID,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(
                        cx.new(|cx| {
                            GridPanel::new(state.clone(), GridConfig::default(), window, cx)
                        }),
                    )
                },
            },
            PanelDef {
                label: "panel-catalog-artist-grid",
                name: "artist grid",
                icon: icons::USER,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        ArtistGridPanel::new(state.clone(), ArtistGridConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-genre-grid",
                name: "genre grid",
                icon: icons::TAG,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        GenreGridPanel::new(state.clone(), GenreGridConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-album-carousel",
                name: "art view",
                icon: icons::GALLERY,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(
                        cx.new(|cx| ArtPanel::new(state.clone(), ArtConfig::default(), window, cx)),
                    )
                },
            },
            PanelDef {
                label: "panel-catalog-playlists",
                name: "playlists",
                icon: icons::LIST_MUSIC,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        PlaylistsPanel::new(state.clone(), PlaylistsConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-queue",
                name: "queue",
                icon: icons::LIST_MUSIC,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        QueuePanel::new(state.clone(), QueueConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-history",
                name: "history",
                icon: icons::CLOCK,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        HistoryPanel::new(state.clone(), HistoryConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-bookmarks",
                name: "bookmarks",
                icon: icons::BOOKMARK,
                placement: PanelPlacement::Center,
                build: |state, _, _, cx| {
                    Arc::new(cx.new(|cx| {
                        BookmarksPanel::new(state.clone(), BookmarksConfig::default(), cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-stations",
                name: "stations",
                icon: icons::RADIO,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        StationsPanel::new(state.clone(), StationsConfig::default(), window, cx)
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-source-browser",
                name: "source browser",
                icon: icons::PLUG,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        SourceBrowserPanel::new(
                            state.clone(),
                            SourceBrowserConfig::default(),
                            window,
                            cx,
                        )
                    }))
                },
            },
            PanelDef {
                label: "panel-catalog-source-tree",
                name: "source tree",
                icon: icons::FOLDER,
                placement: PanelPlacement::Center,
                build: |state, _, window, cx| {
                    Arc::new(cx.new(|cx| {
                        SourceTreePanel::new(state.clone(), SourceTreeConfig::default(), window, cx)
                    }))
                },
            },
        ],
    };

pub(crate) static DETAILS: PanelSection = PanelSection {
    group: Some(("panel-catalog-group-details", icons::INFO)),
    panels: &[
        PanelDef {
            label: "panel-catalog-cover-art",
            name: "cover art",
            icon: icons::IMAGE,
            placement: PanelPlacement::Center,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| CoverArtPanel::new(state.clone(), CoverConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-catalog-metadata",
            name: "metadata",
            icon: icons::FILE_TEXT,
            placement: PanelPlacement::Center,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| MetadataPanel::new(state.clone(), MetadataConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-title-lyrics",
            name: "lyrics",
            icon: icons::MIC,
            placement: PanelPlacement::Center,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| LyricsPanel::new(state.clone(), LyricsConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-catalog-biography",
            name: "biography",
            icon: icons::USER,
            placement: PanelPlacement::Center,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| BiographyPanel::new(state.clone(), BiographyConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-title-output",
            name: "output",
            icon: icons::VOLUME_2,
            placement: PanelPlacement::Center,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| OutputPanel::new(state.clone(), OutputConfig::default(), cx)))
            },
        },
    ],
};

pub(crate) static ARRANGEMENT: PanelSection = PanelSection {
    group: Some(("panel-catalog-group-arrangement", icons::LAYOUT_DASHBOARD)),
    panels: &[
        PanelDef {
            label: "panel-catalog-drawer",
            name: "drawer",
            icon: icons::PANEL_BOTTOM,
            placement: PanelPlacement::Center,
            build: |state, ws, _, cx| {
                Arc::new(
                    cx.new(|cx| DrawerPanel::new(state.clone(), ws, DrawerConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-title-group",
            name: "group",
            icon: icons::COLUMNS_2,
            placement: PanelPlacement::Center,
            build: |state, ws, _, cx| {
                Arc::new(
                    cx.new(|cx| GroupPanel::new(state.clone(), ws, GroupConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-overlay",
            name: "overlay",
            icon: icons::LAYERS,
            placement: PanelPlacement::Center,
            build: |state, ws, _, cx| {
                Arc::new(
                    cx.new(|cx| OverlayPanel::new(state.clone(), ws, OverlayConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-popover",
            name: "popover",
            icon: icons::BRING_TO_FRONT,
            placement: PanelPlacement::Center,
            build: |state, ws, _, cx| {
                Arc::new(
                    cx.new(|cx| PopoverPanel::new(state.clone(), ws, PopoverConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-slide",
            name: "slide",
            icon: icons::GALLERY,
            placement: PanelPlacement::Center,
            build: |state, ws, _, cx| {
                Arc::new(
                    cx.new(|cx| SlidePanel::new(state.clone(), ws, SlideConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-navigation",
            name: "navigation",
            icon: icons::PANEL_LEFT,
            placement: PanelPlacement::Center,
            build: |state, ws, _, cx| {
                Arc::new(cx.new(|cx| {
                    NavigationPanel::new(state.clone(), ws, NavigationConfig::default(), cx)
                }))
            },
        },
        PanelDef {
            label: "panel-catalog-canvas",
            name: "canvas",
            icon: icons::SPARKLES,
            placement: PanelPlacement::Center,
            build: |state, ws, window, cx| {
                Arc::new(cx.new(|cx| {
                    CanvasPanel::restore(state.clone(), ws, CanvasConfig::default(), window, cx)
                }))
            },
        },
    ],
};

pub(crate) static APPLICATION: PanelSection = PanelSection {
    group: Some(("panel-catalog-group-application", icons::APP_WINDOW)),
    panels: &[
        PanelDef {
            label: "panel-catalog-menu",
            name: "menu",
            icon: icons::MENU,
            placement: PanelPlacement::Bottom,
            build: |state, ws, _, cx| {
                Arc::new(cx.new(|cx| MenuPanel::new(state.clone(), ws, MenuConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-catalog-drag-anchor",
            name: "drag anchor",
            icon: icons::MOVE,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| {
                        DragAnchorPanel::new(state.clone(), DragAnchorConfig::default(), cx)
                    }),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-spacer",
            name: "spacer",
            icon: icons::SQUARE_DASHED,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| SpacerPanel::new(state.clone(), SpacerConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-catalog-window-controls",
            name: "window controls",
            icon: icons::APP_WINDOW,
            placement: PanelPlacement::Bottom,
            build: |state, ws, _, cx| {
                Arc::new(cx.new(|cx| {
                    WindowControlsPanel::new(state.clone(), ws, WindowControlsConfig::default(), cx)
                }))
            },
        },
    ],
};

pub(crate) static CONTROLS: PanelSection = PanelSection {
    group: Some(("panel-catalog-group-controls", icons::SLIDERS)),
    panels: &[
        PanelDef {
            label: "panel-catalog-track-info",
            name: "track info",
            icon: icons::INFO,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| TrackInfoPanel::new(state.clone(), TrackInfoConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-status",
            name: "status",
            icon: icons::HASH,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| StatusPanel::new(state.clone(), StatusConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-title-playback",
            name: "playback",
            icon: icons::PLAY,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| TransportPanel::new(state.clone(), TransportConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-seek",
            name: "seek",
            icon: icons::FAST_FORWARD,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| SeekStripPanel::new(state.clone(), SeekConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-title-volume",
            name: "volume",
            icon: icons::VOLUME_2,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| VolumePanel::new(state.clone(), VolumeConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-catalog-custom-controls",
            name: "custom controls",
            icon: icons::SQUARE_DASHED,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| ControlsPanel::new(state.clone(), ControlsConfig::default(), cx)),
                )
            },
        },
    ],
};

pub(crate) static WIDGETS: PanelSection = PanelSection {
    group: Some(("panel-catalog-group-widgets", icons::LAYOUT_GRID)),
    panels: &[
        PanelDef {
            label: "panel-catalog-queue-widget",
            name: "queue widget",
            icon: icons::LIST_MUSIC,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| {
                    QueueWidgetPanel::new(state.clone(), QueueWidgetConfig::default(), cx)
                }))
            },
        },
        PanelDef {
            label: "panel-catalog-eq-widget",
            name: "eq widget",
            icon: icons::AUDIO_LINES,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| EqWidgetPanel::new(state.clone(), EqWidgetConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-health-widget",
            name: "health widget",
            icon: icons::ACTIVITY,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| {
                    HealthWidgetPanel::new(state.clone(), HealthWidgetConfig::default(), cx)
                }))
            },
        },
        PanelDef {
            label: "panel-catalog-stats-widget",
            name: "stats widget",
            icon: icons::CHART_PIE,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| {
                    StatsWidgetPanel::new(state.clone(), StatsWidgetConfig::default(), cx)
                }))
            },
        },
        PanelDef {
            label: "panel-catalog-greeting",
            name: "greeting",
            icon: icons::SUN,
            placement: PanelPlacement::Top,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| GreetingPanel::new(state.clone(), GreetingConfig::default(), cx)),
                )
            },
        },
    ],
};

pub(crate) static VISUALIZERS: PanelSection = PanelSection {
    group: Some(("panel-catalog-group-visualizers", icons::EYE)),
    panels: &[
        PanelDef {
            label: "panel-catalog-spectrum",
            name: "spectrum",
            icon: icons::AUDIO_LINES,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| SpectrumPanel::new(state.clone(), SpectrumConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-spectrogram",
            name: "spectrogram",
            icon: icons::WAVES,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| {
                    SpectrogramPanel::new(state.clone(), SpectrogramConfig::default(), cx)
                }))
            },
        },
        PanelDef {
            label: "panel-catalog-oscilloscope",
            name: "oscilloscope",
            icon: icons::ACTIVITY,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| {
                    OscilloscopePanel::new(state.clone(), OscilloscopeConfig::default(), cx)
                }))
            },
        },
        PanelDef {
            label: "panel-catalog-waveform",
            name: "waveform",
            icon: icons::AUDIO_WAVEFORM,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| WaveformPanel::new(state.clone(), WaveformConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-vu-meter",
            name: "vu meter",
            icon: icons::GAUGE,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| VuPanel::new(state.clone(), VuConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-title-shader",
            name: "shader",
            icon: icons::BLEND,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(cx.new(|cx| ShaderPanel::new(state.clone(), ShaderConfig::default(), cx)))
            },
        },
        PanelDef {
            label: "panel-title-milkdrop",
            name: "milkdrop",
            icon: icons::LAYERS,
            placement: PanelPlacement::Bottom,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| MilkdropPanel::new(state.clone(), MilkdropConfig::default(), cx)),
                )
            },
        },
        PanelDef {
            label: "panel-catalog-renderer",
            name: "renderer",
            icon: icons::MONITOR_PLAY,
            placement: PanelPlacement::Center,
            build: |state, _, _, cx| {
                Arc::new(
                    cx.new(|cx| RendererPanel::new(state.clone(), RendererConfig::default(), cx)),
                )
            },
        },
    ],
};

/// The catalogue without the plugin panels, External Sources and Source Tree, which close it.
static CATALOGUE_BARE: PanelSection = PanelSection {
    group: CATALOGUE.group,
    panels: match CATALOGUE.panels {
        [rest @ .., _, _] => rest,
        _ => &[],
    },
};

/// Every list of panels offers a renderer panel under Renderers instead, one already set to each
/// ready renderer. It stays in VISUALIZERS so a saved layout or preset still restores one.
pub(crate) static VISUALIZERS_IN_MENUS: PanelSection = PanelSection {
    group: VISUALIZERS.group,
    panels: match VISUALIZERS.panels.split_last() {
        Some((_, rest)) => rest,
        None => &[],
    },
};

pub(crate) fn live(section: &'static PanelSection) -> &'static PanelSection {
    if std::ptr::eq(section, &CATALOGUE) && !rox_services::plugins::allowed() {
        &CATALOGUE_BARE
    } else {
        section
    }
}

pub(crate) fn is_arrangement(section: &PanelSection) -> bool {
    std::ptr::eq(section, &ARRANGEMENT)
}

const SIGNAL_PANELS: &[&str] = &["canvas", "shader"];

pub(crate) fn supports_signals(def: &PanelDef) -> bool {
    // Registry names, never labels: labels change per language.
    SIGNAL_PANELS.contains(&def.name)
}

static CATALOG: &[&PanelSection] = &[
    &APPLICATION,
    &ARRANGEMENT,
    &CONTROLS,
    &CATALOGUE,
    &DETAILS,
    &VISUALIZERS,
    &WIDGETS,
];

pub(crate) fn sections() -> impl Iterator<Item = &'static PanelSection> {
    CATALOG.iter().copied().map(live)
}

/// The catalog as the menus, the launcher and the Add Panel pickers list it, the renderer panel
/// left to Renderers.
pub(crate) fn menu_sections() -> impl Iterator<Item = &'static PanelSection> {
    sections().map(|section| match std::ptr::eq(section, &VISUALIZERS) {
        true => &VISUALIZERS_IN_MENUS,
        false => section,
    })
}

pub(crate) fn def_for(name: &str) -> Option<&'static PanelDef> {
    CATALOG
        .iter()
        .flat_map(|section| section.panels.iter())
        .find(|def| def.name == name)
}

pub(crate) fn section_for(name: &str) -> Option<&'static PanelSection> {
    CATALOG
        .iter()
        .copied()
        .find(|section| section.panels.iter().any(|def| def.name == name))
}

pub(crate) const PLUGINS_LABEL: &str = "panel-catalog-group-plugins";
pub(crate) const PLUGINS_ICON: &str = icons::PLUG;

pub(crate) const RENDERERS_LABEL: &str = "panel-catalog-group-renderers";
pub(crate) const RENDERERS_ICON: &str = icons::MONITOR_PLAY;

/// A renderer panel already set to one renderer, the way a plugin's entry opens its panel.
pub(crate) fn renderer_preset(id: &str) -> PanelPreset {
    PanelPreset {
        name: id.to_string(),
        panel: serde_json::json!({
            "panel_name": "renderer",
            "children": [],
            "info": { "panel": {
                "owner": crate::canvas::target::owner_of(id),
                "added": true,
            } },
        }),
    }
}

pub(crate) struct PluginSection {
    pub plugin: String,
    pub label: SharedString,
    pub presets: Vec<PanelPreset>,
}

impl PluginSection {
    pub(crate) fn single(&self) -> bool {
        self.presets.len() == 1
    }
}

pub(crate) const BROWSER_ENTRY: &str = "";

pub(crate) fn entry_label(preset: &PanelPreset) -> SharedString {
    if preset.name == BROWSER_ENTRY {
        rox_i18n::t!("panel-catalog-source-browser")
    } else {
        preset.name.clone().into()
    }
}

pub(crate) fn plugin_sections() -> Vec<PluginSection> {
    rox_services::plugins::running_plugins()
        .into_iter()
        .map(|plugin| PluginSection {
            presets: plugin_entries(&plugin.id, &plugin.panels),
            plugin: plugin.id,
            label: plugin.name.into(),
        })
        .collect()
}

fn plugin_entries(plugin: &str, panels: &[DeclaredPanel]) -> Vec<PanelPreset> {
    let mut browser = browser_preset(plugin);
    let mut rest = Vec::new();
    let mut declared_browser = false;

    for panel in panels {
        let Some(preset) = plugin_preset_for(plugin, panel) else {
            continue;
        };
        if preset.panel_name() != Some("source browser") {
            rest.push(preset);
            continue;
        }

        if !declared_browser {
            declared_browser = true;
            browser = PanelPreset {
                name: BROWSER_ENTRY.into(),
                ..preset
            };
        }
    }

    let mut entries = vec![browser];
    entries.extend(rest);
    entries
}

pub(crate) fn plugin_preset(plugin: &str, name: &str) -> Option<PanelPreset> {
    plugin_sections()
        .into_iter()
        .find(|section| section.plugin == plugin)?
        .presets
        .into_iter()
        .find(|preset| preset.name == name)
}

fn browser_preset(plugin: &str) -> PanelPreset {
    let source = format!("{SOURCE_PREFIX}{plugin}");
    PanelPreset {
        name: BROWSER_ENTRY.into(),
        panel: serde_json::json!({
            "panel_name": "source browser",
            "children": [],
            "info": { "panel": { "source": source, "owner": source } },
        }),
    }
}

fn plugin_preset_for(plugin: &str, panel: &DeclaredPanel) -> Option<PanelPreset> {
    let kind = panel.panel_name()?;
    if def_for(kind).is_none() {
        log::debug!("plugins: {plugin} declares a {kind:?} panel this rox doesn't have");
        return None;
    }

    let mut dump = panel.preset.clone();
    // A shader panel reloads its file as the user's own pick, past the approval gate.
    rox_core::settings::scrub_dump_paths(&mut dump);

    let state = dump.as_object_mut()?;
    state.insert("children".into(), serde_json::json!([]));
    let config = state.get_mut("info")?.get_mut("panel")?.as_object_mut()?;
    config.insert(
        "owner".into(),
        serde_json::json!(format!("{SOURCE_PREFIX}{plugin}")),
    );

    Some(PanelPreset {
        name: panel.name.clone(),
        panel: dump,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_resolvable() {
        let mut seen = std::collections::HashSet::new();
        for section in CATALOG {
            for def in section.panels {
                assert_eq!(
                    def.name,
                    def.name.to_lowercase(),
                    "{} has a capital in its registry name",
                    def.label
                );
                assert!(seen.insert(def.name), "two entries claim {}", def.name);
                let found = def_for(def.name).expect("its own name resolves");
                assert_eq!(found.label, def.label);
                assert!(section_for(def.name).is_some());
            }
        }
        assert!(def_for("no such panel").is_none());
    }

    #[test]
    fn every_label_is_a_message_key() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        for section in CATALOG {
            if let Some((group, _)) = section.group {
                assert!(
                    rox_i18n::try_translate(group).is_some(),
                    "the group label {group} is not a message key"
                );
            }
            for def in section.panels {
                assert!(
                    rox_i18n::try_translate(def.label).is_some(),
                    "{}: the label {} is not a message key",
                    def.name,
                    def.label
                );
            }
        }
    }

    #[test]
    fn no_menu_renders_a_label_raw() {
        fn collect(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("the crate has a src directory") {
                let path = entry.expect("a readable directory entry").path();
                if path.is_dir() {
                    collect(&path, out);
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    out.push(path);
                }
            }
        }

        const RESOLVED: [&str; 4] = [
            "t!(def.label",
            "t_static(def.label",
            "try_translate(def.label",
            "label: def.label",
        ];
        let mut paths = Vec::new();
        collect(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut paths,
        );
        paths.sort();
        let mut raw = Vec::new();
        for path in paths {
            let text = std::fs::read_to_string(&path).expect("the source is readable");
            let code = text.split("#[cfg(test)]").next().unwrap_or(&text);
            for (line_no, line) in code.lines().enumerate() {
                if line.contains("def.label") && !RESOLVED.iter().any(|ok| line.contains(ok)) {
                    raw.push(format!(
                        "{}:{}  {}",
                        path.file_name().unwrap_or_default().to_string_lossy(),
                        line_no + 1,
                        line.trim()
                    ));
                }
            }
        }
        assert!(
            raw.is_empty(),
            "these draw a label without translating it: {raw:#?}"
        );
    }

    #[test]
    fn plugin_panels_list_only_while_plugins_can_run() {
        const PLUGIN_PANELS: [&str; 2] = ["source browser", "source tree"];

        assert!(!rox_services::plugins::allowed());
        let last: Vec<&str> = CATALOGUE.panels[CATALOGUE.panels.len() - 2..]
            .iter()
            .map(|def| def.name)
            .collect();
        assert_eq!(
            last, PLUGIN_PANELS,
            "the bare section drops the last two entries, which have to be these"
        );

        let shown = live(&CATALOGUE);
        assert_eq!(shown.panels.len(), CATALOGUE.panels.len() - 2);
        assert!(sections().all(|section| {
            section
                .panels
                .iter()
                .all(|def| !PLUGIN_PANELS.contains(&def.name))
        }));

        for name in PLUGIN_PANELS {
            assert!(def_for(name).is_some(), "{name} still restores");
        }
    }

    #[test]
    fn no_plugin_panels_list_while_plugins_are_off() {
        assert!(!rox_core::settings::plugins_enabled());
        assert!(plugin_sections().is_empty());
    }

    #[test]
    fn a_declared_panel_becomes_a_preset_its_plugin_owns() {
        let panel = DeclaredPanel {
            name: "Tones".into(),
            preset: serde_json::json!({
                "panel_name": "source browser",
                "info": { "panel": { "source": "plugin:example-tones", "owner": "plugin:else" } },
            }),
        };
        let preset = plugin_preset_for("example-tones", &panel).expect("a kind this rox has");

        assert_eq!(preset.name, "Tones");
        assert_eq!(preset.panel_name(), Some("source browser"));
        assert_eq!(preset.panel["children"], serde_json::json!([]));
        assert_eq!(
            preset.panel["info"]["panel"]["owner"], "plugin:example-tones",
            "the plugin's own claim is overwritten"
        );

        let state: rox_dock::PanelState =
            serde_json::from_value(preset.panel).expect("a dock panel state");
        assert!(matches!(state.info, rox_dock::PanelInfo::Panel(_)));
    }

    #[test]
    fn a_declared_shader_panel_comes_without_a_file_to_reload() {
        let panel = DeclaredPanel {
            name: "Glow".into(),
            preset: serde_json::json!({
                "panel_name": "shader",
                "info": { "panel": { "source": "// kept", "path": "/plugins/glow/glow.wgsl" } },
            }),
        };
        let preset = plugin_preset_for("example-tones", &panel).expect("a kind this rox has");

        let config = &preset.panel["info"]["panel"];
        assert_eq!(config["source"], "// kept");
        assert!(config.get("path").is_none());
    }

    #[test]
    fn every_plugin_leads_with_its_own_external_sources() {
        let preset = browser_preset("streamer");
        assert_eq!(preset.name, BROWSER_ENTRY);
        assert_eq!(preset.panel_name(), Some("source browser"));
        assert_eq!(preset.panel["info"]["panel"]["source"], "plugin:streamer");
        assert_eq!(preset.panel["info"]["panel"]["owner"], "plugin:streamer");

        let state: rox_dock::PanelState =
            serde_json::from_value(preset.panel).expect("a dock panel state");
        assert!(matches!(state.info, rox_dock::PanelInfo::Panel(_)));
    }

    #[test]
    fn a_plugin_branches_only_with_panels_of_its_own() {
        let section = |presets: Vec<PanelPreset>| PluginSection {
            plugin: "streamer".into(),
            label: "Streamer".into(),
            presets,
        };
        assert!(section(vec![browser_preset("streamer")]).single());

        let library = PanelPreset {
            name: "Library".into(),
            panel: serde_json::json!({}),
        };
        assert!(!section(vec![browser_preset("streamer"), library.clone()]).single());

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        assert_eq!(entry_label(&browser_preset("streamer")), "External Sources");
        assert_eq!(entry_label(&library), "Library");
    }

    #[test]
    fn a_declared_external_sources_takes_the_automatic_slot() {
        let declared = |name: &str, kind: &str, config: serde_json::Value| DeclaredPanel {
            name: name.into(),
            preset: serde_json::json!({ "panel_name": kind, "info": { "panel": config } }),
        };
        let panels = [
            declared(
                "Browse",
                "source browser",
                serde_json::json!({ "source": "plugin:tones", "title": "Tone Bank" }),
            ),
            declared(
                "Library",
                "library",
                serde_json::json!({ "query": "source:tones" }),
            ),
            declared(
                "Again",
                "source browser",
                serde_json::json!({ "source": "plugin:tones" }),
            ),
        ];

        let entries = plugin_entries("tones", &panels);
        let names: Vec<&str> = entries.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(
            names,
            [BROWSER_ENTRY, "Library"],
            "one External Sources, first"
        );
        assert_eq!(entries[0].panel["info"]["panel"]["title"], "Tone Bank");
        assert_eq!(entries[0].panel["info"]["panel"]["owner"], "plugin:tones");

        assert_eq!(plugin_entries("tones", &panels[..1]).len(), 1);
    }

    #[test]
    fn a_kind_this_rox_lacks_is_skipped() {
        let panel = DeclaredPanel {
            name: "Later".into(),
            preset: serde_json::json!({ "panel_name": "hologram", "info": { "panel": {} } }),
        };
        assert!(plugin_preset_for("example-tones", &panel).is_none());
    }

    #[test]
    fn every_catalog_kind_has_a_restore_builder() {
        let source = include_str!("workspace/panels.rs");
        let start = source
            .find("fn register_panels(")
            .expect("workspace/panels.rs registers the restore builders");
        let body = &source[start..];
        let body = &body[..body.find("\n}\n").expect("the function ends")];

        for section in CATALOG {
            for def in section.panels {
                assert!(
                    body.contains(&format!("\"{}\"", def.name)),
                    "{} has no restore builder in register_panels",
                    def.name
                );
            }
        }
    }

    #[test]
    fn only_renderers_lists_the_renderer_panel_but_a_saved_one_restores() {
        assert_eq!(
            VISUALIZERS.panels.last().map(|def| def.name),
            Some("renderer")
        );
        assert!(def_for("renderer").is_some());

        let in_menus: Vec<&str> = menu_sections()
            .flat_map(|section| section.panels.iter().map(|def| def.name))
            .collect();
        let everywhere: Vec<&str> = sections()
            .flat_map(|section| section.panels.iter().map(|def| def.name))
            .filter(|name| *name != "renderer")
            .collect();
        assert_eq!(in_menus, everywhere);
    }

    #[test]
    fn a_renderer_entry_builds_a_panel_set_to_it() {
        let preset = renderer_preset("plasma");
        let state: rox_dock::PanelState =
            serde_json::from_value(preset.panel).expect("the preset parses as a panel");
        assert_eq!(state.panel_name, "renderer");

        let rox_dock::PanelInfo::Panel(config) = state.info else {
            panic!("a renderer entry holds a panel, not a container");
        };
        let config: RendererConfig =
            serde_json::from_value(config).expect("the config reads as a renderer's");
        assert_eq!(
            crate::canvas::target::renderer_id(&config.chrome.owner),
            Some("plasma")
        );
    }

    #[test]
    fn the_signal_list_names_registry_names() {
        for name in SIGNAL_PANELS {
            assert!(
                def_for(name).is_some(),
                "{name} is in the signal list but is not a registry name"
            );
        }
    }
}
