# ADR 22: External control over a local socket, schemas make the disk editable

**Status:** Decided

Decision: rox's machine interface is newline-delimited JSON-RPC over a local socket,
which is a Unix domain socket on Linux and macOS and a named pipe on Windows,
implemented in a `rox-ipc` crate. The protocol opens with a version handshake and then
carries two kinds of traffic. Request/response covers transport, queue edits, library
queries, and now-playing metadata. An event subscription pushes playback state, track
changes, and queue revision bumps out to whoever is listening.

MCP support is a separate thin stdio binary, `rox-mcp`, that proxies the socket, gated
behind an opt-in "Enable AI features" setting. Workspace files gain a JSON Schema derived
from the Rust bundle types, stamped into every saved file through `$schema`, and the
workspaces folder is watched so a file edited on disk re-applies live. An icecast
broadcast sink completes the surface on the audio side, where rox pushes the stream out
rather than serving it. rox never hosts an HTTP server.

The capability being adopted here is the one other players get by bundling a web server:
outside programs can read the library, pull metadata, and drive playback, so anyone can
build their own front end on their own machine. What's refused is the delivery mechanism,
for three separate reasons. A web UI would throw away rox's theming, which is most of
what the product is. A server means opening a port and then owning an authentication
story and an attack surface, which is a lot of security work for a music player to be
carrying. And the streaming that those servers usually exist to do is a different problem
with a different answer, covered by the icecast sink below.

A D-Bus extension was the other candidate, and it lost on platform reach. It's the
idiomatic answer on Linux and a foreign one on Windows and macOS, and rox ships on all
three, so choosing it would mean either a second mechanism for the other two platforms or
treating them as second-class. MPRIS still exists as the standard desktop shim through
souvlaki; the socket is the real surface behind it.

The socket authenticates through filesystem permissions, which is the same model mpv's
JSON IPC and mpd's protocol use, so the prior art is well worn. Its one real cost is that
a consumer needs a socket client where a web server would have let someone reach for
curl. That's acceptable because the consumers are programs rather than people at a
prompt, and the small bundled CLI covers the shell case while doubling as a reference
client for anyone writing their own.

Push matters as much as pull. A front end that can't subscribe to changes will poll for
them instead, which is wasteful and always slightly behind, so the event stream is part
of the contract from the first version rather than something added once someone
complains. It reuses the queue revision counter and engine command machinery that already
exist internally, so it's a new exposure rather than new plumbing.

The surface also includes a debug scope, things like a panel-tree dump and a settings
snapshot, which no external consumer has any use for. Those exist because the socket
doubles as the runtime test surface: with them, verifying what state the app is actually
in can be done against a live instance by a script or an agent instead of by a person
looking at the window. Anything about pixels stays a screenshot job.

MCP layers on cleanly because of a constraint in how clients work: they spawn stdio
servers as child processes, and a long-running GUI can't be one. Embedding MCP in rox
would force the HTTP transport this ADR refuses, so `rox-mcp` is a proxy binary
instead, stdio on one side, the socket on the other. Its tool surface is by
construction a subset of the native one, which keeps a single contract to version and
makes the MCP impossible to drift ahead of what the socket can do.

The "Enable AI features" toggle is on the Application settings page, off by default, and
reveals the MCP page and the ML models page. It gates what talks to AI tooling: the
MCP, and any future LLM-facing feature. The built-in acoustic analysis keeps running
either way, so nothing an existing library depends on changes when the toggle moves.

The icecast sink is the audio half of the refused web server. rox connects out to an
icecast server as a source client, encoding the processed stream beside ADR 19's
output modes. Everything downstream (the mount, the listeners, the network face) belongs
to icecast. Paired with the socket this completes the homegrown front end
story end to end: control over the socket, audio embedded from the stream, and rox
still owning no HTTP surface. The trade against serving audio directly is a required
external icecast instance, which is the point, since running one is a choice made
by someone who wants to broadcast rather than a port open on every rox install.

Workspaces are already one JSON file each on disk, so machine-editability is a schema
and a watch away. The schema is derived from the bundle types with schemars rather
than written by hand, because a hand-written schema drifts and a derived one can be
held to the types by a test comparing the committed file against the derive output.
It describes the current write shape only. The read side's legacy folding accepts old
shapes the writer never produces, and the schema doesn't cover them. With
`$schema` in every saved file, editors validate and autocomplete for free, and the
same hinting makes agent edits reliable. The watch on the workspaces folder
closes the loop: edit on disk, see it apply.

Out of scope: remote access to the socket (anyone who wants it can proxy it; rox keeps
the surface local), and the Jellyfin and streaming-service integrations, which point the
opposite direction, rox as a client of remote services rather than a service to local
clients.

**Amended 2026-10-05: plugins over the socket.** Andrew's product call, after asking
whether MCP could talk to plugins: MCP may call into a plugin, and a plugin still never
calls out. The socket gains `plugins.list`, `plugins.browse`, `plugins.search` and
`plugins.action`, the same calls the source browser and the action menus make, and
`rox-mcp` gains a tool for each. A job an action starts shows in `tasks.status` under
`plugin_jobs`, and `tasks.stop` takes its number. [ADR 30](30-adr-plugins.md)'s line
holds: every call is one rox makes, so a plugin can't tell a socket client was behind
it and gets no way to call back.

MCP's reach into plugins has its own switch, "Let MCP Clients Use Plugins" on the MCP
page, off by default and checked on every call like the other two. Turning MCP on for
playback shouldn't hand a model every plugin's actions. An action acts on the plugin's
service and can change things there. A plugin's titles, notices and messages also reach
the model as they are, which puts third-party text in the same context as tools that
start hour-long passes and rewrite tags. With the switch off, `rox-mcp` refuses the
plugin tools and holds `plugin_jobs` back from `get_tasks`, and the tools' descriptions
tell the model to read plugin text as data. The socket doesn't check the switch itself:
it can't tell `rox-mcp` from `roxctl`, and the switch is about AI tooling. Rows a plugin
synced were already in `library.search` and stay there either way, since they're the
user's library.

A client's action is held to what the menu would offer: declared where it's run, on
items whose known flags allow it, with params that fit the action's schema. It ends in
the toast a picked action gets, titled as a client's. An outcome that only names a
folder never opens the file manager, since no click asked for it.

**Amendment decided 2026-11-15, with [ADR 31](31-adr-workspace-archives.md): the loop
moves to the live look.** A saved workspace is a `.roxw` zip, so it is no longer the
file a person edits. The live look's `workspace.json` in the data directory is: it stays
text, its files sit in `assets/` beside it, and an edit made outside rox re-applies the
look the way an edit to the active saved workspace used to. Saving turns the live look
into a `.roxw`. A saved archive isn't edited in place, and one replaced on disk by
another tool still re-applies when it's the active workspace. The manifest inside an
archive carries `$schema` pointing at the schema of the release that wrote it.

**Amended 2026-11-23: preferences and file paths over the socket.** Andrew's product call.
The socket reads and sets preferences from a fixed table of keys, `settings.list`,
`settings.get` and `settings.set`, and each set goes through the setting's own setter, so
the app follows the way it does for the switch in Settings. Credentials, where data
lives, the output device, the update channel and every approval gate are not in the
table. Verbs that take a path stand in for a picker or a save prompt and call the same
function the UI calls once a path is picked. An export refuses a path that already
exists, because a socket call has nobody to confirm an overwrite with. No verb approves,
enables, applies or places anything, and the MCP server exposes none of it.
`ROX_NO_NATIVE_DIALOGS` makes rox refuse native pickers, browser links and file-manager
reveals, for automated runs, where a picker raised through the desktop portal would land
on the real screen.

**Amended 2026-11-28, for Andrew's review: a sandboxed plugin's proxy.** [ADR 39](39-adr-plugin-sandbox.md) has rox accept connections from a plugin with a host list and forward them to those hosts. That isn't the server this ADR refuses. The refusal is of a port on the user's machine that rox would then owe an authentication story and an attack surface for, and of rox serving local clients. The proxy's socket is made by the plugin's own child inside a network namespace that holds nothing else, so no program outside that one sandboxed plugin, local or remote, can reach it, and being inside the namespace is the authentication, the way filesystem permissions are for the control socket. It serves no content and no API: it dials out to the hosts the user approved, which is rox as a client of remote services on the plugin's behalf. A listener on the machine's own loopback or any other interface stays refused, and so does anything that answers more than one plugin.

**Amended 2026-12-02: the debug methods that act are in debug builds only.** Andrew's call. Any process running as the user can reach the socket, and a synthetic click from `debug.click` could press Switch On on a plugin's or renderer's consent card, which only the user's own click may do. So every debug method that sends input, dispatches an action or changes state as a gesture would (`debug.action`, `debug.key`, `debug.type`, `debug.click`, `debug.hover`, `debug.scroll`, `debug.workspace`, `debug.canvas_clock`, `debug.milkdrop`, `debug.device_lost` and `debug.reload_plays`) is compiled out of a release build, which answers them as unknown methods. The ones that only read stay: `debug.windows`, `debug.actions`, `debug.panels`, `debug.settings`, `debug.thumbs`, `debug.entities` and `debug.frames`. The test harness runs debug builds and keeps working. Scripted UI driving against a release build is gone. `roxctl` and `rox-mcp --dev` say so when a release rox refuses one.
