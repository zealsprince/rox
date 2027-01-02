### The source locale. Every key is defined here first and the other
### locales match it one for one, which the parity test in rox-i18n
### enforces. Keys are surface-prefixed kebab-case; a row's description
### is an attribute on the label's message.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = en-CA
language-name = English

## Shared widgets

# The tracking section in every scrolling panel's panel settings window.
# What each toggle follows is worded by the panel itself and passed in.
tracking-title = Tracking
tracking-follow = Follow Playing
tracking-select = Select Playing
tracking-resume = Resume When Idle
tracking-smooth = Smooth Scrolling
align-row = Alignment
    .description = Where the content goes when the panel has room to spare
valign-row = Vertical Alignment
    .description = Where the content goes when the panel has height to spare
valign-top = Top
valign-middle = Middle
valign-bottom = Bottom
letter-rail-compact = Compact Rail
    .description = Keep the rail to a single line that scrolls instead of wrapping
letter-rail-side = Rail Position
    .description = Which edge of the wall the rail hangs on
toast-copied = Copied to clipboard
settings-file-reset = { $file } couldn't be read, so those settings were reset. The old file is kept beside it as { $copy }
settings-file-held = { $file } couldn't be opened: { $reason }. It's left as it is, and changes to it won't be saved until the next launch.
settings-file-waiting = { $file } can't be read right now. Your changes are held, and if it still can't be read when rox quits, rox restores the last working settings with your changes applied and keeps the unreadable file as a copy.
settings-file-reset-kept = { $file } couldn't be read, so those settings were reset, apart from the changes rox was holding for it. The old file is kept beside it as { $copy }
settings-file-accounts-off = Online lookups are off until they're turned back on in Settings.
settings-data-folder-unusable = The data folder { $path } can't be used: { $reason }. Settings changes won't be saved.
settings-file-save-failed = Couldn't save { $file }: { $reason }. Later changes may not be saved either.
matcher-section-matches = Matches

## Panel source and search rows

source-track = Track
    .description = Follow what's playing, or what's selected in the library
source-follow-playing = Follow Playing
source-follow-selection = Follow Selection
source-playing = Playing
source-selected = Selected
query-search = Search
query-search-box = Search Box
    .description = Show the search box; the query only applies while it shows
query-source = Search Source
    .description = Follow the shared search query, filter by this panel's own box, or show what another panel has selected
query-source-shared = Shared
query-source-own = Own
query-source-selection = Selection

## Signals and routes

signal-source = Source
signal-kind-band = Band
    .description = Follows the energy in one frequency range
signal-kind-level = Level
    .description = Follows how loud the whole mix is
signal-kind-onset = Onset
    .description = Pulses on each hit in the range
signal-kind-trigger = Trigger
    .description = Pulses when the range reaches the threshold
signal-kind-total = Total
    .description = Climbs while another signal is high, and starts over from 0 when it reaches 1
signal-kind-track = New Track
    .description = Pulses when a new track starts

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }-{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } of { $signal }, { $rate }/s

signal-response = Response
signal-response-pulse = How long each pulse rings before it dies away
signal-response-drift = 0 snaps to the music, 100 drifts after it
signal-threshold = Threshold
signal-threshold-trigger = How loud the range has to get to pulse. It has to drop back under before it can pulse again
signal-threshold-gate = Anything quieter than this reads as zero
signal-kind-beat = Beat
    .description = Pulses on each beat in the range, even in dense, loud music
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Beats quieter than this don't count
signal-low-bound = Low Bound
signal-high-bound = High Bound
signal-adds-up = Adds Up
signal-aggregate-nothing = Nothing to follow
signal-aggregate-pick = Pick a signal
signal-aggregate-alone = There's no other signal in the pool to add up, so this stays at zero. Add one and it shows up in the list.
signal-aggregate-unpicked = Nothing picked, so this total stays at zero. Pick a signal above.
signal-rate = Rate
    .description = Wraps per second at full input; it rolls over 1 back to 0 and keeps climbing, which a shader reads as a phase
signal-reset-on-track = Reset on Track
    .description = Drain back to zero when a new song starts, so a phase doesn't begin from the last one's total
signal-flush = Flush
    .description = Send it back to zero now. It drains over a moment rather than snapping, so nothing following it jumps
## How many of a panel's bindings use one signal.
signal-routes-in-panel = { $count ->
    [one] { $count } route in this panel
   *[other] { $count } routes in this panel
}
route-header = Route
route-signal = Signal
    .description = Which shared signal this route follows; tuning it here tunes every route on it
route-new-signal = New Signal
route-shared-note = Shared by every route on this signal
route-signal-gone = This route's signal is gone; the knob holds its slider value until another is picked above.
route-range-note = Range for this parameter only
route-quiet = Quiet
    .description = What the knob reads at silence, as a share of its own setting
route-loud = Loud
    .description = What it reads at full signal; 100% is the slider's own value, below Quiet modulates down
route-slot = Slot
    .description = Which of the shader's sixteen signal slots this route fills
route-slot-quiet-description = What the slot reads at silence
route-slot-loud-description = What it reads at full signal; below Quiet runs the slot backwards
route-slot-signal-description = Which shared signal this route follows
route-slot-signal-gone = This route's signal is gone; the slot reads zero until another is picked.
route-add = Add Route
route-unrouted = Unrouted
route-pick-slot = Pick a slot
route-pick-signal = Pick a signal
route-no-signal = no signal
route-no-signals-yet = There are no signals to follow yet. Make one and it shows up here; until then the slot reads zero.
route-open-signals = Open Signals
route-create-signal = Create New Signal

## Panel settings window

panel-settings = Panel Settings
panel-settings-window-title = rox - { $panel } settings
panel-save-as-preset = Save As Preset
panel-save-preset-window-title = rox - Save { $panel } as preset
panel-rename = Rename
panel-rename-name = Name
panel-rename-note = Shown on the panel's tab, and above it in a group that has Show Titles on. Empty goes back to the built-in name
panel-rename-hint-after = to rename
panel-rename-window-title = rox - Rename { $panel }
shader-confirm-hash = Hash { $hash }
shader-confirm-arrived = This shader arrived inside a layout or a workspace. It doesn't run until you've read it and approved it on this machine.
signal-routes-none = Nothing routed: every slot reads zero until a route feeds it a signal. A shader can name its slots with `// @slot 0: bass` comments and the names show up here.
signal-routes-full = All sixteen slots are routed. Point one somewhere else or delete it to add another.
panel-was-closed = The panel was closed
panel-frame-rate = { $fps } fps
panel-max-fps = Maximum Frame Rate
    .description = The most frames a second this visual draws. When the application's limit is lower, that one holds
pace-note-app = Held at { $fps } fps by Maximum Frame Rate in Settings > Appearance > Visuals.
pace-note-background = Drops to { $fps } fps while rox is in the background.
pace-note-scale = Drawn below this display's { $scale }x resolution. High DPI in Settings > Appearance > Visuals draws it at full resolution.
pace-held-panel = held at { $fps } by this panel
pace-held-app = held at { $fps } by the application
pace-held-background = held at { $fps } in the background
menubar-lowered-tip = Visuals are at { $fps } fps while rox is in the background
settings-appearance-section-visuals = Visuals
settings-visuals-max-fps = Maximum Frame Rate
    .description = The most frames a second Milkdrop, renderers, shaders and the built-in visualizers draw. Off follows the display. A visual's own Maximum Frame Rate can go lower than this, never higher
settings-visuals-background = Lower Frame Rate in Background
    .description = Visuals drop to this rate while no rox window is active. A popped-out panel or the settings window in front counts as rox
settings-visuals-high-dpi = High DPI
    .description = Milkdrop and renderers draw at the display's full resolution. Off, a display past 1x gets one pixel per logical pixel, scaled up to fit, with the render scale on top. Shaders always draw at full resolution
settings-visuals-now-free = Visuals draw at the display's own rate.
settings-visuals-now-max = Visuals draw at up to { $fps } fps.
settings-visuals-now-background = While rox is in the background, visuals draw at up to { $fps } fps.
settings-visuals-now-dense = This display is at { $scale }x. Milkdrop and renderers draw at 1x and scale up.
settings-visuals-now-full = This display is at { $scale }x. Milkdrop and renderers draw at its full resolution.
panel-reset = Reset
panel-inverse = Inverse
panel-apply-song-theme = Apply Song Theme
panel-page-appearance = Appearance
panel-page-behavior = Behavior
panel-page-shader = Shader
panel-section-placement = Placement
panel-section-size = Size
panel-section-opacity = Opacity
panel-section-frame = Frame
panel-section-colors = Colors
panel-colors-overrides-note = Overrides recolor just this panel and hold still under song theming; a link follows another app color instead, moving with the theme. Reset a swatch to follow the app palette again
panel-section-font = Font
panel-section-slider = Slider
panel-section-shader = Shader
panel-section-signals = Signals
panel-section-slots = Slots
panel-awaiting-approval = Awaiting Approval
panel-size-off = Off
panel-locked = Locked
    .description = Pin the panel in place; it can't be dragged or rearranged in the dock
panel-drag-anchor = Drag Anchor
    .description = A drag anywhere on the panel moves the window, while plain clicks still land on its controls; for decorations-off layouts
panel-slot-controls = Slot Controls
    .description = Show the corner buttons for swapping and removing the panels this one hosts. Hidden, the layout is still edited from the tree on the Layout page in Settings
panel-min-width = Min Width
    .description = Where a resize stops squeezing the panel narrower. Taken as written, under the panel's own floor included, so a compact strip can go tighter than stock; empty leaves the floor alone
panel-max-width = Max Width
    .description = Cap the panel's width so it doesn't stretch when the window widens
panel-min-height = Min Height
    .description = Where a resize stops squeezing the panel shorter. Taken as written, under the panel's own floor included, so a compact strip can go tighter than stock; empty leaves the floor alone
panel-max-height = Max Height
    .description = Cap the panel's height so it doesn't stretch when the window grows taller
panel-section-send = Sending
panel-send = Send to { $system }
panel-send-description = Show this panel in another program on this computer, such as OBS, with a transparent background. It keeps sending while rox is minimised, covered or behind another tab. Only this computer remembers the switch, so a shared workspace never sends
panel-send-starting = Starting
panel-send-live = Sending as "{ $name }" through { $system }
panel-send-renamed = Sending as "{ $name }": another program already sends as "{ $wanted }"
panel-send-name = Sender Name
panel-send-name-description = The name other programs list it under in { $system }
panel-send-width = Width
panel-send-size-description = The picture's size in pixels. It starts at the size the panel has in rox
panel-send-height = Height
panel-send-scale = Scale
panel-send-scale-description = From 100 to 400 percent. Text and everything sized to it grow inside the same picture, so lyrics sent at 1920 by 1080 aren't tiny
panel-send-too-large = Stopped: { $width } by { $height } pixels is past the limit of { $max } on a side
panel-send-name-taken = Stopped: other programs have taken this name and the 99 after it
panel-send-device-lost = Stopped: the graphics device was lost. Switch sending off and on again to restart it
panel-send-no-texture = Stopped: rox couldn't make the picture to send
panel-send-failed = Stopped: { $error }
panel-own-opacity = Own Surface Opacity
    .description = Give this panel its own opacity over the backdrop instead of the app's
panel-surface-opacity = Surface Opacity
panel-edge-fade = Fade Scrolling Edges
    .description = Fade the edge of a list or grid where it has more to scroll to
panel-edge-fade-size = Fade Length
    .description = How far the fade reaches in from the edge. A short list caps it at about a third of its height
panel-edge-fade-style = Fade Style
    .description = Overlay paints the panel's color over the edge. Items dims each row and tile itself, which keeps a see-through panel's backdrop clear. Automatic uses Items on a see-through panel
panel-edge-fade-style-auto = Automatic
panel-edge-fade-style-overlay = Overlay
panel-edge-fade-style-items = Items
panel-text-shadow = Text Shadow
    .description = Put a soft shadow under this panel's text, so it reads over a busy backdrop
panel-shadow-strength = Shadow Strength
    .description = How dark the shadow is: low for a faint haze, high to keep bright text readable on a bright picture
panel-shadow-color = Shadow Color
    .description = Which colour the shadow takes: the panel's background, black, or one you pick
panel-shadow-background = Background
panel-shadow-black = Black
panel-shadow-custom-color = Custom Color
    .description = The colour the shadow takes when Shadow Color is Custom
panel-margin = Margin
    .description = Pull the panel in from its cell, the backdrop showing through the gap
panel-padding = Padding
    .description = Space inside the panel's edge, kept in its own background
panel-rounding = Rounding
    .description = Round the panel's corners off into the backdrop
panel-border = Border
    .description = A line around the panel's edge, in the Border role's color; a side at zero draws none
panel-font = Font
    .description = The panel's typeface; default follows the app font
panel-font-size = Font Size
    .description = The panel's text size relative to the app font; rows scale with it
panel-letter-case = Letter Case
    .description = Draw the panel's text in capitals, typed text aside; default follows the group around it
panel-letter-case-default = Default
panel-letter-case-as-written = As Written
panel-letter-case-upper = All Caps
panel-slider-rounding = Slider Rounding
    .description = Round this panel's slider track and knob; reset follows the workspace
panel-slider-knob = Slider Knob
    .description = The drag handle on this panel's sliders; reset follows the workspace
panel-surface-shader = Surface Shader
    .description = Run a WGSL shader over this panel's body, under the app's screen shader
panel-run-when-idle = Run When Idle
    .description = Keep drawing frames while the audio is silent. Off, the shader freezes on its last frame and the panel costs nothing
panel-shader-is-scene = This shader is a scene, so it covers the panel's body rather than drawing over it. It came from a bundle or an older config; the list above only offers shaders that leave the panel readable.

## Shader picker and saving

shader-source = Source
shader-pick-none = None
shader-reload = Reload
shader-no-pipeline-title = Shaders don't run on this build
shader-run-when-idle-description = Keep drawing while the audio is silent. Off, the shader freezes on its last frame and uses no GPU time
library-busy-loading = Loading library
library-busy-scanning = Scanning
library-busy-removing = Removing
library-busy-refreshing = Refreshing
library-busy-syncing = Syncing
library-busy-stopping = Stopping
library-busy-clearing-vectors = Clearing vectors
library-busy-clearing-tempos = Clearing tempos
library-busy-clearing-listens = Clearing listens
library-busy-scanning-progress = Scanning { $done }/{ $total }
shader-no-pipeline-note = This build's graphics backend has no shader pipeline, so shaders can't run.
shader-unapproved-post = This shader arrived with a workspace and hasn't been approved on this machine
shader-edit-as-file = Edit as File
shader-make-private-copy = Make Private Copy
shader-save-replace = Replace
shader-save-to-workspace = Save to Workspace
shader-save-replaces = Replaces the shader this workspace already calls { $name }. Every panel using that name changes with it
shader-save-adds = Adds it to this workspace's shaders under { $name }. Any panel can use it, and editing it updates them all
shader-group-examples = Examples
shader-group-this-workspace = This Workspace
shader-group-scenes = Scenes
shader-group-workspace-scenes = Workspace Scenes
shader-group-overlays = Overlays
shader-group-workspace-overlays = Workspace Overlays

## Saving a panel preset

preset-save = Save Preset
preset-save-name = Preset Name
preset-save-replaces = Replaces the preset this workspace already calls { $name }
preset-save-hint-after = to save
preset-back-from = Add it back from
preset-back-add-panel = Add Panel
preset-back-then = then
preset-back-presets = Presets
preset-back-tail = in any panel menu. Presets belong to this workspace only; another workspace won't have them.
preset-back-tail-global = in any panel menu. Global presets show up in every workspace.
preset-group-builtin = Built In
preset-group-global = Global
preset-group-workspace = This Workspace
preset-group-other = From { $workspace }
preset-none-for-kind = No presets for this panel yet
preset-reset = Reset Changes
preset-save-scope = Save To
    .description = Global presets show up in every workspace and carry their shaders with them
preset-scope-workspace = This Workspace
preset-scope-global = Global
preset-save-replaces-global = Replaces the global preset already called { $name }

## Keyboard hints

hint-press = Press
hint-key-enter = Enter
hint-to-save = to save
hint-to-apply = to apply
hint-to-convert = to convert
hint-to-repair = to repair

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Save
dialog-apply = Apply
dialog-scan = Scan
dialog-rescan = Rescan

# Asked when a window with unsaved changes closes.
unsaved-title = Unsaved changes
unsaved-body = Closing this window now loses the changes you made in it.
unsaved-discard = Discard

## Settings: language

settings-language = Language
    .description = The interface language. System matches against the OS's list and falls back to English when nothing matches
    .keywords = translation locale language import ftl
settings-language-system = (System Language)
settings-language-search = Search languages
settings-language-imported = { $name } (Imported)
settings-language-missing = { $language } (Not Available)
settings-language-import = Import a Language...
settings-language-get = Get Languages
settings-language-imported-title = Imported Languages
settings-language-count = { $done } of { $total } texts translated
settings-language-added = Added { $name }
settings-language-added-part = { $done } of { $total } texts are translated. The rest are in English.
settings-language-left-out = { $count ->
    [one] { $count } text in the file can't be used.
   *[other] { $count } texts in the file can't be used.
}
settings-language-left-out-first = Line { $line }, { $key }: { $reason }
settings-language-skipped = Couldn't load { $file }
settings-language-remove-body = The copy rox keeps is deleted. The file you imported stays where it is.
settings-language-remove-failed = Couldn't remove { $file }: { $reason }
settings-language-too-large = The file is over { $mib } MB
settings-language-not-text = The file isn't UTF-8 text
settings-language-character = Line { $line } holds a character that can't be shown
settings-language-syntax = Line { $line } can't be read: { $reason }
settings-language-deep = Line { $line } has too many parts inside each other
settings-language-no-code = The file doesn't say which language it's in. Add a language-code message to it, or name it after the language's code, like sv.ftl.
settings-language-bad-code = "{ $code }" isn't a language code. It should look like sv or pt-BR.
settings-language-nothing = The file has none of the texts rox uses
settings-language-why-variable = rox has no value for { $name } in this text
settings-language-why-reference = it refers to { $name }, which the file doesn't have
settings-language-why-loop = it refers to itself
settings-language-why-long = it's too long
settings-language-why-function = it uses the function { $name }, and rox has none
settings-language-why-character = it holds a character that can't be shown
settings-language-why-number = it holds a number that's too long
settings-language-why-twice = the file has it twice
picker-no-matches = No matches
command-palette-recent = Recent
command-palette-unavailable = Not available right now
command-palette-change-shortcut = Change Shortcut
command-palette-hint = Enter to run, right-click to change the shortcut
command-palette-hint-step = Enter to pick, Backspace to go back
picker-icon-none = None
picker-icon-search = Search icons
picker-font-default = Default
picker-font-search = Search fonts
settings-search-no-matches = Nothing matches "{ $text }"
settings-search-scope = Search only the open page

## Embed dialog

bookmark-new-title = New Bookmark
bookmark-edit-title = Edit Bookmark
bookmark-window-title = rox - { $verb }
bookmark-name = Name
bookmark-name-placeholder = Optional, the time stands in for a blank name
bookmark-position = At { $time }
bookmark-color = Color
bookmark-color-accent = Theme accent
bookmark-color-custom = Custom...
bookmark-color-red = Red
bookmark-color-orange = Orange
bookmark-color-yellow = Yellow
bookmark-color-green = Green
bookmark-color-teal = Teal
bookmark-color-blue = Blue
bookmark-color-purple = Purple
bookmark-color-pink = Pink
bookmark-save = Save
bookmark-hint-before = Press
bookmark-hint-key = Enter
bookmark-hint-after = to save
bookmark-menu-play = Play from Here
bookmark-menu-rename = Rename...
bookmark-menu-color = Color
bookmark-menu-move = Move to Playhead
bookmark-menu-remove = Remove
bookmark-menu-remove-many = Remove { $count } Bookmarks
bookmarks-remove-title = { $count ->
    [one] Remove 1 bookmark?
   *[other] Remove { $count } bookmarks?
}
bookmarks-remove-body = { $count ->
    [one] The bookmark goes and its track stays in the library.
   *[other] The bookmarks go and their tracks stay in the library.
}
bookmarks-title = Bookmarks
bookmarks-empty = No bookmarks yet. Press M while a track plays to drop one, or Shift+M to name it.
cue-menu-insert = Insert Marker Here
cue-menu-bookmark = Add Bookmark Here
cue-menu-remove = Remove Marker
position-bound-streaming = Not available while streaming
bake-window-title = rox - Embed Stored Metadata
bake-title = Embed Stored Metadata
bake-intro = Writes stored metadata into the files themselves, so another player reads it too. Nothing is recalculated.
bake-formats = MP3, FLAC, Opus, WavPack, Monkey's Audio and Musepack only; other formats and CUE tracks are skipped
bake-source-lyrics = Lyrics
bake-source-gain = ReplayGain
bake-source-acoustic = Acoustic descriptions
bake-source-tempo = Tempo
bake-detail-nothing = nothing stored to embed
bake-detail-only-skipped = nothing to write, { $skipped } skipped
bake-detail-writes = { $count ->
    [one] { $count } file to write
   *[other] { $count } files to write
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } file to write, { $skipped } skipped
   *[other] { $count } files to write, { $skipped } skipped
}
bake-error-read = The library couldn't be read: { $error }
bake-survey-counting = Looking through the library
bake-survey-progress = Reading tags, { $done } of { $total }
bake-nothing-to-embed = Nothing to embed: the files already have everything rox has stored
bake-rewrites = { $count ->
    [one] { $count } file will be rewritten
   *[other] { $count } files will be rewritten
}
bake-hint-before = Press
bake-hint-key = Enter
bake-hint-after = to embed
bake-embed = Embed
bake-cancel = Cancel
## The one-line report after an embed run. All three numbers show, zeros
## included: the skips are most of what someone wants to know afterwards.
## The head is built first, then the two tails append, so each count sits
## in a message of its own and a locale that inflects around it can select
## on that count without touching the others.
bake-summary-files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
bake-summary-updated = { $files } updated
bake-summary-stopped = Stopped after { $files } updated
bake-summary-skipped = , { $count } skipped
bake-summary-failed = , { $count } failed

## Arrange editors and header pieces

arrange-chip-tip = Right-click to configure
arrange-shown = Shown
arrange-hidden = Hidden
tile-face-mosaic = Cover Mosaic
tile-face-tinted = Tinted Mosaic
tile-face-gradient = Gradient Card
tile-face-color = Color Card
head-piece-artist = Artist
head-piece-album = Album
head-piece-year = Year
head-piece-original-year = Original year
head-piece-genre = Genre
head-piece-quality = Quality
head-piece-tracks = Tracks
head-piece-time = Time
head-piece-spacer = Spacer
head-piece-divider = Divider
piece-action = Action
piece-action-on = Runs On
piece-click = Click
piece-click-tip = Click: { $action }
piece-double-click = Double-Click
piece-double-click-tip = Double-click: { $action }
piece-middle-click = Middle-Click
piece-middle-click-tip = Middle-click: { $action }
piece-length-stretch = Stretch
piece-length-small = Small
piece-length-medium = Medium
piece-length-large = Large
piece-length-bar = Bar
head-piece-art = Art
head-unknown = Unknown
status-item-count = Count
status-item-time = Time
status-item-albums = Albums
status-item-artists = Artists
status-item-plays = Plays
volume-item-icon = Icon
volume-item-slider = Slider
volume-item-percent = Percent

## Filter chips and search menus

filter-field-artist = Artist
filter-field-album-artist = Album Artist
filter-field-album = Album
filter-field-genre = Genre
filter-field-source = Source
filter-field-year = Year
filter-field-folder = Folder
filter-field-comment = Comment
filter-unknown = Unknown
filter-clear = Clear
query-show-search-box = Show Search Box
query-own-query = Own Query
query-shared-query = Shared Query
headers-off = Off
headers-compact = Compact
headers-expanded = Expanded

## Panel context menu

panel-dock-back = Dock Back
panel-pop-out = Pop Out
panel-close = Close
panel-reopen-nearby = { $panel } is back, as near its old place as the layout still allows
panel-reopen-home = { $panel }'s old place is gone, so it's back in the main layout
panel-duplicate = Duplicate
panel-reveal-in-browser = Reveal in File Browser
panel-move-to-trash = Move to Trash...
panel-play-next = Play Next
panel-add-to-queue = Add to Queue
panel-add-to-playlist = Add to Playlist
panel-filter-album = Filter Album
panel-filter-artist = Filter Artist
panel-show-album = Show Album
panel-show-artist = Show Artist
panel-show-genre = Show Genre
panel-remove-bookmarks = { $count ->
    [one] Remove Bookmark
   *[other] Remove { $count } Bookmarks
}
panel-favourite-add = Add to Favourites
panel-favourite-remove = Remove from Favourites
panel-copy = Copy
panel-copy-title = Copy Title
panel-copy-artist = Copy Artist
panel-copy-album = Copy Album
panel-copy-artist-album = Copy Artist and Album
panel-copy-artist-title = Copy Artist and Title
panel-copy-filename = Copy Filename
panel-copy-path = Copy Path
panel-copy-link = Copy Link
panel-open-in-browser = Open in Browser
panel-link-missing = This has no web page
panel-link-failed = Couldn't get the link
plugin-action-run = Run
plugin-action-options-waiting = Asking the plugin
plugin-action-options-none = Nothing to pick
plugin-action-done = { $action } finished
plugin-action-failed = { $action } failed
plugin-action-stopped = { $action } stopped
plugin-action-show-in-folder = Show in Folder
plugin-action-open-link = Open Link
plugin-action-by-client = { $action }, run by an MCP client
shader-pick-missing = { $name } (missing)
shader-pick-custom = Custom

## Shipped shader examples

shader-blurb-plasma = Drifting colour drawn from its uniforms alone, so it costs a plain quad.
shader-blurb-trails = Smears its own last frame, so it runs on the screen pass.
shader-blurb-sheen = A vignette and a drifting gleam, transparent overlay for a panel that already draws.
shader-blurb-shadow = A drop shadow the panel's own text and controls cast, read off the mask capture.
shader-blurb-cover = The playing track's art, letterboxed over a wash of its own color.
shader-blurb-badge = The cover as a small card parked in a corner, with a slot to move it around.
shader-blurb-lamp = A light that follows the cursor and responds to clicks, transparent overlay.
shader-blurb-cube = A wireframe cube tumbling in fake 3D, drawn as added light.
shader-blurb-bloom = Drifting orbs bloomed through a half-size second pass, the chain in miniature.
shader-blurb-tube = Replays the panel under it through a curved CRT face, scanlines and all.

## Go-to modal

goto-placeholder = 1:23, 83, or 1:02:03
goto-nothing-playing = Nothing is playing
goto-target = Go to { $time }
goto-unreadable = Not a time
goto-hint-before = Press
goto-hint-key = Enter
goto-hint-after = to go

## Transport strip pieces

seek-item-elapsed = Elapsed
seek-item-strip = Strip
seek-item-ending = Ending
seek-item-duration = Duration
info-item-track-no = Track No
info-item-title = Title
info-item-duration = Duration
info-item-next = Next
info-item-queued = Queued
info-item-artist-scrobbles = Artist Scrobbles
info-item-track-scrobbles = Track Scrobbles
info-item-output = Output
info-item-favourite = Favourite
info-item-rating = Rating
playback-item-previous = Previous
playback-item-seek-back = Seek Back
playback-item-play = Play
playback-item-seek-forward = Seek Forward
playback-item-next = Next
playback-item-stop = Stop
playback-item-volume = Volume
playback-item-loop = Loop
playback-item-shuffle = Shuffle
playback-item-continue = Continue
playback-item-crossfade = Crossfade
playback-item-speed = Speed
playback-item-random = Random
playback-item-stop-after = Stop After
playback-item-ab-repeat = A-B Repeat
playback-item-favourite = Favourite
playback-item-rating = Rating
playback-sleep-15 = Stop after 15 minutes
playback-sleep-30 = Stop after 30 minutes
playback-sleep-60 = Stop after an hour
playback-sleep-90 = Stop after 90 minutes
playback-sleep-off = No sleep timer
playback-sleep-off-remaining = Cancel sleep timer ({ $minutes } min left)
playback-sleep-tip = Sleep timer
playback-sleep-tip-remaining = Sleep timer, { $minutes } min left
menubar-button-tasks = Tasks button
menubar-button-sleep = Sleep timer button
menubar-button-rescan = Rescan button
menubar-rescan-tip = Rescan the library folders
menubar-stop-scan-tip = Stop the scan
menubar-design-mode-tip = Design Mode: add, arrange and remove panels

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = { $count } indexed
library-status-unchanged = { $count } unchanged
library-status-untagged = { $count } untagged
library-status-removed = { $count } removed
library-status-unreachable = { $count ->
    [one] { $count } folder unreachable
   *[other] { $count } folders unreachable
}
library-status-stopped-early = stopped early
library-status-updated = { $count } updated
library-status-renamed = { $count } renamed
library-status-cleared-vectors = Vectors cleared: { $count }
library-status-cleared-tempos = Measured tempos cleared: { $count }
library-status-cleared-listens = Listens cleared: { $count }
library-error-open = Couldn't open the library database: { $reason }
library-locked-waiting = Another program is using the library database. Waiting for it to finish...
library-locked-gave-up = The library database stayed busy in another program. Restart rox once it's free.
library-error-set-aside = Couldn't set the library database aside: { $reason }
library-damaged-title = The library database can't be read
library-damaged-body = rox can't read the library database. Set the file aside, keeping it, and rebuild the library from your music folders? Tags and ratings saved in your files come back. Play counts, history, playlists, bookmarks and analysis kept only in the database don't.
library-damaged-yes = Set Aside and Rebuild
library-error-genre-merge = Couldn't merge "{ $source }" into "{ $target }": { $reason }
library-error-genre-unmerge = Couldn't undo the genres merged into "{ $target }": { $reason }
library-error-clear-vectors = Couldn't clear the vectors: { $reason }
library-error-clear-tempos = Couldn't clear the measured tempos: { $reason }
library-error-clear-listens = Couldn't clear the listening history: { $reason }
library-error-link = Couldn't link the tracks: { $reason }
library-error-unlink = Couldn't unlink the tracks: { $reason }
library-error-apart = Couldn't update the duplicates: { $reason }
library-error-original = Couldn't change the original recording: { $reason }
library-error-record-edit = The tags were saved, but the library couldn't record them: { $reason }
library-error-record-rename = The files were renamed, but the library couldn't record the new names: { $reason }
library-error-rate = Couldn't save the rating in the library: { $reason }
library-error-load = Couldn't read the library: { $reason }
library-error-favourite = { $count ->
    [one] Couldn't save the favourite: { $reason }
   *[other] Couldn't save the favourites: { $reason }
}
library-error-bookmark-save = Couldn't save the bookmark: { $reason }
library-error-bookmark-remove = { $count ->
    [one] Couldn't remove the bookmark: { $reason }
   *[other] Couldn't remove the bookmarks: { $reason }
}
library-error-playlist-create = Couldn't create "{ $name }": { $reason }
library-error-playlist-rename = Couldn't rename the playlist to "{ $name }": { $reason }
library-error-playlist-rules = Couldn't save the playlist's rules: { $reason }
library-error-playlist-delete = Couldn't delete the playlist: { $reason }
library-error-playlist-add = { $count ->
    [one] Couldn't add 1 track to "{ $name }": { $reason }
   *[other] Couldn't add { $count } tracks to "{ $name }": { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] Couldn't add 1 track to the playlist: { $reason }
   *[other] Couldn't add { $count } tracks to the playlist: { $reason }
}
library-error-playlist-place = The tracks were added to "{ $name }", but couldn't be put where they were dropped: { $reason }
library-error-playlist-place-unnamed = The tracks were added, but couldn't be put where they were dropped: { $reason }
library-error-playlist-move = Couldn't move the tracks in the playlist: { $reason }
library-error-playlist-remove = { $count ->
    [one] Couldn't remove the track from the playlist: { $reason }
   *[other] Couldn't remove { $count } tracks from the playlist: { $reason }
}
library-error-playlist-import = Couldn't import "{ $name }": { $reason }
library-error-playlist-undo = Couldn't undo the playlist change: { $reason }
library-error-playlist-redo = Couldn't redo the playlist change: { $reason }
library-error-playlist-folder-create = Couldn't create the folder "{ $name }": { $reason }
library-error-playlist-folder-rename = Couldn't rename the folder to "{ $name }": { $reason }
library-error-playlist-folder-delete = Couldn't delete the folder: { $reason }
library-error-playlist-folder-file = Couldn't move it to the folder: { $reason }
library-error-station-save = { $count ->
    [one] Couldn't save the station: { $reason }
   *[other] Couldn't save { $count } stations: { $reason }
}
library-error-station-remove = { $count ->
    [one] Couldn't remove the station: { $reason }
   *[other] Couldn't remove { $count } stations: { $reason }
}
library-reason-disk-full = the disk is full
library-reason-read-only = the library folder can't be written to
library-reason-damaged = the library file is damaged
library-reason-busy = the library was busy
library-error-repeated = { $line } ({ $count ->
    [one] { $count } time
   *[other] { $count } times
})
player-error-device-lost = audio output: device lost
player-error-output = audio output: { $reason }
player-error-output-stuck = The audio output didn't answer for { $secs } s. Check your sound device, then start playback again.
sources-error-no-server = no server configured
sources-error-sync-running = a sync is already running
lastfm-auth-needs-key = enter an api key and secret first
plugin-radio-empty = the radio came back empty
job-nothing-to-measure = there's nothing left to measure
job-nothing-decodable = nothing decodable
job-nothing-to-romanize = nothing left to romanize
discord-unknown-track = Unknown Track
discord-unknown-artist = Unknown Artist
discord-button-lastfm = View on Last.fm
discord-button-youtube = Search on YouTube
settings-library-acoustic-extractor-installed = Built-in needs no download and describes timbre and rhythm. { $model } hears more, and is the model Application > AI is offering. Switching re-describes the library under the new one
settings-library-acoustic-extractor-none = Built-in needs no download and describes timbre and rhythm. No model is installed, so there's nothing to switch to yet: download { $model }, or pick a weights file of your own, under Application > AI
settings-library-watch-over-limit = Off: this library spans { $dirs } folders and each needs one Linux file watch, more than the { $limit } the app will take from the system's shared budget. Rescan by hand to fold in changes
settings-storage-vectors-known = { $model }, { $dim } values a track. Clearing gives the space back, and having the descriptions again means a whole pass over the library
settings-storage-vectors-orphaned = { $dim } values a track, from a model rox doesn't write. Clearing them loses nothing.
settings-mlmodels-custom-description = { $path }. { $dim } values per track, stored under { $id }, so its vectors never mix with the catalog's

## Custom button states

# The player state a custom button's icon, colour, and tooltip can follow.
# One label per state, then one per case the state can be in.
button-state-playback = Playback
button-state-playback-playing = Playing
button-state-playback-paused = Paused
button-state-repeat = Repeat
button-state-repeat-off = Off
button-state-repeat-all = Queue
button-state-repeat-one = Track
button-state-shuffle = Shuffle Order
button-state-shuffle-random = Random
button-state-shuffle-similar = Similar
button-state-shuffle-albums = Albums
button-state-keep-groupings = Keep Groupings Together
button-state-keep-groupings-off = Off
button-state-keep-groupings-on = On
button-state-shuffling = Shuffle
button-state-shuffling-on = On
button-state-shuffling-off = Off
button-state-mute = Mute
button-state-mute-muted = Muted
button-state-mute-unmuted = Unmuted
button-state-stop-after = Stop After Track
button-state-stop-after-armed = Armed
button-state-stop-after-off = Off
button-state-ab-repeat = A-B Repeat
button-state-ab-repeat-off = No Marks
button-state-ab-repeat-a-set = A Marked
button-state-ab-repeat-looping = Repeating
button-state-continuation = Keep Playing
button-state-continuation-off = Off
button-state-continuation-continue = Down the List
button-state-continuation-weighted = Never Played First
button-state-stop = Stop
button-state-stop-active = Something Loaded
button-state-stop-idle = Nothing Loaded
button-state-crossfade = Crossfade
button-state-crossfade-off = Off
button-state-crossfade-on = On
button-state-crossfade-albums = Crossfade Within Albums
button-state-crossfade-albums-off = Off
button-state-crossfade-albums-on = On
button-state-speed = Speed
button-state-speed-normal = Normal
button-state-speed-changed = Changed
button-state-speed-at = Chosen Speed
button-state-speed-at-inactive = Off
button-state-speed-at-active = On
button-state-keep-pitch = Keep Pitch
button-state-keep-pitch-off = Off
button-state-keep-pitch-on = On
button-state-pitch = Pitch
button-state-pitch-normal = Normal
button-state-pitch-changed = Shifted
button-state-sleep = Sleep Timer
button-state-sleep-armed = Armed
button-state-sleep-off = Off
button-state-eq = Equalizer
button-state-eq-on = On
button-state-eq-off = Off
button-state-exclusive-output = Exclusive Output
button-state-exclusive-output-on = On
button-state-exclusive-output-off = Off
button-state-replaygain = ReplayGain
button-state-replaygain-off = Off
button-state-replaygain-track = Track
button-state-replaygain-album = Album

# The app-wide flags a button can follow as well as the player's own:
# the theme side, the panel chrome, and the rest of the Window menu.
button-state-theme = Theme
button-state-theme-dark = Dark
button-state-theme-light = Light
button-state-design-mode = Design Mode
button-state-design-mode-on = On
button-state-design-mode-off = Off
button-state-resize-lock = Panel Resize Lock
button-state-resize-lock-locked = Locked
button-state-resize-lock-unlocked = Unlocked
button-state-menubar = Menubar
button-state-menubar-shown = Shown
button-state-menubar-hidden = Hidden
button-state-decorations = OS Decorations
button-state-decorations-on = On
button-state-decorations-off = Off
button-state-art-theming = Song Theming
button-state-art-theming-on = On
button-state-art-theming-off = Off
button-state-quit-to-tray = Remain in Tray
button-state-quit-to-tray-on = On
button-state-quit-to-tray-off = Off
button-state-double-size = Double Size
button-state-double-size-on = On
button-state-double-size-off = Off
button-state-seams = Panel Seams
button-state-seams-on = On
button-state-seams-off = Off
button-state-readings = Reading Names
button-state-readings-on = On
button-state-readings-off = Off
button-state-scrobbling = Scrobbling
button-state-scrobbling-on = On
button-state-scrobbling-off = Off
button-state-discord = Discord Presence
button-state-discord-on = On
button-state-discord-off = Off
button-state-broadcast = Icecast Stream
button-state-broadcast-on = On
button-state-broadcast-off = Off
button-state-capture = Song Capture
button-state-capture-on = On
button-state-capture-off = Off
button-state-favourite = Favourite
button-state-favourite-on = Favourite
button-state-favourite-half = Favourite on One Side
button-state-favourite-off = Not Favourite
button-state-favourite-none = Nothing to Mark
button-state-mini = Mini Layout
button-state-mini-mini = Mini
button-state-mini-primary = Primary
button-state-layout = Layout
button-state-layout-inactive = Not Showing
button-state-layout-active = Showing
button-state-layout-missing = Missing
button-state-view = View/Tab
button-state-view-inactive = Not Showing
button-state-view-active = Showing
button-state-watch-folders = Watch Folders
button-state-watch-folders-on = On
button-state-watch-folders-off = Off
button-state-post-shader = Overlay Shader
button-state-post-shader-on = On
button-state-post-shader-off = Off
button-state-backdrop-shader = Backdrop Shader
button-state-backdrop-shader-on = On
button-state-backdrop-shader-off = Off
button-state-backdrop-all-windows = Backdrop in All Windows
button-state-backdrop-all-windows-on = On
button-state-backdrop-all-windows-off = Off
button-state-milkdrop-backdrop = Milkdrop Backdrop
button-state-milkdrop-backdrop-on = On
button-state-milkdrop-backdrop-off = Off
button-state-milkdrop-hard-cuts = Milkdrop Hard Cuts
button-state-milkdrop-hard-cuts-on = On
button-state-milkdrop-hard-cuts-off = Off
button-state-milkdrop-lock = Milkdrop Preset Lock
button-state-milkdrop-lock-locked = Locked
button-state-milkdrop-lock-unlocked = Unlocked

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Custom Controls
panel-title-custom-controls = Custom Controls
panel-controls-unconfigured = Not set up yet

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Buttons
button-editor-section-layout = Layout
    .description = The buttons on the strip, in order. Every button starts in the tray below, and dragging one back down takes it off the strip without deleting it.
button-editor-add = Add Button
button-editor-empty = No buttons yet. Add one and pick what it does.
button-editor-unnamed = No command
button-editor-action = Command
    .description = What a click on this button does.
button-editor-action-none = Choose a command
button-editor-action-search = Search commands
button-editor-action-empty = No matches
button-editor-layout = Layout
    .description = The layout a click switches to. A click while it shows goes back to the primary layout.
button-editor-layout-none = Choose a layout
button-layout-leave = Back from { $name }
button-layout-missing = This workspace has no layout named { $name }
button-layout-unset = No layout chosen yet
controls-show-as = Show As
    .description = A row of icons, or a list with a name and a state on every line
controls-show-as-list = List
controls-show-as-row = Row
controls-slider-speed = Speed Slider
controls-slider-pitch = Pitch Slider
controls-slider-volume = Volume Slider
button-editor-view = View/Tab
    .description = What a click shows. A Navigation's view by that name comes first, then a panel in a tab, a drawer, a popover or a slide.
button-editor-view-none = Choose a view or tab
button-editor-jump-view-description = The view or tab to show before the jump, so the playing track comes up there. Without one, every list in the window jumps and nothing else changes.
button-editor-jump-view-none = Keep the current view
button-view-missing = Nothing in this window is named { $name }
button-editor-speed = Speed
    .description = The speed a click plays at.
button-editor-speed-none = Choose a speed
button-editor-plugin-action = Plugin Action
    .description = Which plugin's action a click runs. A track action runs on the track that's playing
button-editor-plugin-action-none = Choose an action
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = No running plugin offers { $name }
plugin-button-needs-track = { $action } needs one of the plugin's tracks playing
button-editor-state = Follows
    .description = The player state this button's icon, color and tooltip track.
button-editor-state-none = Nothing
button-editor-case-always = Always
button-editor-preview = Preview
button-editor-icon = Icon
button-editor-color = Color
button-editor-tip = Tooltip
button-editor-tip-placeholder = What the hover says

## Dock chrome

dock-empty-tab = Empty Tab
dock-unnamed = Unnamed
dock-tiles = Tiles
dock-zoom-in = Zoom In
dock-zoom-out = Zoom Out
dock-collapse = Collapse
dock-expand = Expand

## Shader picker notes

shader-note-empty = Pick an example to start, or point rox at a .wgsl file with a fragment stage defining fs_user(uv)
shader-note-missing = { $name } isn't in this workspace's shaders anymore, so nothing paints. Pick something else here and this panel gets a source of its own.
shader-note-shared = Shared across this workspace. Editing it updates every surface that uses it.
shader-note-file = { $path }. Your saves reload while the shader draws, and the source is stored inside layouts and bundles, so it still works on a machine that never had the file.
shader-note-custom = This source is stored inside its layout or bundle with no file behind it. Edit as File writes it back out and picks up your saves.

## Panel pages and shared sides

panel-page-layout = Layout
panel-page-view = View
panel-page-content = Content
panel-page-source = Source
panel-page-bindings = Bindings
panel-page-emitters = Emitters
panel-page-forces = Forces
panel-page-scene = Scene
side-left = Left
side-right = Right
genre-face-mosaic = Mosaic
genre-face-tinted = Tinted
genre-face-gradient = Gradient
genre-face-color = Color

## Library panel

panel-title-library = Library
library-play = Play
library-play-album = Play Album
library-play-group = Play Group
library-play-tracks = Play { $count } Tracks
library-play-similar = Play Similar
library-filter-by-album = Filter by Album
library-filter-by-artist = Filter by Artist
library-jump-to-playing = Jump to Playing
library-menu-display = Display
library-collapse-all = Collapse All
library-expand-all = Expand All
library-disc = Disc { $number }
album-page-missing = Not in the library
album-page-no-album = No Album
album-page-shuffle = Shuffle
genre-page-years-all = Show All Years
genre-page-years = { $from } to { $to }
genre-page-through-years = Play Through the Years
genre-page-undated = { $count ->
    [one] { $count } track has no year
   *[other] { $count } tracks have no year
}
genre-page-more = Show More
genre-page-fewer = Show Fewer
genre-page-related = Related Genres
genre-page-empty = No tracks in the library have this genre.
genre-page-queue-some = Add { $count } of { $total } to Queue
library-empty-title = Open a music folder
library-empty-note = It gets scanned into the library (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = No music was found in the library's folders. Click to add another
library-unopened-title = The library couldn't be opened
library-unopened-reason = Reason: { $reason }
library-unopened-note = Restart rox to try again. The log has the error too
library-selection-empty = Nothing selected
library-selection-empty-note = Pick an album, an artist or a genre to list its songs here
library-wait-loading = Loading the library
library-wait-listing = Looking for music files
library-wait-reading = Read { $done } of { $total } files
library-wait-stopping = Stopping the scan
library-headers = Headers
    .description = Headings over each group of tracks; a sort moves whole groups
library-group-by = Group By
    .description = What the headers gather the tracks by
library-header-row = Header Row
    .description = What the one-row headers show, left to right; a spacer or divider splits the sides
library-header-lines = Header Lines
    .description = The block's rows, top to bottom; an empty line drops out
library-follow-description = Scroll to the playing row whenever the track changes
library-select-description = Select the playing row and scroll to it whenever the track changes. Right after you scroll the list it only selects
library-resume-description = Scroll back to the playing row after you stop browsing
library-smooth-description = Glide to the row instead of jumping
library-columns = Columns
    .description = Which columns show; drag the headers in the panel to reorder and size them
column-group-basics = Basics
column-group-sort-names = Sort names
column-group-release = Release
column-group-classical = Classical
column-group-credits = Credits
column-group-file = File
column-group-stats = Stats
column-group-online = Online
column-group-custom = Custom tags
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Column Headers
    .description = The sortable header row over the list; hide it and the columns keep their order and widths
library-column-rename = Rename...
library-column-rename-reset = Reset Name
library-column-rename-name = Header
library-column-rename-note = Shown in place of the built-in header; empty goes back to it, and a single space leaves the header blank
library-column-rename-window-title = rox - Rename { $column }
library-column-fill = Fill Width
library-sort-on-click = Click to Sort
    .description = Sort by clicking anywhere in a header instead of on its icon; reordering a column then takes Alt and a drag
library-group-search-results = Group Search Results
    .description = Keep the current group headers while searching; turn this off to show matching tracks as a flat list
library-compact-plays = Compact Plays
    .description = The plays column as a small count with a dash beside it
source-icon = Source Icon
    .description = Show the icon of the plugin or server a track comes from after its title. Local files get none
library-line-height = Line Height
    .description = One header line; the block and its art grow with it, independent of the track rows
library-text-size = Text Size
    .description = The header lines' text, independent of the line height, so the art grows alone
library-flush-background = Flush Background
    .description = Put the headers on the list background instead of the raised tint; song theming moves them together
library-gap-above = Gap Above
    .description = Carved off the block's top; the list shows through, and the lines tighten to fit
library-gap-below = Gap Below
    .description = The same under the block, before its tracks
library-section-rows = Rows
library-row-height = Row Height
    .description = The track rows; the text follows, and both scale with the app font
library-row-spacing = Row Spacing
    .description = Extra height each row fills; breathing room without growing the text
library-stripes = Alternating Highlights
    .description = Tint every other track row so a long list scans
library-row-borders = Row Borders
    .description = The hairline under each track row
library-art-description = The expanded headers' tile: the cover, the artist's portrait, or the genre face. It's as tall as the header, so the header lines on the Layout page and Line Height size it
library-art-rounding = Art Rounding
    .description = Round the art's corners
library-art-position = Art Position
    .description = Which side of the block the expanded headers' tile goes on
library-art-margin = Art Margin
    .description = Inset the tile, which is as tall as the header's lines; Line Height sets those
library-circular-portraits = Circular Portraits
    .description = Grouped by artist, round the tiles to the wall's full circle instead of the rounding knob
library-genre-face = Genre Face
    .description = Grouped by genre, what the tile shows: the covers, the covers washed in the genre's color, or a color card under its geometry
library-preset-compact = Compact
library-preset-showcase = Showcase
library-preset-dj = DJ
library-preset-tagging = Tagging
library-preset-audiophile = Audiophile

## Stations panel

stations-title = Stations
stations-play = Play
stations-play-count = Play { $count } Stations
stations-remove = Remove
stations-remove-count = Remove { $count } Stations
stations-remove-title = { $count ->
    [one] Remove 1 station?
   *[other] Remove { $count } stations?
}
stations-remove-body = { $count ->
    [one] The station leaves the library until you add its URL again.
   *[other] The stations leave the library until you add their URLs again.
}
stations-find = Find Stations...
stations-manage = Manage Stations...
stations-import = Import Stations...
stations-import-empty = That file holds no stream URLs
stations-not-a-stream = Stations play over http or https; that isn't a stream URL
stations-checking = Checking the stream
stations-is-hls = That's an HLS segment playlist; rox plays one continuous stream
stations-is-a-playlist = That's a playlist of stations; read it in with Import Stations
stations-not-audio = That URL answers with { $kind }, not audio
stations-added-unchecked = Added without a check: the stream didn't answer ({ $reason })
stations-empty-title = No stations yet
stations-empty = Find one in the directory, or keep your own list in settings.
stations-on-air = On air
stations-clocks = Time on this song, and on this station
stations-homepage = Open Homepage
stations-copy-url = Copy Stream URL
stations-copy-url-count = Copy { $count } Stream URLs

## Station directory

directory-window-title = Station Directory
directory-placeholder = Find stations on radio-browser.info
directory-search = Search the directory
directory-add = Add
directory-add-play = Add and Play
directory-added = In your stations
directory-searching = Searching radio-browser.info
directory-none = Nothing on radio-browser.info matches "{ $text }"
directory-failed = radio-browser.info didn't answer: { $reason }
directory-bitrate = { $kbps } kbps

## Album grid panel

panel-title-album-grid = Album Grid
grid-menu-scroll = Scroll
order-key-artist = Artist
order-key-album = Album
order-key-track-number = Track number
order-key-release-date = Release date
order-key-added = Date added
order-key-last-played = Last played
order-key-modified = Date modified
order-key-intake = Intake
order-key-plays = Plays
order-key-rating = Rating
order-key-length = Length
order-key-tracks = Tracks
order-key-albums = Albums
order-key-file-name = File name
order-then = { $first }, then { $second }
order-section = Sorting
order-sort-by = Sort By
    .description = The order this panel lists things in; under headings, the order of the groups
order-sort-groups-by = Sort Groups By
order-sort-tracks-by = Sort Tracks By
order-first-in-list = First in the List
order-settings = Sorting Settings
order-reset = Reset Order
order-turn-tip = Turn the order round
order-pick-tip = Pick an order
order-saved = Saved Orders
order-as-listed = As Listed
order-fields = Fields
order-apply-note = Apply to All under Settings > Library writes an order into every panel that lists what this one lists, this one included. It writes once, and each panel's order stays its own.
order-kind-tracks = Tracks
order-kind-albums = Albums
order-kind-artists = Artists
order-kind-genres = Genres
order-kind-years = Years
order-kind-original-years = Original years
order-kind-composers = Composers
order-kind-release-type = Release types
order-kind-label = Labels
order-kind-media = Media
order-kind-release-country = Release countries
order-kind-work = Works
order-kind-grouping = Groupings
order-kind-conductor = Conductors
order-kind-lyricist = Lyricists
order-kind-arranger = Arrangers
order-kind-remixer = Remixers
order-saved-intro = An order saved here is offered in every sort list of its kind. A panel that takes one keeps its own copy, so changing or deleting a saved order changes no panel. An order by hand is read from here by every panel sorted by it, so a change to it shows in all of them.
order-saved-none = No saved orders
order-new = New Order
order-editing = Editing { $name }
order-start-from = Start From
order-unused = Not Used
order-ascending = Ascending
order-descending = Descending
order-name = Name
order-apply-all = Apply to All
order-apply-title = Apply "{ $order }" to All?
order-apply-body = The order is written into every panel that has this kind of list, in saved layouts too. A Library panel keeps an order for each kind of list it can show, so every one of them takes it. The orders those panels had for this kind are not kept.
order-apply-kind = List: { $kind }
order-apply-open = Panels on screen: { $count }
order-apply-stored = Panels in layouts that aren't open: { $count }
order-apply-none = No panel on screen or in a layout has a list of this kind
order-delete-body = This deletes the saved order and leaves every panel as it is.
order-delete-by-hand-body = This deletes the order and the names in it. Every panel sorted by it goes back to sorting by name.
order-by-hand = By Hand
order-by-fields = By Fields
order-by-hand-names = { $count ->
    [one] { $count } name
   *[other] { $count } names
}
order-by-hand-intro = Sort an Artists panel by this order, then drag an artist onto another to put it in that place. Artists with no place follow in name order.
order-by-hand-hint = Drag an artist onto another to put it in that place
order-by-hand-missing = Not in the library
order-by-hand-take-out = Take Out of "{ $order }"
order-button = Sort Button
    .description = Show the sort button in the panel's header; the order applies either way
grid-letter-rail = Jump Rail
    .description = Initials, years or stars along the wall's edge, whichever the sort order goes by; a click jumps to where that mark starts
grid-vertical-scroll = Vertical Scroll
grid-horizontal-scroll = Horizontal Scroll
grid-jump-to-playing = Jump to Playing
grid-library-empty = The library is empty
grid-play-albums = Play { $count } Albums
grid-vertical-layout = Vertical Layout
    .description = Scroll the wall up and down, rows filling the width; off scrolls it left and right, columns filling the height
grid-follow-description = Scroll to the playing album whenever the track changes
grid-select-description = Select the playing album and scroll to it whenever the track changes, so a list following the selection shows it. Right after you scroll the grid it only selects
grid-resume-description = Slide back to the playing album after you stop browsing
grid-smooth-description = Glide to the album instead of jumping
grid-section-dimming = Dimming
grid-section-tiles = Tiles
grid-dim-while-playing = Dim While Playing
    .description = Fade every cover but the playing album's; hovering lights a tile back up
grid-dim-amount = Dim Amount
    .description = How far the other covers fade; 100% hides them
grid-desaturate = Desaturate While Playing
    .description = Drain every cover but the playing album's to grayscale; hovering brings a tile's color back
grid-animated = Play the animated cover of the album under the pointer, or of the selected one, from the album's folder, like cover.gif, cover.webp or cover.mp4
grid-always = Always
    .description = Keep the covers pushed back even when nothing plays; only a hovered tile shows in full
grid-show-titles = Show Titles
    .description = Print the album and artist under every cover instead of only on hover
grid-source-icon-description = Show the icon of the plugin or server an album comes from after its title. Local albums and albums from several sources get none
grid-title-alignment = Title Alignment
    .description = Line the captions up under their covers
grid-tile-size = Tile Size
    .description = The cover tiles' widest edge; columns split the panel width evenly
grid-gap = Gap
    .description = Space between the covers; zero packs them edge to edge
grid-art-rounding-description = Round each cover's corners; 100% is a circle
grid-preset-spotlight = Spotlight
grid-preset-compact = Compact
grid-preset-browse = Browse
grid-preset-shelf = Shelf
grid-preset-new-arrivals = New Arrivals

## Settings: sidebar pages

settings-window-title = rox - Settings
settings-page-appearance = Appearance
settings-page-application = Application
settings-page-audio = Audio
settings-page-integrations = Integrations
settings-page-keymap = Keymap
settings-page-layout = Layout
settings-page-library = Library
settings-page-mcp = MCP
settings-page-playback = Playback
settings-page-plugins = Plugins
settings-page-providers = Providers
settings-page-radio = Radio
settings-page-renderers = Renderers
settings-page-shader = Shader
settings-page-storage = Storage
settings-page-workspace = Workspace

## Settings: appearance

settings-appearance-backdrop-all-windows = All Windows
    .description = Back the child windows too: settings, editors, dialogs, popped-out panels. Off keeps the backdrop and the transparency to the workspace windows
settings-appearance-backdrop-strength = Backdrop Strength
    .description = How strongly the cover backdrop shows behind them
settings-appearance-milkdrop-beat-sensitivity = Beat Sensitivity
    .description = How readily projectM calls something a beat. A quiet mix wants more than a loud one
settings-appearance-milkdrop-color = Colors
    .description = Preset keeps the file's own colors. Palette repaints them in the theme's accent and highlight, plus the cover's colors under song theming. Cover repaints them in the playing cover's own colors, song theming or not
settings-appearance-milkdrop-duration = Preset Duration
    .description = How long a preset holds before the next one comes up
settings-appearance-milkdrop-enabled = Milkdrop Backdrop
    .description = Run a Milkdrop visual behind the whole app while music plays
settings-appearance-milkdrop-error-title = The Milkdrop backdrop couldn't start
settings-appearance-milkdrop-fade-duration = Fade Time
    .description = How long the fade takes, out on a pause or stop and back in on play
settings-appearance-milkdrop-flip-horizontal = Flip Horizontal
    .description = Mirror the visual left to right
settings-appearance-milkdrop-flip-vertical = Flip Vertical
    .description = Mirror the visual top to bottom
settings-appearance-milkdrop-fps = Maximum Frame Rate
    .description = What the render thread aims for. 30 halves what reading each frame back costs, and a backdrop under a blur rarely needs more
settings-appearance-milkdrop-ground = Ground
    .description = Theme lays the visual on the theme's background, printed like ink on a light theme. Dark keeps the preset's own dark ground, whatever the theme
settings-appearance-milkdrop-hard-cuts = Hard Cuts
    .description = Let a loud enough beat cut straight to the next preset
settings-appearance-milkdrop-idle = When Idle
    .description = What the visual does while playback is paused or stopped. Hold keeps the last frame behind the app. Fade takes it down to the cover backdrop and brings it back on play
settings-appearance-milkdrop-locked = Lock Preset
    .description = Stay on the current preset, across tracks and restarts
settings-appearance-milkdrop-preset = Preset
    .description = Which preset the backdrop shows. Works with nothing playing, and comes back after a restart
settings-appearance-milkdrop-rotation = Rotation
    .description = Which presets Next, Previous and the timed switch walk through
settings-appearance-milkdrop-scale = Render Scale
    .description = How much of the window's resolution the visual renders at. Lower costs less; a backdrop this soft rarely needs more
settings-appearance-milkdrop-strength = Strength
    .description = How far the visual carries over the blurred cover art
settings-appearance-renderer-all-windows = All Windows
    .description = Draw it behind popped-out panels, settings and dialogs too. Each window runs its own copy of the renderer, and each copy costs as much as the first
settings-appearance-renderer-enabled = Renderer Backdrop
    .description = Have a renderer draw behind the whole app. While it shows, the window draws every frame, as it does for the Milkdrop backdrop
settings-appearance-renderer-renderer = Renderer
    .description = The program that draws the backdrop
settings-appearance-renderer-strength = Strength
    .description = How strongly the renderer's picture covers the cover backdrop
settings-appearance-border = Border
    .description = A line around every panel's edge, in the Border role's color; a side at zero draws none
settings-appearance-chrome-side = Window Button Side
    .description = Which end of rox's own titlebar the buttons sit at; drawn where the compositor refuses to decorate a window, and on bare child windows
settings-appearance-chrome-side-left = Left
settings-appearance-chrome-side-right = Right
settings-appearance-chrome-style = Window Button Style
    .description = How the buttons on rox's own titlebar draw; drawn where the compositor refuses to decorate a window, and on bare child windows
settings-appearance-cjk-fonts-note = Japanese, Chinese and Korean text in your library tries every installed font in turn. That slows scrolling and draws the text in a stand-in face. Install the static Noto Sans CJK fonts: noto-fonts-cjk-sans-static on NixOS, google-noto-sans-cjk-fonts on Fedora, noto-fonts-cjk on Arch, fonts-noto-cjk on Debian.
settings-appearance-cjk-fonts-title = No regular-weight CJK font found
settings-appearance-colors-locked-note = Song theming is on, so the playing track drives these colors and export saves them. Turn it off above to edit them
settings-appearance-design-mode = Design Mode
    .description = Add, move and remove panels in the window. Off locks the layout; the Layout page still edits it
    .keywords = edit layout rearrange lock
settings-appearance-font = Font
    .description = The app-wide typeface; panels can override it in their own settings
settings-appearance-display-font = Display Font
    .description = The typeface for large headings and numbers, as in Timelines
    .keywords = typeface family text
settings-appearance-font-size = Font Size
    .description = The base text size every panel's text scales from; controls and icons hold their size
settings-appearance-hide-menubar = Hide Menubar
    .description = Hide the menubar and show it over the dock while Alt is held. Double-tap Alt to keep it shown
settings-appearance-library-totals = Library Totals
    .description = What the menubar shows about the library. Right-click the number to change it there
settings-appearance-inverse-from-dark = Inverse From Dark Theme
settings-appearance-inverse-from-light = Inverse From Light Theme
settings-appearance-keep-theme = Keep Theme
    .description = Hold the active theme even when a cover's brightness would flip it; song theming still tints the color
settings-appearance-margin = Margin
    .description = Pull every panel in from its cell; a panel can override this in its own settings
settings-appearance-os-decorations = OS Decorations
    .description = The OS titlebar and borders on the main windows; off relies on the window controls and drag anchor panels
settings-appearance-window-background = Window Background
    .description = What's behind the backdrop and the surfaces: the theme's own color, the desktop, or the desktop blurred. Surface Opacity and Backdrop Strength decide how much of it shows. Frosted looks like Clear where the system can't blur
settings-appearance-window-background-clear = Clear
settings-appearance-window-background-frosted = Frosted
settings-appearance-window-background-solid = Solid
settings-appearance-window-rounding = Window Rounding
    .description = Round the corners of every window rox draws the frame of; a corner against the edge of the screen stays square
settings-appearance-toast-place = Toast Position
    .description = Where rox's messages appear in a window
settings-appearance-bare-child-windows = Bare Child Windows
    .description = With OS Decorations off, settings, editors and popped-out panels drop the OS frame too and draw rox's own titlebar; Resize Border applies to them as well
settings-appearance-child-titlebar = Child Window Titlebar
    .description = The titlebar rox draws on bare child windows; off leaves them with no chrome at all, and the Close Window shortcut closes them
settings-appearance-padding = Padding
    .description = Space inside every panel's edge, kept in its own background
settings-appearance-palette-export = Export
settings-appearance-palette-import = Import
settings-appearance-panel-seams = Panel Seams
    .description = The hairline between panel tiles; off leaves the resize grips invisible but still draggable
settings-appearance-resize-border = Resize Border
    .description = Resizing the main windows by dragging their edges; only applies with OS Decorations off, and switching it off leaves snapping and Win+arrow as the way to resize
settings-appearance-rounding = Rounding
    .description = Round every panel's corners off into the backdrop
settings-group-album-art = Album Art
settings-group-edges = Edges and Spacing
settings-group-sliders = Sliders
settings-group-presets = Presets
settings-group-beat = Beat Response
settings-group-performance = Performance
settings-group-look = Look
settings-group-device = Device
settings-group-format = Format
settings-group-updates = Updates
settings-appearance-section-colors = Colors
settings-appearance-section-frame = Frame
settings-appearance-section-interface = Interface
settings-appearance-section-window = Window
settings-appearance-section-milkdrop = Milkdrop Backdrop
settings-appearance-section-renderer = Renderer Backdrop
settings-appearance-section-theming = Theming
settings-appearance-section-transparency = Transparency
settings-appearance-section-typography = Typography
settings-appearance-slider-knob = Slider Knob
    .description = The drag handle on every slider; off leaves the filled track to show the level
settings-appearance-slider-rounding = Slider Rounding
    .description = Round the corners of every slider's track and knob; 0 squares them off
settings-appearance-song-theming = Song Theming
    .description = Tint the palette and back windows with the playing track's cover art
settings-appearance-song-tint = Song Tint
    .description = What the cover's color reaches when Song Theming is on: the whole palette, or a slight lean on the surfaces and borders with the accent in the cover's color, leaving the text as the look has it
settings-appearance-song-tint-palette = Whole Palette
settings-appearance-song-tint-surfaces = Surfaces and Accent
settings-appearance-surface-opacity = Surface Opacity
    .description = How opaque the app's surfaces read over the backdrop. Secondary windows such as Settings keep at least 75%, and so does a hidden menubar while it's shown
settings-appearance-theme = Theme
    .description = The palette the app renders and the one the color editor below targets; System follows the OS's light or dark preference
settings-appearance-theme-dark = Dark
settings-appearance-theme-light = Light
settings-appearance-theme-system = System
settings-appearance-ui-scale = UI Scale
    .description = How large everything in the main windows draws, text and menus included. Workspace takes the size the workspace asks for; Settings, editors and other windows stay at 100%
settings-appearance-ui-scale-workspace = Workspace
settings-appearance-default-ui-scale = Workspace UI Scale
    .description = The size this workspace asks for. It's saved and exported with the workspace, and it applies while UI Scale is set to Workspace
settings-appearance-workspace-icons = Workspace Icons
    .description = Draw the icons a workspace carries in place of the built-in ones; off keeps the built-in icons everywhere

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Core
palette-group-surfaces = Surfaces
palette-group-tints = Tints
palette-group-ink = Ink
palette-role-accent = Accent
palette-role-accent-hover = Accent hover
palette-role-highlight = Highlight
palette-role-border = Border
palette-role-border-light = Border light
palette-role-text-bright = Bright text
palette-role-text-on-accent = Text on accent
palette-role-bg-root = Root
palette-role-bg-panel = Panel
palette-role-bg-elevated = Elevated
palette-role-bg-header = Header
palette-role-bg-menubar = Menubar
palette-role-bg-menu = Menu
palette-role-bg-control = Control
palette-role-bg-menu-hover = Menu hover
palette-role-bg-control-active = Control active
palette-role-bg-control-hover = Control hover
palette-role-bg-input = Input
palette-role-bg-toolbar = Toolbar
palette-role-text = Text
palette-role-text-secondary = Secondary
palette-role-text-dim = Dim
palette-role-text-muted = Muted
palette-role-text-faint = Faint
palette-role-gridline = Gridline

## Settings: application

settings-application-refresh-shipped-workspaces = Update Shipped Workspaces
    .description = When rox updates, a look from one of its own workspaces takes the new version of what you haven't changed: layouts, colours, settings, shaders and files. What you changed stays, and window sizes never move
settings-application-check-updates = Check for Updates
    .description = Once a day when rox starts, look for a newer rox and for newer versions of what you installed from Add-ons; the About window checks now either way
settings-application-prerelease-updates = Include Release Candidates
    .description = Offer release candidates, the previews published ahead of a release for testing; a candidate build always sees the next one either way
settings-application-download-updates = Download Updates
    .description = When a check finds a newer release, download and stage it in the background; the next start runs it
settings-application-enable-ai = Enable AI Features
    .description = Let AI tooling talk to rox: adds MCP support, and the ML model downloads, with their pages joining the sidebar.
settings-application-enable-ctl = Enable rox ctl
    .description = Respond to rox ctl, the developer tool that drives a running rox from a terminal. It checks this on every command, so while it's off each command is refused with the reason
settings-application-lock-panel-resize = Lock Panel Resize
    .description = Panel splits only resize while Design Mode is on, so a drag near a seam can't nudge a finished layout
settings-application-menu-entry = App Menu Entry
    .description = A launcher entry and file associations for this AppImage, kept pointing at wherever the file lives
settings-application-portable-copying = Copying data
settings-application-portable-mode = Portable Mode
    .description = Keep settings, library, and caches in a rox-data folder beside the executable, so the player moves with its data. Turning it off goes back to the system folder and leaves rox-data in place
settings-application-portable-not-writable = The app's folder is not writable
settings-application-portable-restart-note = Applies on the next launch; this run stays on its current folder
settings-application-remain-in-tray = Remain in Tray
    .description = Keep the music playing when the last window closes, with the tray icon (the dock on macOS) as the way back in
settings-application-remain-in-tray-unavailable = This desktop isn't showing tray icons right now, so closing the last window will quit rox
settings-application-mini-on-top = Mini Player on Top
    .description = Keep the window above others while it's on the mini layout. It's the same pin the window controls' pin button sets there
settings-application-track-notifications = Track Notifications
    .description = Show a notification with the title, artist, and cover when a new track starts playing. Nothing shows while a rox window has focus
settings-application-track-notifications-blocked = Notifications for rox are turned off in the system settings, so none will show until you allow them there
settings-application-section-ai = AI
settings-application-section-control-socket = Control Socket
settings-application-section-data = Data
settings-application-section-desktop = Desktop
settings-application-section-startup = Startup
settings-application-section-search = Search
settings-application-section-window = Window
settings-application-socket-path = Socket Path
    .description = rox's machine interface while it runs: JSON-RPC over a local socket, keyed to this data folder. The rox-mcp proxy serves MCP clients over it

## Settings: audio

settings-audio-broadcast-bitrate = Bitrate
    .description = What the MP3 encoder spends per second of stream
settings-audio-broadcast-enable = Stream to Icecast
    .description = Push what rox plays to an icecast server as a source client, encoded to MP3. The mount, the listeners, and the network face all belong to icecast; rox only connects out, and an unreachable server never touches local playback
settings-audio-broadcast-host-placeholder = icecast host
settings-audio-broadcast-login = Source Login
    .description = icecast's source credentials, the user and password its config names
settings-audio-broadcast-mount = Mount
    .description = The mount listeners tune to, and the stream name it advertises
settings-audio-broadcast-name-placeholder = Stream name
settings-audio-broadcast-password-placeholder = Source password
settings-audio-broadcast-server = Server
    .description = The icecast server's host and port
settings-audio-broadcast-tls = Encrypted Connection
    .description = Sends the source login and the stream over TLS. The port has to be one where icecast takes TLS, and the certificate has to match the host and come from a public authority, or rox doesn't connect. Off, the login and the stream go out unencrypted
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Crossfade
    .description = How long a track overlaps the one after it. The fade is for shuffle and skipping, so an album's own boundaries stay untouched unless the row below says otherwise. Zero turns it off
    .keywords = gapless overlap transition fade
settings-audio-equalizer-note = Ten octave bands over the output. It opens in its own window, since it's worked while the music plays rather than set once
settings-audio-exclusive-mode = Exclusive Mode
    .description = Claim the device for rox alone and run it at the file's own rate where the hardware takes one; off shares the system mixer with everything else on the desktop
settings-audio-fade-inside-albums = Fade Inside Albums
    .description = Overlap tracks that belong to the same record as well. Off keeps a record's own splices exactly as they were mastered, which is where gapless matters most
settings-audio-open-equalizer = Open Equalizer
settings-audio-output-buffer = Buffer
    .description = How much audio the card holds at a time. Shorter reacts quicker and crackles sooner on a busy machine; longer is safer and lazier
settings-audio-output-buffer-default = Default (10 ms)
settings-audio-output-device = Device
    .description-default = The system default follows whatever the desktop is set to
    .description-linux = Exclusive claims a card straight from the kernel, so the list is sound cards rather than the desktop's outputs. Bluetooth and other sound-server devices have no card to claim and only show with exclusive off
    .description-other = Exclusive takes the device for rox alone, so nothing else on the desktop can sound through it until the mode is off
settings-audio-output-device-system-default = System Default
settings-audio-output-experimental-badge = Experimental
settings-audio-output-experimental-tooltip = This platform's exclusive backend is written from the platform's documented audio contract but has never been run on real hardware by the developers. It should claim the device or fall back to shared with a reason, never go silent. If it misbehaves, turn it off and report what happened with the button beside this badge.
settings-audio-output-format = Format
    .description = What rox hands the card. A card that won't take the pick runs the widest format it has, and the status below shows which
settings-audio-output-format-f32 = 32-bit float
settings-audio-output-format-s16 = 16-bit integer
settings-audio-output-format-s32 = 32-bit integer
settings-audio-output-format-widest = Widest available
settings-audio-output-issue-tooltip = Report how exclusive mode behaved on this machine. Opens a GitHub issue with the platform and the negotiated stream filled in.
settings-audio-output-mode-exclusive = Exclusive
settings-audio-output-mode-shared = Shared
settings-audio-output-not-built = Not built for this platform
settings-audio-output-rate-follow = Follow the file
settings-audio-output-sample-rate = Sample Rate
    .description = Following reopens the device at each file's own rate, which costs a gap at a boundary where the rate changes; pinning one rate never pays that and resamples anything that doesn't match
settings-audio-output-status-error-hint = Pick another device, or turn exclusive off
settings-audio-output-status-error-title = No output
settings-audio-output-status-idle-hint = Start a track to see the format the device accepted
settings-audio-output-status-idle-title = Nothing playing
settings-audio-replaygain-level-by = Level By
    .description = Play every track at the loudness its ReplayGain tags measured, so a shuffle stops jumping between masters. Track levels each file on its own; Album uses the record's gain across all its tracks, which keeps an album's own quiet and loud passages where they were put
    .keywords = normalization loudness leveling volume
settings-audio-replaygain-measure-missing-button = Measure Missing
settings-audio-replaygain-measure-new = Measure New Files
    .description = Measures each file the watcher adds once the sync settles, and saves the gains where Save Measured Gains points. Turning it on offers to measure the files still missing first. After that it only sees new arrivals
settings-audio-replaygain-measuring-progress = Measuring { $done } of { $total }
settings-audio-replaygain-measuring-start = Measuring: working out what's missing
settings-audio-replaygain-mode-album = Album
settings-audio-replaygain-mode-off = Off
settings-audio-replaygain-mode-track = Track
settings-audio-replaygain-preamp = Preamp
    .description = Added to every tagged gain. ReplayGain's reference is below where modern records are cut, so a levelled library plays quieter than the same library raw; this is where that comes back. A boost never clips: the tagged peak caps it
settings-audio-replaygain-save = Save Measured Gains
    .description = Where the measurement pass puts its numbers. The library database keeps your files untouched; tags put the same values where every other player reads them, at the cost of rewriting the audio files
settings-audio-replaygain-status-measured = { $total ->
    [one] The one scanned track has a gain to level by, { $measured } of them measured by rox
   *[other] All { $total } scanned tracks have a gain to level by, { $measured } of them measured by rox
}
settings-audio-replaygain-status-tagged = { $total ->
    [one] The one scanned track has ReplayGain tags
   *[other] All { $total } scanned tracks have ReplayGain tags
}
settings-audio-replaygain-untagged = Untagged Files
    .description = What a file with no ReplayGain tags plays at. Nothing measured it, so this is a guess standing in for one. Leave it at zero and untagged tracks play as they always did
settings-audio-replaygain-status-none = None of the { $total } tracks scanned have a ReplayGain to level by. Measure Missing analyzes them and saves the numbers
settings-audio-replaygain-status-partial = { $covered } of { $total } scanned tracks have a gain to level by, { $measured } of them measured by rox. The other { $missing } play at the untagged setting
settings-audio-section-broadcast = Broadcast
settings-audio-section-equalizer = Equalizer
settings-audio-section-output = Output
settings-audio-section-listening = Listening
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Transport
    .description = Start and stop without leaving this page, since the settings on it are judged by ear
settings-audio-volume-boost = Volume Boost
    .description = Let the volume go past 100%, up to 200%. Above 100% loud tracks can distort, since nothing holds the level back

## Settings: integrations

settings-integrations-discord-enable = Enable Rich Presence
    .description = Show rox activity on Discord when playing music
settings-integrations-discord-art-intro = Discord can't show pictures from this computer, so the card's cover is looked up online from the track's tags, through the services under Providers, Cover Art. It can differ from the art in rox. With no close match, or every service off, the card shows the rox icon
settings-integrations-discord-first-line = First Line
    .description = The card's first line, under rox, and what the member list repeats by default
settings-integrations-discord-hover-line = Artwork Tooltip
    .description = The text behind the cover art, on hover. Empty leaves the art without a tooltip
settings-integrations-discord-line-off = Empty, so the card leaves this line off
settings-integrations-discord-line-preview = Preview: { $line }
settings-integrations-discord-second-line = Second Line
    .description = The card's second line. Leave it empty to drop it from the card
settings-integrations-discord-show-lastfm = Show Last.fm Button
    .description = Include a clickable 'View on Last.fm' button in Discord status
settings-integrations-discord-show-youtube = Show YouTube Button
    .description = Include a clickable 'Search on YouTube' button in Discord status
settings-integrations-discord-status-line = Status Line
    .description = What Discord shows beside your name in the member list
settings-integrations-discord-status-line-app = App Name
settings-integrations-discord-status-line-first = First Line
settings-integrations-discord-status-line-second = Second Line
settings-integrations-ffmpeg-binary = FFmpeg Binary
    .description = Which ffmpeg runs conversions; leave empty to use a build in rox's data folder, then Program Folders, PATH, and the one rox downloaded
settings-integrations-ffmpeg-downloaded = Downloaded by rox, { $size } on disk
settings-integrations-ffmpeg-fail-note = Converting files and playing video covers need an ffmpeg that runs
settings-integrations-ffmpeg-fail-title = This ffmpeg didn't run
settings-integrations-ffmpeg-missing-note = Converting files and playing video covers need it. Install ffmpeg, point the path at a binary, or set it up here.
settings-integrations-ffmpeg-missing-note-flatpak = Converting files and playing video covers need it. Set it up here, or drop a static ffmpeg build into rox's data folder; one installed on your system can't run inside the sandbox.
settings-integrations-ffmpeg-missing-title = No working ffmpeg found
settings-integrations-ffmpeg-ok-note = ffmpeg works. Convert is available.
settings-integrations-ffmpeg-reveal = Reveal Data Folder
settings-integrations-ffmpeg-test = Test
settings-integrations-lastfm-api-key-row = API Key
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } heart
   *[other] { $n } hearts
}
settings-integrations-lastfm-import-loved = Import Loved Tracks
settings-integrations-lastfm-import-plays = Import Play Counts
    .description = Backfill play counts and listen history from your Last.fm scrobbles
settings-integrations-lastfm-import-plays-button = Import Plays
settings-integrations-lastfm-intro-builtin = Connect your Last.fm account: authorize rox in the browser and played tracks scrobble to it
settings-integrations-lastfm-intro-custom = This build ships no api identity, so scrobbling needs your own api account (Last.fm/api/account/create); paste its key and shared secret, then connect
settings-integrations-lastfm-key-placeholder = API key
settings-integrations-lastfm-love-failed = Last one failed: { $error }
settings-integrations-lastfm-love-pending = { $hearts } waiting to send
settings-integrations-lastfm-love-pending-failed = { $hearts } waiting to send, last attempt: { $error }
settings-integrations-lastfm-secret-placeholder = Shared secret
settings-integrations-lastfm-secret-row = Shared Secret
settings-integrations-lastfm-status-elsewhere = Connected on another install of rox; each one authorizes under its own api identity, so connect this one too
settings-integrations-librefm-intro = Connect your Libre.fm account: authorize rox in the browser and played tracks scrobble to it once they cross the threshold
settings-integrations-listenbrainz-api-url = API URL
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Get Token
settings-integrations-listenbrainz-intro = Paste the user token from listenbrainz.org/settings. Listens send once a play crosses the scrobble threshold.
settings-integrations-listenbrainz-token-placeholder = Token
settings-integrations-listenbrainz-token-row = User Token
settings-integrations-love-favourites = Love Favourites
    .description = Mirror hearts to Last.fm as loved tracks; taking a heart back unloves it there
settings-integrations-scrobble-connect = Connect
settings-integrations-scrobble-disconnect = Disconnect
settings-integrations-scrobble-finish-connecting = Finish Connecting
settings-integrations-scrobble-failed-session = couldn't confirm the sign-in: { $reason }
settings-integrations-scrobble-failed-token = couldn't get a sign-in token: { $reason }
settings-integrations-scrobble-reply-missing = the reply had no { $field }
settings-integrations-scrobble-reconnect = Reconnect
settings-integrations-scrobble-status-checking = Checking the token
settings-integrations-scrobble-status-confirming = Confirming...
settings-integrations-scrobble-status-connected = Connected as { $username }
settings-integrations-scrobble-status-failed = Connection failed: { $error }
settings-integrations-scrobble-status-invalid = { $service } rejected that token
settings-integrations-scrobble-status-not-connected = Not connected
settings-integrations-scrobble-status-rejected = { $service } rejected the session and it was dropped. Connect again to keep scrobbling
settings-integrations-scrobble-status-requesting = Requesting a token...
settings-integrations-scrobble-status-waiting = Authorize rox in the browser, then finish connecting
settings-integrations-scrobble-threshold = Scrobble Threshold
    .description = How much of a track has to play before it scrobbles, to every connected service; the seek strip and waveform can mark it
settings-integrations-scrobble-tracks = Scrobble Tracks
    .description = Send played tracks to every connected service once they cross the threshold
settings-integrations-scrobble-working = Working...
settings-integrations-section-conversion = Conversion
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Scrobbling
settings-integrations-subsonic-connect = Connect
settings-integrations-subsonic-credentials = Login
    .description = The account on the server; the password is kept in accounts.json, never in settings.json
settings-integrations-subsonic-name = Name
    .description = What rox calls this server; its address stands in while this is empty
settings-integrations-subsonic-name-placeholder = Home
settings-integrations-subsonic-new = New Server
settings-integrations-subsonic-password-placeholder = Password
settings-integrations-subsonic-remove = Remove Server
    .description = Forget this server's login and delete its tracks from the library; switching it off keeps them, hidden
settings-integrations-subsonic-server = Server
    .description = The server's address with http:// or https://, and no /rest on the end
settings-integrations-subsonic-status-failed = Couldn't reach the server: { $error }
settings-integrations-subsonic-status-ok = Connected to { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } track, last synced { $date }
   *[other] { $n } tracks, last synced { $date }
}
settings-integrations-subsonic-sync-failed = Sync failed: { $error }
settings-integrations-subsonic-sync-never = Never synced
settings-integrations-subsonic-sync-now = Sync Now
    .description = Ask the server what it has and bring the library in line with it; tracks it no longer lists are dropped
settings-integrations-subsonic-syncing = Syncing album { $done } of { $total }
settings-integrations-subsonic-url-placeholder = https://music.example.com
settings-integrations-subsonic-use = Use This Server
    .description = Read its library and play from it; off keeps its tracks in the library, hidden
settings-integrations-subsonic-user-placeholder = Username
settings-integrations-subsonic-report-plays = Report Plays
    .description = Tell the server what's playing, and count a play there once a track crosses the scrobble threshold; only while Scrobble Tracks is on
settings-integrations-subsonic-sync-at-launch = Sync at Launch
    .description = Bring the library in line with this server each time rox starts; with it off, only Sync Now does

## Settings: keymap

settings-keymap-clash = { $chord } is also { $other }; only one of them will fire
settings-keymap-drag-cancel = Cancel a Drag
    .description = The panel stays where it was, with nothing moved
settings-keymap-drag-panel = Move a Panel
    .description = With Design Mode on, press anywhere in a panel and drag it to a new place
settings-keymap-drag-tab = Move a Tab
    .description = With Design Mode on, drag a panel by its tab
settings-keymap-global = Set a key that works in other apps too
settings-keymap-global-recording = Press a combination or an F key
settings-keymap-global-refused = { $chord } isn't available. Another app may be using it.
settings-keymap-global-unavailable = This desktop has no global shortcuts for apps
settings-keymap-not-bound = Not bound
settings-keymap-recording = Press the keys
settings-keymap-recording-held = Hold modifier keys, or press a shortcut
settings-keymap-restore = Restore
settings-keymap-restore-all = Restore Every Chord
    .description = Put every command back on the keys it ships with, including any this build no longer has a row for
settings-keymap-section-defaults = Defaults
settings-keymap-section-dragging = Dragging Panels
settings-keymap-undo = Undo
settings-keymap-undo-last = Undo the Last Reset
    .description = Bring back the chords the last reset threw out, row or all

## Settings: library

settings-library-acoustic-all-described = { $total ->
    [one] The one scanned track is described by { $label }
   *[other] All { $total } scanned tracks are described by { $label }
}
settings-library-acoustic-auto = Describe New Files
    .description = Describes each file the watcher adds once the sync settles. Off, new files wait for Analyze Missing. Turning it on offers to analyze the files still missing first. After that it only sees new arrivals
settings-library-acoustic-enable = Describe How Tracks Sound
    .description = Work out what each track sounds like, so the library can find music that resembles what's playing. Everything runs on this machine, and describing a large library takes a while
    .keywords = similar sound fingerprint describe
settings-library-acoustic-extractor = Extractor
settings-library-acoustic-extractor-model = Model
settings-library-acoustic-fallback = Analyzing
settings-library-acoustic-partial = { $label } describes { $done } of { $total } scanned tracks. Analyze Missing works through the rest
settings-library-acoustic-progress = { $running } is on { $done } of { $total }
settings-library-acoustic-progress-start = { $running }: working out what's missing
settings-library-acoustic-save = Save Descriptions
    .description = Where descriptions go. The database alone leaves your files untouched. Tags also write a copy into each file, so it survives a rebuilt library or a move to another machine, at the cost of rewriting the audio. Tags work for MP3, FLAC, Opus, WavPack, Monkey's Audio and Musepack; other formats keep the database copy
settings-library-add-folder = Folder...
settings-library-add-subsonic = Subsonic Server...
settings-library-col-source = Source
settings-library-duplicates = Duplicates...
settings-library-embed-button = Embed Stored Metadata...
settings-library-exclude-col = Excluded
settings-library-exclude-intro = Files and folders the library leaves out of every source above. A name like *.tmp matches anywhere, and a path like Live/** starts at the top of each folder. Case doesn't matter, and a matching folder is skipped whole. The files themselves are left alone
settings-library-exclude-invalid = Can't read that pattern: { $reason }
settings-library-exclude-none = Nothing excluded
settings-library-exclude-nudge = Patterns changed: the watcher follows right away. Tracks already in the library stay until you hit Rescan up in the Sources header
settings-library-exclude-placeholder = *.tmp or Live/**
settings-library-folder-col-albums = Albums
settings-library-folder-col-size = Size
settings-library-folder-col-tracks = Tracks
settings-library-folders-intro = Folders and servers the library is read from; removing one drops its tracks from the catalog, and a folder's files are left alone
settings-library-genre-separator-nudge = Separators changed: browsing follows right away. Genre lists stored by earlier scans keep their old shape until you hit Rescan up in the Sources header
settings-library-intake-again = Set Intake Again...
settings-library-intake-created = File creation date
    .description = When the file was created on this drive. Copying a file creates a new one, so a copied library gets the date of the copy. Some drives don't keep this date
settings-library-intake-created-note = Copying a file creates a new one, so a copied library gets the date of the copy as its file creation date. Some drives don't keep that date.
settings-library-intake-first = First Available
settings-library-intake-modified = Date modified
    .description = When the file was last changed
settings-library-intake-oldest = Oldest
settings-library-intake-order = Takes the first of these that has a date
settings-library-intake-rule = Intake date
    .description = Each new track gets one date, and rating or tagging its file later doesn't change it. Dates before 1970 or in the future are skipped. A change here counts for tracks added from now on
settings-library-intake-scanned = Date scanned
    .description = When rox first saw the track
settings-library-merge-case = Merge case variants
    .description = Rock and rock count as one genre, artist or album, shown in the casing most tracks use. Files keep their tags as written
settings-library-nameless-last = Sort unknown artists and albums last
    .description = In name order, tracks with no album artist go after every named one, and tracks with no album after their artist's albums. A missing genre, composer or year does the same. Off, they come first
settings-library-no-sources = No sources yet
settings-library-portal-hint = Replace /path/to with where the folder really lives.
settings-library-portal-note = That works, but it's slow for a library and rox can't watch it for changes. Give rox the folder's real location, then remove and re-add it:
settings-library-portal-title = rox reaches this folder through the file portal
settings-library-repair-tags = Repair Tags...
settings-library-section-names = Names and Tags
settings-library-section-sources = Sources
settings-library-section-stored-metadata = Stored Metadata
settings-library-section-tempo = Tempo Analysis
settings-library-source-off = Off
settings-library-source-on = On
settings-library-source-synced = Synced { $date }
settings-library-split-genres = Split genres on commas and slashes
    .description = "Dubstep, Trap" and "Drum & Bass / Neurofunk" each count as two genres. Semicolons always split. Off keeps a slashed name whole, for tags where it means one genre. Files keep their tags as written
settings-library-subsonic-add-note = Works with any server that speaks the Subsonic API
settings-library-subsonic-add-title = Add a Subsonic Server
settings-library-tempo-auto = Time New Files
    .description = Counts the beats in each file the watcher adds once the sync settles. Off, new files wait for Analyze Missing. Turning it on offers to time the files still missing first. After that it only sees new arrivals
settings-library-tempo-embed = Write to Files...
settings-library-tempo-enable = Work Out How Fast Tracks Run
    .description = Count the beats in tracks whose tags don't say, so the library can show and sort by tempo. Everything runs on this machine, the numbers go in the library database, and your files are untouched
settings-library-tempo-progress = Timing { $done } of { $total }
settings-library-tempo-progress-start = Working out what's missing
settings-library-tempo-refused = { $count ->
    [one] . One track has no beat rox could count, so Analyze Missing leaves it alone
   *[other] . { $count } tracks have no beat rox could count, so Analyze Missing leaves them alone
}
settings-library-tempo-retry = Retry Refused
settings-library-tempo-status-measured = { $total ->
    [one] The one scanned track has a tempo, { $measured } of them worked out by rox
   *[other] All { $total } scanned tracks have a tempo, { $measured } of them worked out by rox
}
settings-library-tempo-status-measured-some = { $covered } of { $total } scanned tracks have a tempo, { $measured } of them worked out by rox
settings-library-tempo-status-none = { $total ->
    [one] The one scanned track doesn't say how fast it runs. Analyze Missing works it out
   *[other] None of the { $total } scanned tracks say how fast they run. Analyze Missing works them out
}
settings-library-tempo-status-partial = { $covered } of { $total } scanned tracks have a tempo, { $measured } of them worked out by rox. Analyze Missing works through the other { $missing }
settings-library-tempo-status-tagged = { $total ->
    [one] The one scanned track has a tempo tag
   *[other] All { $total } scanned tracks have a tempo tag
}
settings-library-tempo-status-tagged-some = { $covered } of { $total } scanned tracks have a tempo tag
settings-library-unreachable-tip = rox can't reach this folder. Its tracks stay in the library but won't play until it's back.
settings-library-watch-folders = Watch folders
    .description = Fold added, edited, and deleted files into the library as they happen, without a manual rescan
settings-library-write-stored = Write What's Stored Into the Files
    .description = The save settings apply from the next write on, so anything saved before a switch to Tags is in rox alone. This writes the lyrics, gains, descriptions and tempos rox holds into the files, where other players can read them. Nothing is recalculated
settings-show-readings = Show readings
    .description = Adds the romanized reading after a name in a script this alphabet can't sound out: 秋ノ風 (Aki no kaze). The reading is the name's sort name, so a name without one, or a Latin name, shows none
settings-track-leading-zero = Leading zero on track numbers
    .description = Shows 01 where the tag says 1, everywhere a track number shows

## Settings: MCP

settings-mcp-client-config = Client Config
    .description = Paste into an MCP client's server list (Claude Code, Claude Desktop, or any other) to let it query rox about the library, what's playing, and the transport. rox has to be running; the tools run over its control socket
settings-mcp-enable = Enable MCP Server
    .description = Respond to tool calls from connected MCP clients. The proxy checks this on every call, so while it's off clients are refused with the reason; the config below can be set up either way
settings-mcp-plugins = Let MCP Clients Use Plugins
    .description = Let connected clients browse and search plugins and run the actions they declare. What a plugin answers reaches the model as it is, and an action acts on the plugin's service just as picking it from a menu would. Every action a client runs shows a toast

## Settings: ML models

settings-mlmodels-checking = Checking...
settings-mlmodels-choose-file = Choose File
settings-mlmodels-custom-description-empty = Point rox at a PANNs CNN10 checkpoint of your own, as safetensors. It's read in place and named by its hash, so a second checkpoint describes the library separately rather than reusing the first one's coordinates
settings-mlmodels-download-failed = { $label } could not be downloaded: { $reason }
settings-mlmodels-downloading = Downloading { $label }: { $done } of { $total }
settings-mlmodels-stopping = Stopping the { $label } download
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = The dictionary could not be downloaded: { $reason }
settings-dictionary-downloading = Downloading the dictionary: { $done } of { $total }
settings-dictionary-heading = Romanization
settings-dictionary-stopping = Stopping the dictionary download
settings-mlmodels-fallback-model = model
settings-mlmodels-fallback-the-model = The model
settings-mlmodels-kind-custom = Custom
settings-mlmodels-kind-recommended = Recommended
settings-mlmodels-pass-stopped = The last pass stopped: { $reason }
settings-mlmodels-weights-file = Weights File

## Settings: playback

settings-playback-continuation-continue = Continue
    .description = Carry on down the list you started from, then the rest of the library behind it. Play an album from the middle of a view and the view keeps going
settings-playback-continuation-off = Off
    .description = Nothing refills the queue; playback stops at its end
settings-playback-continuation-weighted = Weighted
    .description = Draw from the whole library, what you've never played first and what you heard recently last
settings-playback-keep-groupings = Keep Groupings Together
    .description = Tracks on an album with the same Grouping play one after another in album order, with Play Order on Random or Similar. To make a group, select the tracks, edit their tags and give them the same Grouping
settings-playback-grouping-adds = Adding Part of a Grouping
    .description = A grouping is the tracks on one album with the same Grouping tag. This is what goes in when you add some of them to the queue or a playlist and leave out the rest. Playing a track never adds others
settings-playback-keep-playing = Keep Playing
    .description = What plays when the queue runs out. What it picks joins the timeline like anything else, where you can see and remove it. With Play Order on Similar it keeps finding tracks that sound like the one you started from, whichever this is
    .keywords = continuation refill autoplay queue
settings-playback-resume-long = Resume Long Tracks
    .description = Pick a long track up where you left it: a mix, a podcast, an audiobook. One you play to the end starts from the top next time, and so does one you take back to its start
settings-playback-resume-minutes = Long Means at Least
    .description = Tracks shorter than this always start from the top
settings-playback-live-buffer = Live Buffer
    .description = How far back a station can be rewound. The connection stays up through a pause and keeps filling the buffer, so playing again picks up where you stopped instead of at the live edge. Twelve hours is the practical infinite: nothing you leave on in one sitting rolls past it.
settings-playback-live-buffer-memory = About { $low } at 128 kbps, { $high } at 320 kbps.
settings-playback-live-buffer-playing = Playing station: about { $size }.
settings-playback-live-buffer-cap = The buffer stops at { $cap } however long it's set: a tenth of this machine's memory.
settings-playback-read-ahead = Load Tracks Into Memory
    .description = Reads each track into memory as it starts, and the next one before it's due, so a slow or network folder can't make playback cut out. Uses about as much memory as two tracks.
settings-playback-read-ahead-network = For network folders
settings-playback-read-ahead-always = Always
settings-playback-read-ahead-never = Never
settings-playback-capture-album = Capture Album
    .description = What a saved song's album tag says. Blank writes none, which keeps station names out of your album views. %station% puts the station there, and a word like Radio or Singles files the songs on a shelf of their own. The station and its stream URL always go in the comment.
settings-playback-capture-buffer-title = The live buffer is shorter than most songs
settings-playback-capture-buffer-note = It's { $buffer }, and a song only gets saved if the whole of it is still in the buffer when it ends. { $default } covers nearly anything a station plays.
settings-playback-capture-album-placeholder = Leave blank
settings-playback-capture-choose = Choose Folder...
settings-playback-capture-enable = Save Songs From Streaming Sources
    .description = Writes every song a stream plays start to finish into the capture folder as it came, tagged with the station, with its cover beside it when one can be found
settings-playback-capture-caveat = Song boundaries come from the titles the station announces, and those run a few seconds off the audio, so a saved song can carry the tail of the one before it. A song longer than the live buffer is never saved, so a podcast or a mix stays on air.
settings-playback-capture-folder = Capture Folder
settings-playback-capture-library = Add to Library
    .description = Make the capture folder a library source, so saved songs show up with the rest. Off removes them from the library, not from disk.
settings-playback-capture-library-held = Already in the library through { $source }
settings-playback-capture-pattern = Capture Names
    .description = How a saved song is named under the capture folder. A / makes a folder, so the default files an evening of radio by station instead of piling it up flat. The extension follows the stream.
settings-playback-capture-pattern-date = %date% is the day the song was saved, as 2026-09-18.
settings-playback-capture-pattern-preview = Preview: { $name }
settings-playback-capture-pattern-station = %station% is what the station calls itself, and %album% says the same thing.
settings-playback-capture-pattern-source = %source% is the kind of source the stream came from, so a new kind files under a folder of its own.
settings-playback-section-capture = Capture
settings-playback-play-order = Play Order
    .description = How the tracks already queued are arranged while shuffle is on. The transport's shuffle button turns it on and off; this sets what it does once it's on. Tracks you queue yourself stay in front, in the order you queued them
settings-playback-rating-scale = Rating Scale
    .description = Stars for quick clicks, half stars for a step between, 0-10 in half steps for finer review scores
settings-playback-rating-scale-half-stars = Half Stars
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Stars
settings-playback-restore-last-session = Restore Last Session
    .description = Launch with the play queue as you left it, paused on the track that was playing and where it left off. Queued tracks outside your library folders can't be restored and drop from the order
settings-playback-section-queue = Queue
settings-playback-section-transitions = Transitions
settings-playback-section-notifications = Notifications
settings-playback-section-streaming = Streaming
settings-playback-section-files = Files
settings-playback-section-ratings = Ratings
settings-playback-section-stepping = Stepping
settings-playback-step = Step Size
    .description = How far one press of a step key moves the playhead
settings-playback-step-preview = Step Preview
    .description = How long a step plays for while paused, so you hear where it landed
settings-playback-speed = Speed
    .description = How fast the queue plays. A station always plays at normal speed
settings-playback-keep-pitch = Keep Pitch
    .description = Play faster or slower at the pitch the track was recorded at. Turned off, the pitch follows the speed, so faster sounds higher and slower sounds lower
settings-playback-pitch = Pitch
    .description = Raise or lower the pitch in semitones, up to an octave either way, without changing how fast the track plays. With Keep Pitch off, it adds to the change the speed makes
settings-playback-shuffle-random = Random
    .description = The shuffle everyone means by the word. What's coming plays in no particular order
settings-playback-shuffle-similar = Similar
    .description = Nearest first by sound: what's coming is sorted by how much it resembles the track playing when you turned it on, and sorted again on every skip. A plugin's tracks keep coming from its radio. Needs the library described on the Library page, or a plugin with a radio
settings-playback-shuffle-albums = Albums
    .description = Albums in no particular order, each one played through in its own track order. The album that's playing finishes first, and a queue that runs dry refills a whole album at a time
settings-playback-unrated-dots = Unrated Dots
    .description = Mark unfilled star slots with a faint dot instead of leaving them empty

## Settings: plugins

settings-plugins-enable = Enable Plugins
    .description = Let the plugins in the plugins folder run. Each one still has its own switch below, and runs in a sandbox unless its row says it's unconfined or not sandboxed on this system
settings-plugins-intro = A plugin is a .roxp file in the plugins folder, or a folder while you're writing one. Nothing in it runs until you switch it on, and one that changes on disk switches off until you switch it on again
settings-plugins-install = Install
settings-plugins-reveal = Reveal Folder
settings-plugins-guide = Plugin Guide
settings-plugins-empty = No plugins yet. Install one, or drop a .roxp into the plugins folder
settings-plugins-installed = Installed { $name }
settings-plugins-standing-missing = Missing
settings-plugins-standing-failed = Failed
settings-plugins-standing-changed = Changed on disk
settings-plugins-standing-stopped = Stopped after repeated crashes
settings-plugins-standing-needs = Needs { $programs }
settings-plugins-failed-title = This plugin can't run
settings-plugins-sync-failed = The last sync failed
settings-plugins-untranslated-title = Some of its translations were left out
settings-plugins-scrobble = Scrobble Plays
    .description = Send what this plugin plays to your scrobblers. Offered because the plugin asks for it
settings-plugins-favourites = Sync Favourites
    .description = A heart on a plugin's track also favourites it on the plugin's service, for plugins that offer it. Hearts from before you switch this on stay where they are and show half filled until you click them
settings-plugins-lookup = Look Up Songs With
    .description = The plugin that plays songs your library only knows by name, like listens imported from a scrobbling service. Picking one under Play From sets it too
settings-plugins-lookup-ask = Ask
settings-plugins-lyrics = Lyrics
settings-plugins-lyrics-own = Ask this plugin for its tracks' lyrics before the lyrics providers. Offered because the plugin answers them
settings-plugins-lyrics-library = Include this plugin's sheets when rox looks up lyrics for any track. Offered because the plugin answers them
settings-plugins-lyrics-both = Ask this plugin first for its own tracks, and include its sheets when rox looks up lyrics for any other. Offered because the plugin answers them
settings-plugins-metadata = Tag Lookup
    .description = Include this plugin's matches when you look up a track's tags. Offered because the plugin answers them
settings-plugins-artist = Artist Info
    .description = Ask this plugin about an artist first, and let the artist providers fill in what it leaves out. Offered because the plugin answers it
settings-plugins-domain-lyrics = lyrics
settings-plugins-domain-metadata = tag lookup
settings-plugins-domain-artist = artist info
settings-plugins-developer = Developer mode: until rox quits, a change to this plugin's folder is approved on its own and restarts it. A change to its manifest still switches it off
settings-plugins-pack = Pack into a .roxp to share
settings-plugins-packed = Packed into { $path }
settings-plugins-install-failed = Couldn't install { $file }
settings-plugins-pack-failed = Couldn't pack { $name }
settings-plugins-pack-renderer = Pack into a .roxr to share
package-wrong-file-plugin = This is a plugin. A plugin ships as a .roxp file with a plugin.json manifest.
package-wrong-file-renderer = This is a renderer. A renderer ships as a .roxr file with a renderer.json manifest.
package-wrong-folder-plugin = This is a plugin. Its folder goes in the plugins folder and holds a plugin.json manifest.
package-wrong-folder-renderer = This is a renderer. Its folder goes in the renderers folder and holds a renderer.json manifest.
package-wrong-place-plugin = This is a plugin. Its .roxp file goes in the plugins folder.
package-wrong-place-renderer = This is a renderer. Its .roxr file goes in the renderers folder.
plugin-error-unreadable = Couldn't read { $file }: { $reason }
plugin-error-not-plain = { $file } isn't a plain file
plugin-error-too-large = { $file } is larger than { $max } bytes
plugin-error-json = { $file } isn't valid JSON: { $detail }
plugin-error-not-utf8 = { $file } isn't UTF-8 text
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: "{ $id }" isn't a valid renderer id
   *[plugin] { $file }: "{ $id }" isn't a valid plugin id
}
plugin-error-api = { $file } asks for API { $api }, and this rox supports { $min } to { $max }
plugin-error-rule = The manifest breaks a rule: { $detail }
plugin-error-no-interpreter = The interpreter { $interpreter } wasn't found
plugin-error-no-build = There's no build for { $platform }
plugin-error-entry-leaves = The entry path "{ $path }" leaves the plugin folder
plugin-error-icon-leaves = The icon path "{ $path }" leaves the plugin folder
plugin-error-entry-missing = The entry file { $path } is missing
plugin-error-icon-missing = The icon { $path } is missing
plugin-error-icon-not-svg = The icon { $path } isn't an .svg file
plugin-error-icon-too-large = The icon { $path } is over { $kib } KiB
plugin-error-icon-unreadable = Couldn't read the icon { $path }: { $reason }
plugin-error-icon-embeds-image = The icon { $path } embeds an image, which an icon can't
plugin-error-action-icon = Action { $action }: { $reason }
plugin-error-package-symlink = The package is a symlink
plugin-error-folder-symlink = The folder is a symlink
plugin-error-held-folder = { $kind ->
    [renderer] The folder { $holder } already holds the renderer { $id }
   *[plugin] The folder { $holder } already holds the plugin { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } already holds the renderer { $id }
   *[plugin] { $holder } already holds the plugin { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] The folder is named { $folder } but holds the renderer { $id }
   *[plugin] The folder is named { $folder } but holds the plugin { $id }
}
plugin-error-reserved = The folder holds { $name }/, a name kept for signatures
plugin-error-hash = Couldn't read the folder to check it: { $detail }
plugin-error-not-a-package = It isn't a .roxp or .roxr file
plugin-error-not-readable = It isn't a package rox can read
plugin-error-no-manifest = The package holds no { $file }
plugin-error-not-at-top = { $file } has to sit at the top of the package, not inside { $folder }/
plugin-error-archive = Couldn't open the package: { $detail }
previews-from = Screenshots from { $name }
previews-thumb-tip = Screenshots from { $name }. Click to see them larger
previews-window-title = Screenshots: { $name }
previews-count = { $at } of { $count }
previews-previous = Previous
previews-next = Next
previews-close = Close
previews-failed = This screenshot can't be shown. The reason is in the Console window
previews-packed = Packed into { $path }, with { $count ->
    [one] one screenshot
   *[other] { $count } screenshots
} ({ $size })
previews-export-title = Export "{ $name }"
previews-export-title-unnamed = Export This Workspace
previews-export-body = A screenshot can go in the file, so whoever opens it sees the look before applying it. It shows the main window as it is now.
previews-export-capture = Export with a Screenshot
previews-export-plain = Export Without
previews-export-both = Take One in Each Theme
previews-export-caption-light = Light Caption
previews-export-caption-dark = Dark Caption
previews-export-caption-placeholder = Shown under the picture
previews-export-failed = Couldn't take a screenshot of the window
previews-exported = Exported { $name } with { $count ->
    [one] one screenshot
   *[other] { $count } screenshots
}
settings-plugins-synced = Synced Collections
settings-plugins-synced-none = Nothing synced yet. Switch sync on for a collection in the plugin's source browser
settings-plugins-sync-now = Sync Now
settings-plugins-library = In the Library
settings-plugins-library-all = All of its tracks
settings-plugins-library-saved = Added one at a time
settings-plugins-show-in-library = Show in Library
settings-plugins-card-title = Switch on "{ $name }"?
settings-plugins-card-purpose-renderer = Draws in a Renderer panel, a render target on a canvas, or the backdrop.
settings-plugins-card-listed-as = listed as "{ $label }"
settings-plugins-card-description = The author's description
package-card-from-author = From the author
settings-plugins-card-not-sandboxed = Not sandboxed: it runs with your permissions and can read and change your files, use the network, and reach your desktop and other programs.
settings-plugins-card-sandboxed = Sandboxed: it can't read your files or use the network.
settings-plugins-card-sandboxed-network = Sandboxed: it can't read your files. It can reach any computer on the network.
settings-plugins-card-sandboxed-hosts = Sandboxed: it can't read your files and reaches only the addresses listed below.
settings-plugins-card-sandboxed-folders = Sandboxed: it can't use the network and reads only the folders listed below.
settings-plugins-card-sandboxed-folders-hosts = Sandboxed: it reads only the folders and reaches only the addresses listed below.
settings-plugins-card-sandboxed-folders-network = Sandboxed: it reads only the folders listed below. It can reach any computer on the network.
settings-plugins-card-sandboxed-uses = It can use the graphics card and a cache folder of its own.
settings-plugins-card-sandboxed-uses-plugin = It can keep files in a data folder of its own.
settings-plugins-card-unconfined = Its manifest asks to run outside the sandbox.
settings-plugins-card-host = rox has no sandbox for renderers on this system.
settings-plugins-card-host-plugin = rox has no sandbox for plugins on this system.
settings-plugins-card-no-sandbox-kernel = rox can't sandbox it on this system: the kernel has no Landlock.
settings-plugins-card-no-sandbox-off = rox can't sandbox it on this system: Landlock is switched off in the kernel.
settings-plugins-card-no-sandbox-seccomp = rox can't sandbox it on this system: the kernel can't filter what a program asks of it.
settings-plugins-card-no-sandbox-failed = rox couldn't sandbox it: { $error }. Until rox quits, switching it on runs it this way.
settings-plugins-card-asks = It asks for
settings-plugins-card-ask-network = The network
settings-plugins-card-ask-network-note = Any computer, on the internet, your local network or this one. Your desktop and its session bus stay out of reach.
settings-plugins-card-ask-library = Your library's folders
settings-plugins-card-ask-folders = Your folders: { $folders }
settings-plugins-card-ask-read-note = Read only: it can't change them.
settings-plugins-card-ask-interpreter = Its interpreter, outside the system's folders
settings-plugins-card-ask-interpreter-note = To read and run: { $paths }
settings-plugins-card-gaps = This system's kernel can't stop it
settings-plugins-card-gap-signals = Sending signals to rox and your other programs
settings-plugins-card-gap-truncate = Emptying files you can change
settings-plugins-card-gets = It will have access to
settings-plugins-card-gets-loose = From rox, it also gets
settings-plugins-card-gets-signals = The music's signals and playing position
settings-plugins-card-gets-pointer = Your pointer, while it's over its picture: moves, clicks and scrolls
settings-plugins-card-gets-wanted = Signals it asks rox to make from the music
settings-plugins-card-gets-wanted-note = Measures like the bass, the level or a kick. rox offers to add the ones you don't have and adds nothing until you say so.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } signal
   *[other] { $count } signals
}
settings-plugins-card-gets-palette = The colours of your theme
settings-plugins-card-gets-palette-note = They follow the cover while song theming is on.
settings-plugins-card-gets-cover = The playing track's cover art
settings-plugins-card-gets-spectrum = The music's spectrum and the playing track's tempo
settings-plugins-card-gets-spectrum-note = How loud each frequency is, never the sound itself. The tempo comes from the track's tags or rox's own analysis.
settings-plugins-card-gets-tags = The playing track's tags
settings-plugins-card-gets-tags-note = Title, artist, album, album artist, genre, date, track and disc numbers, and length.
settings-plugins-card-adds = What it adds to rox
settings-plugins-card-adds-source = A source to browse and play
settings-plugins-card-adds-source-note = { $label }: rox browses, searches, syncs and plays it through the plugin.
settings-plugins-card-adds-scrobbles = Scrobbling what it plays
settings-plugins-card-adds-scrobbles-note = To your scrobblers, while Scrobble Plays is on for it.
settings-plugins-card-adds-lyrics = Lyrics for its tracks
settings-plugins-card-adds-lyrics-note = rox only asks for them once you switch them on.
settings-plugins-card-adds-favourites = Favourites on its service
settings-plugins-card-adds-favourites-note = A heart on one of its tracks favourites it there too, once you switch on Sync Favourites.
settings-plugins-card-adds-ratings = Ratings on its service
settings-plugins-card-adds-ratings-note = Its tracks show the rating its service holds, and a rating you give one is saved there.
settings-plugins-card-adds-plays = Plays on its service
settings-plugins-card-adds-plays-note = It's told when one of its tracks starts and when it counts as a play, while Scrobble Plays is on for it.
settings-plugins-card-adds-play-counts = Play counts from its service
settings-plugins-card-adds-play-counts-note = Its tracks show how often its service played them and when last, in place of what rox counted. History and the stats keep rox's own listens.
settings-plugins-card-adds-playlists = Playlists on its service
settings-plugins-card-adds-playlists-note-read-only = Its service's playlists show in Playlists to play. rox doesn't change them.
settings-plugins-card-adds-playlists-note = Its service's playlists show in Playlists, and these edits made in rox reach it: { $edits }
settings-plugins-card-playlists-create = making playlists
settings-plugins-card-playlists-rename = renaming
settings-plugins-card-playlists-items = changing their tracks
settings-plugins-card-playlists-delete = deleting
settings-plugins-card-adds-actions = Items in rox's menus
settings-plugins-card-adds-panels = Panels in Add Panel
settings-plugins-card-adds-panels-note = { $panels }, made from rox's own panels
settings-plugins-card-panel-runs = Commands { $panel } can run
settings-plugins-card-adds-providers = For any track in your library: { $domains }
settings-plugins-card-adds-providers-note = rox only asks once you switch each on.
settings-plugins-card-programs = Programs it uses
settings-plugins-card-program-found = Found on this computer
settings-plugins-card-program-missing = Not on this computer's PATH
settings-plugins-card-starts-as = Starts it as
settings-plugins-card-grant-signals = Music signals
settings-plugins-card-grant-pointer = Pointer
settings-plugins-card-grant-wanted = Signals it asks rox to make
settings-plugins-card-grant-palette = Theme colours
settings-plugins-card-grant-cover = Cover art
settings-plugins-card-grant-spectrum = Spectrum and tempo
settings-plugins-card-grant-tags = Track tags
settings-plugins-card-grant-network = Network
settings-plugins-card-grant-library = Library folders
settings-plugins-card-grant-folders = Your folders
settings-plugins-card-changed = Changed since you last switched it on
settings-plugins-card-unchanged = The manifest is unchanged. Files in the plugin changed.
settings-plugins-change-entry = Starts a different way
settings-plugins-switch-on = Switch On
settings-plugins-remove-title = Remove "{ $name }"?
settings-plugins-remove-body = Its tracks, synced collections and settings go, and it switches off. It stays installed and listed here.
settings-plugins-remove-body-missing = Its tracks, synced collections and settings go. It's already gone from the plugins folder, so it won't show here again.
settings-plugins-remove-tip = Remove its tracks and settings, and switch it off
settings-plugins-remove-missing-tip = Remove its tracks and settings
settings-plugins-uninstall = Uninstall
settings-plugins-uninstall-tip = Uninstall and move its files to the system trash
settings-plugins-uninstall-title = Uninstall "{ $name }"?
settings-plugins-uninstall-body = Its tracks, synced collections and settings go, and its folder moves to the system trash.
settings-plugins-uninstall-package-body = Its tracks, synced collections and settings go, and its .roxp file moves to the system trash.
settings-plugins-uninstall-data = The files it saved stay in { $path }.
settings-plugins-uninstall-failed = Its files couldn't be moved to the trash, so it's still installed
settings-plugins-renderers-intro = A renderer is a .roxr file in the renderers folder, or a folder while you're writing one. It draws in a Renderer panel, a render target or the backdrop. Nothing in it runs until you switch it on, and then only while it's on screen
settings-plugins-renderers-empty = No renderers yet. Install a .roxr, or put a renderer's folder in the renderers folder
settings-plugins-renderers-guide = Renderer Guide
settings-plugins-card-unchanged-renderer = The manifest is unchanged. Files in the renderer changed.
settings-plugins-card-sandbox-changed = What rox can enforce on this system changed since you last switched it on.
settings-plugins-card-interpreter-moved = Its interpreter is at another path than when you last switched it on.
settings-plugins-card-kind-renderer = Renderer
settings-plugins-card-kind-plugin = Plugin
settings-plugins-card-kind-plugin-roles = Plugin: { $roles }
settings-plugins-card-role-source = Source
settings-plugins-card-role-panels = Panels
settings-plugins-card-role-providers = Providers
settings-plugins-card-more = More
settings-plugins-card-less = Less
settings-plugins-card-mark-new = New
settings-plugins-card-mark-removed = Removed
settings-plugins-card-mark-changed = Changed
settings-plugins-card-why-manifest = Its manifest changed, though not in anything it asks for: its description, version or another detail.
settings-plugins-change-capability = Capability: { $name }
settings-plugins-change-program-item = Program: { $program }
settings-plugins-change-scrobble = Scrobbling what it plays
settings-plugins-change-action = Action: { $label }
settings-plugins-change-offers = Offers { $domain } for your library
settings-plugins-change-unconfined = Running outside the sandbox
settings-plugins-folder-music = Music
settings-plugins-folder-pictures = Pictures
settings-plugins-folder-videos = Videos
settings-plugins-folder-documents = Documents
settings-plugins-folder-downloads = Downloads
settings-plugins-tier-unconfined = Unconfined
settings-plugins-tier-sandboxed = Sandboxed
settings-plugins-tier-sandboxed-asks = Sandboxed, asks for { $what }
settings-plugins-tier-not-here = Not sandboxed on this system
settings-plugins-tier-asks = Asks for { $what }
settings-plugins-tier-network = the network
settings-plugins-tier-library = your library
settings-plugins-standing-sandbox-changed = Off: the sandbox changed
settings-plugins-card-ask-hosts = { $count ->
    [one] Network access to this address only
   *[other] Network access to these addresses only
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } address
   *[other] { $count } addresses
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = any address like name.{ $parent }
settings-plugins-card-host-private = a computer on your own network
settings-plugins-card-host-plain = plain HTTP, unencrypted
settings-plugins-card-gap-hosts = Reaching addresses it doesn't list: this system can't give it a network of its own
settings-plugins-card-gap-store = Reading everything in /nix/store, with the dotfiles Home Manager keeps there: rox couldn't ask Nix which programs are installed
settings-plugins-card-gaps-windows = Windows can't stop it
settings-plugins-card-gaps-system = This system can't stop it
settings-plugins-card-gap-registry-windows = Reading the registry, where Windows and your programs keep their settings
settings-plugins-card-gap-drives-windows = Reading and changing anything on a drive formatted FAT or exFAT, as many USB sticks and memory cards are
settings-plugins-card-ask-network-note-windows = Any computer on the internet or your local network. Programs on this computer and your desktop stay out of reach.
settings-plugins-card-no-sandbox-permissions-windows = rox can't sandbox it on this system: rox's data folder is on a drive that keeps no permissions, such as FAT or exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox can't sandbox it on this system: rox's data folder is on a network drive.
settings-plugins-card-ask-picked = A folder you choose in its settings
settings-plugins-card-ask-picked-note = { $fields }. Read only: it can't change the folder. Choosing another one on the Plugins page restarts it with that one.
settings-plugins-card-grant-hosts = Addresses it reaches
settings-plugins-card-grant-picked = A folder you choose
settings-plugins-card-now-sandboxed = Runs in the sandbox now. You switched it on when plugins ran with your permissions.
settings-plugins-tier-hosts = { $count ->
    [one] one address
   *[other] { $count } addresses
}
settings-plugins-tier-picked = a folder you choose
settings-plugins-card-sends-listed = What it could send there: { $what }.
settings-plugins-card-sends-any = What it could send to any computer: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = what's in your library's folders
settings-plugins-card-sends-folders = { $count ->
    [one] what's in your { $folders } folder
   *[other] what's in your { $folders } folders
}
settings-plugins-card-sends-picked = what's in the folder you choose in its settings
settings-plugins-card-sends-settings = what you enter in its settings on the Plugins page
settings-plugins-card-sends-settings-secret = what you enter in its settings on the Plugins page, passwords included
settings-plugins-card-sends-browsing = what you open, search for, play and keep in { $name }
settings-plugins-card-sends-unknown = the artist and title of songs not in your library that rox looks for in { $name }
settings-plugins-card-sends-action-params = what you fill in when you run the menu items it adds
settings-plugins-card-sends-lyrics = the artist, title, album and length of tracks rox looks up lyrics for, while its Lyrics switch is on
settings-plugins-card-sends-tags = the artist, title, album and length of tracks you look up tags for, while its Tag Lookup switch is on
settings-plugins-card-sends-artists = the artists a Biography panel shows, while its Artist Info switch is on
settings-plugins-card-sends-cover = the playing track's cover art
settings-plugins-card-sends-signals = the music's signals and playing position
settings-plugins-card-sends-spectrum = the music's spectrum and the playing track's tempo
settings-plugins-card-sends-playing-tags = the playing track's tags
settings-plugins-card-sends-palette = your theme's colours
settings-plugins-card-sends-pointer = your pointer over its picture
settings-plugins-card-sends-paths = the paths of its own folders, which can show your user name
settings-plugins-refused-title = It tried to reach addresses it isn't allowed to
settings-plugins-refused-undeclared = { $target }: its manifest doesn't list it
settings-plugins-refused-not-plain = { $target }: listed for HTTPS, asked for over plain HTTP
settings-plugins-refused-private = { $target }: it leads to a computer on your own network
settings-plugins-refused-special = { $target }: it leads to this computer or a reserved address
settings-plugins-refused-unresolved = { $target }: the name doesn't resolve
settings-plugins-picked-granted = The sandbox lets it read { $path }, and nothing beside it.
settings-plugins-picked-unset = No folder chosen, so it reads none.
settings-plugins-picked-relative = Not granted: write the folder's full path.
settings-plugins-picked-missing = Not granted: there's no folder at that path.
settings-plugins-picked-too-wide = Not granted: that's your home folder, a folder above it, or rox's own data.
settings-plugins-renderers-unsandboxed-platform = Renderers run as programs with your permissions here: rox has no sandbox for them on this system.
settings-plugins-renderers-unsandboxed-kernel = Renderers run as programs with your permissions here: rox's sandbox needs Landlock, and this kernel has none.
settings-plugins-renderers-unsandboxed-off = Renderers run as programs with your permissions here: rox's sandbox needs Landlock, and it's switched off in the kernel.
settings-plugins-renderers-unsandboxed-seccomp = Renderers run as programs with your permissions here: rox's sandbox needs the kernel to filter what a program asks of it, and this one can't.
settings-plugins-renderers-unsandboxed-failed = Renderers run as programs with your permissions until rox quits: it couldn't set up the sandbox. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Renderers run as programs with your permissions here: rox's data folder is on a drive that keeps no permissions, such as FAT or exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Renderers run as programs with your permissions here: rox's data folder is on a network drive.
settings-plugins-renderer-failed-title = This renderer can't run
settings-plugins-renderer-developer = Developer mode: until rox quits, a change to this renderer's folder is approved on its own. A change to its manifest still switches it off
settings-plugins-remove-renderer-body-missing = Its settings go. It's already gone from the renderers folder, so it won't show here again.
settings-plugins-remove-renderer-missing-tip = Remove its settings
settings-plugins-uninstall-renderer-body = Its settings and cache go, and its folder moves to the system trash. Renderer panels and render targets that use it draw nothing.
settings-plugins-uninstall-renderer-package-body = Its settings and cache go, and its .roxr file moves to the system trash. Renderer panels and render targets that use it draw nothing.

## Settings: providers

settings-providers-acoustid = AcoustID
    .description = Fingerprint the audio and ask acoustid.org which recording it is; the metadata compare's identify button finds a release for a file whose tags are too wrong to search
settings-providers-acoustid-key = AcoustID Key
settings-providers-acoustid-key-hint = Optional; this build ships its own key
settings-providers-acoustid-key-placeholder = Application key
settings-providers-artist = Last.fm
    .description = Fetch artist biographies, stats, and similar artists for the biography panel, with a portrait from Deezer; everything is kept in the data folder and reads offline afterwards
settings-providers-deezer = Deezer
    .description = Search Deezer for cover art, up to 1000 pixels
settings-providers-itunes = iTunes
    .description = Search iTunes for cover art; the cover editor's search shows matches to pick before setting
settings-providers-lastfm-art = Last.fm
    .description = Search Last.fm for cover art
settings-providers-suggest-covers = Suggest Missing Covers
    .description = With this on, rox goes online during playback: when a Cover Art panel shows a track whose album has no cover, it sends the album's artist and title to the services above and shows the closest match faded. Nothing is saved until you confirm it. Off, the panel searches only when you ask
settings-providers-lrclib = LRCLIB
    .description = Fetch missing lyrics from lrclib.net, synced sheets when it has them
settings-providers-lyrics-intro = Lyrics are looked up online only when you ask for them, unless Look Up When a Track Starts is on
settings-providers-lyrics-on-start = Look Up When a Track Starts
    .description = With this on, rox goes online during playback: each time a track without lyrics starts, it looks them up and saves a match it's sure of, even with no Lyrics panel open. Off, playing music never looks up lyrics
settings-providers-musicbrainz = MusicBrainz
    .description = Look up tags on musicbrainz.org; the metadata panel's search shows matches to confirm field by field before writing
settings-providers-save-lyrics = Save Fetched Lyrics
    .description = Where a fetched sheet goes: rox's own data folder keeping the library clean, an .lrc next to the track, or the embedded tag
settings-providers-save-lyrics-data-folder = Data Folder
settings-providers-save-lyrics-sidecar = Sidecar
settings-providers-save-lyrics-tag = Tag
settings-providers-section-artist = Artist
settings-providers-section-cover-art = Cover Art
settings-providers-section-lyrics = Lyrics
settings-providers-section-metadata = Metadata

## Settings: shader

settings-shader-backdrop-all-windows = All Windows
    .description = Shade every window's backdrop: settings, editors, dialogs, popped-out panels. Off keeps it to the workspace windows
settings-shader-backdrop-enabled = Backdrop Shader
    .description = Run a music-reactive WGSL shader over the album-art backdrop, under every panel. Part of the workspace, so it travels with the look
settings-shader-backdrop-fallback-name = Backdrop
settings-shader-backdrop-run-idle = Run While Idle
    .description = Keep drawing with nothing playing. The animation stays frozen either way
settings-shader-compile-error-title = This shader didn't compile
settings-shader-unread-title = This shader's file couldn't be read
settings-shader-eject-error-title = This shader couldn't be saved as a file
settings-shader-image-error-title = An image this shader uses couldn't be loaded
settings-shader-unapproved-title = This shader is waiting for approval
settings-shader-unapproved-note = Choose { shader-edit-here } above to read it. { workspace-dialog-approve-apply } in the editor approves it and runs it.
settings-shader-legacy-note = With nothing routed the pool fills the slots in its own order: the first signal into slot 0, the second into slot 1, and so on. The first route you add takes over the whole mapping.
settings-shader-overlay-enabled = Overlay Shader
    .description = Run a music-reactive WGSL shader over the whole window. Only shaders that leave the app usable underneath are offered
settings-shader-scene-covers-window = This shader is a scene, so it covers the window rather than drawing over it. It came from a bundle or an older config; the list above only offers shaders that leave the app usable.
settings-shader-screen-all-windows = All Windows
    .description = Shade the child windows too: settings, stats, equalizer, popped-out panels. The revert countdown stays unshaded either way
settings-shader-screen-fallback-name = Screen
settings-shader-screen-run-idle = Run While Idle
    .description = Keep drawing with nothing playing. The animation stays frozen either way. A shader that reads the mouse follows the cursor with the music stopped without this; it just stops a couple of seconds after the pointer does
settings-shader-section-backdrop = Backdrop Shader
settings-shader-section-overlay = Overlay Shader
settings-shader-signals-block = Signals
    .description = Which shared signal each of the shader's sixteen slots reads
settings-shader-slots-block = Slots
    .description = Each slot as the shader receives it; slots without a route are hand-set knobs

## Settings: sources

settings-sources-section-stations = Radio Stations
settings-sources-stations-find = Find Stations...
settings-sources-stations-import = Import Stations...
settings-sources-stations-intro = Paste a stream URL and press Enter or Add. A station with no name shows its URL
settings-sources-stations-name-placeholder = Name (optional)
settings-sources-stations-none = No stations yet
settings-sources-stations-url-placeholder = Stream URL

## Settings: storage

settings-storage-artist-images = Artist Images
    .description = Portraits, banners and biographies fetched for the artist views (artists/); cleared ones are fetched again the next time a view opens
settings-storage-backups = Backups
    .description = Copies rox makes of your settings and library before an update changes them (backup/), one folder for each release it updated from. Delete a folder once you won't go back to that release
settings-storage-catalog = Catalog
    .description = The track index scans build: a row a track with its tags, its file details and any cue spans, inside library.db
settings-storage-cover-thumbnails = Cover Thumbnails
    .description = Small covers kept after their first render (thumbs.db); cleared ones rebuild as they scroll into view
settings-storage-listening-history = Listening History
    .description = Every play the library has a record of, rox's own and whatever a Last.fm import brought in. It feeds the plays column, the stats window, the history panel, and any smart playlist that sorts on plays
settings-storage-logs = Logs
    .description = What each run writes for bug reports (logs/rox.log), rolled at a size cap so it never grows large
settings-storage-looks-layouts = Looks and Layouts
    .description = The look the app is using (workspace.json) with your saved workspaces and ejected shader files beside it. Small, and every byte of it is something you set up
settings-storage-lyrics = Lyrics
    .description = Fetched and edited sheets kept in the app's own store (lyrics/), so library folders stay clean
settings-storage-measured-tempos = Measured Tempos
    .description = The tempos rox counted from the audio, for tracks whose tags have none; the tags' own numbers aren't touched. Clearing puts those tracks back on Analyze Missing's list on the Library page, so improved beat counting can replace numbers an older pass wrote
settings-storage-model-fallback-this = This model
## The library's line on the storage page. The two counts come in already
## worded by status-count-tracks and status-count-albums, so they stay
## plural-correct without this message selecting on anything itself.
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Model Weights
    .description = The models downloaded for acoustic analysis (models/). Application > AI is where they're fetched and deleted, one row a model
settings-storage-ffmpeg = FFmpeg
    .description = The FFmpeg rox downloaded to convert files and play video covers (programs/)
settings-storage-models-empty = Models
    .description = Nothing has described the library yet. Turning on acoustic analysis on the Library page fills this in, and every model that has run gets a row here
settings-storage-music-files = Music Files
    .description = What the scanned folders hold; the files stay where they are
settings-storage-none = None
settings-storage-playlists-history = Playlists and History
    .description = Your playlists and their members, what you've played, and the library's genre notes. All of it small next to the rest of library.db
settings-storage-reclaimable = Reclaimable Space
    .description = Pages inside library.db that deletes left behind. New writes fill them again, so the file stops growing before it starts shrinking
    .keywords = vacuum compact shrink database
settings-storage-section-acoustic = Acoustic Descriptions
settings-storage-section-app-data = App Data
settings-storage-section-caches = Caches
settings-storage-section-diagnostics = Diagnostics
settings-storage-section-library = Library
settings-storage-section-tempo = Tempo
settings-storage-vectors = Vectors
    .description = What every description weighs inside library.db. On a library the analysis pass has been through this is most of the file, a couple of kilobytes a track against a few hundred bytes of tags
settings-storage-waveforms = Waveforms
    .description = Each track's peak strip, kept after its first play; cleared ones re-decode next play

## Settings: workspace

settings-workspace-apply-failed = Couldn't apply { $name }
settings-workspace-assets-add-failed = Couldn't add { $file }
settings-workspace-assets-adding = Adding...
settings-workspace-assets-font-too-large = This font is over { $size } MB, the most rox loads
settings-workspace-assets-hint = Files saved and exported with the workspace. Shaders read their images from here, and a font added here joins the font list on the Appearance page
settings-workspace-assets-kind-font = Fonts
settings-workspace-assets-kind-image = Images
settings-workspace-assets-reveal = Reveal Folder
settings-workspace-assets-too-many-fonts = This workspace already has as many fonts as rox loads
settings-workspace-assets-unknown-kind = A workspace can hold images and fonts (TTF, OTF) here. An SVG goes in the Icons section, in place of a built-in icon
settings-workspace-icons-doesnt-parse = { $file } doesn't read as an SVG
settings-workspace-icons-embeds-image = { $file } embeds an image, and an icon can't hold one
settings-workspace-icons-edit = Edit Icons
settings-workspace-icons-filter = Filter icons
settings-workspace-icons-hint = Draw any built-in icon from an SVG of your own. Saving or exporting the workspace includes it
settings-workspace-icons-none = No icons match
settings-workspace-icons-none-replaced = No icons replaced
settings-workspace-icons-not-replaceable = { $name } isn't an icon a workspace can replace
settings-workspace-icons-not-svg = { $file } isn't an .svg file
settings-workspace-icons-off = Workspace Icons is off in Appearance. Outside this page, rox draws the built-in icons
settings-workspace-icons-replace = Replace
settings-workspace-icons-replaced = Replaced
settings-workspace-icons-reset = Reset
settings-workspace-icons-too-large = { $file } is over { $kib } KiB
settings-workspace-icons-unreadable = Couldn't read { $file }: { $reason }
settings-workspace-icons-unsaved = Couldn't keep { $file }: { $reason }
settings-workspace-card-author = Author
settings-workspace-card-author-placeholder = Who made it
settings-workspace-card-created = Created { $date }
settings-workspace-card-created-updated = Created { $created }, updated { $updated }
settings-workspace-card-description = Description
settings-workspace-card-description-placeholder = What the look is going for
settings-workspace-card-empty = This workspace has no card
settings-workspace-card-forked = Forked from { $name }
settings-workspace-card-forked-by = Forked from { $name } by { $author }
settings-workspace-card-hint = The card is stored in the file, so whoever you share this look with sees it
settings-workspace-card-license = License
settings-workspace-card-license-placeholder = The terms you share it under
settings-workspace-card-save = Save Card
settings-workspace-card-updated = Updated { $date }
settings-workspace-card-version = Version
settings-workspace-card-version-placeholder = Your own version, whatever you count in
settings-workspace-card-website = Website
settings-workspace-card-website-placeholder = Where it lives
settings-workspace-composition-closed = The workspace window is closed
settings-workspace-composition-hint = Hover a row to outline it in the window.
composition-window-title = Composition
icons-window-title = Icons
composition-convert-title = Convert to Canvas
composition-convert-body = Puts this window's layout on a canvas, as one grid or with each tab group an item of its own, to move, resize and layer among images, text, shaders and render targets. The panels look the same until you start arranging.
composition-convert-undo = There's no undo. To keep this layout as it is, save it first: Workspace, then Save Layout.
composition-convert-button = Convert...
composition-convert-done = This window is a canvas already, and its items are arranged in design mode.
composition-convert-empty = This window has no panels yet, so there's nothing to convert.
settings-workspace-empty = No workspaces yet
settings-workspace-global-presets-empty = No global presets yet
settings-workspace-global-presets-hint = Panel presets saved as Global. Every workspace lists them, and their shaders travel inside them
settings-workspace-heavy = Unpacks to { $size } MB, larger than most looks
settings-workspace-hint = A workspace is a whole look: layouts, palette, appearance. Applying one replaces all three
settings-workspace-import-failed = Couldn't import { $file }
settings-workspace-layout-name-placeholder = Layout name
settings-workspace-layouts-empty = No layouts yet
settings-workspace-layouts-hint = Primary and mini are the two the menubar's mini-player button swaps between. A layout with Window Size on puts the window back to the size it was left at
settings-workspace-name-placeholder = Workspace name
settings-workspace-panel-preset-unknown-kind = Unknown panel
settings-workspace-panel-presets-empty = No panel presets yet
settings-workspace-panel-presets-hint-after = in any panel menu. They belong to this workspace only; another workspace won't have them.
settings-workspace-panel-presets-hint-before = One configured panel each, saved from a panel's own menu and added back from
settings-workspace-role-mini = Mini
settings-workspace-role-primary = Primary
settings-workspace-role-size = Window Size
settings-workspace-section-assets = Assets
settings-workspace-section-composition = Composition
settings-workspace-section-global-presets = Global Presets
settings-workspace-section-icons = Icons
settings-workspace-section-layouts = Layouts
settings-workspace-section-panel-presets = Panel Presets
settings-workspace-section-workspaces = Workspaces
settings-workspace-tree-empty-slot = Empty slot
settings-workspace-tree-split = { $axis ->
        [rows] Rows
       *[columns] Columns
    }
settings-workspace-tree-split-placed = { $place ->
        [top] Top
        [middle] Middle
        [bottom] Bottom
        [left] Left
        [right] Right
        [row] Row { $n }
       *[column] Column { $n }
    }: { $axis ->
        [rows] rows
       *[columns] columns
    }
settings-workspace-tree-tabs = Tabs
settings-workspace-tree-tabs-showing = Tabs, showing { $name }
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared

settings-acoustic-analysis-heading = Acoustic Analysis
settings-analyze-nothing-scanned = Nothing scanned to analyze yet
settings-common-active = Active
settings-common-add = Add
settings-common-analyze-missing = Analyze Missing
settings-common-built-in = Built-in
settings-common-cancel = Cancel
settings-common-clear = Clear
settings-common-copy = Copy
settings-common-database = Database
settings-common-delete = Delete
settings-common-done = Done
settings-common-download = Download
settings-common-program-folders = Program Folders
    .description = Folders searched for programs before PATH, separated like PATH. Add Homebrew's folder here if programs you installed with it show as missing
settings-common-remove = Remove
settings-common-rescan = Rescan
settings-common-reveal = Reveal
settings-common-show-card = Show its card
settings-common-stop = Stop
settings-common-stopping = Stopping...
settings-common-tags = Tags
settings-common-tracks-count = { $count ->
    [one] { $count } track
   *[other] { $count } tracks
}
settings-common-use = Use
settings-confirm-apply-body = This replaces your layouts, palette, and appearance with the workspace's.
settings-confirm-apply-imported-body = It's saved to your workspaces. Applying it now replaces your layouts, palette, and appearance with the workspace's.
settings-confirm-clear = Clear
settings-confirm-clear-embeddings-body = The descriptions go and the space comes back. Having them again means running the analysis pass over every track in the library.
settings-confirm-clear-embeddings-title = Clear what "{ $model }" described?
settings-confirm-clear-measured-bpm-body = Every tempo rox worked out goes back to unmeasured; numbers from your files' own tags stay. Having them again means running the tempo pass over each of those tracks.
settings-confirm-clear-measured-bpm-title = Clear the measured tempos?
settings-confirm-intake = Set Again
settings-confirm-intake-body = The Intake dates your library has are replaced, and they can't be brought back. Modified dates may have changed since a track was added, so a file you rated or tagged later can get a later date.
settings-confirm-intake-title = Set Intake again for every track?
settings-confirm-overwrite-workspace-body = This replaces the saved workspace with the current state.
settings-confirm-overwrite-workspace-title = Overwrite workspace "{ $name }"?
settings-confirm-remove-subsonic-body = Its login is forgotten and its tracks leave the library. Having them back means connecting and syncing again; switching it off keeps them instead.
settings-confirm-remove-subsonic-title = Remove "{ $name }"?
settings-library-remove-folder-body = The folder and its tracks leave the library, and the files stay on disk.
settings-confirm-delete-workspace-body = This deletes the saved workspace and leaves the current look as it is.
settings-confirm-delete-layout-body = This deletes the saved layout and leaves every window as it is.
settings-confirm-delete-panel-preset-body = This deletes the saved preset and leaves every panel as it is.
settings-confirm-delete-asset-body = The file leaves the workspace, and anything that uses it loses it.
settings-dictionary-delete-body = This deletes the { $size } download and keeps what it already romanized.
settings-ffmpeg-delete-body = This deletes the { $size } download. Converting files and playing video covers need another FFmpeg after that.
settings-mlmodels-delete-body = This deletes the { $size } download and keeps the vectors it already built.
settings-sidebar-data-folder = Data Folder
settings-sidebar-settings-file = Settings File

## Menubar

menu-about = About
menu-analyze-tempo = Analyze Tempo...
menu-application = Application
menu-apply-layout = Apply Layout to This Window
menu-apply-workspace = Apply Workspace
menu-build-acoustic = Build Acoustic Vectors...
menu-chat = IRC
menu-close = Close
menu-composition = Composition
menu-console = Console
menu-design-mode = Design Mode
menu-discord = Discord
menu-empty-window = Empty Window
menu-equalizer = Equalizer
menu-exit = Exit
menu-fill-sort-names = Fill Sort Names...
menu-help = Help
menu-pick-color = Pick a Color
menu-romanize-library = Romanize Library...
menu-download-lyrics = Download Missing Lyrics...
menu-find-duplicates = Find Duplicates...
menu-go-to-time = Go to Time...
menu-tag-genres = Tag Genres...
menu-health = Library Health
menu-power-search = Power Search
menu-quick-play = Search
menu-command-palette = Command Palette
menu-hide-menubar = Hide Menubar
menu-show-menubar = Show Menubar
menu-import-workspace = Import Workspace...
menu-export-workspace = Export Workspace...
menu-browse-workspaces = Browse Workspaces...
menu-restore-earlier-layout = Restore Earlier Layout
menu-earlier-layout = { $when } ({ $ago })
menu-library = Library
menu-measure-replaygain = Measure ReplayGain...
menu-new-ellipsis = New...
menu-new-window = New Window
menu-new-window-from-layout = New Window from Layout
menu-new-window-from-panel = New Window from Panel
menu-no-layouts = No layouts
menu-no-presets = No presets
menu-no-workspaces = No workspaces
menu-os-decorations = OS Decorations
menu-overlay-shader = Overlay Shader
menu-panel-built-in = Built-in
menu-panel-new = New...
menu-panel-no-layouts = No layouts
menu-panel-no-presets = No presets
menu-panel-no-workspaces = No workspaces
menu-panel-title = Menu
menu-panels = Panels
menu-panels-presets = Presets
menu-pause = Pause
menu-playback = Playback
menu-remain-in-tray = Remain in Tray
menu-report-issue = Report Issue
menu-rescan-library = Rescan Library
menu-save-layout = Save Layout
menu-save-workspace = Save Workspace
menu-section-analyze = Analyze
menu-section-app = App
menu-section-interface = Interface
menu-section-layouts = Layouts
menu-section-maintain = Maintain
menu-section-listening = Listening
menu-section-session = Session
menu-section-support = Support
menu-section-track = Track
menu-section-sleep = Sleep
menu-section-tuning = Tuning
menu-section-built-in-panels = Built-in Panels
menu-section-add-on-panels = Add-on Panels
menu-section-saved = Saved
menu-settings = Settings
menu-signals = Signals
menu-song-theming = Song Theming
menu-stats = Stats
menu-recap = Timelines
menu-tasks = Tasks
menu-update-available = Update Available
menu-welcome = Welcome
menu-window = Window
menu-workspace = Workspace
menu-workspace-builtin-tag = Built-in

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Show { $what }
native-menu-hide = Hide { $what }
native-menu-turn-on = Turn On { $what }
native-menu-turn-off = Turn Off { $what }
native-menu-about = About { $what }
native-menu-check-updates = Check for Updates...
native-menu-show-all = Show All

## Workspaces

workspace-apply-body = This replaces the whole look: layouts, palette, appearance.
workspace-apply-imported-body = It's saved to your workspaces. Applying it now replaces the whole look: layouts, palette, appearance.
workspace-apply-updated-versions = Version { $from } to { $to }
workspace-apply-updated-version = Now version { $to }
workspace-apply-updated-body = The update is saved over your copy from Add-ons. Applying it now replaces the whole look: layouts, palette, appearance. Restore Previous Look brings back the one you have now.
workspace-applied-title = Applied "{ $name }"
workspace-restored-title = Restored "{ $name }"
workspace-applied-body = The look it replaced is kept until the next apply.
workspace-restore-previous = Restore Previous Look
workspace-restore-earlier-failed = Couldn't restore that layout
workspace-refreshed-title = Updated { $name } to this version
workspace-refreshed-added = Added { $names }.
workspace-refreshed-replaced = Updated { $names }.
workspace-refreshed-removed = Removed { $names }.
workspace-refreshed-undo = Undo
workspace-refreshed-undo-failed = Couldn't undo the update
workspace-refreshed-part-colours = colours
workspace-refreshed-part-appearance = appearance
workspace-refreshed-part-files = files
workspace-refreshed-part-icons = icons
workspace-refreshed-part-signals = signals
workspace-refreshed-part-backdrop-shader = backdrop shader
workspace-refreshed-part-backdrop-renderer = backdrop renderer
workspace-refreshed-part-main-layout = main layout
workspace-refreshed-part-mini-layout = mini layout
workspace-refreshed-part-screen-shader = screen shader
settings-workspace-from-addons = From Add-ons
settings-workspace-update-available = Update Available
settings-workspace-previous = The last apply replaced { $name }. It's kept until the next one.
settings-workspace-previous-unnamed = The last apply replaced an unnamed look. It's kept until the next one.
workspace-apply-screen-shader-named = Applies the { $name } overlay shader over the whole window.
workspace-apply-screen-shader-plain = Applies an overlay shader over the whole window.
workspace-apply-icons = { $count ->
    [one] Replaces one built-in icon
   *[other] Replaces { $count } built-in icons
}
workspace-apply-shader-count = { $count ->
    [one] Includes { $count } shader: { $names }
   *[other] Includes { $count } shaders: { $names }
}
workspace-apply-shaders-approve-body = Approving lets them run on this machine. Without them it looks plainer. They stay saved in the workspace either way.
workspace-apply-shaders-plain-body = This workspace uses shaders for part of its look. Without them it looks plainer. They stay saved in the workspace either way.
workspace-byline-author = by { $author }
workspace-byline-version = version { $version }
workspace-context-add-panel = Add Panel
workspace-dialog-apply = Apply
workspace-dialog-apply-title = Apply "{ $name }"?
workspace-dialog-approve-apply = Approve and Apply
workspace-dialog-cancel = Cancel
workspace-dialog-close = Close
workspace-dialog-close-title = Close "{ $name }"?
workspace-dialog-convert-title = Convert this layout to a canvas?
workspace-dialog-convert-one = As One Grid
workspace-dialog-convert-one-body = As One Grid keeps the layout as it is, dividers and all, in one grid you move and resize as a whole.
workspace-dialog-convert-each = Each Group as an Item
workspace-dialog-convert-each-body = Each Group as an Item makes every tab group a grid of its own, where it is now, to move, resize and layer on its own. The dividers between groups go, so resizing one no longer moves its neighbours.
workspace-dialog-convert-body = Either way the panels look the same until you arrange them. There's no undo, so save the layout first if you want it back.
workspace-convert-already = This window is a canvas already.
workspace-convert-empty = There's nothing to convert: this window has no panels yet.
workspace-export-body = These details go in the file, so whoever opens it sees them. A saved workspace keeps them too.
workspace-export-body-once = These details go in the file, so whoever opens it sees them.
workspace-export-fork = Export as a Fork
    .description = Starts with its own details and credits the original. Turn it off to keep the original's name and details.
workspace-export-unnamed = A fork needs a name of its own.
workspace-export-name = Name
workspace-dialog-export = Export
workspace-dialog-layout-name-placeholder = Layout name
workspace-dialog-not-now = Not Now
workspace-dialog-overwrite = Overwrite
workspace-dialog-overwrite-title = Overwrite "{ $name }"?
workspace-dialog-delete-title = Delete "{ $name }"?
workspace-dialog-remove-title = Remove "{ $name }"?
workspace-dialog-save = Save
workspace-dialog-save-layout-title = Save Layout
workspace-dialog-save-workspace-title = Save Workspace
workspace-dialog-with-shaders = With Shaders
workspace-dialog-without-shaders = Without Shaders
workspace-dialog-workspace-name-placeholder = Workspace name
workspace-drop-add-queue = Add to queue
workspace-drop-play-now = Play now
workspace-hint-or = or
workspace-hint-then = then
workspace-import = Import
workspace-launcher-hint = Add your first panel to start building, or choose a preset under Workspace > Apply Workspace
workspace-launcher-need-help = Need help?
workspace-launcher-open-welcome = Open the welcome window
workspace-launcher-title = An empty window
workspaces-window-title = Browse Workspaces
workspaces-window-heading = Browse workspaces
workspaces-window-lead = Pick one to apply it. Workspace > Restore Earlier Layout brings back what you had.
workspaces-window-count = { $count ->
    [one] { $count } workspace
   *[other] { $count } workspaces
}
workspaces-window-shelf-all = All
workspaces-window-shelf-built-in = Built-in
workspaces-window-shelf-saved = Saved
workspaces-window-find-placeholder = Search workspaces
workspaces-window-none = No workspaces match
workspaces-window-tag-live = In use
workspaces-window-export = Export
workspaces-window-delete = Delete
workspaces-window-delete-ask = Delete { $name }?
workspaces-window-get-more = Get More
workspace-layout-apply-body = This replaces this window's current layout.
workspace-layout-overwrite-body = This replaces the saved layout with the current one.
workspace-layout-preset-restore-failed = This window's layout preset couldn't be restored, so it starts empty.
workspace-layout-restore-failed = The saved layout couldn't be restored, so this window starts empty.
workspace-mini-tip-back = Back to the full layout
workspace-mini-tip-shrink = Shrink to the mini player
workspace-overwrite-body = This replaces the saved workspace with the current look.
workspace-panel-locked-close-body = This panel is pinned in place. Closing it takes it out of the layout.
workspace-trash-title = { $count ->
    [one] Move 1 file to the trash?
   *[other] Move { $count } files to the trash?
}
workspace-trash-body = Trashed files leave the library and their folders, and stay in the system trash until it's emptied.
workspace-dialog-trash = Move to Trash
workspace-trash-done = { $count ->
    [one] Moved 1 file to the trash
   *[other] Moved { $count } files to the trash
}
workspace-trash-failed = { $failed } of { $count } couldn't be moved to the trash
workspace-trash-not-files = Only tracks that are a file of their own can go to the trash
workspace-save-current = Save Current
workspace-screen-shader-hint-before = Turn it off any time with
workspace-workspace-restore-failed = The workspace's layout couldn't be restored, so this window starts empty.

## Tasks window

tasks-acoustic-all-described = { $count ->
    [one] The one scanned track is described by { $label }
   *[other] All { $count } scanned tracks are described by { $label }
}
tasks-acoustic-off = Describing how tracks sound is switched off in Settings, under Library
tasks-acoustic-partial = { $label } describes { $embedded } of { $total } scanned tracks
tasks-analyzing = Analyzing { $progress }
tasks-bake-writing = Writing tags...
tasks-chip-count = { $count } tasks
tasks-convert-starting = Starting ffmpeg...
tasks-converting = Converting { $progress }
tasks-count-of-total = { $done } of { $total }
tasks-embedding = Embedding { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } at { $workers }
tasks-import-failed = The last import failed: { $error }
tasks-import-reading = Reading the loved list...
tasks-import-unmatched = { $count } had no match in this library
tasks-importing = Importing { $progress }
tasks-job-acoustic = Acoustic Analysis
tasks-job-convert = Convert Audio
tasks-job-loved-import = Last.fm Loved Tracks
tasks-job-plays-import = Last.fm Play Counts
tasks-job-replaygain = ReplayGain
tasks-job-scan = Library Scan
tasks-job-tempo = Tempo Analysis
tasks-last-pass-stopped = The last pass stopped: { $reason }
tasks-last-run-finished = Last run finished, { $count } done
tasks-last-run-stopped = Last run stopped after { $count }
tasks-library-busy = The library is busy
tasks-library-scanning = The library is scanning
tasks-measuring = Measuring { $progress }
tasks-model-downloading = A model is still downloading
tasks-no-library-window = No library window is open, so these can't be started from here
tasks-nothing-to-measure = Nothing scanned to measure yet
tasks-nothing-to-analyze = Nothing scanned to analyze yet
tasks-rg-all-gain = { $count ->
    [one] The one track has a gain to play at
   *[other] All { $count } tracks have a gain to play at
}
tasks-rg-partial = { $missing } of { $total } tracks have no gain
tasks-scan-folder-count = { $count ->
    [one] { $count } folder
   *[other] { $count } folders
}
tasks-scan-last-scanned = { $folders }, last scanned { $ago } ago
tasks-scan-never-scanned = { $folders }, never scanned
tasks-scan-no-folders = No folders added yet. Add one in Settings, under Library
tasks-start-analyze-missing = Analyze Missing
tasks-start-measure-missing = Measure Missing
tasks-start-rescan = Rescan
tasks-stop = Stop
tasks-stopping = Stopping...
tasks-tempo-all = { $count ->
    [one] The one track has a tempo
   *[other] All { $count } tracks have a tempo
}
tasks-tempo-counted = { $count ->
    [one] The one track has a tempo
   *[other] { $count } tracks have a tempo
}
tasks-tempo-off = Working out how fast tracks run is switched off in Settings, under Library
tasks-tempo-partial = { $missing } of { $total } tracks have no tempo
tasks-tempo-refused = { $count ->
    [one] One track has no beat rox could count
   *[other] { $count } tracks have no beat rox could count
}
tasks-timing = Timing { $progress }
tasks-filling = Filling { $progress }
tasks-job-sortnames = Sort Names
tasks-sortnames-all = { $count ->
    [one] The one artist has a sort name
   *[other] All { $count } artists have a sort name
}
tasks-sortnames-non-latin = , { $count } of them not in Latin letters, { $estimate }
tasks-sortnames-nothing = Nothing scanned to look up yet
tasks-sortnames-partial = { $missing } of { $total } artists have no sort name
tasks-start-fill-missing = Fill Missing
tasks-job-romanize = Romanize
tasks-reading-takes = , reading them takes { $estimate }
tasks-romanize-all = { $count ->
    [one] The one title, album or artist has a sort name
   *[other] All { $count } titles, albums and artists have a sort name
}
tasks-romanize-nothing = Nothing scanned to read yet
tasks-romanize-partial = { $missing } of { $total } titles, albums and artists have no sort name
tasks-romanizing = Reading { $progress }
tasks-romanize-skipped = { $count } were skipped for want of the Japanese dictionary
tasks-romanize-skipping = { $kanji } of them are kanji and need the Japanese dictionary from Settings > Library
tasks-start-romanize = Romanize
tasks-tip = Open library tasks
tasks-window-title = rox - Tasks
tasks-working-out-missing = Working out what's missing

## Stats window

stats-artist-chip = Artist: { $artist }
stats-artist-clear = Back to everything
stats-artists-aside = click one to scope the page
stats-bars-daily = Daily bars, click one to open it
stats-bars-days = { $days }-day bars, click one to open them
stats-bars-hourly = Hourly bars, the closest view
stats-bars-hours = { $hours }-hour bars, click one to open its day
stats-bars-weekly = Weekly bars, click one to open it
stats-bucket-days = { $from } to { $to }
stats-bucket-hours = { $date }, { $from } to { $to }
stats-bucket-listens = { $count ->
    [one] { $count } listen ({ $date })
   *[other] { $count } listens ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = & { $rest }
stats-change-against = { $period ->
    [week] against the week before
    [month] against the 30 days before
    [year] against the year before
    [day] against the day before
   *[days] against the { $days } days before
}
stats-change-none = { $period ->
    [week] nothing the week before
    [month] nothing in the 30 days before
    [year] nothing the year before
    [day] nothing the day before
   *[days] nothing in the { $days } days before
}
stats-chart-end-day = Midnight
stats-chart-start-all = First listen
stats-chart-start-month = 30 days ago
stats-chart-start-week = 7 days ago
stats-chart-start-year = A year ago
stats-click-opens = Click Opens Stats
stats-click-section = Click
stats-count-menu = Count
    .description = Which trailing window the number counts listens over; the hover list always shows them all
stats-empty-all = No listens yet
stats-empty-range = No listens in this range
stats-empty-repeats = No song played more than once in this range
stats-headline-artist = { $artist }, { $range }
stats-library-aside = what you own and don't play
stats-library-held = { $tracks } tracks, { $size } in memory
stats-library-never = never played
stats-library-never-play = Shuffle them
stats-library-once = played once
stats-library-once-play = Give them a second go
stats-library-played = { $count ->
    [one] { $played } of { $tracks } track played at least once
   *[other] { $played } of { $tracks } tracks played at least once
}
stats-library-quiet = { $count ->
    [one] album not heard in a year
   *[other] albums not heard in a year
}
stats-library-quiet-play = Play one
stats-measure-plays = Plays
stats-measure-time = Time
stats-now = Now
stats-open = Open Stats
stats-open-on-click = Open Stats on Click
    .description = Click the widget to open the stats window, the full listening record
stats-play-these-tracks = Play these tracks
stats-play-this-track = Play this track
stats-plays-count = { $count ->
    [one] { $count } play
   *[other] { $count } plays
}
stats-range-all = All Time
stats-range-all-short = All
stats-range-day-short = Day
stats-range-month = This Month
stats-range-month-short = Month
stats-range-span = { $from } to { $to }
stats-range-today = Today
stats-range-week = This Week
stats-range-week-short = Week
stats-range-year = This Year
stats-range-year-short = Year
stats-rank-new = new
stats-readout-section = Readout
stats-section-albums-by = Top Albums by { $artist }
stats-section-alongside = Heard Alongside
stats-section-genres-of = Top Genres for { $artist }
stats-section-last-listens = Last Listens
stats-section-library = Your Library
stats-section-listens = Listens
stats-section-listens-over-time = Listens Over Time
stats-section-recent-listens = Recent Listens
stats-section-time = Time Listened
stats-section-time-over-time = Listening Over Time
stats-section-top-albums = Top Albums
stats-section-top-artists = Top Artists
stats-section-top-genres = Top Genres
stats-section-top-playlists = Top Playlists
stats-section-top-stations = Top Stations
stats-section-top-tracks = Top Tracks
stats-section-tracks-by = Top Tracks by { $artist }
stats-show-change = Show the Change
    .description = Add a chip for how the window compares with the one before it, up or down; All Time has nothing behind it
stats-show-number = Show the Number
    .description = Draw the count beside the icon; off leaves a bare icon with the counts on hover
stats-since = since { $date }
stats-station-no-songs = No song titles heard in this range
stats-title = Stats Widget
stats-tooltip-listens = Listens
stats-unknown-row = Not in your library; play it from the History panel
stats-window-title = rox - Stats

## Timelines: a calendar year of listening on one page

recap-all-headline = Since { $year } you listened for { $time }
recap-all-rows = One Line a Year
recap-all-rows-sub = click a year to open it
recap-all-years = All Years
recap-arrivals = Arrivals
recap-arrivals-sub = albums in the order they showed up
recap-breadth = Breadth
recap-breadth-albums = Albums
recap-breadth-artists = Artists
recap-breadth-before = { $count } in { $year }
recap-breadth-mark = The mark is where { $year } stood
recap-breadth-songs = Songs
recap-breadth-sub = how much different music
recap-card-day = Longest Day
recap-card-hour = Busiest Hour
recap-card-measured = Measured vs Estimated
recap-card-month = Busiest Month
recap-card-new = Heard for the First Time
recap-card-weekday = Busiest Weekday
recap-click-play = Click to play
recap-clock = Listening Clock
recap-clock-usual = Usually { $hour }
recap-colours = Genre Colours
recap-colours-shift = Shift
recap-colours-spectrum = Spectrum
recap-colours-tonal = Tonal
recap-copy = Copy Image
recap-day-headline = On { $day } you listened for { $time }
recap-day-longest = The longest day of { $year }
recap-days = Day by Day
recap-days-hint = Click a day to open it
recap-days-sub = each day in the colour of who it went to
recap-decade = { $year }s
recap-decade-unknown = Unknown
recap-decades = Music by Decade
recap-decades-sub = when what you heard was released
recap-empty = Nothing has been heard yet
recap-eras = Eras
recap-eras-sub = who the year belonged to, and when
recap-estimated = { $time } counted at each track's length
recap-genres = Genres Through the Year
recap-genres-hint = Click a month to open it
recap-genres-sub = what the months were made of
recap-habit-concentration = Concentration
recap-habit-concentration-means = Time on your top ten artists
recap-habit-consistency = Consistency
recap-habit-consistency-means = Days with any listening
recap-habit-discovery = Discovery
recap-habit-discovery-means = Time on songs new to you
recap-habit-replay = Replay
recap-habit-replay-means = Plays that were repeats
recap-habit-variance = Variance
recap-habit-variance-means = How uneven the days were
recap-habits = Fingerprint
recap-habits-hint = Consistency: days with any listening. Discovery: time on songs new to you. Variance: how uneven the days were. Concentration: time on your top ten artists. Replay: plays that were repeats.
recap-headline = In { $year } you listened for { $time }
recap-hours = Hour by Hour
recap-image-failed = Couldn't make the image: { $error }
recap-lifelines = Lifelines
recap-lifelines-sub = first heard, last heard, and the peak
recap-measured = { $time } timed as it played
recap-moment-arrival = { $songs ->
    [one] { $artist } arrives: { $songs } song in one day, never heard before
   *[other] { $artist } arrives: { $songs } songs in one day, none heard before
}
recap-moment-first = First listen of the year, and it was { $title } by { $artist }
recap-moment-longest = The longest day: { $time }
recap-moment-return = { $months ->
    [one] { $artist } comes back after { $months } month away
   *[other] { $artist } comes back after { $months } months away
}
recap-moment-return-years = { $years ->
    [one] { $artist } comes back after { $years } year away
   *[other] { $artist } comes back after { $years } years away
}
recap-moment-whole = { $times ->
    [one] { $album } played start to finish
   *[other] { $album } played start to finish { $times } times
}
recap-moments = Moments
recap-moments-sub = dated, and each one replays
recap-month-busiest = The busiest month of { $year }
recap-month-headline = In { $month } you listened for { $time }
recap-month-of-year = { $month } { $year }
recap-month-share = { $share } of { $year }
recap-new-artists = { $count ->
    [one] { $count } new artist
   *[other] { $count } new artists
}
recap-new-songs = { $count ->
    [one] { $count } new song
   *[other] { $count } new songs
}
recap-open = Timelines
recap-replay = Replay
recap-replay-day = Replay the Day
recap-replay-nothing = Nothing from then is in the library to play
recap-replay-week = Replay the Week
recap-ridges = One line per week, January at the back and December in front, Monday to Sunday from left to right, rising with the hours you listened
recap-ridges-hint = Point at a line to see what you heard that week, and click to open it
recap-ridges-rows = One row per week, January at the top and December at the bottom, Monday to Sunday from left to right, inked heavier the more you listened
recap-ridges-rows-hint = Point at a row to see what you heard that week, and click to open it
recap-save = Save Image
recap-sittings-hint = Each block is a sitting, and a click replays from there
recap-style = Style
recap-style-plate = Plate
recap-style-poster = Poster
recap-style-print = Print
recap-style-vector = Vector
recap-style-wire = Wire
recap-taste = How Your Taste Moved
recap-taste-hint = Every year is drawn to the same height, so a quiet year still shows what it was made of
recap-taste-sub = each year's time by genre, as a share of that year
recap-thats = That's { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Your usual year
recap-weeks = Week by Week
recap-window-title = rox - Timelines
recap-week = { $from } to { $to }
recap-week-busiest = The busiest week of { $year }
recap-week-click = Click to open this week
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, mostly { $artist }
recap-week-days-sub = each hour inked heavier the more you listened
recap-week-headline = That week you listened for { $time }
recap-week-most = Most heard this week
recap-week-nothing = Nothing from this week is in the library to play
recap-week-quiet = Nothing heard
recap-week-song = { $title } by { $artist }
recap-year-label = Year
stats-export-range = Export Listening: { $range }
stats-export-artist = Only { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Couldn't export the listening

## Greeting panel and the stats widget's cards

greeting-afternoon = Good afternoon
greeting-afternoon-from = Afternoon From
    .description = The hour the afternoon greeting starts
greeting-evening = Good evening
greeting-evening-from = Evening From
    .description = The hour the evening greeting starts
greeting-hours-section = Hours
greeting-morning = Good morning
greeting-morning-from = Morning From
    .description = The hour on this computer's clock the morning greeting starts
greeting-night = Still up?
greeting-night-from = Night From
    .description = The hour the night greeting starts. Two greetings set to one hour leave the earlier one out
greeting-show-totals = Show Library Totals
    .description = A line under the greeting with the library's tracks, albums, artists and total time
greeting-text-section = Text
greeting-text-size = Text Size
greeting-title = Greeting
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Card Icons
    .description = An icon beside each card's label
stats-card-none = None yet
stats-card-plays = Plays
stats-card-top-album = Top Album
stats-card-top-artist = Top Artist
stats-cards-section = Cards
stats-layout = Layout
    .description = Compact puts the icon and the count on one line; Cards draws each stat as a card, in a row that wraps
stats-layout-cards = Cards
stats-layout-compact = Compact

## Clearing the listening record: the confirm the stats window and the
## storage page both raise, and the count their rows read out.

listens-clear-body = { $imported } of { $total } listens came from a Last.fm import: dated where the account knew when, spread down the years where only a play count survived. Clearing those keeps the plays rox watched happen; clearing everything leaves the library with no record at all.
listens-clear-body-plain = { $listens }, none of them from an import: rox watched every one of them happen. Clearing leaves the library with no record at all.
listens-clear-button = Clear History
listens-clear-everything = Clear Everything
listens-clear-imported = Clear Imported
listens-clear-title = Clear the listening history?
listens-count = { $count ->
    [one] { $count } listen
   *[other] { $count } listens
}

## Library health window

health-caption-art = { $albums } of { $total }, { $tracks }
health-caption-duplicates = { $groups } over { $tracks }
health-caption-formats = { $unwritable } of { $total }
health-caption-gaps = { $albums } of { $total }
health-caption-missing = { $missing } missing of { $total }
health-caption-sort = Album artists { $album_artists }, albums { $albums }, titles { $titles }
health-caption-split = { $tagged } tagged, { $measured } measured, { $missing } missing
health-caption-split-refused = { $tagged } tagged, { $measured } measured, { $missing } missing, { $refused } no beat
health-checks-menu = Counted Tags
    .description = Which of the five core tags the readout counts; the hover list always shows them all
health-click-opens = Click Opens Library Health
health-click-section = Click
health-complete = Nothing missing
health-count-groups = { $count ->
    [one] { $count } group
   *[other] { $count } groups
}
health-desc-acoustic = Tracks with no acoustic fingerprint, so nothing similar-sounding can be found for them.
health-desc-art = Albums with no cover, either embedded in the files or sitting beside them as an image.
health-desc-duplicates = Groups of tracks that share an artist and a title and run about the same length.
health-desc-gaps = Albums whose track numbers skip a number, or where a track carries no number at all.
health-desc-genre = Tracks whose files carry no genre.
health-desc-rating = Tracks you haven't rated yet.
health-desc-replaygain = Tracks with no loudness measurement, so they play louder or quieter than the rest.
health-desc-sort-names = How many names carry a sort name, the spelling that decides where they file alphabetically.
health-desc-tempo = Tracks with no tempo, which is what sorting and matching by BPM read.
health-desc-writable = Tracks in formats rox can read but can't write tags back into. A rare fragmented MP4 layout refuses a write too, and those aren't counted here.
health-desc-year = Tracks with no release year.
health-drill = Show These
health-fix-analyze = Analyze Missing
health-fix-duplicates = Open Duplicates
health-fix-genres = Tag Genres
health-fix-measure = Measure Missing
health-fix-fill = Fill Missing
health-measuring-art = Probing album art, { $done } of { $total }
health-measuring-duplicates = Matching duplicates
health-measuring-formats = Reading file formats
health-measuring-gaps = Checking track numbers
health-open = Open Library Health
health-open-on-click = Open Library Health on Click
    .description = Click the widget to open the library health window, where the coverage is broken down
health-overview-complete = { $complete } of { $total } fully tagged
health-overview-missing = { $missing } missing
health-readout-section = Readout
health-running = Running
health-section-audio = Audio
health-section-files = Files and Structure
health-section-overview = Overview
health-section-tags = Tagging
health-show-percent = Show the Percentage
    .description = Draw the coverage beside the icon; off leaves a bare icon with the counts on hover
health-tile-acoustic = Acoustic Vectors
health-tile-album = Album
health-tile-art = Album Art
health-tile-artist = Artist
health-tile-duplicates = Duplicates
health-tile-gaps = Album Gaps
health-tile-genre = Genre
health-tile-rating = Rating
health-tile-replaygain = ReplayGain
health-tile-sort-names = Sort Names
health-tile-tempo = Tempo
health-tile-writable = Unsupported
health-tile-year = Year
health-tile-title = Title
health-tooltip-missing = Missing tags
health-waiting = Waiting
health-widget-title = Health Widget
health-window-title = rox - Library Health

## Power search window

power-search-open = Open in Power Search
power-search-hide-column = Hide Column
power-search-save = Save As
search-seed-caption = { $source }: { $count }
search-window-title = rox - Power Search

## About window

about-back = Back
about-check-failed = Couldn't reach GitHub
about-check-for-updates = Check for Updates
about-checking = Checking...
about-download = Download
about-downloading = Downloading... { $percent }%
about-get-it = Get It
about-license-lead = rox is free software under the GNU AGPLv3. The source is on
about-major-backup = Copies of the files it changes stay in the backup/{ $current } folder inside your data folder.
about-major-candidate = This is a release candidate.
about-major-confirm = Download and Install
about-major-converts = v{ $version } converts your settings, workspaces and library to a new format that rox v{ $major } can't read.
about-major-elsewhere = v{ $version } is a new major version. It installs from the last release of rox v{ $major }.
about-major-update = Update to v{ $version }
about-notice-lead = You should have received a copy of the license with this program. If not, see
about-release-notes = Release Notes
about-restart-now = Restart Now
about-third-party = Third-Party Licenses
about-up-to-date = You're on the latest version
about-update-failed = The update failed: { $error }
about-version-available = Version { $version } is available
about-version-ready = Version { $version } is ready
about-window-title = rox - About

## FFmpeg setup window

ffmpeg-setup-open = Set Up FFmpeg...
ffmpeg-setup-title = Set Up FFmpeg
ffmpeg-setup-about = rox uses FFmpeg to convert files and play video covers.
ffmpeg-setup-missing = It isn't installed on this computer.
ffmpeg-setup-set-path = The FFmpeg set in Settings doesn't run: { $path }. Downloading one clears that setting.
ffmpeg-setup-label-download = Download
ffmpeg-setup-label-from = From
ffmpeg-setup-label-license = License
ffmpeg-setup-label-folder = Saved in
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } on disk)
ffmpeg-setup-from-imageio = { $host }, packaged by the imageio project
ffmpeg-setup-from-riedl = { $host }, built by Martin Riedl
ffmpeg-setup-license = GPL version 3 or later
ffmpeg-setup-choose = Choose a File...
ffmpeg-setup-testing = Checking that the file runs
ffmpeg-setup-downloading = Downloading FFmpeg: { $done } of { $total }
ffmpeg-setup-wrong-file = The downloaded file isn't the one rox expects, so it was deleted. Nothing was installed.
ffmpeg-setup-wont-run = FFmpeg was downloaded but doesn't run on this system, so it was deleted.
ffmpeg-setup-failed = FFmpeg could not be downloaded: { $reason }
ffmpeg-setup-no-build = There's no FFmpeg download for this system. Install FFmpeg yourself, or choose its file.
ffmpeg-setup-ready = FFmpeg is ready.

## Licenses window

licenses-none-match = Nothing matches the search.
licenses-repository = Repository
licenses-search = Search by name or license
licenses-source = Source
licenses-unnamed = No license named
licenses-window-title = rox - Licenses

## Launch failures
launch-window-failed = rox couldn't open its window: { $reason }. Check that rox was started inside a desktop session.
launch-no-display = rox has no display to open a window on: neither WAYLAND_DISPLAY nor DISPLAY is set. Start rox from inside a desktop session.
launch-no-wayland = rox couldn't reach the Wayland compositor at { $socket }. Check that the desktop session is running and that WAYLAND_DISPLAY names its socket.
launch-no-wayland-x11 = DISPLAY is set too: unset WAYLAND_DISPLAY to start rox on X11 instead.
launch-no-x11 = rox couldn't connect to the X11 display { $display }: { $reason }. Check that the X server is running and that this user may connect to it.
launch-no-gpu = rox couldn't start the graphics driver: { $reason }. Check that a Vulkan driver for this GPU is installed.
launch-not-answering = rox is already running on this data folder but didn't answer within 5 seconds. If its window has stopped responding, close it or end the process, then start rox again.
launch-not-answering-pid = Its process id is { $pid }.
launch-consent-title = Convert this data for rox v2?
launch-consent = v{ $version } last used this data folder.
launch-consent-copies = First, rox copies the v{ $version } files to the backup/{ $version } folder inside the data folder.
launch-consent-changes = Then it converts your settings, workspaces and library to a new format that rox v1 can't read.
launch-consent-convert = Convert
launch-consent-no-window = rox needs a window to ask this. Nothing was changed.
launch-refused-older-title = This data needs v{ $version } first
launch-refused-older = rox v2 opens data saved by v{ $version }. This data folder was last used by an older version. Update to v{ $version }, open it once, then start rox v2 again. None of your data was changed.
launch-refused-older-files = rox v2 opens data saved by v{ $version }. Some files in this data folder are from an older version. Open it with v{ $version } once, then start rox v2 again. None of your data was changed.
launch-refused-older-stamped = rox v2 opens data saved by v{ $version }. This data folder was last used by v{ $found }. Update to v{ $version }, open it once, then start rox v2 again. None of your data was changed.
launch-refused-newer-title = This data is from a newer rox
launch-refused-newer = A newer version of rox saved this data folder. Update rox to open it. None of your data was changed.
launch-refused-backup-title = rox couldn't back up your data
launch-refused-backup = Before rox v2 changes anything, it copies the files v{ $version } left into backup/{ $version } in the data folder. That copy failed: { $reason }. None of your data was changed.
launch-refused-stamp-title = rox v2 couldn't take over this data folder
launch-refused-stamp = rox v2 copied your v{ $version } files to the backup/{ $version } folder, then couldn't write its own marker into the data folder. That write failed: { $reason }. Nothing was converted. Check that the folder can be written to and start rox v2 again.
launch-refused-running-title = Quit the older rox first
launch-refused-running = An older rox is running on this data folder. Quit it, then start rox v2. None of your data was changed.
launch-refused-folder = Data folder: { $folder }
launch-open-folder = Open Folder
launch-refused-get = Get v{ $version }
launch-refused-get-latest = Get the latest rox
launch-refused-quit = Quit

## Welcome window

welcome-add-folder = Add Folder
welcome-and = and
welcome-back = Back
welcome-card-menubar-title = Menubar
welcome-card-music-title = Music
welcome-card-panels-title = Panels
welcome-card-playback-title = Playback
welcome-card-rearranging-title = Rearranging
welcome-card-settings-title = Settings
welcome-close = Close
welcome-design-mode-note = Design Mode lets you add and move them. Turn it on with the button at the left end of the menubar.
welcome-done = Done
welcome-drop-note = Drop it on a panel's edge to split there, on the middle to share a tab group, or outside the window to make it its own window.
welcome-key-left-click = Left Click
welcome-key-middle-mouse = Middle Mouse
welcome-layout-note = Save an arrangement as a layout; a workspace bundles layouts and palette into one shareable look.
welcome-menu-add = Add to App Menu
welcome-menu-failed = Couldn't add the menu entry
welcome-menu-not-now = Not Now
welcome-menu-note = An AppImage doesn't register itself. This adds a launcher entry and the audio file associations; nothing outside your home folder changes.
welcome-menu-title = Add rox to your app menu?
welcome-menubar-after = twice to leave it up.
welcome-menubar-before = With the menubar hidden, hold
welcome-menubar-mid = to float it back over the dock, or tap
welcome-music-note = rox scans it into the library and the files stay where they are. More folders go in settings under library.
welcome-next = Next
welcome-or = or
welcome-panels-note = Every surface is a panel.
welcome-pick-color-after = and click anything to change its color.
welcome-pick-color-before = While it's on, hold
welcome-playback-after = seek.
welcome-playback-before = toggles playback;
welcome-quickplay-after = and it plays.
welcome-quickplay-before = opens search: type a track, hit
welcome-rearrange-after = anywhere in a panel to move it.
welcome-rearrange-before = Drag a tab, or hold
welcome-settings-hint-after = opens settings: the palette, transparency, and behavior.
welcome-shelf-caption = Picking one replaces the main window's look and closes the tour. This window is here any time under Help > Welcome.
welcome-stage-lead-quick-start = Pick a workspace and the main window switches to it: layouts, palette, the whole look.
welcome-stage-lead-welcome = Foobar if it was made in 20XX.
welcome-stage-title-quick-start = Quick Start
welcome-stage-title-welcome = Welcome to rox
welcome-step-hint-after = , or the buttons below.
welcome-step-hint-before = Step through it with
welcome-tile-by = by { $author }
welcome-tour-intro = A quick tour of where music comes in and where the look is set. It ends at the shelf of shipped workspaces, one click each.
welcome-window-title = rox - Welcome

## Console window

console-clear = Clear
console-copy = Copy
console-empty-filtered = Nothing at these levels
console-empty-none = Nothing logged yet
console-export = Export
console-export-all = Everything
console-export-minutes = { $minutes ->
    [one] Last minute
   *[other] Last { $minutes } minutes
}
console-filter-error = Error
console-filter-info = Info
console-filter-warn = Warn
console-follow = Follow
console-line-count = { $count ->
    [one] { $count } line
   *[other] { $count } lines
}
console-open-button = Open Console
console-reveal = Reveal
console-window-title = rox - Console

## Signals window

signals-intro = A signal turns the music into a number between 0 and 1 that can move things on screen. Pick what to follow:
signals-no-library = No library window is open, so these show no audio. Edits still save.
signals-use = To use a signal, right-click a value in the canvas inspector, or add a route in a shader panel's settings. Changing a signal here changes everything that follows it.
signals-window-title = rox - Signals

## Equaliser

eq-analyzer-bars = Bars
eq-analyzer-off = No analyzer
eq-analyzer-wave = Wave
eq-band-badge = Band Badge
    .description = Show how many bands are off flat, on a badge over the icon
eq-band-label = Band { $number }
eq-click-nothing = Nothing
eq-click-open = Open
eq-click-section = Click
    .description = What a click does: open the equalizer window, or flip the whole curve on and off in place
eq-click-toggle = Toggle
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Search headphone or IEM (e.g. HD 600, AirPods, Zero)...
autoeq-search = Search AutoEq
autoeq-searching = Searching AutoEq...
autoeq-loading = Loading AutoEq database
autoeq-none = No headphone profiles match "{ $text }"
autoeq-failed = AutoEq error: { $reason }
autoeq-apply = Apply
autoeq-applied = Applied
autoeq-import-file = Import preset file
autoeq-save = Save
autoeq-saved = Saved
autoeq-saved-info = Saved as "{ $name }"
autoeq-save-failed = Could not write the preset file
autoeq-applied-info = Applied: { $name } ({ $source })
autoeq-applied-info-preamp = Applied: { $name } ({ $source }), preamp { $db } dB
autoeq-imported-info = Imported: { $name }
autoeq-imported-info-preamp = Imported: { $name }, preamp { $db } dB
autoeq-read-failed = Could not open the file: { $reason }
autoeq-parse-failed = Could not read the profile: { $reason }
autoeq-import-untitled = Custom
eq-convolver-spatial = Spatial
eq-convolver-profile-label = Profile
eq-convolver-no-file = No IR loaded (Built-in Crossfeed)
eq-convolver-load = Load IR...
eq-convolver-clear = Clear
eq-convolver-mode-label = Mode
eq-convolver-mode-virtual-stereo = Virtual Stereo
eq-convolver-mode-surround-71 = Surround 7.1
eq-convolver-wet-label = Wet Mix
eq-convolver-width-label = Width
eq-convolver-crossfeed-label = Crossfeed
eq-convolver-gain-label = Gain
eq-convolver-speakers-title = Speaker Levels
eq-convolver-reset = Reset
eq-convolver-fl = Front L
eq-convolver-fr = Front R
eq-convolver-fc = Center
eq-convolver-sl = Side L
eq-convolver-sr = Side R
eq-convolver-bl = Rear L
eq-convolver-br = Rear R
eq-convolver-layout-hesuvi = HeSuVi 14-ch HRIR
eq-convolver-layout-true-stereo = True Stereo (4-ch)
eq-convolver-layout-stereo = Stereo (2-ch)
eq-convolver-layout-mono = Mono (1-ch)
eq-convolver-layout-generic = Multi-channel IR
eq-convolver-error-load = Could not load impulse response: { $reason }
eq-flatten = Flatten
eq-freq-label = Freq
eq-gain-label = Gain
eq-heading = Equalizer
eq-help-text = Drag a band to move it, scroll over one to widen or narrow it. The processing runs ahead of the buffer that feeds the sound card, so a move takes about 120 ms to reach the speakers while this window is open.
eq-hint-off = Click to turn it off
eq-hint-on = Click to turn it on
eq-hint-open = Click to open the equalizer
eq-open = Open Equalizer
eq-preset-export = Export
eq-preset-export-default = Equalizer
eq-preset-name = Preset name
eq-preset-save = Save Preset
eq-presets = Presets
eq-preset-delete-body = This deletes the preset and leaves the curve you hear as it is.
eq-preset-overwrite-body = This replaces the saved preset with the curve you hear now.
eq-readout-curve = Curve
eq-readout-icon = Icon
eq-readout-section = Readout
    .description = The icon, the response curve as a sparkline, or both. The curve needs about fifty pixels of width to be readable
eq-reset-bands = Reset Bands
eq-shape-active = { $count ->
    [one] { $count } band off flat, peak { $peak } dB
   *[other] { $count } bands off flat, peak { $peak } dB
}
eq-shape-flat = Flat, every band at 0 dB
eq-spatial-on = Spatial on
eq-status-off = Equalizer off
eq-status-on = Equalizer on
eq-title = EQ Widget
eq-widget-section = Widget
eq-width-label = Width
eq-window-title = rox - Equalizer

## Keymap

keymap-close-window = Close Window
    .description = Close whichever window is in front. Bound everywhere, popped-out panels included
keymap-decrease-font-size = Decrease Text Size
    .description = Step the app-wide text size down
keymap-focus-search = Focus Query
    .description = Put the cursor in the library search box
keymap-go-to-time = Go to Time
    .description = Type a timestamp and jump to it
keymap-step-backward = Step Back
    .description = Nudge the playhead back by the step size
keymap-step-forward = Step Forward
    .description = Nudge the playhead forward by the step size
keymap-group-browsing = Browsing
keymap-group-editing = Editing
keymap-group-library = Library
keymap-group-playback = Playback
keymap-group-view = View
keymap-group-windows = Windows
keymap-increase-font-size = Increase Text Size
    .description = Step the app-wide text size up
keymap-key-backspace = Backspace
keymap-key-delete = Delete
keymap-key-down = Down
keymap-key-end = End
keymap-key-esc = Esc
keymap-key-home = Home
keymap-key-insert = Insert
keymap-key-left = Left
keymap-key-page-down = Page Down
keymap-key-page-up = Page Up
keymap-key-right = Right
keymap-key-space = Space
keymap-key-tab = Tab
keymap-key-up = Up
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Shift
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = New Window
    .description = Open another workspace window on the saved layout
keymap-next-track = Next Track
    .description = Skip to the next track in the queue
keymap-open-about = About
    .description = Show the version and credits
keymap-report-issue = Report an Issue
    .description = Open the issue form on the project's tracker
keymap-open-chat = IRC
    .description = Open the project's IRC channel
keymap-open-discord = Discord
    .description = Open the project's Discord server
keymap-open-console = Console
    .description = Open the log console
keymap-open-equalizer = Equalizer
    .description = Open the equalizer window
keymap-open-preset-picker = Backdrop Presets
    .description = Open the Milkdrop preset picker over the backdrop
keymap-open-quick-play = Search
    .description = Raise the search-and-play prompt over the window
keymap-open-command-palette = Command Palette
    .description = Find a command by name and run it
keymap-open-settings = Open Settings
    .description = Open this window
keymap-open-panel-settings = Panel Settings
    .description = Open the settings window for the focused panel
keymap-open-health = Library Health
    .description = Open the library health window, where the tag coverage and the structural gaps are counted
keymap-open-power-search = Power Search
    .description = Open a search window over its own query, so a search here leaves the workspace alone
keymap-open-stats = Open Statistics
    .description = Open the listening statistics window
keymap-open-recap = Open Timelines
    .description = Open Timelines on the year the stats window shows, or the latest year with listening
keymap-export-listens = Export Listening
    .description = Save every listen in the stats window's range as CSV or JSON
keymap-open-tasks = Tasks
    .description = Show what rox is working on in the background
keymap-open-welcome = Welcome
    .description = Reopen the welcome window
keymap-play-random = Play Random
    .description = Draw a track at random from the library and play it
keymap-play-similar = Play Similar
    .description = Draw a track that sounds like the one playing. Needs the library described first
keymap-previous-track = Previous Track
    .description = Go back to the previous track
keymap-hide-app = Hide rox
    .description = Hide every rox window, as in any Mac app. A click on the Dock icon brings them back
keymap-hide-others = Hide Others
    .description = Hide every other app, as in any Mac app. Show All in the rox menu brings them back
keymap-quit = Quit
    .description = Leave rox. Bound everywhere, since there's no window it shouldn't work from
keymap-reset-font-size = Reset Text Size
    .description = Snap the text size back to stock
keymap-seek-backward = Seek Backward
    .description = Step back through the playing track
keymap-seek-forward = Seek Forward
    .description = Step forward through the playing track
keymap-stamp-line = Stamp Lyric Line
    .description = Write the playing position onto the lyric line being edited
keymap-stamp-word = Stamp Lyric Word
    .description = Write the playing position before the next word of the lyric line being edited
keymap-playlist-cut = Cut Playlist or Folder
    .description = Mark the playlist or folder the cursor is on in the Playlists panel, to paste into a folder
keymap-playlist-paste = Paste into Folder
    .description = Move the playlist or folder you cut into the folder the cursor is on or in
keymap-ab-repeat = A-B Repeat
    .description = Mark A, then B, then clear
keymap-ab-clear = Clear A-B Section
    .description = Drop the A-B section and any half-marked step with it
keymap-bookmark = Add Bookmark
    .description = Drop a bookmark at the playing position
keymap-bookmark-named = Add Named Bookmark
    .description = Drop a bookmark at the playing position and name it
keymap-prev-bookmark = Previous Bookmark
    .description = Jump back to the bookmark before the playhead
keymap-next-bookmark = Next Bookmark
    .description = Jump ahead to the next bookmark
keymap-cue = Add Marker
    .description = Drop a session marker at the playing position. Markers last until rox closes
keymap-cue-prev = Previous Marker
    .description = Jump back to the marker before the playhead
keymap-cue-next = Next Marker
    .description = Jump ahead to the next marker
keymap-cue-clear = Clear Markers
    .description = Take every session marker off the playing track
keymap-stop-playback = Stop
    .description = Stop playback and release the track
keymap-toggle-playback = Play / Pause
    .description = Start the current track, or pause it where it is
keymap-toggle-post-shader = Toggle Overlay Shader
    .description = Turn the screen shader off and on. Bound everywhere, since a shader can bury the controls you would otherwise use to turn it off
keymap-toggle-zoom = Zoom Panel Group
    .description = Fill the dock with the last-clicked panel group, or back out of it
keymap-type-ahead-next = Next Type-Ahead Match
    .description = Step to the next row matching what you typed
keymap-type-ahead-prev = Previous Type-Ahead Match
    .description = Step back to the previous match of what you typed
keymap-next-tab = Next Tab
    .description = Show the next tab in the focused panel group
keymap-prev-tab = Previous Tab
    .description = Show the previous tab in the focused panel group
keymap-toggle-mute = Mute
    .description = Silence the output without losing the level. Press again to bring it back
keymap-toggle-shuffle = Toggle Shuffle
    .description = Turn shuffle on or off for the queue
keymap-cycle-shuffle-mode = Cycle Shuffle Order
    .description = Step the order shuffle sorts by: random, nearest by sound, or album by album
keymap-cycle-loop = Cycle Loop
    .description = Step loop from off to all to one and back around
keymap-toggle-stop-after = Stop After
    .description = Let the playing track finish, then pause. Press again to disarm
keymap-toggle-continuation = Toggle Continuation
    .description = Turn continuation off, or back on in whatever strategy it was last using
keymap-sleep-off = Cancel Sleep Timer
    .description = Cancel a running sleep timer, leaving playback alone
keymap-clear-queue = Clear Queue
    .description = Empty the up-next queue. The playing track and the context around it stay
keymap-toggle-favourite = Toggle Favourite
    .description = Favourite the playing track, or take the mark back off it
keymap-rename-track = Rename Track
    .description = Edit the title of the track last picked in any list
keymap-trash-selection = Move Selection to Trash
    .description = Ask to move the files of the tracks last picked in any list to the system trash
keymap-edit-tags = Edit Tags
    .description = Open the tag editor on the tracks last picked in any list
keymap-play-next = Play Next
    .description = Queue the tracks last picked in any list right after the playing one
keymap-add-to-queue = Add to Queue
    .description = Queue the tracks last picked in any list behind the ones already waiting
keymap-jump-to-playing = Jump to Playing
    .description = Scroll to the playing track. The focused panel jumps if it can, otherwise every panel in the window does
keymap-jump-to-playing-in = Jump to Playing in { $name }
keymap-pick-order = Pick Sort Order
    .description = Open the focused panel's list of sort orders
keymap-volume-up = Volume Up
    .description = Raise the volume one notch
keymap-volume-down = Volume Down
    .description = Lower the volume one notch
keymap-toggle-crossfade = Toggle Crossfade
    .description = Turn the crossfade off, or back on at the last length it ran at
keymap-toggle-keep-groupings = Toggle Keep Groupings Together
    .description = Turn keeping tracks with the same Grouping together in shuffle on or off
keymap-toggle-crossfade-albums = Toggle Crossfade Within Albums
    .description = Flip whether the fade takes album-contiguous track boundaries too
keymap-toggle-speed = Toggle Speed
    .description = Go back to normal speed, or to the last speed that was set
keymap-speed-up = Speed Up
    .description = Play one step faster, up to double speed
keymap-speed-down = Speed Down
    .description = Play one step slower, down to half speed
keymap-set-speed = Play at Speed
    .description = Play at one set speed
keymap-set-speed-to = Play at { $speed }
keymap-toggle-keep-pitch = Toggle Keep Pitch
    .description = Flip whether a changed speed leaves the pitch where it was
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Nightcore
    .description = Play at 1.25x with Keep Pitch off and no pitch shift, so the music runs faster and higher
keymap-daycore = Daycore
    .description = Play at 0.85x with Keep Pitch off and no pitch shift, so the music runs slower and deeper
keymap-normal-speed = Normal Speed
    .description = Play at 1x with no pitch shift, with Keep Pitch left as it is
keymap-pitch-up = Pitch Up
    .description = Raise the pitch one semitone, up to an octave
keymap-pitch-down = Pitch Down
    .description = Lower the pitch one semitone, down to an octave
keymap-reset-pitch = Reset Pitch
    .description = Play at the pitch the speed gives, with no shift
keymap-set-pitch = Set Pitch
    .description = Shift the pitch by a set number of semitones
keymap-set-volume = Set Volume
    .description = Set the volume to a quarter, a half, three quarters, full or silent
keymap-eq-preset = Equalizer Preset
    .description = Put a saved preset on the equalizer and turn it on
keymap-output-device = Output Device
    .description = Pick what the sound plays through
keymap-play-playlist = Play Playlist
    .description = Play a playlist picked by name
keymap-play-genre = Play Genre
    .description = Play all of a genre, as Search does
keymap-restart-track = Restart Track
    .description = Play the current track from its beginning
keymap-shuffle-by = Shuffle By
    .description = Turn shuffle on in an order you pick: random, similar or albums
keymap-sleep-timer = Sleep Timer
    .description = Stop playback once the time you pick is up
keymap-undo-queue = Undo Queue Change
    .description = Take back the last change to the queue
keymap-edit-playing-tags = Edit Playing Track's Tags
    .description = Open the tag editor on the track that's playing
keymap-rate-playing = Rate Playing Track
    .description = Give the track that's playing its stars, or take them away
keymap-add-playing-to-playlist = Add Playing Track to a Playlist
    .description = Put the track that's playing at the end of a playlist
keymap-copy-playing = Copy Playing Track's Artist and Title
    .description = Copy the artist and title of the track that's playing
keymap-reveal-playing = Show Playing Track in Folder
    .description = Show the file of the track that's playing in the file browser
keymap-show-playing-album = Show Playing Track's Album
    .description = Open the page of the album that's playing
keymap-show-playing-artist = Show Playing Track's Artist
    .description = Open the page of the artist that's playing
keymap-open-settings-page = Go to a Settings Page
    .description = Open the settings on a page you pick
keymap-open-workspace = Open a Workspace
    .description = Apply a workspace picked by name. It asks before it replaces the one you have
keymap-set-theme = Theme
    .description = Switch to light, to dark, or to what the system uses
commands-choose = Choose one
commands-minutes = { $minutes } min
commands-no-rating = No Rating
commands-missing-playlist = Missing playlist
commands-refused = { $command } can't use "{ $name }"
commands-nothing-playing = Nothing is playing
commands-not-in-library = The playing track isn't in the library
commands-not-a-file = The playing track has no file on this computer
commands-nothing-to-undo = There's no queue change to undo
commands-similar-not-ready = Shuffling by similar needs the library described first
commands-no-album = The playing track has no album
commands-no-artist = The playing track has no artist
commands-ai-off = That page is only there with AI features turned on
commands-gone-playlist = That playlist is gone
commands-empty-playlist = { $name } has no tracks
commands-gone-genre = No track in the library has the genre { $name }
commands-gone-preset = There's no equalizer preset named { $name }
commands-gone-device = The output device { $name } isn't connected
commands-gone-workspace = There's no workspace named { $name }
commands-stars = { $count ->
    [one] { $count } Star
   *[other] { $count } Stars
}
keymap-cycle-replaygain-mode = Cycle ReplayGain Mode
    .description = Step the levelling rule the engine reads: off, track, album
keymap-toggle-exclusive-output = Toggle Exclusive Output
    .description = Claim the output device for rox alone, or give it back. Rebuilds the running session
keymap-toggle-eq = Toggle Equalizer
    .description = Flip whether the equalizer shapes the output
keymap-flatten-eq = Flatten Equalizer
    .description = Put every equalizer band back to 0 dB
keymap-toggle-scrobbling = Toggle Scrobbling
    .description = Flip whether played tracks go to the connected scrobble services
keymap-toggle-discord = Toggle Discord Presence
    .description = Flip whether Discord shows what rox is playing
keymap-toggle-broadcast = Toggle Icecast Stream
    .description = Start or stop streaming to the Icecast server set up in settings
keymap-toggle-capture = Toggle Song Capture
    .description = Flip whether songs from streaming sources are saved to the capture folder
keymap-close-panel = Close Panel
    .description = Close the active panel in the focused panel group
keymap-reopen-closed-panel = Reopen Closed Panel
    .description = Bring back the last panel you closed, where it was; text fields, canvases, the queue and playlists keep their own undo on these keys
keymap-new-empty-window = Empty Window
    .description = Open a workspace window with nothing in it
keymap-open-signals = Signals
    .description = Open the signals window, the pool behind every panel's routes
keymap-open-composition = Composition
    .description = Open the composition window: this window's panels as arranged, and Convert to Canvas
keymap-import-workspace = Import Workspace
    .description = Pick a workspace file and add it to the collection
keymap-save-layout = Save Layout
    .description = Name and save the current panel arrangement as a layout preset
keymap-save-workspace = Save Workspace
    .description = Name and save the current look as a workspace bundle
keymap-toggle-quit-to-tray = Toggle Remain in Tray
    .description = Flip whether closing the last window keeps rox running in the tray
keymap-toggle-design-mode = Toggle Design Mode
    .description = Flip whether panels can be rearranged in place
keymap-pick-color = Pick a Color
    .description = In design mode, hold to see which color settings draw the part of a panel under the pointer. A click opens them
keymap-convert-layout-to-canvas = Convert Layout to Canvas
    .description = Turn this window's layout into a canvas, after a confirm
keymap-toggle-theme = Toggle Light / Dark
    .description = Switch to the other palette side. Bound everywhere, since every window shares the theme
keymap-toggle-resize-lock = Toggle Lock Panel Resize
    .description = Flip whether panel resizing is reserved for design mode
keymap-toggle-menubar = Toggle Hide Menubar
    .description = Show the in-window menubar, or hide it until alt is held
keymap-toggle-decorations = Toggle OS Decorations
    .description = Switch the workspace windows between the OS frame and rox's own
keymap-toggle-art-theming = Toggle Song Theming
    .description = Flip whether the playing track's art tints the palette
keymap-toggle-art-tint = Toggle Surface and Accent Theming
    .description = Flip whether song theming tints the surfaces and the accent or the whole palette
keymap-toggle-double-size = Toggle Double Size
    .description = Draws the main windows at twice the size the workspace asks for, or goes back to it
keymap-toggle-seams = Toggle Panel Seams
    .description = Show or hide the dividers between panels
keymap-toggle-readings = Toggle Reading Names
    .description = Flip whether names show their reading rather than the tagged spelling
keymap-toggle-watch-folders = Toggle Watch Folders
    .description = Fold file changes into the library as they happen, or go back to rescanning by hand
keymap-toggle-backdrop-shader = Toggle Backdrop Shader
    .description = Turn the shader over the album-art backdrop on or off
keymap-toggle-backdrop-all-windows = Toggle Backdrop in All Windows
    .description = Back the child windows with the backdrop too, or keep it to the workspace windows
keymap-toggle-milkdrop-hard-cuts = Toggle Milkdrop Hard Cuts
    .description = Let a loud beat cut straight to the next preset, or only blend between them
keymap-random-milkdrop-preset = Random Milkdrop Preset
    .description = Jump the Milkdrop backdrop to a random preset from its rotation
keymap-toggle-milkdrop-backdrop = Toggle Milkdrop Backdrop
    .description = Turn the Milkdrop visual behind the window on or off
keymap-toggle-milkdrop-lock = Toggle Milkdrop Preset Lock
    .description = Hold the current Milkdrop preset, or let it rotate again
keymap-toggle-mini = Toggle Mini Layout
    .description = Swap between the mini layout and the primary one
keymap-switch-layout = Switch Layout
    .description = Switch to a saved layout by name, or from it back to the primary layout
keymap-switch-layout-to = Switch to { $name }
keymap-view-back = Go Back
    .description = Show the view the Navigation showed before this one
keymap-view-forward = Go Forward
    .description = Show again the view Go Back left
keymap-next-view = Next View
    .description = Show the next view along the Navigation's strip, round to the first after the last
keymap-prev-view = Previous View
    .description = Show the previous view along the Navigation's strip, round to the last before the first
keymap-toggle-navigation-fold = Toggle Navigation Fold
    .description = Fold the Navigation's rail to icons, or unfold it
keymap-show-view = Show View/Tab
    .description = Show a Navigation's view, or a panel in a tab, by its name
keymap-show-view-to = Show { $name }
keymap-run-plugin-action = Run Plugin Action
    .description = Run an action one of your plugins offers, on the source or on the track that's playing
keymap-rescan-library = Rescan Library
    .description = Scan every remembered library folder again
keymap-abort-scan = Stop Scan
    .description = Stop a running library scan at the next file. What it already indexed stays
keymap-measure-replaygain = Measure ReplayGain
    .description = Raise the prompt that measures loudness for the tracks that carry none
keymap-analyze-tempo = Analyze Tempo
    .description = Raise the prompt that listens for a beat in the tracks with no BPM
keymap-build-acoustic = Build Acoustic Vectors
    .description = Raise the prompt that builds the vectors the acoustic search reads
keymap-fill-sort-names = Fill Sort Names
    .description = Raise the prompt that asks MusicBrainz for the sort names the files don't carry
keymap-romanize-library = Romanize Library
    .description = Raise the prompt that reads non-Latin titles, albums and artists into Latin letters
keymap-download-lyrics = Download Missing Lyrics
    .description = Raise the prompt that looks up lyrics for every track without them
keymap-find-duplicates = Find Duplicates
    .description = Open the duplicate finder over the library
keymap-tag-genres = Tag Genres
    .description = Open the genre tagger over the tracks with no genre

## Panel catalog

panel-catalog-album-carousel = Album Carousel
panel-catalog-artist-grid = Artist Grid
panel-catalog-biography = Biography
panel-catalog-cover-art = Cover Art
panel-catalog-drawer = Drawer
panel-catalog-eq-widget = EQ Widget
panel-catalog-filter = Filter
panel-catalog-folder-tree = Folder Tree
panel-catalog-genre-grid = Genre Grid
panel-catalog-greeting = Greeting
panel-catalog-health-widget = Health Widget
panel-catalog-group-application = Application
panel-catalog-group-arrangement = Arrangement
panel-catalog-group-catalogue = Catalogue
panel-catalog-group-controls = Controls
panel-catalog-group-details = Details
panel-catalog-group-plugins = Plugins
panel-catalog-group-renderers = Renderers
panel-catalog-group-visualizers = Visualizers
panel-catalog-group-widgets = Widgets
panel-catalog-history = History
panel-catalog-bookmarks = Bookmarks
panel-catalog-stations = Stations
panel-catalog-menu = Menu
panel-catalog-metadata = Metadata
panel-catalog-navigation = Navigation
panel-catalog-oscilloscope = Oscilloscope
panel-catalog-overlay = Overlay
panel-catalog-playlists = Playlists
panel-catalog-queue = Queue
panel-catalog-queue-widget = Queue Widget
panel-catalog-renderer = Renderer
panel-catalog-canvas = Canvas
panel-catalog-seek = Seek
panel-catalog-popover = Popover
panel-catalog-slide = Slide
panel-catalog-spectrogram = Spectrogram
panel-catalog-spectrum = Spectrum
panel-catalog-stats-widget = Stats Widget
panel-catalog-status = Status
panel-catalog-track-info = Track Info
panel-catalog-vu-meter = VU Meter
panel-catalog-waveform = Waveform
panel-catalog-window-controls = Window Controls

## Updater

updater-already-latest = already on the latest version
updater-checksum-mismatch = the download's checksum is { $digest }, not the { $expected } the release states
updater-checksum-missing-entry = { $sums } has no entry for { $name }; refusing an unverifiable download
updater-no-asset = the release has no { $name }
updater-no-checksums = the release has no { $sums }; refusing an unverifiable download
updater-no-release-build = no release build for this platform
updater-overran = the download ran past the size the release states
updater-release-changed = the latest release changed since the check; check for updates again
updater-short = the download stopped at { $done } of { $bytes } bytes
updater-size-mismatch = the server offered { $claimed } bytes, the release states { $bytes }

## Last.fm

lastfm-import-matching = Matching against the library
lastfm-import-read = Read { $count } loved tracks
lastfm-import-stopped = Stopped after { $count } loved tracks
lastfm-import-matched = , matched { $count }
lastfm-import-added = , added { $count } to favourites
lastfm-import-unknown = , { $count } not in your library
lastfm-import-plays-read = Read { $count } tracks with plays
lastfm-import-plays-stopped = Stopped after { $count } tracks
lastfm-import-plays-matched = , matched { $count }
lastfm-import-plays-updated = , added { $count } plays
lastfm-import-history = Reading scrobble history
lastfm-import-plays-counts = Reading play counts
lastfm-import-plays-writing = Writing play history
lastfm-import-plays-dated = , { $count } dated from Last.fm
lastfm-import-plays-unknown = , { $count } for songs not in your library
lastfm-import-plays-stopped-history = Stopped after { $count } scrobbles

## Tag tools

tags-editor-add-tag = Add
tags-editor-as-column = as column
tags-editor-clear-all = clear all
tags-editor-form-view = Form
tags-editor-format-unsupported-all = Tags for this format can't be read or written.
tags-editor-format-unsupported-some = Some of these files are in a format whose tags can't be read or written.
tags-editor-guess-button = Guess
tags-editor-guess-folded = { $status }, { $count } more not shown
tags-editor-guess-help = / matches the folder above, %skip% discards
tags-editor-guess-match-count = { $hits } of { $total } match
tags-editor-guess-no-match = no match
tags-editor-guess-pattern-label = Pattern
tags-editor-loading = Loading tags
tags-editor-look-up = Look Up
tags-editor-multiple-values = Multiple values
tags-editor-clear-on-save = Clear on save
tags-editor-additional-tags = Additional Tags ({ $count })
tags-editor-remove = remove
tags-editor-replace = replace
tags-editor-replace-apply = Apply
tags-editor-replace-find = Find
tags-editor-replace-help = Every match rewrites. With regex on, $1 inserts the first group. Results trim their edges.
tags-editor-replace-ignore-case = Ignore case
tags-editor-replace-match-count = { $hits } of { $total } change
tags-editor-replace-regex = Regex
tags-editor-replace-with = Replace
tags-editor-reveal = Reveal
tags-editor-save-errors = { $count } files failed; { $error }
tags-editor-saving-progress = Saving { $done }/{ $total }
tags-editor-cue-pinned = Saved. PERFORMER lines added to the cue sheet so tracks kept the artist they showed: { $count }
tags-editor-sort-names = Sort names
tags-editor-table-view = Table
tags-editor-tag-columns = Additional tags
tags-editor-tag-field-conflict = the { $field } field writes this tag
tags-editor-tag-key-placeholder = Tag name
tags-editor-tag-value-placeholder = Value
tags-editor-tags-section = Tags
tags-editor-unknown-partial = { $count } of { $total }
tags-editor-unread-count = Couldn't read tags for { $failed } of { $total } files
tags-editor-will-clear = will clear
tags-editor-will-remove = will remove
tags-editor-window-title = rox - Tag Editor

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = File
tags-field-title = Title
tags-field-title-sort = Title Sort
tags-field-artist = Artist
tags-field-artist-sort = Artist Sort
tags-field-album-artist = Album Artist
tags-field-album-artist-sort = Album Artist Sort
tags-field-album = Album
tags-field-album-sort = Album Sort
tags-field-genre = Genre
tags-field-year = Year
tags-field-original-date = Original date
tags-field-track = Track
tags-field-disc = Disc
tags-field-comment = Comment
tags-field-rating = Rating
tags-field-composer = Composer
tags-field-release-type = Release type
tags-field-label = Label
tags-field-media = Media
tags-field-release-country = Release country
tags-field-work = Work
tags-field-grouping = Grouping
tags-field-grouping-tip = Tracks on an album with the same Grouping stay together in shuffle when Keep Groupings Together is on.
tags-field-conductor = Conductor
tags-field-lyricist = Lyricist
tags-field-arranger = Arranger
tags-field-remixer = Remixer
tags-field-disc-subtitle = Disc subtitle
tags-field-movement = Movement
tags-field-movement-number = Movement number
tags-field-catalog-number = Catalogue number
tags-field-barcode = Barcode
tags-field-release-status = Release status
tags-field-asin = ASIN
tags-field-composer-sort = Composer sort
tags-field-compilation = Compilation
tags-field-mb-release-id = MusicBrainz release
tags-field-mb-release-group-id = MusicBrainz release group
tags-field-mb-artist-id = MusicBrainz artist
tags-field-mb-album-artist-id = MusicBrainz album artist
tags-field-mb-disc-id = MusicBrainz disc
tags-field-lyrics = Lyrics
tags-field-tempo = Tempo
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = pattern renders an empty folder or file name
tags-guess-no-placeholders = no placeholders
tags-guess-placeholders = Placeholders
tags-guess-skip-renders-nothing = %skip% has nothing to render
tags-guess-unclosed = unclosed %
tags-guess-unknown-placeholder = unknown placeholder %{ $name }%
tags-matcher-blocked-arm = Arm a field to apply
tags-matcher-blocked-no-match = No match to apply
tags-matcher-blocked-pick = Pick a match
tags-matcher-blocked-writing = Writing the tags
tags-matcher-identify = Identify by Sound
tags-matcher-identify-no-duration = No track length to identify with
tags-matcher-match-count = { $count ->
    [one] { $count } match
   *[other] { $count } matches
}
tags-matcher-no-matches = No matches found
tags-matcher-pick-match = Pick a match
tags-matcher-search-failed = Search failed: { $error }
tags-matcher-searching = Searching
tags-matcher-tagging = Tagging { $track }
tags-matcher-window-title = rox - Find Metadata
tags-rename-blocked-cue = cue track, no file of its own
tags-rename-blocked-duplicate = two tracks map to this name
tags-rename-blocked-occupied = a file is already there
tags-rename-blocked-outside-roots = outside every library root
tags-rename-blocked-unresolved = not in the catalog yet
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = { $count } files failed; { $error }
tags-rename-moving = Moving { $done }/{ $total }
tags-rename-nothing-to-move = Nothing to move
tags-rename-pattern-help = / makes a folder from the library root, no / renames in place, the extension follows the file
tags-rename-pattern-section = Pattern
tags-rename-preview-section = Preview
tags-rename-unchanged = unchanged
tags-rename-will-move = { $count } of { $total } will move
tags-rename-window-title = rox - Rename Files
tags-repair-affected-files = Affected Files
tags-repair-section = Repair
tags-repair-check-to-repair = Check a file to repair it
tags-repair-scanning = Scanning
tags-repair-scanning-progress = Scanning { $done }/{ $total }
tags-repair-count = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
tags-repair-count-so-far = { $count } so far
tags-repair-label-scope = Scope
tags-repair-no-affected = No affected files found.
tags-repair-no-folder = No folder to scan; add one to the library or pick one.
tags-repair-pick-folder = Pick a folder...
tags-repair-progress = Repairing { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Repair
   *[other] Repair ({ $count })
}
tags-repair-result = { $count ->
    [one] Repaired 1 file
   *[other] Repaired { $count } files
}
tags-repair-result-failed = Repaired { $count }, { $failed } failed
tags-repair-scan-first = Scan first
tags-repair-scan-hint = Scan to find files with tag damage a rewrite repairs.
tags-repair-select-all = Select all
tags-repair-select-none = Select none
tags-repair-whole-library = Whole library
tags-repair-window-title = rox - Tag Repair

tag-write-failed = The file was left untouched: { $detail }
tag-write-lyrics-wipe-failed = Couldn't wipe the lyrics: { $reason }
tag-write-rating-failed = Couldn't save the rating for { $file }: { $reason }
tag-write-refused-format = rox can't write tags into this kind of file. The file wasn't changed.
tag-write-refused-fragmented-mp4 = rox can't write tags into a fragmented MP4 that uses absolute offsets. The file wasn't changed.
tag-write-refused-mp3-frame = This MP3 has a compressed, encrypted or grouped { $frame } frame that rox can't write back unchanged. The file wasn't changed.
tag-write-refused-mp4-atom = This MP4 has a { $atom } tag that rox can't write back unchanged. The file wasn't changed.
tag-write-refused-mp4-entry = This MP4 has a tag entry rox can't read. The file wasn't changed.
tag-write-refused-old-musepack = This Musepack file is from before version 7, and rox can't write tags into it. The file wasn't changed.
tag-write-refused-opus-comment = This Opus file has a comment rox can't write back unchanged. The file wasn't changed.
tag-write-refused-opus-cover = This Opus file has a cover rox can't decode. The file wasn't changed.
tag-write-refused-opus-header = This Opus file's comment header can't be written back unchanged. The file wasn't changed.
tag-write-refused-opus-replaygain = Opus files take R128 gains, so rox doesn't write ReplayGain tags into them. The file wasn't changed.
tag-write-refused-opus-stream = This Opus file's pages are laid out in a way rox can't rewrite safely. The file wasn't changed.
tag-write-refused-tempo = rox can't write a tempo into an MP4 file. The file wasn't changed.
tag-write-refused-text-tag = rox can't write { $field } into this file. The file wasn't changed.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = This file has more than one name on disk (a hard link). Saving would split those names into separate copies, so rox left it alone. The file wasn't changed. To save it anyway, turn on Break hard links when saving in the Library settings.
settings-library-break-hard-links = Break hard links when saving
    .description = A file with more than one name on disk (a hard link) is refused when you save tags or a rating into it. With this on, the save goes through: the name you saved gets its own copy with the new tags, and every other name keeps the old file as it was
tag-write-refused-mp4-cover-kind = MP4 files store covers without saying which is which, so rox can only set the front cover in them. The file wasn't changed.
cover-editor-no-slots = rox can't write covers into every file selected here, so there's nothing to set. Covers go into MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio and Musepack files.
cover-editor-front-only = MP4 files keep only a front cover, so the other kinds are hidden while one is selected.
tag-cue-no-home = A cue sheet has no line for { $field }. Writing it into the audio file would change every track cut from it.
tag-cue-track-number = A cue track's number is its TRACK line in the sheet, and rox doesn't renumber a sheet.
tag-cue-album-wide = A cue sheet holds { $field } once for all its tracks. Select every track of the sheet and give them the same value to change it.
tag-cue-quote = { $field } holds a double quote, which a cue sheet can't store.
tag-cue-line-break = { $field } holds a line break, which a cue sheet can't store.
tag-cue-unencodable = { $field } holds { $character }, which this cue sheet's { $encoding } text can't store. Saving the sheet as UTF-8 fixes it.
tag-cue-guessed-encoding = rox can't be sure of this cue sheet's text encoding, so { $field } can only take plain ASCII characters here. Saving the sheet as UTF-8 fixes it.
tag-cue-clear-title = A cue track needs a title, so its title can't be cleared.
tag-cue-clear-inherited = This track's { $field } is the cue sheet's value for every track, so it can't be cleared on this track alone.
tag-cue-single-track = This cue sheet has one track, so the library shows the audio file's own tags for it and a change to the sheet wouldn't show.
tag-cue-utf16 = This cue sheet is saved as UTF-16, which rox doesn't write. Saving it as UTF-8 fixes it.
tag-cue-duplicate-track = This cue sheet gives two tracks the same number, so rox can't tell which lines to change.
tag-cue-sheet-changed = The cue sheet changed since the last scan. Rescan the folder and try again.
tag-cue-line-encoding = A line rox would change doesn't read back in the encoding rox found for this cue sheet. Saving the sheet as UTF-8 fixes it.
tag-cue-encoding-would-change = After this change rox could no longer tell that this cue sheet is { $encoding }, and the rest of it would read wrongly. Saving the sheet as UTF-8 fixes it.
tag-cue-cover = A cue track's cover is stored in its audio file, shared by every track cut from it. Select all of that file's tracks in the cover editor to change it.
tag-cue-unchanged = The cue sheet wasn't changed.
tag-write-failed-missing = The file isn't there any more, so nothing was written.
tag-write-failed-not-a-file = This is a folder, not a music file, so nothing was written.
tag-write-failed-unreadable = rox couldn't read this file's tags, so it didn't write any. The file wasn't changed: { $detail }
tag-write-failed-read-only = The file is read-only, so rox left it alone. Make it writable and save again.
tag-write-failed-folder-read-only = rox can't create files in this file's folder, and it saves through a copy there. The file wasn't changed.
tag-write-failed-disk-full = There isn't enough free space for the copy rox saves through. The file wasn't changed.
tag-write-failed-copy = rox couldn't make the copy it saves through. The file wasn't changed: { $detail }
tag-write-failed-write = rox couldn't write the tags into its copy. The file wasn't changed: { $detail }
tag-write-failed-verify = The saved copy didn't read back the way it should, so rox kept the original: { $detail }
tag-write-failed-replace = rox couldn't put the saved copy in place of the file. The file wasn't changed: { $detail }
tag-write-failed-crashed = The tag reader stopped on something in this file. The file wasn't changed.


## Convert

convert-arg-names-file = "{ $token }" names a file; the destination comes from the folder and the pattern
convert-section-output = Output
convert-section-preview = Preview
convert-arg-not-flag-or-value = "{ $token }" isn't a flag or a value for one
convert-check-wrote-nothing = ffmpeg exited clean but wrote nothing
convert-custom-ext-empty = The extension picks the container, so it needs one
convert-custom-ext-invalid = "{ $ext }" isn't a container name; letters and digits, no dot
convert-dialog-browse = Browse...
convert-dialog-check-passed = ffmpeg encoded a moment of silence with these, so they run
convert-dialog-check-waiting = Checked against ffmpeg once you stop typing
convert-dialog-checking = Checking with ffmpeg
convert-dialog-choose-folder = Choose a folder to write into
convert-dialog-convert-button = Convert
convert-dialog-custom-label = Custom
convert-dialog-custom-menu-item = Custom...
convert-dialog-custom-note = Arguments split on spaces, so no quoting; embedded art isn't copied for custom formats
convert-dialog-format-not-ready = The typed format hasn't passed ffmpeg yet
convert-dialog-label-extension = Extension
convert-dialog-label-format = Format
convert-dialog-label-into = Into
convert-dialog-label-named = Named
convert-dialog-mirror = Mirror the library's folders
convert-dialog-nothing-to-convert = Nothing to convert: every row is skipped
convert-dialog-pattern-help = / makes a folder, the format sets the extension
convert-dialog-pick-folder = Pick a folder to write into
convert-dialog-span-note = { $count } trimmed out of a cue image and tagged from the library
convert-dialog-will-convert = { $count } of { $total } will convert
convert-dialog-window-title = rox - Convert
convert-ffmpeg-silent-failure = ffmpeg failed without saying why
convert-flag-attach = -attach reads a file of its own, which this doesn't allow
convert-flag-f = The extension picks the container, so -f isn't yours to set
convert-flag-i = The input is the track you picked, so -i isn't yours to set
convert-flag-n = -n is already on every run
convert-flag-y = Nothing here overwrites, so -y isn't available; a destination that exists is skipped
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 kbps
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 kbps
convert-preset-wav = WAV
convert-skip-duplicate = two tracks map to this name
convert-skip-exists = already there
convert-summary-failed = , { $count } failed
convert-summary-files = { $count ->
    [one] { $count } file
   *[other] { $count } files
}
convert-summary-line = { $files } to { $dest }
convert-summary-skipped = , { $count } skipped
convert-summary-stopped = Stopped after { $files } to { $dest }
convert-version-answered = { $binary } ran, no version reported

## Duplicates

duplicates-auto-select = Auto-select
duplicates-check-to-trash = Check copies to trash them
duplicates-copy-count = { $count ->
    [one] 2 copies
   *[other] { $count } copies
}
duplicates-different-albums = different albums
duplicates-filter-placeholder = Filter by title, artist, or folder
duplicates-groups-summary = { $groups ->
    [one] 1 group, { $extras ->
        [one] { $extras } extra copy
       *[other] { $extras } extra copies
    }
   *[other] { $groups } groups, { $extras ->
        [one] { $extras } extra copy
       *[other] { $extras } extra copies
    }
}
duplicates-library-loading = The library is still loading; try again shortly.
duplicates-no-duplicates = No duplicates found.
duplicates-no-filter-matches = No groups match the filter.
duplicates-policy-newest = Keep newest
duplicates-policy-oldest = Keep oldest
duplicates-policy-quality = Keep best quality
duplicates-scan-hint = Scan the library for tracks that appear more than once.
duplicates-select-none = Select none
duplicates-selected-count = { $count } selected
duplicates-trash-button = { $count ->
    [0] Trash
   *[other] Trash ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] Moved 1 file to trash
   *[other] Moved { $count } files to trash
}
duplicates-trash-result-failed = Moved { $count } to trash, { $failed } failed
duplicates-trashing = Trashing { $done }/{ $total }
duplicates-window-title = rox - Duplicates

## Genre tagger

tag-genres-empty = Every track has a genre. Play something to retag it.
tag-genres-heading = Tag Genres
tag-genres-input-placeholder = Type a genre
tag-genres-key-pick = Pick
tag-genres-key-add = Add to box
tag-genres-key-album = Whole album
tag-genres-library-loading = The library is still loading; try again shortly.
tag-genres-no-file = The library has no file for this track.
tag-genres-no-suggestions = Nothing to suggest; type a genre.
tag-genres-progress = { $at } of { $total } untagged
tag-genres-skip = Skip
tag-genres-thinking = Reading the neighbourhood
tag-genres-undo = Undo
tag-genres-unwritable = This track lives inside a shared cue image, so its genre can't be written. Skip it.
tag-genres-window-title = rox - Tag Genres
tag-genres-looking-up = Asking Last.fm
tag-genres-lookup = Look up on Last.fm
tag-genres-auto-lookup = Automatically
tag-genres-lookup-found = Last.fm tags { $artist } as: { $tags }
tag-genres-lookup-none = Last.fm has no tags for { $artist }.
tag-genres-lookup-off = Online artist lookups are off in Settings.
tag-genres-why-acoustic = { $count ->
    [one] { $count } track that sounds alike
   *[other] { $count } tracks that sound alike
}
tag-genres-why-album = { $count ->
    [one] { $count } track on this album
   *[other] { $count } tracks on this album
}
tag-genres-why-artist = { $count ->
    [one] { $count } track by this artist
   *[other] { $count } tracks by this artist
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Tag the track's whole album and its { $count } sibling
   *[other] Tag the track's whole album and its { $count } siblings
}
tag-genres-apply = Apply
tag-genres-queue-ask = Begin the queue?
tag-genres-queue-ask-body = Pressing a number key or clicking a suggestion writes that genre to the file right away and moves on to the next track. So does applying one you typed. Undo takes back the last one.
tag-genres-write-ask = Set the genre to { $genre }?
tag-genres-write-ask-body = { $count ->
    [one] This writes the genre to { $count } file. Undo takes it back.
   *[other] This writes the genre to { $count } files. Undo takes it back.
}
tag-genres-begin = Begin queue
tag-genres-col-genre = Genre
tag-genres-col-match = Match
tag-genres-col-why = Why
tag-genres-current-genre = Genre: { $genre }
tag-genres-idle = Nothing is playing. Begin the queue to work through the untagged tracks, or play something to retag it.
tag-genres-idle-selected = Nothing is selected. Select a track to tag it, or begin the queue to work through the untagged tracks.
tag-genres-follow = Follow
tag-genres-no-genre = No genre yet
tag-genres-stop = Stop queue
tag-genres-untagged-count = { $count ->
    [one] { $count } untagged track
   *[other] { $count } untagged tracks
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Writing { $done } of { $total }

## Smart playlists

smart-playlist-damaged = This playlist's saved rules are damaged, so they can't be read or edited.
smart-playlist-edit-title = Edit Smart Playlist
smart-playlist-limit-label = Limit
smart-playlist-limit-placeholder = No limit
smart-playlist-locked = This playlist's rules were saved by a newer version of rox and can't be edited here.
smart-playlist-match-count = { $count ->
    [one] { $count } track matches
   *[other] { $count } tracks match
}
smart-playlist-matched-tracks = Matched Tracks
smart-playlist-new-title = New Smart Playlist
smart-playlist-no-matches = No tracks match
smart-playlist-query-label = Query
smart-playlist-sort-default = Default order
smart-playlist-sort-added = Added
smart-playlist-sort-label = Sort
smart-playlist-unknown-field = "{ $field }:" isn't a field, so the term matches as plain text
smart-playlist-any-text = Any text
smart-playlist-face-rules = Rules
smart-playlist-face-text = Text
smart-playlist-find-by = Find tracks by
smart-playlist-more-tags = More tags
smart-playlist-no-rule = Rules can't show "{ $term }", so this query stays as text
smart-playlist-op-at-least = is at least
smart-playlist-op-at-most = is at most
smart-playlist-op-empty = is empty
smart-playlist-op-has = contains
smart-playlist-op-has-not = doesn't contain
smart-playlist-op-in = is in
smart-playlist-op-is = is
smart-playlist-op-is-not = isn't
smart-playlist-op-less = is less than
smart-playlist-op-more = is more than
smart-playlist-op-never = never
smart-playlist-op-no = no
smart-playlist-op-not-in = isn't in
smart-playlist-op-not-within = not in the last
smart-playlist-op-older = more than
smart-playlist-op-within = in the last
smart-playlist-op-yes = yes
smart-playlist-rule-add = Add Rule
smart-playlist-rule-blank = No value, so the rule is left out
smart-playlist-rule-blank-number = No number, so the rule is left out
smart-playlist-rule-every = A track has to match every rule
smart-playlist-rule-never-in = Includes tracks never played
smart-playlist-rule-never-out = Leaves out tracks never played
smart-playlist-rule-number = Type a whole number
smart-playlist-rule-length = Type minutes and seconds, like 3:30
smart-playlist-rule-rate = Type a rate in kHz, like 44.1
smart-playlist-rule-path = Type the full path, like /Music/Jazz
smart-playlist-rule-quote = Search can't match a quote mark, so it's left out
smart-playlist-rule-subfolders = Folders inside it count too
smart-playlist-slip-and = "{ $word }" is searched as text. Every term already has to match, so leave it out
smart-playlist-slip-days = "{ $term }" isn't a number of days. Write it like lastplayed:<200d
smart-playlist-slip-folder = One folder takes its full path after the equals sign, like folder:="/Music/Jazz"
smart-playlist-slip-hyphen = "{ $term }" is searched as text. A hyphen only excludes on a field, like -title:live
smart-playlist-slip-lyrics = "{ $term }" is searched as text, not looked for in the lyrics. has:lyrics finds the tracks that have them, and -lyrics the ones that don't
smart-playlist-slip-not = "{ $word }" is searched as text. To exclude, put a hyphen on a field, like -genre:rock
smart-playlist-slip-number = "{ $term }" isn't a number. Write it like { $field }:>=4
smart-playlist-slip-or = There's no OR, so "{ $word }" is searched as text. Every term has to match
smart-playlist-slip-stars = Ratings run from 0 to 5
smart-playlist-slip-unit = "{ $word }" is searched as text. Write days as a d with no space, like lastplayed:<200d
smart-playlist-slip-year = Years can't be compared. year:199 finds the 1990s
smart-playlist-unit-days = { $count ->
    [one] day
   *[other] days
}
smart-playlist-unit-days-ago = { $count ->
    [one] day ago
   *[other] days ago
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation

grouping-add-ask = Ask
grouping-add-whole = Whole Grouping
grouping-add-onward = From the Track On
grouping-add-picked = Only What I Pick
grouping-ask-intro = Tracks on an album with the same Grouping tag can belong together, such as songs that run into each other. You picked some of them and left out the rest.
grouping-ask-name = Grouping: { $name } ({ $album })
grouping-ask-reach = This tag in your library: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] { $count } more track
   *[other] { $count } more tracks
}
grouping-ask-more-groupings = { $count ->
    [one] { $count } more grouping
   *[other] { $count } more groupings
}
grouping-ask-others = Other Grouping tags in your library: { $count }
grouping-ask-more = { $count } more
grouping-ask-queue = What should go into the queue when you add part of a grouping?
grouping-ask-playlist = What should go into a playlist when you add part of a grouping?
grouping-ask-whole = Adds all of its tracks, in album order.
grouping-ask-onward = Adds the track you picked and the ones after it.
grouping-ask-picked = Adds the tracks you picked and nothing else. Choose this if your Grouping tags are genres or moods.
grouping-ask-adds = This time also: { $titles }
grouping-ask-adds-count = { $count ->
    [one] This time that's { $count } more track.
   *[other] This time that's { $count } more tracks.
}
grouping-ask-adds-none = This time that's nothing more.
grouping-ask-queue-later = rox does this from now on when you add to the queue, and doesn't ask again. You can change it in Settings > Playback.
grouping-ask-playlist-later = rox does this from now on when you add to a playlist, and doesn't ask again. You can change it in Settings > Playback.
grouping-ask-add = Add
playlist-create-not-savable = Name the playlist to save it
playlist-create-placeholder = Playlist name
playlist-create-rename-title = Rename Playlist
playlist-create-title = New Playlist
playlist-create-folder-title = New Folder
playlist-create-folder-rename-title = Rename Folder
playlist-create-folder-placeholder = Folder name
playlist-create-folder-not-savable = Name the folder to save it
playlist-create-in-folder = In { $folder }
playlist-create-in-rox = In rox
playlist-create-on-service = On { $service }
playlist-create-where = Where
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Give the track a title to save it
track-title-saving = Saving the title
track-title-window-title = rox - Rename Track

## Cover tools

cover-art-back = Back
cover-art-disc = Disc
cover-art-front = Front
cover-artwork = Artwork
    .description = Which picture to show; a slot the file doesn't have falls back to the front cover
cover-animated = Animated Cover
    .description = Play an animated cover from the album's folder, like cover.gif, cover.webp or cover.mp4, while the music plays
cover-animated-needs-ffmpeg = This album's animated cover is a video, and playing it needs FFmpeg.
cover-disc-style = Disc Style
    .description = Style the artwork as a CD or as a vinyl record's label
cover-disc-off = Off
cover-disc-cd = CD
cover-disc-vinyl = Vinyl
cover-editor-choose-image = Choose Image
cover-editor-from-folder = From { $file } in the folder, not in the track
cover-editor-multiple = Multiple
cover-editor-none = None
cover-editor-not-an-image = That file is not an image rox can embed
cover-editor-not-decoded = That image could not be decoded
cover-editor-reading = Reading current art
cover-editor-remove = Remove
cover-editor-replace = Replace
cover-editor-revert = Revert
cover-editor-save-errors = { $count } files failed; { $error }
cover-editor-saving-progress = Saving { $done }/{ $total }
cover-editor-search-online = Search Online
cover-editor-section = Cover Art
cover-editor-slot-back = Back Cover
cover-editor-slot-front = Front Cover
cover-editor-slot-media = Media
cover-editor-slot-artist = Artist
cover-inspector-window-title = rox - Cover Art
cover-inspector-fit = Fit
cover-inspector-actual-size = 1:1
cover-inspector-copy = Copy
cover-inspector-save = Save
cover-inspector-position = { $index } of { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent }%
cover-inspect = View Full Size
shader-read-error = reading { $path }: { $error }
plugin-sync-still-paging = { $collection } is still paging after { $pages } pages
cover-editor-will-remove = Will remove
cover-editor-window-title = rox - Cover Art
cover-matcher-blocked-fetching = Fetching the full image
cover-matcher-blocked-no-cover = No cover to set
cover-matcher-blocked-pick = Pick a cover to set it
cover-matcher-cover-count = { $count ->
    [one] { $count } cover
   *[other] { $count } covers
}
cover-matcher-editor-closed = The cover editor was closed
cover-matcher-no-covers = No covers found
cover-matcher-search-failed = Search failed: { $error }
cover-matcher-searching = Searching
cover-matcher-set-cover = Set Cover
cover-matcher-setting = Setting...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Unsupported image format
cover-matcher-window-title = rox - Find Cover Art
cover-spin = Spin
    .description = Rotate the disc while a track plays; applies to the disc slot or a disc style
cover-spin-disc = Spin Disc
cover-spin-ramp = Spin Ramp
    .description = How long the disc takes to reach full speed, and to coast back down
cover-spin-speed = Spin Speed
    .description = Full speed, in revolutions per minute
cover-fit = Fit
    .description = Letterbox shows the whole picture; Crop fills the panel and trims the overflow; Stretch fills it and ignores the aspect ratio
cover-fit-crop = Crop
cover-fit-letterbox = Letterbox
cover-fit-stretch = Stretch
cover-search-blocked-format = Can't search for a cover: rox can't save one into this file ({ $format })
cover-search-blocked-missing = Can't search for a cover: this track's file is missing
cover-search-blocked-offline = Can't search for a cover: every cover source is off under Settings > { $page }
cover-search-blocked-remote = Can't search for a cover: this track isn't a file on this computer
cover-search-blocked-unlisted = Can't search for a cover: this track isn't in your library
cover-suggest-confirm = Confirm
cover-suggest-confirm-hint = Save this cover into the album's files
cover-suggest-failed = Couldn't save the cover: { $reason }
cover-title = Cover Art
cover-preset-turntable = Turntable
cover-preset-cd-player = CD Player
cover-preset-disc-scan = Disc Scan
cover-preset-preview = Preview

## Lyrics

lyrics-always-centered = Always Centered
    .description = Pad the ends so the first and last lines can center too
lyrics-bold = Bold
lyrics-build-word-by-word = Follow Words as Sung
    .description = Run a read head through the active line. Synced does it for lyrics with a time for each word, Always estimates it for the rest
lyrics-edge-bottom = Bottom
lyrics-edge-top = Top
lyrics-edit-clear = Clear
lyrics-edit-clear-all-times = All Times
lyrics-edit-clear-word-times = Word Times
lyrics-edit-detail-by = Sheet By
lyrics-edit-detail-language = Sung In
lyrics-edit-detail-length = Length
lyrics-edit-details = Details
lyrics-edit-details-fill = Fill From Track
lyrics-edit-format-plain = plain text
lyrics-edit-hint-line = to stamp a line, or
lyrics-edit-hint-to-save = to save,
lyrics-edit-hint-word = to stamp a word
lyrics-edit-language-invalid = A language code looks like en, ja or ja-Latn
lyrics-edit-loading = Loading the sheet
lyrics-edit-lyrics = Edit Lyrics
lyrics-edit-needs-times = Translations, readings and voices show once the lines have times
lyrics-edit-offset = Offset
lyrics-edit-offset-unit = s
lyrics-edit-reading = Reading
lyrics-edit-reading-for = Reading for
lyrics-edit-reading-kana = Write the reading in hiragana or katakana
lyrics-edit-reading-kanji-only = A reading goes over kanji alone, so select just the kanji
lyrics-edit-reading-pick = Select kanji in the lyrics, or put the cursor beside them, to give them a reading
lyrics-edit-reading-placeholder = How it's read, in kana
lyrics-edit-saves-beside = Saves as { $format } to { $file }, the { $old } file stays
lyrics-edit-saves-sidecar = Saves as { $format } to { $file }
lyrics-edit-saves-store = Saves as { $format } in rox's lyrics folder
lyrics-edit-saves-tag = Saves as { $format } in the track's lyrics tag
lyrics-edit-saving = Saving
lyrics-edit-section = Lyrics
lyrics-edit-stamp = Stamp
lyrics-edit-stamp-time = Stamp { $time }
lyrics-edit-stamp-word = Stamp Word
lyrics-edit-translating = Translating
lyrics-edit-translation = Translation
lyrics-edit-translation-no-line = Put the cursor on a lyric line to translate it
lyrics-edit-translation-placeholder = Type the translation, then press Enter
lyrics-edit-voice = Voice
lyrics-edit-voice-add = Add
lyrics-edit-voice-for = Voice for
lyrics-edit-voice-no-line = Put the cursor on a lyric line, or select several, to give them a voice
lyrics-edit-voice-none = No Voice
lyrics-edit-voice-placeholder = New voice
lyrics-edit-warning-count = { $at } of { $count }
lyrics-edit-warning-empty-voice = This voice has no name, so the line has none
lyrics-edit-warning-line = Line { $line }
lyrics-edit-warning-offset = The offset isn't a number, so it's ignored
lyrics-edit-warning-orphan-background = This background vocal has no lyric line above it, so it doesn't show
lyrics-edit-warning-orphan-translation = This translation has no lyric line above it, so it doesn't show
lyrics-edit-warning-reading = A reading needs kana over kanji alone, so this one shows as text
lyrics-edit-warning-time = This time can't be read, so the line doesn't show
lyrics-edit-warning-translation = This translation's language code can't be read, so it doesn't show
lyrics-edit-warning-translation-voice = A translation takes its line's voice, so the voice here is ignored
lyrics-edit-warning-untimed = This line has no time yet, so it won't show while the song plays
lyrics-edit-warning-word-time = A word time on this line can't be read, so it shows as text
lyrics-edit-window-title = rox - Edit Lyrics
lyrics-fade-lines-in = Fade Lines In
    .description = Fade a line up from dim as it becomes the active one
lyrics-falloff-edge = Falloff Edge
    .description = Which side of the active line the falloff dims
lyrics-find-online = Find Lyrics Online...
lyrics-follow-playback = Follow Playback
    .description = Glide the active line to the middle as a synced sheet plays
lyrics-line-accent = Accent Current Line
    .description = Draw the line being sung in the accent color
lyrics-wheel = Mouse Wheel
    .description = What scrolling does while a synced sheet follows the song. Browse Lyrics scrolls the sheet and leaves the song alone, then goes back to the line being sung after a few seconds, and does nothing where only one line fits. Move Playback jumps the song line by line
lyrics-wheel-browse = Browse Lyrics
lyrics-wheel-seek = Move Playback
lyrics-font = Font
    .description = The lyric typeface; default follows the app font
lyrics-furigana = Furigana
    .description = Show a sheet's readings in small type over the kanji they belong to
lyrics-gap-threshold = Gap Threshold
    .description = How long an intro or gap has to run before it gets a rest
lyrics-follow-words-off = Off
lyrics-follow-words-synced = Synced
lyrics-follow-words-always = Always
lyrics-head-build = Build
lyrics-head-fill = Fill
lyrics-hide-upcoming = Hide Upcoming Lines
    .description = Keep every line the playhead hasn't reached out of sight, so the sheet reveals itself as it plays
lyrics-one-line = One Line at a Time
    .description = Show only the line being sung, centred in the panel, so a short panel can hold it
lyrics-lead-in-rest = Lead-in Rest
    .description = Show a blank rest before a long intro, so the first line fades in when it arrives
lyrics-line-falloff = Line Falloff
    .description = How far each line dims per step away from the active one
lyrics-line-spacing = Line Spacing
    .description = How far apart the synced lines are, as a multiple of the text size
lyrics-look-again = Look Again
lyrics-mark-dots = Dots
lyrics-mark-note = Note
lyrics-marked-notice = Marked as no lyrics
lyrics-matcher-blocked-no-match = No match to apply
lyrics-matcher-blocked-pick = Pick a match to apply
lyrics-matcher-blocked-saving = Saving the words
lyrics-matcher-match-count = { $count ->
    [one] { $count } match
   *[other] { $count } matches
}
lyrics-matcher-no-query = This track has no artist and title to match on
lyrics-matcher-pick-preview = Pick a match to preview
lyrics-matcher-raw = Raw Text
lyrics-matcher-search-failed = Search failed: { $error }
lyrics-matcher-searching = Searching
lyrics-matcher-no-matches = No matches found
lyrics-matcher-synced-tag = { $provider }  synced
lyrics-matcher-word-synced-tag = { $provider }  word synced
lyrics-matcher-window-title = rox - Find Lyrics
lyrics-no-lyrics-notice = No lyrics
lyrics-no-lyrics-track = No Lyrics for This Track
lyrics-pick-match = { $count ->
    [one] See { $count } Match
   *[other] Pick From { $count } Matches
}
lyrics-read-head-style = Read Head
    .description = How the active line shows the head: a karaoke fill sweeping across it, or each word building in as its turn comes
lyrics-rest-in-gaps = Rest in Gaps
    .description = Move to a blank rest through a long instrumental gap instead of holding the last line
lyrics-rest-marker = Rest Marker
    .description = What a wordless line shows in a synced sheet, the gaps and blank lines
lyrics-hide-notices = Hide Empty Notices
    .description = Leave the face blank with no track or no lyrics; the search button and song name still follow their own switches
lyrics-hide-empty = Fold Away Without Lyrics
    .description = With no track or no lyrics the panel takes no room, so the panels around it close up
lyrics-search-button = Online Search Button
    .description = Show the search button on the empty face; the right-click menu still finds lyrics
lyrics-search-online = Search Online
lyrics-show-song-name = Show Song Name
    .description = Show the track's name on the empty face, over the no-lyrics line
lyrics-text-size = Text Size
    .description = The lyric text; the synced line height follows it
lyrics-title = Lyrics
lyrics-title-unsynced = Title on Unsynced
    .description = Pin the track's title above an unsynced sheet, so a short panel still shows it
lyrics-translation = Translation
lyrics-translations = Translations
    .description = Show a sheet's translation in a smaller line under each lyric; the menu picks the language when there are several
lyrics-unsure-notice = No match was sure enough to save
lyrics-unsung-dim = Unsung Dim
    .description = How far the fill dims the part of the active line that hasn't been sung yet
lyrics-voice-colours = Colour Voices
    .description = Tint each singer's lines in a duet or a group song apart from the rest
lyrics-wipe-lyrics = Wipe Lyrics
lyrics-word-accent = Accent New Words
    .description = With Build, each word comes up in the accent color and settles into the text color
lyrics-wrap-lines = Wrap Long Lines
    .description = Let a line too wide for the panel run onto another row instead of being cut off
lyrics-preset-karaoke = Karaoke
lyrics-preset-teleprompter = Teleprompter
lyrics-preset-quiet = Quiet

## Analysis passes

pass-acoustic-body = { $model } works out what each one sounds like, so the library can find music that resembles what's playing. Everything runs on this machine, and anything already described is skipped. { $lands }
pass-acoustic-lands-database = The results go in the library database and your files are left alone.
pass-acoustic-lands-tags = The results go in the library database and, for MP3, FLAC, Opus, WavPack, Monkey's Audio and Musepack, into each file's own tags as well, so they're kept if the database is rebuilt. Other formats keep the database copy only.
pass-acoustic-title = { $count ->
    [one] Analyze 1 track?
   *[other] Analyze { $count } tracks?
}
pass-analyze = Analyze
pass-estimate-at = { $estimate } at { $workers_phrase }.
pass-estimate-button = Estimate
pass-estimating = Estimating...
pass-measure = Measure
pass-no-estimate = Nothing has run on this machine yet, so there's no estimate. Estimate times a few tracks and works the rest out from there.
pass-replaygain-body = Each file is decoded and metered so it can play at the loudness it was mastered to. Albums are measured whole where every one of their tracks is missing a gain. { $lands }
pass-replaygain-lands-database = The numbers go in the library database and your files are left alone.
pass-replaygain-lands-tags = The numbers are written back into each file's tags, where every other player reads them.
pass-replaygain-title = { $count ->
    [one] Measure 1 track?
   *[other] Measure { $count } tracks?
}
pass-tempo-body = Two half-minute windows of each file are decoded and the beats counted, with more windows read when those two disagree, so the library can show what a track runs at. It works best on music recorded to a click and skips anything it can't measure. The numbers go in the library database and your files are untouched.
pass-tempo-retry-body = An earlier pass already listened to these tracks and heard no beat in any of them. Retrying decodes every one again, so it's worth the wait only once the beat counting has improved.
pass-tempo-retry-title = { $count ->
    [one] Listen to 1 refused track again?
   *[other] Listen to { $count } refused tracks again?
}
pass-tempo-title = { $count ->
    [one] Find the tempo of 1 track?
   *[other] Find the tempo of { $count } tracks?
}
pass-timing = Timing a few tracks
pass-timing-failed = Couldn't time this library: { $error }
pass-fill = Fill
pass-sortnames-body = Each artist is looked up on MusicBrainz for the Latin spelling they file under, so 米津玄師 lands under Y. The service allows one request a second, and that's what sets the pace. The answers go in the library database; your files are never touched.
pass-sortnames-scope-all = Also look up names that already file in Latin
pass-romanize = Romanize
pass-romanize-body = Every title, album and artist that still has no sort name is read into Latin letters, so レモン is found by typing "lemon". Korean and Chinese need nothing. Japanese kanji needs the dictionary from Settings > Library, and IPADIC gets names wrong often enough that the tag editor is there to correct it. The answers go in the library database; your files are never touched.
pass-romanize-title = { $count ->
    [one] Read 1 name into Latin letters?
   *[other] Read { $count } names into Latin letters?
}
pass-romanize-skips-kanji = { $kanji } of { $total } values are kanji and will be skipped until the Japanese dictionary is installed. Get it from Settings > Library.
pass-sortnames-title = { $count ->
    [one] Look up 1 artist?
   *[other] Look up { $count } artists?
}
pass-workers = Workers

## Search

quick-play-comfortable-rows = Comfortable Rows
    .description = Give each result more height
settings-application-show-in = Album and Artist Clicks
    .description = Adaptive adds a tag to the Query box where the workspace has one and opens Search elsewhere. Search always opens Search, from the Query box too
settings-application-show-in-search = Search
settings-application-show-in-adaptive = Adaptive
quick-play-whole = Albums, Artists and Genres
    .description = What clicking an album, artist or genre in the results does
quick-play-whole-show = Show
quick-play-track = Tracks
    .description = What clicking a track in the results does
quick-play-dim = Dim Background
    .description = Darken the main window behind the search
quick-play-keep-open = Keep Open
    .description = Leave the search over the main window open after a pick
quick-play-terms = Search Terms
    .description = Show terms like title: and year: under the results
quick-play-display = Display Options
quick-play-cover = Cover
    .description = Show a cover thumbnail at the left of each result
quick-play-duration = Duration
    .description = Show each result's length on the right
quick-play-search-placeholder = Search the library
quick-play-library-empty = The library is empty
quick-play-subtitle = Subtitle
    .description = Show the artist and album under each result
quick-play-syntax-absent = Rows with no value at all
    .example = -year
quick-play-syntax-exclude = Everything but the matches
    .example = -genre:rock
quick-play-syntax-field = Pin one field, quote a value with spaces
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Any other tag in your files, by its name
    .example = tag:mood:calm
quick-play-syntax-free = Match the title, artist, album artist, album, or genre
    .example = daft punk
quick-play-syntax-numeric = Compare a number; plays:0 and added:<90d work the same way
    .example = rating:>=4
quick-play-syntax-length = Longer than five minutes
    .example = length:>5:00
quick-play-syntax-lyrics = Tracks with lyrics
    .example = has:lyrics
quick-play-syntax-title = Search Syntax
quick-play-syntax-year = Digits, so a prefix takes the whole decade
    .example = year:199
quick-play-hint-folder = one folder and what's inside it
quick-play-hint-not-within = { $count ->
    [one] not in the last day
   *[other] not in the last { $count } days
}
quick-play-hint-not-within-or-never = { $count ->
    [one] not in the last day, or never
   *[other] not in { $count } days, or never
}
quick-play-hint-older = { $count ->
    [one] more than a day ago
   *[other] more than { $count } days ago
}
quick-play-hint-played = played at least once
quick-play-hint-played-more = { $count ->
    [one] played more than once
   *[other] played more than { $count } times
}
quick-play-hint-stars = { $count ->
    [one] 1 star
   *[other] { $count } stars
}
quick-play-hint-stars-up = { $count ->
    [one] 1 star or more
   *[other] { $count } stars or more
}
quick-play-hint-unplayed = never played
quick-play-hint-unrated = not rated
quick-play-hint-within = { $count ->
    [one] in the last day
   *[other] in the last { $count } days
}
quick-play-syntax-folder = A folder and what's inside it, by any part of its path
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Only that folder and what's inside it, by its full path
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Played in the last 30 days
    .example = lastplayed:<30d
quick-play-syntax-stale = Not played in the last 200 days, or never
    .example = -lastplayed:<200d
quick-play-tag-album = Album
quick-play-tag-artist = Artist
quick-play-tag-genre = Genre

## Drawer panel

drawer-add-tooltip = Add Drawer Panel
drawer-slot-drawer = Drawer panel: { $panel }
drawer-answers = Responds To
    .description = Which picks open the drawer: only its own main panel, or any panel outside it
drawer-dim = Dim
    .description = How hard the main panel dims behind the open drawer
drawer-edge = Edge
    .description = The edge the drawer rests against and slides out from
drawer-edge-bottom = Bottom
drawer-edge-top = Top
drawer-handle = Handle
    .description = Show the grip at the panel's edge. Hidden, nothing of the drawer shows until a pick, and the grip then stays while the selection holds, so a drawer that folded closed can be pulled back out
drawer-open-on = Open On
    .description = Resting on the handle always opens the drawer; selection adds a pick in the main panel
drawer-pin-open = Pin Open
drawer-reveal = Reveal
    .description = How much of the panel the open drawer covers
drawer-scope-elsewhere = Elsewhere
drawer-scope-main = Main Panel
drawer-title = Drawer
drawer-trigger-hover = Hover
drawer-trigger-selection = Selection

## Popover panel

popover-color = Color
popover-empty = Empty. Turn on Design Mode to add a panel
popover-fit = Fit Contents
    .description = Opens as tall as the list in it, whatever the height below. A panel without a height of its own opens at the height below
popover-height = Height
    .description = How tall the panel opens. It shrinks in a window with less room
popover-icon = Icon
    .description = The icon on the button. With no icon and no label, it shows the icon of the panel it opens
popover-label = Label
    .description = The text on the button, beside the icon or instead of it
popover-preset-playback-menu = Playback Menu
popover-slot-panel = Popover panel: { $panel }
popover-title = Popover
popover-width = Width
    .description = How wide the panel opens. It shrinks in a window with less room

## Mini player

mini-tip-back = Back to the full layout
mini-tip-shrink = Shrink to the mini player

## System tray

tray-open = Open
tray-pause = Pause
tray-play = Play
tray-quit = Quit

## Window controls

window-controls-close = Close
window-controls-maximize = Maximize
window-controls-exit-fullscreen = Exit Fullscreen
window-controls-fullscreen-zoom = Fullscreen, or Option-click to zoom
window-controls-mini-toggle = Mini Toggle
window-controls-minimize = Minimize
window-controls-pieces = Buttons
    .description = Drag along the bar to reorder; drag between the rows, or use a chip's x and plus, to hide and show. The mini toggle shows once a mini layout is assigned
window-controls-pin = Pin
window-controls-pin-mini-only = Pin Only on Mini
    .description = Show the pin only while the window is on the mini layout. Pinning on Wayland needs KWin and an install outside Flatpak
window-controls-pin-tip-off = Stop keeping above other windows
window-controls-pin-tip-on = Keep above other windows
window-controls-style = Style
    .description = Flat icons, or the macOS traffic lights
window-controls-style-icons = Icons
window-controls-title = Window Controls
window-controls-traffic-lights = Traffic Lights

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.

viz-section-analysis = Analysis
viz-section-color = Color
viz-section-peaks = Peaks
viz-section-playback = Playback
viz-section-scale = Scale
viz-section-signal = Signal

## Spectrum panel

spectrum-attack = Attack
    .description = How long a band takes to rise most of the way to a louder level
spectrum-axis-labels = Axis Labels
    .description = Mark the range across the panel: octaves (C1, C2, ...) or frequencies (100, 1k, 10k)
spectrum-bar-gap = Bar Gap
    .description = Space between bars, wider gaps fit fewer bars
spectrum-bar-width = Bar Width
    .description = How thick each bar draws, thinner bars fit more bands
spectrum-block-gap = Block Gap
    .description = The seam between cells in a stack
spectrum-block-height = Block Height
    .description = How tall each cell in a stack draws
spectrum-cap-gravity = Cap Gravity
    .description = How hard the peak marks fall once the band drops away
spectrum-ceiling = Ceiling
    .description = Level that fills a band to the top, so anything louder pins there
spectrum-fft-size = FFT Size
    .description = Analysis window; short reacts fast, long resolves finer
spectrum-floor = Floor
    .description = Level at the base of the bands, so anything quieter draws nothing
spectrum-frequency-scale = Frequency Scale
    .description = How the bands spread across the range: log gives every octave the same width, mel follows how pitch is heard, linear gives every hertz the same width
spectrum-gradient-base-color = Base Color
    .description = The quiet end of the custom ramp
spectrum-gradient-cover = Cover
spectrum-gradient-curve = Curve
    .description = How loud a level has to get before it takes the tip color. 1 blends evenly, higher saves it for the peaks
spectrum-gradient-mode = Gradient
    .description = Color the bands by loudness: the theme's ramp, the cover art's colors under song theming, or a custom pair
spectrum-gradient-theme = Theme
spectrum-gradient-tip-color = Tip Color
    .description = The loud end of the custom ramp
spectrum-high-bound-description = Highest frequency the bars analyze
spectrum-high-fft-size = High FFT Size
    .description = Analysis window for the bands above the split
spectrum-hold-on-pause = Hold on Pause
    .description = Freeze the bars while paused instead of letting them fall to silence
spectrum-labels-frequency = Frequency
spectrum-labels-pitch = Pitch
spectrum-level-lines = Level Lines
    .description = Draw lines across the panel at set levels
spectrum-level-marks = Level Marks
    .description = Label the level gridlines in dBFS
spectrum-low-bound-description = Lowest frequency the bars analyze
spectrum-orientation = Orientation
    .description = The edge the bands grow from
spectrum-outline-bars = Outline Bars
    .description = Draw each bar as a hollow outline instead of a filled ramp
spectrum-outline-width = Outline Width
    .description = Stroke thickness of the hollow bars
spectrum-peak-caps = Peak Caps
    .description = Hold a mark at each band's recent peak
spectrum-release = Release
    .description = How long a band takes to fall most of the way once it quiets
spectrum-scale-linear = Linear
spectrum-scale-log = Log
spectrum-scale-mel = Mel
spectrum-section-bands = Bands
spectrum-split-at = Split At
    .description = Where the zones meet, snapped to the nearest bar
spectrum-split-zones = Split Zones
    .description = Analyze below and above a split frequency at different window sizes
spectrum-style = Style
    .description = Classic bars, LED-style blocks, or a solid line
spectrum-style-bars = Bars
spectrum-style-blocks = Blocks
spectrum-style-line = Line
spectrum-symmetry = Symmetry
    .description = Fold the spectrum around the center; forward puts lows at the edges, reverse meets them in the middle
spectrum-symmetry-forward = Forward
spectrum-symmetry-reverse = Reverse
spectrum-preset-retro = Retro
spectrum-preset-smooth = Smooth
spectrum-preset-ambient = Ambient
spectrum-preset-analyzer = Analyzer

## Waveform panel

waveform-bar-gap = Bar Gap
    .description = Space between bars, zero merges them into a solid shape
waveform-bar-width = Bar Width
    .description = How thick each bar draws
waveform-outline = Outline
    .description = Trace the bars instead of filling them; merged bars read as one shape
waveform-loudness = Loudness Band
    .description = Draw the RMS level as a flatter band inside the peak envelope
waveform-shade-played = Shade Played
    .description = Tint the background behind the part of the track that has played
waveform-split-bars = Split Bar Colors
    .description = Pick the bar color for each side of the playhead yourself, in place of the color source
waveform-played-bars = Played Bars
    .description = The bars behind the playhead
waveform-unplayed-bars = Unplayed Bars
    .description = The bars still ahead of the playhead
waveform-gradient-mode = Color Source
    .description = Where the envelope and band take their colors: the accent, the theme ramp, the cover art, or a custom pair
waveform-scrobble-marker = Scrobble Marker
    .description = A thin line where the track counts as scrobbled to Last.fm
waveform-bookmarks = Bookmarks
    .description = The playing track's bookmarks as chevrons along the bottom edge: click one to jump there, right-click to edit it
waveform-split-channels = Split Channels
    .description = One row per channel, left above right; mono tracks stay a single row
waveform-live-mode = Live Shape
    .description = What the strip draws while a radio stream plays: nothing, the stream's own sound, or a shape it draws itself
waveform-live-trace = Trace
waveform-live-motion = Motion
waveform-live-window = Live Window
    .description = Seconds of a radio stream the rolling trace spans; a wider window is a slower scroll speed
waveform-live-expression = Motion Expression
    .description = x runs 0 to 1 across the strip, t is seconds on the panel's clock; sin cos tan abs sqrt exp ln floor min max clamp mix, with + - * / ^ pi and brackets
waveform-live-expression-error = { $reason }, so the strip is drawing the default shape

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = unexpected character at { $at }
expr-error-unknown = unknown name at { $at }
expr-error-arity = wrong number of arguments at { $at }
expr-error-unclosed = unclosed bracket at { $at }
expr-error-ended = expression ends early at { $at }
expr-error-trailing = leftover text at { $at }
expr-error-too-deep = nested too deep at { $at }
expr-error-too-long = too long at { $at }

waveform-section-live = Live
waveform-streaming = STREAMING
waveform-unavailable = Waveform unavailable for this track
waveform-preset-progress = Progress
waveform-preset-solid = Solid
waveform-preset-outline = Outline
waveform-preset-stereo = Stereo
waveform-preset-blocks = Blocks

## VU panel

vu-ballistics = Ballistics
    .description = VU integrates the loudness slowly; Peak snaps up and eases down
vu-ballistics-peak = Peak
vu-ballistics-vu = VU
vu-cap-gravity = Cap Gravity
    .description = How hard the peak marks fall once the meter drops away
vu-channels = Channels
    .description = Split the stereo pair, or fold to one meter
vu-channels-mono = Mono
vu-channels-stereo = Stereo
vu-db-scale = dB Scale
    .description = Draw labeled gridlines at the dB marks behind the meters
vu-gradient-mode = Gradient
    .description = Color the meters by level: the theme's ramp, the cover art's colors under song theming, or a custom pair
vu-hold-on-pause = Hold on Pause
    .description = Freeze the meters while paused instead of letting them fall to silence
vu-orientation = Orientation
    .description = The edge the meters grow from
vu-peak-caps = Peak Caps
    .description = Hold a mark at each meter's recent peak
vu-section-meter = Meter
vu-segment-gap = Segment Gap
    .description = The seam between cells in a stack
vu-segment-height = Segment Height
    .description = How tall each cell in a stack draws
vu-style = Style
    .description = A solid column, or LED-style segments
vu-style-continuous = Continuous
vu-style-segments = Segments
vu-preset-analog = Analog
vu-preset-led-ladder = LED Ladder
vu-preset-peak-hold = Peak Hold
vu-preset-mono-strip = Mono Strip

## Spectrogram panel

spectrogram-ceiling = Ceiling
    .description = Level that maps to the colormap's bright end, so anything louder pins there
spectrogram-colormap = Colormap
    .description = How loudness maps to color
spectrogram-colormap-cover = Cover
spectrogram-colormap-grayscale = Grayscale
spectrogram-colormap-ice = Ice
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Theme
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Direction
    .description = Edge new columns enter from, which also decides whether the frequency axis runs up the panel or across it
spectrogram-fft-size = FFT Size
    .description = Window size the analysis runs at, trading how fast a column follows a transient against how well it separates two notes down low
spectrogram-floor = Floor
    .description = Level that maps to the colormap's dark end, so anything quieter reads as background
spectrogram-grid = Grid
    .description = Frequency dividers over the picture
spectrogram-high-bound = High Bound
    .description = Top of the frequency axis, capped below Nyquist to drop the near-silent top octaves
spectrogram-history = History
    .description = How many columns the panel keeps before the oldest scrolls off
spectrogram-hold-on-pause = Hold on Pause
    .description = Keep the standing picture while playback is paused instead of scrolling silence into it
spectrogram-labels = Labels
    .description = Frequency numbers along the ruler, where the panel has room for them
spectrogram-log-scale = Log Scale
    .description = Give every octave the same room, the musical reading, instead of the even Hz spacing a lab tool shows
spectrogram-low-bound = Low Bound
    .description = Bottom of the frequency axis
spectrogram-section-picture = Picture
spectrogram-speed = Speed
    .description = How fast the picture scrolls, in columns a second
spectrogram-preset-lab = Lab
spectrogram-preset-waterfall = Waterfall
spectrogram-preset-ambient = Ambient
spectrogram-preset-low-end = Low End

## Oscilloscope panel

oscilloscope-channels = Channels
    .description = Fold to one trace, lay both over each other, or stack a frame each
oscilloscope-channels-mono = Mono
oscilloscope-channels-overlay = Overlay
oscilloscope-channels-split = Split
oscilloscope-fill = Fill
    .description = A soft fill between the trace and the center line
oscilloscope-gain = Gain
    .description = Vertical scale, for pulling a quiet track up to a readable trace
oscilloscope-gradient-mode = Gradient
    .description = Color the trace by excursion: the theme's ramp, the cover art's colors under song theming, or a custom pair
oscilloscope-grid = Grid
    .description = Draw the graticule behind the trace
oscilloscope-hold-on-pause = Hold on Pause
    .description = Keep the standing frame while paused instead of letting the trace fall flat
oscilloscope-line-width = Line Width
    .description = How thick the trace draws
oscilloscope-persistence = Persistence
    .description = How long previous frames linger behind the trace, the phosphor afterglow look
oscilloscope-section-trace = Trace
oscilloscope-trigger = Trigger
    .description = Start each frame where the signal crosses the trigger level, so periodic material stands still. Pitch locks onto the note's period instead and falls back to Rising when no note is clear
oscilloscope-trigger-falling = Falling
oscilloscope-trigger-level = Trigger Level
    .description = The level the crossing is looked for at
oscilloscope-trigger-off = Off
oscilloscope-trigger-pitch = Pitch
oscilloscope-trigger-rising = Rising
oscilloscope-window = Window
    .description = How much time the trace spans across the panel
oscilloscope-preset-phosphor = Phosphor
oscilloscope-preset-sweep = Sweep
oscilloscope-preset-zoom = Zoom
oscilloscope-preset-stereo = Stereo

## Shader panel

shader-panel-enable = Enable
shader-panel-inspect = Inspect
shader-panel-note-empty-body = Pick an example, or point the panel at a .wgsl file defining fs_user(uv).
shader-panel-note-empty-title = No shader loaded.
shader-panel-note-missing-body = This panel references a shader the workspace doesn't have, so there's nothing to run.
shader-panel-note-missing-title = { $name } isn't in this workspace's shaders.
shader-panel-note-off-body = The source and its bindings are still here, just not running.
shader-panel-note-off-title = This shader is off.
shader-panel-note-pending-body = It arrived with a layout or a workspace rather than from this machine, so it stays off until you've reviewed it.
shader-panel-note-pending-title = This shader hasn't been read yet.
## The pending-shader review card: where the source came from, and the
## clipped tail of the listing when it runs past the box.
shader-pending-origin-file = Said to come from { $path }
shader-pending-origin-inline = No file behind it; the source came with the layout
shader-pending-more-lines = ... { $count } more lines
## Writing a shader back out to a file.
shader-eject-name-taken = { $name } already has { $count } numbered copies in this workspace's shaders
shader-eject-not-in-pool = { $name } isn't in this workspace's shaders
shader-eject-failed = ejecting: { $error }
shader-panel-pick = Pick a Shader
shader-panel-run-shader = Run Shader
    .description = Off keeps the source, the bookmark and the bindings in place and paints nothing
shader-panel-section-routes = Routes

## Shader editor

shader-edit-here = Edit
shader-editor-window-title = rox - Shader Editor
shader-editor-target-screen = Screen Shader
shader-editor-target-backdrop = Backdrop Shader
shader-editor-origin-pool = A workspace shader: an apply reaches every surface using it
shader-editor-origin-pool-file = A workspace shader, with its working copy at { $path }
shader-editor-origin-file = Bookmarked to { $path }, which an apply writes too
shader-editor-origin-inline = This surface's own source
shader-editor-apply = Apply
shader-editor-revert = Revert
shader-editor-close = Close
shader-editor-hint-press = Press
shader-editor-hint-apply = to apply
shader-editor-status-unchecked = Nothing to check yet
shader-editor-status-ok = Compiles
shader-editor-status-error = This shader didn't compile:
shader-editor-section-uniforms = Uniforms
shader-editor-section-textures = Textures
shader-editor-section-slots = Slots
shader-editor-section-signals = Signals
shader-editor-slot-unnamed = Slot { $n }
shader-editor-signals-empty = The pool has no signals yet. Add some in the Signals window and they show here with live meters.
shader-editor-uniform-time = Seconds the shader has run, frozen while the feed is
shader-editor-uniform-delta = Seconds since its last frame, 0 on the first
shader-editor-uniform-resolution = The surface in device pixels
shader-editor-uniform-mouse = xy the cursor in device pixels, z and w the buttons
shader-editor-uniform-meta-0 = x volume, y track position, z playing, w track length in seconds
shader-editor-uniform-meta-1 = x page brightness, y light theme, z cursor presence, w content shape
shader-editor-texture-screen = What's under the surface this frame
shader-editor-texture-prev = This surface's own last frame, for trails

## Genre grid panel

genre-grid-clear-picked = Clear Picked Genres
genre-grid-desaturate = Desaturate While Playing
    .description = Drain every tile but the playing genre's to grayscale; hovering brings a tile's color back
genre-grid-dim-while-playing = Dim While Playing
    .description = Fade every tile but the playing genre's; hovering lights a tile back up
genre-grid-follow-description = Scroll to the playing genre whenever the track changes
genre-grid-merge-many = Merge { $count } Genres Into "{ $target }"
genre-grid-merge-one = Merge "{ $source }" Into "{ $target }"
genre-grid-pick-filters = Pick Filters the Library
    .description = Clicking a genre narrows every panel following the shared search to it; off leaves the click as a plain selection
genre-grid-play-genres = Play { $count } Genres
genre-grid-resume-description = Slide back to the playing genre after you stop browsing
genre-grid-show-names = Show Names
    .description = Print the genre under every tile instead of only on hover
genre-grid-smooth-description = Glide to the genre instead of jumping
genre-grid-tally = { $albums ->
    [one] { $albums } album
   *[other] { $albums } albums
}, { $tracks ->
    [one] { $tracks } track
   *[other] { $tracks } tracks
}
genre-grid-tile-face = Tile Face
    .description = What a tile shows: the genre's album covers, the covers washed in the genre's own color, or a flat color card with the name set on it
genre-grid-unmerge = { $count ->
    [one] Unmerge { $count } value
   *[other] Unmerge { $count } values
}
genre-grid-preset-spotlight = Spotlight
genre-grid-preset-compact = Compact
genre-grid-preset-browse = Browse
genre-grid-preset-shelf = Shelf
genre-grid-preset-cards = Cards

## Artist grid panel

artist-grid-clear-picked = Clear Picked Artists
artist-grid-desaturate = Desaturate While Playing
    .description = Drain every tile but the playing artist's to grayscale; hovering brings a tile's color back
artist-grid-dim-while-playing = Dim While Playing
    .description = Fade every tile but the playing artist's; hovering lights a tile back up
artist-grid-follow-description = Scroll to the playing artist whenever the track changes
artist-grid-select-description = Select the playing artist and scroll to them whenever the track changes, so a list following the selection shows them. Right after you scroll the grid it only selects
artist-grid-group-mode = One Tile Per
    .description = The credited album artist keeps a record's guests on the act that released it; the track artist splits every feature onto a tile of its own
artist-grid-pick-filters = Pick Filters the Library
    .description = Clicking an artist narrows every panel following the shared search to them; off leaves the click as a plain selection
artist-grid-play-artists = Play { $count } Artists
artist-grid-portraits = Artist Portraits
    .description = Show each artist's own picture, looked up once per name and kept on disk; off shows the first album's cover
artist-grid-resume-description = Slide back to the playing artist after you stop browsing
artist-grid-section-grouping = Grouping
artist-grid-show-names = Show Names
    .description = Print the artist under every tile instead of only on hover
artist-grid-smooth-description = Glide to the artist instead of jumping
artist-grid-tally = { $albums ->
    [one] { $albums } album
   *[other] { $albums } albums
}, { $tracks ->
    [one] { $tracks } track
   *[other] { $tracks } tracks
}
artist-grid-track-artist = Track Artist
artist-grid-preset-spotlight = Spotlight
artist-grid-preset-compact = Compact
artist-grid-preset-browse = Browse
artist-grid-preset-shelf = Shelf
artist-grid-preset-portraits = Portraits

## Wall panels

wall-dim-always = Always
    .description = Keep the tiles pushed back even when nothing plays; only a hovered tile shows in full
wall-dim-amount = Dim Amount
    .description = How far the other tiles fade; 100% hides them
wall-gap = Gap
    .description = Space between the tiles
wall-name-alignment = Name Alignment
    .description = Line the captions up under their tiles
wall-rounding = Rounding
    .description = Round each tile's corners; 100% is a circle
wall-section-picking = Picking
wall-show-counts = Show Counts
    .description = The album and track tally under each name
wall-tile-size = Tile Size
    .description = The tiles' widest edge; columns split the panel width evenly

## Metadata panel

metadata-always-edit = Always Edit
    .description = Show the tag fields as inputs, and save what's typed when an input loses focus
metadata-copy-field = Copy { $field }
metadata-cover-background = Cover Background
    .description = The track's cover art behind the fields
metadata-cover-opacity = Cover Opacity
    .description = How strongly the cover shows through behind the fields
metadata-display = Display
    .description = The title-led sheet, or a flat label and value table from the top
metadata-display-sheet = Sheet
metadata-display-table = Table
metadata-custom-add = Add a tag by name, like MOOD
metadata-custom-owned = { $name } is one of the panel's own fields. Tick it in the list.
metadata-custom-shown = { $name } is already in the list.
metadata-edit-save = Save
metadata-edit-too-many = Too many tracks selected to edit here ({ $count }). Use the tag editor.
metadata-edit-tracks = Editing { $count } tracks
metadata-several-tracks = { $count } tracks selected
metadata-field-album-artist-sort = Album artist sort
metadata-field-album-sort = Album sort
metadata-field-artist-sort = Artist sort
metadata-field-bit-depth = Bit Depth
metadata-field-bitrate = Bitrate
metadata-field-bookmarks = Bookmarks
metadata-field-bpm-measured = { $bpm } (measured by rox)
metadata-field-codec = Codec
metadata-field-comment = Comment
metadata-field-copies = Copies
metadata-field-cover = Cover
metadata-field-source = Source
metadata-source-local = Local
metadata-source-radio = Radio
metadata-source-subsonic = Subsonic
metadata-source-unknown = Unknown
metadata-field-station = Station
metadata-field-homepage = Homepage
metadata-field-disc = Disc
metadata-field-file = File
metadata-field-first-played = First played
metadata-field-folder = Folder
metadata-field-gain-album = Album gain
metadata-field-gain-track = Track gain
metadata-field-last-played = Last played
metadata-field-lastfm-listeners = Global listeners
metadata-field-lastfm-loved = Loved on Last.fm
metadata-field-lastfm-plays = Global plays
metadata-field-lastfm-tags = Last.fm tags
metadata-field-lastfm-user-plays = Your scrobbles
metadata-field-lyrics = Lyrics
metadata-field-mb-country = Release country
metadata-field-mb-date = Released
metadata-field-mb-first-release = First released
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Label
metadata-field-missing = Missing
metadata-field-rank = Library rank
metadata-field-recent-plays = Plays (30 days)
metadata-field-sample-rate = Sample Rate
metadata-field-similar = Similar tracks
metadata-field-size = Size
metadata-field-title-sort = Title sort
metadata-field-track = Track
metadata-fields = Fields
    .description = Which fields the sheet lists; a field the track has nothing for reads n/a, and a sort name only shows where it differs
metadata-find-online = Find Metadata Online...
metadata-no-library = No library
metadata-romanize = Romanize
metadata-romanize-needs-dictionary = A kanji name needs the Japanese dictionary. Get it from Settings > Library.
metadata-romanize-sort-names = Romanize Sort Names
metadata-row-borders-description = The hairline under each row of the table
metadata-cover-embedded = Embedded, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Hide Empty Fields
    .description = Leave out a shown field the track has nothing for, instead of listing it as n/a
metadata-loved-no = No
metadata-loved-yes = Yes
metadata-lyrics-plain = Plain
metadata-lyrics-synced = Synced
metadata-missing-none = Nothing
metadata-rank-value = #{ $rank }
metadata-tags-scope-album = (album tags)
metadata-tags-scope-artist = (artist tags)
metadata-track-of = { $track } of { $total }
metadata-value-none = n/a
metadata-details = Details
metadata-details-none = No stored tags
metadata-details-yes = Yes
metadata-details-no = No
metadata-source = Source
    .description = Follow what's playing or selected, or read the library as a whole
metadata-stripes-description = Tint every other row of the table
metadata-preset-tagging = Tagging
metadata-preset-technical = Technical
metadata-preset-listening = Listening
metadata-preset-minimal = Minimal
metadata-preset-overview = Overview

## History panel

history-column-last-played = Last Played
history-live-plays-file = Plays your own copy of this song
history-live-plays-station = Plays the station; your library has no copy of this song
history-empty-never = Every track has been played
history-empty-recent = No listens yet
history-headings = Break the recent list into album runs; Expanded adds the cover and stats
history-title = History
history-view-most = Most Played
history-view-never = Never Played
history-view-recent = Recently Played
history-view-recent-short = Recent
history-play-from = Play From
history-unknown-row = Not in your library; double-click to play it from a plugin
history-finding = Searching { $source } for { $title }
history-not-found = { $source } has no match for { $title }
history-find-failed = Couldn't search { $source }: { $reason }
history-no-plugins = No running plugin can search for this song
history-pick-plugin = Pick a plugin under Play From in this row's menu
history-view-row = View
    .description = Which cut of the listen record the panel shows
history-preset-timeline = Timeline
history-preset-charts = Charts
history-preset-discover = Discover

## Folder tree panel

folder-tree-clear-scope = Clear Folder Scope
folder-tree-collapse-all = Collapse All
folder-tree-collapse-branch = Collapse Branch
folder-tree-cover-art = Cover Art
    .description = Show album art in place of the row icon, on folders or songs
folder-tree-cover-folders = Folders
folder-tree-cover-songs = Songs
folder-tree-empty = No folders in the library yet
folder-tree-expand-branch = Expand Branch
folder-tree-follow-description = Reveal and scroll to the playing track whenever it changes
folder-tree-nonmatch-folders = Non-matching Folders
    .description = Hide the folders with no match, or keep them dim
folder-tree-nonmatch-songs = Non-matching Songs
    .description = Inside a folder that matches, dim the stray songs or hide them
folder-tree-play-folder = Play Folder
folder-tree-play-songs = { $count ->
    [one] Play
   *[other] Play { $count } Songs
}
folder-tree-resume-description = Scroll back to the playing track after you stop browsing
folder-tree-scope-to-folder = Scope Filter to Folder
folder-tree-smooth-description = Glide to the track instead of jumping
folder-tree-stripes-description = Tint every other row so a deep tree scans
folder-tree-title = Tree
folder-tree-preset-covers = Covers
folder-tree-preset-search = Search
folder-tree-preset-now-playing = Now Playing

## Art panel

art-animated = Play an animated cover from the album's folder, like cover.gif, cover.webp or cover.mp4. On Hover plays the one under the pointer, Always also plays the one in front
art-animated-off = Off
art-animated-hover = On Hover
art-animated-always = Always
art-always = Keep the covers pushed back even when nothing plays; only a hovered cover shows in full
art-covers-section = Covers
art-desaturate = Drain every cover but the playing album's to grayscale; hovering brings a cover's color back
art-dim-while-playing = Fade every cover but the playing album's; hovering lights a cover back up
art-disc-style = Disc Style
    .description = Style every cover as a CD or as a vinyl record's label
art-fill-panel = Fill the Panel
    .description = Size the centered cover off the panel's height alone (width when vertical); the side covers run off the edge instead of shrinking it
art-follow-description = Center the playing album whenever the track changes
art-glow = Glow
    .description = Pool the accent color behind the centered cover; with the art tint on it takes the playing album's color
art-label-position = Label Position
    .description = Where the album caption sits: over the top, under the cover, along the bottom, or hidden
art-letter-rail = Jump Rail
    .description = Initials, years or stars along the shelf's edge, whichever the sort order goes by; a click jumps to where that mark starts
art-layout-section = Layout
art-perspective = Perspective
    .description = Turn the side covers at the angle below; off leaves them flat and square, the only mode where cover rounding applies
art-recede = Depth Light
    .description = How lit the deepest cover in the rack is; the covers between it and the center share the distance evenly
art-spacing = Cover Spacing
    .description = How far the first cover on each side sits from the centered one; past the halfway mark it clears the center cover and leaves it room
art-stride = Stack Spacing
    .description = How far apart the covers behind the first one sit; it also sets how far a drag travels per cover
art-visible = Covers Shown
    .description = How many covers stand to each side of the center one; the last one fades out as it goes
art-tilt = Turn Angle
    .description = How far the side covers rotate away from you
art-reflections = Reflections
    .description = Mirror each cover into the floor below the shelf
art-resume-description = Center the playing album again after you stop browsing
art-shadows = Shadows
    .description = A soft shadow under every cover
art-smooth-description = Glide to the album instead of jumping
art-title = Album Carousel
art-vertical-layout = Vertical Layout
    .description = Stack the shelf as a column that scrolls up and down instead of a row
art-preset-gallery = Gallery
art-preset-spotlight = Spotlight
art-preset-browse = Browse
art-preset-jukebox = Jukebox

## Playlists panel

playlists-art-description = The expanded headings' cover tile
playlists-line-height-description = One heading line; it draws inside the rows the block already has, so shrinking a line opens space instead of growing the block
playlists-meta-line = Meta Line
playlists-meta-line-description = What the second row under it shows, the same way
playlists-name-line = Name Line
playlists-name-line-description = What the heading's first row shows, left to right; a spacer or divider splits the sides
playlists-columns = Which track columns show beside the title
playlists-delete = Delete Playlist
playlists-delete-body = The playlist goes and its tracks stay in the library.
playlists-delete-body-service = The playlist is deleted on { $service } as well.
playlists-folder-delete = Delete Folder
playlists-folder-delete-body = Its playlists and folders move to "{ $folder }". No playlist is deleted.
playlists-folder-delete-body-top = Its playlists and folders move to the top level. No playlist is deleted.
playlists-folder-delete-body-empty = The folder is empty.
playlists-refuse-foreign = "{ $name }" only holds tracks from { $source }
playlists-refuse-long = "{ $name }" holds more than { $count } tracks, past what rox sends its service
playlists-refuse-not-offered = "{ $name }" can't be changed that way from rox
playlists-refuse-unread = "{ $name }" hasn't been read whole from its service yet, so its tracks can't be changed
playlists-refuse-failed = An edit to "{ $name }" didn't reach its service, so its tracks can't change until rox has read it again
playlists-refuse-stale = The playlist changed while the edit was being made, so nothing was changed. Try it again.
playlists-refused-service = Couldn't change "{ $name }" on its service: { $reason }
playlists-refused-offline = Couldn't reach the plugin to change "{ $name }". rox reads it back from its service once the plugin runs.
playlists-refused-moved = "{ $name }" no longer matched its service, so rox read it again and didn't send the edit. Make it again if you still want it.
playlists-edit-query = Edit Query...
playlists-empty = No playlists yet, add tracks or use New Playlist
playlists-export-tooltip = Export Playlist
playlists-headings = Break each playlist's tracks into album runs; Expanded adds the cover and stats
playlists-import-tooltip = Import Playlist
playlists-import = Import Playlist...
playlists-imported-fallback = Imported
playlists-new = New Playlist...
playlists-new-smart = New Smart Playlist...
playlists-new-folder = New Folder...
playlists-move-to-folder = Move to Folder
playlists-cut = Cut
playlists-paste = Paste
playlists-top-level = Top Level
playlists-refuse-drag-out = Tracks in a smart playlist can't be dragged out
playlists-refuse-edit-query = Edit the query to change what a smart playlist holds
playlists-refuse-smart-source = A smart playlist takes its tracks from its query
playlists-remove = { $count ->
    [one] Remove from Playlist
   *[other] Remove { $count } from Playlist
}
playlists-rename = Rename...
playlists-reverse-tooltip = Reverse Order
playlists-title = Playlists
playlists-preset-albums = Albums
playlists-preset-classic = Classic
playlists-preset-covers = Covers
playlists-preset-minimal = Minimal

## Queue panel

queue-clear = Clear Queue
queue-empty = Queue is empty
queue-end-stops = Playback stops here, since Keep Playing is off.
queue-end-repeats = The queue starts over from the top, since repeat is on.
queue-end-repeats-track = The playing track repeats until you turn repeat off.
queue-end-drawing = Keep Playing is finding more tracks...
queue-end-list = Near the end, Keep Playing adds more from down the list.
queue-end-random = Near the end, Keep Playing adds more at random.
queue-end-albums = Near the end, Keep Playing adds more albums.
queue-end-similar = Near the end, Keep Playing adds more that sounds like the track you started from.
queue-end-unplayed = Near the end, Keep Playing adds more, never played tracks first.
queue-end-source = Near the end, Keep Playing adds more from the same source.
queue-headings = Break the queue into album runs; Expanded adds the cover and stats
queue-next = Followed By
queue-next-from = Followed By (From { $name })
queue-next-about = These play once the tracks you queued are done. Playing something else replaces them.
queue-next-refill = Followed By (From Keep Playing)
queue-next-refill-about = Keep Playing added these. Playing something else replaces them.
queue-playing-row = Playing Track on Top
    .description = The track that's playing sits above the queue, marked with a play icon
queue-play-now = Play Now
queue-remove = { $count ->
    [one] Remove from Queue
   *[other] Remove { $count } from Queue
}
queue-upcoming-rows = Upcoming Tracks Below
    .description = The tracks that play after the queue sit under it, dimmed
queue-title = Queue
queue-preset-albums = Albums
queue-preset-detailed = Detailed
queue-widget-always-modal = Always Open as a Modal
    .description = Open the queue in a modal every time, instead of jumping to a queue panel that is already open
queue-widget-clear-queue = Clear Queue
queue-widget-more = +{ $count } more
queue-widget-open-on-click = Open Queue on Click
    .description = Click the widget to jump to an open queue panel, or open the queue in a window when none is up
queue-widget-section-click = Click
queue-widget-title = Queue Widget
queue-widget-up-next = Up Next

## Biography panel

biography-active-between = Active { $from } to { $to }
biography-active-since = Active since { $from }
biography-background = Background
    .description = The artist fanart behind the text, dimmed and fading out toward the bottom
biography-background-opacity = Background Opacity
    .description = How strongly the fanart shows through behind the text
biography-bio-fill = Description Fills Available Space
    .description = Stretch biography description to fit the available space
biography-cycle = Cycle Header Images
    .description = Rotate through the artist's banner and fanart in the header with a crossfade, and step through them by hand with the arrows that show on hover
biography-cycle-interval = Cycle Interval
    .description = How long each header image stays before the next fades in
biography-fill-width = Fill Width
    .description = Let a tall header span the full width instead of staying capped and centered
biography-flag = Country Flag
    .description = Show the country as its flag instead of its two-letter code
biography-from-lastfm = From Last.fm
biography-from-plugin = From { $plugin }
biography-header-banner = Banner Strip
    .description = The wide logo strip TheAudioDB keeps for the artist, in the header
biography-header-blur = Fit with Blurred Fill
    .description = With the proportions off, fit the whole image into the band over a blurred wash of itself instead of cropping it
biography-header-fanart = Fanart
    .description = The artist's 16:9 fanarts from TheAudioDB, in the header
biography-header-height = Header Height
    .description = The header band's height in px, and the cap on one kept at its own proportions
biography-header-image = Header Image
    .description = The wide artist banner across the top, or the portrait when there is no banner
biography-header-overlay = Title on Header
    .description = Lay the name, origin, and years over the bottom of the header image instead of below it
biography-hide-empty = Fold Away Without a Biography
    .description = With no track, no artist tag or nothing found for the artist, the panel takes no room, so the panels around it close up
biography-keep-aspect = Keep Aspect Ratio
    .description = Show the header at its own proportions instead of cropping it to fill a band
biography-limit-bio = Limit Description Height
biography-listeners-count = { $count } listeners
biography-looking-up = Looking up { $name }
biography-min-height = Minimum Description Height
biography-name-source = Name From
    .description = Which tag names the artist: the track's own artist, or the album artist for a compilation or a guest-heavy record
biography-no-artist-tag = No artist tag
biography-no-text = No biography on file
biography-not-found = Nothing found for { $name }
biography-plays-count = { $count } plays
biography-profile = Origin and Years
    .description = The country code and the years active, from TheAudioDB
biography-refresh = Refresh
biography-seconds = { $count } s
biography-show-less = Show Less
biography-show-more = Show More
biography-similar-artists = Similar Artists
    .description = Related artists by listening data, as chips: a click turns the sheet to one, and a search glyph on the ones the library holds picks them on the search
biography-similar-heading = Similar artists
biography-stats = Stats
    .description = Listeners and plays on Last.fm, under the name
biography-tags = Tags
    .description = The genre tags as a chip row
biography-title = Biography
biography-top-tracks = Top Tracks
    .description = The most played tracks on Last.fm, with a click playing any the library has and the plus queuing it
biography-top-tracks-count = Track Count
    .description = How many of the top tracks to list
biography-top-tracks-heading = Top tracks
biography-preset-reader = Reader
biography-preset-poster = Poster
biography-preset-discover = Discover
biography-preset-compact = Compact

## Status panel

status-count-albums = { $count ->
    [one] { $count } album
   *[other] { $count } albums
}
status-count-artists = { $count ->
    [one] { $count } artist
   *[other] { $count } artists
}
status-count-genres = { $count ->
    [one] { $count } genre
   *[other] { $count } genres
}
status-count-plays = { $count ->
    [one] { $count } play
   *[other] { $count } plays
}
status-count-selected = { $count } selected
status-count-tracks = { $count ->
    [one] { $count } track
   *[other] { $count } tracks
}
status-readouts = Readouts
    .description = Drag along the bar to reorder; drag between the rows, or use a chip's x and plus, to hide and show
status-scope-selection = Selection
status-title = Status

## Output panel

output-detail-badge = Badge
output-detail-compact = Compact
output-detail-expanded = Expanded
output-detail-label = Detail
    .description = Badge keeps it to a chip with the rest on hover; compact gives the headline a line of its own, for a strip along an edge; expanded adds the reasons beside it, or under it when the panel is too narrow
output-device-name = Device Name
    .description = Name the running device in the headline; off keeps the line to the mode, the rate, and the format
output-file-rate = File Rate
    .description = Confirm the playing file's own rate when nothing is converting it. A conversion is flagged either way, since that's what the warning is about
output-mode-exclusive = Exclusive
output-mode-shared = Shared
output-no-output = No output
output-nothing-playing = Nothing playing
output-pick-another-device = Pick another device, or turn exclusive off
## What the output panel reports the device accepted. The numbers are
## their own message so naming the device doesn't fork the whole line.
output-headline-numbers = { $rate } Hz, { $channels } ch, { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } on { $device }, { output-headline-numbers }
## Why what you're hearing isn't what the toggle says, and what the
## file's own rate is. Each has a full sentence for the expanded panel
## and a fragment for the one-line register. The gain arrives already
## signed and rounded, since a number formatter won't force a +.
output-fell-back-to-shared = Exclusive fell back to shared: { $why }
output-replaygain-levelling = ReplayGain is levelling this file by { $db } dB
output-replaygain-short = ReplayGain { $db } dB
output-rate-resampled = The playing file is { $rate } Hz, resampled to reach the device
output-rate-resampled-short = { $rate } Hz file resampled
output-rate-native = The playing file is { $rate } Hz, so nothing is resampling it
output-rate-native-short = { $rate } Hz file, no resampling
output-start-track-hint = Start a track to see the format the device accepted
output-title = Output

## Track columns

columns-album-artist-sort = Album artist sort
columns-album-sort = Album sort
columns-artist-sort = Artist sort
columns-bits = Bits
columns-bpm = BPM
columns-codec = Codec
columns-cover = Cover
columns-date = Date
columns-fav = Fav
columns-gain = Gain
columns-kbps = Kbps
columns-khz = kHz
columns-name = Name
columns-number = Number
columns-scanned = Scanned
columns-similar = Similar
columns-source = Source
columns-title-sort = Title sort

## Filter panel

filter-add-column = Add Column
filter-add-column-tooltip = Add column
filter-add-button = Add Column Button
    .description = Show the add button at the right of the columns; columns can also be added from the panel's menu
filter-all = All
filter-clear-filters = Clear Filters
filter-clear-selection = Clear Selection
filter-empty = Pick a field to start filtering
filter-over-cap = { $count } more, search to narrow
filter-remove-column = Remove Column

## Query panel

search-chips-below = Below
search-chips-inline = Inline
search-filter-chips = Filter Chips
    .description = Where the box shows the filters in use
search-placeholder = Query the library
search-placeholder-opens = Click to Search

## Playback panel

playback-buttons = Buttons
    .description = Drag along the bar to reorder; drag between the rows, or use a chip's x and plus, to hide and show
playback-continue-down-list = Keep playing, on down the list
playback-continue-off = Keep playing off
playback-continue-weighted = Keep playing, never played first
playback-crossfade-inside-albums = Inside Albums
playback-crossfade-off = Crossfade off
playback-crossfade-tip = Crossfade { $length }
playback-speed-normal = Normal speed
playback-speed-tip = Speed { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Keep Pitch
playback-pitch = Pitch { $pitch }
playback-speed-pitch-tip = Speed { $speed }, pitch { $pitch }
playback-highlight-circle = Circle
playback-highlight-square = Square
playback-hold-draw = { $tip }. Hold to pick a draw
playback-hold-length = { $tip }. Hold to pick a length
playback-hold-speed = { $tip }. Hold to pick a speed
playback-ab-clear = Clear A-B
playback-ab-set-a = Set A
playback-ab-set-b = Set B
playback-ab-tip-a = A at { $a }. Press again to mark B
playback-ab-tip-looping = Repeating { $a } to { $b }
playback-ab-tip-off = Mark the start of a section to repeat
playback-hold-order = { $tip }. Hold to pick an order
playback-loop-off = Loop off
playback-loop-queue = Loop the queue
playback-loop-track = Loop this track
playback-pause = Pause
playback-play-highlight = Play Highlight
    .description = The play button's accent fill: a circle, a soft square, or none
playback-random-draws = Random Button
    .description = What the button plays
playback-random-tip-random = Play a random track
playback-random-tip-similar = Play a track like this one
playback-seek-back-tip = Back 10 seconds
playback-seek-forward-tip = Forward 10 seconds
playback-shuffle-off = Shuffle off
playback-shuffle-random = Shuffle on, random order
playback-shuffle-similar = Shuffle on, similar order
playback-shuffle-albums = Shuffle on, album order
playback-stop-after-armed = Stop after this track, armed
playback-stop-after-tip = Stop after this track
playback-stop-tip = Stop and unload the track
playback-volume-tip-muted = Unmute, { $percent }%. Right-click for the slider
playback-volume-tip-unmuted = Mute, { $percent }%. Right-click for the slider
playback-preset-minimal = Minimal
playback-preset-practice = Practice
playback-preset-discovery = Discovery

## Track info panel

track-info-color-output-chip = Color Output Chip
    .description = Let the chip turn warning colors when the output falls back or resamples. Off keeps it the same muted tone always, and the hover note still explains the state
track-info-cycle-every = Cycle every
    .description = How long each row stays before the fade
track-info-cycle-rows = Cycle Rows
    .description = Show the arrangement's rows one at a time in a single line, fading between them; one row alone reads as itself
track-info-delay = Delay
    .description = How long the line rests at each end before moving again
track-info-marquee = Marquee
    .description = What a line too long for the panel does: crawl and return, or loop without end
track-info-next = Next: { $line }
track-info-opening = Opening { $title }
track-info-open-source = Open { $source }
track-info-open-library-settings = Open Library Settings
track-info-output-fallback = Exclusive output was refused by the device, so playback is running through the shared mixer. The device reported: { $reason }
track-info-output-exclusive = Exclusive { $rate } kHz { $format }
track-info-queue-finished = (queue finished)
expr-problem-stray = unexpected character
expr-problem-unknown = unknown name
expr-problem-arity = wrong number of arguments
expr-problem-unclosed = unclosed bracket
expr-problem-ended = expression ends early
expr-problem-trailing = leftover text
expr-problem-too-deep = nested too deep
expr-problem-too-long = too long
track-info-output-resample-exclusive = This file is { $source } kHz and the card took { $device } kHz, so every sample is being converted on the way out. The device wouldn't run at the file's own rate.
track-info-output-resample-mixer = This file is { $source } kHz and the mixer is running at { $device } kHz, so every sample is being converted on the way out. Exclusive mode would hand the card the file's own rate instead.
track-info-output-resample-exclusive-stream = This stream is { $source } kHz and the card took { $device } kHz, so every sample is being converted on the way out. The device wouldn't run at the stream's own rate.
track-info-output-resample-mixer-stream = This stream is { $source } kHz and the mixer is running at { $device } kHz, so every sample is being converted on the way out. Exclusive mode would hand the card the stream's own rate instead.
track-info-overflow-loop = Loop
track-info-overflow-scroll = Scroll
track-info-queued-count = { $count } queued
track-info-artist-scrobbles = Artist scrobbles: { $count }
track-info-track-scrobbles = Track scrobbles: { $count }
track-info-scrobble-style-text = Text
track-info-scrobble-style-badge = Badge
track-info-scrobble-style-labelled = Labelled badge
track-info-badge-artist = Artist
track-info-badge-track = Track
track-info-row-size = Row { $number } Size
track-info-speed = Speed
    .description = How fast the line crawls
track-info-text-size = Text Size
track-info-preset-ticker = Ticker
track-info-preset-stacked = Stacked
track-info-preset-technical = Technical
track-info-preset-rotating = Rotating

## Playback failures

# Set by the player service, drawn wherever the last failure is: the track
# info line while nothing plays, and the output panel's callout. The reason
# is the far end's own words, so it arrives in the server's language rather
# than this file's.
player-stream-refused = Skipped a track: { $reason }
player-stream-refused-by = Skipped a track from { $source }: { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } isn't running

# A local track that wouldn't play, toasted by the workspace. The headline names
# the track or the folder and the line under it says why, so a long file name
# never hides the reason. player-why-other is the error's own words.
player-failed-skipped = Skipped { $track }
player-failed-run = { $count ->
    [one] Couldn't open { $count } track
   *[other] Couldn't open { $count } tracks in a row
}
player-failed-run-last = Stopped on { $track }. { $reason }
player-failed-folder = Can't reach { $folder }
player-failed-folder-stopped = Stopped on { $track } until the folder is back.
player-failed-retry = Retry
player-why-missing = The file is missing.
player-why-unreachable = Its folder can't be reached.
player-why-denied = rox isn't allowed to read it.
player-why-unsupported = rox can't read this format.
player-why-damaged = The file is damaged.
player-why-other = { $error }


## Seek panel

seek-ending = Ending
    .description = Count down the time left or show the full length
seek-ending-remaining = Remaining
seek-ending-total = Total
seek-playhead = Playhead
    .description = Span the strip's full height, hug the line, or hide it
seek-playhead-full = Full
seek-playhead-line = Line
seek-playhead-max-height = Playhead Max Height
    .description = Cap the full playhead, centered on the line; 0 fills the panel
seek-playhead-off = Off
seek-playhead-width = Playhead Width
    .description = The moving position marker's width
seek-precise = Precise Clocks
    .description = Show milliseconds on the clocks, for timing lyrics by hand
seek-rounding = Rounding
    .description = The line's corner radius, up to a pill at half the thickness
seek-scrobble-marker = Scrobble Marker
    .description = A thin line where the track counts as scrobbled to Last.fm
seek-bookmarks = Bookmarks
    .description = The playing track's bookmarks as chevrons under the line: click one to jump there, right-click to edit it
seek-dash-length = Dash Length
    .description = The lead-in dash's length, with a gap the same size after it
seek-lead-in = Buffer Lead-in
    .description = How the part of a station's buffer that hasn't filled yet is drawn, the stretch left of the tape
seek-lead-in-dashed = Dashed
seek-lead-in-faint = Faint
seek-lead-in-hidden = Hidden
seek-lead-in-sweep = Lead-in Sweep
    .description = A gradient that travels along the part that hasn't filled yet, the way a loading bar's does
seek-section-live = Live
seek-thickness = Thickness
    .description = The track line's height
seek-preset-hairline = Hairline
seek-preset-stacked = Stacked
seek-preset-pill = Pill

## Volume panel

volume-hover-slider = Slider on Hover
    .description = Take the slider out of the row and open it upright under the speaker while the pointer is on the speaker or the percent. Showing the slider in the row again turns this off
volume-pieces = Pieces
    .description = Drag along the bar to reorder; drag between the rows, or use a chip's x and plus, to hide and show. With the percent hidden the speaker's tooltip or the hover slider shows it. Showing the slider turns Slider on Hover off
volume-readout = Readout
    .description = Show the level as a percent or as the decibel gain it applies
volume-readout-decibels = Decibels
volume-readout-percent = Percent
volume-stretch = Stretch
    .description = Let the slider fill the panel instead of capping its width
volume-tip-mute = Mute
volume-tip-mute-level = Mute, { $level }
volume-tip-unmute = Unmute
volume-tip-unmute-level = Unmute, { $level }
volume-preset-fader = Fader
volume-preset-icon-only = Icon Only
volume-preset-hover = Hover Slider

## Shared panel content

content-filter = Filter
content-no-track = No track
content-total-genres = Genres
content-total-time = Total Time

## Shared panel chrome

panel-columns-description = Which track columns show
panel-headings = Headings
panel-jump-to-playing = Jump to Playing
panel-menu-display = Display
panel-title-artists = Artists
panel-title-genres = Genres
panel-title-oscilloscope = Oscilloscope
panel-title-playback = Playback
panel-title-seek = Seek
panel-title-shader = Shader
panel-title-spectrogram = Spectrogram
panel-title-spectrum = Spectrum
panel-title-theme-toggle = Theme Toggle
panel-title-track-info = Track Info
panel-title-volume = Volume
panel-title-vu = VU Meter
panel-title-waveform = Waveform

## Everything else

choice-both = Both
choice-dim = Dim
choice-hide = Hide
composite-add-panel = Add Panel
composite-host-settings = { $host } Settings
composite-move-left = Move Left
composite-move-right = Move Right
composite-remove = Remove
composite-replace = Replace
composite-replace-title = Replace "{ $panel }"?
composite-replace-body = { $count ->
    [one] The panel inside it is removed with it.
   *[other] The { $count } panels inside it are removed with it.
}
composite-remove-from = Remove from { $host }
composite-slot-main = Main panel: { $panel }
composite-nesting-limit = Arrangements nest { $limit } deep at most
composite-kept = { $panel } is nested deeper than { $limit } arrangements, so it isn't shown. It's kept as saved.
group-panel-add-slot = Add Slot
group-panel-move-down = Move Down
group-panel-move-up = Move Up
group-panel-remove-slot = Remove Slot
group-panel-split = Split
    .description = How the group divides its room between its panels
group-panel-side-by-side = Side by Side
group-panel-stacked = Stacked
group-panel-show-titles = Show Titles
    .description = Show the name of each renamed panel as a heading above it
group-panel-title-action = What a click on this heading does
group-panel-titles-note = Only panels with a name of their own are listed here. To add one, open its Panel Settings and fill in Name under Appearance.
group-panel-split-side-by-side = Split Side by Side
group-panel-split-stacked = Split Stacked
group-panel-swap-panels = Swap Panels
group-panel-title = Group
navigation-active-mark = Active Mark
    .description = How the view that's showing stands out: a filled pill, a bar along its edge, or bold text alone
navigation-add = Add View
navigation-add-command = Add Command
navigation-add-divider = Add Divider
navigation-add-end-slot = Add End Slot
navigation-add-heading = Add Heading
navigation-add-pins = Add Pinned
navigation-add-playlists = Add Playlists
navigation-back = Back
navigation-block-pins = Pinned
navigation-block-playlists = Playlists
navigation-case = Letter Case
    .description = Draw the entries' names as written or in capitals
navigation-case-as-written = As Written
navigation-case-upper = Capitals
navigation-col-icon = Icon
navigation-col-name = Name
navigation-col-shows = Shows
navigation-col-shows-tip = The count beside a view, or the list under a heading
navigation-col-strip = On Strip
navigation-command = Command
navigation-count-albums = Albums
navigation-count-artists = Artists
navigation-count-genres = Genres
navigation-count-none = None
navigation-count-playlists = Playlists
navigation-count-tracks = Tracks
navigation-counts = Counts
    .description = Show the count each view names beside it on the rail
navigation-divider = Divider
navigation-edge = Strip Edge
    .description = The edge the strip of views sits on. A side draws a rail, the top or bottom a row of tabs, and None leaves the views to commands
navigation-edge-none = None
navigation-end-size = End Slot Size
    .description = How far the end slot reaches along the strip; 0 fits it to its panel
navigation-entry-count = Count
navigation-entry-hide = Hide from Strip
navigation-entry-icon = Change Icon
navigation-entry-move-down = Move Down
navigation-entry-move-up = Move Up
navigation-entry-remove = Remove
navigation-entry-rename = Rename
navigation-fold = Fold to Icons
navigation-fold-below = Fold Below
    .description = Below this width the rail draws as icons without changing Folded; 0 never folds it
navigation-fold-button = Fold Button
    .description = Show the button at the top of the rail that folds it to icons
navigation-folded = Folded
    .description = Draw the rail as icons only, with each name in a tooltip
navigation-forward = Forward
navigation-heading = Heading
navigation-heading-plus = A + beside it makes a playlist
navigation-icon-own = { $plugin }'s icon
navigation-kind-command = Command: { $command }
navigation-mark-bar = Bar
navigation-mark-pill = Pill
navigation-mark-text = Bold
navigation-more = More Views
navigation-pin = Pin to Navigation
navigation-pin-album = Album
navigation-pin-artist = Artist
navigation-pin-missing = Not in the library
navigation-pin-missing-playlist = Missing playlist
navigation-pin-playlist = Playlist
navigation-pins-empty = Right-click an album, artist or playlist to pin it.
navigation-rail-width = Rail Width
    .description = How wide the rail is when it isn't folded
navigation-section-views = Views
navigation-show-on-strip = Show on Strip
navigation-show-view = Show View
navigation-slot-end = End slot: { $panel }
navigation-step-buttons = Back and Forward
    .description = Show the buttons that step back and forward through the views shown
navigation-title = Navigation
navigation-unfold = Show Names
navigation-unpin = Unpin
navigation-views-intro = Each row is an entry on the strip, in the strip's order. Right-click the strip to add, move or remove entries.
overlay-dim = Dim
    .description = How hard the main panel dims under the revealed overlay
overlay-title = Overlay
overlay-toggle = Toggle overlay
overlay-slot-overlay = Overlay panel: { $panel }
shader-confirm-hint-after = toggles the shader from anywhere.
shader-confirm-hint-before = A shader can make windows hard to use. Revert or close this window to go back to how things were.
shader-confirm-keep = Keep
shader-confirm-question = Keep this screen shader?
shader-confirm-revert = Revert
shader-confirm-window-title = rox - Overlay Shader
slide-add = Add Slide
slide-next = Next Slide
slide-previous = Previous Slide
slide-title = Slide
theme-toggle-to-dark = Switch to the dark theme
theme-toggle-to-light = Switch to the light theme
transport-favourite-add = Add to favourites
transport-favourite-half-here = Favourite here, not on the plugin's service. Click to add it there
transport-favourite-half-there = Favourite on the plugin's service, not here. Click to add it here
transport-favourite-nothing = Nothing to favourite
transport-favourite-remove = Remove from favourites
transport-live = LIVE
transport-live-opening = Connecting to the station
transport-opening-track = Opening the track
transport-waiting-disk = Waiting for the disk
transport-live-reconnecting = The stream dropped; reconnecting
transport-live-dropped = The stream is gone
transport-live-jump = Jump to live
transport-pieces = Pieces
    .description = Drag along a row to reorder and between rows to move; a chip's x and plus hide and show

## Stragglers picked up in the final sweep

duplicates-scanning = Scanning
duplicates-section = Duplicates
about-copyright = Copyright © 2026
signal-name-placeholder = Signal name
signal-add = Add Signal
panel-approve = Approve
panel-turn-off = Turn Off
shader-from-file = From File...
arrange-add-row = Add Row
smart-playlist-name-placeholder = Playlist name
smart-playlist-name-to-save = Name the playlist to save it
panel-new-playlist = New Playlist...
panel-edit-tags = Edit Tags...
panel-edit-cover = Edit Cover Art...
panel-rename-files = Rename Files...
panel-convert = Convert...
panel-catalog-drag-anchor = Drag Anchor
panel-catalog-spacer = Spacer

## Duration and worker phrasing

pace-under-a-minute = under a minute
pace-minutes = { $count ->
    [one] about a minute
   *[other] about { $count } minutes
}
pace-hours = { $count ->
    [one] about an hour
   *[other] about { $count } hours
}
pace-half-hours = about { $value } hours
pace-days = { $count ->
    [one] about a day
   *[other] about { $count } days
}
pace-workers = { $count ->
    [one] { $count } worker
   *[other] { $count } workers
}
tasks-rest-takes = , the rest takes { $estimate }
tasks-measuring-takes = , measuring them takes { $estimate }
tasks-working-out-takes = , working them out takes { $estimate }
tasks-time-left = , { $left } left
tasks-failed-suffix = ({ $count } failed)
## The rest of the pieces a long pass's progress line is built from. The
## caller puts a space in front of each, the same way it already does for
## the skipped suffix, so the separator stays in one place.
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } with no clear beat)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names

panel-title-art-view = Art View
panel-title-artist-grid = Artist Grid
panel-title-genre-grid = Genre Grid
panel-title-biography = Biography
panel-title-cover-art = Cover Art
panel-title-drag-anchor = Drag Anchor
panel-title-drawer = Drawer
panel-title-eq-widget = EQ Widget
panel-title-filter = Filter
panel-title-folder-tree = Folder Tree
panel-title-group = Group
panel-title-history = History
panel-title-lyrics = Lyrics
panel-title-menu = Menu
panel-title-metadata = Metadata
panel-title-output = Output
panel-title-overlay = Overlay
panel-title-playlists = Playlists
panel-title-popover = Popover
panel-title-queue = Queue
panel-title-queue-widget = Queue Widget
panel-title-canvas = Canvas
panel-title-search = Query
panel-title-slide = Slide
panel-title-spacer = Spacer
panel-title-stats-widget = Stats Widget
panel-title-vu-meter = VU Meter
panel-title-window-controls = Window Controls

## Relative time and the output headline

ago-just-now = just now
ago-minutes = { $count }m ago
ago-hours = { $count }h ago
ago-days = { $count }d ago
ago-weeks = { $count }w ago
ago-years = { $count }y ago

## Long spans spelled out, for the library totals. The short clocks stop
## meaning much past a day, so these include the noun.

span-seconds = { $count ->
    [one] { $count } second
   *[other] { $count } seconds
}
span-minutes = { $count ->
    [one] { $count } minute
   *[other] { $count } minutes
}
span-hours = { $count ->
    [one] { $count } hour
   *[other] { $count } hours
}
span-days = { $count ->
    [one] { $count } day
   *[other] { $count } days
}
span-weeks = { $count ->
    [one] { $count } week
   *[other] { $count } weeks
}
span-months = { $count ->
    [one] { $count } month
   *[other] { $count } months
}
span-years = { $count ->
    [one] { $count } year
   *[other] { $count } years
}

## How a span joins its second unit: "3 weeks, 2 days".
span-pair = { $first }, { $second }

## A percentage. The space before the sign is a locale question, not a
## notation one, so each locale spells the whole thing out.
unit-percent = { $value }%
unit-hz = Hz
unit-khz = kHz

settings-audio-output-headline = { $mode }{ $note } on { $device }, { $rate } Hz, { $channels } ch, { $format }
settings-audio-output-experimental =  (experimental)

## ML model catalog

settings-mlmodels-description = { $summary }. { $dim } values per track. { $licence }
settings-mlmodels-on-disk = , { $size } on disk
settings-mlmodels-to-download = , { $size } to download
model-summary-dsp-timbre-1 = Built in, no download. A summary of each track's log-band energy, spectral shape, and onset rate. Coarse next to a trained network, but it needs nothing and it runs everywhere
model-summary-panns-cnn10 = A convolutional network trained on AudioSet to recognize what a sound is. Its 512-value description of a track is far richer than the built-in sketch, at the cost of a 24 MB download and a slower analysis pass
dictionary-summary-lindera-ipadic = The Japanese dictionary behind kanji readings. Without it, kana and hangul still romanize and Chinese still reads as pinyin, but a kanji title is skipped

## Shipped workspaces

# The names stay as written: they are proper names, and `bundle.name` is
# the lookup key. Only (Default) is a word rather than a name.
workspace-shipped-default = (Default)
workspace-shipped-default-blurb = What rox looks like out of the box: translucent surfaces over the desktop, no window chrome, art tinting off. The starting point every other look here is a departure from.
workspace-shipped-catrox-blurb = The foobar2000 skin that started it all, rebuilt: a circular CD render of the cover, the metadata fields down the left, and album-grouped tracks with rating dots.
workspace-shipped-critters-blurb = The whole app as a 1-bit print: an ordered dither over every surface, tones that crush with the sub-bass, and a noise wall that writhes with the song. After Critters for Sale.
workspace-shipped-diffuse-blurb = Just the playing album: the cover and the playback card as one group filling the window, transparent surfaces over the backdrop, seam-free. The library, the queue, and the lyrics wait in a drawer on the right edge, sliding out over the music when the handle is hovered. Monochrome, so the color comes from the covers.
workspace-shipped-evergreen-blurb = A rail of views on the left, the playing track along the bottom, and a column on the right for the cover, the lyrics or the queue. Deep green, with each cover tinting the surfaces and the accent toward its own colour.
workspace-shipped-foobar-blurb = The layout this whole project is an argument with. Opaque panels, artist and album filter columns, a dense track table, and the menubar right where it always was.
workspace-shipped-llama-winamp-blurb = Winamp the way it was: a beveled player deck with an equalizer strip and a playlist docked under it, in a hand-drawn pixel skin. PL puts the playlist away, a wide window docks it alongside, and the mini layout is a one-row shade.
workspace-shipped-metro-blurb = Flat panels and comfortable rows in Segoe UI, with art theming on so the whole palette follows whatever cover is playing.
workspace-shipped-phosphor-blurb = Monospace everything. Consolas, green on black, no cover in search: a terminal that happens to play music.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Presets
milkdrop-built-in = rox - built-in
milkdrop-tuning = Tuning
milkdrop-roots = Preset Folders
milkdrop-roots-col-folder = Folder
milkdrop-add-root = Add Folder
milkdrop-remove-root-tip = Takes this folder off the list. Its files stay on disk.
milkdrop-roots-note = Every Milkdrop panel and the backdrop read presets from these folders.
milkdrop-root-builtin = rox's own folder
milkdrop-root-missing = Folder not found
milkdrop-open-root = Open
milkdrop-manage-folders = Manage Folders...
milkdrop-filter-presets = Filter presets
milkdrop-preset-count = { $count } of { $total } presets
milkdrop-locked = Lock Preset
    .description = Stay on this one: no timed switch, no cut on a beat
milkdrop-duration = Preset Duration
    .description = How long a preset holds before the next one comes up
milkdrop-beat-sensitivity = Beat Sensitivity
    .description = How readily projectM calls something a beat. A quiet mix wants more than a loud one
milkdrop-hard-cuts = Hard Cuts
    .description = Let a loud enough beat cut straight to the next preset
milkdrop-fps = Maximum Frame Rate
    .description = What the render thread aims for. 30 halves what reading each frame back costs
milkdrop-scale = Render Scale
    .description = Render below the panel's own size and upscale. Costs sharpness, saves the same fraction of the readback
milkdrop-tint = Album Color
    .description = Turn the visual's hues toward the playing track's cover art. Zero leaves the preset's own colors alone
milkdrop-fade-duration = Fade Time
milkdrop-idle = When Idle
    .description = What the visual does while playback is paused or stopped. Hold keeps a still frame on screen, even before the first play. Fade takes it down to the panel background and brings it back on play
milkdrop-idle-hold = Hold
milkdrop-idle-fade = Fade
milkdrop-run-focused = Run While Focused
    .description = Keep the visual moving while the panel has focus, playing or not. Off, a held frame stays held even with the panel focused
milkdrop-show-name = Show Preset Name
    .description = Name the preset in the corner for a few seconds when it changes
milkdrop-next = Next Preset
milkdrop-previous = Previous Preset
milkdrop-random = Random Preset
milkdrop-open-folder = Open Presets Folder
milkdrop-rescan = Rescan
milkdrop-rotation = Rotation
    .description = Which presets Next, Previous and the timed switch walk through
milkdrop-rotation-all = All presets
milkdrop-empty = No presets found.
    .description = Drop a pack into the folder below, then hit Rescan. These are the three worth having, all under projectM-visualizer on GitHub.
milkdrop-packs-hint = Drop preset packs in here. The three worth having are presets-cream-of-the-crop, presets-milkdrop-original and presets-milkdrop-texture-pack, all on GitHub under projectM-visualizer.
milkdrop-get-more = Get More Presets
milkdrop-get-more-unpack = Unpack one into the presets folder
milkdrop-get-more-where = Packs on GitHub
milkdrop-packs-title = Presets for rox's own folder
milkdrop-no-gl = Milkdrop couldn't start.
milkdrop-still-starting = Milkdrop is still starting.
milkdrop-still-starting-detail = Waiting on the graphics driver for an OpenGL context.
milkdrop-no-frames = Milkdrop is running but no frame has arrived.
milkdrop-no-frames-detail = Rendering on { $renderer }, { $version }. The console has the details.
milkdrop-favorite = Favorite Preset
milkdrop-favorite-short = Favorite
milkdrop-favorited = Favorited
milkdrop-favorites-only = Favorites Only
milkdrop-rotation-favorites = Favorites ({ $count })
milkdrop-no-favorites = Nothing is starred yet, so this shuffles the whole library. Star a preset from the list, the panel menu, or the Now Showing row.
milkdrop-reveal = Reveal Preset
milkdrop-reveal-short = Reveal
milkdrop-current = Now Showing
milkdrop-no-preset = Nothing loaded yet
milkdrop-color = Colors
    .description = Preset keeps the file's own colors. Palette repaints them in the theme's accent and highlight, plus the cover's colors under song theming. Cover repaints them in the playing cover's own colors, song theming or not. Both leave out the album color
milkdrop-color-preset = Preset
milkdrop-color-palette = Palette
milkdrop-color-cover = Cover
milkdrop-ground = Ground
    .description = Theme lays the visual on the theme's background, printed like ink on a light theme. Dark keeps the preset's own dark ground, whatever the theme
milkdrop-ground-theme = Theme
milkdrop-ground-dark = Dark
milkdrop-name-always = Keep Name On Screen
    .description = Keep the name up the whole time instead of a few seconds
milkdrop-flip-horizontal = Flip Horizontal
    .description = Mirror the visual left to right
milkdrop-flip-vertical = Flip Vertical
    .description = Mirror the visual top to bottom
milkdrop-choose = Choose Preset
milkdrop-picker-title = Choose Preset
milkdrop-picker-backdrop = Backdrop
milkdrop-picker-host = Picking for { $host }
milkdrop-view-tree = Tree
milkdrop-view-grid = Grid
milkdrop-nested = Nested
milkdrop-locate-current = Go to Active
milkdrop-load-preset = Load Preset
milkdrop-unfavorite = Unfavorite Preset
milkdrop-reveal-folder = Reveal Folder
milkdrop-show-controls = Show Controls
    .description = Previous, Next, Random and the favorite star over the visual while the pointer is on the panel
milkdrop-show-frame-rate = Show Frame Rate
    .description = Frames a second in the panel's corner, beside the rate it aims for and the rate the render thread reaches
milkdrop-frame-rate-detail = rendered { $made } of { $target } fps
milkdrop-preset-ambient = Ambient
milkdrop-preset-party = Party
milkdrop-preset-browse = Browse
milkdrop-preset-low-power = Low Power
milkdrop-skipped = { $count ->
    [one] { $count } file in your preset folders isn't a preset rox can play: { $kinds }
   *[other] { $count } files in your preset folders aren't presets rox can play: { $kinds }
}
milkdrop-skipped-archive = Unpack an archive into the folder to list the presets inside it.
milkdrop-empty-picker = rox plays Milkdrop presets, which are .milk files. Put them in the presets folder, loose or in folders of their own, or add a folder you already keep them in. They're listed when you come back to this window.
milkdrop-scanning = Looking for presets
milkdrop-preset-failed = { $name } didn't load
milkdrop-preset-missing = The file is no longer in its folder.
milkdrop-empty-panel = No presets yet. Click to add some.
milkdrop-note-warp = Its warp shader didn't compile, so it runs without one.
milkdrop-note-composite = Its composite shader didn't compile, so it runs on a plain one.
milkdrop-note-texture = { $count ->
    [one] It uses a texture named { $names } that isn't in your textures folder.
   *[other] It uses textures named { $names } that aren't in your textures folder.
}
milkdrop-note-texture-where = rox looks in { $folder } and in any folder named textures inside your preset folders, for a .jpg, .png, .bmp, .tga or .dds file with that name.
milkdrop-open-textures = Open Textures Folder

## Source tree

panel-catalog-source-tree = Source Tree
panel-title-source-tree = Source Tree
source-tree-source = Source
    .description = The plugin source the tree lists. Picking a node shows its page in an External Sources panel on the same source.
source-tree-node-failed = Couldn't open it
source-tree-reload = Reload
source-tree-title = { $source } Tree
source-tree-cut = The tree stops at { $count } nodes, so the rest isn't listed

## Source browser

panel-catalog-source-browser = External Sources
panel-title-source-browser = External Sources
source-browser-title = External Sources
source-browser-search = Search
source-browser-home = Home
source-browser-show-home = Show the Home Page
    .description = Lists the source's home page under its collections and other places, so it opens without a click. Off, it's one more place on the list.
source-browser-show-notice = Show the Source's Notice
    .description = The line a plugin puts over its pages to say something about them. Off hides it. A notice asking for a setting, or one on a page with nothing else, shows either way.
source-browser-hide-notice = Hide
source-browser-results = Results for { $query }
source-browser-empty = Nothing here
source-browser-pick = Choose a Source
source-browser-no-sources = No plugin source is running.
source-browser-failed = { $source } couldn't answer
source-browser-plugins-off = Plugins are switched off
source-browser-switched-off = { $source } is switched off
source-browser-changed = { $source } changed on disk. Switch it on again to approve the change
source-browser-missing = { $source } is gone from the plugins folder
source-browser-cant-load = { $source } can't load. The Plugins page says why
source-browser-stopped = { $source } stopped after repeated crashes. Switch it off and on again
source-browser-open-plugins = Open Plugins
source-browser-open-link = Open Link
source-browser-jump-to-playing = Jump to Playing
source-browser-go-to = Go to
source-browser-go-to-album = Album
source-browser-go-to-artist = Artist
source-browser-similar-failed = Couldn't play anything similar to { $title }
source-browser-now-playing = Now Playing
source-browser-up-next = Up Next
source-browser-sorted-first = Sorted the first { $count } rows
source-browser-node-empty = It lists no tracks
source-browser-pick-failed = Couldn't get these tracks ready to play
source-browser-add-to-library = Add to Library
source-browser-remove-from-library = Remove from Library
panel-stop-keeping = Stop Keeping { $title }
panel-stop-keeping-failed = Couldn't stop keeping { $title }
source-browser-save-failed = Couldn't add these tracks to the library
source-browser-unsave-failed = Couldn't take these tracks out of the library
source-browser-sync-failed = Couldn't sync { $title }
source-browser-sync = Keep in the library. Its tracks join your library and stay in step as it changes
source-browser-synced = Kept in the library. Click to stop keeping it
source-browser-library = Library
source-browser-library-kept = Kept collections
source-browser-library-added = Added one at a time
source-browser-library-empty = Nothing from { $source } is in the library yet. Keep a collection or add tracks to see them here
source-browser-track-save = Add to the library
source-browser-track-saved = In the library. Click to take it out
source-browser-track-kept = In the library as part of a kept collection
source-browser-members = { $count ->
    [one] { $count } track
   *[other] { $count } tracks
}
source-browser-play = Play
source-browser-play-count = Play { $count } Tracks
lastfm-import-blocked-running = An import is already running
lastfm-import-blocked-no-key = This build has no API key to ask with
lastfm-no-key = Last.fm needs an API key and this build has none. Add your own in Settings, under Integrations.
lastfm-import-blocked-no-account = Connect a Last.fm account first

## Canvas

canvas-panel-title = Canvas
canvas-tree-grid = Grid, { $name }
canvas-image-missing = Missing image: { $asset }
canvas-inspector-title = Canvas
canvas-inspector-toggle = Show or hide the inspector
canvas-inspector-items = Items
canvas-menu-section-items = Canvas Items
canvas-menu-image = Image
canvas-menu-text = Text
canvas-menu-shader = Shader
canvas-menu-target = Render Target
canvas-menu-empty-grid = Empty Grid
canvas-menu-group = Group
canvas-menu-objects = Objects
canvas-menu-add = Add
canvas-menu-show-inspector = Show Inspector
canvas-menu-select-all = Select All
canvas-menu-items-selected = { $count ->
    [one] { $count } Item
   *[other] { $count } Items
}
canvas-menu-panel = { $panel } Panel
canvas-menu-change-panel = Change Panel
canvas-menu-choose-panel = Choose Panel
canvas-menu-add-tab = Add Tab
canvas-menu-change-image = Change Image
canvas-menu-edit-text = Edit Text
canvas-menu-renderer = Renderer
canvas-menu-rename = Rename
canvas-menu-hide = Hide
canvas-menu-show = Show
canvas-menu-lock = Lock
canvas-menu-unlock = Unlock
canvas-menu-arrange = Arrange
canvas-menu-export-object = Export Object...
canvas-menu-canvas-panel = Canvas Panel
canvas-menu-edit-canvas = Edit Canvas
canvas-new-grid = Grid
canvas-new-group = Group
canvas-new-shader = Shader
canvas-new-text = Text
canvas-inspector-add = Add to Canvas
canvas-inspector-panel = Canvas Panel
canvas-grid-panels = Panels
canvas-grid-panels-menu = Panel Menu
canvas-grid-empty = No panel yet
canvas-add-file = Add File...
canvas-add-image-failed = Couldn't add the image
canvas-add-image-not-image = That file isn't an image rox can show.
canvas-stage = Stage
canvas-stage-size = Size
canvas-stage-fit = Fit
canvas-fit-anchor = Anchor
canvas-fit-contain = Contain
canvas-fit-cover = Cover
canvas-camera = Camera
canvas-camera-fov = Field of View
canvas-camera-parallax = Parallax
canvas-signals = Signals
canvas-idle = When Music Stops
    .description = Paused, stopped or at the end of the queue. Rest puts every item back at its own settings. Hold keeps each one where the music left it.
canvas-idle-rest = Rest
canvas-idle-hold = Hold
canvas-item-anchor = Anchor
    .description = The point of the item that stays put when the stage changes size. Ctrl-drag its marker or a handle to move it, and the item stays where it is.
canvas-item-width = Width
canvas-item-height = Height
canvas-length-units = Units
canvas-length-percent = Percent
canvas-item-rotation-x = Rotation X
canvas-item-rotation-y = Rotation Y
canvas-item-rotation-z = Rotation Z
canvas-item-scale = Scale
canvas-item-pivot = Pivot
    .description = The point the item turns and scales about. Drag its ring to move it, and the item stays where it is. Hold Shift to snap it to a corner, an edge or the middle.
canvas-item-pivot-x = Pivot X
canvas-item-pivot-y = Pivot Y
canvas-item-pivot-centre = Centre
canvas-item-opacity = Opacity
canvas-item-flat-note = Live panels can't turn or scale, since rox draws them as regular interface. Size resizes them.
canvas-bring-forward = Bring Forward
canvas-send-back = Send Backward
canvas-order = Order
canvas-bring-to-front = Bring to Front
canvas-send-to-back = Send to Back
canvas-align-to-stage = Align to the Stage
canvas-align-to-group = Align to the Group
canvas-align-left = Align Left
canvas-align-center-x = Centre Horizontally
canvas-align-right = Align Right
canvas-align-top = Align Top
canvas-align-center-y = Centre Vertically
canvas-align-bottom = Align Bottom
canvas-align-fill = Fill
canvas-align-fit = Fit Inside
canvas-align-turned = A turned item lines up by its box before the turn.
canvas-group = Group
canvas-ungroup = Ungroup
canvas-delete = Delete
canvas-image-asset = Image
canvas-image-fit = Fit
canvas-image-fit-contain = Contain
canvas-image-fit-cover = Cover
canvas-image-fit-stretch = Stretch
canvas-image-pixelated = Pixelated
    .description = Keeps hard pixel edges when the image is drawn at a different size, for pixel art. Off, it's smoothed.
canvas-image-slice = Nine-Slice
    .description = Insets in the image's own pixels. The corners keep their size, the edges stretch along their side and the middle stretches both ways. A sliced image fills its box.
canvas-image-slice-left = Left
canvas-image-slice-top = Top
canvas-image-slice-right = Right
canvas-image-slice-bottom = Bottom
canvas-length-limits = Limits
    .description = In units, the least and the most this side can be. Empty is no limit.
canvas-length-min = Minimum
canvas-length-max = Maximum
canvas-length-no-limit = None
canvas-key-undo = Undo
    .description = Take back the last edit to the canvas, queue or playlists in focus
canvas-key-redo = Redo
    .description = Put back the edit that was just undone
canvas-key-delete = Delete Canvas Item
    .description = Remove the selected item and everything it holds
canvas-key-group = Group Canvas Item
    .description = Wrap the selected item in a new group
canvas-key-ungroup = Ungroup Canvas Items
    .description = Lift a group's items out and drop the group
canvas-key-nudge-left = Nudge Item Left
    .description = Move the selected item one unit left
canvas-key-nudge-right = Nudge Item Right
    .description = Move the selected item one unit right
canvas-key-nudge-up = Nudge Item Up
    .description = Move the selected item one unit up
canvas-key-nudge-down = Nudge Item Down
    .description = Move the selected item one unit down
canvas-key-nudge-left-far = Nudge Item Far Left
    .description = Move the selected item ten units left
canvas-key-nudge-right-far = Nudge Item Far Right
    .description = Move the selected item ten units right
canvas-key-nudge-up-far = Nudge Item Far Up
    .description = Move the selected item ten units up
canvas-key-nudge-down-far = Nudge Item Far Down
    .description = Move the selected item ten units down
canvas-key-step-out = Step Out of Selection
    .description = Select the group holding the item, then nothing. During a drag, cancel it and put the item back
canvas-shader-off = Shader off
canvas-shader-empty = No shader picked
canvas-shader-flat-note = This shader reads the screen, an image or its own last frame, or runs more than one pass, so it stays flat.
canvas-item-position-x = Position X
canvas-item-position-y = Position Y
canvas-item-position-z = Position Z
canvas-item-sway = Sway
    .units = How far a full signal moves it, in units.
    .degrees = How far a full signal turns it, in degrees.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Where it sits at silence, as a share of the item's sway on this axis, counted from the slider's own value
canvas-route-sway-loud = Where it goes at full signal; 100% is the whole sway, below Quiet swings the other way
canvas-route-stacked = Every route here counts. Offsets add up, and shares of a setting multiply.
canvas-place-aspect = Keep Shape
    .description = Holds the box at this width over height, sized from the width and height above and placed by the anchor
canvas-place-sizing = Shape Sizing
    .description = Fit keeps the whole box inside the width and height above. Fill covers them, and what hangs over the group or stage around it is cut off.
canvas-place-sizing-fit = Fit
canvas-place-sizing-fill = Fill
canvas-place-aspect-picture = From Picture
canvas-place-link = Link Width and Height
    .description = Typing either side scales the other to keep the box's shape, and dragging a handle keeps it too. Shift turns that around for one drag. Alt resizes from the middle.
canvas-section-arrange = Arrange
canvas-section-position = Position
canvas-section-size = Size
canvas-section-rotation = Rotation
canvas-section-look = Look
canvas-section-visibility = Visibility
canvas-section-pointer = Pointer
canvas-section-state = State
canvas-length-both = Both
canvas-stack = Stack Items
    .description = Lays the group's items out one after another, each at its own size. Their x and y then move them from there.
canvas-stack-axis = Direction
canvas-stack-axis-y = Down
canvas-stack-axis-x = Across
canvas-stack-gap = Gap
canvas-stack-justify = Placement
    .description = Where the run of items sits along the direction
canvas-stack-align = Alignment
    .description = Where each item sits across the direction
canvas-stack-start = Start
canvas-stack-center = Centre
canvas-stack-end = End
canvas-stack-overflow = The items run { $units } units past the group. Nothing shrinks to fit.
canvas-stack-offset-note = In a stack, x and y move this item from where the stack puts it. The anchor doesn't place it.
canvas-stack-align-off = { $tool } is off: the group's stack places this item along that axis
canvas-stack-padding = Padding
    .description = Units the items keep in from the group's edges: left, top, right, bottom
canvas-stack-between = Spread
canvas-stack-reverse = From the End
    .description = Runs the items from the far end, the first one there
canvas-stack-grow = Grow
    .description = This item's share of the room the stack has left along its direction, 0 for none. It grows from its own size, and its limits and shape still hold.
canvas-stack-margin = Margin
    .description = Units before and after this item along the stack, added to the gap
canvas-stack-align-self = Alignment
    .description = Where this item sits across the stack
canvas-stack-align-self-stack = Stack's
canvas-stack-grow-held = Grow sets this side: the stack gives the item its share of the room left
canvas-stack-hug = Fit to Items
    .description = The sides that take their size from the items: along the direction, the run of items with their gaps and margins, and across it, the widest item. Each adds the padding.
canvas-stack-hug-none = Off
canvas-stack-hug-along = Along
canvas-stack-hug-across = Across
canvas-stack-hug-held = Fits its items: the group's size on this side follows what it holds
canvas-stack-hug-fraction = The group fits its items on this side, so a fraction of it counts as zero here
canvas-item-on-click = On Click
    .description = Runs when the item is clicked outside design mode.
canvas-item-on-click-none = Nothing
canvas-text = Text
canvas-text-font = Font
canvas-text-size = Size
canvas-text-color = Color
canvas-objects-empty = No objects installed
canvas-export-object = Export Object
canvas-object-export-title = Export "{ $name }" as an object
canvas-object-export-hint = The card is saved in the file, so anyone you share the object with sees it
canvas-object-name = Name
canvas-object-name-placeholder = What it's called
canvas-object-description-placeholder = What it is
canvas-object-exported = Exported { $name }
canvas-object-export-failed = Couldn't export { $name }
canvas-object-place-body = It goes in at the middle of the stage. Undo takes it back out.
canvas-object-remove-body = This deletes the installed object and leaves every canvas it was placed on as it is.
canvas-object-heavy = Unpacks to { $size } MB, larger than most objects
canvas-object-shaders-body = Approving lets them run on this machine. Placed without approval, each shader stays off and asks for approval where it sits.
canvas-object-place = Place
canvas-object-approve-place = Approve and Place
canvas-object-place-failed = Couldn't place { $name }
canvas-object-add-failed = Couldn't add { $file }
canvas-object-needs-canvas = Added { $name }. Objects go onto a canvas, and this layout has none yet.
canvas-weight-empty = Nothing on this canvas yet. Add an item with the + above.
canvas-weight-items = { $count ->
    [one] Draws { $count } item
   *[other] Draws { $count } items
}
canvas-weight-tally = { $items }: { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = { $count ->
    [one] { $count } panel grid
   *[other] { $count } panel grids
}
canvas-weight-grids-moving = { $count ->
    [one] { $count } panel grid, moving
   *[other] { $count } panel grids, { $moving } of them moving
}
canvas-weight-shaders = { $count ->
    [one] { $count } shader item
   *[other] { $count } shader items
}
canvas-weight-surfaces = { $count ->
    [one] { $count } panel shader
   *[other] { $count } panel shaders
}
canvas-weight-depth = { $count ->
    [one] nested { $count } level deep
   *[other] nested { $count } levels deep
}
canvas-weight-many-grids = Grid items: { $count }, more than draws smoothly
canvas-weight-many-shaders = Panel and window shaders: { $count }, more than draws smoothly
canvas-case-show = Show
canvas-case-same-image = Same image
canvas-case-same-color = Same color
canvas-case-preview = Preview this case on the canvas
canvas-target-renderer = Renderer
canvas-target-renderer-none = None picked
canvas-target-not-installed = { $id }, not installed
canvas-target-renderer-off = { $label }, switched off
canvas-target-renderer-broken = { $label }, can't run
canvas-target-resolution = Resolution
canvas-target-pixels-wide = Width in Pixels
canvas-target-pixels-high = Height in Pixels
canvas-target-size = Size
    .description = Following the item, it draws at the item's size on screen times the render scale, and a renderer that can resize keeps up without starting again. Fixed draws at the pixels below
canvas-target-size-follow = Follow the Item
canvas-target-scale = Render Scale
    .description = Its pixels as a share of its size on screen. Higher is sharper and costs more
canvas-target-fit = Fit
    .description = When the picture's shape isn't the box's: Contain shows all of it with bands, Cover fills the box and crops, Stretch fills it and squeezes
canvas-target-settings = Renderer Settings
    .description = What this renderer lets you set, named in its own words
canvas-target-rests = Pause With the Music
    .description = While the music is paused or stopped, hold the last frame and run nothing until it plays again
canvas-target-panel-frame-rate = Show Frame Rate
    .description = Frames a second in the panel's corner, beside the rate the renderer sends at and the frames rox threw away as torn or refused
canvas-target-frame-rate-detail = sent { $sent } fps, { $torn } torn, { $refused } refused
canvas-target-prompt = Explain When Empty
    .description = Outside design mode, with no picture, it says why in its box and offers the fix, such as picking a renderer. Off leaves it blank
canvas-target-status = Status
canvas-target-starting = Starting
canvas-target-retrying = Couldn't start, trying again: { $error }
canvas-target-running = Running
canvas-target-paused = Paused while it's hidden or off the stage
canvas-target-resting = Paused while the music is paused or stopped
canvas-target-stopped = Stopped
canvas-target-refused-missing = Stopped: no renderer with this id is installed
canvas-target-refused-broken = Stopped: the renderer doesn't load. The Renderers page says why
canvas-target-refused-not-renderer = Stopped: the package with this id isn't a renderer
canvas-target-refused-not-approved = Stopped: it's new or changed on disk, and needs switching on again
canvas-target-refused-never = Stopped: it hasn't been switched on yet
canvas-target-refused-tier = Stopped: this system now sandboxes it differently than when it was switched on, and it needs switching on again
canvas-target-refused-off = Stopped: it's switched off
canvas-target-refused-stopped = Stopped after it quit five times in ten minutes
canvas-target-refused-size = Stopped: a renderer draws from { $min_width } by { $min_height } up to { $max_width } by { $max_height } pixels
canvas-target-refused-start = Stopped: it couldn't start. { $error }
canvas-target-share-choice = { $name } (from { $system })
canvas-target-share-absent = { $name }, not sending now
canvas-target-share-asks = "{ $name }" comes from another program through { $system }. Showing it opens that program's picture inside rox
canvas-target-share-agree = Show It
canvas-target-share-waiting = Waiting for "{ $name }": no program is sending it right now
canvas-target-share-own = rox sends "{ $name }" itself, so it isn't shown here
canvas-target-share-other-card = Stopped: "{ $name }" is drawn on another graphics card, and rox opens it only on the card rox draws on
canvas-target-share-too-large = Stopped: "{ $name }" is { $width } by { $height } pixels, past the limit of { $max } on a side
canvas-target-share-device-lost = Stopped: the graphics device reading "{ $name }" stopped answering
canvas-target-share-failed = Stopped: "{ $name }" can't be read. { $error }
canvas-target-start-again = Start Again
canvas-target-switch-on = Switch On...
canvas-target-open-settings = Open Renderers Settings
canvas-target-signals = Signals
canvas-target-signals-missing = Not in the pool yet: { $signals }
canvas-target-signals-add = Add Signals
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Add the signals { $name } follows?
canvas-target-signals-body = The pool doesn't have these yet. Once they're added, the Signals window can change or delete them.
canvas-target-signals-not-now = Not Now
canvas-target-signals-confirm = Add
canvas-target-panel-empty = No renderer picked
canvas-target-panel-pick = Pick a Renderer
canvas-target-panel-none = No renderers are installed
canvas-target-panel-renderer = Renderer
    .description = The program that draws in this panel
canvas-target-panel-sizing = Size
    .description = A fixed resolution, or the panel's own size times the render scale. A renderer that can resize follows the panel without starting again
canvas-target-panel-fixed = Fixed
canvas-target-panel-match = Follow the Panel
canvas-target-panel-size = Width and Height in Pixels
canvas-weight-targets = Render targets { $count }, { $megapixels } megapixels
canvas-weight-heavy-targets = Render targets: { $megapixels } megapixels, more than draws smoothly
canvas-weight-heavy-targets-following = Render targets: { $megapixels } megapixels, more than draws smoothly. Following their item and not counted until they draw: { $count }

## Add-ons

addons-window-title = Add-ons
menu-addons = Add-ons
keymap-open-addons = Add-ons
    .description = Browse workspaces, renderers and plugins to install
keymap-browse-workspaces = Browse Workspaces
    .description = See every workspace with its preview, and apply, export or delete one
addons-placeholder = Search by name, author, summary or tag
addons-tab-all = All
addons-tab-workspaces = Workspaces
addons-tab-plugins = Plugins
addons-tab-updates = Updates
addons-kind-workspace = Workspace
addons-kind-plugin = Plugin
addons-kind-object = Object
addons-loading = Loading add-ons
addons-unreachable = Couldn't reach Add-ons
addons-saved-copy = Couldn't reach Add-ons. This is the last saved list.
addons-local-only = Couldn't reach Add-ons. This list has only what's on this computer.
addons-retry = Retry
addons-empty = Nothing here yet
addons-none = Nothing in Add-ons matches "{ $text }"
addons-more = Showing the first { $shown }. Search to narrow it down.
addons-pick = Pick a package to see it here
addons-by = by { $author }
addons-installed = Installed
addons-install = Install
addons-update = Update
addons-update-available = Update available
addons-cancel = Cancel
addons-downloading = { $done } of { $total }
addons-busy = { $name } is still installing
addons-install-failed = Couldn't install: { $reason }
addons-installed-quiet = Installed. Open a rox window to use it.
addons-record-loading = Loading the details
addons-record-failed = Couldn't load the details: { $reason }
addons-version = Version
addons-published = Published
addons-license = License
addons-size = Size
addons-size-from = { $size } from { $host }
addons-downloads = Downloads
addons-stars = Stars
addons-platforms = Platforms
addons-runs-on = Runs on { $platforms }
addons-tags = Tags
addons-needs = Needs
addons-homepage = Homepage
addons-notes = In this version
addons-link-unknown = There's no package called { $id } in Add-ons
addons-link-too-new = { $name } needs a newer rox than this one
addons-why-no-connection = no connection to the server
addons-why-timed-out = the server took too long to answer
addons-why-refused = the server refused the request ({ $status })
addons-why-redirected = the server sent a redirect, and rox doesn't follow one here
addons-why-too-large = the answer from Add-ons is larger than rox accepts
addons-why-wrong-size = the download wasn't the size Add-ons lists
addons-why-wrong-checksum = the download didn't match the checksum Add-ons lists
addons-why-cancelled = the install was cancelled
addons-why-unreadable = the answer from Add-ons couldn't be read ({ $detail })
addons-why-no-index = Add-ons hasn't loaded yet
addons-why-no-package = there's no package called { $id } in Add-ons
addons-why-too-new = it needs rox v{ $version } or newer
addons-why-busy = another install is still running
addons-why-not-package = the download isn't a package rox can read ({ $detail })
addons-why-interrupted = the install stopped before it finished
addons-updates-chip = { $count ->
    [one] { $count } Add-on Update
   *[other] { $count } Add-on Updates
}
addons-updates-chip-tip = Newer versions of what you installed from Add-ons

## Hover and pressed looks on canvas click items, time routes and route curves.

canvas-look-hover = While Hovered
canvas-look-pressed = While Pressed
canvas-look-preview = Preview this look on the canvas
canvas-weight-animates = Time routes: { $count }. The canvas keeps redrawing while visible, even with the music stopped.
route-time = Time
route-time-note = Follows the canvas's own clock, not the music, and keeps the canvas drawing while it shows
route-time-period = Period
    .description = Seconds for one full cycle
route-time-shape = Shape
route-time-shape-sine = Sine
route-time-shape-triangle = Triangle
route-time-shape-saw = Saw
route-time-phase = Phase
    .description = Where in the cycle it starts, so items on one period don't move together
route-time-low = Low
    .description = Where the bottom of the wave puts it
route-time-high = High
    .description = Where the top of the wave puts it
route-curve = Curve
    .description = How the reading bends between its two ends
route-curve-linear = Linear
route-curve-ease-in = Ease In
route-curve-ease-out = Ease Out
route-curve-ease-in-out = Ease In and Out
route-curve-power = Exponent
unit-seconds = { $value } s

## Canvas multi-selection

canvas-key-select-all = Select All Canvas Items
    .description = Select every item beside the selected one, or every item on the stage
canvas-set-count = { $count ->
    [one] One item selected
   *[other] { $count } items selected
}
canvas-set-mixed = Mixed
canvas-set-visible = Visible
canvas-align-to-selection = Align to the Selection
canvas-align-tip-stage = { $tool }, against the stage
canvas-align-tip-group = { $tool }, against its group
canvas-align-tip-selection = { $tool }, against the selection's bounds
canvas-distribute-x = Distribute Horizontally, with equal gaps
canvas-distribute-y = Distribute Vertically, with equal gaps

## Reduce Motion

settings-appearance-high-contrast = High Contrast
    .description = Controls outlines buttons, switches and sliders. Colors sets the theme's text, borders and accent further apart from its background
settings-appearance-high-contrast-off = Off
settings-appearance-high-contrast-controls = Controls
settings-appearance-high-contrast-colors = Colors
settings-appearance-high-contrast-both = Both
settings-appearance-reduce-motion = Reduce Motion
    .description = Hold decorative motion still: canvas items that drift on a time route rest where they start, and hover looks switch without easing. Follow the System takes the desktop's reduced-motion preference
    .keywords = animation motion accessibility still drift
settings-appearance-reduce-motion-plain = Reduce Motion
    .description = Hold decorative motion still: canvas items that drift on a time route rest where they start, and hover looks switch without easing
    .keywords = animation motion accessibility still drift
settings-appearance-reduce-motion-system = Follow the System
settings-appearance-reduce-motion-on = On
settings-appearance-reduce-motion-off = Off
canvas-weight-held-still = Time routes: { $count }, held still by Reduce Motion, so this canvas draws only when something else changes
canvas-case-look-hover = While Hovered in This Case
canvas-case-look-pressed = While Pressed in This Case
canvas-state-heading-player = Player
canvas-state-heading-track = Playing Track
canvas-state-heading-canvas = Canvas
canvas-state-heading-app = App
canvas-state-track-title = Track Title
canvas-state-track-artist = Track Artist
canvas-state-track-albumartist = Track Album Artist
canvas-state-track-album = Track Album
canvas-state-track-track = Track Number
canvas-state-track-year = Track Year
canvas-state-track-genre = Track Genre
canvas-state-track-station = Station Name
canvas-state-track-source = Track Source
canvas-state-track-format = Track Format
canvas-case-field-empty = Empty
canvas-case-field-present = Filled
canvas-state-art = Cover Art
canvas-case-art-present = Has Art
canvas-case-art-none = No Art
canvas-state-shape = Canvas Shape
canvas-case-shape-wide = Wide
canvas-case-shape-tall = Tall
canvas-case-place = Place
canvas-case-stack = Stack
canvas-case-own = Its own here
canvas-case-items = The item's
canvas-case-reset = Reset
canvas-case-place-hint = Preview this case, then move or resize the item to give it a place of its own here.
canvas-state-add = Add State
    .description = Follows one more state at the same time. A case can then name a value for each.
canvas-state-also = Also Follows
canvas-case-any = Any
canvas-case-add = Add Case
canvas-case-remove = Remove this case
canvas-case-number = Case { $n }
canvas-case-rule = Of the cases that fit, the one naming the most values shows. A tie goes to the earlier one.
canvas-ease-by-state = Default for what changed
canvas-item-hit = Takes the Pointer
    .description = Where a click lands on this item outside design mode. Let through, the pointer goes on to whatever is behind it.
canvas-hit-box = Whole box
canvas-hit-off = Lets it through
canvas-hit-picture = Its picture
canvas-ease = Case Change
    .description = How long the item eases into a new case outside design mode.
canvas-ease-default = Default ({ $ms } ms)
canvas-ease-cut = Cut
canvas-ease-ms = { $ms } ms
canvas-visibility-show = Show
    .description = Outside design mode, the item can stay hidden until the pointer calls it up.
canvas-visibility-always = Always
canvas-visibility-hovered = While Hovered
canvas-visibility-moving = While the Pointer Moves
canvas-visibility-area = Hover Area
canvas-visibility-area-item = The Item
canvas-visibility-area-canvas = The Whole Canvas
canvas-visibility-hidden = When Hidden
    .description = Its opacity until then. At 0% it isn't drawn and clicks go to whatever is behind it.
canvas-visibility-fade-in = Fade In
canvas-visibility-fade-out = Fade Out
canvas-visibility-hide-after = Hide After
canvas-visibility-hide-after-hovered = How long it stays once the pointer has left.
canvas-visibility-hide-after-moving = How long it stays once the pointer has come to rest.
canvas-visibility-effect = Effect
canvas-visibility-effect-fade = Fade
canvas-visibility-effect-slide = Fade and Slide
canvas-visibility-preview = Play the fade on the canvas, then point at the item to bring it back

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Renderers
addons-kind-renderer = Renderer
addons-install-failed-from = Couldn't install from { $host }: { $reason }
addons-installed-from-file = Installed from a file
addons-why-not-a-package = the download isn't a package rox can read
addons-tier-sandboxed = Sandboxed
addons-tier-network = Sandboxed, uses the network
addons-tier-folders = Sandboxed, reads your folders
addons-tier-network-folders = Sandboxed, uses the network and your folders
addons-tier-unconfined = Runs with your permissions
addons-tier-unknown = Doesn't say whether it's sandboxed
addons-tier-here = Runs with your permissions here
addons-runs-unknown = Its listing doesn't say whether it's sandboxed. It may run with your permissions.
addons-hosts = Connects to { $hosts }
addons-hosts-more = { $hosts } and { $more } more
addons-no-sandbox-here = rox has no sandbox on this system. These run with your permissions.
addons-source = Source
addons-sandboxed-only = Sandboxed only
addons-compatible = Runs on this computer
addons-sort = Sort
addons-sort-name = Name
addons-filters = Filters
addons-hide-local = Hide what's only on this computer
addons-view-filtered = { $sort }, filtered
addons-filtered = The filters hide everything here
addons-hidden = { $count ->
    [one] The filters hide one
   *[other] The filters hide { $count }
}
addons-rows-tip = Cozy or compact rows
addons-website-tip = Open the add-ons website, with the steps to add your own
addons-no-build-why = No build for { $platform }. It runs on { $platforms }.
addons-no-build-none = No build for { $platform }.
addons-unstable = Unstable on { $platform }: { $note }
addons-update-wider-mark = Asks for more
addons-update-wider = This update asks for more than the version you have:
addons-wider-hosts = More hosts than the version you have
addons-update-changed = This update changes how it runs. It doesn't ask for anything new. The version you have: { $was }
addons-update-uncompared = rox can't tell whether this update asks for more than the version you have.
addons-no-listings = No add-on listings are set in Settings. This list has only what's on this computer.
addons-unreached-saved = Couldn't reach { $host }. Its packages are from the last saved list.
addons-unreached-missing = Couldn't reach { $host }. Its packages aren't listed.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Refresh the listings
addons-refresh-running = Refreshing the listings
addons-refresh-fetched = { $count ->
    [one] { $host }: one package
   *[other] { $host }: { $count } packages
}
need-missing = { $kind ->
    [renderer] The renderer { $name } isn't installed
   *[plugin] The plugin { $name } isn't installed
}
need-unlisted = { $kind ->
    [renderer] The renderer { $name } isn't installed, and Add-ons doesn't list it
   *[plugin] The plugin { $name } isn't installed, and Add-ons doesn't list it
}
need-unknown = { $kind ->
    [renderer] The renderer { $name } isn't installed
   *[plugin] The plugin { $name } isn't installed
}
need-off = { $name } ({ $kind }) is switched off
need-not-running = { $name } ({ $kind }) isn't running
need-broken = { $name } ({ $kind }) doesn't load
need-no-program = { $name } ({ $kind }) needs a program that isn't found
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Find in Add-ons
need-open-plugins = Open Plugins Settings
canvas-target-needs = Stopped: { $need }
canvas-target-last-words = { $reason }. It last wrote: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Stopped: it needs { $programs }, which isn't found. Add the folder that holds it under Program Folders
   *[other] Stopped: it needs { $programs }, which aren't found. Add the folders that hold them under Program Folders
}
settings-plugins-standing-quit = Stopped: it quit five times in ten minutes
settings-plugins-standing-restarting = Quit, starting again
settings-plugins-renderer-last-words = It last wrote
settings-plugins-card-ask-programs = The programs it runs, outside the system's folders
settings-plugins-card-programs-moved = A program it runs is at another path than when you last switched it on.
settings-application-section-addons = Add-ons
settings-application-addons-listings = Add-ons Listings
    .description = Where the Add-ons window and its update check read from. The window shows them all together. What you installed from one listing only gets updates from that one
settings-application-addons-own = rox's own
settings-application-addons-none = No listings. Add-ons shows only what's on this computer.
settings-application-addons-address-refused = An https address with only a host, like https://addons.example.org
track-info-scrobbles-need-account = Scrobble counts show once a Last.fm account is connected under Settings > { $page }
track-info-scrobbles-need-lookups = Scrobble counts need Last.fm switched on under Settings > { $page }
lastfm-pro-required-own = Last.fm is refusing your API key: the account that owns a key needs a Last.fm Pro subscription. Scrobbling still works. Loved tracks, the play history import, artist info and scrobble counts stay empty until that account has Pro
lastfm-pro-required-builtin = Last.fm is refusing the API key this build of rox ships with, because the key's owner has no active Last.fm Pro subscription. Scrobbling still works. Loved tracks, the play history import, artist info and scrobble counts stay empty until that is sorted out on rox's side
settings-library-link-recordings = Link matching recordings
    .description = A track on several releases counts as one song when its files share a MusicBrainz recording ID or ISRC, with one rating, heart and play count. Linking by hand works either way
panel-link-recordings = Link as Same Recording
panel-unlink-recording = Unlink Recording
panel-set-original = Set as Original Recording
panel-auto-original = Choose Original Automatically
duplicates-link = Link
duplicates-link-tooltip = Treat these copies as one recording: they share a rating, a heart and a play count, and leave this list
duplicates-leave-out = Not a duplicate: leave this copy out of the list, and unlinked
duplicates-left-out = Left Out ({ $count })
duplicates-left-out-tooltip = Tracks you've marked as not a duplicate
duplicates-left-out-hint = Marked as not a duplicate, shown with the copies they matched. Put one back to have it matched and linked again.
duplicates-put-back = Put Back
tasks-job-recordings = Recording lookup
tasks-start-identify = Identify
tasks-identifying = Identifying { $progress }
tasks-recordings-none = Nothing to identify: every track that shares its title with one on another album has a recording ID or was already checked
tasks-recordings-pending = Files with possible duplicates to identify: { $count }
tasks-recordings-pending-estimate = Files with possible duplicates to identify: { $count }, { $estimate }
tasks-recordings-found = Identified in the last run: { $count }
tasks-recordings-linking-off = Turn on Link matching recordings in the Library settings first
tasks-recordings-no-key = Needs AcoustID: turn it on and add an application key on the Providers page
pass-recordings-title = Files to identify: { $count }
pass-recordings-body = Fingerprints each file and asks AcoustID which recording it is, one request a file. Only files that share a title and artist with a track on another album are asked about, and a file with no match is not asked about again. Nothing is written to your files
pass-identify = Identify
tasks-job-lyrics = Missing Lyrics
tasks-start-download-missing = Download Missing
tasks-lyrics-running = Downloading lyrics { $progress }
tasks-lyrics-none = Nothing left to look up
tasks-lyrics-partial = Tracks without lyrics to look up: { $missing } of { $total }
tasks-lyrics-takes = , looking them up takes { $estimate }
tasks-lyrics-no-match = Looked up with no sure match: { $count }. These are looked up again after { $days } days
tasks-lyrics-found = Lyrics saved in the last run: { $count }
tasks-lyrics-no-provider = No lyrics provider is on. Turn on LRCLIB in Settings > { settings-page-providers } first
tasks-lyrics-provider-down = the lyrics provider isn't answering ({ $error }). The next run goes on from here
tasks-lyrics-save-failed = the lyrics couldn't be saved ({ $error })
pass-lyrics-title = { $count ->
    [one] Look up lyrics for 1 track?
   *[other] Look up lyrics for { $count } tracks?
}
pass-lyrics-body = Every track without lyrics is looked up online by its artist, title, album and length, about one a second, and music keeps playing. Only a match rox is sure of is saved, and lyrics a track already has are never replaced. A track with no sure match is looked up again after { $days } days at the earliest. You can stop at any time, and the next run goes on from there. { $lands }
pass-lyrics-lands-store = The lyrics go in rox's data folder and your files are left alone.
pass-lyrics-lands-sidecar = The lyrics go in a file next to each track.
pass-lyrics-lands-tag = The lyrics are written into the tags of your music files.
pass-download = Download
metadata-field-linked = Linked recordings
metadata-linked-original = { $album } (original)
settings-providers-acoustid-key-kind = Takes an application key, registered at acoustid.org/new-application. The user API key on your AcoustID account page is a different key and is refused
tasks-recordings-key-refused = AcoustID refused the key. It takes an application key from acoustid.org/new-application, not the user API key from your account page
settings-key-checking = Checking the key
settings-key-accepted = Key accepted
settings-key-failed = Couldn't check the key: { $error }
settings-integrations-lastfm-bad-key = Last.fm doesn't know that API key, or has suspended it
settings-integrations-lastfm-bad-secret = Last.fm knows the API key, but the shared secret doesn't match it
settings-integrations-subsonic-status-checking = Checking the server...

picker-text = Text
picker-background = Background
picker-border = Border
picker-line = Line
picker-shape = Shape
picker-picture = Picture
picker-shader = Shader
picker-window = Window
picker-app-role = { $role } (app color)
picker-no-role = No color setting
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
