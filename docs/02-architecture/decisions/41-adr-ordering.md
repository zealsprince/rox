# ADR 41: One order model, held per panel, changed through one control

**Status:** Decided 2026-12-12; where a missing name sorts, the control's switch, the
list's labels and preview, saved orders, the order by hand, the never-played list's
order, the scroll under a held drag, a smart playlist's order, the view after a drop, a
rating beside a name, the jump rail, a filter column's order and the folder tree's songs
set by its amendments of the same date

Decision: every list that sorts uses one model. An order is a list of sorts, each a key
and a direction, applied in turn. Whatever the list leaves tied stays in base order, and
the empty list is base order. Base order is the library's canonical order: album artist,
album, disc, track. A panel keeps its order in its own config and shows one control for
changing it.

A list holds one kind of thing: tracks, albums, artists, genres, years or composers. Each
kind has its own choices. Albums go by artist, by artist then release date, by name,
release date, date added, last played, plays, rating, length or track count.

What an album or an artist has under a key is fixed per key.

| Key | The unit's value |
|-----|------------------|
| Release date | Its earliest dated track |
| Date added | Its latest track |
| Last played | Its latest listen |
| Plays, length, tracks, albums | The sum or the count |
| Rating | The mean of its rated tracks |

A missing value sorts last in both directions: no date, no name, unrated, never played.
Zero plays is a value and sorts as zero. A release date compares by year, month and day.
Names compare on the sort name where one is set, folded, with a run of digits read as a
number, so "Vol. 2" comes before "Vol. 10". The canonical order uses the same collation,
which puts an artist or an album with no name after the named ones.

The design left four questions to the owner. His answers:

- Where a choice of order is kept: "Per panel only." There is no library-wide order. Two
  album grids can show two orders, and a saved workspace or a panel preset keeps each
  panel's.
- Where the control shows: "On everywhere." Every panel that sorts shows it, and nothing
  hides it. It's in the tab strip beside the search box when the panel shares a strip,
  and in the panel's own header row otherwise.
- An order arranged by hand: "Full drag order." Artists can be dragged into an
  arrangement that is stored. It isn't built. What identifies an artist across a retag,
  whether an arrangement belongs to the library or to a panel, and where a new artist
  goes are settled when it is.
- A click on a table's column header: "Makes it this panel's own." It writes the same
  order the control does.

The control is a button that names the order beside an arrow for its direction. It opens
a list of the kind's orders, each with the first few values the user's own library has
under it. Picking a row takes that order: newest, most played and highest rated first,
names and dates ascending. Picking the row in use turns it round. The arrow keys, Home
and End move through the list, Enter and Space pick, Left and Right turn the order
round, and Escape closes it. A keymap command opens the list on the focused panel.

Before this the album grid, the library table, the History panel's never-played view, the
folder tree and the smart playlist editor each sorted through an enum or a menu of its
own. Names were collated five ways. Tracks with no year came first in the table and last
in the grid, and the table's date column ignored the month and the day.

Albums and artists are cut once from the canonical order into an index the library
holds, with each one's date, arrival, length and counts. Plays, the latest listen and
ratings are read from the projection at sort time, so a sort by them follows what was
just played without a rebuild of the index. The projection gains a last-played column,
four bytes a track.

A panel config that names one of the album grid's five fixed sorts under `sort` reads as
the order that sort gave. A config is written with `order`, and base order writes
nothing.

Alternatives: a library-wide order that every panel follows until it sets its own, with a
switch in the control between the two. That was the design's recommendation, and "Per
panel only." declined it. A switch on each panel that hides the control. Leaving the
hand-arranged order out.

Trade: a panel the tab strip doesn't carry always draws a header row, 36 pixels it had
for its content before. That is a panel alone in its tab group, and one hosted in a group
or a drawer, as both album grids in the shipped workspaces are. Tracks with no album
artist move from the top of the canonical order to the bottom, and a table column sorted
ascending puts its empty values last where they were first. An album's plays, date and
rating count all of its tracks, so a search that narrows an album to two tracks leaves
the album where the whole album sorts. A build without this model reads a config written
here as base order.

**Amended 2026-12-12: a missing name sorts first, and the control has a switch.** Andrew's call
on two points of this record: "Can that be configurable? I'd prefer first because that's
where it was. I'd also suggest we disable the headers in Default. That should be
configurable too. Metro can keep them."

An artist or an album with no name comes first in the canonical order, and a library
setting, `nameless_last`, puts it last. It is one setting for the library because every
panel shares the canonical order and the index cut from it. It covers three cases: tracks
with no album artist come before every named artist, an artist's tracks with no album
come before that artist's albums, and tracks with neither come before everything. A list
of genres, composers or years in its own name order places its nameless entry by the
same setting. This corrects the sentence that has the collation put a nameless artist or
album after the named ones, and the Trade paragraph's sentence that moves tracks with no
album artist to the bottom. An order by any other key still puts a missing value last in
both directions.

The control's button can be hidden per panel, which corrects the bullet "On everywhere."
A panel's config holds `sort_button`, on unless the config turns it off, and the panel's
menu and its customize page switch it the way they switch the search box. The Default
workspace ships with it off in the three panels that sort, and Metro ships with it on. A
panel with the button hidden still sorts: the keymap command opens the list at the
panel's top right corner, the customize page has the same list in its Sorting section,
and a table's column headers write the order. This corrects the Trade paragraph too: the
header row is drawn for a panel that shows the button. The Alternatives paragraph lists
"A switch on each panel that hides the control" as declined, and it is built.

**Amended 2026-12-12: the list names its blocks, and the values moved to a preview.**
Andrew's notes on the list in use: "The group by isn't clearly explained." "Also we
should 100% make Album Artist one of the default options to quickly sort by." "And it
flows to a separate row. We should maybe also make it that the examples are more easily
visible, maybe on hover it shows a larger thing that we can use for reference instead of
cramming it in the row. Would also be nice to have a button for "more" which opens the
panel settings to that thing."

Each block of the list has a label over it. The row of groupings a table has is under
Group By. The orders are under Sort Groups By while the table shows groups, Sort Tracks
By while it shows none, and Sort By in a panel with no groupings. The row of groupings
stays on one line and the list is as wide as that row needs.

The order he asked for was the albums' first, under the name "Artist". The album artist
goes by "Album Artist" in every list: the albums' first two orders, the first order of a
grid of album artists, and the grouping that gathers by it. "Artist" alone is a track's
own artist, which is what a grid of track artists sorts by.

This corrects "each with the first few values the user's own library has under it" in
the paragraph on the control. A row is the order's name and, on the order in use, its
arrow. A preview beside the list shows the first things of the library under the row the
pointer or the keyboard is on, each with its name and what it has under the order's
keys, as many as the list is tall. It reads the one order it shows. A window too narrow
for both opens the list alone.

The entry at the foot of the list, Sorting Settings, opens the panel's customize window
on its Behavior page at the Sorting section. The list on that page has no entry.

**Amended 2026-12-12: an arrangement's main panel puts its controls in the strip.**
Andrew, on the Metro workspace: "The sorting doesn't feel consistent in how it is used
especially in the header. Metro for instance has a whole row just for it, while the one
on library somehow slots into the tabs? That feels inconsistent." Of the options put to
him he chose "Strip whenever one shows", which read: "A group or drawer shown as a tab
passes its main panel's search box and sort button up into that tab strip. Metro's grids
lose the extra row and match Default's library. A panel gets its own row only when no tab
strip is above it at all. A library inside a drawer keeps its own row, since the strip is
taken by the grid."

An arrangement that is a tab in a strip of two or more passes one child's search box and
sort button up into that strip: a Drawer's or an Overlay's main panel, a Group's first
filled cell, the Slide that's showing. That child draws no header row. An arrangement in
the main slot of another passes its own main panel's controls up the same way, which is
how Metro's grids reach the strip through two Drawers. Any other child of the
arrangement keeps its own row. This corrects the Trade paragraph: a panel hosted in a
group or a drawer draws a header row only when it isn't the one passed up, or when no
strip shows above its arrangement.

**Amended 2026-12-12: orders can be saved, and one can be written into every panel.**
Andrew's words: "Saved orders (and nice UI to make them), panels shared them, we can have
something under "Library" in the main settings for this. Maybe even an "Apply to All".
This gives the global escape hatch without having some two way binding crap." His answers
on four points put to him: how far Apply to All reaches, "Saved layouts too", the option
that read "Also rewrites the stored copies of layouts that aren't on screen. Changes
state you can't see and marks those layouts as edited."; whether it takes a kind's own
orders, "Built-ins too (Recommended)"; where the hand-arranged artist order is kept, "By
name, in settings (Recommended)"; and Metro's header rows, "Keep them all". On the way
from a panel to the saved orders: "Once the custom sort functionality is in, can we have
a button on the header row here to take you to the settings where you would add custom
sorts?"

A saved order is a name, a kind and a list of sorts, kept in settings.json. Every sort
list of its kind offers it under the kind's own orders. A panel that takes one copies its
sorts and holds no name, so nothing binds the two: renaming, changing or deleting a saved
order changes no panel, and the button shows a saved order's name only while the panel's
sorts are the same as its sorts. Saved orders are built on Settings > Library, from the
kind's keys in turn with a direction on each, beside the first rows of the library under
them.

Apply to All writes one order into every panel that lists its kind, and it is a single
write. The order is the builder's: a saved order, one of the kind's own, or keys put
together for the occasion. It goes into the open panels in every window, and into the
panels of that kind in the live look's saved layouts. A table is of the kind its list
shows. The confirm gives the number of open panels and the number in layouts no window is
on. Other saved workspaces are left as they are.

A layout holds a working copy from the first time a window leaves it, and arriving on the
layout opens that copy in place of the saved one. Apply to All writes a layout's saved
copy, and its working copy where it has one, and makes no working copy. A layout that had
none still opens from its saved copy, so the write marks no layout as edited. The saved
copy changes with no Save Layout, and nothing puts the earlier orders back.

The Sorting section of a panel's Behavior page has a button on its header row that opens
Settings > Library at the saved orders, and a line that says what Apply to All writes.

"By name, in settings" settles two of the questions left open under "Full drag order.":
an arrangement identifies an artist by name, and it is kept in settings. Metro keeps
every header row it has.

Alternatives: a panel bound to a saved order by name, which follows it as it changes,
declined in the words above. Apply to All over the open panels alone. Making a working
copy for every layout and leaving the saved copies alone, which would let each layout go
back to what was saved and would leave a new window on a saved layout with the earlier
order.

**Amended 2026-12-12: artists can be put in an order by hand.** This builds "Full drag
order." on Andrew's answer to where it is kept, "By name, in settings (Recommended)", the
option that read: "Stored once in settings.json beside the other saved orders, panels
refer to it by name, and an exported workspace carries no artist names." It corrects "It
isn't built." in that bullet and answers the three questions the bullet left open.

An order by hand is a saved order of the Artists kind that holds a list of artist names
in place of sorts. This corrects "A saved order is a name, a kind and a list of sorts" in
the amendment above: a saved order has one or the other. More than one can be saved, and
a name is taken once per kind across both.

An artist grid on an order by hand holds the order's name in its config and nothing else
of it. The amendment above declined a panel bound to a saved order by name. An order by
hand is bound that way, as the answer asks: every grid on the order shows one sequence,
and a tile moved in one grid moves in all of them. A grid whose order by hand is no
longer saved shows name order and drops the name from its config. Renaming one in
settings renames it in the open grids and in the live look's saved layouts and working
copies. Other saved workspaces and exported files keep the old name and open in name
order.

An artist is identified by name, compared folded, so case and accents don't count. A
retag that changes the name loses the place, and the old name stays in the list until it
is removed in settings, where it's marked as not in the library. The artists the list
names come first, in its sequence. Every other artist follows in name order, which is
where a new artist arrives.

In a grid on an order by hand, a drag that starts on a tile moves that artist. Dropped on
a placed artist it goes in front of it. Dropped on an artist with no place, or on the
grid's empty area, it goes after the last placed one. A drag that starts between tiles
scrolls the grid as it does under any other order, and the wheel and the scrollbar are
unchanged. A placed tile shows its number, and its menu has an entry that takes it out of
the order. Settings > Library lists the order's names, where they can be dragged into
another sequence or removed.

The grid's sort list has a By Hand row while no order by hand is saved. Picking it saves
an empty one and puts the grid on it. A saved one is listed with the other saved orders.
It runs one way: the button shows no arrow, and Left and Right do nothing on its row.

The artist grid is the one panel that follows an order by hand. A table grouped by artist
doesn't offer one, and Apply to All isn't offered for one. Apply to All of an Artists
order made of sorts takes a grid off its order by hand.

Alternatives: keeping the sequence in each panel's config, the other option put to him,
which would put artist names into an exported workspace. A modifier key or a rearrange
mode for the drag, in place of a tile drag that moves the artist. An identifier from the
tags in place of the name.

Trade: a grid on an order by hand can't be scrolled by a drag that starts on a tile. The
keyboard doesn't move a tile, one drag moves one artist, a drag held at the grid's edge
doesn't scroll it, and a name can't be typed into the list in settings.

**Amended 2026-12-12: Andrew's answers on four points of saved orders.** Each was put to
him with options once the saved orders were built. His choice on each, with the text the
option had:

- What Save leaves in the builder: "Save resets to a new order", which read "Save stores
  the order and clears the builder, ready for the next one. Editing a saved order goes
  through its pencil, and Done disappears from the new-order state." The builder keeps
  its kind. Done shows while a saved order is being edited and leaves it as it was.
- What a table takes: "Write every stored order", which read "Apply to All for albums
  also sets the album order a table would use when it next groups by album. The count in
  the confirm includes those tables." A table keeps one order for each kind its list can
  show, and Apply to All writes the order into every table, on screen, in a saved layout
  or in a working copy, whatever that table's list shows. This corrects "A table is of
  the kind its list shows." A table sorted by likeness to a track goes back to its
  groups only when the order is for the kind it's showing.
- Apply to All with nothing to write into: "Disable Apply to All at 0", which read "The
  button goes inert with a tooltip when no panel on screen or in a layout lists that
  kind. Needs one new string in ten locales." Every table counts for every kind, so the
  button is inert in a look that has no table and no grid of the kind.
- Deleting a saved order: "Confirm before delete", which read "Deleting a saved order
  asks first. Needs a new confirm string in ten locales." It is the settings window's
  confirm for a destructive action, where Enter is Cancel. For an order by hand it says
  the names go with the order and the panels sorted by it go back to name order.

**Amended 2026-12-12: the never-played list sorts through the model.** The History
panel's Never Played view keeps an order of tracks and shows the control. Recent and Most
Played show none, since each is its order. The list is the first 500 never-played tracks
under the order, as it was the first 500 under one of eight fixed sorts. A config that
names one of those sorts reads as the order it gave.

Asked whether Apply to All should reach this list and the filter panel's columns, Andrew
chose "Yes, both (Recommended)". Apply to All for tracks writes the order into every
History panel, on screen or stored, whichever of its lists is on show, and the confirm
counts them.

Trade: names in the list collate the library's way where they compared byte by byte
under a case fold. A track with no year or no rating is last in both directions where it
was first ascending. Browse order backwards ran every part of it backwards, and it reads
as the album artists backwards with each one's albums and tracks in their own order.

**Amended 2026-12-12: a drag held at an edge scrolls the list.** Andrew was asked about
two limits of the order by hand: the tile drag takes the place of the drag that scrolls,
and a drag held at the grid's edge didn't scroll it. Of a scroll at the edge, a menu
entry that puts an artist in the order, a rearrange mode, and leaving it as built, he
chose "Scroll at the edge", which read "Holding a dragged tile near the grid's top or
bottom edge scrolls it, so one drag reaches anywhere." This corrects "a drag held at the
grid's edge doesn't scroll it" in the trade of the amendment on orders by hand. The tile
drag stays as it is, and the menu entry and the rearrange mode aren't built.

A dragged tile within 56 pixels of an edge the grid scrolls along scrolls the grid toward
that edge, or within a third of the grid where the grid is shorter than 168 pixels. The
speed rises with the square of the depth into that band, to 1,800 pixels a second at the
edge. It runs while the pointer is inside the grid and stops when the pointer leaves it
or the drag ends. The list of an order's names in Settings > Library scrolls the same way
under a dragged name.

**Amended 2026-12-12: a smart playlist's order is of the model.** A smart playlist's
definition holds an order, where it held one key and a direction. The editor builds it as
the Saved Orders builder builds one: the keys in turn with a direction on each, the
unused keys beside them, and Start From, which loads one of the Tracks choices or a saved
Tracks order. Its keys are the Tracks keys and the genre, and any other key the order
being edited has. An empty order is the library's own. Each matched track shows what it
has under the order's keys. In both builders the plus on an unused key puts it last,
since the sequence of the keys is the order.

The definition's `sort` is stored three ways. No order is `null` and one sort is the pair
`["Rating", true]`. Those are the two shapes a rox 2 build without this amendment reads,
so a playlist with one sort or none is stored the same by both. An order of several sorts
is a list, `[{"key":"Rating","descending":true},{"key":"Year"}]`. A rox 2 build that
reads only the pair takes that playlist for one from a newer rox: it shows the stored
rules, saves only the name, and queues nothing from it. This build reads a list that
names a key it lacks the same way.

Nothing else orders a smart playlist. No table lists one, the Playlists panel shows its
tracks in the definition's order and can run them backwards, and queueing reads the
definition. No panel order competes with it.

Alternatives: keeping the pair and putting the further sorts under a new key of the
definition. A rox 2 build that reads only the pair carries an unknown key through a save,
so it would show and queue the playlist by its first sort alone and say nothing.

Trade: a playlist given a second sort is locked in a rox 2 build that reads only the
pair, where it can be renamed or deleted and nothing else. The editor's keys go by the model's
names, so the year reads Release date, the arrival Date added and the duration Length.

**Amended 2026-12-12: the never-played list leaves out two orders, and Artist joins the
Tracks choices.** No never-played track has a listen, so Last played and Plays each leave
that list in base order, and its control doesn't offer them. An order on one of those
keys, which Apply to All can write, still applies: the button names it and no row of the
list is marked. The preview beside the list reads the never-played tracks, where it read
the whole library.

The Tracks choices gain Artist, a track's own artist, after Album Artist. The never-played
list offered it among its eight fixed sorts, and no choice gave it once that list sorted
through the model. The library table's list, the Saved Orders builder and the smart
playlist editor offer it with the rest, and a saved Tracks order keeps an Artist sort.

**Amended 2026-12-12: the grid goes to a tile dropped out of view.** A tile dropped on one
the order by hand doesn't place joins the end of the placed ones, which can be screens
away from the pointer. Andrew's answer: "Scroll to where it landed (Recommended)", which
read "The rule stays (it joins the end of the placed artists), and the grid scrolls to
show the tile in its new place so the drop is never lost from view." The grid moves only
when the tile's new place is outside the view, and it moves the way it goes to the
playing artist, gliding where that setting is on.

Taking a tile out through its menu doesn't move the view. The tile goes back among the
unplaced in name order, and the user is working on the placed ones, which stay where they
were. The entry can also take out several tiles, which land in several places.

**Amended 2026-12-12: a rating beside a name draws as the panels draw it.** The list's
preview, the Saved Orders builder's preview and the smart playlist editor's matched rows
showed a rating as its number out of ten, so a top rating read "10". Andrew's answer:
"Stars (Recommended)", which read "The same star glyphs the panels use, so 10 reads as
five stars." Those three places draw a rating the way the rating control does, without
the control: stars in the stars style, dots for the empty ones where that setting is on,
and the number in the numeric style, where the panels show the number too.

**Amended 2026-12-12: the jump rail follows the order.** The rail along a grid's edge
showed initials and only under an order led by a name. Andrew's answer: "Grids, all those
orders (Recommended)". The album, artist and genre grids and the art view mark names by
initial, release dates by year, the dates a thing was added or last played by year or
month, and ratings by star. The marks run the way the tiles do, so a descending order
reads Z to A or newest first. The things with no value come last under a mark of their
own. The library table has no rail, and an order led by plays, a count or a length has
none, since a rail of numbers names no place a user would look for.

More than 30 years are marked by decade. Dates added or played within two years are
marked by month, with each year's first month under the year. The rail itself drops no
mark that doesn't fit: it wraps, or scrolls in its compact form, so the marks are kept
few where they're made.

The setting is called Jump Rail in every language, where it was Letter Rail. Its key in
a panel's config stays `letters`.

Trade: the rail of a name-led order treats a nameless tile as it did, under "#" when
first and under the letter before it otherwise, while every other scale gives the tiles
with no value their own mark. Months are numbers, so the rail needs no month names.

**Amended 2026-12-12: a filter column sorts by the order of its kind.** A Filter panel's
columns listed their values by name, a year's by the year. The Artist, Album Artist,
Album, Genre, Year and Composer columns each keep an order of the kind they list, with a
button in the column's head that opens the same list the grids use, saved orders of the
kind included. Source and Comment have no kind and stay by name. A column on its name
order lists as it did and a saved column list with no orders loads that way.

Andrew's answer on Apply to All was "Yes, both (Recommended)", which read: Apply to All
"for Artists, Albums, Genres, Years or Composers also sets the matching filter column.
The confirm's counts include them." It writes the order into every such column of a
Filter panel, on screen or stored, and the confirm counts the panel once. Artists reach
both the Artist and the Album Artist column.

A column's values are names, where the grids list units. Each value takes the place the
order gives the first unit of its name. An album name some artists share is one value,
placed by its first album, so an Albums order led by the album artist puts each name
where its first album falls.

Trade: a column counts the tracks the search and the columns before it leave, and the
other orders read the whole library's units. Release date, plays or albums rank a value
by all its tracks while the column shows how many are left. An order led by Tracks is the
exception, going by the column's own counts so the numbers run down the list. A narrow
column's button shows only the order's arrow.

**Amended 2026-12-12: a folder's songs sort by an order of tracks.** The folder tree had
two fixed song orders, Track Number and File Name. Andrew's answer to the plan was "Yes,
as planned (Recommended)": a File Name key for tracks, the songs in a folder sorted by
any order of tracks through the shared control, a config's old song order read as the
order it gave, and folders kept in name order.

File Name is a key of every track list, the last of the tracks' choices. It compares the
name of the file without its folder, folded to lower case, with a run of digits read as
a number. A track that isn't a local file has no file name and sorts last. The tree
offered it before; offering it to every list gives a saved order, the preview and Apply
to All one meaning for it wherever it's picked.

The tree's base order is the old Track Number order: album artist, album, disc, then
track number, an unnumbered track after the numbered ones on its disc, and file name
when those tie. Any other order falls back to that one. A cue image's tracks stay
together under the image, placed by the image's first track. Folders stay in name order.
A config that names `song_order` and holds no order reads `track` as base order and
`filename` as File Name ascending, and a config is written with `order`.

Apply to All for tracks writes the order into every folder tree, on screen or stored, and
the confirm counts them. Plays, last played, rating and date added are columns of the
projection, so a folder sorts by them with no query.

Trade: every folder sorts when the tree counts, where the File Name order only sorted
the open ones, so a closed folder plays in the order it shows when opened. Two files
whose names differ only in case fall to the track number under File Name, where they
kept the library's row order. The projection holds each track's file name, about 31
bytes a track with its offset on a synthetic library of 60,000, and four bytes a track
for its place among the names once a list sorts by them.

**Amended 2026-12-13: the tree's preview reads an open folder.** The sort list's preview
beside the tree showed the library's first tracks. Andrew's answer was "Show the open
folder's songs (Recommended)": "The preview lists the first songs of an open folder in
that order, so it matches what the tree will show." The folder is the one holding the
tree's cursor, then the one holding the playing track, then the first open folder with
songs. With no open folder holding songs the preview reads the whole library as it did.
It sorts the folder as the tree does, base order and cue images included, and names each
song by its file name the way the tree draws it.

**Amended 2026-12-13: a filter column shows the figure it's sorted by.** A column sorted
by plays, albums or a date kept the track count beside each value, so the numbers didn't
run in order. Andrew's answer was "The sorted-by value (Recommended)": "While a column is
sorted by Plays, Albums, Rating or a date, the number beside each value is that figure
instead of the track count, so the list reads in order. Name order and Tracks order keep
the track count." The figure is the one the value was placed by, its first unit's under
the order's leading key, drawn as the preview draws it. Length shows the total length the
same way. A value with nothing under the key shows the rail's mark, a dash for unrated and
a question mark otherwise. Filtering still goes by the tracks the value counts.

Trade: a name some units share, an album two artists made, shows the figure of the one
placed first. The other's figure is in no row, so the column reads in order and the
number belongs to one of the units behind the name.

**Amended 2026-12-13: the tree opens by file name, and tracks sort by track number.**
A tree on its default listed a folder by Title, so file names numbered 1 to 6 showed out
of order. Andrew: "what would make sense to me as the default for the tree view is 100%
filename by default. And also we should maybe add the option to sort by number?" For an
existing tree he chose "File name too (Recommended)": "Every tree that never got a v2
order opens by file name, the shipped workspaces included. Someone who chose Track on
purpose in 1.x picks Track number once." For the new choice, "Every track list
(Recommended)": "Tree, Library, History and the rest, like File name. Saved orders and
Apply to All need no special case."

A 1.x layout wrote its fixed song order whether or not it was picked, so `song_order` is
no longer read. A tree's config writes `order` always, base order included, so from here
on base order is kept apart from no order. A layout saved by a v2 build before this, with
its tree on base order, can't be told apart and opens by file name. Track Number sorts by
disc, then track number, with an unnumbered track last, through the one key the engine
already had, now comparing both numbers. It sits after Album. The preview shows the disc
from the second on. No jump rail marks it.

Trade: the library table's "#" header sorts by the same key, so it orders by disc too.
In the source browser the key has no name on the plugin wire. rox sorts by it where a
loaded track has a number, keeps it beside the wire's levels in a place's order, and
asks a service only for the levels before it.

**Amended 2026-12-13: the source browser sorts each place through the control.** ADR 30's
amendment of the same day lets a plugin's place be sorted by its service. Andrew's answers
for the panel were orders "Per place, remembered (Recommended)", the last 24 places; saved
orders "Not listed there (Recommended)" where one of their keys can't run, with that filter
in the shared control so History gets it too; "As Listed (Recommended)" as the first row,
the service's own order; the column headings kept; the 1,000-row cap and its note unchanged
when the service takes nothing; and "Both, own fields in the list too". Plays, last played
and date added are offered "Only where answerable (Recommended)".

A node played without opening it plays "Yes, its remembered order (Recommended)": "Same
rule as the folder tree: it plays in the order it would show." Where rox sorts the whole
order of a node longer than the cap, the play reads what the panel reads before it shows
the node and plays the first 1,000 tracks of that, sorted, so it never plays an order the
panel wouldn't show. The remembered places are "Keep locally, drop on export":
"Switching workspaces keeps the orders, and only an exported file is scrubbed." A saved
workspace holds them, every export leaves them out, and a panel preset never holds them,
since a preset goes onto other panels and out with exports. A workspace file copied by
hand out of the data folder carries them.

The control's list takes an offer from its panel: a first row that keeps the place as
listed, the keys the place can be sorted by, and the place's own fields. A pick in such a
list spells base order out as its keys, since base order there is As Listed. A list with
no offer is the one every other panel has. Saved orders show only where every key of them
can run, in every list, so History's never-played list drops a saved order led by plays.

Decided in the build, each open to Andrew: a key is answerable where the place offers it or
where rox holds a value for it on a loaded row, so Plays can join the list once a played
track loads. A remembered order after a restart is asked for twice and shown once, the first
answer held while rox learns what the place takes. Home and the library's own pages keep no
order and show no button. A later page that applied other levels than the first lists the
place again, once.

Trade: with some levels applied by the service, rox sorts only within runs of rows it reads
as tied under them. Its reading folds case, so two names the service ordered by case alone
can swap under the next level. The last loaded run can reorder as its remaining rows land.

**Amended 2026-12-13: the button splits, and a list can be reset.** Andrew, on the Filter
panel: "Can we expand the sorting work to also have a \"reset\" because right now places
like \"Filters\" where a column is technically already the sort can't be easily
\"switched back to\" - additionally, when sorting descending of artist instead of there
just being the arrow it will say \"(Arrow) Artist)\". Another piece of improvement; could
we split that button into two. Clicking the arrow swaps the direction. Clicking the
dropdown caret or the text would open the selection popout?"

A list's foot has Reset Order while the panel is off its base order: another order, an
order by hand, a sort by likeness, or base order descending. It takes base order
ascending, and a filter column's name order. A list that keeps its place as listed has
none, since As Listed is its first row. A filter column on its name order shows only the
arrow in both directions. A saved order of the same
sorts keeps its name.

The arrow is a button of its own that turns the order round, as Left and Right do in the
open list. The label and its caret open the list. An order by hand and a place as listed
run one way and keep the whole button. On a sort by likeness the arrow turns that sort.

Trade: the library table's column header turns a column through ascending, descending
and off, while the arrow only turns. Off is Reset Order in the list.

**Amended 2026-12-13: every button on its base order is its arrow alone.** The amendment
above left the grids, the tree, History and the library's tab strip naming base order.
Andrew's answer was "Arrow only everywhere (Recommended)": every list at its default
order shows just the arrow, in both directions, like the filter columns. A saved order of
the same sorts still shows its name. A place as listed keeps its As Listed label, since
it has no arrow to show.
