# ADR 43: Inter as the default font, and a panel's letter case

**Status:** Decided 2026-12-14; macOS and Windows read from code, not run

Decision: rox draws its interface in Inter, which it ships, on every platform. The app
font setting keeps its saved value. Unset means Inter, a family name means that family as
before, and a System choice asks for the operating system's interface font. Five static
faces of Inter 4.1 are embedded in the binary and handed to gpui's text system at startup:
Regular, Italic, Medium, SemiBold and Bold, the weights and the one style rox's own views
ask for.

**Why.** gpui-component's theme names ".SystemUIFont", and gpui maps that to IBM Plex
Sans on Linux. A machine without IBM Plex fails the lookup, and `TextSystem::resolve_font`
falls back through a fixed list of families at the default weight and style. Every bold
and italic in rox then draws regular and upright in whichever fallback is installed. Where
the fallback is a variable font, such as Noto Sans packaged as one file, even a request
at the right weight draws the default instance, because cosmic-text 0.14 sets no
variation coordinates and fontdb 0.16 registers the file as one face. The look of rox on
Linux depended on which fonts a distribution installs. Shipping the face makes it the
same on every machine and makes weight a property rox controls.

The fallback is patched as well (`patches/gpui/g3-font-fallback-keeps-weight.patch`), so
a family a user picks that isn't installed falls back at the weight and style asked for.
The family is published to gpui's own default text style too
(`patches/gpui/g4-default-font-family.patch`), since a tooltip lays out as a root of its
own and never sees the family a window's root sets.

macOS and Windows find an added font by its family name. macOS keeps added fonts in a
font-kit memory source that `load_family` searches by name before the system source.
DirectWrite builds a font collection from the added files and matches family, weight,
stretch and style in it before the system collection.

Alternatives: static Noto Sans or another face fetched from the system at install time,
which leaves the look to each package manager. A variable Inter with gpui patched to set
its weight axis, which is a larger patch in cosmic-text's shaping path for a smaller file.
Shipping every Inter weight, which adds faces nothing asks for. Mapping ".SystemUIFont" to
a different family on Linux, which fixes one machine's fallback and leaves the next.

Trade: the release binary carries 2,086,500 bytes of font. A weight or style rox doesn't
ship, Bold Italic or Light, is synthesized or falls back to the nearest face on each
platform's terms. On Linux the System choice is gpui's mapping (IBM Plex Sans, then the
fallback list), not fontconfig's sans-serif alias, and where that list lands on a variable
font, System draws every weight as its default instance.

**Amended 2026-12-15: the system font is the default again, and Inter ships for the looks
that name it.** Andrew's call: Inter was only ever meant for Evergreen. Unset `app_font`
draws in `.SystemUIFont` on every platform, as it did before this ADR, and the picker's
Default row is that font. The separate System row is gone, and a saved `.SystemUIFont`
shows as Default. Inter is still embedded and registered at startup, so any look or user
can name it on a machine that doesn't have it installed, and it's pickable by name like
any installed family. Evergreen sets `"app_font": "Inter"` in its appearance, the way
Phosphor names Consolas, and picking another look sets that look's font or none. A user
who saved Inter keeps Inter, and one with no saved font gets the system font. The g3
fallback patch, g4's published default family and the letter case below all stay. On a
Linux machine without IBM Plex Sans the default once more lands on gpui's fallback list,
which the g3 patch now keeps at the weight asked for.

## Letter case

A panel's theme can set its text in capitals (`PanelTheme::letter_case`: unset,
`as_written` or `upper`). It cascades into a group's children the way the font does, and a
child's own setting wins.

The case is a field of gpui's `TextStyle`
(`patches/gpui/g5-text-case.patch`), applied in `TextLayout::layout`, where every text
element lays out before it's measured, truncated or shaped. Being part of the text style,
it cascades through the element tree and is part of a cached view's key, so a cached child
draws again when its host's case changes with no notify of its own. A string shaped
straight through the text system is left alone, which is how an input draws what's typed
in it. rox's own code that shapes directly, a canvas text item and the Navigation strip's
width measure, reads the case from the text style and applies it.

Alternatives: a rox-side stack like the palette's held values, read where rox draws text.
It would miss every gpui-component widget that draws its own label, and taffy measures
text after the render call returns, outside any stack rox pushes. Uppercasing strings at
each call site, which misses the same widgets and every panel written later.

Trade: `Upper` follows Unicode's full mapping, so `ß` draws as `SS` and a ligature such
as `ﬁ` as `FI`. A tooltip and a root-level context menu lay out outside the panel and keep
their case.
