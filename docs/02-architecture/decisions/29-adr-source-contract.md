# ADR 29: Sources as rows under a source id, in-process first, host deferred

**Status:** Decided; amended below

Decision: a source is a catalog that becomes library rows plus a way to play them, the
pair the [scope doc](../../01-product/03-scope.md) names as a library provider and a
playback provider. Both halves are written in-process. The trait that would put them
behind one interface waits for a second implementor, and so does the extension host.

The library half is a source client in `rox-net` that speaks one server's API, blocks
like everything else in that crate, and returns plain data: `SourceTrack`,
`SourcePlaylist`, `SourceStation`. It never writes a file, never touches SQLite, and
never knows what a library row looks like. The service layer
(`rox-services/src/sources.rs`) maps that data onto rows filed under the source's own
id. A sync is a reconcile rather than an import: every track the server lists upserts
under the source id, and any row still filed under that id that the server no longer
lists is pruned. Both halves are scoped to the source string, so a sync can't reach a
local row whatever the server sends back.

The playback half is a playable reference stored on the row. A remote row keeps its
stream URL in `remote_url` and whether the stream ever ends in `remote_live`, and
`store::locators_for` hands the engine a `Locator::Remote` with that bare URL instead of
a path. Credentials are never stored with it. The request is finished per call through
an authorize table (`rox-services/src/sources_registry.rs`) that the binary fills at
startup, the same shape as `rox-panel-api`'s `openers`: the live source adds whatever
the request needs from settings, a fresh salt and token in Subsonic's case, headers for
a source that authorizes that way. Transport and decode stay in core. A source never
opens an audio device, never touches the ring, and never runs on the decode thread.

A PCM contract exists on paper for the case a reference can't express. Some services
have a client library that decrypts and decodes the stream itself, so what comes back is
samples plus a format description rather than a container rox can hand to symphonia.
Designing that half now means designing against one imagined implementor, so it waits
until a source forces it. When it arrives it has to plug into the single-stream engine
from [ADR 3](03-adr-gapless.md) rather than run beside it as a second playback path.

**Sources start in-process.** [ADR 14](14-adr-online-providers.md) made this argument
for its own domain and it transfers whole: "First-party HTTP fetchers written by us
don't need a sandbox, so making them wait on one would be paying for isolation nobody
asked for."

**The trait waits for its second implementor.** The proposal had both halves behind one
trait, written against the first two sources. Only one of them turned out to need a
client. Subsonic is a source client. Radio isn't: a station is an ordinary row under
`source = 'radio'` with the stream URL as its path, added by hand, found through the
radio-browser directory, or listed by a Subsonic server, and the queue, playlists,
history, search, and every panel handle it with no new code. With one client, a trait
would be a guess about what the second one needs. The client's types are the contract
until then, and they become the trait when a second client lands.

**Identity is source-qualified in memory as well as on disk.** The unique key is
`(source, path, sub)`. Local files are `local`, stations are `radio`, and each Subsonic
server digests to its own `subsonic:<digest>`, so two servers' catalogs never share a
row. The projection loads `source` as an interned column, and `TrackKey` is
`{ source, path, sub }`, so the currency the player and panels trade in stays
unambiguous when two sources hold rows with the same path. Every local write path in
`rox-library/src/store.rs` scopes itself with `source = 'local'` rather than assuming
it.

This is the part of the decision that gets expensive if it slips. With every row in
every library local, adding the column to the projection and the field to `TrackKey`
touches browse views and queue entries once, mechanically. Doing it after a source ships
turns it into a data migration plus an audit of every call site that quietly assumed a
path was unique, which is the retrofit the scope doc's "don't paint sources into a
corner" constraint was written to avoid.

**Two first sources: Subsonic, then radio.** Subsonic and its OpenSubsonic extensions
are the library-provider case. A real catalog with browse, search, artwork and
playlists, over a documented API, against a server the user runs. That last part earns
it the first slot: when it breaks, it broke because our client is wrong, not because a
company changed something overnight. The fragility that put the streaming services
behind extensions in the first place doesn't apply to a server the user administers.
Several servers can be configured at once, each an account with its own switch.

Web radio is the transport case. No catalog, an unbounded stream, metadata in band.
Between them the two exercise both halves of the contract, which one source alone can't.

The alternatives were building the host first, and making radio the first example
extension. Building the host first means designing a boundary with no implementor, and a
boundary with no implementor is wrong in ways nobody finds out about until something has
to live inside it. Radio first looks cheap because it's small. It's also the least
representative part of the surface: an unbounded stream with in-band metadata is the
hardest case in the transport half, and it proves nothing at all about browse, search,
or identity, which is where the retrofit cost is.

**The host mechanism stays open.** It gets its own ADR, decided on what a second source
client needs beyond the first one's types, how big the payloads are, and whether
anything needs audio bytes rather than a reference to them.
[ADR 24](24-adr-script-panels.md) says "WASM stays the right answer for the source and
playback extension host, which is a different problem with different constraints". This
narrows that line rather than contradicting it. WASM stays the likely answer for the
host once there is a host. What's added here is that the host is not what ships first,
and the contract it would expose gets written and used before the mechanism is chosen.

**The HTTP transport is in `rox-playback`, as a stated exception.** The layering says
all wire calls go in `rox-net`, blocking, on the background executor.
`rox-playback/src/http.rs` is the exception: an `HttpSource` that turns a seek into a
ranged GET for a remote file, and a `LiveSource` reading a station off a tape that a
feed thread keeps filling. `icy.rs` beside it strips the in-band station titles out of
the byte stream before the decoder sees them. It uses ureq, the same client `rox-net`
uses, so the workspace carries one HTTP stack.

It goes there because it isn't a wire call in the sense that rule is about. It's a byte
transport the decode loop pulls from synchronously, so it can't run on the background
executor at all, and pretending otherwise would put a channel hop in the middle of the
decode path. `rox-net` also can't host it as things stand. Doing so means either a
dependency on `rox-playback`, when `rox-net` depends on `rox-core` alone, or taking on a
symphonia trait it has no other reason to know about.

The alternative, written down so flipping it stays cheap: the reader moves to a
`rox-net::stream` module, `rox-playback` gains a dependency on `rox-net`, and only the
`MediaSource` impl stays behind. That's a file move and one Cargo.toml line. The types
on either side of the seam are the same in both arrangements.

**Both sources are Full tier, and radio shows the tier model is incomplete.** The scope
doc grades sources Full, Tapped, Remote by capability, where Full means the source
provides decodable audio and therefore gets gapless, ReplayGain, and visualizers. Radio
is Full by that definition: it plays through the engine and the visualizers work.
Gapless and ReplayGain have nothing to act on, because there's no next track to prepare
and no per-track measurement to apply. The tier grades what the source hands over, not
what the content supports, and for a live stream those come apart. That's an amendment
to what Full means, not a fourth tier. A "Full, live" tier would have one member and no
second axis behind it.

**Amended 2026-09-26: a plugin row plays from a stream the plugin serves.** The playback
half above assumed a reference rox can open by itself: a bare URL on the row, finished
by the authorize table when a queue is built (`rox-services/src/player.rs:470-502`, and
`rox-services/src/catalog.rs:1043-1074` for the catalog's locators). A Subsonic
signature doesn't expire, so that held. A plugin source ([ADR 30](30-adr-plugins.md))
doesn't fit. A streaming service's URLs expire, can point at a different encode on each
request, and are often segmented. Working one out can take seconds when the plugin runs
a downloader. ADR 30 has the plugin serve the audio bytes itself. That answers the
question this ADR left for the host: something does need audio bytes rather than a
reference to them.

A plugin row stores no URL. `Locator` gains a third variant beside `Local` and `Remote`
(`rox-library/src/locator.rs:12-27`) that holds the source id, the track key, and
whether the stream is live. `rox-playback` opens it through a stream opener passed in
when a queue starts, the way the live buffer length is (`engine.rs:321-332`), and reads
the result as a `MediaSource`. The container hint comes back with the opened stream,
since only the plugin knows which encode it picked. The opener is a boxed function, so
`rox-playback` never depends on the plugin host. `Remote` and `HttpSource` stay as they
are for Subsonic and radio.

This retires the sentence "the engine never asks a source anything"
(`rox-services/src/catalog.rs:1043-1044`) for plugin rows. The engine reads from the
plugin on the decode thread, the same way it already reads from an HTTP connection.

Opening can take seconds, so the service layer pre-opens the current and next entries,
and the engine usually finds a stream ready. The pre-open has to finish before the
engine opens the next entry ahead of the audible one (the runahead,
`engine.rs:657-665`). The ring holds half a second of audio, or a second behind a
track read into memory (`latency::fill_limit`), so a cold open at a skip or a gapless boundary is
heard as silence between the tracks. That gap is accepted. A cold open inside the engine
probably delays pause and seek too, since commands drain at the top of the decode loop
(`engine.rs:418`). That's inferred from the loop shape and hasn't been measured. The
prototype for #8 will measure it.

A failed open or read publishes a refusal naming the source through the same
`publish_refusal` (`rox-playback/src/shared.rs:261`) a failed remote open already uses
(`engine.rs:853-859`). A dead plugin ends its own track and never stops local playback.
The host question this ADR left open is taken up by ADR 30.

**Amended 2026-09-27: a failed read recovers before it refuses.** The paragraph above
ends a plugin's track on its first failed read. A failed open still refuses at once, but
a read that fails mid-track now reopens the stream through the opener with radio's
backoff (`BACKOFF` in `rox-playback/src/http.rs`), and the transport shows Reconnecting
on each attempt. A host restart after a crash counts as one of those attempts. A
seekable stream of known length resumes at the byte it failed on, and only when the
reopened stream has the same length: a different length is a different encode, and two
encodes are never spliced. A live stream rejoins at the live edge and marks a gap in its
buffer, as a station's reconnect does. The refusal naming the source goes out only when
the attempts run out or the stream came back different, and then the track ends. A dead
plugin still never stops local playback. Live plugin streams play from a station's feed
thread and tape, so pause, timeshift and the idle hang-up behave as they do for radio.

**Amended 2026-09-26: a third source shape, rows by membership.** This ADR covers two
shapes: a catalog a client syncs whole (Subsonic), and rows with no client behind them
(radio). A plugin source is a third. It has no whole catalog to list. Its rows come from
the collections the user chose to sync and from tracks picked one at a time in the
plugin's panel. A whole-catalog prune can't reconcile that. A sync drops every row of
the source the server no longer lists (`rox-library/src/store.rs:1841-1849`, called from
`rox-services/src/sources.rs:465`). Run against one collection, it would delete every
row that came from another collection or from a pick.

So a plugin source keeps a membership table: which collections each row belongs to, and
its position in each. Picked rows belong to a collection of their own. Syncing a
collection rewrites its members, and a row of the source is pruned only when it belongs
to no collection or the user removes it. Picked rows follow the station directory,
where a picked station is written through `stations::put`, an upsert with no prune path
(`rox-library/src/stations.rs:39-43`). Writing one row never removes another.

Playlists need one change to keep up. A member already snapshots its tags and path so
it outlives a pruned row (the header of `rox-library/src/playlists.rs`), but `reattach`
relinks only local rows (`playlists.rs:105-135`). Members gain the source in the
snapshot, and `reattach` matches non-local rows by source and path. A playlist entry
for a plugin track then comes back when its row does, after a re-sync, a re-pick, or
reinstalling the plugin.

Whether a picked row nobody played should expire on its own is left open.

**Amended 2026-09-29: a pick plays a track, it doesn't add one.** Searching a service and
playing the first result turned a whole page of results into library rows. Playing from
a list makes the tracks around the pick the playing context, so each one is picked, and
the library showed every one. Playing a result isn't asking to keep it.

A picked row still gets written and held in the picked collection, since the queue,
history, scrobbling and playlists all key on rows. But a row held by nothing else stays
out of the library: it doesn't browse and general search doesn't find it, the way a
switched-off source's rows don't, and it still resolves wherever it's already referenced.

Keeping a single track is its own act. Add to Library on a browsed track records it in a
list of saved tracks beside the membership table, `source_saved`, and a saved row
browses like a synced collection's. It's a table of its own rather than a reserved
collection id, since a node id can be any non-empty string. A saved row counts as held,
so no prune takes it, and Remove from Library lets go of it, pruning the row if nothing
else holds it.

That settles the open question above. A row held only by the picked collection that
hasn't been picked or played in 30 days, and isn't in the saved queue, is pruned at
startup. Playlist entries and history keep their snapshots and reattach if the track is
picked again.

**Amended 2026-12-05: a Subsonic server hears back from rox.** Sync used to be one way and
on demand. Four things now flow the other way or on their own.

Plays go to the server they came from. The scrobbler's start and threshold events become a
now-playing note and a counted play, per server behind its own switch, and only while
scrobbling is on. A local copy of the same song reports nothing.

Stars and ratings sync both ways. A server star is a favourite in rox and a server rating
of 1 to 5 is rox's 0 to 100 in steps of 20. Each sync merges against a per-song baseline
kept beside the library in `subsonic-marks.json`: the side that moved since the last sync
wins, and rox wins when both did. A server's first sync has no baseline, so where both
sides hold a mark and they differ, the server's replaces rox's, and a mark only rox holds
goes to the server. A change made in rox goes to the server at once, retried
after 5, 30 and 120 seconds. Anything still owed is sent again at the next sync, because
its baseline never advanced.

Lyrics come from the server first. A Subsonic track's own source answers ahead of the
online providers, through the structured endpoint when the server lists the `songLyrics`
extension, where timed lines arrive as LRC, and the classic by-name endpoint otherwise. A
local file is never asked about.

Each switched-on server syncs once at launch, after the library's first load. A sync walks
every album artist and album, so it isn't cheap enough to repeat on a timer. A launch sync
that fails says so in the status line and on the server's row, the way Sync Now does.
