# ADR 38: Renderers are confined by what they ask for

**Status:** Decided 2026-11-26, on spike LL-S; built for Linux, with [the guide](../../03-implementation/11-renderers.md#the-sandbox). macOS and Windows are built by the amendments of 2026-12-17, and the plugins' confinement in 6 by [ADR 39](39-adr-plugin-sandbox.md).

Decision: a renderer ([ADR 37](37-adr-render-targets.md)) runs in a sandbox by default.
Where the platform allows, rox starts it with no network of any kind and no filesystem
beyond its own package folder, read-only; a cache folder rox makes for it; and the
system's libraries and GPU device nodes. It can't read the user's files, rox's data or
rox's process, and can't reach the session bus or the display server. A renderer asks
for more in its manifest, the card names each ask, and a renderer that wants to run as
today asks to run unconfined.

**Context.** A package is a stranger's program that rox runs: a plugin or a renderer
([ADR 30](30-adr-plugins.md), ADR 37). Until now the model was consent. A card names
what rox gives the package, the user approves it at an exact hash ([ADR
35](35-adr-package-security.md)), and the program then runs with the user's full
permissions. The card said so: "It runs as a program on this computer with your
permissions. rox doesn't sandbox it." Measured on 2026-11-26, an approved renderer could
read rox's own environment through `/proc`, the user's SSH and config folders and rox's
data folder, and open any socket.

Three things rox does are hygiene, and none of them confines anything: a child inherits
only its pipes and the handles rox lends it; it gets an allowlisted environment; it dies
with rox.

ADR 30 refused sandboxing for plugins because a source or provider needs the network and
often runs helper programs. A renderer needs neither. It needs the GPU, its own folder,
the handles rox lends, and its pipes. Spike LL-S showed a renderer runs at full speed
with exactly that, on Linux, with no helper program and no privileges.

**1. A renderer is sandboxed by default.** A renderer that asks for nothing extra runs
confined. Andrew's call for 2.0, over shipping it opt-in first.

**2. The card says what is enforced.** A sandboxed renderer's card reads "Runs in a
sandbox. It can use the graphics card and its own cache, and can't read your files or
reach the network." The line is shown only when rox can enforce it on this system. On a
kernel that enforces less, the card adds a line for each thing it can't stop.

**3. A package asks for more in its manifest, and the card names each ask.** Under
`capabilities.renderer`: `"access": {"network": true, "read": ["pictures", "music",
"videos", "documents", "downloads", "library"]}`. Each is a grant like the palette or the
cover: named on the card, re-approved when it changes. `library` is every folder in
rox's library when the renderer starts, and the others are the user's standard folders
as the platform names them. Every read is read-only. Network access is TCP and UDP to
any address, this machine's included, and never a unix socket, so never the session bus
or the display server.

**4. Unconfined is a tier a package must ask for.** `"unconfined": true` gets today's
behaviour and a stronger card line. Nothing is forbidden; it is visible. The Renderers
page marks which tier each renderer is in.

**5. Where rox can't sandbox, it says so and asks.** On a system without the mechanism,
a renderer that would be sandboxed elsewhere shows a card that says it will run with
the user's permissions here. A renderer approved as sandboxed never silently runs
unconfined: if the mechanism goes away, or applying it fails, it switches off and asks
again. The approval records the tier the card read out, every grant and every gap in it,
so a manifest that adds an ask or `unconfined`, and a system that can enforce more or
less than it could, each need a fresh yes. A renderer approved before this record keeps
its approval and runs in the sandbox, which only takes access away.

**6. Plugins stay as they are for now.** They keep the consent model and gain what is
cheap: the allowlisted environment (done), and filesystem confinement to their package
and data folders once their declared `programs` are mapped to paths. Enforcing which
hosts a plugin may reach needs a proxy inside rox or a network namespace per plugin;
that is its own decision and is not made here.

**7. Linux first.** Landlock for files, TCP and signals, plus a seccomp filter that
denies `socket(2)`, which closes what Landlock on current kernels leaves open (UDP,
netlink, unix sockets by path). For a renderer granted the network the filter allows
only the internet families. macOS and Windows follow with their own mechanisms (a
Seatbelt profile; an AppContainer), each needing a spike. Until then they are case 5:
the card says the renderer runs with the user's permissions on this system.

**8. Its home is its cache folder.** Andrew's call. A sandboxed renderer's `HOME`, its
XDG folders, its temp folder and the GPU drivers' shader caches all point into the cache
folder rox makes for it, and the user's home isn't named anywhere in its environment. A
library that writes under `$HOME` on its own then writes somewhere the sandbox lets it,
and one that reads the user's config there finds none.

**9. An interpreter outside the system's folders gets its own install, and nothing
more.** Andrew's call. A script renderer whose entry resolves to an interpreter outside
the system's folders and its package, as one under the user's home, is granted read and
run on what that interpreter needs to start: the file it resolves to, always, and its
install's `bin` and `lib` when it sits in a `bin` whose parent's `lib` holds something
named for it, as a pyenv's or a venv's does. Every link on the way to the file is looked
at, since a venv's packages are beside the link and not beside the Python it points to.
The install is held to the rule a read ask is: never the user's home, a folder above it,
or a folder holding or inside rox's data folder. The paths granted are part of the tier,
so the card names them and an interpreter at another path asks again.

The Program Folders aren't granted as a whole. They're where rox looks for an
interpreter, and a user can list any folder there, their home included, so granting
them would hand a renderer whatever else those folders hold, to run as well as read,
with nothing on the card to say what that is. One program's install is a few folders the
card can name.

**Consequences.** An author who wants a renderer to "just run" as before adds one line
to the manifest and gets a stronger card. Everyone else gets confinement for free.

A renderer can't keep config in the user's home, use anything under home beyond its own
interpreter's install, or call a local service over a unix socket. It vendors what it
needs, which ADR 30 already advises for the hash.

A script renderer's interpreter can read the system's library tree, and its own install
when that's outside it. The boundary is otherwise the same as a native renderer's: not
home, not rox's data, not the network.

What the sandbox does not stop: a renderer hanging or resetting the GPU, which takes
rox's device with it (rox restarts on device loss); learning that a path exists through
`stat`; drawing anything it likes in its own target. A renderer granted the network can
reach any service on this machine that listens on a TCP or UDP port.

Add-ons can require the sandboxed tier for what it lists by default, and show
unconfined packages behind a filter. Provenance is separate and still open: a publisher
key per Add-ons entry, so an update is known to come from whoever published the version
the user approved.

**Alternatives.** Opt-in for 2.0, a renderer asking to be sandboxed, with the default
flipped later. Every renderer written in the meantime would assume the user's home, and
flipping the default would break them all at once.

A network namespace for the no-network case. It takes away TCP and UDP and leaves unix
sockets by path reachable, which is how the session bus and the display are reached, so
the filter is needed anyway.

**Costs.** Nothing measurable in frame rate or frame time on the machine the spike ran
on, and none again for the five renderers it was built against: each drew at the same
rate confined and unconfined. Starting confined costs under a millisecond more. A cold
shader cache on a renderer's first start, since its cache folder is its own.
A renderer that needs something the profile doesn't name fails until its author asks
for it or ships it, and the profile's system paths are tested on NixOS only.

**Open.**

- Should Add-ons refuse unconfined packages, or only mark them?

**Amended 2026-11-27: the card's words.** Andrew's call after reading the rebuilt card, whose rows didn't say what they were. A sandboxed renderer's banner now opens with what it can't reach: "Sandboxed: it can't read your files or use the network.", then "It can use the graphics card and a cache folder of its own." Its asks are listed under "It also asks for", what this kernel can't stop under "This system's kernel can't stop it", and what rox sends it under "It will have access to". The package's description now comes before the banner, under its own caption. Each line claims what it claimed before, so the tiers, the asks and the approval record are unchanged. This supersedes the line quoted in 2.

**Amended 2026-11-27: a banner for a renderer that asks.** A check of this record against the code. A sandboxed renderer that asks for the network, a folder or an interpreter outside the system's folders reads a banner of its own, "Sandboxed: it can't read your files or use the network, except for what it asks for below.", and the amendment above quotes the banner of one that asks for nothing. The second line and the lists under it are the same for both.

**Amended 2026-11-28: a program the manifest declares gets the interpreter's grant.** A check against a renderer whose launcher in its package runs a runtime from the user's home, which section 9 refused, since the launcher was the interpreter. Each program the manifest lists in `programs`, resolved on the package's search path before the sandbox goes up, is granted what section 9 grants an interpreter outside the system's folders, under the same rule and the same card row, whose words name programs when the manifest declares any. Its paths are part of the tier, so a program at another path asks again. A program the manifest doesn't declare gets nothing, and a renderer that declares none gets what it got before.

**Amended 2026-11-28: plugins can ask.** Decision 6's filesystem confinement for plugins is [ADR 39](39-adr-plugin-sandbox.md), proposed: a plugin that asks gets this sandbox with its data folder in place of the GPU and the cache. One that doesn't ask stays as 6 says. Host enforcement stays undecided.

**Amended 2026-11-28: plugins sandboxed by default.** Andrew's call. [ADR 39](39-adr-plugin-sandbox.md) is decided: a plugin runs in this sandbox unless it asks for `unconfined`, and a plugin with a host list is held to it by a proxy in rox. Decision 6 no longer describes plugins. A renderer's tier, its key and its card are unchanged.

**Amended 2026-11-28: what a renderer with the network could send.** [ADR 39](39-adr-plugin-sandbox.md)'s card line applies to a renderer: under its network ask, one line names what it could send to any computer, from what it reads and what rox sends it. Its tier, key and change list are unchanged.

**Amended 2026-12-03: the banner's words.** A renderer that asks reads a first line built from its asks under [ADR 35](35-adr-package-security.md)'s amendment of the same date, in place of the banner quoted in the 2026-11-27 amendments, and its asks sit under "It asks for". The tiers, the keys and the second line are unchanged.

**Amended 2026-12-13: a native renderer gets rox's Vulkan loader.** Andrew's call, after the Ember release check found its release build carries no path to `libvulkan.so.1`, which the packaged rox on NixOS doesn't pass on: "rox hands a renderer the library path it found Vulkan on itself, so any native renderer works on NixOS without a patched binary." On Linux a native renderer's `LD_LIBRARY_PATH` starts with the folder of the `libvulkan.so` rox has mapped, unless that folder is one the linker searches anyway or the inherited path already holds it. It's one folder and no other variable, and the environment allowlist is unchanged. The sandbox's rules are unchanged too: a sandboxed renderer opens that loader only when it sits under a folder it may already run from, `/nix/store` among them. The tiers, keys and card are unchanged.

**Amended 2026-12-17: Windows.** Built to 7's mechanism list for Windows, with [the guide](../../03-implementation/11-renderers.md#the-sandbox). Each package runs in a plain AppContainer of its own, `rox.<copy>.r.<id>` for a renderer and `rox.<copy>.p.<id>` for a plugin, where `<copy>` is a hash of rox's data folder so two copies of rox on one account never share or sweep each other's containers, registered for the signed-in user with no admin and deleted with its grants when the package is uninstalled. The container reaches only what rox grants its SID: read and run on the package folder and an interpreter's install outside the system's folders (9's rule, a python.org install or a venv's base named by its `pyvenv.cfg`), and read and write on its cache folder, which is its `HOME`, `USERPROFILE`, `APPDATA`, `LOCALAPPDATA` and `TEMP`. rox writes those grants after the files are in place, at each start, and takes them off when the last process using them ends. A ledger in rox's data folder names each grant before it's written, so a crash between grant and removal is undone at the next start. rox writes no permission on the user's own folders, so 3's reads reach a renderer through rox's file handover in the amendment below. A folder whose permissions rox can't change fails that package's start and names the folder.

rox starts a package through its own binary, which adds the container and hands on only the handles rox lends, then exits with the package. The package runs on a desktop of its own inside a job that refuses the clipboard, other windows' handles, display changes and logging off, and dies on a crash without putting a dialog on the user's desktop. Measured on Windows 11 from a non-elevated process: a confined renderer couldn't read the user's home, Documents, AppData or rox's data folder, couldn't write outside its cache, couldn't open rox's process, couldn't see or find any window on the user's desktop including the taskbar, couldn't read the screen or the clipboard, and couldn't reach any TCP or UDP listener on the machine. The network ask is the `internetClient` and `privateNetworkClientServer` capabilities: the internet and the local network, never this machine's loopback, which narrows 3's "this machine's included" on Windows.

What it doesn't stop, each named on the card under "Windows can't stop it": reading the registry, `HKEY_CURRENT_USER` and `HKEY_LOCAL_MACHINE` alike, and reading or changing anything on a FAT or exFAT drive, which keeps no permissions. A low-level keyboard hook installs, on the package's own desktop: with someone typing on the user's desktop, a keyboard hook, a mouse hook, `GetAsyncKeyState` and raw input each saw nothing in the container, and each saw the typing unconfined. A datagram to a public address without the network ask leaves no error at the sender, and a capture on the measured machine showed none of a confined package's DNS queries leave it, sent straight to a resolver or through Windows. Starting a confined package costs 0.7 to 1.7 seconds on the measured machine against 37 ms unconfined, most of it writing the interpreter's grant, and taking the grants off runs on a thread of its own.

Where rox's data folder is on a drive that keeps no permissions or on a network drive, rox can't sandbox here, and 5's card says why. The registry and FAT gaps are in the approval key, so an approval given on Linux asks again on Windows. Linux's tiers, keys and card are unchanged.

**Amended 2026-12-17: files through rox.** Andrew's call for Windows, where rox writes no permission on the user's folders: a package lists and opens the files in the folders 3 names by asking rox, under [ADR 30](30-adr-plugins.md)'s amendment of the same date. A renderer asks on stdout with a `files` line and reads the answer on stdin. On Windows rox opens the file and hands over a read-only handle; on Linux and macOS the answer is the path, which the sandbox lets it open. A request outside the folders, into rox's data folder, or for anything but a plain file is refused with one answer that doesn't say whether the thing exists. Requests have a rate of their own inside the flood rule and don't count as frame announces, and the work runs off the thread that reads the renderer's lines.

**Amended 2026-12-17: macOS has its sandbox.** Andrew's call, after an experiment ran Ember and the Three.js kit under a Seatbelt profile on an M1 Pro. Decision 7's "macOS follows with a Seatbelt profile" is built: on macOS a sandboxed renderer runs under a profile that denies everything and allows back its package, the system's software folders, its interpreter's install, its cache folder, Metal, and what it asked for under `access`. The tiers, the keys and the card are Linux's, and `Support::Sandbox` on macOS carries no Landlock ABI and no gap. These choices are specific to macOS:

- **sandbox-exec applies it.** rox runs the renderer as `/usr/bin/sandbox-exec -p <profile> <program>`, which calls `sandbox_init` on itself and execs the program. The other route is `sandbox_init` in the child between fork and exec, as Landlock is applied, and it is ruled out: that call allocates and takes locks, and rox forks with other threads running. Apple marks sandbox-exec deprecated and still ships it and uses the same profile language for its own services. If a release drops it, the replacement is a helper of rox's own that does what sandbox-exec does. A probe applies a profile for real at the first ask, so a rox that can't confine says so on the page and starts no renderer approved as sandboxed.
- **Paths are parameters.** No path is written into the profile's text. Each goes in as a `-D` parameter, so a folder name can't close a string and add a rule.
- **The Nix store is granted a path at a time.** Linux grants `/nix/store` whole. On macOS under Home Manager the user's dotfiles are links into the store, and the experiment read `~/.zshrc` through a rule for it. An interpreter from the store gets its closure as Nix records it. A native program in the package gets the `lib` folder of each store path its load commands name and those paths need, since what a package's binary names becomes a rule and a whole store path can be a Home Manager generation.
- **A renderer's shader cache is its own.** Metal keeps compiled pipelines in two folders under the user's cache folder, shared by every program of the user, and a renderer allowed in them could read and replace another program's compiled shaders. With no cache Ember took 6 s to build its scene at every start, and reading the shared one without writing it was no faster. macOS adds the value of `DIRHELPER_USER_DIR_SUFFIX` to the cache folder it hands a program, so rox starts each renderer with a suffix named for its cache path and allows that one folder. Its first start compiles (Ember: 6.1 s to the first frame), and later ones read back (107 to 154 ms). A program that ignores the variable is refused the shared folders and compiles at every start. The folder is named for the cache path, which is the renderer's id under rox's data folder, so an update keeps it and removing the renderer removes it with the cache.
- **No surface is looked up.** The graphics rules open IOSurface's root client, and through it a program can look up any surface another program made global, by an id that is a small number. Syphon shares pictures that way, so a renderer with the client open read a sender's picture in a test. A renderer draws into the frames rox lent and makes no surface of its own, so the client is shut: Ember, Aero and Three Field drew at the same rate without it.
- **Software folders are named one at a time.** `/usr/bin`, `/usr/lib`, `/usr/libexec`, `/usr/sbin` and `/usr/share`, and under each Homebrew prefix `bin`, `sbin`, `lib`, `libexec`, `opt`, `Cellar`, `Frameworks` and `share`. Neither `/usr`, `/usr/local` nor `/opt/homebrew` is granted whole: a prefix's `etc` and `var` hold the user's service configs and data, and a rule for `/opt/homebrew` read a Postgres data folder. With the network, the certificate bundle and settings Homebrew's OpenSSL reads under `etc` are allowed by name.
- **xcrun's cache is moved.** A `/usr/bin` shim such as `python3` finds its program through a cache of tool paths in the user's temp folder, which every shim outside the sandbox trusts. A confined program allowed to write it pointed `git` at a script of its own, and the next `git` the user ran was that script. So the shared file isn't readable or writable, and `xcrun_db` in the child's environment keeps a cache in the package's own folder.

`file-read-metadata` is allowed everywhere, which is what lets the loader walk to a granted path: a renderer learns that a path exists and its size, as it does on Linux. What a renderer wrote is never run or mapped as code.
