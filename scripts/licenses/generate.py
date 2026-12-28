"""Writes licenses/THIRD-PARTY.txt: what rox includes, and the full license text of each part.

    direnv exec . python3 scripts/licenses/generate.py

Run it after a dependency change. The dev shell has the pinned Rust and fills vendor/, and
`cargo fetch --locked` gets the crates of every platform. The script itself needs no network.
The result is committed, with its fingerprint in made-from.txt: rox embeds the list for the Licenses window and every package
installs it, so no build runs this.

The crates are what `cargo tree` links into rox and rox-mcp on the six targets below. Each one
brings every license and notice file its package holds. The parts that aren't crates are
listed in `parts`. crates/rox/src/startup/licenses.rs reads the file, and its tests fail when
the fingerprint here no longer matches the tree.
"""

import hashlib
import html
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "licenses/THIRD-PARTY.txt"
MADE_FROM = ROOT / "scripts/licenses/made-from.txt"
ROX = "https://github.com/zealsprince/rox"

TARGETS = [
    "x86_64-unknown-linux-gnu",
    "aarch64-unknown-linux-gnu",
    "x86_64-pc-windows-msvc",
    "aarch64-pc-windows-msvc",
    "aarch64-apple-darwin",
    "x86_64-apple-darwin",
]

# Goes above each part and each text. No license may hold one, and some have lines of 80.
RULE = "-" * 100

LEGAL = re.compile(r"^(li[cs]en[cs]e|copying|copyright|notice|unlicense|authors|patents|third.?party)", re.I)
CODE = re.compile(r"\.(rs|toml|py|sh|c|h|json|ya?ml)$", re.I)
NOT_SHIPPED = {"test", "tests", "benches", "examples", "fuzz", "tools", "debian", "target"}

# Files inside a package that cover nothing rox builds.
SKIP = {
    "cosmic-text": ["fonts/"],  # test fonts, embedded by nobody
    "libsqlite3-sys": ["sqlcipher/"],  # rox builds plain SQLite
    "markup5ever_rcdom": ["html5lib-tests/", "xml5lib-tests/"],
    "mp3lame-sys": ["lame-3.100/"],  # LAME has a part of its own
    "rustybuzz": ["scripts/"],
    "self_cell": ["LICENSE-GPLv2"],  # Apache-2.0 or GPL-2.0-only: rox takes Apache-2.0
}

# License files with a name LEGAL doesn't know.
EXTRA = {"freetype-sys": ["freetype2/docs/FTL.TXT"]}

# What tells one license's full text from a line that only names it.
FULL = {
    "MIT": "permission is hereby granted, free of charge",
    "Apache-2.0": "terms and conditions for use, reproduction, and distribution",
    "BSD-2-Clause": "redistribution and use in source and binary forms",
    "BSD-3-Clause": "redistribution and use in source and binary forms",
    "ISC": "permission to use, copy, modify, and",
    "0BSD": "permission to use, copy, modify, and",
    "Zlib": "this software is provided 'as-is'",
    "MPL-2.0": "mozilla public license version 2.0",
    "CC0-1.0": "statement of purpose",
    "Unlicense": "free and unencumbered software",
    "Unicode-3.0": "unicode license v3",
    "BSL-1.0": "boost software license",
    "CDLA-Permissive-2.0": "community data license agreement",
    "LGPL-3.0": "gnu lesser general public license",
    "GPL-3.0": "how to apply these terms to your new programs",
}

MIT = """MIT License

Copyright (c) {who}

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""

PLACEHOLDER = re.compile(r"<year>|\[year\]|\{year\}|<copyright holders?>|\[fullname\]|<owner>", re.I)

INTRO = """Third-party licenses

rox is free software under the GNU Affero General Public License, version 3.
Its source is at https://github.com/zealsprince/rox, with the build scripts
and patches for everything rox builds.

rox includes the work below, each under its own license. The numbers after
"Texts" are the license texts further down. Some entries are only in the
download for one system."""


def fail(why):
    sys.exit(f"generate.py: {why}")


def run(*cmd):
    done = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    if done.returncode:
        fail(f"{' '.join(cmd)}\n{done.stderr}")
    return done.stdout


def clean(text):
    lines = [line.rstrip() for line in text.replace("\ufeff", "").replace("\f", "").splitlines()]
    return "\n".join(lines).strip("\n")


def read(path):
    data = Path(path).read_bytes()
    try:
        return clean(data.decode("utf-8"))
    except UnicodeDecodeError:
        return clean(data.decode("latin-1"))


def squashed(text):
    return " ".join(text.split())


def words(text):
    return " ".join(re.findall(r"\w+", text.lower()))


def between(path, first, last):
    """The lines of a source file from the one holding `first` to the one holding `last`."""
    lines = read(path).splitlines()
    start = next((i for i, line in enumerate(lines) if first in line), None)
    end = next((i for i, line in enumerate(lines) if start is not None and i >= start and last in line), None)
    if end is None:
        fail(f"{path} no longer holds {first!r} to {last!r}")
    return clean("\n".join(lines[start : end + 1]))


class Texts:
    """Every text once, by its words: copies that differ in wrapping or punctuation are one."""

    def __init__(self):
        self.numbers = {}
        self.texts = []

    def add(self, text):
        text = clean(text)
        if not text:
            fail("an empty license text")
        if RULE in text:
            fail(f"a license text holds the line that separates them:\n{text[:400]}")
        key = words(text)
        if key not in self.numbers:
            self.texts.append(text)
            self.numbers[key] = len(self.texts)
        return self.numbers[key]


# ── Fingerprint ──


def fingerprint():
    """What the file was made from: the lock's third-party packages, the projectM commits and the
    Rust release. licenses.rs computes the same."""
    lines = []
    for block in (ROOT / "Cargo.lock").read_text().split("[[package]]")[1:]:
        fields = dict(re.findall(r'^(name|version|source|checksum) = "(.*)"$', block, re.M))
        if "source" not in fields and fields["name"].startswith("rox"):
            continue
        lines.append(" ".join(fields.get(k, "-") for k in ("name", "version", "source", "checksum")))
    lines.sort()

    script = (ROOT / "scripts/vendor-projectm.sh").read_text()
    lines += re.findall(r'^(?:projectm|eval)_commit=.*$', script, re.M)
    lines += re.findall(r'^channel = .*$', (ROOT / "rust-toolchain.toml").read_text(), re.M)

    return hashlib.sha256("\n".join(lines).encode()).hexdigest()


# ── Crates ──


def crates():
    linked = set()
    for target in TARGETS:
        tree = run(
            "cargo", "tree", "--offline", "--locked", "-p", "rox", "-p", "rox-mcp",
            "-e", "normal", "--target", target, "--prefix", "none", "-f", "{p}",
        )  # fmt: skip
        for line in tree.splitlines():
            words = line.split()
            if words:
                linked.add((words[0], words[1].removeprefix("v")))

    meta = json.loads(run("cargo", "metadata", "--offline", "--locked", "--format-version", "1"))
    found = {(p["name"], p["version"]): p for p in meta["packages"]}
    members = set(meta["workspace_members"])
    packages = [found[key] for key in linked if found[key]["id"] not in members]
    return sorted(packages, key=lambda p: (p["name"].lower(), [int(n) for n in re.findall(r"\d+", p["version"])]))


def legal_files(package):
    top = Path(package["manifest_path"]).parent
    skip = SKIP.get(package["name"], [])
    files = []
    for folder, dirs, names in os.walk(top):
        dirs[:] = sorted(d for d in dirs if d not in NOT_SHIPPED)
        for name in sorted(names):
            path = Path(folder) / name
            rel = path.relative_to(top).as_posix()
            if LEGAL.match(name) or "-license" in name.lower():
                if not CODE.search(name) and not rel.startswith(tuple(skip)):
                    files.append(path)
    files += [top / rel for rel in EXTRA.get(package["name"], [])]

    # The shorter text of a dual license first, and what sits deeper in the package last.
    return sorted(files, key=lambda p: (len(p.relative_to(top).parts), p.stat().st_size))


def terms(package):
    said = package["license"] or fail(f"{package['name']} names no license in its manifest")
    return re.sub(r"\s*/\s*", " OR ", said)


def covered(expression, texts):
    """Whether the texts at hand hold, in full, a set of licenses that meets the expression."""
    said = squashed(" ".join(texts)).lower()

    def held(match):
        name = match.group(0)
        if name in ("AND", "OR"):
            return name.lower()
        return str(name in FULL and FULL[name] in said)

    plain = re.sub(r" WITH [\w.-]+", "", expression)
    return eval(re.sub(r"[A-Za-z0-9][\w.-]*", held, plain))


def repository(package):
    link = package["repository"] or package["homepage"] or ""
    return link.removesuffix("/").removesuffix(".git")


def authors(package):
    names = [re.sub(r"\s*<.*?>", "", a).strip() for a in package["authors"]]
    if names:
        return ", ".join(names)
    return f"the authors of {repository(package) or package['name']}"


def standard(expression, package, canon):
    """The license's standard text and who holds it, for a package that ships none."""
    if "MIT" in expression.split():
        return [MIT.format(who=authors(package))]
    for name in ("Apache-2.0", "CC0-1.0", "BSD-3-Clause"):
        if name in expression:
            if name not in canon:
                fail(f"no standard text for {name}, which {package['name']} needs")
            return [f"Copyright (c) {authors(package)}", canon[name]]
    fail(f"no standard text for {expression}, which {package['name']} needs")


# ── The Rust standard library ──


def sysroot_doc():
    return Path(run("rustc", "--print", "sysroot").strip()) / "share/doc/rust"


def rust_part(texts):
    """rustc ships the library's notices as one HTML page: its own part in prose, then each crate
    it links with the license files as <pre> blocks."""
    page = (sysroot_doc() / "COPYRIGHT-library.html").read_text(encoding="utf-8")
    own, *linked = re.split(r"<h3>\W*", page[page.index("<body>") :])
    if len(linked) < 5:
        fail("COPYRIGHT-library.html has changed shape")

    own = re.sub(r"<h2>Table of Contents</h2>.*?</ul>", "", own, flags=re.S)
    own = html.unescape(re.sub(r"<[^>]+>", "", own))
    own = re.sub(r"\n\s*\n\s*", "\n\n", "\n".join(line.strip() for line in own.splitlines()))
    listing, numbers = [clean(own), ""], []
    for block in linked:
        name = html.unescape(block[: block.index("</h3>")]).strip()
        said = re.search(r"<b>License:</b>(.*?)</p>", block, re.S)
        listing.append(f"{name}: {html.unescape(said.group(1)).strip()}")
        for pre in re.findall(r"<pre>(.*?)</pre>", block, re.S):
            numbers.append(texts.add(html.unescape(pre)))

    first = texts.add("\n".join(listing))
    docs = sysroot_doc() / "licenses"
    base = [texts.add(MIT.format(who="The Rust Project Developers")), texts.add(read(docs / "Apache-2.0.txt"))]
    return [first, *base, *numbers]


# ── Parts that aren't crates ──


def presets():
    folder = ROOT / "crates/rox/assets/milkdrop"
    names = sorted((p.stem for p in folder.glob("*.milk")), key=str.lower)
    origin = between(folder / "README.md", "Each one is a community preset", "None is a ShaderToy")
    return origin + "\n\nThe presets:\n\n" + "\n".join(names)


def parts(packages, texts):
    crate = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
    lame = crate["mp3lame-sys"] / "lame-3.100"
    sqlite = crate["libsqlite3-sys"] / "sqlite3/sqlite3.h"
    projectm = ROOT / "vendor/projectm"
    inside = projectm / "vendor"
    assets = ROOT / "crates/rox/assets"
    commits = dict(re.findall(r'^(\w+)_commit="(\w+)"$', (ROOT / "scripts/vendor-projectm.sh").read_text(), re.M))
    apache = read(sysroot_doc() / "licenses/Apache-2.0.txt")
    changed = "rox changes it. The patches are in {} in rox's source, " + ROX

    def part(name, version, terms, source, notices, note="", changed=""):
        return {
            "Name": name,
            "Version": version,
            "License": terms,
            "Source": source,
            "Changed": changed,
            "Note": note,
            "Texts": [texts.add(t) for t in notices],
        }

    def first(pattern, path):
        found = re.search(pattern, read(path))
        return found.group(1) if found else fail(f"{path} no longer names its version")

    in_projectm = "Part of the projectM source that rox builds."
    return [
        part(
            "projectM",
            first(r"VERSION (\d+\.\d+\.\d+)\n", projectm / "CMakeLists.txt"),
            "LGPL-2.1-or-later",
            f"https://github.com/projectM-visualizer/projectm/tree/{commits['projectm']}",
            [read(projectm / "COPYING"), read(projectm / "LICENSE.txt"), read(projectm / "AUTHORS.txt")],
            "Draws the Milkdrop visuals. rox builds it from source and links it statically. "
            "scripts/vendor-projectm.sh and crates/rox-milkdrop-sys in rox's source build it.",
            changed.format("patches/projectm"),
        ),
        part(
            "Milkdrop audio analysis",
            "",
            "BSD-3-Clause",
            f"https://github.com/projectM-visualizer/projectm/tree/{commits['projectm']}/src/libprojectM/Audio",
            [between(projectm / "src/libprojectM/Audio/MilkdropFFT.cpp", "Copyright 2005", "SUCH DAMAGE")],
            in_projectm,
        ),
        part(
            "projectM-Eval",
            "",
            "MIT",
            f"https://github.com/projectM-visualizer/projectm-eval/tree/{commits['eval']}",
            [
                read(inside / "projectm-eval/LICENSE.md"),
                between(inside / "projectm-eval/projectm-eval/Compiler.c", "Bison implementation", "version 2.2 of Bison"),
            ],
            in_projectm + " Its parser is written by GNU Bison, under the exception in the second text.",
        ),
        part(
            "hlslparser",
            "",
            "MIT",
            "https://github.com/unknownworlds/hlslparser",
            [read(inside / "hlslparser/LICENSE")],
            in_projectm,
        ),
        part(
            "OpenGL Mathematics (GLM)",
            "1.0.3",
            "MIT",
            "https://github.com/g-truc/glm",
            [
                read(ROOT / "scripts/licenses/glm.txt"),
                between(inside / "glm/ext/scalar_ulp.inl", "Copyright (C) 1993", "is preserved"),
            ],
            in_projectm,
        ),
        part(
            "glad",
            first(r"glad (\d+\.\d+\.\d+)", inside / "glad/include/glad/gl.h"),
            "(WTFPL OR CC0-1.0) AND Apache-2.0",
            "https://github.com/Dav1dde/glad",
            [between(inside / "glad/include/glad/gl.h", "Loader generated", "Specification: gl"), apache],
            in_projectm + " The Apache-2.0 half is the OpenGL registry it's generated from, by The Khronos Group.",
        ),
        part(
            "stb_image",
            first(r"stb_image - v([\d.]+)", inside / "stb_image/stb_image.h"),
            "MIT OR Unlicense",
            "https://github.com/nothings/stb",
            [
                between(inside / "stb_image/stb_image.h", "This software is available under 2", "WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE."),
                between(inside / "stb_image/image_DXT.c", "Jonathan Dummer", "public domain"),
                between(inside / "stb_image/stbi_pvr_c.h", "Taken from:", "PVRTC Texture Decompression"),
            ],
            in_projectm + " It comes with loaders for more formats, whose own notices are the later texts.",
            changed.format("patches/projectm"),
        ),
        part(
            "LAME",
            "3.100",
            "LGPL-2.0-or-later",
            "https://lame.sourceforge.io",
            [read(lame / "COPYING"), read(lame / "LICENSE"), between(lame / "libmp3lame/lame.c", "LAME MP3 encoding engine", "Boston, MA")],
            "Encodes MP3. rox uses LAME, www.mp3dev.org, as it comes in the mp3lame-sys crate and links it "
            "statically. Its source is in that crate: https://crates.io/crates/mp3lame-sys/"
            + next(p["version"] for p in packages if p["name"] == "mp3lame-sys"),
        ),
        part(
            "SQLite",
            first(r'#define SQLITE_VERSION\s+"([\d.]+)"', sqlite),
            "Public domain",
            "https://sqlite.org",
            [between(sqlite, "The author disclaims", "never taking more")],
            "Holds the library.",
        ),
        part(
            "gpui-component dock",
            "",
            "Apache-2.0",
            "https://github.com/longbridge/gpui-component",
            [read(ROOT / "crates/rox-dock/LICENSE-APACHE"), apache],
            "",
            "rox changes it. The changed source is crates/rox-dock in rox's source, " + ROX,
        ),
        part(
            "Monkey's Audio SDK and ape-codec",
            "",
            "BSD-3-Clause",
            "https://www.monkeysaudio.com",
            [read(ROOT / "crates/rox-ape/LICENSE")],
            "The Monkey's Audio decoder is a port of both. ape-codec is at https://github.com/StayBlue/ape-codec.",
            "rox rewrote it. The source is crates/rox-ape in rox's source, " + ROX,
        ),
        part(
            "wordfreq",
            "3.1.1",
            "CC-BY-SA-4.0",
            "https://github.com/rspeer/wordfreq",
            [read(ROOT / "scripts/licenses/wordfreq.txt")],
            "How often words are used in each language. scripts/tag-alphabets.py in rox's source counts "
            "their letters.",
            "rox keeps only the order of the letters, in crates/rox-library/src/alphabet.rs, under the "
            "same license.",
        ),
        part(
            "Unicode CLDR",
            "49.1",
            "Unicode-3.0",
            "https://github.com/unicode-org/cldr-json",
            [read(ROOT / "scripts/licenses/cldr.txt")],
            "The names of languages and countries. scripts/tag-alphabets.py in rox's source counts the "
            "letters of those in Estonian and Thai.",
            "rox keeps only the order of the letters, in crates/rox-library/src/alphabet.rs.",
        ),
        part(
            "libmpcdec",
            "",
            "BSD-3-Clause",
            "https://www.musepack.net",
            [read(ROOT / "scripts/licenses/libmpcdec.txt")],
            "The original Musepack decoder. crates/rox-playback/src/musepack.rs and the gain in "
            "crates/rox-library/src/ape.rs were written with its source at hand.",
        ),
        part(
            "Inter",
            "4.1",
            "OFL-1.1",
            "https://github.com/rsms/inter",
            [read(assets / "fonts/LICENSE")],
        ),
        part(
            "Martian Grotesk",
            "",
            "OFL-1.1",
            "https://github.com/evilmartians/grotesk",
            [read(assets / "fonts/OFL-MartianGrotesk.txt")],
        ),
        part(
            "Martian Mono",
            "",
            "OFL-1.1",
            "https://github.com/evilmartians/mono",
            [read(assets / "fonts/OFL-MartianMono.txt")],
        ),
        part(
            "Lucide, Feather and Simple Icons",
            "",
            "ISC AND MIT AND CC0-1.0",
            "https://lucide.dev",
            [read(assets / "icons/LICENSE")],
            "The icons.",
        ),
        part(
            "FFmpeg",
            ", ".join(sorted(set(re.findall(r'^ +version: "([\d.]+)",$', read(ROOT / "crates/rox-services/src/ffmpeg/download.rs"), re.M)))),
            "GPL-3.0-or-later",
            "https://ffmpeg.org",
            [read(sysroot_doc() / "licenses/GPL-3.0-or-later.txt")],
            "Not part of rox. Set Up FFmpeg downloads it when someone asks it to, from the imageio project's "
            "package on PyPI, https://pypi.org/project/imageio-ffmpeg/, or on macOS from Martin Riedl's builds, "
            "https://ffmpeg.martin-riedl.de. rox starts it as a separate program. The Flatpak brings a build of its own.",
        ),
        part(
            "HeSuVi impulse responses",
            "",
            "MIT",
            "https://sourceforge.net/projects/hesuvi/",
            [read(ROOT / "crates/rox-playback/hrir/LICENSE")],
            "The headphone surround profiles.",
        ),
        part(
            "Milkdrop presets",
            "",
            "No license named",
            f"{ROX}/tree/main/crates/rox/assets/milkdrop",
            [presets()],
            "Community presets, each with a small edit by rox. The preset files name no license.",
        ),
        {
            "Name": "Rust standard library",
            "Version": re.search(r'channel = "(.*)"', (ROOT / "rust-toolchain.toml").read_text()).group(1),
            "License": "MIT OR Apache-2.0",
            "Source": "https://github.com/rust-lang/rust",
            "Changed": "",
            "Note": "Linked into every Rust program, with the crates it's built from. The first text lists them.",
            "Texts": rust_part(texts),
        },
    ]


def crate_parts(packages, texts):
    canon = {"Apache-2.0": read(sysroot_doc() / "licenses/Apache-2.0.txt")}
    at = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
    canon["CC0-1.0"] = read(at["constant_time_eq"] / "LICENSE-CC0")
    gpl = read(sysroot_doc() / "licenses/GPL-3.0-or-later.txt")

    held, own = {}, {}
    for p in packages:
        files = legal_files(p)
        held[p["id"]] = [read(f) for f in files]
        # A license deeper in a package is for code it took in, so it can't stand in for its own.
        own[p["id"]] = [read(f) for f in files if f.parent == Path(p["manifest_path"]).parent]
    by_repository = {}
    for p in packages:
        if own[p["id"]] and repository(p):
            by_repository.setdefault(repository(p), p)

    out, filled = [], []
    for p in packages:
        expression, notices, note = terms(p), held[p["id"]], ""
        if not covered(expression, own[p["id"]]):
            sibling = by_repository.get(repository(p))
            bare = not own[p["id"]]
            if bare and sibling and covered(expression, own[sibling["id"]]):
                notices = [*own[sibling["id"]], *notices]
                note = f"Its package has no license file. The text is {sibling['name']}'s, from the same repository."
            else:
                whole = "no license file" if bare else "no full license text"
                notices = [*own[p["id"]], *standard(expression, p, canon), *notices[len(own[p["id"]]) :]]
                note = f"Its package has {whole}. The text is the standard one for the license its manifest names."
            filled.append(p["name"])
        if "LGPL-3.0" in expression:
            notices = [*notices, gpl]

        registry = (p["source"] or "").startswith("registry+")
        patched = (ROOT / "patches" / p["name"]).is_dir()
        out.append(
            {
                "Name": p["name"],
                "Version": p["version"],
                "License": expression,
                "Source": f"https://crates.io/crates/{p['name']}/{p['version']}" if registry or patched else fail(p["id"]),
                "Repository": repository(p),
                "Changed": f"rox changes it. The patches are in patches/{p['name']} in rox's source, {ROX}" if patched else "",
                "Note": note,
                "Texts": list(dict.fromkeys(texts.add(t) for t in notices)),
            }
        )
    return out, filled


def write(listed, texts):
    lines = [INTRO]
    for part in listed:
        lines += ["", RULE, ""]
        for key, value in part.items():
            if key == "Texts":
                value = " ".join(map(str, dict.fromkeys(value)))
            if value:
                lines.append(f"{key}: {value}")
    for number, text in enumerate(texts.texts, 1):
        lines += ["", RULE, "", f"Text {number}", "", text]

    OUT.parent.mkdir(exist_ok=True)
    OUT.write_text("\n".join(lines) + "\n", encoding="utf-8", newline="\n")
    MADE_FROM.write_text(fingerprint() + "\n", newline="\n")


def main():
    texts = Texts()
    packages = crates()
    main_parts = parts(packages, texts)
    listed, filled = crate_parts(packages, texts)

    # The long licenses quote a template of their own near the end. The short ones have no reason to.
    for number, text in enumerate(texts.texts, 1):
        if len(text) < 4000 and PLACEHOLDER.search(text):
            fail(f"text {number} still holds a placeholder:\n{text[:400]}")

    write([*main_parts, *listed], texts)
    print(f"{OUT.relative_to(ROOT)}: {len(main_parts)} parts, {len(listed)} crates, {len(texts.texts)} texts, {OUT.stat().st_size // 1024} KiB")
    print(f"standard or sibling text for {len(filled)}: {' '.join(filled)}")


if __name__ == "__main__":
    main()
