# ADR 14: Per-domain provider traits for online enrichment

**Status:** Decided; plugins behind the traits added by its amendment

Decision: online enrichment covers lyrics, tag lookup, and cover art, and each of those
gets its own trait: a lyrics provider, a metadata provider, an art provider. Every
service that can serve one implements it as a module in the app crate. Calls are
blocking and run on the background executor, and they return plain data. Every write
goes through a path that already exists, meaning the metadata writer, the lyrics save,
or the picture commit, so a provider never touches a file itself.

Alternatives: one service-shaped trait with capability flags, so a "Musixmatch module"
serves whatever it happens to support; no trait at all, with each service hardcoded
where it's used, which is the shape Last.fm has today; or provider extensions behind the
planned extension host.

Trade: splitting by domain matches the shape of the question the UI actually asks. A
lyrics panel needs lyrics for a track and has no opinion about which service supplies
them, so a trait per domain lets it ask once. It also turns falling back from one
service to another into a loop over the implementors, where the service-shaped
alternative would need an if-chain written out at every call site.

Service-shaped modules would model the APIs more faithfully, since a real service often
spans domains: MusicBrainz serves metadata and, through the Cover Art Archive, art too.
The cost is that it pushes the which-service question outward into every panel, which is
the decision panels shouldn't be making.

Hardcoding is fine while there's one service per domain, and Last.fm already showed
where that ends. The moment a domain has a second service, you need either a trait or a
copy of the first integration, and the copy is the thing that drifts.

The extension host is a different problem, [ADR 29](29-adr-source-contract.md)'s:
sandboxing untrusted code so it can act as an audio source. First-party HTTP fetchers
written by us don't need a sandbox, so making them wait on one would be paying for
isolation nobody asked for. If providers do eventually ship as extensions, the per-domain
trait is the surface the host would expose anyway, so nothing here is wasted.

HTTP goes through one shared blocking agent, ureq, which is already in the tree for
scrobbling. Every request carries an app User-Agent, which MusicBrainz requires outright
and every other service appreciates. An async client would mean a second runtime running
beside gpui's executor, and enrichment traffic is a handful of requests fired when a user
asks for something, so there's nothing for that runtime to do.

Rate limiting goes inside each service module rather than in the trait, so neither the
callers nor the trait ever see it. MusicBrainz's one-request-per-second limit is the case
that forces it, and it's a fact about MusicBrainz rather than about enrichment, so it
belongs where the other MusicBrainz facts are.

Caching starts in-memory and per-session, keyed by the query, and it caches misses as
well as hits so a repeated lookup for something nobody has doesn't re-ask. A persistent
cache would need a schema and an invalidation story, and nothing needs one until bulk
operations exist.

Enable state and credentials go in a providers section of the settings file, in the same
shape and with the same exposure as the Last.fm keys already stored there. The OS
keyring would mean a per-platform dependency, and what it would be guarding is a set of
API keys that these services hand out to anyone who asks.

Provider order is fixed in code, and what users get is a switch per provider. A
re-orderable priority list is settings surface that buys nothing while a domain has two
or three providers, and it's worth revisiting if that list ever grows.

A lookup produces a ranked list of candidates rather than a single answer. Each provider
hands back every result it found, and the aggregate scores all of them against the
track's own tags using one confidence function, built from title, artist, and album
similarity plus how close the durations are. Sorting on that score means the order
reflects how well a candidate matches the track, rather than which service happened to
return it, so a good match from a small service outranks a poor one from a large one.

Writing is a separate step that the user confirms. A picker shows the candidates with
the top score preselected, and nothing is saved until an explicit apply sends the pick
through the existing write path. The reason for the extra step is what the failure looks
like without it: auto-applying the best guess writes a wrong tag or the wrong lyric sheet
into the library silently, and a library the user can't trust is the opposite of what
enrichment is for. The scorer is shared across the domains for the same reason the traits
are split by them, since ranking releases and ranking lyric sheets are the same operation
over different candidates.

Lyrics take the one exception to confirm-before-write, because the destination makes it
safe. A fetched sheet saves into rox's own store by default, or as an `.lrc` sidecar
beside the file, and it only goes into the file's own tags when the user chooses that
destination explicitly. So the automatic path never touches the audio file and can't
write a tag nobody asked for. On that footing the lyrics panel is allowed to save a
single high-confidence match without showing the picker, where high-confidence means a
strong score against the track's own tags. The worst case there is a wrong sidecar that
the next fetch overwrites, which is recoverable in a way a silently wrong tag is not.
Tag lookup and cover art keep the picker, because those writes do touch the file.

Last.fm scrobbling stays outside this shape. It pushes listens outward on the player's
clock, with no user action involved, where a provider pulls data inward when someone asks
for it. The shared HTTP agent is the only thing the two have in common. If Last.fm ever
serves tag lookups, that would be a metadata provider module reusing its credentials,
which still isn't a reason to fold the scrobbler in.

**Amended 2026-10-21: plugins behind the traits.** A plugin may stand behind the lyrics
and metadata traits for any track in the library, through the providers block in
[ADR 30](30-adr-plugins.md)'s amendment of the same date. It's the case the extension
host paragraph above anticipated, with ADR 30's host in place of a sandbox. The
aggregates take those providers from the caller, so rox-net keeps no knowledge of
plugins, and its online switches keep covering the built-ins only. A provider's name is
owned rather than static, so a plugin's name can label its candidates in the picker.

One scorer still ranks everything. A plugin's own confidence enters as a weighted hint,
40 percent of the final score, never as the score itself, so the order still reflects
how well a candidate matches the track. The session cache keys on the query, the online
switch and the plugin providers in order, since which providers answered is part of the
answer. Art stays with the built-ins: its candidates are URLs rox fetches.

**Amendment decided 2026-11-15, with [ADR 36](36-adr-addons.md): Add-ons.** Add-ons
is a new thing rox fetches, and it's neither enrichment nor a provider: it lists
packages a user can install. Its index and records go through the shared blocking agent
like every other request. Package files go through a download agent with longer
timeouts, since the shared agent's ten seconds (`rox-net/src/providers/mod.rs:30-38`)
is sized for a lookup and a package can run to megabytes. The background index fetch
follows the app update check's switch and interval, and opening the Add-ons window
fetches because the user asked.

**Amended 2026-12-15: XLRC sheets, and saves over the sheet a track has.** A sheet may be
[XLRC](https://github.com/Boof2015/xlrc) (spec 0.1-draft), an LRC superset that adds
word timing, per-line translations, furigana and voice labels. Every LRC sheet is
already a valid XLRC one, so rox reads both through one parser, and no home or provider
carries a format flag. The store and the tag hold whichever text they're given. The
sidecar candidates run `.xlrc`, `.lrc`, `.txt`, so an `.xlrc` beside an `.lrc` wins. A
new sidecar whose text uses anything LRC can't carry is written as `.xlrc`, and an
existing sidecar keeps its name. XLRC names no tag of its own, and its reference tooling
reads the standard lyrics fields, so embedded XLRC lives in the same field as LRC.

A save goes over the sheet the track already shows, in whatever home it was found. The
chosen home applies only to a track with no sheet. Load order puts a sidecar over the
store over the tag, so a save into a lower home succeeds and never shows, which is what
the match window's Apply did with a sidecar or store sheet in place.
