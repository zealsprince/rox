# Internet Archive

An example source plugin that uses every optional part of the protocol. It browses and plays the Internet Archive's [netlabels](https://archive.org/details/netlabels) collection, listing only releases under a Creative Commons licence or in the public domain. It needs the network, no account, and nothing beyond Python 3's standard library. Start with [tones](../tones/) for the basics. The protocol is in the [plugin guide](../../../README_PLUGINS.md).

## Trying it

1. Turn on Enable Plugins at the top of Settings > Plugins.
2. Press Reveal Folder on the Plugins page and copy this `internet-archive` folder into it.
3. Switch Internet Archive on and confirm the card.
4. Pick Add Panel > Plugins > Internet Archive.

Python 3 has to be on PATH as `python3` or `python`, or as `py` on Windows.

## What it uses

| Part | How |
|---|---|
| `home`, `sections`, `tiles` | The home page: shelves of the most downloaded and newest releases and of the netlabels, starter tracks, and genres. |
| `fields`, `views` | A genre lists a download count and year per release. Netlabels and genres sort by Most downloaded, Newest or Title, and search has a view per kind. |
| `collection` | A release can be kept in the library. |
| `node-art`, `source.cover` | The release's own image when it's small enough, else the Archive's thumbnail. |
| `source.radio` | Play Similar follows the artist, then the label, then the genre. |
| `source.link` | Links to the item's page on the Archive. |
| `notice`, `notice-link` | A line over the roots linking to the collection. |

Each is sent only when `hello` lists it.

A track plays from the best MP3 or Ogg Vorbis file the Archive holds for it, read with range requests on a kept-alive connection to the storage node the download redirects to. A file the release doesn't list is never fetched.

## Network

It runs sandboxed with a host list: `archive.org` for search, metadata, covers and downloads, and `*.us.archive.org` and `*.ca.archive.org` for storage nodes. Listings go through `urllib`, which reads the proxy variables, and streams through `http.client` with `set_tunnel` in `https_connection`. A storage node under another name is refused, and shows on the plugin's row.

It names itself in its User-Agent, as the Archive asks, and reads only what rox asks for. Check a catalogue's terms before copying this for it.
