# ADR 42: Navigation, an arrangement that switches views from a strip

**Status:** Decided 2026-12-13; subjects not built

Decision: a look that switches between whole views, the way a music app's sidebar or a row
of text tabs does, is built from one arrangement, `navigation`, titled Navigation. It
holds its views as children and shows one at a time. A strip on one edge lists them: a
rail of icons and names on the left or right, a row of text tabs on the top or bottom, or
no strip at all, where only a command or another panel switches views. The strip is drawn
by the arrangement, so folding a rail to icons moves the line between strip and view
inside one dock slot, and the dock is unchanged.

A view's name is its key. The strip, and anything that switches views, name a view, so
reordering the children breaks no reference. The strip holds headings and dividers between
the views, and a view can be kept off the strip and still be shown by name. One more
hosted panel, the end slot, sits at the strip's far end: the search field at the end of a
tab row, or a rail's footer.

The design left questions to the owner. His answers that shape this arrangement:

- The registry name: "`navigation`." It's saved in every layout that holds one, so it
  doesn't change. The alternative was `views`.
- The switch motion: "a short cross-fade that follows the reduce-motion setting." A
  Navigation changes the view in place over 0.16 seconds, where a Slide slides, and the
  reduce motion setting makes it a cut.
- The side column a Navigation can sit in: "ships always open." A Navigation with no strip
  takes no part in closing it, and the dock isn't patched for it.

A rail folds from a button in its header, from the arrangement's menu, and on its own
under a width the author sets. The width fold draws folded and leaves the saved fold as it
was, so widening the window brings the names back. Tabs that don't fit go into a chevron
menu before the end slot, which never moves into it. The active view is marked by a pill,
a bar, or its name alone in bold. The strip uses the text, muted text, control hover and
accent roles and no colours of its own, so one config reads in both themes.

The strip is a focus stop. Arrow keys along the strip move a cursor over the views,
Enter and Space show one and keep the focus on the strip, and Tab moves it into the view.

What steps through the views lives outside the arrangement and reaches it by name: a
method that shows a view by name, and an event when the view changes. History, back and
forward, the `show_view` command, pinned items and the subject a page is about are built
on those.

Alternatives: a strip mode for Slide, which would reuse its children and its switching. The
strip holds things that aren't children, and a slide's wheel, drag and edge chevrons would
fight a strip of entries, so a Slide in that mode would be a second arrangement under one
name. A standalone nav panel that drives an arrangement elsewhere, which needs an address
for its target, a way to survive that target going, and a dock change to fold. A restyle
of the dock's tab strip, which is vendored chrome tied to drag and drop and can't hold
headings or fold. One layout per view, which rebuilds the whole dock on each switch and
loses the state of everything around the view. Canvas states, which would make a
streaming-app look a free canvas to author by hand.

Trade: every view stays alive while it isn't showing, so a Navigation of many heavy views
holds all of them at once. A view's icon draws only from the icon catalogue,
because a layout can come from anyone. Two views can't share a name, so a restored layout
with a duplicate gets a number after the second. Bold marks rely on the UI font having a
bold face: a variable font whose weight axis the text system doesn't apply shows the
active tab in its colour alone.

**Amended 2026-12-14: a folded rail shows its end slot as an icon.** The folded width
clipped a wide end panel, and Andrew's call was "Show its icon only": the end panel's
catalogue icon as one more square entry, its name in a tooltip, and a click unfolds the rail
with the focus in the panel. A width fold can't be clicked open, because the rail would
fold again on the next draw, so there the click floats the end panel beside the rail at
the unfolded rail's width until a press outside it or Escape. The alternatives were
leaving the click inert, which strands the panel until the window widens, and overriding
the width fold until the next resize, which fights the author's Fold Below.

**Amended 2026-12-14: a pin opens in the views its Navigation holds.** Pages and the
subject come after 2.0, and Andrew's call was that clicking an album or playlist "opens it
in the existing library views". A pin is saved in the Navigation's `pins` and names a playlist by id, an
album by album artist and title, or an artist by name. A click shows the view holding a
panel that fits the kind and opens the item through that panel: the Playlists panel opens
the playlist, an album grid or a library list selects the album, and an artist grid
selects the artist. The artist grid's tile click also filters every view sharing the query
by the artist, and the pin leaves that filter alone, since it would outlast the visit. A
pin whose item the library no longer holds stays on the strip, faded, until it's removed.
The alternatives were opening through the shared query, which changes what every view
beside it shows, and dropping a missing pin without a word, which leaves the user no way to
tell it from one they removed.

**Amended 2026-12-15: a strip entry can run a command.** Andrew found Evergreen's Search
entry odd: it switched to a Search view while the top bar's search opened Quick Play. The
strip gains a fourth kind beside views, headings and dividers, `{"command": "<id>"}` with
an optional `name` and `icon`, which runs a global command from the keymap's list. It draws
like a view row, icon and name, on a rail and folded, is never marked active, and on tabs
draws as a muted tab. Its name defaults to the command's own label and its icon to the
command group's. Only commands that take no argument are offered. A strip saved before the
kind existed loads as it did, and an entry naming nothing this build reads is dropped
alone. Evergreen's Search entry is `{"command": "open_quick_play"}`, and its Search view is
gone. The alternatives were a Search view that opens Quick Play when shown, which leaves a
blank view behind the prompt, and a special case for Quick Play, which the next command
someone wants on a rail would need again.

**Amended 2026-12-15, the same day: a pin prefers the view that counts its kind, and a
view shown again restates its selection.** Evergreen's Home holds album grids as shelves,
so a pinned album opened on Home whenever Home was showing. A pin now tries the view whose
count names its kind first (albums, artists, playlists), then the showing view, then the
rest. A view whose library list follows the selection asks the grid beside it to publish
what it has picked when the view shows, since the selection is shared and another view may
have changed it while this one was hidden.

**Amended 2026-12-15: a plugin's view can draw the plugin's own icon.** Andrew added his
TIDAL browser to a rail and found only built-in glyphs on offer. A view's icon can be a
token, `plugin:<id>`, resolved when the rail draws through the icon the plugin's source
declares, and the plug glyph when the plugin isn't running. An External Sources view of a
running plugin with a source icon draws it by default. The catalogue stays the only set a
saved path can name: the token carries no path, and the only bytes it reaches are a plain
SVG the plugin loader accepted from the plugin's own folder. The general icon picker offers
the catalogue alone, and only the Navigation view's picker adds the plugin's row, built by
the host from a running plugin. The alternatives were storing the icon's asset path, which
carries the folder hash and breaks whenever the plugin changes, and opening the picker to
any plugin's icon, which offers marks unrelated to the view.
