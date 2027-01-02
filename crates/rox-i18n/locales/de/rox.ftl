### Deutsch. Spiegelt en-CA/rox.ftl Schlüssel für Schlüssel; der
### Paritätstest in rox-i18n wacht darüber. Die Beschreibung einer
### Zeile ist ein Attribut der Nachricht ihres Labels.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = de
language-name = Deutsch

## Shared widgets
tracking-title = Verfolgung
tracking-follow = Wiedergabe folgen
tracking-select = Laufendes auswählen
tracking-resume = Automatisch zurückkehren
tracking-smooth = Sanftes Scrollen
align-row = Ausrichtung
    .description = Wo der Inhalt steht, wenn das Panel Platz übrig hat
valign-row = Vertikale Ausrichtung
    .description = Wo der Inhalt steht, wenn das Panel Höhe übrig hat
valign-top = Oben
valign-middle = Mitte
valign-bottom = Unten
letter-rail-compact = Kompakte Leiste
    .description = Die Leiste auf eine Zeile begrenzen, die scrollt statt umzubrechen
letter-rail-side = Leistenposition
    .description = An welcher Kante der Wand die Leiste hängt
toast-copied = In die Zwischenablage kopiert
settings-file-reset = { $file } ließ sich nicht lesen, deshalb wurden diese Einstellungen zurückgesetzt. Die alte Datei liegt daneben als { $copy }
settings-file-held = { $file } ließ sich nicht öffnen: { $reason }. Die Datei bleibt unverändert, und Änderungen daran werden bis zum nächsten Start nicht gespeichert.
settings-file-waiting = { $file } lässt sich gerade nicht lesen. Deine Änderungen werden zurückgehalten. Lässt sich die Datei beim Beenden von rox noch immer nicht lesen, stellt rox die zuletzt funktionierenden Einstellungen mit deinen Änderungen wieder her und behält die unlesbare Datei als Kopie.
settings-file-reset-kept = { $file } ließ sich nicht lesen, deshalb wurden diese Einstellungen zurückgesetzt, bis auf die Änderungen, die rox dafür zurückgehalten hatte. Die alte Datei liegt daneben als { $copy }
settings-file-accounts-off = Online-Abfragen bleiben aus, bis du sie in den Einstellungen wieder einschaltest.
settings-data-folder-unusable = Der Datenordner { $path } lässt sich nicht verwenden: { $reason }. Änderungen an den Einstellungen werden nicht gespeichert.
settings-file-save-failed = { $file } ließ sich nicht speichern: { $reason }. Spätere Änderungen werden womöglich auch nicht gespeichert.
matcher-section-matches = Treffer

## Panel source and search rows
source-track = Titel
    .description = Folge dem, was läuft, oder dem, was in der Bibliothek ausgewählt ist
source-follow-playing = Wiedergabe folgen
source-follow-selection = Auswahl folgen
source-playing = Wiedergabe
source-selected = Auswahl
query-search = Suche
query-search-box = Suchfeld
    .description = Das Suchfeld anzeigen; die Suchanfrage gilt nur, solange es sichtbar ist
query-source = Suchquelle
    .description = Der gemeinsamen Suchanfrage folgen, nach dem eigenen Feld dieses Panels filtern oder zeigen, was ein anderes Panel ausgewählt hat
query-source-shared = Gemeinsam
query-source-own = Eigen
query-source-selection = Auswahl

## Signals and routes
signal-source = Quelle
signal-kind-band = Band
    .description = Folgt der Energie in einem Frequenzbereich
signal-kind-level = Pegel
    .description = Folgt der Lautstärke der ganzen Mischung
signal-kind-onset = Onset
    .description = Pulst bei jedem Schlag im Bereich
signal-kind-trigger = Trigger
    .description = Pulst, wenn der Bereich den Schwellwert erreicht
signal-kind-total = Summe
    .description = Steigt, solange ein anderes Signal hoch ist, und beginnt bei 1 wieder von 0
signal-kind-track = Neuer Titel
    .description = Pulst, wenn ein neuer Titel beginnt

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } von { $signal }, { $rate }/s

signal-response = Reaktion
signal-response-pulse = Wie lange jeder Impuls nachklingt
signal-response-drift = 0 folgt der Musik sofort, 100 zieht träge hinterher
signal-threshold = Schwellwert
signal-threshold-trigger = Wie laut der Bereich für einen Impuls werden muss. Für den nächsten muss er erst wieder darunter fallen
signal-threshold-gate = Alles, was leiser ist, zählt als null
signal-kind-beat = Beat
    .description = Pulst auf jedem Beat im Bereich, auch bei dichter, lauter Musik
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Leisere Beats zählen nicht
signal-low-bound = Untergrenze
signal-high-bound = Obergrenze
signal-adds-up = Zählt zusammen
signal-aggregate-nothing = Kein Signal zum Folgen
signal-aggregate-pick = Signal wählen
signal-aggregate-alone = Es gibt kein anderes Signal im Pool, das hier summiert werden könnte, also bleibt es bei null. Füge eines hinzu, und es taucht in der Liste auf.
signal-aggregate-unpicked = Nichts gewählt, also bleibt diese Summe bei null. Wähle oben ein Signal.
signal-rate = Rate
    .description = Umläufe pro Sekunde bei vollem Eingang; nach 1 springt es zurück auf 0 und klettert weiter, was ein Shader als Phase versteht
signal-reset-on-track = Bei Titelwechsel zurücksetzen
    .description = Auf null zurücklaufen, wenn ein neuer Titel beginnt, damit eine Phase nicht bei der Summe des letzten anfängt
signal-flush = Leeren
    .description = Jetzt auf null zurücksetzen. Es läuft über einen Moment leer statt zu springen, damit nichts, was daran hängt, ruckt
signal-routes-in-panel = { $count ->
    [one] { $count } Route in diesem Panel
   *[other] { $count } Routen in diesem Panel
}
route-header = Route
route-signal = Signal
    .description = Welchem gemeinsamen Signal diese Route folgt; was du hier einstellst, gilt für jede Route an diesem Signal
route-new-signal = Neues Signal
route-shared-note = Gilt für jede Route an diesem Signal
route-signal-gone = Das Signal dieser Route ist weg; der Regler behält seinen eingestellten Wert, bis oben ein anderes gewählt wird.
route-range-note = Bereich nur für diesen Parameter
route-quiet = Leise
    .description = Worauf der Regler bei Stille steht, als Anteil seiner eigenen Einstellung
route-loud = Laut
    .description = Worauf er bei vollem Signal steht; 100 % ist der eigene Wert des Schiebers, unter Leise moduliert nach unten
route-slot = Slot
    .description = Welchen der sechzehn Signal-Slots des Shaders diese Route füllt
route-slot-quiet-description = Worauf der Slot bei Stille steht
route-slot-loud-description = Worauf er bei vollem Signal steht; unter Leise läuft der Slot rückwärts
route-slot-signal-description = Welchem gemeinsamen Signal diese Route folgt
route-slot-signal-gone = Das Signal dieser Route ist weg; der Slot bleibt auf null, bis ein anderes gewählt wird.
route-add = Route hinzufügen
route-unrouted = Ohne Route
route-pick-slot = Slot wählen
route-pick-signal = Signal wählen
route-no-signal = kein Signal
route-no-signals-yet = Es gibt noch keine Signale, denen eine Route folgen könnte. Erstelle eines, und es taucht hier auf; bis dahin bleibt der Slot auf null.
route-open-signals = Signale öffnen
route-create-signal = Neues Signal erstellen

## Panel settings window
panel-settings = Panel-Einstellungen
panel-settings-window-title = rox - Einstellungen für { $panel }
panel-save-as-preset = Als Vorlage speichern
panel-save-preset-window-title = rox - { $panel } als Vorlage speichern
panel-rename = Umbenennen
panel-rename-name = Name
panel-rename-note = Steht auf dem Reiter des Panels und darüber, wenn in seiner Gruppe „Titel zeigen“ an ist. Leer geht zurück zum eingebauten Namen
panel-rename-hint-after = zum Umbenennen
panel-rename-window-title = rox - { $panel } umbenennen
shader-confirm-hash = Hash { $hash }
shader-confirm-arrived = Dieser Shader kam in einem Layout oder einer Arbeitsfläche. Er läuft erst, wenn du ihn gelesen und auf diesem Rechner freigegeben hast.
signal-routes-none = Nichts geroutet: Jeder Slot liest null, bis eine Route ihm ein Signal zuführt. Ein Shader kann seine Slots mit Kommentaren wie `// @slot 0: bass` benennen, und die Namen erscheinen hier.
signal-routes-full = Alle sechzehn Slots sind geroutet. Richte einen woandershin oder lösche ihn, um einen weiteren hinzuzufügen.
panel-was-closed = Das Panel wurde geschlossen
panel-frame-rate = { $fps } fps
panel-max-fps = Maximale Bildrate
    .description = Höchstens so viele Bilder pro Sekunde zeichnet dieses Visual. Ist die Grenze der Anwendung niedriger, gilt sie
pace-note-app = Bei { $fps } fps gehalten durch Maximale Bildrate unter Einstellungen > Aussehen > Visuals.
pace-note-background = Fällt auf { $fps } fps, solange rox im Hintergrund ist.
pace-note-scale = Unter der { $scale }x-Auflösung dieses Bildschirms gezeichnet. High DPI unter Einstellungen > Aussehen > Visuals zeichnet in voller Auflösung.
pace-held-panel = bei { $fps } gehalten durch dieses Panel
pace-held-app = bei { $fps } gehalten durch die Anwendung
pace-held-background = bei { $fps } gehalten im Hintergrund
menubar-lowered-tip = Visuals laufen mit { $fps } fps, solange rox im Hintergrund ist
settings-appearance-section-visuals = Visuals
settings-visuals-max-fps = Maximale Bildrate
    .description = Höchstens so viele Bilder pro Sekunde zeichnen Milkdrop, Renderer, Shader und die eingebauten Visualisierungen. Aus folgt dem Bildschirm. Die eigene maximale Bildrate eines Visuals kann darunter liegen, nie darüber
settings-visuals-background = Im Hintergrund senken
    .description = Visuals fallen auf diese Rate, solange kein rox-Fenster aktiv ist. Ein ausgelagertes Panel oder das Einstellungsfenster im Vordergrund zählt als rox
settings-visuals-high-dpi = High DPI
    .description = Milkdrop und Renderer zeichnen in der vollen Auflösung des Bildschirms. Aus bekommt ein Bildschirm über 1x ein Pixel pro logischem Pixel, passend hochskaliert, mit der Render-Skalierung obendrauf. Shader zeichnen immer in voller Auflösung
settings-visuals-now-free = Visuals zeichnen mit der Rate des Bildschirms.
settings-visuals-now-max = Visuals zeichnen mit bis zu { $fps } fps.
settings-visuals-now-background = Solange rox im Hintergrund ist, zeichnen Visuals mit bis zu { $fps } fps.
settings-visuals-now-dense = Dieser Bildschirm läuft mit { $scale }x. Milkdrop und Renderer zeichnen mit 1x und skalieren hoch.
settings-visuals-now-full = Dieser Bildschirm läuft mit { $scale }x. Milkdrop und Renderer zeichnen in seiner vollen Auflösung.
panel-reset = Zurücksetzen
panel-inverse = Invertieren
panel-apply-song-theme = Songfarben übernehmen
panel-page-appearance = Aussehen
panel-page-behavior = Verhalten
panel-page-shader = Shader
panel-section-placement = Platzierung
panel-section-size = Größe
panel-section-opacity = Deckkraft
panel-section-frame = Rahmen
panel-section-colors = Farben
panel-colors-overrides-note = Überschreibungen färben nur dieses Panel um und bleiben unter Songfarben stehen; ein Link folgt stattdessen einer anderen App-Farbe und wandert mit dem Farbschema. Setze ein Farbfeld zurück, um wieder der App-Palette zu folgen
panel-section-font = Schrift
panel-section-slider = Schieber
panel-section-shader = Shader
panel-section-signals = Signale
panel-section-slots = Slots
panel-awaiting-approval = Wartet auf Freigabe
panel-size-off = Aus
panel-locked = Gesperrt
    .description = Das Panel an Ort und Stelle festheften; im Dock lässt es sich dann weder ziehen noch umsortieren
panel-drag-anchor = Ziehanker
    .description = Ein Ziehen irgendwo auf dem Panel bewegt das Fenster, während einfache Klicks weiterhin auf seinen Steuerelementen landen; für Layouts ohne Fensterrahmen
panel-slot-controls = Slot-Steuerung
    .description = Die Ecktasten zum Tauschen und Entfernen der hier untergebrachten Panels anzeigen. Ausgeblendet wird das Layout weiterhin über den Baum auf der Layout-Seite in den Einstellungen bearbeitet
panel-min-width = Mindestbreite
    .description = Wo eine Größenänderung aufhört, das Panel schmaler zu quetschen. Wird so genommen, wie es dasteht, auch unter der eigenen Untergrenze des Panels, sodass ein kompakter Streifen enger gehen kann als vorgesehen; leer lässt die Untergrenze in Ruhe
panel-max-width = Maximalbreite
    .description = Die Breite des Panels deckeln, damit es sich nicht dehnt, wenn das Fenster breiter wird
panel-min-height = Mindesthöhe
    .description = Wo eine Größenänderung aufhört, das Panel kürzer zu quetschen. Wird so genommen, wie es dasteht, auch unter der eigenen Untergrenze des Panels, sodass ein kompakter Streifen enger gehen kann als vorgesehen; leer lässt die Untergrenze in Ruhe
panel-max-height = Maximalhöhe
    .description = Die Höhe des Panels deckeln, damit es sich nicht dehnt, wenn das Fenster höher wird
panel-section-send = Senden
panel-send = An { $system } senden
panel-send-description = Zeigt dieses Panel mit transparentem Hintergrund in einem anderen Programm auf diesem Computer, etwa OBS. Es sendet weiter, während rox minimiert, verdeckt oder hinter einem anderen Tab ist. Den Schalter merkt sich nur dieser Computer, ein geteilter Arbeitsbereich sendet also nie
panel-send-starting = Startet
panel-send-live = Sendet als „{ $name }“ über { $system }
panel-send-renamed = Sendet als „{ $name }“: ein anderes Programm sendet bereits als „{ $wanted }“
panel-send-name = Sendername
panel-send-name-description = Der Name, unter dem andere Programme es in { $system } auflisten
panel-send-width = Breite
panel-send-size-description = Die Größe des Bildes in Pixeln. Sie beginnt bei der Größe, die das Panel in rox hat
panel-send-height = Höhe
panel-send-scale = Skalierung
panel-send-scale-description = Von 100 bis 400 Prozent. Text und alles, was sich danach richtet, wächst im selben Bild, damit Liedtexte bei 1920 mal 1080 nicht winzig sind
panel-send-too-large = Gestoppt: { $width } mal { $height } Pixel überschreiten die Grenze von { $max } pro Seite
panel-send-name-taken = Gestoppt: andere Programme belegen diesen Namen und die 99 danach
panel-send-device-lost = Gestoppt: das Grafikgerät ging verloren. Schalte das Senden aus und wieder ein, um neu zu starten
panel-send-no-texture = Gestoppt: rox konnte das zu sendende Bild nicht erzeugen
panel-send-failed = Gestoppt: { $error }
panel-own-opacity = Eigene Flächendeckkraft
    .description = Diesem Panel eine eigene Deckkraft über dem Hintergrund geben statt der Deckkraft der App
panel-surface-opacity = Flächendeckkraft
panel-edge-fade = Scrollkanten ausblenden
    .description = Blendet den Rand einer Liste oder eines Rasters aus, wo es weitergeht
panel-edge-fade-size = Länge der Ausblendung
    .description = Wie weit die Ausblendung vom Rand hineinreicht. Bei einer kurzen Liste höchstens etwa ein Drittel ihrer Höhe
panel-edge-fade-style = Art der Ausblendung
    .description = Überlagerung malt die Panelfarbe über den Rand. Elemente dimmt jede Zeile und Kachel selbst, sodass der Hintergrund eines durchscheinenden Panels frei bleibt. Automatisch nimmt Elemente bei einem durchscheinenden Panel
panel-edge-fade-style-auto = Automatisch
panel-edge-fade-style-overlay = Überlagerung
panel-edge-fade-style-items = Elemente
panel-text-shadow = Textschatten
    .description = Legt einen weichen Schatten unter den Text dieses Panels, damit er vor unruhigem Hintergrund lesbar bleibt
panel-shadow-strength = Schattenstärke
    .description = Wie dunkel der Schatten ist: niedrig für einen zarten Hauch, hoch, damit heller Text auch auf hellem Bild lesbar bleibt
panel-shadow-color = Schattenfarbe
    .description = Welche Farbe der Schatten hat: der Hintergrund des Panels, Schwarz oder eine eigene
panel-shadow-background = Hintergrund
panel-shadow-black = Schwarz
panel-shadow-custom-color = Eigene Farbe
    .description = Die Farbe des Schattens, wenn die Schattenfarbe auf Eigen steht
panel-margin = Außenabstand
    .description = Das Panel in seiner Zelle einrücken; der Hintergrund scheint durch die Lücke
panel-padding = Innenabstand
    .description = Platz innerhalb der Panel-Kante, im eigenen Hintergrund gehalten
panel-rounding = Rundung
    .description = Die Ecken des Panels in den Hintergrund abrunden
panel-border = Rahmen
    .description = Eine Linie um die Kante des Panels, in der Farbe der Rolle Rahmen; eine Seite auf null zeichnet keine
panel-font = Schrift
    .description = Die Schriftart des Panels; Standard folgt der App-Schrift
panel-font-size = Schriftgröße
    .description = Die Textgröße des Panels relativ zur App-Schrift; Zeilen skalieren mit
panel-letter-case = Schreibweise
    .description = Den Text des Panels in Großbuchstaben zeichnen, eingegebener Text ausgenommen; Standard folgt der umgebenden Gruppe
panel-letter-case-default = Standard
panel-letter-case-as-written = Wie geschrieben
panel-letter-case-upper = Großbuchstaben
panel-slider-rounding = Schieber-Rundung
    .description = Spur und Knopf der Schieber dieses Panels abrunden; Zurücksetzen folgt dem Arbeitsbereich
panel-slider-knob = Schieberknopf
    .description = Der Griff auf den Schiebern dieses Panels; Zurücksetzen folgt dem Arbeitsbereich
panel-surface-shader = Flächen-Shader
    .description = Einen WGSL-Shader über die Fläche dieses Panels laufen lassen, unter dem Bildschirm-Shader der App
panel-run-when-idle = Bei Stille weiterlaufen
    .description = Weiter Bilder zeichnen, solange der Ton still ist. Ausgeschaltet friert der Shader auf seinem letzten Bild ein, und das Panel kostet nichts
panel-shader-is-scene = Dieser Shader ist eine Szene, also deckt er die Fläche des Panels ab, statt darüber zu zeichnen. Er stammt aus einem Bundle oder einer älteren Konfiguration; die Liste oben bietet nur Shader an, die das Panel lesbar lassen.

## Shader picker and saving
shader-source = Quelle
shader-pick-none = Keiner
shader-reload = Neu laden
shader-no-pipeline-title = Shader laufen auf diesem Build nicht
shader-run-when-idle-description = Weiterzeichnen, während der Ton still ist. Aus bleibt der Shader auf seinem letzten Bild stehen und braucht keine GPU-Zeit
library-busy-loading = Bibliothek wird geladen
library-busy-scanning = Scanne
library-busy-removing = Entferne
library-busy-refreshing = Aktualisiere
library-busy-syncing = Synchronisiere
library-busy-stopping = Stoppe
library-busy-clearing-vectors = Vektoren werden gelöscht
library-busy-clearing-tempos = Tempi werden gelöscht
library-busy-clearing-listens = Wiedergaben werden gelöscht
library-busy-scanning-progress = Scanne { $done }/{ $total }
shader-no-pipeline-note = Das Grafik-Backend dieses Builds hat keine Shader-Pipeline, deshalb können Shader nicht laufen.
shader-unapproved-post = Dieser Shader kam mit einer Arbeitsfläche und wurde auf diesem Rechner noch nicht freigegeben
shader-edit-as-file = Als Datei bearbeiten
shader-make-private-copy = Private Kopie anlegen
shader-save-replace = Ersetzen
shader-save-to-workspace = In Arbeitsfläche speichern
shader-save-replaces = Ersetzt den Shader, den diese Arbeitsfläche bereits { $name } nennt. Jedes Panel, das diesen Namen nutzt, ändert sich mit
shader-save-adds = Fügt ihn den Shadern dieser Arbeitsfläche unter { $name } hinzu. Jedes Panel kann ihn nutzen, und ein Bearbeiten wirkt auf alle
shader-group-examples = Beispiele
shader-group-this-workspace = Diese Arbeitsfläche
shader-group-scenes = Szenen
shader-group-workspace-scenes = Szenen der Arbeitsfläche
shader-group-overlays = Overlays
shader-group-workspace-overlays = Overlays der Arbeitsfläche

## Saving a panel preset
preset-save = Vorlage speichern
preset-save-name = Vorlagenname
preset-save-replaces = Ersetzt die Vorlage, die diese Arbeitsfläche bereits { $name } nennt
preset-save-hint-after = zum Speichern
preset-back-from = Hol es zurück über
preset-back-add-panel = Panel hinzufügen
preset-back-then = dann
preset-back-presets = Vorlagen
preset-back-tail = in jedem Panel-Menü. Vorlagen gelten nur für diese Arbeitsfläche, eine andere hat sie nicht.
preset-back-tail-global = in jedem Panel-Menü. Globale Vorlagen erscheinen in jeder Arbeitsfläche.
preset-group-builtin = Mitgeliefert
preset-group-global = Global
preset-group-workspace = Diese Arbeitsfläche
preset-group-other = Aus { $workspace }
preset-none-for-kind = Noch keine Vorlagen für dieses Panel
preset-reset = Änderungen zurücksetzen
preset-save-scope = Speichern in
    .description = Globale Vorlagen erscheinen in jeder Arbeitsfläche und nehmen ihre Shader mit
preset-scope-workspace = Diese Arbeitsfläche
preset-scope-global = Global
preset-save-replaces-global = Ersetzt die globale Vorlage, die bereits { $name } heißt

## Keyboard hints
hint-press = Drücke
hint-key-enter = Enter
hint-to-save = zum Speichern
hint-to-apply = zum Anwenden
hint-to-convert = zum Umwandeln
hint-to-repair = zum Reparieren

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Speichern
dialog-apply = Anwenden
dialog-scan = Scannen
dialog-rescan = Neu einlesen

# Asked when a window with unsaved changes closes.
unsaved-title = Nicht gespeicherte Änderungen
unsaved-body = Wenn du dieses Fenster jetzt schließt, gehen deine Änderungen darin verloren.
unsaved-discard = Verwerfen

## Settings: language
settings-language = Sprache
    .description = Die Sprache der Oberfläche; System gleicht mit der Liste des Betriebssystems ab und fällt auf Englisch zurück, wenn nichts passt
    .keywords = sprache uebersetzung lokalisierung landessprache importieren import ftl
settings-language-system = (Systemsprache)
settings-language-search = Sprachen durchsuchen
settings-language-imported = { $name } (importiert)
settings-language-missing = { $language } (nicht verfügbar)
settings-language-import = Sprache importieren...
settings-language-get = Sprachen holen
settings-language-imported-title = Importierte Sprachen
settings-language-count = { $done } von { $total } Texten übersetzt
settings-language-added = { $name } hinzugefügt
settings-language-added-part = { $done } von { $total } Texten sind übersetzt. Der Rest erscheint auf Englisch.
settings-language-left-out = { $count ->
    [one] { $count } Text in der Datei lässt sich nicht verwenden.
   *[other] { $count } Texte in der Datei lassen sich nicht verwenden.
}
settings-language-left-out-first = Zeile { $line }, { $key }: { $reason }
settings-language-skipped = { $file } ließ sich nicht laden
settings-language-remove-body = Die Kopie, die rox behält, wird gelöscht. Die importierte Datei bleibt, wo sie ist.
settings-language-remove-failed = { $file } ließ sich nicht entfernen: { $reason }
settings-language-too-large = Die Datei ist größer als { $mib } MB
settings-language-not-text = Die Datei ist kein UTF-8-Text
settings-language-character = Zeile { $line } enthält ein Zeichen, das sich nicht anzeigen lässt
settings-language-syntax = Zeile { $line } lässt sich nicht lesen: { $reason }
settings-language-deep = Zeile { $line } hat zu viele ineinander verschachtelte Teile
settings-language-no-code = Die Datei sagt nicht, in welcher Sprache sie ist. Füge ihr eine Nachricht language-code hinzu, oder benenne sie nach dem Kürzel der Sprache, zum Beispiel sv.ftl.
settings-language-bad-code = "{ $code }" ist kein Sprachkürzel. Es sollte wie sv oder pt-BR aussehen.
settings-language-nothing = Die Datei enthält keinen der Texte, die rox verwendet
settings-language-why-variable = rox hat in diesem Text keinen Wert für { $name }
settings-language-why-reference = er verweist auf { $name }, und das fehlt in der Datei
settings-language-why-loop = er verweist auf sich selbst
settings-language-why-long = er ist zu lang
settings-language-why-function = er verwendet die Funktion { $name }, und rox hat keine
settings-language-why-character = er enthält ein Zeichen, das sich nicht anzeigen lässt
settings-language-why-number = er enthält eine zu lange Zahl
settings-language-why-twice = er steht zweimal in der Datei
picker-no-matches = Keine Treffer
command-palette-recent = Zuletzt verwendet
command-palette-unavailable = Gerade nicht verfügbar
command-palette-change-shortcut = Tastenkürzel ändern
command-palette-hint = Enter zum Ausführen, Rechtsklick zum Ändern des Tastenkürzels
command-palette-hint-step = Enter zum Auswählen, Rücktaste zum Zurückgehen
picker-icon-none = Keines
picker-icon-search = Symbole durchsuchen
picker-font-default = Standard
picker-font-search = Schriften durchsuchen
settings-search-no-matches = Nichts passt zu "{ $text }"
settings-search-scope = Nur die geöffnete Seite durchsuchen

## Embed dialog
bookmark-new-title = Neues Lesezeichen
bookmark-edit-title = Lesezeichen bearbeiten
bookmark-window-title = rox - { $verb }
bookmark-name = Name
bookmark-name-placeholder = Optional, ohne Namen steht die Zeit dafür
bookmark-position = Bei { $time }
bookmark-color = Farbe
bookmark-color-accent = Akzent des Themas
bookmark-color-custom = Eigene...
bookmark-color-red = Rot
bookmark-color-orange = Orange
bookmark-color-yellow = Gelb
bookmark-color-green = Grün
bookmark-color-teal = Türkis
bookmark-color-blue = Blau
bookmark-color-purple = Violett
bookmark-color-pink = Pink
bookmark-save = Speichern
bookmark-hint-before = Drücke
bookmark-hint-key = Eingabe
bookmark-hint-after = zum Speichern
bookmark-menu-play = Ab hier abspielen
bookmark-menu-rename = Umbenennen...
bookmark-menu-color = Farbe
bookmark-menu-move = Zur Abspielposition verschieben
bookmark-menu-remove = Entfernen
bookmark-menu-remove-many = { $count } Lesezeichen entfernen
bookmarks-remove-title = { $count ->
    [one] 1 Lesezeichen entfernen?
   *[other] { $count } Lesezeichen entfernen?
}
bookmarks-remove-body = { $count ->
    [one] Das Lesezeichen verschwindet, sein Titel bleibt in der Bibliothek.
   *[other] Die Lesezeichen verschwinden, ihre Titel bleiben in der Bibliothek.
}
bookmarks-title = Lesezeichen
bookmarks-empty = Noch keine Lesezeichen. Drücke M, während ein Titel läuft, um eines zu setzen, oder Umschalt+M, um es zu benennen.
cue-menu-insert = Marke hier einfügen
cue-menu-bookmark = Lesezeichen hier hinzufügen
cue-menu-remove = Marke entfernen
position-bound-streaming = Während eines Streams nicht verfügbar
bake-window-title = rox - Gespeicherte Metadaten einbetten
bake-title = Gespeicherte Metadaten einbetten
bake-intro = Schreibt gespeicherte Metadaten in die Dateien selbst, damit auch ein anderer Player sie liest. Nichts wird neu berechnet.
bake-formats = Nur MP3, FLAC, Opus, WavPack, Monkey's Audio und Musepack; andere Formate und CUE-Titel werden übersprungen
bake-source-lyrics = Songtexte
bake-source-gain = ReplayGain
bake-source-acoustic = Akustische Beschreibungen
bake-source-tempo = Tempo
bake-detail-nothing = nichts Gespeichertes zum Einbetten
bake-detail-only-skipped = nichts zu schreiben, { $skipped } übersprungen
bake-detail-writes = { $count ->
    [one] { $count } Datei zu schreiben
   *[other] { $count } Dateien zu schreiben
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } Datei zu schreiben, { $skipped } übersprungen
   *[other] { $count } Dateien zu schreiben, { $skipped } übersprungen
}
bake-error-read = Die Bibliothek konnte nicht gelesen werden: { $error }
bake-survey-counting = Durchsuche die Bibliothek
bake-survey-progress = Lese Tags, { $done } von { $total }
bake-nothing-to-embed = Nichts einzubetten: die Dateien enthalten bereits alles, was rox gespeichert hat
bake-rewrites = { $count ->
    [one] { $count } Datei wird neu geschrieben
   *[other] { $count } Dateien werden neu geschrieben
}
bake-hint-before = Zum Einbetten
bake-hint-key = Enter
bake-hint-after = drücken
bake-embed = Einbetten
bake-cancel = Abbrechen
bake-summary-files = { $count ->
    [one] 1 Datei
   *[other] { $count } Dateien
}
bake-summary-updated = { $files } aktualisiert
bake-summary-stopped = Gestoppt, { $files } aktualisiert
bake-summary-skipped = , { $count } übersprungen
bake-summary-failed = , { $count } fehlgeschlagen

## Arrange editors and header pieces
arrange-chip-tip = Zum Einstellen rechtsklicken
arrange-shown = Sichtbar
arrange-hidden = Ausgeblendet
tile-face-mosaic = Cover-Mosaik
tile-face-tinted = Getöntes Mosaik
tile-face-gradient = Verlaufskarte
tile-face-color = Farbkarte
head-piece-artist = Interpret
head-piece-album = Album
head-piece-year = Jahr
head-piece-original-year = Originaljahr
head-piece-genre = Genre
head-piece-quality = Qualität
head-piece-tracks = Titel
head-piece-time = Dauer
head-piece-spacer = Abstand
head-piece-divider = Trenner
piece-action = Aktion
piece-action-on = Auslöser
piece-click = Klick
piece-click-tip = Klick: { $action }
piece-double-click = Doppelklick
piece-double-click-tip = Doppelklick: { $action }
piece-middle-click = Mittelklick
piece-middle-click-tip = Mittelklick: { $action }
piece-length-stretch = Gedehnt
piece-length-small = Klein
piece-length-medium = Mittel
piece-length-large = Groß
piece-length-bar = Strich
head-piece-art = Cover
head-unknown = Unbekannt
status-item-count = Anzahl
status-item-time = Dauer
status-item-albums = Alben
status-item-artists = Interpreten
status-item-plays = Wiedergaben
volume-item-icon = Symbol
volume-item-slider = Schieber
volume-item-percent = Prozent

## Filter chips and search menus
filter-field-artist = Interpret
filter-field-album-artist = Album-Interpret
filter-field-album = Album
filter-field-genre = Genre
filter-field-source = Quelle
filter-field-year = Jahr
filter-field-folder = Ordner
filter-field-comment = Kommentar
filter-unknown = Unbekannt
filter-clear = Leeren
query-show-search-box = Suchfeld anzeigen
query-own-query = Eigene Suche
query-shared-query = Gemeinsame Suche
headers-off = Aus
headers-compact = Kompakt
headers-expanded = Ausgeklappt

## Panel context menu
panel-dock-back = Zurück andocken
panel-pop-out = Herauslösen
panel-close = Schließen
panel-reopen-nearby = { $panel } ist zurück, so nah an seinem alten Platz, wie das Layout es noch zulässt
panel-reopen-home = Der alte Platz von { $panel } ist weg, deshalb ist es zurück im Hauptlayout
panel-duplicate = Duplizieren
panel-reveal-in-browser = Im Dateimanager zeigen
panel-move-to-trash = In den Papierkorb...
panel-play-next = Als Nächstes spielen
panel-add-to-queue = Zur Warteschlange hinzufügen
panel-add-to-playlist = Zur Playlist hinzufügen
panel-filter-album = Nach Album filtern
panel-filter-artist = Nach Interpret filtern
panel-show-album = Album anzeigen
panel-show-artist = Interpret anzeigen
panel-show-genre = Genre anzeigen
panel-remove-bookmarks = { $count ->
    [one] Lesezeichen entfernen
   *[other] { $count } Lesezeichen entfernen
}
panel-favourite-add = Zu Favoriten hinzufügen
panel-favourite-remove = Aus Favoriten entfernen
panel-copy = Kopieren
panel-copy-title = Titel kopieren
panel-copy-artist = Interpret kopieren
panel-copy-album = Album kopieren
panel-copy-artist-album = Interpret und Album kopieren
panel-copy-artist-title = Interpret und Titel kopieren
panel-copy-filename = Dateinamen kopieren
panel-copy-path = Pfad kopieren
panel-copy-link = Link kopieren
panel-open-in-browser = Im Browser öffnen
panel-link-missing = Dafür gibt es keine Webseite
panel-link-failed = Link konnte nicht abgerufen werden
plugin-action-run = Ausführen
plugin-action-options-waiting = Plugin wird gefragt
plugin-action-options-none = Nichts zur Auswahl
plugin-action-done = { $action } abgeschlossen
plugin-action-failed = { $action } fehlgeschlagen
plugin-action-stopped = { $action } gestoppt
plugin-action-show-in-folder = Im Ordner zeigen
plugin-action-open-link = Link öffnen
plugin-action-by-client = { $action }, ausgeführt von einem MCP-Client
shader-pick-missing = { $name } (fehlt)
shader-pick-custom = Eigen

## Shipped shader examples
shader-blurb-plasma = Treibende Farbe allein aus den eigenen Uniforms, also kostet es nur ein einfaches Quad.
shader-blurb-trails = Verschmiert das eigene letzte Bild, läuft also im Bildschirmdurchgang.
shader-blurb-sheen = Eine Vignette und ein wanderndes Glänzen, transparentes Overlay für ein Panel, das schon zeichnet.
shader-blurb-shadow = Ein Schlagschatten, den Text und Steuerelemente des Panels werfen, aus der Maskenaufnahme gewonnen.
shader-blurb-cover = Das Cover des laufenden Titels, im Letterbox-Format über einer Fläche in seiner eigenen Farbe.
shader-blurb-badge = Das Cover als kleine Karte in einer Ecke, mit einem Slot, um sie herumzuschieben.
shader-blurb-lamp = Ein Licht, das dem Zeiger folgt und auf Klicks reagiert, transparentes Overlay.
shader-blurb-cube = Ein Drahtgitterwürfel, der in falschem 3D taumelt, als additives Licht gezeichnet.
shader-blurb-bloom = Treibende Kugeln, durch einen halb so großen zweiten Durchgang gebloomt, die Kette im Kleinen.
shader-blurb-tube = Spielt das Panel darunter über eine gewölbte Röhrenfront ab, samt Scanlines.

## Go-to modal

goto-placeholder = 1:23, 83 oder 1:02:03
goto-nothing-playing = Es läuft nichts
goto-target = Springe zu { $time }
goto-unreadable = Keine Zeitangabe
goto-hint-before = Drücke
goto-hint-key = Enter
goto-hint-after = zum Springen

## Transport strip pieces
seek-item-elapsed = Verstrichen
seek-item-strip = Leiste
seek-item-ending = Restzeit
seek-item-duration = Dauer
info-item-track-no = Titelnr.
info-item-title = Titel
info-item-duration = Dauer
info-item-next = Als Nächstes
info-item-queued = In Warteschlange
info-item-artist-scrobbles = Interpret-Scrobbles
info-item-track-scrobbles = Titel-Scrobbles
info-item-output = Ausgabe
info-item-favourite = Favorit
info-item-rating = Bewertung
playback-item-previous = Zurück
playback-item-seek-back = Zurückspulen
playback-item-play = Wiedergabe
playback-item-seek-forward = Vorspulen
playback-item-next = Weiter
playback-item-stop = Stopp
playback-item-volume = Lautstärke
playback-item-loop = Wiederholen
playback-item-shuffle = Zufall
playback-item-continue = Fortsetzen
playback-item-crossfade = Überblenden
playback-item-speed = Geschwindigkeit
playback-item-random = Zufällig
playback-item-stop-after = Stopp danach
playback-item-ab-repeat = A-B-Schleife
playback-item-favourite = Favorit
playback-item-rating = Bewertung
playback-sleep-15 = Nach 15 Minuten stoppen
playback-sleep-30 = Nach 30 Minuten stoppen
playback-sleep-60 = Nach einer Stunde stoppen
playback-sleep-90 = Nach 90 Minuten stoppen
playback-sleep-off = Kein Sleeptimer
playback-sleep-off-remaining = Sleeptimer abbrechen (noch { $minutes } Min.)
playback-sleep-tip = Sleeptimer
playback-sleep-tip-remaining = Sleeptimer, noch { $minutes } Min.
menubar-button-tasks = Aufgaben-Button
menubar-button-sleep = Sleeptimer-Button
menubar-button-rescan = Rescan-Button
menubar-rescan-tip = Bibliotheksordner neu einlesen
menubar-stop-scan-tip = Scan stoppen
menubar-design-mode-tip = Entwurfsmodus: Panels hinzufügen, anordnen und entfernen

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = { $count } erfasst
library-status-unchanged = { $count } unverändert
library-status-untagged = { $count } ohne Tags
library-status-removed = { $count } entfernt
library-status-unreachable = { $count ->
    [one] { $count } Ordner nicht erreichbar
   *[other] { $count } Ordner nicht erreichbar
}
library-status-stopped-early = vorzeitig gestoppt
library-status-updated = { $count } aktualisiert
library-status-renamed = { $count } umbenannt
library-status-cleared-vectors = Vektoren gelöscht: { $count }
library-status-cleared-tempos = Gemessene Tempi gelöscht: { $count }
library-status-cleared-listens = Wiedergaben gelöscht: { $count }
library-error-open = Die Bibliotheksdatenbank ließ sich nicht öffnen: { $reason }
library-locked-waiting = Ein anderes Programm benutzt die Bibliotheksdatenbank. Warte, bis es fertig ist...
library-locked-gave-up = Die Bibliotheksdatenbank blieb von einem anderen Programm belegt. Starte rox neu, sobald sie frei ist.
library-error-set-aside = Die Bibliotheksdatenbank ließ sich nicht beiseitelegen: { $reason }
library-damaged-title = Die Bibliotheksdatenbank lässt sich nicht lesen
library-damaged-body = rox kann die Bibliotheksdatenbank nicht lesen. Die Datei beiseitelegen, sie bleibt erhalten, und die Bibliothek aus deinen Musikordnern neu aufbauen? Tags und Bewertungen, die in deinen Dateien gespeichert sind, kommen zurück. Wiedergabezähler, Verlauf, Wiedergabelisten, Lesezeichen und Analysen, die nur in der Datenbank liegen, nicht.
library-damaged-yes = Beiseitelegen und neu aufbauen
library-error-genre-merge = "{ $source }" ließ sich nicht in "{ $target }" zusammenführen: { $reason }
library-error-genre-unmerge = Die Zusammenführung in "{ $target }" ließ sich nicht aufheben: { $reason }
library-error-clear-vectors = Die Vektoren ließen sich nicht löschen: { $reason }
library-error-clear-tempos = Die gemessenen Tempi ließen sich nicht löschen: { $reason }
library-error-clear-listens = Der Hörverlauf ließ sich nicht leeren: { $reason }
library-error-link = Die Titel ließen sich nicht verknüpfen: { $reason }
library-error-unlink = Die Verknüpfung der Titel ließ sich nicht lösen: { $reason }
library-error-apart = Die Duplikate konnten nicht aktualisiert werden: { $reason }
library-error-original = Die Originalaufnahme konnte nicht geändert werden: { $reason }
library-error-record-edit = Die Tags wurden gespeichert, aber die Bibliothek konnte sie nicht übernehmen: { $reason }
library-error-record-rename = Die Dateien wurden umbenannt, aber die Bibliothek konnte die neuen Namen nicht übernehmen: { $reason }
library-error-rate = Die Bewertung ließ sich nicht in der Bibliothek speichern: { $reason }
library-error-load = Die Bibliothek ließ sich nicht lesen: { $reason }
library-error-favourite = { $count ->
    [one] Der Favorit ließ sich nicht speichern: { $reason }
   *[other] Die Favoriten ließen sich nicht speichern: { $reason }
}
library-error-bookmark-save = Das Lesezeichen ließ sich nicht speichern: { $reason }
library-error-bookmark-remove = { $count ->
    [one] Das Lesezeichen ließ sich nicht entfernen: { $reason }
   *[other] Die Lesezeichen ließen sich nicht entfernen: { $reason }
}
library-error-playlist-create = "{ $name }" ließ sich nicht anlegen: { $reason }
library-error-playlist-rename = Die Playlist ließ sich nicht in "{ $name }" umbenennen: { $reason }
library-error-playlist-rules = Die Regeln der Playlist ließen sich nicht speichern: { $reason }
library-error-playlist-delete = Die Playlist ließ sich nicht löschen: { $reason }
library-error-playlist-add = { $count ->
    [one] 1 Titel ließ sich nicht zu "{ $name }" hinzufügen: { $reason }
   *[other] { $count } Titel ließen sich nicht zu "{ $name }" hinzufügen: { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] 1 Titel ließ sich nicht zur Playlist hinzufügen: { $reason }
   *[other] { $count } Titel ließen sich nicht zur Playlist hinzufügen: { $reason }
}
library-error-playlist-place = Die Titel wurden zu "{ $name }" hinzugefügt, ließen sich aber nicht an die Ablagestelle setzen: { $reason }
library-error-playlist-place-unnamed = Die Titel wurden hinzugefügt, ließen sich aber nicht an die Ablagestelle setzen: { $reason }
library-error-playlist-move = Die Titel ließen sich in der Playlist nicht verschieben: { $reason }
library-error-playlist-remove = { $count ->
    [one] Der Titel ließ sich nicht aus der Playlist entfernen: { $reason }
   *[other] { $count } Titel ließen sich nicht aus der Playlist entfernen: { $reason }
}
library-error-playlist-import = "{ $name }" ließ sich nicht importieren: { $reason }
library-error-playlist-undo = Die Änderung an der Playlist ließ sich nicht rückgängig machen: { $reason }
library-error-playlist-redo = Die Änderung an der Playlist ließ sich nicht wiederherstellen: { $reason }
library-error-playlist-folder-create = Der Ordner "{ $name }" ließ sich nicht anlegen: { $reason }
library-error-playlist-folder-rename = Der Ordner ließ sich nicht in "{ $name }" umbenennen: { $reason }
library-error-playlist-folder-delete = Der Ordner ließ sich nicht löschen: { $reason }
library-error-playlist-folder-file = Das Verschieben in den Ordner hat nicht geklappt: { $reason }
library-error-station-save = { $count ->
    [one] Der Sender ließ sich nicht speichern: { $reason }
   *[other] { $count } Sender ließen sich nicht speichern: { $reason }
}
library-error-station-remove = { $count ->
    [one] Der Sender ließ sich nicht entfernen: { $reason }
   *[other] { $count } Sender ließen sich nicht entfernen: { $reason }
}
library-reason-disk-full = der Datenträger ist voll
library-reason-read-only = in den Bibliotheksordner lässt sich nicht schreiben
library-reason-damaged = die Bibliotheksdatei ist beschädigt
library-reason-busy = die Bibliothek war belegt
library-error-repeated = { $line } ({ $count ->
    [one] { $count }-mal
   *[other] { $count }-mal
})
player-error-device-lost = Audioausgabe: Gerät verloren
player-error-output = Audioausgabe: { $reason }
player-error-output-stuck = Die Audioausgabe hat { $secs } s lang nicht geantwortet. Prüfe dein Audiogerät und starte die Wiedergabe dann erneut.
sources-error-no-server = kein Server eingerichtet
sources-error-sync-running = es läuft bereits eine Synchronisierung
lastfm-auth-needs-key = gib zuerst einen API-Schlüssel und ein Secret ein
plugin-radio-empty = das Radio kam leer zurück
job-nothing-to-measure = es gibt nichts mehr zu messen
job-nothing-decodable = nichts Dekodierbares
job-nothing-to-romanize = nichts mehr zu romanisieren
discord-unknown-track = Unbekannter Titel
discord-unknown-artist = Unbekannter Interpret
discord-button-lastfm = Auf Last.fm ansehen
discord-button-youtube = Auf YouTube suchen
settings-library-acoustic-extractor-installed = Der eingebaute braucht keinen Download und beschreibt Klangfarbe und Rhythmus. { $model } hört mehr und ist das Modell, das die Seite ML-Modelle anbietet. Ein Wechsel beschreibt die Bibliothek mit dem neuen neu
settings-library-acoustic-extractor-none = Der eingebaute braucht keinen Download und beschreibt Klangfarbe und Rhythmus. Es ist kein Modell installiert, also gibt es noch nichts zum Wechseln: Lade { $model } herunter oder wähle eine eigene Gewichtsdatei, auf der Seite ML-Modelle
settings-library-watch-over-limit = Aus: Diese Bibliothek umfasst { $dirs } Ordner, und jeder braucht eine Linux-Dateiüberwachung. Das sind mehr als die { $limit }, die die App vom gemeinsamen Budget des Systems nimmt. Lies von Hand neu ein, um Änderungen zu übernehmen
settings-storage-vectors-known = { $model }, { $dim } Werte pro Titel. Löschen gibt den Platz frei, und für neue Beschreibungen braucht es einen ganzen Durchlauf über die Bibliothek
settings-storage-vectors-orphaned = { $dim } Werte pro Titel, von einem Modell, das rox nicht schreibt. Beim Löschen geht nichts verloren.
settings-mlmodels-custom-description = { $path }. { $dim } Werte pro Titel, gespeichert unter { $id }, damit sich seine Vektoren nie mit denen des Katalogs mischen

## Custom button states

button-state-playback = Wiedergabe
button-state-playback-playing = Läuft
button-state-playback-paused = Pausiert
button-state-repeat = Wiederholen
button-state-repeat-off = Aus
button-state-repeat-all = Warteschlange
button-state-repeat-one = Titel
button-state-shuffle = Zufallsreihenfolge
button-state-shuffle-random = Zufällig
button-state-shuffle-similar = Ähnlich
button-state-shuffle-albums = Alben
button-state-keep-groupings = Gruppierungen zusammenhalten
button-state-keep-groupings-off = Aus
button-state-keep-groupings-on = An
button-state-shuffling = Zufall
button-state-shuffling-on = An
button-state-shuffling-off = Aus
button-state-mute = Stumm
button-state-mute-muted = Stumm
button-state-mute-unmuted = Nicht stumm
button-state-stop-after = Stopp nach Titel
button-state-stop-after-armed = Vorgemerkt
button-state-stop-after-off = Aus
button-state-ab-repeat = A-B-Schleife
button-state-ab-repeat-off = Keine Marken
button-state-ab-repeat-a-set = A gesetzt
button-state-ab-repeat-looping = Wiederholt
button-state-continuation = Weiterspielen
button-state-continuation-off = Aus
button-state-continuation-continue = Die Liste hinunter
button-state-continuation-weighted = Nie Gespieltes zuerst
button-state-stop = Stopp
button-state-stop-active = Etwas geladen
button-state-stop-idle = Nichts geladen
button-state-crossfade = Überblenden
button-state-crossfade-off = Aus
button-state-crossfade-on = An
button-state-crossfade-albums = Überblenden innerhalb von Alben
button-state-crossfade-albums-off = Aus
button-state-crossfade-albums-on = An
button-state-speed = Geschwindigkeit
button-state-speed-normal = Normal
button-state-speed-changed = Geändert
button-state-speed-at = Gewählte Geschwindigkeit
button-state-speed-at-inactive = Aus
button-state-speed-at-active = An
button-state-keep-pitch = Tonhöhe halten
button-state-keep-pitch-off = Aus
button-state-keep-pitch-on = An
button-state-pitch = Tonhöhe
button-state-pitch-normal = Normal
button-state-pitch-changed = Verschoben
button-state-sleep = Sleeptimer
button-state-sleep-armed = Vorgemerkt
button-state-sleep-off = Aus
button-state-eq = Equalizer
button-state-eq-on = An
button-state-eq-off = Aus
button-state-exclusive-output = Exklusive Ausgabe
button-state-exclusive-output-on = An
button-state-exclusive-output-off = Aus
button-state-replaygain = ReplayGain
button-state-replaygain-off = Aus
button-state-replaygain-track = Titel
button-state-replaygain-album = Album

button-state-theme = Farbschema
button-state-theme-dark = Dunkel
button-state-theme-light = Hell
button-state-design-mode = Entwurfsmodus
button-state-design-mode-on = An
button-state-design-mode-off = Aus
button-state-resize-lock = Panelgrößen-Sperre
button-state-resize-lock-locked = Gesperrt
button-state-resize-lock-unlocked = Entsperrt
button-state-menubar = Menüleiste
button-state-menubar-shown = Sichtbar
button-state-menubar-hidden = Ausgeblendet
button-state-decorations = Systemdekorationen
button-state-decorations-on = An
button-state-decorations-off = Aus
button-state-art-theming = Songfarben
button-state-art-theming-on = An
button-state-art-theming-off = Aus
button-state-quit-to-tray = Im Tray bleiben
button-state-quit-to-tray-on = An
button-state-quit-to-tray-off = Aus
button-state-double-size = Doppelte Größe
button-state-double-size-on = An
button-state-double-size-off = Aus
button-state-seams = Panel-Nähte
button-state-seams-on = An
button-state-seams-off = Aus
button-state-readings = Lesungen
button-state-readings-on = An
button-state-readings-off = Aus
button-state-scrobbling = Scrobbeln
button-state-scrobbling-on = An
button-state-scrobbling-off = Aus
button-state-discord = Discord-Präsenz
button-state-discord-on = An
button-state-discord-off = Aus
button-state-broadcast = Icecast-Stream
button-state-broadcast-on = An
button-state-broadcast-off = Aus
button-state-capture = Song-Aufnahme
button-state-capture-on = An
button-state-capture-off = Aus
button-state-favourite = Favorit
button-state-favourite-on = Favorit
button-state-favourite-half = Favorit auf einer Seite
button-state-favourite-off = Kein Favorit
button-state-favourite-none = Nichts zu markieren
button-state-mini = Mini-Layout
button-state-mini-mini = Mini
button-state-mini-primary = Primär
button-state-layout = Layout
button-state-layout-inactive = Nicht sichtbar
button-state-layout-active = Sichtbar
button-state-layout-missing = Fehlt
button-state-view = Ansicht/Tab
button-state-view-inactive = Nicht sichtbar
button-state-view-active = Sichtbar
button-state-watch-folders = Ordner überwachen
button-state-watch-folders-on = An
button-state-watch-folders-off = Aus
button-state-post-shader = Overlay-Shader
button-state-post-shader-on = An
button-state-post-shader-off = Aus
button-state-backdrop-shader = Hintergrund-Shader
button-state-backdrop-shader-on = An
button-state-backdrop-shader-off = Aus
button-state-backdrop-all-windows = Hintergrund in allen Fenstern
button-state-backdrop-all-windows-on = An
button-state-backdrop-all-windows-off = Aus
button-state-milkdrop-backdrop = Milkdrop-Hintergrund
button-state-milkdrop-backdrop-on = An
button-state-milkdrop-backdrop-off = Aus
button-state-milkdrop-hard-cuts = Harte Milkdrop-Schnitte
button-state-milkdrop-hard-cuts-on = An
button-state-milkdrop-hard-cuts-off = Aus
button-state-milkdrop-lock = Milkdrop-Preset-Sperre
button-state-milkdrop-lock-locked = Gesperrt
button-state-milkdrop-lock-unlocked = Entsperrt

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Eigene Steuerung
panel-title-custom-controls = Eigene Steuerung
panel-controls-unconfigured = Noch nicht eingerichtet

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Schaltflächen
button-editor-section-layout = Layout
    .description = Die Schaltflächen auf der Leiste, der Reihe nach. Jede beginnt in der Ablage darunter. Ziehst du eine wieder herunter, verschwindet sie von der Leiste, ohne gelöscht zu werden.
button-editor-add = Schaltfläche hinzufügen
button-editor-empty = Noch keine Schaltflächen. Füge eine hinzu und wähle, was sie tut.
button-editor-unnamed = Kein Befehl
button-editor-action = Befehl
    .description = Was ein Klick auf diese Schaltfläche tut.
button-editor-action-none = Befehl wählen
button-editor-action-search = Befehle durchsuchen
button-editor-action-empty = Keine Treffer
button-editor-layout = Layout
    .description = Das Layout, zu dem ein Klick wechselt. Ein Klick, während es zu sehen ist, führt zurück zum primären Layout.
button-editor-layout-none = Layout wählen
button-layout-leave = Zurück von { $name }
button-layout-missing = Diese Arbeitsfläche hat kein Layout namens { $name }
button-layout-unset = Noch kein Layout gewählt
controls-show-as = Darstellen als
    .description = Eine Reihe aus Symbolen oder eine Liste mit Name und Zustand in jeder Zeile
controls-show-as-list = Liste
controls-show-as-row = Reihe
controls-slider-speed = Geschwindigkeitsregler
controls-slider-pitch = Tonhöhenregler
controls-slider-volume = Lautstärkeregler
button-editor-view = Ansicht/Tab
    .description = Was ein Klick zeigt. Zuerst zählt eine Ansicht der Navigation mit diesem Namen, dann ein Panel in einem Tab, einer Schublade, einem Popover oder einer Folie.
button-editor-view-none = Ansicht oder Tab wählen
button-editor-jump-view-description = Die Ansicht oder der Tab, der vor dem Sprung gezeigt wird, damit der laufende Titel dort erscheint. Ohne Auswahl springt jede Liste im Fenster, sonst ändert sich nichts.
button-editor-jump-view-none = Ansicht beibehalten
button-view-missing = Nichts in diesem Fenster heißt { $name }
button-editor-speed = Geschwindigkeit
    .description = Die Geschwindigkeit, mit der nach einem Klick gespielt wird.
button-editor-speed-none = Geschwindigkeit wählen
button-editor-plugin-action = Plugin-Aktion
    .description = Welche Plugin-Aktion ein Klick ausführt. Eine Titelaktion gilt für den laufenden Titel
button-editor-plugin-action-none = Aktion wählen
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = Kein laufendes Plugin bietet { $name } an
plugin-button-needs-track = { $action } braucht einen laufenden Titel des Plugins
button-editor-state = Folgt
    .description = Der Zustand des Players, dem Symbol, Farbe und Tooltip dieser Schaltfläche folgen.
button-editor-state-none = Nichts
button-editor-case-always = Immer
button-editor-preview = Vorschau
button-editor-icon = Symbol
button-editor-color = Farbe
button-editor-tip = Tooltip
button-editor-tip-placeholder = Was beim Darüberfahren erscheint

## Dock chrome
dock-empty-tab = Leerer Reiter
dock-unnamed = Unbenannt
dock-tiles = Kacheln
dock-zoom-in = Vergrößern
dock-zoom-out = Verkleinern
dock-collapse = Einklappen
dock-expand = Ausklappen

## Shader picker notes
shader-note-empty = Wähle ein Beispiel zum Anfangen, oder zeige rox eine .wgsl-Datei mit einer Fragment-Stufe, die fs_user(uv) definiert
shader-note-missing = { $name } ist nicht mehr in den Shadern dieser Arbeitsfläche, also wird nichts gezeichnet. Wähle hier etwas anderes, und dieses Panel bekommt eine eigene Quelle.
shader-note-shared = In dieser Arbeitsfläche geteilt. Ein Bearbeiten wirkt auf jede Fläche, die ihn nutzt.
shader-note-file = { $path }. Gespeicherte Änderungen laden neu, während der Shader zeichnet, und die Quelle steckt in Layouts und Bundles, funktioniert also auch auf einem Rechner, der die Datei nie hatte.
shader-note-custom = Diese Quelle reist in ihrem Layout oder Bundle mit, ohne Datei dahinter. Als Datei bearbeiten schreibt sie wieder heraus und übernimmt deine Änderungen.

## Panel pages and shared sides
panel-page-layout = Layout
panel-page-view = Ansicht
panel-page-content = Inhalt
panel-page-source = Quelle
panel-page-bindings = Bindungen
panel-page-emitters = Emitter
panel-page-forces = Kräfte
panel-page-scene = Szene
side-left = Links
side-right = Rechts
genre-face-mosaic = Mosaik
genre-face-tinted = Getönt
genre-face-gradient = Verlauf
genre-face-color = Farbe

## Library panel
panel-title-library = Bibliothek
library-play = Abspielen
library-play-album = Album abspielen
library-play-group = Gruppe abspielen
library-play-tracks = { $count } Titel abspielen
library-play-similar = Ähnliches abspielen
library-filter-by-album = Nach Album filtern
library-filter-by-artist = Nach Interpret filtern
library-jump-to-playing = Zum laufenden Titel springen
library-menu-display = Anzeige
library-collapse-all = Alle einklappen
library-expand-all = Alle ausklappen
library-disc = CD { $number }
album-page-missing = Nicht in der Bibliothek
album-page-no-album = Ohne Album
album-page-shuffle = Zufall
genre-page-years-all = Alle Jahre anzeigen
genre-page-years = { $from } bis { $to }
genre-page-through-years = Durch die Jahre abspielen
genre-page-undated = { $count ->
    [one] { $count } Titel hat kein Jahr
   *[other] { $count } Titel haben kein Jahr
}
genre-page-more = Mehr anzeigen
genre-page-fewer = Weniger anzeigen
genre-page-related = Verwandte Genres
genre-page-empty = Kein Titel in der Bibliothek hat dieses Genre.
genre-page-queue-some = { $count } von { $total } zur Warteschlange hinzufügen
library-empty-title = Musikordner öffnen
library-empty-note = Er wird in die Bibliothek eingelesen (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = In den Ordnern der Bibliothek ist keine Musik. Klicken, um einen weiteren hinzuzufügen
library-unopened-title = Die Bibliothek konnte nicht geöffnet werden
library-unopened-reason = Grund: { $reason }
library-unopened-note = Starte rox neu, um es noch einmal zu versuchen. Der Fehler steht auch im Protokoll
library-selection-empty = Nichts ausgewählt
library-selection-empty-note = Wähle ein Album, einen Künstler oder ein Genre, um hier die Titel aufzulisten
library-wait-loading = Bibliothek wird geladen
library-wait-listing = Musikdateien werden gesucht
library-wait-reading = { $done } von { $total } Dateien gelesen
library-wait-stopping = Scan wird angehalten
library-headers = Kopfzeilen
    .description = Kopfzeilen über jeder Gruppe von Titeln; eine Sortierung verschiebt ganze Gruppen
library-group-by = Gruppieren nach
    .description = Wonach die Kopfzeilen die Titel zusammenfassen
library-header-row = Kopfzeile
    .description = Was die einzeilige Kopfzeile von links nach rechts anzeigt; ein Abstand oder Trenner teilt die Seiten
library-header-lines = Blockzeilen
    .description = Die Zeilen des Blocks von oben nach unten; eine leere Zeile fällt weg
library-follow-description = Zur laufenden Zeile scrollen, sobald der Titel wechselt
library-select-description = Die laufende Zeile auswählen und dorthin scrollen, sobald der Titel wechselt. Direkt nachdem du in der Liste gescrollt hast, wird nur ausgewählt
library-resume-description = Zur laufenden Zeile zurückscrollen, wenn du aufhörst zu stöbern
library-smooth-description = Zur Zeile gleiten statt zu springen
library-columns = Spalten
    .description = Welche Spalten erscheinen; zieh die Kopfzeilen im Panel, um sie umzuordnen und in der Breite anzupassen
column-group-basics = Grundlagen
column-group-sort-names = Sortiernamen
column-group-release = Veröffentlichung
column-group-classical = Klassik
column-group-credits = Mitwirkende
column-group-file = Datei
column-group-stats = Statistik
column-group-online = Online
column-group-custom = Eigene Tags
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Spaltenköpfe
    .description = Die sortierbare Kopfzeile über der Liste; ausgeblendet behalten die Spalten Reihenfolge und Breite
library-column-rename = Umbenennen...
library-column-rename-reset = Namen zurücksetzen
library-column-rename-name = Spaltenkopf
library-column-rename-note = Wird anstelle des eingebauten Spaltenkopfs gezeigt; leer bringt ihn zurück, ein einzelnes Leerzeichen lässt den Kopf leer
library-column-rename-window-title = rox - { $column } umbenennen
library-column-fill = Breite füllen
library-sort-on-click = Klick sortiert
    .description = Sortiert per Klick irgendwo im Spaltenkopf statt auf dem Symbol; das Umsortieren einer Spalte braucht dann Alt und Ziehen
library-group-search-results = Suchergebnisse gruppieren
    .description = Die aktuellen Gruppenköpfe während der Suche beibehalten; ausschalten, um Treffer als flache Liste zu zeigen
library-compact-plays = Kompakte Wiedergaben
    .description = Die Wiedergabespalte als kleine Zahl mit einem Strich daneben
source-icon = Quellensymbol
    .description = Das Symbol des Plugins oder Servers, von dem ein Titel kommt, hinter dem Titel zeigen. Lokale Dateien bekommen keins
library-line-height = Zeilenhöhe
    .description = Eine Kopfzeile; der Block und sein Cover wachsen mit, unabhängig von den Titelzeilen
library-text-size = Textgröße
    .description = Der Text der Kopfzeilen, unabhängig von der Zeilenhöhe, sodass das Cover allein wächst
library-flush-background = Bündiger Hintergrund
    .description = Die Kopfzeilen auf den Listenhintergrund setzen statt auf die angehobene Tönung; Songfarben färben dann beide gemeinsam
library-gap-above = Abstand oben
    .description = Vom oberen Rand des Blocks abgeschnitten; die Liste scheint durch, und die Zeilen rücken zusammen
library-gap-below = Abstand unten
    .description = Dasselbe unter dem Block, vor seinen Titeln
library-section-rows = Zeilen
library-row-height = Zeilenhöhe
    .description = Die Titelzeilen; der Text folgt, und beide skalieren mit der App-Schrift
library-row-spacing = Zeilenabstand
    .description = Zusätzliche Höhe je Zeile; Luft, ohne den Text zu vergrößern
library-stripes = Abwechselnde Hervorhebung
    .description = Jede zweite Titelzeile tönen, damit sich eine lange Liste leichter überfliegen lässt
library-row-borders = Zeilenlinien
    .description = Die Haarlinie unter jeder Titelzeile
library-art-description = Die Kachel der ausgeklappten Kopfzeilen: das Cover, das Porträt des Interpreten oder das Genre-Bild. Sie ist so hoch wie der Kopf, ihre Größe bestimmen also die Kopfzeilen auf der Seite Layout und die Zeilenhöhe
library-art-rounding = Cover-Rundung
    .description = Die Ecken des Covers abrunden
library-art-position = Cover-Position
    .description = Auf welcher Seite des Blocks die Kachel der ausgeklappten Kopfzeilen steht
library-art-margin = Cover-Abstand
    .description = Die Kachel einrücken, die so hoch ist wie die Kopfzeilen; deren Höhe stellt die Zeilenhöhe ein
library-circular-portraits = Runde Porträts
    .description = Nach Interpret gruppiert, die Kacheln auf den vollen Kreis der Wand runden statt auf den Rundungsregler
library-genre-face = Genre-Bild
    .description = Nach Genre gruppiert, was die Kachel zeigt: die Cover, die Cover in der Farbe des Genres getönt, oder eine Farbkarte unter ihrer Geometrie
library-preset-compact = Kompakt
library-preset-showcase = Schaufenster
library-preset-dj = DJ
library-preset-tagging = Tagging
library-preset-audiophile = Audiophil

## Stations panel

stations-title = Sender
stations-play = Abspielen
stations-play-count = { $count } Sender abspielen
stations-remove = Entfernen
stations-remove-count = { $count } Sender entfernen
stations-remove-title = { $count ->
    [one] 1 Sender entfernen?
   *[other] { $count } Sender entfernen?
}
stations-remove-body = { $count ->
    [one] Der Sender verlässt die Bibliothek, bis du seine URL wieder hinzufügst.
   *[other] Die Sender verlassen die Bibliothek, bis du ihre URLs wieder hinzufügst.
}
stations-find = Sender finden...
stations-manage = Sender verwalten...
stations-import = Sender importieren...
stations-import-empty = In dieser Datei stehen keine Stream-URLs
stations-not-a-stream = Sender laufen über http oder https; das ist keine Stream-URL
stations-checking = Stream wird geprüft
stations-is-hls = Das ist eine HLS-Segmentliste; rox spielt einen durchgehenden Stream
stations-is-a-playlist = Das ist eine Senderliste; lies sie mit Sender importieren ein
stations-not-audio = Diese URL antwortet mit { $kind }, nicht mit Audio
stations-added-unchecked = Ohne Prüfung hinzugefügt: der Stream hat nicht geantwortet ({ $reason })
stations-empty-title = Noch keine Sender
stations-empty = Finde einen im Verzeichnis oder pflege deine Liste in den Einstellungen.
stations-on-air = Auf Sendung
stations-clocks = Zeit in diesem Titel und auf diesem Sender
stations-homepage = Website öffnen
stations-copy-url = Stream-URL kopieren
stations-copy-url-count = { $count } Stream-URLs kopieren

## Station directory

directory-window-title = Senderverzeichnis
directory-placeholder = Sender auf radio-browser.info finden
directory-search = Im Verzeichnis suchen
directory-add = Hinzufügen
directory-add-play = Hinzufügen und abspielen
directory-added = Schon bei deinen Sendern
directory-searching = Suche auf radio-browser.info
directory-none = Auf radio-browser.info passt nichts zu "{ $text }"
directory-failed = radio-browser.info hat nicht geantwortet: { $reason }
directory-bitrate = { $kbps } kbit/s

## Album grid panel
panel-title-album-grid = Albumraster
grid-menu-scroll = Scrollen
order-key-artist = Interpret
order-key-album = Album
order-key-track-number = Titelnummer
order-key-release-date = Veröffentlichungsdatum
order-key-added = Hinzugefügt am
order-key-last-played = Zuletzt gespielt
order-key-modified = Geändert am
order-key-intake = Eingangsdatum
order-key-plays = Wiedergaben
order-key-rating = Bewertung
order-key-length = Dauer
order-key-tracks = Titel
order-key-albums = Alben
order-key-file-name = Dateiname
order-then = { $first }, dann { $second }
order-section = Sortierung
order-sort-by = Sortieren nach
    .description = Die Reihenfolge, in der dieses Panel seine Einträge zeigt; unter Kopfzeilen die Reihenfolge der Gruppen
order-sort-groups-by = Gruppen sortieren nach
order-sort-tracks-by = Titel sortieren nach
order-first-in-list = Zuerst in der Liste
order-settings = Sortiereinstellungen
order-reset = Sortierung zurücksetzen
order-turn-tip = Reihenfolge umkehren
order-pick-tip = Sortierung wählen
order-saved = Gespeicherte Sortierungen
order-as-listed = Wie aufgelistet
order-fields = Felder
order-apply-note = Auf alle anwenden unter Einstellungen > Bibliothek schreibt eine Sortierung in jedes Panel, das dasselbe auflistet wie dieses, auch in dieses. Geschrieben wird einmal, und jedes Panel behält seine eigene Sortierung.
order-kind-tracks = Titel
order-kind-albums = Alben
order-kind-artists = Interpreten
order-kind-genres = Genres
order-kind-years = Jahre
order-kind-original-years = Originaljahre
order-kind-composers = Komponisten
order-kind-release-type = Veröffentlichungstypen
order-kind-label = Labels
order-kind-media = Medien
order-kind-release-country = Erscheinungsländer
order-kind-work = Werke
order-kind-grouping = Gruppierungen
order-kind-conductor = Dirigenten
order-kind-lyricist = Texter
order-kind-arranger = Arrangeure
order-kind-remixer = Remixer
order-saved-intro = Eine hier gespeicherte Sortierung steht in jeder Sortierliste ihrer Art zur Wahl. Ein Panel, das sie übernimmt, behält eine eigene Kopie. Wird eine gespeicherte Sortierung geändert oder gelöscht, ändert sich kein Panel. Eine Sortierung von Hand liest jedes Panel, das nach ihr sortiert ist, von hier, also zeigt sich eine Änderung in allen.
order-saved-none = Keine gespeicherten Sortierungen
order-new = Neue Sortierung
order-editing = { $name } bearbeiten
order-start-from = Ausgehen von
order-unused = Nicht verwendet
order-ascending = Aufsteigend
order-descending = Absteigend
order-name = Name
order-apply-all = Auf alle anwenden
order-apply-title = „{ $order }“ auf alle anwenden?
order-apply-body = Die Sortierung wird in jedes Panel geschrieben, das diese Art von Liste hat, auch in gespeicherten Layouts. Ein Bibliothek-Panel behält für jede Art von Liste, die es zeigen kann, eine Sortierung, also übernimmt sie jedes davon. Die bisherigen Sortierungen dieser Panels für diese Art bleiben nicht erhalten.
order-apply-kind = Liste: { $kind }
order-apply-open = Panels auf dem Bildschirm: { $count }
order-apply-stored = Panels in nicht geöffneten Layouts: { $count }
order-apply-none = Kein Panel auf dem Bildschirm oder in einem Layout hat eine Liste dieser Art
order-delete-body = Das löscht die gespeicherte Sortierung und lässt jedes Panel, wie es ist.
order-delete-by-hand-body = Das löscht die Sortierung und die Namen darin. Jedes Panel, das nach ihr sortiert ist, sortiert wieder nach Namen.
order-by-hand = Von Hand
order-by-fields = Nach Feldern
order-by-hand-names = { $count ->
    [one] { $count } Name
   *[other] { $count } Namen
}
order-by-hand-intro = Sortiere ein Interpreten-Panel nach dieser Sortierung und zieh dann einen Interpreten auf einen anderen, um ihn an dessen Stelle zu setzen. Interpreten ohne Platz folgen nach Namen.
order-by-hand-hint = Zieh einen Interpreten auf einen anderen, um ihn an dessen Stelle zu setzen
order-by-hand-missing = Nicht in der Bibliothek
order-by-hand-take-out = Aus „{ $order }“ herausnehmen
order-button = Sortierschaltfläche
    .description = Die Sortierschaltfläche im Kopf des Panels anzeigen; die Sortierung gilt in beiden Fällen
grid-letter-rail = Sprungleiste
    .description = Initialen, Jahre oder Sterne am Rand der Wand, je nach Sortierung; ein Klick springt an den Anfang der Marke
grid-vertical-scroll = Vertikal scrollen
grid-horizontal-scroll = Horizontal scrollen
grid-jump-to-playing = Zum laufenden Album springen
grid-library-empty = Die Bibliothek ist leer
grid-play-albums = { $count } Alben abspielen
grid-vertical-layout = Vertikales Layout
    .description = Die Wand hoch und runter scrollen, Zeilen füllen die Breite; ausgeschaltet scrollt sie nach links und rechts, Spalten füllen die Höhe
grid-follow-description = Zum laufenden Album scrollen, sobald der Titel wechselt
grid-select-description = Das laufende Album auswählen und dorthin scrollen, sobald der Titel wechselt, damit eine Liste, die der Auswahl folgt, es zeigt. Direkt nachdem du im Raster gescrollt hast, wird nur ausgewählt
grid-resume-description = Zum laufenden Album zurückgleiten, wenn du aufhörst zu stöbern
grid-smooth-description = Zum Album gleiten statt zu springen
grid-section-dimming = Abdunkeln
grid-section-tiles = Kacheln
grid-dim-while-playing = Bei Wiedergabe abdunkeln
    .description = Jedes Cover außer dem des laufenden Albums verblassen lassen; beim Überfahren leuchtet eine Kachel wieder auf
grid-dim-amount = Stärke
    .description = Wie weit die anderen Cover verblassen; 100 % blendet sie ganz aus
grid-desaturate = Bei Wiedergabe entsättigen
    .description = Jedes Cover außer dem des laufenden Albums in Graustufen bringen; beim Überfahren kehrt die Farbe einer Kachel zurück
grid-animated = Spielt das animierte Cover des Albums unter dem Mauszeiger oder des ausgewählten Albums aus dessen Ordner, etwa cover.gif, cover.webp oder cover.mp4
grid-always = Immer
    .description = Die Cover auch dann zurücknehmen, wenn nichts läuft; nur eine überfahrene Kachel zeigt sich ganz
grid-show-titles = Titel anzeigen
    .description = Album und Interpret unter jedes Cover setzen, statt nur beim Überfahren
grid-source-icon-description = Das Symbol des Plugins oder Servers, von dem ein Album kommt, hinter dem Titel zeigen. Lokale Alben und Alben aus mehreren Quellen bekommen keins
grid-title-alignment = Titelausrichtung
    .description = Die Beschriftungen unter ihren Covern ausrichten
grid-tile-size = Kachelgröße
    .description = Die längste Kante der Cover-Kacheln; Spalten teilen die Panelbreite gleichmäßig
grid-gap = Abstand
    .description = Platz zwischen den Covern; null packt sie Kante an Kante
grid-art-rounding-description = Die Ecken jedes Covers abrunden; 100 % ist ein Kreis
grid-preset-spotlight = Rampenlicht
grid-preset-compact = Kompakt
grid-preset-browse = Stöbern
grid-preset-shelf = Regal
grid-preset-new-arrivals = Neuzugänge

## Settings: sidebar pages
settings-window-title = rox - Einstellungen
settings-page-appearance = Aussehen
settings-page-application = Anwendung
settings-page-audio = Audio
settings-page-integrations = Integrationen
settings-page-keymap = Tastenbelegung
settings-page-layout = Layout
settings-page-library = Bibliothek
settings-page-mcp = MCP
settings-page-playback = Wiedergabe
settings-page-plugins = Plugins
settings-page-providers = Anbieter
settings-page-radio = Radio
settings-page-renderers = Renderer
settings-page-shader = Shader
settings-page-storage = Speicher
settings-page-workspace = Arbeitsfläche

## Settings: appearance
settings-appearance-backdrop-all-windows = Alle Fenster
    .description = Auch die Unterfenster hinterlegen: Einstellungen, Editoren, Dialoge, herausgelöste Panels. Ausgeschaltet bleiben Hintergrund und Transparenz bei den Arbeitsflächenfenstern
settings-appearance-backdrop-strength = Hintergrundstärke
    .description = Wie stark der Cover-Hintergrund dahinter durchscheint
settings-appearance-milkdrop-beat-sensitivity = Beat-Empfindlichkeit
    .description = Wie schnell projectM etwas als Beat zählt. Ein leiser Mix braucht mehr als ein lauter
settings-appearance-milkdrop-color = Farben
    .description = Preset behält die Farben der Datei. Palette malt sie neu in Akzent und Hervorhebung des Themas, mit Song-Theming auch in den Farben des Covers. Cover malt sie neu in den Farben des laufenden Covers, mit oder ohne Song-Theming
settings-appearance-milkdrop-duration = Preset-Dauer
    .description = Wie lange ein Preset bleibt, bevor das nächste kommt
settings-appearance-milkdrop-enabled = Milkdrop-Hintergrund
    .description = Eine Milkdrop-Visualisierung hinter der ganzen App laufen lassen, solange Musik spielt
settings-appearance-milkdrop-error-title = Der Milkdrop-Hintergrund ließ sich nicht starten
settings-appearance-milkdrop-fade-duration = Blenddauer
    .description = Wie lange die Blende dauert, aus bei Pause oder Stopp und wieder ein bei Wiedergabe
settings-appearance-milkdrop-flip-horizontal = Horizontal spiegeln
    .description = Spiegelt das Visual von links nach rechts
settings-appearance-milkdrop-flip-vertical = Vertikal spiegeln
    .description = Spiegelt das Visual von oben nach unten
settings-appearance-milkdrop-fps = Maximale Bildrate
    .description = Was der Render-Thread anpeilt. 30 halbiert die Kosten fürs Zurücklesen jedes Bildes, und ein Hintergrund unter Weichzeichner braucht selten mehr
settings-appearance-milkdrop-ground = Grund
    .description = Thema legt das Bild auf den Hintergrund des Themas und druckt es auf dem hellen Thema wie Tinte. Dunkel behält den dunklen Grund des Presets, egal bei welchem Thema
settings-appearance-milkdrop-hard-cuts = Harte Schnitte
    .description = Ein lauter Beat darf direkt zum nächsten Preset schneiden
settings-appearance-milkdrop-idle = Im Leerlauf
    .description = Was das Bild tut, während die Wiedergabe pausiert oder gestoppt ist. Halten lässt das letzte Bild hinter der App stehen. Ausblenden blendet zum Cover-Hintergrund aus und bei Wiedergabe wieder ein
settings-appearance-milkdrop-locked = Preset sperren
    .description = Beim aktuellen Preset bleiben, über Titel und Neustarts hinweg
settings-appearance-milkdrop-preset = Preset
    .description = Welches Preset der Hintergrund zeigt. Geht auch ohne Wiedergabe und bleibt über einen Neustart erhalten
settings-appearance-milkdrop-rotation = Rotation
    .description = Welche Presets Weiter, Zurück und der Zeitwechsel durchlaufen
settings-appearance-milkdrop-scale = Renderskalierung
    .description = Mit welchem Anteil der Fensterauflösung die Visualisierung rendert. Weniger kostet weniger; ein so weicher Hintergrund braucht selten mehr
settings-appearance-milkdrop-strength = Stärke
    .description = Wie weit die Visualisierung über das unscharfe Cover trägt
settings-appearance-renderer-all-windows = Alle Fenster
    .description = Auch hinter herausgelösten Panels, Einstellungen und Dialogen zeichnen. Jedes Fenster startet dafür eine eigene Kopie des Renderers, und jede kostet so viel wie die erste
settings-appearance-renderer-enabled = Renderer-Hintergrund
    .description = Einen Renderer hinter der ganzen App zeichnen lassen. Solange er zu sehen ist, zeichnet das Fenster jedes Bild neu, wie beim Milkdrop-Hintergrund
settings-appearance-renderer-renderer = Renderer
    .description = Das Programm, das den Hintergrund zeichnet
settings-appearance-renderer-strength = Stärke
    .description = Wie stark das Bild des Renderers den Cover-Hintergrund überdeckt
settings-appearance-border = Rahmen
    .description = Eine Linie um die Kante jedes Panels, in der Farbe der Rolle Rahmen; eine Seite auf null zeichnet keine
settings-appearance-chrome-side = Seite der Fensterknöpfe
    .description = An welchem Ende der eigenen Titelleiste von rox die Knöpfe sitzen; wird gezeichnet, wo der Compositor das Fenster nicht dekoriert, und auf rahmenlosen Unterfenstern
settings-appearance-chrome-side-left = Links
settings-appearance-chrome-side-right = Rechts
settings-appearance-chrome-style = Stil der Fensterknöpfe
    .description = Wie die Knöpfe auf der eigenen Titelleiste von rox gezeichnet werden; wird gezeichnet, wo der Compositor das Fenster nicht dekoriert, und auf rahmenlosen Unterfenstern
settings-appearance-cjk-fonts-note = Für japanischen, chinesischen und koreanischen Text in deiner Bibliothek wird jede installierte Schrift der Reihe nach durchprobiert. Das bremst das Scrollen, und der Text erscheint in einer Ersatzschrift. Installiere die statischen Noto-Sans-CJK-Schriften: noto-fonts-cjk-sans-static unter NixOS, google-noto-sans-cjk-fonts unter Fedora, noto-fonts-cjk unter Arch, fonts-noto-cjk unter Debian.
settings-appearance-cjk-fonts-title = Keine CJK-Schrift in normaler Stärke gefunden
settings-appearance-colors-locked-note = Songfarben sind an, also bestimmt der laufende Titel diese Farben, und der Export speichert sie. Schalte sie oben aus, um sie zu bearbeiten
settings-appearance-design-mode = Entwurfsmodus
    .description = Panels im Fenster hinzufügen, verschieben und entfernen. Ausgeschaltet ist das Layout gesperrt; die Seite Layout bearbeitet es weiterhin
    .keywords = bearbeiten umbauen anordnen sperren entwurf
settings-appearance-font = Schrift
    .description = Die appweite Schriftart; Panels können sie in ihren eigenen Einstellungen überschreiben
settings-appearance-display-font = Anzeigeschrift
    .description = Die Schrift für große Überschriften und Zahlen, etwa in den Zeitleisten
    .keywords = schrift schriftart schriftbild
settings-appearance-font-size = Schriftgröße
    .description = Die Basisgröße, von der aus der Text jedes Panels skaliert; Steuerelemente und Symbole behalten ihre Größe
settings-appearance-hide-menubar = Menüleiste ausblenden
    .description = Die Menüleiste ausblenden und über dem Dock zeigen, solange Alt gehalten wird. Zweimal Alt tippen, um sie eingeblendet zu lassen
settings-appearance-library-totals = Bibliothekszahlen
    .description = Was die Menüleiste über die Bibliothek zeigt. Ein Rechtsklick auf die Zahl ändert es dort
settings-appearance-inverse-from-dark = Aus dunklem Farbschema invertieren
settings-appearance-inverse-from-light = Aus hellem Farbschema invertieren
settings-appearance-keep-theme = Farbschema halten
    .description = Das aktive Farbschema halten, auch wenn die Helligkeit eines Covers es umschlagen ließe; die Songfarben tönen die Farbe weiterhin
settings-appearance-margin = Außenabstand
    .description = Jedes Panel in seiner Zelle einrücken; ein Panel kann das in seinen eigenen Einstellungen überschreiben
settings-appearance-os-decorations = Systemdekorationen
    .description = Titelleiste und Rahmen des Systems an den Hauptfenstern; ausgeschaltet übernehmen die Fenstersteuerung und Panels mit Ziehanker
settings-appearance-window-background = Fensterhintergrund
    .description = Was hinter dem Hintergrundbild und den Flächen liegt: die Farbe des Designs, der Desktop oder der weichgezeichnete Desktop. Sichtbar wird er, soweit Flächendeckkraft und Hintergrundstärke ihn durchlassen. Matt sieht aus wie Klar, wo das System nicht weichzeichnen kann
settings-appearance-window-background-clear = Klar
settings-appearance-window-background-frosted = Matt
settings-appearance-window-background-solid = Deckend
settings-appearance-window-rounding = Fensterrundung
    .description = Die Ecken aller Fenster abrunden, deren Rahmen rox selbst zeichnet; am Bildschirmrand angedockte Ecken bleiben eckig
settings-appearance-toast-place = Position der Hinweise
    .description = Wo rox seine Meldungen in einem Fenster zeigt
settings-appearance-bare-child-windows = Rahmenlose Unterfenster
    .description = Bei ausgeschalteten Systemdekorationen verlieren auch Einstellungen, Editoren und herausgelöste Panels den Systemrahmen und zeichnen die eigene Titelleiste von rox; der Größenänderungsrand gilt dann auch für sie
settings-appearance-child-titlebar = Titelleiste der Unterfenster
    .description = Die eigene Titelleiste von rox auf rahmenlosen Unterfenstern; ausgeschaltet bleiben sie ganz ohne Rahmen, und das Kürzel „Fenster schließen“ schließt sie
settings-appearance-padding = Innenabstand
    .description = Platz innerhalb der Kante jedes Panels, im eigenen Hintergrund gehalten
settings-appearance-palette-export = Exportieren
settings-appearance-palette-import = Importieren
settings-appearance-panel-seams = Panel-Nähte
    .description = Die Haarlinie zwischen Panel-Kacheln; ausgeschaltet bleiben die Ziehgriffe unsichtbar, aber weiterhin ziehbar
settings-appearance-resize-border = Größenänderungsrand
    .description = Die Hauptfenster durch Ziehen an ihren Kanten in der Größe ändern; gilt nur bei ausgeschalteten Systemdekorationen, und ausgeschaltet bleiben Andocken und Win+Pfeil der Weg zur Größenänderung
settings-appearance-rounding = Rundung
    .description = Die Ecken jedes Panels in den Hintergrund abrunden
settings-group-album-art = Albumcover
settings-group-edges = Ränder und Abstände
settings-group-sliders = Schieberegler
settings-group-presets = Presets
settings-group-beat = Beat-Reaktion
settings-group-performance = Leistung
settings-group-look = Darstellung
settings-group-device = Gerät
settings-group-format = Format
settings-group-updates = Updates
settings-appearance-section-colors = Farben
settings-appearance-section-frame = Rahmen
settings-appearance-section-interface = Oberfläche
settings-appearance-section-window = Fenster
settings-appearance-section-milkdrop = Milkdrop-Hintergrund
settings-appearance-section-renderer = Renderer-Hintergrund
settings-appearance-section-theming = Farbgebung
settings-appearance-section-transparency = Transparenz
settings-appearance-section-typography = Typografie
settings-appearance-slider-knob = Schieberknopf
    .description = Der Griff auf jedem Schieber; aus zeigt nur die gefüllte Spur den Wert
settings-appearance-slider-rounding = Schieber-Rundung
    .description = Die Ecken von Spur und Knopf jedes Schiebers abrunden; 0 macht sie eckig
settings-appearance-song-theming = Songfarben
    .description = Die Palette tönen und Fenster mit dem Cover des laufenden Titels hinterlegen
settings-appearance-song-tint = Songtönung
    .description = Wohin die Farbe des Covers reicht, wenn Songfarben an sind: die ganze Palette, oder ein leichter Zug auf Flächen und Rahmen mit dem Akzent in der Farbe des Covers, der den Text so lässt, wie der Look ihn hat
settings-appearance-song-tint-palette = Ganze Palette
settings-appearance-song-tint-surfaces = Flächen und Akzent
settings-appearance-surface-opacity = Flächendeckkraft
    .description = Wie deckend die Flächen der App über dem Hintergrund wirken. Nebenfenster wie die Einstellungen behalten mindestens 75 %, ebenso eine ausgeblendete Menüleiste, solange sie eingeblendet ist
settings-appearance-theme = Farbschema
    .description = Die Palette, die die App zeichnet, und die, auf die der Farbeditor unten zielt; System folgt der Hell- oder Dunkel-Einstellung des Systems
settings-appearance-theme-dark = Dunkel
settings-appearance-theme-light = Hell
settings-appearance-theme-system = System
settings-appearance-ui-scale = UI-Skalierung
    .description = Wie groß alles in den Hauptfenstern gezeichnet wird, Text und Menüs eingeschlossen. Arbeitsfläche nimmt die Größe, die die Arbeitsfläche vorgibt; Einstellungen, Editoren und andere Fenster bleiben bei 100 %
settings-appearance-ui-scale-workspace = Arbeitsfläche
settings-appearance-default-ui-scale = UI-Skalierung der Arbeitsfläche
    .description = Die Größe, die diese Arbeitsfläche vorgibt. Sie wird mit der Arbeitsfläche gespeichert und exportiert und gilt, solange UI-Skalierung auf Arbeitsfläche steht
settings-appearance-workspace-icons = Arbeitsflächen-Symbole
    .description = Die Symbole zeichnen, die eine Arbeitsfläche anstelle der eingebauten mitbringt; aus behält überall die eingebauten Symbole

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Basis
palette-group-surfaces = Flächen
palette-group-tints = Tönungen
palette-group-ink = Vordergrund
palette-role-accent = Akzent
palette-role-accent-hover = Akzent (Hover)
palette-role-highlight = Hervorhebung
palette-role-border = Rahmen
palette-role-border-light = Rahmen hell
palette-role-text-bright = Heller Text
palette-role-text-on-accent = Text auf Akzent
palette-role-bg-root = Hintergrund
palette-role-bg-panel = Panel
palette-role-bg-elevated = Angehoben
palette-role-bg-header = Kopfzeile
palette-role-bg-menubar = Menüleiste
palette-role-bg-menu = Menü
palette-role-bg-control = Steuerelement
palette-role-bg-menu-hover = Menü (Hover)
palette-role-bg-control-active = Steuerelement aktiv
palette-role-bg-control-hover = Steuerelement (Hover)
palette-role-bg-input = Eingabefeld
palette-role-bg-toolbar = Werkzeugleiste
palette-role-text = Text
palette-role-text-secondary = Sekundär
palette-role-text-dim = Gedämpft
palette-role-text-muted = Abgeschwächt
palette-role-text-faint = Blass
palette-role-gridline = Gitterlinie

## Settings: application
settings-application-refresh-shipped-workspaces = Mitgelieferte Workspaces aktualisieren
    .description = Wenn rox aktualisiert wird, übernimmt ein Look aus einem mitgelieferten Workspace die neue Version von allem, was du nicht geändert hast: Layouts, Farben, Einstellungen, Shader und Dateien. Was du geändert hast, bleibt, und Fenstergrößen ändern sich nie
settings-application-check-updates = Nach Updates suchen
    .description = Einmal am Tag beim Start nach einer neueren Version von rox und von dem schauen, was aus den Add-ons installiert wurde; das Über-Fenster prüft so oder so sofort
settings-application-prerelease-updates = Release Candidates einbeziehen
    .description = Auch Release Candidates anbieten, die Vorabversionen, die vor einem Release zum Testen erscheinen; ein Candidate-Build sieht den nächsten so oder so
settings-application-download-updates = Updates herunterladen
    .description = Findet eine Prüfung eine neuere Version, wird sie im Hintergrund geladen und bereitgelegt; der nächste Start führt sie aus
settings-application-enable-ai = KI-Funktionen aktivieren
    .description = KI-Werkzeuge mit rox reden lassen: bringt MCP-Unterstützung und die ML-Modell-Downloads mit, samt ihren Seiten in der Seitenleiste.
settings-application-enable-ctl = rox ctl aktivieren
    .description = Auf rox ctl antworten, das Entwicklerwerkzeug, das ein laufendes rox aus dem Terminal steuert. Es prüft das bei jedem Befehl, also wird jeder Befehl mit der Begründung abgewiesen, solange es aus ist
settings-application-lock-panel-resize = Panelgrößen sperren
    .description = Panel-Teiler ändern ihre Größe nur bei eingeschaltetem Entwurfsmodus, damit ein Ziehen nahe einer Naht ein fertiges Layout nicht verrückt
settings-application-menu-entry = Eintrag im App-Menü
    .description = Ein Starter-Eintrag und die Dateizuordnungen für dieses AppImage, die immer auf den aktuellen Ort der Datei zeigen
settings-application-portable-copying = Daten werden kopiert
settings-application-portable-mode = Portabler Modus
    .description = Einstellungen, Bibliothek und Caches in einem Ordner rox-data neben der ausführbaren Datei halten, damit der Player mit seinen Daten umzieht. Ausschalten geht zurück zum Systemordner und lässt rox-data liegen
settings-application-portable-not-writable = Der Ordner der App ist nicht beschreibbar
settings-application-portable-restart-note = Gilt ab dem nächsten Start; dieser Lauf bleibt bei seinem aktuellen Ordner
settings-application-remain-in-tray = Im Tray bleiben
    .description = Die Musik weiterlaufen lassen, wenn das letzte Fenster schließt, mit dem Tray-Symbol (unter macOS dem Dock) als Weg zurück
settings-application-remain-in-tray-unavailable = Dieser Desktop zeigt gerade keine Tray-Symbole an, also beendet das Schließen des letzten Fensters rox
settings-application-mini-on-top = Mini-Player im Vordergrund
    .description = Das Fenster über anderen halten, solange es auf dem Mini-Layout ist. Dieselbe Anheftung, die die Anheften-Schaltfläche der Fenstersteuerung dort setzt
settings-application-track-notifications = Titelbenachrichtigungen
    .description = Eine Benachrichtigung mit Titel, Interpret und Cover anzeigen, wenn ein neuer Titel startet. Solange ein rox-Fenster den Fokus hat, erscheint keine
settings-application-track-notifications-blocked = Benachrichtigungen für rox sind in den Systemeinstellungen ausgeschaltet. Erst wenn du sie dort erlaubst, erscheinen welche
settings-application-section-ai = KI
settings-application-section-control-socket = Steuersocket
settings-application-section-data = Daten
settings-application-section-desktop = Desktop
settings-application-section-startup = Start
settings-application-section-search = Suche
settings-application-section-window = Fenster
settings-application-socket-path = Socket-Pfad
    .description = Die Maschinenschnittstelle von rox im laufenden Betrieb: JSON-RPC über einen lokalen Socket, gebunden an diesen Datenordner. Der Proxy rox-mcp bedient darüber MCP-Clients

## Settings: audio
settings-audio-broadcast-bitrate = Bitrate
    .description = Was der MP3-Encoder pro Sekunde Stream ausgibt
settings-audio-broadcast-enable = Zu Icecast streamen
    .description = Was rox spielt, als Quell-Client an einen Icecast-Server schieben, kodiert als MP3. Der Mount, die Hörer und die Seite zum Netz hin gehören alle zu Icecast; rox verbindet sich nur nach draußen, und ein unerreichbarer Server rührt die lokale Wiedergabe nie an
settings-audio-broadcast-host-placeholder = Icecast-Host
settings-audio-broadcast-login = Quell-Anmeldung
    .description = Die Quell-Zugangsdaten von Icecast, Benutzer und Passwort, die seine Konfiguration nennt
settings-audio-broadcast-mount = Mount
    .description = Der Mount, den Hörer ansteuern, und der Streamname, den er ankündigt
settings-audio-broadcast-name-placeholder = Streamname
settings-audio-broadcast-password-placeholder = Quell-Passwort
settings-audio-broadcast-server = Server
    .description = Host und Port des Icecast-Servers
settings-audio-broadcast-tls = Verschlüsselte Verbindung
    .description = Sendet die Quell-Anmeldung und den Stream über TLS. Icecast muss auf dem Port TLS annehmen, und das Zertifikat muss zum Host passen und von einer öffentlichen Zertifizierungsstelle stammen, sonst verbindet sich rox nicht. Ausgeschaltet gehen Anmeldung und Stream unverschlüsselt raus
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Überblenden
    .description = Wie lange ein Titel den folgenden überlappt. Die Blende ist für Zufall und Überspringen gedacht; die eigenen Grenzen eines Albums bleiben unberührt, solange die Zeile darunter nichts anderes sagt. Null schaltet sie aus
    .keywords = uebergang blende lueckenlos ueberblendung
settings-audio-equalizer-note = Zehn Oktavbänder über der Ausgabe. Er öffnet sich in einem eigenen Fenster, weil man ihn während der Musik bearbeitet, statt ihn einmal einzustellen
settings-audio-exclusive-mode = Exklusivmodus
    .description = Das Gerät für rox allein beanspruchen und mit der Rate der Datei fahren, wo die Hardware eine annimmt; ausgeschaltet teilt sich rox den Systemmixer mit allem anderen auf dem Desktop
settings-audio-fade-inside-albums = Innerhalb von Alben blenden
    .description = Auch Titel überlappen, die zur selben Platte gehören. Ausgeschaltet bleiben die eigenen Schnitte einer Platte genau so, wie sie gemastert wurden, und genau dort zählt lückenlose Wiedergabe am meisten
settings-audio-open-equalizer = Equalizer öffnen
settings-audio-output-buffer = Puffer
    .description = Wie viel Audio die Karte auf einmal hält. Kürzer reagiert schneller und knackt früher auf einem ausgelasteten Rechner; länger ist sicherer und träger
settings-audio-output-buffer-default = Standard (10 ms)
settings-audio-output-device = Gerät
    .description-default = Der Systemstandard folgt dem, worauf der Desktop eingestellt ist
    .description-linux = Exklusiv beansprucht eine Karte direkt vom Kernel, also listet sie Soundkarten statt der Ausgänge des Desktops. Bluetooth und andere Geräte am Soundserver haben keine Karte zum Beanspruchen und erscheinen nur bei ausgeschaltetem Exklusivmodus
    .description-other = Exklusiv nimmt das Gerät für rox allein, also kann nichts anderes auf dem Desktop hindurch klingen, bis der Modus aus ist
settings-audio-output-device-system-default = Systemstandard
settings-audio-output-experimental-badge = Experimentell
settings-audio-output-experimental-tooltip = Das Exklusiv-Backend dieser Plattform ist nach ihrer dokumentierten Audio-Schnittstelle geschrieben, lief aber nie auf echter Hardware der Entwickler. Es sollte das Gerät beanspruchen oder mit einer Begründung auf geteilt zurückfallen, niemals verstummen. Wenn es sich danebenbenimmt, schalte es aus und melde mit der Schaltfläche neben dieser Plakette, was passiert ist.
settings-audio-output-format = Format
    .description = Was rox der Karte übergibt. Eine Karte, die die Wahl nicht annimmt, fährt ihr breitestes Format, und der Status darunter zeigt, welches
settings-audio-output-format-f32 = 32-Bit-Gleitkomma
settings-audio-output-format-s16 = 16-Bit-Ganzzahl
settings-audio-output-format-s32 = 32-Bit-Ganzzahl
settings-audio-output-format-widest = So breit wie möglich
settings-audio-output-issue-tooltip = Melde, wie sich der Exklusivmodus auf diesem Rechner verhalten hat. Öffnet ein GitHub-Issue mit ausgefüllter Plattform und ausgehandeltem Stream.
settings-audio-output-mode-exclusive = Exklusiv
settings-audio-output-mode-shared = Geteilt
settings-audio-output-not-built = Für diese Plattform nicht gebaut
settings-audio-output-rate-follow = Der Datei folgen
settings-audio-output-sample-rate = Abtastrate
    .description = Folgen öffnet das Gerät bei jeder Datei mit deren eigener Rate neu, was an einer Grenze mit Ratenwechsel eine Lücke kostet; eine feste Rate zahlt das nie und tastet alles neu ab, was nicht passt
settings-audio-output-status-error-hint = Wähle ein anderes Gerät, oder schalte Exklusiv aus
settings-audio-output-status-error-title = Keine Ausgabe
settings-audio-output-status-idle-hint = Starte einen Titel, um zu sehen, welches Format das Gerät angenommen hat
settings-audio-output-status-idle-title = Nichts läuft
settings-audio-replaygain-level-by = Pegeln nach
    .description = Jeden Titel mit der Lautheit spielen, die seine ReplayGain-Tags gemessen haben, damit ein Zufallslauf nicht mehr zwischen Masterings springt. Titel pegelt jede Datei für sich; Album nimmt die Verstärkung der Platte über alle ihre Titel, was die leisen und lauten Stellen eines Albums dort lässt, wo sie hingelegt wurden
    .keywords = lautstaerke normalisierung pegel angleichen
settings-audio-replaygain-measure-missing-button = Fehlende messen
settings-audio-replaygain-measure-new = Neue Dateien messen
    .description = Misst jede Datei, die die Ordnerüberwachung hinzufügt, sobald der Abgleich zur Ruhe gekommen ist, und speichert die Verstärkungen dort, wohin Gemessene Verstärkungen speichern zeigt. Beim Einschalten wird angeboten, zuerst die noch fehlenden Dateien zu messen. Danach sieht es nur Neuzugänge
settings-audio-replaygain-measuring-progress = Messe { $done } von { $total }
settings-audio-replaygain-measuring-start = Messung: ermittle, was fehlt
settings-audio-replaygain-mode-album = Album
settings-audio-replaygain-mode-off = Aus
settings-audio-replaygain-mode-track = Titel
settings-audio-replaygain-preamp = Vorverstärkung
    .description = Wird zu jeder getaggten Verstärkung addiert. Die Referenz von ReplayGain liegt unter dem, worauf moderne Platten geschnitten werden, also spielt eine gepegelte Bibliothek leiser als dieselbe Bibliothek roh; hier kommt das zurück. Eine Anhebung übersteuert nie: der getaggte Spitzenwert deckelt sie
settings-audio-replaygain-save = Gemessene Verstärkungen speichern
    .description = Wohin der Messdurchgang seine Zahlen legt. Die Bibliotheksdatenbank lässt deine Dateien unberührt; Tags legen dieselben Werte dorthin, wo jeder andere Player sie liest, um den Preis, die Audiodateien neu zu schreiben
settings-audio-replaygain-status-measured = Alle { $total } eingelesenen Titel haben eine Verstärkung zum Pegeln, { $measured } davon von rox gemessen
settings-audio-replaygain-status-tagged = Alle { $total } eingelesenen Titel haben ReplayGain-Tags
settings-audio-replaygain-untagged = Ungetaggte Dateien
    .description = Mit welcher Verstärkung eine Datei ohne ReplayGain-Tags spielt. Nichts hat sie gemessen, das hier ist also nur eine Schätzung. Lass sie auf null, und ungetaggte Titel spielen wie eh und je
settings-audio-replaygain-status-none = Keiner der { $total } gescannten Titel hat ein ReplayGain zum Angleichen. Fehlende messen analysiert sie und speichert die Werte
settings-audio-replaygain-status-partial = { $covered } von { $total } gescannten Titeln haben einen Gain zum Angleichen, { $measured } davon von rox gemessen. Die übrigen { $missing } spielen mit der Einstellung für Titel ohne Tag
settings-audio-section-broadcast = Übertragung
settings-audio-section-equalizer = Equalizer
settings-audio-section-output = Ausgabe
settings-audio-section-listening = Hören
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Transport
    .description = Starten und stoppen, ohne diese Seite zu verlassen, denn ihre Einstellungen werden nach Gehör beurteilt
settings-audio-volume-boost = Lautstärke-Boost
    .description = Lässt die Lautstärke über 100 % gehen, bis 200 %. Über 100 % können laute Titel verzerren, weil nichts den Pegel zurückhält

## Settings: integrations
settings-integrations-discord-enable = Rich Presence aktivieren
    .description = rox-Aktivität auf Discord zeigen, während Musik läuft
settings-integrations-discord-art-intro = Discord kann keine Bilder von diesem Computer zeigen, deshalb wird das Cover der Karte online anhand der Tags gesucht, über die Dienste unter Anbieter, Cover. Es kann vom Bild in rox abweichen. Ohne passenden Treffer, oder wenn alle Dienste aus sind, zeigt die Karte das rox-Symbol
settings-integrations-discord-first-line = Erste Zeile
    .description = Die erste Zeile der Karte, unter rox, und was die Mitgliederliste standardmäßig wiederholt
settings-integrations-discord-hover-line = Cover-Tooltip
    .description = Der Text hinter dem Cover, beim Darüberfahren. Leer heißt kein Tooltip
settings-integrations-discord-line-off = Leer, die Karte lässt diese Zeile weg
settings-integrations-discord-line-preview = Vorschau: { $line }
settings-integrations-discord-second-line = Zweite Zeile
    .description = Die zweite Zeile der Karte. Leer lassen, dann fällt sie von der Karte weg
settings-integrations-discord-show-lastfm = Last.fm-Schaltfläche zeigen
    .description = Eine klickbare Schaltfläche 'Auf Last.fm ansehen' im Discord-Status mitgeben
settings-integrations-discord-show-youtube = YouTube-Schaltfläche zeigen
    .description = Eine klickbare Schaltfläche 'Auf YouTube suchen' im Discord-Status mitgeben
settings-integrations-discord-status-line = Statuszeile
    .description = Was Discord neben deinem Namen in der Mitgliederliste zeigt
settings-integrations-discord-status-line-app = App-Name
settings-integrations-discord-status-line-first = Erste Zeile
settings-integrations-discord-status-line-second = Zweite Zeile
settings-integrations-ffmpeg-binary = FFmpeg-Binärdatei
    .description = Welches ffmpeg die Umwandlungen übernimmt; leer lassen für einen Build im Datenordner von rox, dann Programmordner, PATH und das von rox heruntergeladene
settings-integrations-ffmpeg-downloaded = Von rox heruntergeladen, { $size } auf der Festplatte
settings-integrations-ffmpeg-fail-note = Zum Umwandeln von Dateien und Abspielen von Video-Covern wird ein lauffähiges ffmpeg benötigt
settings-integrations-ffmpeg-fail-title = Dieses ffmpeg lief nicht
settings-integrations-ffmpeg-missing-note = Zum Umwandeln von Dateien und Abspielen von Video-Covern wird es benötigt. Installiere ffmpeg, zeige mit dem Pfad auf eine Binärdatei oder richte es hier ein.
settings-integrations-ffmpeg-missing-note-flatpak = Zum Umwandeln von Dateien und Abspielen von Video-Covern wird es benötigt. Richte es hier ein oder lege einen statischen ffmpeg-Build im Datenordner von rox ab; ein auf dem System installiertes läuft in der Sandbox nicht.
settings-integrations-ffmpeg-missing-title = Kein lauffähiges ffmpeg gefunden
settings-integrations-ffmpeg-ok-note = ffmpeg läuft. Umwandeln steht bereit.
settings-integrations-ffmpeg-reveal = Datenordner zeigen
settings-integrations-ffmpeg-test = Testen
settings-integrations-lastfm-api-key-row = API-Schlüssel
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } Herz
   *[other] { $n } Herzen
}
settings-integrations-lastfm-import-loved = Geliebte Titel importieren
settings-integrations-lastfm-import-plays = Wiedergabezahlen importieren
    .description = Wiedergabezahlen und Hörverlauf aus Last.fm-Scrobbles nacherfassen
settings-integrations-lastfm-import-plays-button = Wiedergaben importieren
settings-integrations-lastfm-intro-builtin = Verbinde dein Last.fm-Konto: autorisiere rox im Browser, und gespielte Titel scrobbeln dorthin
settings-integrations-lastfm-intro-custom = Dieser Build bringt keine API-Identität mit, also braucht Scrobbeln dein eigenes API-Konto (Last.fm/api/account/create); füge Schlüssel und Shared Secret ein, dann verbinde
settings-integrations-lastfm-key-placeholder = API-Schlüssel
settings-integrations-lastfm-love-failed = Der letzte Versuch ist fehlgeschlagen: { $error }
settings-integrations-lastfm-love-pending = { $hearts } noch zu senden
settings-integrations-lastfm-love-pending-failed = { $hearts } noch zu senden, letzter Versuch: { $error }
settings-integrations-lastfm-secret-placeholder = Shared Secret
settings-integrations-lastfm-secret-row = Shared Secret
settings-integrations-lastfm-status-elsewhere = Auf einer anderen rox-Installation verbunden; jede autorisiert unter ihrer eigenen API-Identität, verbinde also auch diese
settings-integrations-librefm-intro = Verbinde dein Libre.fm-Konto: autorisiere rox im Browser, und gespielte Titel scrobbeln dorthin, sobald sie die Schwelle überschreiten
settings-integrations-listenbrainz-api-url = API-URL
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Token holen
settings-integrations-listenbrainz-intro = Füge das Benutzer-Token von listenbrainz.org/settings ein. Listens gehen raus, sobald ein Titel die Scrobble-Schwelle überschreitet.
settings-integrations-listenbrainz-token-placeholder = Token
settings-integrations-listenbrainz-token-row = Benutzer-Token
settings-integrations-love-favourites = Favoriten lieben
    .description = Herzen als geliebte Titel zu Last.fm spiegeln; ein zurückgenommenes Herz nimmt es auch dort zurück
settings-integrations-scrobble-connect = Verbinden
settings-integrations-scrobble-disconnect = Trennen
settings-integrations-scrobble-finish-connecting = Verbindung abschließen
settings-integrations-scrobble-failed-session = die Anmeldung ließ sich nicht bestätigen: { $reason }
settings-integrations-scrobble-failed-token = kein Anmelde-Token erhalten: { $reason }
settings-integrations-scrobble-reply-missing = in der Antwort fehlte { $field }
settings-integrations-scrobble-reconnect = Neu verbinden
settings-integrations-scrobble-status-checking = Token wird geprüft
settings-integrations-scrobble-status-confirming = Bestätige...
settings-integrations-scrobble-status-connected = Verbunden als { $username }
settings-integrations-scrobble-status-failed = Verbindung fehlgeschlagen: { $error }
settings-integrations-scrobble-status-invalid = { $service } hat dieses Token abgelehnt
settings-integrations-scrobble-status-not-connected = Nicht verbunden
settings-integrations-scrobble-status-rejected = { $service } hat die Sitzung abgelehnt, und sie wurde verworfen. Verbinde erneut, um weiter zu scrobbeln
settings-integrations-scrobble-status-requesting = Fordere ein Token an...
settings-integrations-scrobble-status-waiting = Autorisiere rox im Browser, dann schließe die Verbindung ab
settings-integrations-scrobble-threshold = Scrobble-Schwelle
    .description = Wie viel von einem Titel laufen muss, bevor er scrobbelt, an jeden verbundenen Dienst; die Suchleiste und die Wellenform können die Schwelle markieren
settings-integrations-scrobble-tracks = Titel scrobbeln
    .description = Gespielte Titel an jeden verbundenen Dienst senden, sobald sie die Schwelle überschreiten
settings-integrations-scrobble-working = Arbeite...
settings-integrations-section-conversion = Umwandlung
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Scrobbeln
settings-integrations-subsonic-connect = Verbinden
settings-integrations-subsonic-credentials = Anmeldung
    .description = Das Konto auf dem Server; das Passwort liegt in accounts.json, nie in settings.json
settings-integrations-subsonic-name = Name
    .description = Wie rox diesen Server nennt; solange das leer ist, steht die Adresse dafür
settings-integrations-subsonic-name-placeholder = Zuhause
settings-integrations-subsonic-new = Neuer Server
settings-integrations-subsonic-password-placeholder = Passwort
settings-integrations-subsonic-remove = Server entfernen
    .description = Die Anmeldung für diesen Server vergessen und seine Titel aus der Bibliothek löschen; ausgeschaltet bleiben sie, nur versteckt
settings-integrations-subsonic-server = Server
    .description = Die Adresse des Servers mit http:// oder https://, ohne /rest am Ende
settings-integrations-subsonic-status-failed = Server nicht erreichbar: { $error }
settings-integrations-subsonic-status-ok = Verbunden mit { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } Titel, zuletzt abgeglichen am { $date }
   *[other] { $n } Titel, zuletzt abgeglichen am { $date }
}
settings-integrations-subsonic-sync-failed = Abgleich fehlgeschlagen: { $error }
settings-integrations-subsonic-sync-never = Noch nie abgeglichen
settings-integrations-subsonic-sync-now = Jetzt abgleichen
    .description = Den Server fragen, was er hat, und die Bibliothek daran angleichen; Titel, die er nicht mehr führt, fallen raus
settings-integrations-subsonic-syncing = Album { $done } von { $total } wird abgeglichen
settings-integrations-subsonic-url-placeholder = https://musik.example.com
settings-integrations-subsonic-use = Diesen Server nutzen
    .description = Seine Bibliothek lesen und daraus abspielen; ausgeschaltet bleiben seine Titel in der Bibliothek, nur versteckt
settings-integrations-subsonic-user-placeholder = Benutzername
settings-integrations-subsonic-report-plays = Wiedergaben melden
    .description = Dem Server sagen, was gerade läuft, und dort eine Wiedergabe zählen, sobald ein Titel die Scrobble-Schwelle überschreitet; nur solange Titel scrobbeln an ist
settings-integrations-subsonic-sync-at-launch = Beim Start abgleichen
    .description = Die Bibliothek bei jedem Start von rox mit diesem Server abgleichen; aus gleicht nur noch Jetzt abgleichen ab

## Settings: keymap
settings-keymap-clash = { $chord } ist auch { $other }; nur eines von beiden löst aus
settings-keymap-drag-cancel = Ziehen abbrechen
    .description = Das Panel bleibt, wo es war, und nichts wird verschoben
settings-keymap-drag-panel = Panel verschieben
    .description = Bei eingeschaltetem Entwurfsmodus irgendwo in ein Panel drücken und es an eine neue Stelle ziehen
settings-keymap-drag-tab = Reiter verschieben
    .description = Ein Panel bei eingeschaltetem Entwurfsmodus an seinem Reiter ziehen
settings-keymap-global = Taste festlegen, die auch in anderen Apps funktioniert
settings-keymap-global-recording = Drücke eine Kombination oder eine F-Taste
settings-keymap-global-refused = { $chord } ist nicht verfügbar. Vielleicht nutzt es eine andere App.
settings-keymap-global-unavailable = Dieser Desktop bietet Apps keine globalen Tastenkürzel
settings-keymap-not-bound = Nicht belegt
settings-keymap-recording = Drücke die Tasten
settings-keymap-recording-held = Halte Modifikatortasten oder drücke ein Tastenkürzel
settings-keymap-restore = Wiederherstellen
settings-keymap-restore-all = Alle Kürzel wiederherstellen
    .description = Jeden Befehl auf die Tasten zurücksetzen, mit denen er ausgeliefert wird, auch die, für die dieser Build keine Zeile mehr hat
settings-keymap-section-defaults = Standards
settings-keymap-section-dragging = Panels ziehen
settings-keymap-undo = Rückgängig
settings-keymap-undo-last = Letztes Zurücksetzen rückgängig machen
    .description = Die Kürzel zurückholen, die das letzte Zurücksetzen verworfen hat, Zeile oder alle

## Settings: library
settings-library-acoustic-all-described = Alle { $total } eingelesenen Titel sind von { $label } beschrieben
settings-library-acoustic-auto = Neue Dateien beschreiben
    .description = Beschreibt jede Datei, die die Ordnerüberwachung hinzufügt, sobald der Abgleich zur Ruhe gekommen ist. Ausgeschaltet warten neue Dateien auf Fehlende analysieren. Beim Einschalten wird angeboten, zuerst die noch fehlenden Dateien zu analysieren. Danach sieht es nur Neuzugänge
settings-library-acoustic-enable = Beschreiben, wie Titel klingen
    .description = Ermitteln, wie jeder Titel klingt, damit die Bibliothek Musik finden kann, die dem Laufenden ähnelt. Alles läuft auf diesem Rechner, und eine große Bibliothek zu beschreiben dauert eine Weile
    .keywords = aehnlich klang beschreiben analyse
settings-library-acoustic-extractor = Extraktor
settings-library-acoustic-extractor-model = Modell
settings-library-acoustic-fallback = Analyse
settings-library-acoustic-partial = { $label } beschreibt { $done } von { $total } eingelesenen Titeln. Fehlende analysieren arbeitet den Rest ab
settings-library-acoustic-progress = { $running } ist bei { $done } von { $total }
settings-library-acoustic-progress-start = { $running }: ermittelt, was fehlt
settings-library-acoustic-save = Beschreibungen speichern
    .description = Wohin die Beschreibungen kommen. Die Datenbank allein lässt deine Dateien unberührt. Tags schreiben zusätzlich eine Kopie in jede Datei, die einen Neuaufbau der Bibliothek oder einen Umzug auf einen anderen Rechner übersteht, um den Preis, die Audiodateien neu zu schreiben. Tags gehen für MP3, FLAC, Opus, WavPack, Monkey's Audio und Musepack; andere Formate behalten die Kopie in der Datenbank
settings-library-add-folder = Ordner...
settings-library-add-subsonic = Subsonic-Server...
settings-library-col-source = Quelle
settings-library-duplicates = Duplikate...
settings-library-embed-button = Gespeicherte Metadaten einbetten...
settings-library-exclude-col = Ausgeschlossen
settings-library-exclude-intro = Dateien und Ordner, die die Bibliothek in allen Quellen oben auslässt. Ein Name wie *.tmp passt überall, ein Pfad wie Live/** beginnt ganz oben in jedem Ordner. Groß- und Kleinschreibung spielt keine Rolle, und ein passender Ordner wird ganz übersprungen. Die Dateien selbst bleiben in Ruhe
settings-library-exclude-invalid = Dieses Muster lässt sich nicht lesen: { $reason }
settings-library-exclude-none = Nichts ausgeschlossen
settings-library-exclude-nudge = Muster geändert: die Überwachung folgt sofort. Titel, die schon in der Bibliothek sind, bleiben, bis du oben in der Kopfzeile Quellen auf Neu einlesen drückst
settings-library-exclude-placeholder = *.tmp oder Live/**
settings-library-folder-col-albums = Alben
settings-library-folder-col-size = Größe
settings-library-folder-col-tracks = Titel
settings-library-folders-intro = Ordner und Server, aus denen die Bibliothek liest; eine Quelle zu entfernen wirft ihre Titel aus dem Katalog, die Dateien eines Ordners bleiben in Ruhe
settings-library-genre-separator-nudge = Trennzeichen geändert: das Stöbern folgt sofort. Genrelisten aus früheren Scans behalten ihre alte Form, bis du oben in der Kopfzeile Quellen auf Neu einlesen drückst
settings-library-intake-again = Eingangsdatum neu setzen...
settings-library-intake-created = Erstellungsdatum der Datei
    .description = Wann die Datei auf diesem Laufwerk erstellt wurde. Beim Kopieren entsteht eine neue Datei, eine kopierte Bibliothek bekommt also das Datum der Kopie. Manche Laufwerke speichern dieses Datum nicht
settings-library-intake-created-note = Beim Kopieren entsteht eine neue Datei, eine kopierte Bibliothek bekommt als Erstellungsdatum also das Datum der Kopie. Manche Laufwerke speichern dieses Datum nicht.
settings-library-intake-first = Erstes verfügbares
settings-library-intake-modified = Geändert am
    .description = Wann die Datei zuletzt geändert wurde
settings-library-intake-oldest = Ältestes
settings-library-intake-order = Nimmt das erste davon, das ein Datum hat
settings-library-intake-rule = Eingangsdatum bestimmen
    .description = Jeder neue Titel bekommt ein Datum, und wer die Datei später bewertet oder taggt, ändert es nicht. Daten vor 1970 oder in der Zukunft werden übersprungen. Eine Änderung hier gilt für Titel, die ab jetzt dazukommen
settings-library-intake-scanned = Erfasst am
    .description = Wann rox den Titel zum ersten Mal gesehen hat
settings-library-merge-case = Schreibweisen zusammenführen
    .description = Rock und rock zählen als ein Genre, ein Interpret oder ein Album, gezeigt in der Schreibweise der meisten Titel. Dateien behalten ihre Tags, wie sie geschrieben sind
settings-library-nameless-last = Unbekannte Interpreten und Alben ans Ende sortieren
    .description = In der Sortierung nach Namen stehen Titel ohne Album-Interpret hinter allen benannten und Titel ohne Album hinter den Alben ihres Interpreten. Fehlt Genre, Komponist oder Jahr, gilt dasselbe. Ausgeschaltet stehen sie vorne
settings-library-no-sources = Noch keine Quellen
settings-library-portal-hint = Ersetze /path/to durch den Ort, an dem der Ordner wirklich liegt.
settings-library-portal-note = Das funktioniert, ist für eine Bibliothek aber langsam, und rox kann den Ordner nicht auf Änderungen überwachen. Gib rox den echten Ort des Ordners frei, dann entferne ihn und füge ihn erneut hinzu:
settings-library-portal-title = rox erreicht diesen Ordner über das Dateiportal
settings-library-repair-tags = Tags reparieren...
settings-library-section-names = Namen und Tags
settings-library-section-sources = Quellen
settings-library-section-stored-metadata = Gespeicherte Metadaten
settings-library-section-tempo = Tempoanalyse
settings-library-source-off = Aus
settings-library-source-on = An
settings-library-source-synced = Abgeglichen am { $date }
settings-library-split-genres = Genres an Kommas und Schrägstrichen trennen
    .description = "Dubstep, Trap" und "Drum & Bass / Neurofunk" zählen je als zwei Genres. Semikolons trennen immer. Ausgeschaltet bleibt ein Name mit Schrägstrich ganz, für Tags, in denen er ein Genre meint. Dateien behalten ihre Tags, wie sie geschrieben sind
settings-library-subsonic-add-note = Funktioniert mit jedem Server, der die Subsonic-API spricht
settings-library-subsonic-add-title = Subsonic-Server hinzufügen
settings-library-tempo-auto = Neue Dateien zählen
    .description = Zählt die Beats jeder Datei, die die Ordnerüberwachung hinzufügt, sobald der Abgleich zur Ruhe gekommen ist. Ausgeschaltet warten neue Dateien auf Fehlende analysieren. Beim Einschalten wird angeboten, zuerst die noch fehlenden Dateien zu zählen. Danach sieht es nur Neuzugänge
settings-library-tempo-embed = In Dateien schreiben...
settings-library-tempo-enable = Ermitteln, wie schnell Titel laufen
    .description = Die Beats in Titeln zählen, deren Tags es nicht sagen, damit die Bibliothek nach Tempo zeigen und sortieren kann. Alles läuft auf diesem Rechner, die Zahlen gehen in die Bibliotheksdatenbank, und deine Dateien bleiben unberührt
settings-library-tempo-progress = Zähle { $done } von { $total }
settings-library-tempo-progress-start = Ermittle, was fehlt
settings-library-tempo-refused = { $count ->
    [one] . Bei 1 Titel konnte rox keinen Beat zählen, „Fehlende analysieren“ lässt ihn liegen
   *[other] . Bei { $count } Titeln konnte rox keinen Beat zählen, „Fehlende analysieren“ lässt sie liegen
}
settings-library-tempo-retry = Abgelehnte erneut versuchen
settings-library-tempo-status-measured = Alle { $total } eingelesenen Titel haben ein Tempo, { $measured } davon von rox ermittelt
settings-library-tempo-status-measured-some = { $covered } von { $total } eingelesenen Titeln haben ein Tempo, { $measured } davon von rox ermittelt
settings-library-tempo-status-none = { $total ->
    [one] Der eine eingelesene Titel sagt nicht, wie schnell er läuft. „Fehlende analysieren“ ermittelt es
   *[other] Keiner der { $total } eingelesenen Titel sagt, wie schnell er läuft. „Fehlende analysieren“ ermittelt es
}
settings-library-tempo-status-partial = { $covered } von { $total } eingelesenen Titeln haben ein Tempo, { $measured } davon von rox ermittelt. „Fehlende analysieren“ arbeitet die übrigen { $missing } ab
settings-library-tempo-status-tagged = Alle { $total } eingelesenen Titel haben ein Tempo-Tag
settings-library-tempo-status-tagged-some = { $covered } von { $total } eingelesenen Titeln haben ein Tempo-Tag
settings-library-unreachable-tip = rox erreicht diesen Ordner nicht. Seine Titel bleiben in der Bibliothek, spielen aber erst wieder, wenn er zurück ist.
settings-library-watch-folders = Ordner überwachen
    .description = Hinzugefügte, geänderte und gelöschte Dateien laufend in die Bibliothek übernehmen, ohne manuelles Neu-Einlesen
settings-library-write-stored = Gespeichertes in die Dateien schreiben
    .description = Die Speichereinstellungen gelten ab dem nächsten Schreiben, also liegt alles, was vor einer Umstellung auf Tags gespeichert wurde, nur in rox. Das hier schreibt die Songtexte, Verstärkungen, Beschreibungen und Tempi, die rox hat, in die Dateien, wo andere Player sie lesen können. Nichts wird neu berechnet
settings-show-readings = Lesungen anzeigen
    .description = Setzt die romanisierte Lesung hinter einen Namen in einer Schrift, die dieses Alphabet nicht aussprechen kann: 秋ノ風 (Aki no kaze). Die Lesung ist der Sortiername des Namens, also zeigt ein Name ohne einen oder ein lateinischer Name keine
settings-track-leading-zero = Führende Null bei Titelnummern
    .description = Zeigt 01, wo das Tag 1 sagt, überall, wo eine Titelnummer steht

## Settings: MCP
settings-mcp-client-config = Client-Konfiguration
    .description = In die Serverliste eines MCP-Clients einfügen (Claude Code, Claude Desktop oder ein beliebiger anderer), damit er rox nach der Bibliothek, dem Laufenden und dem Transport fragen kann. rox muss laufen; die Werkzeuge laufen über seinen Steuersocket
settings-mcp-enable = MCP-Server aktivieren
    .description = Auf Werkzeugaufrufe verbundener MCP-Clients antworten. Der Proxy prüft das bei jedem Aufruf, also werden Clients mit der Begründung abgewiesen, solange es aus ist; die Konfiguration darunter lässt sich so oder so einrichten
settings-mcp-plugins = MCP-Clients Plugins nutzen lassen
    .description = Verbundenen Clients erlauben, Plugins zu durchsuchen und die Aktionen auszuführen, die sie anbieten. Was ein Plugin antwortet, erreicht das Modell unverändert, und eine Aktion wirkt auf den Dienst des Plugins wie eine aus dem Menü gewählte. Jede Aktion eines Clients zeigt eine Meldung

## Settings: ML models
settings-mlmodels-checking = Prüfe...
settings-mlmodels-choose-file = Datei wählen
settings-mlmodels-custom-description-empty = Zeige rox einen eigenen PANNs-CNN10-Checkpoint, als safetensors. Er wird an Ort und Stelle gelesen und nach seinem Hash benannt, also beschreibt ein zweiter Checkpoint die Bibliothek getrennt, statt die Koordinaten des ersten wiederzuverwenden
settings-mlmodels-download-failed = { $label } konnte nicht heruntergeladen werden: { $reason }
settings-mlmodels-downloading = Lade { $label } herunter: { $done } von { $total }
settings-mlmodels-stopping = Stoppe den Download von { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = Das Wörterbuch konnte nicht heruntergeladen werden: { $reason }
settings-dictionary-downloading = Lade das Wörterbuch herunter: { $done } von { $total }
settings-dictionary-heading = Romanisierung
settings-dictionary-stopping = Stoppe den Download des Wörterbuchs
settings-mlmodels-fallback-model = Modell
settings-mlmodels-fallback-the-model = Das Modell
settings-mlmodels-kind-custom = Eigen
settings-mlmodels-kind-recommended = Empfohlen
settings-mlmodels-pass-stopped = Der letzte Durchgang hat gestoppt: { $reason }
settings-mlmodels-weights-file = Gewichtsdatei

## Settings: playback
settings-playback-continuation-continue = Fortsetzen
    .description = Die Liste weiterspielen, aus der du gestartet hast, dann den Rest der Bibliothek dahinter. Spiel ein Album aus der Mitte einer Ansicht, und die Ansicht läuft weiter
settings-playback-continuation-off = Aus
    .description = Nichts füllt die Warteschlange nach; die Wiedergabe endet an ihrem Ende
settings-playback-continuation-weighted = Gewichtet
    .description = Aus der ganzen Bibliothek ziehen, nie Gespieltes zuerst und kürzlich Gehörtes zuletzt
settings-playback-keep-groupings = Gruppierungen zusammenhalten
    .description = Titel eines Albums mit derselben Gruppierung laufen nacheinander in Albumreihenfolge, wenn die Wiedergabereihenfolge auf Zufällig oder Ähnlich steht. Für eine Gruppe wählst du die Titel aus, bearbeitest ihre Tags und gibst ihnen dieselbe Gruppierung
settings-playback-grouping-adds = Teil einer Gruppierung hinzufügen
    .description = Eine Gruppierung sind die Titel eines Albums mit demselben Gruppierungs-Tag. Hier legst du fest, was dazukommt, wenn du einige davon zur Warteschlange oder zu einer Playlist hinzufügst und den Rest weglässt. Beim Abspielen eines Titels kommen nie andere dazu
settings-playback-keep-playing = Weiterspielen
    .description = Was läuft, wenn die Warteschlange leer ist. Was es wählt, landet wie alles andere in der Zeitleiste, wo du es sehen und entfernen kannst. Steht die Wiedergabereihenfolge auf Ähnlich, findet es weiter Titel, die wie der klingen, mit dem du angefangen hast, egal was hier gewählt ist
    .keywords = weiterspielen nachfuellen automatisch warteschlange
settings-playback-resume-long = Lange Titel fortsetzen
    .description = Setzt einen langen Titel dort fort, wo du aufgehört hast: einen Mix, einen Podcast, ein Hörbuch. Ein zu Ende gespielter Titel beginnt beim nächsten Mal von vorn, ebenso einer, den du an den Anfang zurücksetzt
settings-playback-resume-minutes = Lang heißt mindestens
    .description = Kürzere Titel beginnen immer von vorn
settings-playback-live-buffer = Live-Puffer
    .description = Wie weit ein Sender zurückgespult werden kann. Die Verbindung bleibt bei einer Pause bestehen und füllt den Puffer weiter, also läuft es beim Weiterspielen dort weiter, wo du aufgehört hast, statt am Live-Punkt. Zwölf Stunden sind praktisch unendlich: was du an einem Stück laufen lässt, kommt nie darüber hinaus.
settings-playback-live-buffer-memory = Etwa { $low } bei 128 kbps, { $high } bei 320 kbps.
settings-playback-live-buffer-playing = Laufender Sender: etwa { $size }.
settings-playback-live-buffer-cap = Der Puffer endet bei { $cap }, egal wie lang er eingestellt ist: ein Zehntel des Arbeitsspeichers dieses Rechners.
settings-playback-read-ahead = Titel in den Speicher laden
    .description = Liest jeden Titel beim Start in den Speicher und den nächsten, bevor er dran ist, damit ein langsamer Ordner oder ein Netzwerkordner die Wiedergabe nicht unterbrechen kann. Braucht etwa so viel Speicher wie zwei Titel.
settings-playback-read-ahead-network = Bei Netzwerkordnern
settings-playback-read-ahead-always = Immer
settings-playback-read-ahead-never = Nie
settings-playback-capture-album = Aufnahme-Album
    .description = Was im Album-Tag eines gespeicherten Songs steht. Leer schreibt keins, damit Sendernamen aus deinen Albumansichten bleiben. %station% trägt den Sender ein, und ein Wort wie Radio oder Singles legt die Songs in ein eigenes Regal. Sender und Stream-URL stehen immer im Kommentar.
settings-playback-capture-buffer-title = Der Live-Puffer ist kürzer als die meisten Songs
settings-playback-capture-buffer-note = Er steht auf { $buffer }, und ein Song wird nur gespeichert, wenn er am Ende noch ganz im Puffer liegt. { $default } deckt fast alles ab, was ein Sender spielt.
settings-playback-capture-album-placeholder = Leer lassen
settings-playback-capture-choose = Ordner wählen...
settings-playback-capture-enable = Songs aus Streaming-Quellen speichern
    .description = Schreibt jeden von Anfang bis Ende gespielten Song eines Streams unverändert in den Aufnahmeordner, getaggt mit dem Sender, mit dem Cover daneben, sofern eines gefunden wird
settings-playback-capture-caveat = Die Songgrenzen stammen aus den Titelmeldungen des Senders, und die liegen ein paar Sekunden neben dem Ton, also kann eine Aufnahme das Ende des vorherigen Songs enthalten. Ein Song, der länger als der Live-Puffer ist, wird nie gespeichert, ein Podcast oder ein Mix bleibt also auf Sendung.
settings-playback-capture-folder = Aufnahmeordner
settings-playback-capture-library = Zur Bibliothek hinzufügen
    .description = Macht den Aufnahmeordner zu einer Quelle der Bibliothek, damit gespeicherte Songs beim Rest auftauchen. Aus entfernt sie aus der Bibliothek, nicht von der Festplatte.
settings-playback-capture-library-held = Schon über { $source } in der Bibliothek
settings-playback-capture-pattern = Benennung der Aufnahmen
    .description = Wie ein gespeicherter Titel im Aufnahmeordner heißt. Ein / erzeugt einen Ordner, deshalb legt die Voreinstellung einen Radioabend nach Sender ab statt alles flach zu sammeln. Die Dateiendung kommt vom Stream.
settings-playback-capture-pattern-date = %date% ist der Tag, an dem der Titel gespeichert wurde, als 2026-09-18.
settings-playback-capture-pattern-preview = Vorschau: { $name }
settings-playback-capture-pattern-station = %station% ist der Name des Senders, und %album% bedeutet dasselbe.
settings-playback-capture-pattern-source = %source% ist die Art der Quelle, aus der der Stream stammt, sodass eine neue Quellenart in einem eigenen Ordner landet.
settings-playback-section-capture = Aufnahme
settings-playback-play-order = Wiedergabereihenfolge
    .description = Wie die bereits eingereihten Titel angeordnet werden, solange Zufall an ist. Die Zufallstaste im Transport schaltet ihn ein und aus; das hier ist, was er dann tut. Titel, die du selbst einreihst, bleiben vorn, in deiner Reihenfolge
settings-playback-rating-scale = Bewertungsskala
    .description = Sterne für schnelle Klicks, halbe Sterne für einen Schritt dazwischen, 0-10 in halben Schritten für feinere Rezensionsnoten
settings-playback-rating-scale-half-stars = Halbe Sterne
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Sterne
settings-playback-restore-last-session = Letzte Sitzung wiederherstellen
    .description = Mit der Warteschlange starten, wie du sie verlassen hast, pausiert auf dem Titel, der lief, und an der Stelle, wo er stand. Eingereihte Titel außerhalb deiner Bibliotheksordner lassen sich nicht wiederherstellen und fallen aus der Reihenfolge
settings-playback-section-queue = Warteschlange
settings-playback-section-transitions = Übergänge
settings-playback-section-notifications = Benachrichtigungen
settings-playback-section-streaming = Streaming
settings-playback-section-files = Dateien
settings-playback-section-ratings = Bewertungen
settings-playback-section-stepping = Schrittweite
settings-playback-step = Schrittgröße
    .description = Wie weit ein Druck auf eine Schritttaste den Abspielkopf bewegt
settings-playback-step-preview = Schrittvorschau
    .description = Wie lange ein Schritt in der Pause abgespielt wird, damit du hörst, wo er gelandet ist
settings-playback-speed = Geschwindigkeit
    .description = Wie schnell die Warteschlange spielt. Ein Sender läuft immer in normaler Geschwindigkeit
settings-playback-keep-pitch = Tonhöhe halten
    .description = Spielt schneller oder langsamer in der Tonhöhe der Aufnahme. Ausgeschaltet folgt die Tonhöhe der Geschwindigkeit: schneller klingt höher, langsamer tiefer
settings-playback-pitch = Tonhöhe
    .description = Hebt oder senkt die Tonhöhe in Halbtönen, höchstens um eine Oktave, ohne die Geschwindigkeit zu ändern. Wenn „Tonhöhe halten“ aus ist, kommt das zur Änderung durch die Geschwindigkeit hinzu
settings-playback-shuffle-random = Zufällig
    .description = Der Zufall, den jeder mit dem Wort meint. Was kommt, läuft in keiner bestimmten Reihenfolge
settings-playback-shuffle-similar = Ähnlich
    .description = Das Nächste zuerst nach Klang: Was kommt, wird danach sortiert, wie sehr es dem Titel ähnelt, der beim Einschalten lief, und bei jedem Sprung neu sortiert. Titel eines Plugins kommen weiter aus seinem Radio. Braucht die auf der Seite Bibliothek beschriebene Bibliothek oder ein Plugin mit Radio
settings-playback-shuffle-albums = Alben
    .description = Alben in beliebiger Reihenfolge, jedes für sich in seiner eigenen Titelfolge. Das laufende Album wird erst zu Ende gespielt, und eine leergelaufene Warteschlange füllt sich albumweise wieder auf
settings-playback-unrated-dots = Punkte für Unbewertetes
    .description = Ungefüllte Sternplätze mit einem blassen Punkt markieren, statt sie leer zu lassen

## Settings: plugins
settings-plugins-enable = Plugins aktivieren
    .description = Lässt die Plugins im Plugin-Ordner laufen. Jedes hat darunter weiterhin einen eigenen Schalter und läuft in einer Sandbox, außer seine Zeile sagt, dass es ohne Sandbox oder auf diesem System nicht in einer Sandbox läuft
settings-plugins-intro = Ein Plugin ist eine .roxp-Datei im Plugin-Ordner, oder ein Ordner, solange du es schreibst. Nichts darin läuft, bevor du es einschaltest, und eines, das sich auf der Festplatte ändert, schaltet sich aus, bis du es wieder einschaltest
settings-plugins-install = Installieren
settings-plugins-reveal = Ordner zeigen
settings-plugins-guide = Plugin-Anleitung
settings-plugins-empty = Noch keine Plugins. Installier eins oder leg eine .roxp in den Plugin-Ordner
settings-plugins-installed = { $name } installiert
settings-plugins-standing-missing = Fehlt
settings-plugins-standing-failed = Fehlgeschlagen
settings-plugins-standing-changed = Auf der Festplatte geändert
settings-plugins-standing-stopped = Nach wiederholten Abstürzen gestoppt
settings-plugins-standing-needs = Braucht { $programs }
settings-plugins-failed-title = Dieses Plugin kann nicht laufen
settings-plugins-sync-failed = Der letzte Abgleich ist fehlgeschlagen
settings-plugins-untranslated-title = Einige seiner Übersetzungen wurden weggelassen
settings-plugins-scrobble = Wiedergaben scrobbeln
    .description = Schickt, was dieses Plugin abspielt, an deine Scrobbler. Angeboten, weil das Plugin darum bittet
settings-plugins-favourites = Favoriten abgleichen
    .description = Ein Herz an einem Titel eines Plugins macht ihn auch beim Dienst des Plugins zum Favoriten, wenn das Plugin das anbietet. Herzen von vor dem Einschalten bleiben, wo sie sind, und erscheinen halb gefüllt, bis du sie anklickst
settings-plugins-lookup = Titel suchen über
    .description = Das Plugin, das Titel abspielt, die deine Bibliothek nur dem Namen nach kennt, etwa aus einem Scrobbling-Dienst importierte Wiedergaben. Eine Auswahl unter „Abspielen über“ legt es ebenfalls fest
settings-plugins-lookup-ask = Fragen
settings-plugins-lyrics = Songtexte
settings-plugins-lyrics-own = Fragt dieses Plugin vor den Songtext-Anbietern nach den Texten seiner Titel. Angeboten, weil das Plugin sie liefert
settings-plugins-lyrics-library = Bezieht die Texte dieses Plugins ein, wenn rox für einen beliebigen Titel nach Songtexten sucht. Angeboten, weil das Plugin sie liefert
settings-plugins-lyrics-both = Fragt dieses Plugin zuerst nach den Texten seiner eigenen Titel und bezieht seine Texte ein, wenn rox für jeden anderen Titel sucht. Angeboten, weil das Plugin sie liefert
settings-plugins-metadata = Tag-Suche
    .description = Bezieht die Treffer dieses Plugins ein, wenn du die Tags eines Titels nachschlägst. Angeboten, weil das Plugin sie liefert
settings-plugins-artist = Interpreteninfos
    .description = Fragt dieses Plugin zuerst nach einem Interpreten und lässt die Interpreten-Anbieter ergänzen, was es auslässt. Angeboten, weil das Plugin sie liefert
settings-plugins-domain-lyrics = Songtexte
settings-plugins-domain-metadata = Tag-Suche
settings-plugins-domain-artist = Interpreteninfos
settings-plugins-developer = Entwicklermodus: Bis rox beendet wird, wird eine Änderung am Ordner dieses Plugins von selbst freigegeben und startet es neu. Eine Änderung an seinem Manifest schaltet es weiterhin aus
settings-plugins-pack = Als .roxp packen, um es weiterzugeben
settings-plugins-packed = Gepackt nach { $path }
settings-plugins-install-failed = { $file } ließ sich nicht installieren
settings-plugins-pack-failed = { $name } ließ sich nicht packen
settings-plugins-pack-renderer = Als .roxr packen, um ihn weiterzugeben
package-wrong-file-plugin = Das ist ein Plugin. Ein Plugin wird als .roxp-Datei mit einem plugin.json-Manifest weitergegeben.
package-wrong-file-renderer = Das ist ein Renderer. Ein Renderer wird als .roxr-Datei mit einem renderer.json-Manifest weitergegeben.
package-wrong-folder-plugin = Das ist ein Plugin. Sein Ordner gehört in den Plugin-Ordner und enthält ein plugin.json-Manifest.
package-wrong-folder-renderer = Das ist ein Renderer. Sein Ordner gehört in den Renderer-Ordner und enthält ein renderer.json-Manifest.
package-wrong-place-plugin = Das ist ein Plugin. Seine .roxp-Datei gehört in den Plugin-Ordner.
package-wrong-place-renderer = Das ist ein Renderer. Seine .roxr-Datei gehört in den Renderer-Ordner.
plugin-error-unreadable = { $file } ließ sich nicht lesen: { $reason }
plugin-error-not-plain = { $file } ist keine normale Datei
plugin-error-too-large = { $file } ist größer als { $max } Byte
plugin-error-json = { $file } ist kein gültiges JSON: { $detail }
plugin-error-not-utf8 = { $file } ist kein UTF-8-Text
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: „{ $id }“ ist keine gültige Renderer-ID
   *[plugin] { $file }: „{ $id }“ ist keine gültige Plugin-ID
}
plugin-error-api = { $file } verlangt API { $api }, und dieses rox unterstützt { $min } bis { $max }
plugin-error-rule = Das Manifest verstößt gegen eine Regel: { $detail }
plugin-error-no-interpreter = Der Interpreter { $interpreter } wurde nicht gefunden
plugin-error-no-build = Es gibt keinen Build für { $platform }
plugin-error-entry-leaves = Der Einstiegspfad „{ $path }“ führt aus dem Plugin-Ordner hinaus
plugin-error-icon-leaves = Der Symbolpfad „{ $path }“ führt aus dem Plugin-Ordner hinaus
plugin-error-entry-missing = Die Einstiegsdatei { $path } fehlt
plugin-error-icon-missing = Das Symbol { $path } fehlt
plugin-error-icon-not-svg = Das Symbol { $path } ist keine .svg-Datei
plugin-error-icon-too-large = Das Symbol { $path } ist größer als { $kib } KiB
plugin-error-icon-unreadable = Das Symbol { $path } ließ sich nicht lesen: { $reason }
plugin-error-icon-embeds-image = Das Symbol { $path } bettet ein Bild ein, was ein Symbol nicht darf
plugin-error-action-icon = Aktion { $action }: { $reason }
plugin-error-package-symlink = Das Paket ist ein symbolischer Link
plugin-error-folder-symlink = Der Ordner ist ein symbolischer Link
plugin-error-held-folder = { $kind ->
    [renderer] Der Ordner { $holder } enthält bereits den Renderer { $id }
   *[plugin] Der Ordner { $holder } enthält bereits das Plugin { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } enthält bereits den Renderer { $id }
   *[plugin] { $holder } enthält bereits das Plugin { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] Der Ordner heißt { $folder }, enthält aber den Renderer { $id }
   *[plugin] Der Ordner heißt { $folder }, enthält aber das Plugin { $id }
}
plugin-error-reserved = Der Ordner enthält { $name }/, ein Name, der für Signaturen reserviert ist
plugin-error-hash = Der Ordner ließ sich zur Prüfung nicht lesen: { $detail }
plugin-error-not-a-package = Das ist keine .roxp- oder .roxr-Datei
plugin-error-not-readable = Das ist kein Paket, das rox lesen kann
plugin-error-no-manifest = Das Paket enthält keine { $file }
plugin-error-not-at-top = { $file } muss oben im Paket liegen, nicht in { $folder }/
plugin-error-archive = Das Paket ließ sich nicht öffnen: { $detail }
previews-from = Screenshots von { $name }
previews-thumb-tip = Screenshots von { $name }. Klicken, um sie größer zu sehen
previews-window-title = Screenshots: { $name }
previews-count = { $at } von { $count }
previews-previous = Zurück
previews-next = Weiter
previews-close = Schließen
previews-failed = Dieser Screenshot lässt sich nicht anzeigen. Der Grund steht im Konsolenfenster
previews-packed = Gepackt nach { $path }, mit { $count ->
    [one] einem Screenshot
   *[other] { $count } Screenshots
} ({ $size })
previews-export-title = „{ $name }“ exportieren
previews-export-title-unnamed = Diese Arbeitsfläche exportieren
previews-export-body = Ein Screenshot kann mit in die Datei, damit man den Look sieht, bevor man ihn anwendet. Er zeigt das Hauptfenster, wie es gerade aussieht.
previews-export-capture = Mit Screenshot exportieren
previews-export-plain = Ohne exportieren
previews-export-both = Je einen pro Theme
previews-export-caption-light = Bildunterschrift hell
previews-export-caption-dark = Bildunterschrift dunkel
previews-export-caption-placeholder = Eine Zeile unter dem Bild
previews-export-failed = Vom Fenster ließ sich kein Screenshot machen
previews-exported = { $name } exportiert, mit { $count ->
    [one] einem Screenshot
   *[other] { $count } Screenshots
}
settings-plugins-synced = Abgeglichene Sammlungen
settings-plugins-synced-none = Noch nichts abgeglichen. Schalte den Abgleich für eine Sammlung im Quellen-Browser des Plugins ein
settings-plugins-sync-now = Jetzt abgleichen
settings-plugins-library = In der Bibliothek
settings-plugins-library-all = Alle seine Titel
settings-plugins-library-saved = Einzeln hinzugefügt
settings-plugins-show-in-library = In der Bibliothek zeigen
settings-plugins-card-title = "{ $name }" einschalten?
settings-plugins-card-purpose-renderer = Zeichnet in einem Renderer-Panel, einem Render-Ziel auf einer Leinwand oder im Hintergrund.
settings-plugins-card-listed-as = gelistet als "{ $label }"
settings-plugins-card-description = Beschreibung des Autors
package-card-from-author = Vom Autor
settings-plugins-card-not-sandboxed = Nicht in einer Sandbox: Es läuft mit deinen Rechten und kann deine Dateien lesen und ändern, das Netzwerk nutzen und deinen Desktop und deine anderen Programme erreichen.
settings-plugins-card-sandboxed = In einer Sandbox: Es kann weder deine Dateien lesen noch das Netzwerk nutzen.
settings-plugins-card-sandboxed-network = In einer Sandbox: Es kann deine Dateien nicht lesen. Es kann jeden Computer im Netzwerk erreichen.
settings-plugins-card-sandboxed-hosts = In einer Sandbox: Es kann deine Dateien nicht lesen und erreicht nur die unten aufgeführten Adressen.
settings-plugins-card-sandboxed-folders = In einer Sandbox: Es kann das Netzwerk nicht nutzen und liest nur die unten aufgeführten Ordner.
settings-plugins-card-sandboxed-folders-hosts = In einer Sandbox: Es liest nur die Ordner und erreicht nur die Adressen, die unten aufgeführt sind.
settings-plugins-card-sandboxed-folders-network = In einer Sandbox: Es liest nur die unten aufgeführten Ordner. Es kann jeden Computer im Netzwerk erreichen.
settings-plugins-card-sandboxed-uses = Es kann die Grafikkarte und einen eigenen Cache-Ordner nutzen.
settings-plugins-card-sandboxed-uses-plugin = Es kann Dateien in einem eigenen Datenordner ablegen.
settings-plugins-card-unconfined = Sein Manifest bittet darum, außerhalb der Sandbox zu laufen.
settings-plugins-card-host = rox hat auf diesem System keine Sandbox für Renderer.
settings-plugins-card-host-plugin = rox hat auf diesem System keine Sandbox für Plugins.
settings-plugins-card-no-sandbox-kernel = rox kann es auf diesem System nicht in eine Sandbox stecken: Der Kernel hat kein Landlock.
settings-plugins-card-no-sandbox-off = rox kann es auf diesem System nicht in eine Sandbox stecken: Landlock ist im Kernel ausgeschaltet.
settings-plugins-card-no-sandbox-seccomp = rox kann es auf diesem System nicht in eine Sandbox stecken: Der Kernel kann nicht filtern, was ein Programm von ihm verlangt.
settings-plugins-card-no-sandbox-failed = rox konnte es nicht in eine Sandbox stecken: { $error }. Bis rox beendet wird, läuft es so, wenn du es einschaltest.
settings-plugins-card-asks = Es bittet um
settings-plugins-card-ask-network = Das Netzwerk
settings-plugins-card-ask-network-note = Jeden Computer, im Internet, in deinem lokalen Netz oder diesen hier. Dein Desktop und sein Sitzungsbus bleiben außer Reichweite.
settings-plugins-card-ask-library = Die Ordner deiner Bibliothek
settings-plugins-card-ask-folders = Deine Ordner: { $folders }
settings-plugins-card-ask-read-note = Nur lesen: Ändern kann es sie nicht.
settings-plugins-card-ask-interpreter = Seinen Interpreter, außerhalb der Systemordner
settings-plugins-card-ask-interpreter-note = Zum Lesen und Ausführen: { $paths }
settings-plugins-card-gaps = Das kann der Kernel dieses Systems nicht verhindern
settings-plugins-card-gap-signals = Signale an rox und deine anderen Programme schicken
settings-plugins-card-gap-truncate = Dateien leeren, die du ändern kannst
settings-plugins-card-gets = Es erhält Zugriff auf
settings-plugins-card-gets-loose = Von rox erhält es außerdem
settings-plugins-card-gets-signals = Die Signale der Musik und die Abspielposition
settings-plugins-card-gets-pointer = Deinen Mauszeiger, solange er über seinem Bild ist: Bewegungen, Klicks und Scrollen
settings-plugins-card-gets-wanted = Signale, die rox dafür aus der Musik bilden soll
settings-plugins-card-gets-wanted-note = Messwerte wie der Bass, der Pegel oder ein Kick. rox bietet an, die fehlenden hinzuzufügen, und fügt ohne deine Zustimmung nichts hinzu.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } Signal
   *[other] { $count } Signale
}
settings-plugins-card-gets-palette = Die Farben deines Farbschemas
settings-plugins-card-gets-palette-note = Sie folgen dem Cover, solange Songfarben an sind.
settings-plugins-card-gets-cover = Das Cover des laufenden Titels
settings-plugins-card-gets-spectrum = Das Spektrum der Musik und das Tempo des laufenden Titels
settings-plugins-card-gets-spectrum-note = Wie laut jede Frequenz ist, nie den Klang selbst. Das Tempo stammt aus den Tags des Titels oder aus der eigenen Analyse von rox.
settings-plugins-card-gets-tags = Die Tags des laufenden Titels
settings-plugins-card-gets-tags-note = Titel, Interpret, Album, Album-Interpret, Genre, Datum, Titel- und CD-Nummer sowie Länge.
settings-plugins-card-adds = Was es rox hinzufügt
settings-plugins-card-adds-source = Eine Quelle zum Durchsuchen und Abspielen
settings-plugins-card-adds-source-note = { $label }: rox durchsucht, gleicht ab und spielt sie über das Plugin.
settings-plugins-card-adds-scrobbles = Scrobbeln, was es abspielt
settings-plugins-card-adds-scrobbles-note = An deine Scrobbler, solange „Wiedergaben scrobbeln“ dafür an ist.
settings-plugins-card-adds-lyrics = Songtexte zu seinen Titeln
settings-plugins-card-adds-lyrics-note = rox fragt erst danach, wenn du sie einschaltest.
settings-plugins-card-adds-favourites = Favoriten bei seinem Dienst
settings-plugins-card-adds-favourites-note = Ein Herz auf einem seiner Titel markiert ihn auch dort als Favorit, sobald du „Favoriten abgleichen“ einschaltest.
settings-plugins-card-adds-ratings = Bewertungen bei seinem Dienst
settings-plugins-card-adds-ratings-note = Seine Titel zeigen die Bewertung, die sein Dienst hat, und eine Bewertung von dir wird dort gespeichert.
settings-plugins-card-adds-plays = Wiedergaben bei seinem Dienst
settings-plugins-card-adds-plays-note = Es erfährt, wenn einer seiner Titel startet und wenn er als Wiedergabe zählt, solange „Wiedergaben scrobbeln“ dafür an ist.
settings-plugins-card-adds-play-counts = Wiedergabezahlen von seinem Dienst
settings-plugins-card-adds-play-counts-note = Seine Titel zeigen, wie oft sein Dienst sie gespielt hat und wann zuletzt, anstelle der Zählung von rox. Der Verlauf und die Statistik behalten die Wiedergaben von rox.
settings-plugins-card-adds-playlists = Playlists bei seinem Dienst
settings-plugins-card-adds-playlists-note-read-only = Die Playlists seines Dienstes erscheinen unter Playlists zum Abspielen. rox ändert sie nicht.
settings-plugins-card-adds-playlists-note = Die Playlists seines Dienstes erscheinen unter Playlists, und diese Änderungen in rox kommen dort an: { $edits }
settings-plugins-card-playlists-create = Playlists anlegen
settings-plugins-card-playlists-rename = Umbenennen
settings-plugins-card-playlists-items = Titel ändern
settings-plugins-card-playlists-delete = Löschen
settings-plugins-card-adds-actions = Einträge in den Menüs von rox
settings-plugins-card-adds-panels = Panels unter „Panel hinzufügen“
settings-plugins-card-adds-panels-note = { $panels }, gebaut aus den Panels von rox
settings-plugins-card-panel-runs = Befehle, die { $panel } ausführen kann
settings-plugins-card-adds-providers = Für jeden Titel deiner Bibliothek: { $domains }
settings-plugins-card-adds-providers-note = rox fragt erst, wenn du jedes davon einschaltest.
settings-plugins-card-programs = Programme, die es nutzt
settings-plugins-card-program-found = Auf diesem Computer gefunden
settings-plugins-card-program-missing = Nicht im PATH dieses Computers
settings-plugins-card-starts-as = Startet es so
settings-plugins-card-grant-signals = Musiksignale
settings-plugins-card-grant-pointer = Mauszeiger
settings-plugins-card-grant-wanted = Signale, die rox bilden soll
settings-plugins-card-grant-palette = Farbschema
settings-plugins-card-grant-cover = Cover
settings-plugins-card-grant-spectrum = Spektrum und Tempo
settings-plugins-card-grant-tags = Titel-Tags
settings-plugins-card-grant-network = Netzwerk
settings-plugins-card-grant-library = Bibliotheksordner
settings-plugins-card-grant-folders = Deine Ordner
settings-plugins-card-changed = Geändert, seit du es zuletzt eingeschaltet hast
settings-plugins-card-unchanged = Das Manifest ist unverändert. Dateien des Plugins haben sich geändert.
settings-plugins-change-entry = Startet auf andere Weise
settings-plugins-switch-on = Einschalten
settings-plugins-remove-title = "{ $name }" entfernen?
settings-plugins-remove-body = Seine Titel, abgeglichenen Sammlungen und Einstellungen gehen, und es wird ausgeschaltet. Es bleibt installiert und hier aufgeführt.
settings-plugins-remove-body-missing = Seine Titel, abgeglichenen Sammlungen und Einstellungen gehen. Es ist schon nicht mehr im Plugin-Ordner, also erscheint es hier danach nicht mehr.
settings-plugins-remove-tip = Titel und Einstellungen entfernen und ausschalten
settings-plugins-remove-missing-tip = Titel und Einstellungen entfernen
settings-plugins-uninstall = Deinstallieren
settings-plugins-uninstall-tip = Deinstallieren und die Dateien in den Papierkorb des Systems verschieben
settings-plugins-uninstall-title = "{ $name }" deinstallieren?
settings-plugins-uninstall-body = Seine Titel, abgeglichenen Sammlungen und Einstellungen gehen, und sein Ordner kommt in den Papierkorb des Systems.
settings-plugins-uninstall-package-body = Seine Titel, abgeglichenen Sammlungen und Einstellungen gehen, und seine .roxp-Datei kommt in den Papierkorb des Systems.
settings-plugins-uninstall-data = Die Dateien, die es gespeichert hat, bleiben in { $path }.
settings-plugins-uninstall-failed = Die Dateien ließen sich nicht in den Papierkorb verschieben, es ist also noch installiert
settings-plugins-renderers-intro = Ein Renderer ist eine .roxr-Datei im Renderer-Ordner oder ein Ordner, solange du ihn schreibst. Er zeichnet in einem Renderer-Panel, einem Render-Ziel oder im Hintergrund. Nichts davon läuft, bevor du ihn einschaltest, und dann nur, solange er auf dem Bildschirm ist
settings-plugins-renderers-empty = Noch keine Renderer. Installier eine .roxr oder leg den Ordner eines Renderers in den Renderer-Ordner
settings-plugins-renderers-guide = Renderer-Anleitung
settings-plugins-card-unchanged-renderer = Das Manifest ist unverändert. Dateien des Renderers haben sich geändert.
settings-plugins-card-sandbox-changed = Was rox auf diesem System durchsetzen kann, hat sich seit dem letzten Einschalten geändert.
settings-plugins-card-interpreter-moved = Sein Interpreter liegt an einem anderen Pfad als beim letzten Einschalten.
settings-plugins-card-kind-renderer = Renderer
settings-plugins-card-kind-plugin = Plugin
settings-plugins-card-kind-plugin-roles = Plugin: { $roles }
settings-plugins-card-role-source = Quelle
settings-plugins-card-role-panels = Panels
settings-plugins-card-role-providers = Anbieter
settings-plugins-card-more = Mehr
settings-plugins-card-less = Weniger
settings-plugins-card-mark-new = Neu
settings-plugins-card-mark-removed = Entfernt
settings-plugins-card-mark-changed = Geändert
settings-plugins-card-why-manifest = Sein Manifest hat sich geändert, aber nicht bei etwas, worum es bittet: bei der Beschreibung, der Version oder einem anderen Detail.
settings-plugins-change-capability = Fähigkeit: { $name }
settings-plugins-change-program-item = Programm: { $program }
settings-plugins-change-scrobble = Scrobbeln, was es abspielt
settings-plugins-change-action = Aktion: { $label }
settings-plugins-change-offers = Bietet { $domain } für deine Bibliothek an
settings-plugins-change-unconfined = Laufen außerhalb der Sandbox
settings-plugins-folder-music = Musik
settings-plugins-folder-pictures = Bilder
settings-plugins-folder-videos = Videos
settings-plugins-folder-documents = Dokumente
settings-plugins-folder-downloads = Downloads
settings-plugins-tier-unconfined = Ohne Sandbox
settings-plugins-tier-sandboxed = In einer Sandbox
settings-plugins-tier-sandboxed-asks = In einer Sandbox, möchte Zugriff auf { $what }
settings-plugins-tier-not-here = Auf diesem System nicht in einer Sandbox
settings-plugins-tier-asks = Möchte Zugriff auf { $what }
settings-plugins-tier-network = das Netzwerk
settings-plugins-tier-library = deine Bibliothek
settings-plugins-standing-sandbox-changed = Aus: Die Sandbox hat sich geändert
settings-plugins-card-ask-hosts = { $count ->
    [one] Netzwerkzugriff nur auf diese Adresse
   *[other] Netzwerkzugriff nur auf diese Adressen
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } Adresse
   *[other] { $count } Adressen
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = jede Adresse wie name.{ $parent }
settings-plugins-card-host-private = ein Computer in deinem eigenen Netzwerk
settings-plugins-card-host-plain = einfaches HTTP, unverschlüsselt
settings-plugins-card-gap-hosts = Adressen erreichen, die es nicht nennt: Dieses System kann ihm kein eigenes Netzwerk geben
settings-plugins-card-gap-store = Alles in /nix/store lesen, auch die Dotfiles, die Home Manager dort ablegt: rox konnte Nix nicht fragen, welche Programme installiert sind
settings-plugins-card-gaps-windows = Das kann Windows nicht verhindern
settings-plugins-card-gaps-system = Das kann dieses System nicht verhindern
settings-plugins-card-gap-registry-windows = Die Registry lesen, in der Windows und deine Programme ihre Einstellungen ablegen
settings-plugins-card-gap-drives-windows = Alles auf Laufwerken mit FAT oder exFAT lesen und ändern, wie es viele USB-Sticks und Speicherkarten haben
settings-plugins-card-ask-network-note-windows = Jeden Computer im Internet oder in deinem lokalen Netz. Programme auf diesem Computer und dein Desktop bleiben außer Reichweite.
settings-plugins-card-no-sandbox-permissions-windows = rox kann es auf diesem System nicht in eine Sandbox stecken: Der Datenordner von rox liegt auf einem Laufwerk ohne Berechtigungen, etwa FAT oder exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox kann es auf diesem System nicht in eine Sandbox stecken: Der Datenordner von rox liegt auf einem Netzlaufwerk.
settings-plugins-card-ask-picked = Einen Ordner, den du in seinen Einstellungen wählst
settings-plugins-card-ask-picked-note = { $fields }. Nur lesen: Ändern kann es den Ordner nicht. Wählst du auf der Plugins-Seite einen anderen, startet es mit diesem neu.
settings-plugins-card-grant-hosts = Adressen, die es erreicht
settings-plugins-card-grant-picked = Ein Ordner deiner Wahl
settings-plugins-card-now-sandboxed = Läuft jetzt in der Sandbox. Du hast es eingeschaltet, als Plugins mit deinen Rechten liefen.
settings-plugins-tier-hosts = { $count ->
    [one] eine Adresse
   *[other] { $count } Adressen
}
settings-plugins-tier-picked = ein Ordner deiner Wahl
settings-plugins-card-sends-listed = Was es dorthin senden könnte: { $what }.
settings-plugins-card-sends-any = Was es an jeden Computer senden könnte: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = was in den Ordnern deiner Bibliothek liegt
settings-plugins-card-sends-folders = { $count ->
    [one] was in deinem Ordner { $folders } liegt
   *[other] was in deinen Ordnern { $folders } liegt
}
settings-plugins-card-sends-picked = was in dem Ordner liegt, den du in seinen Einstellungen wählst
settings-plugins-card-sends-settings = was du auf der Plugins-Seite in seinen Einstellungen festlegst
settings-plugins-card-sends-settings-secret = was du auf der Plugins-Seite in seinen Einstellungen festlegst, auch die Passwörter, die du dort eingibst
settings-plugins-card-sends-browsing = was du in { $name } öffnest, suchst, abspielst und behältst
settings-plugins-card-sends-unknown = Interpret und Titel von Songs, die nicht in deiner Bibliothek sind und die rox in { $name } sucht
settings-plugins-card-sends-action-params = was du ausfüllst, wenn du die Menüeinträge ausführst, die es hinzufügt
settings-plugins-card-sends-lyrics = Interpret, Titel, Album und Länge der Titel, für die rox Songtexte sucht, solange sein Schalter „Songtexte“ an ist
settings-plugins-card-sends-tags = Interpret, Titel, Album und Länge der Titel, deren Tags du suchst, solange sein Schalter „Tag-Suche“ an ist
settings-plugins-card-sends-artists = die Interpreten, die ein Biografie-Panel zeigt, solange sein Schalter „Interpreteninfos“ an ist
settings-plugins-card-sends-cover = das Cover des laufenden Titels
settings-plugins-card-sends-signals = die Signale der Musik und die Abspielposition
settings-plugins-card-sends-spectrum = das Spektrum der Musik und das Tempo des laufenden Titels
settings-plugins-card-sends-playing-tags = die Tags des laufenden Titels
settings-plugins-card-sends-palette = die Farben deines Farbschemas
settings-plugins-card-sends-pointer = deinen Mauszeiger über seinem Bild
settings-plugins-card-sends-paths = die Pfade seiner eigenen Ordner, an denen dein Benutzername zu sehen sein kann
settings-plugins-refused-title = Es wollte Adressen erreichen, die es nicht darf
settings-plugins-refused-undeclared = { $target }: Sein Manifest nennt ihn nicht
settings-plugins-refused-not-plain = { $target }: für HTTPS genannt, über einfaches HTTP angefragt
settings-plugins-refused-private = { $target }: führt zu einem Computer in deinem eigenen Netzwerk
settings-plugins-refused-special = { $target }: führt zu diesem Computer oder einer reservierten Adresse
settings-plugins-refused-unresolved = { $target }: Der Name lässt sich nicht auflösen
settings-plugins-picked-granted = Die Sandbox lässt es { $path } lesen und nichts daneben.
settings-plugins-picked-unset = Kein Ordner gewählt, also liest es keinen.
settings-plugins-picked-relative = Nicht freigegeben: Gib den vollständigen Pfad des Ordners an.
settings-plugins-picked-missing = Nicht freigegeben: An diesem Pfad gibt es keinen Ordner.
settings-plugins-picked-too-wide = Nicht freigegeben: Das ist dein Home-Ordner, ein Ordner darüber oder rox' eigene Daten.
settings-plugins-renderers-unsandboxed-platform = Renderer laufen hier als Programme mit deinen Rechten: rox hat auf diesem System keine Sandbox für sie.
settings-plugins-renderers-unsandboxed-kernel = Renderer laufen hier als Programme mit deinen Rechten: Die Sandbox von rox braucht Landlock, und dieser Kernel hat es nicht.
settings-plugins-renderers-unsandboxed-off = Renderer laufen hier als Programme mit deinen Rechten: Die Sandbox von rox braucht Landlock, und es ist im Kernel ausgeschaltet.
settings-plugins-renderers-unsandboxed-seccomp = Renderer laufen hier als Programme mit deinen Rechten: Die Sandbox von rox braucht einen Kernel, der filtern kann, was ein Programm von ihm verlangt, und dieser kann das nicht.
settings-plugins-renderers-unsandboxed-failed = Renderer laufen als Programme mit deinen Rechten, bis du rox beendest: Die Sandbox ließ sich nicht einrichten. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Renderer laufen hier als Programme mit deinen Rechten: Der Datenordner von rox liegt auf einem Laufwerk ohne Berechtigungen, etwa FAT oder exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Renderer laufen hier als Programme mit deinen Rechten: Der Datenordner von rox liegt auf einem Netzlaufwerk.
settings-plugins-renderer-failed-title = Dieser Renderer kann nicht laufen
settings-plugins-renderer-developer = Entwicklermodus: Bis rox beendet wird, wird eine Änderung am Ordner dieses Renderers von selbst freigegeben. Eine Änderung an seinem Manifest schaltet ihn weiterhin aus
settings-plugins-remove-renderer-body-missing = Seine Einstellungen gehen. Er ist schon nicht mehr im Renderer-Ordner, also erscheint er hier danach nicht mehr.
settings-plugins-remove-renderer-missing-tip = Einstellungen entfernen
settings-plugins-uninstall-renderer-body = Seine Einstellungen und sein Cache gehen, und sein Ordner kommt in den Papierkorb des Systems. Renderer-Panels und Render-Ziele, die ihn nutzen, zeichnen nichts mehr.
settings-plugins-uninstall-renderer-package-body = Seine Einstellungen und sein Cache gehen, und seine .roxr-Datei kommt in den Papierkorb des Systems. Renderer-Panels und Render-Ziele, die ihn nutzen, zeichnen nichts mehr.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Einen Fingerabdruck des Audios nehmen und acoustid.org fragen, welche Aufnahme das ist; der Erkennen-Knopf im Metadaten-Vergleich findet auch für eine Datei mit völlig falschen Tags die Veröffentlichung
settings-providers-acoustid-key = AcoustID-Schlüssel
settings-providers-acoustid-key-hint = Optional; dieser Build bringt einen eigenen Schlüssel mit
settings-providers-acoustid-key-placeholder = Anwendungsschlüssel
settings-providers-artist = Last.fm
    .description = Interpretenbiografien, Statistiken und ähnliche Interpreten für das Biografie-Panel holen, mit einem Porträt von Deezer; alles landet im Datenordner und ist danach offline verfügbar
settings-providers-deezer = Deezer
    .description = Deezer nach Covern durchsuchen, bis zu 1000 Pixel
settings-providers-itunes = iTunes
    .description = iTunes nach Covern durchsuchen; die Suche im Cover-Editor zeigt Treffer zur Auswahl, bevor eines gesetzt wird
settings-providers-lastfm-art = Last.fm
    .description = Last.fm nach Covern durchsuchen
settings-providers-suggest-covers = Fehlende Cover vorschlagen
    .description = Ist das an, geht rox während der Wiedergabe online: Zeigt ein Cover-Panel einen Titel, dessen Album kein Cover hat, gehen Interpret und Name des Albums an die Dienste oben, und der beste Treffer erscheint blass. Gespeichert wird erst, wenn du ihn bestätigst. Ist es aus, sucht das Panel nur auf deinen Wunsch
settings-providers-lrclib = LRCLIB
    .description = Fehlende Songtexte von lrclib.net holen, synchronisiert wenn vorhanden
settings-providers-lyrics-intro = Songtexte werden nur online gesucht, wenn du danach fragst, außer „Beim Titelstart suchen“ ist an
settings-providers-lyrics-on-start = Beim Titelstart suchen
    .description = Ist das an, geht rox während der Wiedergabe online: Beginnt ein Titel ohne Songtext, sucht rox danach und speichert einen sicheren Treffer, auch wenn kein Songtext-Panel offen ist. Ist es aus, löst die Wiedergabe nie eine Songtextsuche aus
settings-providers-musicbrainz = MusicBrainz
    .description = Tags auf musicbrainz.org nachschlagen; die Suche im Metadaten-Panel zeigt Treffer, die Feld für Feld bestätigt werden, bevor geschrieben wird
settings-providers-save-lyrics = Geholte Songtexte speichern
    .description = Wo ein geholtes Blatt landet: im eigenen Datenordner von rox, was die Bibliothek sauber hält, in einer .lrc neben dem Titel, oder im eingebetteten Tag
settings-providers-save-lyrics-data-folder = Datenordner
settings-providers-save-lyrics-sidecar = Sidecar
settings-providers-save-lyrics-tag = Tag
settings-providers-section-artist = Interpret
settings-providers-section-cover-art = Cover
settings-providers-section-lyrics = Songtexte
settings-providers-section-metadata = Metadaten

## Settings: shader
settings-shader-backdrop-all-windows = Alle Fenster
    .description = Den Hintergrund jedes Fensters schattieren: Einstellungen, Editoren, Dialoge, herausgelöste Panels. Ausgeschaltet bleibt es bei den Arbeitsflächenfenstern
settings-shader-backdrop-enabled = Hintergrund-Shader
    .description = Einen musikreaktiven WGSL-Shader über den Cover-Hintergrund laufen lassen, unter allen Panels. Teil der Arbeitsfläche, reist also mit dem Erscheinungsbild
settings-shader-backdrop-fallback-name = Hintergrund
settings-shader-backdrop-run-idle = Bei Stille weiterlaufen
    .description = Weiter zeichnen, wenn nichts läuft. Die Animation bleibt so oder so eingefroren
settings-shader-compile-error-title = Dieser Shader ließ sich nicht kompilieren
settings-shader-unread-title = Die Datei dieses Shaders ließ sich nicht lesen
settings-shader-eject-error-title = Dieser Shader ließ sich nicht als Datei speichern
settings-shader-image-error-title = Ein Bild dieses Shaders ließ sich nicht laden
settings-shader-unapproved-title = Dieser Shader wartet auf Freigabe
settings-shader-unapproved-note = Klick oben auf { shader-edit-here } und lies ihn. { workspace-dialog-approve-apply } im Editor gibt ihn frei und startet ihn.
settings-shader-legacy-note = Ohne Routen füllt der Pool die Slots in seiner eigenen Reihenfolge: das erste Signal in Slot 0, das zweite in Slot 1 und so weiter. Die erste Route, die du hinzufügst, übernimmt die ganze Zuordnung.
settings-shader-overlay-enabled = Overlay-Shader
    .description = Einen musikreaktiven WGSL-Shader über das ganze Fenster laufen lassen. Angeboten werden nur Shader, die die App darunter benutzbar lassen
settings-shader-scene-covers-window = Dieser Shader ist eine Szene, also deckt er das Fenster ab, statt darüber zu zeichnen. Er stammt aus einem Bundle oder einer älteren Konfiguration; die Liste oben bietet nur Shader an, die die App benutzbar lassen.
settings-shader-screen-all-windows = Alle Fenster
    .description = Auch die Unterfenster schattieren: Einstellungen, Statistiken, Equalizer, herausgelöste Panels. Der Countdown zum Zurücknehmen bleibt so oder so unschattiert
settings-shader-screen-fallback-name = Bildschirm
settings-shader-screen-run-idle = Bei Stille weiterlaufen
    .description = Weiter zeichnen, wenn nichts läuft. Die Animation bleibt so oder so eingefroren. Ein Shader, der die Maus ausliest, folgt dem Zeiger auch bei gestoppter Musik ohne das hier; er hört nur ein paar Sekunden nach dem Zeiger auf
settings-shader-section-backdrop = Hintergrund-Shader
settings-shader-section-overlay = Overlay-Shader
settings-shader-signals-block = Signale
    .description = Welches gemeinsame Signal jeder der sechzehn Slots des Shaders bezieht
settings-shader-slots-block = Slots
    .description = Jeder Slot, wie er den Shader erreicht; Slots ohne Route sind von Hand gesetzte Regler

## Settings: sources

settings-sources-section-stations = Radiosender
settings-sources-stations-find = Sender finden...
settings-sources-stations-import = Sender importieren...
settings-sources-stations-intro = Stream-URL einfügen und Enter oder Hinzufügen drücken. Ein Sender ohne Namen zeigt seine URL
settings-sources-stations-name-placeholder = Name (optional)
settings-sources-stations-none = Noch keine Sender
settings-sources-stations-url-placeholder = Stream-URL

## Settings: storage
settings-storage-artist-images = Interpretenbilder
    .description = Porträts, Banner und Biografien, die für die Interpretenansichten geholt wurden (artists/); geleerte werden beim nächsten Öffnen einer Ansicht neu geholt
settings-storage-backups = Sicherungen
    .description = Kopien deiner Einstellungen und deiner Bibliothek, die rox anlegt, bevor ein Update sie ändert (backup/), ein Ordner für jede Version, von der aktualisiert wurde. Lösche einen Ordner, sobald du nicht mehr zu dieser Version zurückwillst
settings-storage-catalog = Katalog
    .description = Der Titelindex, den Scans aufbauen: eine Zeile je Titel mit seinen Tags, seinen Dateiangaben und etwaigen CUE-Spannen, in library.db
settings-storage-cover-thumbnails = Cover-Miniaturen
    .description = Kleine Cover, die nach ihrer ersten Darstellung bleiben (thumbs.db); geleerte bauen sich neu auf, sobald sie ins Bild scrollen
settings-storage-listening-history = Hörverlauf
    .description = Jede Wiedergabe, von der die Bibliothek weiß, die eigenen und alles, was ein Last.fm-Import mitgebracht hat. Daraus leben die Wiedergabespalte, das Statistikfenster, das Verlaufspanel und jede smarte Playlist, die nach Wiedergaben sortiert
settings-storage-logs = Protokolle
    .description = Was jeder Lauf für Fehlerberichte schreibt (logs/rox.log), bei einer Größengrenze rotiert, damit es nie groß wird
settings-storage-looks-layouts = Erscheinungsbilder und Layouts
    .description = Das Erscheinungsbild, das die App gerade verwendet (workspace.json), mit deinen gespeicherten Arbeitsflächen und ausgeworfenen Shader-Dateien daneben. Klein, und jedes Byte davon ist etwas, das du eingerichtet hast
settings-storage-lyrics = Songtexte
    .description = Geholte und bearbeitete Blätter, im eigenen Speicher der App gehalten (lyrics/), damit die Bibliotheksordner sauber bleiben
settings-storage-measured-tempos = Gemessene Tempi
    .description = Die Tempi, die rox aus dem Audio gezählt hat, für Titel, deren Tags keins tragen; die eigenen Zahlen der Tags bleiben unberührt. Leeren setzt diese Titel zurück auf die Liste von Fehlende analysieren auf der Seite Bibliothek, sodass verbessertes Beatzählen die Zahlen ersetzen kann, die ein älterer Durchgang geschrieben hat
settings-storage-model-fallback-this = Dieses Modell
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Modellgewichte
    .description = Die für die akustische Analyse heruntergeladenen Modelle (models/). Auf der Seite ML-Modelle werden sie geholt und gelöscht, eine Zeile je Modell
settings-storage-ffmpeg = FFmpeg
    .description = Das FFmpeg, das rox zum Umwandeln von Dateien und Abspielen von Video-Covern heruntergeladen hat (programs/)
settings-storage-models-empty = Modelle
    .description = Noch hat nichts die Bibliothek beschrieben. Die akustische Analyse auf der Seite Bibliothek einzuschalten füllt das hier, und jedes Modell, das gelaufen ist, bekommt hier eine Zeile
settings-storage-music-files = Musikdateien
    .description = Was die eingelesenen Ordner halten; die Dateien bleiben, wo sie sind
settings-storage-none = Keine
settings-storage-playlists-history = Playlists und Verlauf
    .description = Deine Playlists und ihre Mitglieder, was du gespielt hast, und die Genre-Notizen der Bibliothek. Alles klein neben dem Rest von library.db
settings-storage-reclaimable = Wiederverwendbarer Platz
    .description = Seiten in library.db, die Löschungen hinterlassen haben. Neue Schreibvorgänge füllen sie wieder, also hört die Datei auf zu wachsen, bevor sie zu schrumpfen beginnt
    .keywords = aufraeumen verdichten schrumpfen datenbank
settings-storage-section-acoustic = Akustische Beschreibungen
settings-storage-section-app-data = App-Daten
settings-storage-section-caches = Caches
settings-storage-section-diagnostics = Diagnose
settings-storage-section-library = Bibliothek
settings-storage-section-tempo = Tempo
settings-storage-vectors = Vektoren
    .description = Was jede Beschreibung in library.db wiegt. In einer Bibliothek, durch die der Analysedurchgang gelaufen ist, ist das der größte Teil der Datei, ein paar Kilobyte je Titel gegen ein paar hundert Byte Tags
settings-storage-waveforms = Wellenformen
    .description = Die Spitzenleiste jedes Titels, nach dem ersten Spielen behalten; geleerte werden beim nächsten Spielen neu dekodiert

## Settings: workspace
settings-workspace-apply-failed = { $name } ließ sich nicht anwenden
settings-workspace-assets-add-failed = { $file } ließ sich nicht hinzufügen
settings-workspace-assets-adding = Füge hinzu...
settings-workspace-assets-font-too-large = Diese Schrift ist größer als { $size } MB, mehr lädt rox nicht
settings-workspace-assets-hint = Dateien, die mit der Arbeitsfläche gespeichert und exportiert werden. Shader lesen ihre Bilder von hier, und eine hier hinzugefügte Schrift erscheint in der Schriftliste auf der Seite Aussehen
settings-workspace-assets-kind-font = Schriften
settings-workspace-assets-kind-image = Bilder
settings-workspace-assets-reveal = Ordner zeigen
settings-workspace-assets-too-many-fonts = Diese Arbeitsfläche hat schon so viele Schriften, wie rox lädt
settings-workspace-assets-unknown-kind = Eine Arbeitsfläche kann hier Bilder und Schriften (TTF, OTF) enthalten. Eine SVG kommt in den Abschnitt Symbole, anstelle eines eingebauten Symbols
settings-workspace-icons-doesnt-parse = { $file } lässt sich nicht als SVG lesen
settings-workspace-icons-embeds-image = { $file } bettet ein Bild ein, und ein Symbol kann keins enthalten
settings-workspace-icons-edit = Symbole bearbeiten
settings-workspace-icons-filter = Symbole filtern
settings-workspace-icons-hint = Jedes eingebaute Symbol aus einer eigenen SVG zeichnen. Speichern oder Exportieren der Arbeitsfläche nimmt es mit
settings-workspace-icons-none = Keine Symbole passen
settings-workspace-icons-none-replaced = Keine Symbole ersetzt
settings-workspace-icons-not-replaceable = { $name } ist kein Symbol, das eine Arbeitsfläche ersetzen kann
settings-workspace-icons-not-svg = { $file } ist keine .svg-Datei
settings-workspace-icons-off = Arbeitsflächen-Symbole ist unter Darstellung aus. Außerhalb dieser Seite zeichnet rox die eingebauten Symbole
settings-workspace-icons-replace = Ersetzen
settings-workspace-icons-replaced = Ersetzt
settings-workspace-icons-reset = Zurücksetzen
settings-workspace-icons-too-large = { $file } ist größer als { $kib } KiB
settings-workspace-icons-unreadable = { $file } ließ sich nicht lesen: { $reason }
settings-workspace-icons-unsaved = { $file } ließ sich nicht behalten: { $reason }
settings-workspace-card-author = Autor
settings-workspace-card-author-placeholder = Wer es gemacht hat
settings-workspace-card-created = Erstellt { $date }
settings-workspace-card-created-updated = Erstellt { $created }, aktualisiert { $updated }
settings-workspace-card-description = Beschreibung
settings-workspace-card-description-placeholder = Worauf das Erscheinungsbild hinauswill
settings-workspace-card-empty = Diese Arbeitsfläche hat keine Karte
settings-workspace-card-forked = Basiert auf { $name }
settings-workspace-card-forked-by = Basiert auf { $name } von { $author }
settings-workspace-card-hint = Die Karte steckt in der Datei, also sieht sie jeder, mit dem du dieses Erscheinungsbild teilst
settings-workspace-card-license = Lizenz
settings-workspace-card-license-placeholder = Die Bedingungen, unter denen du es teilst
settings-workspace-card-save = Karte speichern
settings-workspace-card-updated = Aktualisiert { $date }
settings-workspace-card-version = Version
settings-workspace-card-version-placeholder = Deine eigene Version, wie auch immer du zählst
settings-workspace-card-website = Website
settings-workspace-card-website-placeholder = Wo es zu finden ist
settings-workspace-composition-closed = Das Arbeitsflächenfenster ist geschlossen
settings-workspace-composition-hint = Fahre über eine Zeile, um sie im Fenster zu umranden.
composition-window-title = Aufbau
icons-window-title = Symbole
composition-convert-title = In Leinwand umwandeln
composition-convert-body = Legt das Layout dieses Fensters auf eine Leinwand, als ein einziges Raster oder mit jeder Reitergruppe als eigenem Element, zum Verschieben, Skalieren und Schichten zwischen Bildern, Text, Shadern und Render-Zielen. Die Panels sehen gleich aus, bis du mit dem Anordnen anfängst.
composition-convert-undo = Rückgängig machen geht nicht. Wenn du dieses Layout so behalten willst, speichere es vorher: Arbeitsfläche, dann Layout speichern.
composition-convert-button = Umwandeln...
composition-convert-done = Dieses Fenster ist schon eine Leinwand, und seine Elemente ordnest du im Entwurfsmodus an.
composition-convert-empty = Dieses Fenster hat noch keine Panels, es gibt also nichts umzuwandeln.
settings-workspace-empty = Noch keine Arbeitsflächen
settings-workspace-global-presets-empty = Noch keine globalen Vorlagen
settings-workspace-global-presets-hint = Als global gespeicherte Panel-Vorlagen. Jede Arbeitsfläche listet sie, und ihre Shader stecken in ihnen selbst
settings-workspace-heavy = Entpackt { $size } MB, größer als die meisten Erscheinungsbilder
settings-workspace-hint = Eine Arbeitsfläche ist ein ganzes Erscheinungsbild: Layouts, Palette, Aussehen. Eine anzuwenden ersetzt alle drei
settings-workspace-import-failed = { $file } ließ sich nicht importieren
settings-workspace-layout-name-placeholder = Layoutname
settings-workspace-layouts-empty = Noch keine Layouts
settings-workspace-layouts-hint = Primär und Mini sind die beiden, zwischen denen die Mini-Player-Taste der Menüleiste wechselt. Ein Layout mit Fenstergröße bringt das Fenster auf die Größe zurück, mit der es verlassen wurde
settings-workspace-name-placeholder = Name der Arbeitsfläche
settings-workspace-panel-preset-unknown-kind = Unbekanntes Panel
settings-workspace-panel-presets-empty = Noch keine Panel-Vorlagen
settings-workspace-panel-presets-hint-after = in jedem Panel-Menü. Sie gelten nur für diese Arbeitsfläche, eine andere hat sie nicht.
settings-workspace-panel-presets-hint-before = Je ein eingerichtetes Panel, aus dem eigenen Menü eines Panels gespeichert und zurückgeholt über
settings-workspace-role-mini = Mini
settings-workspace-role-primary = Primär
settings-workspace-role-size = Fenstergröße
settings-workspace-section-assets = Dateien
settings-workspace-section-composition = Aufbau
settings-workspace-section-global-presets = Globale Vorlagen
settings-workspace-section-icons = Symbole
settings-workspace-section-layouts = Layouts
settings-workspace-section-panel-presets = Panel-Vorlagen
settings-workspace-section-workspaces = Arbeitsflächen
settings-workspace-tree-empty-slot = Leerer Slot
settings-workspace-tree-split = { $axis ->
        [rows] Zeilen
       *[columns] Spalten
    }
settings-workspace-tree-split-placed = { $place ->
        [top] Oben
        [middle] Mitte
        [bottom] Unten
        [left] Links
        [right] Rechts
        [row] Zeile { $n }
       *[column] Spalte { $n }
    }: { $axis ->
        [rows] Zeilen
       *[columns] Spalten
    }
settings-workspace-tree-tabs = Reiter
settings-workspace-tree-tabs-showing = Reiter, { $name } sichtbar
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Akustische Analyse
settings-analyze-nothing-scanned = Noch nichts eingelesen zum Analysieren
settings-common-active = Aktiv
settings-common-add = Hinzufügen
settings-common-analyze-missing = Fehlende analysieren
settings-common-built-in = Eingebaut
settings-common-cancel = Abbrechen
settings-common-clear = Leeren
settings-common-copy = Kopieren
settings-common-database = Datenbank
settings-common-delete = Löschen
settings-common-done = Fertig
settings-common-download = Herunterladen
settings-common-program-folders = Programmordner
    .description = Ordner, in denen vor PATH nach Programmen gesucht wird, getrennt wie in PATH. Trag hier den Homebrew-Ordner ein, wenn mit Homebrew installierte Programme als fehlend angezeigt werden
settings-common-remove = Entfernen
settings-common-rescan = Neu einlesen
settings-common-reveal = Zeigen
settings-common-show-card = Karte anzeigen
settings-common-stop = Stopp
settings-common-stopping = Stoppe...
settings-common-tags = Tags
settings-common-tracks-count = { $count } Titel
settings-common-use = Verwenden
settings-confirm-apply-body = Das ersetzt deine Layouts, Palette und dein Aussehen durch die der Arbeitsfläche.
settings-confirm-apply-imported-body = Sie ist in deinen Arbeitsflächen gespeichert. Sie jetzt anzuwenden ersetzt deine Layouts, Palette und dein Aussehen durch die der Arbeitsfläche.
settings-confirm-clear = Leeren
settings-confirm-clear-embeddings-body = Die Beschreibungen gehen und der Platz kommt zurück. Sie wiederzuhaben heißt, den Analysedurchgang über jeden Titel der Bibliothek laufen zu lassen.
settings-confirm-clear-embeddings-title = Leeren, was "{ $model }" beschrieben hat?
settings-confirm-clear-measured-bpm-body = Jedes von rox ermittelte Tempo geht zurück auf ungemessen; Zahlen aus den eigenen Tags deiner Dateien bleiben. Sie wiederzuhaben heißt, den Tempodurchgang über jeden dieser Titel laufen zu lassen.
settings-confirm-clear-measured-bpm-title = Die gemessenen Tempi leeren?
settings-confirm-intake = Neu setzen
settings-confirm-intake-body = Die Eingangsdaten deiner Bibliothek werden ersetzt und lassen sich nicht zurückholen. Änderungsdaten können sich geändert haben, seit ein Titel dazukam. Eine später bewertete oder getaggte Datei kann also ein späteres Datum bekommen.
settings-confirm-intake-title = Eingangsdatum für alle Titel neu setzen?
settings-confirm-overwrite-workspace-body = Das ersetzt die gespeicherte Arbeitsfläche durch den aktuellen Zustand.
settings-confirm-overwrite-workspace-title = Arbeitsfläche "{ $name }" überschreiben?
settings-confirm-remove-subsonic-body = Die Anmeldung wird vergessen und seine Titel verlassen die Bibliothek. Sie wiederzuhaben heißt, neu zu verbinden und abzugleichen; ausschalten behält sie stattdessen.
settings-confirm-remove-subsonic-title = "{ $name }" entfernen?
settings-library-remove-folder-body = Der Ordner und seine Titel verlassen die Bibliothek, die Dateien bleiben auf der Festplatte.
settings-confirm-delete-workspace-body = Das löscht die gespeicherte Arbeitsfläche und lässt das aktuelle Erscheinungsbild, wie es ist.
settings-confirm-delete-layout-body = Das löscht das gespeicherte Layout und lässt jedes Fenster, wie es ist.
settings-confirm-delete-panel-preset-body = Das löscht die gespeicherte Vorlage und lässt jedes Panel, wie es ist.
settings-confirm-delete-asset-body = Die Datei verlässt die Arbeitsfläche, und alles, was sie verwendet, verliert sie.
settings-dictionary-delete-body = Das löscht den Download von { $size } und behält, was damit schon romanisiert wurde.
settings-ffmpeg-delete-body = Das löscht den Download von { $size }. Zum Umwandeln von Dateien und Abspielen von Video-Covern wird danach ein anderes FFmpeg benötigt.
settings-mlmodels-delete-body = Das löscht den Download von { $size } und behält die Vektoren, die damit schon berechnet wurden.
settings-sidebar-data-folder = Datenordner
settings-sidebar-settings-file = Einstellungsdatei

## Menubar
menu-about = Über
menu-analyze-tempo = Tempo analysieren...
menu-application = Anwendung
menu-apply-layout = Layout auf dieses Fenster anwenden
menu-apply-workspace = Arbeitsfläche anwenden
menu-build-acoustic = Akustische Vektoren erstellen...
menu-chat = IRC
menu-close = Schließen
menu-composition = Aufbau
menu-console = Konsole
menu-design-mode = Entwurfsmodus
menu-discord = Discord
menu-empty-window = Leeres Fenster
menu-equalizer = Equalizer
menu-exit = Beenden
menu-fill-sort-names = Sortiernamen füllen...
menu-help = Hilfe
menu-pick-color = Farbe aufnehmen
menu-romanize-library = Bibliothek romanisieren...
menu-download-lyrics = Fehlende Songtexte herunterladen...
menu-find-duplicates = Duplikate finden...
menu-go-to-time = Zeit anspringen...
menu-tag-genres = Genres taggen...
menu-health = Bibliothekszustand
menu-power-search = Erweiterte Suche
menu-quick-play = Suche
menu-command-palette = Befehlspalette
menu-hide-menubar = Menüleiste ausblenden
menu-show-menubar = Menüleiste einblenden
menu-import-workspace = Arbeitsfläche importieren...
menu-export-workspace = Arbeitsfläche exportieren...
menu-browse-workspaces = Arbeitsflächen durchsuchen...
menu-restore-earlier-layout = Früheres Layout wiederherstellen
menu-earlier-layout = { $when } ({ $ago })
menu-library = Bibliothek
menu-measure-replaygain = ReplayGain messen...
menu-new-ellipsis = Neu...
menu-new-window = Neues Fenster
menu-new-window-from-layout = Neues Fenster aus Layout
menu-new-window-from-panel = Neues Fenster aus Panel
menu-no-layouts = Keine Layouts
menu-no-presets = Keine Vorlagen
menu-no-workspaces = Keine Arbeitsflächen
menu-os-decorations = Systemdekorationen
menu-overlay-shader = Overlay-Shader
menu-panel-built-in = Eingebaut
menu-panel-new = Neu...
menu-panel-no-layouts = Keine Layouts
menu-panel-no-presets = Keine Vorlagen
menu-panel-no-workspaces = Keine Arbeitsflächen
menu-panel-title = Menü
menu-panels = Panels
menu-panels-presets = Vorlagen
menu-pause = Pause
menu-playback = Wiedergabe
menu-remain-in-tray = Im Tray bleiben
menu-report-issue = Problem melden
menu-rescan-library = Bibliothek neu einlesen
menu-save-layout = Layout speichern
menu-save-workspace = Arbeitsfläche speichern
menu-section-analyze = Analysieren
menu-section-app = App
menu-section-interface = Oberfläche
menu-section-layouts = Layouts
menu-section-maintain = Pflegen
menu-section-listening = Hören
menu-section-session = Sitzung
menu-section-support = Support
menu-section-track = Titel
menu-section-sleep = Schlaf
menu-section-tuning = Abstimmung
menu-section-built-in-panels = Eingebaute Panels
menu-section-add-on-panels = Zusätzliche Panels
menu-section-saved = Gespeichert
menu-settings = Einstellungen
menu-signals = Signale
menu-song-theming = Songfarben
menu-stats = Statistiken
menu-recap = Zeitleisten
menu-tasks = Aufgaben
menu-update-available = Update verfügbar
menu-welcome = Willkommen
menu-window = Fenster
menu-workspace = Arbeitsfläche
menu-workspace-builtin-tag = Eingebaut

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = { $what } einblenden
native-menu-hide = { $what } ausblenden
native-menu-turn-on = { $what } einschalten
native-menu-turn-off = { $what } ausschalten
native-menu-about = Über { $what }
native-menu-check-updates = Nach Updates suchen...
native-menu-show-all = Alle einblenden

## Workspaces
workspace-apply-body = Das ersetzt das ganze Erscheinungsbild: Layouts, Palette, Aussehen.
workspace-apply-imported-body = Sie ist in deinen Arbeitsflächen gespeichert. Sie jetzt anzuwenden ersetzt das ganze Erscheinungsbild: Layouts, Palette, Aussehen.
workspace-apply-updated-versions = Version { $from } auf { $to }
workspace-apply-updated-version = Jetzt Version { $to }
workspace-apply-updated-body = Das Update ist über deine Kopie aus den Add-ons gespeichert. Es jetzt anzuwenden ersetzt den ganzen Look: Layouts, Palette, Erscheinungsbild. „Vorherigen Look wiederherstellen“ holt den zurück, den du jetzt hast.
workspace-applied-title = "{ $name }" angewendet
workspace-restored-title = "{ $name }" wiederhergestellt
workspace-applied-body = Der ersetzte Look bleibt bis zum nächsten Anwenden erhalten.
workspace-restore-previous = Vorherigen Look wiederherstellen
workspace-restore-earlier-failed = Dieses Layout ließ sich nicht wiederherstellen
workspace-refreshed-title = { $name } auf diese Version gebracht
workspace-refreshed-added = Hinzugefügt: { $names }.
workspace-refreshed-replaced = Aktualisiert: { $names }.
workspace-refreshed-removed = Entfernt: { $names }.
workspace-refreshed-undo = Rückgängig
workspace-refreshed-undo-failed = Das Update ließ sich nicht rückgängig machen
workspace-refreshed-part-colours = Farben
workspace-refreshed-part-appearance = Darstellung
workspace-refreshed-part-files = Dateien
workspace-refreshed-part-icons = Symbole
workspace-refreshed-part-signals = Signale
workspace-refreshed-part-backdrop-shader = Hintergrund-Shader
workspace-refreshed-part-backdrop-renderer = Hintergrund-Renderer
workspace-refreshed-part-main-layout = Hauptlayout
workspace-refreshed-part-mini-layout = Mini-Layout
workspace-refreshed-part-screen-shader = Bildschirm-Shader
settings-workspace-from-addons = Aus den Add-ons
settings-workspace-update-available = Update verfügbar
settings-workspace-previous = Das letzte Anwenden hat { $name } ersetzt. Er bleibt bis zum nächsten erhalten.
settings-workspace-previous-unnamed = Das letzte Anwenden hat einen Look ohne Namen ersetzt. Er bleibt bis zum nächsten erhalten.
workspace-apply-screen-shader-named = Legt den Overlay-Shader { $name } über das ganze Fenster.
workspace-apply-screen-shader-plain = Legt einen Overlay-Shader über das ganze Fenster.
workspace-apply-icons = { $count ->
    [one] Ersetzt ein eingebautes Symbol
   *[other] Ersetzt { $count } eingebaute Symbole
}
workspace-apply-shader-count = { $count ->
   *[other] Enthält { $count } Shader: { $names }
}
workspace-apply-shaders-approve-body = Sie freizugeben lässt sie auf diesem Rechner laufen. Ohne sie sieht es schlichter aus. Gespeichert bleiben sie in jedem Fall.
workspace-apply-shaders-plain-body = Ein Teil des Erscheinungsbilds entsteht durch Shader. Ohne sie sieht es schlichter aus. Gespeichert bleiben sie in jedem Fall.
workspace-byline-author = von { $author }
workspace-byline-version = Version { $version }
workspace-context-add-panel = Panel hinzufügen
workspace-dialog-apply = Anwenden
workspace-dialog-apply-title = "{ $name }" anwenden?
workspace-dialog-approve-apply = Freigeben und anwenden
workspace-dialog-cancel = Abbrechen
workspace-dialog-close = Schließen
workspace-dialog-close-title = "{ $name }" schließen?
workspace-dialog-convert-title = Dieses Layout in eine Leinwand umwandeln?
workspace-dialog-convert-one = Als ein Raster
workspace-dialog-convert-one-body = Als ein Raster behält das Layout, wie es ist, samt Trennlinien, in einem Raster, das du als Ganzes verschiebst und skalierst.
workspace-dialog-convert-each = Jede Gruppe als Element
workspace-dialog-convert-each-body = Jede Gruppe als Element macht aus jeder Reitergruppe ein eigenes Raster, dort, wo sie jetzt ist, zum Verschieben, Skalieren und Schichten für sich. Die Trennlinien zwischen den Gruppen fallen weg, also verschiebt das Skalieren einer Gruppe ihre Nachbarn nicht mehr.
workspace-dialog-convert-body = So oder so sehen die Panels gleich aus, bis du sie anordnest. Rückgängig machen geht nicht, also speichere das Layout vorher, wenn du es zurückhaben willst.
workspace-convert-already = Dieses Fenster ist schon eine Leinwand.
workspace-convert-empty = Hier gibt es nichts umzuwandeln: Dieses Fenster hat noch keine Panels.
workspace-export-body = Diese Angaben kommen in die Datei, also sieht sie jeder, der sie öffnet. Ein gespeicherter Arbeitsbereich behält sie auch.
workspace-export-body-once = Diese Angaben kommen in die Datei, also sieht sie jeder, der sie öffnet.
workspace-export-fork = Als eigene Version exportieren
    .description = Beginnt mit eigenen Angaben und nennt das Original. Ausgeschaltet bleiben Name und Angaben des Originals.
workspace-export-unnamed = Eine eigene Version braucht einen eigenen Namen.
workspace-export-name = Name
workspace-dialog-export = Exportieren
workspace-dialog-layout-name-placeholder = Layoutname
workspace-dialog-not-now = Jetzt nicht
workspace-dialog-overwrite = Überschreiben
workspace-dialog-overwrite-title = "{ $name }" überschreiben?
workspace-dialog-delete-title = "{ $name }" löschen?
workspace-dialog-remove-title = "{ $name }" entfernen?
workspace-dialog-save = Speichern
workspace-dialog-save-layout-title = Layout speichern
workspace-dialog-save-workspace-title = Arbeitsfläche speichern
workspace-dialog-with-shaders = Mit Shadern
workspace-dialog-without-shaders = Ohne Shader
workspace-dialog-workspace-name-placeholder = Name der Arbeitsfläche
workspace-drop-add-queue = Zur Warteschlange
workspace-drop-play-now = Jetzt abspielen
workspace-hint-or = oder
workspace-hint-then = dann
workspace-import = Importieren
workspace-launcher-hint = Füge dein erstes Panel hinzu, um loszulegen, oder wähle eine Vorlage unter Arbeitsfläche > Arbeitsfläche anwenden
workspace-launcher-need-help = Brauchst du Hilfe?
workspace-launcher-open-welcome = Das Willkommensfenster öffnen
workspace-launcher-title = Ein leeres Fenster
workspaces-window-title = Arbeitsflächen durchsuchen
workspaces-window-heading = Arbeitsflächen durchsuchen
workspaces-window-lead = Wähle eine aus, um sie anzuwenden. Arbeitsfläche > Früheres Layout wiederherstellen bringt zurück, was du hattest.
workspaces-window-count = { $count ->
    [one] { $count } Arbeitsfläche
   *[other] { $count } Arbeitsflächen
}
workspaces-window-shelf-all = Alle
workspaces-window-shelf-built-in = Eingebaut
workspaces-window-shelf-saved = Gespeichert
workspaces-window-find-placeholder = Arbeitsflächen suchen
workspaces-window-none = Keine passenden Arbeitsflächen
workspaces-window-tag-live = In Verwendung
workspaces-window-export = Exportieren
workspaces-window-delete = Löschen
workspaces-window-delete-ask = { $name } löschen?
workspaces-window-get-more = Mehr holen
workspace-layout-apply-body = Das ersetzt das aktuelle Layout dieses Fensters.
workspace-layout-overwrite-body = Das ersetzt das gespeicherte Layout durch das aktuelle.
workspace-layout-preset-restore-failed = Die Layout-Vorlage dieses Fensters ließ sich nicht wiederherstellen, also startet es leer.
workspace-layout-restore-failed = Das gespeicherte Layout ließ sich nicht wiederherstellen, also startet dieses Fenster leer.
workspace-mini-tip-back = Zurück zum vollen Layout
workspace-mini-tip-shrink = Auf den Mini-Player schrumpfen
workspace-overwrite-body = Das ersetzt die gespeicherte Arbeitsfläche durch das aktuelle Erscheinungsbild.
workspace-panel-locked-close-body = Dieses Panel ist festgeheftet. Es zu schließen nimmt es aus dem Layout.
workspace-trash-title = { $count ->
    [one] 1 Datei in den Papierkorb verschieben?
   *[other] { $count } Dateien in den Papierkorb verschieben?
}
workspace-trash-body = Dateien im Papierkorb verschwinden aus der Bibliothek und aus ihren Ordnern. Sie bleiben im Papierkorb des Systems, bis er geleert wird.
workspace-dialog-trash = In den Papierkorb
workspace-trash-done = { $count ->
    [one] 1 Datei in den Papierkorb verschoben
   *[other] { $count } Dateien in den Papierkorb verschoben
}
workspace-trash-failed = { $failed } von { $count } ließen sich nicht in den Papierkorb verschieben
workspace-trash-not-files = Nur Titel, die eine eigene Datei sind, lassen sich in den Papierkorb verschieben
workspace-save-current = Aktuelles speichern
workspace-screen-shader-hint-before = Schalte ihn jederzeit aus mit
workspace-workspace-restore-failed = Das Layout der Arbeitsfläche ließ sich nicht wiederherstellen, also startet dieses Fenster leer.

## Tasks window
tasks-acoustic-all-described = Alle { $count } eingelesenen Titel sind von { $label } beschrieben
tasks-acoustic-off = Beschreiben, wie Titel klingen, ist in den Einstellungen unter Bibliothek ausgeschaltet
tasks-acoustic-partial = { $label } beschreibt { $embedded } von { $total } eingelesenen Titeln
tasks-analyzing = Analysiere { $progress }
tasks-bake-writing = Schreibe Tags...
tasks-chip-count = { $count } Aufgaben
tasks-convert-starting = Starte ffmpeg...
tasks-converting = Wandle { $progress } um
tasks-count-of-total = { $done } von { $total }
tasks-embedding = Bette { $progress } ein
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } bei { $workers }
tasks-import-failed = Der letzte Import ist fehlgeschlagen: { $error }
tasks-import-reading = Lese die Liste der geliebten Titel...
tasks-import-unmatched = Für { $count } gab es keine Entsprechung in dieser Bibliothek
tasks-importing = Importiere { $progress }
tasks-job-acoustic = Akustische Analyse
tasks-job-convert = Audio umwandeln
tasks-job-loved-import = Geliebte Titel auf Last.fm
tasks-job-plays-import = Wiedergabezahlen auf Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Bibliotheksscan
tasks-job-tempo = Tempoanalyse
tasks-last-pass-stopped = Der letzte Durchgang hat gestoppt: { $reason }
tasks-last-run-finished = Letzter Lauf fertig, { $count } erledigt
tasks-last-run-stopped = Letzter Lauf nach { $count } gestoppt
tasks-library-busy = Die Bibliothek ist beschäftigt
tasks-library-scanning = Die Bibliothek wird eingelesen
tasks-measuring = Messe { $progress }
tasks-model-downloading = Ein Modell lädt noch herunter
tasks-no-library-window = Kein Bibliotheksfenster ist offen, also lässt sich das hier nicht starten
tasks-nothing-to-measure = Noch nichts eingelesen zum Messen
tasks-nothing-to-analyze = Noch nichts eingelesen zum Analysieren
tasks-rg-all-gain = Alle { $count } Titel haben eine Verstärkung zum Spielen
tasks-rg-partial = { $missing ->
    [one] { $missing } von { $total } Titeln hat keine Verstärkung
   *[other] { $missing } von { $total } Titeln haben keine Verstärkung
}
tasks-scan-folder-count = { $count ->
    [one] { $count } Ordner
   *[other] { $count } Ordner
}
tasks-scan-last-scanned = { $folders }, zuletzt vor { $ago } gescannt
tasks-scan-never-scanned = { $folders }, nie gescannt
tasks-scan-no-folders = Noch keine Ordner hinzugefügt. Füge einen in den Einstellungen unter Bibliothek hinzu
tasks-start-analyze-missing = Fehlende analysieren
tasks-start-measure-missing = Fehlende messen
tasks-start-rescan = Neu einlesen
tasks-stop = Stopp
tasks-stopping = Stoppe...
tasks-tempo-all = Alle { $count } Titel haben ein Tempo
tasks-tempo-counted = { $count ->
    [one] 1 Titel hat ein Tempo
   *[other] { $count } Titel haben ein Tempo
}
tasks-tempo-off = Ermitteln, wie schnell Titel laufen, ist in den Einstellungen unter Bibliothek ausgeschaltet
tasks-tempo-partial = { $missing ->
    [one] { $missing } von { $total } Titeln hat kein Tempo
   *[other] { $missing } von { $total } Titeln haben kein Tempo
}
tasks-tempo-refused = { $count ->
    [one] Bei 1 Titel konnte rox keinen Beat zählen
   *[other] Bei { $count } Titeln konnte rox keinen Beat zählen
}
tasks-timing = Zähle { $progress }
tasks-filling = Wird gefüllt { $progress }
tasks-job-sortnames = Sortiernamen
tasks-sortnames-all = Alle { $count } Interpreten haben einen Sortiernamen
tasks-sortnames-non-latin = , davon { $count } nicht in lateinischer Schrift, { $estimate }
tasks-sortnames-nothing = Noch nichts eingelesen zum Nachschlagen
tasks-sortnames-partial = { $missing } von { $total } Interpreten haben keinen Sortiernamen
tasks-start-fill-missing = Fehlende füllen
tasks-job-romanize = Romanisieren
tasks-reading-takes = , das Lesen dauert { $estimate }
tasks-romanize-all = { $count ->
    [one] Der eine Titel, das Album oder der Interpret hat einen Sortiernamen
   *[other] Alle { $count } Titel, Alben und Interpreten haben einen Sortiernamen
}
tasks-romanize-nothing = Noch nichts eingelesen zum Lesen
tasks-romanize-partial = { $missing } von { $total } Titeln, Alben und Interpreten haben keinen Sortiernamen
tasks-romanizing = Wird gelesen { $progress }
tasks-romanize-skipped = { $count } wurden mangels japanischem Wörterbuch übersprungen
tasks-romanize-skipping = { $kanji } davon sind Kanji und brauchen das japanische Wörterbuch unter Einstellungen > Bibliothek
tasks-start-romanize = Romanisieren
tasks-tip = Bibliotheksaufgaben öffnen
tasks-window-title = rox - Aufgaben
tasks-working-out-missing = Ermittle, was fehlt

## Stats window
stats-artist-chip = Interpret: { $artist }
stats-artist-clear = Zurück zu allem
stats-artists-aside = ein Klick schränkt die Seite darauf ein
stats-bars-daily = Tagesbalken, ein Klick öffnet den Tag
stats-bars-days = { $days }-Tage-Balken, ein Klick öffnet den Zeitraum
stats-bars-hourly = Stundenbalken, die nächste Ansicht
stats-bars-hours = { $hours }-Stunden-Balken, ein Klick öffnet den Tag
stats-bars-weekly = Wochenbalken, ein Klick öffnet die Woche
stats-bucket-days = { $from } bis { $to }
stats-bucket-hours = { $date }, { $from } bis { $to }
stats-bucket-listens = { $count ->
    [one] { $count } Hörvorgang ({ $date })
   *[other] { $count } Hörvorgänge ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = und { $rest }
stats-change-against = { $period ->
    [week] gegenüber der Woche davor
    [month] gegenüber den 30 Tagen davor
    [year] gegenüber dem Jahr davor
    [day] gegenüber dem Tag davor
   *[days] gegenüber den { $days } Tagen davor
}
stats-change-none = { $period ->
    [week] in der Woche davor nichts
    [month] in den 30 Tagen davor nichts
    [year] im Jahr davor nichts
    [day] am Tag davor nichts
   *[days] in den { $days } Tagen davor nichts
}
stats-chart-end-day = Mitternacht
stats-chart-start-all = Erstes Hören
stats-chart-start-month = Vor 30 Tagen
stats-chart-start-week = Vor 7 Tagen
stats-chart-start-year = Vor einem Jahr
stats-click-opens = Klick öffnet Statistik
stats-click-section = Klick
stats-count-menu = Anzahl
    .description = Über welchen zurückliegenden Zeitraum die Zahl Hörvorgänge zählt; die Liste beim Überfahren zeigt immer alle
stats-empty-all = Noch nichts gehört
stats-empty-range = In diesem Zeitraum nichts gehört
stats-empty-repeats = Kein Titel wurde in diesem Zeitraum mehr als einmal gehört
stats-headline-artist = { $artist }, { $range }
stats-library-aside = was du hast und nicht hörst
stats-library-held = { $tracks } Titel, { $size } im Speicher
stats-library-never = nie gespielt
stats-library-never-play = Zufällig abspielen
stats-library-once = einmal gespielt
stats-library-once-play = Noch eine Chance geben
stats-library-played = { $count ->
    [one] { $played } von { $tracks } Titel mindestens einmal gespielt
   *[other] { $played } von { $tracks } Titeln mindestens einmal gespielt
}
stats-library-quiet = { $count ->
    [one] Album seit einem Jahr nicht gehört
   *[other] Alben seit einem Jahr nicht gehört
}
stats-library-quiet-play = Eins abspielen
stats-measure-plays = Wiedergaben
stats-measure-time = Zeit
stats-now = Jetzt
stats-open = Statistik öffnen
stats-open-on-click = Bei Klick Statistik öffnen
    .description = Auf das Widget klicken, um das Statistikfenster zu öffnen, den vollständigen Hörverlauf
stats-play-these-tracks = Diese Titel abspielen
stats-play-this-track = Diesen Titel abspielen
stats-plays-count = { $count ->
    [one] { $count } Wiedergabe
   *[other] { $count } Wiedergaben
}
stats-range-all = Gesamtzeit
stats-range-all-short = Gesamt
stats-range-day-short = Tag
stats-range-month = Dieser Monat
stats-range-month-short = Monat
stats-range-span = { $from } bis { $to }
stats-range-today = Heute
stats-range-week = Diese Woche
stats-range-week-short = Woche
stats-range-year = Dieses Jahr
stats-range-year-short = Jahr
stats-rank-new = neu
stats-readout-section = Anzeige
stats-section-albums-by = Top-Alben von { $artist }
stats-section-alongside = Daneben gehört
stats-section-genres-of = Top-Genres bei { $artist }
stats-section-last-listens = Zuletzt im Zeitraum gehört
stats-section-library = Deine Bibliothek
stats-section-listens = Hörvorgänge
stats-section-listens-over-time = Hörvorgänge über die Zeit
stats-section-recent-listens = Zuletzt gehört
stats-section-time = Hörzeit
stats-section-time-over-time = Hörzeit im Verlauf
stats-section-top-albums = Top-Alben
stats-section-top-artists = Top-Interpreten
stats-section-top-genres = Top-Genres
stats-section-top-playlists = Top-Playlists
stats-section-top-stations = Top-Sender
stats-section-top-tracks = Top-Titel
stats-section-tracks-by = Top-Titel von { $artist }
stats-show-change = Veränderung anzeigen
    .description = Ein Chip dafür, wie der Zeitraum gegen den davor steht, hoch oder runter; vor Gesamtzeit liegt nichts
stats-show-number = Zahl anzeigen
    .description = Die Anzahl neben das Symbol zeichnen; ausgeschaltet bleibt ein nacktes Symbol, die Zahlen kommen beim Überfahren
stats-since = seit { $date }
stats-station-no-songs = In diesem Zeitraum keine Songtitel gehört
stats-title = Statistik-Widget
stats-tooltip-listens = Hörvorgänge
stats-unknown-row = Nicht in deiner Bibliothek; spiele es im Verlauf-Panel ab
stats-window-title = rox - Statistik

## Die Zeitleisten: ein Kalenderjahr Hören auf einer Seite

recap-all-headline = Seit { $year } hast du { $time } Musik gehört
recap-all-rows = Eine Linie pro Jahr
recap-all-rows-sub = klick auf ein Jahr, um es zu öffnen
recap-all-years = Alle Jahre
recap-arrivals = Neuzugänge
recap-arrivals-sub = Alben in der Reihenfolge, in der sie dazukamen
recap-breadth = Bandbreite
recap-breadth-albums = Alben
recap-breadth-artists = Interpreten
recap-breadth-before = { $count } im Jahr { $year }
recap-breadth-mark = Die Markierung zeigt, wo { $year } stand
recap-breadth-songs = Songs
recap-breadth-sub = wie viel verschiedene Musik
recap-card-day = Längster Tag
recap-card-hour = Stärkste Stunde
recap-card-measured = Gemessen vs. geschätzt
recap-card-month = Stärkster Monat
recap-card-new = Zum ersten Mal gehört
recap-card-weekday = Stärkster Wochentag
recap-click-play = Klick zum Abspielen
recap-clock = Hör-Uhr
recap-clock-usual = Sonst { $hour }
recap-colours = Genrefarben
recap-colours-shift = Versatz
recap-colours-spectrum = Spektrum
recap-colours-tonal = Tonal
recap-copy = Bild kopieren
recap-day-headline = Am { $day } hast du { $time } Musik gehört
recap-day-longest = Der längste Tag { $year }
recap-days = Tag für Tag
recap-days-hint = Klick auf einen Tag, um ihn zu öffnen
recap-days-sub = jeder Tag in der Farbe dessen, dem er gehörte
recap-decade = { $year }er
recap-decade-unknown = Unbekannt
recap-decades = Musik nach Jahrzehnt
recap-decades-sub = wann das Gehörte erschienen ist
recap-empty = Noch nichts gehört
recap-eras = Phasen
recap-eras-sub = wem das Jahr gehörte, und wann
recap-estimated = { $time } mit der Länge des Titels gezählt
recap-genres = Genres im Jahresverlauf
recap-genres-hint = Klick auf einen Monat, um ihn zu öffnen
recap-genres-sub = woraus die Monate bestanden
recap-habit-concentration = Konzentration
recap-habit-concentration-means = Zeit mit deinen zehn meistgehörten Interpreten
recap-habit-consistency = Beständigkeit
recap-habit-consistency-means = Tage, an denen du etwas gehört hast
recap-habit-discovery = Entdeckung
recap-habit-discovery-means = Zeit mit Songs, die neu für dich waren
recap-habit-replay = Wiederholung
recap-habit-replay-means = Wiedergaben, die Wiederholungen waren
recap-habit-variance = Schwankung
recap-habit-variance-means = Wie ungleich die Tage waren
recap-habits = Fingerabdruck
recap-habits-hint = Beständigkeit: Tage, an denen du etwas gehört hast. Entdeckung: Zeit mit Songs, die neu für dich waren. Schwankung: wie ungleich die Tage waren. Konzentration: Zeit mit deinen zehn meistgehörten Interpreten. Wiederholung: Wiedergaben, die Wiederholungen waren.
recap-headline = { $year } hast du { $time } Musik gehört
recap-hours = Stunde für Stunde
recap-image-failed = Das Bild konnte nicht erstellt werden: { $error }
recap-lifelines = Lebenslinien
recap-lifelines-sub = zuerst gehört, zuletzt gehört und der Höhepunkt
recap-measured = { $time } beim Abspielen gemessen
recap-moment-arrival = { $songs ->
    [one] { $artist } kommt dazu: { $songs } Titel an einem Tag, noch nie gehört
   *[other] { $artist } kommt dazu: { $songs } Titel an einem Tag, keiner davon je gehört
}
recap-moment-first = Der erste Titel des Jahres: { $title } von { $artist }
recap-moment-longest = Der längste Tag: { $time }
recap-moment-return = { $months ->
    [one] { $artist } ist nach { $months } Monat Pause zurück
   *[other] { $artist } ist nach { $months } Monaten Pause zurück
}
recap-moment-return-years = { $years ->
    [one] { $artist } ist nach { $years } Jahr Pause zurück
   *[other] { $artist } ist nach { $years } Jahren Pause zurück
}
recap-moment-whole = { $times ->
    [one] { $album } von Anfang bis Ende gehört
   *[other] { $album } { $times }-mal von Anfang bis Ende gehört
}
recap-moments = Momente
recap-moments-sub = mit Datum, und jeder lässt sich noch einmal abspielen
recap-month-busiest = Der aktivste Monat { $year }
recap-month-headline = Im { $month } hast du { $time } Musik gehört
recap-month-of-year = { $month } { $year }
recap-month-share = { $share } von { $year }
recap-new-artists = { $count ->
    [one] { $count } neuer Künstler
   *[other] { $count } neue Künstler
}
recap-new-songs = { $count ->
    [one] { $count } neuer Song
   *[other] { $count } neue Songs
}
recap-open = Zeitleisten
recap-replay = Noch einmal abspielen
recap-replay-day = Den Tag noch einmal abspielen
recap-replay-nothing = Nichts von damals ist zum Abspielen in der Bibliothek
recap-replay-week = Die Woche noch einmal abspielen
recap-ridges = Eine Linie pro Woche, Januar hinten und Dezember vorn, Montag bis Sonntag von links nach rechts, sie steigt mit den gehörten Stunden
recap-ridges-hint = Zeig auf eine Linie, um zu sehen, was du in der Woche gehört hast, und klick, um sie zu öffnen
recap-ridges-rows = Eine Zeile pro Woche, Januar oben und Dezember unten, Montag bis Sonntag von links nach rechts, kräftiger, je mehr du gehört hast
recap-ridges-rows-hint = Zeig auf eine Zeile, um zu sehen, was du in der Woche gehört hast, und klick, um sie zu öffnen
recap-save = Bild speichern
recap-sittings-hint = Jeder Block ist eine Sitzung, und ein Klick spielt ab dort noch einmal ab
recap-style = Stil
recap-style-plate = Platte
recap-style-poster = Poster
recap-style-print = Druck
recap-style-vector = Vektor
recap-style-wire = Draht
recap-taste = Wie sich dein Geschmack bewegt hat
recap-taste-hint = Jedes Jahr ist gleich hoch gezeichnet, so zeigt auch ein ruhiges Jahr, woraus es bestand
recap-taste-sub = die Zeit jedes Jahres nach Genre, als Anteil an diesem Jahr
recap-thats = Das macht { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Dein übliches Jahr
recap-weeks = Woche für Woche
recap-window-title = rox - Zeitleisten
recap-week = { $from } bis { $to }
recap-week-busiest = Die aktivste Woche { $year }
recap-week-click = Klick, um diese Woche zu öffnen
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, vor allem { $artist }
recap-week-days-sub = jede Stunde kräftiger, je mehr du gehört hast
recap-week-headline = In dieser Woche hast du { $time } Musik gehört
recap-week-most = Diese Woche am meisten gehört
recap-week-nothing = Aus dieser Woche ist nichts in der Bibliothek, das sich abspielen lässt
recap-week-quiet = Nichts gehört
recap-week-song = { $title } von { $artist }
recap-year-label = Jahr
stats-export-range = Hörverlauf exportieren: { $range }
stats-export-artist = Nur { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Der Hörverlauf ließ sich nicht exportieren

## Begrüßungs-Panel und die Karten des Statistik-Widgets

greeting-afternoon = Guten Tag
greeting-afternoon-from = Nachmittag ab
    .description = Die Stunde, ab der die Nachmittagsbegrüßung gilt
greeting-evening = Guten Abend
greeting-evening-from = Abend ab
    .description = Die Stunde, ab der die Abendbegrüßung gilt
greeting-hours-section = Uhrzeiten
greeting-morning = Guten Morgen
greeting-morning-from = Morgen ab
    .description = Die Stunde auf der Uhr dieses Computers, ab der die Morgenbegrüßung gilt
greeting-night = Noch wach?
greeting-night-from = Nacht ab
    .description = Die Stunde, ab der die Nachtbegrüßung gilt. Zwei Begrüßungen auf derselben Stunde lassen die frühere aus
greeting-show-totals = Bibliothekssummen anzeigen
    .description = Eine Zeile unter der Begrüßung mit den Titeln, Alben, Interpreten und der Gesamtdauer der Bibliothek
greeting-text-section = Text
greeting-text-size = Textgröße
greeting-title = Begrüßung
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Kartensymbole
    .description = Ein Symbol neben der Beschriftung jeder Karte
stats-card-none = Noch nichts
stats-card-plays = Wiedergaben
stats-card-top-album = Top-Album
stats-card-top-artist = Top-Interpret
stats-cards-section = Karten
stats-layout = Anordnung
    .description = Kompakt zeigt Symbol und Zahl in einer Zeile; Karten zeichnet jeden Wert als Karte in einer Reihe, die umbricht
stats-layout-cards = Karten
stats-layout-compact = Kompakt

## Den Hörverlauf leeren: die Rückfrage, die sowohl das Statistikfenster
## als auch die Speicherseite stellen, und die Zahl in ihren Zeilen.

listens-clear-body = { $imported } von { $total } Hörvorgängen stammen aus einem Last.fm-Import: mit Datum, wo das Konto eines wusste, über die Jahre verteilt, wo nur eine Wiedergabezahl übrig war. Nur diese zu leeren behält, was rox selbst mitbekommen hat; alles zu leeren lässt die Bibliothek ohne jede Aufzeichnung zurück.
listens-clear-body-plain = { $listens }, keiner davon aus einem Import: rox hat jeden einzelnen selbst mitbekommen. Leeren lässt die Bibliothek ohne jede Aufzeichnung zurück.
listens-clear-button = Verlauf leeren
listens-clear-everything = Alles leeren
listens-clear-imported = Importierte leeren
listens-clear-title = Den Hörverlauf leeren?
listens-count = { $count ->
    [one] { $count } Hörvorgang
   *[other] { $count } Hörvorgänge
}

## Library health window

health-caption-art = { $albums } von { $total }, { $tracks }
health-caption-duplicates = { $groups } auf { $tracks }
health-caption-formats = { $unwritable } von { $total }
health-caption-gaps = { $albums } von { $total }
health-caption-missing = { $missing } fehlend von { $total }
health-caption-sort = Albuminterpreten { $album_artists }, Alben { $albums }, Titel { $titles }
health-caption-split = { $tagged } getaggt, { $measured } gemessen, { $missing } fehlend
health-caption-split-refused = { $tagged } getaggt, { $measured } gemessen, { $missing } fehlend, { $refused } ohne Beat
health-checks-menu = Gezählte Tags
    .description = Welche der fünf Kern-Tags die Anzeige zählt; die Liste beim Überfahren zeigt immer alle
health-click-opens = Klick öffnet Bibliothekszustand
health-click-section = Klick
health-complete = Nichts fehlt
health-count-groups = { $count ->
    [one] { $count } Gruppe
   *[other] { $count } Gruppen
}
health-desc-acoustic = Titel ohne akustischen Fingerabdruck, für sie lässt sich also nichts Ähnlichklingendes finden.
health-desc-art = Alben ohne Cover, weder in den Dateien eingebettet noch als Bild daneben.
health-desc-duplicates = Gruppen von Titeln mit gleichem Interpreten, gleichem Titel und ungefähr gleicher Länge.
health-desc-gaps = Alben, deren Titelnummern eine Nummer überspringen oder bei denen ein Titel gar keine hat.
health-desc-genre = Titel, deren Dateien kein Genre tragen.
health-desc-rating = Titel, die du noch nicht bewertet hast.
health-desc-replaygain = Titel ohne Lautheitsmessung, sie spielen also lauter oder leiser als der Rest.
health-desc-sort-names = Wie viele Namen einen Sortiernamen tragen, also die Schreibweise, die über die alphabetische Einordnung entscheidet.
health-desc-tempo = Titel ohne Tempo, und genau das lesen Sortieren und Abgleichen nach BPM.
health-desc-writable = Titel in Formaten, die rox lesen, aber nicht mit Tags beschreiben kann. Eine seltene Variante fragmentierter MP4-Dateien verweigert das Schreiben ebenfalls und ist hier nicht mitgezählt.
health-desc-year = Titel ohne Erscheinungsjahr.
health-drill = Diese anzeigen
health-fix-analyze = Fehlende analysieren
health-fix-duplicates = Duplikate öffnen
health-fix-genres = Genres taggen
health-fix-measure = Fehlende messen
health-fix-fill = Fehlende füllen
health-measuring-art = Prüfe Album-Cover, { $done } von { $total }
health-measuring-duplicates = Gleiche Duplikate ab
health-measuring-formats = Lese Dateiformate
health-measuring-gaps = Prüfe Titelnummern
health-open = Bibliothekszustand öffnen
health-open-on-click = Bei Klick Bibliothekszustand öffnen
    .description = Auf das Widget klicken, um das Fenster mit dem Bibliothekszustand zu öffnen, wo die Abdeckung aufgeschlüsselt wird
health-overview-complete = { $complete } von { $total } vollständig getaggt
health-overview-missing = { $missing } fehlend
health-readout-section = Anzeige
health-running = Läuft
health-section-audio = Audio
health-section-files = Dateien und Struktur
health-section-overview = Übersicht
health-section-tags = Tags
health-show-percent = Prozentsatz anzeigen
    .description = Die Abdeckung neben das Symbol zeichnen; ausgeschaltet bleibt ein nacktes Symbol, die Zahlen kommen beim Überfahren
health-tile-acoustic = Akustische Vektoren
health-tile-album = Album
health-tile-art = Album-Cover
health-tile-artist = Interpret
health-tile-duplicates = Duplikate
health-tile-gaps = Album-Lücken
health-tile-genre = Genre
health-tile-rating = Bewertung
health-tile-replaygain = ReplayGain
health-tile-sort-names = Sortiernamen
health-tile-tempo = Tempo
health-tile-writable = Nicht unterstützt
health-tile-year = Jahr
health-tile-title = Titel
health-tooltip-missing = Fehlende Tags
health-waiting = Wartet
health-widget-title = Zustands-Widget
health-window-title = rox - Bibliothekszustand

## Power search window

power-search-open = In erweiterter Suche öffnen
power-search-hide-column = Spalte ausblenden
power-search-save = Speichern als
search-seed-caption = { $source }: { $count }
search-window-title = rox - Erweiterte Suche

## About window
about-back = Zurück
about-check-failed = GitHub war nicht erreichbar
about-check-for-updates = Nach Updates suchen
about-checking = Suche...
about-download = Herunterladen
about-downloading = Lade herunter... { $percent } %
about-get-it = Holen
about-license-lead = rox ist freie Software unter der GNU AGPLv3. Der Quelltext liegt auf
about-major-backup = Von jeder Datei, die es ändert, bleibt eine Kopie im Ordner backup/{ $current } deines Datenordners.
about-major-candidate = Dies ist ein Release Candidate.
about-major-confirm = Herunterladen und installieren
about-major-converts = v{ $version } wandelt deine Einstellungen, Arbeitsflächen und Bibliothek in ein neues Format um, das rox v{ $major } nicht lesen kann.
about-major-elsewhere = v{ $version } ist eine neue Hauptversion. Sie wird aus dem letzten Release von rox v{ $major } installiert.
about-major-update = Auf v{ $version } aktualisieren
about-notice-lead = Diesem Programm sollte eine Kopie der Lizenz beiliegen. Falls nicht, siehe
about-release-notes = Versionshinweise
about-restart-now = Jetzt neu starten
about-third-party = Lizenzen Dritter
about-up-to-date = Du hast die neueste Version
about-update-failed = Das Update ist fehlgeschlagen: { $error }
about-version-available = Version { $version } ist verfügbar
about-version-ready = Version { $version } ist bereit
about-window-title = rox - Über

## FFmpeg setup window

ffmpeg-setup-open = FFmpeg einrichten...
ffmpeg-setup-title = FFmpeg einrichten
ffmpeg-setup-about = rox nutzt FFmpeg, um Dateien umzuwandeln und Video-Cover abzuspielen.
ffmpeg-setup-missing = Es ist auf diesem Computer nicht installiert.
ffmpeg-setup-set-path = Das in den Einstellungen gesetzte FFmpeg läuft nicht: { $path }. Ein Download leert diese Einstellung.
ffmpeg-setup-label-download = Download
ffmpeg-setup-label-from = Von
ffmpeg-setup-label-license = Lizenz
ffmpeg-setup-label-folder = Speicherort
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } auf der Festplatte)
ffmpeg-setup-from-imageio = { $host }, gepackt vom Projekt imageio
ffmpeg-setup-from-riedl = { $host }, gebaut von Martin Riedl
ffmpeg-setup-license = GPL Version 3 oder neuer
ffmpeg-setup-choose = Datei auswählen...
ffmpeg-setup-testing = Prüfe, ob die Datei läuft
ffmpeg-setup-downloading = Lade FFmpeg herunter: { $done } von { $total }
ffmpeg-setup-wrong-file = Die heruntergeladene Datei ist nicht die, die rox erwartet, und wurde deshalb gelöscht. Es wurde nichts installiert.
ffmpeg-setup-wont-run = FFmpeg wurde heruntergeladen, läuft auf diesem System aber nicht und wurde deshalb gelöscht.
ffmpeg-setup-failed = FFmpeg konnte nicht heruntergeladen werden: { $reason }
ffmpeg-setup-no-build = Für dieses System gibt es keinen FFmpeg-Download. Installiere FFmpeg selbst oder wähle die Datei aus.
ffmpeg-setup-ready = FFmpeg ist bereit.

## Licenses window

licenses-none-match = Nichts passt zur Suche.
licenses-repository = Repository
licenses-search = Nach Name oder Lizenz suchen
licenses-source = Quelle
licenses-unnamed = Keine Lizenz angegeben
licenses-window-title = rox - Lizenzen

## Launch failures
launch-window-failed = rox konnte sein Fenster nicht öffnen: { $reason }. Prüfe, ob rox in einer Desktop-Sitzung gestartet wurde.
launch-no-display = rox hat keinen Bildschirm, auf dem es ein Fenster öffnen kann: weder WAYLAND_DISPLAY noch DISPLAY ist gesetzt. Starte rox innerhalb einer Desktop-Sitzung.
launch-no-wayland = rox konnte den Wayland-Compositor unter { $socket } nicht erreichen. Prüfe, ob die Desktop-Sitzung läuft und WAYLAND_DISPLAY ihren Socket nennt.
launch-no-wayland-x11 = DISPLAY ist ebenfalls gesetzt: entferne WAYLAND_DISPLAY, um rox stattdessen unter X11 zu starten.
launch-no-x11 = rox konnte keine Verbindung zum X11-Display { $display } herstellen: { $reason }. Prüfe, ob der X-Server läuft und dieser Benutzer sich verbinden darf.
launch-no-gpu = rox konnte den Grafiktreiber nicht starten: { $reason }. Prüfe, ob ein Vulkan-Treiber für diese GPU installiert ist.
launch-not-answering = rox läuft bereits mit diesem Datenordner, hat aber nicht innerhalb von 5 Sekunden geantwortet. Wenn sein Fenster nicht mehr reagiert, schließe es oder beende den Prozess und starte rox dann neu.
launch-not-answering-pid = Seine Prozess-ID ist { $pid }.
launch-consent-title = Diese Daten für rox v2 umwandeln?
launch-consent = v{ $version } hat diesen Datenordner zuletzt benutzt.
launch-consent-copies = Zuerst kopiert rox die Dateien von v{ $version } in den Ordner backup/{ $version } im Datenordner.
launch-consent-changes = Dann wandelt es deine Einstellungen, Arbeitsflächen und Bibliothek in ein neues Format um, das rox v1 nicht lesen kann.
launch-consent-convert = Umwandeln
launch-consent-no-window = rox braucht ein Fenster, um das zu fragen. Nichts wurde geändert.
launch-refused-older-title = Diese Daten brauchen zuerst v{ $version }
launch-refused-older = rox v2 öffnet Daten, die v{ $version } gespeichert hat. Dieser Datenordner wurde zuletzt von einer älteren Version benutzt. Aktualisiere auf v{ $version }, öffne es einmal und starte dann rox v2 erneut. Keine deiner Daten wurde verändert.
launch-refused-older-files = rox v2 öffnet Daten, die v{ $version } gespeichert hat. Einige Dateien in diesem Datenordner stammen von einer älteren Version. Öffne ihn einmal mit v{ $version } und starte dann rox v2 erneut. Keine deiner Daten wurde verändert.
launch-refused-older-stamped = rox v2 öffnet Daten, die v{ $version } gespeichert hat. Dieser Datenordner wurde zuletzt von v{ $found } benutzt. Aktualisiere auf v{ $version }, öffne es einmal und starte dann rox v2 erneut. Keine deiner Daten wurde verändert.
launch-refused-newer-title = Diese Daten stammen von einem neueren rox
launch-refused-newer = Eine neuere Version von rox hat diesen Datenordner gespeichert. Aktualisiere rox, um ihn zu öffnen. Keine deiner Daten wurde verändert.
launch-refused-backup-title = rox konnte deine Daten nicht sichern
launch-refused-backup = Bevor rox v2 etwas ändert, kopiert es die Dateien, die v{ $version } hinterlassen hat, nach backup/{ $version } im Datenordner. Diese Kopie ist fehlgeschlagen: { $reason }. Keine deiner Daten wurde verändert.
launch-refused-stamp-title = rox v2 konnte diesen Datenordner nicht übernehmen
launch-refused-stamp = rox v2 hat deine Dateien von v{ $version } nach backup/{ $version } kopiert, konnte dann aber seine eigene Markierung nicht in den Datenordner schreiben. Das Schreiben ist fehlgeschlagen: { $reason }. Nichts wurde umgewandelt. Prüfe, ob in den Ordner geschrieben werden kann, und starte rox v2 erneut.
launch-refused-running-title = Beende zuerst das ältere rox
launch-refused-running = Ein älteres rox läuft mit diesem Datenordner. Beende es und starte dann rox v2. Keine deiner Daten wurde verändert.
launch-refused-folder = Datenordner: { $folder }
launch-open-folder = Ordner öffnen
launch-refused-get = v{ $version } holen
launch-refused-get-latest = Das neueste rox holen
launch-refused-quit = Beenden

## Welcome window
welcome-add-folder = Ordner hinzufügen
welcome-and = und
welcome-back = Zurück
welcome-card-menubar-title = Menüleiste
welcome-card-music-title = Musik
welcome-card-panels-title = Panels
welcome-card-playback-title = Wiedergabe
welcome-card-rearranging-title = Umräumen
welcome-card-settings-title = Einstellungen
welcome-close = Schließen
welcome-design-mode-note = Im Entwurfsmodus kannst du Panels hinzufügen und verschieben. Schalte ihn mit dem Knopf ganz links in der Menüleiste ein.
welcome-done = Fertig
welcome-drop-note = Lass es auf der Kante eines Panels fallen, um dort zu teilen, in der Mitte für eine gemeinsame Reitergruppe, oder außerhalb des Fensters für ein eigenes Fenster.
welcome-key-left-click = Linksklick
welcome-key-middle-mouse = Mittlere Maustaste
welcome-layout-note = Speichere eine Anordnung als Layout; eine Arbeitsfläche bündelt Layouts und Palette zu einem teilbaren Erscheinungsbild.
welcome-menu-add = Zum App-Menü hinzufügen
welcome-menu-failed = Der Menüeintrag konnte nicht angelegt werden
welcome-menu-not-now = Jetzt nicht
welcome-menu-note = Ein AppImage registriert sich nicht selbst. Das legt einen Starter-Eintrag und die Zuordnungen für Audiodateien an; außerhalb deines Home-Ordners ändert sich nichts.
welcome-menu-title = rox zum App-Menü hinzufügen?
welcome-menubar-after = zweimal, um sie oben zu lassen.
welcome-menubar-before = Bei versteckter Menüleiste halte
welcome-menubar-mid = und sie schwebt zurück über das Dock, oder tippe
welcome-music-note = rox liest ihn in die Bibliothek ein und die Dateien bleiben, wo sie sind. Weitere Ordner fügst du in den Einstellungen unter Bibliothek hinzu.
welcome-next = Weiter
welcome-or = oder
welcome-panels-note = Jede Fläche ist ein Panel.
welcome-pick-color-after = und klicke auf etwas, um seine Farbe zu ändern.
welcome-pick-color-before = Halte dabei
welcome-playback-after = spulen.
welcome-playback-before = schaltet die Wiedergabe um;
welcome-quickplay-after = und er läuft.
welcome-quickplay-before = öffnet die Suche: tippe einen Titel, drücke
welcome-rearrange-after = irgendwo im Panel, um es zu bewegen.
welcome-rearrange-before = Zieh einen Reiter, oder halte
welcome-settings-hint-after = öffnet die Einstellungen: Palette, Transparenz und Verhalten.
welcome-shelf-caption = Eines zu wählen ersetzt das Erscheinungsbild des Hauptfensters und schließt die Tour. Dieses Fenster gibt es jederzeit unter Hilfe > Willkommen.
welcome-stage-lead-quick-start = Wähle eine Arbeitsfläche, und das Hauptfenster wechselt zu ihr: Layouts, Palette, das ganze Erscheinungsbild.
welcome-stage-lead-welcome = Foobar, wenn es in 20XX gebaut worden wäre.
welcome-stage-title-quick-start = Schnellstart
welcome-stage-title-welcome = Willkommen bei rox
welcome-step-hint-after = , oder den Tasten unten.
welcome-step-hint-before = Blättere durch mit
welcome-tile-by = von { $author }
welcome-tour-intro = Eine kurze Tour, wo die Musik hereinkommt und wo das Erscheinungsbild eingestellt wird. Sie endet am Regal der mitgelieferten Arbeitsflächen, je ein Klick.
welcome-window-title = rox - Willkommen

## Console window
console-clear = Leeren
console-copy = Kopieren
console-empty-filtered = Nichts auf diesen Stufen
console-empty-none = Noch nichts protokolliert
console-export = Exportieren
console-export-all = Alles
console-export-minutes = { $minutes ->
    [one] Letzte Minute
   *[other] Letzte { $minutes } Minuten
}
console-filter-error = Fehler
console-filter-info = Info
console-filter-warn = Warnung
console-follow = Folgen
console-line-count = { $count ->
    [one] { $count } Zeile
   *[other] { $count } Zeilen
}
console-open-button = Konsole öffnen
console-reveal = Zeigen
console-window-title = rox - Konsole

## Signals window
signals-intro = Ein Signal macht aus der Musik eine Zahl zwischen 0 und 1, die Dinge auf dem Bildschirm bewegen kann. Wähle, worauf es reagiert:
signals-no-library = Es ist kein Bibliotheksfenster offen, also zeigen diese kein Audio. Änderungen werden trotzdem gespeichert.
signals-use = Um ein Signal zu nutzen, klicke mit rechts auf einen Wert im Inspektor der Leinwand oder füge in den Einstellungen eines Shader-Panels eine Route hinzu. Änderst du ein Signal hier, ändert sich alles, was ihm folgt.
signals-window-title = rox - Signale

## Equaliser
eq-analyzer-bars = Balken
eq-analyzer-off = Keine Analyse
eq-analyzer-wave = Welle
eq-band-badge = Band-Plakette
    .description = Anzeigen, wie viele Bänder nicht flach stehen, auf einer Plakette über dem Symbol
eq-band-label = Band { $number }
eq-click-nothing = Nichts
eq-click-open = Öffnen
eq-click-section = Klick
    .description = Was ein Klick tut: das Equalizer-Fenster öffnen, oder die ganze Kurve an Ort und Stelle ein- und ausschalten
eq-click-toggle = Umschalten
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Kopfhörer oder In-Ears suchen (z. B. HD 600, AirPods, Zero)...
autoeq-search = AutoEq durchsuchen
autoeq-searching = AutoEq wird durchsucht...
autoeq-loading = AutoEq-Datenbank wird geladen
autoeq-none = Keine Kopfhörerprofile stimmen mit „{ $text }“ überein
autoeq-failed = AutoEq-Fehler: { $reason }
autoeq-apply = Anwenden
autoeq-applied = Angewendet
autoeq-import-file = Voreinstellungsdatei importieren
autoeq-save = Speichern
autoeq-saved = Gespeichert
autoeq-saved-info = Gespeichert als „{ $name }“
autoeq-save-failed = Voreinstellungsdatei konnte nicht geschrieben werden
autoeq-applied-info = Angewendet: { $name } ({ $source })
autoeq-applied-info-preamp = Angewendet: { $name } ({ $source }), Vorverstärkung { $db } dB
autoeq-imported-info = Importiert: { $name }
autoeq-imported-info-preamp = Importiert: { $name }, Vorverstärkung { $db } dB
autoeq-read-failed = Datei konnte nicht geöffnet werden: { $reason }
autoeq-parse-failed = Profil konnte nicht gelesen werden: { $reason }
autoeq-import-untitled = Eigenes Profil
eq-convolver-spatial = Räumlich
eq-convolver-profile-label = Profil
eq-convolver-no-file = Keine IR geladen (Integrierter Crossfeed)
eq-convolver-load = IR laden...
eq-convolver-clear = Löschen
eq-convolver-mode-label = Modus
eq-convolver-mode-virtual-stereo = Virtuelles Stereo
eq-convolver-mode-surround-71 = Surround 7.1
eq-convolver-wet-label = Wet-Mix
eq-convolver-width-label = Breite
eq-convolver-crossfeed-label = Crossfeed
eq-convolver-gain-label = Gain
eq-convolver-speakers-title = Lautsprecher-Pegel
eq-convolver-reset = Zurücksetzen
eq-convolver-fl = Vorne L
eq-convolver-fr = Vorne R
eq-convolver-fc = Center
eq-convolver-sl = Seite L
eq-convolver-sr = Seite R
eq-convolver-bl = Hinten L
eq-convolver-br = Hinten R
eq-convolver-layout-hesuvi = HeSuVi 14-Kanal-HRIR
eq-convolver-layout-true-stereo = True Stereo (4-Kanal)
eq-convolver-layout-stereo = Stereo (2-Kanal)
eq-convolver-layout-mono = Mono (1-Kanal)
eq-convolver-layout-generic = Mehrkanal-IR
eq-convolver-error-load = Impulsantwort konnte nicht geladen werden: { $reason }
eq-flatten = Flach stellen
eq-freq-label = Freq
eq-gain-label = Gain
eq-heading = Equalizer
eq-help-text = Zieh ein Band, um es zu bewegen, scroll darüber, um es breiter oder schmaler zu machen. Die Verarbeitung läuft vor dem Puffer, der die Soundkarte versorgt, also braucht eine Änderung etwa 120 ms bis zu den Lautsprechern, solange dieses Fenster offen ist.
eq-hint-off = Klick zum Ausschalten
eq-hint-on = Klick zum Einschalten
eq-hint-open = Klick, um den Equalizer zu öffnen
eq-open = Equalizer öffnen
eq-preset-export = Exportieren
eq-preset-export-default = Equalizer
eq-preset-name = Name der Voreinstellung
eq-preset-save = Voreinstellung speichern
eq-presets = Voreinstellungen
eq-preset-delete-body = Das löscht die Voreinstellung und lässt die aktuelle Kurve, wie sie ist.
eq-preset-overwrite-body = Das ersetzt die gespeicherte Voreinstellung durch die Kurve, die gerade zu hören ist.
eq-readout-curve = Kurve
eq-readout-icon = Symbol
eq-readout-section = Anzeige
    .description = Das Symbol, der Frequenzgang als Sparkline, oder beides. Die Kurve braucht etwa fünfzig Pixel Breite, um lesbar zu sein
eq-reset-bands = Bänder zurücksetzen
eq-shape-active = { $count ->
    [one] { $count } Band nicht flach, Spitze { $peak } dB
   *[other] { $count } Bänder nicht flach, Spitze { $peak } dB
}
eq-shape-flat = Flach, jedes Band auf 0 dB
eq-spatial-on = Räumlich an
eq-status-off = Equalizer aus
eq-status-on = Equalizer an
eq-title = EQ-Widget
eq-widget-section = Widget
eq-width-label = Breite
eq-window-title = rox - Equalizer

## Keymap
keymap-close-window = Fenster schließen
    .description = Das vorderste Fenster schließen. Überall belegt, herausgelöste Panels eingeschlossen
keymap-decrease-font-size = Textgröße verkleinern
    .description = Die appweite Textgröße eine Stufe runter
keymap-focus-search = Abfrage fokussieren
    .description = Den Cursor ins Suchfeld der Bibliothek setzen
keymap-go-to-time = Zeit anspringen
    .description = Einen Zeitstempel eintippen und dorthin springen
keymap-step-backward = Schritt zurück
    .description = Den Abspielkopf um die Schrittgröße zurücksetzen
keymap-step-forward = Schritt vor
    .description = Den Abspielkopf um die Schrittgröße vorsetzen
keymap-group-browsing = Navigation
keymap-group-editing = Bearbeiten
keymap-group-library = Bibliothek
keymap-group-playback = Wiedergabe
keymap-group-view = Ansicht
keymap-group-windows = Fenster
keymap-increase-font-size = Textgröße vergrößern
    .description = Die appweite Textgröße eine Stufe hoch
keymap-key-backspace = Rücktaste
keymap-key-delete = Entf
keymap-key-down = Runter
keymap-key-end = Ende
keymap-key-esc = Esc
keymap-key-home = Pos1
keymap-key-insert = Einfg
keymap-key-left = Links
keymap-key-page-down = Bild ab
keymap-key-page-up = Bild auf
keymap-key-right = Rechts
keymap-key-space = Leertaste
keymap-key-tab = Tab
keymap-key-up = Hoch
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Strg
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Umschalt
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Neues Fenster
    .description = Ein weiteres Arbeitsfenster mit dem gespeicherten Layout öffnen
keymap-next-track = Nächster Titel
    .description = Zum nächsten Titel in der Warteschlange springen
keymap-open-about = Über
    .description = Version und Mitwirkende anzeigen
keymap-report-issue = Problem melden
    .description = Öffnet das Meldeformular im Tracker des Projekts
keymap-open-chat = IRC
    .description = Öffnet den IRC-Kanal des Projekts
keymap-open-discord = Discord
    .description = Öffnet den Discord-Server des Projekts
keymap-open-console = Konsole
    .description = Das Protokollfenster öffnen
keymap-open-equalizer = Equalizer
    .description = Das Equalizer-Fenster öffnen
keymap-open-preset-picker = Hintergrund-Presets
    .description = Die Milkdrop-Preset-Auswahl für den Hintergrund öffnen
keymap-open-quick-play = Suche
    .description = Die Such- und Abspielleiste über dem Fenster einblenden
keymap-open-command-palette = Befehlspalette
    .description = Einen Befehl nach Namen finden und ausführen
keymap-open-settings = Einstellungen öffnen
    .description = Dieses Fenster öffnen
keymap-open-panel-settings = Panel-Einstellungen
    .description = Öffnet das Einstellungsfenster des fokussierten Panels
keymap-open-health = Bibliothekszustand
    .description = Öffnet das Fenster für den Bibliothekszustand, in dem die Tag-Abdeckung und die strukturellen Lücken gezählt werden
keymap-open-power-search = Erweiterte Suche
    .description = Öffnet ein Suchfenster mit eigener Abfrage, sodass eine Suche hier den Arbeitsbereich unberührt lässt
keymap-open-stats = Statistik öffnen
    .description = Das Fenster mit der Hörstatistik öffnen
keymap-open-recap = Zeitleisten öffnen
    .description = Die Zeitleisten für das Jahr öffnen, das die Statistik zeigt, sonst für das letzte Jahr mit Hörzeit
keymap-export-listens = Hörverlauf exportieren
    .description = Alle Wiedergaben im Zeitraum der Statistik als CSV oder JSON speichern
keymap-open-tasks = Aufgaben
    .description = Anzeigen, woran rox im Hintergrund arbeitet
keymap-open-welcome = Willkommen
    .description = Das Willkommensfenster wieder öffnen
keymap-play-random = Zufällig abspielen
    .description = Einen zufälligen Titel aus der Bibliothek ziehen und abspielen
keymap-play-similar = Ähnliches abspielen
    .description = Zieht einen Titel, der wie der laufende klingt. Dafür muss die Bibliothek erst beschrieben sein
keymap-previous-track = Vorheriger Titel
    .description = Zurück zum vorherigen Titel
keymap-hide-app = rox ausblenden
    .description = Alle Fenster von rox ausblenden, wie in jeder Mac-App. Ein Klick auf das Dock-Symbol holt sie zurück
keymap-hide-others = Andere ausblenden
    .description = Alle anderen Apps ausblenden, wie in jeder Mac-App. „Alle einblenden“ im rox-Menü holt sie zurück
keymap-quit = Beenden
    .description = rox verlassen. Überall belegt, denn es gibt kein Fenster, in dem es nicht gelten sollte
keymap-reset-font-size = Textgröße zurücksetzen
    .description = Die Textgröße zurück auf den Standard setzen
keymap-seek-backward = Zurückspulen
    .description = Schrittweise durch den laufenden Titel zurück
keymap-seek-forward = Vorspulen
    .description = Schrittweise durch den laufenden Titel vor
keymap-stamp-line = Songtextzeile stempeln
    .description = Die laufende Position auf die gerade bearbeitete Songtextzeile schreiben
keymap-stamp-word = Songtextwort stempeln
    .description = Die laufende Position vor das nächste Wort der gerade bearbeiteten Songtextzeile schreiben
keymap-playlist-cut = Playlist oder Ordner ausschneiden
    .description = Markiert im Playlists-Panel die Playlist oder den Ordner unter dem Cursor zum Einfügen in einen Ordner
keymap-playlist-paste = In Ordner einfügen
    .description = Verschiebt die ausgeschnittene Playlist oder den ausgeschnittenen Ordner in den Ordner, auf oder in dem der Cursor steht
keymap-ab-repeat = A-B-Schleife
    .description = A markieren, dann B, dann löschen
keymap-ab-clear = A-B-Abschnitt löschen
    .description = Verwirft den A-B-Abschnitt samt einem halb gesetzten Schritt
keymap-bookmark = Lesezeichen setzen
    .description = Ein Lesezeichen an der Abspielposition setzen
keymap-bookmark-named = Benanntes Lesezeichen setzen
    .description = Ein Lesezeichen an der Abspielposition setzen und benennen
keymap-prev-bookmark = Vorheriges Lesezeichen
    .description = Zum Lesezeichen vor der Abspielposition springen
keymap-next-bookmark = Nächstes Lesezeichen
    .description = Zum nächsten Lesezeichen springen
keymap-cue = Marke setzen
    .description = Eine Sitzungsmarke an der laufenden Position setzen. Marken halten, bis rox geschlossen wird
keymap-cue-prev = Vorherige Marke
    .description = Zur Marke vor dem Abspielkopf zurückspringen
keymap-cue-next = Nächste Marke
    .description = Zur nächsten Marke springen
keymap-cue-clear = Marken löschen
    .description = Alle Sitzungsmarken des laufenden Titels entfernen
keymap-stop-playback = Stopp
    .description = Die Wiedergabe beenden und den Titel freigeben
keymap-toggle-playback = Wiedergabe / Pause
    .description = Den aktuellen Titel starten, oder ihn dort pausieren, wo er ist
keymap-toggle-post-shader = Overlay-Shader umschalten
    .description = Den Bildschirm-Shader aus- und einschalten. Überall belegt, denn ein Shader kann genau die Steuerelemente verdecken, mit denen du ihn sonst ausschalten würdest
keymap-toggle-zoom = Panel-Gruppe zoomen
    .description = Das Dock mit der zuletzt angeklickten Panel-Gruppe füllen, oder wieder heraus
keymap-type-ahead-next = Nächster Treffer der Schnellsuche
    .description = Zur nächsten Zeile springen, die zum Getippten passt
keymap-type-ahead-prev = Vorheriger Treffer der Schnellsuche
    .description = Zurück zum vorherigen Treffer des Getippten
keymap-next-tab = Nächster Tab
    .description = Zeigt den nächsten Tab der fokussierten Panelgruppe
keymap-prev-tab = Vorheriger Tab
    .description = Zeigt den vorherigen Tab der fokussierten Panelgruppe
keymap-toggle-mute = Stumm
    .description = Schaltet die Ausgabe stumm, ohne den Pegel zu verlieren. Erneut drücken holt sie zurück
keymap-toggle-shuffle = Zufall umschalten
    .description = Schaltet die Zufallswiedergabe für die Warteschlange ein oder aus
keymap-cycle-shuffle-mode = Zufallsreihenfolge durchschalten
    .description = Schaltet die Reihenfolge durch, nach der Zufall sortiert: zufällig, nach Klangnähe oder Album für Album
keymap-cycle-loop = Wiederholen durchschalten
    .description = Schaltet die Wiederholung von aus über alle zu eins und wieder zurück
keymap-toggle-stop-after = Stopp danach
    .description = Lässt den laufenden Titel ausspielen und pausiert dann. Erneut drücken hebt es auf
keymap-toggle-continuation = Weiterspielen umschalten
    .description = Schaltet das Weiterspielen aus oder wieder ein, mit der zuletzt genutzten Strategie
keymap-sleep-off = Sleeptimer abbrechen
    .description = Bricht einen laufenden Sleeptimer ab und lässt die Wiedergabe in Ruhe
keymap-clear-queue = Warteschlange leeren
    .description = Leert die Liste der nächsten Titel. Der laufende Titel und sein Umfeld bleiben
keymap-toggle-favourite = Favorit umschalten
    .description = Macht den laufenden Titel zum Favoriten oder nimmt die Markierung wieder weg
keymap-rename-track = Titel umbenennen
    .description = Bearbeitet den Namen des zuletzt in einer Liste gewählten Titels
keymap-trash-selection = Auswahl in den Papierkorb
    .description = Fragt, ob die Dateien der zuletzt in einer Liste gewählten Titel in den Papierkorb des Systems verschoben werden sollen
keymap-edit-tags = Tags bearbeiten
    .description = Öffnet den Tag-Editor für die zuletzt in einer Liste gewählten Titel
keymap-play-next = Als Nächstes spielen
    .description = Reiht die zuletzt in einer Liste gewählten Titel direkt nach dem laufenden ein
keymap-add-to-queue = Zur Warteschlange hinzufügen
    .description = Reiht die zuletzt in einer Liste gewählten Titel hinter den bereits wartenden ein
keymap-jump-to-playing = Zum laufenden Titel springen
    .description = Scrollt zum laufenden Titel. Das fokussierte Panel springt, wenn es das kann, sonst jedes Panel im Fenster
keymap-jump-to-playing-in = Zum laufenden Titel in { $name } springen
keymap-pick-order = Sortierung wählen
    .description = Öffnet die Liste der Sortierungen des fokussierten Panels
keymap-volume-up = Lauter
    .description = Erhöht die Lautstärke um eine Stufe
keymap-volume-down = Leiser
    .description = Senkt die Lautstärke um eine Stufe
keymap-toggle-crossfade = Überblenden umschalten
    .description = Schaltet das Überblenden aus oder wieder ein, mit der zuletzt genutzten Länge
keymap-toggle-keep-groupings = Gruppierungen zusammenhalten umschalten
    .description = Schaltet ein oder aus, dass Titel mit derselben Gruppierung im Zufall zusammenbleiben
keymap-toggle-crossfade-albums = Überblenden innerhalb von Alben umschalten
    .description = Legt um, ob auch die nahtlosen Titelgrenzen innerhalb eines Albums überblendet werden
keymap-toggle-speed = Geschwindigkeit umschalten
    .description = Stellt die normale Geschwindigkeit wieder her oder die zuletzt eingestellte
keymap-speed-up = Schneller
    .description = Spielt eine Stufe schneller, höchstens mit doppelter Geschwindigkeit
keymap-speed-down = Langsamer
    .description = Spielt eine Stufe langsamer, mindestens mit halber Geschwindigkeit
keymap-set-speed = Mit Geschwindigkeit abspielen
    .description = Spielt mit einer festen Geschwindigkeit
keymap-set-speed-to = Mit { $speed } abspielen
keymap-toggle-keep-pitch = Tonhöhe halten umschalten
    .description = Legt um, ob eine geänderte Geschwindigkeit die Tonhöhe unverändert lässt
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Nightcore
    .description = Mit 1,25x abspielen, ohne gehaltene oder verschobene Tonhöhe, also schneller und höher
keymap-daycore = Daycore
    .description = Mit 0,85x abspielen, ohne gehaltene oder verschobene Tonhöhe, also langsamer und tiefer
keymap-normal-speed = Normale Geschwindigkeit
    .description = Mit 1x und ohne verschobene Tonhöhe abspielen, „Tonhöhe halten“ bleibt, wie es ist
keymap-pitch-up = Tonhöhe höher
    .description = Hebt die Tonhöhe um einen Halbton, höchstens um eine Oktave
keymap-pitch-down = Tonhöhe tiefer
    .description = Senkt die Tonhöhe um einen Halbton, höchstens um eine Oktave
keymap-reset-pitch = Tonhöhe zurücksetzen
    .description = Spielt ohne Verschiebung in der Tonhöhe, die die Geschwindigkeit ergibt
keymap-set-pitch = Tonhöhe setzen
    .description = Verschiebt die Tonhöhe um eine feste Zahl von Halbtönen
keymap-set-volume = Lautstärke setzen
    .description = Die Lautstärke auf ein Viertel, die Hälfte, drei Viertel, voll oder stumm setzen
keymap-eq-preset = Equalizer-Voreinstellung
    .description = Eine gespeicherte Voreinstellung in den Equalizer laden und ihn einschalten
keymap-output-device = Ausgabegerät
    .description = Wählen, worüber der Ton läuft
keymap-play-playlist = Playlist abspielen
    .description = Eine Playlist nach Namen wählen und abspielen
keymap-play-genre = Genre abspielen
    .description = Ein ganzes Genre abspielen, wie es die Suche tut
keymap-restart-track = Titel neu starten
    .description = Den laufenden Titel von vorn abspielen
keymap-shuffle-by = Zufallswiedergabe nach
    .description = Die Zufallswiedergabe in einer Reihenfolge einschalten: zufällig, ähnlich oder nach Alben
keymap-sleep-timer = Sleeptimer
    .description = Die Wiedergabe nach der gewählten Zeit stoppen
keymap-undo-queue = Änderung an der Warteschlange rückgängig machen
    .description = Nimmt die letzte Änderung an der Warteschlange zurück
keymap-edit-playing-tags = Tags des laufenden Titels bearbeiten
    .description = Öffnet den Tag-Editor für den Titel, der gerade läuft
keymap-rate-playing = Laufenden Titel bewerten
    .description = Dem laufenden Titel Sterne geben oder sie wegnehmen
keymap-add-playing-to-playlist = Laufenden Titel zu einer Playlist hinzufügen
    .description = Setzt den laufenden Titel ans Ende einer Playlist
keymap-copy-playing = Interpret und Titel des laufenden Titels kopieren
    .description = Kopiert, was gerade läuft, als Interpret und Titel
keymap-reveal-playing = Laufenden Titel im Ordner zeigen
    .description = Zeigt die Datei des laufenden Titels im Dateimanager
keymap-show-playing-album = Album des laufenden Titels anzeigen
    .description = Öffnet die Seite des Albums, das gerade läuft
keymap-show-playing-artist = Interpret des laufenden Titels anzeigen
    .description = Öffnet die Seite des Interpreten, der gerade läuft
keymap-open-settings-page = Zu einer Einstellungsseite
    .description = Öffnet die Einstellungen auf der gewählten Seite
keymap-open-workspace = Arbeitsfläche öffnen
    .description = Eine Arbeitsfläche nach Namen anwenden. Vor dem Ersetzen der jetzigen wird gefragt
keymap-set-theme = Farbschema
    .description = Zu hell, dunkel oder der Vorgabe des Systems wechseln
commands-choose = Bitte wählen
commands-minutes = { $minutes } Min.
commands-no-rating = Keine Bewertung
commands-missing-playlist = Fehlende Playlist
commands-refused = { $command } kann mit „{ $name }“ nichts anfangen
commands-nothing-playing = Es läuft nichts
commands-not-in-library = Der laufende Titel ist nicht in der Bibliothek
commands-not-a-file = Der laufende Titel hat keine Datei auf diesem Computer
commands-nothing-to-undo = Es gibt keine Änderung an der Warteschlange, die sich zurücknehmen lässt
commands-similar-not-ready = Für die Reihenfolge nach Ähnlichkeit muss die Bibliothek erst beschrieben sein
commands-no-album = Der laufende Titel hat kein Album
commands-no-artist = Der laufende Titel hat keinen Interpreten
commands-ai-off = Diese Seite gibt es nur mit eingeschalteten KI-Funktionen
commands-gone-playlist = Diese Playlist gibt es nicht mehr
commands-empty-playlist = { $name } hat keine Titel
commands-gone-genre = Kein Titel in der Bibliothek hat das Genre { $name }
commands-gone-preset = Es gibt keine Equalizer-Voreinstellung namens { $name }
commands-gone-device = Das Ausgabegerät { $name } ist nicht angeschlossen
commands-gone-workspace = Es gibt keine Arbeitsfläche namens { $name }
commands-stars = { $count ->
    [one] { $count } Stern
   *[other] { $count } Sterne
}
keymap-cycle-replaygain-mode = ReplayGain-Modus durchschalten
    .description = Schaltet die Pegelregel der Engine durch: aus, Titel, Album
keymap-toggle-exclusive-output = Exklusive Ausgabe umschalten
    .description = Beansprucht das Ausgabegerät allein für rox oder gibt es wieder frei. Baut die laufende Sitzung neu auf
keymap-toggle-eq = Equalizer umschalten
    .description = Legt um, ob der Equalizer die Ausgabe formt
keymap-flatten-eq = Equalizer glätten
    .description = Setzt jedes Equalizer-Band zurück auf 0 dB
keymap-toggle-scrobbling = Scrobbeln umschalten
    .description = Legt um, ob gespielte Titel an die verbundenen Scrobble-Dienste gehen
keymap-toggle-discord = Discord-Präsenz umschalten
    .description = Legt um, ob Discord anzeigt, was rox spielt
keymap-toggle-broadcast = Icecast-Stream umschalten
    .description = Startet oder stoppt den Stream zum Icecast-Server aus den Einstellungen
keymap-toggle-capture = Song-Aufnahme umschalten
    .description = Legt um, ob Songs aus Streaming-Quellen im Aufnahmeordner gespeichert werden
keymap-close-panel = Panel schließen
    .description = Schließt das aktive Panel der fokussierten Panelgruppe
keymap-reopen-closed-panel = Geschlossenes Panel zurückholen
    .description = Holt das zuletzt geschlossene Panel an seinen Platz zurück; Textfelder, Canvas, Warteschlange und Playlists behalten auf diesen Tasten ihr eigenes Rückgängig
keymap-new-empty-window = Leeres Fenster
    .description = Öffnet ein Arbeitsflächenfenster ohne Inhalt
keymap-open-signals = Signale
    .description = Öffnet das Signalfenster, den Pool hinter den Routen jedes Panels
keymap-open-composition = Aufbau
    .description = Öffnet das Aufbau-Fenster: die Panels dieses Fensters, wie sie angeordnet sind, und In Leinwand umwandeln
keymap-import-workspace = Arbeitsfläche importieren
    .description = Wählt eine Arbeitsflächendatei aus und fügt sie der Sammlung hinzu
keymap-save-layout = Layout speichern
    .description = Benennt und speichert die aktuelle Panel-Anordnung als Layout-Vorlage
keymap-save-workspace = Arbeitsfläche speichern
    .description = Benennt und speichert das aktuelle Aussehen als Arbeitsflächen-Paket
keymap-toggle-quit-to-tray = Im Tray bleiben umschalten
    .description = Legt fest, ob rox beim Schließen des letzten Fensters im Tray weiterläuft
keymap-toggle-design-mode = Entwurfsmodus umschalten
    .description = Legt fest, ob Panels direkt im Layout verschoben werden können
keymap-pick-color = Farbe aufnehmen
    .description = Im Entwurfsmodus gedrückt halten, um zu sehen, welche Farbeinstellungen den Teil eines Panels unter dem Zeiger zeichnen. Ein Klick öffnet sie
keymap-convert-layout-to-canvas = Layout in Leinwand umwandeln
    .description = Macht aus dem Layout dieses Fensters eine Leinwand, nach einer Rückfrage
keymap-toggle-theme = Hell / Dunkel umschalten
    .description = Wechselt auf die andere Palettenseite. Überall gebunden, da alle Fenster das Thema teilen
keymap-toggle-resize-lock = Panelgrößen sperren umschalten
    .description = Legt fest, ob Panels nur im Entwurfsmodus ihre Größe ändern
keymap-toggle-menubar = Menüleiste ausblenden umschalten
    .description = Zeigt die Menüleiste im Fenster oder blendet sie aus, bis Alt gehalten wird
keymap-toggle-decorations = Systemdekorationen umschalten
    .description = Wechselt die Arbeitsflächenfenster zwischen dem Systemrahmen und dem eigenen von rox
keymap-toggle-art-theming = Songfarben umschalten
    .description = Legt fest, ob das Cover des laufenden Titels die Palette einfärbt
keymap-toggle-art-tint = Songfarben auf Flächen und Akzent umschalten
    .description = Umschalten, ob Songfarben die Flächen und den Akzent oder die ganze Palette tönen
keymap-toggle-double-size = Doppelte Größe umschalten
    .description = Zeichnet die Hauptfenster doppelt so groß, wie die Arbeitsfläche vorgibt, oder kehrt dazu zurück
keymap-toggle-seams = Panel-Nähte umschalten
    .description = Zeigt oder versteckt die Trennlinien zwischen den Panels
keymap-toggle-readings = Lesungen umschalten
    .description = Legt um, ob Namen ihre Lesung statt der getaggten Schreibweise zeigen
keymap-toggle-watch-folders = Ordnerüberwachung umschalten
    .description = Übernimmt Dateiänderungen sofort in die Bibliothek oder kehrt zum Einlesen von Hand zurück
keymap-toggle-backdrop-shader = Hintergrund-Shader umschalten
    .description = Schaltet den Shader über dem Cover-Hintergrund ein oder aus
keymap-toggle-backdrop-all-windows = Hintergrund in allen Fenstern umschalten
    .description = Hinterlegt auch die Unterfenster mit dem Hintergrund oder lässt ihn bei den Arbeitsflächen-Fenstern
keymap-toggle-milkdrop-hard-cuts = Harte Milkdrop-Schnitte umschalten
    .description = Lässt einen lauten Beat direkt zum nächsten Preset schneiden oder nur zwischen ihnen überblenden
keymap-random-milkdrop-preset = Zufälliges Milkdrop-Preset
    .description = Springt im Milkdrop-Hintergrund zu einem zufälligen Preset aus der Rotation
keymap-toggle-milkdrop-backdrop = Milkdrop-Hintergrund umschalten
    .description = Schaltet die Milkdrop-Visualisierung hinter dem Fenster ein oder aus
keymap-toggle-milkdrop-lock = Milkdrop-Preset-Sperre umschalten
    .description = Hält das aktuelle Milkdrop-Preset fest oder lässt es wieder rotieren
keymap-toggle-mini = Mini-Layout umschalten
    .description = Wechselt zwischen dem Mini-Layout und dem primären
keymap-switch-layout = Layout wechseln
    .description = Wechselt zu einem gespeicherten Layout nach Namen, oder von dort zurück zum primären
keymap-switch-layout-to = Zu { $name } wechseln
keymap-view-back = Zurück
    .description = Zeigt die Ansicht, die die Navigation vor dieser gezeigt hat
keymap-view-forward = Vorwärts
    .description = Zeigt wieder die Ansicht, die Zurück verlassen hat
keymap-next-view = Nächste Ansicht
    .description = Zeigt die nächste Ansicht der Leiste, nach der letzten wieder die erste
keymap-prev-view = Vorherige Ansicht
    .description = Zeigt die vorherige Ansicht der Leiste, vor der ersten wieder die letzte
keymap-toggle-navigation-fold = Navigation ein- oder ausklappen
    .description = Klappt die Leiste der Navigation zu Symbolen ein oder wieder aus
keymap-show-view = Ansicht/Tab zeigen
    .description = Zeigt eine Ansicht der Navigation oder ein Panel in einem Tab nach dem Namen
keymap-show-view-to = { $name } zeigen
keymap-run-plugin-action = Plugin-Aktion ausführen
    .description = Eine Aktion ausführen, die eines deiner Plugins anbietet, für die Quelle oder für den laufenden Titel
keymap-rescan-library = Bibliothek neu einlesen
    .description = Alle gemerkten Bibliotheksordner erneut einlesen
keymap-abort-scan = Scan stoppen
    .description = Stoppt einen laufenden Bibliotheksscan bei der nächsten Datei. Was schon erfasst ist, bleibt
keymap-measure-replaygain = ReplayGain messen
    .description = Den Dialog öffnen, der die Lautheit der Titel ohne Messwert misst
keymap-analyze-tempo = Tempo analysieren
    .description = Den Dialog öffnen, der in Titeln ohne BPM nach dem Beat hört
keymap-build-acoustic = Akustische Vektoren erstellen
    .description = Den Dialog öffnen, der die Vektoren für die akustische Suche baut
keymap-fill-sort-names = Sortiernamen füllen
    .description = Den Dialog öffnen, der MusicBrainz nach den Sortiernamen fragt, die in den Dateien fehlen
keymap-romanize-library = Bibliothek romanisieren
    .description = Den Dialog öffnen, der nicht-lateinische Titel, Alben und Interpreten in lateinische Buchstaben überträgt
keymap-download-lyrics = Fehlende Songtexte herunterladen
    .description = Den Dialog öffnen, der für jeden Titel ohne Songtext einen nachschlägt
keymap-find-duplicates = Duplikate finden
    .description = Die Duplikatsuche über der Bibliothek öffnen
keymap-tag-genres = Genres taggen
    .description = Den Genre-Tagger über den Titeln ohne Genre öffnen

## Panel catalog
panel-catalog-album-carousel = Album-Karussell
panel-catalog-artist-grid = Interpretenraster
panel-catalog-biography = Biografie
panel-catalog-cover-art = Cover
panel-catalog-drawer = Schublade
panel-catalog-eq-widget = EQ-Widget
panel-catalog-filter = Filter
panel-catalog-folder-tree = Ordnerbaum
panel-catalog-genre-grid = Genre-Raster
panel-catalog-greeting = Begrüßung
panel-catalog-health-widget = Zustands-Widget
panel-catalog-group-application = Anwendung
panel-catalog-group-arrangement = Anordnung
panel-catalog-group-catalogue = Katalog
panel-catalog-group-controls = Steuerung
panel-catalog-group-details = Details
panel-catalog-group-plugins = Plugins
panel-catalog-group-renderers = Renderer
panel-catalog-group-visualizers = Visualisierungen
panel-catalog-group-widgets = Widgets
panel-catalog-history = Verlauf
panel-catalog-bookmarks = Lesezeichen
panel-catalog-stations = Sender
panel-catalog-menu = Menü
panel-catalog-metadata = Metadaten
panel-catalog-navigation = Navigation
panel-catalog-oscilloscope = Oszilloskop
panel-catalog-overlay = Overlay
panel-catalog-playlists = Playlists
panel-catalog-queue = Warteschlange
panel-catalog-queue-widget = Warteschlangen-Widget
panel-catalog-renderer = Renderer
panel-catalog-canvas = Leinwand
panel-catalog-seek = Position
panel-catalog-popover = Popover
panel-catalog-slide = Folie
panel-catalog-spectrogram = Spektrogramm
panel-catalog-spectrum = Spektrum
panel-catalog-stats-widget = Statistik-Widget
panel-catalog-status = Status
panel-catalog-track-info = Titelinfo
panel-catalog-vu-meter = VU-Meter
panel-catalog-waveform = Wellenform
panel-catalog-window-controls = Fenstersteuerung

## Updater
updater-already-latest = bereits auf der neuesten Version
updater-checksum-mismatch = die Prüfsumme des Downloads ist { $digest }, nicht { $expected }, wie das Release angibt
updater-checksum-missing-entry = { $sums } hat keinen Eintrag für { $name }; ein nicht prüfbarer Download wird abgelehnt
updater-no-asset = das Release hat kein { $name }
updater-no-checksums = das Release hat kein { $sums }; ein nicht prüfbarer Download wird abgelehnt
updater-no-release-build = kein Release-Build für diese Plattform
updater-overran = der Download lief über die Größe hinaus, die das Release angibt
updater-release-changed = das neueste Release hat sich seit der Prüfung geändert; such erneut nach Updates
updater-short = der Download stoppte bei { $done } von { $bytes } Bytes
updater-size-mismatch = der Server bot { $claimed } Bytes an, das Release gibt { $bytes } an

## Last.fm
lastfm-import-matching = Abgleich mit der Bibliothek
lastfm-import-read = { $count ->
    [one] { $count } geliebten Titel gelesen
   *[other] { $count } geliebte Titel gelesen
}
lastfm-import-stopped = { $count ->
    [one] Nach { $count } geliebtem Titel gestoppt
   *[other] Nach { $count } geliebten Titeln gestoppt
}
lastfm-import-matched = , { $count } zugeordnet
lastfm-import-added = , { $count } zu den Favoriten hinzugefügt
lastfm-import-unknown = , { $count } nicht in deiner Bibliothek
lastfm-import-plays-read = { $count ->
    [one] { $count } Titel mit Wiedergaben gelesen
   *[other] { $count } Titel mit Wiedergaben gelesen
}
lastfm-import-plays-stopped = { $count ->
    [one] Nach { $count } Titel gestoppt
   *[other] Nach { $count } Titeln gestoppt
}
lastfm-import-plays-matched = , { $count } zugeordnet
lastfm-import-plays-updated = { $count ->
    [one] , { $count } Wiedergabe hinzugefügt
   *[other] , { $count } Wiedergaben hinzugefügt
}
lastfm-import-history = Wiedergabeverlauf wird gelesen
lastfm-import-plays-counts = Wiedergabezahlen werden gelesen
lastfm-import-plays-writing = Wiedergabeverlauf wird geschrieben
lastfm-import-plays-dated = , davon { $count } mit echtem Datum
lastfm-import-plays-unknown = , { $count } für Titel außerhalb deiner Bibliothek
lastfm-import-plays-stopped-history = Nach { $count } Scrobbles gestoppt

## Tag tools
tags-editor-add-tag = Hinzufügen
tags-editor-as-column = als Spalte
tags-editor-clear-all = alle leeren
tags-editor-form-view = Formular
tags-editor-format-unsupported-all = Tags für dieses Format lassen sich nicht lesen oder schreiben.
tags-editor-format-unsupported-some = Einige dieser Dateien haben ein Format, dessen Tags sich nicht lesen oder schreiben lassen.
tags-editor-guess-button = Raten
tags-editor-guess-folded = { $status }, { $count } nicht gezeigt
tags-editor-guess-help = / passt auf den Ordner darüber, %skip% verwirft
tags-editor-guess-match-count = { $hits ->
    [one] { $hits } von { $total } passt
   *[other] { $hits } von { $total } passen
}
tags-editor-guess-no-match = kein Treffer
tags-editor-guess-pattern-label = Muster
tags-editor-loading = Lade Tags
tags-editor-look-up = Nachschlagen
tags-editor-multiple-values = Mehrere Werte
tags-editor-clear-on-save = Wird beim Speichern geleert
tags-editor-additional-tags = Zusätzliche Tags ({ $count })
tags-editor-remove = entfernen
tags-editor-replace = ersetzen
tags-editor-replace-apply = Anwenden
tags-editor-replace-find = Suchen
tags-editor-replace-help = Jeder Treffer wird ersetzt. Mit Regex fügt $1 die erste Gruppe ein. Ergebnisse werden an den Rändern getrimmt.
tags-editor-replace-ignore-case = Groß- und Kleinschreibung ignorieren
tags-editor-replace-match-count = { $hits ->
    [one] { $hits } von { $total } ändert sich
   *[other] { $hits } von { $total } ändern sich
}
tags-editor-replace-regex = Regex
tags-editor-replace-with = Ersetzen
tags-editor-reveal = Zeigen
tags-editor-save-errors = { $count ->
    [one] { $count } Datei fehlgeschlagen; { $error }
   *[other] { $count } Dateien fehlgeschlagen; { $error }
}
tags-editor-saving-progress = Speichere { $done }/{ $total }
tags-editor-cue-pinned = Gespeichert. PERFORMER-Zeilen, die dem Cue-Sheet hinzugefügt wurden, damit Titel ihren bisherigen Interpreten behalten: { $count }
tags-editor-sort-names = Sortiernamen
tags-editor-table-view = Tabelle
tags-editor-tag-columns = Zusätzliche Tags
tags-editor-tag-field-conflict = das Feld { $field } schreibt diesen Tag
tags-editor-tag-key-placeholder = Tagname
tags-editor-tag-value-placeholder = Wert
tags-editor-tags-section = Tags
tags-editor-unknown-partial = { $count } von { $total }
tags-editor-unread-count = Die Tags von { $failed } von { $total } Dateien ließen sich nicht lesen
tags-editor-will-clear = wird geleert
tags-editor-will-remove = wird entfernt
tags-editor-window-title = rox - Tag-Editor

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = Datei
tags-field-title = Titel
tags-field-title-sort = Titelsortierung
tags-field-artist = Interpret
tags-field-artist-sort = Interpretensortierung
tags-field-album-artist = Album-Interpret
tags-field-album-artist-sort = Album-Interpreten-Sortierung
tags-field-album = Album
tags-field-album-sort = Albumsortierung
tags-field-genre = Genre
tags-field-year = Jahr
tags-field-original-date = Originaldatum
tags-field-track = Titelnr.
tags-field-disc = CD
tags-field-comment = Kommentar
tags-field-rating = Bewertung
tags-field-composer = Komponist
tags-field-release-type = Veröffentlichungstyp
tags-field-label = Label
tags-field-media = Medium
tags-field-release-country = Erscheinungsland
tags-field-work = Werk
tags-field-grouping = Gruppierung
tags-field-grouping-tip = Titel eines Albums mit derselben Gruppierung bleiben im Zufall zusammen, wenn „Gruppierungen zusammenhalten“ an ist.
tags-field-conductor = Dirigent
tags-field-lyricist = Texter
tags-field-arranger = Arrangeur
tags-field-remixer = Remixer
tags-field-disc-subtitle = Disc-Untertitel
tags-field-movement = Satz
tags-field-movement-number = Satznummer
tags-field-catalog-number = Katalognummer
tags-field-barcode = Barcode
tags-field-release-status = Veröffentlichungsstatus
tags-field-asin = ASIN
tags-field-composer-sort = Komponist (Sortierung)
tags-field-compilation = Kompilation
tags-field-mb-release-id = MusicBrainz-Veröffentlichung
tags-field-mb-release-group-id = MusicBrainz-Veröffentlichungsgruppe
tags-field-mb-artist-id = MusicBrainz-Künstler
tags-field-mb-album-artist-id = MusicBrainz-Albumkünstler
tags-field-mb-disc-id = MusicBrainz-Disc
tags-field-lyrics = Liedtext
tags-field-tempo = Tempo
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = Muster ergibt einen leeren Ordner- oder Dateinamen
tags-guess-no-placeholders = keine Platzhalter
tags-guess-placeholders = Platzhalter
tags-guess-skip-renders-nothing = %skip% hat nichts zu erzeugen
tags-guess-unclosed = nicht geschlossenes %
tags-guess-unknown-placeholder = unbekannter Platzhalter %{ $name }%
tags-matcher-blocked-arm = Aktiviere ein Feld, um es zu übernehmen
tags-matcher-blocked-no-match = Kein Treffer zum Übernehmen
tags-matcher-blocked-pick = Einen Treffer wählen
tags-matcher-blocked-writing = Schreibe die Tags
tags-matcher-identify = Per Klang erkennen
tags-matcher-identify-no-duration = Keine Titellänge zum Erkennen vorhanden
tags-matcher-match-count = { $count ->
    [one] 1 Treffer
   *[other] { $count } Treffer
}
tags-matcher-no-matches = Keine Treffer gefunden
tags-matcher-pick-match = Einen Treffer wählen
tags-matcher-search-failed = Suche fehlgeschlagen: { $error }
tags-matcher-searching = Suche
tags-matcher-tagging = Tagge { $track }
tags-matcher-window-title = rox - Metadaten finden
tags-rename-blocked-cue = CUE-Titel, keine eigene Datei
tags-rename-blocked-duplicate = zwei Titel landen auf diesem Namen
tags-rename-blocked-occupied = dort liegt schon eine Datei
tags-rename-blocked-outside-roots = außerhalb jeder Bibliothekswurzel
tags-rename-blocked-unresolved = noch nicht im Katalog
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = { $count ->
    [one] { $count } Datei fehlgeschlagen; { $error }
   *[other] { $count } Dateien fehlgeschlagen; { $error }
}
tags-rename-moving = Verschiebe { $done }/{ $total }
tags-rename-nothing-to-move = Nichts zu verschieben
tags-rename-pattern-help = / macht einen Ordner ab dem Bibliotheksordner, ohne / wird an Ort und Stelle umbenannt, die Endung folgt der Datei
tags-rename-pattern-section = Muster
tags-rename-preview-section = Vorschau
tags-rename-unchanged = unverändert
tags-rename-will-move = { $count ->
    [one] { $count } von { $total } wird verschoben
   *[other] { $count } von { $total } werden verschoben
}
tags-rename-window-title = rox - Dateien umbenennen
tags-repair-affected-files = Betroffene Dateien
tags-repair-section = Reparatur
tags-repair-check-to-repair = Eine Datei ankreuzen, um sie zu reparieren
tags-repair-scanning = Scanne
tags-repair-scanning-progress = Scanne { $done }/{ $total }
tags-repair-count = { $count ->
    [one] 1 Datei
   *[other] { $count } Dateien
}
tags-repair-count-so-far = { $count } bisher
tags-repair-label-scope = Umfang
tags-repair-no-affected = Keine betroffenen Dateien gefunden.
tags-repair-no-folder = Kein Ordner zum Scannen; füge einen zur Bibliothek hinzu oder wähle einen.
tags-repair-pick-folder = Ordner wählen...
tags-repair-progress = Repariere { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Reparieren
   *[other] Reparieren ({ $count })
}
tags-repair-result = { $count ->
    [one] 1 Datei repariert
   *[other] { $count } Dateien repariert
}
tags-repair-result-failed = { $count } repariert, { $failed } fehlgeschlagen
tags-repair-scan-first = Erst scannen
tags-repair-scan-hint = Scannen, um Dateien mit Tag-Schäden zu finden, die ein Neuschreiben repariert.
tags-repair-select-all = Alle auswählen
tags-repair-select-none = Keine auswählen
tags-repair-whole-library = Ganze Bibliothek
tags-repair-window-title = rox - Tag-Reparatur

tag-write-failed = Die Datei blieb unverändert: { $detail }
tag-write-lyrics-wipe-failed = Songtext nicht gelöscht: { $reason }
tag-write-rating-failed = Bewertung für { $file } nicht gespeichert: { $reason }
tag-write-refused-format = rox kann in diese Art von Datei keine Tags schreiben. Die Datei wurde nicht geändert.
tag-write-refused-fragmented-mp4 = rox kann keine Tags in eine fragmentierte MP4 mit absoluten Offsets schreiben. Die Datei wurde nicht geändert.
tag-write-refused-mp3-frame = Diese MP3 enthält einen komprimierten, verschlüsselten oder gruppierten { $frame }-Frame, den rox nicht unverändert zurückschreiben kann. Die Datei wurde nicht geändert.
tag-write-refused-mp4-atom = Diese MP4 enthält einen { $atom }-Tag, den rox nicht unverändert zurückschreiben kann. Die Datei wurde nicht geändert.
tag-write-refused-mp4-entry = Diese MP4 enthält einen Tag-Eintrag, den rox nicht lesen kann. Die Datei wurde nicht geändert.
tag-write-refused-old-musepack = Diese Musepack-Datei stammt aus der Zeit vor Version 7. rox kann keine Tags in sie schreiben. Die Datei wurde nicht geändert.
tag-write-refused-opus-comment = Diese Opus-Datei enthält einen Kommentar, den rox nicht unverändert zurückschreiben kann. Die Datei wurde nicht geändert.
tag-write-refused-opus-cover = Diese Opus-Datei enthält ein Cover, das rox nicht dekodieren kann. Die Datei wurde nicht geändert.
tag-write-refused-opus-header = Der Kommentar-Header dieser Opus-Datei lässt sich nicht unverändert zurückschreiben. Die Datei wurde nicht geändert.
tag-write-refused-opus-replaygain = Opus-Dateien verwenden R128-Pegel, daher schreibt rox keine ReplayGain-Tags hinein. Die Datei wurde nicht geändert.
tag-write-refused-opus-stream = Die Seiten dieser Opus-Datei sind so angeordnet, dass rox sie nicht sicher neu schreiben kann. Die Datei wurde nicht geändert.
tag-write-refused-tempo = rox kann kein Tempo in eine MP4-Datei schreiben. Die Datei wurde nicht geändert.
tag-write-refused-text-tag = rox kann { $field } nicht in diese Datei schreiben. Die Datei wurde nicht geändert.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = Diese Datei hat mehr als einen Namen auf dem Datenträger (einen harten Link). Beim Speichern würden diese Namen zu getrennten Kopien, deshalb hat rox sie nicht angerührt. Die Datei wurde nicht geändert. Um sie trotzdem zu speichern, schalte in den Bibliothekseinstellungen „Harte Links beim Speichern auftrennen“ ein.
settings-library-break-hard-links = Harte Links beim Speichern auftrennen
    .description = Eine Datei mit mehr als einem Namen auf dem Datenträger (ein harter Link) wird abgelehnt, wenn du Tags oder eine Bewertung in ihr speicherst. Ist das hier an, geht das Speichern durch: Der gespeicherte Name bekommt eine eigene Kopie mit den neuen Tags, und alle anderen Namen behalten die alte Datei unverändert
tag-write-refused-mp4-cover-kind = MP4-Dateien speichern Cover, ohne anzugeben, welches welches ist, deshalb kann rox in ihnen nur das Frontcover setzen. Die Datei wurde nicht geändert.
cover-editor-no-slots = rox kann nicht in jede ausgewählte Datei Cover schreiben, deshalb gibt es hier nichts zu setzen. Cover gehen in MP3-, FLAC-, Opus-, M4A-, WavPack-, Monkey's-Audio- und Musepack-Dateien.
cover-editor-front-only = MP4-Dateien behalten nur ein Frontcover, deshalb sind die anderen Arten ausgeblendet, solange eine ausgewählt ist.
tag-cue-no-home = Ein Cue-Sheet hat keine Zeile für { $field }. In der Audiodatei würde es jeden daraus geschnittenen Titel ändern.
tag-cue-track-number = Die Nummer eines Cue-Titels ist seine TRACK-Zeile im Sheet, und rox nummeriert ein Sheet nicht um.
tag-cue-album-wide = Ein Cue-Sheet enthält { $field } einmal für alle Titel. Wähle alle Titel des Sheets aus und gib ihnen denselben Wert, um es zu ändern.
tag-cue-quote = { $field } enthält ein doppeltes Anführungszeichen, das ein Cue-Sheet nicht speichern kann.
tag-cue-line-break = { $field } enthält einen Zeilenumbruch, den ein Cue-Sheet nicht speichern kann.
tag-cue-unencodable = { $field } enthält { $character }, das der { $encoding }-Text dieses Cue-Sheets nicht speichern kann. Das Sheet als UTF-8 zu speichern behebt das.
tag-cue-guessed-encoding = rox kann die Textkodierung dieses Cue-Sheets nicht sicher erkennen, deshalb nimmt { $field } hier nur einfache ASCII-Zeichen an. Das Sheet als UTF-8 zu speichern behebt das.
tag-cue-clear-title = Ein Cue-Titel braucht einen Titel, deshalb kann er nicht geleert werden.
tag-cue-clear-inherited = { $field } dieses Titels ist der Wert des Cue-Sheets für alle Titel, deshalb kann es nicht nur für diesen Titel geleert werden.
tag-cue-single-track = Dieses Cue-Sheet hat nur einen Titel, deshalb zeigt die Bibliothek die Tags der Audiodatei selbst, und eine Änderung am Sheet wäre nicht zu sehen.
tag-cue-utf16 = Dieses Cue-Sheet ist als UTF-16 gespeichert, das rox nicht schreibt. Das Sheet als UTF-8 zu speichern behebt das.
tag-cue-duplicate-track = Dieses Cue-Sheet gibt zwei Titeln dieselbe Nummer, deshalb kann rox nicht erkennen, welche Zeilen zu ändern sind.
tag-cue-sheet-changed = Das Cue-Sheet hat sich seit dem letzten Scan geändert. Scanne den Ordner neu und versuche es noch einmal.
tag-cue-line-encoding = Eine Zeile, die rox ändern würde, lässt sich in der für dieses Cue-Sheet erkannten Kodierung nicht zurücklesen. Das Sheet als UTF-8 zu speichern behebt das.
tag-cue-encoding-would-change = Nach dieser Änderung könnte rox nicht mehr erkennen, dass dieses Cue-Sheet { $encoding } ist, und der Rest würde falsch gelesen. Das Sheet als UTF-8 zu speichern behebt das.
tag-cue-cover = Das Cover eines Cue-Titels ist in seiner Audiodatei gespeichert und gilt für jeden daraus geschnittenen Titel. Wähle im Cover-Editor alle Titel dieser Datei aus, um es zu ändern.
tag-cue-unchanged = Das Cue-Sheet wurde nicht geändert.
tag-write-failed-missing = Die Datei ist nicht mehr da, deshalb wurde nichts geschrieben.
tag-write-failed-not-a-file = Das ist ein Ordner, keine Musikdatei, deshalb wurde nichts geschrieben.
tag-write-failed-unreadable = rox konnte die Tags dieser Datei nicht lesen und hat deshalb keine geschrieben. Die Datei wurde nicht geändert: { $detail }
tag-write-failed-read-only = Die Datei ist schreibgeschützt, deshalb hat rox sie nicht angerührt. Mach sie beschreibbar und speichere noch einmal.
tag-write-failed-folder-read-only = rox kann im Ordner dieser Datei keine Dateien anlegen und speichert über eine Kopie dort. Die Datei wurde nicht geändert.
tag-write-failed-disk-full = Es ist nicht genug Platz für die Kopie frei, über die rox speichert. Die Datei wurde nicht geändert.
tag-write-failed-copy = rox konnte die Kopie, über die es speichert, nicht anlegen. Die Datei wurde nicht geändert: { $detail }
tag-write-failed-write = rox konnte die Tags nicht in seine Kopie schreiben. Die Datei wurde nicht geändert: { $detail }
tag-write-failed-verify = Die gespeicherte Kopie ließ sich nicht wie erwartet zurücklesen, deshalb hat rox das Original behalten: { $detail }
tag-write-failed-replace = rox konnte die gespeicherte Kopie nicht an die Stelle der Datei setzen. Die Datei wurde nicht geändert: { $detail }
tag-write-failed-crashed = Der Tag-Leser ist an etwas in dieser Datei gescheitert. Die Datei wurde nicht geändert.


## Convert
convert-arg-names-file = "{ $token }" nennt eine Datei; das Ziel kommt aus Ordner und Muster
convert-section-output = Ausgabe
convert-section-preview = Vorschau
convert-arg-not-flag-or-value = "{ $token }" ist weder ein Flag noch ein Wert dafür
convert-check-wrote-nothing = ffmpeg ist sauber beendet, hat aber nichts geschrieben
convert-custom-ext-empty = Die Endung wählt den Container, also braucht es eine
convert-custom-ext-invalid = "{ $ext }" ist kein Containername; Buchstaben und Ziffern, kein Punkt
convert-dialog-browse = Durchsuchen...
convert-dialog-check-passed = ffmpeg hat damit einen Moment Stille kodiert, also laufen sie
convert-dialog-check-waiting = Wird gegen ffmpeg geprüft, sobald du aufhörst zu tippen
convert-dialog-checking = Prüfe mit ffmpeg
convert-dialog-choose-folder = Ordner zum Hineinschreiben auswählen
convert-dialog-convert-button = Umwandeln
convert-dialog-custom-label = Eigen
convert-dialog-custom-menu-item = Eigen...
convert-dialog-custom-note = Argumente trennen an Leerzeichen, also keine Anführungszeichen; eingebettetes Cover wird bei eigenen Formaten nicht mitkopiert
convert-dialog-format-not-ready = Das getippte Format hat ffmpeg noch nicht bestanden
convert-dialog-label-extension = Endung
convert-dialog-label-format = Format
convert-dialog-label-into = In
convert-dialog-label-named = Benannt
convert-dialog-mirror = Die Ordner der Bibliothek spiegeln
convert-dialog-nothing-to-convert = Nichts umzuwandeln: jede Zeile wird übersprungen
convert-dialog-pattern-help = / macht einen Ordner, das Format setzt die Endung
convert-dialog-pick-folder = Ordner zum Hineinschreiben wählen
convert-dialog-span-note = { $count } aus einem CUE-Image herausgeschnitten und aus der Bibliothek getaggt
convert-dialog-will-convert = { $count ->
    [one] { $count } von { $total } wird umgewandelt
   *[other] { $count } von { $total } werden umgewandelt
}
convert-dialog-window-title = rox - Umwandeln
convert-ffmpeg-silent-failure = ffmpeg ist fehlgeschlagen, ohne zu sagen warum
convert-flag-attach = -attach liest eine eigene Datei, was hier nicht erlaubt ist
convert-flag-f = Die Endung wählt den Container, also setzt du -f nicht selbst
convert-flag-i = Der Eingang ist der Titel, den du gewählt hast, also setzt du -i nicht selbst
convert-flag-n = -n ist bei jedem Lauf schon dabei
convert-flag-y = Hier überschreibt nichts, also gibt es kein -y; ein Ziel, das es schon gibt, wird übersprungen
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 kbps
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 kbps
convert-preset-wav = WAV
convert-skip-duplicate = zwei Titel landen auf diesem Namen
convert-skip-exists = schon vorhanden
convert-summary-failed = , { $count } fehlgeschlagen
convert-summary-files = { $count ->
    [one] 1 Datei
   *[other] { $count } Dateien
}
convert-summary-line = { $files } nach { $dest }
convert-summary-skipped = , { $count } übersprungen
convert-summary-stopped = Gestoppt, { $files } nach { $dest }
convert-version-answered = { $binary } lief, meldete aber keine Version

## Duplicates
duplicates-auto-select = Automatisch auswählen
duplicates-check-to-trash = Kopien ankreuzen, um sie in den Papierkorb zu legen
duplicates-copy-count = { $count ->
    [one] 2 Kopien
   *[other] { $count } Kopien
}
duplicates-different-albums = verschiedene Alben
duplicates-filter-placeholder = Nach Titel, Interpret oder Ordner filtern
duplicates-groups-summary = { $groups ->
    [one] 1 Gruppe, { $extras ->
        [one] { $extras } zusätzliche Kopie
       *[other] { $extras } zusätzliche Kopien
    }
   *[other] { $groups } Gruppen, { $extras ->
        [one] { $extras } zusätzliche Kopie
       *[other] { $extras } zusätzliche Kopien
    }
}
duplicates-library-loading = Die Bibliothek lädt noch; versuch es gleich nochmal.
duplicates-no-duplicates = Keine Duplikate gefunden.
duplicates-no-filter-matches = Keine Gruppe passt zum Filter.
duplicates-policy-newest = Neueste behalten
duplicates-policy-oldest = Älteste behalten
duplicates-policy-quality = Beste Qualität behalten
duplicates-scan-hint = Die Bibliothek nach Titeln durchsuchen, die mehr als einmal vorkommen.
duplicates-select-none = Keine auswählen
duplicates-selected-count = { $count } ausgewählt
duplicates-trash-button = { $count ->
    [0] In den Papierkorb
   *[other] In den Papierkorb ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] 1 Datei in den Papierkorb verschoben
   *[other] { $count } Dateien in den Papierkorb verschoben
}
duplicates-trash-result-failed = { $count } in den Papierkorb verschoben, { $failed } fehlgeschlagen
duplicates-trashing = Verschiebe { $done }/{ $total } in den Papierkorb
duplicates-window-title = rox - Duplikate

## Genre-Tagger

tag-genres-empty = Jeder Titel hat ein Genre. Spiel etwas ab, um es neu zu taggen.
tag-genres-heading = Genres taggen
tag-genres-input-placeholder = Genre eintippen
tag-genres-key-pick = Wählen
tag-genres-key-add = Ins Feld
tag-genres-key-album = Ganzes Album
tag-genres-library-loading = Die Bibliothek lädt noch; versuch es gleich nochmal.
tag-genres-no-file = Die Bibliothek hat keine Datei zu diesem Titel.
tag-genres-no-suggestions = Kein Vorschlag; tipp ein Genre ein.
tag-genres-progress = { $at } von { $total } ohne Genre
tag-genres-skip = Überspringen
tag-genres-thinking = Nachbarschaft wird gelesen
tag-genres-undo = Rückgängig
tag-genres-unwritable = Dieser Titel liegt in einem gemeinsamen Cue-Image, sein Genre lässt sich nicht schreiben. Überspring ihn.
tag-genres-window-title = rox - Genres taggen
tag-genres-looking-up = Frage Last.fm
tag-genres-lookup = Bei Last.fm nachschlagen
tag-genres-auto-lookup = Automatisch
tag-genres-lookup-found = Last.fm taggt { $artist } als: { $tags }
tag-genres-lookup-none = Last.fm hat keine Tags für { $artist }.
tag-genres-lookup-off = Online-Künstlersuche ist in den Einstellungen aus.
tag-genres-why-acoustic = { $count ->
    [one] { $count } Titel, der ähnlich klingt
   *[other] { $count } Titel, die ähnlich klingen
}
tag-genres-why-album = { $count ->
    [one] { $count } Titel auf diesem Album
   *[other] { $count } Titel auf diesem Album
}
tag-genres-why-artist = { $count ->
    [one] { $count } Titel von diesem Künstler
   *[other] { $count } Titel von diesem Künstler
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Das ganze Album des Titels und seinen { $count } Nachbarn taggen
   *[other] Das ganze Album des Titels und seine { $count } Nachbarn taggen
}
tag-genres-apply = Übernehmen
tag-genres-queue-ask = Warteschlange starten?
tag-genres-queue-ask-body = Eine Zifferntaste oder ein Klick auf einen Vorschlag schreibt das Genre sofort in die Datei und geht zum nächsten Titel. Das gilt auch für ein getipptes Genre. Rückgängig nimmt das letzte zurück.
tag-genres-write-ask = Genre auf { $genre } setzen?
tag-genres-write-ask-body = { $count ->
    [one] Das schreibt das Genre in { $count } Datei. Rückgängig nimmt es zurück.
   *[other] Das schreibt das Genre in { $count } Dateien. Rückgängig nimmt es zurück.
}
tag-genres-begin = Warteschlange starten
tag-genres-col-genre = Genre
tag-genres-col-match = Treffer
tag-genres-col-why = Warum
tag-genres-current-genre = Genre: { $genre }
tag-genres-idle = Es läuft nichts. Starte die Warteschlange, um die Titel ohne Genre durchzugehen, oder spiel etwas ab, um es neu zu taggen.
tag-genres-idle-selected = Nichts ausgewählt. Wähle einen Titel aus, um ihn zu taggen, oder starte die Warteschlange, um die Titel ohne Genre durchzugehen.
tag-genres-follow = Folgen
tag-genres-no-genre = Noch kein Genre
tag-genres-stop = Warteschlange beenden
tag-genres-untagged-count = { $count ->
    [one] { $count } Titel ohne Genre
   *[other] { $count } Titel ohne Genre
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Schreibe { $done } von { $total }

## Smart playlists
smart-playlist-damaged = Die gespeicherten Regeln dieser Playlist sind beschädigt und lassen sich weder lesen noch bearbeiten.
smart-playlist-edit-title = Intelligente Playlist bearbeiten
smart-playlist-limit-label = Limit
smart-playlist-limit-placeholder = Kein Limit
smart-playlist-locked = Die Regeln dieser Playlist wurden von einer neueren rox-Version gespeichert und lassen sich hier nicht bearbeiten.
smart-playlist-match-count = { $count ->
    [one] 1 Titel passt
   *[other] { $count } Titel passen
}
smart-playlist-matched-tracks = Passende Titel
smart-playlist-new-title = Neue intelligente Playlist
smart-playlist-no-matches = Keine Titel passen
smart-playlist-query-label = Suche
smart-playlist-sort-default = Standardreihenfolge
smart-playlist-sort-added = Hinzugefügt
smart-playlist-sort-label = Sortierung
smart-playlist-unknown-field = "{ $field }:" ist kein Feld, also passt der Begriff als reiner Text
smart-playlist-any-text = Beliebiger Text
smart-playlist-face-rules = Regeln
smart-playlist-face-text = Text
smart-playlist-find-by = Titel finden über
smart-playlist-more-tags = Weitere Tags
smart-playlist-no-rule = Regeln können "{ $term }" nicht darstellen, also bleibt diese Suche Text
smart-playlist-op-at-least = ist mindestens
smart-playlist-op-at-most = ist höchstens
smart-playlist-op-empty = ist leer
smart-playlist-op-has = enthält
smart-playlist-op-has-not = enthält nicht
smart-playlist-op-in = ist in
smart-playlist-op-is = ist
smart-playlist-op-is-not = ist nicht
smart-playlist-op-less = ist weniger als
smart-playlist-op-more = ist mehr als
smart-playlist-op-never = nie
smart-playlist-op-no = nein
smart-playlist-op-not-in = ist nicht in
smart-playlist-op-not-within = nicht in den letzten
smart-playlist-op-older = vor mehr als
smart-playlist-op-within = in den letzten
smart-playlist-op-yes = ja
smart-playlist-rule-add = Regel hinzufügen
smart-playlist-rule-blank = Ohne Wert entfällt die Regel
smart-playlist-rule-blank-number = Ohne Zahl entfällt die Regel
smart-playlist-rule-every = Ein Titel muss jede Regel erfüllen
smart-playlist-rule-never-in = Nie gespielte Titel sind dabei
smart-playlist-rule-never-out = Nie gespielte Titel fehlen
smart-playlist-rule-number = Eine ganze Zahl eingeben
smart-playlist-rule-length = Gib Minuten und Sekunden ein, etwa 3:30
smart-playlist-rule-rate = Gib eine Rate in kHz ein, etwa 44.1
smart-playlist-rule-path = Gib den ganzen Pfad an, wie /Music/Jazz
smart-playlist-rule-quote = Die Suche findet keine Anführungszeichen, also fallen sie weg
smart-playlist-rule-subfolders = Unterordner zählen mit
smart-playlist-slip-and = "{ $word }" wird als Text gesucht. Ohnehin muss jeder Begriff passen, also weglassen
smart-playlist-slip-days = "{ $term }" ist keine Anzahl von Tagen. Schreib es wie lastplayed:<200d
smart-playlist-slip-folder = Für einen einzelnen Ordner gehört der ganze Pfad hinter das Gleichheitszeichen, wie folder:="/Music/Jazz"
smart-playlist-slip-hyphen = "{ $term }" wird als Text gesucht. Ein Bindestrich schließt nur mit einem Feld aus, wie -title:live
smart-playlist-slip-lyrics = "{ $term }" wird als Text gesucht, nicht in den Liedtexten. has:lyrics findet Titel mit Liedtext, -lyrics die ohne
smart-playlist-slip-not = "{ $word }" wird als Text gesucht. Zum Ausschließen einen Bindestrich vor ein Feld setzen, wie -genre:rock
smart-playlist-slip-number = "{ $term }" ist keine Zahl. Schreib es wie { $field }:>=4
smart-playlist-slip-or = Es gibt kein ODER, also wird "{ $word }" als Text gesucht. Jeder Begriff muss passen
smart-playlist-slip-stars = Bewertungen gehen von 0 bis 5
smart-playlist-slip-unit = "{ $word }" wird als Text gesucht. Tage schreibt man als d ohne Leerzeichen, wie lastplayed:<200d
smart-playlist-slip-year = Jahre lassen sich nicht vergleichen. year:199 findet die 1990er
smart-playlist-unit-days = { $count ->
    [one] Tag
   *[other] Tagen
}
smart-playlist-unit-days-ago = { $count ->
    [one] Tag
   *[other] Tagen
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Fragen
grouping-add-whole = Ganze Gruppierung
grouping-add-onward = Ab dem Titel
grouping-add-picked = Nur meine Auswahl
grouping-ask-intro = Titel eines Albums mit demselben Gruppierungs-Tag können zusammengehören, etwa Songs, die ineinander übergehen. Du hast einige davon ausgewählt und den Rest weggelassen.
grouping-ask-name = Gruppierung: { $name } ({ $album })
grouping-ask-reach = Dieses Tag in deiner Bibliothek: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] { $count } weiterer Titel
   *[other] { $count } weitere Titel
}
grouping-ask-more-groupings = { $count ->
    [one] { $count } weitere Gruppierung
   *[other] { $count } weitere Gruppierungen
}
grouping-ask-others = Andere Gruppierungs-Tags in deiner Bibliothek: { $count }
grouping-ask-more = { $count } weitere
grouping-ask-queue = Was soll in die Warteschlange, wenn du einen Teil einer Gruppierung hinzufügst?
grouping-ask-playlist = Was soll in eine Playlist, wenn du einen Teil einer Gruppierung hinzufügst?
grouping-ask-whole = Fügt alle ihre Titel in Albumreihenfolge hinzu.
grouping-ask-onward = Fügt den ausgewählten Titel und die danach hinzu.
grouping-ask-picked = Fügt die ausgewählten Titel hinzu und sonst nichts. Nimm das, wenn deine Gruppierungs-Tags Genres oder Stimmungen sind.
grouping-ask-adds = Diesmal auch: { $titles }
grouping-ask-adds-count = { $count ->
    [one] Diesmal ist das { $count } weiterer Titel.
   *[other] Diesmal sind das { $count } weitere Titel.
}
grouping-ask-adds-none = Diesmal kommt nichts weiter dazu.
grouping-ask-queue-later = rox macht das ab jetzt immer so, wenn du etwas zur Warteschlange hinzufügst, und fragt nicht mehr. Ändern kannst du es unter Einstellungen > Wiedergabe.
grouping-ask-playlist-later = rox macht das ab jetzt immer so, wenn du etwas zu einer Playlist hinzufügst, und fragt nicht mehr. Ändern kannst du es unter Einstellungen > Wiedergabe.
grouping-ask-add = Hinzufügen
playlist-create-not-savable = Benenne die Playlist, um sie zu speichern
playlist-create-placeholder = Playlistname
playlist-create-rename-title = Playlist umbenennen
playlist-create-title = Neue Playlist
playlist-create-folder-title = Neuer Ordner
playlist-create-folder-rename-title = Ordner umbenennen
playlist-create-folder-placeholder = Ordnername
playlist-create-folder-not-savable = Benenne den Ordner, um ihn zu speichern
playlist-create-in-folder = In { $folder }
playlist-create-in-rox = In rox
playlist-create-on-service = Bei { $service }
playlist-create-where = Wo
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Gib dem Titel einen Namen, um ihn zu speichern
track-title-saving = Name wird gespeichert
track-title-window-title = rox - Titel umbenennen

## Cover tools
cover-art-back = Rückseite
cover-art-disc = CD
cover-art-front = Vorderseite
cover-artwork = Bild
    .description = Welches Bild gezeigt wird; ein Slot, den die Datei nicht hat, fällt auf die Vorderseite zurück
cover-animated = Animiertes Cover
    .description = Spielt ein animiertes Cover aus dem Albumordner, etwa cover.gif, cover.webp oder cover.mp4, während die Musik läuft
cover-animated-needs-ffmpeg = Das animierte Cover dieses Albums ist ein Video, und zum Abspielen wird FFmpeg benötigt.
cover-disc-style = CD-Stil
    .description = Das Bild als CD oder als Etikett einer Schallplatte darstellen
cover-disc-off = Aus
cover-disc-cd = CD
cover-disc-vinyl = Schallplatte
cover-editor-choose-image = Bild wählen
cover-editor-from-folder = Aus { $file } im Ordner, nicht im Titel
cover-editor-multiple = Mehrere
cover-editor-none = Keins
cover-editor-not-an-image = Diese Datei ist kein Bild, das rox einbetten kann
cover-editor-not-decoded = Dieses Bild ließ sich nicht dekodieren
cover-editor-reading = Lese das aktuelle Cover
cover-editor-remove = Entfernen
cover-editor-replace = Ersetzen
cover-editor-revert = Zurücknehmen
cover-editor-save-errors = { $count ->
    [one] { $count } Datei fehlgeschlagen; { $error }
   *[other] { $count } Dateien fehlgeschlagen; { $error }
}
cover-editor-saving-progress = Speichere { $done }/{ $total }
cover-editor-search-online = Online suchen
cover-editor-section = Cover
cover-editor-slot-back = Rückseite
cover-editor-slot-front = Vorderseite
cover-editor-slot-media = Medium
cover-editor-slot-artist = Interpret
cover-inspector-window-title = rox - Cover
cover-inspector-fit = Einpassen
cover-inspector-actual-size = 1:1
cover-inspector-copy = Kopieren
cover-inspector-save = Speichern
cover-inspector-position = { $index } von { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent } %
cover-inspect = In voller Größe ansehen
shader-read-error = Lesen von { $path }: { $error }
plugin-sync-still-paging = { $collection } liefert nach { $pages } Seiten immer noch weitere
cover-editor-will-remove = Wird entfernt
cover-editor-window-title = rox - Cover
cover-matcher-blocked-fetching = Hole das volle Bild
cover-matcher-blocked-no-cover = Kein Cover zum Setzen
cover-matcher-blocked-pick = Ein Cover wählen, um es zu setzen
cover-matcher-cover-count = { $count ->
    [one] 1 Cover
   *[other] { $count } Cover
}
cover-matcher-editor-closed = Der Cover-Editor wurde geschlossen
cover-matcher-no-covers = Keine Cover gefunden
cover-matcher-search-failed = Suche fehlgeschlagen: { $error }
cover-matcher-searching = Suche
cover-matcher-set-cover = Cover setzen
cover-matcher-setting = Setze...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Nicht unterstütztes Bildformat
cover-matcher-window-title = rox - Cover finden
cover-spin = Drehen
    .description = Die CD drehen, während ein Titel läuft; gilt für den CD-Slot oder einen CD-Stil
cover-spin-disc = CD drehen
cover-spin-ramp = Anlauf
    .description = Wie lange die CD braucht, um auf volle Drehzahl zu kommen, und um wieder auszulaufen
cover-spin-speed = Drehzahl
    .description = Volle Drehzahl, in Umdrehungen pro Minute
cover-fit = Einpassung
    .description = Einpassen zeigt das ganze Bild; Zuschneiden füllt das Panel und schneidet den Überstand ab; Strecken füllt es und ignoriert das Seitenverhältnis
cover-fit-crop = Zuschneiden
cover-fit-letterbox = Einpassen
cover-fit-stretch = Strecken
cover-search-blocked-format = Keine Coversuche möglich: In diese Datei ({ $format }) kann rox kein Cover speichern
cover-search-blocked-missing = Keine Coversuche möglich: Die Datei dieses Titels fehlt
cover-search-blocked-offline = Keine Coversuche möglich: Unter Einstellungen > { $page } sind alle Coverquellen ausgeschaltet
cover-search-blocked-remote = Keine Coversuche möglich: Dieser Titel ist keine Datei auf diesem Computer
cover-search-blocked-unlisted = Keine Coversuche möglich: Dieser Titel ist nicht in deiner Bibliothek
cover-suggest-confirm = Bestätigen
cover-suggest-confirm-hint = Dieses Cover in die Dateien des Albums speichern
cover-suggest-failed = Das Cover konnte nicht gespeichert werden: { $reason }
cover-title = Cover
cover-preset-turntable = Plattenspieler
cover-preset-cd-player = CD-Player
cover-preset-disc-scan = Disc-Scan
cover-preset-preview = Vorschau

## Lyrics
lyrics-always-centered = Immer zentriert
    .description = Die Enden auffüllen, damit auch erste und letzte Zeile mittig stehen können
lyrics-bold = Fett
lyrics-build-word-by-word = Den Wörtern beim Singen folgen
    .description = Einen Lesekopf durch die aktive Zeile laufen lassen. Synchron nur bei Texten mit einer Zeit für jedes Wort, Immer schätzt ihn bei den übrigen
lyrics-edge-bottom = Unten
lyrics-edge-top = Oben
lyrics-edit-clear = Entfernen
lyrics-edit-clear-all-times = Alle Zeiten
lyrics-edit-clear-word-times = Wortzeiten
lyrics-edit-detail-by = Blatt von
lyrics-edit-detail-language = Gesungen auf
lyrics-edit-detail-length = Länge
lyrics-edit-details = Details
lyrics-edit-details-fill = Vom Titel übernehmen
lyrics-edit-format-plain = einfacher Text
lyrics-edit-hint-line = um eine Zeile zu stempeln, oder
lyrics-edit-hint-to-save = zum Speichern,
lyrics-edit-hint-word = um ein Wort zu stempeln
lyrics-edit-language-invalid = Ein Sprachcode sieht aus wie en, ja oder ja-Latn
lyrics-edit-loading = Lade das Blatt
lyrics-edit-lyrics = Songtext bearbeiten
lyrics-edit-needs-times = Übersetzungen, Lesungen und Stimmen erscheinen, sobald die Zeilen Zeiten haben
lyrics-edit-offset = Versatz
lyrics-edit-offset-unit = s
lyrics-edit-reading = Lesung
lyrics-edit-reading-for = Lesung für
lyrics-edit-reading-kana = Schreib die Lesung in Hiragana oder Katakana
lyrics-edit-reading-kanji-only = Eine Lesung steht nur über Kanji, markiere also nur die Kanji
lyrics-edit-reading-pick = Markiere Kanji im Songtext oder setze den Cursor daneben, um ihnen eine Lesung zu geben
lyrics-edit-reading-placeholder = Wie es gelesen wird, in Kana
lyrics-edit-saves-beside = Speichert als { $format } in { $file }, die { $old }-Datei bleibt
lyrics-edit-saves-sidecar = Speichert als { $format } in { $file }
lyrics-edit-saves-store = Speichert als { $format } im Songtextordner von rox
lyrics-edit-saves-tag = Speichert als { $format } im Songtext-Tag des Titels
lyrics-edit-saving = Speichere
lyrics-edit-section = Songtext
lyrics-edit-stamp = Stempeln
lyrics-edit-stamp-time = { $time } stempeln
lyrics-edit-stamp-word = Wort stempeln
lyrics-edit-translating = Übersetze
lyrics-edit-translation = Übersetzung
lyrics-edit-translation-no-line = Setze den Cursor auf eine Songtextzeile, um sie zu übersetzen
lyrics-edit-translation-placeholder = Übersetzung eingeben, dann Enter drücken
lyrics-edit-voice = Stimme
lyrics-edit-voice-add = Hinzufügen
lyrics-edit-voice-for = Stimme für
lyrics-edit-voice-no-line = Setze den Cursor auf eine Songtextzeile oder markiere mehrere, um ihnen eine Stimme zu geben
lyrics-edit-voice-none = Keine Stimme
lyrics-edit-voice-placeholder = Neue Stimme
lyrics-edit-warning-count = { $at } von { $count }
lyrics-edit-warning-empty-voice = Diese Stimme hat keinen Namen, die Zeile hat also keine
lyrics-edit-warning-line = Zeile { $line }
lyrics-edit-warning-offset = Der Versatz ist keine Zahl und wird ignoriert
lyrics-edit-warning-orphan-background = Dieser Hintergrundgesang hat keine Songtextzeile darüber und wird nicht gezeigt
lyrics-edit-warning-orphan-translation = Diese Übersetzung hat keine Songtextzeile darüber und wird nicht gezeigt
lyrics-edit-warning-reading = Eine Lesung braucht Kana über reinen Kanji, diese erscheint daher als Text
lyrics-edit-warning-time = Diese Zeit ist nicht lesbar, die Zeile wird nicht gezeigt
lyrics-edit-warning-translation = Der Sprachcode dieser Übersetzung ist nicht lesbar, sie wird nicht gezeigt
lyrics-edit-warning-translation-voice = Eine Übersetzung übernimmt die Stimme ihrer Zeile, die Stimme hier wird ignoriert
lyrics-edit-warning-untimed = Diese Zeile hat noch keine Zeit und erscheint nicht, während der Song läuft
lyrics-edit-warning-word-time = Eine Wortzeit in dieser Zeile ist nicht lesbar und erscheint als Text
lyrics-edit-window-title = rox - Songtext bearbeiten
lyrics-fade-lines-in = Zeilen einblenden
    .description = Eine Zeile aus dem Dunklen hochblenden, sobald sie die aktive wird
lyrics-falloff-edge = Abdunkelseite
    .description = Welche Seite der aktiven Zeile abgedunkelt wird
lyrics-find-online = Songtext online finden...
lyrics-follow-playback = Wiedergabe folgen
    .description = Die aktive Zeile in die Mitte gleiten lassen, während ein synchrones Blatt läuft
lyrics-line-accent = Aktuelle Zeile hervorheben
    .description = Die gerade gesungene Zeile in der Akzentfarbe zeichnen
lyrics-wheel = Mausrad
    .description = Was das Scrollen bewirkt, solange ein synchrones Blatt dem Song folgt. „Songtext durchsehen“ scrollt das Blatt, ohne den Song zu verändern, kehrt nach ein paar Sekunden zur gesungenen Zeile zurück und bewirkt nichts, wo nur eine Zeile Platz hat. „Wiedergabe bewegen“ springt im Song Zeile für Zeile
lyrics-wheel-browse = Songtext durchsehen
lyrics-wheel-seek = Wiedergabe bewegen
lyrics-font = Schrift
    .description = Die Schrift des Songtexts; Standard folgt der App-Schrift
lyrics-furigana = Furigana
    .description = Die Lesungen eines Blatts klein über den Kanji zeigen, zu denen sie gehören
lyrics-gap-threshold = Lücken-Schwellwert
    .description = Wie lange ein Intro oder eine Lücke laufen muss, bevor es eine Pause gibt
lyrics-follow-words-off = Aus
lyrics-follow-words-synced = Synchron
lyrics-follow-words-always = Immer
lyrics-head-build = Aufbau
lyrics-head-fill = Füllung
lyrics-hide-upcoming = Kommende Zeilen verbergen
    .description = Jede Zeile, die der Abspielkopf noch nicht erreicht hat, verborgen halten, damit sich das Blatt beim Abspielen aufdeckt
lyrics-one-line = Eine Zeile auf einmal
    .description = Zeigt nur die gerade gesungene Zeile, mittig im Panel, damit auch ein flaches Panel sie fasst
lyrics-lead-in-rest = Pause vorm Einsatz
    .description = Vor einem langen Intro eine leere Pause zeigen, damit die erste Zeile einblendet, wenn sie kommt
lyrics-line-falloff = Abdunklung
    .description = Wie stark jede Zeile pro Schritt weg von der aktiven abdunkelt
lyrics-line-spacing = Zeilenabstand
    .description = Wie weit die synchronen Zeilen auseinanderliegen, als Vielfaches der Textgröße
lyrics-look-again = Erneut suchen
lyrics-mark-dots = Punkte
lyrics-mark-note = Note
lyrics-marked-notice = Als ohne Songtext markiert
lyrics-matcher-blocked-no-match = Kein Treffer zum Übernehmen
lyrics-matcher-blocked-pick = Einen Treffer zum Übernehmen wählen
lyrics-matcher-blocked-saving = Speichere den Text
lyrics-matcher-match-count = { $count ->
    [one] 1 Treffer
   *[other] { $count } Treffer
}
lyrics-matcher-no-query = Dieser Titel hat keinen Interpreten und Titel zum Abgleichen
lyrics-matcher-pick-preview = Einen Treffer für die Vorschau wählen
lyrics-matcher-raw = Rohtext
lyrics-matcher-search-failed = Suche fehlgeschlagen: { $error }
lyrics-matcher-searching = Suche
lyrics-matcher-no-matches = Keine Treffer gefunden
lyrics-matcher-synced-tag = { $provider }  synchron
lyrics-matcher-word-synced-tag = { $provider }  Wort für Wort synchron
lyrics-matcher-window-title = rox - Songtext finden
lyrics-no-lyrics-notice = Kein Songtext
lyrics-no-lyrics-track = Kein Songtext für diesen Titel
lyrics-pick-match = { $count ->
    [one] { $count } Treffer ansehen
   *[other] Aus { $count } Treffern wählen
}
lyrics-read-head-style = Lesekopf
    .description = Wie die aktive Zeile den Kopf zeigt: als Karaoke-Füllung, die darüberzieht, oder Wort für Wort aufgebaut
lyrics-rest-in-gaps = Pause in Lücken
    .description = Bei einer langen Instrumentallücke auf eine leere Pause wechseln, statt die letzte Zeile zu halten
lyrics-rest-marker = Pausenzeichen
    .description = Was eine wortlose Zeile in einem synchronen Blatt zeigt, die Lücken und Leerzeilen
lyrics-hide-notices = Leerhinweise ausblenden
    .description = Lässt die Fläche ohne Titel oder ohne Songtext leer; Suchknopf und Songname folgen weiter ihren eigenen Schaltern
lyrics-hide-empty = Ohne Songtext einklappen
    .description = Ohne Titel oder ohne Songtext nimmt das Panel keinen Platz ein, und die Panels daneben rücken zusammen
lyrics-search-button = Online-Suchtaste
    .description = Die Suchtaste auf der leeren Fläche zeigen; das Rechtsklick-Menü findet Songtexte trotzdem
lyrics-search-online = Online suchen
lyrics-show-song-name = Songnamen anzeigen
    .description = Den Namen des Titels auf der leeren Fläche zeigen, über der Zeile ohne Songtext
lyrics-text-size = Textgröße
    .description = Der Songtext; die Zeilenhöhe der synchronen Anzeige folgt ihm
lyrics-title = Songtext
lyrics-title-unsynced = Titel über unsynchronem Blatt
    .description = Den Titel des Stücks über ein unsynchrones Blatt heften, damit ein kurzes Panel ihn noch zeigt
lyrics-translation = Übersetzung
lyrics-translations = Übersetzungen
    .description = Die Übersetzung eines Blatts als kleinere Zeile unter jeder Textzeile zeigen; das Menü wählt die Sprache, wenn es mehrere gibt
lyrics-unsure-notice = Kein Treffer war sicher genug zum Speichern
lyrics-unsung-dim = Ungesungenes abdunkeln
    .description = Wie stark die Füllung den noch nicht gesungenen Teil der aktiven Zeile abdunkelt
lyrics-voice-colours = Stimmen einfärben
    .description = Die Zeilen jeder Stimme in einem Duett oder Gruppenlied vom Rest abheben
lyrics-wipe-lyrics = Songtext löschen
lyrics-word-accent = Neue Wörter hervorheben
    .description = Beim Aufbau erscheint jedes Wort in der Akzentfarbe und geht dann in die Textfarbe über
lyrics-wrap-lines = Lange Zeilen umbrechen
    .description = Eine für das Panel zu breite Zeile in die nächste Reihe laufen lassen, statt sie abzuschneiden
lyrics-preset-karaoke = Karaoke
lyrics-preset-teleprompter = Teleprompter
lyrics-preset-quiet = Ruhig

## Analysis passes
pass-acoustic-body = { $model } ermittelt, wie jeder Titel klingt, damit die Bibliothek Musik finden kann, die dem Laufenden ähnelt. Alles läuft auf diesem Rechner, und schon Beschriebenes wird übersprungen. { $lands }
pass-acoustic-lands-database = Die Ergebnisse landen in der Bibliotheksdatenbank, deine Dateien bleiben unangetastet.
pass-acoustic-lands-tags = Die Ergebnisse landen in der Bibliotheksdatenbank und bei MP3, FLAC, Opus, WavPack, Monkey's Audio und Musepack zusätzlich in den Tags jeder Datei, damit sie einen Neuaufbau der Datenbank überstehen. Andere Formate behalten nur die Kopie in der Datenbank.
pass-acoustic-title = { $count ->
    [one] 1 Titel analysieren?
   *[other] { $count } Titel analysieren?
}
pass-analyze = Analysieren
pass-estimate-at = { $estimate } bei { $workers_phrase }.
pass-estimate-button = Schätzen
pass-estimating = Schätze...
pass-measure = Messen
pass-no-estimate = Auf diesem Rechner lief noch nichts, also gibt es keine Schätzung. Schätzen misst ein paar Titel und rechnet den Rest daraus hoch.
pass-replaygain-body = Jede Datei wird dekodiert und gemessen, damit sie in der Lautheit läuft, auf die sie gemastert wurde. Alben werden als Ganzes gemessen, wenn allen ihren Titeln eine Verstärkung fehlt. { $lands }
pass-replaygain-lands-database = Die Werte landen in der Bibliotheksdatenbank, deine Dateien bleiben unangetastet.
pass-replaygain-lands-tags = Die Werte werden zurück in die Tags jeder Datei geschrieben, wo jeder andere Player sie liest.
pass-replaygain-title = { $count ->
    [one] 1 Titel messen?
   *[other] { $count } Titel messen?
}
pass-tempo-body = Zwei halbminütige Fenster jeder Datei werden dekodiert und die Schläge gezählt; sind die beiden uneins, kommen weitere Fenster dazu, damit die Bibliothek zeigen kann, wie schnell ein Titel läuft. Am besten klappt das bei Musik, die zum Klick eingespielt wurde; was sich nicht messen lässt, wird übersprungen. Die Werte landen in der Bibliotheksdatenbank, deine Dateien bleiben unangetastet.
pass-tempo-retry-body = Diese Titel hat ein früherer Durchlauf schon abgehört und keinen Beat darin gefunden. Ein neuer Versuch dekodiert jeden davon noch einmal, das lohnt sich also erst, wenn das Zählen der Schläge besser geworden ist.
pass-tempo-retry-title = { $count ->
    [one] 1 abgelehnten Titel noch einmal abhören?
   *[other] { $count } abgelehnte Titel noch einmal abhören?
}
pass-tempo-title = { $count ->
    [one] Das Tempo von 1 Titel finden?
   *[other] Das Tempo von { $count } Titeln finden?
}
pass-timing = Messe ein paar Titel
pass-timing-failed = Zeitmessung für diese Bibliothek fehlgeschlagen: { $error }
pass-fill = Füllen
pass-sortnames-body = Jeder Interpret wird bei MusicBrainz nach der lateinischen Schreibweise nachgeschlagen, unter der er einsortiert wird, damit 米津玄師 unter Y landet. Der Dienst erlaubt eine Anfrage pro Sekunde, und die gibt das Tempo vor. Die Antworten landen in der Bibliotheksdatenbank, deine Dateien werden nie angefasst.
pass-sortnames-scope-all = Auch Namen nachschlagen, die schon lateinisch einsortiert werden
pass-romanize = Romanisieren
pass-romanize-body = Jeder Titel, jedes Album und jeder Interpret ohne Sortiernamen wird in lateinische Buchstaben übertragen, damit レモン über "lemon" gefunden wird. Koreanisch und Chinesisch brauchen dafür nichts. Japanische Kanji brauchen das Wörterbuch unter Einstellungen > Bibliothek, und IPADIC liest Namen oft genug falsch, dass der Tag-Editor zum Korrigieren da ist. Die Antworten landen in der Bibliotheksdatenbank, deine Dateien werden nie angefasst.
pass-romanize-title = { $count ->
    [one] 1 Namen in lateinische Buchstaben übertragen?
   *[other] { $count } Namen in lateinische Buchstaben übertragen?
}
pass-romanize-skips-kanji = { $kanji } von { $total } Werten sind Kanji und werden übersprungen, bis das japanische Wörterbuch installiert ist. Zu holen unter Einstellungen > Bibliothek.
pass-sortnames-title = { $count ->
    [one] 1 Interpreten nachschlagen?
   *[other] { $count } Interpreten nachschlagen?
}
pass-workers = Arbeitsprozesse

## Search
quick-play-comfortable-rows = Luftige Zeilen
    .description = Jedem Treffer mehr Höhe geben
settings-application-show-in = Klicks auf Album und Interpret
    .description = Adaptiv fügt dem Abfragefeld ein Tag hinzu, wenn die Arbeitsfläche eins hat, und öffnet sonst die Suche. Suche öffnet immer die Suche, auch aus dem Abfragefeld
settings-application-show-in-search = Suche
settings-application-show-in-adaptive = Adaptiv
quick-play-whole = Alben, Interpreten und Genres
    .description = Was ein Klick auf ein Album, einen Interpreten oder ein Genre in den Ergebnissen macht
quick-play-whole-show = Anzeigen
quick-play-track = Titel
    .description = Was ein Klick auf einen Titel in den Ergebnissen macht
quick-play-dim = Hintergrund abdunkeln
    .description = Das Hauptfenster hinter der Suche abdunkeln
quick-play-keep-open = Offen lassen
    .description = Die Suche über dem Hauptfenster nach einer Auswahl offen lassen
quick-play-terms = Suchbegriffe
    .description = Begriffe wie title: und year: unter den Treffern zeigen
quick-play-display = Anzeigeoptionen
quick-play-cover = Cover
    .description = Ein Cover-Miniaturbild links von jedem Treffer zeigen
quick-play-duration = Dauer
    .description = Die Länge jedes Treffers rechts zeigen
quick-play-search-placeholder = Bibliothek durchsuchen
quick-play-library-empty = Die Bibliothek ist leer
quick-play-subtitle = Unterzeile
    .description = Interpret und Album unter jedem Treffer zeigen
quick-play-syntax-absent = Zeilen ganz ohne Wert
    .example = -year
quick-play-syntax-exclude = Alles außer den Treffern
    .example = -genre:rock
quick-play-syntax-field = Ein Feld festlegen, Werte mit Leerzeichen in Anführungszeichen
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Jedes andere Tag in deinen Dateien, nach seinem Namen
    .example = tag:mood:calm
quick-play-syntax-free = Trifft Titel, Interpret, Album-Interpret, Album oder Genre
    .example = daft punk
quick-play-syntax-numeric = Eine Zahl vergleichen; plays:0 und added:<90d gehen genauso
    .example = rating:>=4
quick-play-syntax-length = Länger als fünf Minuten
    .example = length:>5:00
quick-play-syntax-lyrics = Titel mit Liedtext
    .example = has:lyrics
quick-play-syntax-title = Suchsyntax
quick-play-syntax-year = Ziffern, ein Präfix nimmt also das ganze Jahrzehnt
    .example = year:199
quick-play-hint-folder = ein Ordner samt Inhalt
quick-play-hint-not-within = { $count ->
    [one] nicht am letzten Tag
   *[other] nicht in den letzten { $count } Tagen
}
quick-play-hint-not-within-or-never = { $count ->
    [one] nicht am letzten Tag oder nie
   *[other] nicht in { $count } Tagen oder nie
}
quick-play-hint-older = { $count ->
    [one] vor mehr als einem Tag
   *[other] vor mehr als { $count } Tagen
}
quick-play-hint-played = mindestens einmal gespielt
quick-play-hint-played-more = { $count ->
    [one] mehr als einmal gespielt
   *[other] mehr als { $count } Mal gespielt
}
quick-play-hint-stars = { $count ->
    [one] 1 Stern
   *[other] { $count } Sterne
}
quick-play-hint-stars-up = { $count ->
    [one] 1 Stern oder mehr
   *[other] { $count } Sterne oder mehr
}
quick-play-hint-unplayed = nie gespielt
quick-play-hint-unrated = nicht bewertet
quick-play-hint-within = { $count ->
    [one] am letzten Tag
   *[other] in den letzten { $count } Tagen
}
quick-play-syntax-folder = Ein Ordner samt Inhalt, über einen beliebigen Teil des Pfads
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Nur dieser Ordner samt Inhalt, über den ganzen Pfad
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = In den letzten 30 Tagen gespielt
    .example = lastplayed:<30d
quick-play-syntax-stale = In den letzten 200 Tagen nicht gespielt oder noch nie
    .example = -lastplayed:<200d
quick-play-tag-album = Album
quick-play-tag-artist = Interpret
quick-play-tag-genre = Genre

## Drawer panel
drawer-add-tooltip = Schubladen-Panel hinzufügen
drawer-slot-drawer = Schubladen-Panel: { $panel }
drawer-answers = Reagiert auf
    .description = Welche Auswahl die Schublade öffnet: nur das eigene Hauptpanel, oder jedes Panel außerhalb
drawer-dim = Abdunkeln
    .description = Wie stark das Hauptpanel hinter der offenen Schublade abdunkelt
drawer-edge = Kante
    .description = Die Kante, an der die Schublade liegt und aus der sie herausfährt
drawer-edge-bottom = Unten
drawer-edge-top = Oben
drawer-handle = Griff
    .description = Den Griff an der Panelkante zeigen. Versteckt zeigt sich nichts von der Schublade, bis etwas gewählt wird, und der Griff bleibt dann, solange die Auswahl hält, damit eine zugeklappte Schublade wieder herausgezogen werden kann
drawer-open-on = Öffnen bei
    .description = Verweilen auf dem Griff öffnet die Schublade immer; Auswahl nimmt eine Wahl im Hauptpanel dazu
drawer-pin-open = Offen anheften
drawer-reveal = Auszug
    .description = Wie viel vom Panel die offene Schublade bedeckt
drawer-scope-elsewhere = Anderswo
drawer-scope-main = Hauptpanel
drawer-title = Schublade
drawer-trigger-hover = Überfahren
drawer-trigger-selection = Auswahl

## Popover panel

popover-color = Farbe
popover-empty = Leer. Schalte den Entwurfsmodus ein, um ein Panel hinzuzufügen
popover-fit = An Inhalt anpassen
    .description = Öffnet so hoch wie die Liste darin, unabhängig von der Höhe unten. Ein Panel ohne eigene Höhe öffnet in der Höhe unten
popover-height = Höhe
    .description = Wie hoch das Panel aufgeht. In einem Fenster mit weniger Platz schrumpft es
popover-icon = Symbol
    .description = Das Symbol auf der Schaltfläche. Ohne Symbol und ohne Beschriftung zeigt sie das Symbol des Panels, das sie öffnet
popover-label = Beschriftung
    .description = Der Text auf der Schaltfläche, neben dem Symbol oder an seiner Stelle
popover-preset-playback-menu = Wiedergabemenü
popover-slot-panel = Popover-Panel: { $panel }
popover-title = Popover
popover-width = Breite
    .description = Wie breit das Panel aufgeht. In einem Fenster mit weniger Platz schrumpft es

## Mini player
mini-tip-back = Zurück zum vollen Layout
mini-tip-shrink = Auf den Mini-Player schrumpfen

## System tray
tray-open = Öffnen
tray-pause = Pause
tray-play = Abspielen
tray-quit = Beenden

## Window controls
window-controls-close = Schließen
window-controls-maximize = Maximieren
window-controls-exit-fullscreen = Vollbild beenden
window-controls-fullscreen-zoom = Vollbild, oder mit Option-Klick zoomen
window-controls-mini-toggle = Mini-Umschalter
window-controls-minimize = Minimieren
window-controls-pieces = Schaltflächen
    .description = Entlang der Leiste ziehen zum Umordnen; zwischen die Zeilen ziehen, oder x und Plus eines Chips nutzen, zum Aus- und Einblenden. Der Mini-Umschalter erscheint, sobald ein Mini-Layout zugewiesen ist
window-controls-pin = Anheften
window-controls-pin-mini-only = Anheften nur im Mini
    .description = Die Anheften-Schaltfläche nur zeigen, solange das Fenster auf dem Mini-Layout ist. Unter Wayland braucht Anheften KWin und eine Installation außerhalb von Flatpak
window-controls-pin-tip-off = Nicht mehr über anderen Fenstern halten
window-controls-pin-tip-on = Über anderen Fenstern halten
window-controls-style = Stil
    .description = Flache Symbole, oder die macOS-Ampeln
window-controls-style-icons = Symbole
window-controls-title = Fenstersteuerung
window-controls-traffic-lights = Ampeln

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Analyse
viz-section-color = Farbe
viz-section-peaks = Spitzen
viz-section-playback = Wiedergabe
viz-section-scale = Skala
viz-section-signal = Signal

## Spectrum panel
spectrum-attack = Anstieg
    .description = Wie lange ein Band braucht, um den größten Teil des Weges zu einem lauteren Pegel zu steigen
spectrum-axis-labels = Achsenbeschriftung
    .description = Den Bereich über das Panel markieren: Oktaven (C1, C2, ...) oder Frequenzen (100, 1k, 10k)
spectrum-bar-gap = Balkenabstand
    .description = Platz zwischen den Balken, größere Abstände lassen weniger Balken zu
spectrum-bar-width = Balkenbreite
    .description = Wie dick jeder Balken zeichnet, dünnere Balken lassen mehr Bänder zu
spectrum-block-gap = Blockabstand
    .description = Die Naht zwischen den Zellen eines Stapels
spectrum-block-height = Blockhöhe
    .description = Wie hoch jede Zelle eines Stapels zeichnet
spectrum-cap-gravity = Fallgeschwindigkeit
    .description = Wie schnell die Spitzenmarken fallen, sobald das Band abfällt
spectrum-ceiling = Decke
    .description = Pegel, der ein Band bis oben füllt, sodass alles Lautere dort hängen bleibt
spectrum-fft-size = FFT-Größe
    .description = Analysefenster; kurz reagiert schnell, lang löst feiner auf
spectrum-floor = Boden
    .description = Pegel am Fuß der Bänder, sodass alles Leisere nichts zeichnet
spectrum-frequency-scale = Frequenzskala
    .description = Wie sich die Bänder über den Bereich verteilen: Log gibt jeder Oktave die gleiche Breite, Mel folgt dem Tonhöhenempfinden, linear gibt jedem Hertz die gleiche Breite
spectrum-gradient-base-color = Grundfarbe
    .description = Das leise Ende des eigenen Verlaufs
spectrum-gradient-cover = Cover
spectrum-gradient-curve = Kurve
    .description = Wie laut ein Pegel werden muss, bevor er die Spitzenfarbe annimmt. 1 mischt gleichmäßig, höhere Werte heben sie für die Spitzen auf
spectrum-gradient-mode = Verlauf
    .description = Die Bänder nach Lautstärke einfärben: der Verlauf des Farbschemas, die Farben des Covers bei Songfarben, oder ein eigenes Paar
spectrum-gradient-theme = Farbschema
spectrum-gradient-tip-color = Spitzenfarbe
    .description = Das laute Ende des eigenen Verlaufs
spectrum-high-bound-description = Höchste Frequenz, die die Balken auswerten
spectrum-high-fft-size = Hohe FFT-Größe
    .description = Analysefenster für die Bänder oberhalb der Teilung
spectrum-hold-on-pause = Bei Pause halten
    .description = Die Balken während der Pause einfrieren, statt sie in die Stille fallen zu lassen
spectrum-labels-frequency = Frequenz
spectrum-labels-pitch = Tonhöhe
spectrum-level-lines = Pegellinien
    .description = Linien bei festen Pegeln quer über das Panel zeichnen
spectrum-level-marks = Pegelmarken
    .description = Die Pegellinien in dBFS beschriften
spectrum-low-bound-description = Tiefste Frequenz, die die Balken auswerten
spectrum-orientation = Ausrichtung
    .description = Die Kante, aus der die Bänder wachsen
spectrum-outline-bars = Balken umreißen
    .description = Jeden Balken als hohle Kontur zeichnen statt als gefüllten Verlauf
spectrum-outline-width = Konturbreite
    .description = Strichstärke der hohlen Balken
spectrum-peak-caps = Spitzenmarken
    .description = Eine Marke an der letzten Spitze jedes Bandes halten
spectrum-release = Abfall
    .description = Wie lange ein Band braucht, um den größten Teil des Weges zu fallen, sobald es leiser wird
spectrum-scale-linear = Linear
spectrum-scale-log = Log
spectrum-scale-mel = Mel
spectrum-section-bands = Bänder
spectrum-split-at = Teilen bei
    .description = Wo die Zonen sich treffen, auf den nächsten Balken gerastet
spectrum-split-zones = Zonen teilen
    .description = Unter- und oberhalb einer Teilfrequenz mit verschiedenen Fenstergrößen analysieren
spectrum-style = Stil
    .description = Klassische Balken, Blöcke im LED-Stil, oder eine durchgehende Linie
spectrum-style-bars = Balken
spectrum-style-blocks = Blöcke
spectrum-style-line = Linie
spectrum-symmetry = Symmetrie
    .description = Das Spektrum um die Mitte falten; vorwärts legt die Tiefen an die Ränder, rückwärts treffen sie sich in der Mitte
spectrum-symmetry-forward = Vorwärts
spectrum-symmetry-reverse = Rückwärts
spectrum-preset-retro = Retro
spectrum-preset-smooth = Fließend
spectrum-preset-ambient = Ambient
spectrum-preset-analyzer = Analysator

## Waveform panel
waveform-bar-gap = Balkenabstand
    .description = Platz zwischen den Balken, null verschmilzt sie zu einer durchgehenden Form
waveform-bar-width = Balkenbreite
    .description = Wie dick jeder Balken zeichnet
waveform-outline = Kontur
    .description = Die Balken nachzeichnen statt sie zu füllen; verschmolzene Balken lesen sich als eine Form
waveform-loudness = Lautheitsband
    .description = Den RMS-Pegel als flacheres Band innerhalb der Spitzenhüllkurve zeichnen
waveform-shade-played = Gespieltes schattieren
    .description = Den Hintergrund hinter dem schon gespielten Teil des Titels einfärben
waveform-split-bars = Balkenfarben teilen
    .description = Die Balkenfarbe für jede Seite des Abspielkopfs selbst wählen, statt der Farbquelle
waveform-played-bars = Gespielte Balken
    .description = Die Balken hinter dem Abspielkopf
waveform-unplayed-bars = Ungespielte Balken
    .description = Die Balken, die noch vor dem Abspielkopf liegen
waveform-gradient-mode = Farbquelle
    .description = Woher Hüllkurve und Band ihre Farben nehmen: die Akzentfarbe, der Verlauf des Farbschemas, das Cover, oder ein eigenes Paar
waveform-scrobble-marker = Scrobble-Marke
    .description = Eine dünne Linie dort, wo der Titel als zu Last.fm gescrobbelt gilt
waveform-bookmarks = Lesezeichen
    .description = Die Lesezeichen des laufenden Titels als Winkel am unteren Rand: Klick springt dorthin, Rechtsklick bearbeitet
waveform-split-channels = Kanäle trennen
    .description = Eine Zeile je Kanal, links über rechts; Mono-Titel bleiben eine einzelne Zeile
waveform-live-mode = Live-Darstellung
    .description = Was der Streifen zeigt, während ein Radiostream läuft: nichts, den Klang des Streams selbst, oder eine Form, die er sich selbst ausdenkt
waveform-live-trace = Spur
waveform-live-motion = Bewegung
waveform-live-window = Live-Fenster
    .description = Sekunden eines Radiostreams, die die laufende Spur umfasst; ein breiteres Fenster bedeutet langsameres Tempo
waveform-live-expression = Bewegungsformel
    .description = x läuft von 0 bis 1 über den Streifen, t sind Sekunden auf der Uhr des Panels; sin cos tan abs sqrt exp ln floor min max clamp mix, dazu + - * / ^ pi und Klammern
waveform-live-expression-error = { $reason }, deshalb zeichnet der Streifen die Standardform

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = unerwartetes Zeichen an Stelle { $at }
expr-error-unknown = unbekannter Name an Stelle { $at }
expr-error-arity = falsche Zahl von Argumenten an Stelle { $at }
expr-error-unclosed = offene Klammer an Stelle { $at }
expr-error-ended = Ausdruck endet zu früh an Stelle { $at }
expr-error-trailing = überzähliger Text an Stelle { $at }
expr-error-too-deep = zu tief verschachtelt an Stelle { $at }
expr-error-too-long = zu lang an Stelle { $at }

waveform-section-live = Live
waveform-streaming = STREAMING
waveform-unavailable = Für diesen Titel gibt es keine Wellenform
waveform-preset-progress = Fortschritt
waveform-preset-solid = Gefüllt
waveform-preset-outline = Kontur
waveform-preset-stereo = Stereo
waveform-preset-blocks = Blöcke

## VU panel
vu-ballistics = Ballistik
    .description = VU integriert die Lautheit langsam; Spitze springt hoch und sinkt sanft ab
vu-ballistics-peak = Spitze
vu-ballistics-vu = VU
vu-cap-gravity = Fallgeschwindigkeit
    .description = Wie schnell die Spitzenmarken fallen, sobald die Anzeige abfällt
vu-channels = Kanäle
    .description = Das Stereopaar trennen, oder auf eine Anzeige falten
vu-channels-mono = Mono
vu-channels-stereo = Stereo
vu-db-scale = dB-Skala
    .description = Beschriftete Gitterlinien an den dB-Marken hinter den Anzeigen zeichnen
vu-gradient-mode = Verlauf
    .description = Die Anzeigen nach Pegel einfärben: der Verlauf des Farbschemas, die Farben des Covers bei Songfarben, oder ein eigenes Paar
vu-hold-on-pause = Bei Pause halten
    .description = Die Anzeigen während der Pause einfrieren, statt sie in die Stille fallen zu lassen
vu-orientation = Ausrichtung
    .description = Die Kante, aus der die Anzeigen wachsen
vu-peak-caps = Spitzenmarken
    .description = Eine Marke an der letzten Spitze jeder Anzeige halten
vu-section-meter = Anzeige
vu-segment-gap = Segmentabstand
    .description = Die Naht zwischen den Zellen eines Stapels
vu-segment-height = Segmenthöhe
    .description = Wie hoch jede Zelle eines Stapels zeichnet
vu-style = Stil
    .description = Eine durchgehende Säule, oder Segmente im LED-Stil
vu-style-continuous = Durchgehend
vu-style-segments = Segmente
vu-preset-analog = Analog
vu-preset-led-ladder = LED-Leiter
vu-preset-peak-hold = Peak-Hold
vu-preset-mono-strip = Mono-Streifen

## Spectrogram panel
spectrogram-ceiling = Decke
    .description = Pegel, der auf das helle Ende der Farbskala abgebildet wird, sodass alles Lautere dort hängen bleibt
spectrogram-colormap = Farbskala
    .description = Wie Lautheit auf Farbe abgebildet wird
spectrogram-colormap-cover = Cover
spectrogram-colormap-grayscale = Graustufen
spectrogram-colormap-ice = Eis
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Farbschema
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Richtung
    .description = Kante, aus der neue Spalten eintreten, was auch bestimmt, ob die Frequenzachse das Panel hinauf oder quer darüber verläuft
spectrogram-fft-size = FFT-Größe
    .description = Fenstergröße, mit der die Analyse läuft, ein Abwägen zwischen schnellem Reagieren einer Spalte auf einen Transienten und sauberer Trennung zweier tiefer Töne
spectrogram-floor = Boden
    .description = Pegel, der auf das dunkle Ende der Farbskala abgebildet wird, sodass alles Leisere als Hintergrund erscheint
spectrogram-grid = Raster
    .description = Frequenzlinien über dem Bild
spectrogram-high-bound = Obere Grenze
    .description = Oberes Ende der Frequenzachse, gedeckelt unter Nyquist, um die fast stillen obersten Oktaven wegzulassen
spectrogram-history = Verlauf
    .description = Wie viele Spalten das Panel behält, bevor die älteste herausscrollt
spectrogram-hold-on-pause = Bei Pause halten
    .description = Das stehende Bild bei Pause halten, statt Stille hineinzuscrollen
spectrogram-labels = Beschriftungen
    .description = Frequenzzahlen entlang der Skala, wo das Panel Platz dafür hat
spectrogram-log-scale = Log-Skala
    .description = Jeder Oktave denselben Platz geben, die musikalische Lesart, statt der gleichmäßigen Hz-Abstände eines Messgeräts
spectrogram-low-bound = Untere Grenze
    .description = Unteres Ende der Frequenzachse
spectrogram-section-picture = Bild
spectrogram-speed = Geschwindigkeit
    .description = Wie schnell das Bild scrollt, in Spalten pro Sekunde
spectrogram-preset-lab = Labor
spectrogram-preset-waterfall = Wasserfall
spectrogram-preset-ambient = Ambient
spectrogram-preset-low-end = Tiefen

## Oscilloscope panel

oscilloscope-channels = Kanäle
    .description = Zu einer Kurve zusammenfalten, beide übereinander legen, oder je einen eigenen Rahmen stapeln
oscilloscope-channels-mono = Mono
oscilloscope-channels-overlay = Overlay
oscilloscope-channels-split = Geteilt
oscilloscope-fill = Füllung
    .description = Eine sanfte Füllung zwischen der Kurve und der Mittellinie
oscilloscope-gain = Gain
    .description = Vertikaler Maßstab, um einen leisen Titel auf eine lesbare Kurve anzuheben
oscilloscope-gradient-mode = Verlauf
    .description = Die Kurve nach Auslenkung einfärben: der Verlauf des Farbschemas, die Farben des Covers bei Songfarben, oder ein eigenes Paar
oscilloscope-grid = Raster
    .description = Das Raster hinter der Kurve zeichnen
oscilloscope-hold-on-pause = Bei Pause halten
    .description = Das stehende Bild bei Pause halten, statt die Kurve flach fallen zu lassen
oscilloscope-line-width = Linienbreite
    .description = Wie dick die Kurve gezeichnet wird
oscilloscope-persistence = Persistenz
    .description = Wie lange vorherige Bilder hinter der Kurve nachleuchten, der Phosphor-Nachleuchteffekt
oscilloscope-section-trace = Kurve
oscilloscope-trigger = Trigger
    .description = Jeden Frame dort beginnen, wo das Signal den Triggerpegel kreuzt, damit periodisches Material stillsteht. Tonhöhe rastet stattdessen auf die Periode des Tons ein und greift auf Steigend zurück, wenn kein Ton klar ist
oscilloscope-trigger-falling = Fallend
oscilloscope-trigger-level = Triggerpegel
    .description = Der Pegel, an dem nach dem Übergang gesucht wird
oscilloscope-trigger-off = Aus
oscilloscope-trigger-pitch = Tonhöhe
oscilloscope-trigger-rising = Steigend
oscilloscope-window = Fenster
    .description = Wie viel Zeit die Kurve über das Panel hinweg abdeckt
oscilloscope-preset-phosphor = Phosphor
oscilloscope-preset-sweep = Durchlauf
oscilloscope-preset-zoom = Zoom
oscilloscope-preset-stereo = Stereo

## Shader panel
shader-panel-enable = Einschalten
shader-panel-inspect = Ansehen
shader-panel-note-empty-body = Wähle ein Beispiel, oder zeige dem Panel eine .wgsl-Datei, die fs_user(uv) definiert.
shader-panel-note-empty-title = Kein Shader geladen.
shader-panel-note-missing-body = Dieses Panel verweist auf einen Shader, den die Arbeitsfläche nicht hat, also gibt es nichts auszuführen.
shader-panel-note-missing-title = { $name } ist nicht in den Shadern dieser Arbeitsfläche.
shader-panel-note-off-body = Die Quelle und ihre Bindungen sind noch da, sie laufen nur nicht.
shader-panel-note-off-title = Dieser Shader ist aus.
shader-panel-note-pending-body = Er kam mit einem Layout oder einer Arbeitsfläche statt von diesem Rechner, also bleibt er aus, bis du ihn geprüft hast.
shader-panel-note-pending-title = Dieser Shader wurde noch nicht gelesen.
shader-pending-origin-file = Soll aus { $path } stammen
shader-pending-origin-inline = Keine Datei dahinter; die Quelle kam mit dem Layout
shader-pending-more-lines = { $count ->
    [one] ... { $count } weitere Zeile
   *[other] ... { $count } weitere Zeilen
}
shader-eject-name-taken = { $name } hat bereits { $count } nummerierte Kopien in den Shadern dieser Arbeitsfläche
shader-eject-not-in-pool = { $name } ist nicht in den Shadern dieser Arbeitsfläche
shader-eject-failed = Auswerfen: { $error }
shader-panel-pick = Shader wählen
shader-panel-run-shader = Shader ausführen
    .description = Ausgeschaltet bleiben Quelle, Lesezeichen und Bindungen an Ort und Stelle, und nichts wird gezeichnet
shader-panel-section-routes = Routen

## Shader-Editor

shader-edit-here = Bearbeiten
shader-editor-window-title = rox - Shader-Editor
shader-editor-target-screen = Bildschirm-Shader
shader-editor-target-backdrop = Hintergrund-Shader
shader-editor-origin-pool = Ein Workspace-Shader: ein Anwenden erreicht jede Fläche, die ihn nutzt
shader-editor-origin-pool-file = Ein Workspace-Shader mit Arbeitskopie unter { $path }
shader-editor-origin-file = Verknüpft mit { $path }, das beim Anwenden mitgeschrieben wird
shader-editor-origin-inline = Der eigene Quelltext dieser Fläche
shader-editor-apply = Anwenden
shader-editor-revert = Zurücksetzen
shader-editor-close = Schließen
shader-editor-hint-press = Drücke
shader-editor-hint-apply = zum Anwenden
shader-editor-status-unchecked = Noch nichts zu prüfen
shader-editor-status-ok = Kompiliert
shader-editor-status-error = Dieser Shader hat nicht kompiliert:
shader-editor-section-uniforms = Uniforms
shader-editor-section-textures = Texturen
shader-editor-section-slots = Slots
shader-editor-section-signals = Signale
shader-editor-slot-unnamed = Slot { $n }
shader-editor-signals-empty = Der Pool hat noch keine Signale. Leg welche im Signale-Fenster an, dann erscheinen sie hier mit Live-Pegeln.
shader-editor-uniform-time = Sekunden, die der Shader läuft, eingefroren solange der Feed steht
shader-editor-uniform-delta = Sekunden seit seinem letzten Frame, 0 beim ersten
shader-editor-uniform-resolution = Die Fläche in Gerätepixeln
shader-editor-uniform-mouse = xy der Cursor in Gerätepixeln, z und w die Tasten
shader-editor-uniform-meta-0 = x Lautstärke, y Titelposition, z spielt, w Titellänge in Sekunden
shader-editor-uniform-meta-1 = x Seitenhelligkeit, y helles Theme, z Cursor-Präsenz, w Inhaltsform
shader-editor-texture-screen = Was in diesem Frame unter der Fläche liegt
shader-editor-texture-prev = Der letzte Frame dieser Fläche, für Schweife

## Genre grid panel
genre-grid-clear-picked = Gewählte Genres leeren
genre-grid-desaturate = Bei Wiedergabe entsättigen
    .description = Jede Kachel außer der des laufenden Genres in Graustufen bringen; beim Überfahren kehrt die Farbe einer Kachel zurück
genre-grid-dim-while-playing = Bei Wiedergabe abdunkeln
    .description = Jede Kachel außer der des laufenden Genres verblassen lassen; beim Überfahren leuchtet eine Kachel wieder auf
genre-grid-follow-description = Zum laufenden Genre scrollen, sobald der Titel wechselt
genre-grid-merge-many = { $count } Genres in "{ $target }" zusammenführen
genre-grid-merge-one = "{ $source }" in "{ $target }" zusammenführen
genre-grid-pick-filters = Auswahl filtert die Bibliothek
    .description = Ein Klick auf ein Genre grenzt jedes Panel, das der gemeinsamen Suche folgt, darauf ein; ausgeschaltet bleibt der Klick eine einfache Auswahl
genre-grid-play-genres = { $count } Genres abspielen
genre-grid-resume-description = Zum laufenden Genre zurückgleiten, wenn du aufhörst zu stöbern
genre-grid-show-names = Namen anzeigen
    .description = Das Genre unter jede Kachel setzen statt nur beim Überfahren
genre-grid-smooth-description = Zum Genre gleiten statt zu springen
genre-grid-tally = { $albums ->
    [one] { $albums } Album, { $tracks } Titel
   *[other] { $albums } Alben, { $tracks } Titel
}
genre-grid-tile-face = Kachelbild
    .description = Was eine Kachel zeigt: die Albumcover des Genres, die Cover in der eigenen Farbe des Genres getönt, oder eine flache Farbkarte mit dem Namen darauf
genre-grid-unmerge = { $count ->
    [one] { $count } Wert trennen
   *[other] { $count } Werte trennen
}
genre-grid-preset-spotlight = Rampenlicht
genre-grid-preset-compact = Kompakt
genre-grid-preset-browse = Stöbern
genre-grid-preset-shelf = Regal
genre-grid-preset-cards = Karten

## Artist grid panel
artist-grid-clear-picked = Gewählte Interpreten leeren
artist-grid-desaturate = Bei Wiedergabe entsättigen
    .description = Jede Kachel außer der des laufenden Interpreten in Graustufen bringen; beim Überfahren kehrt die Farbe einer Kachel zurück
artist-grid-dim-while-playing = Bei Wiedergabe abdunkeln
    .description = Jede Kachel außer der des laufenden Interpreten verblassen lassen; beim Überfahren leuchtet eine Kachel wieder auf
artist-grid-follow-description = Zum laufenden Interpreten scrollen, sobald der Titel wechselt
artist-grid-select-description = Den laufenden Interpreten auswählen und dorthin scrollen, sobald der Titel wechselt, damit eine Liste, die der Auswahl folgt, ihn zeigt. Direkt nachdem du im Raster gescrollt hast, wird nur ausgewählt
artist-grid-group-mode = Eine Kachel je
    .description = Der angegebene Album-Interpret hält die Gäste einer Platte bei dem Act, der sie veröffentlicht hat; der Titel-Interpret gibt jedem Feature eine eigene Kachel
artist-grid-pick-filters = Auswahl filtert die Bibliothek
    .description = Ein Klick auf einen Interpreten grenzt jedes Panel, das der gemeinsamen Suche folgt, darauf ein; ausgeschaltet bleibt der Klick eine einfache Auswahl
artist-grid-play-artists = { $count } Interpreten abspielen
artist-grid-portraits = Interpreten-Porträts
    .description = Das eigene Bild jedes Interpreten zeigen, einmal je Name nachgeschlagen und lokal gespeichert; ausgeschaltet erscheint das Cover des ersten Albums
artist-grid-resume-description = Zum laufenden Interpreten zurückgleiten, wenn du aufhörst zu stöbern
artist-grid-section-grouping = Gruppierung
artist-grid-show-names = Namen anzeigen
    .description = Den Interpreten unter jede Kachel setzen statt nur beim Überfahren
artist-grid-smooth-description = Zum Interpreten gleiten statt zu springen
artist-grid-tally = { $albums ->
    [one] { $albums } Album, { $tracks } Titel
   *[other] { $albums } Alben, { $tracks } Titel
}
artist-grid-track-artist = Titel-Interpret
artist-grid-preset-spotlight = Rampenlicht
artist-grid-preset-compact = Kompakt
artist-grid-preset-browse = Stöbern
artist-grid-preset-shelf = Regal
artist-grid-preset-portraits = Porträts

## Wall panels
wall-dim-always = Immer
    .description = Die Kacheln auch dann zurücknehmen, wenn nichts läuft; nur eine überfahrene Kachel zeigt sich ganz
wall-dim-amount = Stärke
    .description = Wie weit die anderen Kacheln verblassen; 100 % blendet sie aus
wall-gap = Abstand
    .description = Platz zwischen den Kacheln
wall-name-alignment = Namensausrichtung
    .description = Die Beschriftungen unter ihren Kacheln ausrichten
wall-rounding = Rundung
    .description = Die Ecken jeder Kachel abrunden; 100 % ist ein Kreis
wall-section-picking = Auswählen
wall-show-counts = Anzahlen anzeigen
    .description = Die Zahl der Alben und Titel unter jedem Namen
wall-tile-size = Kachelgröße
    .description = Die längste Kante der Kacheln; Spalten teilen die Panelbreite gleichmäßig auf

## Metadata panel
metadata-always-edit = Immer bearbeiten
    .description = Zeigt die Tag-Felder als Eingabefelder und speichert die Eingabe, sobald ein Feld den Fokus verliert
metadata-copy-field = { $field } kopieren
metadata-cover-background = Cover-Hintergrund
    .description = Das Cover des Titels hinter den Feldern
metadata-cover-opacity = Cover-Deckkraft
    .description = Wie stark das Cover hinter den Feldern durchscheint
metadata-display = Anzeige
    .description = Das Blatt mit dem Titel voran, oder eine flache Tabelle aus Feld und Wert von oben
metadata-display-sheet = Blatt
metadata-display-table = Tabelle
metadata-custom-add = Tag nach Namen hinzufügen, z. B. MOOD
metadata-custom-owned = { $name } ist ein eigenes Feld des Panels. Hake es in der Liste an.
metadata-custom-shown = { $name } steht bereits in der Liste.
metadata-edit-save = Speichern
metadata-edit-too-many = Zu viele Titel ausgewählt, um sie hier zu bearbeiten ({ $count }). Nutze den Tag-Editor.
metadata-edit-tracks = { $count } Titel werden bearbeitet
metadata-several-tracks = { $count } Titel ausgewählt
metadata-field-album-artist-sort = Album-Interpreten-Sortierung
metadata-field-album-sort = Albumsortierung
metadata-field-artist-sort = Interpretensortierung
metadata-field-bit-depth = Bittiefe
metadata-field-bitrate = Bitrate
metadata-field-bookmarks = Lesezeichen
metadata-field-bpm-measured = { $bpm } (von rox gemessen)
metadata-field-codec = Codec
metadata-field-comment = Kommentar
metadata-field-copies = Kopien
metadata-field-cover = Cover
metadata-field-source = Quelle
metadata-source-local = Lokal
metadata-source-radio = Radio
metadata-source-subsonic = Subsonic
metadata-source-unknown = Unbekannt
metadata-field-station = Sender
metadata-field-homepage = Website
metadata-field-disc = CD
metadata-field-file = Datei
metadata-field-first-played = Zuerst gespielt
metadata-field-folder = Ordner
metadata-field-gain-album = Album-Gain
metadata-field-gain-track = Titel-Gain
metadata-field-last-played = Zuletzt gespielt
metadata-field-lastfm-listeners = Hörer weltweit
metadata-field-lastfm-loved = Auf Last.fm geliebt
metadata-field-lastfm-plays = Wiedergaben weltweit
metadata-field-lastfm-tags = Last.fm-Tags
metadata-field-lastfm-user-plays = Deine Scrobbles
metadata-field-lyrics = Liedtext
metadata-field-mb-country = Erscheinungsland
metadata-field-mb-date = Erschienen
metadata-field-mb-first-release = Erstveröffentlichung
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Label
metadata-field-missing = Fehlt
metadata-field-rank = Rang in der Bibliothek
metadata-field-recent-plays = Wiedergaben (30 Tage)
metadata-field-sample-rate = Abtastrate
metadata-field-similar = Ähnliche Titel
metadata-field-size = Größe
metadata-field-title-sort = Titelsortierung
metadata-field-track = Titel
metadata-fields = Felder
    .description = Welche Felder das Blatt auflistet; ein Feld ohne Wert zeigt k. A., und ein Sortiername erscheint nur, wo er abweicht
metadata-find-online = Metadaten online suchen...
metadata-no-library = Keine Bibliothek
metadata-romanize = Romanisieren
metadata-romanize-needs-dictionary = Ein Kanji-Name braucht das japanische Wörterbuch. Zu holen unter Einstellungen > Bibliothek.
metadata-romanize-sort-names = Sortiernamen romanisieren
metadata-row-borders-description = Die Haarlinie unter jeder Zeile der Tabelle
metadata-cover-embedded = Eingebettet, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Leere Felder ausblenden
    .description = Ein eingeschaltetes Feld ohne Wert weglassen, statt es als k. A. aufzuführen
metadata-loved-no = Nein
metadata-loved-yes = Ja
metadata-lyrics-plain = Nur Text
metadata-lyrics-synced = Synchronisiert
metadata-missing-none = Nichts
metadata-rank-value = Nr. { $rank }
metadata-tags-scope-album = (Album-Tags)
metadata-tags-scope-artist = (Interpreten-Tags)
metadata-track-of = { $track } von { $total }
metadata-value-none = k. A.
metadata-details = Details
metadata-details-none = Keine gespeicherten Tags
metadata-details-yes = Ja
metadata-details-no = Nein
metadata-source = Quelle
    .description = Dem folgen, was läuft oder ausgewählt ist, oder die Bibliothek als Ganzes lesen
metadata-stripes-description = Jede zweite Zeile der Tabelle tönen
metadata-preset-tagging = Tagging
metadata-preset-technical = Technisch
metadata-preset-listening = Hörverlauf
metadata-preset-minimal = Minimal
metadata-preset-overview = Überblick

## History panel
history-column-last-played = Zuletzt gespielt
history-live-plays-file = Spielt deine eigene Fassung dieses Titels
history-live-plays-station = Spielt den Sender; deine Bibliothek hat diesen Titel nicht
history-empty-never = Jeder Titel wurde schon gespielt
history-empty-recent = Noch nichts gehört
history-headings = Die Liste der letzten Titel in Albenblöcke unterteilen; Ausgeklappt nimmt Cover und Zahlen dazu
history-title = Verlauf
history-view-most = Meistgespielt
history-view-never = Nie gespielt
history-view-recent = Kürzlich gespielt
history-view-recent-short = Kürzlich
history-play-from = Abspielen über
history-unknown-row = Nicht in deiner Bibliothek; ein Doppelklick spielt den Titel über ein Plugin
history-finding = Suche in { $source } nach { $title }
history-not-found = { $source } hat keinen Treffer für { $title }
history-find-failed = Suche in { $source } fehlgeschlagen: { $reason }
history-no-plugins = Kein laufendes Plugin kann nach diesem Titel suchen
history-pick-plugin = Wähle im Menü dieser Zeile unter Abspielen über ein Plugin
history-view-row = Ansicht
    .description = Welchen Ausschnitt des Hörverlaufs das Panel zeigt
history-preset-timeline = Zeitleiste
history-preset-charts = Charts
history-preset-discover = Entdecken

## Folder tree panel
folder-tree-clear-scope = Ordnerbereich leeren
folder-tree-collapse-all = Alle einklappen
folder-tree-collapse-branch = Zweig einklappen
folder-tree-cover-art = Cover
    .description = Das Albumcover statt des Zeilensymbols zeigen, bei Ordnern oder Songs
folder-tree-cover-folders = Ordner
folder-tree-cover-songs = Songs
folder-tree-empty = Noch keine Ordner in der Bibliothek
folder-tree-expand-branch = Zweig ausklappen
folder-tree-follow-description = Den laufenden Titel aufdecken und dorthin scrollen, sobald er wechselt
folder-tree-nonmatch-folders = Ordner ohne Treffer
    .description = Die Ordner ohne Treffer ausblenden, oder sie gedimmt lassen
folder-tree-nonmatch-songs = Songs ohne Treffer
    .description = In einem Ordner mit Treffer die übrigen Songs dimmen oder ausblenden
folder-tree-play-folder = Ordner abspielen
folder-tree-play-songs = { $count ->
    [one] Abspielen
   *[other] { $count } Songs abspielen
}
folder-tree-resume-description = Zum laufenden Titel zurückscrollen, wenn du aufhörst zu stöbern
folder-tree-scope-to-folder = Filter auf Ordner eingrenzen
folder-tree-smooth-description = Zum Titel gleiten statt zu springen
folder-tree-stripes-description = Jede zweite Zeile tönen, damit sich ein tiefer Baum leichter überfliegen lässt
folder-tree-title = Baum
folder-tree-preset-covers = Cover
folder-tree-preset-search = Suche
folder-tree-preset-now-playing = Läuft gerade

## Art panel
art-animated = Spielt ein animiertes Cover aus dem Ordner des Albums, etwa cover.gif, cover.webp oder cover.mp4. „Beim Überfahren“ spielt das unter dem Mauszeiger, „Immer“ auch das vorderste
art-animated-off = Aus
art-animated-hover = Beim Überfahren
art-animated-always = Immer
art-always = Die Cover auch dann zurücknehmen, wenn nichts läuft; nur ein überfahrenes Cover zeigt sich ganz
art-covers-section = Cover
art-desaturate = Jedes Cover außer dem des laufenden Albums in Graustufen bringen; beim Überfahren kehrt die Farbe eines Covers zurück
art-dim-while-playing = Jedes Cover außer dem des laufenden Albums verblassen lassen; beim Überfahren leuchtet ein Cover wieder auf
art-disc-style = CD-Stil
    .description = Jedes Cover als CD oder als Etikett einer Schallplatte darstellen
art-fill-panel = Panel füllen
    .description = Das zentrierte Cover allein an der Höhe des Panels bemessen (an der Breite, wenn vertikal); die seitlichen Cover laufen über die Kante hinaus, statt es zu schrumpfen
art-follow-description = Das laufende Album zentrieren, sobald der Titel wechselt
art-glow = Leuchten
    .description = Die Akzentfarbe hinter dem zentrierten Cover sammeln; mit eingeschalteten Songfarben nimmt sie die Farbe des laufenden Albums an
art-label-position = Beschriftungsposition
    .description = Wo die Albumbeschriftung sitzt: oben, unter dem Cover, am unteren Rand oder ausgeblendet
art-letter-rail = Sprungleiste
    .description = Initialen, Jahre oder Sterne am Rand des Regals, je nach Sortierung; ein Klick springt an den Anfang der Marke
art-layout-section = Layout
art-perspective = Perspektive
    .description = Die seitlichen Cover im Winkel darunter drehen; aus bleiben sie flach und quadratisch, der einzige Modus, in dem die Cover-Rundung greift
art-recede = Tiefenhelligkeit
    .description = Wie hell das hinterste Cover im Stapel ist; die Cover davor teilen sich den Weg gleichmäßig
art-spacing = Cover-Abstand
    .description = Wie weit das erste Cover auf jeder Seite vom mittleren sitzt; ab der Hälfte gibt es das mittlere Cover frei und lässt ihm Platz
art-stride = Stapelabstand
    .description = Wie weit die Cover hinter dem ersten auseinanderstehen; das legt auch fest, wie weit ein Ziehen pro Cover läuft
art-visible = Sichtbare Cover
    .description = Wie viele Cover auf jeder Seite des mittleren stehen; das letzte blendet beim Abgang aus
art-tilt = Drehwinkel
    .description = Wie weit sich die seitlichen Cover von dir wegdrehen
art-reflections = Spiegelungen
    .description = Jedes Cover in den Boden unter dem Regal spiegeln
art-resume-description = Das laufende Album wieder zentrieren, wenn du aufhörst zu stöbern
art-shadows = Schatten
    .description = Ein weicher Schatten unter jedem Cover
art-smooth-description = Zum Album gleiten statt zu springen
art-title = Album-Karussell
art-vertical-layout = Vertikales Layout
    .description = Das Regal als Spalte stapeln, die hoch und runter scrollt, statt als Zeile
art-preset-gallery = Galerie
art-preset-spotlight = Rampenlicht
art-preset-browse = Stöbern
art-preset-jukebox = Jukebox

## Playlists panel
playlists-art-description = Die Cover-Kachel der aufgeklappten Überschriften
playlists-line-height-description = Eine Überschriftenzeile; sie zeichnet sich in die Zeilen, die der Block schon hat. Eine kleinere Zeile schafft also Platz, statt den Block wachsen zu lassen
playlists-meta-line = Meta-Zeile
playlists-meta-line-description = Was die zweite Zeile darunter zeigt, auf dieselbe Weise
playlists-name-line = Namenszeile
playlists-name-line-description = Was die erste Zeile der Überschrift zeigt, von links nach rechts; ein Abstand oder Trenner teilt die Seiten
playlists-columns = Welche Titelspalten neben dem Titel erscheinen
playlists-delete = Playlist löschen
playlists-delete-body = Die Playlist verschwindet, ihre Titel bleiben in der Bibliothek.
playlists-delete-body-service = Die Playlist wird auch bei { $service } gelöscht.
playlists-folder-delete = Ordner löschen
playlists-folder-delete-body = Seine Playlists und Ordner wandern nach "{ $folder }". Keine Playlist wird gelöscht.
playlists-folder-delete-body-top = Seine Playlists und Ordner wandern auf die oberste Ebene. Keine Playlist wird gelöscht.
playlists-folder-delete-body-empty = Der Ordner ist leer.
playlists-refuse-foreign = "{ $name }" nimmt nur Titel von { $source } auf
playlists-refuse-long = "{ $name }" hat mehr als { $count } Titel, mehr als rox an seinen Dienst schickt
playlists-refuse-not-offered = "{ $name }" lässt sich von rox aus so nicht ändern
playlists-refuse-unread = "{ $name }" wurde noch nicht vollständig von seinem Dienst gelesen, daher lassen sich die Titel nicht ändern
playlists-refuse-failed = Eine Änderung an "{ $name }" hat ihren Dienst nicht erreicht, daher lassen sich die Titel erst ändern, wenn rox die Playlist neu gelesen hat
playlists-refuse-stale = Die Playlist hat sich geändert, während die Änderung gemacht wurde, daher wurde nichts geändert. Bitte erneut versuchen.
playlists-refused-service = "{ $name }" ließ sich bei seinem Dienst nicht ändern: { $reason }
playlists-refused-offline = Das Plugin war nicht erreichbar, um "{ $name }" zu ändern. rox liest die Playlist neu von ihrem Dienst ein, sobald das Plugin läuft.
playlists-refused-moved = "{ $name }" entsprach nicht mehr seinem Dienst, daher hat rox die Playlist neu gelesen und die Änderung nicht gesendet. Bitte erneut vornehmen, falls noch gewünscht.
playlists-edit-query = Suche bearbeiten...
playlists-empty = Noch keine Playlists, füge Titel hinzu oder nutze Neue Playlist
playlists-export-tooltip = Playlist exportieren
playlists-headings = Die Titel jeder Playlist in Albenblöcke unterteilen; Ausgeklappt nimmt Cover und Zahlen dazu
playlists-import-tooltip = Playlist importieren
playlists-import = Playlist importieren...
playlists-imported-fallback = Importiert
playlists-new = Neue Playlist...
playlists-new-smart = Neue intelligente Playlist...
playlists-new-folder = Neuer Ordner...
playlists-move-to-folder = In Ordner verschieben
playlists-cut = Ausschneiden
playlists-paste = Einfügen
playlists-top-level = Oberste Ebene
playlists-refuse-drag-out = Titel in einer intelligenten Playlist lassen sich nicht herausziehen
playlists-refuse-edit-query = Bearbeite die Suche, um zu ändern, was eine intelligente Playlist enthält
playlists-refuse-smart-source = Eine intelligente Playlist bezieht ihre Titel aus ihrer Suche
playlists-remove = { $count ->
    [one] Aus Playlist entfernen
   *[other] { $count } aus Playlist entfernen
}
playlists-rename = Umbenennen...
playlists-reverse-tooltip = Reihenfolge umkehren
playlists-title = Playlists
playlists-preset-albums = Alben
playlists-preset-classic = Klassisch
playlists-preset-covers = Cover
playlists-preset-minimal = Minimal

## Queue panel
queue-clear = Warteschlange leeren
queue-empty = Die Warteschlange ist leer
queue-end-stops = Hier endet die Wiedergabe, denn Weiterspielen ist aus.
queue-end-repeats = Die Warteschlange beginnt wieder von vorn, denn Wiederholen ist an.
queue-end-repeats-track = Der laufende Titel wiederholt sich, bis du Wiederholen ausschaltest.
queue-end-drawing = Weiterspielen sucht weitere Titel...
queue-end-list = Kurz vor dem Ende fügt Weiterspielen die nächsten Titel aus der Liste hinzu.
queue-end-random = Kurz vor dem Ende fügt Weiterspielen zufällige Titel hinzu.
queue-end-albums = Kurz vor dem Ende fügt Weiterspielen weitere Alben hinzu.
queue-end-similar = Kurz vor dem Ende fügt Weiterspielen Titel hinzu, die ähnlich klingen wie der, mit dem du angefangen hast.
queue-end-unplayed = Kurz vor dem Ende fügt Weiterspielen weitere Titel hinzu, nie gespielte zuerst.
queue-end-source = Kurz vor dem Ende fügt Weiterspielen weitere Titel aus derselben Quelle hinzu.
queue-headings = Die Warteschlange in Albenblöcke unterteilen; Ausgeklappt nimmt Cover und Zahlen dazu
queue-next = Danach
queue-next-from = Danach aus „{ $name }“
queue-next-about = Diese Titel laufen, sobald deine eingereihten Titel durch sind. Spielst du etwas anderes ab, werden sie ersetzt.
queue-next-refill = Danach aus Weiterspielen
queue-next-refill-about = Weiterspielen hat diese Titel hinzugefügt. Spielst du etwas anderes ab, werden sie ersetzt.
queue-playing-row = Laufender Titel oben
    .description = Der laufende Titel steht über der Warteschlange, mit einem Wiedergabesymbol markiert
queue-play-now = Jetzt abspielen
queue-remove = { $count ->
    [one] Aus Warteschlange entfernen
   *[other] { $count } aus Warteschlange entfernen
}
queue-upcoming-rows = Kommende Titel darunter
    .description = Was nach der Warteschlange läuft, steht abgeblendet darunter
queue-title = Warteschlange
queue-preset-albums = Alben
queue-preset-detailed = Ausführlich
queue-widget-always-modal = Immer als Dialog öffnen
    .description = Die Warteschlange jedes Mal in einem Dialog öffnen, statt zu einem schon offenen Warteschlangen-Panel zu springen
queue-widget-clear-queue = Warteschlange leeren
queue-widget-more = { $count ->
    [one] +{ $count } weiterer
   *[other] +{ $count } weitere
}
queue-widget-open-on-click = Warteschlange bei Klick öffnen
    .description = Auf das Widget klicken, um zu einem offenen Warteschlangen-Panel zu springen, oder die Warteschlange in einem Fenster öffnen, wenn keines offen ist
queue-widget-section-click = Klick
queue-widget-title = Warteschlangen-Widget
queue-widget-up-next = Als Nächstes

## Biography panel
biography-active-between = Aktiv { $from } bis { $to }
biography-active-since = Aktiv seit { $from }
biography-background = Hintergrund
    .description = Die Fanart des Interpreten hinter dem Text, gedimmt und nach unten auslaufend
biography-background-opacity = Hintergrund-Deckkraft
    .description = Wie stark die Fanart hinter dem Text durchscheint
biography-bio-fill = Beschreibung füllt den freien Platz
    .description = Den Biografietext auf den verfügbaren Platz strecken
biography-cycle = Kopfbilder wechseln
    .description = Banner und Fanart des Interpreten im Kopfbereich mit Überblendung durchlaufen, und mit den Pfeilen, die beim Überfahren erscheinen, von Hand weiterblättern
biography-cycle-interval = Wechselintervall
    .description = Wie lange jedes Kopfbild steht, bevor das nächste einblendet
biography-fill-width = Breite füllen
    .description = Ein hohes Kopfbild über die volle Breite laufen lassen, statt es gedeckelt und zentriert zu setzen
biography-flag = Landesflagge
    .description = Das Land als Flagge zeigen statt als Zwei-Buchstaben-Code
biography-from-lastfm = Von Last.fm
biography-from-plugin = Von { $plugin }
biography-header-banner = Bannerstreifen
    .description = Der breite Logo-Streifen, den TheAudioDB zum Interpreten führt, im Kopfbereich
biography-header-blur = Einpassen mit Weichzeichner
    .description = Bei ausgeschalteten Proportionen das ganze Bild in das Band setzen, über einer weichgezeichneten Fläche seiner selbst, statt es zuzuschneiden
biography-header-fanart = Fanart
    .description = Die 16:9-Fanarts des Interpreten von TheAudioDB, im Kopfbereich
biography-header-height = Kopfbildhöhe
    .description = Die Höhe des Kopfbands in px, und die Obergrenze für eines in eigenen Proportionen
biography-header-image = Kopfbild
    .description = Das breite Interpretenbanner ganz oben, oder das Porträt, wenn es kein Banner gibt
biography-header-overlay = Titel auf dem Kopfbild
    .description = Name, Herkunft und Jahre unten über das Kopfbild legen, statt darunter
biography-hide-empty = Ohne Biografie einklappen
    .description = Ohne Titel, ohne Interpreten-Tag oder wenn nichts gefunden wird, nimmt das Panel keinen Platz ein, und die Panels daneben rücken zusammen
biography-keep-aspect = Seitenverhältnis behalten
    .description = Das Kopfbild in seinen eigenen Proportionen zeigen, statt es auf ein Band zuzuschneiden
biography-limit-bio = Höhe der Beschreibung begrenzen
biography-listeners-count = { $count } Hörer
biography-looking-up = Schlage { $name } nach
biography-min-height = Mindesthöhe der Beschreibung
biography-name-source = Name aus
    .description = Welcher Tag den Interpreten nennt: der Interpret des Titels, oder der Album-Interpret bei einer Compilation oder einem Album voller Gäste
biography-no-artist-tag = Kein Interpreten-Tag
biography-no-text = Keine Biografie hinterlegt
biography-not-found = Nichts gefunden für { $name }
biography-plays-count = { $count } Wiedergaben
biography-profile = Herkunft und Jahre
    .description = Ländercode und aktive Jahre, von TheAudioDB
biography-refresh = Aktualisieren
biography-seconds = { $count } s
biography-show-less = Weniger anzeigen
biography-show-more = Mehr anzeigen
biography-similar-artists = Ähnliche Interpreten
    .description = Verwandte Interpreten nach Hördaten, als Chips: ein Klick blättert zu ihnen, und ein Suchsymbol an denen, die die Bibliothek hat, wählt sie in der Suche aus
biography-similar-heading = Ähnliche Interpreten
biography-stats = Zahlen
    .description = Hörer und Wiedergaben auf Last.fm, unter dem Namen
biography-tags = Tags
    .description = Die Genre-Tags als Chip-Reihe
biography-title = Biografie
biography-top-tracks = Top-Titel
    .description = Die meistgespielten Titel auf Last.fm, ein Klick spielt jeden, den die Bibliothek hat, das Plus reiht ihn ein
biography-top-tracks-count = Anzahl Titel
    .description = Wie viele der Top-Titel gelistet werden
biography-top-tracks-heading = Top-Titel
biography-preset-reader = Lesen
biography-preset-poster = Poster
biography-preset-discover = Entdecken
biography-preset-compact = Kompakt

## Status panel
status-count-albums = { $count ->
    [one] 1 Album
   *[other] { $count } Alben
}
status-count-artists = { $count ->
    [one] 1 Interpret
   *[other] { $count } Interpreten
}
status-count-genres = { $count ->
    [one] 1 Genre
   *[other] { $count } Genres
}
status-count-plays = { $count ->
    [one] 1 Wiedergabe
   *[other] { $count } Wiedergaben
}
status-count-selected = { $count } ausgewählt
status-count-tracks = { $count ->
    [one] 1 Titel
   *[other] { $count } Titel
}
status-readouts = Anzeigen
    .description = Entlang der Leiste ziehen zum Umordnen; zwischen die Zeilen ziehen, oder x und Plus eines Chips nutzen, zum Aus- und Einblenden
status-scope-selection = Auswahl
status-title = Status

## Output panel
output-detail-badge = Plakette
output-detail-compact = Kompakt
output-detail-expanded = Ausgeklappt
output-detail-label = Detail
    .description = Plakette hält es bei einem Chip, der Rest kommt beim Überfahren; kompakt gibt der Hauptzeile eine eigene Zeile, für eine Leiste an einer Kante; ausgeklappt nimmt die Gründe daneben dazu, oder darunter, wenn das Panel zu schmal ist
output-device-name = Gerätename
    .description = Das laufende Gerät in der Hauptzeile nennen; ausgeschaltet bleibt die Zeile bei Modus, Rate und Format
output-file-rate = Dateirate
    .description = Die eigene Rate der laufenden Datei bestätigen, wenn nichts sie neu abtastet. Eine Neuabtastung wird so oder so gemeldet, denn genau darum geht es bei der Warnung
output-mode-exclusive = Exklusiv
output-mode-shared = Geteilt
output-no-output = Keine Ausgabe
output-nothing-playing = Nichts läuft
output-pick-another-device = Wähle ein anderes Gerät, oder schalte Exklusiv aus
output-headline-numbers = { $rate } Hz, { $channels } Kan., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } auf { $device }, { output-headline-numbers }
output-fell-back-to-shared = Exklusiv ist auf Geteilt zurückgefallen: { $why }
output-replaygain-levelling = ReplayGain gleicht diese Datei um { $db } dB aus
output-replaygain-short = ReplayGain { $db } dB
output-rate-resampled = Diese Datei hat { $rate } Hz und wird neu abgetastet, um das Gerät zu erreichen
output-rate-resampled-short = { $rate } Hz Datei neu abgetastet
output-rate-native = Diese Datei hat { $rate } Hz, es wird also nichts neu abgetastet
output-rate-native-short = { $rate } Hz Datei, keine Neuabtastung
output-start-track-hint = Starte einen Titel, um zu sehen, welches Format das Gerät angenommen hat
output-title = Ausgabe

## Track columns
columns-album-artist-sort = Album-Interpreten-Sortierung
columns-album-sort = Albumsortierung
columns-artist-sort = Interpretensortierung
columns-bits = Bits
columns-bpm = BPM
columns-codec = Codec
columns-cover = Cover
columns-date = Datum
columns-fav = Fav
columns-gain = Gain
columns-kbps = Kbps
columns-khz = kHz
columns-name = Name
columns-number = Nummer
columns-scanned = Erfasst
columns-similar = Ähnlich
columns-source = Quelle
columns-title-sort = Titelsortierung

## Filter panel
filter-add-column = Spalte hinzufügen
filter-add-column-tooltip = Spalte hinzufügen
filter-add-button = Schaltfläche „Spalte hinzufügen“
    .description = Die Schaltfläche zum Hinzufügen rechts neben den Spalten anzeigen; Spalten lassen sich auch über das Panelmenü hinzufügen
filter-all = Alle
filter-clear-filters = Filter leeren
filter-clear-selection = Auswahl leeren
filter-empty = Wähle ein Feld, um zu filtern
filter-over-cap = { $count } weitere, zum Eingrenzen suchen
filter-remove-column = Spalte entfernen

## Query panel
search-chips-below = Darunter
search-chips-inline = In der Zeile
search-filter-chips = Filter-Chips
    .description = Wo das Feld die aktiven Filter zeigt
search-placeholder = Bibliothek abfragen
search-placeholder-opens = Zum Suchen klicken

## Playback panel
playback-buttons = Tasten
    .description = Entlang der Leiste ziehen zum Umordnen; zwischen die Zeilen ziehen, oder x und Plus eines Chips nutzen, zum Aus- und Einblenden
playback-continue-down-list = Weiterspielen, die Liste hinunter
playback-continue-off = Weiterspielen aus
playback-continue-weighted = Weiterspielen, nie Gespieltes zuerst
playback-crossfade-inside-albums = Innerhalb von Alben
playback-crossfade-off = Überblenden aus
playback-crossfade-tip = Überblenden { $length }
playback-speed-normal = Normale Geschwindigkeit
playback-speed-tip = Geschwindigkeit { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Tonhöhe halten
playback-pitch = Tonhöhe { $pitch }
playback-speed-pitch-tip = Geschwindigkeit { $speed }, Tonhöhe { $pitch }
playback-highlight-circle = Kreis
playback-highlight-square = Quadrat
playback-hold-draw = { $tip }. Halten, um zu wählen, was gezogen wird
playback-hold-length = { $tip }. Halten, um eine Länge zu wählen
playback-hold-speed = { $tip }. Halten, um eine Geschwindigkeit zu wählen
playback-ab-clear = A-B löschen
playback-ab-set-a = A setzen
playback-ab-set-b = B setzen
playback-ab-tip-a = A bei { $a }. Nochmal drücken für B
playback-ab-tip-looping = Wiederholt { $a } bis { $b }
playback-ab-tip-off = Den Anfang des Abschnitts markieren, der wiederholt werden soll
playback-hold-order = { $tip }. Halten, um eine Reihenfolge zu wählen
playback-loop-off = Wiederholen aus
playback-loop-queue = Die Warteschlange wiederholen
playback-loop-track = Diesen Titel wiederholen
playback-pause = Pause
playback-play-highlight = Wiedergabe-Hervorhebung
    .description = Die Akzentfüllung der Wiedergabetaste: ein Kreis, ein weiches Quadrat, oder keine
playback-random-draws = Zufallstaste
    .description = Was die Taste spielt
playback-random-tip-random = Einen zufälligen Titel abspielen
playback-random-tip-similar = Einen Titel wie diesen abspielen
playback-seek-back-tip = 10 Sekunden zurück
playback-seek-forward-tip = 10 Sekunden vor
playback-shuffle-off = Zufall aus
playback-shuffle-random = Zufall an, Reihenfolge zufällig
playback-shuffle-similar = Zufall an, Reihenfolge ähnlich
playback-shuffle-albums = Zufall an, Reihenfolge nach Alben
playback-stop-after-armed = Stopp nach diesem Titel, vorgemerkt
playback-stop-after-tip = Stopp nach diesem Titel
playback-stop-tip = Stoppen und den Titel entladen
playback-volume-tip-muted = Ton an, { $percent } %. Rechtsklick für den Schieber
playback-volume-tip-unmuted = Stumm, { $percent } %. Rechtsklick für den Schieber
playback-preset-minimal = Minimal
playback-preset-practice = Üben
playback-preset-discovery = Entdecken

## Track info panel
track-info-color-output-chip = Ausgabe-Chip einfärben
    .description = Den Chip Warnfarben annehmen lassen, wenn die Ausgabe zurückfällt oder neu abtastet. Ausgeschaltet bleibt er immer im selben gedämpften Ton, und der Hinweis beim Überfahren erklärt den Zustand weiterhin
track-info-cycle-every = Wechsel alle
    .description = Wie lange jede Zeile steht, bevor sie überblendet
track-info-cycle-rows = Zeilen wechseln
    .description = Die Zeilen der Anordnung nacheinander in einer einzigen Zeile zeigen, mit Überblendung dazwischen; eine einzelne Zeile steht einfach für sich
track-info-delay = Verzögerung
    .description = Wie lange die Zeile an jedem Ende ruht, bevor sie weiterläuft
track-info-marquee = Lauftext
    .description = Was eine für das Panel zu lange Zeile macht: kriechen und zurückkehren, oder endlos umlaufen
track-info-next = Als Nächstes: { $line }
track-info-opening = { $title } wird geöffnet
track-info-open-source = { $source } öffnen
track-info-open-library-settings = Bibliothekseinstellungen öffnen
track-info-output-fallback = Das Gerät hat die exklusive Ausgabe abgelehnt, also läuft die Wiedergabe über den gemeinsamen Mixer. Das Gerät meldete: { $reason }
track-info-output-exclusive = Exklusiv { $rate } kHz { $format }
track-info-queue-finished = (Warteschlange zu Ende)
expr-problem-stray = unerwartetes Zeichen
expr-problem-unknown = unbekannter Name
expr-problem-arity = falsche Anzahl von Argumenten
expr-problem-unclosed = Klammer nicht geschlossen
expr-problem-ended = Ausdruck endet zu früh
expr-problem-trailing = übrig gebliebener Text
expr-problem-too-deep = zu tief verschachtelt
expr-problem-too-long = zu lang
track-info-output-resample-exclusive = Diese Datei hat { $source } kHz und die Karte nahm { $device } kHz, also wird jedes Sample auf dem Weg nach draußen umgewandelt. Das Gerät wollte nicht mit der eigenen Rate der Datei laufen.
track-info-output-resample-mixer = Diese Datei hat { $source } kHz und der Mixer läuft mit { $device } kHz, also wird jedes Sample auf dem Weg nach draußen umgewandelt. Der Exklusivmodus würde der Karte stattdessen die eigene Rate der Datei geben.
track-info-output-resample-exclusive-stream = Dieser Stream hat { $source } kHz und die Karte nahm { $device } kHz, also wird jedes Sample auf dem Weg nach draußen umgewandelt. Das Gerät wollte nicht mit der eigenen Rate des Streams laufen.
track-info-output-resample-mixer-stream = Dieser Stream hat { $source } kHz und der Mixer läuft mit { $device } kHz, also wird jedes Sample auf dem Weg nach draußen umgewandelt. Der Exklusivmodus würde der Karte stattdessen die eigene Rate des Streams geben.
track-info-overflow-loop = Umlaufen
track-info-overflow-scroll = Pendeln
track-info-queued-count = { $count } in Warteschlange
track-info-artist-scrobbles = Interpret-Scrobbles: { $count }
track-info-track-scrobbles = Titel-Scrobbles: { $count }
track-info-scrobble-style-text = Text
track-info-scrobble-style-badge = Plakette
track-info-scrobble-style-labelled = Beschriftete Plakette
track-info-badge-artist = Interpret
track-info-badge-track = Titel
track-info-row-size = Größe von Zeile { $number }
track-info-speed = Tempo
    .description = Wie schnell die Zeile kriecht
track-info-text-size = Textgröße
track-info-preset-ticker = Ticker
track-info-preset-stacked = Gestapelt
track-info-preset-technical = Technisch
track-info-preset-rotating = Wechselnd

## Playback failures

player-stream-refused = Titel übersprungen: { $reason }
player-stream-refused-by = Titel von { $source } übersprungen: { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } läuft nicht
player-failed-skipped = { $track } übersprungen
player-failed-run = { $count ->
    [one] { $count } Titel ließ sich nicht öffnen
   *[other] { $count } Titel in Folge ließen sich nicht öffnen
}
player-failed-run-last = Angehalten bei { $track }. { $reason }
player-failed-folder = { $folder } nicht erreichbar
player-failed-folder-stopped = Angehalten bei { $track }, bis der Ordner wieder da ist.
player-failed-retry = Erneut versuchen
player-why-missing = Die Datei fehlt.
player-why-unreachable = Ihr Ordner ist nicht erreichbar.
player-why-denied = rox darf sie nicht lesen.
player-why-unsupported = rox kann dieses Format nicht lesen.
player-why-damaged = Die Datei ist beschädigt.
player-why-other = { $error }

## Seek panel
seek-ending = Restzeit
    .description = Die verbleibende Zeit herunterzählen oder die volle Länge zeigen
seek-ending-remaining = Verbleibend
seek-ending-total = Gesamt
seek-playhead = Abspielkopf
    .description = Die volle Höhe der Leiste überspannen, sich an die Linie schmiegen oder ausblenden
seek-playhead-full = Voll
seek-playhead-line = Linie
seek-playhead-max-height = Maximalhöhe des Abspielkopfs
    .description = Den vollen Abspielkopf deckeln, auf der Linie zentriert; 0 füllt das Panel
seek-playhead-off = Aus
seek-playhead-width = Breite des Abspielkopfs
    .description = Die Breite der wandernden Positionsmarke
seek-precise = Genaue Zeitanzeige
    .description = Millisekunden in der Zeitanzeige, um Liedtexte von Hand zu takten
seek-rounding = Rundung
    .description = Der Eckenradius der Linie, bis hin zur Pille bei halber Dicke
seek-scrobble-marker = Scrobble-Marke
    .description = Eine dünne Linie dort, wo der Titel als zu Last.fm gescrobbelt gilt
seek-bookmarks = Lesezeichen
    .description = Die Lesezeichen des laufenden Titels als Winkel unter der Linie: Klick springt dorthin, Rechtsklick bearbeitet
seek-dash-length = Strichlänge
    .description = Die Länge eines Strichs im Vorlauf, mit einer ebenso großen Lücke danach
seek-lead-in = Puffer-Vorlauf
    .description = Wie der noch nicht gefüllte Teil des Senderpuffers gezeichnet wird, das Stück links vom Band
seek-lead-in-dashed = Gestrichelt
seek-lead-in-faint = Blass
seek-lead-in-hidden = Versteckt
seek-lead-in-sweep = Vorlauf-Verlauf
    .description = Ein Farbverlauf, der über den noch nicht gefüllten Teil wandert, wie bei einem Ladebalken
seek-section-live = Live
seek-thickness = Dicke
    .description = Die Höhe der Titellinie
seek-preset-hairline = Haarlinie
seek-preset-stacked = Gestapelt
seek-preset-pill = Pille

## Volume panel
volume-hover-slider = Schieber beim Überfahren
    .description = Den Schieber aus der Zeile nehmen und ihn aufrecht unter dem Lautsprecher öffnen, solange der Zeiger auf dem Lautsprecher oder dem Prozentwert ist. Wird der Schieber wieder in der Zeile gezeigt, schaltet sich das ab
volume-pieces = Teile
    .description = Entlang der Leiste ziehen zum Umordnen; zwischen die Zeilen ziehen, oder x und Plus eines Chips nutzen, zum Aus- und Einblenden. Bei ausgeblendetem Prozentwert zeigt ihn der Hinweis am Lautsprecher oder der Schieber beim Überfahren. Den Schieber einzublenden schaltet „Schieber beim Überfahren“ ab
volume-readout = Anzeige
    .description = Den Pegel als Prozent zeigen oder als die Dezibel-Verstärkung, die er anlegt
volume-readout-decibels = Dezibel
volume-readout-percent = Prozent
volume-stretch = Strecken
    .description = Den Schieber das Panel füllen lassen, statt seine Breite zu deckeln
volume-tip-mute = Stumm
volume-tip-mute-level = Stumm, { $level }
volume-tip-unmute = Ton an
volume-tip-unmute-level = Ton an, { $level }
volume-preset-fader = Fader
volume-preset-icon-only = Nur Symbol
volume-preset-hover = Aufklappschieber

## Shared panel content
content-filter = Filter
content-no-track = Kein Titel
content-total-genres = Genres
content-total-time = Gesamtdauer

## Shared panel chrome
panel-columns-description = Welche Titelspalten erscheinen
panel-headings = Überschriften
panel-jump-to-playing = Zum laufenden Titel springen
panel-menu-display = Anzeige
panel-title-artists = Interpreten
panel-title-genres = Genres
panel-title-oscilloscope = Oszilloskop
panel-title-playback = Wiedergabe
panel-title-seek = Position
panel-title-shader = Shader
panel-title-spectrogram = Spektrogramm
panel-title-spectrum = Spektrum
panel-title-theme-toggle = Farbschema-Umschalter
panel-title-track-info = Titelinfo
panel-title-volume = Lautstärke
panel-title-vu = VU-Meter
panel-title-waveform = Wellenform

## Everything else
choice-both = Beides
choice-dim = Abblenden
choice-hide = Ausblenden
composite-add-panel = Panel hinzufügen
composite-host-settings = Einstellungen für { $host }
composite-move-left = Nach links
composite-move-right = Nach rechts
composite-remove = Entfernen
composite-replace = Ersetzen
composite-replace-title = „{ $panel }“ ersetzen?
composite-replace-body = { $count ->
    [one] Das Panel darin wird mit entfernt.
   *[other] Die { $count } Panels darin werden mit entfernt.
}
composite-remove-from = Aus { $host } entfernen
composite-slot-main = Hauptpanel: { $panel }
composite-nesting-limit = Anordnungen lassen sich höchstens { $limit } tief verschachteln
composite-kept = { $panel } ist tiefer als { $limit } Anordnungen verschachtelt und wird deshalb nicht angezeigt. Es bleibt gespeichert, wie es war.
group-panel-add-slot = Slot hinzufügen
group-panel-move-down = Nach unten
group-panel-move-up = Nach oben
group-panel-remove-slot = Slot entfernen
group-panel-split = Aufteilung
    .description = Wie die Gruppe den Platz zwischen ihren Panels aufteilt
group-panel-side-by-side = Nebeneinander
group-panel-stacked = Übereinander
group-panel-show-titles = Titel zeigen
    .description = Zeigt den Namen jedes umbenannten Panels als Überschrift darüber
group-panel-title-action = Was ein Klick auf diese Überschrift macht
group-panel-titles-note = Hier stehen nur Panels mit eigenem Namen. Um eins hinzuzufügen, öffne seine Panel-Einstellungen und trage unter Aussehen einen Namen ein.
group-panel-split-side-by-side = Nebeneinander teilen
group-panel-split-stacked = Übereinander teilen
group-panel-swap-panels = Panels tauschen
group-panel-title = Gruppe
navigation-active-mark = Aktiv-Markierung
    .description = Wie die gezeigte Ansicht hervortritt: eine gefüllte Pille, ein Balken an ihrem Rand oder nur fette Schrift
navigation-add = Ansicht hinzufügen
navigation-add-command = Befehl hinzufügen
navigation-add-divider = Trennlinie hinzufügen
navigation-add-end-slot = Endplatz hinzufügen
navigation-add-heading = Überschrift hinzufügen
navigation-add-pins = Angeheftet hinzufügen
navigation-add-playlists = Playlists hinzufügen
navigation-back = Zurück
navigation-block-pins = Angeheftet
navigation-block-playlists = Playlists
navigation-case = Schreibweise
    .description = Die Namen der Einträge wie geschrieben oder in Großbuchstaben zeigen
navigation-case-as-written = Wie geschrieben
navigation-case-upper = Großbuchstaben
navigation-col-icon = Symbol
navigation-col-name = Name
navigation-col-shows = Zeigt
navigation-col-shows-tip = Die Zahl neben einer Ansicht oder die Liste unter einer Überschrift
navigation-col-strip = In der Leiste
navigation-command = Befehl
navigation-count-albums = Alben
navigation-count-artists = Künstler
navigation-count-genres = Genres
navigation-count-none = Keine
navigation-count-playlists = Playlists
navigation-count-tracks = Titel
navigation-counts = Anzahlen
    .description = Die Anzahl, die jede Ansicht nennt, neben ihr auf der Leiste zeigen
navigation-divider = Trennlinie
navigation-edge = Leistenrand
    .description = Der Rand, an dem die Leiste der Ansichten sitzt. Eine Seite zeigt eine Leiste, oben oder unten eine Reihe Tabs, und Keine überlässt die Ansichten Befehlen
navigation-edge-none = Keine
navigation-end-size = Größe des Endplatzes
    .description = Wie weit der Endplatz entlang der Leiste reicht; 0 passt ihn an sein Panel an
navigation-entry-count = Anzahl
navigation-entry-hide = Aus der Leiste ausblenden
navigation-entry-icon = Symbol ändern
navigation-entry-move-down = Nach unten
navigation-entry-move-up = Nach oben
navigation-entry-remove = Entfernen
navigation-entry-rename = Umbenennen
navigation-fold = Zu Symbolen einklappen
navigation-fold-below = Einklappen unter
    .description = Unter dieser Breite zeigt die Leiste nur Symbole, ohne Eingeklappt zu ändern; 0 klappt sie nie ein
navigation-fold-button = Einklapp-Schaltfläche
    .description = Die Schaltfläche oben an der Leiste zeigen, die sie zu Symbolen einklappt
navigation-folded = Eingeklappt
    .description = Die Leiste nur als Symbole zeigen, jeden Namen als Tooltip
navigation-forward = Vorwärts
navigation-heading = Überschrift
navigation-heading-plus = Ein + daneben legt eine Playlist an
navigation-icon-own = Symbol von { $plugin }
navigation-kind-command = Befehl: { $command }
navigation-mark-bar = Balken
navigation-mark-pill = Pille
navigation-mark-text = Fett
navigation-more = Weitere Ansichten
navigation-pin = An Navigation anheften
navigation-pin-album = Album
navigation-pin-artist = Künstler
navigation-pin-missing = Nicht in der Bibliothek
navigation-pin-missing-playlist = Fehlende Playlist
navigation-pin-playlist = Playlist
navigation-pins-empty = Rechtsklick auf ein Album, einen Künstler oder eine Playlist zum Anheften.
navigation-rail-width = Leistenbreite
    .description = Wie breit die Leiste ist, wenn sie nicht eingeklappt ist
navigation-section-views = Ansichten
navigation-show-on-strip = In der Leiste zeigen
navigation-show-view = Ansicht zeigen
navigation-slot-end = Endplatz: { $panel }
navigation-step-buttons = Zurück und Vorwärts
    .description = Die Schaltflächen zeigen, die durch die gezeigten Ansichten zurück und vorwärts gehen
navigation-title = Navigation
navigation-unfold = Namen zeigen
navigation-unpin = Lösen
navigation-views-intro = Jede Zeile ist ein Eintrag der Leiste, in ihrer Reihenfolge. Rechtsklick auf die Leiste zum Hinzufügen, Verschieben oder Entfernen.
overlay-dim = Abdunkeln
    .description = Wie stark das Hauptpanel unter dem eingeblendeten Overlay abdunkelt
overlay-title = Overlay
overlay-toggle = Overlay umschalten
overlay-slot-overlay = Overlay-Panel: { $panel }
shader-confirm-hint-after = schaltet den Shader von überall um.
shader-confirm-hint-before = Ein Shader kann Fenster schwer bedienbar machen. Zurücknehmen oder dieses Fenster schließen bringt alles zurück, wie es war.
shader-confirm-keep = Behalten
shader-confirm-question = Diesen Bildschirm-Shader behalten?
shader-confirm-revert = Zurücknehmen
shader-confirm-window-title = rox - Overlay-Shader
slide-add = Folie hinzufügen
slide-next = Nächste Folie
slide-previous = Vorherige Folie
slide-title = Folie
theme-toggle-to-dark = Zum dunklen Farbschema wechseln
theme-toggle-to-light = Zum hellen Farbschema wechseln
transport-favourite-add = Zu Favoriten hinzufügen
transport-favourite-half-here = Hier Favorit, beim Dienst des Plugins nicht. Klicken, um ihn dort hinzuzufügen
transport-favourite-half-there = Beim Dienst des Plugins Favorit, hier nicht. Klicken, um ihn hier hinzuzufügen
transport-favourite-nothing = Nichts zum Favorisieren
transport-favourite-remove = Aus Favoriten entfernen
transport-live = LIVE
transport-live-opening = Verbindung zum Sender wird aufgebaut
transport-opening-track = Titel wird geöffnet
transport-waiting-disk = Warten auf den Datenträger
transport-live-reconnecting = Der Stream ist abgerissen; neuer Verbindungsversuch
transport-live-dropped = Der Stream ist weg
transport-live-jump = Zum Live-Punkt springen
transport-pieces = Teile
    .description = Entlang einer Zeile ziehen zum Umordnen und zwischen Zeilen zum Verschieben; x und Plus eines Chips blenden aus und ein

## Stragglers picked up in the final sweep

duplicates-scanning = Suche läuft
duplicates-section = Duplikate
about-copyright = Copyright © 2026
signal-name-placeholder = Signalname
signal-add = Signal hinzufügen
panel-approve = Freigeben
panel-turn-off = Ausschalten
shader-from-file = Aus Datei...
arrange-add-row = Zeile hinzufügen
smart-playlist-name-placeholder = Playlistname
smart-playlist-name-to-save = Benenne die Playlist, um sie zu speichern
panel-new-playlist = Neue Playlist...
panel-edit-tags = Tags bearbeiten...
panel-edit-cover = Cover bearbeiten...
panel-rename-files = Dateien umbenennen...
panel-convert = Umwandeln...
panel-catalog-drag-anchor = Ziehanker
panel-catalog-spacer = Abstandhalter

## Duration and worker phrasing

pace-under-a-minute = unter einer Minute
pace-minutes = { $count ->
    [one] etwa eine Minute
   *[other] etwa { $count } Minuten
}
pace-hours = { $count ->
    [one] etwa eine Stunde
   *[other] etwa { $count } Stunden
}
pace-half-hours = etwa { $value } Stunden
pace-days = { $count ->
    [one] etwa ein Tag
   *[other] etwa { $count } Tage
}
pace-workers = { $count ->
    [one] { $count } Arbeitsprozess
   *[other] { $count } Arbeitsprozessen
}
tasks-rest-takes = , der Rest dauert { $estimate }
tasks-measuring-takes = , das Messen dauert { $estimate }
tasks-working-out-takes = , das Berechnen dauert { $estimate }
tasks-time-left = , noch { $left }
tasks-failed-suffix = ({ $count } fehlgeschlagen)
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } ohne eindeutiges Tempo)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names

panel-title-art-view = Cover-Ansicht
panel-title-artist-grid = Interpretenraster
panel-title-genre-grid = Genre-Raster
panel-title-biography = Biografie
panel-title-cover-art = Cover
panel-title-drag-anchor = Ziehanker
panel-title-drawer = Schublade
panel-title-eq-widget = EQ-Widget
panel-title-filter = Filter
panel-title-folder-tree = Ordnerbaum
panel-title-group = Gruppe
panel-title-history = Verlauf
panel-title-lyrics = Songtext
panel-title-menu = Menü
panel-title-metadata = Metadaten
panel-title-output = Ausgabe
panel-title-overlay = Overlay
panel-title-playlists = Playlists
panel-title-popover = Popover
panel-title-queue = Warteschlange
panel-title-queue-widget = Warteschlangen-Widget
panel-title-canvas = Leinwand
panel-title-search = Abfrage
panel-title-slide = Folie
panel-title-spacer = Abstandhalter
panel-title-stats-widget = Statistik-Widget
panel-title-vu-meter = VU-Meter
panel-title-window-controls = Fenstersteuerung

## Relative time and the output headline

ago-just-now = gerade eben
ago-minutes = vor { $count } Min.
ago-hours = vor { $count } Std.
ago-days = vor { $count } Tg.
ago-weeks = vor { $count } Wo.
ago-years = vor { $count } J.

span-seconds = { $count ->
    [one] { $count } Sekunde
   *[other] { $count } Sekunden
}
span-minutes = { $count ->
    [one] { $count } Minute
   *[other] { $count } Minuten
}
span-hours = { $count ->
    [one] { $count } Stunde
   *[other] { $count } Stunden
}
span-days = { $count ->
    [one] { $count } Tag
   *[other] { $count } Tage
}
span-weeks = { $count ->
    [one] { $count } Woche
   *[other] { $count } Wochen
}
span-months = { $count ->
    [one] { $count } Monat
   *[other] { $count } Monate
}
span-years = { $count ->
    [one] { $count } Jahr
   *[other] { $count } Jahre
}
span-pair = { $first }, { $second }
unit-percent = { $value } %
unit-hz = Hz
unit-khz = kHz

settings-audio-output-headline = { $mode }{ $note } auf { $device }, { $rate } Hz, { $channels } Kan., { $format }
settings-audio-output-experimental =  (experimentell)

## ML model catalog

settings-mlmodels-description = { $summary }. { $dim } Werte pro Titel. { $licence }
settings-mlmodels-on-disk = , { $size } auf der Festplatte
settings-mlmodels-to-download = , { $size } zum Herunterladen
model-summary-dsp-timbre-1 = Eingebaut, kein Download. Eine Zusammenfassung der logarithmischen Bandenergie, der spektralen Form und der Onset-Rate jedes Titels. Grob neben einem trainierten Netz, aber es braucht nichts und läuft überall
model-summary-panns-cnn10 = Ein auf AudioSet trainiertes Faltungsnetz, das erkennt, was ein Geräusch ist. Seine 512-Werte-Beschreibung eines Titels ist weit reicher als die eingebaute Skizze, um den Preis eines 24-MB-Downloads und eines langsameren Analysedurchgangs
dictionary-summary-lindera-ipadic = Das japanische Wörterbuch hinter den Kanji-Lesungen. Ohne es werden Kana und Hangul weiterhin romanisiert und Chinesisch weiterhin als Pinyin gelesen, ein Titel in Kanji wird aber übersprungen

## Shipped workspaces

workspace-shipped-default = (Standard)
workspace-shipped-default-blurb = Wie rox von Haus aus aussieht: durchscheinende Flächen über dem Desktop, kein Fensterrahmen, keine Songfarben. Der Ausgangspunkt, von dem jeder andere Look hier abweicht.
workspace-shipped-catrox-blurb = Das foobar2000-Skin, mit dem alles anfing, neu gebaut: eine runde CD-Darstellung des Covers, die Metadatenfelder links untereinander und nach Album gruppierte Titel mit Bewertungspunkten.
workspace-shipped-critters-blurb = Die ganze App als 1-Bit-Druck: ein geordnetes Dither über jeder Fläche, Töne, die mit dem Subbass zusammenbrechen, und eine Rauschwand, die sich mit dem Lied windet. Nach Critters for Sale.
workspace-shipped-diffuse-blurb = Nur das laufende Album: Cover und Wiedergabekarte als eine Gruppe, die das Fenster füllt, transparente Flächen über dem Hintergrund, ohne Naht. Bibliothek, Warteschlange und Songtext warten in einer Schublade am rechten Rand und fahren über die Musik heraus, wenn der Griff überfahren wird. Monochrom, damit die Farbe von den Covern kommt.
workspace-shipped-evergreen-blurb = Links eine Leiste mit Ansichten, unten der laufende Titel und rechts eine Spalte für Cover, Liedtext oder Warteschlange. Tiefes Grün, und jedes Cover tönt die Flächen und den Akzent in seine Farbe.
workspace-shipped-foobar-blurb = Das Layout, mit dem dieses ganze Projekt streitet. Deckende Panels, Filterspalten für Interpret und Album, eine dichte Titeltabelle und die Menüleiste genau da, wo sie immer war.
workspace-shipped-llama-winamp-blurb = Winamp so, wie es war: ein Player mit abgeschrägten Kanten, darunter ein Equalizer-Streifen und eine Playlist, in einem handgezeichneten Pixel-Skin. PL räumt die Playlist weg, in einem breiten Fenster dockt sie daneben an, und das Mini-Layout ist eine einzeilige Leiste.
workspace-shipped-metro-blurb = Flache Panels und bequeme Zeilen in Segoe UI, mit eingeschalteten Songfarben, sodass die ganze Palette dem laufenden Cover folgt.
workspace-shipped-phosphor-blurb = Alles dicktengleich. Consolas, grün auf schwarz, kein Cover in der Suche: ein Terminal, das zufällig Musik spielt.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Presets
milkdrop-built-in = rox - eingebaut
milkdrop-tuning = Feinabstimmung
milkdrop-roots = Preset-Ordner
milkdrop-roots-col-folder = Ordner
milkdrop-add-root = Ordner hinzufügen
milkdrop-remove-root-tip = Nimmt den Ordner aus dieser Liste, seine Dateien bleiben auf der Festplatte.
milkdrop-roots-note = Jedes Milkdrop-Panel und der Hintergrund lesen Presets aus diesen Ordnern.
milkdrop-root-builtin = Eigener Ordner von rox
milkdrop-root-missing = Ordner nicht gefunden
milkdrop-open-root = Öffnen
milkdrop-manage-folders = Ordner verwalten...
milkdrop-filter-presets = Presets filtern
milkdrop-preset-count = { $count } von { $total } Presets
milkdrop-locked = Preset sperren
    .description = Bei diesem bleiben: kein Wechsel nach Zeit, kein Schnitt auf einen Beat
milkdrop-duration = Preset-Dauer
    .description = Wie lange ein Preset hält, bevor das nächste kommt
milkdrop-beat-sensitivity = Beat-Empfindlichkeit
    .description = Wie schnell projectM etwas als Beat zählt. Ein leiser Mix braucht mehr als ein lauter
milkdrop-hard-cuts = Harte Schnitte
    .description = Ein lauter Beat darf direkt zum nächsten Preset schneiden
milkdrop-fps = Maximale Bildrate
    .description = Was der Render-Thread anpeilt. 30 halbiert die Kosten fürs Zurücklesen jedes Bildes
milkdrop-scale = Renderskalierung
    .description = Kleiner als das Panel rendern und hochskalieren. Kostet Schärfe, spart denselben Anteil am Zurücklesen
milkdrop-tint = Albumfarbe
    .description = Dreht die Farbtöne des Bildes zum Cover des laufenden Titels. Null lässt die Farben des Presets, wie sie sind
milkdrop-fade-duration = Blenddauer
milkdrop-idle = Im Leerlauf
    .description = Was das Bild tut, während die Wiedergabe pausiert oder gestoppt ist. Halten lässt ein Standbild stehen, auch vor der ersten Wiedergabe. Ausblenden blendet zum Panel-Hintergrund aus und bei Wiedergabe wieder ein
milkdrop-idle-hold = Halten
milkdrop-idle-fade = Ausblenden
milkdrop-run-focused = Bei Fokus weiterlaufen
    .description = Das Bild läuft weiter, solange das Panel den Fokus hat, ob etwas spielt oder nicht. Aus, bleibt ein gehaltenes Bild auch mit fokussiertem Panel stehen
milkdrop-show-name = Preset-Namen zeigen
    .description = Den Preset-Namen beim Wechsel für ein paar Sekunden in der Ecke zeigen
milkdrop-next = Nächstes Preset
milkdrop-previous = Vorheriges Preset
milkdrop-random = Zufälliges Preset
milkdrop-open-folder = Preset-Ordner öffnen
milkdrop-rescan = Neu einlesen
milkdrop-rotation = Rotation
    .description = Welche Presets Weiter, Zurück und der Zeitwechsel durchlaufen
milkdrop-rotation-all = Alle Presets
milkdrop-empty = Keine Presets gefunden.
    .description = Leg ein Pack in den Ordner unten und klick dann auf Neu einlesen. Das sind die drei, die sich lohnen, alle unter projectM-visualizer auf GitHub.
milkdrop-packs-hint = Preset-Pakete hier ablegen. Die drei lohnenden sind presets-cream-of-the-crop, presets-milkdrop-original und presets-milkdrop-texture-pack, alle auf GitHub unter projectM-visualizer.
milkdrop-get-more = Mehr Presets holen
milkdrop-get-more-unpack = Entpack eines in den Preset-Ordner
milkdrop-get-more-where = Pakete auf GitHub
milkdrop-packs-title = Presets für den eigenen Ordner von rox
milkdrop-no-gl = Milkdrop konnte nicht starten.
milkdrop-still-starting = Milkdrop startet noch.
milkdrop-still-starting-detail = Wartet auf einen OpenGL-Kontext vom Grafiktreiber.
milkdrop-no-frames = Milkdrop läuft, aber es ist noch kein Bild angekommen.
milkdrop-no-frames-detail = Rendert auf { $renderer }, { $version }. Die Details stehen in der Konsole.
milkdrop-favorite = Preset favorisieren
milkdrop-favorite-short = Favorisieren
milkdrop-favorited = Favorit
milkdrop-favorites-only = Nur Favoriten
milkdrop-rotation-favorites = Favoriten ({ $count })
milkdrop-no-favorites = Noch nichts markiert, also mischt das hier die ganze Bibliothek. Markiere ein Preset in der Liste, im Panelmenü oder in der Zeile „Läuft gerade“.
milkdrop-reveal = Preset im Ordner zeigen
milkdrop-reveal-short = Zeigen
milkdrop-current = Läuft gerade
milkdrop-no-preset = Noch nichts geladen
milkdrop-color = Farben
    .description = Preset behält die Farben der Datei. Palette malt sie neu in Akzent und Hervorhebung des Themas, mit Song-Theming auch in den Farben des Covers. Cover malt sie neu in den Farben des laufenden Covers, mit oder ohne Song-Theming. Beide lassen die Albumfarbe weg
milkdrop-color-preset = Preset
milkdrop-color-palette = Palette
milkdrop-color-cover = Cover
milkdrop-ground = Grund
    .description = Thema legt das Bild auf den Hintergrund des Themas und druckt es auf dem hellen Thema wie Tinte. Dunkel behält den dunklen Grund des Presets, egal bei welchem Thema
milkdrop-ground-theme = Thema
milkdrop-ground-dark = Dunkel
milkdrop-name-always = Namen dauerhaft zeigen
    .description = Den Namen dauerhaft stehen lassen statt nur ein paar Sekunden
milkdrop-flip-horizontal = Horizontal spiegeln
    .description = Spiegelt das Visual von links nach rechts
milkdrop-flip-vertical = Vertikal spiegeln
    .description = Spiegelt das Visual von oben nach unten
milkdrop-choose = Preset wählen
milkdrop-picker-title = Preset wählen
milkdrop-picker-backdrop = Hintergrund
milkdrop-picker-host = Auswahl für { $host }
milkdrop-view-tree = Baum
milkdrop-view-grid = Raster
milkdrop-nested = Verschachtelt
milkdrop-locate-current = Zum Aktiven
milkdrop-load-preset = Preset laden
milkdrop-unfavorite = Aus Favoriten entfernen
milkdrop-reveal-folder = Ordner anzeigen
milkdrop-show-controls = Steuerung anzeigen
    .description = Zurück, Weiter, Zufall und der Favoritenstern über der Visualisierung, solange der Zeiger auf dem Panel liegt
milkdrop-show-frame-rate = Bildrate anzeigen
    .description = Bilder pro Sekunde in der Ecke des Panels, neben der angepeilten Rate und der, die der Render-Thread erreicht
milkdrop-frame-rate-detail = gerendert { $made } von { $target } fps
milkdrop-preset-ambient = Ambient
milkdrop-preset-party = Party
milkdrop-preset-browse = Stöbern
milkdrop-preset-low-power = Stromsparen
milkdrop-skipped = { $count ->
    [one] { $count } Datei in deinen Preset-Ordnern ist kein Preset, das rox abspielen kann: { $kinds }
   *[other] { $count } Dateien in deinen Preset-Ordnern sind keine Presets, die rox abspielen kann: { $kinds }
}
milkdrop-skipped-archive = Entpack ein Archiv in den Ordner, dann werden die Presets darin aufgelistet.
milkdrop-empty-picker = rox spielt Milkdrop-Presets ab, das sind .milk-Dateien. Leg sie in den Preset-Ordner, einzeln oder in eigenen Unterordnern, oder füg einen Ordner hinzu, in dem du sie schon hast. Sie werden aufgelistet, sobald du zu diesem Fenster zurückkommst.
milkdrop-scanning = Suche nach Presets
milkdrop-preset-failed = { $name } wurde nicht geladen
milkdrop-preset-missing = Die Datei liegt nicht mehr in ihrem Ordner.
milkdrop-empty-panel = Noch keine Presets. Klick hier, um welche hinzuzufügen.
milkdrop-note-warp = Sein Warp-Shader ließ sich nicht kompilieren, deshalb läuft es ohne ihn.
milkdrop-note-composite = Sein Composite-Shader ließ sich nicht kompilieren, deshalb läuft es mit einem einfachen.
milkdrop-note-texture = { $count ->
    [one] Es nutzt eine Textur namens { $names }, die nicht in deinem Texturordner liegt.
   *[other] Es nutzt Texturen namens { $names }, die nicht in deinem Texturordner liegen.
}
milkdrop-note-texture-where = rox sucht in { $folder } und in jedem Ordner namens textures in deinen Preset-Ordnern nach einer .jpg-, .png-, .bmp-, .tga- oder .dds-Datei mit diesem Namen.
milkdrop-open-textures = Texturordner öffnen

## Source tree

panel-catalog-source-tree = Quellenbaum
panel-title-source-tree = Quellenbaum
source-tree-source = Quelle
    .description = Die Plugin-Quelle, die der Baum auflistet. Ein gewählter Knoten zeigt seine Seite in einem Panel „Externe Quellen“ derselben Quelle.
source-tree-node-failed = Konnte nicht geöffnet werden
source-tree-reload = Neu laden
source-tree-title = { $source }-Baum
source-tree-cut = Der Baum endet bei { $count } Knoten, der Rest fehlt hier

## Source browser

panel-catalog-source-browser = Externe Quellen
panel-title-source-browser = Externe Quellen
source-browser-title = Externe Quellen
source-browser-search = Suchen
source-browser-home = Start
source-browser-show-home = Startseite anzeigen
    .description = Zeigt die Startseite der Quelle unter ihren Sammlungen und anderen Orten, damit sie ohne Klick offen ist. Ist das aus, steht sie als eigener Eintrag in der Liste.
source-browser-show-notice = Hinweis der Quelle anzeigen
    .description = Die Zeile, die ein Plugin über seine Seiten setzt, um etwas dazu zu sagen. Aus blendet sie aus. Ein Hinweis, der eine Einstellung braucht oder allein auf einer leeren Seite steht, erscheint trotzdem.
source-browser-hide-notice = Ausblenden
source-browser-results = Ergebnisse für { $query }
source-browser-empty = Hier ist nichts
source-browser-pick = Quelle wählen
source-browser-no-sources = Keine Plugin-Quelle läuft.
source-browser-failed = { $source } hat nicht geantwortet
source-browser-plugins-off = Plugins sind ausgeschaltet
source-browser-switched-off = { $source } ist ausgeschaltet
source-browser-changed = { $source } hat sich auf der Festplatte geändert. Schalte es wieder ein, um die Änderung freizugeben
source-browser-missing = { $source } ist nicht mehr im Plugin-Ordner
source-browser-cant-load = { $source } lässt sich nicht laden. Die Seite Plugins sagt, warum
source-browser-stopped = { $source } wurde nach wiederholten Abstürzen gestoppt. Schalte es aus und wieder ein
source-browser-open-plugins = Plugins öffnen
source-browser-open-link = Link öffnen
source-browser-jump-to-playing = Zum laufenden Titel springen
source-browser-go-to = Gehe zu
source-browser-go-to-album = Album
source-browser-go-to-artist = Interpret
source-browser-similar-failed = Zu { $title } ließ sich nichts Ähnliches abspielen
source-browser-now-playing = Läuft gerade
source-browser-up-next = Als Nächstes
source-browser-sorted-first = Die ersten { $count } Zeilen sortiert
source-browser-node-empty = Es enthält keine Titel
source-browser-pick-failed = Die Titel konnten nicht zum Abspielen vorbereitet werden
source-browser-add-to-library = Zur Bibliothek hinzufügen
source-browser-remove-from-library = Aus der Bibliothek entfernen
panel-stop-keeping = { $title } nicht mehr behalten
panel-stop-keeping-failed = Das Behalten von { $title } ließ sich nicht beenden
source-browser-save-failed = Die Titel konnten nicht zur Bibliothek hinzugefügt werden
source-browser-unsave-failed = Die Titel konnten nicht aus der Bibliothek entfernt werden
source-browser-sync-failed = { $title } konnte nicht synchronisiert werden
source-browser-sync = In der Bibliothek behalten. Die Titel kommen in deine Bibliothek und bleiben auf dem Stand der Sammlung
source-browser-synced = In der Bibliothek behalten. Klicken, um es nicht mehr zu behalten
source-browser-library = Mediathek
source-browser-library-kept = Behaltene Sammlungen
source-browser-library-added = Einzeln hinzugefügt
source-browser-library-empty = Aus { $source } ist noch nichts in der Mediathek. Behalte eine Sammlung oder füge Titel hinzu, damit sie hier erscheinen
source-browser-track-save = Zur Mediathek hinzufügen
source-browser-track-saved = In der Mediathek. Klicken, um ihn herauszunehmen
source-browser-track-kept = In der Mediathek als Teil einer behaltenen Sammlung
source-browser-members = { $count ->
    [one] { $count } Titel
   *[other] { $count } Titel
}
source-browser-play = Abspielen
source-browser-play-count = { $count } Titel abspielen
lastfm-import-blocked-running = Es läuft bereits ein Import
lastfm-import-blocked-no-key = Dieser Build hat keinen API-Schlüssel für die Anfrage
lastfm-no-key = Last.fm braucht einen API-Schlüssel und dieser Build hat keinen. Trage in den Einstellungen unter Integrationen deinen eigenen ein.
lastfm-import-blocked-no-account = Verbinde zuerst ein Last.fm-Konto

## Canvas

canvas-panel-title = Leinwand
canvas-tree-grid = Raster, { $name }
canvas-image-missing = Bild fehlt: { $asset }
canvas-inspector-title = Leinwand
canvas-inspector-toggle = Inspektor ein- oder ausblenden
canvas-inspector-items = Elemente
canvas-menu-section-items = Leinwand-Elemente
canvas-menu-image = Bild
canvas-menu-text = Text
canvas-menu-shader = Shader
canvas-menu-target = Render-Ziel
canvas-menu-empty-grid = Leeres Raster
canvas-menu-group = Gruppe
canvas-menu-objects = Objekte
canvas-menu-add = Hinzufügen
canvas-menu-show-inspector = Inspektor zeigen
canvas-menu-select-all = Alles auswählen
canvas-menu-items-selected = { $count ->
    [one] { $count } Element
   *[other] { $count } Elemente
}
canvas-menu-panel = Panel { $panel }
canvas-menu-change-panel = Panel wechseln
canvas-menu-choose-panel = Panel wählen
canvas-menu-add-tab = Tab hinzufügen
canvas-menu-change-image = Bild wechseln
canvas-menu-edit-text = Text bearbeiten
canvas-menu-renderer = Renderer
canvas-menu-rename = Umbenennen
canvas-menu-hide = Ausblenden
canvas-menu-show = Einblenden
canvas-menu-lock = Sperren
canvas-menu-unlock = Entsperren
canvas-menu-arrange = Anordnen
canvas-menu-export-object = Objekt exportieren...
canvas-menu-canvas-panel = Leinwand-Panel
canvas-menu-edit-canvas = Leinwand bearbeiten
canvas-new-grid = Raster
canvas-new-group = Gruppe
canvas-new-shader = Shader
canvas-new-text = Text
canvas-inspector-add = Zur Leinwand hinzufügen
canvas-inspector-panel = Leinwand-Panel
canvas-grid-panels = Panels
canvas-grid-panels-menu = Panel-Menü
canvas-grid-empty = Noch kein Panel
canvas-add-file = Datei hinzufügen...
canvas-add-image-failed = Das Bild konnte nicht hinzugefügt werden
canvas-add-image-not-image = Diese Datei ist kein Bild, das rox anzeigen kann.
canvas-stage = Bühne
canvas-stage-size = Größe
canvas-stage-fit = Anpassung
canvas-fit-anchor = Verankert
canvas-fit-contain = Einpassen
canvas-fit-cover = Füllen
canvas-camera = Kamera
canvas-camera-fov = Blickwinkel
canvas-camera-parallax = Parallaxe
canvas-signals = Signale
canvas-idle = Wenn die Musik stoppt
    .description = Pausiert, gestoppt oder am Ende der Warteschlange. Ruhe setzt jedes Element auf seine eigenen Einstellungen zurück. Halten lässt jedes dort, wo die Musik es gelassen hat.
canvas-idle-rest = Ruhe
canvas-idle-hold = Halten
canvas-item-anchor = Anker
    .description = Der Punkt des Elements, der bleibt, wenn die Bühne ihre Größe ändert. Zieh seine Markierung oder einen Griff mit Strg, um den Anker zu versetzen. Das Element bleibt dabei, wo es ist.
canvas-item-width = Breite
canvas-item-height = Höhe
canvas-length-units = Einheiten
canvas-length-percent = Prozent
canvas-item-rotation-x = Drehung X
canvas-item-rotation-y = Drehung Y
canvas-item-rotation-z = Drehung Z
canvas-item-scale = Skalierung
canvas-item-pivot = Drehpunkt
    .description = Der Punkt, um den sich das Element dreht und skaliert. Zieh seinen Ring, um ihn zu versetzen. Das Element bleibt dabei, wo es ist. Mit Umschalt rastet er an einer Ecke, einer Kante oder der Mitte ein.
canvas-item-pivot-x = Drehpunkt X
canvas-item-pivot-y = Drehpunkt Y
canvas-item-pivot-centre = Mitte
canvas-item-opacity = Deckkraft
canvas-item-flat-note = Live-Panels lassen sich nicht drehen oder skalieren, da rox sie als normale Oberfläche zeichnet. Ihre Größe ändert sich über Größe.
canvas-bring-forward = Eine Ebene nach vorne
canvas-send-back = Eine Ebene nach hinten
canvas-order = Reihenfolge
canvas-bring-to-front = Ganz nach vorne
canvas-send-to-back = Ganz nach hinten
canvas-align-to-stage = An der Bühne ausrichten
canvas-align-to-group = An der Gruppe ausrichten
canvas-align-left = Links ausrichten
canvas-align-center-x = Horizontal zentrieren
canvas-align-right = Rechts ausrichten
canvas-align-top = Oben ausrichten
canvas-align-center-y = Vertikal zentrieren
canvas-align-bottom = Unten ausrichten
canvas-align-fill = Füllen
canvas-align-fit = Einpassen
canvas-align-turned = Ein gedrehtes Element richtet sich nach seinem Rahmen vor der Drehung aus.
canvas-group = Gruppieren
canvas-ungroup = Gruppierung aufheben
canvas-delete = Löschen
canvas-image-asset = Bild
canvas-image-fit = Anpassung
canvas-image-fit-contain = Einpassen
canvas-image-fit-cover = Füllen
canvas-image-fit-stretch = Strecken
canvas-image-pixelated = Harte Pixelkanten
    .description = Behält die Kanten der Pixel, wenn das Bild in einer anderen Größe gezeichnet wird, für Pixel-Art. Aus wird es geglättet.
canvas-image-slice = Neun-Teilung
    .description = Ränder in den Pixeln des Bildes. Die Ecken behalten ihre Größe, die Kanten strecken sich entlang ihrer Seite und die Mitte in beide Richtungen. Ein geteiltes Bild füllt seinen Rahmen.
canvas-image-slice-left = Links
canvas-image-slice-top = Oben
canvas-image-slice-right = Rechts
canvas-image-slice-bottom = Unten
canvas-length-limits = Grenzen
    .description = In Einheiten, das Kleinste und das Größte, das diese Seite sein kann. Leer heißt ohne Grenze.
canvas-length-min = Minimum
canvas-length-max = Maximum
canvas-length-no-limit = Keine
canvas-key-undo = Rückgängig
    .description = Die letzte Änderung an der Leinwand, der Warteschlange oder den Playlists im Fokus zurücknehmen
canvas-key-redo = Wiederholen
    .description = Die gerade zurückgenommene Änderung wiederherstellen
canvas-key-delete = Leinwandelement löschen
    .description = Das ausgewählte Element mit allem, was es enthält, entfernen
canvas-key-group = Leinwandelement gruppieren
    .description = Das ausgewählte Element in eine neue Gruppe packen
canvas-key-ungroup = Leinwandgruppe auflösen
    .description = Die Elemente einer Gruppe herausheben und die Gruppe entfernen
canvas-key-nudge-left = Element nach links schieben
    .description = Das ausgewählte Element eine Einheit nach links bewegen
canvas-key-nudge-right = Element nach rechts schieben
    .description = Das ausgewählte Element eine Einheit nach rechts bewegen
canvas-key-nudge-up = Element nach oben schieben
    .description = Das ausgewählte Element eine Einheit nach oben bewegen
canvas-key-nudge-down = Element nach unten schieben
    .description = Das ausgewählte Element eine Einheit nach unten bewegen
canvas-key-nudge-left-far = Element weit nach links schieben
    .description = Das ausgewählte Element zehn Einheiten nach links bewegen
canvas-key-nudge-right-far = Element weit nach rechts schieben
    .description = Das ausgewählte Element zehn Einheiten nach rechts bewegen
canvas-key-nudge-up-far = Element weit nach oben schieben
    .description = Das ausgewählte Element zehn Einheiten nach oben bewegen
canvas-key-nudge-down-far = Element weit nach unten schieben
    .description = Das ausgewählte Element zehn Einheiten nach unten bewegen
canvas-key-step-out = Auswahl verlassen
    .description = Die Gruppe um das Element auswählen, danach nichts. Während eines Zugs: ihn abbrechen und das Element zurücksetzen
canvas-shader-off = Shader aus
canvas-shader-empty = Kein Shader gewählt
canvas-shader-flat-note = Dieser Shader liest den Bildschirm, ein Bild oder seine letzte Ausgabe oder läuft in mehr als einem Durchgang, darum bleibt er flach.
canvas-item-position-x = Position X
canvas-item-position-y = Position Y
canvas-item-position-z = Position Z
canvas-item-sway = Ausschlag
    .units = Wie weit ein volles Signal es verschiebt, in Einheiten.
    .degrees = Wie weit ein volles Signal es dreht, in Grad.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Wo es bei Stille steht, als Anteil seines Ausschlags auf dieser Achse, gezählt vom eigenen Wert des Schiebers
canvas-route-sway-loud = Wohin es bei vollem Signal geht; 100 % ist der ganze Ausschlag, unter Leise schwingt es in die andere Richtung
canvas-route-stacked = Jede Route hier zählt. Versätze addieren sich, Anteile an einer Einstellung multiplizieren sich.
canvas-place-aspect = Form halten
    .description = Hält das Feld bei diesem Verhältnis von Breite zu Höhe, bemessen nach Breite und Höhe oben und gesetzt nach dem Anker
canvas-place-sizing = Größe der Form
    .description = Einpassen hält das ganze Feld innerhalb von Breite und Höhe oben. Füllen deckt beide ab, und was über die Gruppe oder Bühne darum hinausragt, wird abgeschnitten.
canvas-place-sizing-fit = Einpassen
canvas-place-sizing-fill = Füllen
canvas-place-aspect-picture = Vom Bild
canvas-place-link = Breite und Höhe koppeln
    .description = Tippst du eine Seite ein, wächst die andere mit, damit die Form des Felds bleibt. Auch ein Zug am Griff hält sie. Umschalt kehrt das für einen Zug um, Alt ändert die Größe von der Mitte aus.
canvas-section-arrange = Anordnen
canvas-section-position = Position
canvas-section-size = Größe
canvas-section-rotation = Drehung
canvas-section-look = Aussehen
canvas-section-visibility = Sichtbarkeit
canvas-section-pointer = Zeiger
canvas-section-state = Zustand
canvas-length-both = Beides
canvas-stack = Elemente stapeln
    .description = Reiht die Elemente der Gruppe hintereinander auf, jedes in seiner eigenen Größe. X und Y verschieben sie dann von dort aus.
canvas-stack-axis = Richtung
canvas-stack-axis-y = Nach unten
canvas-stack-axis-x = Quer
canvas-stack-gap = Abstand
canvas-stack-justify = Platzierung
    .description = Wo die Reihe der Elemente entlang der Richtung sitzt
canvas-stack-align = Ausrichtung
    .description = Wo jedes Element quer zur Richtung sitzt
canvas-stack-start = Anfang
canvas-stack-center = Mitte
canvas-stack-end = Ende
canvas-stack-overflow = Die Elemente reichen { $units } Einheiten über die Gruppe hinaus. Nichts schrumpft, damit es passt.
canvas-stack-offset-note = Im Stapel verschieben X und Y dieses Element von dort, wo der Stapel es hinsetzt. Der Anker platziert es nicht.
canvas-stack-align-off = { $tool } ist aus: Der Stapel der Gruppe platziert dieses Element entlang dieser Achse
canvas-stack-padding = Innenabstand
    .description = Einheiten, die die Elemente von den Rändern der Gruppe fernbleiben: links, oben, rechts, unten
canvas-stack-between = Verteilt
canvas-stack-reverse = Vom Ende
    .description = Reiht die Elemente vom anderen Ende her auf, das erste dort
canvas-stack-grow = Wachsen
    .description = Der Anteil dieses Elements am Platz, der dem Stapel entlang seiner Richtung bleibt, 0 für keinen. Es wächst aus seiner eigenen Größe, und seine Grenzen und seine Form gelten weiter.
canvas-stack-margin = Rand
    .description = Einheiten vor und nach diesem Element entlang des Stapels, zusätzlich zum Abstand
canvas-stack-align-self = Ausrichtung
    .description = Wo dieses Element quer zum Stapel sitzt
canvas-stack-align-self-stack = Wie der Stapel
canvas-stack-grow-held = Wachsen bestimmt diese Seite: Der Stapel gibt dem Element seinen Anteil am übrigen Platz
canvas-stack-hug = An Elemente anpassen
    .description = Die Seiten, die ihre Größe von den Elementen nehmen: entlang der Richtung die Reihe der Elemente mit Abständen und Rändern, quer dazu das breiteste Element. Der Innenabstand kommt jeweils dazu.
canvas-stack-hug-none = Aus
canvas-stack-hug-along = Entlang
canvas-stack-hug-across = Quer
canvas-stack-hug-held = Passt sich den Elementen an: Die Größe der Gruppe folgt auf dieser Seite dem, was sie enthält
canvas-stack-hug-fraction = Die Gruppe passt sich auf dieser Seite ihren Elementen an, darum zählt ein Bruchteil von ihr hier als null
canvas-item-on-click = Bei Klick
    .description = Läuft, wenn das Element außerhalb des Entwurfsmodus angeklickt wird.
canvas-item-on-click-none = Nichts
canvas-text = Text
canvas-text-font = Schrift
canvas-text-size = Größe
canvas-text-color = Farbe
canvas-objects-empty = Keine Objekte installiert
canvas-export-object = Objekt exportieren
canvas-object-export-title = "{ $name }" als Objekt exportieren
canvas-object-export-hint = Die Karte wird in der Datei gespeichert, also sieht sie jeder, mit dem du das Objekt teilst
canvas-object-name = Name
canvas-object-name-placeholder = Wie es heißt
canvas-object-description-placeholder = Was es ist
canvas-object-exported = { $name } exportiert
canvas-object-export-failed = { $name } konnte nicht exportiert werden
canvas-object-place-body = Es kommt in die Mitte der Bühne. Rückgängig nimmt es wieder heraus.
canvas-object-remove-body = Das löscht das installierte Objekt und lässt jede Leinwand, auf die es gesetzt wurde, wie sie ist.
canvas-object-heavy = Entpackt { $size } MB, größer als die meisten Objekte
canvas-object-shaders-body = Freigeben lässt sie auf diesem Rechner laufen. Ohne Freigabe platziert bleibt jeder Shader aus und fragt dort, wo er sitzt, nach der Freigabe.
canvas-object-place = Platzieren
canvas-object-approve-place = Freigeben und platzieren
canvas-object-place-failed = { $name } konnte nicht platziert werden
canvas-object-add-failed = { $file } konnte nicht hinzugefügt werden
canvas-object-needs-canvas = { $name } hinzugefügt. Objekte gehören auf eine Leinwand, und dieses Layout hat noch keine.
canvas-weight-empty = Noch nichts auf dieser Leinwand. Füge mit dem + oben ein Element hinzu.
canvas-weight-items = { $count ->
    [one] Zeichnet { $count } Element
   *[other] Zeichnet { $count } Elemente
}
canvas-weight-tally = { $items }: { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = { $count ->
    [one] { $count } Panel-Raster
   *[other] { $count } Panel-Raster
}
canvas-weight-grids-moving = { $count ->
    [one] { $count } Panel-Raster, bewegt
   *[other] { $count } Panel-Raster, davon { $moving } bewegt
}
canvas-weight-shaders = { $count ->
    [one] { $count } Shader-Element
   *[other] { $count } Shader-Elemente
}
canvas-weight-surfaces = { $count } Panel-Shader
canvas-weight-depth = { $count ->
    [one] { $count } Ebene tief verschachtelt
   *[other] { $count } Ebenen tief verschachtelt
}
canvas-weight-many-grids = Raster-Elemente: { $count }, mehr als sich flüssig zeichnen lässt
canvas-weight-many-shaders = Panel- und Fenster-Shader: { $count }, mehr als sich flüssig zeichnen lässt
canvas-case-show = Anzeigen
canvas-case-same-image = Gleiches Bild
canvas-case-same-color = Gleiche Farbe
canvas-case-preview = Diesen Fall auf der Leinwand ansehen
canvas-target-renderer = Renderer
canvas-target-renderer-none = Keiner gewählt
canvas-target-not-installed = { $id }, nicht installiert
canvas-target-renderer-off = { $label }, ausgeschaltet
canvas-target-renderer-broken = { $label }, kann nicht laufen
canvas-target-resolution = Auflösung
canvas-target-pixels-wide = Breite in Pixeln
canvas-target-pixels-high = Höhe in Pixeln
canvas-target-size = Größe
    .description = Folgt es dem Element, zeichnet er in dessen Größe auf dem Bildschirm mal der Renderskalierung, und ein Renderer, der seine Größe ändern kann, folgt ohne Neustart. Fest zeichnet er in den Pixeln darunter
canvas-target-size-follow = Dem Element folgen
canvas-target-scale = Renderskalierung
    .description = Seine Pixel als Anteil seiner Größe auf dem Bildschirm. Höher ist schärfer und kostet mehr
canvas-target-fit = Anpassung
    .description = Wenn das Bild eine andere Form hat als der Rahmen: Einpassen zeigt alles mit Rändern, Füllen deckt den Rahmen ab und schneidet zu, Strecken füllt ihn und verzerrt
canvas-target-settings = Renderer-Einstellungen
    .description = Was dieser Renderer einstellen lässt, in seinen eigenen Worten
canvas-target-rests = Mit der Musik pausieren
    .description = Solange die Musik pausiert oder gestoppt ist, bleibt das letzte Bild stehen und nichts läuft, bis sie weiterspielt
canvas-target-panel-frame-rate = Bildrate anzeigen
    .description = Bilder pro Sekunde in der Ecke des Panels, neben der Rate, mit der der Renderer sendet, und den Bildern, die rox als zerrissen oder abgelehnt verworfen hat
canvas-target-frame-rate-detail = gesendet { $sent } fps, { $torn } zerrissen, { $refused } abgelehnt
canvas-target-prompt = Erklären, wenn leer
    .description = Außerhalb des Entwurfsmodus sagt es ohne Bild in seinem Feld, warum, und bietet die Lösung an, etwa einen Renderer zu wählen. Aus lässt es leer
canvas-target-status = Status
canvas-target-starting = Startet
canvas-target-retrying = Start fehlgeschlagen, neuer Versuch folgt: { $error }
canvas-target-running = Läuft
canvas-target-paused = Pausiert, solange es verborgen oder außerhalb der Bühne ist
canvas-target-resting = Pausiert, solange die Musik pausiert oder gestoppt ist
canvas-target-stopped = Gestoppt
canvas-target-refused-missing = Gestoppt: Kein Renderer mit dieser ID ist installiert
canvas-target-refused-broken = Gestoppt: Der Renderer lädt nicht. Die Seite Renderer sagt, warum
canvas-target-refused-not-renderer = Gestoppt: Das Paket mit dieser ID ist kein Renderer
canvas-target-refused-not-approved = Gestoppt: Er ist neu oder hat sich auf der Festplatte geändert und muss wieder eingeschaltet werden
canvas-target-refused-never = Gestoppt: Er wurde noch nie eingeschaltet
canvas-target-refused-tier = Gestoppt: Dieses System führt ihn jetzt in einer anderen Sandbox aus als beim Einschalten, und er muss wieder eingeschaltet werden
canvas-target-refused-off = Gestoppt: Er ist ausgeschaltet
canvas-target-refused-stopped = Gestoppt, nachdem er sich in zehn Minuten fünfmal beendet hat
canvas-target-refused-size = Gestoppt: Ein Renderer zeichnet von { $min_width } mal { $min_height } bis { $max_width } mal { $max_height } Pixel
canvas-target-refused-start = Gestoppt: Er konnte nicht starten. { $error }
canvas-target-share-choice = { $name } (aus { $system })
canvas-target-share-absent = { $name }, sendet gerade nicht
canvas-target-share-asks = „{ $name }“ kommt über { $system } aus einem anderen Programm. Wird es angezeigt, öffnet rox das Bild dieses Programms in sich selbst
canvas-target-share-agree = Anzeigen
canvas-target-share-waiting = Warte auf „{ $name }“: gerade sendet es kein Programm
canvas-target-share-own = rox sendet „{ $name }“ selbst, deshalb wird es hier nicht gezeigt
canvas-target-share-other-card = Gestoppt: „{ $name }“ wird auf einer anderen Grafikkarte gezeichnet, und rox öffnet es nur auf der Karte, auf der rox zeichnet
canvas-target-share-too-large = Gestoppt: „{ $name }“ hat { $width } mal { $height } Pixel, mehr als die Grenze von { $max } pro Seite
canvas-target-share-device-lost = Gestoppt: das Grafikgerät, das „{ $name }“ liest, antwortet nicht mehr
canvas-target-share-failed = Gestoppt: „{ $name }“ lässt sich nicht lesen. { $error }
canvas-target-start-again = Erneut starten
canvas-target-switch-on = Einschalten...
canvas-target-open-settings = Renderer-Einstellungen öffnen
canvas-target-signals = Signale
canvas-target-signals-missing = Noch nicht im Pool: { $signals }
canvas-target-signals-add = Signale hinzufügen
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Die Signale hinzufügen, denen { $name } folgt?
canvas-target-signals-body = Der Pool hat sie noch nicht. Einmal hinzugefügt, lassen sie sich im Signalfenster ändern oder löschen.
canvas-target-signals-not-now = Nicht jetzt
canvas-target-signals-confirm = Hinzufügen
canvas-target-panel-empty = Kein Renderer gewählt
canvas-target-panel-pick = Renderer wählen
canvas-target-panel-none = Keine Renderer installiert
canvas-target-panel-renderer = Renderer
    .description = Das Programm, das in diesem Panel zeichnet
canvas-target-panel-sizing = Größe
    .description = Eine feste Auflösung oder die Größe des Panels mal der Renderskalierung. Ein Renderer, der seine Größe ändern kann, folgt dem Panel ohne Neustart
canvas-target-panel-fixed = Fest
canvas-target-panel-match = Dem Panel folgen
canvas-target-panel-size = Breite und Höhe in Pixeln
canvas-weight-targets = Render-Ziele { $count }, { $megapixels } Megapixel
canvas-weight-heavy-targets = Render-Ziele: { $megapixels } Megapixel, mehr als sich flüssig zeichnen lässt
canvas-weight-heavy-targets-following = Render-Ziele: { $megapixels } Megapixel, mehr als sich flüssig zeichnen lässt. Folgen ihrem Element und zählen erst, wenn sie zeichnen: { $count }

## Add-ons

addons-window-title = Add-ons
menu-addons = Add-ons
keymap-open-addons = Add-ons
    .description = Arbeitsflächen, Renderer und Plugins zum Installieren durchstöbern
keymap-browse-workspaces = Arbeitsflächen durchsuchen
    .description = Alle Arbeitsflächen mit Vorschau ansehen und eine anwenden, exportieren oder löschen
addons-placeholder = Nach Name, Autor, Beschreibung oder Schlagwort suchen
addons-tab-all = Alle
addons-tab-workspaces = Arbeitsflächen
addons-tab-plugins = Plugins
addons-tab-updates = Updates
addons-kind-workspace = Arbeitsfläche
addons-kind-plugin = Plugin
addons-kind-object = Objekt
addons-loading = Add-ons werden geladen
addons-unreachable = Die Add-ons waren nicht erreichbar
addons-saved-copy = Die Add-ons waren nicht erreichbar. Das ist die zuletzt gespeicherte Liste.
addons-local-only = Die Add-ons waren nicht erreichbar. Die Liste zeigt nur, was auf diesem Computer ist.
addons-retry = Erneut versuchen
addons-empty = Hier gibt es noch nichts
addons-none = In den Add-ons passt nichts zu „{ $text }“
addons-more = Die ersten { $shown } werden gezeigt. Eine Suche grenzt sie ein.
addons-pick = Wähle ein Paket, um es hier zu sehen
addons-by = von { $author }
addons-installed = Installiert
addons-install = Installieren
addons-update = Aktualisieren
addons-update-available = Update verfügbar
addons-cancel = Abbrechen
addons-downloading = { $done } von { $total }
addons-busy = { $name } wird noch installiert
addons-install-failed = Installation fehlgeschlagen: { $reason }
addons-installed-quiet = Installiert. Öffne ein rox-Fenster, um es zu nutzen.
addons-record-loading = Details werden geladen
addons-record-failed = Die Details ließen sich nicht laden: { $reason }
addons-version = Version
addons-published = Veröffentlicht
addons-license = Lizenz
addons-size = Größe
addons-size-from = { $size } von { $host }
addons-downloads = Downloads
addons-stars = Sterne
addons-platforms = Plattformen
addons-runs-on = Läuft auf { $platforms }
addons-tags = Schlagwörter
addons-needs = Braucht
addons-homepage = Website
addons-notes = In dieser Version
addons-link-unknown = In den Add-ons gibt es kein Paket namens { $id }
addons-link-too-new = { $name } braucht ein neueres rox als dieses
addons-why-no-connection = keine Verbindung zum Server
addons-why-timed-out = der Server hat zu lange nicht geantwortet
addons-why-refused = der Server hat die Anfrage abgelehnt ({ $status })
addons-why-redirected = der Server hat umgeleitet, und rox folgt hier keiner Weiterleitung
addons-why-too-large = die Antwort des Add-on-Servers ist größer, als rox annimmt
addons-why-wrong-size = der Download hat nicht die Größe, die die Add-ons angeben
addons-why-wrong-checksum = der Download passt nicht zur Prüfsumme in den Add-ons
addons-why-cancelled = die Installation wurde abgebrochen
addons-why-unreadable = die Antwort des Add-on-Servers lässt sich nicht lesen ({ $detail })
addons-why-no-index = die Add-ons sind noch nicht geladen
addons-why-no-package = in den Add-ons gibt es kein Paket namens { $id }
addons-why-too-new = es braucht rox v{ $version } oder neuer
addons-why-busy = eine andere Installation läuft noch
addons-why-not-package = der Download ist kein Paket, das rox lesen kann ({ $detail })
addons-why-interrupted = die Installation hat aufgehört, bevor sie fertig war
addons-updates-chip = { $count ->
    [one] { $count } Add-on-Update
   *[other] { $count } Add-on-Updates
}
addons-updates-chip-tip = Neuere Versionen von dem, was aus den Add-ons installiert wurde

canvas-look-hover = Beim Überfahren
canvas-look-pressed = Beim Drücken
canvas-look-preview = Diesen Zustand auf der Leinwand ansehen
canvas-weight-animates = Zeit-Routen: { $count }. Die Leinwand zeichnet weiter, solange sie zu sehen ist, auch wenn keine Musik läuft.
route-time = Zeit
route-time-note = Folgt der eigenen Uhr der Leinwand, nicht der Musik, und lässt die Leinwand zeichnen, solange sie zu sehen ist
route-time-period = Periode
    .description = Sekunden für einen ganzen Durchlauf
route-time-shape = Form
route-time-shape-sine = Sinus
route-time-shape-triangle = Dreieck
route-time-shape-saw = Sägezahn
route-time-phase = Phase
    .description = Wo im Durchlauf sie beginnt, damit sich Elemente mit derselben Periode nicht gleichzeitig bewegen
route-time-low = Tief
    .description = Wohin der Tiefpunkt der Welle es bringt
route-time-high = Hoch
    .description = Wohin der Hochpunkt der Welle es bringt
route-curve = Kurve
    .description = Wie sich der Wert zwischen seinen beiden Enden biegt
route-curve-linear = Linear
route-curve-ease-in = Sanft hinein
route-curve-ease-out = Sanft hinaus
route-curve-ease-in-out = Sanft hinein und hinaus
route-curve-power = Exponent
unit-seconds = { $value } s

## Canvas multi-selection

canvas-key-select-all = Alle Canvas-Elemente auswählen
    .description = Alle Elemente neben dem ausgewählten auswählen, oder alle auf der Bühne
canvas-set-count = { $count ->
    [one] Ein Element ausgewählt
   *[other] { $count } Elemente ausgewählt
}
canvas-set-mixed = Gemischt
canvas-set-visible = Sichtbar
canvas-align-to-selection = An der Auswahl ausrichten
canvas-align-tip-stage = { $tool }, an der Bühne
canvas-align-tip-group = { $tool }, an der Gruppe
canvas-align-tip-selection = { $tool }, an den Grenzen der Auswahl
canvas-distribute-x = Horizontal verteilen, mit gleichen Abständen
canvas-distribute-y = Vertikal verteilen, mit gleichen Abständen

## Reduce Motion

settings-appearance-high-contrast = Hoher Kontrast
    .description = Bedienelemente umrandet Knöpfe, Schalter und Regler. Farben hebt Text, Rahmen und Akzent des Themes stärker vom Hintergrund ab
settings-appearance-high-contrast-off = Aus
settings-appearance-high-contrast-controls = Bedienelemente
settings-appearance-high-contrast-colors = Farben
settings-appearance-high-contrast-both = Beides
settings-appearance-reduce-motion = Bewegung reduzieren
    .description = Dekorative Bewegung anhalten: Leinwand-Elemente, die einer Zeit-Route folgen, bleiben dort stehen, wo sie beginnen, und Looks beim Überfahren wechseln ohne Übergang. Dem System folgen übernimmt die Einstellung des Desktops für reduzierte Bewegung
    .keywords = animation bewegung barrierefreiheit ruhig stillstand
settings-appearance-reduce-motion-plain = Bewegung reduzieren
    .description = Dekorative Bewegung anhalten: Leinwand-Elemente, die einer Zeit-Route folgen, bleiben dort stehen, wo sie beginnen, und Looks beim Überfahren wechseln ohne Übergang
    .keywords = animation bewegung barrierefreiheit ruhig stillstand
settings-appearance-reduce-motion-system = Dem System folgen
settings-appearance-reduce-motion-on = An
settings-appearance-reduce-motion-off = Aus
canvas-weight-held-still = Zeit-Routen: { $count }, angehalten durch Bewegung reduzieren, die Leinwand zeichnet also nur, wenn sich etwas anderes ändert
canvas-case-look-hover = Beim Überfahren in diesem Fall
canvas-case-look-pressed = Beim Drücken in diesem Fall
canvas-state-heading-player = Player
canvas-state-heading-track = Laufender Titel
canvas-state-heading-canvas = Leinwand
canvas-state-heading-app = App
canvas-state-track-title = Titelname
canvas-state-track-artist = Titelinterpret
canvas-state-track-albumartist = Albuminterpret
canvas-state-track-album = Album des Titels
canvas-state-track-track = Titelnummer
canvas-state-track-year = Erscheinungsjahr
canvas-state-track-genre = Genre des Titels
canvas-state-track-station = Sendername
canvas-state-track-source = Quelle des Titels
canvas-state-track-format = Format des Titels
canvas-case-field-empty = Leer
canvas-case-field-present = Gefüllt
canvas-state-art = Cover
canvas-case-art-present = Hat ein Cover
canvas-case-art-none = Kein Cover
canvas-state-shape = Form der Leinwand
canvas-case-shape-wide = Breit
canvas-case-shape-tall = Hoch
canvas-case-place = Platz
canvas-case-stack = Stapel
canvas-case-own = Eigener in diesem Fall
canvas-case-items = Der des Elements
canvas-case-reset = Zurücksetzen
canvas-case-place-hint = Zeig diesen Fall an und verschieb oder skalier dann das Element, um ihm hier einen eigenen Platz zu geben.
canvas-state-add = Zustand hinzufügen
    .description = Folgt gleichzeitig einem weiteren Zustand. Ein Fall kann dann für jeden einen Wert nennen.
canvas-state-also = Folgt auch
canvas-case-any = Beliebig
canvas-case-add = Fall hinzufügen
canvas-case-remove = Diesen Fall entfernen
canvas-case-number = Fall { $n }
canvas-case-rule = Von den passenden Fällen gilt der, der die meisten Werte nennt. Bei Gleichstand gilt der frühere.
canvas-ease-by-state = Standard je nach Änderung
canvas-item-hit = Nimmt den Zeiger an
    .description = Wo ein Klick auf dieses Element außerhalb des Entwurfsmodus landet. Durchlassen reicht den Zeiger an das weiter, was dahinter liegt.
canvas-hit-box = Ganze Fläche
canvas-hit-off = Durchlassen
canvas-hit-picture = Sein Bild
canvas-ease = Fallwechsel
    .description = Wie lange das Element außerhalb des Entwurfsmodus in einen neuen Fall übergeht.
canvas-ease-default = Standard ({ $ms } ms)
canvas-ease-cut = Sofort
canvas-ease-ms = { $ms } ms
canvas-visibility-show = Anzeigen
    .description = Außerhalb des Entwurfsmodus kann das Element ausgeblendet bleiben, bis der Zeiger es hervorholt.
canvas-visibility-always = Immer
canvas-visibility-hovered = Beim Überfahren
canvas-visibility-moving = Während sich der Zeiger bewegt
canvas-visibility-area = Bereich für den Zeiger
canvas-visibility-area-item = Das Element
canvas-visibility-area-canvas = Die ganze Leinwand
canvas-visibility-hidden = Wenn ausgeblendet
    .description = Die Deckkraft bis dahin. Bei 0 % wird es nicht gezeichnet, und Klicks gehen an das, was dahinter liegt.
canvas-visibility-fade-in = Einblenden
canvas-visibility-fade-out = Ausblenden
canvas-visibility-hide-after = Ausblenden nach
canvas-visibility-hide-after-hovered = Wie lange es bleibt, nachdem der Zeiger es verlassen hat.
canvas-visibility-hide-after-moving = Wie lange es bleibt, nachdem der Zeiger zur Ruhe gekommen ist.
canvas-visibility-effect = Effekt
canvas-visibility-effect-fade = Blenden
canvas-visibility-effect-slide = Blenden und Schieben
canvas-visibility-preview = Spielt die Blende auf der Leinwand ab. Zeige danach auf das Element, um es zurückzuholen

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Renderer
addons-kind-renderer = Renderer
addons-install-failed-from = Installation von { $host } fehlgeschlagen: { $reason }
addons-installed-from-file = Aus einer Datei installiert
addons-why-not-a-package = der Download ist kein Paket, das rox lesen kann
addons-tier-sandboxed = In einer Sandbox
addons-tier-network = In einer Sandbox, nutzt das Netzwerk
addons-tier-folders = In einer Sandbox, liest deine Ordner
addons-tier-network-folders = In einer Sandbox, nutzt das Netzwerk und deine Ordner
addons-tier-unconfined = Läuft mit deinen Rechten
addons-tier-unknown = Sagt nicht, ob es in einer Sandbox läuft
addons-tier-here = Läuft hier mit deinen Rechten
addons-runs-unknown = Im Eintrag steht nicht, ob es in einer Sandbox läuft. Es könnte mit deinen Rechten laufen.
addons-hosts = Verbindet sich mit { $hosts }
addons-hosts-more = { $hosts } und { $more } weitere
addons-no-sandbox-here = rox hat auf diesem System keine Sandbox. Diese laufen mit deinen Rechten.
addons-source = Quelle
addons-sandboxed-only = Nur in der Sandbox
addons-compatible = Läuft auf diesem Computer
addons-sort = Sortieren
addons-sort-name = Name
addons-filters = Filter
addons-hide-local = Ausblenden, was nur auf diesem Computer ist
addons-view-filtered = { $sort }, gefiltert
addons-filtered = Nichts hier kommt durch die Filter
addons-hidden = { $count ->
    [one] Die Filter blenden eines aus
   *[other] Die Filter blenden { $count } aus
}
addons-rows-tip = Geräumige oder kompakte Zeilen
addons-website-tip = Die Add-on-Website öffnen, mit den Schritten, um eigene hinzuzufügen
addons-no-build-why = Kein Build für { $platform }. Es läuft auf { $platforms }.
addons-no-build-none = Kein Build für { $platform }.
addons-unstable = Instabil unter { $platform }: { $note }
addons-update-wider-mark = Will mehr
addons-update-wider = Dieses Update will mehr als die Version, die du hast:
addons-wider-hosts = Mehr Hosts als die Version, die du hast
addons-update-changed = Dieses Update ändert, wie es läuft. Es verlangt nichts Neues. Die Version, die du hast: { $was }
addons-update-uncompared = rox kann nicht erkennen, ob dieses Update mehr verlangt als die Version, die du hast.
addons-no-listings = In den Einstellungen sind keine Add-on-Listen festgelegt. Die Liste zeigt nur, was auf diesem Computer ist.
addons-unreached-saved = { $host } war nicht erreichbar. Seine Pakete stammen aus der zuletzt gespeicherten Liste.
addons-unreached-missing = { $host } war nicht erreichbar. Seine Pakete werden nicht aufgeführt.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Listen aktualisieren
addons-refresh-running = Listen werden aktualisiert
addons-refresh-fetched = { $count ->
    [one] { $host }: ein Paket
   *[other] { $host }: { $count } Pakete
}
need-missing = { $kind ->
    [renderer] Der Renderer { $name } ist nicht installiert
   *[plugin] Das Plugin { $name } ist nicht installiert
}
need-unlisted = { $kind ->
    [renderer] Der Renderer { $name } ist nicht installiert, und die Add-ons führen ihn nicht
   *[plugin] Das Plugin { $name } ist nicht installiert, und die Add-ons führen es nicht
}
need-unknown = { $kind ->
    [renderer] Der Renderer { $name } ist nicht installiert
   *[plugin] Das Plugin { $name } ist nicht installiert
}
need-off = { $name } ({ $kind }) ist ausgeschaltet
need-not-running = { $name } ({ $kind }) läuft nicht
need-broken = { $name } ({ $kind }) lässt sich nicht laden
need-no-program = { $name } ({ $kind }) braucht ein Programm, das nicht gefunden wird
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = In den Add-ons suchen
need-open-plugins = Plugin-Einstellungen öffnen
canvas-target-needs = Gestoppt: { $need }
canvas-target-last-words = { $reason }. Zuletzt ausgegeben: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Gestoppt: Er braucht { $programs }, das nicht gefunden wird. Füge den Ordner, der es enthält, unter Programmordner hinzu
   *[other] Gestoppt: Er braucht { $programs }, die nicht gefunden werden. Füge die Ordner, die sie enthalten, unter Programmordner hinzu
}
settings-plugins-standing-quit = Gestoppt: in zehn Minuten fünfmal beendet
settings-plugins-standing-restarting = Beendet, startet neu
settings-plugins-renderer-last-words = Zuletzt ausgegeben
settings-plugins-card-ask-programs = Die Programme, die er ausführt, außerhalb der Systemordner
settings-plugins-card-programs-moved = Ein Programm, das er ausführt, liegt an einem anderen Pfad als beim letzten Einschalten.
settings-application-section-addons = Add-ons
settings-application-addons-listings = Add-on-Listen
    .description = Woher das Add-ons-Fenster und seine Update-Prüfung lesen. Das Fenster zeigt alle zusammen. Was du von einer Liste installiert hast, bekommt Updates nur von dieser
settings-application-addons-own = die eigene von rox
settings-application-addons-none = Keine Listen. Die Add-ons zeigen nur, was auf diesem Computer ist.
settings-application-addons-address-refused = Eine https-Adresse nur mit einem Host, etwa https://addons.example.org
track-info-scrobbles-need-account = Scrobble-Zahlen erscheinen, sobald unter Einstellungen > { $page } ein Last.fm-Konto verbunden ist
track-info-scrobbles-need-lookups = Scrobble-Zahlen brauchen Last.fm, eingeschaltet unter Einstellungen > { $page }
lastfm-pro-required-own = Last.fm lehnt deinen API-Schlüssel ab: Das Konto, dem ein Schlüssel gehört, braucht ein Last.fm-Pro-Abo. Scrobbeln funktioniert weiter. Lieblingslieder, der Import des Wiedergabeverlaufs, Künstlerinfos und Scrobble-Zahlen bleiben leer, bis dieses Konto Pro hat
lastfm-pro-required-builtin = Last.fm lehnt den API-Schlüssel ab, den dieser rox-Build mitbringt, weil sein Besitzer kein aktives Last.fm-Pro-Abo hat. Scrobbeln funktioniert weiter. Lieblingslieder, der Import des Wiedergabeverlaufs, Künstlerinfos und Scrobble-Zahlen bleiben leer, bis das auf der Seite von rox geklärt ist
settings-library-link-recordings = Gleiche Aufnahmen verknüpfen
    .description = Ein Titel auf mehreren Veröffentlichungen zählt als ein Lied, wenn seine Dateien dieselbe MusicBrainz-Aufnahme-ID oder ISRC tragen, mit einer Bewertung, einem Herz und einem Wiedergabezähler. Von Hand verknüpfen geht in jedem Fall
panel-link-recordings = Als dieselbe Aufnahme verknüpfen
panel-unlink-recording = Verknüpfung der Aufnahme lösen
panel-set-original = Als Originalaufnahme festlegen
panel-auto-original = Original automatisch wählen
duplicates-link = Verknüpfen
duplicates-link-tooltip = Diese Kopien als eine Aufnahme behandeln: Sie teilen sich Bewertung, Herz und Wiedergabezähler und verschwinden aus dieser Liste
duplicates-leave-out = Kein Duplikat: diese Kopie aus der Liste und unverknüpft lassen
duplicates-left-out = Ausgelassen ({ $count })
duplicates-left-out-tooltip = Titel, die du als kein Duplikat markiert hast
duplicates-left-out-hint = Als kein Duplikat markiert, hier neben den passenden Kopien. Hol einen Titel zurück, damit er wieder verglichen und verknüpft wird.
duplicates-put-back = Zurückholen
tasks-job-recordings = Aufnahmen nachschlagen
tasks-start-identify = Identifizieren
tasks-identifying = Identifiziere { $progress }
tasks-recordings-none = Nichts zu identifizieren: Jeder Titel, der seinen Namen mit einem auf einem anderen Album teilt, hat eine Aufnahme-ID oder wurde schon geprüft
tasks-recordings-pending = Zu identifizierende Dateien mit möglichen Duplikaten: { $count }
tasks-recordings-pending-estimate = Zu identifizierende Dateien mit möglichen Duplikaten: { $count }, { $estimate }
tasks-recordings-found = Im letzten Lauf identifiziert: { $count }
tasks-recordings-linking-off = Zuerst „Gleiche Aufnahmen verknüpfen“ in den Bibliothekseinstellungen einschalten
tasks-recordings-no-key = Braucht AcoustID: auf der Seite „Anbieter“ einschalten und einen Anwendungsschlüssel eintragen
pass-recordings-title = Zu identifizierende Dateien: { $count }
pass-recordings-body = Erstellt von jeder Datei einen Fingerabdruck und fragt AcoustID, welche Aufnahme es ist, eine Anfrage pro Datei. Gefragt wird nur nach Dateien, die Titel und Interpret mit einem Titel auf einem anderen Album teilen, und eine Datei ohne Treffer wird nicht erneut angefragt. In deine Dateien wird nichts geschrieben
pass-identify = Identifizieren
tasks-job-lyrics = Fehlende Songtexte
tasks-start-download-missing = Fehlende herunterladen
tasks-lyrics-running = Songtexte werden geladen { $progress }
tasks-lyrics-none = Nichts mehr nachzuschlagen
tasks-lyrics-partial = Titel ohne Songtext, die nachgeschlagen werden: { $missing } von { $total }
tasks-lyrics-takes = , das Nachschlagen dauert { $estimate }
tasks-lyrics-no-match = Ohne sicheren Treffer nachgeschlagen: { $count }. Nach { $days } Tagen werden sie erneut nachgeschlagen
tasks-lyrics-found = Im letzten Lauf gespeicherte Songtexte: { $count }
tasks-lyrics-no-provider = Kein Songtext-Anbieter ist an. Schalte zuerst LRCLIB unter Einstellungen > { settings-page-providers } ein
tasks-lyrics-provider-down = der Songtext-Anbieter antwortet nicht ({ $error }). Der nächste Lauf macht hier weiter
tasks-lyrics-save-failed = die Songtexte konnten nicht gespeichert werden ({ $error })
pass-lyrics-title = { $count ->
    [one] Songtext für 1 Titel nachschlagen?
   *[other] Songtexte für { $count } Titel nachschlagen?
}
pass-lyrics-body = Jeder Titel ohne Songtext wird online nach Interpret, Titel, Album und Länge nachgeschlagen, etwa einer pro Sekunde, und die Musik läuft weiter. Gespeichert wird nur ein Treffer, bei dem rox sicher ist, und vorhandene Songtexte werden nie ersetzt. Ein Titel ohne sicheren Treffer wird frühestens nach { $days } Tagen erneut nachgeschlagen. Du kannst jederzeit stoppen, der nächste Lauf macht dort weiter. { $lands }
pass-lyrics-lands-store = Die Songtexte kommen in den Datenordner von rox, deine Dateien bleiben unangetastet.
pass-lyrics-lands-sidecar = Die Songtexte kommen in eine Datei neben jedem Titel.
pass-lyrics-lands-tag = Die Songtexte werden in die Tags deiner Musikdateien geschrieben.
pass-download = Herunterladen
metadata-field-linked = Verknüpfte Aufnahmen
metadata-linked-original = { $album } (Original)
settings-providers-acoustid-key-kind = Braucht einen Anwendungsschlüssel, registriert unter acoustid.org/new-application. Der Benutzer-API-Schlüssel auf deiner AcoustID-Kontoseite ist ein anderer Schlüssel und wird abgelehnt
tasks-recordings-key-refused = AcoustID hat den Schlüssel abgelehnt. Gebraucht wird ein Anwendungsschlüssel von acoustid.org/new-application, nicht der Benutzer-API-Schlüssel von deiner Kontoseite
settings-key-checking = Schlüssel wird geprüft
settings-key-accepted = Schlüssel angenommen
settings-key-failed = Schlüssel konnte nicht geprüft werden: { $error }
settings-integrations-lastfm-bad-key = Last.fm kennt diesen API-Schlüssel nicht oder hat ihn gesperrt
settings-integrations-lastfm-bad-secret = Last.fm kennt den API-Schlüssel, aber das gemeinsame Geheimnis passt nicht dazu
settings-integrations-subsonic-status-checking = Server wird geprüft...

picker-text = Text
picker-background = Hintergrund
picker-border = Rand
picker-line = Linie
picker-shape = Form
picker-picture = Bild
picker-shader = Shader
picker-window = Fenster
picker-app-role = { $role } (App-Farbe)
picker-no-role = Keine Farbeinstellung
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
