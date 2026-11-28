# ADR 39: A plugin can ask for the renderer's sandbox

**Status:** Proposed 2026-11-28, on spike K4; built for Linux, with [the guide](../../03-implementation/10-plugins.md#the-sandbox). Not the default, and macOS and Windows aren't built.

Decision: a plugin ([ADR 30](30-adr-plugins.md)) that declares `capabilities.sandbox`
runs in the sandbox a renderer runs in ([ADR 38](38-adr-renderer-sandbox.md)). It reads
and runs its own package, writes its data folder and a home folder rox makes for it,
uses the system's libraries and programs, and reaches nothing else unless it asks: the
network, and the same read-only folders a renderer can ask for. A plugin that declares
nothing runs as every plugin has, with the user's permissions, and its card says so as
before.

**Context.** ADR 30 refused a sandbox for plugins because a source or provider needs the
network and often runs helper programs, and ADR 38's decision 6 left plugins on consent.
The catalog opening puts the question back: listing packages that run with the user's
permissions means listing every plugin. A plugin's needs, measured against the three in
the tree, are its package, its data folder, Python's standard library and, for a source
on a web service, outbound TCP, name lookups and the trust store. None of that needs the
user's home, rox's data, the session bus or the display. The renderer sandbox already
holds that boundary, and ADR 38's amendment of 2026-11-28 already grants a declared
program's install, which is the helper program case.

**1. The same sandbox, the same tier, the same card.** A plugin's tier is ADR 38's
`Tier`, worded by the one enable card and recorded in the approval the same way, so a
manifest that asks for more, or a system that can enforce more or less, asks again. The
banner reads "Sandboxed: it can't read your files or use the network.", with "except for
what it asks for below." when it asks, then "It can keep files in a data folder of its
own." Each ask is a row under "It also asks for". The Plugins page names a plugin's tier
on its row.

**2. Asks under `capabilities`, opt-in.** `"sandbox": {"network": true, "read": [...]}`,
the renderer's `access` shape. `"unconfined": true` says a plugin runs with the user's
permissions on purpose and gets the stronger card line. Neither key is a capability the
card lists as one. Both live under `capabilities`, where an older host ignores an
unknown key, so a plugin that asks still loads there and runs with the card that host
gives it, which already says it isn't sandboxed. A new top-level key would move `api`.

**3. Where rox can't sandbox, it says so and asks.** ADR 38's decision 5 holds for a
plugin word for word. A plugin approved as sandboxed never starts unconfined: a host
whose sandbox can't be applied fails its start, which counts as a crash.

**4. Its home is its own folder, apart from its data.** `HOME`, the XDG folders and the
temp folder point into `plugin-home/<id>`, whose temp folder is emptied at every start.
The data folder `hello` names stays the plugin's to keep.

**5. Hosts aren't enforced.** A plugin granted the network reaches any address, as a
renderer granted it does. What it can send is what rox hands it plus what it reads in
its own folders: its config, secrets included; the queries, keys and seeds of calls into
its source; and, through `provider.*`, the artist, title, album and length of library
tracks rox asks about, which follow what the user plays and tags while that provider's
switch is on. Declared hosts enforced by a proxy in rox or a network namespace per
plugin stay their own decision.

**Consequences.** An author who wants the strong card for a plugin with no outside
service adds one key. One on a web service adds `network`, and the card says it can
reach any computer. A sandboxed plugin can't use the keyring, open a browser to sign in,
keep config in the user's home, use a program under home that it doesn't list, or read
a folder the user names in its config. The lyrics-folder example stays outside for that
last reason.

On NixOS the system's name service cache is a unix socket, which the filter refuses, so
a sandboxed plugin's lookups go to the servers in `resolv.conf` through glibc instead.

**Alternatives.** Sandbox by default now, as renderers are. Tones would run as it
does now asking, the Internet Archive example would lose the network until it asked,
the lyrics-folder example would lose its folder, and any plugin outside the tree that
signs in through a browser, keeps a token in the keyring or runs a program under home
would stop working. That's a product call. The default is one constant, and the record holds the
tier the user approved, so flipping it later moves a plugin that asked for nothing into
the sandbox and asks again only when its tier changes.

A top-level `sandbox` key. Clearer to read, and refused by every host before this one.

A second, plugin-shaped sandbox with a looser profile. Two profiles drift; one profile
with a data folder in place of the GPU and the cache keeps a single thing to test.

**Costs.** None measured past ADR 38's: starting confined adds under a millisecond, and
the tones example plays, browses and exports confined. A plugin that runs a program it
doesn't list, or reads under home, fails until its author changes it. The system paths
are tested on NixOS only.

**Open.**

- Should a plugin be sandboxed by default, with unconfined the ask, as a renderer is?
- Should the catalog list only sandboxed plugins, mark unconfined ones, or tier them by
  what they ask?
- A `read` ask for a folder the user picks in a config field, granted read-only by path
  and named on the card, would bring the lyrics-folder kind in. Worth a decision?
- Should the card name what rox hands a plugin with the network (its config, the tracks
  rox asks about), as a renderer's card names what rox sends it?
- Declared hosts, enforced: a proxy in rox, a namespace, or neither?
- Should a renderer's asks move to `capabilities.sandbox` too, so a package has one place
  for them whatever its kind?
