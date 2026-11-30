# Security policy

## Reporting

Report privately through [GitHub's vulnerability reporting](https://github.com/zealsprince/rox/security/advisories/new) or email andrew@zealsprince.com. [zealsprince.com](https://zealsprince.com) links to everywhere else I'm reachable. Don't open a public issue for anything exploitable. You'll hear back within a week, and you'll be credited in the fix unless you'd rather not be.

## Scope

The latest release and `main`. In scope:

- Untrusted files: audio, tags, cover art, playlists, lyrics, and `.roxw`, `.roxo`, `.roxp` and `.roxr` packages. Memory corruption from a crafted file and path traversal through an m3u are examples.
- Credentials leaking anywhere.
- A plugin or renderer reaching more than its enable card names, or a plugin reaching a host its list doesn't name.

Crashes without a security angle are regular bugs for the [issue forms](https://github.com/zealsprince/rox/issues/new/choose).

## Trust model

- Nothing in a plugin or renderer runs until the user switches it on and confirms its card. The approval covers a hash of every file, and any change switches it off until it's confirmed again.
- On Linux, plugins and renderers run in a sandbox (Landlock, a seccomp filter and no_new_privs) unless the manifest asks to run unconfined, which the card says. Sandboxed, a package reads its own files, writes only its own folders, and has no network unless it asks.
- A plugin with a host list reaches only those hosts, through rox's proxy in a network namespace of its own. Loopback, link-local and other special addresses are refused even when a listed name resolves to one.
- On a kernel too old for part of the sandbox, rox enforces what it can and the card names what it can't stop.
- macOS and Windows have no sandbox yet. There, plugins and renderers run with the user's permissions, and the card says so.
- The [control socket](README_IPC.md) is local only and guarded by file permissions, so anything running as the user can drive rox.
