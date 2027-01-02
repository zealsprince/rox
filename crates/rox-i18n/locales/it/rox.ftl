### Italiano. Rispecchia en-CA/rox.ftl chiave per chiave; il test di
### parità in rox-i18n lo garantisce. Le chiavi sono in kebab-case con
### il prefisso della superficie; la descrizione di una riga è un
### attributo del messaggio dell'etichetta.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = it
language-name = Italiano

## Shared widgets
tracking-title = Tracciamento
tracking-follow = Segui la riproduzione
tracking-select = Seleziona ciò che suona
tracking-resume = Riprendi quando inattivo
tracking-smooth = Scorrimento fluido
align-row = Allineamento
    .description = Dove va il contenuto quando il pannello ha spazio in più
valign-row = Allineamento verticale
    .description = Dove va il contenuto quando il pannello ha altezza in più
valign-top = Alto
valign-middle = Centro
valign-bottom = Basso
letter-rail-compact = Barra compatta
    .description = Limita la barra a una sola riga che scorre invece di andare a capo
letter-rail-side = Posizione della barra
    .description = Su quale bordo della parete è appesa la barra
toast-copied = Copiato negli appunti
settings-file-reset = Impossibile leggere { $file }, quindi queste impostazioni sono state ripristinate. Il vecchio file è conservato accanto come { $copy }
settings-file-held = Impossibile aprire { $file }: { $reason }. Il file resta com'è, e le modifiche non verranno salvate fino al prossimo avvio.
settings-file-waiting = Al momento non è possibile leggere { $file }. Le tue modifiche restano in attesa, e se alla chiusura di rox non è ancora leggibile, rox ripristina le ultime impostazioni funzionanti con le tue modifiche applicate e conserva il file illeggibile come copia.
settings-file-reset-kept = Impossibile leggere { $file }, quindi queste impostazioni sono state ripristinate, tranne le modifiche che rox teneva in attesa. Il vecchio file è conservato accanto come { $copy }
settings-file-accounts-off = Le ricerche online restano disattivate finché non vengono riattivate nelle Impostazioni.
settings-data-folder-unusable = Impossibile usare la cartella dei dati { $path }: { $reason }. Le modifiche alle impostazioni non verranno salvate.
settings-file-save-failed = Impossibile salvare { $file }: { $reason }. Anche le modifiche successive potrebbero non essere salvate.
matcher-section-matches = Corrispondenze

## Panel source and search rows
source-track = Traccia
    .description = Segui ciò che è in riproduzione, o ciò che è selezionato nella libreria
source-follow-playing = Segui la riproduzione
source-follow-selection = Segui la selezione
source-playing = In riproduzione
source-selected = Selezionato
query-search = Ricerca
query-search-box = Campo di ricerca
    .description = Mostra il campo di ricerca; la query vale solo finché è visibile
query-source = Sorgente di ricerca
    .description = Segui la query condivisa, filtra con il campo di questo pannello, oppure mostra ciò che un altro pannello ha selezionato
query-source-shared = Condivisa
query-source-own = Propria
query-source-selection = Selezione

## Signals and routes
signal-source = Sorgente
signal-kind-band = Banda
    .description = Segue l'energia in un intervallo di frequenze
signal-kind-level = Livello
    .description = Segue il volume di tutto il mix
signal-kind-onset = Attacco
    .description = Pulsa a ogni colpo nell'intervallo
signal-kind-trigger = Trigger
    .description = Pulsa quando l'intervallo raggiunge la soglia
signal-kind-total = Totale
    .description = Sale finché un altro segnale è alto e riparte da 0 quando arriva a 1
signal-kind-track = Nuova traccia
    .description = Pulsa quando inizia una nuova traccia

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } di { $signal }, { $rate }/s

signal-response = Risposta
signal-response-pulse = Quanto a lungo ogni impulso risuona prima di spegnersi
signal-response-drift = 0 scatta con la musica, 100 le va dietro
signal-threshold = Soglia
signal-threshold-trigger = Quanto deve diventare forte l'intervallo per pulsare. Deve tornare sotto prima di pulsare di nuovo
signal-threshold-gate = Tutto ciò che è più debole conta come zero
signal-kind-beat = Battito
    .description = Pulsa a ogni battito nell'intervallo, anche con musica densa e forte
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = I battiti più deboli non contano
signal-low-bound = Limite inferiore
signal-high-bound = Limite superiore
signal-adds-up = Somma
signal-aggregate-nothing = Niente da seguire
signal-aggregate-pick = Scegli un segnale
signal-aggregate-alone = Non c'è nessun altro segnale nel pool da sommare, quindi resta a zero. Aggiungine uno e comparirà nella lista.
signal-aggregate-unpicked = Niente scelto, quindi questo totale resta a zero. Scegli un segnale qui sopra.
signal-rate = Frequenza
    .description = Giri al secondo a pieno ingresso; superato 1 riparte da 0 e continua a salire, e per uno shader è una fase
signal-reset-on-track = Azzera al cambio traccia
    .description = Torna a zero quando parte un nuovo brano, così una fase non riparte dal totale del brano precedente
signal-flush = Svuota
    .description = Riportalo a zero adesso; scende in un attimo invece che di colpo, così quello che lo segue non fa salti
signal-routes-in-panel = { $count ->
    [one] { $count } route in questo pannello
   *[other] { $count } route in questo pannello
}
route-header = Route
route-signal = Segnale
    .description = Quale segnale condiviso segue questa route; regolarlo qui regola ogni route che lo segue
route-new-signal = Nuovo segnale
route-shared-note = Condiviso da ogni route su questo segnale
route-signal-gone = Il segnale di questa route non c'è più; la manopola resta sul valore del cursore finché non ne scegli un altro qui sopra.
route-range-note = Intervallo solo per questo parametro
route-quiet = Silenzio
    .description = Quanto segna la manopola nel silenzio, come quota della sua impostazione
route-loud = Pieno
    .description = Quanto segna a pieno segnale; 100% è il valore del cursore stesso, sotto Silenzio modula verso il basso
route-slot = Slot
    .description = Quale dei sedici slot di segnale dello shader viene riempito da questa route
route-slot-quiet-description = Cosa segna lo slot nel silenzio
route-slot-loud-description = Cosa segna a pieno segnale; sotto Silenzio lo slot va al contrario
route-slot-signal-description = Quale segnale condiviso segue questa route
route-slot-signal-gone = Il segnale di questa route non c'è più; lo slot resta a zero finché non ne scegli un altro.
route-add = Aggiungi route
route-unrouted = Senza route
route-pick-slot = Scegli uno slot
route-pick-signal = Scegli un segnale
route-no-signal = nessun segnale
route-no-signals-yet = Non ci sono ancora segnali da seguire. Creane uno e comparirà qui; fino ad allora lo slot resta a zero.
route-open-signals = Apri i segnali
route-create-signal = Crea nuovo segnale

## Panel settings window
panel-settings = Impostazioni pannello
panel-settings-window-title = rox - Impostazioni di { $panel }
panel-save-as-preset = Salva come preimpostazione
panel-save-preset-window-title = rox - Salva { $panel } come preimpostazione
panel-rename = Rinomina
panel-rename-name = Nome
panel-rename-note = Mostrato sulla scheda del pannello e sopra di esso in un gruppo con Mostra titoli attivo. Vuoto torna al nome integrato
panel-rename-hint-after = per rinominare
panel-rename-window-title = rox - Rinomina { $panel }
shader-confirm-hash = Hash { $hash }
shader-confirm-arrived = Questo shader è arrivato dentro un layout o uno spazio di lavoro. Non parte finché non l'hai letto e approvato su questo computer.
signal-routes-none = Niente instradato: ogni slot legge zero finché una rotta non gli porta un segnale. Uno shader può dare un nome ai suoi slot con commenti `// @slot 0: bass` e i nomi compaiono qui.
signal-routes-full = Tutti e sedici gli slot sono instradati. Puntane uno altrove o eliminalo per aggiungerne un altro.
panel-was-closed = Il pannello è stato chiuso
panel-frame-rate = { $fps } fps
panel-max-fps = Fotogrammi massimi
    .description = I fotogrammi al secondo che al massimo disegna questo visual. Se il limite dell'applicazione è più basso, vale quello
pace-note-app = Tenuto a { $fps } fps da Fotogrammi massimi in Impostazioni > Aspetto > Visual.
pace-note-background = Scende a { $fps } fps finché rox è in background.
pace-note-scale = Disegnato sotto la risoluzione { $scale }x di questo schermo. Alta densità (HiDPI) in Impostazioni > Aspetto > Visual lo disegna a piena risoluzione.
pace-held-panel = tenuto a { $fps } da questo pannello
pace-held-app = tenuto a { $fps } dall'applicazione
pace-held-background = tenuto a { $fps } in background
menubar-lowered-tip = I visual sono a { $fps } fps finché rox è in background
settings-appearance-section-visuals = Visual
settings-visuals-max-fps = Fotogrammi massimi
    .description = I fotogrammi al secondo che al massimo disegnano Milkdrop, i renderer, gli shader e i visualizzatori integrati. Spento segue lo schermo. Il limite proprio di un visual può stare sotto, mai sopra
settings-visuals-background = Abbassa in background
    .description = I visual scendono a questa frequenza finché nessuna finestra di rox è attiva. Un pannello staccato o la finestra delle impostazioni in primo piano conta come rox
settings-visuals-high-dpi = Alta densità (HiDPI)
    .description = Milkdrop e i renderer disegnano alla piena risoluzione dello schermo. Spento, uno schermo oltre 1x riceve un pixel per pixel logico, ingrandito per riempire, con la scala di rendering in più. Gli shader disegnano sempre a piena risoluzione
settings-visuals-now-free = I visual disegnano alla frequenza dello schermo.
settings-visuals-now-max = I visual disegnano al massimo a { $fps } fps.
settings-visuals-now-background = Finché rox è in background, i visual disegnano al massimo a { $fps } fps.
settings-visuals-now-dense = Questo schermo è a { $scale }x. Milkdrop e i renderer disegnano a 1x e ingrandiscono.
settings-visuals-now-full = Questo schermo è a { $scale }x. Milkdrop e i renderer disegnano alla sua piena risoluzione.
panel-reset = Reimposta
panel-inverse = Inverti
panel-apply-song-theme = Applica i colori del brano
panel-page-appearance = Aspetto
panel-page-behavior = Comportamento
panel-page-shader = Shader
panel-section-placement = Posizionamento
panel-section-size = Dimensione
panel-section-opacity = Opacità
panel-section-frame = Cornice
panel-section-colors = Colori
panel-colors-overrides-note = Le sostituzioni ricolorano solo questo pannello e restano ferme con i colori del brano; un collegamento segue invece un altro colore dell'app e cambia con il tema. Ripristina un campione per tornare a seguire la tavolozza dell'app
panel-section-font = Carattere
panel-section-slider = Cursore
panel-section-shader = Shader
panel-section-signals = Segnali
panel-section-slots = Slot
panel-awaiting-approval = In attesa di approvazione
panel-size-off = Spento
panel-locked = Bloccato
    .description = Fissa il pannello al suo posto; non si può più trascinare né riordinare nel dock
panel-drag-anchor = Ancora di trascinamento
    .description = Un trascinamento ovunque sul pannello sposta la finestra, mentre i clic semplici arrivano comunque ai suoi controlli; per layout senza decorazioni
panel-slot-controls = Controlli degli slot
    .description = Mostra i pulsanti d'angolo per scambiare e rimuovere i pannelli ospitati qui. Nascosti, il layout si modifica comunque dall'albero nella pagina Layout nelle impostazioni
panel-min-width = Larghezza minima
    .description = Dove un ridimensionamento smette di stringere il pannello. Vale alla lettera, anche sotto il minimo del pannello stesso, così una striscia compatta può scendere più stretta che di serie; vuoto lascia il minimo com'è
panel-max-width = Larghezza massima
    .description = Limita la larghezza del pannello perché non si allunghi quando la finestra si allarga
panel-min-height = Altezza minima
    .description = Dove un ridimensionamento smette di schiacciare il pannello. Vale alla lettera, anche sotto il minimo del pannello stesso, così una striscia compatta può scendere più stretta che di serie; vuoto lascia il minimo com'è
panel-max-height = Altezza massima
    .description = Limita l'altezza del pannello perché non si allunghi quando la finestra si alza
panel-section-send = Invio
panel-send = Invia a { $system }
panel-send-description = Mostra questo pannello con sfondo trasparente in un altro programma su questo computer, come OBS. Continua a inviare anche con rox ridotto a icona, coperto o dietro un'altra scheda. L'interruttore lo ricorda solo questo computer, quindi uno spazio di lavoro condiviso non invia mai
panel-send-starting = Avvio
panel-send-live = Invio come «{ $name }» tramite { $system }
panel-send-renamed = Invio come «{ $name }»: un altro programma invia già come «{ $wanted }»
panel-send-name = Nome del mittente
panel-send-name-description = Il nome con cui gli altri programmi lo elencano in { $system }
panel-send-width = Larghezza
panel-send-size-description = La dimensione dell'immagine in pixel. Parte dalla dimensione che il pannello ha in rox
panel-send-height = Altezza
panel-send-scale = Scala
panel-send-scale-description = Da 100 a 400 percento. Il testo e tutto ciò che ne dipende crescono nella stessa immagine, così un testo inviato a 1920 per 1080 non è minuscolo
panel-send-too-large = Fermato: { $width } per { $height } pixel supera il limite di { $max } per lato
panel-send-name-taken = Fermato: altri programmi hanno preso questo nome e i 99 successivi
panel-send-device-lost = Fermato: il dispositivo grafico è andato perso. Spegni e riaccendi l'invio per riavviarlo
panel-send-no-texture = Fermato: rox non è riuscito a creare l'immagine da inviare
panel-send-failed = Fermato: { $error }
panel-own-opacity = Opacità di superficie propria
    .description = Dai a questo pannello un'opacità sua sullo sfondo invece di quella dell'app
panel-surface-opacity = Opacità di superficie
panel-edge-fade = Sfuma i bordi di scorrimento
    .description = Sfuma il bordo di un elenco o di una griglia dove c'è altro da scorrere
panel-edge-fade-size = Lunghezza della sfumatura
    .description = Quanto la sfumatura si estende dal bordo. In un elenco corto, al massimo circa un terzo della sua altezza
panel-edge-fade-style = Stile della sfumatura
    .description = Sovrapposizione dipinge il colore del pannello sul bordo. Elementi attenua ogni riga e riquadro singolarmente, lasciando libero lo sfondo di un pannello traslucido. Automatico usa Elementi su un pannello traslucido
panel-edge-fade-style-auto = Automatico
panel-edge-fade-style-overlay = Sovrapposizione
panel-edge-fade-style-items = Elementi
panel-text-shadow = Ombra del testo
    .description = Mette un'ombra morbida sotto il testo di questo pannello, così si legge su uno sfondo movimentato
panel-shadow-strength = Intensità dell'ombra
    .description = Quanto è scura l'ombra: bassa per un velo leggero, alta per tenere leggibile il testo chiaro su un'immagine chiara
panel-shadow-color = Colore dell'ombra
    .description = Il colore dell'ombra: lo sfondo del pannello, il nero o uno a scelta
panel-shadow-background = Sfondo
panel-shadow-black = Nero
panel-shadow-custom-color = Colore personalizzato
    .description = Il colore dell'ombra quando il colore dell'ombra è Personalizzato
panel-margin = Margine
    .description = Tira il pannello dentro dalla sua cella, con lo sfondo che traspare nello spazio
panel-padding = Spaziatura interna
    .description = Spazio dentro il bordo del pannello, tenuto nel suo stesso sfondo
panel-rounding = Arrotondamento
    .description = Arrotonda gli angoli del pannello verso lo sfondo
panel-border = Bordo
    .description = Una linea attorno al bordo del pannello, nel colore del ruolo Bordo; un lato a zero non ne disegna
panel-font = Carattere
    .description = Il carattere del pannello; il predefinito segue quello dell'app
panel-font-size = Dimensione carattere
    .description = La dimensione del testo del pannello rispetto al carattere dell'app; le righe si scalano con essa
panel-letter-case = Maiuscole
    .description = Mostra il testo del pannello in maiuscolo, tranne quello digitato; il predefinito segue il gruppo che lo contiene
panel-letter-case-default = Predefinito
panel-letter-case-as-written = Come scritto
panel-letter-case-upper = Tutto maiuscolo
panel-slider-rounding = Arrotondamento del cursore
    .description = Arrotonda traccia e manopola dei cursori di questo pannello; reimposta segue l'area di lavoro
panel-slider-knob = Manopola del cursore
    .description = La maniglia dei cursori di questo pannello; reimposta segue l'area di lavoro
panel-surface-shader = Shader di superficie
    .description = Fa girare uno shader WGSL sul corpo di questo pannello, sotto lo shader di schermo dell'app
panel-run-when-idle = Continua da fermo
    .description = Continua a disegnare fotogrammi mentre l'audio è muto. Spento, lo shader si congela sull'ultimo fotogramma e il pannello non costa nulla
panel-shader-is-scene = Questo shader è una scena, quindi copre il corpo del pannello invece di disegnarci sopra. Viene da un bundle o da una configurazione più vecchia; la lista qui sopra offre solo shader che lasciano leggibile il pannello.

## Shader picker and saving
shader-source = Sorgente
shader-pick-none = Nessuno
shader-reload = Ricarica
shader-no-pipeline-title = Gli shader non funzionano su questa build
shader-run-when-idle-description = Continua a disegnare mentre l'audio è in silenzio. Spento, lo shader si ferma sull'ultimo fotogramma e non usa tempo di GPU
library-busy-loading = Caricamento della libreria
library-busy-scanning = Scansione
library-busy-removing = Rimozione
library-busy-refreshing = Aggiornamento
library-busy-syncing = Sincronizzazione
library-busy-stopping = Arresto
library-busy-clearing-vectors = Cancellazione dei vettori
library-busy-clearing-tempos = Cancellazione dei tempi
library-busy-clearing-listens = Cancellazione degli ascolti
library-busy-scanning-progress = Scansione { $done }/{ $total }
shader-no-pipeline-note = Il backend grafico di questa build non ha una pipeline per gli shader, quindi gli shader non possono girare.
shader-unapproved-post = Questo shader è arrivato con uno spazio di lavoro e non è stato approvato su questo computer
shader-edit-as-file = Modifica come file
shader-make-private-copy = Crea copia privata
shader-save-replace = Sostituisci
shader-save-to-workspace = Salva nello spazio di lavoro
shader-save-replaces = Sostituisce lo shader che questo spazio di lavoro chiama già { $name }. Ogni pannello che usa quel nome cambia con lui
shader-save-adds = Lo aggiunge agli shader di questo spazio di lavoro sotto { $name }. Qualsiasi pannello può usarlo, e modificarlo li aggiorna tutti
shader-group-examples = Esempi
shader-group-this-workspace = Questo spazio di lavoro
shader-group-scenes = Scene
shader-group-workspace-scenes = Scene dello spazio di lavoro
shader-group-overlays = Overlay
shader-group-workspace-overlays = Overlay dello spazio di lavoro

## Saving a panel preset
preset-save = Salva preimpostazione
preset-save-name = Nome preimpostazione
preset-save-replaces = Sostituisce la preimpostazione che questo spazio di lavoro chiama già { $name }
preset-save-hint-after = per salvare
preset-back-from = Recuperala da
preset-back-add-panel = Aggiungi pannello
preset-back-then = poi
preset-back-presets = Preimpostazioni
preset-back-tail = in qualsiasi menu del pannello. Le preimpostazioni valgono solo per questo spazio di lavoro; un altro spazio di lavoro non le avrà.
preset-back-tail-global = in qualsiasi menu del pannello. Le preimpostazioni globali compaiono in ogni spazio di lavoro.
preset-group-builtin = Incluse
preset-group-global = Globali
preset-group-workspace = Questo spazio di lavoro
preset-group-other = Da { $workspace }
preset-none-for-kind = Ancora nessuna preimpostazione per questo pannello
preset-reset = Annulla le modifiche
preset-save-scope = Salva in
    .description = Le preimpostazioni globali compaiono in ogni spazio di lavoro e portano con sé i loro shader
preset-scope-workspace = Questo spazio di lavoro
preset-scope-global = Globale
preset-save-replaces-global = Sostituisce la preimpostazione globale che si chiama già { $name }

## Keyboard hints
hint-press = Premi
hint-key-enter = Invio
hint-to-save = per salvare
hint-to-apply = per applicare
hint-to-convert = per convertire
hint-to-repair = per riparare

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Salva
dialog-apply = Applica
dialog-scan = Scansiona
dialog-rescan = Riscansiona

# Asked when a window with unsaved changes closes.
unsaved-title = Modifiche non salvate
unsaved-body = Se chiudi ora questa finestra, le modifiche che hai fatto andranno perse.
unsaved-discard = Scarta

## Settings: language
settings-language = Lingua
    .description = La lingua dell'interfaccia; Sistema cerca una corrispondenza nell'elenco del sistema operativo e ricade sull'inglese quando non ne trova
    .keywords = lingua traduzione localizzazione importare importa ftl
settings-language-system = (Lingua di sistema)
settings-language-search = Cerca una lingua
settings-language-imported = { $name } (importato)
settings-language-missing = { $language } (non disponibile)
settings-language-import = Importa una lingua...
settings-language-get = Ottieni lingue
settings-language-imported-title = Lingue importate
settings-language-count = { $done } testi tradotti su { $total }
settings-language-added = { $name } aggiunto
settings-language-added-part = { $done } testi su { $total } sono tradotti. Gli altri sono in inglese.
settings-language-left-out = { $count ->
    [one] { $count } testo del file non si può usare.
   *[other] { $count } testi del file non si possono usare.
}
settings-language-left-out-first = Riga { $line }, { $key }: { $reason }
settings-language-skipped = Impossibile caricare { $file }
settings-language-remove-body = La copia tenuta da rox viene eliminata. Il file importato resta dov'è.
settings-language-remove-failed = Impossibile rimuovere { $file }: { $reason }
settings-language-too-large = Il file supera { $mib } MB
settings-language-not-text = Il file non è testo UTF-8
settings-language-character = La riga { $line } contiene un carattere che non si può mostrare
settings-language-syntax = Impossibile leggere la riga { $line }: { $reason }
settings-language-deep = La riga { $line } ha troppe parti una dentro l'altra
settings-language-no-code = Il file non dice in che lingua è. Aggiungi un messaggio language-code, oppure dagli come nome il codice della lingua, per esempio sv.ftl.
settings-language-bad-code = "{ $code }" non è un codice di lingua. Dovrebbe essere come sv o pt-BR.
settings-language-nothing = Il file non contiene nessuno dei testi che rox usa
settings-language-why-variable = rox non ha un valore per { $name } in questo testo
settings-language-why-reference = rimanda a { $name }, che nel file non c'è
settings-language-why-loop = rimanda a se stesso
settings-language-why-long = è troppo lungo
settings-language-why-function = usa la funzione { $name }, e rox non ne ha
settings-language-why-character = contiene un carattere che non si può mostrare
settings-language-why-number = contiene un numero troppo lungo
settings-language-why-twice = compare due volte nel file
picker-no-matches = Nessun risultato
command-palette-recent = Recenti
command-palette-unavailable = Non disponibile ora
command-palette-change-shortcut = Cambia scorciatoia
command-palette-hint = Invio per eseguire, clic destro per cambiare la scorciatoia
command-palette-hint-step = Invio per scegliere, Backspace per tornare indietro
picker-icon-none = Nessuna
picker-icon-search = Cerca icone
picker-font-default = Predefinito
picker-font-search = Cerca caratteri
settings-search-no-matches = Nessun risultato per "{ $text }"
settings-search-scope = Cerca solo nella pagina aperta

## Embed dialog
bookmark-new-title = Nuovo segnalibro
bookmark-edit-title = Modifica segnalibro
bookmark-window-title = rox - { $verb }
bookmark-name = Nome
bookmark-name-placeholder = Facoltativo, senza nome viene mostrato l'orario
bookmark-position = A { $time }
bookmark-color = Colore
bookmark-color-accent = Accento del tema
bookmark-color-custom = Personalizzato...
bookmark-color-red = Rosso
bookmark-color-orange = Arancione
bookmark-color-yellow = Giallo
bookmark-color-green = Verde
bookmark-color-teal = Turchese
bookmark-color-blue = Blu
bookmark-color-purple = Viola
bookmark-color-pink = Rosa
bookmark-save = Salva
bookmark-hint-before = Premi
bookmark-hint-key = Invio
bookmark-hint-after = per salvare
bookmark-menu-play = Riproduci da qui
bookmark-menu-rename = Rinomina...
bookmark-menu-color = Colore
bookmark-menu-move = Sposta alla posizione attuale
bookmark-menu-remove = Rimuovi
bookmark-menu-remove-many = Rimuovi { $count } segnalibri
bookmarks-remove-title = { $count ->
    [one] Rimuovere 1 segnalibro?
   *[other] Rimuovere { $count } segnalibri?
}
bookmarks-remove-body = { $count ->
    [one] Il segnalibro sparisce e il suo brano resta nella libreria.
   *[other] I segnalibri spariscono e i loro brani restano nella libreria.
}
bookmarks-title = Segnalibri
bookmarks-empty = Nessun segnalibro ancora. Premi M mentre suona una traccia per metterne uno, o Maiusc+M per dargli un nome.
cue-menu-insert = Inserisci punto qui
cue-menu-bookmark = Aggiungi segnalibro qui
cue-menu-remove = Rimuovi punto
position-bound-streaming = Non disponibile durante lo streaming
bake-window-title = rox - Incorpora i metadati salvati
bake-title = Incorpora i metadati salvati
bake-intro = Scrive ciò che rox ha già nei file stessi, così anche un altro lettore lo legge. Niente viene ricalcolato.
bake-formats = Solo MP3, FLAC, Opus, WavPack, Monkey's Audio e Musepack; gli altri formati e le tracce CUE vengono saltati
bake-source-lyrics = Testi
bake-source-gain = ReplayGain
bake-source-acoustic = Descrizioni acustiche
bake-source-tempo = Tempo
bake-detail-nothing = niente di salvato da incorporare
bake-detail-only-skipped = niente da scrivere, { $skipped } da saltare
bake-detail-writes = { $count ->
    [one] { $count } file da scrivere
   *[other] { $count } file da scrivere
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } file da scrivere, { $skipped } da saltare
   *[other] { $count } file da scrivere, { $skipped } da saltare
}
bake-error-read = Impossibile leggere la libreria: { $error }
bake-survey-counting = Scansione della libreria
bake-survey-progress = Lettura dei tag, { $done } di { $total }
bake-nothing-to-embed = Niente da incorporare: i file contengono già tutto ciò che rox ha salvato
bake-rewrites = { $count ->
    [one] { $count } file verrà riscritto
   *[other] { $count } file verranno riscritti
}
bake-hint-before = Premi
bake-hint-key = Invio
bake-hint-after = per incorporare
bake-embed = Incorpora
bake-cancel = Annulla
bake-summary-files = { $count ->
    [one] 1 file
   *[other] { $count } file
}
bake-summary-updated = Aggiornamento di { $files }
bake-summary-stopped = Fermato dopo l'aggiornamento di { $files }
bake-summary-skipped = { $count ->
    [one] , { $count } saltato
   *[other] , { $count } saltati
}
bake-summary-failed = { $count ->
    [one] , { $count } fallito
   *[other] , { $count } falliti
}

## Arrange editors and header pieces
arrange-chip-tip = Clic destro per configurare
arrange-shown = Mostrati
arrange-hidden = Nascosti
tile-face-mosaic = Mosaico di copertine
tile-face-tinted = Mosaico tinto
tile-face-gradient = Scheda sfumata
tile-face-color = Scheda a tinta unita
head-piece-artist = Artista
head-piece-album = Album
head-piece-year = Anno
head-piece-original-year = Anno originale
head-piece-genre = Genere
head-piece-quality = Qualità
head-piece-tracks = Tracce
head-piece-time = Durata
head-piece-spacer = Spaziatore
head-piece-divider = Divisore
piece-action = Azione
piece-action-on = Si esegue con
piece-click = Clic
piece-click-tip = Clic: { $action }
piece-double-click = Doppio clic
piece-double-click-tip = Doppio clic: { $action }
piece-middle-click = Clic centrale
piece-middle-click-tip = Clic centrale: { $action }
piece-length-stretch = Esteso
piece-length-small = Piccolo
piece-length-medium = Medio
piece-length-large = Grande
piece-length-bar = Barra
head-piece-art = Copertina
head-unknown = Sconosciuto
status-item-count = Conteggio
status-item-time = Durata
status-item-albums = Album
status-item-artists = Artisti
status-item-plays = Ascolti
volume-item-icon = Icona
volume-item-slider = Cursore
volume-item-percent = Percentuale

## Filter chips and search menus
filter-field-artist = Artista
filter-field-album-artist = Artista dell'album
filter-field-album = Album
filter-field-genre = Genere
filter-field-source = Sorgente
filter-field-year = Anno
filter-field-folder = Cartella
filter-field-comment = Commento
filter-unknown = Sconosciuto
filter-clear = Pulisci
query-show-search-box = Mostra il campo di ricerca
query-own-query = Ricerca propria
query-shared-query = Ricerca condivisa
headers-off = Nascoste
headers-compact = Compatte
headers-expanded = Espanse

## Panel context menu
panel-dock-back = Riaggancia
panel-pop-out = Stacca
panel-close = Chiudi
panel-reopen-nearby = { $panel } è tornato, il più vicino possibile al suo vecchio posto
panel-reopen-home = Il vecchio posto di { $panel } non c'è più, quindi è tornato nel layout principale
panel-duplicate = Duplica
panel-reveal-in-browser = Mostra nel gestore file
panel-move-to-trash = Sposta nel cestino...
panel-play-next = Riproduci dopo
panel-add-to-queue = Aggiungi alla coda
panel-add-to-playlist = Aggiungi alla playlist
panel-filter-album = Filtra per album
panel-filter-artist = Filtra per artista
panel-show-album = Mostra l'album
panel-show-artist = Mostra l'artista
panel-show-genre = Mostra il genere
panel-remove-bookmarks = { $count ->
    [one] Rimuovi segnalibro
   *[other] Rimuovi { $count } segnalibri
}
panel-favourite-add = Aggiungi ai preferiti
panel-favourite-remove = Rimuovi dai preferiti
panel-copy = Copia
panel-copy-title = Copia titolo
panel-copy-artist = Copia artista
panel-copy-album = Copia album
panel-copy-artist-album = Copia artista e album
panel-copy-artist-title = Copia artista e titolo
panel-copy-filename = Copia nome file
panel-copy-path = Copia percorso
panel-copy-link = Copia link
panel-open-in-browser = Apri nel browser
panel-link-missing = Non ha una pagina web
panel-link-failed = Impossibile ottenere il link
plugin-action-run = Esegui
plugin-action-options-waiting = Richiesta al plugin
plugin-action-options-none = Niente da scegliere
plugin-action-done = { $action } completato
plugin-action-failed = { $action } non riuscito
plugin-action-stopped = { $action } interrotto
plugin-action-show-in-folder = Mostra nella cartella
plugin-action-open-link = Apri link
plugin-action-by-client = { $action }, eseguito da un client MCP
shader-pick-missing = { $name } (mancante)
shader-pick-custom = Personalizzato

## Shipped shader examples
shader-blurb-plasma = Colore alla deriva ricavato dai soli uniform, quindi costa un semplice quad.
shader-blurb-trails = Spalma il proprio ultimo fotogramma, quindi gira nel passaggio a schermo.
shader-blurb-sheen = Una vignettatura e un bagliore che si sposta, overlay trasparente per un pannello che già disegna.
shader-blurb-shadow = Un'ombra portata che testo e controlli del pannello proiettano, letta dalla cattura della maschera.
shader-blurb-cover = La copertina del brano in riproduzione, in letterbox su una velatura del suo stesso colore.
shader-blurb-badge = La copertina come piccola scheda parcheggiata in un angolo, con uno slot per spostarla.
shader-blurb-lamp = Una luce che segue il cursore e risponde ai clic, overlay trasparente.
shader-blurb-cube = Un cubo a fil di ferro che ruzzola in finto 3D, disegnato come luce additiva.
shader-blurb-bloom = Sfere alla deriva sfumate da un secondo passaggio a metà dimensione, la catena in miniatura.
shader-blurb-tube = Ripropone il pannello sottostante attraverso uno schermo CRT curvo, scanline comprese.

## Go-to modal

goto-placeholder = 1:23, 83 o 1:02:03
goto-nothing-playing = Non sta suonando niente
goto-target = Vai a { $time }
goto-unreadable = Non è un tempo
goto-hint-before = Premi
goto-hint-key = Invio
goto-hint-after = per andare

## Transport strip pieces
seek-item-elapsed = Trascorso
seek-item-strip = Barra
seek-item-ending = Fine
seek-item-duration = Durata
info-item-track-no = N. traccia
info-item-title = Titolo
info-item-duration = Durata
info-item-next = Successivo
info-item-queued = In coda
info-item-artist-scrobbles = Scrobble dell'artista
info-item-track-scrobbles = Scrobble del brano
info-item-output = Uscita
info-item-favourite = Preferito
info-item-rating = Valutazione
playback-item-previous = Precedente
playback-item-seek-back = Indietro
playback-item-play = Riproduci
playback-item-seek-forward = Avanti
playback-item-next = Successivo
playback-item-stop = Ferma
playback-item-volume = Volume
playback-item-loop = Ripeti
playback-item-shuffle = Casuale
playback-item-continue = Continua
playback-item-crossfade = Dissolvenza incrociata
playback-item-speed = Velocità
playback-item-random = A caso
playback-item-stop-after = Ferma dopo
playback-item-ab-repeat = Ripeti A-B
playback-item-favourite = Preferito
playback-item-rating = Valutazione
playback-sleep-15 = Ferma dopo 15 minuti
playback-sleep-30 = Ferma dopo 30 minuti
playback-sleep-60 = Ferma dopo un'ora
playback-sleep-90 = Ferma dopo 90 minuti
playback-sleep-off = Nessun timer
playback-sleep-off-remaining = Annulla il timer ({ $minutes } min rimasti)
playback-sleep-tip = Timer di spegnimento
playback-sleep-tip-remaining = Timer, { $minutes } min rimasti
menubar-button-tasks = Pulsante attività
menubar-button-sleep = Pulsante timer
menubar-button-rescan = Pulsante di nuova scansione
menubar-rescan-tip = Riscansiona le cartelle della libreria
menubar-stop-scan-tip = Ferma la scansione
menubar-design-mode-tip = Modalità progettazione: aggiungi, disponi e rimuovi pannelli

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = { $count } indicizzate
library-status-unchanged = { $count } invariate
library-status-untagged = { $count } senza tag
library-status-removed = { $count } rimosse
library-status-unreachable = { $count ->
    [one] { $count } cartella irraggiungibile
   *[other] { $count } cartelle irraggiungibili
}
library-status-stopped-early = fermato in anticipo
library-status-updated = { $count } aggiornate
library-status-renamed = { $count } rinominate
library-status-cleared-vectors = Vettori cancellati: { $count }
library-status-cleared-tempos = Tempi misurati cancellati: { $count }
library-status-cleared-listens = Ascolti cancellati: { $count }
library-error-open = Impossibile aprire il database della libreria: { $reason }
library-locked-waiting = Un altro programma sta usando il database della libreria. In attesa che finisca...
library-locked-gave-up = Un altro programma ha tenuto occupato il database della libreria. Riavvia rox quando è libero.
library-error-set-aside = Impossibile mettere da parte il database della libreria: { $reason }
library-damaged-title = Il database della libreria non si può leggere
library-damaged-body = rox non riesce a leggere il database della libreria. Mettere da parte il file, conservandolo, e ricostruire la libreria dalle tue cartelle musicali? Tag e valutazioni salvati nei tuoi file tornano. Conteggi di ascolto, cronologia, playlist, segnalibri e analisi salvati solo nel database no.
library-damaged-yes = Metti da parte e ricostruisci
library-error-genre-merge = Impossibile unire "{ $source }" in "{ $target }": { $reason }
library-error-genre-unmerge = Impossibile annullare l'unione in "{ $target }": { $reason }
library-error-clear-vectors = Impossibile cancellare i vettori: { $reason }
library-error-clear-tempos = Impossibile cancellare i tempi misurati: { $reason }
library-error-clear-listens = Impossibile cancellare la cronologia di ascolto: { $reason }
library-error-link = Impossibile collegare i brani: { $reason }
library-error-unlink = Impossibile scollegare i brani: { $reason }
library-error-apart = Impossibile aggiornare i duplicati: { $reason }
library-error-original = Impossibile cambiare la registrazione originale: { $reason }
library-error-record-edit = I tag sono stati salvati, ma la libreria non è riuscita a registrarli: { $reason }
library-error-record-rename = I file sono stati rinominati, ma la libreria non è riuscita a registrare i nuovi nomi: { $reason }
library-error-rate = Impossibile salvare la valutazione nella libreria: { $reason }
library-error-load = Impossibile leggere la libreria: { $reason }
library-error-favourite = { $count ->
    [one] Impossibile salvare il preferito: { $reason }
   *[other] Impossibile salvare i preferiti: { $reason }
}
library-error-bookmark-save = Impossibile salvare il segnalibro: { $reason }
library-error-bookmark-remove = { $count ->
    [one] Impossibile rimuovere il segnalibro: { $reason }
   *[other] Impossibile rimuovere i segnalibri: { $reason }
}
library-error-playlist-create = Impossibile creare "{ $name }": { $reason }
library-error-playlist-rename = Impossibile rinominare la playlist in "{ $name }": { $reason }
library-error-playlist-rules = Impossibile salvare le regole della playlist: { $reason }
library-error-playlist-delete = Impossibile eliminare la playlist: { $reason }
library-error-playlist-add = { $count ->
    [one] Impossibile aggiungere 1 brano a "{ $name }": { $reason }
   *[other] Impossibile aggiungere { $count } brani a "{ $name }": { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] Impossibile aggiungere 1 brano alla playlist: { $reason }
   *[other] Impossibile aggiungere { $count } brani alla playlist: { $reason }
}
library-error-playlist-place = I brani sono stati aggiunti a "{ $name }", ma non dove sono stati rilasciati: { $reason }
library-error-playlist-place-unnamed = I brani sono stati aggiunti, ma non dove sono stati rilasciati: { $reason }
library-error-playlist-move = Impossibile spostare i brani nella playlist: { $reason }
library-error-playlist-remove = { $count ->
    [one] Impossibile togliere il brano dalla playlist: { $reason }
   *[other] Impossibile togliere { $count } brani dalla playlist: { $reason }
}
library-error-playlist-import = Impossibile importare "{ $name }": { $reason }
library-error-playlist-undo = Impossibile annullare la modifica alla playlist: { $reason }
library-error-playlist-redo = Impossibile ripetere la modifica alla playlist: { $reason }
library-error-playlist-folder-create = Impossibile creare la cartella "{ $name }": { $reason }
library-error-playlist-folder-rename = Impossibile rinominare la cartella in "{ $name }": { $reason }
library-error-playlist-folder-delete = Impossibile eliminare la cartella: { $reason }
library-error-playlist-folder-file = Impossibile spostare nella cartella: { $reason }
library-error-station-save = { $count ->
    [one] Impossibile salvare la stazione: { $reason }
   *[other] Impossibile salvare { $count } stazioni: { $reason }
}
library-error-station-remove = { $count ->
    [one] Impossibile rimuovere la stazione: { $reason }
   *[other] Impossibile rimuovere { $count } stazioni: { $reason }
}
library-reason-disk-full = il disco è pieno
library-reason-read-only = non si può scrivere nella cartella della libreria
library-reason-damaged = il file della libreria è danneggiato
library-reason-busy = la libreria era occupata
library-error-repeated = { $line } ({ $count ->
    [one] { $count } volta
   *[other] { $count } volte
})
player-error-device-lost = uscita audio: dispositivo perso
player-error-output = uscita audio: { $reason }
player-error-output-stuck = L'uscita audio non ha risposto per { $secs } s. Controlla il dispositivo audio, poi riavvia la riproduzione.
sources-error-no-server = nessun server configurato
sources-error-sync-running = una sincronizzazione è già in corso
lastfm-auth-needs-key = inserisci prima una chiave API e un segreto
plugin-radio-empty = la radio è tornata vuota
job-nothing-to-measure = non resta nulla da misurare
job-nothing-decodable = nulla di decodificabile
job-nothing-to-romanize = non resta nulla da romanizzare
discord-unknown-track = Traccia sconosciuta
discord-unknown-artist = Artista sconosciuto
discord-button-lastfm = Vedi su Last.fm
discord-button-youtube = Cerca su YouTube
settings-library-acoustic-extractor-installed = Quello integrato non richiede download e descrive timbro e ritmo. { $model } sente di più ed è il modello offerto dalla pagina Modelli ML. Cambiando, la libreria viene descritta di nuovo con quello nuovo
settings-library-acoustic-extractor-none = Quello integrato non richiede download e descrive timbro e ritmo. Nessun modello è installato, quindi non c'è ancora nulla a cui passare: scarica { $model }, o scegli un tuo file di pesi, nella pagina Modelli ML
settings-library-watch-over-limit = Spento: questa libreria copre { $dirs } cartelle e ognuna richiede una sorveglianza file di Linux, più delle { $limit } che l'app prende dal budget condiviso del sistema. Riscansiona a mano per portare dentro le modifiche
settings-storage-vectors-known = { $model }, { $dim } valori per traccia. Cancellare restituisce lo spazio, e riavere le descrizioni vuol dire un intero passaggio sulla libreria
settings-storage-vectors-orphaned = { $dim } valori per traccia, da un modello che rox non scrive. Cancellarli non fa perdere nulla.
settings-mlmodels-custom-description = { $path }. { $dim } valori per traccia, salvati sotto { $id }, così i suoi vettori non si mescolano mai con quelli del catalogo

## Custom button states

button-state-playback = Riproduzione
button-state-playback-playing = In riproduzione
button-state-playback-paused = In pausa
button-state-repeat = Ripeti
button-state-repeat-off = Spento
button-state-repeat-all = Coda
button-state-repeat-one = Traccia
button-state-shuffle = Ordine casuale
button-state-shuffle-random = Casuale
button-state-shuffle-similar = Simili
button-state-shuffle-albums = Album
button-state-keep-groupings = Tieni insieme i raggruppamenti
button-state-keep-groupings-off = Spento
button-state-keep-groupings-on = Acceso
button-state-shuffling = Casuale
button-state-shuffling-on = Acceso
button-state-shuffling-off = Spento
button-state-mute = Silenzia
button-state-mute-muted = Silenziato
button-state-mute-unmuted = Con audio
button-state-stop-after = Ferma dopo la traccia
button-state-stop-after-armed = Armato
button-state-stop-after-off = Spento
button-state-ab-repeat = Ripeti A-B
button-state-ab-repeat-off = Nessun segno
button-state-ab-repeat-a-set = A segnato
button-state-ab-repeat-looping = In ripetizione
button-state-continuation = Continua a suonare
button-state-continuation-off = Spento
button-state-continuation-continue = Avanti lungo la lista
button-state-continuation-weighted = Prima le mai ascoltate
button-state-stop = Ferma
button-state-stop-active = Qualcosa di caricato
button-state-stop-idle = Niente di caricato
button-state-crossfade = Dissolvenza incrociata
button-state-crossfade-off = Spento
button-state-crossfade-on = Acceso
button-state-crossfade-albums = Dissolvenza dentro gli album
button-state-crossfade-albums-off = Spento
button-state-crossfade-albums-on = Acceso
button-state-speed = Velocità
button-state-speed-normal = Normale
button-state-speed-changed = Modificata
button-state-speed-at = Velocità scelta
button-state-speed-at-inactive = Spenta
button-state-speed-at-active = Accesa
button-state-keep-pitch = Mantieni l'intonazione
button-state-keep-pitch-off = Spento
button-state-keep-pitch-on = Acceso
button-state-pitch = Intonazione
button-state-pitch-normal = Normale
button-state-pitch-changed = Spostata
button-state-sleep = Timer di spegnimento
button-state-sleep-armed = Armato
button-state-sleep-off = Spento
button-state-eq = Equalizzatore
button-state-eq-on = Acceso
button-state-eq-off = Spento
button-state-exclusive-output = Uscita esclusiva
button-state-exclusive-output-on = Acceso
button-state-exclusive-output-off = Spento
button-state-replaygain = ReplayGain
button-state-replaygain-off = Spento
button-state-replaygain-track = Traccia
button-state-replaygain-album = Album

button-state-theme = Tema
button-state-theme-dark = Scuro
button-state-theme-light = Chiaro
button-state-design-mode = Modalità progettazione
button-state-design-mode-on = Acceso
button-state-design-mode-off = Spento
button-state-resize-lock = Blocco del ridimensionamento
button-state-resize-lock-locked = Bloccato
button-state-resize-lock-unlocked = Sbloccato
button-state-menubar = Barra dei menu
button-state-menubar-shown = Visibile
button-state-menubar-hidden = Nascosta
button-state-decorations = Decorazioni di sistema
button-state-decorations-on = Acceso
button-state-decorations-off = Spento
button-state-art-theming = Colori del brano
button-state-art-theming-on = Acceso
button-state-art-theming-off = Spento
button-state-quit-to-tray = Resta nell'area di notifica
button-state-quit-to-tray-on = Acceso
button-state-quit-to-tray-off = Spento
button-state-double-size = Dimensione doppia
button-state-double-size-on = Acceso
button-state-double-size-off = Spento
button-state-seams = Giunzioni dei pannelli
button-state-seams-on = Acceso
button-state-seams-off = Spento
button-state-readings = Letture dei nomi
button-state-readings-on = Acceso
button-state-readings-off = Spento
button-state-scrobbling = Scrobbling
button-state-scrobbling-on = Acceso
button-state-scrobbling-off = Spento
button-state-discord = Presenza su Discord
button-state-discord-on = Acceso
button-state-discord-off = Spento
button-state-broadcast = Trasmissione Icecast
button-state-broadcast-on = Acceso
button-state-broadcast-off = Spento
button-state-capture = Registrazione dei brani
button-state-capture-on = Acceso
button-state-capture-off = Spento
button-state-favourite = Preferito
button-state-favourite-on = Preferito
button-state-favourite-half = Preferito da un solo lato
button-state-favourite-off = Non preferito
button-state-favourite-none = Niente da segnare
button-state-mini = Layout mini
button-state-mini-mini = Mini
button-state-mini-primary = Primario
button-state-layout = Layout
button-state-layout-inactive = Non visibile
button-state-layout-active = Visibile
button-state-layout-missing = Mancante
button-state-view = Vista/scheda
button-state-view-inactive = Non visibile
button-state-view-active = Visibile
button-state-watch-folders = Sorveglia le cartelle
button-state-watch-folders-on = Acceso
button-state-watch-folders-off = Spento
button-state-post-shader = Shader di overlay
button-state-post-shader-on = Acceso
button-state-post-shader-off = Spento
button-state-backdrop-shader = Shader di sfondo
button-state-backdrop-shader-on = Acceso
button-state-backdrop-shader-off = Spento
button-state-backdrop-all-windows = Sfondo in tutte le finestre
button-state-backdrop-all-windows-on = Acceso
button-state-backdrop-all-windows-off = Spento
button-state-milkdrop-backdrop = Sfondo Milkdrop
button-state-milkdrop-backdrop-on = Acceso
button-state-milkdrop-backdrop-off = Spento
button-state-milkdrop-hard-cuts = Tagli netti di Milkdrop
button-state-milkdrop-hard-cuts-on = Acceso
button-state-milkdrop-hard-cuts-off = Spento
button-state-milkdrop-lock = Blocco del preset Milkdrop
button-state-milkdrop-lock-locked = Bloccato
button-state-milkdrop-lock-unlocked = Sbloccato

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Controlli personalizzati
panel-title-custom-controls = Controlli personalizzati
panel-controls-unconfigured = Non ancora configurato

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Pulsanti
button-editor-section-layout = Layout
    .description = I pulsanti sulla striscia, in ordine. Ognuno parte dal vassoio qui sotto, e trascinarne uno di nuovo giù lo toglie dalla striscia senza eliminarlo.
button-editor-add = Aggiungi pulsante
button-editor-empty = Ancora nessun pulsante. Aggiungine uno e scegli cosa fa.
button-editor-unnamed = Nessun comando
button-editor-action = Comando
    .description = Cosa fa un clic su questo pulsante.
button-editor-action-none = Scegli un comando
button-editor-action-search = Cerca comandi
button-editor-action-empty = Nessun risultato
button-editor-layout = Layout
    .description = Il layout a cui passa un clic. Un clic mentre è visibile torna al layout primario.
button-editor-layout-none = Scegli un layout
button-layout-leave = Esci da { $name }
button-layout-missing = Questo spazio di lavoro non ha un layout chiamato { $name }
button-layout-unset = Nessun layout scelto
controls-show-as = Mostra come
    .description = Una riga di icone o un elenco con un nome e uno stato su ogni riga
controls-show-as-list = Elenco
controls-show-as-row = Riga
controls-slider-speed = Cursore della velocità
controls-slider-pitch = Cursore dell'intonazione
controls-slider-volume = Cursore del volume
button-editor-view = Vista/scheda
    .description = Ciò che mostra un clic. Prima viene una vista della Navigazione con quel nome, poi un pannello in una scheda, un cassetto, un popover o una diapositiva.
button-editor-view-none = Scegli una vista o una scheda
button-editor-jump-view-description = La vista o la scheda da mostrare prima del salto, così la traccia in riproduzione compare lì. Senza, saltano tutte le liste della finestra e non cambia altro.
button-editor-jump-view-none = Mantieni la vista attuale
button-view-missing = Niente in questa finestra si chiama { $name }
button-editor-speed = Velocità
    .description = La velocità di riproduzione dopo un clic.
button-editor-speed-none = Scegli una velocità
button-editor-plugin-action = Azione del plugin
    .description = Quale azione di plugin esegue un clic. Un'azione sul brano vale per il brano in riproduzione
button-editor-plugin-action-none = Scegli un'azione
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = Nessun plugin in esecuzione offre { $name }
plugin-button-needs-track = { $action } richiede un brano del plugin in riproduzione
button-editor-state = Segue
    .description = Lo stato del lettore seguito dall'icona, dal colore e dal tooltip di questo pulsante.
button-editor-state-none = Niente
button-editor-case-always = Sempre
button-editor-preview = Anteprima
button-editor-icon = Icona
button-editor-color = Colore
button-editor-tip = Tooltip
button-editor-tip-placeholder = Cosa dice al passaggio del puntatore

## Dock chrome
dock-empty-tab = Scheda vuota
dock-unnamed = Senza nome
dock-tiles = Tessere
dock-zoom-in = Ingrandisci
dock-zoom-out = Riduci
dock-collapse = Comprimi
dock-expand = Espandi

## Shader picker notes
shader-note-empty = Scegli un esempio per iniziare, o indica a rox un file .wgsl con uno stadio fragment che definisce fs_user(uv)
shader-note-missing = { $name } non è più tra gli shader di questo spazio di lavoro, quindi non si disegna niente. Scegli qualcos'altro qui e questo pannello avrà una sorgente sua.
shader-note-shared = Condiviso in questo spazio di lavoro. Modificarlo aggiorna ogni superficie che lo usa.
shader-note-file = { $path }. I tuoi salvataggi si ricaricano mentre lo shader disegna, e la sorgente è salvata dentro layout e bundle, così funziona anche su una macchina che non ha mai avuto il file.
shader-note-custom = Questa sorgente viaggia dentro il suo layout o bundle senza un file dietro. Modifica come file la riscrive su disco e raccoglie i tuoi salvataggi.

## Panel pages and shared sides
panel-page-layout = Layout
panel-page-view = Vista
panel-page-content = Contenuto
panel-page-source = Sorgente
panel-page-bindings = Collegamenti
panel-page-emitters = Emettitori
panel-page-forces = Forze
panel-page-scene = Scena
side-left = Sinistra
side-right = Destra
genre-face-mosaic = Mosaico
genre-face-tinted = Tinto
genre-face-gradient = Sfumatura
genre-face-color = Colore

## Library panel
panel-title-library = Libreria
library-play = Riproduci
library-play-album = Riproduci l'album
library-play-group = Riproduci il gruppo
library-play-tracks = Riproduci { $count } tracce
library-play-similar = Riproduci brani simili
library-filter-by-album = Filtra per album
library-filter-by-artist = Filtra per artista
library-jump-to-playing = Vai alla traccia in riproduzione
library-menu-display = Visualizzazione
library-collapse-all = Comprimi tutto
library-expand-all = Espandi tutto
library-disc = Disco { $number }
album-page-missing = Non è nella libreria
album-page-no-album = Senza album
album-page-shuffle = Casuale
genre-page-years-all = Mostra tutti gli anni
genre-page-years = dal { $from } al { $to }
genre-page-through-years = Riproduci attraverso gli anni
genre-page-undated = { $count ->
    [one] { $count } traccia non ha un anno
   *[other] { $count } tracce non hanno un anno
}
genre-page-more = Mostra di più
genre-page-fewer = Mostra meno
genre-page-related = Generi correlati
genre-page-empty = Nessuna traccia della libreria ha questo genere.
genre-page-queue-some = Aggiungi { $count } di { $total } alla coda
library-empty-title = Apri una cartella di musica
library-empty-note = Verrà scansionata nella libreria (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = Nessuna musica nelle cartelle della libreria. Fai clic per aggiungerne un'altra
library-unopened-title = Impossibile aprire la libreria
library-unopened-reason = Motivo: { $reason }
library-unopened-note = Riavvia rox per riprovare. L'errore è anche nel log
library-selection-empty = Nessuna selezione
library-selection-empty-note = Scegli un album, un artista o un genere per elencarne qui i brani
library-wait-loading = Caricamento della libreria
library-wait-listing = Ricerca dei file musicali
library-wait-reading = Letti { $done } file su { $total }
library-wait-stopping = Arresto della scansione
library-headers = Intestazioni
    .description = Intestazioni sopra ogni gruppo di tracce; un ordinamento sposta gruppi interi
library-group-by = Raggruppa per
    .description = In base a cosa le intestazioni raggruppano le tracce
library-header-row = Riga di intestazione
    .description = Cosa mostrano le intestazioni a una riga, da sinistra a destra; uno spaziatore o un divisore separa i lati
library-header-lines = Righe di intestazione
    .description = Le righe del blocco, dall'alto in basso; una riga vuota sparisce
library-follow-description = Scorri alla traccia in riproduzione a ogni cambio di brano
library-select-description = Seleziona la traccia in riproduzione e scorri fino a essa a ogni cambio di brano. Subito dopo che hai scorso la lista la seleziona soltanto
library-resume-description = Torna alla riga in riproduzione quando smetti di sfogliare
library-smooth-description = Scivola fino alla riga invece di saltarci
library-columns = Colonne
    .description = Quali colonne si vedono; trascina le intestazioni nel pannello per riordinarle e dimensionarle
column-group-basics = Base
column-group-sort-names = Nomi di ordinamento
column-group-release = Pubblicazione
column-group-classical = Classica
column-group-credits = Crediti
column-group-file = File
column-group-stats = Statistiche
column-group-online = Online
column-group-custom = Tag personalizzati
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Intestazioni di colonna
    .description = La riga di intestazione ordinabile sopra la lista; nascosta, le colonne mantengono ordine e larghezza
library-column-rename = Rinomina...
library-column-rename-reset = Reimposta nome
library-column-rename-name = Intestazione
library-column-rename-note = Mostrata al posto dell'intestazione integrata; vuota la ripristina, e un singolo spazio lascia l'intestazione vuota
library-column-rename-window-title = rox - Rinomina { $column }
library-column-fill = Riempi la larghezza
library-sort-on-click = Ordina al clic
    .description = Ordina cliccando ovunque nell'intestazione invece che sulla sua icona; riordinare una colonna richiede poi Alt e un trascinamento
library-group-search-results = Raggruppa i risultati di ricerca
    .description = Mantiene le intestazioni di gruppo correnti durante la ricerca; disattiva per mostrare le tracce corrispondenti come elenco piatto
library-compact-plays = Ascolti compatti
    .description = La colonna degli ascolti come piccolo conteggio con un trattino accanto
source-icon = Icona della sorgente
    .description = Mostra dopo il titolo l'icona del plugin o del server da cui viene il brano. I file locali non ne hanno
library-line-height = Altezza riga
    .description = Una riga di intestazione; il blocco e la sua copertina crescono con essa, indipendenti dalle righe delle tracce
library-text-size = Dimensione testo
    .description = Il testo delle righe di intestazione, indipendente dall'altezza della riga, così la copertina cresce da sola
library-flush-background = Sfondo a filo
    .description = Metti le intestazioni sullo sfondo della lista invece che sulla tinta rialzata; i colori del brano le muovono insieme
library-gap-above = Spazio sopra
    .description = Ritagliato dalla cima del blocco; la lista traspare, e le righe si stringono
library-gap-below = Spazio sotto
    .description = Lo stesso sotto il blocco, prima delle sue tracce
library-section-rows = Righe
library-row-height = Altezza riga
    .description = Le righe delle tracce; il testo segue, ed entrambi si scalano con il carattere dell'app
library-row-spacing = Spaziatura righe
    .description = Altezza extra per ogni riga; respiro senza ingrandire il testo
library-stripes = Evidenziazione alternata
    .description = Tinge una riga di traccia su due, così una lista lunga si legge meglio
library-row-borders = Bordi di riga
    .description = Il filetto sotto ogni riga di traccia
library-art-description = La tessera delle intestazioni espanse: la copertina, il ritratto dell'artista, o l'immagine del genere. È alta quanto l'intestazione, quindi la dimensionano le righe di intestazione della pagina Layout e l'altezza riga
library-art-rounding = Arrotondamento copertina
    .description = Arrotonda gli angoli della copertina
library-art-position = Posizione copertina
    .description = Su quale lato del blocco va la tessera delle intestazioni espanse
library-art-margin = Margine copertina
    .description = Rientra la tessera, alta quanto le righe di intestazione; le regola l'altezza riga
library-circular-portraits = Ritratti circolari
    .description = Raggruppato per artista, arrotonda le tessere al cerchio pieno della parete invece che alla manopola di arrotondamento
library-genre-face = Immagine del genere
    .description = Raggruppato per genere, cosa mostra la tessera: le copertine, le copertine velate nel colore del genere, o una scheda a tinta unita sotto la sua geometria
library-preset-compact = Compatto
library-preset-showcase = Vetrina
library-preset-dj = DJ
library-preset-tagging = Tagging
library-preset-audiophile = Audiofilo

## Stations panel

stations-title = Stazioni
stations-play = Riproduci
stations-play-count = Riproduci { $count } stazioni
stations-remove = Rimuovi
stations-remove-count = Rimuovi { $count } stazioni
stations-remove-title = { $count ->
    [one] Rimuovere 1 stazione?
   *[other] Rimuovere { $count } stazioni?
}
stations-remove-body = { $count ->
    [one] La stazione esce dalla libreria finché non ne aggiungi di nuovo l'URL.
   *[other] Le stazioni escono dalla libreria finché non ne aggiungi di nuovo gli URL.
}
stations-find = Trova stazioni...
stations-manage = Gestisci stazioni...
stations-import = Importa stazioni...
stations-import-empty = Quel file non contiene URL di stream
stations-not-a-stream = Le stazioni si ascoltano via http o https; quello non è un URL di stream
stations-checking = Controllo dello stream
stations-is-hls = Questa è una playlist di segmenti HLS; rox riproduce un solo stream continuo
stations-is-a-playlist = Questa è una lista di stazioni; leggila con Importa stazioni
stations-not-audio = Quell'URL risponde con { $kind }, non con audio
stations-added-unchecked = Aggiunta senza controllo: lo stream non ha risposto ({ $reason })
stations-empty-title = Nessuna stazione ancora
stations-empty = Trovane una nella directory, oppure tieni la tua lista nelle impostazioni.
stations-on-air = In onda
stations-clocks = Tempo su questo brano e su questa stazione
stations-homepage = Apri il sito
stations-copy-url = Copia URL dello stream
stations-copy-url-count = Copia { $count } URL di stream

## Station directory

directory-window-title = Directory delle stazioni
directory-placeholder = Trova stazioni su radio-browser.info
directory-search = Cerca nella directory
directory-add = Aggiungi
directory-add-play = Aggiungi e riproduci
directory-added = Già tra le tue stazioni
directory-searching = Ricerca su radio-browser.info
directory-none = Niente su radio-browser.info corrisponde a "{ $text }"
directory-failed = radio-browser.info non ha risposto: { $reason }
directory-bitrate = { $kbps } kbps

## Album grid panel
panel-title-album-grid = Griglia album
grid-menu-scroll = Scorrimento
order-key-artist = Artista
order-key-album = Album
order-key-track-number = Numero di traccia
order-key-release-date = Data di uscita
order-key-added = Data di aggiunta
order-key-last-played = Ultimo ascolto
order-key-modified = Data di modifica
order-key-intake = Data di arrivo
order-key-plays = Ascolti
order-key-rating = Valutazione
order-key-length = Durata
order-key-tracks = Tracce
order-key-albums = Album
order-key-file-name = Nome del file
order-then = { $first }, poi { $second }
order-section = Ordinamento
order-sort-by = Ordina per
    .description = L'ordine in cui questo pannello elenca i suoi elementi; sotto le intestazioni, l'ordine dei gruppi
order-sort-groups-by = Ordina gruppi per
order-sort-tracks-by = Ordina tracce per
order-first-in-list = Primi in elenco
order-settings = Impostazioni di ordinamento
order-reset = Ripristina ordinamento
order-turn-tip = Inverti l'ordine
order-pick-tip = Scegli un ordinamento
order-saved = Ordinamenti salvati
order-as-listed = Come elencato
order-fields = Campi
order-apply-note = Applica a tutti, in Impostazioni > Libreria, scrive un ordinamento in ogni pannello che elenca le stesse cose di questo, questo compreso. La scrittura avviene una volta, e l'ordinamento di ogni pannello resta il suo.
order-kind-tracks = Tracce
order-kind-albums = Album
order-kind-artists = Artisti
order-kind-genres = Generi
order-kind-years = Anni
order-kind-original-years = Anni originali
order-kind-composers = Compositori
order-kind-release-type = Tipi di pubblicazione
order-kind-label = Etichette
order-kind-media = Supporti
order-kind-release-country = Paesi di pubblicazione
order-kind-work = Opere
order-kind-grouping = Raggruppamenti
order-kind-conductor = Direttori
order-kind-lyricist = Parolieri
order-kind-arranger = Arrangiatori
order-kind-remixer = Remixer
order-saved-intro = Un ordinamento salvato qui viene proposto in ogni elenco di ordinamento del suo tipo. Il pannello che lo prende ne tiene una copia propria, quindi modificare o eliminare un ordinamento salvato non cambia alcun pannello. Un ordinamento a mano viene letto da qui da ogni pannello che lo segue, quindi una modifica si vede in tutti.
order-saved-none = Nessun ordinamento salvato
order-new = Nuovo ordinamento
order-editing = Modifica di { $name }
order-start-from = Parti da
order-unused = Non usati
order-ascending = Crescente
order-descending = Decrescente
order-name = Nome
order-apply-all = Applica a tutti
order-apply-title = Applicare "{ $order }" a tutti?
order-apply-body = L'ordinamento viene scritto in ogni pannello che ha questo tipo di elenco, anche nei layout salvati. Un pannello Libreria tiene un ordinamento per ogni tipo di elenco che può mostrare, quindi lo ricevono tutti. Gli ordinamenti che quei pannelli avevano per questo tipo non vengono conservati.
order-apply-kind = Elenco: { $kind }
order-apply-open = Pannelli sullo schermo: { $count }
order-apply-stored = Pannelli nei layout non aperti: { $count }
order-apply-none = Nessun pannello sullo schermo o in un layout ha un elenco di questo tipo
order-delete-body = Questo elimina l'ordinamento salvato e lascia ogni pannello com'è.
order-delete-by-hand-body = Questo elimina l'ordinamento e i nomi che contiene. Ogni pannello che lo segue torna a ordinare per nome.
order-by-hand = A mano
order-by-fields = Per campi
order-by-hand-names = { $count ->
    [one] { $count } nome
   *[other] { $count } nomi
}
order-by-hand-intro = Ordina un pannello Artisti con questo ordinamento, poi trascina un artista su un altro per metterlo in quel posto. Gli artisti senza posto seguono in ordine di nome.
order-by-hand-hint = Trascina un artista su un altro per metterlo in quel posto
order-by-hand-missing = Non presente nella libreria
order-by-hand-take-out = Togli da "{ $order }"
order-button = Pulsante di ordinamento
    .description = Mostra il pulsante di ordinamento nell'intestazione del pannello; l'ordinamento vale in ogni caso
grid-letter-rail = Barra di salto
    .description = Iniziali, anni o stelle lungo il bordo della parete, secondo l'ordinamento; un clic salta all'inizio di quel segno
grid-vertical-scroll = Scorrimento verticale
grid-horizontal-scroll = Scorrimento orizzontale
grid-jump-to-playing = Vai all'album in riproduzione
grid-library-empty = La libreria è vuota
grid-play-albums = Riproduci { $count } album
grid-vertical-layout = Layout verticale
    .description = Scorre la parete su e giù, le righe riempiono la larghezza; spento la scorre a sinistra e destra, le colonne riempiono l'altezza
grid-follow-description = Scorri all'album in riproduzione a ogni cambio di brano
grid-select-description = Seleziona l'album in riproduzione e scorri fino a esso a ogni cambio di brano, così una lista che segue la selezione lo mostra. Subito dopo che hai scorso la griglia lo seleziona soltanto
grid-resume-description = Torna all'album in riproduzione quando smetti di sfogliare
grid-smooth-description = Scivola fino all'album invece di saltarci
grid-section-dimming = Attenuazione
grid-section-tiles = Tessere
grid-dim-while-playing = Attenua durante la riproduzione
    .description = Sfuma ogni copertina tranne quella dell'album in riproduzione; passandoci sopra la tessera si riaccende
grid-dim-amount = Intensità
    .description = Quanto sfumano le altre copertine; 100% le nasconde
grid-desaturate = Desatura durante la riproduzione
    .description = Porta ogni copertina tranne quella dell'album in riproduzione in scala di grigi; passandoci sopra torna il colore
grid-animated = Riproduce la copertina animata dell'album sotto il puntatore, o di quello selezionato, dalla cartella dell'album, come cover.gif, cover.webp o cover.mp4
grid-always = Sempre
    .description = Tieni le copertine in secondo piano anche quando non suona niente; solo la tessera sotto il puntatore si vede intera
grid-show-titles = Mostra i titoli
    .description = Stampa album e artista sotto ogni copertina invece che solo al passaggio del puntatore
grid-source-icon-description = Mostra dopo il titolo l'icona del plugin o del server da cui viene l'album. Gli album locali e quelli di più sorgenti non ne hanno
grid-title-alignment = Allineamento titoli
    .description = Allinea le didascalie sotto le loro copertine
grid-tile-size = Dimensione tessere
    .description = Il lato più lungo delle tessere di copertina; le colonne si dividono la larghezza del pannello in parti uguali
grid-gap = Spazio
    .description = Spazio tra le copertine; zero le impacchetta bordo a bordo
grid-art-rounding-description = Arrotonda gli angoli di ogni copertina; 100% è un cerchio
grid-preset-spotlight = Riflettore
grid-preset-compact = Compatto
grid-preset-browse = Sfoglia
grid-preset-shelf = Scaffale
grid-preset-new-arrivals = Novità

## Settings: sidebar pages
settings-window-title = rox - Impostazioni
settings-page-appearance = Aspetto
settings-page-application = Applicazione
settings-page-audio = Audio
settings-page-integrations = Integrazioni
settings-page-keymap = Scorciatoie
settings-page-layout = Layout
settings-page-library = Libreria
settings-page-mcp = MCP
settings-page-playback = Riproduzione
settings-page-plugins = Plugin
settings-page-providers = Provider
settings-page-radio = Radio
settings-page-renderers = Renderer
settings-page-shader = Shader
settings-page-storage = Archiviazione
settings-page-workspace = Spazio di lavoro

## Settings: appearance
settings-appearance-backdrop-all-windows = Tutte le finestre
    .description = Metti lo sfondo anche dietro le finestre figlie: impostazioni, editor, dialoghi, pannelli staccati. Spento tiene lo sfondo e la trasparenza sulle finestre dello spazio di lavoro
settings-appearance-backdrop-strength = Intensità dello sfondo
    .description = Quanto traspare lo sfondo di copertina dietro le finestre
settings-appearance-milkdrop-beat-sensitivity = Sensibilità al beat
    .description = Quanto facilmente projectM conta qualcosa come beat. Un mix sommesso ne chiede più di uno forte
settings-appearance-milkdrop-color = Colori
    .description = Preset tiene i colori del file. Tavolozza li ridipinge con l'accento e l'evidenziazione del tema, e con i colori della copertina se c'è il tema per brano. Copertina li ridipinge con i colori della copertina in riproduzione, con o senza tema per brano
settings-appearance-milkdrop-duration = Durata del preset
    .description = Quanto resta un preset prima che arrivi il successivo
settings-appearance-milkdrop-enabled = Sfondo Milkdrop
    .description = Far girare una visualizzazione Milkdrop dietro tutta l'app mentre suona la musica
settings-appearance-milkdrop-error-title = Lo sfondo Milkdrop non è riuscito ad avviarsi
settings-appearance-milkdrop-fade-duration = Durata della dissolvenza
    .description = Quanto dura la dissolvenza, in uscita alla pausa o allo stop e in entrata alla riproduzione
settings-appearance-milkdrop-flip-horizontal = Capovolgi in orizzontale
    .description = Riflette il visual da sinistra a destra
settings-appearance-milkdrop-flip-vertical = Capovolgi in verticale
    .description = Riflette il visual dall'alto in basso
settings-appearance-milkdrop-fps = Fotogrammi massimi
    .description = Quello a cui punta il thread di rendering. 30 dimezza il costo della rilettura di ogni fotogramma, e uno sfondo sfocato raramente chiede di più
settings-appearance-milkdrop-ground = Sfondo
    .description = Tema posa il visual sullo sfondo del tema e lo stampa come inchiostro sul tema chiaro. Scuro tiene lo sfondo scuro del preset, qualunque sia il tema
settings-appearance-milkdrop-hard-cuts = Tagli netti
    .description = Lascia che un beat abbastanza forte tagli dritto al preset successivo
settings-appearance-milkdrop-idle = A riposo
    .description = Cosa fa il visual mentre la riproduzione è in pausa o ferma. Mantieni lascia l'ultimo fotogramma dietro l'app. Dissolvi lo porta allo sfondo della copertina e lo riporta alla riproduzione
settings-appearance-milkdrop-locked = Blocca preset
    .description = Restare sul preset attuale, tra un brano e l'altro e dopo un riavvio
settings-appearance-milkdrop-preset = Preset
    .description = Quale preset mostra lo sfondo. Funziona anche senza riproduzione e torna dopo un riavvio
settings-appearance-milkdrop-rotation = Rotazione
    .description = Quali preset percorrono Successivo, Precedente e il cambio a tempo
settings-appearance-milkdrop-scale = Scala di rendering
    .description = A quale frazione della risoluzione della finestra viene resa la visualizzazione. Meno costa meno; uno sfondo così morbido raramente ne ha bisogno di più
settings-appearance-milkdrop-strength = Intensità
    .description = Quanto la visualizzazione arriva sopra la copertina sfocata
settings-appearance-renderer-all-windows = Tutte le finestre
    .description = Disegnalo anche dietro i pannelli staccati, le impostazioni e i dialoghi. Ogni finestra avvia una sua copia del renderer, e ogni copia costa quanto la prima
settings-appearance-renderer-enabled = Sfondo renderer
    .description = Far disegnare un renderer dietro tutta l'app. Finché si vede, la finestra ridisegna ogni fotogramma, come con lo sfondo Milkdrop
settings-appearance-renderer-renderer = Renderer
    .description = Il programma che disegna lo sfondo
settings-appearance-renderer-strength = Intensità
    .description = Quanto l'immagine del renderer copre lo sfondo della copertina
settings-appearance-border = Bordo
    .description = Una linea attorno al bordo di ogni pannello, nel colore del ruolo Bordo; un lato a zero non ne disegna nessuna
settings-appearance-chrome-side = Lato dei pulsanti finestra
    .description = A quale estremità della barra del titolo di rox stanno i pulsanti; disegnata dove il compositor non decora la finestra e sulle finestre secondarie senza cornice
settings-appearance-chrome-side-left = Sinistra
settings-appearance-chrome-side-right = Destra
settings-appearance-chrome-style = Stile dei pulsanti finestra
    .description = Come vengono disegnati i pulsanti sulla barra del titolo di rox; disegnata dove il compositor non decora la finestra e sulle finestre secondarie senza cornice
settings-appearance-cjk-fonts-note = Il testo giapponese, cinese o coreano della tua libreria prova uno per uno tutti i font installati. Lo scorrimento rallenta e il testo appare in un font sostitutivo. Installa i font Noto Sans CJK statici: noto-fonts-cjk-sans-static su NixOS, google-noto-sans-cjk-fonts su Fedora, noto-fonts-cjk su Arch, fonts-noto-cjk su Debian.
settings-appearance-cjk-fonts-title = Nessun font CJK di peso normale
settings-appearance-colors-locked-note = I colori del brano sono attivi, quindi la traccia in riproduzione guida questi colori e l'esportazione li salva. Disattivali qui sopra per modificarli
settings-appearance-design-mode = Modalità progettazione
    .description = Aggiungi, sposta e rimuovi pannelli nella finestra. Spento blocca il layout; la pagina Layout lo modifica comunque
    .keywords = modifica disposizione riordina blocca
settings-appearance-font = Carattere
    .description = Il carattere di tutta l'app; i pannelli possono sovrascriverlo nelle proprie impostazioni
settings-appearance-display-font = Carattere dei titoli
    .description = Il carattere dei titoli grandi e dei numeri, come nelle Cronologie
    .keywords = carattere tipografia font
settings-appearance-font-size = Dimensione carattere
    .description = La dimensione base del testo da cui scala il testo di ogni pannello; controlli e icone tengono la loro
settings-appearance-hide-menubar = Nascondi la barra dei menu
    .description = Nascondi la barra dei menu e mostrala sopra il dock mentre Alt è premuto. Doppio tocco su Alt per tenerla visibile
settings-appearance-library-totals = Totali della libreria
    .description = Che cosa mostra la barra dei menu sulla libreria. Fai clic destro sul numero per cambiarlo
settings-appearance-inverse-from-dark = Inverti dal tema scuro
settings-appearance-inverse-from-light = Inverti dal tema chiaro
settings-appearance-keep-theme = Mantieni il tema
    .description = Tieni il tema attivo anche quando la luminosità di una copertina lo ribalterebbe; i colori del brano danno comunque la tinta
settings-appearance-margin = Margine
    .description = Tira ogni pannello dentro dalla sua cella; un pannello può sovrascriverlo nelle proprie impostazioni
settings-appearance-os-decorations = Decorazioni di sistema
    .description = La barra del titolo e i bordi del sistema sulle finestre principali; spento si affida ai controlli finestra e ai pannelli ancora di trascinamento
settings-appearance-window-background = Sfondo della finestra
    .description = Cosa c'è dietro lo sfondo di copertina e le superfici: il colore del tema, la scrivania o la scrivania sfocata. Opacità di superficie e intensità dello sfondo decidono quanto se ne vede. Satinato appare come Trasparente dove il sistema non sa sfocare
settings-appearance-window-background-clear = Trasparente
settings-appearance-window-background-frosted = Satinato
settings-appearance-window-background-solid = Pieno
settings-appearance-window-rounding = Arrotondamento delle finestre
    .description = Arrotonda gli angoli di tutte le finestre di cui rox disegna la cornice; quelli contro il bordo dello schermo restano squadrati
settings-appearance-toast-place = Posizione degli avvisi
    .description = Dove appaiono i messaggi di rox in una finestra
settings-appearance-bare-child-windows = Finestre secondarie senza cornice
    .description = Con le decorazioni di sistema disattivate, anche impostazioni, editor e pannelli staccati perdono la cornice di sistema e disegnano la barra del titolo di rox; il bordo di ridimensionamento vale anche per loro
settings-appearance-child-titlebar = Barra del titolo delle finestre secondarie
    .description = La barra del titolo che rox disegna sulle finestre secondarie senza cornice; disattivata, restano senza nulla attorno e la scorciatoia Chiudi finestra le chiude
settings-appearance-padding = Spaziatura interna
    .description = Spazio dentro il bordo di ogni pannello, tenuto nel suo sfondo
settings-appearance-palette-export = Esporta
settings-appearance-palette-import = Importa
settings-appearance-panel-seams = Giunzioni dei pannelli
    .description = Il filetto tra le tessere dei pannelli; spento lascia invisibili le maniglie di ridimensionamento, ma restano trascinabili
settings-appearance-resize-border = Bordo di ridimensionamento
    .description = Ridimensiona le finestre principali trascinandone i bordi; vale solo con le decorazioni di sistema disattivate, e disattivarlo lascia lo snap e Win+frecce come modo per ridimensionare
settings-appearance-rounding = Arrotondamento
    .description = Arrotonda gli angoli di ogni pannello verso lo sfondo
settings-group-album-art = Copertina
settings-group-edges = Bordi e spaziatura
settings-group-sliders = Cursori
settings-group-presets = Preset
settings-group-beat = Risposta al ritmo
settings-group-performance = Prestazioni
settings-group-look = Aspetto
settings-group-device = Dispositivo
settings-group-format = Formato
settings-group-updates = Aggiornamenti
settings-appearance-section-colors = Colori
settings-appearance-section-frame = Cornice
settings-appearance-section-interface = Interfaccia
settings-appearance-section-window = Finestra
settings-appearance-section-milkdrop = Sfondo Milkdrop
settings-appearance-section-renderer = Sfondo renderer
settings-appearance-section-theming = Tema
settings-appearance-section-transparency = Trasparenza
settings-appearance-section-typography = Tipografia
settings-appearance-slider-knob = Manopola del cursore
    .description = La maniglia di ogni cursore; se disattivata, solo la traccia piena mostra il valore
settings-appearance-slider-rounding = Arrotondamento dei cursori
    .description = Arrotonda gli angoli di traccia e manopola di ogni cursore; 0 li rende squadrati
settings-appearance-song-theming = Colori del brano
    .description = Tinge la palette e fa da sfondo alle finestre con la copertina della traccia in riproduzione
settings-appearance-song-tint = Tinta del brano
    .description = Fin dove arriva il colore della copertina con Colori del brano attivo: tutta la palette, o una lieve tinta su superfici e bordi con l'accento nel colore della copertina, che lascia il testo come lo ha il tema
settings-appearance-song-tint-palette = Tutta la palette
settings-appearance-song-tint-surfaces = Superfici e accento
settings-appearance-surface-opacity = Opacità di superficie
    .description = Quanto opache appaiono le superfici dell'app sopra lo sfondo. Le finestre secondarie come Impostazioni mantengono almeno il 75 %, e così la barra dei menu nascosta mentre è visibile
settings-appearance-theme = Tema
    .description = La palette che l'app disegna e quella su cui lavora l'editor dei colori qui sotto; Sistema segue la preferenza chiaro o scuro del sistema operativo
settings-appearance-theme-dark = Scuro
settings-appearance-theme-light = Chiaro
settings-appearance-theme-system = Sistema
settings-appearance-ui-scale = Scala dell'interfaccia
    .description = Quanto è grande tutto ciò che appare nelle finestre principali, testo e menu compresi. Spazio di lavoro usa la dimensione che questo chiede; Impostazioni, editor e altre finestre restano al 100%
settings-appearance-ui-scale-workspace = Spazio di lavoro
settings-appearance-default-ui-scale = Scala dell'interfaccia dello spazio di lavoro
    .description = La dimensione che chiede questo spazio di lavoro. Viene salvata ed esportata con lo spazio di lavoro e si applica quando Scala dell'interfaccia è su Spazio di lavoro
settings-appearance-workspace-icons = Icone dello spazio di lavoro
    .description = Disegna le icone che uno spazio di lavoro porta al posto di quelle integrate; spento tiene ovunque quelle integrate

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Base
palette-group-surfaces = Superfici
palette-group-tints = Tinte
palette-group-ink = Primo piano
palette-role-accent = Accento
palette-role-accent-hover = Accento al passaggio
palette-role-highlight = Evidenziazione
palette-role-border = Bordo
palette-role-border-light = Bordo chiaro
palette-role-text-bright = Testo brillante
palette-role-text-on-accent = Testo su accento
palette-role-bg-root = Sfondo
palette-role-bg-panel = Pannello
palette-role-bg-elevated = Rialzato
palette-role-bg-header = Intestazione
palette-role-bg-menubar = Barra dei menu
palette-role-bg-menu = Menu
palette-role-bg-control = Controllo
palette-role-bg-menu-hover = Menu al passaggio
palette-role-bg-control-active = Controllo attivo
palette-role-bg-control-hover = Controllo al passaggio
palette-role-bg-input = Campo di input
palette-role-bg-toolbar = Barra degli strumenti
palette-role-text = Testo
palette-role-text-secondary = Secondario
palette-role-text-dim = Attenuato
palette-role-text-muted = Smorzato
palette-role-text-faint = Tenue
palette-role-gridline = Linea guida

## Settings: application
settings-application-refresh-shipped-workspaces = Aggiorna gli spazi di lavoro inclusi
    .description = Quando rox si aggiorna, un aspetto da uno dei suoi spazi di lavoro prende la nuova versione di ciò che non hai cambiato: layout, colori, impostazioni, shader e file. Ciò che hai cambiato resta, e le dimensioni delle finestre non si spostano mai
settings-application-check-updates = Cerca aggiornamenti
    .description = Cerca una versione più recente di rox e di ciò che è stato installato dai componenti aggiuntivi una volta al giorno all'avvio; la finestra Informazioni controlla subito in ogni caso
settings-application-prerelease-updates = Includi le release candidate
    .description = Proporre anche le release candidate, le anteprime pubblicate prima di una versione per provarla; una build candidata vede la successiva in ogni caso
settings-application-download-updates = Scarica gli aggiornamenti
    .description = Quando un controllo trova una versione più recente, scaricala e preparala in background; il prossimo avvio la esegue
settings-application-enable-ai = Attiva le funzioni AI
    .description = Lascia che gli strumenti AI parlino con rox: aggiunge il supporto MCP e i download dei modelli ML, con le loro pagine nella barra laterale.
settings-application-enable-ctl = Attiva rox ctl
    .description = Rispondi a rox ctl, lo strumento per sviluppatori che comanda un rox in esecuzione da un terminale. Controlla questa opzione a ogni comando, quindi mentre è spenta ogni comando viene rifiutato con la motivazione
settings-application-lock-panel-resize = Blocca il ridimensionamento dei pannelli
    .description = Le divisioni dei pannelli si ridimensionano solo con la modalità progettazione attiva, così un trascinamento vicino a una giunzione non può spostare un layout finito
settings-application-menu-entry = Voce nel menu delle applicazioni
    .description = Una voce di avvio e le associazioni dei file per questa AppImage, sempre puntate a dove si trova il file
settings-application-portable-copying = Copia dei dati
settings-application-portable-mode = Modalità portatile
    .description = Tieni impostazioni, libreria e cache in una cartella rox-data accanto all'eseguibile, così il lettore si sposta con i suoi dati. Disattivarla torna alla cartella di sistema e lascia rox-data dov'è
settings-application-portable-not-writable = La cartella dell'app non è scrivibile
settings-application-portable-restart-note = Vale dal prossimo avvio; questa sessione resta sulla cartella attuale
settings-application-remain-in-tray = Resta nell'area di notifica
    .description = Tieni la musica in riproduzione quando si chiude l'ultima finestra, con l'icona nell'area di notifica (il dock su macOS) come via di ritorno
settings-application-remain-in-tray-unavailable = Questo desktop al momento non mostra icone nell'area di notifica, quindi chiudere l'ultima finestra chiuderà rox
settings-application-mini-on-top = Lettore mini in primo piano
    .description = Tieni la finestra sopra le altre mentre è sul layout mini. È lo stesso fissaggio che lì imposta il pulsante dei controlli finestra
settings-application-track-notifications = Notifiche dei brani
    .description = Mostra una notifica con titolo, artista e copertina quando inizia un nuovo brano. Non ne compare nessuna mentre una finestra di rox ha il focus
settings-application-track-notifications-blocked = Le notifiche di rox sono disattivate nelle impostazioni di sistema, quindi non ne comparirà nessuna finché non le consenti lì
settings-application-section-ai = AI
settings-application-section-control-socket = Socket di controllo
settings-application-section-data = Dati
settings-application-section-desktop = Desktop
settings-application-section-startup = Avvio
settings-application-section-search = Ricerca
settings-application-section-window = Finestra
settings-application-socket-path = Percorso del socket
    .description = L'interfaccia macchina di rox mentre gira: JSON-RPC su un socket locale, legato a questa cartella dati. Il proxy rox-mcp serve i client MCP su di esso

## Settings: audio
settings-audio-broadcast-bitrate = Bitrate
    .description = Quanto spende l'encoder MP3 per ogni secondo di stream
settings-audio-broadcast-enable = Trasmetti su Icecast
    .description = Manda ciò che rox riproduce a un server icecast come client sorgente, codificato in MP3. Il mount, gli ascoltatori e il lato rete appartengono tutti a icecast; rox si connette solo in uscita, e un server irraggiungibile non tocca mai la riproduzione locale
settings-audio-broadcast-host-placeholder = host icecast
settings-audio-broadcast-login = Credenziali sorgente
    .description = Le credenziali sorgente di icecast, l'utente e la password che la sua configurazione indica
settings-audio-broadcast-mount = Mount
    .description = Il mount su cui si sintonizzano gli ascoltatori, e il nome dello stream che annuncia
settings-audio-broadcast-name-placeholder = Nome dello stream
settings-audio-broadcast-password-placeholder = Password sorgente
settings-audio-broadcast-server = Server
    .description = L'host e la porta del server icecast
settings-audio-broadcast-tls = Connessione cifrata
    .description = Invia le credenziali sorgente e lo stream tramite TLS. Su quella porta icecast deve accettare TLS, e il certificato deve corrispondere all'host e venire da un'autorità pubblica, altrimenti rox non si connette. Se è disattivato, credenziali e stream partono in chiaro
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Dissolvenza incrociata
    .description = Quanto a lungo una traccia si sovrappone a quella dopo. La dissolvenza serve per il casuale e i salti, così i confini interni di un album restano intatti a meno che la riga qui sotto non dica altro. Zero la disattiva
    .keywords = dissolvenza transizione incrociata senza pausa
settings-audio-equalizer-note = Dieci bande d'ottava sull'uscita. Si apre in una finestra sua, perché si lavora mentre la musica suona invece di impostarlo una volta sola
settings-audio-exclusive-mode = Modalità esclusiva
    .description = Prendi il dispositivo per rox soltanto e fallo girare alla frequenza del file dove l'hardware la accetta; spento condivide il mixer di sistema con tutto il resto del desktop
settings-audio-fade-inside-albums = Dissolvi dentro gli album
    .description = Sovrapponi anche le tracce che appartengono allo stesso disco. Spento tiene le giunzioni di un disco esattamente come sono state masterizzate, ed è lì che il gapless conta di più
settings-audio-open-equalizer = Apri l'equalizzatore
settings-audio-output-buffer = Buffer
    .description = Quanto audio tiene la scheda alla volta. Corto reagisce prima e gracchia prima su una macchina occupata; lungo è più sicuro e più pigro
settings-audio-output-buffer-default = Predefinito (10 ms)
settings-audio-output-device = Dispositivo
    .description-default = Il predefinito di sistema segue quello che è impostato sul desktop
    .description-linux = L'esclusiva prende una scheda direttamente dal kernel, quindi la lista è di schede audio invece che di uscite del desktop. Bluetooth e altri dispositivi di sound server non hanno una scheda da prendere e compaiono solo con l'esclusiva disattivata
    .description-other = L'esclusiva prende il dispositivo per rox soltanto, quindi nient'altro sul desktop può suonarci finché la modalità non è disattivata
settings-audio-output-device-system-default = Predefinito di sistema
settings-audio-output-experimental-badge = Sperimentale
settings-audio-output-experimental-tooltip = Il backend esclusivo di questa piattaforma è scritto a partire dal contratto audio che la piattaforma documenta, ma gli sviluppatori non l'hanno mai fatto girare su hardware reale. Dovrebbe prendere il dispositivo o ripiegare su condiviso con una motivazione, mai restare muto. Se si comporta male, disattivalo e segnala cos'è successo con il pulsante accanto a questo badge.
settings-audio-output-format = Formato
    .description = Cosa passa rox alla scheda. Una scheda che non accetta la scelta gira nel formato più ampio che ha, e lo stato qui sotto mostra quale
settings-audio-output-format-f32 = Float a 32 bit
settings-audio-output-format-s16 = Intero a 16 bit
settings-audio-output-format-s32 = Intero a 32 bit
settings-audio-output-format-widest = Il più ampio disponibile
settings-audio-output-issue-tooltip = Segnala come si è comportata la modalità esclusiva su questa macchina. Apre una issue su GitHub con la piattaforma e lo stream negoziato già compilati.
settings-audio-output-mode-exclusive = Esclusiva
settings-audio-output-mode-shared = Condivisa
settings-audio-output-not-built = Non compilato per questa piattaforma
settings-audio-output-rate-follow = Segui il file
settings-audio-output-sample-rate = Frequenza di campionamento
    .description = Seguire riapre il dispositivo alla frequenza di ogni file, il che costa una pausa al confine dove la frequenza cambia; fissare una frequenza non lo paga mai e ricampiona tutto ciò che non corrisponde
settings-audio-output-status-error-hint = Scegli un altro dispositivo, o disattiva l'esclusiva
settings-audio-output-status-error-title = Nessuna uscita
settings-audio-output-status-idle-hint = Avvia una traccia per vedere il formato che il dispositivo ha accettato
settings-audio-output-status-idle-title = Niente in riproduzione
settings-audio-replaygain-level-by = Livella per
    .description = Riproduci ogni traccia al volume misurato dai suoi tag ReplayGain, così una riproduzione casuale smette di saltare tra masterizzazioni diverse. Traccia livella ogni file per conto suo; Album usa il guadagno del disco su tutte le sue tracce, il che lascia i passaggi silenziosi e quelli forti di un album dove sono stati messi
    .keywords = normalizzazione volume livellamento
settings-audio-replaygain-measure-missing-button = Misura i mancanti
settings-audio-replaygain-measure-new = Misura i nuovi file
    .description = Misura ogni file che la sorveglianza aggiunge, una volta assestata la sincronizzazione, e salva i guadagni dove punta Salva i guadagni misurati. Attivarlo propone di misurare prima i file che ancora mancano. Dopo vede solo i nuovi arrivi
settings-audio-replaygain-measuring-progress = Misurazione di { $done } su { $total }
settings-audio-replaygain-measuring-start = Misurazione: calcolo cosa manca
settings-audio-replaygain-mode-album = Album
settings-audio-replaygain-mode-off = Spento
settings-audio-replaygain-mode-track = Traccia
settings-audio-replaygain-preamp = Preamplificazione
    .description = Aggiunta a ogni guadagno taggato. Il riferimento di ReplayGain è più basso del livello a cui si masterizzano i dischi moderni, quindi una libreria livellata suona più piano della stessa libreria grezza; è qui che lo si recupera. Un aumento non satura mai: il picco taggato lo limita
settings-audio-replaygain-save = Salva i guadagni misurati
    .description = Dove la misurazione mette i suoi numeri. Il database della libreria lascia intatti i tuoi file; i tag mettono gli stessi valori dove li legge ogni altro lettore, al prezzo di riscrivere i file audio
settings-audio-replaygain-status-measured = { $measured ->
    [one] Tutte le { $total } tracce scansionate hanno un guadagno su cui livellare, { $measured } misurata da rox
   *[other] Tutte le { $total } tracce scansionate hanno un guadagno su cui livellare, { $measured } misurate da rox
}
settings-audio-replaygain-status-tagged = Tutte le { $total } tracce scansionate hanno i tag ReplayGain
settings-audio-replaygain-untagged = File senza tag
    .description = A che livello suona un file senza tag ReplayGain. Niente l'ha misurato, quindi questa è una stima al posto di una misura. Lascialo a zero e le tracce senza tag suoneranno come hanno sempre fatto
settings-audio-replaygain-status-none = Nessuna delle { $total } tracce scansionate ha un ReplayGain con cui livellare. Misura le mancanti le analizza e salva i valori
settings-audio-replaygain-status-partial = { $covered } delle { $total } tracce scansionate hanno un guadagno con cui livellare, { $measured } delle quali misurate da rox. Le altre { $missing } suonano con l'impostazione per le tracce senza tag
settings-audio-section-broadcast = Trasmissione
settings-audio-section-equalizer = Equalizzatore
settings-audio-section-output = Uscita
settings-audio-section-listening = Ascolto
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Trasporto
    .description = Avvia e ferma senza lasciare questa pagina, visto che le sue impostazioni si giudicano a orecchio
settings-audio-volume-boost = Amplificazione volume
    .description = Lascia salire il volume oltre il 100%, fino al 200%. Sopra il 100% i brani forti possono distorcere, perché niente trattiene il livello

## Settings: integrations
settings-integrations-discord-enable = Attiva Rich Presence
    .description = Mostra l'attività di rox su Discord quando la musica suona
settings-integrations-discord-art-intro = Discord non può mostrare immagini da questo computer, quindi la copertina della scheda viene cercata online dai tag del brano, tramite i servizi in Provider, Copertine. Può essere diversa da quella in rox. Senza una corrispondenza vicina, o con tutti i servizi spenti, la scheda mostra l'icona di rox
settings-integrations-discord-first-line = Prima riga
    .description = La prima riga della scheda, sotto rox, e ciò che l'elenco dei membri ripete per impostazione predefinita
settings-integrations-discord-hover-line = Tooltip della copertina
    .description = Il testo dietro la copertina, al passaggio del puntatore. Vuoto lascia la copertina senza tooltip
settings-integrations-discord-line-off = Vuota, quindi la scheda lascia fuori questa riga
settings-integrations-discord-line-preview = Anteprima: { $line }
settings-integrations-discord-second-line = Seconda riga
    .description = La seconda riga della scheda. Lasciala vuota per toglierla dalla scheda
settings-integrations-discord-show-lastfm = Mostra il pulsante Last.fm
    .description = Includi un pulsante cliccabile 'Vedi su Last.fm' nello stato Discord
settings-integrations-discord-show-youtube = Mostra il pulsante YouTube
    .description = Includi un pulsante cliccabile 'Cerca su YouTube' nello stato Discord
settings-integrations-discord-status-line = Riga di stato
    .description = Ciò che Discord mostra accanto al tuo nome nell'elenco dei membri
settings-integrations-discord-status-line-app = Nome dell'app
settings-integrations-discord-status-line-first = Prima riga
settings-integrations-discord-status-line-second = Seconda riga
settings-integrations-ffmpeg-binary = Binario FFmpeg
    .description = Quale ffmpeg esegue le conversioni; lascia vuoto per una build nella cartella dati di rox, poi Cartelle dei programmi, il PATH e quello scaricato da rox
settings-integrations-ffmpeg-downloaded = Scaricato da rox, { $size } su disco
settings-integrations-ffmpeg-fail-note = Per convertire file e riprodurre copertine video serve un ffmpeg funzionante
settings-integrations-ffmpeg-fail-title = Questo ffmpeg non è partito
settings-integrations-ffmpeg-missing-note = Serve per convertire file e riprodurre copertine video. Installa ffmpeg, fai puntare il percorso a un binario o configuralo qui.
settings-integrations-ffmpeg-missing-note-flatpak = Serve per convertire file e riprodurre copertine video. Configuralo qui o copia una build statica di ffmpeg nella cartella dati di rox; quella installata nel sistema non può girare dentro la sandbox.
settings-integrations-ffmpeg-missing-title = Nessun ffmpeg funzionante trovato
settings-integrations-ffmpeg-ok-note = ffmpeg funziona. Converti è disponibile.
settings-integrations-ffmpeg-reveal = Mostra cartella dati
settings-integrations-ffmpeg-test = Prova
settings-integrations-lastfm-api-key-row = Chiave API
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } cuore
   *[other] { $n } cuori
}
settings-integrations-lastfm-import-loved = Importa i brani amati
settings-integrations-lastfm-import-plays = Importa riproduzioni
    .description = Recupera conteggi e cronologia di ascolto dagli scrobble di Last.fm
settings-integrations-lastfm-import-plays-button = Importa riproduzioni
settings-integrations-lastfm-intro-builtin = Connetti il tuo account Last.fm: autorizza rox nel browser e le tracce riprodotte vengono scrobblate lì
settings-integrations-lastfm-intro-custom = Questa build non include un'identità api, quindi lo scrobbling richiede un account api tuo (Last.fm/api/account/create); incolla la sua chiave e il segreto condiviso, poi connetti
settings-integrations-lastfm-key-placeholder = Chiave API
settings-integrations-lastfm-love-failed = L'ultimo è fallito: { $error }
settings-integrations-lastfm-love-pending = { $hearts } in attesa di invio
settings-integrations-lastfm-love-pending-failed = { $hearts } in attesa di invio, ultimo tentativo: { $error }
settings-integrations-lastfm-secret-placeholder = Segreto condiviso
settings-integrations-lastfm-secret-row = Segreto condiviso
settings-integrations-lastfm-status-elsewhere = Connesso su un'altra installazione di rox; ognuna autorizza con la propria identità api, quindi connetti anche questa
settings-integrations-librefm-intro = Connetti il tuo account Libre.fm: autorizza rox nel browser e le tracce riprodotte vengono scrobblate lì una volta superata la soglia
settings-integrations-listenbrainz-api-url = URL dell'API
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Ottieni token
settings-integrations-listenbrainz-intro = Incolla il token utente da listenbrainz.org/settings. Gli ascolti partono quando un brano supera la soglia di scrobbling.
settings-integrations-listenbrainz-token-placeholder = Token
settings-integrations-listenbrainz-token-row = Token utente
settings-integrations-love-favourites = Ama i preferiti
    .description = Rispecchia i cuori su Last.fm come brani amati; togliere un cuore lo toglie anche lì
settings-integrations-scrobble-connect = Connetti
settings-integrations-scrobble-disconnect = Disconnetti
settings-integrations-scrobble-finish-connecting = Completa la connessione
settings-integrations-scrobble-failed-session = impossibile confermare l'accesso: { $reason }
settings-integrations-scrobble-failed-token = impossibile ottenere un token di accesso: { $reason }
settings-integrations-scrobble-reply-missing = nella risposta mancava { $field }
settings-integrations-scrobble-reconnect = Riconnetti
settings-integrations-scrobble-status-checking = Controllo del token
settings-integrations-scrobble-status-confirming = Conferma in corso...
settings-integrations-scrobble-status-connected = Connesso come { $username }
settings-integrations-scrobble-status-failed = Connessione fallita: { $error }
settings-integrations-scrobble-status-invalid = { $service } ha rifiutato quel token
settings-integrations-scrobble-status-not-connected = Non connesso
settings-integrations-scrobble-status-rejected = { $service } ha rifiutato la sessione ed è stata scartata. Riconnettiti per continuare lo scrobbling
settings-integrations-scrobble-status-requesting = Richiesta di un token...
settings-integrations-scrobble-status-waiting = Autorizza rox nel browser, poi completa la connessione
settings-integrations-scrobble-threshold = Soglia di scrobbling
    .description = Quanto deve suonare una traccia prima che venga scrobblata, verso ogni servizio connesso; la barra di avanzamento e la forma d'onda possono segnarlo
settings-integrations-scrobble-tracks = Scrobbla le tracce
    .description = Manda le tracce riprodotte a ogni servizio connesso una volta superata la soglia
settings-integrations-scrobble-working = In corso...
settings-integrations-section-conversion = Conversione
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Scrobbling
settings-integrations-subsonic-connect = Connetti
settings-integrations-subsonic-credentials = Accesso
    .description = L'account sul server; la password resta in accounts.json, mai in settings.json
settings-integrations-subsonic-name = Nome
    .description = Come rox chiama questo server; finché è vuoto, al suo posto c'è l'indirizzo
settings-integrations-subsonic-name-placeholder = Casa
settings-integrations-subsonic-new = Nuovo server
settings-integrations-subsonic-password-placeholder = Password
settings-integrations-subsonic-remove = Rimuovi server
    .description = Dimentica l'accesso a questo server ed elimina le sue tracce dalla libreria; disattivarlo le conserva, nascoste
settings-integrations-subsonic-server = Server
    .description = L'indirizzo del server con http:// o https://, e senza /rest alla fine
settings-integrations-subsonic-status-failed = Server irraggiungibile: { $error }
settings-integrations-subsonic-status-ok = Connesso a { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } traccia, ultima sincronizzazione il { $date }
   *[other] { $n } tracce, ultima sincronizzazione il { $date }
}
settings-integrations-subsonic-sync-failed = Sincronizzazione fallita: { $error }
settings-integrations-subsonic-sync-never = Mai sincronizzato
settings-integrations-subsonic-sync-now = Sincronizza ora
    .description = Chiede al server cosa ha e allinea la libreria; le tracce che non elenca più vengono tolte
settings-integrations-subsonic-syncing = Sincronizzazione dell'album { $done } di { $total }
settings-integrations-subsonic-url-placeholder = https://musica.example.com
settings-integrations-subsonic-use = Usa questo server
    .description = Legge la sua libreria e riproduce da lì; disattivato, le sue tracce restano nella libreria, nascoste
settings-integrations-subsonic-user-placeholder = Nome utente
settings-integrations-subsonic-report-plays = Segnala gli ascolti
    .description = Dice al server cosa sta suonando e vi conta un ascolto quando una traccia supera la soglia di scrobbling; solo finché Scrobbla le tracce è attivo
settings-integrations-subsonic-sync-at-launch = Sincronizza all'avvio
    .description = Allinea la libreria a questo server a ogni avvio di rox; spento, lo fa solo Sincronizza ora

## Settings: keymap
settings-keymap-clash = { $chord } è anche { $other }; solo una delle due scatterà
settings-keymap-drag-cancel = Annulla un trascinamento
    .description = Il pannello resta dov'era, senza spostare nulla
settings-keymap-drag-panel = Sposta un pannello
    .description = Con la modalità progettazione attiva, premi ovunque in un pannello e trascinalo in un nuovo punto
settings-keymap-drag-tab = Sposta una scheda
    .description = Con la modalità progettazione attiva, trascina un pannello dalla sua scheda
settings-keymap-global = Imposta un tasto che funzioni anche nelle altre app
settings-keymap-global-recording = Premi una combinazione o un tasto F
settings-keymap-global-refused = { $chord } non è disponibile. Forse lo usa un'altra app.
settings-keymap-global-unavailable = Questo desktop non offre scorciatoie globali alle app
settings-keymap-not-bound = Non assegnata
settings-keymap-recording = Premi i tasti
settings-keymap-recording-held = Tieni premuti i tasti modificatori o premi una scorciatoia
settings-keymap-restore = Ripristina
settings-keymap-restore-all = Ripristina ogni combinazione
    .description = Rimetti ogni comando sui tasti con cui arriva, compresi quelli per cui questa build non ha più una riga
settings-keymap-section-defaults = Predefiniti
settings-keymap-section-dragging = Trascinare i pannelli
settings-keymap-undo = Annulla
settings-keymap-undo-last = Annulla l'ultimo ripristino
    .description = Riporta indietro le combinazioni che l'ultimo ripristino ha buttato via, una riga o tutte

## Settings: library
settings-library-acoustic-all-described = Tutte le { $total } tracce scansionate sono descritte da { $label }
settings-library-acoustic-auto = Descrivi i nuovi file
    .description = Descrive ogni file che la sorveglianza aggiunge, una volta assestata la sincronizzazione. Spento, i nuovi file aspettano Analizza i mancanti. Attivarlo propone di analizzare prima i file che ancora mancano. Dopo vede solo i nuovi arrivi
settings-library-acoustic-enable = Descrivi come suonano le tracce
    .description = Ricava come suona ogni traccia, così la libreria può trovare musica che assomiglia a quella in riproduzione. Tutto gira su questa macchina, e descrivere una libreria grande richiede un po'
    .keywords = simile suono impronta descrivere
settings-library-acoustic-extractor = Estrattore
settings-library-acoustic-extractor-model = Modello
settings-library-acoustic-fallback = Analisi
settings-library-acoustic-partial = { $label } descrive { $done } di { $total } tracce scansionate. Analizza i mancanti lavora sul resto
settings-library-acoustic-progress = { $running } è a { $done } su { $total }
settings-library-acoustic-progress-start = { $running }: calcolo cosa manca
settings-library-acoustic-save = Salva le descrizioni
    .description = Dove vanno le descrizioni. Il database da solo lascia intatti i tuoi file. I tag scrivono anche una copia in ogni file, che sopravvive a una libreria ricostruita o a un cambio di macchina, al prezzo di riscrivere l'audio. I tag valgono per MP3, FLAC, Opus, WavPack, Monkey's Audio e Musepack; gli altri formati tengono la copia nel database
settings-library-add-folder = Cartella...
settings-library-add-subsonic = Server Subsonic...
settings-library-col-source = Sorgente
settings-library-duplicates = Duplicati...
settings-library-embed-button = Incorpora i metadati salvati...
settings-library-exclude-col = Esclusi
settings-library-exclude-intro = File e cartelle che la libreria lascia fuori da tutte le sorgenti qui sopra. Un nome come *.tmp corrisponde ovunque, e un percorso come Live/** parte dalla cima di ogni cartella. Maiuscole e minuscole non contano, e una cartella che corrisponde viene saltata per intero. I file restano dove sono
settings-library-exclude-invalid = Impossibile leggere quel modello: { $reason }
settings-library-exclude-none = Niente escluso
settings-library-exclude-nudge = Modelli cambiati: il monitoraggio si adegua subito. Le tracce già nella libreria restano finché non premi Riscansiona nell'intestazione Sorgenti
settings-library-exclude-placeholder = *.tmp o Live/**
settings-library-folder-col-albums = Album
settings-library-folder-col-size = Dimensione
settings-library-folder-col-tracks = Tracce
settings-library-folders-intro = Cartelle e server da cui si legge la libreria; rimuoverne uno toglie le sue tracce dal catalogo e lascia stare i file di una cartella
settings-library-genre-separator-nudge = Separatori cambiati: la navigazione si adegua subito. Le liste di generi salvate da scansioni precedenti tengono la vecchia forma finché non premi Riscansiona nell'intestazione Sorgenti
settings-library-intake-again = Reimposta la data di arrivo...
settings-library-intake-created = Data di creazione del file
    .description = Quando il file è stato creato su questo disco. Copiare un file ne crea uno nuovo, quindi una libreria copiata riceve la data della copia. Alcuni dischi non conservano questa data
settings-library-intake-created-note = Copiare un file ne crea uno nuovo, quindi una libreria copiata riceve la data della copia come data di creazione. Alcuni dischi non conservano quella data.
settings-library-intake-first = La prima disponibile
settings-library-intake-modified = Data di modifica
    .description = Quando il file è stato modificato l'ultima volta
settings-library-intake-oldest = La più vecchia
settings-library-intake-order = Usa la prima di queste che ha una data
settings-library-intake-rule = Scelta della data di arrivo
    .description = Ogni nuova traccia riceve una data, e valutare o taggare il file più tardi non la cambia. Le date prima del 1970 o nel futuro vengono saltate. Una modifica qui vale per le tracce aggiunte da ora in poi
settings-library-intake-scanned = Data di scansione
    .description = Quando rox ha visto la traccia per la prima volta
settings-library-merge-case = Unisci le varianti di maiuscole
    .description = Rock e rock contano come un solo genere, artista o album, mostrato con la grafia usata dalla maggior parte delle tracce. I file tengono i tag come sono scritti
settings-library-nameless-last = Ordina per ultimi artisti e album sconosciuti
    .description = Nell'ordine per nome, le tracce senza artista dell'album vengono dopo tutti gli artisti con un nome, e le tracce senza album dopo gli album del loro artista. Un genere, compositore o anno mancante fa lo stesso. Disattivato, vengono per prime
settings-library-no-sources = Ancora nessuna sorgente
settings-library-portal-hint = Sostituisci /path/to con la posizione reale della cartella.
settings-library-portal-note = Funziona, ma per una libreria è lento e rox non può sorvegliarne i cambiamenti. Dai a rox la posizione reale della cartella, poi rimuovila e aggiungila di nuovo:
settings-library-portal-title = rox raggiunge questa cartella tramite il portale dei file
settings-library-repair-tags = Ripara i tag...
settings-library-section-names = Nomi e tag
settings-library-section-sources = Sorgenti
settings-library-section-stored-metadata = Metadati salvati
settings-library-section-tempo = Analisi del tempo
settings-library-source-off = Spento
settings-library-source-on = Acceso
settings-library-source-synced = Sincronizzato il { $date }
settings-library-split-genres = Dividi i generi su virgole e barre
    .description = "Dubstep, Trap" e "Drum & Bass / Neurofunk" contano ciascuno come due generi. I punti e virgola dividono sempre. Spento tiene intero un nome con barra, per i tag dove significa un genere solo. I file tengono i tag come sono scritti
settings-library-subsonic-add-note = Funziona con qualsiasi server che parli l'API Subsonic
settings-library-subsonic-add-title = Aggiungi un server Subsonic
settings-library-tempo-auto = Cronometra i nuovi file
    .description = Conta i battiti di ogni file che la sorveglianza aggiunge, una volta assestata la sincronizzazione. Spento, i nuovi file aspettano Analizza i mancanti. Attivarlo propone di cronometrare prima i file che ancora mancano. Dopo vede solo i nuovi arrivi
settings-library-tempo-embed = Scrivi nei file...
settings-library-tempo-enable = Ricava quanto vanno veloci le tracce
    .description = Conta i battiti nelle tracce i cui tag non lo dicono, così la libreria può mostrare e ordinare per tempo. Tutto gira su questa macchina, i numeri vanno nel database della libreria, e i tuoi file restano intatti
settings-library-tempo-progress = Cronometraggio di { $done } su { $total }
settings-library-tempo-progress-start = Calcolo cosa manca
settings-library-tempo-refused = { $count ->
    [one] . rox non è riuscito a contare il battito di 1 traccia, quindi Analizza i mancanti la lascia stare
   *[other] . rox non è riuscito a contare il battito di { $count } tracce, quindi Analizza i mancanti le lascia stare
}
settings-library-tempo-retry = Riprova le rifiutate
settings-library-tempo-status-measured = { $measured ->
    [one] Tutte le { $total } tracce scansionate hanno un tempo, { $measured } ricavata da rox
   *[other] Tutte le { $total } tracce scansionate hanno un tempo, { $measured } ricavate da rox
}
settings-library-tempo-status-measured-some = { $covered } di { $total } tracce scansionate hanno un tempo, { $measured } ricavate da rox
settings-library-tempo-status-none = { $total ->
    [one] L'unica traccia scansionata non dice a che velocità va. Analizza i mancanti lo ricava
   *[other] Nessuna delle { $total } tracce scansionate dice a che velocità va. Analizza i mancanti lo ricava
}
settings-library-tempo-status-partial = { $covered } di { $total } tracce scansionate hanno un tempo, { $measured } ricavate da rox. Analizza i mancanti si occupa delle altre { $missing }
settings-library-tempo-status-tagged = Tutte le { $total } tracce scansionate hanno un tag di tempo
settings-library-tempo-status-tagged-some = { $covered } di { $total } tracce scansionate hanno un tag di tempo
settings-library-unreachable-tip = rox non raggiunge questa cartella. I suoi brani restano nella libreria, ma non suoneranno finché non torna.
settings-library-watch-folders = Sorveglia le cartelle
    .description = Fai entrare nella libreria i file aggiunti, modificati ed eliminati mentre succede, senza una riscansione manuale
settings-library-write-stored = Scrivi nei file ciò che è salvato
    .description = Le impostazioni di salvataggio valgono dalla prossima scrittura, quindi ciò che è stato salvato prima di passare a Tag è solo in rox. Questo scrive nei file i testi, i guadagni, le descrizioni e i tempi che rox ha, dove altri lettori possono leggerli. Niente viene ricalcolato
settings-show-readings = Mostra le letture
    .description = Aggiunge la lettura romanizzata dopo un nome in una grafia che questo alfabeto non sa pronunciare: 秋ノ風 (Aki no kaze). La lettura è il nome di ordinamento del nome, quindi un nome senza, o un nome latino, non ne mostra
settings-track-leading-zero = Zero iniziale nei numeri di traccia
    .description = Mostra 01 dove il tag dice 1, ovunque compaia un numero di traccia

## Settings: MCP
settings-mcp-client-config = Configurazione client
    .description = Incollala nella lista dei server di un client MCP (Claude Code, Claude Desktop, o qualsiasi altro) per lasciargli chiedere a rox della libreria, di cosa sta suonando e del trasporto. rox deve essere in esecuzione; gli strumenti girano sul suo socket di controllo
settings-mcp-enable = Attiva il server MCP
    .description = Rispondi alle chiamate di strumento dai client MCP connessi. Il proxy controlla questa opzione a ogni chiamata, quindi mentre è spenta i client vengono rifiutati con la motivazione; la configurazione qui sotto si può preparare comunque
settings-mcp-plugins = Lascia usare i plugin ai client MCP
    .description = Permetti ai client connessi di sfogliare e cercare nei plugin e di eseguire le azioni che dichiarano. Ciò che un plugin risponde arriva al modello così com'è, e un'azione agisce sul servizio del plugin come se fosse scelta da un menu. Ogni azione eseguita da un client mostra un avviso

## Settings: ML models
settings-mlmodels-checking = Controllo in corso...
settings-mlmodels-choose-file = Scegli un file
settings-mlmodels-custom-description-empty = Indica a rox un checkpoint PANNs CNN10 tuo, in safetensors. Viene letto dov'è e prende il nome dal suo hash, così un secondo checkpoint descrive la libreria a parte invece di riusare le coordinate del primo
settings-mlmodels-download-failed = Non è stato possibile scaricare { $label }: { $reason }
settings-mlmodels-downloading = Scaricamento di { $label }: { $done } di { $total }
settings-mlmodels-stopping = Interruzione del download di { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = Non è stato possibile scaricare il dizionario: { $reason }
settings-dictionary-downloading = Scaricamento del dizionario: { $done } di { $total }
settings-dictionary-heading = Romanizzazione
settings-dictionary-stopping = Interruzione del download del dizionario
settings-mlmodels-fallback-model = modello
settings-mlmodels-fallback-the-model = Il modello
settings-mlmodels-kind-custom = Personalizzato
settings-mlmodels-kind-recommended = Consigliato
settings-mlmodels-pass-stopped = L'ultima passata si è fermata: { $reason }
settings-mlmodels-weights-file = File dei pesi

## Settings: playback
settings-playback-continuation-continue = Continua
    .description = Vai avanti nella lista da cui sei partito, poi il resto della libreria dietro. Riproduci un album da metà di una vista e la vista va avanti
settings-playback-continuation-off = Spento
    .description = Niente riempie di nuovo la coda; la riproduzione si ferma alla fine
settings-playback-continuation-weighted = Ponderato
    .description = Pesca da tutta la libreria, prima quello che non hai mai riprodotto e per ultimo quello che hai sentito di recente
settings-playback-keep-groupings = Tieni insieme i raggruppamenti
    .description = Le tracce di un album con lo stesso raggruppamento suonano una dopo l'altra nell'ordine dell'album, con l'ordine di riproduzione su Casuale o Simili. Per creare un gruppo, seleziona le tracce, modifica i loro tag e assegna lo stesso raggruppamento
settings-playback-grouping-adds = Aggiunta di parte di un raggruppamento
    .description = Un raggruppamento è l'insieme delle tracce di un album con lo stesso tag Raggruppamento. Questo è ciò che entra quando ne aggiungi alcune alla coda o a una playlist e lasci fuori le altre. Riprodurre una traccia non ne aggiunge mai altre
settings-playback-keep-playing = Continua a suonare
    .description = Cosa suona quando la coda finisce. Ciò che sceglie entra nella timeline come tutto il resto, dove puoi vederlo e toglierlo. Con l'Ordine di riproduzione su Simili continua a trovare tracce che suonano come quella da cui sei partito, qualunque sia questa scelta
    .keywords = continua riempi automatico coda
settings-playback-resume-long = Riprendi le tracce lunghe
    .description = Riprende una traccia lunga da dove l'hai lasciata: un mix, un podcast, un audiolibro. Una traccia ascoltata fino alla fine riparte dall'inizio la volta successiva, come una che riporti all'inizio
settings-playback-resume-minutes = Lunga significa almeno
    .description = Le tracce più corte ripartono sempre dall'inizio
settings-playback-live-buffer = Buffer della diretta
    .description = Quanto indietro si può riavvolgere una stazione. La connessione resta aperta durante una pausa e continua a riempire il buffer, così alla ripresa riparti da dove ti sei fermato invece che dalla diretta. Dodici ore sono l'infinito pratico: niente che tu lasci acceso in una volta sola arriva a riempirle.
settings-playback-live-buffer-memory = Circa { $low } a 128 kbps, { $high } a 320 kbps.
settings-playback-live-buffer-playing = Stazione in riproduzione: circa { $size }.
settings-playback-live-buffer-cap = Il buffer si ferma a { $cap } per quanto lunga sia l'impostazione: un decimo della memoria di questa macchina.
settings-playback-read-ahead = Carica le tracce in memoria
    .description = Legge ogni traccia in memoria quando parte, e la successiva prima del suo turno, così una cartella lenta o di rete non interrompe la riproduzione. Usa più o meno la memoria di due tracce.
settings-playback-read-ahead-network = Per le cartelle di rete
settings-playback-read-ahead-always = Sempre
settings-playback-read-ahead-never = Mai
settings-playback-capture-album = Album delle registrazioni
    .description = Cosa dice il tag album di un brano salvato. Vuoto non ne scrive nessuno, così i nomi delle stazioni restano fuori dalle viste per album. %station% ci mette la stazione, e una parola come Radio o Singles sistema i brani su uno scaffale a parte. La stazione e l'URL dello stream vanno sempre nel commento.
settings-playback-capture-buffer-title = Il buffer della diretta è più corto della maggior parte dei brani
settings-playback-capture-buffer-note = È a { $buffer }, e un brano viene salvato solo se alla fine sta ancora tutto nel buffer. { $default } copre quasi tutto quello che passa una stazione.
settings-playback-capture-album-placeholder = Lascia vuoto
settings-playback-capture-choose = Scegli cartella...
settings-playback-capture-enable = Salva i brani dalle sorgenti in streaming
    .description = Scrive nella cartella delle registrazioni ogni brano che uno stream riproduce dall'inizio alla fine, così com'è, con i tag della stazione e la copertina accanto quando se ne trova una
settings-playback-capture-caveat = I confini tra i brani arrivano dai titoli che la stazione annuncia, e quelli sono sfasati di qualche secondo rispetto all'audio, quindi una registrazione può contenere la coda del brano precedente. Un brano più lungo del buffer dal vivo non viene mai salvato, così un podcast o un mix resta in onda.
settings-playback-capture-folder = Cartella delle registrazioni
settings-playback-capture-library = Aggiungi alla libreria
    .description = Rende la cartella di cattura una sorgente della libreria, così i brani salvati compaiono con il resto. Spento li toglie dalla libreria, non dal disco.
settings-playback-capture-library-held = Già nella libreria tramite { $source }
settings-playback-capture-pattern = Nomi delle registrazioni
    .description = Come viene chiamato un brano salvato nella cartella delle registrazioni. Una / crea una cartella, così l'impostazione predefinita archivia una serata di radio per stazione invece di ammucchiare tutto. L'estensione viene dallo stream.
settings-playback-capture-pattern-date = %date% è il giorno in cui il brano è stato salvato, come 2026-09-18.
settings-playback-capture-pattern-preview = Anteprima: { $name }
settings-playback-capture-pattern-station = %station% è il nome della stazione, e %album% dice la stessa cosa.
settings-playback-capture-pattern-source = %source% è il tipo di sorgente da cui arriva il flusso, così un tipo nuovo finisce in una cartella tutta sua.
settings-playback-section-capture = Registrazione
settings-playback-play-order = Ordine di riproduzione
    .description = Come sono disposte le tracce già in coda mentre il casuale è attivo. Il pulsante casuale del trasporto lo attiva e disattiva; questo decide cosa fa una volta attivo. I brani che metti in coda tu restano davanti, nell'ordine in cui li hai messi
settings-playback-rating-scale = Scala di valutazione
    .description = Stelle per un clic veloce, mezze stelle per un passo intermedio, 0-10 a mezzi passi per punteggi da recensione più fini
settings-playback-rating-scale-half-stars = Mezze stelle
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Stelle
settings-playback-restore-last-session = Ripristina l'ultima sessione
    .description = Parti con la coda di riproduzione come l'hai lasciata, in pausa sulla traccia che suonava e nel punto in cui era. Le tracce in coda fuori dalle cartelle della tua libreria non si possono ripristinare ed escono dall'ordine
settings-playback-section-queue = Coda
settings-playback-section-transitions = Transizioni
settings-playback-section-notifications = Notifiche
settings-playback-section-streaming = Streaming
settings-playback-section-files = File
settings-playback-section-ratings = Valutazioni
settings-playback-section-stepping = Passo
settings-playback-step = Dimensione del passo
    .description = Di quanto una pressione di un tasto passo sposta la testina
settings-playback-step-preview = Anteprima del passo
    .description = Per quanto suona un passo in pausa, così senti dove è finito
settings-playback-speed = Velocità
    .description = Quanto veloce suona la coda. Una stazione suona sempre a velocità normale
settings-playback-keep-pitch = Mantieni l'intonazione
    .description = Suona più veloce o più lento all'intonazione della registrazione. Se disattivato, l'intonazione segue la velocità: più veloce suona più acuto, più lento più grave
settings-playback-pitch = Intonazione
    .description = Alza o abbassa l'intonazione in semitoni, fino a un'ottava in ogni direzione, senza cambiare la velocità. Se Mantieni l'intonazione è disattivato, si aggiunge al cambiamento dato dalla velocità
settings-playback-shuffle-random = Casuale
    .description = Il casuale che tutti intendono con la parola. Quello che arriva suona senza un ordine particolare
settings-playback-shuffle-similar = Simili
    .description = Prima i più vicini per suono: ciò che arriva è ordinato per quanto assomiglia alla traccia che suonava all'attivazione, e riordinato a ogni salto. Le tracce di un plugin continuano ad arrivare dalla sua radio. Serve la libreria descritta nella pagina Libreria, o un plugin con una radio
settings-playback-shuffle-albums = Album
    .description = Album in ordine sparso, ciascuno per intero nell'ordine delle sue tracce. L'album in riproduzione finisce per primo, e una coda che si svuota si riempie di un album intero alla volta
settings-playback-unrated-dots = Punti per le non valutate
    .description = Segna le stelle vuote con un punto tenue invece di lasciarle vuote

## Settings: plugins
settings-plugins-enable = Attiva i plugin
    .description = Lascia girare i plugin nella cartella dei plugin. Ognuno ha comunque il suo interruttore qui sotto e gira in una sandbox, a meno che la sua riga dica che è fuori sandbox o non in sandbox su questo sistema
settings-plugins-intro = Un plugin è un file .roxp nella cartella dei plugin, o una cartella mentre lo scrivi. Niente parte finché non lo attivi, e uno che cambia sul disco si spegne finché non lo riattivi
settings-plugins-install = Installa
settings-plugins-reveal = Mostra cartella
settings-plugins-guide = Guida ai plugin
settings-plugins-empty = Ancora nessun plugin. Installane uno o metti un .roxp nella cartella dei plugin
settings-plugins-installed = { $name } installato
settings-plugins-standing-missing = Mancante
settings-plugins-standing-failed = Non riuscito
settings-plugins-standing-changed = Cambiato sul disco
settings-plugins-standing-stopped = Fermato dopo crash ripetuti
settings-plugins-standing-needs = Richiede { $programs }
settings-plugins-failed-title = Questo plugin non può girare
settings-plugins-sync-failed = L'ultima sincronizzazione non è riuscita
settings-plugins-untranslated-title = Alcune delle sue traduzioni sono state escluse
settings-plugins-scrobble = Scrobbla gli ascolti
    .description = Invia ai tuoi servizi di scrobbling ciò che questo plugin riproduce. Offerto perché il plugin lo chiede
settings-plugins-favourites = Sincronizza i preferiti
    .description = Un cuore su un brano di un plugin lo aggiunge anche ai preferiti del servizio del plugin, se il plugin lo offre. I cuori di prima dell'attivazione restano dove sono e appaiono pieni a metà finché non ci fai clic
settings-plugins-lookup = Cerca i brani con
    .description = Il plugin che riproduce i brani che la libreria conosce solo per nome, come gli ascolti importati da un servizio di scrobbling. Sceglierne uno in Riproduci da lo imposta anche qui
settings-plugins-lookup-ask = Chiedi
settings-plugins-lyrics = Testi
settings-plugins-lyrics-own = Chiede a questo plugin i testi dei suoi brani prima dei fornitori di testi. Offerto perché il plugin li fornisce
settings-plugins-lyrics-library = Include i testi di questo plugin quando rox cerca i testi di qualsiasi brano. Offerto perché il plugin li fornisce
settings-plugins-lyrics-both = Chiede prima a questo plugin i testi dei suoi brani, e include i suoi testi quando rox cerca quelli di qualsiasi altro. Offerto perché il plugin li fornisce
settings-plugins-metadata = Ricerca dei tag
    .description = Include le corrispondenze di questo plugin quando cerchi i tag di un brano. Offerto perché il plugin le fornisce
settings-plugins-artist = Info sull'artista
    .description = Chiede prima a questo plugin di un artista, e lascia che i fornitori di artisti completino ciò che manca. Offerto perché il plugin le fornisce
settings-plugins-domain-lyrics = testi
settings-plugins-domain-metadata = ricerca dei tag
settings-plugins-domain-artist = info sugli artisti
settings-plugins-developer = Modalità sviluppatore: finché rox resta aperto, una modifica alla cartella di questo plugin viene approvata da sola e lo riavvia. Una modifica al suo manifest lo spegne comunque
settings-plugins-pack = Impacchetta in un .roxp da condividere
settings-plugins-packed = Impacchettato in { $path }
settings-plugins-install-failed = Impossibile installare { $file }
settings-plugins-pack-failed = Impossibile impacchettare { $name }
settings-plugins-pack-renderer = Impacchetta in un .roxr da condividere
package-wrong-file-plugin = Questo è un plugin. Un plugin si distribuisce come file .roxp con un manifesto plugin.json.
package-wrong-file-renderer = Questo è un renderer. Un renderer si distribuisce come file .roxr con un manifesto renderer.json.
package-wrong-folder-plugin = Questo è un plugin. La sua cartella va nella cartella dei plugin e contiene un manifesto plugin.json.
package-wrong-folder-renderer = Questo è un renderer. La sua cartella va nella cartella dei renderer e contiene un manifesto renderer.json.
package-wrong-place-plugin = Questo è un plugin. Il suo file .roxp va nella cartella dei plugin.
package-wrong-place-renderer = Questo è un renderer. Il suo file .roxr va nella cartella dei renderer.
plugin-error-unreadable = Impossibile leggere { $file }: { $reason }
plugin-error-not-plain = { $file } non è un file normale
plugin-error-too-large = { $file } supera { $max } byte
plugin-error-json = { $file } non è JSON valido: { $detail }
plugin-error-not-utf8 = { $file } non è testo UTF-8
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: «{ $id }» non è un id di renderer valido
   *[plugin] { $file }: «{ $id }» non è un id di plugin valido
}
plugin-error-api = { $file } chiede l'API { $api }, e questo rox supporta da { $min } a { $max }
plugin-error-rule = Il manifesto viola una regola: { $detail }
plugin-error-no-interpreter = L'interprete { $interpreter } non è stato trovato
plugin-error-no-build = Non c'è una build per { $platform }
plugin-error-entry-leaves = Il percorso di avvio «{ $path }» esce dalla cartella del plugin
plugin-error-icon-leaves = Il percorso dell'icona «{ $path }» esce dalla cartella del plugin
plugin-error-entry-missing = Manca il file di avvio { $path }
plugin-error-icon-missing = Manca l'icona { $path }
plugin-error-icon-not-svg = L'icona { $path } non è un file .svg
plugin-error-icon-too-large = L'icona { $path } supera { $kib } KiB
plugin-error-icon-unreadable = Impossibile leggere l'icona { $path }: { $reason }
plugin-error-icon-embeds-image = L'icona { $path } incorpora un'immagine, cosa che un'icona non può fare
plugin-error-action-icon = Azione { $action }: { $reason }
plugin-error-package-symlink = Il pacchetto è un collegamento simbolico
plugin-error-folder-symlink = La cartella è un collegamento simbolico
plugin-error-held-folder = { $kind ->
    [renderer] La cartella { $holder } contiene già il renderer { $id }
   *[plugin] La cartella { $holder } contiene già il plugin { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } contiene già il renderer { $id }
   *[plugin] { $holder } contiene già il plugin { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] La cartella si chiama { $folder } ma contiene il renderer { $id }
   *[plugin] La cartella si chiama { $folder } ma contiene il plugin { $id }
}
plugin-error-reserved = La cartella contiene { $name }/, un nome riservato alle firme
plugin-error-hash = Impossibile leggere la cartella per verificarla: { $detail }
plugin-error-not-a-package = Non è un file .roxp o .roxr
plugin-error-not-readable = Non è un pacchetto che rox sa leggere
plugin-error-no-manifest = Il pacchetto non contiene { $file }
plugin-error-not-at-top = { $file } deve stare nella radice del pacchetto, non dentro { $folder }/
plugin-error-archive = Impossibile aprire il pacchetto: { $detail }
previews-from = Schermate di { $name }
previews-thumb-tip = Schermate di { $name }. Fai clic per vederle più grandi
previews-window-title = Schermate: { $name }
previews-count = { $at } di { $count }
previews-previous = Precedente
previews-next = Successiva
previews-close = Chiudi
previews-failed = Impossibile mostrare questa schermata. Il motivo è nella finestra della console
previews-packed = Impacchettato in { $path }, con { $count ->
    [one] una schermata
   *[other] { $count } schermate
} ({ $size })
previews-export-title = Esporta «{ $name }»
previews-export-title-unnamed = Esporta questo spazio di lavoro
previews-export-body = Nel file può andare una schermata, così chi lo apre vede l'aspetto prima di applicarlo. Mostra la finestra principale com'è adesso.
previews-export-capture = Esporta con una schermata
previews-export-plain = Esporta senza
previews-export-both = Una per ogni tema
previews-export-caption-light = Didascalia chiara
previews-export-caption-dark = Didascalia scura
previews-export-caption-placeholder = Una riga sotto l’immagine
previews-export-failed = Impossibile catturare la finestra
previews-exported = { $name } esportato con { $count ->
    [one] una schermata
   *[other] { $count } schermate
}
settings-plugins-synced = Raccolte sincronizzate
settings-plugins-synced-none = Ancora niente di sincronizzato. Attiva la sincronizzazione di una raccolta nel browser della fonte del plugin
settings-plugins-sync-now = Sincronizza ora
settings-plugins-library = Nella libreria
settings-plugins-library-all = Tutte le sue tracce
settings-plugins-library-saved = Aggiunte una alla volta
settings-plugins-show-in-library = Mostra nella libreria
settings-plugins-card-title = Attivare "{ $name }"?
settings-plugins-card-purpose-renderer = Disegna in un pannello Renderer, in un target di rendering su una tela o nello sfondo.
settings-plugins-card-listed-as = elencato come "{ $label }"
settings-plugins-card-description = Descrizione dell'autore
package-card-from-author = Dall'autore
settings-plugins-card-not-sandboxed = Senza sandbox: gira con i tuoi permessi e può leggere e modificare i tuoi file, usare la rete e raggiungere il tuo desktop e gli altri tuoi programmi.
settings-plugins-card-sandboxed = In una sandbox: non può leggere i tuoi file né usare la rete.
settings-plugins-card-sandboxed-network = In una sandbox: non può leggere i tuoi file. Può raggiungere qualsiasi computer in rete.
settings-plugins-card-sandboxed-hosts = In una sandbox: non può leggere i tuoi file e raggiunge solo gli indirizzi elencati qui sotto.
settings-plugins-card-sandboxed-folders = In una sandbox: non può usare la rete e legge solo le cartelle elencate qui sotto.
settings-plugins-card-sandboxed-folders-hosts = In una sandbox: legge solo le cartelle e raggiunge solo gli indirizzi elencati qui sotto.
settings-plugins-card-sandboxed-folders-network = In una sandbox: legge solo le cartelle elencate qui sotto. Può raggiungere qualsiasi computer in rete.
settings-plugins-card-sandboxed-uses = Può usare la scheda grafica e una cartella di cache tutta sua.
settings-plugins-card-sandboxed-uses-plugin = Può tenere file in una cartella di dati tutta sua.
settings-plugins-card-unconfined = Il suo manifest chiede di girare fuori dalla sandbox.
settings-plugins-card-host = Su questo sistema rox non ha una sandbox per i renderer.
settings-plugins-card-host-plugin = Su questo sistema rox non ha una sandbox per i plugin.
settings-plugins-card-no-sandbox-kernel = rox non può metterlo in una sandbox su questo sistema: il kernel non ha Landlock.
settings-plugins-card-no-sandbox-off = rox non può metterlo in una sandbox su questo sistema: Landlock è disattivato nel kernel.
settings-plugins-card-no-sandbox-seccomp = rox non può metterlo in una sandbox su questo sistema: il kernel non sa filtrare ciò che un programma gli chiede.
settings-plugins-card-no-sandbox-failed = rox non è riuscito a metterlo in una sandbox: { $error }. Finché non chiudi rox, attivarlo lo fa girare così.
settings-plugins-card-asks = Chiede
settings-plugins-card-ask-network = La rete
settings-plugins-card-ask-network-note = Qualsiasi computer, su internet, nella tua rete locale o questo. Il tuo desktop e il suo bus di sessione restano fuori portata.
settings-plugins-card-ask-library = Le cartelle della tua libreria
settings-plugins-card-ask-folders = Le tue cartelle: { $folders }
settings-plugins-card-ask-read-note = Solo lettura: non può modificarle.
settings-plugins-card-ask-interpreter = Il suo interprete, fuori dalle cartelle di sistema
settings-plugins-card-ask-interpreter-note = Per leggerlo ed eseguirlo: { $paths }
settings-plugins-card-gaps = Il kernel di questo sistema non può impedirgli di
settings-plugins-card-gap-signals = Inviare segnali a rox e agli altri tuoi programmi
settings-plugins-card-gap-truncate = Svuotare file che puoi modificare
settings-plugins-card-gets = Avrà accesso a
settings-plugins-card-gets-loose = Da rox riceve anche
settings-plugins-card-gets-signals = I segnali della musica e la posizione di riproduzione
settings-plugins-card-gets-pointer = Il tuo puntatore, mentre è sopra la sua immagine: movimenti, clic e scorrimenti
settings-plugins-card-gets-wanted = Segnali che chiede a rox di ricavare dalla musica
settings-plugins-card-gets-wanted-note = Misure come i bassi, il livello o una cassa. rox propone di aggiungere quelli che non hai e non aggiunge nulla senza il tuo consenso.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } segnale
   *[other] { $count } segnali
}
settings-plugins-card-gets-palette = I colori del tuo tema
settings-plugins-card-gets-palette-note = Seguono la copertina mentre i colori del brano sono attivi.
settings-plugins-card-gets-cover = La copertina del brano in riproduzione
settings-plugins-card-gets-spectrum = Lo spettro della musica e il tempo del brano in riproduzione
settings-plugins-card-gets-spectrum-note = Quanto è forte ogni frequenza, mai il suono stesso. Il tempo viene dai tag del brano o dall'analisi di rox.
settings-plugins-card-gets-tags = I tag del brano in riproduzione
settings-plugins-card-gets-tags-note = Titolo, artista, album, artista dell'album, genere, data, numeri di traccia e di disco, e durata.
settings-plugins-card-adds = Cosa aggiunge a rox
settings-plugins-card-adds-source = Una fonte da sfogliare e ascoltare
settings-plugins-card-adds-source-note = { $label }: rox la sfoglia, la cerca, la sincronizza e la riproduce tramite il plugin.
settings-plugins-card-adds-scrobbles = Lo scrobbling di ciò che riproduce
settings-plugins-card-adds-scrobbles-note = Ai tuoi servizi di scrobbling, finché Scrobbla gli ascolti è attivo per lui.
settings-plugins-card-adds-lyrics = Testi per i suoi brani
settings-plugins-card-adds-lyrics-note = rox li chiede solo quando li attivi.
settings-plugins-card-adds-favourites = Preferiti sul suo servizio
settings-plugins-card-adds-favourites-note = Un cuore su uno dei suoi brani lo aggiunge ai preferiti anche lì, quando attivi Sincronizza i preferiti.
settings-plugins-card-adds-ratings = Valutazioni sul suo servizio
settings-plugins-card-adds-ratings-note = I suoi brani mostrano la valutazione che ha il suo servizio, e una valutazione che dai viene salvata lì.
settings-plugins-card-adds-plays = Ascolti sul suo servizio
settings-plugins-card-adds-plays-note = Viene avvisato quando un suo brano inizia e quando conta come ascolto, finché Scrobbla gli ascolti è attivo per lui.
settings-plugins-card-adds-play-counts = Conteggi degli ascolti dal suo servizio
settings-plugins-card-adds-play-counts-note = I suoi brani mostrano quante volte il suo servizio li ha riprodotti e quando l'ultima volta, al posto del conteggio di rox. La cronologia e le statistiche tengono gli ascolti di rox.
settings-plugins-card-adds-playlists = Playlist sul suo servizio
settings-plugins-card-adds-playlists-note-read-only = Le playlist del suo servizio compaiono in Playlist per ascoltarle. rox non le modifica.
settings-plugins-card-adds-playlists-note = Le playlist del suo servizio compaiono in Playlist, e queste modifiche fatte in rox arrivano lì: { $edits }
settings-plugins-card-playlists-create = creare playlist
settings-plugins-card-playlists-rename = rinominare
settings-plugins-card-playlists-items = cambiare le loro tracce
settings-plugins-card-playlists-delete = eliminare
settings-plugins-card-adds-actions = Voci nei menu di rox
settings-plugins-card-adds-panels = Pannelli in Aggiungi pannello
settings-plugins-card-adds-panels-note = { $panels }, fatti con i pannelli di rox
settings-plugins-card-panel-runs = Comandi che { $panel } può eseguire
settings-plugins-card-adds-providers = Per qualsiasi brano della tua libreria: { $domains }
settings-plugins-card-adds-providers-note = rox chiede solo quando attivi ciascuno.
settings-plugins-card-programs = Programmi che usa
settings-plugins-card-program-found = Trovato su questo computer
settings-plugins-card-program-missing = Non è nel PATH di questo computer
settings-plugins-card-starts-as = Lo avvia così
settings-plugins-card-grant-signals = Segnali della musica
settings-plugins-card-grant-pointer = Puntatore
settings-plugins-card-grant-wanted = Segnali da ricavare
settings-plugins-card-grant-palette = Colori del tema
settings-plugins-card-grant-cover = Copertina
settings-plugins-card-grant-spectrum = Spettro e tempo
settings-plugins-card-grant-tags = Tag del brano
settings-plugins-card-grant-network = Rete
settings-plugins-card-grant-library = Cartelle della libreria
settings-plugins-card-grant-folders = Le tue cartelle
settings-plugins-card-changed = Cambiato dall'ultima volta che l'hai attivato
settings-plugins-card-unchanged = Il manifesto non è cambiato. Sono cambiati dei file del plugin.
settings-plugins-change-entry = Si avvia in un altro modo
settings-plugins-switch-on = Attiva
settings-plugins-remove-title = Rimuovere "{ $name }"?
settings-plugins-remove-body = Se ne vanno i suoi brani, le raccolte sincronizzate e le impostazioni, e viene spento. Resta installato e in questo elenco.
settings-plugins-remove-body-missing = Se ne vanno i suoi brani, le raccolte sincronizzate e le impostazioni. Non è già più nella cartella dei plugin, quindi non comparirà più qui.
settings-plugins-remove-tip = Rimuovi i suoi brani e le impostazioni, e spegnilo
settings-plugins-remove-missing-tip = Rimuovi i suoi brani e le impostazioni
settings-plugins-uninstall = Disinstalla
settings-plugins-uninstall-tip = Disinstalla e sposta i suoi file nel cestino di sistema
settings-plugins-uninstall-title = Disinstallare "{ $name }"?
settings-plugins-uninstall-body = Se ne vanno i suoi brani, le raccolte sincronizzate e le impostazioni, e la sua cartella finisce nel cestino di sistema.
settings-plugins-uninstall-package-body = Se ne vanno i suoi brani, le raccolte sincronizzate e le impostazioni, e il suo file .roxp finisce nel cestino di sistema.
settings-plugins-uninstall-data = I file che ha salvato restano in { $path }.
settings-plugins-uninstall-failed = Non è stato possibile spostare i suoi file nel cestino, quindi è ancora installato
settings-plugins-renderers-intro = Un renderer è un file .roxr nella cartella dei renderer, o una cartella mentre lo scrivi. Disegna in un pannello Renderer, in un target di rendering o nello sfondo. Niente gira finché non lo attivi, e poi solo mentre è sullo schermo
settings-plugins-renderers-empty = Ancora nessun renderer. Installa un .roxr o metti la cartella di un renderer nella cartella dei renderer
settings-plugins-renderers-guide = Guida ai renderer
settings-plugins-card-unchanged-renderer = Il manifesto non è cambiato. Sono cambiati dei file del renderer.
settings-plugins-card-sandbox-changed = Quello che rox può imporre su questo sistema è cambiato dall'ultima volta che l'hai attivato.
settings-plugins-card-interpreter-moved = Il suo interprete si trova in un altro percorso rispetto all'ultima volta che l'hai attivato.
settings-plugins-card-kind-renderer = Renderer
settings-plugins-card-kind-plugin = Plugin
settings-plugins-card-kind-plugin-roles = Plugin: { $roles }
settings-plugins-card-role-source = Sorgente
settings-plugins-card-role-panels = Pannelli
settings-plugins-card-role-providers = Provider
settings-plugins-card-more = Altro
settings-plugins-card-less = Meno
settings-plugins-card-mark-new = Nuovo
settings-plugins-card-mark-removed = Rimosso
settings-plugins-card-mark-changed = Cambiato
settings-plugins-card-why-manifest = Il suo manifesto è cambiato, ma non in ciò che chiede: la descrizione, la versione o un altro dettaglio.
settings-plugins-change-capability = Capacità: { $name }
settings-plugins-change-program-item = Programma: { $program }
settings-plugins-change-scrobble = Scrobblare ciò che riproduce
settings-plugins-change-action = Azione: { $label }
settings-plugins-change-offers = Offre { $domain } per la tua libreria
settings-plugins-change-unconfined = Girare fuori dalla sandbox
settings-plugins-folder-music = Musica
settings-plugins-folder-pictures = Immagini
settings-plugins-folder-videos = Video
settings-plugins-folder-documents = Documenti
settings-plugins-folder-downloads = Scaricati
settings-plugins-tier-unconfined = Fuori sandbox
settings-plugins-tier-sandboxed = In una sandbox
settings-plugins-tier-sandboxed-asks = In una sandbox, chiede { $what }
settings-plugins-tier-not-here = Senza sandbox su questo sistema
settings-plugins-tier-asks = Chiede { $what }
settings-plugins-tier-network = la rete
settings-plugins-tier-library = la tua libreria
settings-plugins-standing-sandbox-changed = Spento: la sandbox è cambiata
settings-plugins-card-ask-hosts = { $count ->
    [one] Accesso alla rete solo per questo indirizzo
   *[other] Accesso alla rete solo per questi indirizzi
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } indirizzo
   *[other] { $count } indirizzi
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = qualsiasi indirizzo come nome.{ $parent }
settings-plugins-card-host-private = un computer della tua rete
settings-plugins-card-host-plain = HTTP semplice, non cifrato
settings-plugins-card-gap-hosts = Raggiungere indirizzi che non nomina: questo sistema non può dargli una rete tutta sua
settings-plugins-card-gap-store = Leggere tutto ciò che si trova in /nix/store, compresi i dotfile che Home Manager tiene lì: rox non è riuscito a chiedere a Nix quali programmi sono installati
settings-plugins-card-gaps-windows = Windows non può impedirgli di
settings-plugins-card-gaps-system = Questo sistema non può impedirgli di
settings-plugins-card-gap-registry-windows = Leggere il registro, dove Windows e i tuoi programmi tengono le loro impostazioni
settings-plugins-card-gap-drives-windows = Leggere e modificare qualsiasi cosa su un'unità formattata FAT o exFAT, come molte chiavette USB e schede di memoria
settings-plugins-card-ask-network-note-windows = Qualsiasi computer su internet o nella tua rete locale. I programmi di questo computer e il tuo desktop restano fuori portata.
settings-plugins-card-no-sandbox-permissions-windows = rox non può metterlo in una sandbox su questo sistema: la cartella dei dati di rox si trova su un'unità che non conserva permessi, come FAT o exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox non può metterlo in una sandbox su questo sistema: la cartella dei dati di rox si trova su un'unità di rete.
settings-plugins-card-ask-picked = Una cartella che scegli nelle sue impostazioni
settings-plugins-card-ask-picked-note = { $fields }. Sola lettura: non può modificare la cartella. Sceglierne un'altra nella pagina Plugin lo riavvia con quella.
settings-plugins-card-grant-hosts = Indirizzi che raggiunge
settings-plugins-card-grant-picked = Una cartella a tua scelta
settings-plugins-card-now-sandboxed = Ora gira nella sandbox. L'hai attivato quando i plugin giravano con i tuoi permessi.
settings-plugins-tier-hosts = { $count ->
    [one] un indirizzo
   *[other] { $count } indirizzi
}
settings-plugins-tier-picked = una cartella a tua scelta
settings-plugins-card-sends-listed = Cosa potrebbe inviare lì: { $what }.
settings-plugins-card-sends-any = Cosa potrebbe inviare a qualsiasi computer: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = il contenuto delle cartelle della tua libreria
settings-plugins-card-sends-folders = { $count ->
    [one] il contenuto della tua cartella { $folders }
   *[other] il contenuto delle tue cartelle { $folders }
}
settings-plugins-card-sends-picked = il contenuto della cartella che scegli nelle sue impostazioni
settings-plugins-card-sends-settings = ciò che imposti nelle sue impostazioni nella pagina Plugin
settings-plugins-card-sends-settings-secret = ciò che imposti nelle sue impostazioni nella pagina Plugin, comprese le password che scrivi lì
settings-plugins-card-sends-browsing = ciò che apri, cerchi, ascolti e tieni in { $name }
settings-plugins-card-sends-unknown = artista e titolo dei brani che non sono nella tua libreria e che rox cerca in { $name }
settings-plugins-card-sends-action-params = ciò che compili quando usi le voci di menu che aggiunge
settings-plugins-card-sends-lyrics = artista, titolo, album e durata dei brani di cui rox cerca i testi, finché il suo interruttore Testi è attivo
settings-plugins-card-sends-tags = artista, titolo, album e durata dei brani di cui cerchi i tag, finché il suo interruttore Ricerca dei tag è attivo
settings-plugins-card-sends-artists = gli artisti che mostra un pannello biografia, finché il suo interruttore Info sull'artista è attivo
settings-plugins-card-sends-cover = la copertina del brano in riproduzione
settings-plugins-card-sends-signals = i segnali della musica e la posizione di riproduzione
settings-plugins-card-sends-spectrum = lo spettro della musica e il tempo del brano in riproduzione
settings-plugins-card-sends-playing-tags = i tag del brano in riproduzione
settings-plugins-card-sends-palette = i colori del tuo tema
settings-plugins-card-sends-pointer = il tuo puntatore sopra la sua immagine
settings-plugins-card-sends-paths = i percorsi delle sue cartelle, che possono mostrare il tuo nome utente
settings-plugins-refused-title = Ha provato a raggiungere indirizzi che non gli sono permessi
settings-plugins-refused-undeclared = { $target }: il suo manifest non lo nomina
settings-plugins-refused-not-plain = { $target }: dichiarato per HTTPS, chiesto in HTTP semplice
settings-plugins-refused-private = { $target }: porta a un computer della tua rete
settings-plugins-refused-special = { $target }: porta a questo computer o a un indirizzo riservato
settings-plugins-refused-unresolved = { $target }: il nome non si risolve
settings-plugins-picked-granted = La sandbox gli lascia leggere { $path }, e niente accanto.
settings-plugins-picked-unset = Nessuna cartella scelta, quindi non ne legge nessuna.
settings-plugins-picked-relative = Non concessa: scrivi il percorso completo della cartella.
settings-plugins-picked-missing = Non concessa: a quel percorso non c'è nessuna cartella.
settings-plugins-picked-too-wide = Non concessa: è la tua cartella home, una cartella sopra di essa o i dati di rox.
settings-plugins-renderers-unsandboxed-platform = Qui i renderer girano come programmi con i tuoi permessi: rox non ha una sandbox per loro su questo sistema.
settings-plugins-renderers-unsandboxed-kernel = Qui i renderer girano come programmi con i tuoi permessi: la sandbox di rox ha bisogno di Landlock, e questo kernel non ce l'ha.
settings-plugins-renderers-unsandboxed-off = Qui i renderer girano come programmi con i tuoi permessi: la sandbox di rox ha bisogno di Landlock, ed è disattivato nel kernel.
settings-plugins-renderers-unsandboxed-seccomp = Qui i renderer girano come programmi con i tuoi permessi: la sandbox di rox ha bisogno di un kernel che filtri quello che un programma gli chiede, e questo non può.
settings-plugins-renderers-unsandboxed-failed = I renderer girano come programmi con i tuoi permessi finché non chiudi rox: non è riuscito a preparare la sandbox. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Qui i renderer girano come programmi con i tuoi permessi: la cartella dei dati di rox si trova su un'unità che non conserva permessi, come FAT o exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Qui i renderer girano come programmi con i tuoi permessi: la cartella dei dati di rox si trova su un'unità di rete.
settings-plugins-renderer-failed-title = Questo renderer non può girare
settings-plugins-renderer-developer = Modalità sviluppatore: finché rox resta aperto, una modifica alla cartella di questo renderer viene approvata da sola. Una modifica al suo manifest lo spegne comunque
settings-plugins-remove-renderer-body-missing = Se ne vanno le sue impostazioni. Non è già più nella cartella dei renderer, quindi non comparirà più qui.
settings-plugins-remove-renderer-missing-tip = Rimuovi le sue impostazioni
settings-plugins-uninstall-renderer-body = Se ne vanno le sue impostazioni e la cache, e la sua cartella finisce nel cestino di sistema. I pannelli e i target di rendering che lo usano non disegnano più nulla.
settings-plugins-uninstall-renderer-package-body = Se ne vanno le sue impostazioni e la cache, e il suo file .roxr finisce nel cestino di sistema. I pannelli e i target di rendering che lo usano non disegnano più nulla.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Prendere un'impronta del suono e chiedere ad acoustid.org di quale registrazione si tratta; il pulsante di riconoscimento del confronto metadati trova l'edizione anche per un file con tag troppo sbagliati per cercarli
settings-providers-acoustid-key = Chiave AcoustID
settings-providers-acoustid-key-hint = Facoltativa; questa build ha già una chiave sua
settings-providers-acoustid-key-placeholder = Chiave applicazione
settings-providers-artist = Last.fm
    .description = Recupera biografie, statistiche e artisti simili per il pannello biografia, con un ritratto da Deezer; tutto resta nella cartella dati e poi si legge offline
settings-providers-deezer = Deezer
    .description = Cerca copertine su Deezer, fino a 1000 pixel
settings-providers-itunes = iTunes
    .description = Cerca copertine su iTunes; la ricerca dell'editor di copertine mostra i risultati da scegliere prima di impostarne una
settings-providers-lastfm-art = Last.fm
    .description = Cerca copertine su Last.fm
settings-providers-suggest-covers = Suggerisci le copertine mancanti
    .description = Se attivo, rox va online durante la riproduzione: quando un pannello Copertina mostra una traccia il cui album non ha copertina, invia artista e titolo dell'album ai servizi qui sopra e mostra sbiadita la corrispondenza più vicina. Non viene salvato nulla finché non la confermi. Se disattivato, il pannello cerca solo quando lo chiedi
settings-providers-lrclib = LRCLIB
    .description = Recupera i testi mancanti da lrclib.net, sincronizzati quando ci sono
settings-providers-lyrics-intro = I testi vengono cercati online solo quando li chiedi, a meno che «Cerca all'inizio di una traccia» sia attivo
settings-providers-lyrics-on-start = Cerca all'inizio di una traccia
    .description = Se attivo, rox va online durante la riproduzione: ogni volta che inizia una traccia senza testo, lo cerca e salva una corrispondenza sicura, anche senza un pannello Testo aperto. Se disattivato, la riproduzione non cerca mai testi
settings-providers-musicbrainz = MusicBrainz
    .description = Cerca i tag su musicbrainz.org; la ricerca del pannello metadati mostra i risultati da confermare campo per campo prima di scrivere
settings-providers-save-lyrics = Salva i testi recuperati
    .description = Dove viene salvato un foglio recuperato: la cartella dati di rox che tiene pulita la libreria, un .lrc accanto alla traccia, o il tag incorporato
settings-providers-save-lyrics-data-folder = Cartella dati
settings-providers-save-lyrics-sidecar = Sidecar
settings-providers-save-lyrics-tag = Tag
settings-providers-section-artist = Artista
settings-providers-section-cover-art = Copertine
settings-providers-section-lyrics = Testi
settings-providers-section-metadata = Metadati

## Settings: shader
settings-shader-backdrop-all-windows = Tutte le finestre
    .description = Ombreggia lo sfondo di ogni finestra: impostazioni, editor, dialoghi, pannelli staccati. Spento lo tiene sulle finestre dello spazio di lavoro
settings-shader-backdrop-enabled = Shader di sfondo
    .description = Fa girare uno shader WGSL reattivo alla musica sopra lo sfondo di copertina, sotto ogni pannello. Fa parte dello spazio di lavoro, quindi viaggia con il look
settings-shader-backdrop-fallback-name = Sfondo
settings-shader-backdrop-run-idle = Continua da fermo
    .description = Continua a disegnare senza niente in riproduzione. L'animazione resta ferma in ogni caso
settings-shader-compile-error-title = Questo shader non compila
settings-shader-unread-title = Impossibile leggere il file di questo shader
settings-shader-eject-error-title = Impossibile salvare questo shader come file
settings-shader-image-error-title = Impossibile caricare un'immagine di questo shader
settings-shader-unapproved-title = Questo shader è in attesa di approvazione
settings-shader-unapproved-note = Scegli { shader-edit-here } qui sopra per leggerlo. { workspace-dialog-approve-apply } nell'editor lo approva e lo avvia.
settings-shader-legacy-note = Senza niente instradato il pool riempie gli slot nel suo ordine: il primo segnale nello slot 0, il secondo nello slot 1, e così via. La prima route che aggiungi prende il controllo di tutta la mappatura.
settings-shader-overlay-enabled = Shader di overlay
    .description = Fa girare uno shader WGSL reattivo alla musica su tutta la finestra. Vengono offerti solo gli shader che lasciano usabile l'app sotto
settings-shader-scene-covers-window = Questo shader è una scena, quindi copre la finestra invece di disegnarci sopra. Viene da un bundle o da una configurazione più vecchia; la lista qui sopra offre solo shader che lasciano usabile l'app.
settings-shader-screen-all-windows = Tutte le finestre
    .description = Ombreggia anche le finestre figlie: impostazioni, statistiche, equalizzatore, pannelli staccati. Il conto alla rovescia per tornare indietro resta non ombreggiato in ogni caso
settings-shader-screen-fallback-name = Schermo
settings-shader-screen-run-idle = Continua da fermo
    .description = Continua a disegnare senza niente in riproduzione. L'animazione resta ferma in ogni caso. Uno shader che legge il mouse segue il cursore a musica ferma anche senza questo; si ferma solo un paio di secondi dopo il puntatore
settings-shader-section-backdrop = Shader di sfondo
settings-shader-section-overlay = Shader di overlay
settings-shader-signals-block = Segnali
    .description = Quale segnale condiviso riceve ognuno dei sedici slot dello shader
settings-shader-slots-block = Slot
    .description = Ogni slot così come lo riceve lo shader; gli slot senza route sono manopole impostate a mano

## Settings: sources

settings-sources-section-stations = Stazioni radio
settings-sources-stations-find = Trova stazioni...
settings-sources-stations-import = Importa stazioni...
settings-sources-stations-intro = Incolla l'URL di uno stream e premi Invio o Aggiungi. Una stazione senza nome mostra il suo URL
settings-sources-stations-name-placeholder = Nome (facoltativo)
settings-sources-stations-none = Nessuna stazione ancora
settings-sources-stations-url-placeholder = URL dello stream

## Settings: storage
settings-storage-artist-images = Immagini degli artisti
    .description = Ritratti, banner e biografie recuperati per le viste artista (artists/); quelli cancellati vengono recuperati di nuovo alla prossima apertura di una vista
settings-storage-backups = Backup
    .description = Copie delle tue impostazioni e della tua libreria che rox fa prima che un aggiornamento le cambi (backup/), una cartella per ogni versione da cui ha aggiornato. Elimina una cartella quando non pensi più di tornare a quella versione
settings-storage-catalog = Catalogo
    .description = L'indice delle tracce che costruiscono le scansioni: una riga una traccia con i suoi tag, i dettagli del file e gli eventuali intervalli cue, dentro library.db
settings-storage-cover-thumbnails = Miniature delle copertine
    .description = Copertine piccole tenute dopo il primo rendering (thumbs.db); quelle cancellate si ricostruiscono quando rientrano in vista
settings-storage-listening-history = Cronologia di ascolto
    .description = Ogni riproduzione di cui la libreria ha traccia, le sue e tutto quello che un'importazione Last.fm ha portato. È quello che alimenta la colonna delle riproduzioni, la finestra delle statistiche, il pannello cronologia e ogni playlist intelligente che ordina sulle riproduzioni
settings-storage-logs = Log
    .description = Cosa scrive ogni esecuzione per le segnalazioni di bug (logs/rox.log), ruotato a un tetto di dimensione così non cresce mai troppo
settings-storage-looks-layouts = Look e layout
    .description = Il look che l'app sta usando (workspace.json) con i tuoi spazi di lavoro salvati e i file shader estratti accanto. Piccolo, e ogni suo byte è qualcosa che hai impostato tu
settings-storage-lyrics = Testi
    .description = Fogli recuperati e modificati tenuti nell'archivio dell'app (lyrics/), così le cartelle della libreria restano pulite
settings-storage-measured-tempos = Tempi misurati
    .description = I tempi che rox ha contato dall'audio, per le tracce i cui tag non ne hanno; i numeri dei tag non vengono toccati. Cancellarli rimette quelle tracce nella lista di Analizza i mancanti nella pagina Libreria, così un conteggio dei battiti migliorato può sostituire i numeri scritti da una passata più vecchia
settings-storage-model-fallback-this = Questo modello
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Pesi dei modelli
    .description = I modelli scaricati per l'analisi acustica (models/). La pagina Modelli ML è dove si recuperano e si eliminano, una riga un modello
settings-storage-ffmpeg = FFmpeg
    .description = L'FFmpeg che rox ha scaricato per convertire file e riprodurre copertine video (programs/)
settings-storage-models-empty = Modelli
    .description = Niente ha ancora descritto la libreria. Attivare l'analisi acustica nella pagina Libreria riempie questa voce, e ogni modello che ha girato prende una riga qui
settings-storage-music-files = File musicali
    .description = Cosa contengono le cartelle scansionate; i file restano dove sono
settings-storage-none = Nessuno
settings-storage-playlists-history = Playlist e cronologia
    .description = Le tue playlist e i loro membri, cosa hai riprodotto, e le note di genere della libreria. Tutto piccolo accanto al resto di library.db
settings-storage-reclaimable = Spazio recuperabile
    .description = Pagine dentro library.db che le eliminazioni hanno lasciato indietro. Le nuove scritture le riempiono di nuovo, così il file smette di crescere prima di iniziare a rimpicciolirsi
    .keywords = compatta riduci pulisci database
settings-storage-section-acoustic = Descrizioni acustiche
settings-storage-section-app-data = Dati dell'app
settings-storage-section-caches = Cache
settings-storage-section-diagnostics = Diagnostica
settings-storage-section-library = Libreria
settings-storage-section-tempo = Tempo
settings-storage-vectors = Vettori
    .description = Quanto pesa ogni descrizione dentro library.db. Su una libreria già percorsa dalla passata di analisi è la parte più grossa del file, un paio di kilobyte a traccia contro qualche centinaio di byte di tag
settings-storage-waveforms = Forme d'onda
    .description = La striscia dei picchi di ogni traccia, tenuta dopo la prima riproduzione; quelle cancellate si ridecodificano alla riproduzione successiva

## Settings: workspace
settings-workspace-apply-failed = Impossibile applicare { $name }
settings-workspace-assets-add-failed = Impossibile aggiungere { $file }
settings-workspace-assets-adding = Aggiunta in corso...
settings-workspace-assets-font-too-large = Questo carattere supera { $size } MB, il massimo che rox carica
settings-workspace-assets-hint = I file salvati ed esportati con lo spazio di lavoro. Gli shader leggono qui le loro immagini, e un carattere aggiunto qui entra nell'elenco dei caratteri della pagina Aspetto
settings-workspace-assets-kind-font = Caratteri
settings-workspace-assets-kind-image = Immagini
settings-workspace-assets-reveal = Mostra cartella
settings-workspace-assets-too-many-fonts = Questo spazio di lavoro ha già tutti i caratteri che rox carica
settings-workspace-assets-unknown-kind = Uno spazio di lavoro può contenere qui immagini e caratteri (TTF, OTF). Un SVG va nella sezione Icone, al posto di un'icona integrata
settings-workspace-icons-doesnt-parse = { $file } non si legge come SVG
settings-workspace-icons-embeds-image = { $file } incorpora un'immagine, e un'icona non può contenerne
settings-workspace-icons-edit = Modifica icone
settings-workspace-icons-filter = Filtra icone
settings-workspace-icons-hint = Disegna qualsiasi icona integrata con un tuo SVG. Salvare o esportare lo spazio di lavoro la include
settings-workspace-icons-none = Nessuna icona corrisponde
settings-workspace-icons-none-replaced = Nessuna icona sostituita
settings-workspace-icons-not-replaceable = { $name } non è un'icona che uno spazio di lavoro può sostituire
settings-workspace-icons-not-svg = { $file } non è un file .svg
settings-workspace-icons-off = Icone dello spazio di lavoro è spento in Aspetto. Fuori da questa pagina, rox disegna le icone integrate
settings-workspace-icons-replace = Sostituisci
settings-workspace-icons-replaced = Sostituite
settings-workspace-icons-reset = Ripristina
settings-workspace-icons-too-large = { $file } supera { $kib } KiB
settings-workspace-icons-unreadable = Impossibile leggere { $file }: { $reason }
settings-workspace-icons-unsaved = Impossibile tenere { $file }: { $reason }
settings-workspace-card-author = Autore
settings-workspace-card-author-placeholder = Chi l'ha fatto
settings-workspace-card-created = Creato il { $date }
settings-workspace-card-created-updated = Creato il { $created }, aggiornato il { $updated }
settings-workspace-card-description = Descrizione
settings-workspace-card-description-placeholder = Cosa vuole essere il look
settings-workspace-card-empty = Questo spazio di lavoro non ha una scheda
settings-workspace-card-forked = Basato su { $name }
settings-workspace-card-forked-by = Basato su { $name } di { $author }
settings-workspace-card-hint = La scheda è salvata nel file, così chi riceve questo look la vede
settings-workspace-card-license = Licenza
settings-workspace-card-license-placeholder = I termini con cui lo condividi
settings-workspace-card-save = Salva la scheda
settings-workspace-card-updated = Aggiornato il { $date }
settings-workspace-card-version = Versione
settings-workspace-card-version-placeholder = La tua versione, comunque tu la conti
settings-workspace-card-website = Sito web
settings-workspace-card-website-placeholder = Dove vive
settings-workspace-composition-closed = La finestra dello spazio di lavoro è chiusa
settings-workspace-composition-hint = Passa sopra una riga per evidenziarla nella finestra.
composition-window-title = Composizione
icons-window-title = Icone
composition-convert-title = Converti in tela
composition-convert-body = Mette il layout di questa finestra su una tela, come un'unica griglia o con ogni gruppo di schede come elemento a sé, da spostare, ridimensionare e sovrapporre tra immagini, testo, shader e target di rendering. I pannelli restano uguali finché non inizi a disporli.
composition-convert-undo = Non si può annullare. Per tenere questo layout così com'è, salvalo prima: Spazio di lavoro, poi Salva layout.
composition-convert-button = Converti...
composition-convert-done = Questa finestra è già una tela, e i suoi elementi si dispongono in Modalità progettazione.
composition-convert-empty = Questa finestra non ha ancora pannelli, quindi non c'è niente da convertire.
settings-workspace-empty = Ancora nessuno spazio di lavoro
settings-workspace-global-presets-empty = Ancora nessuna preimpostazione globale
settings-workspace-global-presets-hint = Preimpostazioni di pannello salvate come globali. Ogni spazio di lavoro le elenca, e i loro shader viaggiano con loro
settings-workspace-heavy = Occupa { $size } MB una volta estratto, più della maggior parte dei look
settings-workspace-hint = Uno spazio di lavoro è un look intero: layout, palette, aspetto. Applicarne uno sostituisce tutti e tre
settings-workspace-import-failed = Impossibile importare { $file }
settings-workspace-layout-name-placeholder = Nome del layout
settings-workspace-layouts-empty = Ancora nessun layout
settings-workspace-layouts-hint = Primario e mini sono i due tra cui alterna il pulsante mini player della barra dei menu. Un layout con Dimensione finestra riporta la finestra alla dimensione in cui è stato lasciato
settings-workspace-name-placeholder = Nome dello spazio di lavoro
settings-workspace-panel-preset-unknown-kind = Pannello sconosciuto
settings-workspace-panel-presets-empty = Ancora nessuna preimpostazione di pannello
settings-workspace-panel-presets-hint-after = in qualsiasi menu del pannello. Valgono solo per questo spazio di lavoro; un altro spazio di lavoro non le avrà.
settings-workspace-panel-presets-hint-before = Un pannello configurato ciascuna, salvata dal menu di un pannello e recuperata da
settings-workspace-role-mini = Mini
settings-workspace-role-primary = Primario
settings-workspace-role-size = Dimensione finestra
settings-workspace-section-assets = File
settings-workspace-section-composition = Composizione
settings-workspace-section-global-presets = Preimpostazioni globali
settings-workspace-section-icons = Icone
settings-workspace-section-layouts = Layout
settings-workspace-section-panel-presets = Preimpostazioni di pannello
settings-workspace-section-workspaces = Spazi di lavoro
settings-workspace-tree-empty-slot = Slot vuoto
settings-workspace-tree-split = { $axis ->
        [rows] Righe
       *[columns] Colonne
    }
settings-workspace-tree-split-placed = { $place ->
        [top] In alto
        [middle] Centro
        [bottom] In basso
        [left] Sinistra
        [right] Destra
        [row] Riga { $n }
       *[column] Colonna { $n }
    }: { $axis ->
        [rows] righe
       *[columns] colonne
    }
settings-workspace-tree-tabs = Schede
settings-workspace-tree-tabs-showing = Schede, in vista { $name }
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Analisi acustica
settings-analyze-nothing-scanned = Ancora niente di scansionato da analizzare
settings-common-active = Attivo
settings-common-add = Aggiungi
settings-common-analyze-missing = Analizza i mancanti
settings-common-built-in = Integrato
settings-common-cancel = Annulla
settings-common-clear = Cancella
settings-common-copy = Copia
settings-common-database = Database
settings-common-delete = Elimina
settings-common-done = Fatto
settings-common-download = Scarica
settings-common-program-folders = Cartelle dei programmi
    .description = Cartelle in cui cercare i programmi prima del PATH, separate come nel PATH. Aggiungi qui la cartella di Homebrew se i programmi installati con Homebrew risultano mancanti
settings-common-remove = Rimuovi
settings-common-rescan = Riscansiona
settings-common-reveal = Mostra
settings-common-show-card = Mostra la scheda
settings-common-stop = Ferma
settings-common-stopping = In arresto...
settings-common-tags = Tag
settings-common-tracks-count = { $count ->
    [one] { $count } traccia
   *[other] { $count } tracce
}
settings-common-use = Usa
settings-confirm-apply-body = Questo sostituisce i tuoi layout, la palette e l'aspetto con quelli dello spazio di lavoro.
settings-confirm-apply-imported-body = È salvato nei tuoi spazi di lavoro. Applicarlo ora sostituisce i tuoi layout, la palette e l'aspetto con quelli dello spazio di lavoro.
settings-confirm-clear = Cancella
settings-confirm-clear-embeddings-body = Le descrizioni se ne vanno e lo spazio torna. Per riaverle bisogna rieseguire la passata di analisi su ogni traccia della libreria.
settings-confirm-clear-embeddings-title = Cancellare ciò che "{ $model }" ha descritto?
settings-confirm-clear-measured-bpm-body = Ogni tempo ricavato da rox torna non misurato; i numeri dei tag dei tuoi file restano. Per riaverli bisogna rieseguire la passata del tempo su ognuna di quelle tracce.
settings-confirm-clear-measured-bpm-title = Cancellare i tempi misurati?
settings-confirm-intake = Reimposta
settings-confirm-intake-body = Le date di arrivo della tua libreria vengono sostituite e non si possono recuperare. Le date di modifica possono essere cambiate da quando una traccia è stata aggiunta, quindi un file valutato o taggato più tardi può ricevere una data successiva.
settings-confirm-intake-title = Reimpostare la data di arrivo di tutte le tracce?
settings-confirm-overwrite-workspace-body = Questo sostituisce lo spazio di lavoro salvato con lo stato attuale.
settings-confirm-overwrite-workspace-title = Sovrascrivere lo spazio di lavoro "{ $name }"?
settings-confirm-remove-subsonic-body = L'accesso viene dimenticato e le sue tracce escono dalla libreria. Per riaverle bisogna collegarsi e sincronizzare di nuovo; disattivarlo invece le conserva.
settings-confirm-remove-subsonic-title = Rimuovere "{ $name }"?
settings-library-remove-folder-body = La cartella e le sue tracce escono dalla libreria, e i file restano sul disco.
settings-confirm-delete-workspace-body = Questo elimina lo spazio di lavoro salvato e lascia il look attuale com'è.
settings-confirm-delete-layout-body = Questo elimina il layout salvato e lascia ogni finestra com'è.
settings-confirm-delete-panel-preset-body = Questo elimina la preimpostazione salvata e lascia ogni pannello com'è.
settings-confirm-delete-asset-body = Il file esce dallo spazio di lavoro, e tutto ciò che lo usa lo perde.
settings-dictionary-delete-body = Questo elimina il download di { $size } e conserva ciò che ha già romanizzato.
settings-ffmpeg-delete-body = Questo elimina il download di { $size }. Dopo servirà un altro FFmpeg per convertire file e riprodurre copertine video.
settings-mlmodels-delete-body = Questo elimina il download di { $size } e conserva i vettori già calcolati.
settings-sidebar-data-folder = Cartella dati
settings-sidebar-settings-file = File delle impostazioni

## Menubar
menu-about = Informazioni
menu-analyze-tempo = Analizza il tempo...
menu-application = Applicazione
menu-apply-layout = Applica layout a questa finestra
menu-apply-workspace = Applica spazio di lavoro
menu-build-acoustic = Crea i vettori acustici...
menu-chat = IRC
menu-close = Chiudi
menu-composition = Composizione
menu-console = Console
menu-design-mode = Modalità progettazione
menu-discord = Discord
menu-empty-window = Finestra vuota
menu-equalizer = Equalizzatore
menu-exit = Esci
menu-fill-sort-names = Riempi i nomi per l'ordinamento...
menu-help = Aiuto
menu-pick-color = Scegli un colore
menu-romanize-library = Romanizza la libreria...
menu-download-lyrics = Scarica i testi mancanti...
menu-find-duplicates = Trova i duplicati...
menu-go-to-time = Vai al tempo...
menu-tag-genres = Assegna i generi...
menu-health = Stato della libreria
menu-power-search = Ricerca avanzata
menu-quick-play = Ricerca
menu-command-palette = Palette dei comandi
menu-hide-menubar = Nascondi la barra dei menu
menu-show-menubar = Mostra la barra dei menu
menu-import-workspace = Importa spazio di lavoro...
menu-export-workspace = Esporta spazio di lavoro...
menu-browse-workspaces = Sfoglia spazi di lavoro...
menu-restore-earlier-layout = Ripristina layout precedente
menu-earlier-layout = { $when } ({ $ago })
menu-library = Libreria
menu-measure-replaygain = Misura il ReplayGain...
menu-new-ellipsis = Nuovo...
menu-new-window = Nuova finestra
menu-new-window-from-layout = Nuova finestra da layout
menu-new-window-from-panel = Nuova finestra da pannello
menu-no-layouts = Nessun layout
menu-no-presets = Nessuna preimpostazione
menu-no-workspaces = Nessuno spazio di lavoro
menu-os-decorations = Decorazioni di sistema
menu-overlay-shader = Shader di overlay
menu-panel-built-in = Integrato
menu-panel-new = Nuovo...
menu-panel-no-layouts = Nessun layout
menu-panel-no-presets = Nessuna preimpostazione
menu-panel-no-workspaces = Nessuno spazio di lavoro
menu-panel-title = Menu
menu-panels = Pannelli
menu-panels-presets = Preimpostazioni
menu-pause = Pausa
menu-playback = Riproduzione
menu-remain-in-tray = Resta nell'area di notifica
menu-report-issue = Segnala un problema
menu-rescan-library = Riscansiona la libreria
menu-save-layout = Salva layout
menu-save-workspace = Salva spazio di lavoro
menu-section-analyze = Analizza
menu-section-app = App
menu-section-interface = Interfaccia
menu-section-layouts = Layout
menu-section-maintain = Manutenzione
menu-section-listening = Ascolto
menu-section-session = Sessione
menu-section-support = Supporto
menu-section-track = Traccia
menu-section-sleep = Timer
menu-section-tuning = Regolazione
menu-section-built-in-panels = Pannelli integrati
menu-section-add-on-panels = Pannelli aggiuntivi
menu-section-saved = Salvati
menu-settings = Impostazioni
menu-signals = Segnali
menu-song-theming = Colori del brano
menu-stats = Statistiche
menu-recap = Cronologie
menu-tasks = Attività
menu-update-available = Aggiornamento disponibile
menu-welcome = Benvenuto
menu-window = Finestra
menu-workspace = Spazio di lavoro
menu-workspace-builtin-tag = Integrato

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Mostra { $what }
native-menu-hide = Nascondi { $what }
native-menu-turn-on = Attiva { $what }
native-menu-turn-off = Disattiva { $what }
native-menu-about = Informazioni su { $what }
native-menu-check-updates = Cerca aggiornamenti...
native-menu-show-all = Mostra tutte

## Workspaces
workspace-apply-body = Questo sostituisce tutto il look: layout, palette, aspetto.
workspace-apply-imported-body = È salvato nei tuoi spazi di lavoro. Applicarlo ora sostituisce tutto il look: layout, palette, aspetto.
workspace-apply-updated-versions = Versione { $from } a { $to }
workspace-apply-updated-version = Ora versione { $to }
workspace-apply-updated-body = L’aggiornamento è salvato sopra la tua copia dai Componenti aggiuntivi. Applicarlo ora sostituisce tutto l’aspetto: layout, tavolozza, aspetto. Ripristina aspetto precedente riporta quello che hai ora.
workspace-applied-title = "{ $name }" applicato
workspace-restored-title = "{ $name }" ripristinato
workspace-applied-body = L’aspetto sostituito resta conservato fino alla prossima applicazione.
workspace-restore-previous = Ripristina aspetto precedente
workspace-restore-earlier-failed = Impossibile ripristinare quel layout
workspace-refreshed-title = { $name } aggiornato a questa versione
workspace-refreshed-added = Aggiunto: { $names }.
workspace-refreshed-replaced = Aggiornato: { $names }.
workspace-refreshed-removed = Rimosso: { $names }.
workspace-refreshed-undo = Annulla
workspace-refreshed-undo-failed = Impossibile annullare l'aggiornamento
workspace-refreshed-part-colours = colori
workspace-refreshed-part-appearance = aspetto
workspace-refreshed-part-files = file
workspace-refreshed-part-icons = icone
workspace-refreshed-part-signals = segnali
workspace-refreshed-part-backdrop-shader = shader di sfondo
workspace-refreshed-part-backdrop-renderer = renderer di sfondo
workspace-refreshed-part-main-layout = layout principale
workspace-refreshed-part-mini-layout = layout mini
workspace-refreshed-part-screen-shader = shader dello schermo
settings-workspace-from-addons = Dai Componenti aggiuntivi
settings-workspace-update-available = Aggiornamento disponibile
settings-workspace-previous = L’ultima applicazione ha sostituito { $name }. Resta conservato fino alla prossima.
settings-workspace-previous-unnamed = L’ultima applicazione ha sostituito un aspetto senza nome. Resta conservato fino alla prossima.
workspace-apply-screen-shader-named = Applica lo shader di overlay { $name } su tutta la finestra.
workspace-apply-screen-shader-plain = Applica uno shader di overlay su tutta la finestra.
workspace-apply-icons = { $count ->
    [one] Sostituisce un'icona integrata
   *[other] Sostituisce { $count } icone integrate
}
workspace-apply-shader-count = { $count ->
    [one] Include { $count } shader: { $names }
   *[other] Include { $count } shader: { $names }
}
workspace-apply-shaders-approve-body = Approvarli li lascia girare su questa macchina. Senza è più semplice. In entrambi i casi restano salvati nello spazio di lavoro.
workspace-apply-shaders-plain-body = Parte del look usa degli shader. Senza è più semplice. In entrambi i casi restano salvati nello spazio di lavoro.
workspace-byline-author = di { $author }
workspace-byline-version = versione { $version }
workspace-context-add-panel = Aggiungi pannello
workspace-dialog-apply = Applica
workspace-dialog-apply-title = Applicare "{ $name }"?
workspace-dialog-approve-apply = Approva e applica
workspace-dialog-cancel = Annulla
workspace-dialog-close = Chiudi
workspace-dialog-close-title = Chiudere "{ $name }"?
workspace-dialog-convert-title = Convertire questo layout in una tela?
workspace-dialog-convert-one = Come un'unica griglia
workspace-dialog-convert-one-body = Come un'unica griglia lascia il layout com'è, divisori compresi, in una griglia che sposti e ridimensioni tutta insieme.
workspace-dialog-convert-each = Ogni gruppo come elemento
workspace-dialog-convert-each-body = Ogni gruppo come elemento fa di ogni gruppo di schede una griglia a sé, dove si trova ora, da spostare, ridimensionare e sovrapporre da sola. I divisori tra i gruppi spariscono, quindi ridimensionarne uno non sposta più i vicini.
workspace-dialog-convert-body = In entrambi i casi i pannelli restano uguali finché non li disponi. Non si può annullare, quindi salva prima il layout se vuoi riaverlo.
workspace-convert-already = Questa finestra è già una tela.
workspace-convert-empty = Non c'è niente da convertire: questa finestra non ha ancora pannelli.
workspace-export-body = Questi dettagli vanno nel file, quindi chi lo apre li vede. Anche uno spazio di lavoro salvato li conserva.
workspace-export-body-once = Questi dettagli vanno nel file, quindi chi lo apre li vede.
workspace-export-fork = Esporta come versione derivata
    .description = Parte con dettagli propri e cita l'originale. Disattivala per mantenere il nome e i dettagli dell'originale.
workspace-export-unnamed = Una versione derivata ha bisogno di un nome proprio.
workspace-export-name = Nome
workspace-dialog-export = Esporta
workspace-dialog-layout-name-placeholder = Nome del layout
workspace-dialog-not-now = Non ora
workspace-dialog-overwrite = Sovrascrivi
workspace-dialog-overwrite-title = Sovrascrivere "{ $name }"?
workspace-dialog-delete-title = Eliminare "{ $name }"?
workspace-dialog-remove-title = Rimuovere "{ $name }"?
workspace-dialog-save = Salva
workspace-dialog-save-layout-title = Salva layout
workspace-dialog-save-workspace-title = Salva spazio di lavoro
workspace-dialog-with-shaders = Con gli shader
workspace-dialog-without-shaders = Senza gli shader
workspace-dialog-workspace-name-placeholder = Nome dello spazio di lavoro
workspace-drop-add-queue = Aggiungi alla coda
workspace-drop-play-now = Riproduci ora
workspace-hint-or = o
workspace-hint-then = poi
workspace-import = Importa
workspace-launcher-hint = Aggiungi il tuo primo pannello per iniziare a costruire, oppure scegli una preimpostazione sotto Spazio di lavoro > Applica spazio di lavoro
workspace-launcher-need-help = Serve aiuto?
workspace-launcher-open-welcome = Apri la finestra di benvenuto
workspace-launcher-title = Una finestra vuota
workspaces-window-title = Sfoglia spazi di lavoro
workspaces-window-heading = Sfoglia spazi di lavoro
workspaces-window-lead = Scegline uno per applicarlo. Spazio di lavoro > Ripristina layout precedente riporta quello che avevi.
workspaces-window-count = { $count ->
    [one] { $count } spazio di lavoro
   *[other] { $count } spazi di lavoro
}
workspaces-window-shelf-all = Tutti
workspaces-window-shelf-built-in = Integrati
workspaces-window-shelf-saved = Salvati
workspaces-window-find-placeholder = Cerca spazi di lavoro
workspaces-window-none = Nessuno spazio di lavoro corrisponde
workspaces-window-tag-live = In uso
workspaces-window-export = Esporta
workspaces-window-delete = Elimina
workspaces-window-delete-ask = Eliminare { $name }?
workspaces-window-get-more = Ottieni altri
workspace-layout-apply-body = Questo sostituisce il layout attuale di questa finestra.
workspace-layout-overwrite-body = Questo sostituisce il layout salvato con quello attuale.
workspace-layout-preset-restore-failed = Non è stato possibile ripristinare la preimpostazione di layout di questa finestra, quindi parte vuota.
workspace-layout-restore-failed = Non è stato possibile ripristinare il layout salvato, quindi questa finestra parte vuota.
workspace-mini-tip-back = Torna al layout intero
workspace-mini-tip-shrink = Riduci al mini player
workspace-overwrite-body = Questo sostituisce lo spazio di lavoro salvato con il look attuale.
workspace-panel-locked-close-body = Questo pannello è fissato al suo posto. Chiuderlo lo toglie dal layout.
workspace-trash-title = { $count ->
    [one] Spostare 1 file nel cestino?
   *[other] Spostare { $count } file nel cestino?
}
workspace-trash-body = I file cestinati escono dalla libreria e dalle loro cartelle, e restano nel cestino di sistema finché non viene svuotato.
workspace-dialog-trash = Sposta nel cestino
workspace-trash-done = { $count ->
    [one] Spostato 1 file nel cestino
   *[other] Spostati { $count } file nel cestino
}
workspace-trash-failed = { $failed } su { $count } non sono finiti nel cestino
workspace-trash-not-files = Solo i brani che sono un file a sé possono finire nel cestino
workspace-save-current = Salva l'attuale
workspace-screen-shader-hint-before = Disattivalo quando vuoi con
workspace-workspace-restore-failed = Non è stato possibile ripristinare il layout dello spazio di lavoro, quindi questa finestra parte vuota.

## Tasks window
tasks-acoustic-all-described = Tutte le { $count } tracce scansionate sono descritte da { $label }
tasks-acoustic-off = Descrivere come suonano le tracce è disattivato nelle Impostazioni, sotto Libreria
tasks-acoustic-partial = { $label } descrive { $embedded } di { $total } tracce scansionate
tasks-analyzing = Analisi di { $progress }
tasks-bake-writing = Scrittura dei tag...
tasks-chip-count = { $count } attività
tasks-convert-starting = Avvio di ffmpeg...
tasks-converting = Conversione di { $progress }
tasks-count-of-total = { $done } di { $total }
tasks-embedding = Incorporazione di { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } a { $workers }
tasks-import-failed = L'ultima importazione è fallita: { $error }
tasks-import-reading = Lettura dell'elenco dei brani amati...
tasks-import-unmatched = { $count } senza corrispondenza in questa libreria
tasks-importing = Importazione di { $progress }
tasks-job-acoustic = Analisi acustica
tasks-job-convert = Converti audio
tasks-job-loved-import = Brani amati di Last.fm
tasks-job-plays-import = Conteggi riproduzioni Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Scansione della libreria
tasks-job-tempo = Analisi del tempo
tasks-last-pass-stopped = L'ultima passata si è fermata: { $reason }
tasks-last-run-finished = { $count ->
    [one] Ultima esecuzione finita, { $count } fatta
   *[other] Ultima esecuzione finita, { $count } fatte
}
tasks-last-run-stopped = Ultima esecuzione fermata dopo { $count }
tasks-library-busy = La libreria è occupata
tasks-library-scanning = La libreria è in scansione
tasks-measuring = Misurazione di { $progress }
tasks-model-downloading = Un modello si sta ancora scaricando
tasks-no-library-window = Non c'è nessuna finestra della libreria aperta, quindi non si possono avviare da qui
tasks-nothing-to-measure = Ancora niente di scansionato da misurare
tasks-nothing-to-analyze = Ancora niente di scansionato da analizzare
tasks-rg-all-gain = Tutte le { $count } tracce hanno un guadagno a cui suonare
tasks-rg-partial = { $missing ->
    [one] { $missing } di { $total } tracce non ha guadagno
   *[other] { $missing } di { $total } tracce non hanno guadagno
}
tasks-scan-folder-count = { $count ->
    [one] { $count } cartella
   *[other] { $count } cartelle
}
tasks-scan-last-scanned = { $folders }, ultima scansione { $ago } fa
tasks-scan-never-scanned = { $folders }, mai scansionate
tasks-scan-no-folders = Ancora nessuna cartella aggiunta. Aggiungine una nelle Impostazioni, sotto Libreria
tasks-start-analyze-missing = Analizza i mancanti
tasks-start-measure-missing = Misura i mancanti
tasks-start-rescan = Riscansiona
tasks-stop = Ferma
tasks-stopping = Arresto...
tasks-tempo-all = Tutte le { $count } tracce hanno un tempo
tasks-tempo-counted = { $count ->
    [one] L'unica traccia ha un tempo
   *[other] { $count } tracce hanno un tempo
}
tasks-tempo-off = Il calcolo della velocità delle tracce è disattivato nelle Impostazioni, sotto Libreria
tasks-tempo-partial = { $missing ->
    [one] { $missing } di { $total } tracce non ha un tempo
   *[other] { $missing } di { $total } tracce non hanno un tempo
}
tasks-tempo-refused = { $count ->
    [one] rox non è riuscito a contare il battito di 1 traccia
   *[other] rox non è riuscito a contare il battito di { $count } tracce
}
tasks-timing = Cronometraggio di { $progress }
tasks-filling = Riempimento { $progress }
tasks-job-sortnames = Nomi per l'ordinamento
tasks-sortnames-all = Tutti i { $count } artisti hanno un nome per l'ordinamento
tasks-sortnames-non-latin = , di cui { $count } fuori dall'alfabeto latino, { $estimate }
tasks-sortnames-nothing = Ancora niente di scansionato da cercare
tasks-sortnames-partial = { $missing } artisti su { $total } non hanno un nome per l'ordinamento
tasks-start-fill-missing = Riempi i mancanti
tasks-job-romanize = Romanizza
tasks-reading-takes = , leggerli richiede { $estimate }
tasks-romanize-all = { $count ->
    [one] L'unico titolo, album o artista ha un nome per l'ordinamento
   *[other] Tutti i { $count } titoli, album e artisti hanno un nome per l'ordinamento
}
tasks-romanize-nothing = Ancora niente di scansionato da leggere
tasks-romanize-partial = { $missing } titoli, album e artisti su { $total } non hanno un nome per l'ordinamento
tasks-romanizing = Lettura { $progress }
tasks-romanize-skipped = { $count } sono stati saltati per mancanza del dizionario giapponese
tasks-romanize-skipping = { $kanji } di questi sono in kanji e richiedono il dizionario giapponese da Impostazioni > Libreria
tasks-start-romanize = Romanizza
tasks-tip = Apri le attività della libreria
tasks-window-title = rox - Attività
tasks-working-out-missing = Calcolo cosa manca

## Stats window
stats-artist-chip = Artista: { $artist }
stats-artist-clear = Torna a tutto
stats-artists-aside = fai clic su uno per restringere la pagina
stats-bars-daily = Barre giornaliere, clicca su una per aprirla
stats-bars-days = Barre da { $days } giorni, clicca su una per aprirle
stats-bars-hourly = Barre orarie, la vista più ravvicinata
stats-bars-hours = Barre da { $hours } ore, clicca su una per aprire il suo giorno
stats-bars-weekly = Barre settimanali, clicca su una per aprirla
stats-bucket-days = dal { $from } al { $to }
stats-bucket-hours = { $date }, dalle { $from } alle { $to }
stats-bucket-listens = { $count ->
    [one] { $count } ascolto ({ $date })
   *[other] { $count } ascolti ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = e { $rest }
stats-change-against = { $period ->
    [week] rispetto alla settimana prima
    [month] rispetto ai 30 giorni prima
    [year] rispetto all'anno prima
    [day] rispetto al giorno prima
   *[days] rispetto ai { $days } giorni prima
}
stats-change-none = { $period ->
    [week] niente la settimana prima
    [month] niente nei 30 giorni prima
    [year] niente l'anno prima
    [day] niente il giorno prima
   *[days] niente nei { $days } giorni prima
}
stats-chart-end-day = Mezzanotte
stats-chart-start-all = Primo ascolto
stats-chart-start-month = 30 giorni fa
stats-chart-start-week = 7 giorni fa
stats-chart-start-year = Un anno fa
stats-click-opens = Il clic apre le statistiche
stats-click-section = Clic
stats-count-menu = Conteggio
    .description = Su quale periodo recente il numero conta gli ascolti; l'elenco al passaggio del mouse li mostra sempre tutti
stats-empty-all = Ancora nessun ascolto
stats-empty-range = Nessun ascolto in questo intervallo
stats-empty-repeats = Nessun brano ascoltato più di una volta in questo intervallo
stats-headline-artist = { $artist }, { $range }
stats-library-aside = quello che hai e non ascolti
stats-library-held = { $tracks } brani, { $size } in memoria
stats-library-never = mai ascoltati
stats-library-never-play = Riproducili a caso
stats-library-once = ascoltati una volta
stats-library-once-play = Dagli un'altra possibilità
stats-library-played = { $count ->
    [one] { $played } di { $tracks } brano ascoltato almeno una volta
   *[other] { $played } di { $tracks } brani ascoltati almeno una volta
}
stats-library-quiet = { $count ->
    [one] album non ascoltato da un anno
   *[other] album non ascoltati da un anno
}
stats-library-quiet-play = Riproducine uno
stats-measure-plays = Ascolti
stats-measure-time = Tempo
stats-now = Adesso
stats-open = Apri le statistiche
stats-open-on-click = Apri le statistiche al clic
    .description = Clicca il widget per aprire la finestra delle statistiche, il registro completo degli ascolti
stats-play-these-tracks = Riproduci queste tracce
stats-play-this-track = Riproduci questa traccia
stats-plays-count = { $count ->
    [one] { $count } ascolto
   *[other] { $count } ascolti
}
stats-range-all = Sempre
stats-range-all-short = Tutto
stats-range-day-short = Giorno
stats-range-month = Questo mese
stats-range-month-short = Mese
stats-range-span = Dal { $from } al { $to }
stats-range-today = Oggi
stats-range-week = Questa settimana
stats-range-week-short = Settimana
stats-range-year = Quest'anno
stats-range-year-short = Anno
stats-rank-new = nuovo
stats-readout-section = Lettura
stats-section-albums-by = Album principali di { $artist }
stats-section-alongside = Ascoltati insieme
stats-section-genres-of = Generi principali di { $artist }
stats-section-last-listens = Ultimi ascolti
stats-section-library = La tua libreria
stats-section-listens = Ascolti
stats-section-listens-over-time = Ascolti nel tempo
stats-section-recent-listens = Ascolti recenti
stats-section-time = Tempo di ascolto
stats-section-time-over-time = Ascolto nel tempo
stats-section-top-albums = Album principali
stats-section-top-artists = Artisti principali
stats-section-top-genres = Generi principali
stats-section-top-playlists = Playlist più ascoltate
stats-section-top-stations = Stazioni più ascoltate
stats-section-top-tracks = Brani principali
stats-section-tracks-by = Brani principali di { $artist }
stats-show-change = Mostra la variazione
    .description = Aggiunge un chip che confronta il periodo con quello precedente, in su o in giù; Sempre non ha niente prima con cui confrontarsi
stats-show-number = Mostra il numero
    .description = Disegna il conteggio accanto all'icona; disattivato lascia un'icona nuda con i conteggi al passaggio del mouse
stats-since = dal { $date }
stats-station-no-songs = Nessun titolo ascoltato in questo periodo
stats-title = Widget statistiche
stats-tooltip-listens = Ascolti
stats-unknown-row = Non è nella tua libreria; riproducilo dal pannello Cronologia
stats-window-title = rox - Statistiche

## Le cronologie: un anno solare di ascolto in una pagina

recap-all-headline = Dal { $year } hai ascoltato { $time }
recap-all-rows = Una linea per anno
recap-all-rows-sub = fai clic su un anno per aprirlo
recap-all-years = Tutti gli anni
recap-arrivals = Arrivi
recap-arrivals-sub = gli album nell'ordine in cui sono comparsi
recap-breadth = Ampiezza
recap-breadth-albums = Album
recap-breadth-artists = Artisti
recap-breadth-before = { $count } nel { $year }
recap-breadth-mark = Il segno indica dove arrivava il { $year }
recap-breadth-songs = Brani
recap-breadth-sub = quanta musica diversa
recap-card-day = Giorno più lungo
recap-card-hour = Ora più intensa
recap-card-measured = Misurato vs stimato
recap-card-month = Mese più intenso
recap-card-new = Ascoltato per la prima volta
recap-card-weekday = Giorno della settimana più intenso
recap-click-play = Fai clic per riprodurre
recap-clock = Orologio d'ascolto
recap-clock-usual = Di solito { $hour }
recap-colours = Colori dei generi
recap-colours-shift = Spostamento
recap-colours-spectrum = Spettro
recap-colours-tonal = Tonale
recap-copy = Copia immagine
recap-day-headline = Il { $day } hai ascoltato { $time }
recap-day-longest = Il giorno più lungo del { $year }
recap-days = Giorno per giorno
recap-days-hint = Fai clic su un giorno per aprirlo
recap-days-sub = ogni giorno nel colore di chi se l'è preso
recap-decade = Anni { $year }
recap-decade-unknown = Sconosciuto
recap-decades = Musica per decennio
recap-decades-sub = quando è uscito ciò che hai ascoltato
recap-empty = Non è ancora stato ascoltato nulla
recap-eras = Periodi
recap-eras-sub = a chi è appartenuto l'anno, e quando
recap-estimated = { $time } contato sulla durata di ogni brano
recap-genres = I generi nel corso dell'anno
recap-genres-hint = Fai clic su un mese per aprirlo
recap-genres-sub = di cosa erano fatti i mesi
recap-habit-concentration = Concentrazione
recap-habit-concentration-means = Tempo sui tuoi dieci artisti più ascoltati
recap-habit-consistency = Costanza
recap-habit-consistency-means = Giorni con almeno un ascolto
recap-habit-discovery = Scoperta
recap-habit-discovery-means = Tempo sui brani nuovi per te
recap-habit-replay = Riascolto
recap-habit-replay-means = Riproduzioni che erano ripetizioni
recap-habit-variance = Variazione
recap-habit-variance-means = Quanto sono stati disuguali i giorni
recap-habits = Impronta
recap-habits-hint = Costanza: giorni con almeno un ascolto. Scoperta: tempo sui brani nuovi per te. Variazione: quanto sono stati disuguali i giorni. Concentrazione: tempo sui tuoi dieci artisti più ascoltati. Riascolto: riproduzioni che erano ripetizioni.
recap-headline = Nel { $year } hai ascoltato { $time }
recap-hours = Ora per ora
recap-image-failed = Impossibile creare l'immagine: { $error }
recap-lifelines = Linee della vita
recap-lifelines-sub = primo ascolto, ultimo ascolto e il picco
recap-measured = { $time } misurato durante la riproduzione
recap-moment-arrival = { $songs ->
    [one] Arriva { $artist }: { $songs } brano in un giorno, mai ascoltato prima
   *[other] Arriva { $artist }: { $songs } brani in un giorno, nessuno ascoltato prima
}
recap-moment-first = Il primo ascolto dell'anno: { $title } di { $artist }
recap-moment-longest = Il giorno più lungo: { $time }
recap-moment-return = { $months ->
    [one] { $artist } torna dopo { $months } mese di assenza
   *[other] { $artist } torna dopo { $months } mesi di assenza
}
recap-moment-return-years = { $years ->
    [one] { $artist } torna dopo { $years } anno di assenza
   *[other] { $artist } torna dopo { $years } anni di assenza
}
recap-moment-whole = { $times ->
    [one] { $album } ascoltato dall'inizio alla fine
   *[other] { $album } ascoltato dall'inizio alla fine { $times } volte
}
recap-moments = Momenti
recap-moments-sub = con la data, e ognuno si riascolta
recap-month-busiest = Il mese più intenso del { $year }
recap-month-headline = A { $month } hai ascoltato { $time }
recap-month-of-year = { $month } { $year }
recap-month-share = { $share } del { $year }
recap-new-artists = { $count ->
    [one] { $count } artista nuovo
   *[other] { $count } artisti nuovi
}
recap-new-songs = { $count ->
    [one] { $count } brano nuovo
   *[other] { $count } brani nuovi
}
recap-open = Cronologie
recap-replay = Riascolta
recap-replay-day = Riascolta la giornata
recap-replay-nothing = Niente di allora è nella libreria da riprodurre
recap-replay-week = Riascolta la settimana
recap-ridges = Una linea per settimana, gennaio dietro e dicembre davanti, da lunedì a domenica da sinistra a destra, che sale con le ore ascoltate
recap-ridges-hint = Punta una linea per vedere cosa hai ascoltato quella settimana e fai clic per aprirla
recap-ridges-rows = Una riga per settimana, gennaio in alto e dicembre in basso, da lunedì a domenica da sinistra a destra, più marcata quanto più hai ascoltato
recap-ridges-rows-hint = Punta una riga per vedere cosa hai ascoltato quella settimana e fai clic per aprirla
recap-save = Salva immagine
recap-sittings-hint = Ogni blocco è una sessione, e un clic riascolta da lì
recap-style = Stile
recap-style-plate = Lastra
recap-style-poster = Poster
recap-style-print = Stampa
recap-style-vector = Vettoriale
recap-style-wire = Filo
recap-taste = Come sono cambiati i tuoi gusti
recap-taste-hint = Ogni anno è disegnato alla stessa altezza, così anche un anno tranquillo mostra di cosa era fatto
recap-taste-sub = il tempo di ogni anno per genere, come quota di quell'anno
recap-thats = Equivale a { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Il tuo anno tipico
recap-weeks = Settimana per settimana
recap-window-title = rox - Cronologie
recap-week = dal { $from } al { $to }
recap-week-busiest = La settimana più intensa del { $year }
recap-week-click = Fai clic per aprire questa settimana
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, soprattutto { $artist }
recap-week-days-sub = ogni ora più marcata quanto più hai ascoltato
recap-week-headline = Quella settimana hai ascoltato { $time }
recap-week-most = I più ascoltati della settimana
recap-week-nothing = Niente di questa settimana è nella libreria da riprodurre
recap-week-quiet = Niente ascoltato
recap-week-song = { $title } di { $artist }
recap-year-label = Anno
stats-export-range = Esporta gli ascolti: { $range }
stats-export-artist = Solo { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Impossibile esportare gli ascolti

## Pannello di benvenuto e schede del widget statistiche

greeting-afternoon = Buon pomeriggio
greeting-afternoon-from = Pomeriggio dalle
    .description = L'ora in cui inizia il saluto del pomeriggio
greeting-evening = Buonasera
greeting-evening-from = Sera dalle
    .description = L'ora in cui inizia il saluto della sera
greeting-hours-section = Orari
greeting-morning = Buongiorno
greeting-morning-from = Mattina dalle
    .description = L'ora, sull'orologio di questo computer, in cui inizia il saluto del mattino
greeting-night = Ancora in piedi?
greeting-night-from = Notte dalle
    .description = L'ora in cui inizia il saluto della notte. Due saluti alla stessa ora lasciano fuori il precedente
greeting-show-totals = Mostra i totali della libreria
    .description = Una riga sotto il saluto con brani, album, artisti e durata totale della libreria
greeting-text-section = Testo
greeting-text-size = Dimensione testo
greeting-title = Benvenuto
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Icone delle schede
    .description = Un'icona accanto all'etichetta di ogni scheda
stats-card-none = Ancora nulla
stats-card-plays = Ascolti
stats-card-top-album = Album principale
stats-card-top-artist = Artista principale
stats-cards-section = Schede
stats-layout = Disposizione
    .description = Compatto mette icona e numero su una riga; Schede disegna ogni statistica come una scheda, in una fila che va a capo
stats-layout-cards = Schede
stats-layout-compact = Compatto

## Cancellare la cronologia di ascolto: la conferma che alzano sia la
## finestra delle statistiche sia la pagina di archiviazione.

listens-clear-body = { $imported } ascolti su { $total } vengono da un'importazione Last.fm: con la data dove l'account la sapeva, distribuiti negli anni dove restava solo un conteggio. Cancellare solo quelli tiene gli ascolti che rox ha visto accadere; cancellare tutto lascia la libreria senza alcuno storico.
listens-clear-body-plain = { $listens }, nessuno da un'importazione: rox li ha visti accadere tutti. Cancellare lascia la libreria senza alcuno storico.
listens-clear-button = Cancella cronologia
listens-clear-everything = Cancella tutto
listens-clear-imported = Cancella importati
listens-clear-title = Cancellare la cronologia di ascolto?
listens-count = { $count ->
    [one] { $count } ascolto
   *[other] { $count } ascolti
}

## Library health window

health-caption-art = { $albums } su { $total }, { $tracks }
health-caption-duplicates = { $groups } su { $tracks }
health-caption-formats = { $unwritable } su { $total }
health-caption-gaps = { $albums } su { $total }
health-caption-missing = { $missing } mancanti su { $total }
health-caption-sort = Artisti dell'album { $album_artists }, album { $albums }, titoli { $titles }
health-caption-split = { $tagged } taggati, { $measured } misurati, { $missing } mancanti
health-caption-split-refused = { $tagged } taggati, { $measured } misurati, { $missing } mancanti, { $refused } senza battito
health-checks-menu = Tag conteggiati
    .description = Quali dei cinque tag principali conta la lettura; l'elenco al passaggio del mouse li mostra sempre tutti
health-click-opens = Il clic apre lo stato della libreria
health-click-section = Clic
health-complete = Non manca nulla
health-count-groups = { $count ->
    [one] { $count } gruppo
   *[other] { $count } gruppi
}
health-desc-acoustic = Brani senza impronta acustica, quindi non si può trovare nulla che suoni simile.
health-desc-art = Album senza copertina, né incorporata nei file né accanto a essi come immagine.
health-desc-duplicates = Gruppi di brani con stesso artista, stesso titolo e durata più o meno uguale.
health-desc-gaps = Album la cui numerazione salta un numero, o in cui un brano non ne ha nessuno.
health-desc-genre = Brani i cui file non portano alcun genere.
health-desc-rating = Brani che non hai ancora valutato.
health-desc-replaygain = Brani senza misurazione del volume, quindi suonano più forte o più piano degli altri.
health-desc-sort-names = Quanti nomi hanno un nome di ordinamento, la grafia che decide il posto in ordine alfabetico.
health-desc-tempo = Brani senza tempo, ed è proprio quello che leggono l'ordinamento e la corrispondenza per BPM.
health-desc-writable = Brani in formati che rox sa leggere ma in cui non può riscrivere i tag. Anche una rara variante di MP4 frammentato rifiuta la scrittura, e qui non è contata.
health-desc-year = Brani senza anno di uscita.
health-drill = Mostra questi
health-fix-analyze = Analizza i mancanti
health-fix-duplicates = Apri i duplicati
health-fix-genres = Assegna i generi
health-fix-measure = Misura i mancanti
health-fix-fill = Riempi i mancanti
health-measuring-art = Analisi delle copertine, { $done } di { $total }
health-measuring-duplicates = Confronto dei duplicati
health-measuring-formats = Lettura dei formati file
health-measuring-gaps = Controllo dei numeri di traccia
health-open = Apri lo stato della libreria
health-open-on-click = Apri lo stato della libreria al clic
    .description = Clicca il widget per aprire la finestra dello stato della libreria, dove la copertura viene scomposta
health-overview-complete = { $complete } su { $total } completamente taggati
health-overview-missing = { $missing } mancanti
health-readout-section = Lettura
health-running = In corso
health-section-audio = Audio
health-section-files = File e struttura
health-section-overview = Panoramica
health-section-tags = Tag
health-show-percent = Mostra la percentuale
    .description = Disegna la copertura accanto all'icona; disattivato lascia un'icona nuda con i conteggi al passaggio del mouse
health-tile-acoustic = Vettori acustici
health-tile-album = Album
health-tile-art = Copertina dell'album
health-tile-artist = Artista
health-tile-duplicates = Duplicati
health-tile-gaps = Lacune negli album
health-tile-genre = Genere
health-tile-rating = Valutazione
health-tile-replaygain = ReplayGain
health-tile-sort-names = Nomi per l'ordinamento
health-tile-tempo = Tempo
health-tile-writable = Non supportati
health-tile-year = Anno
health-tile-title = Titolo
health-tooltip-missing = Tag mancanti
health-waiting = In attesa
health-widget-title = Widget stato
health-window-title = rox - Stato della libreria

## Power search window

power-search-open = Apri in Ricerca avanzata
power-search-hide-column = Nascondi la colonna
power-search-save = Salva come
search-seed-caption = { $source }: { $count }
search-window-title = rox - Ricerca avanzata

## About window
about-back = Indietro
about-check-failed = Impossibile raggiungere GitHub
about-check-for-updates = Cerca aggiornamenti
about-checking = Controllo...
about-download = Scarica
about-downloading = Scaricamento... { $percent }%
about-get-it = Scaricalo
about-license-lead = rox è software libero sotto la GNU AGPLv3. Il sorgente è su
about-major-backup = Una copia di ogni file che modifica resta nella cartella backup/{ $current } della tua cartella dati.
about-major-candidate = Questa è una release candidate.
about-major-confirm = Scarica e installa
about-major-converts = La v{ $version } converte impostazioni, spazi di lavoro e libreria in un nuovo formato che rox v{ $major } non può leggere.
about-major-elsewhere = La v{ $version } è una nuova versione principale. Si installa dall'ultima release di rox v{ $major }.
about-major-update = Aggiorna alla v{ $version }
about-notice-lead = Dovresti aver ricevuto una copia della licenza con questo programma. In caso contrario, vedi
about-release-notes = Note di rilascio
about-restart-now = Riavvia adesso
about-third-party = Licenze di terze parti
about-up-to-date = Sei all'ultima versione
about-update-failed = Aggiornamento fallito: { $error }
about-version-available = La versione { $version } è disponibile
about-version-ready = La versione { $version } è pronta
about-window-title = rox - Informazioni

## FFmpeg setup window

ffmpeg-setup-open = Configura FFmpeg...
ffmpeg-setup-title = Configura FFmpeg
ffmpeg-setup-about = rox usa FFmpeg per convertire file e riprodurre copertine video.
ffmpeg-setup-missing = Non è installato su questo computer.
ffmpeg-setup-set-path = L'FFmpeg indicato nelle Impostazioni non si avvia: { $path }. Scaricandone uno, quell'impostazione viene svuotata.
ffmpeg-setup-label-download = Download
ffmpeg-setup-label-from = Origine
ffmpeg-setup-label-license = Licenza
ffmpeg-setup-label-folder = Salvato in
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } su disco)
ffmpeg-setup-from-imageio = { $host }, pacchetto del progetto imageio
ffmpeg-setup-from-riedl = { $host }, compilato da Martin Riedl
ffmpeg-setup-license = GPL versione 3 o successiva
ffmpeg-setup-choose = Scegli un file...
ffmpeg-setup-testing = Verifica che il file si avvii
ffmpeg-setup-downloading = Scaricamento di FFmpeg: { $done } di { $total }
ffmpeg-setup-wrong-file = Il file scaricato non è quello che rox si aspetta, quindi è stato eliminato. Non è stato installato nulla.
ffmpeg-setup-wont-run = FFmpeg è stato scaricato ma non si avvia su questo sistema, quindi è stato eliminato.
ffmpeg-setup-failed = Non è stato possibile scaricare FFmpeg: { $reason }
ffmpeg-setup-no-build = Non c'è un download di FFmpeg per questo sistema. Installa FFmpeg da te o scegli il suo file.
ffmpeg-setup-ready = FFmpeg è pronto.

## Licenses window

licenses-none-match = Nessun risultato per la ricerca.
licenses-repository = Repository
licenses-search = Cerca per nome o licenza
licenses-source = Sorgente
licenses-unnamed = Nessuna licenza indicata
licenses-window-title = rox - Licenze

## Launch failures
launch-window-failed = rox non è riuscito ad aprire la sua finestra: { $reason }. Controlla che rox sia stato avviato in una sessione desktop.
launch-no-display = rox non ha uno schermo su cui aprire una finestra: né WAYLAND_DISPLAY né DISPLAY sono impostate. Avvia rox da una sessione desktop.
launch-no-wayland = rox non è riuscito a raggiungere il compositor Wayland in { $socket }. Controlla che la sessione desktop sia attiva e che WAYLAND_DISPLAY indichi il suo socket.
launch-no-wayland-x11 = Anche DISPLAY è impostata: rimuovi WAYLAND_DISPLAY per avviare rox su X11.
launch-no-x11 = rox non è riuscito a collegarsi al display X11 { $display }: { $reason }. Controlla che il server X sia attivo e che questo utente possa collegarsi.
launch-no-gpu = rox non è riuscito ad avviare il driver grafico: { $reason }. Controlla che sia installato un driver Vulkan per questa GPU.
launch-not-answering = rox è già in esecuzione su questa cartella dati ma non ha risposto entro 5 secondi. Se la sua finestra non risponde più, chiudila o termina il processo, poi avvia di nuovo rox.
launch-not-answering-pid = Il suo ID di processo è { $pid }.
launch-consent-title = Convertire questi dati per rox v2?
launch-consent = La v{ $version } è stata l'ultima a usare questa cartella dati.
launch-consent-copies = Prima rox copia i file della v{ $version } nella cartella backup/{ $version } della cartella dati.
launch-consent-changes = Poi converte impostazioni, spazi di lavoro e libreria in un nuovo formato che rox v1 non può leggere.
launch-consent-convert = Converti
launch-consent-no-window = rox ha bisogno di una finestra per chiederlo. Non è stato cambiato nulla.
launch-refused-older-title = Questi dati richiedono prima la v{ $version }
launch-refused-older = rox v2 apre i dati salvati dalla v{ $version }. Questa cartella dati è stata usata l'ultima volta da una versione precedente. Aggiorna alla v{ $version }, aprila una volta, poi avvia di nuovo rox v2. Nessuno dei tuoi dati è stato modificato.
launch-refused-older-files = rox v2 apre i dati salvati dalla v{ $version }. Alcuni file in questa cartella dati vengono da una versione precedente. Aprila una volta con la v{ $version }, poi avvia di nuovo rox v2. Nessuno dei tuoi dati è stato modificato.
launch-refused-older-stamped = rox v2 apre i dati salvati dalla v{ $version }. Questa cartella dati è stata usata l'ultima volta dalla v{ $found }. Aggiorna alla v{ $version }, aprila una volta, poi avvia di nuovo rox v2. Nessuno dei tuoi dati è stato modificato.
launch-refused-newer-title = Questi dati vengono da un rox più recente
launch-refused-newer = Una versione più recente di rox ha salvato questa cartella dati. Aggiorna rox per aprirla. Nessuno dei tuoi dati è stato modificato.
launch-refused-backup-title = rox non è riuscito a fare il backup dei tuoi dati
launch-refused-backup = Prima di cambiare qualsiasi cosa, rox v2 copia i file lasciati dalla v{ $version } in backup/{ $version } nella cartella dati. La copia non è riuscita: { $reason }. Nessuno dei tuoi dati è stato modificato.
launch-refused-stamp-title = rox v2 non è riuscito a prendere in carico questa cartella dati
launch-refused-stamp = rox v2 ha copiato i tuoi file della v{ $version } nella cartella backup/{ $version }, ma poi non è riuscito a scrivere il proprio contrassegno nella cartella dati. La scrittura non è riuscita: { $reason }. Non è stato convertito nulla. Controlla che nella cartella si possa scrivere, poi avvia di nuovo rox v2.
launch-refused-running-title = Chiudi prima il rox precedente
launch-refused-running = Un rox precedente è in esecuzione su questa cartella dati. Chiudilo, poi avvia rox v2. Nessuno dei tuoi dati è stato modificato.
launch-refused-folder = Cartella dati: { $folder }
launch-open-folder = Apri cartella
launch-refused-get = Scarica la v{ $version }
launch-refused-get-latest = Scarica l'ultimo rox
launch-refused-quit = Esci

## Welcome window
welcome-add-folder = Aggiungi cartella
welcome-and = e
welcome-back = Indietro
welcome-card-menubar-title = Barra dei menu
welcome-card-music-title = Musica
welcome-card-panels-title = Pannelli
welcome-card-playback-title = Riproduzione
welcome-card-rearranging-title = Riorganizzazione
welcome-card-settings-title = Impostazioni
welcome-close = Chiudi
welcome-design-mode-note = La Modalità progettazione permette di aggiungerli e spostarli. Attivala con il pulsante all'estremità sinistra della barra dei menu.
welcome-done = Fatto
welcome-drop-note = Rilascialo sul bordo di un pannello per dividere lì, al centro per condividere un gruppo di schede, o fuori dalla finestra per farne una finestra a sé.
welcome-key-left-click = Clic sinistro
welcome-key-middle-mouse = Tasto centrale
welcome-layout-note = Salva una disposizione come layout; uno spazio di lavoro raccoglie layout e palette in un unico look condivisibile.
welcome-menu-add = Aggiungi al menu delle applicazioni
welcome-menu-failed = Impossibile aggiungere la voce di menu
welcome-menu-not-now = Non ora
welcome-menu-note = Un'AppImage non si registra da sola. Questo aggiunge una voce di avvio e le associazioni dei file audio; fuori dalla tua cartella personale non cambia nulla.
welcome-menu-title = Aggiungere rox al menu delle applicazioni?
welcome-menubar-after = due volte per lasciarla su.
welcome-menubar-before = Con la barra dei menu nascosta, tieni premuto
welcome-menubar-mid = per farla tornare sopra il dock, o premi
welcome-music-note = rox la scansiona nella libreria e i file restano dove sono. Altre cartelle si aggiungono nelle impostazioni sotto libreria.
welcome-next = Avanti
welcome-or = o
welcome-panels-note = Ogni superficie è un pannello.
welcome-pick-color-after = e fai clic su un elemento per cambiarne il colore.
welcome-pick-color-before = Quando è attiva, tieni premuto
welcome-playback-after = spostano nel brano.
welcome-playback-before = avvia e ferma la riproduzione;
welcome-quickplay-after = e parte.
welcome-quickplay-before = apre la ricerca: scrivi una traccia, premi
welcome-rearrange-after = ovunque su un pannello per spostarlo.
welcome-rearrange-before = Trascina una scheda, o tieni premuto
welcome-settings-hint-after = apre le impostazioni: la palette, la trasparenza e il comportamento.
welcome-shelf-caption = Sceglierne uno sostituisce il look della finestra principale e chiude il tour. Questa finestra è qui in ogni momento sotto Aiuto > Benvenuto.
welcome-stage-lead-quick-start = Scegli uno spazio di lavoro e la finestra principale passa a quello: layout, palette, tutto il look.
welcome-stage-lead-welcome = Foobar se fosse fatto nel 20XX.
welcome-stage-title-quick-start = Avvio rapido
welcome-stage-title-welcome = Benvenuto in rox
welcome-step-hint-after = , o con i pulsanti qui sotto.
welcome-step-hint-before = Scorri le tappe con
welcome-tile-by = di { $author }
welcome-tour-intro = Un giro rapido su dove entra la musica e dove si imposta il look. Finisce allo scaffale degli spazi di lavoro inclusi, un clic ciascuno.
welcome-window-title = rox - Benvenuto

## Console window
console-clear = Pulisci
console-copy = Copia
console-empty-filtered = Niente a questi livelli
console-empty-none = Ancora niente nel log
console-export = Esporta
console-export-all = Tutto
console-export-minutes = { $minutes ->
    [one] Ultimo minuto
   *[other] Ultimi { $minutes } minuti
}
console-filter-error = Errore
console-filter-info = Info
console-filter-warn = Avviso
console-follow = Segui
console-line-count = { $count ->
    [one] { $count } riga
   *[other] { $count } righe
}
console-open-button = Apri la console
console-reveal = Mostra
console-window-title = rox - Console

## Signals window
signals-intro = Un segnale trasforma la musica in un numero tra 0 e 1 che può muovere le cose sullo schermo. Scegli cosa seguire:
signals-no-library = Non c'è nessuna finestra della libreria aperta, quindi questi non mostrano audio. Le modifiche si salvano lo stesso.
signals-use = Per usare un segnale, fai clic destro su un valore nell'ispettore della tela, oppure aggiungi una route nelle impostazioni di un pannello shader. Modificare un segnale qui modifica tutto ciò che lo segue.
signals-window-title = rox - Segnali

## Equaliser
eq-analyzer-bars = Barre
eq-analyzer-off = Nessun analizzatore
eq-analyzer-wave = Onda
eq-band-badge = Badge delle bande
    .description = Mostra quante bande non sono piatte, su un badge sopra l'icona
eq-band-label = Banda { $number }
eq-click-nothing = Niente
eq-click-open = Apri
eq-click-section = Clic
    .description = Cosa fa un clic: aprire la finestra dell'equalizzatore, o accendere e spegnere l'intera curva sul posto
eq-click-toggle = Commuta
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Cerca cuffie o auricolari (es. HD 600, AirPods, Zero)...
autoeq-search = Cerca in AutoEq
autoeq-searching = Ricerca in AutoEq in corso...
autoeq-loading = Caricamento database AutoEq
autoeq-none = Nessun profilo cuffie corrisponde a "{ $text }"
autoeq-failed = Errore AutoEq: { $reason }
autoeq-apply = Applica
autoeq-applied = Applicato
autoeq-import-file = Importa file di preset
autoeq-save = Salva
autoeq-saved = Salvato
autoeq-saved-info = Salvato come "{ $name }"
autoeq-save-failed = Impossibile scrivere il file di preset
autoeq-applied-info = Applicato: { $name } ({ $source })
autoeq-applied-info-preamp = Applicato: { $name } ({ $source }), preamplificazione { $db } dB
autoeq-imported-info = Importato: { $name }
autoeq-imported-info-preamp = Importato: { $name }, preamplificazione { $db } dB
autoeq-read-failed = Impossibile aprire il file: { $reason }
autoeq-parse-failed = Impossibile leggere il profilo: { $reason }
autoeq-import-untitled = Personalizzato
eq-convolver-spatial = Spaziale
eq-convolver-profile-label = Profilo
eq-convolver-no-file = Nessun IR caricato (Crossfeed integrato)
eq-convolver-load = Carica IR...
eq-convolver-clear = Cancella
eq-convolver-mode-label = Modalità
eq-convolver-mode-virtual-stereo = Stereo virtuale
eq-convolver-mode-surround-71 = Surround 7.1
eq-convolver-wet-label = Mix elaborato
eq-convolver-width-label = Ampiezza
eq-convolver-crossfeed-label = Crossfeed
eq-convolver-gain-label = Guadagno
eq-convolver-speakers-title = Livelli altoparlanti
eq-convolver-reset = Ripristina
eq-convolver-fl = Anteriore S
eq-convolver-fr = Anteriore D
eq-convolver-fc = Centrale
eq-convolver-sl = Laterale S
eq-convolver-sr = Laterale D
eq-convolver-bl = Posteriore S
eq-convolver-br = Posteriore D
eq-convolver-layout-hesuvi = HRIR HeSuVi a 14 canali
eq-convolver-layout-true-stereo = True Stereo (4 canali)
eq-convolver-layout-stereo = Stereo (2 canali)
eq-convolver-layout-mono = Mono (1 canale)
eq-convolver-layout-generic = IR multicanale
eq-convolver-error-load = Impossibile caricare la risposta all'impulso: { $reason }
eq-flatten = Appiattisci
eq-freq-label = Freq
eq-gain-label = Guadagno
eq-heading = Equalizzatore
eq-help-text = Trascina una banda per spostarla, scorri sopra una per allargarla o stringerla. L'elaborazione avviene prima del buffer che passa l'audio alla scheda, quindi uno spostamento impiega circa 120 ms per arrivare agli altoparlanti finché questa finestra è aperta.
eq-hint-off = Clicca per spegnerlo
eq-hint-on = Clicca per accenderlo
eq-hint-open = Clicca per aprire l'equalizzatore
eq-open = Apri l'equalizzatore
eq-preset-export = Esporta
eq-preset-export-default = Equalizzatore
eq-preset-name = Nome del preset
eq-preset-save = Salva preset
eq-presets = Preset
eq-preset-delete-body = Questo elimina il preset e lascia la curva attuale com'è.
eq-preset-overwrite-body = Questo sostituisce il preset salvato con la curva che senti adesso.
eq-readout-curve = Curva
eq-readout-icon = Icona
eq-readout-section = Lettura
    .description = L'icona, la curva di risposta come sparkline, o entrambe. La curva ha bisogno di una cinquantina di pixel di larghezza per essere leggibile
eq-reset-bands = Reimposta le bande
eq-shape-active = { $count ->
    [one] { $count } banda non piatta, picco { $peak } dB
   *[other] { $count } bande non piatte, picco { $peak } dB
}
eq-shape-flat = Piatto, ogni banda a 0 dB
eq-spatial-on = Spaziale acceso
eq-status-off = Equalizzatore spento
eq-status-on = Equalizzatore acceso
eq-title = Widget EQ
eq-widget-section = Widget
eq-width-label = Larghezza
eq-window-title = rox - Equalizzatore

## Keymap
keymap-close-window = Chiudi finestra
    .description = Chiude la finestra in primo piano. Assegnata ovunque, pannelli staccati compresi
keymap-decrease-font-size = Riduci la dimensione del testo
    .description = Abbassa di un passo la dimensione del testo in tutta l'app
keymap-focus-search = Vai alla query
    .description = Mette il cursore nel campo di ricerca della libreria
keymap-go-to-time = Vai al tempo
    .description = Digitare un istante e saltarci
keymap-step-backward = Passo indietro
    .description = Spostare la testina indietro di un passo
keymap-step-forward = Passo avanti
    .description = Spostare la testina avanti di un passo
keymap-group-browsing = Navigazione
keymap-group-editing = Modifica
keymap-group-library = Libreria
keymap-group-playback = Riproduzione
keymap-group-view = Vista
keymap-group-windows = Finestre
keymap-increase-font-size = Aumenta la dimensione del testo
    .description = Alza di un passo la dimensione del testo in tutta l'app
keymap-key-backspace = Backspace
keymap-key-delete = Canc
keymap-key-down = Giù
keymap-key-end = Fine
keymap-key-esc = Esc
keymap-key-home = Home
keymap-key-insert = Ins
keymap-key-left = Sinistra
keymap-key-page-down = Pag giù
keymap-key-page-up = Pag su
keymap-key-right = Destra
keymap-key-space = Spazio
keymap-key-tab = Tab
keymap-key-up = Su
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Maiusc
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Nuova finestra
    .description = Apre un'altra finestra di lavoro con il layout salvato
keymap-next-track = Traccia successiva
    .description = Passa alla traccia successiva in coda
keymap-open-about = Informazioni
    .description = Mostra la versione e i crediti
keymap-report-issue = Segnala un problema
    .description = Apre il modulo di segnalazione sul tracker del progetto
keymap-open-chat = IRC
    .description = Apre il canale IRC del progetto
keymap-open-discord = Discord
    .description = Apre il server Discord del progetto
keymap-open-console = Console
    .description = Apre la console dei log
keymap-open-equalizer = Equalizzatore
    .description = Apre la finestra dell'equalizzatore
keymap-open-preset-picker = Preset dello sfondo
    .description = Apre il selettore di preset Milkdrop per lo sfondo
keymap-open-quick-play = Ricerca
    .description = Apre il prompt cerca-e-riproduci sopra la finestra
keymap-open-command-palette = Palette dei comandi
    .description = Trova un comando per nome ed eseguilo
keymap-open-settings = Apri le impostazioni
    .description = Apre questa finestra
keymap-open-panel-settings = Impostazioni pannello
    .description = Apre la finestra delle impostazioni del pannello attivo
keymap-open-health = Stato della libreria
    .description = Apre la finestra dello stato della libreria, dove vengono contati la copertura dei tag e i problemi strutturali
keymap-open-power-search = Ricerca avanzata
    .description = Apre una finestra di ricerca con una query propria, così una ricerca qui lascia intatto lo spazio di lavoro
keymap-open-stats = Apri le statistiche
    .description = Apre la finestra delle statistiche di ascolto
keymap-open-recap = Apri le cronologie
    .description = Apre le cronologie dell'anno mostrato dalle statistiche, o dell'ultimo anno con ascolti
keymap-export-listens = Esporta gli ascolti
    .description = Salva ogni ascolto del periodo delle statistiche come CSV o JSON
keymap-open-tasks = Attività
    .description = Mostra a cosa sta lavorando rox in background
keymap-open-welcome = Benvenuto
    .description = Riapre la finestra di benvenuto
keymap-play-random = Riproduci a caso
    .description = Pesca una traccia a caso dalla libreria e la riproduce
keymap-play-similar = Riproduci brani simili
    .description = Estrae una traccia che suona come quella in riproduzione. Prima la libreria va descritta
keymap-previous-track = Traccia precedente
    .description = Torna alla traccia precedente
keymap-hide-app = Nascondi rox
    .description = Nasconde tutte le finestre di rox, come in ogni app per Mac. Un clic sull'icona nel Dock le riporta
keymap-hide-others = Nascondi altre
    .description = Nasconde tutte le altre app, come in ogni app per Mac. Mostra tutte, nel menu di rox, le riporta
keymap-quit = Esci
    .description = Esce da rox. Assegnata ovunque, visto che non c'è finestra da cui non debba funzionare
keymap-reset-font-size = Reimposta la dimensione del testo
    .description = Riporta la dimensione del testo a quella di serie
keymap-seek-backward = Sposta indietro
    .description = Torna indietro nella traccia in riproduzione
keymap-seek-forward = Sposta avanti
    .description = Va avanti nella traccia in riproduzione
keymap-stamp-line = Marca la riga del testo
    .description = Scrive la posizione di riproduzione sulla riga di testo in modifica
keymap-stamp-word = Marca la parola del testo
    .description = Scrive la posizione di riproduzione prima della parola successiva della riga di testo in modifica
keymap-playlist-cut = Taglia playlist o cartella
    .description = Segna la playlist o la cartella su cui si trova il cursore nel pannello Playlist, per incollarla in una cartella
keymap-playlist-paste = Incolla nella cartella
    .description = Sposta la playlist o la cartella tagliata nella cartella in cui si trova il cursore
keymap-ab-repeat = Ripeti A-B
    .description = Segna A, poi B, poi cancella
keymap-ab-clear = Cancella la sezione A-B
    .description = Scarta la sezione A-B e ogni passo segnato a metà
keymap-bookmark = Aggiungi segnalibro
    .description = Metti un segnalibro alla posizione attuale
keymap-bookmark-named = Aggiungi segnalibro con nome
    .description = Metti un segnalibro alla posizione attuale e dagli un nome
keymap-prev-bookmark = Segnalibro precedente
    .description = Tornare al segnalibro prima della posizione attuale
keymap-next-bookmark = Segnalibro successivo
    .description = Saltare al segnalibro successivo
keymap-cue = Aggiungi punto
    .description = Mettere un punto di sessione alla posizione in riproduzione. I punti durano finché rox resta aperto
keymap-cue-prev = Punto precedente
    .description = Tornare al punto prima della testina
keymap-cue-next = Punto successivo
    .description = Saltare al punto successivo
keymap-cue-clear = Cancella punti
    .description = Togliere tutti i punti di sessione dal brano in riproduzione
keymap-stop-playback = Ferma
    .description = Ferma la riproduzione e rilascia la traccia
keymap-toggle-playback = Riproduci / Pausa
    .description = Avvia la traccia corrente, o la mette in pausa dov'è
keymap-toggle-post-shader = Attiva o disattiva lo shader di overlay
    .description = Spegne e accende lo shader dello schermo. Assegnata ovunque, visto che uno shader può coprire i controlli con cui altrimenti lo si disattiverebbe
keymap-toggle-zoom = Ingrandisci il gruppo di pannelli
    .description = Riempie il dock con l'ultimo gruppo di pannelli cliccato, o ne esce
keymap-type-ahead-next = Corrispondenza successiva
    .description = Passa alla riga successiva che corrisponde a quanto digitato
keymap-type-ahead-prev = Corrispondenza precedente
    .description = Torna alla corrispondenza precedente di quanto digitato
keymap-next-tab = Scheda successiva
    .description = Mostra la scheda successiva del gruppo di pannelli attivo
keymap-prev-tab = Scheda precedente
    .description = Mostra la scheda precedente del gruppo di pannelli attivo
keymap-toggle-mute = Silenzia
    .description = Silenzia l'uscita senza perdere il livello. Premi di nuovo per ripristinarla
keymap-toggle-shuffle = Attiva o disattiva casuale
    .description = Attiva o disattiva la riproduzione casuale della coda
keymap-cycle-shuffle-mode = Scorri l'ordine casuale
    .description = Passa tra gli ordini della riproduzione casuale: a caso, i più simili per suono o album per album
keymap-cycle-loop = Scorri la ripetizione
    .description = Passa la ripetizione da spenta a tutti, a uno e di nuovo all'inizio
keymap-toggle-stop-after = Ferma dopo
    .description = Lascia finire il brano in riproduzione, poi mette in pausa. Premi di nuovo per annullare
keymap-toggle-continuation = Attiva o disattiva continua a suonare
    .description = Spegne la continuazione, o la riaccende con l'ultima strategia usata
keymap-sleep-off = Annulla il timer di spegnimento
    .description = Annulla un timer di spegnimento in corso, senza toccare la riproduzione
keymap-clear-queue = Svuota la coda
    .description = Svuota la coda dei prossimi brani. La traccia in riproduzione e il suo contesto restano
keymap-toggle-favourite = Attiva o disattiva preferito
    .description = Mette tra i preferiti la traccia in riproduzione, o le toglie il segno
keymap-rename-track = Rinomina traccia
    .description = Modifica il titolo dell'ultima traccia scelta in un elenco
keymap-trash-selection = Sposta la selezione nel cestino
    .description = Chiede se spostare nel cestino di sistema i file dei brani scelti per ultimi in un elenco
keymap-edit-tags = Modifica i tag
    .description = Apre l'editor dei tag sui brani scelti per ultimi in un elenco
keymap-play-next = Riproduci dopo
    .description = Mette i brani scelti per ultimi in un elenco subito dopo quello in riproduzione
keymap-add-to-queue = Aggiungi alla coda
    .description = Mette i brani scelti per ultimi in un elenco dietro a quelli già in attesa
keymap-jump-to-playing = Vai a ciò che è in riproduzione
    .description = Scorre fino alla traccia in riproduzione. Salta il pannello attivo se può, altrimenti tutti i pannelli della finestra
keymap-jump-to-playing-in = Vai a ciò che è in riproduzione in { $name }
keymap-pick-order = Scegli l'ordinamento
    .description = Apre la lista degli ordinamenti del pannello attivo
keymap-volume-up = Alza il volume
    .description = Alza il volume di un passo
keymap-volume-down = Abbassa il volume
    .description = Abbassa il volume di un passo
keymap-toggle-crossfade = Attiva o disattiva la dissolvenza incrociata
    .description = Spegne la dissolvenza, o la riaccende all'ultima durata usata
keymap-toggle-keep-groupings = Attiva o disattiva Tieni insieme i raggruppamenti
    .description = Cambia se le tracce con lo stesso raggruppamento restano insieme nella riproduzione casuale
keymap-toggle-crossfade-albums = Attiva o disattiva la dissolvenza dentro gli album
    .description = Cambia se la dissolvenza prende anche i confini tra tracce contigue di un album
keymap-toggle-speed = Alterna la velocità
    .description = Torna alla velocità normale, o all'ultima impostata
keymap-speed-up = Più veloce
    .description = Riproduce un passo più veloce, fino al doppio della velocità
keymap-speed-down = Più lento
    .description = Riproduce un passo più lento, fino a metà velocità
keymap-set-speed = Riproduci a una velocità
    .description = Riproduce a una velocità fissa
keymap-set-speed-to = Riproduci a { $speed }
keymap-toggle-keep-pitch = Attiva o disattiva Mantieni l'intonazione
    .description = Cambia se una velocità diversa lascia l'intonazione com'era
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Nightcore
    .description = Riproduci a 1,25x senza mantenere né spostare l'intonazione, più veloce e più acuto
keymap-daycore = Daycore
    .description = Riproduci a 0,85x senza mantenere né spostare l'intonazione, più lento e più grave
keymap-normal-speed = Velocità normale
    .description = Riproduci a 1x senza spostare l'intonazione, lasciando com'è Mantieni l'intonazione
keymap-pitch-up = Alza l'intonazione
    .description = Alza l'intonazione di un semitono, fino a un'ottava
keymap-pitch-down = Abbassa l'intonazione
    .description = Abbassa l'intonazione di un semitono, fino a un'ottava
keymap-reset-pitch = Ripristina l'intonazione
    .description = Riproduce all'intonazione data dalla velocità, senza spostamenti
keymap-set-pitch = Imposta l'intonazione
    .description = Sposta l'intonazione di un numero fisso di semitoni
keymap-set-volume = Imposta il volume
    .description = Porta il volume a un quarto, a metà, a tre quarti, al massimo o a zero
keymap-eq-preset = Preset dell'equalizzatore
    .description = Carica un preset salvato nell'equalizzatore e lo accende
keymap-output-device = Dispositivo di uscita
    .description = Scegli da dove esce il suono
keymap-play-playlist = Riproduci una playlist
    .description = Riproduci una playlist scelta per nome
keymap-play-genre = Riproduci un genere
    .description = Riproduci un intero genere, come fa la ricerca
keymap-restart-track = Riavvia la traccia
    .description = Riproduci la traccia corrente dall'inizio
keymap-shuffle-by = Casuale per
    .description = Attiva la riproduzione casuale nell'ordine che scegli: a caso, per somiglianza o per album
keymap-sleep-timer = Timer di spegnimento
    .description = Ferma la riproduzione allo scadere del tempo scelto
keymap-undo-queue = Annulla la modifica alla coda
    .description = Annulla l'ultima modifica fatta alla coda
keymap-edit-playing-tags = Modifica i tag della traccia in riproduzione
    .description = Apre l'editor dei tag sulla traccia in riproduzione
keymap-rate-playing = Valuta la traccia in riproduzione
    .description = Dà le stelle alla traccia in riproduzione, o le toglie
keymap-add-playing-to-playlist = Aggiungi la traccia in riproduzione a una playlist
    .description = Mette la traccia in riproduzione in fondo a una playlist
keymap-copy-playing = Copia artista e titolo della traccia in riproduzione
    .description = Copia l'artista e il titolo di ciò che è in riproduzione
keymap-reveal-playing = Mostra la traccia in riproduzione nella cartella
    .description = Mostra il file della traccia in riproduzione nel gestore file
keymap-show-playing-album = Mostra l'album della traccia in riproduzione
    .description = Apre la pagina dell'album in riproduzione
keymap-show-playing-artist = Mostra l'artista della traccia in riproduzione
    .description = Apre la pagina dell'artista in riproduzione
keymap-open-settings-page = Vai a una pagina delle impostazioni
    .description = Apre le impostazioni alla pagina che scegli
keymap-open-workspace = Apri uno spazio di lavoro
    .description = Applica uno spazio di lavoro scelto per nome. Chiede conferma prima di sostituire quello attuale
keymap-set-theme = Tema
    .description = Passa al chiaro, allo scuro o a quello del sistema
commands-choose = Scegli un'opzione
commands-minutes = { $minutes } min
commands-no-rating = Senza voto
commands-missing-playlist = Playlist mancante
commands-refused = { $command } non può usare "{ $name }"
commands-nothing-playing = Niente in riproduzione
commands-not-in-library = La traccia in riproduzione non è nella libreria
commands-not-a-file = La traccia in riproduzione non ha un file su questo computer
commands-nothing-to-undo = Non c'è nessuna modifica alla coda da annullare
commands-similar-not-ready = Per l'ordine per somiglianza la libreria va prima descritta
commands-no-album = La traccia in riproduzione non ha un album
commands-no-artist = La traccia in riproduzione non ha un artista
commands-ai-off = Quella pagina c'è solo con le funzioni di IA attive
commands-gone-playlist = Quella playlist non c'è più
commands-empty-playlist = { $name } non ha tracce
commands-gone-genre = Nessuna traccia della libreria ha il genere { $name }
commands-gone-preset = Non c'è nessun preset dell'equalizzatore chiamato { $name }
commands-gone-device = Il dispositivo di uscita { $name } non è collegato
commands-gone-workspace = Non c'è nessuno spazio di lavoro chiamato { $name }
commands-stars = { $count ->
    [one] { $count } stella
   *[other] { $count } stelle
}
keymap-cycle-replaygain-mode = Scorri la modalità ReplayGain
    .description = Passa tra le regole di livellamento lette dal motore: spento, traccia, album
keymap-toggle-exclusive-output = Attiva o disattiva l'uscita esclusiva
    .description = Riserva il dispositivo di uscita solo a rox, o lo restituisce. Ricostruisce la sessione in corso
keymap-toggle-eq = Attiva o disattiva l'equalizzatore
    .description = Cambia se l'equalizzatore modella l'uscita
keymap-flatten-eq = Appiattisci l'equalizzatore
    .description = Riporta ogni banda dell'equalizzatore a 0 dB
keymap-toggle-scrobbling = Attiva o disattiva lo scrobbling
    .description = Cambia se le tracce ascoltate vanno ai servizi di scrobble collegati
keymap-toggle-discord = Attiva o disattiva la presenza su Discord
    .description = Cambia se Discord mostra cosa sta suonando rox
keymap-toggle-broadcast = Attiva o disattiva la trasmissione Icecast
    .description = Avvia o ferma la trasmissione verso il server Icecast configurato nelle impostazioni
keymap-toggle-capture = Attiva o disattiva la registrazione dei brani
    .description = Cambia se i brani dalle sorgenti in streaming vengono salvati nella cartella delle registrazioni
keymap-close-panel = Chiudi pannello
    .description = Chiude il pannello attivo del gruppo di pannelli attivo
keymap-reopen-closed-panel = Riapri pannello chiuso
    .description = Riporta al suo posto l'ultimo pannello chiuso; i campi di testo, i canvas, la coda e le playlist tengono il loro annulla su questi tasti
keymap-new-empty-window = Finestra vuota
    .description = Apre una finestra dello spazio di lavoro senza nulla dentro
keymap-open-signals = Segnali
    .description = Apre la finestra dei segnali, il pool dietro le rotte di ogni pannello
keymap-open-composition = Composizione
    .description = Apre la finestra della composizione: i pannelli di questa finestra come sono disposti, e Converti in tela
keymap-import-workspace = Importa spazio di lavoro
    .description = Sceglie un file di spazio di lavoro e lo aggiunge alla raccolta
keymap-save-layout = Salva layout
    .description = Dà un nome alla disposizione attuale dei pannelli e la salva come preimpostazione
keymap-save-workspace = Salva spazio di lavoro
    .description = Dà un nome all'aspetto attuale e lo salva come pacchetto di spazio di lavoro
keymap-toggle-quit-to-tray = Attiva o disattiva resta nell'area di notifica
    .description = Decide se chiudere l'ultima finestra lascia rox in esecuzione nell'area di notifica
keymap-toggle-design-mode = Attiva o disattiva la modalità progettazione
    .description = Decide se i pannelli possono essere riorganizzati sul posto
keymap-pick-color = Scegli un colore
    .description = In modalità progettazione, tieni premuto per vedere quali impostazioni di colore disegnano la parte di un pannello sotto il puntatore. Un clic le apre
keymap-convert-layout-to-canvas = Converti layout in tela
    .description = Trasforma il layout di questa finestra in una tela, dopo una conferma
keymap-toggle-theme = Attiva o disattiva chiaro / scuro
    .description = Passa all'altro lato della palette. Attivo ovunque, dato che tutte le finestre condividono il tema
keymap-toggle-resize-lock = Attiva o disattiva il blocco del ridimensionamento
    .description = Decide se il ridimensionamento dei pannelli è riservato alla modalità progettazione
keymap-toggle-menubar = Attiva o disattiva nascondi la barra dei menu
    .description = Mostra la barra dei menu nella finestra, o la nasconde finché non si tiene premuto Alt
keymap-toggle-decorations = Attiva o disattiva le decorazioni di sistema
    .description = Passa le finestre dello spazio di lavoro dalla cornice di sistema a quella di rox
keymap-toggle-art-theming = Attiva o disattiva i colori del brano
    .description = Decide se la copertina del brano in riproduzione tinge la palette
keymap-toggle-art-tint = Attiva o disattiva i colori del brano su superfici e accento
    .description = Sceglie se la copertina tinge le superfici e l'accento o tutta la palette
keymap-toggle-double-size = Attiva/disattiva dimensione doppia
    .description = Disegna le finestre principali al doppio della dimensione chiesta dallo spazio di lavoro, o torna a quella
keymap-toggle-seams = Attiva o disattiva le giunzioni dei pannelli
    .description = Mostra o nasconde i divisori tra i pannelli
keymap-toggle-readings = Attiva o disattiva le letture dei nomi
    .description = Cambia se i nomi mostrano la lettura al posto della grafia dei tag
keymap-toggle-watch-folders = Attiva o disattiva la sorveglianza delle cartelle
    .description = Porta in libreria le modifiche ai file man mano che avvengono, o torna alla scansione a mano
keymap-toggle-backdrop-shader = Attiva o disattiva lo shader di sfondo
    .description = Accende o spegne lo shader sopra lo sfondo di copertina
keymap-toggle-backdrop-all-windows = Attiva o disattiva lo sfondo in tutte le finestre
    .description = Mette lo sfondo anche dietro le finestre secondarie, o lo tiene alle finestre di spazio di lavoro
keymap-toggle-milkdrop-hard-cuts = Attiva o disattiva i tagli netti di Milkdrop
    .description = Lascia che un battito forte tagli dritto al preset successivo, o solo sfumi tra l'uno e l'altro
keymap-random-milkdrop-preset = Preset Milkdrop casuale
    .description = Porta lo sfondo Milkdrop a un preset casuale della sua rotazione
keymap-toggle-milkdrop-backdrop = Attiva o disattiva lo sfondo Milkdrop
    .description = Accende o spegne il visual di Milkdrop dietro la finestra
keymap-toggle-milkdrop-lock = Attiva o disattiva il blocco del preset Milkdrop
    .description = Tiene fermo il preset Milkdrop attuale, o lo lascia ruotare di nuovo
keymap-toggle-mini = Attiva o disattiva il layout mini
    .description = Passa dal layout mini a quello primario e viceversa
keymap-switch-layout = Cambia layout
    .description = Passa a un layout salvato per nome, o da questo torna al primario
keymap-switch-layout-to = Passa a { $name }
keymap-view-back = Indietro
    .description = Mostra la vista che la Navigazione mostrava prima di questa
keymap-view-forward = Avanti
    .description = Mostra di nuovo la vista lasciata da Indietro
keymap-next-view = Vista successiva
    .description = Mostra la vista successiva della striscia, e dopo l'ultima torna alla prima
keymap-prev-view = Vista precedente
    .description = Mostra la vista precedente della striscia, e prima della prima passa all'ultima
keymap-toggle-navigation-fold = Riduci o espandi la Navigazione
    .description = Riduce a icone la barra della Navigazione, o la espande
keymap-show-view = Mostra vista/scheda
    .description = Mostra per nome una vista della Navigazione o un pannello in una scheda
keymap-show-view-to = Mostra { $name }
keymap-run-plugin-action = Esegui azione del plugin
    .description = Esegue un'azione offerta da uno dei tuoi plugin, sulla sorgente o sul brano in riproduzione
keymap-rescan-library = Riscansiona la libreria
    .description = Riscansiona tutte le cartelle memorizzate della libreria
keymap-abort-scan = Ferma la scansione
    .description = Ferma una scansione della libreria al file successivo. Quello che è già indicizzato resta
keymap-measure-replaygain = Misura il ReplayGain
    .description = Apri la finestra che misura il volume dei brani che non lo portano
keymap-analyze-tempo = Analizza il tempo
    .description = Apri la finestra che ascolta il battito dei brani senza BPM
keymap-build-acoustic = Crea i vettori acustici
    .description = Apri la finestra che costruisce i vettori letti dalla ricerca acustica
keymap-fill-sort-names = Riempi i nomi per l'ordinamento
    .description = Apri la finestra che chiede a MusicBrainz i nomi per l'ordinamento che mancano nei file
keymap-romanize-library = Romanizza la libreria
    .description = Apri la finestra che legge in lettere latine i titoli, gli album e gli artisti che non lo sono
keymap-download-lyrics = Scarica i testi mancanti
    .description = Apri la finestra che cerca il testo di ogni traccia che non ce l'ha
keymap-find-duplicates = Trova i duplicati
    .description = Apri il cercatore di duplicati sulla libreria
keymap-tag-genres = Assegna i generi
    .description = Apri l'assegnatore di generi sulle tracce senza genere

## Panel catalog
panel-catalog-album-carousel = Carosello album
panel-catalog-artist-grid = Griglia artisti
panel-catalog-biography = Biografia
panel-catalog-cover-art = Copertina
panel-catalog-drawer = Cassetto
panel-catalog-eq-widget = Widget EQ
panel-catalog-filter = Filtro
panel-catalog-folder-tree = Albero delle cartelle
panel-catalog-genre-grid = Griglia generi
panel-catalog-greeting = Benvenuto
panel-catalog-health-widget = Widget stato
panel-catalog-group-application = Applicazione
panel-catalog-group-arrangement = Disposizione
panel-catalog-group-catalogue = Catalogo
panel-catalog-group-controls = Controlli
panel-catalog-group-details = Dettagli
panel-catalog-group-plugins = Plugin
panel-catalog-group-renderers = Renderer
panel-catalog-group-visualizers = Visualizzatori
panel-catalog-group-widgets = Widget
panel-catalog-history = Cronologia
panel-catalog-bookmarks = Segnalibri
panel-catalog-stations = Stazioni
panel-catalog-menu = Menu
panel-catalog-metadata = Metadati
panel-catalog-navigation = Navigazione
panel-catalog-oscilloscope = Oscilloscopio
panel-catalog-overlay = Overlay
panel-catalog-playlists = Playlist
panel-catalog-queue = Coda
panel-catalog-queue-widget = Widget coda
panel-catalog-renderer = Renderer
panel-catalog-canvas = Tela
panel-catalog-seek = Avanzamento
panel-catalog-popover = Popover
panel-catalog-slide = Diapositiva
panel-catalog-spectrogram = Spettrogramma
panel-catalog-spectrum = Spettro
panel-catalog-stats-widget = Widget statistiche
panel-catalog-status = Stato
panel-catalog-track-info = Info traccia
panel-catalog-vu-meter = VU meter
panel-catalog-waveform = Forma d'onda
panel-catalog-window-controls = Controlli finestra

## Updater
updater-already-latest = già all'ultima versione
updater-checksum-mismatch = il checksum del download è { $digest }, non il { $expected } dichiarato dalla release
updater-checksum-missing-entry = { $sums } non ha una voce per { $name }; un download non verificabile viene rifiutato
updater-no-asset = la release non ha { $name }
updater-no-checksums = la release non ha { $sums }; un download non verificabile viene rifiutato
updater-no-release-build = nessuna build di release per questa piattaforma
updater-overran = il download ha superato la dimensione dichiarata dalla release
updater-release-changed = l'ultima release è cambiata dopo il controllo; cerca di nuovo gli aggiornamenti
updater-short = il download si è fermato a { $done } di { $bytes } byte
updater-size-mismatch = il server ha offerto { $claimed } byte, la release ne dichiara { $bytes }

## Last.fm
lastfm-import-matching = Confronto con la libreria
lastfm-import-read = { $count ->
    [one] Letta { $count } traccia preferita
   *[other] Lette { $count } tracce preferite
}
lastfm-import-stopped = { $count ->
    [one] Fermato dopo { $count } traccia preferita
   *[other] Fermato dopo { $count } tracce preferite
}
lastfm-import-matched = , { $count } con corrispondenza
lastfm-import-added = { $count ->
    [one] , { $count } aggiunta ai preferiti
   *[other] , { $count } aggiunte ai preferiti
}
lastfm-import-unknown = , { $count } non presenti nella tua libreria
lastfm-import-plays-read = { $count ->
    [one] Letto { $count } brano con riproduzioni
   *[other] Letti { $count } brani con riproduzioni
}
lastfm-import-plays-stopped = { $count ->
    [one] Fermato dopo { $count } brano
   *[other] Fermato dopo { $count } brani
}
lastfm-import-plays-matched = , { $count } con corrispondenza
lastfm-import-plays-updated = { $count ->
    [one] , { $count } riproduzione aggiunta
   *[other] , { $count } riproduzioni aggiunte
}
lastfm-import-history = Lettura della cronologia degli scrobble
lastfm-import-plays-counts = Lettura dei conteggi di riproduzione
lastfm-import-plays-writing = Scrittura della cronologia di riproduzione
lastfm-import-plays-dated = , { $count } con data reale
lastfm-import-plays-unknown = , { $count } di brani non presenti nella tua libreria
lastfm-import-plays-stopped-history = Interrotto dopo { $count } scrobble

## Tag tools
tags-editor-add-tag = Aggiungi
tags-editor-as-column = come colonna
tags-editor-clear-all = pulisci tutto
tags-editor-form-view = Modulo
tags-editor-format-unsupported-all = I tag di questo formato non si possono leggere o scrivere.
tags-editor-format-unsupported-some = Alcuni di questi file sono in un formato i cui tag non si possono leggere o scrivere.
tags-editor-guess-button = Indovina
tags-editor-guess-folded = { $count ->
    [one] { $status }, { $count } altro non mostrato
   *[other] { $status }, altri { $count } non mostrati
}
tags-editor-guess-help = / corrisponde alla cartella sopra, %skip% scarta
tags-editor-guess-match-count = { $hits ->
    [one] { $hits } di { $total } corrisponde
   *[other] { $hits } di { $total } corrispondono
}
tags-editor-guess-no-match = nessuna corrispondenza
tags-editor-guess-pattern-label = Schema
tags-editor-loading = Caricamento dei tag
tags-editor-look-up = Cerca
tags-editor-multiple-values = Valori multipli
tags-editor-clear-on-save = Pulizia al salvataggio
tags-editor-additional-tags = Tag aggiuntivi ({ $count })
tags-editor-remove = rimuovi
tags-editor-replace = sostituisci
tags-editor-replace-apply = Applica
tags-editor-replace-find = Trova
tags-editor-replace-help = Ogni occorrenza viene riscritta. Con regex, $1 inserisce il primo gruppo. I risultati vengono rifilati ai bordi.
tags-editor-replace-ignore-case = Ignora maiuscole
tags-editor-replace-match-count = { $hits ->
    [one] { $hits } di { $total } cambia
   *[other] { $hits } di { $total } cambiano
}
tags-editor-replace-regex = Regex
tags-editor-replace-with = Sostituisci
tags-editor-reveal = Mostra
tags-editor-save-errors = { $count ->
    [one] { $count } file fallito; { $error }
   *[other] { $count } file falliti; { $error }
}
tags-editor-saving-progress = Salvataggio { $done }/{ $total }
tags-editor-cue-pinned = Salvato. Righe PERFORMER aggiunte al foglio cue perché le tracce mantengano l'artista mostrato: { $count }
tags-editor-sort-names = Nomi per l'ordinamento
tags-editor-table-view = Tabella
tags-editor-tag-columns = Tag aggiuntivi
tags-editor-tag-field-conflict = il campo { $field } scrive questo tag
tags-editor-tag-key-placeholder = Nome del tag
tags-editor-tag-value-placeholder = Valore
tags-editor-tags-section = Tag
tags-editor-unknown-partial = { $count } di { $total }
tags-editor-unread-count = Non è stato possibile leggere i tag di { $failed } file su { $total }
tags-editor-will-clear = verrà pulito
tags-editor-will-remove = verrà rimosso
tags-editor-window-title = rox - Editor dei tag

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = File
tags-field-title = Titolo
tags-field-title-sort = Ordinamento titolo
tags-field-artist = Artista
tags-field-artist-sort = Ordinamento artista
tags-field-album-artist = Artista dell'album
tags-field-album-artist-sort = Ordinamento artista dell'album
tags-field-album = Album
tags-field-album-sort = Ordinamento album
tags-field-genre = Genere
tags-field-year = Anno
tags-field-original-date = Data originale
tags-field-track = N. traccia
tags-field-disc = Disco
tags-field-comment = Commento
tags-field-rating = Valutazione
tags-field-composer = Compositore
tags-field-release-type = Tipo di pubblicazione
tags-field-label = Etichetta
tags-field-media = Supporto
tags-field-release-country = Paese di pubblicazione
tags-field-work = Opera
tags-field-grouping = Raggruppamento
tags-field-grouping-tip = Le tracce di un album con lo stesso raggruppamento restano insieme nella riproduzione casuale quando «Tieni insieme i raggruppamenti» è attivo.
tags-field-conductor = Direttore
tags-field-lyricist = Paroliere
tags-field-arranger = Arrangiatore
tags-field-remixer = Remixer
tags-field-disc-subtitle = Sottotitolo del disco
tags-field-movement = Movimento
tags-field-movement-number = Numero del movimento
tags-field-catalog-number = Numero di catalogo
tags-field-barcode = Codice a barre
tags-field-release-status = Stato della pubblicazione
tags-field-asin = ASIN
tags-field-composer-sort = Compositore (ordinamento)
tags-field-compilation = Compilation
tags-field-mb-release-id = Pubblicazione MusicBrainz
tags-field-mb-release-group-id = Gruppo di pubblicazioni MusicBrainz
tags-field-mb-artist-id = Artista MusicBrainz
tags-field-mb-album-artist-id = Artista dell'album MusicBrainz
tags-field-mb-disc-id = Disco MusicBrainz
tags-field-lyrics = Testo
tags-field-tempo = Tempo
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = lo schema produce un nome di cartella o file vuoto
tags-guess-no-placeholders = nessun segnaposto
tags-guess-placeholders = Segnaposto
tags-guess-skip-renders-nothing = %skip% non ha niente da produrre
tags-guess-unclosed = % non chiuso
tags-guess-unknown-placeholder = segnaposto sconosciuto %{ $name }%
tags-matcher-blocked-arm = Attiva un campo per applicare
tags-matcher-blocked-no-match = Nessuna corrispondenza da applicare
tags-matcher-blocked-pick = Scegli una corrispondenza
tags-matcher-blocked-writing = Scrittura dei tag
tags-matcher-identify = Riconosci dal suono
tags-matcher-identify-no-duration = Manca la durata del brano per il riconoscimento
tags-matcher-match-count = { $count ->
    [one] 1 corrispondenza
   *[other] { $count } corrispondenze
}
tags-matcher-no-matches = Nessuna corrispondenza trovata
tags-matcher-pick-match = Scegli una corrispondenza
tags-matcher-search-failed = Ricerca fallita: { $error }
tags-matcher-searching = Ricerca
tags-matcher-tagging = Applicazione dei tag a { $track }
tags-matcher-window-title = rox - Trova metadati
tags-rename-blocked-cue = traccia cue, senza un file proprio
tags-rename-blocked-duplicate = due tracce puntano a questo nome
tags-rename-blocked-occupied = c'è già un file
tags-rename-blocked-outside-roots = fuori da ogni radice della libreria
tags-rename-blocked-unresolved = non ancora nel catalogo
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = { $count ->
    [one] { $count } file fallito; { $error }
   *[other] { $count } file falliti; { $error }
}
tags-rename-moving = Spostamento { $done }/{ $total }
tags-rename-nothing-to-move = Niente da spostare
tags-rename-pattern-help = / crea una cartella dalla radice della libreria, senza / rinomina sul posto, l'estensione segue il file
tags-rename-pattern-section = Schema
tags-rename-preview-section = Anteprima
tags-rename-unchanged = invariato
tags-rename-will-move = { $count ->
    [one] { $count } di { $total } verrà spostato
   *[other] { $count } di { $total } verranno spostati
}
tags-rename-window-title = rox - Rinomina file
tags-repair-affected-files = File interessati
tags-repair-section = Riparazione
tags-repair-check-to-repair = Spunta un file per ripararlo
tags-repair-scanning = Scansione in corso
tags-repair-scanning-progress = Scansione { $done }/{ $total }
tags-repair-count = { $count ->
    [one] 1 file
   *[other] { $count } file
}
tags-repair-count-so-far = { $count } finora
tags-repair-label-scope = Ambito
tags-repair-no-affected = Nessun file interessato trovato.
tags-repair-no-folder = Nessuna cartella da scansionare; aggiungine una alla libreria o scegline una.
tags-repair-pick-folder = Scegli una cartella...
tags-repair-progress = Riparazione { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Ripara
   *[other] Ripara ({ $count })
}
tags-repair-result = { $count ->
    [one] Riparato 1 file
   *[other] Riparati { $count } file
}
tags-repair-result-failed = { $count ->
    [one] Riparato { $count }, { $failed ->
        [one] { $failed } fallito
       *[other] { $failed } falliti
    }
   *[other] Riparati { $count }, { $failed ->
        [one] { $failed } fallito
       *[other] { $failed } falliti
    }
}
tags-repair-scan-first = Prima scansiona
tags-repair-scan-hint = Scansiona per trovare file con tag danneggiati che una riscrittura ripara.
tags-repair-select-all = Seleziona tutto
tags-repair-select-none = Deseleziona tutto
tags-repair-whole-library = Tutta la libreria
tags-repair-window-title = rox - Riparazione tag

tag-write-failed = Il file è rimasto intatto: { $detail }
tag-write-lyrics-wipe-failed = Impossibile cancellare i testi: { $reason }
tag-write-rating-failed = Impossibile salvare la valutazione di { $file }: { $reason }
tag-write-refused-format = rox non può scrivere tag in questo tipo di file. Il file non è stato modificato.
tag-write-refused-fragmented-mp4 = rox non può scrivere tag in un MP4 frammentato che usa offset assoluti. Il file non è stato modificato.
tag-write-refused-mp3-frame = Questo MP3 ha un frame { $frame } compresso, cifrato o raggruppato che rox non può riscrivere invariato. Il file non è stato modificato.
tag-write-refused-mp4-atom = Questo MP4 ha un tag { $atom } che rox non può riscrivere invariato. Il file non è stato modificato.
tag-write-refused-mp4-entry = Questo MP4 ha una voce di tag che rox non riesce a leggere. Il file non è stato modificato.
tag-write-refused-old-musepack = Questo file Musepack è precedente alla versione 7 e rox non può scrivervi tag. Il file non è stato modificato.
tag-write-refused-opus-comment = Questo file Opus ha un commento che rox non può riscrivere invariato. Il file non è stato modificato.
tag-write-refused-opus-cover = Questo file Opus ha una copertina che rox non riesce a decodificare. Il file non è stato modificato.
tag-write-refused-opus-header = L'intestazione dei commenti di questo file Opus non si può riscrivere invariata. Il file non è stato modificato.
tag-write-refused-opus-replaygain = I file Opus usano guadagni R128, quindi rox non vi scrive tag ReplayGain. Il file non è stato modificato.
tag-write-refused-opus-stream = Le pagine di questo file Opus sono disposte in un modo che rox non può riscrivere in sicurezza. Il file non è stato modificato.
tag-write-refused-tempo = rox non può scrivere un tempo in un file MP4. Il file non è stato modificato.
tag-write-refused-text-tag = rox non può scrivere { $field } in questo file. Il file non è stato modificato.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = Questo file ha più di un nome sul disco (un collegamento fisico). Salvarlo separerebbe quei nomi in copie distinte, quindi rox non l'ha toccato. Il file non è stato modificato. Per salvarlo comunque, attiva «Separa i collegamenti fisici al salvataggio» nelle impostazioni della libreria.
settings-library-break-hard-links = Separa i collegamenti fisici al salvataggio
    .description = Un file con più di un nome sul disco (un collegamento fisico) viene rifiutato quando ci salvi tag o una valutazione. Con questa opzione attiva il salvataggio va a buon fine: il nome salvato riceve una copia tutta sua con i nuovi tag, e tutti gli altri nomi tengono il vecchio file così com'era
tag-write-refused-mp4-cover-kind = I file MP4 salvano le copertine senza dire quale sia quale, quindi rox può impostare solo la copertina anteriore. Il file non è stato modificato.
cover-editor-no-slots = rox non può scrivere copertine in tutti i file selezionati, quindi non c'è niente da impostare. Le copertine vanno nei file MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio e Musepack.
cover-editor-front-only = I file MP4 tengono solo una copertina frontale, quindi gli altri tipi sono nascosti finché ne è selezionato uno.
tag-cue-no-home = Un foglio cue non ha una riga per { $field }. Scriverlo nel file audio cambierebbe tutte le tracce ricavate da esso.
tag-cue-track-number = Il numero di una traccia cue è la sua riga TRACK nel foglio, e rox non rinumera un foglio.
tag-cue-album-wide = Un foglio cue contiene { $field } una volta sola per tutte le tracce. Seleziona tutte le tracce del foglio con lo stesso valore per cambiarlo.
tag-cue-quote = { $field } contiene virgolette doppie, che un foglio cue non può memorizzare.
tag-cue-line-break = { $field } contiene un a capo, che un foglio cue non può memorizzare.
tag-cue-unencodable = { $field } contiene { $character }, che il testo { $encoding } di questo foglio cue non può memorizzare. Salvare il foglio in UTF-8 risolve il problema.
tag-cue-guessed-encoding = rox non può essere sicuro della codifica di questo foglio cue, quindi { $field } qui accetta solo caratteri ASCII semplici. Salvare il foglio in UTF-8 risolve il problema.
tag-cue-clear-title = Una traccia cue ha bisogno di un titolo, quindi non si può cancellare.
tag-cue-clear-inherited = { $field } di questa traccia è il valore del foglio cue per tutte le tracce, quindi non si può cancellare solo per questa traccia.
tag-cue-single-track = Questo foglio cue ha una sola traccia, quindi la libreria mostra i tag del file audio e una modifica al foglio non si vedrebbe.
tag-cue-utf16 = Questo foglio cue è salvato in UTF-16, che rox non scrive. Salvarlo in UTF-8 risolve il problema.
tag-cue-duplicate-track = Questo foglio cue dà lo stesso numero a due tracce, quindi rox non sa quali righe cambiare.
tag-cue-sheet-changed = Il foglio cue è cambiato dall'ultima scansione. Riesegui la scansione della cartella e riprova.
tag-cue-line-encoding = Una riga che rox cambierebbe non si rilegge nella codifica trovata per questo foglio cue. Salvare il foglio in UTF-8 risolve il problema.
tag-cue-encoding-would-change = Dopo questa modifica rox non riconoscerebbe più che questo foglio cue è in { $encoding }, e il resto verrebbe letto male. Salvare il foglio in UTF-8 risolve il problema.
tag-cue-cover = La copertina di una traccia cue è salvata nel suo file audio, condivisa da tutte le tracce ricavate da esso. Seleziona tutte le tracce di quel file nell'editor delle copertine per cambiarla.
tag-cue-unchanged = Il foglio cue non è stato modificato.
tag-write-failed-missing = Il file non c'è più, quindi non è stato scritto nulla.
tag-write-failed-not-a-file = Questa è una cartella, non un file musicale, quindi non è stato scritto nulla.
tag-write-failed-unreadable = rox non è riuscito a leggere i tag di questo file, quindi non ne ha scritto nessuno. Il file non è stato modificato: { $detail }
tag-write-failed-read-only = Il file è di sola lettura, quindi rox non l'ha toccato. Rendilo modificabile e salva di nuovo.
tag-write-failed-folder-read-only = rox non può creare file nella cartella di questo file, e salva tramite una copia lì. Il file non è stato modificato.
tag-write-failed-disk-full = Non c'è abbastanza spazio libero per la copia tramite cui salva rox. Il file non è stato modificato.
tag-write-failed-copy = rox non è riuscito a creare la copia tramite cui salva. Il file non è stato modificato: { $detail }
tag-write-failed-write = rox non è riuscito a scrivere i tag nella sua copia. Il file non è stato modificato: { $detail }
tag-write-failed-verify = La copia salvata non si è riletta come doveva, quindi rox ha tenuto l'originale: { $detail }
tag-write-failed-replace = rox non è riuscito a mettere la copia salvata al posto del file. Il file non è stato modificato: { $detail }
tag-write-failed-crashed = Il lettore di tag si è fermato su qualcosa in questo file. Il file non è stato modificato.


## Convert
convert-arg-names-file = "{ $token }" nomina un file; la destinazione viene dalla cartella e dallo schema
convert-section-output = Output
convert-section-preview = Anteprima
convert-arg-not-flag-or-value = "{ $token }" non è un flag né un valore per uno
convert-check-wrote-nothing = ffmpeg è uscito senza errori ma non ha scritto niente
convert-custom-ext-empty = L'estensione sceglie il contenitore, quindi ne serve una
convert-custom-ext-invalid = "{ $ext }" non è un nome di contenitore; lettere e cifre, senza punto
convert-dialog-browse = Sfoglia...
convert-dialog-check-passed = ffmpeg ha codificato un attimo di silenzio con questi, quindi funzionano
convert-dialog-check-waiting = La verifica con ffmpeg parte quando smetti di scrivere
convert-dialog-checking = Verifica con ffmpeg in corso
convert-dialog-choose-folder = Scegli una cartella in cui scrivere
convert-dialog-convert-button = Converti
convert-dialog-custom-label = Personalizzato
convert-dialog-custom-menu-item = Personalizzato...
convert-dialog-custom-note = Gli argomenti si dividono sugli spazi, quindi niente virgolette; la copertina incorporata non viene copiata nei formati personalizzati
convert-dialog-format-not-ready = Il formato digitato non ha ancora passato la verifica di ffmpeg
convert-dialog-label-extension = Estensione
convert-dialog-label-format = Formato
convert-dialog-label-into = In
convert-dialog-label-named = Chiamato
convert-dialog-mirror = Rispecchia le cartelle della libreria
convert-dialog-nothing-to-convert = Niente da convertire: ogni riga è saltata
convert-dialog-pattern-help = / crea una cartella, il formato imposta l'estensione
convert-dialog-pick-folder = Seleziona una cartella in cui scrivere
convert-dialog-span-note = { $count ->
    [one] { $count } ritagliato da un'immagine cue e taggato dalla libreria
   *[other] { $count } ritagliati da un'immagine cue e taggati dalla libreria
}
convert-dialog-will-convert = { $count ->
    [one] { $count } di { $total } verrà convertito
   *[other] { $count } di { $total } verranno convertiti
}
convert-dialog-window-title = rox - Converti
convert-ffmpeg-silent-failure = ffmpeg ha fallito senza dire perché
convert-flag-attach = -attach legge un file suo, cosa che qui non è permessa
convert-flag-f = È l'estensione a scegliere il contenitore, quindi -f non si tocca
convert-flag-i = L'ingresso è la traccia che hai scelto, quindi -i non si tocca
convert-flag-n = -n c'è già a ogni esecuzione
convert-flag-y = Qui niente sovrascrive, quindi -y non è disponibile; una destinazione che esiste viene saltata
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 kbps
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 kbps
convert-preset-wav = WAV
convert-skip-duplicate = due tracce puntano a questo nome
convert-skip-exists = già presente
convert-summary-failed = { $count ->
    [one] , { $count } fallito
   *[other] , { $count } falliti
}
convert-summary-files = { $count ->
    [one] 1 file
   *[other] { $count } file
}
convert-summary-line = { $files } in { $dest }
convert-summary-skipped = { $count ->
    [one] , { $count } saltato
   *[other] , { $count } saltati
}
convert-summary-stopped = Fermato dopo { $files } in { $dest }
convert-version-answered = { $binary } è partito, ma non ha riportato una versione

## Duplicates
duplicates-auto-select = Selezione automatica
duplicates-check-to-trash = Spunta le copie per cestinarle
duplicates-copy-count = { $count ->
    [one] 2 copie
   *[other] { $count } copie
}
duplicates-different-albums = album diversi
duplicates-filter-placeholder = Filtra per titolo, artista o cartella
duplicates-groups-summary = { $groups ->
    [one] 1 gruppo, { $extras ->
        [one] { $extras } copia in più
       *[other] { $extras } copie in più
    }
   *[other] { $groups } gruppi, { $extras ->
        [one] { $extras } copia in più
       *[other] { $extras } copie in più
    }
}
duplicates-library-loading = La libreria si sta ancora caricando; riprova tra poco.
duplicates-no-duplicates = Nessun duplicato trovato.
duplicates-no-filter-matches = Nessun gruppo corrisponde al filtro.
duplicates-policy-newest = Tieni il più recente
duplicates-policy-oldest = Tieni il più vecchio
duplicates-policy-quality = Tieni la qualità migliore
duplicates-scan-hint = Scansiona la libreria per trovare tracce che compaiono più di una volta.
duplicates-select-none = Deseleziona tutto
duplicates-selected-count = { $count ->
    [one] { $count } selezionato
   *[other] { $count } selezionati
}
duplicates-trash-button = { $count ->
    [0] Cestina
   *[other] Cestina ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] Spostato 1 file nel cestino
   *[other] Spostati { $count } file nel cestino
}
duplicates-trash-result-failed = { $count ->
    [one] Spostato { $count } nel cestino, { $failed ->
        [one] { $failed } fallito
       *[other] { $failed } falliti
    }
   *[other] Spostati { $count } nel cestino, { $failed ->
        [one] { $failed } fallito
       *[other] { $failed } falliti
    }
}
duplicates-trashing = Spostamento nel cestino { $done }/{ $total }
duplicates-window-title = rox - Duplicati

## Assegnatore di generi

tag-genres-empty = Ogni traccia ha un genere. Riproduci qualcosa per rietichettarlo.
tag-genres-heading = Assegna i generi
tag-genres-input-placeholder = Scrivi un genere
tag-genres-key-pick = Scegli
tag-genres-key-add = Aggiungi al campo
tag-genres-key-album = Tutto l'album
tag-genres-library-loading = La libreria si sta ancora caricando; riprova tra poco.
tag-genres-no-file = La libreria non ha nessun file per questa traccia.
tag-genres-no-suggestions = Niente da suggerire; scrivi un genere.
tag-genres-progress = { $at } di { $total } senza genere
tag-genres-skip = Salta
tag-genres-thinking = Lettura del vicinato
tag-genres-undo = Annulla
tag-genres-unwritable = Questa traccia sta dentro un'immagine cue condivisa, quindi il suo genere non si può scrivere. Saltala.
tag-genres-window-title = rox - Assegna i generi
tag-genres-looking-up = Chiedo a Last.fm
tag-genres-lookup = Cerca su Last.fm
tag-genres-auto-lookup = Automaticamente
tag-genres-lookup-found = Last.fm etichetta { $artist } come: { $tags }
tag-genres-lookup-none = Last.fm non ha tag per { $artist }.
tag-genres-lookup-off = La ricerca artisti online è disattivata nelle Impostazioni.
tag-genres-why-acoustic = { $count ->
    [one] { $count } traccia che suona simile
   *[other] { $count } tracce che suonano simili
}
tag-genres-why-album = { $count ->
    [one] { $count } traccia in questo album
   *[other] { $count } tracce in questo album
}
tag-genres-why-artist = { $count ->
    [one] { $count } traccia di questo artista
   *[other] { $count } tracce di questo artista
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Etichetta l'intero album della traccia e la sua { $count } vicina
   *[other] Etichetta l'intero album della traccia e le sue { $count } vicine
}
tag-genres-apply = Applica
tag-genres-queue-ask = Avviare la coda?
tag-genres-queue-ask-body = Premere un numero o fare clic su un suggerimento scrive subito quel genere nel file e passa alla traccia successiva. Lo stesso vale per un genere scritto da te. Annulla ripristina l'ultimo.
tag-genres-write-ask = Impostare il genere su { $genre }?
tag-genres-write-ask-body = { $count ->
    [one] Il genere viene scritto in { $count } file. Annulla ripristina quello di prima.
   *[other] Il genere viene scritto in { $count } file. Annulla ripristina quello di prima.
}
tag-genres-begin = Avvia coda
tag-genres-col-genre = Genere
tag-genres-col-match = Punteggio
tag-genres-col-why = Perché
tag-genres-current-genre = Genere: { $genre }
tag-genres-idle = Non c'è nulla in riproduzione. Avvia la coda per scorrere le tracce senza genere, o riproduci qualcosa per rietichettarlo.
tag-genres-idle-selected = Nessuna selezione. Seleziona una traccia per etichettarla, o avvia la coda per scorrere le tracce senza genere.
tag-genres-follow = Segui
tag-genres-no-genre = Ancora senza genere
tag-genres-stop = Ferma coda
tag-genres-untagged-count = { $count ->
    [one] { $count } traccia senza genere
   *[other] { $count } tracce senza genere
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Scrittura di { $done } su { $total }

## Smart playlists
smart-playlist-damaged = Le regole salvate di questa playlist sono danneggiate e non si possono leggere né modificare.
smart-playlist-edit-title = Modifica playlist intelligente
smart-playlist-limit-label = Limite
smart-playlist-limit-placeholder = Nessun limite
smart-playlist-locked = Le regole di questa playlist sono state salvate da una versione più recente di rox e non si possono modificare qui.
smart-playlist-match-count = { $count ->
    [one] 1 traccia corrisponde
   *[other] { $count } tracce corrispondono
}
smart-playlist-matched-tracks = Tracce corrispondenti
smart-playlist-new-title = Nuova playlist intelligente
smart-playlist-no-matches = Nessuna traccia corrisponde
smart-playlist-query-label = Query
smart-playlist-sort-default = Ordine predefinito
smart-playlist-sort-added = Data di aggiunta
smart-playlist-sort-label = Ordinamento
smart-playlist-unknown-field = "{ $field }:" non è un campo, quindi il termine corrisponde come testo semplice
smart-playlist-any-text = Qualsiasi testo
smart-playlist-face-rules = Regole
smart-playlist-face-text = Testo
smart-playlist-find-by = Trova brani con
smart-playlist-more-tags = Altri tag
smart-playlist-no-rule = Le regole non possono mostrare "{ $term }", quindi questa query resta testo
smart-playlist-op-at-least = è almeno
smart-playlist-op-at-most = è al massimo
smart-playlist-op-empty = è vuoto
smart-playlist-op-has = contiene
smart-playlist-op-has-not = non contiene
smart-playlist-op-in = è in
smart-playlist-op-is = è
smart-playlist-op-is-not = non è
smart-playlist-op-less = è meno di
smart-playlist-op-more = è più di
smart-playlist-op-never = mai
smart-playlist-op-no = no
smart-playlist-op-not-in = non è in
smart-playlist-op-not-within = non negli ultimi
smart-playlist-op-older = più di
smart-playlist-op-within = negli ultimi
smart-playlist-op-yes = sì
smart-playlist-rule-add = Aggiungi regola
smart-playlist-rule-blank = Senza valore, la regola è ignorata
smart-playlist-rule-blank-number = Senza numero, la regola è ignorata
smart-playlist-rule-every = Un brano deve rispettare ogni regola
smart-playlist-rule-never-in = Include i brani mai ascoltati
smart-playlist-rule-never-out = Esclude i brani mai ascoltati
smart-playlist-rule-number = Scrivi un numero intero
smart-playlist-rule-length = Inserisci minuti e secondi, come 3:30
smart-playlist-rule-rate = Inserisci una frequenza in kHz, come 44.1
smart-playlist-rule-path = Scrivi il percorso completo, come /Music/Jazz
smart-playlist-rule-quote = La ricerca non trova le virgolette, quindi vengono tolte
smart-playlist-rule-subfolders = Contano anche le sottocartelle
smart-playlist-slip-and = "{ $word }" viene cercato come testo. Ogni termine deve già corrispondere, quindi toglilo
smart-playlist-slip-days = "{ $term }" non è un numero di giorni. Scrivilo come lastplayed:<200d
smart-playlist-slip-folder = Per una sola cartella scrivi il percorso completo dopo il segno uguale, come folder:="/Music/Jazz"
smart-playlist-slip-hyphen = "{ $term }" viene cercato come testo. Il trattino esclude solo su un campo, come -title:live
smart-playlist-slip-lyrics = "{ $term }" viene cercato come testo semplice, non nei testi dei brani. has:lyrics trova i brani con il testo e -lyrics quelli senza
smart-playlist-slip-not = "{ $word }" viene cercato come testo. Per escludere, metti un trattino su un campo, come -genre:rock
smart-playlist-slip-number = "{ $term }" non è un numero. Scrivilo come { $field }:>=4
smart-playlist-slip-or = Non c'è un O, quindi "{ $word }" viene cercato come testo. Ogni termine deve corrispondere
smart-playlist-slip-stars = I voti vanno da 0 a 5
smart-playlist-slip-unit = "{ $word }" viene cercato come testo. I giorni si scrivono con una d senza spazio, come lastplayed:<200d
smart-playlist-slip-year = Gli anni non si possono confrontare. year:199 trova gli anni novanta
smart-playlist-unit-days = { $count ->
    [one] giorno
   *[other] giorni
}
smart-playlist-unit-days-ago = { $count ->
    [one] giorno fa
   *[other] giorni fa
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Chiedi
grouping-add-whole = Tutto il raggruppamento
grouping-add-onward = Dalla traccia in poi
grouping-add-picked = Solo ciò che scelgo
grouping-ask-intro = Le tracce di un album con lo stesso tag Raggruppamento possono andare insieme, come i brani che si legano uno all'altro. Ne hai scelte alcune e hai lasciato fuori le altre.
grouping-ask-name = Raggruppamento: { $name } ({ $album })
grouping-ask-reach = Questo tag nella tua libreria: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] { $count } altra traccia
   *[other] { $count } altre tracce
}
grouping-ask-more-groupings = { $count ->
    [one] { $count } altro raggruppamento
   *[other] { $count } altri raggruppamenti
}
grouping-ask-others = Altri tag Raggruppamento nella tua libreria: { $count }
grouping-ask-more = Altri { $count }
grouping-ask-queue = Cosa deve entrare nella coda quando aggiungi parte di un raggruppamento?
grouping-ask-playlist = Cosa deve entrare in una playlist quando aggiungi parte di un raggruppamento?
grouping-ask-whole = Aggiunge tutte le sue tracce, nell'ordine dell'album.
grouping-ask-onward = Aggiunge la traccia scelta e quelle che la seguono.
grouping-ask-picked = Aggiunge le tracce scelte e nient'altro. Scegli questo se i tuoi tag Raggruppamento sono generi o stati d'animo.
grouping-ask-adds = Stavolta anche: { $titles }
grouping-ask-adds-count = { $count ->
    [one] Stavolta è { $count } traccia in più.
   *[other] Stavolta sono { $count } tracce in più.
}
grouping-ask-adds-none = Stavolta non c'è altro da aggiungere.
grouping-ask-queue-later = D'ora in poi rox fa così quando aggiungi alla coda e non lo chiede più. Puoi cambiarlo in Impostazioni > Riproduzione.
grouping-ask-playlist-later = D'ora in poi rox fa così quando aggiungi a una playlist e non lo chiede più. Puoi cambiarlo in Impostazioni > Riproduzione.
grouping-ask-add = Aggiungi
playlist-create-not-savable = Dai un nome alla playlist per salvarla
playlist-create-placeholder = Nome della playlist
playlist-create-rename-title = Rinomina playlist
playlist-create-title = Nuova playlist
playlist-create-folder-title = Nuova cartella
playlist-create-folder-rename-title = Rinomina cartella
playlist-create-folder-placeholder = Nome della cartella
playlist-create-folder-not-savable = Dai un nome alla cartella per salvarla
playlist-create-in-folder = In { $folder }
playlist-create-in-rox = In rox
playlist-create-on-service = Su { $service }
playlist-create-where = Dove
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Dai un titolo alla traccia per salvarla
track-title-saving = Salvataggio del titolo
track-title-window-title = rox - Rinomina traccia

## Cover tools
cover-art-back = Retro
cover-art-disc = Disco
cover-art-front = Fronte
cover-artwork = Immagine
    .description = Quale immagine mostrare; uno slot che il file non ha ricade sulla copertina frontale
cover-animated = Copertina animata
    .description = Riproduce una copertina animata dalla cartella dell'album, come cover.gif, cover.webp o cover.mp4, mentre la musica suona
cover-animated-needs-ffmpeg = La copertina animata di questo album è un video, e per riprodurla serve FFmpeg.
cover-disc-style = Stile del disco
    .description = Rende l'immagine come un CD o come l'etichetta di un disco in vinile
cover-disc-off = Nessuno
cover-disc-cd = CD
cover-disc-vinyl = Vinile
cover-editor-choose-image = Scegli un'immagine
cover-editor-from-folder = Da { $file } nella cartella, non nel brano
cover-editor-multiple = Più immagini
cover-editor-none = Nessuna
cover-editor-not-an-image = Quel file non è un'immagine che rox può incorporare
cover-editor-not-decoded = Non è stato possibile decodificare quell'immagine
cover-editor-reading = Lettura della copertina attuale
cover-editor-remove = Rimuovi
cover-editor-replace = Sostituisci
cover-editor-revert = Ripristina
cover-editor-save-errors = { $count ->
    [one] { $count } file fallito; { $error }
   *[other] { $count } file falliti; { $error }
}
cover-editor-saving-progress = Salvataggio { $done }/{ $total }
cover-editor-search-online = Cerca online
cover-editor-section = Copertina
cover-editor-slot-back = Copertina posteriore
cover-editor-slot-front = Copertina frontale
cover-editor-slot-media = Supporto
cover-editor-slot-artist = Artista
cover-inspector-window-title = rox - Copertina
cover-inspector-fit = Adatta
cover-inspector-actual-size = 1:1
cover-inspector-copy = Copia
cover-inspector-save = Salva
cover-inspector-position = { $index } di { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent }%
cover-inspect = Vedi a grandezza intera
shader-read-error = lettura di { $path }: { $error }
plugin-sync-still-paging = { $collection } continua a paginare dopo { $pages } pagine
cover-editor-will-remove = Verrà rimossa
cover-editor-window-title = rox - Copertina
cover-matcher-blocked-fetching = Recupero dell'immagine intera
cover-matcher-blocked-no-cover = Nessuna copertina da impostare
cover-matcher-blocked-pick = Scegli una copertina per impostarla
cover-matcher-cover-count = { $count ->
    [one] 1 copertina
   *[other] { $count } copertine
}
cover-matcher-editor-closed = L'editor della copertina è stato chiuso
cover-matcher-no-covers = Nessuna copertina trovata
cover-matcher-search-failed = Ricerca fallita: { $error }
cover-matcher-searching = Ricerca
cover-matcher-set-cover = Imposta la copertina
cover-matcher-setting = Impostazione...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Formato immagine non supportato
cover-matcher-window-title = rox - Trova copertina
cover-spin = Rotazione
    .description = Ruota il disco mentre una traccia suona; vale per lo slot disco o per uno stile disco
cover-spin-disc = Ruota il disco
cover-spin-ramp = Rampa di rotazione
    .description = Quanto ci mette il disco ad arrivare a piena velocità, e a rallentare per inerzia
cover-spin-speed = Velocità di rotazione
    .description = Velocità piena, in giri al minuto
cover-fit = Adattamento
    .description = Adatta mostra l'immagine intera; Ritaglia riempie il pannello e taglia l'eccesso; Estendi lo riempie ignorando le proporzioni
cover-fit-crop = Ritaglia
cover-fit-letterbox = Adatta
cover-fit-stretch = Estendi
cover-search-blocked-format = Impossibile cercare una copertina: rox non può salvarla in questo file ({ $format })
cover-search-blocked-missing = Impossibile cercare una copertina: manca il file di questo brano
cover-search-blocked-offline = Impossibile cercare una copertina: tutte le fonti di copertine sono disattivate in Impostazioni > { $page }
cover-search-blocked-remote = Impossibile cercare una copertina: questo brano non è un file su questo computer
cover-search-blocked-unlisted = Impossibile cercare una copertina: questo brano non è nella tua libreria
cover-suggest-confirm = Conferma
cover-suggest-confirm-hint = Salva questa copertina nei file dell'album
cover-suggest-failed = Impossibile salvare la copertina: { $reason }
cover-title = Copertina
cover-preset-turntable = Giradischi
cover-preset-cd-player = Lettore CD
cover-preset-disc-scan = Scansione disco
cover-preset-preview = Anteprima

## Lyrics
lyrics-always-centered = Sempre al centro
    .description = Riempie le estremità così anche la prima e l'ultima riga possono stare al centro
lyrics-bold = Grassetto
lyrics-build-word-by-word = Segui le parole cantate
    .description = Fa correre una testina di lettura lungo la riga attiva. Sincronizzati lo fa per i testi con un tempo per ogni parola, Sempre lo stima per gli altri
lyrics-edge-bottom = Basso
lyrics-edge-top = Alto
lyrics-edit-clear = Rimuovi
lyrics-edit-clear-all-times = Tutti i tempi
lyrics-edit-clear-word-times = Tempi delle parole
lyrics-edit-detail-by = Foglio di
lyrics-edit-detail-language = Cantata in
lyrics-edit-detail-length = Durata
lyrics-edit-details = Dettagli
lyrics-edit-details-fill = Prendi dalla traccia
lyrics-edit-format-plain = testo semplice
lyrics-edit-hint-line = per marcare una riga, o
lyrics-edit-hint-to-save = per salvare,
lyrics-edit-hint-word = per marcare una parola
lyrics-edit-language-invalid = Un codice di lingua è come en, ja o ja-Latn
lyrics-edit-loading = Caricamento del testo
lyrics-edit-lyrics = Modifica il testo
lyrics-edit-needs-times = Traduzioni, letture e voci appaiono quando le righe hanno dei tempi
lyrics-edit-offset = Scostamento
lyrics-edit-offset-unit = s
lyrics-edit-reading = Lettura
lyrics-edit-reading-for = Lettura di
lyrics-edit-reading-kana = Scrivi la lettura in hiragana o katakana
lyrics-edit-reading-kanji-only = Una lettura va sopra i soli kanji, quindi seleziona solo i kanji
lyrics-edit-reading-pick = Seleziona dei kanji nel testo, o metti il cursore accanto, per dare loro una lettura
lyrics-edit-reading-placeholder = Come si legge, in kana
lyrics-edit-saves-beside = Salva come { $format } in { $file }, il file { $old } resta
lyrics-edit-saves-sidecar = Salva come { $format } in { $file }
lyrics-edit-saves-store = Salva come { $format } nella cartella dei testi di rox
lyrics-edit-saves-tag = Salva come { $format } nel tag del testo della traccia
lyrics-edit-saving = Salvataggio
lyrics-edit-section = Testo
lyrics-edit-stamp = Marca
lyrics-edit-stamp-time = Marca { $time }
lyrics-edit-stamp-word = Marca parola
lyrics-edit-translating = Traduzione di
lyrics-edit-translation = Traduzione
lyrics-edit-translation-no-line = Metti il cursore su una riga del testo per tradurla
lyrics-edit-translation-placeholder = Scrivi la traduzione, poi premi Invio
lyrics-edit-voice = Voce
lyrics-edit-voice-add = Aggiungi
lyrics-edit-voice-for = Voce di
lyrics-edit-voice-no-line = Metti il cursore su una riga del testo, o selezionane più di una, per dare loro una voce
lyrics-edit-voice-none = Nessuna voce
lyrics-edit-voice-placeholder = Nuova voce
lyrics-edit-warning-count = { $at } di { $count }
lyrics-edit-warning-empty-voice = Questa voce non ha nome, quindi la riga non ne ha
lyrics-edit-warning-line = Riga { $line }
lyrics-edit-warning-offset = Lo scostamento non è un numero, quindi viene ignorato
lyrics-edit-warning-orphan-background = Questo coro non ha una riga di testo sopra, quindi non appare
lyrics-edit-warning-orphan-translation = Questa traduzione non ha una riga di testo sopra, quindi non appare
lyrics-edit-warning-reading = Una lettura va in kana sopra i soli kanji, quindi questa appare come testo
lyrics-edit-warning-time = Questo tempo non si legge, quindi la riga non appare
lyrics-edit-warning-translation = Il codice di lingua di questa traduzione non si legge, quindi non appare
lyrics-edit-warning-translation-voice = Una traduzione prende la voce della sua riga, quindi la voce qui viene ignorata
lyrics-edit-warning-untimed = Questa riga non ha ancora un tempo, quindi non appare mentre suona la canzone
lyrics-edit-warning-word-time = Un tempo di parola su questa riga non si legge, quindi appare come testo
lyrics-edit-window-title = rox - Modifica testo
lyrics-fade-lines-in = Dissolvi le righe in entrata
    .description = Accende in dissolvenza una riga attenuata quando diventa quella attiva
lyrics-falloff-edge = Lato di attenuazione
    .description = Quale lato della riga attiva viene smorzato dall'attenuazione
lyrics-find-online = Trova il testo online...
lyrics-follow-playback = Segui la riproduzione
    .description = Fa scivolare la riga attiva al centro mentre scorre un testo sincronizzato
lyrics-line-accent = Evidenzia la riga corrente
    .description = Mostra la riga cantata nel colore d'accento
lyrics-wheel = Rotella del mouse
    .description = Cosa fa la rotella mentre un testo sincronizzato segue il brano. Sfoglia il testo scorre il foglio senza toccare il brano, torna alla riga cantata dopo qualche secondo e non fa nulla dove ci sta una sola riga. Sposta la riproduzione salta nel brano riga per riga
lyrics-wheel-browse = Sfoglia il testo
lyrics-wheel-seek = Sposta la riproduzione
lyrics-font = Carattere
    .description = Il carattere dei testi; il predefinito segue quello dell'app
lyrics-furigana = Furigana
    .description = Mostra le letture del testo in piccolo sopra i kanji a cui appartengono
lyrics-gap-threshold = Soglia dello stacco
    .description = Quanto deve durare un'intro o uno stacco prima di ricevere una pausa
lyrics-follow-words-off = No
lyrics-follow-words-synced = Sincronizzati
lyrics-follow-words-always = Sempre
lyrics-head-build = Costruzione
lyrics-head-fill = Riempimento
lyrics-hide-upcoming = Nascondi le righe successive
    .description = Tiene fuori vista ogni riga che la testina non ha ancora raggiunto, così il foglio si scopre mentre suona
lyrics-one-line = Una riga alla volta
    .description = Mostra solo la riga cantata, centrata nel pannello, così ci sta anche in un pannello basso
lyrics-lead-in-rest = Pausa d'ingresso
    .description = Mostra una pausa vuota prima di un'intro lunga, così la prima riga appare in dissolvenza quando arriva
lyrics-line-falloff = Attenuazione delle righe
    .description = Quanto si smorza ogni riga per ogni passo di distanza da quella attiva
lyrics-line-spacing = Interlinea
    .description = Quanto distano tra loro le righe sincronizzate, come multiplo della dimensione del testo
lyrics-look-again = Cerca di nuovo
lyrics-mark-dots = Punti
lyrics-mark-note = Nota
lyrics-marked-notice = Segnato senza testo
lyrics-matcher-blocked-no-match = Nessuna corrispondenza da applicare
lyrics-matcher-blocked-pick = Scegli una corrispondenza da applicare
lyrics-matcher-blocked-saving = Salvataggio delle parole
lyrics-matcher-match-count = { $count ->
    [one] 1 corrispondenza
   *[other] { $count } corrispondenze
}
lyrics-matcher-no-query = Questa traccia non ha artista e titolo su cui cercare
lyrics-matcher-pick-preview = Scegli una corrispondenza da vedere in anteprima
lyrics-matcher-raw = Testo grezzo
lyrics-matcher-search-failed = Ricerca fallita: { $error }
lyrics-matcher-searching = Ricerca
lyrics-matcher-no-matches = Nessuna corrispondenza trovata
lyrics-matcher-synced-tag = { $provider }  sincronizzato
lyrics-matcher-word-synced-tag = { $provider }  sincronizzato parola per parola
lyrics-matcher-window-title = rox - Trova testo
lyrics-no-lyrics-notice = Nessun testo
lyrics-no-lyrics-track = Nessun testo per questa traccia
lyrics-pick-match = { $count ->
    [one] Vedi { $count } corrispondenza
   *[other] Scegli tra { $count } corrispondenze
}
lyrics-read-head-style = Testina di lettura
    .description = Come la riga attiva mostra la testina: un riempimento karaoke che la attraversa, o ogni parola che si costruisce a turno
lyrics-rest-in-gaps = Pausa negli stacchi
    .description = Passa a una pausa vuota durante un lungo stacco strumentale invece di tenere l'ultima riga
lyrics-rest-marker = Segno di pausa
    .description = Cosa mostra una riga senza parole in un testo sincronizzato, gli stacchi e le righe vuote
lyrics-hide-notices = Nascondi avvisi vuoti
    .description = Lascia vuota la faccia senza brano o senza testo; il pulsante di ricerca e il nome del brano seguono i loro interruttori
lyrics-hide-empty = Chiudi senza testo
    .description = Senza brano o senza testo il pannello non occupa spazio, e i pannelli intorno si avvicinano
lyrics-search-button = Pulsante di ricerca online
    .description = Mostra il pulsante di ricerca sulla schermata vuota; il menu col clic destro trova comunque i testi
lyrics-search-online = Cerca online
lyrics-show-song-name = Mostra il nome del brano
    .description = Mostra il nome della traccia sulla schermata vuota, sopra la riga del testo mancante
lyrics-text-size = Dimensione testo
    .description = Il testo del brano; l'altezza delle righe sincronizzate lo segue
lyrics-title = Testo
lyrics-title-unsynced = Titolo sui non sincronizzati
    .description = Fissa il titolo della traccia sopra un testo non sincronizzato, così un pannello basso lo mostra comunque
lyrics-translation = Traduzione
lyrics-translations = Traduzioni
    .description = Mostra la traduzione del testo in una riga più piccola sotto ogni verso; il menu sceglie la lingua quando ce ne sono diverse
lyrics-unsure-notice = Nessuna corrispondenza era abbastanza sicura da salvarla
lyrics-unsung-dim = Attenuazione del non cantato
    .description = Quanto il riempimento smorza la parte della riga attiva non ancora cantata
lyrics-voice-colours = Colora le voci
    .description = Tingi le righe di ogni voce in un duetto o in un brano corale per distinguerle dal resto
lyrics-wipe-lyrics = Cancella i testi
lyrics-word-accent = Evidenzia le parole nuove
    .description = Con Costruzione, ogni parola appare nel colore d'accento e passa poi al colore del testo
lyrics-wrap-lines = Manda a capo le righe lunghe
    .description = Lascia che una riga troppo larga per il pannello prosegua su un'altra riga invece di essere tagliata
lyrics-preset-karaoke = Karaoke
lyrics-preset-teleprompter = Teleprompter
lyrics-preset-quiet = Discreta

## Analysis passes
pass-acoustic-body = { $model } ricava come suona ognuna, così la libreria può trovare musica che assomiglia a ciò che è in riproduzione. Tutto gira su questa macchina, e ciò che è già descritto viene saltato. { $lands }
pass-acoustic-lands-database = I risultati vanno nel database della libreria e i tuoi file restano intatti.
pass-acoustic-lands-tags = I risultati vanno nel database della libreria e, per MP3, FLAC, Opus, WavPack, Monkey's Audio e Musepack, anche nei tag di ogni file, così restano anche se il database viene ricostruito. Gli altri formati tengono solo la copia nel database.
pass-acoustic-title = { $count ->
    [one] Analizzare 1 traccia?
   *[other] Analizzare { $count } tracce?
}
pass-analyze = Analizza
pass-estimate-at = { $estimate } con { $workers_phrase }.
pass-estimate-button = Stima
pass-estimating = Stima in corso...
pass-measure = Misura
pass-no-estimate = Su questa macchina non è ancora stato eseguito niente, quindi non c'è una stima. Stima cronometra qualche traccia e ricava il resto da lì.
pass-replaygain-body = Ogni file viene decodificato e misurato così può suonare al volume a cui è stato masterizzato. Gli album si misurano interi quando a tutte le loro tracce manca il guadagno. { $lands }
pass-replaygain-lands-database = I numeri vanno nel database della libreria e i tuoi file restano intatti.
pass-replaygain-lands-tags = I numeri vengono riscritti nei tag di ogni file, dove ogni altro lettore li legge.
pass-replaygain-title = { $count ->
    [one] Misurare 1 traccia?
   *[other] Misurare { $count } tracce?
}
pass-tempo-body = Di ogni file vengono decodificate due finestre da mezzo minuto e contati i battiti, e se le due non concordano ne vengono lette altre, così la libreria può mostrare a che andatura va una traccia. Funziona meglio sulla musica registrata a click e salta tutto ciò che non riesce a misurare. I numeri vanno nel database della libreria e i tuoi file restano intatti.
pass-tempo-retry-body = Un passaggio precedente ha già ascoltato queste tracce e non ci ha trovato battito. Riprovare le decodifica tutte da capo, quindi conviene solo dopo che il conteggio dei battiti è migliorato.
pass-tempo-retry-title = { $count ->
    [one] Riascoltare 1 traccia rifiutata?
   *[other] Riascoltare { $count } tracce rifiutate?
}
pass-tempo-title = { $count ->
    [one] Trovare il tempo di 1 traccia?
   *[other] Trovare il tempo di { $count } tracce?
}
pass-timing = Cronometraggio di qualche traccia
pass-timing-failed = Impossibile cronometrare questa libreria: { $error }
pass-fill = Riempi
pass-sortnames-body = Ogni artista viene cercato su MusicBrainz per la grafia latina sotto cui si ordina, così 米津玄師 finisce sotto la Y. Il servizio consente una richiesta al secondo, ed è questo a dettare il passo. Le risposte finiscono nel database della libreria; i tuoi file non vengono mai toccati.
pass-sortnames-scope-all = Cerca anche i nomi che si ordinano già in alfabeto latino
pass-romanize = Romanizza
pass-romanize-body = Ogni titolo, album e artista ancora senza nome per l'ordinamento viene letto in lettere latine, così レモン si trova digitando "lemon". Coreano e cinese non hanno bisogno di altro. I kanji giapponesi richiedono il dizionario da Impostazioni > Libreria, e IPADIC sbaglia i nomi abbastanza spesso da rendere l'editor dei tag il posto dove correggerlo. Le risposte finiscono nel database della libreria; i tuoi file non vengono mai toccati.
pass-romanize-title = { $count ->
    [one] Leggere 1 nome in lettere latine?
   *[other] Leggere { $count } nomi in lettere latine?
}
pass-romanize-skips-kanji = { $kanji } valori su { $total } sono in kanji e verranno saltati finché il dizionario giapponese non è installato. Si prende da Impostazioni > Libreria.
pass-sortnames-title = { $count ->
    [one] Cercare 1 artista?
   *[other] Cercare { $count } artisti?
}
pass-workers = Worker

## Search
quick-play-comfortable-rows = Righe comode
    .description = Dai più altezza a ogni risultato
settings-application-show-in = Clic su album e artisti
    .description = Adattivo aggiunge un tag al campo della query se lo spazio di lavoro ne ha uno, altrimenti apre la ricerca. Ricerca apre sempre la ricerca, anche dal campo della query
settings-application-show-in-search = Ricerca
settings-application-show-in-adaptive = Adattivo
quick-play-whole = Album, artisti e generi
    .description = Cosa fa un clic su un album, un artista o un genere nei risultati
quick-play-whole-show = Mostra
quick-play-track = Brani
    .description = Cosa fa un clic su un brano nei risultati
quick-play-dim = Scurisci lo sfondo
    .description = Scurisce la finestra principale dietro la ricerca
quick-play-keep-open = Tieni aperta
    .description = Lascia aperta la ricerca sopra la finestra principale dopo una scelta
quick-play-terms = Termini di ricerca
    .description = Mostra termini come title: e year: sotto i risultati
quick-play-display = Opzioni di visualizzazione
quick-play-cover = Copertina
    .description = Mostra una miniatura della copertina a sinistra di ogni risultato
quick-play-duration = Durata
    .description = Mostra la durata di ogni risultato a destra
quick-play-search-placeholder = Cerca nella libreria
quick-play-library-empty = La libreria è vuota
quick-play-subtitle = Sottotitolo
    .description = Mostra artista e album sotto ogni risultato
quick-play-syntax-absent = Righe senza alcun valore
    .example = -year
quick-play-syntax-exclude = Tutto tranne le corrispondenze
    .example = -genre:rock
quick-play-syntax-field = Fissa un campo, virgolette per i valori con spazi
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Qualsiasi altro tag nei file, in base al nome
    .example = tag:mood:calm
quick-play-syntax-free = Corrisponde a titolo, artista, artista dell'album, album o genere
    .example = daft punk
quick-play-syntax-numeric = Confronta un numero; plays:0 e added:<90d funzionano allo stesso modo
    .example = rating:>=4
quick-play-syntax-length = Più lunghi di cinque minuti
    .example = length:>5:00
quick-play-syntax-lyrics = Brani con il testo
    .example = has:lyrics
quick-play-syntax-title = Sintassi di ricerca
quick-play-syntax-year = Sono cifre, quindi un prefisso prende tutto il decennio
    .example = year:199
quick-play-hint-folder = una cartella e il suo contenuto
quick-play-hint-not-within = { $count ->
    [one] non nell'ultimo giorno
   *[other] non negli ultimi { $count } giorni
}
quick-play-hint-not-within-or-never = { $count ->
    [one] non nell'ultimo giorno, o mai
   *[other] non in { $count } giorni, o mai
}
quick-play-hint-older = { $count ->
    [one] più di un giorno fa
   *[other] più di { $count } giorni fa
}
quick-play-hint-played = ascoltato almeno una volta
quick-play-hint-played-more = { $count ->
    [one] ascoltato più di una volta
   *[other] ascoltato più di { $count } volte
}
quick-play-hint-stars = { $count ->
    [one] 1 stella
   *[other] { $count } stelle
}
quick-play-hint-stars-up = { $count ->
    [one] 1 stella o più
   *[other] { $count } stelle o più
}
quick-play-hint-unplayed = mai ascoltato
quick-play-hint-unrated = senza voto
quick-play-hint-within = { $count ->
    [one] nell'ultimo giorno
   *[other] negli ultimi { $count } giorni
}
quick-play-syntax-folder = Una cartella e il suo contenuto, da qualsiasi parte del percorso
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Solo quella cartella e il suo contenuto, dal percorso completo
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Ascoltato negli ultimi 30 giorni
    .example = lastplayed:<30d
quick-play-syntax-stale = Non ascoltato negli ultimi 200 giorni, o mai
    .example = -lastplayed:<200d
quick-play-tag-album = Album
quick-play-tag-artist = Artista
quick-play-tag-genre = Genere

## Drawer panel
drawer-add-tooltip = Aggiungi pannello cassetto
drawer-slot-drawer = Pannello del cassetto: { $panel }
drawer-answers = Risponde a
    .description = Quali selezioni aprono il cassetto: solo il suo pannello principale, o qualsiasi pannello esterno
drawer-dim = Attenua
    .description = Quanto si attenua il pannello principale dietro il cassetto aperto
drawer-edge = Lato
    .description = Il lato contro cui poggia il cassetto e da cui scivola fuori
drawer-edge-bottom = Basso
drawer-edge-top = Alto
drawer-handle = Maniglia
    .description = Mostra la presa sul lato del pannello. Nascosta, del cassetto non si vede niente finché non c'è una scelta, e la presa poi resta finché dura la selezione, così un cassetto che si è richiuso si può tirare di nuovo fuori
drawer-open-on = Apri con
    .description = Passare sulla maniglia apre sempre il cassetto; Selezione lo apre anche a una scelta nel pannello principale
drawer-pin-open = Tieni aperto
drawer-reveal = Apertura
    .description = Quanto del pannello copre il cassetto aperto
drawer-scope-elsewhere = Altrove
drawer-scope-main = Pannello principale
drawer-title = Cassetto
drawer-trigger-hover = Passaggio
drawer-trigger-selection = Selezione

## Popover panel

popover-color = Colore
popover-empty = Vuoto. Attiva la modalità progettazione per aggiungere un pannello
popover-fit = Adatta al contenuto
    .description = Si apre all'altezza dell'elenco che contiene, qualunque sia l'altezza qui sotto. Un pannello senza un'altezza propria si apre all'altezza qui sotto
popover-height = Altezza
    .description = Quanto è alto il pannello aperto. Si restringe in una finestra con meno spazio
popover-icon = Icona
    .description = L'icona del pulsante. Senza icona né etichetta mostra quella del pannello che apre
popover-label = Etichetta
    .description = Il testo del pulsante, accanto all'icona o al suo posto
popover-preset-playback-menu = Menu di riproduzione
popover-slot-panel = Pannello del popover: { $panel }
popover-title = Popover
popover-width = Larghezza
    .description = Quanto è largo il pannello aperto. Si restringe in una finestra con meno spazio

## Mini player
mini-tip-back = Torna al layout completo
mini-tip-shrink = Riduci al lettore mini

## System tray
tray-open = Apri
tray-pause = Pausa
tray-play = Riproduci
tray-quit = Esci

## Window controls
window-controls-close = Chiudi
window-controls-maximize = Ingrandisci
window-controls-exit-fullscreen = Esci da schermo intero
window-controls-fullscreen-zoom = Schermo intero, oppure Opzione-clic per ingrandire
window-controls-mini-toggle = Interruttore mini
window-controls-minimize = Riduci a icona
window-controls-pieces = Pulsanti
    .description = Trascina lungo la barra per riordinare; trascina tra le righe, o usa la x e il più di un chip, per nascondere e mostrare. L'interruttore mini compare quando un layout mini è assegnato
window-controls-pin = Fissa
window-controls-pin-mini-only = Fissa solo in mini
    .description = Mostra il pulsante per fissare solo mentre la finestra è sul layout mini. Su Wayland fissare richiede KWin e un'installazione fuori da Flatpak
window-controls-pin-tip-off = Smetti di tenere sopra le altre finestre
window-controls-pin-tip-on = Tieni sopra le altre finestre
window-controls-style = Stile
    .description = Icone piatte, o i semafori di macOS
window-controls-style-icons = Icone
window-controls-title = Controlli finestra
window-controls-traffic-lights = Semafori

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Analisi
viz-section-color = Colore
viz-section-peaks = Picchi
viz-section-playback = Riproduzione
viz-section-scale = Scala
viz-section-signal = Segnale

## Spectrum panel
spectrum-attack = Attacco
    .description = Quanto impiega una banda a salire quasi del tutto verso un livello più forte
spectrum-axis-labels = Etichette degli assi
    .description = Segna l'intervallo lungo il pannello: ottave (C1, C2, ...) o frequenze (100, 1k, 10k)
spectrum-bar-gap = Spazio tra le barre
    .description = Spazio tra le barre, spazi più larghi fanno stare meno barre
spectrum-bar-width = Larghezza barra
    .description = Quanto spessa si disegna ogni barra, barre più sottili fanno stare più bande
spectrum-block-gap = Spazio tra i blocchi
    .description = La giunzione tra le celle di una pila
spectrum-block-height = Altezza blocco
    .description = Quanto alta si disegna ogni cella di una pila
spectrum-cap-gravity = Gravità dei picchi
    .description = Quanto forte cadono i segni di picco quando la banda si abbassa
spectrum-ceiling = Tetto
    .description = Livello che riempie una banda fino in cima, così tutto ciò che è più forte resta lì
spectrum-fft-size = Dimensione FFT
    .description = Finestra di analisi; corta reagisce in fretta, lunga separa meglio le frequenze
spectrum-floor = Base
    .description = Livello alla base delle bande, così tutto ciò che è più debole non disegna nulla
spectrum-frequency-scale = Scala di frequenza
    .description = Come le bande si distribuiscono sull'intervallo: log dà a ogni ottava la stessa larghezza, mel segue la percezione dell'altezza, lineare dà a ogni hertz la stessa larghezza
spectrum-gradient-base-color = Colore di base
    .description = L'estremo silenzioso della rampa personalizzata
spectrum-gradient-cover = Copertina
spectrum-gradient-curve = Curva
    .description = Quanto deve salire il livello prima di prendere il colore di punta. 1 sfuma in modo uniforme, valori più alti lo riservano ai picchi
spectrum-gradient-mode = Sfumatura
    .description = Colora le bande per volume: la rampa del tema, i colori della copertina con i colori del brano attivi, o una coppia personalizzata
spectrum-gradient-theme = Tema
spectrum-gradient-tip-color = Colore di punta
    .description = L'estremo forte della rampa personalizzata
spectrum-high-bound-description = Frequenza più alta analizzata dalle barre
spectrum-high-fft-size = Dimensione FFT alta
    .description = Finestra di analisi per le bande sopra il taglio
spectrum-hold-on-pause = Blocca in pausa
    .description = Congela le barre durante la pausa invece di lasciarle cadere al silenzio
spectrum-labels-frequency = Frequenza
spectrum-labels-pitch = Note
spectrum-level-lines = Linee di livello
    .description = Disegnare linee attraverso il pannello a livelli fissi
spectrum-level-marks = Segni di livello
    .description = Etichettare le linee di livello in dBFS
spectrum-low-bound-description = Frequenza più bassa analizzata dalle barre
spectrum-orientation = Orientamento
    .description = Il lato da cui crescono le bande
spectrum-outline-bars = Barre a contorno
    .description = Disegna ogni barra come un contorno vuoto invece di una rampa piena
spectrum-outline-width = Spessore contorno
    .description = Lo spessore del tratto delle barre vuote
spectrum-peak-caps = Segni di picco
    .description = Tiene un segno sul picco recente di ogni banda
spectrum-release = Rilascio
    .description = Quanto impiega una banda a scendere quasi del tutto quando si calma
spectrum-scale-linear = Lineare
spectrum-scale-log = Log
spectrum-scale-mel = Mel
spectrum-section-bands = Bande
spectrum-split-at = Taglio a
    .description = Dove si incontrano le zone, agganciato alla barra più vicina
spectrum-split-zones = Zone divise
    .description = Analizza sotto e sopra una frequenza di taglio con finestre di dimensioni diverse
spectrum-style = Stile
    .description = Barre classiche, blocchi stile LED, o una linea piena
spectrum-style-bars = Barre
spectrum-style-blocks = Blocchi
spectrum-style-line = Linea
spectrum-symmetry = Simmetria
    .description = Piega lo spettro attorno al centro; avanti mette i bassi ai lati, inverso li fa incontrare al centro
spectrum-symmetry-forward = Avanti
spectrum-symmetry-reverse = Inverso
spectrum-preset-retro = Retrò
spectrum-preset-smooth = Fluido
spectrum-preset-ambient = Ambiente
spectrum-preset-analyzer = Analizzatore

## Waveform panel
waveform-bar-gap = Spazio tra le barre
    .description = Spazio tra le barre, zero le fonde in una forma piena
waveform-bar-width = Larghezza barra
    .description = Quanto spessa si disegna ogni barra
waveform-outline = Contorno
    .description = Traccia le barre invece di riempirle; le barre fuse diventano una sola forma
waveform-loudness = Banda di intensità
    .description = Disegna il livello RMS come una banda più piatta dentro l'inviluppo dei picchi
waveform-shade-played = Ombreggia la parte suonata
    .description = Colora lo sfondo dietro la parte della traccia già riprodotta
waveform-split-bars = Dividi i colori delle barre
    .description = Scegli tu il colore delle barre su ciascun lato della testina, al posto della fonte del colore
waveform-played-bars = Barre riprodotte
    .description = Le barre dietro la testina
waveform-unplayed-bars = Barre da riprodurre
    .description = Le barre ancora davanti alla testina
waveform-gradient-mode = Origine del colore
    .description = Da dove inviluppo e banda prendono i colori: l'accento, la rampa del tema, la copertina, o una coppia personalizzata
waveform-scrobble-marker = Segno di scrobble
    .description = Una linea sottile dove la traccia conta come scrobblata su Last.fm
waveform-bookmarks = Segnalibri
    .description = I segnalibri della traccia in riproduzione come frecce lungo il bordo inferiore: clic per saltare, clic destro per modificare
waveform-split-channels = Canali separati
    .description = Una riga per canale, il sinistro sopra il destro; le tracce mono restano una riga sola
waveform-live-mode = Forma in diretta
    .description = Cosa disegna la striscia mentre suona una stazione radio: niente, il suono della stazione stessa, o una forma che disegna da sé
waveform-live-trace = Traccia
waveform-live-motion = Movimento
waveform-live-window = Finestra in diretta
    .description = Secondi di una stazione radio coperti dalla traccia scorrevole; una finestra più ampia scorre a velocità minore
waveform-live-expression = Espressione del movimento
    .description = x va da 0 a 1 lungo la striscia, t sono i secondi dell'orologio del pannello; sin cos tan abs sqrt exp ln floor min max clamp mix, con + - * / ^ pi e le parentesi
waveform-live-expression-error = { $reason }, quindi la striscia disegna la forma predefinita

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = carattere inatteso alla posizione { $at }
expr-error-unknown = nome sconosciuto alla posizione { $at }
expr-error-arity = numero di argomenti sbagliato alla posizione { $at }
expr-error-unclosed = parentesi non chiusa alla posizione { $at }
expr-error-ended = l'espressione finisce troppo presto alla posizione { $at }
expr-error-trailing = testo in più alla posizione { $at }
expr-error-too-deep = annidato troppo a fondo alla posizione { $at }
expr-error-too-long = troppo lungo alla posizione { $at }

waveform-section-live = In diretta
waveform-streaming = IN STREAMING
waveform-unavailable = Forma d'onda non disponibile per questa traccia
waveform-preset-progress = Avanzamento
waveform-preset-solid = Pieno
waveform-preset-outline = Contorno
waveform-preset-stereo = Stereo
waveform-preset-blocks = Blocchi

## VU panel
vu-ballistics = Balistica
    .description = VU integra il volume lentamente; Picco scatta su e scende piano
vu-ballistics-peak = Picco
vu-ballistics-vu = VU
vu-cap-gravity = Gravità dei picchi
    .description = Quanto forte cadono i segni di picco quando l'indicatore si abbassa
vu-channels = Canali
    .description = Separa la coppia stereo, o fondi tutto in un indicatore solo
vu-channels-mono = Mono
vu-channels-stereo = Stereo
vu-db-scale = Scala dB
    .description = Disegna linee guida etichettate ai segni dB dietro gli indicatori
vu-gradient-mode = Sfumatura
    .description = Colora gli indicatori per livello: la rampa del tema, i colori della copertina con i colori del brano attivi, o una coppia personalizzata
vu-hold-on-pause = Blocca in pausa
    .description = Congela gli indicatori durante la pausa invece di lasciarli cadere al silenzio
vu-orientation = Orientamento
    .description = Il lato da cui crescono gli indicatori
vu-peak-caps = Segni di picco
    .description = Tiene un segno sul picco recente di ogni indicatore
vu-section-meter = Indicatore
vu-segment-gap = Spazio tra i segmenti
    .description = La giunzione tra le celle di una pila
vu-segment-height = Altezza segmento
    .description = Quanto alta si disegna ogni cella di una pila
vu-style = Stile
    .description = Una colonna piena, o segmenti stile LED
vu-style-continuous = Continuo
vu-style-segments = Segmenti
vu-preset-analog = Analogico
vu-preset-led-ladder = Scala LED
vu-preset-peak-hold = Tenuta picchi
vu-preset-mono-strip = Barra mono

## Spectrogram panel
spectrogram-ceiling = Tetto
    .description = Livello che corrisponde all'estremità chiara della mappa colori, così tutto ciò che è più forte resta lì
spectrogram-colormap = Mappa colori
    .description = Come il volume si traduce in colore
spectrogram-colormap-cover = Copertina
spectrogram-colormap-grayscale = Scala di grigi
spectrogram-colormap-ice = Ghiaccio
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Tema
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Direzione
    .description = Il lato da cui entrano le nuove colonne, che decide anche se l'asse delle frequenze sale lungo il pannello o lo attraversa
spectrogram-fft-size = Dimensione FFT
    .description = Dimensione della finestra di analisi, un compromesso tra la rapidità con cui una colonna segue un transiente e quanto bene separa due note basse
spectrogram-floor = Base
    .description = Livello che corrisponde all'estremità scura della mappa colori, così tutto ciò che è più debole si legge come sfondo
spectrogram-grid = Griglia
    .description = Linee di frequenza sopra l'immagine
spectrogram-high-bound = Limite superiore
    .description = Cima dell'asse delle frequenze, limitata sotto Nyquist per scartare le ottave più alte, quasi silenziose
spectrogram-history = Cronologia
    .description = Quante colonne il pannello conserva prima che la più vecchia esca scorrendo
spectrogram-hold-on-pause = Blocca in pausa
    .description = Tenere ferma l'immagine durante la pausa invece di farci scorrere silenzio
spectrogram-labels = Etichette
    .description = I numeri di frequenza lungo il righello, dove il pannello ha spazio per loro
spectrogram-log-scale = Scala log
    .description = Dare a ogni ottava lo stesso spazio, la lettura musicale, invece della spaziatura uniforme in Hz di uno strumento da laboratorio
spectrogram-low-bound = Limite inferiore
    .description = Fondo dell'asse delle frequenze
spectrogram-section-picture = Immagine
spectrogram-speed = Velocità
    .description = Quanto velocemente scorre l'immagine, in colonne al secondo
spectrogram-preset-lab = Laboratorio
spectrogram-preset-waterfall = Cascata
spectrogram-preset-ambient = Ambiente
spectrogram-preset-low-end = Bassi

## Oscilloscope panel

oscilloscope-channels = Canali
    .description = Fondi in una sola traccia, sovrapponile, o impila un riquadro per ciascuna
oscilloscope-channels-mono = Mono
oscilloscope-channels-overlay = Sovrapposto
oscilloscope-channels-split = Separato
oscilloscope-fill = Riempimento
    .description = Un riempimento morbido tra la traccia e la linea centrale
oscilloscope-gain = Guadagno
    .description = Scala verticale, per portare un brano silenzioso a una traccia leggibile
oscilloscope-gradient-mode = Sfumatura
    .description = Colora la traccia per escursione: la rampa del tema, i colori della copertina con i colori del brano attivi, o una coppia personalizzata
oscilloscope-grid = Griglia
    .description = Disegna il reticolo dietro la traccia
oscilloscope-hold-on-pause = Blocca in pausa
    .description = Tieni fermo il fotogramma in pausa invece di lasciare che la traccia si appiattisca
oscilloscope-line-width = Spessore linea
    .description = Quanto spesso si disegna la traccia
oscilloscope-persistence = Persistenza
    .description = Quanto restano visibili i fotogrammi precedenti dietro la traccia, l'effetto di persistenza fosforescente
oscilloscope-section-trace = Traccia
oscilloscope-trigger = Trigger
    .description = Inizia ogni fotogramma dove il segnale attraversa il livello di trigger, così il materiale periodico resta fermo. Altezza si aggancia invece al periodo della nota e torna a Salita quando nessuna nota è chiara
oscilloscope-trigger-falling = Discesa
oscilloscope-trigger-level = Livello di trigger
    .description = Il livello a cui si cerca l'attraversamento
oscilloscope-trigger-off = Spento
oscilloscope-trigger-pitch = Altezza
oscilloscope-trigger-rising = Salita
oscilloscope-window = Finestra
    .description = Quanto tempo copre la traccia da un lato all'altro del pannello
oscilloscope-preset-phosphor = Fosfori
oscilloscope-preset-sweep = Scansione
oscilloscope-preset-zoom = Zoom
oscilloscope-preset-stereo = Stereo

## Shader panel
shader-panel-enable = Abilita
shader-panel-inspect = Ispeziona
shader-panel-note-empty-body = Scegli un esempio, o indica al pannello un file .wgsl che definisce fs_user(uv).
shader-panel-note-empty-title = Nessuno shader caricato.
shader-panel-note-missing-body = Questo pannello fa riferimento a uno shader che lo spazio di lavoro non ha, quindi non c'è niente da eseguire.
shader-panel-note-missing-title = { $name } non è tra gli shader di questo spazio di lavoro.
shader-panel-note-off-body = La sorgente e i suoi collegamenti sono ancora qui, solo che non sono in esecuzione.
shader-panel-note-off-title = Questo shader è spento.
shader-panel-note-pending-body = È arrivato con un layout o uno spazio di lavoro invece che da questa macchina, quindi resta spento finché non l'hai controllato.
shader-panel-note-pending-title = Questo shader non è ancora stato letto.
shader-pending-origin-file = Dice di venire da { $path }
shader-pending-origin-inline = Nessun file dietro; la sorgente è arrivata con il layout
shader-pending-more-lines = { $count ->
    [one] ... { $count } altra riga
   *[other] ... altre { $count } righe
}
shader-eject-name-taken = { $name } ha già { $count } copie numerate tra gli shader di questo spazio di lavoro
shader-eject-not-in-pool = { $name } non è tra gli shader di questo spazio di lavoro
shader-eject-failed = estrazione: { $error }
shader-panel-pick = Scegli uno shader
shader-panel-run-shader = Esegui shader
    .description = Spento tiene al loro posto la sorgente, il segnalibro e i collegamenti e non dipinge niente
shader-panel-section-routes = Route

## Editor shader

shader-edit-here = Modifica
shader-editor-window-title = rox - Editor shader
shader-editor-target-screen = Shader dello schermo
shader-editor-target-backdrop = Shader dello sfondo
shader-editor-origin-pool = Uno shader del workspace: applicare raggiunge ogni superficie che lo usa
shader-editor-origin-pool-file = Uno shader del workspace, con la copia di lavoro in { $path }
shader-editor-origin-file = Collegato a { $path }, scritto anch'esso all'applicazione
shader-editor-origin-inline = Il codice proprio di questa superficie
shader-editor-apply = Applica
shader-editor-revert = Ripristina
shader-editor-close = Chiudi
shader-editor-hint-press = Premi
shader-editor-hint-apply = per applicare
shader-editor-status-unchecked = Ancora niente da controllare
shader-editor-status-ok = Compila
shader-editor-status-error = Questo shader non ha compilato:
shader-editor-section-uniforms = Uniform
shader-editor-section-textures = Texture
shader-editor-section-slots = Slot
shader-editor-section-signals = Segnali
shader-editor-slot-unnamed = Slot { $n }
shader-editor-signals-empty = Il pool non ha ancora segnali. Aggiungine nella finestra Segnali e compariranno qui con i livelli dal vivo.
shader-editor-uniform-time = Secondi di esecuzione dello shader, fermi mentre lo è il feed
shader-editor-uniform-delta = Secondi dal suo ultimo fotogramma, 0 al primo
shader-editor-uniform-resolution = La superficie in pixel del dispositivo
shader-editor-uniform-mouse = xy il cursore in pixel del dispositivo, z e w i pulsanti
shader-editor-uniform-meta-0 = x volume, y posizione nella traccia, z in riproduzione, w durata della traccia in secondi
shader-editor-uniform-meta-1 = x luminosità della pagina, y tema chiaro, z presenza del cursore, w forma del contenuto
shader-editor-texture-screen = Ciò che sta sotto la superficie in questo fotogramma
shader-editor-texture-prev = L'ultimo fotogramma di questa superficie, per le scie

## Genre grid panel
genre-grid-clear-picked = Pulisci i generi scelti
genre-grid-desaturate = Desatura durante la riproduzione
    .description = Porta ogni tessera in scala di grigi tranne quella del genere in riproduzione; passandoci sopra torna il colore della tessera
genre-grid-dim-while-playing = Attenua durante la riproduzione
    .description = Sfuma ogni tessera tranne quella del genere in riproduzione; passandoci sopra la tessera si riaccende
genre-grid-follow-description = Scorri al genere in riproduzione a ogni cambio di brano
genre-grid-merge-many = Unisci { $count } generi in "{ $target }"
genre-grid-merge-one = Unisci "{ $source }" in "{ $target }"
genre-grid-pick-filters = La scelta filtra la libreria
    .description = Cliccare un genere restringe a quello ogni pannello che segue la ricerca condivisa; spento lascia il clic come semplice selezione
genre-grid-play-genres = Riproduci { $count } generi
genre-grid-resume-description = Torna al genere in riproduzione quando smetti di sfogliare
genre-grid-show-names = Mostra i nomi
    .description = Stampa il genere sotto ogni tessera invece che solo al passaggio del mouse
genre-grid-smooth-description = Scivola fino al genere invece di saltarci
genre-grid-tally = { $tracks ->
    [one] { $albums } album, { $tracks } traccia
   *[other] { $albums } album, { $tracks } tracce
}
genre-grid-tile-face = Immagine della tessera
    .description = Cosa mostra una tessera: le copertine degli album del genere, le copertine velate nel colore del genere stesso, o una scheda a tinta unita col nome sopra
genre-grid-unmerge = { $count ->
    [one] Separa { $count } valore
   *[other] Separa { $count } valori
}
genre-grid-preset-spotlight = Riflettore
genre-grid-preset-compact = Compatto
genre-grid-preset-browse = Sfoglia
genre-grid-preset-shelf = Scaffale
genre-grid-preset-cards = Schede

## Artist grid panel
artist-grid-clear-picked = Pulisci gli artisti scelti
artist-grid-desaturate = Desatura durante la riproduzione
    .description = Porta ogni tessera in scala di grigi tranne quella dell'artista in riproduzione; passandoci sopra torna il colore della tessera
artist-grid-dim-while-playing = Attenua durante la riproduzione
    .description = Sfuma ogni tessera tranne quella dell'artista in riproduzione; passandoci sopra la tessera si riaccende
artist-grid-follow-description = Scorri all'artista in riproduzione a ogni cambio di brano
artist-grid-select-description = Seleziona l'artista in riproduzione e scorri fino a esso a ogni cambio di brano, così una lista che segue la selezione lo mostra. Subito dopo che hai scorso la griglia lo seleziona soltanto
artist-grid-group-mode = Una tessera per
    .description = L'artista dell'album accreditato tiene gli ospiti di un disco sotto il nome che l'ha pubblicato; l'artista della traccia dà a ogni featuring una tessera sua
artist-grid-pick-filters = La scelta filtra la libreria
    .description = Cliccare un artista restringe a lui ogni pannello che segue la ricerca condivisa; spento lascia il clic come semplice selezione
artist-grid-play-artists = Riproduci { $count } artisti
artist-grid-portraits = Ritratti degli artisti
    .description = Mostra la foto di ogni artista, cercata una volta per nome e tenuta su disco; spento mostra la copertina del primo album
artist-grid-resume-description = Torna all'artista in riproduzione quando smetti di sfogliare
artist-grid-section-grouping = Raggruppamento
artist-grid-show-names = Mostra i nomi
    .description = Stampa l'artista sotto ogni tessera invece che solo al passaggio del mouse
artist-grid-smooth-description = Scivola fino all'artista invece di saltarci
artist-grid-tally = { $tracks ->
    [one] { $albums } album, { $tracks } traccia
   *[other] { $albums } album, { $tracks } tracce
}
artist-grid-track-artist = Artista della traccia
artist-grid-preset-spotlight = Riflettore
artist-grid-preset-compact = Compatto
artist-grid-preset-browse = Sfoglia
artist-grid-preset-shelf = Scaffale
artist-grid-preset-portraits = Ritratti

## Wall panels
wall-dim-always = Sempre
    .description = Tieni le tessere in secondo piano anche quando non suona niente; solo la tessera sotto il puntatore si vede intera
wall-dim-amount = Intensità
    .description = Quanto sfumano le altre tessere; 100% le nasconde
wall-gap = Spazio
    .description = Spazio tra le tessere
wall-name-alignment = Allineamento nomi
    .description = Allinea le didascalie sotto le loro tessere
wall-rounding = Arrotondamento
    .description = Arrotonda gli angoli di ogni tessera; 100% è un cerchio
wall-section-picking = Scelta
wall-show-counts = Mostra i conteggi
    .description = Il conto di album e tracce sotto ogni nome
wall-tile-size = Dimensione tessere
    .description = Il lato più lungo delle tessere; le colonne dividono la larghezza del pannello in parti uguali

## Metadata panel
metadata-always-edit = Modifica sempre
    .description = Mostra i campi dei tag come campi di immissione e salva ciò che scrivi quando un campo perde il focus
metadata-copy-field = Copia { $field }
metadata-cover-background = Sfondo copertina
    .description = La copertina della traccia dietro i campi
metadata-cover-opacity = Opacità della copertina
    .description = Quanto la copertina traspare dietro i campi
metadata-display = Visualizzazione
    .description = La scheda col titolo in testa, o una tabella piatta di etichette e valori dall'alto
metadata-display-sheet = Scheda
metadata-display-table = Tabella
metadata-custom-add = Aggiungi un tag per nome, ad esempio MOOD
metadata-custom-owned = { $name } è uno dei campi del pannello. Spuntalo nell'elenco.
metadata-custom-shown = { $name } è già nell'elenco.
metadata-edit-save = Salva
metadata-edit-too-many = Troppe tracce selezionate per modificarle qui ({ $count }). Usa l'editor dei tag.
metadata-edit-tracks = Modifica di { $count } tracce
metadata-several-tracks = { $count } tracce selezionate
metadata-field-album-artist-sort = Ordinamento artista dell'album
metadata-field-album-sort = Ordinamento album
metadata-field-artist-sort = Ordinamento artista
metadata-field-bit-depth = Profondità di bit
metadata-field-bitrate = Bitrate
metadata-field-bookmarks = Segnalibri
metadata-field-bpm-measured = { $bpm } (misurato da rox)
metadata-field-codec = Codec
metadata-field-comment = Commento
metadata-field-copies = Copie
metadata-field-cover = Copertina
metadata-field-source = Sorgente
metadata-source-local = Locale
metadata-source-radio = Radio
metadata-source-subsonic = Subsonic
metadata-source-unknown = Sconosciuto
metadata-field-station = Stazione
metadata-field-homepage = Sito web
metadata-field-disc = Disco
metadata-field-file = File
metadata-field-first-played = Primo ascolto
metadata-field-folder = Cartella
metadata-field-gain-album = Guadagno album
metadata-field-gain-track = Guadagno traccia
metadata-field-last-played = Ultimo ascolto
metadata-field-lastfm-listeners = Ascoltatori globali
metadata-field-lastfm-loved = Preferito su Last.fm
metadata-field-lastfm-plays = Ascolti globali
metadata-field-lastfm-tags = Tag Last.fm
metadata-field-lastfm-user-plays = I tuoi scrobble
metadata-field-lyrics = Testo
metadata-field-mb-country = Paese di pubblicazione
metadata-field-mb-date = Pubblicato
metadata-field-mb-first-release = Prima pubblicazione
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Etichetta
metadata-field-missing = Manca
metadata-field-rank = Posizione in libreria
metadata-field-recent-plays = Ascolti (30 giorni)
metadata-field-sample-rate = Frequenza di campionamento
metadata-field-similar = Brani simili
metadata-field-size = Dimensione
metadata-field-title-sort = Ordinamento titolo
metadata-field-track = Traccia
metadata-fields = Campi
    .description = Quali campi elenca la scheda; un campo senza valore mostra n/d, e un nome di ordinamento compare solo dove differisce
metadata-find-online = Cerca metadati online...
metadata-no-library = Nessuna libreria
metadata-romanize = Romanizza
metadata-romanize-needs-dictionary = Un nome in kanji richiede il dizionario giapponese. Si prende da Impostazioni > Libreria.
metadata-romanize-sort-names = Romanizza i nomi per l'ordinamento
metadata-row-borders-description = Il filetto sotto ogni riga della tabella
metadata-cover-embedded = Incorporata, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Nascondi i campi vuoti
    .description = Omettere un campo attivo senza valore invece di elencarlo come n/d
metadata-loved-no = No
metadata-loved-yes = Sì
metadata-lyrics-plain = Solo testo
metadata-lyrics-synced = Sincronizzato
metadata-missing-none = Niente
metadata-rank-value = n. { $rank }
metadata-tags-scope-album = (tag dell'album)
metadata-tags-scope-artist = (tag dell'artista)
metadata-track-of = { $track } di { $total }
metadata-value-none = n/d
metadata-details = Dettagli
metadata-details-none = Nessun tag salvato
metadata-details-yes = Sì
metadata-details-no = No
metadata-source = Sorgente
    .description = Segui ciò che è in riproduzione o selezionato, o leggi la libreria nel suo insieme
metadata-stripes-description = Tinge una riga su due della tabella
metadata-preset-tagging = Tag
metadata-preset-technical = Tecnico
metadata-preset-listening = Ascolti
metadata-preset-minimal = Minimale
metadata-preset-overview = Panoramica

## History panel
history-column-last-played = Ultimo ascolto
history-live-plays-file = Riproduce la tua copia di questo brano
history-live-plays-station = Riproduce la stazione; la tua libreria non ha questo brano
history-empty-never = Ogni traccia è stata ascoltata
history-empty-recent = Ancora nessun ascolto
history-headings = Spezza la lista recente in blocchi per album; Espanse aggiunge la copertina e le statistiche
history-title = Cronologia
history-view-most = Più ascoltate
history-view-never = Mai ascoltate
history-view-recent = Ascoltate di recente
history-view-recent-short = Recenti
history-play-from = Riproduci da
history-unknown-row = Non è nella tua libreria; fai doppio clic per riprodurlo da un plugin
history-finding = Ricerca di { $title } su { $source }
history-not-found = { $source } non ha risultati per { $title }
history-find-failed = Impossibile cercare su { $source }: { $reason }
history-no-plugins = Nessun plugin attivo può cercare questo brano
history-pick-plugin = Scegli un plugin in Riproduci da, nel menu di questa riga
history-view-row = Vista
    .description = Quale taglio del registro degli ascolti mostra il pannello
history-preset-timeline = Cronologia
history-preset-charts = Classifica
history-preset-discover = Scopri

## Folder tree panel
folder-tree-clear-scope = Pulisci l'ambito cartella
folder-tree-collapse-all = Comprimi tutto
folder-tree-collapse-branch = Comprimi ramo
folder-tree-cover-art = Copertina
    .description = Mostra la copertina al posto dell'icona della riga, su cartelle o brani
folder-tree-cover-folders = Cartelle
folder-tree-cover-songs = Brani
folder-tree-empty = Ancora nessuna cartella nella libreria
folder-tree-expand-branch = Espandi ramo
folder-tree-follow-description = Rivela e scorri alla traccia in riproduzione a ogni cambio
folder-tree-nonmatch-folders = Cartelle senza corrispondenza
    .description = Nascondi le cartelle senza corrispondenza, o tienile attenuate
folder-tree-nonmatch-songs = Brani senza corrispondenza
    .description = Dentro una cartella che corrisponde, attenua i brani sparsi o nascondili
folder-tree-play-folder = Riproduci la cartella
folder-tree-play-songs = { $count ->
    [one] Riproduci
   *[other] Riproduci { $count } brani
}
folder-tree-resume-description = Torna alla traccia in riproduzione quando smetti di sfogliare
folder-tree-scope-to-folder = Limita il filtro alla cartella
folder-tree-smooth-description = Scivola fino alla traccia invece di saltarci
folder-tree-stripes-description = Tinge una riga su due, così un albero profondo si legge meglio
folder-tree-title = Albero
folder-tree-preset-covers = Copertine
folder-tree-preset-search = Ricerca
folder-tree-preset-now-playing = In riproduzione

## Art panel
art-animated = Riproduce una copertina animata dalla cartella dell'album, come cover.gif, cover.webp o cover.mp4. «Al passaggio» riproduce quella sotto il puntatore, «Sempre» anche quella in primo piano
art-animated-off = No
art-animated-hover = Al passaggio
art-animated-always = Sempre
art-always = Tieni le copertine in secondo piano anche quando non suona niente; solo la copertina sotto il puntatore si vede intera
art-covers-section = Copertine
art-desaturate = Porta ogni copertina in scala di grigi tranne quella dell'album in riproduzione; passandoci sopra torna il colore della copertina
art-dim-while-playing = Sfuma ogni copertina tranne quella dell'album in riproduzione; passandoci sopra la copertina si riaccende
art-disc-style = Stile disco
    .description = Rende ogni copertina come un CD o come l'etichetta di un disco in vinile
art-fill-panel = Riempi il pannello
    .description = Dimensiona la copertina centrale solo sull'altezza del pannello (la larghezza quando è verticale); le copertine laterali escono dal bordo invece di rimpicciolirla
art-follow-description = Centra l'album in riproduzione a ogni cambio di brano
art-glow = Bagliore
    .description = Raccoglie il colore d'accento dietro la copertina centrale; con la tinta della copertina attiva prende il colore dell'album in riproduzione
art-label-position = Posizione dell'etichetta
    .description = Dove sta la didascalia dell'album: in alto, sotto la copertina, sul bordo inferiore o nascosta
art-letter-rail = Barra di salto
    .description = Iniziali, anni o stelle lungo il bordo dello scaffale, secondo l'ordinamento; un clic salta all'inizio di quel segno
art-layout-section = Layout
art-perspective = Prospettiva
    .description = Gira le copertine laterali secondo l'angolo qui sotto; da spenta restano piatte e quadrate, l'unica modalità in cui vale l'arrotondamento delle copertine
art-recede = Luce in profondità
    .description = Quanto è illuminata la copertina più in fondo alla pila; quelle tra lei e il centro si dividono la distanza in parti uguali
art-spacing = Spaziatura copertine
    .description = Quanto la prima copertina di ogni lato sta lontana da quella centrale; oltre la metà la libera e le lascia spazio
art-stride = Spaziatura della pila
    .description = Quanto distano tra loro le copertine dietro la prima; fissa anche quanto viaggia un trascinamento per copertina
art-visible = Copertine mostrate
    .description = Quante copertine stanno su ogni lato di quella centrale; l'ultima svanisce mentre esce
art-tilt = Angolo di rotazione
    .description = Quanto le copertine laterali ruotano allontanandosi da te
art-reflections = Riflessi
    .description = Specchia ogni copertina nel pavimento sotto lo scaffale
art-resume-description = Ricentra l'album in riproduzione quando smetti di sfogliare
art-shadows = Ombre
    .description = Un'ombra morbida sotto ogni copertina
art-smooth-description = Scivola fino all'album invece di saltarci
art-title = Carosello album
art-vertical-layout = Layout verticale
    .description = Impila lo scaffale come una colonna che scorre su e giù invece di una riga
art-preset-gallery = Galleria
art-preset-spotlight = Riflettore
art-preset-browse = Sfoglia
art-preset-jukebox = Jukebox

## Playlists panel
playlists-art-description = Il riquadro di copertina delle intestazioni espanse
playlists-line-height-description = Una riga di intestazione; si disegna dentro le righe che il blocco ha già, quindi rimpicciolire una riga apre spazio invece di far crescere il blocco
playlists-meta-line = Riga dei dettagli
playlists-meta-line-description = Cosa mostra la seconda riga sotto, allo stesso modo
playlists-name-line = Riga del nome
playlists-name-line-description = Cosa mostra la prima riga dell'intestazione, da sinistra a destra; uno spaziatore o un divisore separa i lati
playlists-columns = Quali colonne della traccia si vedono accanto al titolo
playlists-delete = Elimina playlist
playlists-delete-body = La playlist sparisce e i suoi brani restano nella libreria.
playlists-delete-body-service = La playlist viene eliminata anche su { $service }.
playlists-folder-delete = Elimina cartella
playlists-folder-delete-body = Le sue playlist e cartelle passano in "{ $folder }". Nessuna playlist viene eliminata.
playlists-folder-delete-body-top = Le sue playlist e cartelle passano al livello superiore. Nessuna playlist viene eliminata.
playlists-folder-delete-body-empty = La cartella è vuota.
playlists-refuse-foreign = "{ $name }" accetta solo tracce da { $source }
playlists-refuse-long = "{ $name }" ha più di { $count } tracce, oltre quanto rox invia al suo servizio
playlists-refuse-not-offered = "{ $name }" non si può modificare così da rox
playlists-refuse-unread = "{ $name }" non è ancora stata letta per intero dal suo servizio, quindi i suoi brani non si possono modificare
playlists-refuse-failed = Una modifica a "{ $name }" non ha raggiunto il suo servizio, quindi i suoi brani non si possono cambiare finché rox non l'ha riletta
playlists-refuse-stale = La playlist è cambiata mentre la modifica veniva fatta, quindi non è cambiato nulla. Riprova.
playlists-refused-service = Impossibile modificare "{ $name }" sul suo servizio: { $reason }
playlists-refused-offline = Impossibile raggiungere il plugin per modificare "{ $name }". rox la rilegge dal suo servizio appena il plugin è in esecuzione.
playlists-refused-moved = "{ $name }" non corrispondeva più al suo servizio, quindi rox l'ha riletta e non ha inviato la modifica. Rifalla se la vuoi ancora.
playlists-edit-query = Modifica la query...
playlists-empty = Ancora nessuna playlist, aggiungi tracce o usa Nuova playlist
playlists-export-tooltip = Esporta playlist
playlists-headings = Spezza le tracce di ogni playlist in blocchi per album; Espanse aggiunge la copertina e le statistiche
playlists-import-tooltip = Importa playlist
playlists-import = Importa playlist...
playlists-imported-fallback = Importata
playlists-new = Nuova playlist...
playlists-new-smart = Nuova playlist intelligente...
playlists-new-folder = Nuova cartella...
playlists-move-to-folder = Sposta nella cartella
playlists-cut = Taglia
playlists-paste = Incolla
playlists-top-level = Livello superiore
playlists-refuse-drag-out = Le tracce di una playlist intelligente non si possono trascinare fuori
playlists-refuse-edit-query = Modifica la query per cambiare cosa contiene una playlist intelligente
playlists-refuse-smart-source = Una playlist intelligente prende le sue tracce dalla sua query
playlists-remove = { $count ->
    [one] Rimuovi dalla playlist
   *[other] Rimuovi { $count } dalla playlist
}
playlists-rename = Rinomina...
playlists-reverse-tooltip = Inverti l'ordine
playlists-title = Playlist
playlists-preset-albums = Album
playlists-preset-classic = Classico
playlists-preset-covers = Copertine
playlists-preset-minimal = Minimale

## Queue panel
queue-clear = Svuota la coda
queue-empty = La coda è vuota
queue-end-stops = La riproduzione finisce qui: Continua a suonare è disattivato.
queue-end-repeats = La coda ricomincia dall'inizio: la ripetizione è attiva.
queue-end-repeats-track = Il brano in riproduzione si ripete finché non disattivi la ripetizione.
queue-end-drawing = Continua a suonare sta cercando altri brani...
queue-end-list = Verso la fine, Continua a suonare aggiunge i brani successivi dell'elenco.
queue-end-random = Verso la fine, Continua a suonare aggiunge altri brani a caso.
queue-end-albums = Verso la fine, Continua a suonare aggiunge altri album.
queue-end-similar = Verso la fine, Continua a suonare aggiunge brani simili a quello da cui sei partito.
queue-end-unplayed = Verso la fine, Continua a suonare aggiunge altri brani, prima quelli mai ascoltati.
queue-end-source = Verso la fine, Continua a suonare aggiunge altri brani dalla stessa sorgente.
queue-headings = Spezza la coda in blocchi per album; Espanse aggiunge la copertina e le statistiche
queue-next = A seguire
queue-next-from = A seguire da «{ $name }»
queue-next-about = Partono quando finiscono i brani che hai messo in coda. Se riproduci altro, vengono sostituiti.
queue-next-refill = A seguire da Continua a suonare
queue-next-refill-about = Li ha aggiunti Continua a suonare. Se riproduci altro, vengono sostituiti.
queue-playing-row = Brano in riproduzione in alto
    .description = Il brano in riproduzione sta sopra la coda, segnato da un'icona di riproduzione
queue-play-now = Riproduci ora
queue-remove = { $count ->
    [one] Rimuovi dalla coda
   *[other] Rimuovi { $count } dalla coda
}
queue-upcoming-rows = Brani successivi in basso
    .description = Quello che suona dopo la coda sta sotto di essa, attenuato
queue-title = Coda
queue-preset-albums = Album
queue-preset-detailed = Dettagliato
queue-widget-always-modal = Apri sempre come modale
    .description = Apri la coda in una finestra modale ogni volta, invece di saltare a un pannello coda già aperto
queue-widget-clear-queue = Svuota la coda
queue-widget-more = { $count ->
    [one] +{ $count } altra
   *[other] +{ $count } altre
}
queue-widget-open-on-click = Apri la coda al clic
    .description = Clicca il widget per saltare a un pannello coda aperto, o apri la coda in una finestra quando non ce n'è nessuno
queue-widget-section-click = Clic
queue-widget-title = Widget coda
queue-widget-up-next = Prossime

## Biography panel
biography-active-between = Attivo dal { $from } al { $to }
biography-active-since = Attivo dal { $from }
biography-background = Sfondo
    .description = La fanart dell'artista dietro il testo, attenuata e sfumata verso il basso
biography-background-opacity = Opacità dello sfondo
    .description = Quanto la fanart traspare dietro il testo
biography-bio-fill = La descrizione riempie lo spazio disponibile
    .description = Estende il testo della biografia per occupare lo spazio disponibile
biography-cycle = Alterna le immagini di intestazione
    .description = Scorre il banner e le fanart dell'artista nell'intestazione con una dissolvenza, e passa da una all'altra a mano con le frecce che compaiono al passaggio del mouse
biography-cycle-interval = Intervallo di alternanza
    .description = Quanto resta ogni immagine di intestazione prima che compaia la successiva
biography-fill-width = Riempi la larghezza
    .description = Lascia che un'intestazione alta occupi tutta la larghezza invece di restare limitata e centrata
biography-flag = Bandiera del paese
    .description = Mostrare il paese come bandiera invece del codice di due lettere
biography-from-lastfm = Da Last.fm
biography-from-plugin = Da { $plugin }
biography-header-banner = Banner
    .description = La fascia larga con il logo che TheAudioDB tiene per l'artista, nell'intestazione
biography-header-blur = Adatta con sfondo sfocato
    .description = Con le proporzioni spente, inserire l'immagine intera nella fascia sopra una versione sfocata di sé invece di ritagliarla
biography-header-fanart = Fanart
    .description = Le fanart 16:9 dell'artista da TheAudioDB, nell'intestazione
biography-header-height = Altezza dell'intestazione
    .description = L'altezza della fascia di intestazione in px, e il tetto per una tenuta nelle sue proporzioni
biography-header-image = Immagine di intestazione
    .description = Il banner largo dell'artista in cima, o il ritratto quando non c'è un banner
biography-header-overlay = Titolo sull'intestazione
    .description = Mette nome, origine e anni in basso sull'immagine di intestazione invece che sotto
biography-hide-empty = Chiudi senza biografia
    .description = Senza brano, senza tag artista o se non si trova niente il pannello non occupa spazio, e i pannelli intorno si avvicinano
biography-keep-aspect = Mantieni le proporzioni
    .description = Mostra l'intestazione nelle sue proporzioni invece di ritagliarla per riempire una fascia
biography-limit-bio = Limita l'altezza della descrizione
biography-listeners-count = ascoltatori: { $count }
biography-looking-up = Ricerca di { $name }
biography-min-height = Altezza minima della descrizione
biography-name-source = Nome da
    .description = Quale tag nomina l'artista: quello del brano, o l'artista dell'album per una compilation o un disco pieno di ospiti
biography-no-artist-tag = Nessun tag artista
biography-no-text = Nessuna biografia in archivio
biography-not-found = Niente trovato per { $name }
biography-plays-count = ascolti: { $count }
biography-profile = Origine e anni
    .description = Il codice del paese e gli anni di attività, da TheAudioDB
biography-refresh = Aggiorna
biography-seconds = { $count } s
biography-show-less = Mostra meno
biography-show-more = Mostra altro
biography-similar-artists = Artisti simili
    .description = Artisti correlati secondo i dati di ascolto, come chip: un clic apre la loro scheda, e una lente su quelli che la libreria possiede li seleziona nella ricerca
biography-similar-heading = Artisti simili
biography-stats = Statistiche
    .description = Ascoltatori e ascolti su Last.fm, sotto il nome
biography-tags = Tag
    .description = I tag di genere come riga di chip
biography-title = Biografia
biography-top-tracks = Brani più ascoltati
    .description = I brani più riprodotti su Last.fm, un clic riproduce quelli che la libreria ha e il più li mette in coda
biography-top-tracks-count = Numero di brani
    .description = Quanti dei brani più ascoltati elencare
biography-top-tracks-heading = Brani più ascoltati
biography-preset-reader = Lettura
biography-preset-poster = Poster
biography-preset-discover = Scopri
biography-preset-compact = Compatto

## Status panel
status-count-albums = { $count ->
    [one] 1 album
   *[other] { $count } album
}
status-count-artists = { $count ->
    [one] 1 artista
   *[other] { $count } artisti
}
status-count-genres = { $count ->
    [one] 1 genere
   *[other] { $count } generi
}
status-count-plays = { $count ->
    [one] 1 ascolto
   *[other] { $count } ascolti
}
status-count-selected = { $count ->
    [one] { $count } selezionata
   *[other] { $count } selezionate
}
status-count-tracks = { $count ->
    [one] 1 traccia
   *[other] { $count } tracce
}
status-readouts = Indicatori
    .description = Trascina lungo la barra per riordinare; trascina tra le righe, o usa la x e il più di un chip, per nascondere e mostrare
status-scope-selection = Selezione
status-title = Stato

## Output panel
output-detail-badge = Badge
output-detail-compact = Compatto
output-detail-expanded = Espanso
output-detail-label = Dettaglio
    .description = Badge lo tiene a un chip col resto al passaggio del mouse; compatto dà al titolo una riga sua, per una striscia lungo un bordo; espanso aggiunge le ragioni di fianco, o sotto quando il pannello è troppo stretto
output-device-name = Nome del dispositivo
    .description = Nomina il dispositivo in funzione nel titolo; spento lascia nella riga solo modalità, frequenza e formato
output-file-rate = Frequenza del file
    .description = Conferma la frequenza del file in riproduzione quando niente lo sta convertendo. Una conversione viene segnalata comunque, visto che è di questo che avvisa
output-mode-exclusive = Esclusiva
output-mode-shared = Condivisa
output-no-output = Nessuna uscita
output-nothing-playing = Niente in riproduzione
output-pick-another-device = Scegli un altro dispositivo, o disattiva l'esclusiva
output-headline-numbers = { $rate } Hz, { $channels } can., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } su { $device }, { output-headline-numbers }
output-fell-back-to-shared = Esclusiva ripiegata su condivisa: { $why }
output-replaygain-levelling = Il ReplayGain sta livellando questo file di { $db } dB
output-replaygain-short = ReplayGain { $db } dB
output-rate-resampled = Il file in riproduzione è a { $rate } Hz, ricampionato per raggiungere il dispositivo
output-rate-resampled-short = File a { $rate } Hz ricampionato
output-rate-native = Il file in riproduzione è a { $rate } Hz, quindi non viene ricampionato
output-rate-native-short = File a { $rate } Hz, senza ricampionamento
output-start-track-hint = Avvia una traccia per vedere il formato che il dispositivo ha accettato
output-title = Uscita

## Track columns
columns-album-artist-sort = Ordinamento artista dell'album
columns-album-sort = Ordinamento album
columns-artist-sort = Ordinamento artista
columns-bits = Bit
columns-bpm = BPM
columns-codec = Codec
columns-cover = Copertina
columns-date = Data
columns-fav = Pref
columns-gain = Guadagno
columns-kbps = Kbps
columns-khz = kHz
columns-name = Nome
columns-number = Numero
columns-scanned = Scansionato
columns-similar = Simili
columns-source = Sorgente
columns-title-sort = Ordinamento titolo

## Filter panel
filter-add-column = Aggiungi colonna
filter-add-column-tooltip = Aggiungi una colonna
filter-add-button = Pulsante Aggiungi colonna
    .description = Mostra il pulsante di aggiunta a destra delle colonne; le colonne si possono aggiungere anche dal menu del pannello
filter-all = Tutti
filter-clear-filters = Pulisci i filtri
filter-clear-selection = Pulisci la selezione
filter-empty = Scegli un campo per iniziare a filtrare
filter-over-cap = { $count } in più, cerca per restringere
filter-remove-column = Rimuovi colonna

## Query panel
search-chips-below = Sotto
search-chips-inline = In linea
search-filter-chips = Chip dei filtri
    .description = Dove il campo mostra i filtri attivi
search-placeholder = Interroga la libreria
search-placeholder-opens = Fai clic per cercare

## Playback panel
playback-buttons = Pulsanti
    .description = Trascina lungo la barra per riordinare; trascina tra le righe, o usa la x e il più di un chip, per nascondere e mostrare
playback-continue-down-list = Continua a suonare, avanti lungo la lista
playback-continue-off = Continua a suonare disattivato
playback-continue-weighted = Continua a suonare, prima le mai ascoltate
playback-crossfade-inside-albums = Dentro gli album
playback-crossfade-off = Dissolvenza incrociata disattivata
playback-crossfade-tip = Dissolvenza incrociata { $length }
playback-speed-normal = Velocità normale
playback-speed-tip = Velocità { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Mantieni l'intonazione
playback-pitch = Intonazione { $pitch }
playback-speed-pitch-tip = Velocità { $speed }, intonazione { $pitch }
playback-highlight-circle = Cerchio
playback-highlight-square = Quadrato
playback-hold-draw = { $tip }. Tieni premuto per scegliere un'estrazione
playback-hold-length = { $tip }. Tieni premuto per scegliere una durata
playback-hold-speed = { $tip }. Tieni premuto per scegliere una velocità
playback-ab-clear = Cancella A-B
playback-ab-set-a = Segna A
playback-ab-set-b = Segna B
playback-ab-tip-a = A a { $a }. Premi di nuovo per segnare B
playback-ab-tip-looping = Ripete da { $a } a { $b }
playback-ab-tip-off = Segna l'inizio della sezione da ripetere
playback-hold-order = { $tip }. Tieni premuto per scegliere un ordine
playback-loop-off = Ripetizione disattivata
playback-loop-queue = Ripeti la coda
playback-loop-track = Ripeti questa traccia
playback-pause = Pausa
playback-play-highlight = Evidenziazione Riproduci
    .description = Il riempimento d'accento del pulsante Riproduci: un cerchio, un quadrato morbido, o niente
playback-random-draws = Pulsante casuale
    .description = Cosa riproduce il pulsante
playback-random-tip-random = Riproduci una traccia a caso
playback-random-tip-similar = Riproduci una traccia simile a questa
playback-seek-back-tip = Indietro di 10 secondi
playback-seek-forward-tip = Avanti di 10 secondi
playback-shuffle-off = Casuale disattivato
playback-shuffle-random = Casuale attivo, ordine casuale
playback-shuffle-similar = Casuale attivo, ordine per somiglianza
playback-shuffle-albums = Casuale attivo, ordine per album
playback-stop-after-armed = Ferma dopo questa traccia, armato
playback-stop-after-tip = Ferma dopo questa traccia
playback-stop-tip = Ferma e scarica la traccia
playback-volume-tip-muted = Riattiva l'audio, { $percent }%. Clic destro per il cursore
playback-volume-tip-unmuted = Silenzia, { $percent }%. Clic destro per il cursore
playback-preset-minimal = Minimale
playback-preset-practice = Esercizio
playback-preset-discovery = Scoperta

## Track info panel
track-info-color-output-chip = Colora il chip dell'uscita
    .description = Lascia che il chip prenda i colori d'avviso quando l'uscita ripiega o ricampiona. Spento lo tiene sempre nello stesso tono smorzato, e la nota al passaggio del mouse spiega comunque lo stato
track-info-cycle-every = Ruota ogni
    .description = Quanto resta ogni riga prima della dissolvenza
track-info-cycle-rows = Ruota le righe
    .description = Mostra le righe della disposizione una alla volta in una sola linea, dissolvendo tra loro; una riga da sola resta così com'è
track-info-delay = Ritardo
    .description = Quanto riposa la riga a ogni estremo prima di ripartire
track-info-marquee = Scritta scorrevole
    .description = Cosa fa una riga troppo lunga per il pannello: striscia e torna, o cicla senza fine
track-info-next = Prossimo: { $line }
track-info-opening = Apertura di { $title }
track-info-open-source = Apri { $source }
track-info-open-library-settings = Apri le impostazioni della libreria
track-info-output-fallback = L'uscita esclusiva è stata rifiutata dal dispositivo, quindi la riproduzione passa dal mixer condiviso. Il dispositivo ha riferito: { $reason }
track-info-output-exclusive = Esclusiva { $rate } kHz { $format }
track-info-queue-finished = (coda finita)
expr-problem-stray = carattere imprevisto
expr-problem-unknown = nome sconosciuto
expr-problem-arity = numero di argomenti errato
expr-problem-unclosed = parentesi non chiusa
expr-problem-ended = l'espressione finisce troppo presto
expr-problem-trailing = testo in eccesso
expr-problem-too-deep = annidamento troppo profondo
expr-problem-too-long = troppo lungo
track-info-output-resample-exclusive = Questo file è a { $source } kHz e la scheda ha accettato { $device } kHz, quindi ogni campione viene convertito in uscita. Il dispositivo non ha voluto girare alla frequenza del file.
track-info-output-resample-mixer = Questo file è a { $source } kHz e il mixer gira a { $device } kHz, quindi ogni campione viene convertito in uscita. La modalità esclusiva passerebbe invece alla scheda la frequenza del file.
track-info-output-resample-exclusive-stream = Questo flusso è a { $source } kHz e la scheda ha accettato { $device } kHz, quindi ogni campione viene convertito in uscita. Il dispositivo non ha voluto girare alla frequenza del flusso.
track-info-output-resample-mixer-stream = Questo flusso è a { $source } kHz e il mixer gira a { $device } kHz, quindi ogni campione viene convertito in uscita. La modalità esclusiva passerebbe invece alla scheda la frequenza del flusso.
track-info-overflow-loop = Cicla
track-info-overflow-scroll = Scorri
track-info-queued-count = { $count } in coda
track-info-artist-scrobbles = Scrobble dell'artista: { $count }
track-info-track-scrobbles = Scrobble del brano: { $count }
track-info-scrobble-style-text = Testo
track-info-scrobble-style-badge = Badge
track-info-scrobble-style-labelled = Badge con etichetta
track-info-badge-artist = Artista
track-info-badge-track = Brano
track-info-row-size = Dimensione riga { $number }
track-info-speed = Velocità
    .description = Quanto veloce striscia la riga
track-info-text-size = Dimensione testo
track-info-preset-ticker = Ticker
track-info-preset-stacked = Impilato
track-info-preset-technical = Tecnico
track-info-preset-rotating = A rotazione

## Playback failures

player-stream-refused = Traccia saltata: { $reason }
player-stream-refused-by = Traccia di { $source } saltata: { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } non è in esecuzione
player-failed-skipped = Traccia saltata: { $track }
player-failed-run = { $count ->
    [one] Impossibile aprire { $count } traccia
   *[other] Impossibile aprire { $count } tracce di fila
}
player-failed-run-last = Fermato su { $track }. { $reason }
player-failed-folder = { $folder } non è raggiungibile
player-failed-folder-stopped = Fermato su { $track } finché la cartella non torna.
player-failed-retry = Riprova
player-why-missing = Il file manca.
player-why-unreachable = La sua cartella non è raggiungibile.
player-why-denied = rox non ha il permesso di leggerlo.
player-why-unsupported = rox non sa leggere questo formato.
player-why-damaged = Il file è danneggiato.
player-why-other = { $error }

## Seek panel
seek-ending = Fine
    .description = Conta alla rovescia il tempo che resta o mostra la durata intera
seek-ending-remaining = Rimanente
seek-ending-total = Totale
seek-playhead = Testina
    .description = Occupa tutta l'altezza della barra, aderisce alla linea o resta nascosta
seek-playhead-full = Intera
seek-playhead-line = Linea
seek-playhead-max-height = Altezza massima testina
    .description = Limita la testina intera, centrata sulla linea; 0 riempie il pannello
seek-playhead-off = Nascosta
seek-playhead-width = Larghezza testina
    .description = La larghezza del segno di posizione che si muove
seek-precise = Orologi precisi
    .description = Mostra i millisecondi sugli orologi, per sincronizzare i testi a mano
seek-rounding = Arrotondamento
    .description = Il raggio degli angoli della linea, fino a una pillola a metà dello spessore
seek-scrobble-marker = Segno di scrobble
    .description = Una linea sottile dove la traccia conta come scrobblata su Last.fm
seek-bookmarks = Segnalibri
    .description = I segnalibri della traccia in riproduzione come frecce sotto la linea: clic per saltare, clic destro per modificare
seek-dash-length = Lunghezza del tratto
    .description = La lunghezza di ogni tratto dell'avvio, con uno spazio della stessa misura dopo
seek-lead-in = Avvio del buffer
    .description = Come viene disegnata la parte del buffer della stazione non ancora riempita, il tratto a sinistra del nastro
seek-lead-in-dashed = Tratteggiata
seek-lead-in-faint = Tenue
seek-lead-in-hidden = Nascosta
seek-lead-in-sweep = Scorrimento dell'avvio
    .description = Una sfumatura che scorre lungo la parte non ancora riempita, come in una barra di caricamento
seek-section-live = In diretta
seek-thickness = Spessore
    .description = L'altezza della linea della traccia
seek-preset-hairline = Linea sottile
seek-preset-stacked = Impilato
seek-preset-pill = Pillola

## Volume panel
volume-hover-slider = Cursore al passaggio del mouse
    .description = Togli il cursore dalla riga e aprilo in verticale sotto l'altoparlante mentre il puntatore sta sull'altoparlante o sulla percentuale. Rimettere il cursore nella riga lo disattiva
volume-pieces = Elementi
    .description = Trascina lungo la barra per riordinare; trascina tra le righe, o usa la x e il più di un chip, per nascondere e mostrare. Con la percentuale nascosta la mostra il suggerimento dell'altoparlante o il cursore al passaggio del mouse. Mostrare il cursore disattiva «Cursore al passaggio del mouse»
volume-readout = Lettura
    .description = Mostra il livello come percentuale o come il guadagno in decibel che applica
volume-readout-decibels = Decibel
volume-readout-percent = Percentuale
volume-stretch = Allunga
    .description = Lascia che il cursore riempia il pannello invece di limitarne la larghezza
volume-tip-mute = Silenzia
volume-tip-mute-level = Silenzia, { $level }
volume-tip-unmute = Riattiva l'audio
volume-tip-unmute-level = Riattiva l'audio, { $level }
volume-preset-fader = Fader
volume-preset-icon-only = Solo icona
volume-preset-hover = Cursore a comparsa

## Shared panel content
content-filter = Filtro
content-no-track = Nessuna traccia
content-total-genres = Generi
content-total-time = Durata totale

## Shared panel chrome
panel-columns-description = Quali colonne della traccia si vedono
panel-headings = Intestazioni
panel-jump-to-playing = Vai a ciò che è in riproduzione
panel-menu-display = Visualizzazione
panel-title-artists = Artisti
panel-title-genres = Generi
panel-title-oscilloscope = Oscilloscopio
panel-title-playback = Riproduzione
panel-title-seek = Avanzamento
panel-title-shader = Shader
panel-title-spectrogram = Spettrogramma
panel-title-spectrum = Spettro
panel-title-theme-toggle = Interruttore tema
panel-title-track-info = Info traccia
panel-title-volume = Volume
panel-title-vu = VU meter
panel-title-waveform = Forma d'onda

## Everything else
choice-both = Entrambi
choice-dim = Attenuare
choice-hide = Nascondere
composite-add-panel = Aggiungi pannello
composite-host-settings = Impostazioni { $host }
composite-move-left = Sposta a sinistra
composite-move-right = Sposta a destra
composite-remove = Rimuovi
composite-replace = Sostituisci
composite-replace-title = Sostituire "{ $panel }"?
composite-replace-body = { $count ->
    [one] Il pannello che contiene viene rimosso insieme.
   *[other] I { $count } pannelli che contiene vengono rimossi insieme.
}
composite-remove-from = Rimuovi da { $host }
composite-slot-main = Pannello principale: { $panel }
composite-nesting-limit = Le disposizioni si annidano al massimo per { $limit } livelli
composite-kept = { $panel } è annidato oltre { $limit } disposizioni, quindi non viene mostrato. Resta salvato com'era.
group-panel-add-slot = Aggiungi slot
group-panel-move-down = Sposta giù
group-panel-move-up = Sposta su
group-panel-remove-slot = Rimuovi slot
group-panel-split = Divisione
    .description = Come il gruppo divide lo spazio tra i suoi pannelli
group-panel-side-by-side = Affiancati
group-panel-stacked = Impilati
group-panel-show-titles = Mostra titoli
    .description = Mostra il nome di ogni pannello rinominato come titolo sopra di esso
group-panel-title-action = Cosa fa un clic su questo titolo
group-panel-titles-note = Qui compaiono solo i pannelli con un nome proprio. Per aggiungerne uno, apri le sue impostazioni e compila Nome in Aspetto.
group-panel-split-side-by-side = Dividi affiancati
group-panel-split-stacked = Dividi impilati
group-panel-swap-panels = Scambia i pannelli
group-panel-title = Gruppo
navigation-active-mark = Segno attivo
    .description = Come risalta la vista mostrata: una pillola piena, una barra sul suo bordo o solo testo in grassetto
navigation-add = Aggiungi vista
navigation-add-command = Aggiungi comando
navigation-add-divider = Aggiungi separatore
navigation-add-end-slot = Aggiungi spazio finale
navigation-add-heading = Aggiungi intestazione
navigation-add-pins = Aggiungi Fissati
navigation-add-playlists = Aggiungi Playlist
navigation-back = Indietro
navigation-block-pins = Fissati
navigation-block-playlists = Playlist
navigation-case = Maiuscole
    .description = Mostra i nomi delle voci come sono scritti o in maiuscolo
navigation-case-as-written = Come scritto
navigation-case-upper = Maiuscolo
navigation-col-icon = Icona
navigation-col-name = Nome
navigation-col-shows = Mostra
navigation-col-shows-tip = Il conteggio accanto a una vista, o l'elenco sotto un'intestazione
navigation-col-strip = Nella striscia
navigation-command = Comando
navigation-count-albums = Album
navigation-count-artists = Artisti
navigation-count-genres = Generi
navigation-count-none = Nessuno
navigation-count-playlists = Playlist
navigation-count-tracks = Brani
navigation-counts = Conteggi
    .description = Mostra accanto a ogni vista sulla barra il conteggio che indica
navigation-divider = Separatore
navigation-edge = Bordo della striscia
    .description = Il bordo su cui sta la striscia delle viste. Un lato disegna una barra, in alto o in basso una fila di schede, e Nessuno lascia le viste ai comandi
navigation-edge-none = Nessuno
navigation-end-size = Dimensione dello spazio finale
    .description = Quanto si estende lo spazio finale lungo la striscia; 0 lo adatta al suo pannello
navigation-entry-count = Conteggio
navigation-entry-hide = Nascondi dalla striscia
navigation-entry-icon = Cambia icona
navigation-entry-move-down = Sposta giù
navigation-entry-move-up = Sposta su
navigation-entry-remove = Rimuovi
navigation-entry-rename = Rinomina
navigation-fold = Riduci a icone
navigation-fold-below = Riduci sotto
    .description = Sotto questa larghezza la barra si disegna a icone senza cambiare Ridotta; 0 non la riduce mai
navigation-fold-button = Pulsante di riduzione
    .description = Mostra il pulsante in cima alla barra che la riduce a icone
navigation-folded = Ridotta
    .description = Disegna la barra solo a icone, con ogni nome in un suggerimento
navigation-forward = Avanti
navigation-heading = Intestazione
navigation-heading-plus = Un + accanto crea una playlist
navigation-icon-own = Icona di { $plugin }
navigation-kind-command = Comando: { $command }
navigation-mark-bar = Barra
navigation-mark-pill = Pillola
navigation-mark-text = Grassetto
navigation-more = Altre viste
navigation-pin = Fissa nella navigazione
navigation-pin-album = Album
navigation-pin-artist = Artista
navigation-pin-missing = Non è nella libreria
navigation-pin-missing-playlist = Playlist mancante
navigation-pin-playlist = Playlist
navigation-pins-empty = Fai clic destro su un album, un artista o una playlist per fissarlo.
navigation-rail-width = Larghezza della barra
    .description = Quanto è larga la barra quando non è ridotta
navigation-section-views = Viste
navigation-show-on-strip = Mostra nella striscia
navigation-show-view = Mostra vista
navigation-slot-end = Spazio finale: { $panel }
navigation-step-buttons = Indietro e avanti
    .description = Mostra i pulsanti che vanno indietro e avanti tra le viste mostrate
navigation-title = Navigazione
navigation-unfold = Mostra nomi
navigation-unpin = Rimuovi dai fissati
navigation-views-intro = Ogni riga è una voce della striscia, nel suo ordine. Fai clic destro sulla striscia per aggiungere, spostare o rimuovere voci.
overlay-dim = Attenua
    .description = Quanto si attenua il pannello principale sotto l'overlay rivelato
overlay-title = Overlay
overlay-toggle = Attiva o disattiva l'overlay
overlay-slot-overlay = Pannello dell'overlay: { $panel }
shader-confirm-hint-after = attiva o disattiva lo shader da ovunque.
shader-confirm-hint-before = Uno shader può rendere le finestre difficili da usare. Ripristina o chiudi questa finestra per tornare a com'era.
shader-confirm-keep = Tieni
shader-confirm-question = Tenere questo shader di schermo?
shader-confirm-revert = Ripristina
shader-confirm-window-title = rox - Shader di overlay
slide-add = Aggiungi diapositiva
slide-next = Diapositiva successiva
slide-previous = Diapositiva precedente
slide-title = Diapositiva
theme-toggle-to-dark = Passa al tema scuro
theme-toggle-to-light = Passa al tema chiaro
transport-favourite-add = Aggiungi ai preferiti
transport-favourite-half-here = Preferito qui, ma non sul servizio del plugin. Fai clic per aggiungerlo lì
transport-favourite-half-there = Preferito sul servizio del plugin, ma non qui. Fai clic per aggiungerlo qui
transport-favourite-nothing = Niente da aggiungere ai preferiti
transport-favourite-remove = Rimuovi dai preferiti
transport-live = IN DIRETTA
transport-live-opening = Connessione alla stazione
transport-opening-track = Apertura del brano
transport-waiting-disk = In attesa del disco
transport-live-reconnecting = Il flusso è caduto; riconnessione in corso
transport-live-dropped = Il flusso è sparito
transport-live-jump = Torna alla diretta
transport-pieces = Elementi
    .description = Trascina lungo una riga per riordinare e tra le righe per spostare; la x e il più di un chip nascondono e mostrano

## Stragglers picked up in the final sweep

duplicates-scanning = Scansione in corso
duplicates-section = Duplicati
about-copyright = Copyright © 2026
signal-name-placeholder = Nome del segnale
signal-add = Aggiungi segnale
panel-approve = Approva
panel-turn-off = Disattiva
shader-from-file = Da file...
arrange-add-row = Aggiungi riga
smart-playlist-name-placeholder = Nome della playlist
smart-playlist-name-to-save = Dai un nome alla playlist per salvarla
panel-new-playlist = Nuova playlist...
panel-edit-tags = Modifica i tag...
panel-edit-cover = Modifica la copertina...
panel-rename-files = Rinomina i file...
panel-convert = Converti...
panel-catalog-drag-anchor = Ancora di trascinamento
panel-catalog-spacer = Spaziatore

## Duration and worker phrasing

pace-under-a-minute = meno di un minuto
pace-minutes = { $count ->
    [one] circa un minuto
   *[other] circa { $count } minuti
}
pace-hours = { $count ->
    [one] circa un'ora
   *[other] circa { $count } ore
}
pace-half-hours = circa { $value } ore
pace-days = { $count ->
    [one] circa un giorno
   *[other] circa { $count } giorni
}
pace-workers = { $count ->
    [one] { $count } processo
   *[other] { $count } processi
}
tasks-rest-takes = , il resto richiede { $estimate }
tasks-measuring-takes = , misurarli richiede { $estimate }
tasks-working-out-takes = , calcolarli richiede { $estimate }
tasks-time-left = , ancora { $left }
tasks-failed-suffix = { $count ->
    [one] ({ $count } fallito)
   *[other] ({ $count } falliti)
}
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } senza battito chiaro)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names

panel-title-art-view = Vista copertina
panel-title-artist-grid = Griglia artisti
panel-title-genre-grid = Griglia generi
panel-title-biography = Biografia
panel-title-cover-art = Copertina
panel-title-drag-anchor = Ancora di trascinamento
panel-title-drawer = Cassetto
panel-title-eq-widget = Widget EQ
panel-title-filter = Filtro
panel-title-folder-tree = Albero delle cartelle
panel-title-group = Gruppo
panel-title-history = Cronologia
panel-title-lyrics = Testo
panel-title-menu = Menu
panel-title-metadata = Metadati
panel-title-output = Uscita
panel-title-overlay = Overlay
panel-title-playlists = Playlist
panel-title-popover = Popover
panel-title-queue = Coda
panel-title-queue-widget = Widget coda
panel-title-canvas = Tela
panel-title-search = Query
panel-title-slide = Diapositiva
panel-title-spacer = Spaziatore
panel-title-stats-widget = Widget statistiche
panel-title-vu-meter = VU meter
panel-title-window-controls = Controlli finestra

## Relative time and the output headline

ago-just-now = proprio ora
ago-minutes = { $count } min fa
ago-hours = { $count } h fa
ago-days = { $count } g fa
ago-weeks = { $count } sett. fa
ago-years = { $count } anni fa

span-seconds = { $count ->
    [one] { $count } secondo
   *[other] { $count } secondi
}
span-minutes = { $count ->
    [one] { $count } minuto
   *[other] { $count } minuti
}
span-hours = { $count ->
    [one] { $count } ora
   *[other] { $count } ore
}
span-days = { $count ->
    [one] { $count } giorno
   *[other] { $count } giorni
}
span-weeks = { $count ->
    [one] { $count } settimana
   *[other] { $count } settimane
}
span-months = { $count ->
    [one] { $count } mese
   *[other] { $count } mesi
}
span-years = { $count ->
    [one] { $count } anno
   *[other] { $count } anni
}
span-pair = { $first }, { $second }
unit-percent = { $value }%
unit-hz = Hz
unit-khz = kHz

settings-audio-output-headline = { $mode }{ $note } su { $device }, { $rate } Hz, { $channels } can., { $format }
settings-audio-output-experimental =  (sperimentale)

## ML model catalog

settings-mlmodels-description = { $summary }. { $dim } valori per traccia. { $licence }
settings-mlmodels-on-disk = , { $size } su disco
settings-mlmodels-to-download = , { $size } da scaricare
model-summary-dsp-timbre-1 = Integrato, nessun download. Un riassunto dell'energia per banda, della forma spettrale e del tasso di attacchi di ogni traccia. Grossolano accanto a una rete addestrata, ma non richiede nulla e gira ovunque
model-summary-panns-cnn10 = Una rete convoluzionale addestrata su AudioSet per riconoscere che cos'è un suono. La sua descrizione di una traccia in 512 valori è molto più ricca dello schizzo integrato, al costo di un download da 24 MB e di un'analisi più lenta
dictionary-summary-lindera-ipadic = Il dizionario giapponese dietro alle letture dei kanji. Senza, kana e hangul si romanizzano lo stesso e il cinese si legge lo stesso come pinyin, ma un titolo in kanji viene saltato

## Shipped workspaces

workspace-shipped-default = (Predefinito)
workspace-shipped-default-blurb = Com'è rox appena installato: superfici traslucide sopra il desktop, nessuna cornice di finestra, tinta dalla copertina disattivata. Il punto di partenza da cui ogni altro look qui si allontana.
workspace-shipped-catrox-blurb = La skin di foobar2000 che ha dato il via a tutto, ricostruita: una resa circolare della copertina come CD, i campi dei metadati lungo la sinistra, e tracce raggruppate per album con i pallini di valutazione.
workspace-shipped-critters-blurb = Tutta l'app come una stampa a 1 bit: un dithering ordinato su ogni superficie, toni che si schiacciano con i bassi profondi, e un muro di rumore che si contorce con il brano. Ispirato a Critters for Sale.
workspace-shipped-diffuse-blurb = Solo l'album in riproduzione: la copertina e la scheda di riproduzione come un unico gruppo che riempie la finestra, superfici trasparenti sullo sfondo, senza giunture. Libreria, coda e testo aspettano in un cassetto sul bordo destro e scivolano sopra la musica quando si passa sulla maniglia. Monocromatico, così il colore arriva dalle copertine.
workspace-shipped-evergreen-blurb = Una barra di viste a sinistra, il brano in riproduzione in basso e una colonna a destra per la copertina, il testo o la coda. Verde profondo, e ogni copertina tinge le superfici e l'accento del suo colore.
workspace-shipped-foobar-blurb = Il layout con cui questo intero progetto discute. Pannelli opachi, colonne di filtro per artista e album, una tabella di tracce densa, e la barra dei menu esattamente dov'è sempre stata.
workspace-shipped-llama-winamp-blurb = Winamp com'era: un lettore dai bordi smussati con una striscia equalizzatore e una playlist agganciate sotto, in una skin a pixel disegnata a mano. PL mette via la playlist, una finestra larga la aggancia di fianco, e il layout mini è una sola riga.
workspace-shipped-metro-blurb = Pannelli piatti e righe comode in Segoe UI, con la tinta dalla copertina attiva così l'intera palette segue la copertina in riproduzione.
workspace-shipped-phosphor-blurb = Tutto a spaziatura fissa. Consolas, verde su nero, nessuna copertina nella ricerca: un terminale che per caso suona musica.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Preset
milkdrop-built-in = rox - integrati
milkdrop-tuning = Regolazioni
milkdrop-roots = Cartelle dei preset
milkdrop-roots-col-folder = Cartella
milkdrop-add-root = Aggiungi cartella
milkdrop-remove-root-tip = La toglie da questo elenco e lascia i suoi file sul disco.
milkdrop-roots-note = Tutti i pannelli Milkdrop e lo sfondo leggono i preset da queste cartelle.
milkdrop-root-builtin = Cartella di rox
milkdrop-root-missing = Cartella non trovata
milkdrop-open-root = Apri
milkdrop-manage-folders = Gestisci cartelle...
milkdrop-filter-presets = Filtra i preset
milkdrop-preset-count = { $count } preset su { $total }
milkdrop-locked = Blocca il preset
    .description = Resta su questo: nessun cambio a tempo, nessun taglio su un beat
milkdrop-duration = Durata del preset
    .description = Quanto tiene un preset prima che arrivi il successivo
milkdrop-beat-sensitivity = Sensibilità al beat
    .description = Quanto facilmente projectM conta qualcosa come beat. Un mix sommesso ne chiede più di uno forte
milkdrop-hard-cuts = Tagli netti
    .description = Lascia che un beat abbastanza forte tagli dritto al preset successivo
milkdrop-fps = Fotogrammi massimi
    .description = Quello a cui punta il thread di rendering. 30 dimezza il costo della rilettura di ogni fotogramma
milkdrop-scale = Scala di rendering
    .description = Renderizza sotto la dimensione del pannello e ingrandisci. Costa nitidezza e risparmia la stessa quota di rilettura
milkdrop-tint = Colore dell'album
    .description = Ruota le tinte del visual verso la copertina del brano in riproduzione. Zero lascia i colori del preset come sono
milkdrop-fade-duration = Durata della dissolvenza
milkdrop-idle = A riposo
    .description = Cosa fa il visual mentre la riproduzione è in pausa o ferma. Mantieni lascia un fotogramma fermo sullo schermo, anche prima della prima riproduzione. Dissolvi lo porta allo sfondo del pannello e lo riporta alla riproduzione
milkdrop-idle-hold = Mantieni
milkdrop-idle-fade = Dissolvi
milkdrop-run-focused = Continua con il focus
    .description = Il visual continua a muoversi finché il pannello ha il focus, che stia riproducendo o no. Disattivato, un fotogramma mantenuto resta fermo anche con il pannello a fuoco
milkdrop-show-name = Mostra il nome del preset
    .description = Mostra il nome del preset nell'angolo per qualche secondo quando cambia
milkdrop-next = Preset successivo
milkdrop-previous = Preset precedente
milkdrop-random = Preset a caso
milkdrop-open-folder = Apri la cartella dei preset
milkdrop-rescan = Rianalizza
milkdrop-rotation = Rotazione
    .description = Quali preset percorrono Successivo, Precedente e il cambio a tempo
milkdrop-rotation-all = Tutti i preset
milkdrop-empty = Nessun preset trovato.
    .description = Metti un pacchetto nella cartella qui sotto, poi premi Rianalizza. Questi sono i tre che valgono, tutti sotto projectM-visualizer su GitHub.
milkdrop-packs-hint = Metti qui i pacchetti di preset. I tre che valgono sono presets-cream-of-the-crop, presets-milkdrop-original e presets-milkdrop-texture-pack, tutti su GitHub sotto projectM-visualizer.
milkdrop-get-more = Ottieni altri preset
milkdrop-get-more-unpack = Estraine uno nella cartella dei preset
milkdrop-get-more-where = Pacchetti su GitHub
milkdrop-packs-title = Preset per la cartella di rox
milkdrop-no-gl = Milkdrop non è riuscito ad avviarsi.
milkdrop-still-starting = Milkdrop si sta ancora avviando.
milkdrop-still-starting-detail = In attesa di un contesto OpenGL dal driver grafico.
milkdrop-no-frames = Milkdrop è in esecuzione, ma non è arrivato nessun fotogramma.
milkdrop-no-frames-detail = Rendering su { $renderer }, { $version }. I dettagli sono nella console.
milkdrop-favorite = Preset preferito
milkdrop-favorite-short = Preferito
milkdrop-favorited = Nei preferiti
milkdrop-favorites-only = Solo preferiti
milkdrop-rotation-favorites = Preferiti ({ $count })
milkdrop-no-favorites = Non c'è ancora nulla di contrassegnato, quindi questo mescola l'intera libreria. Contrassegna un preset dalla lista, dal menu del pannello o dalla riga In riproduzione.
milkdrop-reveal = Mostra preset nella cartella
milkdrop-reveal-short = Mostra
milkdrop-current = In riproduzione
milkdrop-no-preset = Ancora niente caricato
milkdrop-color = Colori
    .description = Preset tiene i colori del file. Tavolozza li ridipinge con l'accento e l'evidenziazione del tema, e con i colori della copertina se c'è il tema per brano. Copertina li ridipinge con i colori della copertina in riproduzione, con o senza tema per brano. Entrambi saltano il colore dell'album
milkdrop-color-preset = Preset
milkdrop-color-palette = Tavolozza
milkdrop-color-cover = Copertina
milkdrop-ground = Sfondo
    .description = Tema posa il visual sullo sfondo del tema e lo stampa come inchiostro sul tema chiaro. Scuro tiene lo sfondo scuro del preset, qualunque sia il tema
milkdrop-ground-theme = Tema
milkdrop-ground-dark = Scuro
milkdrop-name-always = Tieni il nome sullo schermo
    .description = Tieni il nome sempre visibile invece che per qualche secondo
milkdrop-flip-horizontal = Capovolgi in orizzontale
    .description = Riflette il visual da sinistra a destra
milkdrop-flip-vertical = Capovolgi in verticale
    .description = Riflette il visual dall'alto in basso
milkdrop-choose = Scegli preset
milkdrop-picker-title = Scegli preset
milkdrop-picker-backdrop = Sfondo
milkdrop-picker-host = Scelta per { $host }
milkdrop-view-tree = Albero
milkdrop-view-grid = Griglia
milkdrop-nested = Nidificato
milkdrop-locate-current = Vai all'attivo
milkdrop-load-preset = Carica preset
milkdrop-unfavorite = Rimuovi dai preferiti
milkdrop-reveal-folder = Mostra cartella
milkdrop-show-controls = Mostra i controlli
    .description = Precedente, Successivo, Casuale e la stella dei preferiti sopra la visualizzazione mentre il puntatore è sul pannello
milkdrop-show-frame-rate = Mostra la frequenza dei fotogrammi
    .description = Fotogrammi al secondo nell'angolo del pannello, accanto al ritmo a cui punta e a quello che raggiunge il thread di rendering
milkdrop-frame-rate-detail = renderizzati { $made } su { $target } fps
milkdrop-preset-ambient = Ambiente
milkdrop-preset-party = Festa
milkdrop-preset-browse = Sfoglia
milkdrop-preset-low-power = Risparmio
milkdrop-skipped = { $count ->
    [one] { $count } file nelle tue cartelle dei preset non è un preset che rox può riprodurre: { $kinds }
   *[other] { $count } file nelle tue cartelle dei preset non sono preset che rox può riprodurre: { $kinds }
}
milkdrop-skipped-archive = Estrai un archivio nella cartella per elencare i preset che contiene.
milkdrop-empty-picker = rox riproduce i preset Milkdrop, che sono file .milk. Mettili nella cartella dei preset, sciolti o in cartelle loro, oppure aggiungi una cartella dove li tieni già. Compaiono nell'elenco quando torni a questa finestra.
milkdrop-scanning = Ricerca dei preset
milkdrop-preset-failed = { $name } non è stato caricato
milkdrop-preset-missing = Il file non è più nella sua cartella.
milkdrop-empty-panel = Ancora nessun preset. Fai clic per aggiungerne.
milkdrop-note-warp = Il suo shader di warp non si è compilato, quindi gira senza.
milkdrop-note-composite = Il suo shader composite non si è compilato, quindi gira con uno semplice.
milkdrop-note-texture = { $count ->
    [one] Usa una texture chiamata { $names } che non è nella tua cartella delle texture.
   *[other] Usa texture chiamate { $names } che non sono nella tua cartella delle texture.
}
milkdrop-note-texture-where = rox cerca in { $folder } e in ogni cartella chiamata textures dentro le tue cartelle dei preset un file .jpg, .png, .bmp, .tga o .dds con quel nome.
milkdrop-open-textures = Apri la cartella delle texture

## Source tree

panel-catalog-source-tree = Albero delle sorgenti
panel-title-source-tree = Albero delle sorgenti
source-tree-source = Sorgente
    .description = La sorgente plugin elencata dall'albero. Scegliere un nodo ne mostra la pagina in un pannello Sorgenti esterne della stessa sorgente.
source-tree-node-failed = Impossibile aprirlo
source-tree-reload = Ricarica
source-tree-title = Albero di { $source }
source-tree-cut = L'albero si ferma a { $count } nodi, il resto non è elencato

## Source browser

panel-catalog-source-browser = Sorgenti esterne
panel-title-source-browser = Sorgenti esterne
source-browser-title = Sorgenti esterne
source-browser-search = Cerca
source-browser-home = Inizio
source-browser-show-home = Mostra la pagina iniziale
    .description = Mostra la pagina iniziale della fonte sotto le sue raccolte e gli altri luoghi, senza un clic in più. Disattivato, resta una voce dell'elenco.
source-browser-show-notice = Mostra l'avviso della fonte
    .description = La riga che un plugin mette sopra le sue pagine per dirne qualcosa. Disattivato la nasconde. Un avviso che chiede un'impostazione, o da solo su una pagina vuota, compare comunque.
source-browser-hide-notice = Nascondi
source-browser-results = Risultati per { $query }
source-browser-empty = Qui non c'è niente
source-browser-pick = Scegli una sorgente
source-browser-no-sources = Nessuna sorgente plugin è in esecuzione.
source-browser-failed = { $source } non ha risposto
source-browser-plugins-off = I plugin sono spenti
source-browser-switched-off = { $source } è spento
source-browser-changed = { $source } è cambiato sul disco. Riattivalo per approvare la modifica
source-browser-missing = { $source } non è più nella cartella dei plugin
source-browser-cant-load = { $source } non si carica. La pagina Plugin dice perché
source-browser-stopped = { $source } si è fermato dopo ripetuti crash. Spegnilo e riaccendilo
source-browser-open-plugins = Apri Plugin
source-browser-open-link = Apri link
source-browser-jump-to-playing = Vai alla traccia in riproduzione
source-browser-go-to = Vai a
source-browser-go-to-album = Album
source-browser-go-to-artist = Artista
source-browser-similar-failed = Impossibile riprodurre qualcosa di simile a { $title }
source-browser-now-playing = In riproduzione
source-browser-up-next = Prossimi brani
source-browser-sorted-first = Ordinate le prime { $count } righe
source-browser-node-empty = Non contiene brani
source-browser-pick-failed = Impossibile preparare queste tracce per la riproduzione
source-browser-add-to-library = Aggiungi alla libreria
source-browser-remove-from-library = Rimuovi dalla libreria
panel-stop-keeping = Smetti di tenere { $title }
panel-stop-keeping-failed = Impossibile smettere di tenere { $title }
source-browser-save-failed = Impossibile aggiungere queste tracce alla libreria
source-browser-unsave-failed = Impossibile rimuovere queste tracce dalla libreria
source-browser-sync-failed = Impossibile sincronizzare { $title }
source-browser-sync = Tieni nella libreria. I suoi brani entrano nella libreria e ne seguono le modifiche
source-browser-synced = Tenuto nella libreria. Fai clic per smettere di tenerlo
source-browser-library = Libreria
source-browser-library-kept = Raccolte mantenute
source-browser-library-added = Aggiunti uno alla volta
source-browser-library-empty = Ancora niente di { $source } nella libreria. Mantieni una raccolta o aggiungi brani per vederli qui
source-browser-track-save = Aggiungi alla libreria
source-browser-track-saved = Nella libreria. Fai clic per toglierlo
source-browser-track-kept = Nella libreria come parte di una raccolta mantenuta
source-browser-members = { $count ->
    [one] { $count } traccia
   *[other] { $count } tracce
}
source-browser-play = Riproduci
source-browser-play-count = Riproduci { $count } tracce
lastfm-import-blocked-running = Un'importazione è già in corso
lastfm-import-blocked-no-key = Questa build non ha una chiave API con cui chiedere
lastfm-no-key = Last.fm richiede una chiave API e questa build non ne ha una. Aggiungi la tua nelle Impostazioni, in Integrazioni.
lastfm-import-blocked-no-account = Collega prima un account Last.fm

## Canvas

canvas-panel-title = Tela
canvas-tree-grid = Griglia, { $name }
canvas-image-missing = Immagine mancante: { $asset }
canvas-inspector-title = Tela
canvas-inspector-toggle = Mostra o nascondi l'ispettore
canvas-inspector-items = Elementi
canvas-menu-section-items = Elementi della tela
canvas-menu-image = Immagine
canvas-menu-text = Testo
canvas-menu-shader = Shader
canvas-menu-target = Target di rendering
canvas-menu-empty-grid = Griglia vuota
canvas-menu-group = Gruppo
canvas-menu-objects = Oggetti
canvas-menu-add = Aggiungi
canvas-menu-show-inspector = Mostra ispettore
canvas-menu-select-all = Seleziona tutto
canvas-menu-items-selected = { $count ->
    [one] { $count } elemento
   *[other] { $count } elementi
}
canvas-menu-panel = Pannello { $panel }
canvas-menu-change-panel = Cambia pannello
canvas-menu-choose-panel = Scegli pannello
canvas-menu-add-tab = Aggiungi scheda
canvas-menu-change-image = Cambia immagine
canvas-menu-edit-text = Modifica testo
canvas-menu-renderer = Renderer
canvas-menu-rename = Rinomina
canvas-menu-hide = Nascondi
canvas-menu-show = Mostra
canvas-menu-lock = Blocca
canvas-menu-unlock = Sblocca
canvas-menu-arrange = Disponi
canvas-menu-export-object = Esporta oggetto...
canvas-menu-canvas-panel = Pannello della tela
canvas-menu-edit-canvas = Modifica tela
canvas-new-grid = Griglia
canvas-new-group = Gruppo
canvas-new-shader = Shader
canvas-new-text = Testo
canvas-inspector-add = Aggiungi alla tela
canvas-inspector-panel = Pannello della tela
canvas-grid-panels = Pannelli
canvas-grid-panels-menu = Menu del pannello
canvas-grid-empty = Ancora nessun pannello
canvas-add-file = Aggiungi file...
canvas-add-image-failed = Impossibile aggiungere l'immagine
canvas-add-image-not-image = Questo file non è un'immagine che rox sa mostrare.
canvas-stage = Palco
canvas-stage-size = Dimensioni
canvas-stage-fit = Adattamento
canvas-fit-anchor = Ancorato
canvas-fit-contain = Contieni
canvas-fit-cover = Copri
canvas-camera = Fotocamera
canvas-camera-fov = Campo visivo
canvas-camera-parallax = Parallasse
canvas-signals = Segnali
canvas-idle = Quando la musica si ferma
    .description = In pausa, fermata o a fine coda. Riposo riporta ogni elemento alle sue impostazioni. Mantieni lascia ognuno dove la musica l'ha lasciato.
canvas-idle-rest = Riposo
canvas-idle-hold = Mantieni
canvas-item-anchor = Ancoraggio
    .description = Il punto dell'elemento che resta fermo quando il palco cambia dimensione. Trascina il suo segno o una maniglia con Ctrl per spostare l'ancoraggio. L'elemento resta dov'è.
canvas-item-width = Larghezza
canvas-item-height = Altezza
canvas-length-units = Unità
canvas-length-percent = Percentuale
canvas-item-rotation-x = Rotazione X
canvas-item-rotation-y = Rotazione Y
canvas-item-rotation-z = Rotazione Z
canvas-item-scale = Scala
canvas-item-pivot = Perno
    .description = Il punto attorno a cui l'elemento ruota e si scala. Trascina il suo anello per spostarlo. L'elemento resta dov'è. Con Maiusc si aggancia a un angolo, a un bordo o al centro.
canvas-item-pivot-x = Perno X
canvas-item-pivot-y = Perno Y
canvas-item-pivot-centre = Centro
canvas-item-opacity = Opacità
canvas-item-flat-note = I pannelli dal vivo non si possono ruotare né scalare, perché rox li disegna come interfaccia normale. Si ridimensionano con Dimensioni.
canvas-bring-forward = Porta avanti
canvas-send-back = Porta indietro
canvas-order = Ordine
canvas-bring-to-front = Porta in primo piano
canvas-send-to-back = Porta in fondo
canvas-align-to-stage = Allinea al palco
canvas-align-to-group = Allinea al gruppo
canvas-align-left = Allinea a sinistra
canvas-align-center-x = Centra in orizzontale
canvas-align-right = Allinea a destra
canvas-align-top = Allinea in alto
canvas-align-center-y = Centra in verticale
canvas-align-bottom = Allinea in basso
canvas-align-fill = Copri
canvas-align-fit = Contieni
canvas-align-turned = Un elemento ruotato si allinea al suo riquadro prima della rotazione.
canvas-group = Raggruppa
canvas-ungroup = Separa
canvas-delete = Elimina
canvas-image-asset = Immagine
canvas-image-fit = Adattamento
canvas-image-fit-contain = Contieni
canvas-image-fit-cover = Copri
canvas-image-fit-stretch = Estendi
canvas-image-pixelated = Pixelato
    .description = Mantiene netti i bordi dei pixel quando l'immagine è disegnata a un'altra dimensione, per la pixel art. Spento, viene ammorbidita.
canvas-image-slice = Nove parti
    .description = Margini nei pixel dell'immagine stessa. Gli angoli mantengono la loro dimensione, i bordi si allungano lungo il loro lato e il centro in entrambe le direzioni. Un'immagine divisa riempie il suo riquadro.
canvas-image-slice-left = Sinistra
canvas-image-slice-top = Alto
canvas-image-slice-right = Destra
canvas-image-slice-bottom = Basso
canvas-length-limits = Limiti
    .description = In unità, il minimo e il massimo che questo lato può misurare. Vuoto significa nessun limite.
canvas-length-min = Minimo
canvas-length-max = Massimo
canvas-length-no-limit = Nessuno
canvas-key-undo = Annulla
    .description = Annulla l'ultima modifica alla tela, alla coda o alle playlist attive
canvas-key-redo = Ripeti
    .description = Ripristina la modifica appena annullata
canvas-key-delete = Elimina elemento della tela
    .description = Rimuove l'elemento selezionato con tutto ciò che contiene
canvas-key-group = Raggruppa elemento della tela
    .description = Avvolge l'elemento selezionato in un nuovo gruppo
canvas-key-ungroup = Separa elementi della tela
    .description = Estrae gli elementi di un gruppo e rimuove il gruppo
canvas-key-nudge-left = Sposta elemento a sinistra
    .description = Sposta l'elemento selezionato di un'unità a sinistra
canvas-key-nudge-right = Sposta elemento a destra
    .description = Sposta l'elemento selezionato di un'unità a destra
canvas-key-nudge-up = Sposta elemento in alto
    .description = Sposta l'elemento selezionato di un'unità in alto
canvas-key-nudge-down = Sposta elemento in basso
    .description = Sposta l'elemento selezionato di un'unità in basso
canvas-key-nudge-left-far = Sposta elemento molto a sinistra
    .description = Sposta l'elemento selezionato di dieci unità a sinistra
canvas-key-nudge-right-far = Sposta elemento molto a destra
    .description = Sposta l'elemento selezionato di dieci unità a destra
canvas-key-nudge-up-far = Sposta elemento molto in alto
    .description = Sposta l'elemento selezionato di dieci unità in alto
canvas-key-nudge-down-far = Sposta elemento molto in basso
    .description = Sposta l'elemento selezionato di dieci unità in basso
canvas-key-step-out = Esci dalla selezione
    .description = Seleziona il gruppo che contiene l'elemento, poi niente. Durante un trascinamento, lo annulla e rimette l'elemento a posto
canvas-shader-off = Shader spento
canvas-shader-empty = Nessuno shader scelto
canvas-shader-flat-note = Questo shader legge lo schermo, un'immagine o il proprio fotogramma precedente, oppure usa più di un passaggio, quindi resta piatto.
canvas-item-position-x = Posizione X
canvas-item-position-y = Posizione Y
canvas-item-position-z = Posizione Z
canvas-item-sway = Oscillazione
    .units = Quanto lo sposta un segnale pieno, in unità.
    .degrees = Quanto lo ruota un segnale pieno, in gradi.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Dove sta nel silenzio, come quota dell'oscillazione dell'elemento su questo asse, contata dal valore del cursore stesso
canvas-route-sway-loud = Dove arriva a pieno segnale; 100% è l'oscillazione intera, sotto Silenzio va dall'altra parte
canvas-route-stacked = Qui conta ogni route. Gli spostamenti si sommano e le quote di un'impostazione si moltiplicano.
canvas-place-aspect = Mantieni forma
    .description = Tiene il riquadro a questo rapporto tra larghezza e altezza, dimensionato su larghezza e altezza qui sopra e posto secondo l'ancoraggio
canvas-place-sizing = Dimensione della forma
    .description = Contieni tiene tutto il riquadro dentro larghezza e altezza qui sopra. Copri le riempie del tutto, e ciò che sporge dal gruppo o dal palco che lo contiene viene tagliato.
canvas-place-sizing-fit = Contieni
canvas-place-sizing-fill = Copri
canvas-place-aspect-picture = Dall'immagine
canvas-place-link = Collega larghezza e altezza
    .description = Scrivendo un lato, l'altro cambia per mantenere la forma del riquadro, e anche trascinare una maniglia la mantiene. Maiusc inverte questo per un trascinamento. Alt ridimensiona dal centro.
canvas-section-arrange = Disposizione
canvas-section-position = Posizione
canvas-section-size = Dimensioni
canvas-section-rotation = Rotazione
canvas-section-look = Aspetto
canvas-section-visibility = Visibilità
canvas-section-pointer = Puntatore
canvas-section-state = Stato
canvas-length-both = Entrambi
canvas-stack = Impila elementi
    .description = Dispone gli elementi del gruppo uno dopo l'altro, ognuno con la propria dimensione. La loro X e Y li spostano poi da lì.
canvas-stack-axis = Direzione
canvas-stack-axis-y = In basso
canvas-stack-axis-x = In larghezza
canvas-stack-gap = Spaziatura
canvas-stack-justify = Posizionamento
    .description = Dove si trova la fila di elementi lungo la direzione
canvas-stack-align = Allineamento
    .description = Dove si trova ogni elemento di traverso rispetto alla direzione
canvas-stack-start = Inizio
canvas-stack-center = Centro
canvas-stack-end = Fine
canvas-stack-overflow = Gli elementi superano il gruppo di { $units } unità. Niente si restringe per entrare.
canvas-stack-offset-note = In una pila, X e Y spostano questo elemento da dove lo mette la pila. L'ancoraggio non lo posiziona.
canvas-stack-align-off = { $tool } è disattivato: la pila del gruppo posiziona questo elemento su quell'asse
canvas-stack-padding = Spaziatura interna
    .description = Unità che gli elementi tengono dai bordi del gruppo: sinistra, alto, destra, basso
canvas-stack-between = Distribuiti
canvas-stack-reverse = Dalla fine
    .description = Dispone gli elementi dall'altra estremità, il primo lì
canvas-stack-grow = Crescita
    .description = La quota di questo elemento nello spazio che resta alla pila lungo la sua direzione, 0 per nessuna. Cresce dalla propria dimensione, e i suoi limiti e la sua forma valgono ancora.
canvas-stack-margin = Margine
    .description = Unità prima e dopo questo elemento lungo la pila, aggiunte alla spaziatura
canvas-stack-align-self = Allineamento
    .description = Dove si trova questo elemento di traverso rispetto alla pila
canvas-stack-align-self-stack = Come la pila
canvas-stack-grow-held = La crescita fissa questo lato: la pila dà all'elemento la sua quota dello spazio rimasto
canvas-stack-hug = Adatta agli elementi
    .description = I lati che prendono la dimensione dagli elementi: lungo la direzione, la fila di elementi con spaziature e margini, e di traverso, l'elemento più largo. A ciascuno si aggiunge la spaziatura interna.
canvas-stack-hug-none = No
canvas-stack-hug-along = Lungo
canvas-stack-hug-across = Di traverso
canvas-stack-hug-held = Si adatta agli elementi: la dimensione del gruppo su questo lato segue ciò che contiene
canvas-stack-hug-fraction = Il gruppo si adatta ai suoi elementi su questo lato, quindi una sua frazione qui conta come zero
canvas-item-on-click = Al clic
    .description = Si avvia quando si fa clic sull'elemento fuori dalla modalità progettazione.
canvas-item-on-click-none = Niente
canvas-text = Testo
canvas-text-font = Carattere
canvas-text-size = Dimensione
canvas-text-color = Colore
canvas-objects-empty = Nessun oggetto installato
canvas-export-object = Esporta oggetto
canvas-object-export-title = Esporta "{ $name }" come oggetto
canvas-object-export-hint = La scheda è salvata nel file, quindi la vede chiunque con cui condividi l'oggetto
canvas-object-name = Nome
canvas-object-name-placeholder = Come si chiama
canvas-object-description-placeholder = Che cos'è
canvas-object-exported = { $name } esportato
canvas-object-export-failed = Impossibile esportare { $name }
canvas-object-place-body = Entra al centro della tela. Annulla lo toglie di nuovo.
canvas-object-remove-body = Questo elimina l'oggetto installato e lascia com'è ogni tela su cui è stato posizionato.
canvas-object-heavy = Occupa { $size } MB una volta estratto, più della maggior parte degli oggetti
canvas-object-shaders-body = Approvarli li lascia girare su questo computer. Posizionato senza approvazione, ogni shader resta spento e chiede l'approvazione dove si trova.
canvas-object-place = Posiziona
canvas-object-approve-place = Approva e posiziona
canvas-object-place-failed = Impossibile posizionare { $name }
canvas-object-add-failed = Impossibile aggiungere { $file }
canvas-object-needs-canvas = { $name } aggiunto. Gli oggetti vanno su una tela, e questo layout non ne ha ancora.
canvas-weight-empty = Ancora niente su questa tela. Aggiungi un elemento con il + qui sopra.
canvas-weight-items = { $count ->
    [one] Disegna { $count } elemento
   *[other] Disegna { $count } elementi
}
canvas-weight-tally = { $items }: { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = { $count ->
    [one] { $count } griglia di pannelli
   *[other] { $count } griglie di pannelli
}
canvas-weight-grids-moving = { $count ->
    [one] { $count } griglia di pannelli, in movimento
   *[other] { $count } griglie di pannelli, { $moving } in movimento
}
canvas-weight-shaders = { $count ->
    [one] { $count } elemento shader
   *[other] { $count } elementi shader
}
canvas-weight-surfaces = { $count ->
    [one] { $count } shader di pannello
   *[other] { $count } shader di pannello
}
canvas-weight-depth = { $count ->
    [one] annidato di { $count } livello
   *[other] annidato di { $count } livelli
}
canvas-weight-many-grids = Elementi griglia: { $count }, più di quanti se ne disegnano in modo fluido
canvas-weight-many-shaders = Shader di pannelli e finestra: { $count }, più di quanti se ne disegnano in modo fluido
canvas-case-show = Mostra
canvas-case-same-image = Stessa immagine
canvas-case-same-color = Stesso colore
canvas-case-preview = Mostra questo caso sulla tela
canvas-target-renderer = Renderer
canvas-target-renderer-none = Nessuno scelto
canvas-target-not-installed = { $id }, non installato
canvas-target-renderer-off = { $label }, spento
canvas-target-renderer-broken = { $label }, non può girare
canvas-target-resolution = Risoluzione
canvas-target-pixels-wide = Larghezza in pixel
canvas-target-pixels-high = Altezza in pixel
canvas-target-size = Dimensione
    .description = Seguendo l'elemento, disegna alla dimensione dell'elemento sullo schermo per la scala di rendering, e un renderer che sa ridimensionarsi lo segue senza ripartire. Fissa disegna con i pixel qui sotto
canvas-target-size-follow = Segui l'elemento
canvas-target-scale = Scala di rendering
    .description = I suoi pixel come quota della sua dimensione sullo schermo. Più alta è più nitida e costa di più
canvas-target-fit = Adattamento
    .description = Quando la forma dell'immagine non è quella del riquadro: Contieni la mostra tutta con delle bande, Copri riempie il riquadro e ritaglia, Estendi lo riempie e deforma
canvas-target-settings = Impostazioni del renderer
    .description = Ciò che questo renderer permette di impostare, con le sue parole
canvas-target-rests = In pausa con la musica
    .description = Mentre la musica è in pausa o ferma, resta l'ultimo fotogramma e non gira nulla finché non riparte
canvas-target-panel-frame-rate = Mostra la frequenza dei fotogrammi
    .description = Fotogrammi al secondo nell'angolo del pannello, accanto al ritmo con cui il renderer invia e ai fotogrammi che rox ha scartato perché strappati o rifiutati
canvas-target-frame-rate-detail = inviati { $sent } fps, { $torn } strappati, { $refused } rifiutati
canvas-target-prompt = Spiega quando è vuoto
    .description = Fuori dalla modalità progettazione, senza immagine, dice perché nel suo riquadro e offre la soluzione, come scegliere un renderer. Spento lo lascia vuoto
canvas-target-status = Stato
canvas-target-starting = In avvio
canvas-target-retrying = Non è partito, nuovo tentativo in arrivo: { $error }
canvas-target-running = In esecuzione
canvas-target-paused = In pausa finché è nascosto o fuori dal palco
canvas-target-resting = In pausa mentre la musica è in pausa o ferma
canvas-target-stopped = Fermato
canvas-target-refused-missing = Fermato: nessun renderer con questo id è installato
canvas-target-refused-broken = Fermato: il renderer non si carica. La pagina Renderer dice perché
canvas-target-refused-not-renderer = Fermato: il pacchetto con questo id non è un renderer
canvas-target-refused-not-approved = Fermato: è nuovo o è cambiato sul disco, e va riattivato
canvas-target-refused-never = Fermato: non è mai stato attivato
canvas-target-refused-tier = Fermato: questo sistema ora lo isola in modo diverso da quando è stato acceso, e va riacceso
canvas-target-refused-off = Fermato: è spento
canvas-target-refused-stopped = Fermato dopo essersi chiuso cinque volte in dieci minuti
canvas-target-refused-size = Fermato: un renderer disegna da { $min_width } per { $min_height } fino a { $max_width } per { $max_height } pixel
canvas-target-refused-start = Fermato: non è riuscito a partire. { $error }
canvas-target-share-choice = { $name } (da { $system })
canvas-target-share-absent = { $name }, non sta inviando ora
canvas-target-share-asks = «{ $name }» arriva da un altro programma tramite { $system }. Mostrarlo apre l'immagine di quel programma dentro rox
canvas-target-share-agree = Mostra
canvas-target-share-waiting = In attesa di «{ $name }»: nessun programma lo sta inviando ora
canvas-target-share-own = rox invia «{ $name }» da sé, quindi qui non viene mostrato
canvas-target-share-other-card = Fermato: «{ $name }» è disegnato su un'altra scheda grafica, e rox lo apre solo sulla scheda su cui disegna rox
canvas-target-share-too-large = Fermato: «{ $name }» è di { $width } per { $height } pixel, oltre il limite di { $max } per lato
canvas-target-share-device-lost = Fermato: il dispositivo grafico che legge «{ $name }» non risponde più
canvas-target-share-failed = Fermato: impossibile leggere «{ $name }». { $error }
canvas-target-start-again = Riavvia
canvas-target-switch-on = Attiva...
canvas-target-open-settings = Apri le impostazioni dei renderer
canvas-target-signals = Segnali
canvas-target-signals-missing = Non ancora nel pool: { $signals }
canvas-target-signals-add = Aggiungi segnali
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Aggiungere i segnali che segue { $name }?
canvas-target-signals-body = Il pool non li ha ancora. Una volta aggiunti, la finestra Segnali può modificarli o eliminarli.
canvas-target-signals-not-now = Non ora
canvas-target-signals-confirm = Aggiungi
canvas-target-panel-empty = Nessun renderer scelto
canvas-target-panel-pick = Scegli un renderer
canvas-target-panel-none = Nessun renderer installato
canvas-target-panel-renderer = Renderer
    .description = Il programma che disegna in questo pannello
canvas-target-panel-sizing = Dimensione
    .description = Una risoluzione fissa, o la dimensione del pannello per la scala di rendering. Un renderer che sa ridimensionarsi segue il pannello senza ripartire
canvas-target-panel-fixed = Fissa
canvas-target-panel-match = Segui il pannello
canvas-target-panel-size = Larghezza e altezza in pixel
canvas-weight-targets = Target di rendering { $count }, { $megapixels } megapixel
canvas-weight-heavy-targets = Target di rendering: { $megapixels } megapixel, più di quanti se ne disegnano in modo fluido
canvas-weight-heavy-targets-following = Target di rendering: { $megapixels } megapixel, più di quanti se ne disegnano in modo fluido. Seguono il loro elemento e contano solo quando disegnano: { $count }

## Add-ons

addons-window-title = Componenti aggiuntivi
menu-addons = Componenti aggiuntivi
keymap-open-addons = Componenti aggiuntivi
    .description = Sfoglia spazi di lavoro, renderer e plugin da installare
keymap-browse-workspaces = Sfoglia spazi di lavoro
    .description = Vedi tutti gli spazi di lavoro con l'anteprima e applicane, esportane o eliminane uno
addons-placeholder = Cerca per nome, autore, riepilogo o tag
addons-tab-all = Tutti
addons-tab-workspaces = Spazi di lavoro
addons-tab-plugins = Plugin
addons-tab-updates = Aggiornamenti
addons-kind-workspace = Spazio di lavoro
addons-kind-plugin = Plugin
addons-kind-object = Oggetto
addons-loading = Caricamento dei componenti aggiuntivi
addons-unreachable = Impossibile raggiungere i componenti aggiuntivi
addons-saved-copy = Impossibile raggiungere i componenti aggiuntivi. Questo è l'ultimo elenco salvato.
addons-local-only = Impossibile raggiungere i componenti aggiuntivi. L'elenco mostra solo ciò che c'è su questo computer.
addons-retry = Riprova
addons-empty = Ancora niente qui
addons-none = Niente nei componenti aggiuntivi corrisponde a "{ $text }"
addons-more = Sono mostrati i primi { $shown }. Cerca per restringere.
addons-pick = Scegli un pacchetto per vederlo qui
addons-by = di { $author }
addons-installed = Installato
addons-install = Installa
addons-update = Aggiorna
addons-update-available = Aggiornamento disponibile
addons-cancel = Annulla
addons-downloading = { $done } di { $total }
addons-busy = { $name } è ancora in fase di installazione
addons-install-failed = Installazione non riuscita: { $reason }
addons-installed-quiet = Installato. Apri una finestra di rox per usarlo.
addons-record-loading = Caricamento dei dettagli
addons-record-failed = Impossibile caricare i dettagli: { $reason }
addons-version = Versione
addons-published = Pubblicato
addons-license = Licenza
addons-size = Dimensione
addons-size-from = { $size } da { $host }
addons-downloads = Download
addons-stars = Stelle
addons-platforms = Piattaforme
addons-runs-on = Funziona su { $platforms }
addons-tags = Tag
addons-needs = Richiede
addons-homepage = Sito web
addons-notes = In questa versione
addons-link-unknown = I componenti aggiuntivi non hanno nessun pacchetto chiamato { $id }
addons-link-too-new = { $name } richiede un rox più recente di questo
addons-why-no-connection = nessuna connessione al server
addons-why-timed-out = il server ha impiegato troppo a rispondere
addons-why-refused = il server ha rifiutato la richiesta ({ $status })
addons-why-redirected = il server ha inviato un reindirizzamento, e qui rox non ne segue nessuno
addons-why-too-large = la risposta del server dei componenti aggiuntivi è più grande di quanto rox accetti
addons-why-wrong-size = il download non ha la dimensione indicata dai componenti aggiuntivi
addons-why-wrong-checksum = il download non corrisponde al checksum indicato dai componenti aggiuntivi
addons-why-cancelled = l'installazione è stata annullata
addons-why-unreadable = la risposta del server dei componenti aggiuntivi non si riesce a leggere ({ $detail })
addons-why-no-index = i componenti aggiuntivi non sono ancora caricati
addons-why-no-package = i componenti aggiuntivi non hanno nessun pacchetto chiamato { $id }
addons-why-too-new = serve rox v{ $version } o più recente
addons-why-busy = un'altra installazione è ancora in corso
addons-why-not-package = il download non è un pacchetto che rox sa leggere ({ $detail })
addons-why-interrupted = l'installazione si è fermata prima di finire
addons-updates-chip = { $count ->
    [one] { $count } aggiornamento dei componenti aggiuntivi
   *[other] { $count } aggiornamenti dei componenti aggiuntivi
}
addons-updates-chip-tip = Versioni più recenti di ciò che è stato installato dai componenti aggiuntivi

canvas-look-hover = Al passaggio
canvas-look-pressed = Alla pressione
canvas-look-preview = Mostra questo aspetto sulla tela
canvas-weight-animates = Percorsi a tempo: { $count }. La tela continua a ridisegnarsi finché è visibile, anche a musica ferma.
route-time = Tempo
route-time-note = Segue l'orologio della tela, non la musica, e la tiene a disegnare finché è visibile
route-time-period = Periodo
    .description = Secondi per un ciclo intero
route-time-shape = Forma
route-time-shape-sine = Seno
route-time-shape-triangle = Triangolo
route-time-shape-saw = Dente di sega
route-time-phase = Fase
    .description = Dove parte nel ciclo, così gli elementi con lo stesso periodo non si muovono insieme
route-time-low = Basso
    .description = Dove lo porta il punto più basso dell'onda
route-time-high = Alto
    .description = Dove lo porta il punto più alto dell'onda
route-curve = Curva
    .description = Come si piega la lettura tra i suoi due estremi
route-curve-linear = Lineare
route-curve-ease-in = Entrata morbida
route-curve-ease-out = Uscita morbida
route-curve-ease-in-out = Entrata e uscita morbide
route-curve-power = Esponente
unit-seconds = { $value } s

## Canvas multi-selection

canvas-key-select-all = Seleziona tutti gli elementi della tela
    .description = Seleziona tutti gli elementi accanto a quello selezionato, o tutti quelli del palco
canvas-set-count = { $count ->
    [one] Un elemento selezionato
   *[other] { $count } elementi selezionati
}
canvas-set-mixed = Misto
canvas-set-visible = Visibile
canvas-align-to-selection = Allinea alla selezione
canvas-align-tip-stage = { $tool }, rispetto al palco
canvas-align-tip-group = { $tool }, rispetto al suo gruppo
canvas-align-tip-selection = { $tool }, rispetto ai limiti della selezione
canvas-distribute-x = Distribuisci in orizzontale, con spazi uguali
canvas-distribute-y = Distribuisci in verticale, con spazi uguali

## Reduce Motion

settings-appearance-high-contrast = Contrasto elevato
    .description = Controlli traccia un contorno intorno a pulsanti, interruttori e cursori. Colori stacca di più dallo sfondo il testo, i bordi e l'accento del tema
settings-appearance-high-contrast-off = Spento
settings-appearance-high-contrast-controls = Controlli
settings-appearance-high-contrast-colors = Colori
settings-appearance-high-contrast-both = Entrambi
settings-appearance-reduce-motion = Riduci il movimento
    .description = Ferma il movimento decorativo: gli elementi della tela che si spostano su un percorso a tempo restano dove cominciano, e gli aspetti al passaggio cambiano senza transizione. Segui il sistema usa la preferenza del desktop per il movimento ridotto
    .keywords = animazione movimento accessibilita fermo
settings-appearance-reduce-motion-plain = Riduci il movimento
    .description = Ferma il movimento decorativo: gli elementi della tela che si spostano su un percorso a tempo restano dove cominciano, e gli aspetti al passaggio cambiano senza transizione
    .keywords = animazione movimento accessibilita fermo
settings-appearance-reduce-motion-system = Segui il sistema
settings-appearance-reduce-motion-on = Acceso
settings-appearance-reduce-motion-off = Spento
canvas-weight-held-still = Percorsi a tempo: { $count }, fermati da Riduci il movimento, quindi questa tela disegna solo quando cambia qualcos'altro
canvas-case-look-hover = Al passaggio in questo caso
canvas-case-look-pressed = Alla pressione in questo caso
canvas-state-heading-player = Lettore
canvas-state-heading-track = Brano in corso
canvas-state-heading-canvas = Tela
canvas-state-heading-app = App
canvas-state-track-title = Titolo del brano
canvas-state-track-artist = Artista del brano
canvas-state-track-albumartist = Artista dell'album
canvas-state-track-album = Album del brano
canvas-state-track-track = Numero del brano
canvas-state-track-year = Anno del brano
canvas-state-track-genre = Genere del brano
canvas-state-track-station = Nome della stazione
canvas-state-track-source = Origine del brano
canvas-state-track-format = Formato del brano
canvas-case-field-empty = Vuoto
canvas-case-field-present = Compilato
canvas-state-art = Copertina
canvas-case-art-present = Ha la copertina
canvas-case-art-none = Senza copertina
canvas-state-shape = Forma della tela
canvas-case-shape-wide = Larga
canvas-case-shape-tall = Alta
canvas-case-place = Posizione
canvas-case-stack = Impilamento
canvas-case-own = Propria in questo caso
canvas-case-items = Quella dell'elemento
canvas-case-reset = Ripristina
canvas-case-place-hint = Mostra questo caso, poi sposta o ridimensiona l'elemento per dargli qui una posizione propria.
canvas-state-add = Aggiungi stato
    .description = Segue un altro stato allo stesso tempo. Un caso può così indicare un valore per ciascuno.
canvas-state-also = Segue anche
canvas-case-any = Qualsiasi
canvas-case-add = Aggiungi caso
canvas-case-remove = Rimuovi questo caso
canvas-case-number = Caso { $n }
canvas-case-rule = Tra i casi adatti si mostra quello che indica più valori. A parità vale il primo.
canvas-ease-by-state = Predefinito in base a ciò che cambia
canvas-item-hit = Riceve il puntatore
    .description = Dove arriva un clic su questo elemento fuori dalla modalità progettazione. Lascia passare porta il puntatore a ciò che sta dietro.
canvas-hit-box = Tutto il riquadro
canvas-hit-off = Lascia passare
canvas-hit-picture = La sua immagine
canvas-ease = Cambio di caso
    .description = Quanto impiega l'elemento a passare a un nuovo caso fuori dalla modalità progettazione.
canvas-ease-default = Predefinito ({ $ms } ms)
canvas-ease-cut = Stacco
canvas-ease-ms = { $ms } ms
canvas-visibility-show = Mostra
    .description = Fuori dalla modalità progettazione, l'elemento può restare nascosto finché il puntatore non lo richiama.
canvas-visibility-always = Sempre
canvas-visibility-hovered = Al passaggio
canvas-visibility-moving = Mentre il puntatore si muove
canvas-visibility-area = Area del puntatore
canvas-visibility-area-item = L'elemento
canvas-visibility-area-canvas = Tutta la tela
canvas-visibility-hidden = Quando è nascosto
    .description = La sua opacità fino ad allora. Allo 0% non viene disegnato e i clic arrivano a ciò che sta dietro.
canvas-visibility-fade-in = Comparsa
canvas-visibility-fade-out = Scomparsa
canvas-visibility-hide-after = Nascondi dopo
canvas-visibility-hide-after-hovered = Quanto resta dopo che il puntatore è uscito.
canvas-visibility-hide-after-moving = Quanto resta dopo che il puntatore si è fermato.
canvas-visibility-effect = Effetto
canvas-visibility-effect-fade = Dissolvenza
canvas-visibility-effect-slide = Dissolvenza e scorrimento
canvas-visibility-preview = Riproduce la dissolvenza sulla tela. Poi punta l'elemento per farlo tornare

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Renderer
addons-kind-renderer = Renderer
addons-install-failed-from = Impossibile installare da { $host }: { $reason }
addons-installed-from-file = Installato da un file
addons-why-not-a-package = il download non è un pacchetto che rox sa leggere
addons-tier-sandboxed = In una sandbox
addons-tier-network = In una sandbox, usa la rete
addons-tier-folders = In una sandbox, legge le tue cartelle
addons-tier-network-folders = In una sandbox, usa la rete e le tue cartelle
addons-tier-unconfined = Gira con i tuoi permessi
addons-tier-unknown = Non dice se è in una sandbox
addons-tier-here = Qui gira con i tuoi permessi
addons-runs-unknown = La sua scheda non dice se è in una sandbox. Potrebbe girare con i tuoi permessi.
addons-hosts = Si connette a { $hosts }
addons-hosts-more = { $hosts } e altri { $more }
addons-no-sandbox-here = rox non ha una sandbox su questo sistema. Questi girano con i tuoi permessi.
addons-source = Sorgente
addons-sandboxed-only = Solo in sandbox
addons-compatible = Funziona su questo computer
addons-sort = Ordina
addons-sort-name = Nome
addons-filters = Filtri
addons-hide-local = Nascondi ciò che è solo su questo computer
addons-view-filtered = { $sort }, filtrato
addons-filtered = Niente qui supera i filtri
addons-hidden = { $count ->
    [one] I filtri ne nascondono uno
   *[other] I filtri ne nascondono { $count }
}
addons-rows-tip = Righe ampie o compatte
addons-website-tip = Apri il sito dei componenti aggiuntivi, con i passaggi per aggiungere i tuoi
addons-no-build-why = Nessuna versione per { $platform }. Funziona su { $platforms }.
addons-no-build-none = Nessuna versione per { $platform }.
addons-unstable = Instabile su { $platform }: { $note }
addons-update-wider-mark = Chiede di più
addons-update-wider = Questo aggiornamento chiede più della versione che hai:
addons-wider-hosts = Più host della versione che hai
addons-update-changed = Questo aggiornamento cambia come gira. Non chiede niente di nuovo. La versione che hai: { $was }
addons-update-uncompared = rox non può sapere se questo aggiornamento chiede più della versione che hai.
addons-no-listings = Nelle impostazioni non c'è nessun elenco di componenti aggiuntivi. L'elenco mostra solo ciò che c'è su questo computer.
addons-unreached-saved = Impossibile raggiungere { $host }. I suoi pacchetti vengono dall'ultimo elenco salvato.
addons-unreached-missing = Impossibile raggiungere { $host }. I suoi pacchetti non sono elencati.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Aggiorna gli elenchi
addons-refresh-running = Aggiornamento degli elenchi
addons-refresh-fetched = { $count ->
    [one] { $host }: un pacchetto
   *[other] { $host }: { $count } pacchetti
}
need-missing = { $kind ->
    [renderer] Il renderer { $name } non è installato
   *[plugin] Il plugin { $name } non è installato
}
need-unlisted = { $kind ->
    [renderer] Il renderer { $name } non è installato e i componenti aggiuntivi non lo elencano
   *[plugin] Il plugin { $name } non è installato e i componenti aggiuntivi non lo elencano
}
need-unknown = { $kind ->
    [renderer] Il renderer { $name } non è installato
   *[plugin] Il plugin { $name } non è installato
}
need-off = { $name } ({ $kind }) è disattivato
need-not-running = { $name } ({ $kind }) non è in esecuzione
need-broken = { $name } ({ $kind }) non si carica
need-no-program = { $name } ({ $kind }) ha bisogno di un programma che non si trova
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Cerca nei componenti aggiuntivi
need-open-plugins = Apri le impostazioni dei plugin
canvas-target-needs = Fermato: { $need }
canvas-target-last-words = { $reason }. L'ultima cosa che ha scritto: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Fermato: ha bisogno di { $programs }, che non si trova. Aggiungi la cartella che lo contiene in Cartelle dei programmi
   *[other] Fermato: ha bisogno di { $programs }, che non si trovano. Aggiungi le cartelle che li contengono in Cartelle dei programmi
}
settings-plugins-standing-quit = Fermato: si è chiuso cinque volte in dieci minuti
settings-plugins-standing-restarting = Si è chiuso, riavvio in corso
settings-plugins-renderer-last-words = L'ultima cosa che ha scritto
settings-plugins-card-ask-programs = I programmi che esegue, fuori dalle cartelle di sistema
settings-plugins-card-programs-moved = Un programma che esegue si trova in un percorso diverso da quando l'hai attivato l'ultima volta.
settings-application-section-addons = Componenti aggiuntivi
settings-application-addons-listings = Elenchi dei componenti aggiuntivi
    .description = Da dove leggono la finestra dei componenti aggiuntivi e il suo controllo degli aggiornamenti. La finestra li mostra tutti insieme. Ciò che hai installato da un elenco riceve aggiornamenti solo da quello
settings-application-addons-own = quello di rox
settings-application-addons-none = Nessun elenco. I componenti aggiuntivi mostrano solo ciò che c'è su questo computer.
settings-application-addons-address-refused = Un indirizzo https con solo un host, come https://addons.example.org
track-info-scrobbles-need-account = I conteggi degli scrobble compaiono dopo aver collegato un account Last.fm in Impostazioni > { $page }
track-info-scrobbles-need-lookups = I conteggi degli scrobble richiedono Last.fm attivo in Impostazioni > { $page }
lastfm-pro-required-own = Last.fm rifiuta la tua chiave API: l’account proprietario di una chiave deve avere un abbonamento Last.fm Pro. Lo scrobbling funziona ancora. Brani preferiti, importazione della cronologia di ascolto, informazioni sugli artisti e conteggi degli scrobble restano vuoti finché quell’account non ha Pro
lastfm-pro-required-builtin = Last.fm rifiuta la chiave API inclusa in questa versione di rox, perché il suo proprietario non ha un abbonamento Last.fm Pro attivo. Lo scrobbling funziona ancora. Brani preferiti, importazione della cronologia di ascolto, informazioni sugli artisti e conteggi degli scrobble restano vuoti finché la cosa non viene risolta dal lato di rox
settings-library-link-recordings = Collega le registrazioni uguali
    .description = Un brano presente su più pubblicazioni conta come un solo brano quando i suoi file condividono l'ID di registrazione MusicBrainz o l'ISRC, con una valutazione, un cuore e un contatore di ascolti. Collegare a mano funziona in ogni caso
panel-link-recordings = Collega come stessa registrazione
panel-unlink-recording = Scollega registrazione
panel-set-original = Imposta come registrazione originale
panel-auto-original = Scegli l'originale automaticamente
duplicates-link = Collega
duplicates-link-tooltip = Tratta queste copie come una sola registrazione: condividono valutazione, cuore e contatore di ascolti, ed escono da questo elenco
duplicates-leave-out = Non è un duplicato: lascia questa copia fuori dall'elenco e non collegata
duplicates-left-out = Esclusi ({ $count })
duplicates-left-out-tooltip = Brani che hai segnato come non duplicati
duplicates-left-out-hint = Segnati come non duplicati, accanto alle copie corrispondenti. Rimetti un brano per confrontarlo e collegarlo di nuovo.
duplicates-put-back = Rimetti
tasks-job-recordings = Ricerca registrazioni
tasks-start-identify = Identifica
tasks-identifying = Identificazione { $progress }
tasks-recordings-none = Niente da identificare: ogni brano che condivide il titolo con uno di un altro album ha un ID di registrazione o è già stato controllato
tasks-recordings-pending = File con possibili duplicati da identificare: { $count }
tasks-recordings-pending-estimate = File con possibili duplicati da identificare: { $count }, { $estimate }
tasks-recordings-found = Identificati nell’ultimo passaggio: { $count }
tasks-recordings-linking-off = Attiva prima «Collega le registrazioni uguali» nelle impostazioni della libreria
tasks-recordings-no-key = Richiede AcoustID: attivalo e aggiungi una chiave applicazione nella pagina Fornitori
pass-recordings-title = File da identificare: { $count }
pass-recordings-body = Calcola l’impronta di ogni file e chiede ad AcoustID di quale registrazione si tratta, una richiesta per file. Vengono interrogati solo i file che condividono titolo e artista con un brano di un altro album, e un file senza corrispondenza non viene richiesto di nuovo. Nei tuoi file non viene scritto nulla
pass-identify = Identifica
tasks-job-lyrics = Testi mancanti
tasks-start-download-missing = Scarica i mancanti
tasks-lyrics-running = Scaricamento dei testi { $progress }
tasks-lyrics-none = Non resta nulla da cercare
tasks-lyrics-partial = Tracce senza testo da cercare: { $missing } su { $total }
tasks-lyrics-takes = , cercarle richiede { $estimate }
tasks-lyrics-no-match = Cercate senza un risultato sicuro: { $count }. Vengono cercate di nuovo dopo { $days } giorni
tasks-lyrics-found = Testi salvati nell'ultima passata: { $count }
tasks-lyrics-no-provider = Nessun provider di testi è attivo. Attiva prima LRCLIB in Impostazioni > { settings-page-providers }
tasks-lyrics-provider-down = il provider di testi non risponde ({ $error }). La prossima passata riprende da qui
tasks-lyrics-save-failed = non è stato possibile salvare i testi ({ $error })
pass-lyrics-title = { $count ->
    [one] Cercare il testo di 1 traccia?
   *[other] Cercare il testo di { $count } tracce?
}
pass-lyrics-body = Ogni traccia senza testo viene cercata online per artista, titolo, album e durata, circa una al secondo, e la musica continua. Viene salvato solo un risultato di cui rox è sicuro, e il testo che una traccia ha già non viene mai sostituito. Una traccia senza un risultato sicuro viene cercata di nuovo non prima di { $days } giorni. Puoi fermarti in qualsiasi momento, e la prossima passata riprende da lì. { $lands }
pass-lyrics-lands-store = I testi vanno nella cartella dati di rox e i tuoi file restano intatti.
pass-lyrics-lands-sidecar = I testi vanno in un file accanto a ogni traccia.
pass-lyrics-lands-tag = I testi vengono scritti nei tag dei tuoi file musicali.
pass-download = Scarica
metadata-field-linked = Registrazioni collegate
metadata-linked-original = { $album } (originale)
settings-providers-acoustid-key-kind = Richiede una chiave applicazione, registrata su acoustid.org/new-application. La chiave API utente nella pagina del tuo account AcoustID è un’altra chiave e viene rifiutata
tasks-recordings-key-refused = AcoustID ha rifiutato la chiave. Serve una chiave applicazione da acoustid.org/new-application, non la chiave API utente della pagina del tuo account
settings-key-checking = Verifica della chiave
settings-key-accepted = Chiave accettata
settings-key-failed = Impossibile verificare la chiave: { $error }
settings-integrations-lastfm-bad-key = Last.fm non conosce questa chiave API, o l’ha sospesa
settings-integrations-lastfm-bad-secret = Last.fm conosce la chiave API, ma il segreto condiviso non corrisponde
settings-integrations-subsonic-status-checking = Verifica del server...

picker-text = Testo
picker-background = Sfondo
picker-border = Bordo
picker-line = Linea
picker-shape = Forma
picker-picture = Immagine
picker-shader = Shader
picker-window = Finestra
picker-app-role = { $role } (colore dell'app)
picker-no-role = Nessuna impostazione di colore
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
