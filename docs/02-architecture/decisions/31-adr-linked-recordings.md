# ADR 31: Linked recordings share a rating, a heart, a sheet and a count

**Status:** Proposed

Decision: tracks the library holds on more than one release that are the same
recording can be linked into a group. A group's members share one rating, one
favourite, one lyrics sheet and one play count. The group has no owner: its
members are ordered original first, and the order only settles a disagreement.

The case is an album cut and its copy on a compilation. Without a link the library
counts them as two songs: the duplicates window flags them, a rating on one says
nothing about the other, and half the listens sit on each.

A link is made three ways, by how sure the evidence is.

- Two files that carry the same MusicBrainz recording id or the same ISRC link on
  their own, behind a library switch that ships off. MusicBrainz keeps a remaster
  on the original's recording and gives a remix, an edit or a re-recording its own,
  so an equal id is the same recording. ISRCs are stricter still: a remaster gets a
  new one.
- A matching artist, title and length is a suggestion. The duplicates window
  offers it as one click and never takes it unasked, since a remix of the same
  length would fold onto the original.
- Anything else is a link made by hand from the track menu.

A track the user unlinks is held apart, so the next scan doesn't link it back.

The original is the member under its own artist rather than Various Artists, then
the earliest year, then the row the library has held longest. A new group takes
the original's rating, or the first set one after it when the original is unrated.
A heart on any member becomes a heart on all.

Ratings and hearts are copied onto every member rather than read through the
group. A rating lives on the track row, in the projection's atomics and in the
file's tags, and the favourites are a playlist: reading either through a group
would touch every reader of both. Copying keeps those readers as they are, and a
rating set on one member is written to every member's file through the same write
queue. The cost is that an unlink doesn't put anything back. Each track keeps the
rating and the heart it had while linked.

Play counts are the other way round. Listens stay on the track that played, as
ADR 11 has them, and a group's count is a sum taken at read. Nothing in the
listens table moves when a link is made or broken.

Lyrics are one sheet under one subject: the first member, original first, that
already has a sidecar or a store entry, else the original. The panel, the editor
and the online lookup all resolve that subject, so an edit made on the
compilation's copy is the sheet the album's copy shows.

A file with neither id can be given one. A task fingerprints it and asks AcoustID
which recording it is. That answer lives on the library row and never in the
file, which is what lets the task run in bulk under ADR 14, and a rescan keeps it
until the file's own tags name an id. The task asks about a file only when it
shares a title and artist with a track on another album, since no other file has
anything to link to, and it remembers a miss. It sends one request a file to one
service at that service's rate limit, and waits out a failed request before it
gives up.

Alternatives: a pointer from each compilation entry to one original, which is how
the request was first put. It needs a rule for an original that isn't in the
library and a second one for which side wins, and the symmetric group needs
neither. Reading ratings and hearts through the group, which makes an unlink
exact and costs a lookup in every place a rating or a heart is read. Merging the
listens onto one track, which rewrites history ADR 11 says is append-only.

Trade: the migration adds two tag-filled columns, so the first scan after the
upgrade re-reads every file, with the switch on or off. The Favourites playlist
lists every linked copy of a hearted song. A sheet that exists only inside
another member's tag is shown but isn't the one the editor opens.
