use gpui::actions;

actions!(
    rox,
    [
        TogglePlayback,
        SeekBackward,
        SeekForward,
        TypeAheadNext,
        TypeAheadPrev,
        JumpToPlaying,
        CloseWindow,
        FocusSearch,
        PickOrder,
        PickColor
    ]
);

// Named under canvas: `rox ctl action` and scripts call them by that name.
actions!(canvas, [Undo, Redo]);

pub const QUEUE_UNDO_CONTEXT: &str = "QueueUndo";
pub const PLAYLISTS_UNDO_CONTEXT: &str = "PlaylistsUndo";

actions!(playlists, [CutPlaylistItem, PastePlaylistItem]);

actions!(lyrics, [StampLine, StampWord]);

/// A key lookup parses its argument as a context, and the binding's own scope isn't one.
pub const PLAYBACK_TIP_SCOPE: Option<&'static str> = Some("Workspace");
