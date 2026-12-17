# ADR 39: Plugins run in the renderer's sandbox, held to the hosts they list

**Status:** Decided 2026-11-28 by Andrew: plugins are sandboxed by default for 2.0, and the proxy that holds a plugin to its hosts is built now. Proposed the same morning on spike K4. Built for Linux, with [the guide](../../03-implementation/10-plugins.md#the-sandbox). macOS and Windows are built by the amendments of 2026-12-17.

Decision: a plugin ([ADR 30](30-adr-plugins.md)) runs in the sandbox a renderer runs in
([ADR 38](38-adr-renderer-sandbox.md)) unless its manifest asks for
`capabilities.unconfined`. It reads and runs its own package, writes its data folder
and a home folder rox makes for it, uses the system's libraries and programs, and
reaches nothing else unless it asks under `capabilities.sandbox`: the network, either
as a list of hosts or as any computer, the read-only folders a renderer can ask for,
and a folder the user picks in one of its config fields. A plugin with a host list runs
in a network of its own whose one way out is a proxy in rox that holds it to the list.

**Context.** ADR 30 refused a sandbox for plugins because a source or provider needs the
network and often runs helper programs, and ADR 38's decision 6 left plugins on consent.
Opening Add-ons puts the question back: listing packages that run with the user's
permissions means listing every plugin. A plugin's needs, measured against the three in
the tree, are its package, its data folder, Python's standard library and, for a source
on a web service, outbound TCP to that service and the trust store. None of that needs
the user's home, rox's data, the session bus or the display. The renderer sandbox
already holds that boundary, and ADR 38's amendment of 2026-11-28 already grants a
declared program's install, which is the helper program case.

**1. The same sandbox, the same tier, the same card.** A plugin's tier is ADR 38's
`Tier`, worded by the one enable card and recorded in the approval the same way, so a
manifest that asks for more, or a system that can enforce more or less, asks again. The
banner reads "Sandboxed: it can't read your files or use the network.", with "except for
what it asks for below." when it asks, then "It can keep files in a data folder of its
own." Each ask is a row under "It also asks for". The Plugins page names a plugin's tier
on its row.

**2. Sandboxed by default.** Andrew's call for 2.0. A plugin that declares neither
`sandbox` nor `unconfined` runs sandboxed with no asks, the tier `"sandbox": {}` gets.
`"unconfined": true` runs it with the user's permissions and gets the strongest card
banner. Add-ons lists unconfined plugins only behind a filter.

**3. Asks under `capabilities.sandbox`.** `"network"` is a list of hosts or `true`;
`"read"` takes the renderer's folder names and `config:<key>`. Neither `sandbox` nor
`unconfined` is a capability the card lists as one. Both live under `capabilities`,
where an older host ignores an unknown key, so the manifest loads there and runs with
the card that host gives it, which says it isn't sandboxed. A new top-level key would
move `api`, and this doesn't: the wire is the same, and a plugin that needs more than
the sandbox says so in a key every host since 2.0 reads.

**4. Where rox can't sandbox, it says so and asks.** ADR 38's decision 5 holds for a
plugin word for word. A plugin approved as sandboxed never starts unconfined: a host
whose sandbox can't be applied fails its start, which counts as a crash.

**5. Its home is its own folder, apart from its data.** `HOME`, the XDG folders and the
temp folder point into `plugin-home/<id>`, whose temp folder is emptied at every start.
The data folder `hello` names stays the plugin's to keep.

**6. A host list is held.** Andrew's call. Each entry is a lowercase host name of two
labels or more, a `*.` name standing for exactly one label more, or an IP literal, with
an optional port, 443 unless written; `http://` in front is plain HTTP, port 80 unless
written. This machine, link-local, the metadata address and the reserved ranges can't
be listed, and a list that doesn't parse refuses the manifest. The card shows each
entry as written, says what a wildcard, plain HTTP and a private address mean, and folds
a long list behind its count. A changed list asks again.

The plugin runs in a user and network namespace of its own with only loopback in it,
made in the child before exec. A socket the child listens on there is the proxy's: rox
accepts on it from its own namespace and dials out, after checking the host and port
against the list and resolving the name itself. Only a public address is dialled for a
name, and the one checked is the one dialled, so a listed name that resolves to the
user's own network is refused. A literal in a private range is dialled, since the card
named it as a computer on the user's own network. The proxy tunnels `CONNECT` and
forwards plain HTTP for an `http://` entry, never terminates TLS, closes stalled
tunnels, and goes when the plugin does. The seccomp filter is the network one, and
Landlock from ABI 4 lets the plugin connect to the proxy's port only. A refusal is
logged with its host and shown on the plugin's row.

A TCP port inside the plugin's own namespace beats both a unix socket and a port on the
machine's loopback. A unix socket is the smallest hole, and most HTTP clients can't use
a proxy over one; allowing `AF_UNIX` by path would also open the session bus and the
display, since Landlock doesn't hold connect on a socket path. A port on the machine's
loopback needs a secret in the proxy URL to keep other local programs off it, and the
port rule Landlock has is by number with no address, so the plugin could reach any host
on the internet at that number. In its own namespace the port is reachable by the
plugin's own processes and nothing else, every client that reads `HTTPS_PROXY` works,
and nothing else in that network leads anywhere.

**7. A folder the user picks.** `"read": ["config:<key>"]` names a config field that is
a string with `"format": "folder"`. The tier records the field, not the path: setting
the folder on the Plugins page is the user's own act in rox, which only rox writes, so
it's the consent and asks for no card. At each start the folder in the field is granted
read-only when it's a folder held to ADR 38's grant rule, and no step on the way to it
leads into rox's data, where a plugin's own folders are. The page shows the granted
path under the field. A changed folder restarts the plugin with the new one.

**8. A plugin switched on before the default keeps its switch.** Its approval recorded
no tier, given for a card that said it runs with the user's permissions. It runs
sandboxed, which only takes access away, as ADR 38 decided for a renderer approved
before its record. It doesn't run silently in another tier: its row says it runs in the
sandbox now until the next approval, and says what its author has to declare once it
stops, and its next card lists the move as a change.

**Consequences.** A plugin that needs nothing past its folders runs confined with nothing
written. One on a web service lists its hosts, and the card names them. A sandboxed
plugin can't use the keyring, keep config in the user's home, use a program under home
that it doesn't list, or wait for a sign-in on a local port. It can still have rox open
a sign-in page: a notice link, an action's link and `source.link` open when the user
clicks. With a host list, a client that ignores the proxy variables, UDP, QUIC and a
helper program without proxy support reach nothing; such a plugin asks for any host.

`"network": true` keeps reaching any address directly, this machine's and the user's
own network included, as a renderer granted the network does, and the card says so. It
isn't sent through the proxy: that would break every protocol but HTTP for the one ask
that exists to allow them.

What a plugin with the network can send is what rox hands it plus what it reads in its
own folders: its config, secrets included; the queries, keys and seeds of calls into its
source; and, through `provider.*`, the artist, title, album and length of library tracks
rox asks about. A host list bounds where that can go.

rox never fetches a URL a plugin returns for a stream: the plugin hands rox bytes
through `source.read`, and links open in the user's browser only on a click. So a host
list isn't sidestepped by making rox fetch.

On NixOS the system's name service cache is a unix socket, which the filter refuses, so
a plugin with `network: true` looks names up through the servers in `resolv.conf`. One
with a list doesn't look anything up: the proxy does.

**Alternatives.** Opt-in, a plugin asking for the sandbox, as proposed: every plugin
written in the meantime would assume the user's home, and flipping later would break
them all at once, ADR 38's argument for renderers.

Hosts unenforced, the card saying "any computer" for every plugin with the network.
Cheaper, and Add-ons couldn't tell a plugin for one service from one that can
reach the user's router.

A unix socket for the proxy, or a port on the machine's loopback with a secret: see 6.

Every plugin with the network behind the proxy, for the private-range check. Rejected
in the consequences above.

A top-level `sandbox` key. Clearer to read, and refused by every host before this one.

**Costs.** None measured past ADR 38's for starting confined. A host list adds a fork's
probe once a session, a namespace at each start, and a thread per tunnel direction in
rox. A plugin that runs a program it doesn't list, or reads under home, fails until its
author changes it. The system paths are tested on NixOS only, and the namespace needs
unprivileged user namespaces: a system that refuses them, as some distributions do by
default, gets the gap on the card and any host.

**Open.**

- Should a renderer's asks move to `capabilities.sandbox` too, so a package has one place
  for them whatever its kind?
- Should `*.` refuse a name directly under a public suffix, like `*.co.uk`, which needs
  the public suffix list?
- A user whose network only lets traffic out through their own proxy reaches nothing
  from a plugin with a host list, since rox dials directly. Should rox's proxy chain to
  the user's?
- Should a sandboxed plugin get somewhere better than plain files for a token, now that
  the keyring is out of reach?

**Amended 2026-11-28: the card says what it could send.** Andrew's call, on whether the card should name what rox hands a plugin with the network, which this record left open. When a plugin's tier lets it reach the network, the card adds one line under the network ask naming what it could send there, built from what its manifest makes rox hand it: what's in the folders it reads, what the user types into its settings with passwords named, what the user browses, searches for, plays and keeps through a source, what they fill in for an action, the tags of tracks a lyrics or tag provider is asked about and the artists an artist provider is asked about while that switch is on, and the paths of its own folders, which can show the user's name. A renderer with the network gets the same line from the same function, for what rox sends it. The banner is unchanged, and the line follows from asks the approval already records, so tiers, keys and change lists are unchanged.

**Amended 2026-12-03: the banner's words.** The banner quoted in 1 and the items of the line under the network ask are reworded by [ADR 35](35-adr-package-security.md)'s amendments of the same date, and the asks sit under "It asks for". What each one claims, the tiers and the keys are unchanged.

**Amended 2026-12-17: Windows.** A plugin gets [ADR 38](38-adr-renderer-sandbox.md)'s Windows container with its data folder in place of the cache, the same desktop and job as a renderer, and the same gaps on the card. A host list goes through rox's proxy as on Linux. The plugin's container has no network capability, so it reaches the proxy through a forwarder: rox's own binary in the same container, listening on a loopback port only that container can reach, relaying each connection over a named pipe only that container can open. The proxy and the forwarder take ports the system picks, since loopback ports are shared by every user on the machine. Measured from a non-elevated process: an undeclared host, another port, a private address and plain HTTP were refused, a declared host and a wildcard match went through, a direct connection without the proxy failed, and neither the test process nor a second container reached the forwarder's port. The forwarder needs rox's binary to sit under a system folder or one rox can grant, as an installed rox does.

**Amended 2026-12-17: 7's folder on Windows.** A folder the user picks is held to 7's rule as before and reaches the plugin through rox's file handover under [ADR 30](30-adr-plugins.md)'s amendment of the same date, as 3's folders do, so rox writes no permission on it. On Linux and macOS the plugin also reads it directly, and the handover answers with the path.

**Amended 2026-12-17: plugins on macOS.** A plugin on macOS runs under the Seatbelt profile of [ADR 38](38-adr-renderer-sandbox.md)'s amendment of the same date, without the graphics rules: its package and its interpreter's install to run, its home and its data folder to write, the folders it asked to read, and the network when it asks. Seatbelt filters the network by port and by local or remote and never by name, and macOS has no network namespace to keep a listener in. A host list is held all the same, by the proxy of this record: rox binds a port on `127.0.0.1` that the system picks at each start, the profile allows the plugin outbound TCP to that port and nothing else, and the proxy variables name it. The plugin can't look a name up, bind, or reach any other port of this machine, so `gaps.hosts` is false on macOS. One thing is weaker than on Linux: the port is on the machine and not in a namespace, so another local program can connect to it while the plugin runs. The proxy serves it as it serves the plugin, the listed hosts and nothing else, which a program outside the sandbox could reach anyway. A renderer with no network can't connect to it, and a plugin with a list of its own reaches its own port alone. With any network a plugin also reaches the two system services that judge a certificate, without which the system's own TLS refuses every connection.
