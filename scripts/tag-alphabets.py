"""Prints the rows of letters in crates/rox-library/src/alphabet.rs.

    pip install wordfreq==3.1.1
    npm pack cldr-localenames-full@49.1.0 && tar xf cldr-localenames-full-49.1.0.tgz
    python3 scripts/tag-alphabets.py package

The orders come from the small word lists of wordfreq 3.1.1, by Robyn Speer. It has none for
Estonian and Thai, so theirs come from the names of languages and countries in Unicode CLDR 49.1.
scripts/licenses/wordfreq.txt has the credits.

A letter counts for the square root of how often each word that has it is used, since titles have
more rare words than speech does. A row is cut where a letter is less than one in 10,000, and leaves
out what its encoding doesn't hold. The one for the West is the mean of the Western ones.

The last lines say how many bits a letter takes from its place in a row on, over all of them. That's
what `narrow` counts with.
"""

import collections, json, math, statistics, sys
from pathlib import Path

from wordfreq import get_frequency_dict

NAMES = Path(sys.argv[1]) / "main"
LEAST = 1e-4

WEST = {
    "fr": "French", "es": "Spanish", "pt": "Portuguese", "it": "Italian", "de": "German", "sv": "Swedish",
    "fi": "Finnish", "da": "Danish", "nb": "Norwegian", "is": "Icelandic", "ca": "Catalan", "nl": "Dutch",
}
LATIN = [
    *(("WINDOWS_1252", code, name) for code, name in WEST.items()),
    ("WINDOWS_1250", "cs", "Czech"),
    ("WINDOWS_1250", "sk", "Slovak"),
    ("WINDOWS_1250", "pl", "Polish"),
    ("WINDOWS_1250", "hu", "Hungarian"),
    ("WINDOWS_1250", "ro", "Romanian"),
    ("WINDOWS_1250", "sh", "Croatian"),
    ("WINDOWS_1250", "sl", "Slovenian"),
    ("WINDOWS_1254", "tr", "Turkish"),
    ("WINDOWS_1257", "lt", "Lithuanian"),
    ("WINDOWS_1257", "lv", "Latvian"),
    ("WINDOWS_1257", "et", "Estonian"),
]
OTHER = [
    ("WINDOWS_1251", "ru", "Russian"),
    ("KOI8_R", "ru", "Russian"),
    ("IBM866", "ru", "Russian"),
    ("WINDOWS_1251", "uk", "Ukrainian"),
    ("WINDOWS_1251", "bg", "Bulgarian"),
    ("WINDOWS_1251", "mk", "Macedonian"),
    ("WINDOWS_1251", "sr", "Serbian"),
    ("WINDOWS_1253", "el", "Greek"),
    ("WINDOWS_1255", "he", "Hebrew"),
    ("WINDOWS_1256", "ar", "Arabic"),
    ("WINDOWS_1256", "fa", "Persian"),
    ("WINDOWS_874", "th", "Thai"),
]
PYTHON = {"KOI8_R": "koi8-r", "IBM866": "cp866", "WINDOWS_874": "cp874"}

# wordfreq has Serbian in its Croatian list, in Latin letters.
SERBIAN = str.maketrans("abvgdđežzijklmnoprstćufhcčš", "абвгдђежзијклмнопрстћуфхцчш")
# The letters old systems had for these.
ROMANIAN = str.maketrans("șț", "şţ")
PERSIAN = str.maketrans("ی", "ي")
# It leaves signs out, and Spanish has these in front of a word. It also writes ß as ss.
EXTRA = {"es": "¡¿", "de": "ß"}


def leaves(value):
    if isinstance(value, dict):
        for inner in value.values():
            yield from leaves(inner)
    else:
        yield value


def words(code):
    if code in ("et", "th"):
        for file in ("languages", "territories"):
            names = json.loads((NAMES / code / f"{file}.json").read_text(encoding="utf-8"))
            for name in leaves(names["main"][code]["localeDisplayNames"]):
                yield from ((word, 1.0) for word in name.lower().split())
        return

    for word, often in get_frequency_dict("sh" if code == "sr" else code, wordlist="small").items():
        if code == "sr":
            word = word.replace("lj", "љ").replace("nj", "њ").replace("dž", "џ").translate(SERBIAN)
        elif code == "ro":
            word = word.translate(ROMANIAN)
        elif code == "fa":
            word = word.translate(PERSIAN)
        elif code == "el" and word.endswith("σ"):
            word = word[:-1] + "ς"
        yield word, often


def shares(code, latin):
    """How much of a language each of its letters is."""
    count = collections.Counter()
    for word, often in words(code):
        if not latin and any("a" <= letter <= "z" for letter in word):
            continue
        for letter in word:
            if letter not in "ªº" and (letter.isalpha() or "\u0e00" <= letter <= "\u0e7f"):
                count[letter] += math.sqrt(often)
    whole = sum(count.values())
    return {letter: n / whole for letter, n in count.items()}


def row(encoding, name, letters, least=LEAST, extra=""):
    def held(letter):
        try:
            return bool(letter.encode(PYTHON.get(encoding, encoding.replace("WINDOWS_", "cp"))))
        except UnicodeEncodeError:
            return False

    order = sorted(letters.items(), key=lambda item: (-item[1], item[0]))
    text = "".join(letter for letter, share in order if share >= least and held(letter))
    print(f'    ({encoding}, "{text}{extra}"), // {name}')


def main():
    latin = {code: shares(code, True) for _, code, _ in LATIN}
    west = collections.Counter()
    for code in WEST:
        for letter, share in latin[code].items():
            west[letter] += share / len(WEST)

    print("LATIN")
    row("WINDOWS_1252", "The West", west, LEAST / len(WEST), extra=EXTRA["de"])
    for encoding, code, name in LATIN:
        row(encoding, name, latin[code], extra=EXTRA.get(code, ""))

    other = {code: shares(code, False) for _, code, _ in OTHER}
    print("OTHER")
    for encoding, code, name in OTHER:
        row(encoding, name, other[code])

    places = collections.defaultdict(list)
    for letters in (*latin.values(), *other.values()):
        kept = sorted((share for share in letters.values() if share >= LEAST), reverse=True)
        for place, share in enumerate(kept):
            places[place].append(-math.log2(share))
    for place in range(0, 45, 5):
        print(f"place {place}: {statistics.mean(places[place]):.1f} bits")


if __name__ == "__main__":
    main()
