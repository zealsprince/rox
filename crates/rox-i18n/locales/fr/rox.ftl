### Français. Reflète en-CA/rox.ftl clé pour clé ; le test de parité
### dans rox-i18n y veille. Les clés sont en kebab-case préfixé par
### surface ; la description d'une ligne est un attribut sur le
### message de son libellé.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = fr
language-name = Français

## Shared widgets
tracking-title = Suivi
tracking-follow = Suivre la lecture
tracking-select = Sélectionner la lecture en cours
tracking-resume = Reprendre après inactivité
tracking-smooth = Défilement fluide
align-row = Alignement
    .description = Où se place le contenu quand le panneau a de la place en trop
valign-row = Alignement vertical
    .description = Où se place le contenu quand le panneau a de la hauteur en trop
valign-top = Haut
valign-middle = Milieu
valign-bottom = Bas
letter-rail-compact = Rail compact
    .description = Limiter le rail à une seule ligne qui défile au lieu de passer à la ligne
letter-rail-side = Position du rail
    .description = Sur quel bord du mur le rail est accroché
toast-copied = Copié dans le presse-papiers
settings-file-reset = Impossible de lire { $file }, ces réglages ont donc été réinitialisés. L'ancien fichier est conservé à côté sous le nom « { $copy } »
settings-file-held = Impossible d'ouvrir { $file } : { $reason }. Le fichier reste tel quel, et ses modifications ne seront pas enregistrées avant le prochain lancement.
settings-file-waiting = Impossible de lire { $file } pour le moment. Vos modifications sont retenues, et s'il est toujours illisible quand rox se ferme, rox restaure les derniers réglages qui fonctionnaient avec vos modifications appliquées et garde le fichier illisible en copie.
settings-file-reset-kept = Impossible de lire { $file }, ces réglages ont donc été réinitialisés, sauf les modifications que rox gardait en attente pour lui. L'ancien fichier est conservé à côté sous le nom « { $copy } »
settings-file-accounts-off = Les recherches en ligne restent désactivées jusqu'à leur réactivation dans les Réglages.
settings-data-folder-unusable = Impossible d'utiliser le dossier de données { $path } : { $reason }. Les modifications des réglages ne seront pas enregistrées.
settings-file-save-failed = Impossible d'enregistrer { $file } : { $reason }. Les modifications suivantes risquent de ne pas l'être non plus.
matcher-section-matches = Correspondances

## Panel source and search rows
source-track = Piste
    .description = Suivre ce qui joue, ou ce qui est sélectionné dans la bibliothèque
source-follow-playing = Suivre la lecture
source-follow-selection = Suivre la sélection
source-playing = Lecture
source-selected = Sélection
query-search = Recherche
query-search-box = Champ de recherche
    .description = Afficher le champ de recherche ; la requête ne s'applique que tant qu'il est affiché
query-source = Source de recherche
    .description = Suivre la requête partagée, filtrer avec le champ propre à ce panneau, ou montrer ce qu'un autre panneau a sélectionné
query-source-shared = Partagée
query-source-own = Propre
query-source-selection = Sélection

## Signals and routes
signal-source = Source
signal-kind-band = Bande
    .description = Suit l'énergie d'une plage de fréquences
signal-kind-level = Niveau
    .description = Suit le volume de tout le mixage
signal-kind-onset = Attaque
    .description = Pulse à chaque frappe dans la plage
signal-kind-trigger = Déclencheur
    .description = Pulse quand la plage atteint le seuil
signal-kind-total = Total
    .description = Monte tant qu'un autre signal est haut, et repart de 0 en arrivant à 1
signal-kind-track = Nouvelle piste
    .description = Pulse quand une nouvelle piste commence

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } de { $signal }, { $rate }/s

signal-response = Réponse
signal-response-pulse = Combien de temps chaque impulsion résonne avant de s'éteindre
signal-response-drift = 0 colle à la musique, 100 dérive derrière elle
signal-threshold = Seuil
signal-threshold-trigger = Le volume que la plage doit atteindre pour pulser. Elle doit repasser en dessous avant de pulser à nouveau
signal-threshold-gate = Tout ce qui est plus faible compte comme zéro
signal-kind-beat = Pulsation
    .description = Pulse à chaque pulsation dans la plage, même quand la musique est dense et forte
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Les pulsations plus faibles ne comptent pas
signal-low-bound = Limite basse
signal-high-bound = Limite haute
signal-adds-up = Cumule
signal-aggregate-nothing = Rien à suivre
signal-aggregate-pick = Choisir un signal
signal-aggregate-alone = Il n'y a aucun autre signal à cumuler, donc il reste à zéro. Ajoutes-en un et il apparaîtra dans la liste.
signal-aggregate-unpicked = Rien de choisi, donc ce total reste à zéro. Choisis un signal ci-dessus.
signal-rate = Cadence
    .description = Tours par seconde à plein régime ; après 1 il repasse à 0 et continue de monter, ce qu'un shader interprète comme une phase
signal-reset-on-track = Réinitialiser au changement de piste
    .description = Redescendre à zéro quand un nouveau morceau commence, pour qu'une phase ne reparte pas du total du précédent
signal-flush = Vider
    .description = Le renvoyer à zéro maintenant ; il redescend progressivement plutôt que d'un coup, pour que rien de ce qui le suit ne saute
signal-routes-in-panel = { $count ->
    [one] { $count } route dans ce panneau
   *[other] { $count } routes dans ce panneau
}
route-header = Route
route-signal = Signal
    .description = Quel signal partagé cette route suit ; le régler ici règle toutes les routes qui le suivent
route-new-signal = Nouveau signal
route-shared-note = Partagé par toutes les routes sur ce signal
route-signal-gone = Le signal de cette route a disparu ; le bouton garde sa valeur jusqu'à ce qu'un autre soit choisi ci-dessus.
route-range-note = Plage pour ce paramètre uniquement
route-quiet = Silence
    .description = Ce que vaut le bouton dans le silence, en part de son propre réglage
route-loud = Plein
    .description = Ce qu'il vaut à plein signal ; 100 % est la valeur du curseur lui-même, sous Silence module vers le bas
route-slot = Emplacement
    .description = Lequel des seize emplacements de signal du shader cette route remplit
route-slot-quiet-description = Ce que vaut l'emplacement dans le silence
route-slot-loud-description = Ce qu'il vaut à plein signal ; sous Silence l'emplacement tourne à l'envers
route-slot-signal-description = Quel signal partagé cette route suit
route-slot-signal-gone = Le signal de cette route a disparu ; l'emplacement reste à zéro jusqu'à ce qu'un autre soit choisi.
route-add = Ajouter une route
route-unrouted = Sans route
route-pick-slot = Choisir un emplacement
route-pick-signal = Choisir un signal
route-no-signal = aucun signal
route-no-signals-yet = Il n'y a encore aucun signal à suivre. Crées-en un et il apparaîtra ici ; jusque-là l'emplacement reste à zéro.
route-open-signals = Ouvrir les signaux
route-create-signal = Créer un nouveau signal

## Panel settings window
panel-settings = Réglages du panneau
panel-settings-window-title = rox - Réglages de { $panel }
panel-save-as-preset = Enregistrer comme préréglage
panel-save-preset-window-title = rox - Enregistrer { $panel } comme préréglage
panel-rename = Renommer
panel-rename-name = Nom
panel-rename-note = Affiché sur l'onglet du panneau, et au-dessus de lui dans un groupe où Afficher les titres est activé. Vide revient au nom d'origine
panel-rename-hint-after = pour renommer
panel-rename-window-title = rox - Renommer { $panel }
shader-confirm-hash = Hash { $hash }
shader-confirm-arrived = Ce shader est arrivé dans une disposition ou un espace de travail. Il ne tourne pas tant que tu ne l'as pas lu et approuvé sur cette machine.
signal-routes-none = Rien n'est routé : chaque slot lit zéro tant qu'une route ne lui apporte pas un signal. Un shader peut nommer ses slots avec des commentaires `// @slot 0: bass`, et les noms apparaissent ici.
signal-routes-full = Les seize slots sont routés. Redirige-en un ou supprime-le pour en ajouter un autre.
panel-was-closed = Le panneau a été fermé
panel-frame-rate = { $fps } i/s
panel-max-fps = Images par seconde maximales
    .description = Le nombre maximal d'images par seconde que dessine ce visuel. Si la limite de l'application est plus basse, c'est elle qui compte
pace-note-app = Tenu à { $fps } i/s par Images par seconde maximales dans Réglages > Apparence > Visuels.
pace-note-background = Descend à { $fps } i/s tant que rox est en arrière-plan.
pace-note-scale = Dessiné sous la résolution { $scale }x de cet écran. Haute densité (HiDPI) dans Réglages > Apparence > Visuels le dessine en pleine résolution.
pace-held-panel = tenu à { $fps } par ce panneau
pace-held-app = tenu à { $fps } par l'application
pace-held-background = tenu à { $fps } en arrière-plan
menubar-lowered-tip = Les visuels sont à { $fps } i/s tant que rox est en arrière-plan
settings-appearance-section-visuals = Visuels
settings-visuals-max-fps = Images par seconde maximales
    .description = Le nombre maximal d'images par seconde que dessinent Milkdrop, les moteurs de rendu, les shaders et les visualiseurs intégrés. Désactivé suit l'écran. La limite propre d'un visuel peut être plus basse, jamais plus haute
settings-visuals-background = Réduire en arrière-plan
    .description = Les visuels descendent à cette cadence tant qu'aucune fenêtre de rox n'est active. Un panneau détaché ou la fenêtre des réglages au premier plan compte comme rox
settings-visuals-high-dpi = Haute densité (HiDPI)
    .description = Milkdrop et les moteurs de rendu dessinent à la pleine résolution de l'écran. Désactivé, un écran au-delà de 1x reçoit un pixel par pixel logique, agrandi pour remplir, avec l'échelle de rendu en plus. Les shaders dessinent toujours en pleine résolution
settings-visuals-now-free = Les visuels dessinent à la cadence de l'écran.
settings-visuals-now-max = Les visuels dessinent à { $fps } i/s au plus.
settings-visuals-now-background = Tant que rox est en arrière-plan, les visuels dessinent à { $fps } i/s au plus.
settings-visuals-now-dense = Cet écran est à { $scale }x. Milkdrop et les moteurs de rendu dessinent à 1x puis agrandissent.
settings-visuals-now-full = Cet écran est à { $scale }x. Milkdrop et les moteurs de rendu dessinent à sa pleine résolution.
panel-reset = Réinitialiser
panel-inverse = Inverser
panel-apply-song-theme = Appliquer les couleurs du morceau
panel-page-appearance = Apparence
panel-page-behavior = Comportement
panel-page-shader = Shader
panel-section-placement = Placement
panel-section-size = Taille
panel-section-opacity = Opacité
panel-section-frame = Cadre
panel-section-colors = Couleurs
panel-colors-overrides-note = Les remplacements recolorent seulement ce panneau et ne bougent pas avec les couleurs du morceau ; un lien suit à la place une autre couleur de l'app et change avec le thème. Réinitialise une pastille pour suivre de nouveau la palette de l'app
panel-section-font = Police
panel-section-slider = Curseur
panel-section-shader = Shader
panel-section-signals = Signaux
panel-section-slots = Emplacements
panel-awaiting-approval = En attente d'approbation
panel-size-off = Désactivé
panel-locked = Verrouillé
    .description = Fixer le panneau en place ; on ne peut plus le déplacer ni le réorganiser dans le dock
panel-drag-anchor = Poignée de déplacement
    .description = Un glissement n'importe où sur le panneau déplace la fenêtre, tandis que les clics simples atteignent toujours ses contrôles ; pour les dispositions sans décorations
panel-slot-controls = Contrôles d'emplacement
    .description = Afficher les boutons de coin pour échanger et retirer les panneaux hébergés ici. Masqués, la disposition se modifie toujours depuis l'arbre de la page Disposition dans les réglages
panel-min-width = Largeur minimale
    .description = Où un redimensionnement cesse de resserrer le panneau. Pris tel quel, y compris sous le plancher propre du panneau, si bien qu'une bande compacte peut aller plus étroit que d'origine ; vide laisse le plancher tranquille
panel-max-width = Largeur maximale
    .description = Plafonner la largeur du panneau pour qu'il ne s'étire pas quand la fenêtre s'élargit
panel-min-height = Hauteur minimale
    .description = Où un redimensionnement cesse de tasser le panneau. Pris tel quel, y compris sous le plancher propre du panneau, si bien qu'une bande compacte peut aller plus court que d'origine ; vide laisse le plancher tranquille
panel-max-height = Hauteur maximale
    .description = Plafonner la hauteur du panneau pour qu'il ne s'étire pas quand la fenêtre grandit
panel-section-send = Envoi
panel-send = Envoyer vers { $system }
panel-send-description = Affiche ce panneau avec un fond transparent dans un autre programme de cet ordinateur, comme OBS. L'envoi continue quand rox est réduit, masqué ou derrière un autre onglet. Seul cet ordinateur retient ce réglage, donc un espace de travail partagé n'envoie jamais rien
panel-send-starting = Démarrage
panel-send-live = Envoi sous « { $name } » par { $system }
panel-send-renamed = Envoi sous « { $name } » : un autre programme envoie déjà sous « { $wanted } »
panel-send-name = Nom de l'émetteur
panel-send-name-description = Le nom sous lequel les autres programmes le listent dans { $system }
panel-send-width = Largeur
panel-send-size-description = La taille de l'image en pixels. Elle part de la taille du panneau dans rox
panel-send-height = Hauteur
panel-send-scale = Échelle
panel-send-scale-description = De 100 à 400 pour cent. Le texte et tout ce qui en dépend grandissent dans la même image, pour que des paroles envoyées en 1920 sur 1080 ne soient pas minuscules
panel-send-too-large = Arrêté : { $width } sur { $height } pixels dépasse la limite de { $max } par côté
panel-send-name-taken = Arrêté : d'autres programmes ont pris ce nom et les 99 suivants
panel-send-device-lost = Arrêté : le périphérique graphique a été perdu. Désactivez puis réactivez l'envoi pour le relancer
panel-send-no-texture = Arrêté : rox n'a pas pu créer l'image à envoyer
panel-send-failed = Arrêté : { $error }
panel-own-opacity = Opacité de surface propre
    .description = Donner à ce panneau sa propre opacité sur le fond plutôt que celle de l'application
panel-surface-opacity = Opacité de surface
panel-edge-fade = Estomper les bords défilants
    .description = Estompe le bord d'une liste ou d'une grille là où il reste du contenu à faire défiler
panel-edge-fade-size = Longueur de l'estompage
    .description = Jusqu'où l'estompage s'avance depuis le bord. Dans une liste courte, au plus environ un tiers de sa hauteur
panel-edge-fade-style = Style d'estompage
    .description = Superposition peint la couleur du panneau sur le bord. Éléments atténue chaque ligne et chaque tuile, ce qui laisse intact l'arrière-plan d'un panneau translucide. Automatique utilise Éléments sur un panneau translucide
panel-edge-fade-style-auto = Automatique
panel-edge-fade-style-overlay = Superposition
panel-edge-fade-style-items = Éléments
panel-text-shadow = Ombre du texte
    .description = Place une ombre douce sous le texte de ce panneau, pour qu'il reste lisible sur un fond chargé
panel-shadow-strength = Intensité de l'ombre
    .description = À quel point l'ombre est sombre : faible pour un léger voile, forte pour garder un texte clair lisible sur une image claire
panel-shadow-color = Couleur de l'ombre
    .description = La couleur que prend l'ombre : le fond du panneau, le noir ou une couleur choisie
panel-shadow-background = Fond
panel-shadow-black = Noir
panel-shadow-custom-color = Couleur personnalisée
    .description = La couleur de l'ombre quand la couleur de l'ombre est Personnalisé
panel-margin = Marge
    .description = Rentrer le panneau depuis sa cellule, le fond transparaissant dans l'écart
panel-padding = Remplissage
    .description = Espace à l'intérieur du bord du panneau, gardé dans son propre fond
panel-rounding = Arrondi
    .description = Arrondir les coins du panneau vers le fond
panel-border = Bordure
    .description = Une ligne autour du bord du panneau, dans la couleur du rôle Bordure ; un côté à zéro n'en dessine aucune
panel-font = Police
    .description = La typographie du panneau ; par défaut elle suit la police de l'application
panel-font-size = Taille de police
    .description = La taille du texte du panneau relative à la police de l'application ; les lignes se mettent à l'échelle avec
panel-letter-case = Casse
    .description = Affiche le texte du panneau en majuscules, sauf le texte saisi ; par défaut, suit le groupe qui le contient
panel-letter-case-default = Par défaut
panel-letter-case-as-written = Telle qu'écrite
panel-letter-case-upper = Tout en majuscules
panel-slider-rounding = Arrondi du curseur
    .description = Arrondir la piste et le bouton des curseurs de ce panneau ; réinitialiser suit l'espace de travail
panel-slider-knob = Bouton du curseur
    .description = La poignée des curseurs de ce panneau ; réinitialiser suit l'espace de travail
panel-surface-shader = Shader de surface
    .description = Faire tourner un shader WGSL sur le corps de ce panneau, sous le shader d'écran de l'application
panel-run-when-idle = Continuer au repos
    .description = Continuer à dessiner des images tant que l'audio est silencieux. Désactivé, le shader se fige sur sa dernière image et le panneau ne coûte rien
panel-shader-is-scene = Ce shader est une scène, il couvre donc le corps du panneau au lieu de dessiner par-dessus. Il vient d'un lot ou d'une ancienne config ; la liste ci-dessus ne propose que des shaders qui laissent le panneau lisible.

## Shader picker and saving
shader-source = Source
shader-pick-none = Aucun
shader-reload = Recharger
shader-no-pipeline-title = Les shaders ne tournent pas sur cette version
shader-run-when-idle-description = Continuer à dessiner quand l'audio est silencieux. Désactivé, le shader se fige sur sa dernière image et n'utilise pas de temps GPU
library-busy-loading = Chargement de la bibliothèque
library-busy-scanning = Analyse
library-busy-removing = Retrait
library-busy-refreshing = Actualisation
library-busy-syncing = Synchronisation
library-busy-stopping = Arrêt
library-busy-clearing-vectors = Effacement des vecteurs
library-busy-clearing-tempos = Effacement des tempos
library-busy-clearing-listens = Effacement des écoutes
library-busy-scanning-progress = Analyse { $done }/{ $total }
shader-no-pipeline-note = Le backend graphique de cette version n'a pas de pipeline de shaders, les shaders ne peuvent donc pas s'exécuter.
shader-unapproved-post = Ce shader est arrivé avec un espace de travail et n'a pas été approuvé sur cette machine
shader-edit-as-file = Modifier comme fichier
shader-make-private-copy = Faire une copie privée
shader-save-replace = Remplacer
shader-save-to-workspace = Enregistrer dans l'espace de travail
shader-save-replaces = Remplace le shader que cet espace de travail appelle déjà { $name }. Tout panneau utilisant ce nom change avec lui
shader-save-adds = L'ajoute aux shaders de cet espace de travail sous { $name }. N'importe quel panneau peut l'utiliser, et le modifier les met tous à jour
shader-group-examples = Exemples
shader-group-this-workspace = Cet espace de travail
shader-group-scenes = Scènes
shader-group-workspace-scenes = Scènes de l'espace de travail
shader-group-overlays = Surcouches
shader-group-workspace-overlays = Surcouches de l'espace de travail

## Saving a panel preset
preset-save = Enregistrer le préréglage
preset-save-name = Nom du préréglage
preset-save-replaces = Remplace le préréglage que cet espace de travail appelle déjà { $name }
preset-save-hint-after = pour enregistrer
preset-back-from = Récupère-le depuis
preset-back-add-panel = Ajouter un panneau
preset-back-then = puis
preset-back-presets = Préréglages
preset-back-tail = dans n'importe quel menu de panneau. Les préréglages ne valent que pour cet espace de travail ; un autre espace ne les aura pas.
preset-back-tail-global = dans n'importe quel menu de panneau. Les préréglages globaux apparaissent dans tous les espaces de travail.
preset-group-builtin = Intégrés
preset-group-global = Globaux
preset-group-workspace = Cet espace de travail
preset-group-other = De { $workspace }
preset-none-for-kind = Aucun préréglage pour ce panneau pour l'instant
preset-reset = Annuler les modifications
preset-save-scope = Enregistrer dans
    .description = Les préréglages globaux apparaissent dans tous les espaces de travail et emportent leurs shaders avec eux
preset-scope-workspace = Cet espace de travail
preset-scope-global = Global
preset-save-replaces-global = Remplace le préréglage global qui s'appelle déjà { $name }

## Keyboard hints
hint-press = Appuie sur
hint-key-enter = Entrée
hint-to-save = pour enregistrer
hint-to-apply = pour appliquer
hint-to-convert = pour convertir
hint-to-repair = pour réparer

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Enregistrer
dialog-apply = Appliquer
dialog-scan = Analyser
dialog-rescan = Réanalyser

# Asked when a window with unsaved changes closes.
unsaved-title = Modifications non enregistrées
unsaved-body = Si tu fermes cette fenêtre maintenant, les modifications que tu y as faites seront perdues.
unsaved-discard = Abandonner

## Settings: language
settings-language = Langue
    .description = La langue de l'interface ; Système se cale sur la liste du système d'exploitation et retombe sur l'anglais si rien ne correspond
    .keywords = langue traduction localisation importer import ftl
settings-language-system = (Langue du système)
settings-language-search = Rechercher une langue
settings-language-imported = { $name } (importé)
settings-language-missing = { $language } (indisponible)
settings-language-import = Importer une langue...
settings-language-get = Obtenir des langues
settings-language-imported-title = Langues importées
settings-language-count = { $done } textes traduits sur { $total }
settings-language-added = { $name } ajouté
settings-language-added-part = { $done } textes sur { $total } sont traduits. Les autres sont en anglais.
settings-language-left-out = { $count ->
    [one] { $count } texte du fichier est inutilisable.
   *[other] { $count } textes du fichier sont inutilisables.
}
settings-language-left-out-first = Ligne { $line }, { $key } : { $reason }
settings-language-skipped = Impossible de charger { $file }
settings-language-remove-body = La copie gardée par rox est supprimée. Le fichier importé reste où il est.
settings-language-remove-failed = Impossible de retirer { $file } : { $reason }
settings-language-too-large = Le fichier dépasse { $mib } Mo
settings-language-not-text = Le fichier n'est pas du texte UTF-8
settings-language-character = La ligne { $line } contient un caractère impossible à afficher
settings-language-syntax = Impossible de lire la ligne { $line } : { $reason }
settings-language-deep = La ligne { $line } a trop de parties imbriquées
settings-language-no-code = Le fichier ne dit pas dans quelle langue il est. Ajoute-lui un message language-code, ou donne-lui comme nom le code de la langue, par exemple sv.ftl.
settings-language-bad-code = « { $code } » n'est pas un code de langue. Il devrait ressembler à sv ou pt-BR.
settings-language-nothing = Le fichier ne contient aucun des textes que rox utilise
settings-language-why-variable = rox n'a pas de valeur pour { $name } dans ce texte
settings-language-why-reference = il renvoie à { $name }, absent du fichier
settings-language-why-loop = il renvoie à lui-même
settings-language-why-long = il est trop long
settings-language-why-function = il utilise la fonction { $name }, et rox n'en a aucune
settings-language-why-character = il contient un caractère impossible à afficher
settings-language-why-number = il contient un nombre trop long
settings-language-why-twice = il figure deux fois dans le fichier
picker-no-matches = Aucun résultat
command-palette-recent = Récentes
command-palette-unavailable = Indisponible pour le moment
command-palette-change-shortcut = Changer le raccourci
command-palette-hint = Entrée pour lancer, clic droit pour changer le raccourci
command-palette-hint-step = Entrée pour choisir, Retour arrière pour revenir
picker-icon-none = Aucune
picker-icon-search = Chercher une icône
picker-font-default = Par défaut
picker-font-search = Chercher une police
settings-search-no-matches = Aucun résultat pour « { $text } »
settings-search-scope = Rechercher uniquement dans la page ouverte

## Embed dialog
bookmark-new-title = Nouveau signet
bookmark-edit-title = Modifier le signet
bookmark-window-title = rox - { $verb }
bookmark-name = Nom
bookmark-name-placeholder = Facultatif, sans nom c'est l'heure qui s'affiche
bookmark-position = À { $time }
bookmark-color = Couleur
bookmark-color-accent = Accent du thème
bookmark-color-custom = Personnalisée...
bookmark-color-red = Rouge
bookmark-color-orange = Orange
bookmark-color-yellow = Jaune
bookmark-color-green = Vert
bookmark-color-teal = Turquoise
bookmark-color-blue = Bleu
bookmark-color-purple = Violet
bookmark-color-pink = Rose
bookmark-save = Enregistrer
bookmark-hint-before = Appuyez sur
bookmark-hint-key = Entrée
bookmark-hint-after = pour enregistrer
bookmark-menu-play = Lire à partir d'ici
bookmark-menu-rename = Renommer...
bookmark-menu-color = Couleur
bookmark-menu-move = Déplacer à la position de lecture
bookmark-menu-remove = Supprimer
bookmark-menu-remove-many = Supprimer { $count } signets
bookmarks-remove-title = { $count ->
    [one] Supprimer 1 signet ?
   *[other] Supprimer { $count } signets ?
}
bookmarks-remove-body = { $count ->
    [one] Le signet disparaît et son morceau reste dans la bibliothèque.
   *[other] Les signets disparaissent et leurs morceaux restent dans la bibliothèque.
}
bookmarks-title = Signets
bookmarks-empty = Aucun signet pour l'instant. Appuyez sur M pendant la lecture pour en poser un, ou Maj+M pour le nommer.
cue-menu-insert = Insérer un repère ici
cue-menu-bookmark = Ajouter un signet ici
cue-menu-remove = Retirer le repère
position-bound-streaming = Indisponible pendant la diffusion
bake-window-title = rox - Intégrer les métadonnées stockées
bake-title = Intégrer les métadonnées stockées
bake-intro = Écrit ce que rox détient déjà dans les fichiers eux-mêmes, pour qu'un autre lecteur le lise aussi. Rien n'est recalculé.
bake-formats = MP3, FLAC, Opus, WavPack, Monkey's Audio et Musepack uniquement ; les autres formats et les pistes CUE sont ignorés
bake-source-lyrics = Paroles
bake-source-gain = ReplayGain
bake-source-acoustic = Descriptions acoustiques
bake-source-tempo = Tempo
bake-detail-nothing = rien de stocké à intégrer
bake-detail-only-skipped = { $skipped ->
    [one] rien à écrire, { $skipped } ignoré
   *[other] rien à écrire, { $skipped } ignorés
}
bake-detail-writes = { $count ->
    [one] { $count } fichier à écrire
   *[other] { $count } fichiers à écrire
}
bake-detail-writes-skipped = { $count ->
    [one]
        { $count } fichier à écrire, { $skipped ->
            [one] { $skipped } ignoré
           *[other] { $skipped } ignorés
        }
   *[other]
        { $count } fichiers à écrire, { $skipped ->
            [one] { $skipped } ignoré
           *[other] { $skipped } ignorés
        }
}
bake-error-read = La bibliothèque n'a pas pu être lue : { $error }
bake-survey-counting = Parcours de la bibliothèque
bake-survey-progress = Lecture des tags, { $done } sur { $total }
bake-nothing-to-embed = Rien à intégrer : les fichiers contiennent déjà tout ce que rox a stocké
bake-rewrites = { $count ->
    [one] { $count } fichier sera réécrit
   *[other] { $count } fichiers seront réécrits
}
bake-hint-before = Appuie sur
bake-hint-key = Entrée
bake-hint-after = pour intégrer
bake-embed = Intégrer
bake-cancel = Annuler
bake-summary-files = { $count ->
    [one] { $count } fichier
   *[other] { $count } fichiers
}
bake-summary-updated = { $files } mis à jour
bake-summary-stopped = Arrêt après { $files } mis à jour
bake-summary-skipped = { $count ->
    [one] , { $count } ignoré
   *[other] , { $count } ignorés
}
bake-summary-failed = , { $count } en échec

## Arrange editors and header pieces
arrange-chip-tip = Clic droit pour configurer
arrange-shown = Affichés
arrange-hidden = Masqués
tile-face-mosaic = Mosaïque de pochettes
tile-face-tinted = Mosaïque teintée
tile-face-gradient = Carte dégradée
tile-face-color = Carte unie
head-piece-artist = Artiste
head-piece-album = Album
head-piece-year = Année
head-piece-original-year = Année d'origine
head-piece-genre = Genre
head-piece-quality = Qualité
head-piece-tracks = Pistes
head-piece-time = Durée
head-piece-spacer = Espace
head-piece-divider = Séparateur
piece-action = Action
piece-action-on = Déclencheur
piece-click = Clic
piece-click-tip = Clic : { $action }
piece-double-click = Double-clic
piece-double-click-tip = Double-clic : { $action }
piece-middle-click = Clic du milieu
piece-middle-click-tip = Clic du milieu : { $action }
piece-length-stretch = Étiré
piece-length-small = Petit
piece-length-medium = Moyen
piece-length-large = Grand
piece-length-bar = Barre
head-piece-art = Pochette
head-unknown = Inconnu
status-item-count = Nombre
status-item-time = Durée
status-item-albums = Albums
status-item-artists = Artistes
status-item-plays = Écoutes
volume-item-icon = Icône
volume-item-slider = Curseur
volume-item-percent = Pourcentage

## Filter chips and search menus
filter-field-artist = Artiste
filter-field-album-artist = Artiste de l'album
filter-field-album = Album
filter-field-genre = Genre
filter-field-source = Source
filter-field-year = Année
filter-field-folder = Dossier
filter-field-comment = Commentaire
filter-unknown = Inconnu
filter-clear = Effacer
query-show-search-box = Afficher le champ de recherche
query-own-query = Recherche propre
query-shared-query = Recherche partagée
headers-off = Désactivés
headers-compact = Compacts
headers-expanded = Étendus

## Panel context menu
panel-dock-back = Réancrer
panel-pop-out = Détacher
panel-close = Fermer
panel-reopen-nearby = { $panel } est revenu, aussi près de son ancienne place que la disposition le permet encore
panel-reopen-home = L'ancienne place de { $panel } n'existe plus, il revient donc dans la disposition principale
panel-duplicate = Dupliquer
panel-reveal-in-browser = Afficher dans le gestionnaire de fichiers
panel-move-to-trash = Mettre à la corbeille...
panel-play-next = Lire ensuite
panel-add-to-queue = Ajouter à la file
panel-add-to-playlist = Ajouter à la playlist
panel-filter-album = Filtrer par album
panel-filter-artist = Filtrer par artiste
panel-show-album = Afficher l'album
panel-show-artist = Afficher l'artiste
panel-show-genre = Afficher le genre
panel-remove-bookmarks = { $count ->
    [one] Supprimer le signet
   *[other] Supprimer { $count } signets
}
panel-favourite-add = Ajouter aux favoris
panel-favourite-remove = Retirer des favoris
panel-copy = Copier
panel-copy-title = Copier le titre
panel-copy-artist = Copier l'artiste
panel-copy-album = Copier l'album
panel-copy-artist-album = Copier l'artiste et l'album
panel-copy-artist-title = Copier l'artiste et le titre
panel-copy-filename = Copier le nom du fichier
panel-copy-path = Copier le chemin
panel-copy-link = Copier le lien
panel-open-in-browser = Ouvrir dans le navigateur
panel-link-missing = Aucune page web pour cet élément
panel-link-failed = Impossible d'obtenir le lien
plugin-action-run = Lancer
plugin-action-options-waiting = Demande au plugin
plugin-action-options-none = Rien à choisir
plugin-action-done = { $action } terminé
plugin-action-failed = Échec de { $action }
plugin-action-stopped = { $action } arrêté
plugin-action-show-in-folder = Afficher dans le dossier
plugin-action-open-link = Ouvrir le lien
plugin-action-by-client = { $action }, lancé par un client MCP
shader-pick-missing = { $name } (manquant)
shader-pick-custom = Personnalisé

## Shipped shader examples
shader-blurb-plasma = Couleur à la dérive tirée de ses seuls uniforms, donc il ne coûte qu'un simple quad.
shader-blurb-trails = Étale sa propre image précédente, ce qui le place sur la passe écran.
shader-blurb-sheen = Un vignettage et un éclat qui dérive, surcouche transparente pour un panneau qui dessine déjà.
shader-blurb-shadow = Une ombre portée que projettent le texte et les contrôles du panneau, lue depuis la capture du masque.
shader-blurb-cover = La pochette du morceau en cours, en letterbox sur un lavis de sa propre couleur.
shader-blurb-badge = La pochette en petite carte posée dans un coin, avec un emplacement pour la déplacer.
shader-blurb-lamp = Une lumière qui suit le curseur et répond aux clics, surcouche transparente.
shader-blurb-cube = Un cube en fil de fer qui culbute en faux 3D, dessiné en lumière additive.
shader-blurb-bloom = Des orbes à la dérive bloomés par une seconde passe en demi-taille, la chaîne en miniature.
shader-blurb-tube = Rejoue le panneau du dessous à travers une dalle cathodique bombée, lignes de balayage comprises.

## Go-to modal

goto-placeholder = 1:23, 83 ou 1:02:03
goto-nothing-playing = Rien ne joue
goto-target = Aller à { $time }
goto-unreadable = Pas un temps
goto-hint-before = Appuie sur
goto-hint-key = Entrée
goto-hint-after = pour y aller

## Transport strip pieces
seek-item-elapsed = Écoulé
seek-item-strip = Barre
seek-item-ending = Fin
seek-item-duration = Durée
info-item-track-no = N° de piste
info-item-title = Titre
info-item-duration = Durée
info-item-next = Suivant
info-item-queued = En file
info-item-artist-scrobbles = Scrobbles de l'artiste
info-item-track-scrobbles = Scrobbles du titre
info-item-output = Sortie
info-item-favourite = Favori
info-item-rating = Note
playback-item-previous = Précédent
playback-item-seek-back = Reculer
playback-item-play = Lecture
playback-item-seek-forward = Avancer
playback-item-next = Suivant
playback-item-stop = Arrêt
playback-item-volume = Volume
playback-item-loop = Boucle
playback-item-shuffle = Aléatoire
playback-item-continue = Continuer
playback-item-crossfade = Fondu enchaîné
playback-item-speed = Vitesse
playback-item-random = Au hasard
playback-item-stop-after = Arrêter après
playback-item-ab-repeat = Répéter A-B
playback-item-favourite = Favori
playback-item-rating = Note
playback-sleep-15 = Arrêter après 15 minutes
playback-sleep-30 = Arrêter après 30 minutes
playback-sleep-60 = Arrêter après une heure
playback-sleep-90 = Arrêter après 90 minutes
playback-sleep-off = Pas de minuterie
playback-sleep-off-remaining = Annuler la minuterie ({ $minutes } min restantes)
playback-sleep-tip = Minuterie de sommeil
playback-sleep-tip-remaining = Minuterie, { $minutes } min restantes
menubar-button-tasks = Bouton des tâches
menubar-button-sleep = Bouton de la minuterie
menubar-button-rescan = Bouton de réanalyse
menubar-rescan-tip = Réanalyser les dossiers de la bibliothèque
menubar-stop-scan-tip = Arrêter l'analyse
menubar-design-mode-tip = Mode conception : ajouter, agencer et retirer des panneaux

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = { $count } indexées
library-status-unchanged = { $count } inchangées
library-status-untagged = { $count } sans tags
library-status-removed = { $count } retirées
library-status-unreachable = { $count ->
    [one] { $count } dossier inaccessible
   *[other] { $count } dossiers inaccessibles
}
library-status-stopped-early = arrêté avant la fin
library-status-updated = { $count } mises à jour
library-status-renamed = { $count } renommées
library-status-cleared-vectors = Vecteurs effacés : { $count }
library-status-cleared-tempos = Tempos mesurés effacés : { $count }
library-status-cleared-listens = Écoutes effacées : { $count }
library-error-open = Impossible d'ouvrir la base de données de la bibliothèque : { $reason }
library-locked-waiting = Un autre programme utilise la base de données de la bibliothèque. En attente de la fin...
library-locked-gave-up = Un autre programme a gardé la base de données de la bibliothèque occupée. Redémarrez rox une fois libérée.
library-error-set-aside = Impossible de mettre de côté la base de données de la bibliothèque : { $reason }
library-damaged-title = La base de données de la bibliothèque est illisible
library-damaged-body = rox ne peut pas lire la base de données de la bibliothèque. Mettre le fichier de côté, en le conservant, et reconstruire la bibliothèque à partir de vos dossiers de musique ? Les tags et les notes enregistrés dans vos fichiers reviennent. Les compteurs d'écoute, l'historique, les listes de lecture, les signets et les analyses gardés seulement dans la base de données, non.
library-damaged-yes = Mettre de côté et reconstruire
library-error-genre-merge = Impossible de fusionner « { $source } » dans « { $target } » : { $reason }
library-error-genre-unmerge = Impossible d'annuler la fusion dans « { $target } » : { $reason }
library-error-clear-vectors = Impossible d'effacer les vecteurs : { $reason }
library-error-clear-tempos = Impossible d'effacer les tempos mesurés : { $reason }
library-error-clear-listens = Impossible d'effacer l'historique d'écoute : { $reason }
library-error-link = Impossible de lier les pistes : { $reason }
library-error-unlink = Impossible de délier les pistes : { $reason }
library-error-apart = Impossible de mettre à jour les doublons : { $reason }
library-error-original = Impossible de changer l’enregistrement original : { $reason }
library-error-record-edit = Les tags ont été enregistrés, mais la bibliothèque n'a pas pu les prendre en compte : { $reason }
library-error-record-rename = Les fichiers ont été renommés, mais la bibliothèque n'a pas pu prendre en compte les nouveaux noms : { $reason }
library-error-rate = Impossible d'enregistrer la note dans la bibliothèque : { $reason }
library-error-load = Impossible de lire la bibliothèque : { $reason }
library-error-favourite = { $count ->
    [one] Impossible d'enregistrer le favori : { $reason }
   *[other] Impossible d'enregistrer les favoris : { $reason }
}
library-error-bookmark-save = Impossible d'enregistrer le signet : { $reason }
library-error-bookmark-remove = { $count ->
    [one] Impossible de supprimer le signet : { $reason }
   *[other] Impossible de supprimer les signets : { $reason }
}
library-error-playlist-create = Impossible de créer « { $name } » : { $reason }
library-error-playlist-rename = Impossible de renommer la playlist en « { $name } » : { $reason }
library-error-playlist-rules = Impossible d'enregistrer les règles de la playlist : { $reason }
library-error-playlist-delete = Impossible de supprimer la playlist : { $reason }
library-error-playlist-add = { $count ->
    [one] Impossible d'ajouter 1 morceau à « { $name } » : { $reason }
   *[other] Impossible d'ajouter { $count } morceaux à « { $name } » : { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] Impossible d'ajouter 1 morceau à la playlist : { $reason }
   *[other] Impossible d'ajouter { $count } morceaux à la playlist : { $reason }
}
library-error-playlist-place = Les morceaux ont été ajoutés à « { $name } », mais pas à l'endroit où ils ont été déposés : { $reason }
library-error-playlist-place-unnamed = Les morceaux ont été ajoutés, mais pas à l'endroit où ils ont été déposés : { $reason }
library-error-playlist-move = Impossible de déplacer les morceaux dans la playlist : { $reason }
library-error-playlist-remove = { $count ->
    [one] Impossible de retirer le morceau de la playlist : { $reason }
   *[other] Impossible de retirer { $count } morceaux de la playlist : { $reason }
}
library-error-playlist-import = Impossible d'importer « { $name } » : { $reason }
library-error-playlist-undo = Impossible d'annuler la modification de la playlist : { $reason }
library-error-playlist-redo = Impossible de rétablir la modification de la playlist : { $reason }
library-error-playlist-folder-create = Impossible de créer le dossier « { $name } » : { $reason }
library-error-playlist-folder-rename = Impossible de renommer le dossier en « { $name } » : { $reason }
library-error-playlist-folder-delete = Impossible de supprimer le dossier : { $reason }
library-error-playlist-folder-file = Impossible de déplacer vers le dossier : { $reason }
library-error-station-save = { $count ->
    [one] Impossible d'enregistrer la station : { $reason }
   *[other] Impossible d'enregistrer { $count } stations : { $reason }
}
library-error-station-remove = { $count ->
    [one] Impossible de supprimer la station : { $reason }
   *[other] Impossible de supprimer { $count } stations : { $reason }
}
library-reason-disk-full = le disque est plein
library-reason-read-only = impossible d'écrire dans le dossier de la bibliothèque
library-reason-damaged = le fichier de la bibliothèque est endommagé
library-reason-busy = la bibliothèque était occupée
library-error-repeated = { $line } ({ $count ->
    [one] { $count } fois
   *[other] { $count } fois
})
player-error-device-lost = sortie audio : périphérique perdu
player-error-output = sortie audio : { $reason }
player-error-output-stuck = La sortie audio n'a pas répondu en { $secs } s. Vérifie ton périphérique audio, puis relance la lecture.
sources-error-no-server = aucun serveur configuré
sources-error-sync-running = une synchronisation est déjà en cours
lastfm-auth-needs-key = saisis d'abord une clé d'API et un secret
plugin-radio-empty = la radio est revenue vide
job-nothing-to-measure = il ne reste rien à mesurer
job-nothing-decodable = rien de décodable
job-nothing-to-romanize = il ne reste rien à romaniser
discord-unknown-track = Piste inconnue
discord-unknown-artist = Artiste inconnu
discord-button-lastfm = Voir sur Last.fm
discord-button-youtube = Chercher sur YouTube
settings-library-acoustic-extractor-installed = L'intégré ne demande aucun téléchargement et décrit le timbre et le rythme. { $model } entend davantage, et c'est le modèle que propose la page Modèles ML. Changer redécrit la bibliothèque avec le nouveau
settings-library-acoustic-extractor-none = L'intégré ne demande aucun téléchargement et décrit le timbre et le rythme. Aucun modèle n'est installé, donc il n'y a encore rien vers quoi changer : télécharge { $model }, ou choisis ton propre fichier de poids, sur la page Modèles ML
settings-library-watch-over-limit = Désactivé : cette bibliothèque couvre { $dirs } dossiers et chacun demande une surveillance de fichiers Linux, plus que les { $limit } que l'app prend sur le budget partagé du système. Réanalyse à la main pour intégrer les changements
settings-storage-vectors-known = { $model }, { $dim } valeurs par piste. Effacer rend la place, et retrouver les descriptions demande une passe entière sur la bibliothèque
settings-storage-vectors-orphaned = { $dim } valeurs par piste, d'un modèle que rox n'écrit pas. Les effacer ne fait rien perdre.
settings-mlmodels-custom-description = { $path }. { $dim } valeurs par piste, stockées sous { $id }, pour que ses vecteurs ne se mêlent jamais à ceux du catalogue

## Custom button states

button-state-playback = Lecture
button-state-playback-playing = En lecture
button-state-playback-paused = En pause
button-state-repeat = Boucle
button-state-repeat-off = Désactivé
button-state-repeat-all = File
button-state-repeat-one = Piste
button-state-shuffle = Ordre aléatoire
button-state-shuffle-random = Au hasard
button-state-shuffle-similar = Proches
button-state-shuffle-albums = Albums
button-state-keep-groupings = Garder les regroupements ensemble
button-state-keep-groupings-off = Désactivé
button-state-keep-groupings-on = Activé
button-state-shuffling = Aléatoire
button-state-shuffling-on = Activé
button-state-shuffling-off = Désactivé
button-state-mute = Couper le son
button-state-mute-muted = Son coupé
button-state-mute-unmuted = Son actif
button-state-stop-after = Arrêter après la piste
button-state-stop-after-armed = Armé
button-state-stop-after-off = Désactivé
button-state-ab-repeat = Répéter A-B
button-state-ab-repeat-off = Aucun repère
button-state-ab-repeat-a-set = A posé
button-state-ab-repeat-looping = En boucle
button-state-continuation = Continuer la lecture
button-state-continuation-off = Désactivé
button-state-continuation-continue = En descendant la liste
button-state-continuation-weighted = Jamais écoutées d'abord
button-state-stop = Arrêt
button-state-stop-active = Quelque chose de chargé
button-state-stop-idle = Rien de chargé
button-state-crossfade = Fondu enchaîné
button-state-crossfade-off = Désactivé
button-state-crossfade-on = Activé
button-state-crossfade-albums = Fondu dans les albums
button-state-crossfade-albums-off = Désactivé
button-state-crossfade-albums-on = Activé
button-state-speed = Vitesse
button-state-speed-normal = Normale
button-state-speed-changed = Modifiée
button-state-speed-at = Vitesse choisie
button-state-speed-at-inactive = Désactivée
button-state-speed-at-active = Activée
button-state-keep-pitch = Conserver la hauteur
button-state-keep-pitch-off = Désactivé
button-state-keep-pitch-on = Activé
button-state-pitch = Hauteur
button-state-pitch-normal = Normale
button-state-pitch-changed = Décalée
button-state-sleep = Minuterie de sommeil
button-state-sleep-armed = Armé
button-state-sleep-off = Désactivé
button-state-eq = Égaliseur
button-state-eq-on = Activé
button-state-eq-off = Désactivé
button-state-exclusive-output = Sortie exclusive
button-state-exclusive-output-on = Activé
button-state-exclusive-output-off = Désactivé
button-state-replaygain = ReplayGain
button-state-replaygain-off = Désactivé
button-state-replaygain-track = Piste
button-state-replaygain-album = Album

button-state-theme = Thème
button-state-theme-dark = Sombre
button-state-theme-light = Clair
button-state-design-mode = Mode conception
button-state-design-mode-on = Activé
button-state-design-mode-off = Désactivé
button-state-resize-lock = Verrou du redimensionnement
button-state-resize-lock-locked = Verrouillé
button-state-resize-lock-unlocked = Déverrouillé
button-state-menubar = Barre de menus
button-state-menubar-shown = Affichée
button-state-menubar-hidden = Masquée
button-state-decorations = Décorations système
button-state-decorations-on = Activé
button-state-decorations-off = Désactivé
button-state-art-theming = Couleurs du morceau
button-state-art-theming-on = Activé
button-state-art-theming-off = Désactivé
button-state-quit-to-tray = Rester dans la zone de notification
button-state-quit-to-tray-on = Activé
button-state-quit-to-tray-off = Désactivé
button-state-double-size = Taille double
button-state-double-size-on = Activée
button-state-double-size-off = Désactivée
button-state-seams = Coutures des panneaux
button-state-seams-on = Activé
button-state-seams-off = Désactivé
button-state-readings = Lectures des noms
button-state-readings-on = Activé
button-state-readings-off = Désactivé
button-state-scrobbling = Scrobbling
button-state-scrobbling-on = Activé
button-state-scrobbling-off = Désactivé
button-state-discord = Présence Discord
button-state-discord-on = Activé
button-state-discord-off = Désactivé
button-state-broadcast = Diffusion Icecast
button-state-broadcast-on = Activé
button-state-broadcast-off = Désactivé
button-state-capture = Enregistrement des morceaux
button-state-capture-on = Activé
button-state-capture-off = Désactivé
button-state-favourite = Favori
button-state-favourite-on = Favori
button-state-favourite-half = Favori d'un seul côté
button-state-favourite-off = Pas en favori
button-state-favourite-none = Rien à marquer
button-state-mini = Disposition mini
button-state-mini-mini = Mini
button-state-mini-primary = Principale
button-state-layout = Disposition
button-state-layout-inactive = Non affichée
button-state-layout-active = Affichée
button-state-layout-missing = Manquante
button-state-view = Vue/onglet
button-state-view-inactive = Non affichée
button-state-view-active = Affichée
button-state-watch-folders = Surveiller les dossiers
button-state-watch-folders-on = Activé
button-state-watch-folders-off = Désactivé
button-state-post-shader = Shader de surcouche
button-state-post-shader-on = Activé
button-state-post-shader-off = Désactivé
button-state-backdrop-shader = Shader de fond
button-state-backdrop-shader-on = Activé
button-state-backdrop-shader-off = Désactivé
button-state-backdrop-all-windows = Fond dans toutes les fenêtres
button-state-backdrop-all-windows-on = Activé
button-state-backdrop-all-windows-off = Désactivé
button-state-milkdrop-backdrop = Fond Milkdrop
button-state-milkdrop-backdrop-on = Activé
button-state-milkdrop-backdrop-off = Désactivé
button-state-milkdrop-hard-cuts = Coupes franches Milkdrop
button-state-milkdrop-hard-cuts-on = Activé
button-state-milkdrop-hard-cuts-off = Désactivé
button-state-milkdrop-lock = Verrou du preset Milkdrop
button-state-milkdrop-lock-locked = Verrouillé
button-state-milkdrop-lock-unlocked = Déverrouillé

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Commandes perso
panel-title-custom-controls = Commandes perso
panel-controls-unconfigured = Pas encore configuré

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Boutons
button-editor-section-layout = Disposition
    .description = Les boutons de la bande, dans l'ordre. Chacun démarre dans le bac du dessous, et en redescendre un le retire de la bande sans le supprimer.
button-editor-add = Ajouter un bouton
button-editor-empty = Aucun bouton pour l'instant. Ajoutes-en un et choisis ce qu'il fait.
button-editor-unnamed = Aucune commande
button-editor-action = Commande
    .description = Ce que fait un clic sur ce bouton.
button-editor-action-none = Choisir une commande
button-editor-action-search = Chercher une commande
button-editor-action-empty = Aucun résultat
button-editor-layout = Disposition
    .description = La disposition vers laquelle bascule un clic. Un clic pendant qu'elle s'affiche ramène à la disposition principale.
button-editor-layout-none = Choisir une disposition
button-layout-leave = Quitter { $name }
button-layout-missing = Cet espace de travail n'a pas de disposition nommée { $name }
button-layout-unset = Aucune disposition choisie
controls-show-as = Afficher en
    .description = Une rangée d'icônes, ou une liste avec un nom et un état sur chaque ligne
controls-show-as-list = Liste
controls-show-as-row = Rangée
controls-slider-speed = Curseur de vitesse
controls-slider-pitch = Curseur de hauteur
controls-slider-volume = Curseur de volume
button-editor-view = Vue/onglet
    .description = Ce qu'affiche un clic. Une vue de la Navigation portant ce nom passe d'abord, puis un panneau dans un onglet, un tiroir, une bulle ou une diapositive.
button-editor-view-none = Choisir une vue ou un onglet
button-editor-jump-view-description = La vue ou l'onglet à afficher avant le saut, pour que la piste en cours y apparaisse. Sans choix, toutes les listes de la fenêtre sautent et rien d'autre ne change.
button-editor-jump-view-none = Garder la vue actuelle
button-view-missing = Rien dans cette fenêtre ne s'appelle { $name }
button-editor-speed = Vitesse
    .description = La vitesse de lecture après un clic.
button-editor-speed-none = Choisir une vitesse
button-editor-plugin-action = Action de plugin
    .description = L'action de plugin qu'un clic lance. Une action de piste s'applique à la piste en cours
button-editor-plugin-action-none = Choisir une action
plugin-button-label = { $plugin } : { $action }
plugin-button-missing = Aucun plugin en marche ne propose { $name }
plugin-button-needs-track = { $action } demande qu'une piste du plugin soit en cours
button-editor-state = Suit
    .description = L'état du lecteur que suivent l'icône, la couleur et l'infobulle de ce bouton.
button-editor-state-none = Rien
button-editor-case-always = Toujours
button-editor-preview = Aperçu
button-editor-icon = Icône
button-editor-color = Couleur
button-editor-tip = Infobulle
button-editor-tip-placeholder = Ce qui s'affiche au survol

## Dock chrome
dock-empty-tab = Onglet vide
dock-unnamed = Sans nom
dock-tiles = Tuiles
dock-zoom-in = Agrandir
dock-zoom-out = Réduire
dock-collapse = Replier
dock-expand = Déplier

## Shader picker notes
shader-note-empty = Choisis un exemple pour commencer, ou pointe rox vers un fichier .wgsl avec une étape fragment définissant fs_user(uv)
shader-note-missing = { $name } n'est plus dans les shaders de cet espace de travail, donc rien ne se dessine. Choisis autre chose ici et ce panneau aura sa propre source.
shader-note-shared = Partagé dans cet espace de travail. Le modifier met à jour toutes les surfaces qui l'utilisent.
shader-note-file = { $path }. Tes enregistrements se rechargent pendant que le shader dessine, et la source est stockée dans les dispositions et les lots, donc elle marche encore sur une machine qui n'a jamais eu le fichier.
shader-note-custom = Cette source est stockée dans sa disposition ou son lot, sans fichier derrière elle. Modifier comme fichier la réécrit et reprend tes enregistrements.

## Panel pages and shared sides
panel-page-layout = Disposition
panel-page-view = Vue
panel-page-content = Contenu
panel-page-source = Source
panel-page-bindings = Liaisons
panel-page-emitters = Émetteurs
panel-page-forces = Forces
panel-page-scene = Scène
side-left = Gauche
side-right = Droite
genre-face-mosaic = Mosaïque
genre-face-tinted = Teinté
genre-face-gradient = Dégradé
genre-face-color = Couleur

## Library panel
panel-title-library = Bibliothèque
library-play = Lire
library-play-album = Lire l'album
library-play-group = Lire le groupe
library-play-tracks = Lire { $count } pistes
library-play-similar = Lire des pistes proches
library-filter-by-album = Filtrer par album
library-filter-by-artist = Filtrer par artiste
library-jump-to-playing = Aller à la piste en cours
library-menu-display = Affichage
library-collapse-all = Tout replier
library-expand-all = Tout déplier
library-disc = Disque { $number }
album-page-missing = Absent de la bibliothèque
album-page-no-album = Sans album
album-page-shuffle = Aléatoire
genre-page-years-all = Afficher toutes les années
genre-page-years = { $from } à { $to }
genre-page-through-years = Lire au fil des années
genre-page-undated = { $count ->
    [one] { $count } piste n'a pas d'année
   *[other] { $count } pistes n'ont pas d'année
}
genre-page-more = Afficher plus
genre-page-fewer = Afficher moins
genre-page-related = Genres proches
genre-page-empty = Aucune piste de la bibliothèque n'a ce genre.
genre-page-queue-some = Ajouter { $count } sur { $total } à la file
library-empty-title = Ouvrir un dossier de musique
library-empty-note = Il sera analysé dans la bibliothèque (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = Aucune musique dans les dossiers de la bibliothèque. Cliquez pour en ajouter un autre
library-unopened-title = Impossible d'ouvrir la bibliothèque
library-unopened-reason = Raison : { $reason }
library-unopened-note = Redémarrez rox pour réessayer. L'erreur figure aussi dans le journal
library-selection-empty = Aucune sélection
library-selection-empty-note = Choisissez un album, un artiste ou un genre pour en lister les morceaux ici
library-wait-loading = Chargement de la bibliothèque
library-wait-listing = Recherche des fichiers musicaux
library-wait-reading = { $done } fichiers lus sur { $total }
library-wait-stopping = Arrêt de l'analyse
library-headers = En-têtes
    .description = Des en-têtes au-dessus de chaque groupe de pistes ; un tri déplace des groupes entiers
library-group-by = Grouper par
    .description = Ce par quoi les en-têtes regroupent les pistes
library-header-row = Ligne d'en-tête
    .description = Ce qu'affichent les en-têtes d'une ligne, de gauche à droite ; un espace ou un séparateur partage les côtés
library-header-lines = Lignes d'en-tête
    .description = Les lignes du bloc, de haut en bas ; une ligne vide disparaît
library-follow-description = Défiler jusqu'à la piste en cours à chaque changement de morceau
library-select-description = Sélectionner la piste en cours et défiler jusqu'à elle à chaque changement de morceau. Juste après que tu as fait défiler la liste, elle est seulement sélectionnée
library-resume-description = Revenir à la ligne en cours quand tu arrêtes de parcourir
library-smooth-description = Glisser jusqu'à la ligne au lieu de sauter
library-columns = Colonnes
    .description = Quelles colonnes s'affichent ; fais glisser les en-têtes dans le panneau pour les réordonner et les dimensionner
column-group-basics = Essentiels
column-group-sort-names = Noms de tri
column-group-release = Sortie
column-group-classical = Classique
column-group-credits = Crédits
column-group-file = Fichier
column-group-stats = Statistiques
column-group-online = En ligne
column-group-custom = Tags personnalisés
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = En-têtes de colonnes
    .description = La ligne d'en-tête triable au-dessus de la liste ; masquée, les colonnes gardent leur ordre et leur largeur
library-column-rename = Renommer...
library-column-rename-reset = Réinitialiser le nom
library-column-rename-name = En-tête
library-column-rename-note = Affiché à la place de l'en-tête intégré ; vide le rétablit, et une simple espace laisse l'en-tête vierge
library-column-rename-window-title = rox - Renommer { $column }
library-column-fill = Remplir la largeur
library-sort-on-click = Trier au clic
    .description = Trie en cliquant n'importe où dans l'en-tête plutôt que sur son icône ; réordonner une colonne demande alors Alt et un glisser
library-group-search-results = Grouper les résultats de recherche
    .description = Conserve les en-têtes de groupe actuels pendant la recherche ; désactivez cette option pour afficher les pistes correspondantes dans une liste plate
library-compact-plays = Écoutes compactes
    .description = La colonne des écoutes en petit compteur avec un tiret à côté
source-icon = Icône de la source
    .description = Afficher après le titre l'icône du plugin ou du serveur d'où vient le morceau. Les fichiers locaux n'en ont pas
library-line-height = Hauteur de ligne d'en-tête
    .description = Une ligne d'en-tête ; le bloc et sa pochette grandissent avec elle, indépendamment des lignes de pistes
library-text-size = Taille du texte
    .description = Le texte des lignes d'en-tête, indépendant de la hauteur de ligne, pour que la pochette grandisse seule
library-flush-background = Fond aligné
    .description = Poser les en-têtes sur le fond de la liste plutôt que sur la teinte relevée ; les couleurs du morceau les déplacent ensemble
library-gap-above = Espace au-dessus
    .description = Retranché du haut du bloc ; la liste transparaît, et les lignes se resserrent
library-gap-below = Espace en dessous
    .description = La même chose sous le bloc, avant ses pistes
library-section-rows = Lignes
library-row-height = Hauteur de ligne
    .description = Les lignes de pistes ; le texte suit, et les deux se mettent à l'échelle avec la police de l'application
library-row-spacing = Espacement des lignes
    .description = Hauteur supplémentaire par ligne ; de l'air sans grossir le texte
library-stripes = Surlignage alterné
    .description = Teinter une ligne de piste sur deux pour qu'une longue liste se lise d'un coup d'œil
library-row-borders = Bordures de ligne
    .description = Le filet sous chaque ligne de piste
library-art-description = La tuile des en-têtes étendus : la pochette, le portrait de l'artiste, ou l'image du genre. Elle est aussi haute que l'en-tête, donc les lignes d'en-tête de la page Disposition et la hauteur de ligne d'en-tête règlent sa taille
library-art-rounding = Arrondi de la pochette
    .description = Arrondir les coins de la pochette
library-art-position = Position de la pochette
    .description = De quel côté du bloc se place la tuile des en-têtes étendus
library-art-margin = Marge de la pochette
    .description = Rentrer la tuile, aussi haute que les lignes d'en-tête, que règle la hauteur de ligne
library-circular-portraits = Portraits ronds
    .description = Groupé par artiste, arrondir les tuiles au cercle complet du mur plutôt qu'au réglage d'arrondi
library-genre-face = Image du genre
    .description = Groupé par genre, ce qu'affiche la tuile : les pochettes, les pochettes teintées de la couleur du genre, ou une carte unie sous sa géométrie
library-preset-compact = Compact
library-preset-showcase = Vitrine
library-preset-dj = DJ
library-preset-tagging = Étiquetage
library-preset-audiophile = Audiophile

## Stations panel

stations-title = Stations
stations-play = Lire
stations-play-count = Lire { $count } stations
stations-remove = Supprimer
stations-remove-count = Supprimer { $count } stations
stations-remove-title = { $count ->
    [one] Supprimer 1 station ?
   *[other] Supprimer { $count } stations ?
}
stations-remove-body = { $count ->
    [one] La station quitte la bibliothèque jusqu'à ce que son URL soit ajoutée de nouveau.
   *[other] Les stations quittent la bibliothèque jusqu'à ce que leurs URL soient ajoutées de nouveau.
}
stations-find = Trouver des stations...
stations-manage = Gérer les stations...
stations-import = Importer des stations...
stations-import-empty = Ce fichier ne contient aucune URL de flux
stations-not-a-stream = Les stations se lisent en http ou https ; ce n'est pas une URL de flux
stations-checking = Vérification du flux
stations-is-hls = C'est une liste de segments HLS ; rox lit un flux continu
stations-is-a-playlist = C'est une liste de stations ; ouvrez-la avec Importer des stations
stations-not-audio = Cette URL répond en { $kind }, pas en audio
stations-added-unchecked = Ajoutée sans vérification : le flux n'a pas répondu ({ $reason })
stations-empty-title = Aucune station pour l'instant
stations-empty = Cherchez-en une dans l'annuaire, ou tenez votre liste dans les réglages.
stations-on-air = À l'antenne
stations-clocks = Temps sur ce morceau et sur cette station
stations-homepage = Ouvrir le site
stations-copy-url = Copier l'URL du flux
stations-copy-url-count = Copier { $count } URL de flux

## Station directory

directory-window-title = Annuaire des stations
directory-placeholder = Trouver des stations sur radio-browser.info
directory-search = Chercher dans l'annuaire
directory-add = Ajouter
directory-add-play = Ajouter et lire
directory-added = Déjà dans vos stations
directory-searching = Recherche sur radio-browser.info
directory-none = Rien sur radio-browser.info ne correspond à "{ $text }"
directory-failed = radio-browser.info n'a pas répondu : { $reason }
directory-bitrate = { $kbps } kbit/s

## Album grid panel
panel-title-album-grid = Grille d'albums
grid-menu-scroll = Défilement
order-key-artist = Artiste
order-key-album = Album
order-key-track-number = Numéro de piste
order-key-release-date = Date de sortie
order-key-added = Date d'ajout
order-key-last-played = Dernière écoute
order-key-modified = Date de modification
order-key-intake = Date d'arrivée
order-key-plays = Écoutes
order-key-rating = Note
order-key-length = Durée
order-key-tracks = Pistes
order-key-albums = Albums
order-key-file-name = Nom de fichier
order-then = { $first }, puis { $second }
order-section = Tri
order-sort-by = Trier par
    .description = L'ordre dans lequel ce panneau affiche ses éléments ; sous des en-têtes, l'ordre des groupes
order-sort-groups-by = Trier les groupes par
order-sort-tracks-by = Trier les pistes par
order-first-in-list = En tête de liste
order-settings = Réglages du tri
order-reset = Réinitialiser le tri
order-turn-tip = Inverser l'ordre
order-pick-tip = Choisir un tri
order-saved = Tris enregistrés
order-as-listed = Tel que listé
order-fields = Champs
order-apply-note = Appliquer à tous, dans Réglages > Bibliothèque, écrit un tri dans chaque panneau qui liste la même chose que celui-ci, celui-ci compris. L'écriture se fait une fois, et le tri de chaque panneau reste le sien.
order-kind-tracks = Pistes
order-kind-albums = Albums
order-kind-artists = Artistes
order-kind-genres = Genres
order-kind-years = Années
order-kind-original-years = Années d'origine
order-kind-composers = Compositeurs
order-kind-release-type = Types de sortie
order-kind-label = Labels
order-kind-media = Supports
order-kind-release-country = Pays de sortie
order-kind-work = Œuvres
order-kind-grouping = Regroupements
order-kind-conductor = Chefs d'orchestre
order-kind-lyricist = Paroliers
order-kind-arranger = Arrangeurs
order-kind-remixer = Remixeurs
order-saved-intro = Un tri enregistré ici est proposé dans toutes les listes de tri de son type. Le panneau qui le prend en garde sa propre copie : modifier ou supprimer un tri enregistré ne change aucun panneau. Un tri à la main est lu ici par chaque panneau trié selon lui, donc une modification se voit dans tous.
order-saved-none = Aucun tri enregistré
order-new = Nouveau tri
order-editing = Modification de { $name }
order-start-from = Partir de
order-unused = Non utilisés
order-ascending = Croissant
order-descending = Décroissant
order-name = Nom
order-apply-all = Appliquer à tous
order-apply-title = Appliquer « { $order } » à tous ?
order-apply-body = Le tri est écrit dans chaque panneau qui a ce type de liste, y compris dans les dispositions enregistrées. Un panneau Bibliothèque garde un tri pour chaque type de liste qu'il peut afficher, donc chacun le reçoit. Les tris qu'avaient ces panneaux pour ce type ne sont pas conservés.
order-apply-kind = Liste : { $kind }
order-apply-open = Panneaux à l'écran : { $count }
order-apply-stored = Panneaux dans les dispositions non ouvertes : { $count }
order-apply-none = Aucun panneau à l'écran ni dans une disposition n'a de liste de ce type
order-delete-body = Ceci supprime le tri enregistré et laisse chaque panneau tel quel.
order-delete-by-hand-body = Ceci supprime le tri et les noms qu'il contient. Chaque panneau trié selon lui revient au tri par nom.
order-by-hand = À la main
order-by-fields = Par champs
order-by-hand-names = { $count ->
    [one] { $count } nom
   *[other] { $count } noms
}
order-by-hand-intro = Trie un panneau Artistes selon ce tri, puis fais glisser un artiste sur un autre pour le mettre à cette place. Les artistes sans place suivent par ordre de nom.
order-by-hand-hint = Fais glisser un artiste sur un autre pour le mettre à cette place
order-by-hand-missing = Absent de la bibliothèque
order-by-hand-take-out = Retirer de « { $order } »
order-button = Bouton de tri
    .description = Afficher le bouton de tri dans l'en-tête du panneau ; le tri s'applique dans les deux cas
grid-letter-rail = Rail de saut
    .description = Initiales, années ou étoiles au bord du mur, selon le tri, un clic saute au début du repère
grid-vertical-scroll = Défilement vertical
grid-horizontal-scroll = Défilement horizontal
grid-jump-to-playing = Aller à l'album en cours
grid-library-empty = La bibliothèque est vide
grid-play-albums = Lire { $count } albums
grid-vertical-layout = Disposition verticale
    .description = Faire défiler le mur de haut en bas, les lignes remplissant la largeur ; désactivé, il défile de gauche à droite, les colonnes remplissant la hauteur
grid-follow-description = Défiler jusqu'à l'album en cours à chaque changement de morceau
grid-select-description = Sélectionner l'album en cours et défiler jusqu'à lui à chaque changement de morceau, pour qu'une liste qui suit la sélection l'affiche. Juste après que tu as fait défiler la grille, il est seulement sélectionné
grid-resume-description = Revenir à l'album en cours quand tu arrêtes de parcourir
grid-smooth-description = Glisser jusqu'à l'album au lieu de sauter
grid-section-dimming = Assombrissement
grid-section-tiles = Tuiles
grid-dim-while-playing = Assombrir pendant la lecture
    .description = Estomper toutes les pochettes sauf celle de l'album en cours ; le survol rallume une tuile
grid-dim-amount = Intensité
    .description = À quel point les autres pochettes s'estompent ; 100 % les masque
grid-desaturate = Désaturer pendant la lecture
    .description = Passer en gris toutes les pochettes sauf celle de l'album en cours ; le survol rend sa couleur à une tuile
grid-animated = Lit la pochette animée de l'album sous le pointeur, ou de l'album sélectionné, depuis le dossier de l'album, comme cover.gif, cover.webp ou cover.mp4
grid-always = Toujours
    .description = Garder les pochettes en retrait même quand rien ne joue ; seule la tuile survolée s'affiche pleinement
grid-show-titles = Afficher les titres
    .description = Afficher l'album et l'artiste sous chaque pochette, au lieu du seul survol
grid-source-icon-description = Afficher après le titre l'icône du plugin ou du serveur d'où vient l'album. Les albums locaux et ceux de plusieurs sources n'en ont pas
grid-title-alignment = Alignement des titres
    .description = Aligner les légendes sous leurs pochettes
grid-tile-size = Taille des tuiles
    .description = Le plus grand côté des tuiles de pochette ; les colonnes se partagent la largeur du panneau à égalité
grid-gap = Écart
    .description = Espace entre les pochettes ; zéro les colle bord à bord
grid-art-rounding-description = Arrondir les coins de chaque pochette ; 100 % donne un cercle
grid-preset-spotlight = Projecteur
grid-preset-compact = Compact
grid-preset-browse = Parcourir
grid-preset-shelf = Étagère
grid-preset-new-arrivals = Nouveautés

## Settings: sidebar pages
settings-window-title = rox - Réglages
settings-page-appearance = Apparence
settings-page-application = Application
settings-page-audio = Audio
settings-page-integrations = Intégrations
settings-page-keymap = Raccourcis
settings-page-layout = Disposition
settings-page-library = Bibliothèque
settings-page-mcp = MCP
settings-page-playback = Lecture
settings-page-plugins = Plugins
settings-page-providers = Fournisseurs
settings-page-radio = Radio
settings-page-renderers = Moteurs de rendu
settings-page-shader = Shader
settings-page-storage = Stockage
settings-page-workspace = Espace de travail

## Settings: appearance
settings-appearance-backdrop-all-windows = Toutes les fenêtres
    .description = Appliquer le fond aux fenêtres enfants aussi : réglages, éditeurs, dialogues, panneaux détachés. Désactivé, le fond et la transparence s'en tiennent aux fenêtres de l'espace de travail
settings-appearance-backdrop-strength = Intensité du fond
    .description = À quel point le fond de pochette se voit derrière elles
settings-appearance-milkdrop-beat-sensitivity = Sensibilité au rythme
    .description = À quel point projectM compte quelque chose comme un temps. Un mixage discret en demande plus qu'un mixage fort
settings-appearance-milkdrop-color = Couleurs
    .description = Preset garde les couleurs du fichier. Palette les repeint avec l'accent et la surbrillance du thème, et avec les couleurs de la pochette sous le thème par morceau. Pochette les repeint avec les couleurs de la pochette en cours, thème par morceau ou non
settings-appearance-milkdrop-duration = Durée du preset
    .description = Combien de temps un preset reste avant que le suivant arrive
settings-appearance-milkdrop-enabled = Fond Milkdrop
    .description = Faire tourner une visualisation Milkdrop derrière toute l'app pendant la lecture
settings-appearance-milkdrop-error-title = Le fond Milkdrop n'a pas pu démarrer
settings-appearance-milkdrop-fade-duration = Durée du fondu
    .description = Durée du fondu, en sortie à la pause ou à l'arrêt et en entrée à la lecture
settings-appearance-milkdrop-flip-horizontal = Retourner horizontalement
    .description = Reflète le visuel de gauche à droite
settings-appearance-milkdrop-flip-vertical = Retourner verticalement
    .description = Reflète le visuel de haut en bas
settings-appearance-milkdrop-fps = Images par seconde maximales
    .description = Ce que vise le thread de rendu. 30 divise par deux le coût de relecture de chaque image, et un arrière-plan flouté en demande rarement plus
settings-appearance-milkdrop-ground = Fond
    .description = Thème pose le visuel sur le fond du thème et l'imprime comme de l'encre sur le thème clair. Sombre garde le fond sombre du préréglage, quel que soit le thème
settings-appearance-milkdrop-hard-cuts = Coupes franches
    .description = Laisser un temps assez fort couper directement vers le préréglage suivant
settings-appearance-milkdrop-idle = Au repos
    .description = Ce que fait le visuel quand la lecture est en pause ou arrêtée. Figer garde la dernière image derrière l'application. Fondu la fait disparaître vers le fond de pochette et la ramène à la lecture
settings-appearance-milkdrop-locked = Verrouiller le preset
    .description = Rester sur le preset actuel, d'une piste à l'autre et après redémarrage
settings-appearance-milkdrop-preset = Preset
    .description = Quel preset le fond affiche. Marche sans lecture et revient après un redémarrage
settings-appearance-milkdrop-rotation = Rotation
    .description = Les presets que Suivant, Précédent et le changement minuté parcourent
settings-appearance-milkdrop-scale = Échelle de rendu
    .description = À quelle fraction de la résolution de la fenêtre la visualisation est rendue. Moins coûte moins ; un fond aussi doux en demande rarement plus
settings-appearance-milkdrop-strength = Intensité
    .description = Jusqu'où la visualisation porte par-dessus la pochette floutée
settings-appearance-renderer-all-windows = Toutes les fenêtres
    .description = Le dessiner aussi derrière les panneaux détachés, les réglages et les dialogues. Chaque fenêtre lance sa propre copie du moteur de rendu, et chaque copie coûte autant que la première
settings-appearance-renderer-enabled = Fond de moteur de rendu
    .description = Faire dessiner un moteur de rendu derrière toute l'app. Tant qu'il est visible, la fenêtre redessine chaque image, comme pour le fond Milkdrop
settings-appearance-renderer-renderer = Moteur de rendu
    .description = Le programme qui dessine le fond
settings-appearance-renderer-strength = Intensité
    .description = À quel point l'image du moteur de rendu recouvre le fond de la pochette
settings-appearance-border = Bordure
    .description = Une ligne autour du bord de chaque panneau, dans la couleur du rôle Bordure ; un côté à zéro n'en dessine aucune
settings-appearance-chrome-side = Côté des boutons de fenêtre
    .description = À quel bout de la barre de titre propre à rox les boutons se placent ; dessinée là où le compositeur ne décore pas la fenêtre, et sur les fenêtres secondaires sans cadre
settings-appearance-chrome-side-left = Gauche
settings-appearance-chrome-side-right = Droite
settings-appearance-chrome-style = Style des boutons de fenêtre
    .description = Comment les boutons de la barre de titre propre à rox sont dessinés ; dessinée là où le compositeur ne décore pas la fenêtre, et sur les fenêtres secondaires sans cadre
settings-appearance-cjk-fonts-note = Le texte japonais, chinois ou coréen de ta bibliothèque essaie toutes les polices installées une par une. Le défilement ralentit et le texte s'affiche dans une police de remplacement. Installe les polices Noto Sans CJK statiques : noto-fonts-cjk-sans-static sous NixOS, google-noto-sans-cjk-fonts sous Fedora, noto-fonts-cjk sous Arch, fonts-noto-cjk sous Debian.
settings-appearance-cjk-fonts-title = Aucune police CJK de graisse normale
settings-appearance-colors-locked-note = Les couleurs du morceau sont actives, donc la piste en cours pilote ces couleurs et l'export les enregistre. Désactive-les ci-dessus pour les modifier
settings-appearance-design-mode = Mode conception
    .description = Ajouter, déplacer et retirer des panneaux dans la fenêtre. Désactivé verrouille la disposition ; la page Disposition la modifie toujours
    .keywords = modifier disposition reorganiser verrouiller
settings-appearance-font = Police
    .description = La typographie de toute l'application ; les panneaux peuvent la remplacer dans leurs propres réglages
settings-appearance-display-font = Police d'affichage
    .description = La typographie des grands titres et des chiffres, comme dans les Chronologies
    .keywords = police typographie caractere
settings-appearance-font-size = Taille de police
    .description = La taille de texte de base dont dépend le texte de chaque panneau ; les contrôles et les icônes gardent la leur
settings-appearance-hide-menubar = Masquer la barre de menus
    .description = Cacher la barre de menus et l'afficher sur le dock tant qu'Alt est enfoncée. Appuie deux fois sur Alt pour la garder affichée
settings-appearance-library-totals = Totaux de la bibliothèque
    .description = Ce que la barre de menus affiche sur la bibliothèque. Un clic droit sur le nombre permet de le changer
settings-appearance-inverse-from-dark = Inverser depuis le thème sombre
settings-appearance-inverse-from-light = Inverser depuis le thème clair
settings-appearance-keep-theme = Garder le thème
    .description = Conserver le thème actif même quand la luminosité d'une pochette le ferait basculer ; les couleurs du morceau teintent toujours
settings-appearance-margin = Marge
    .description = Rentrer chaque panneau depuis sa cellule ; un panneau peut le remplacer dans ses propres réglages
settings-appearance-os-decorations = Décorations système
    .description = La barre de titre et les bordures du système sur les fenêtres principales ; désactivé, on s'appuie sur les contrôles de fenêtre et les panneaux à poignée de déplacement
settings-appearance-window-background = Arrière-plan de la fenêtre
    .description = Ce qui se trouve derrière le fond et les surfaces : la couleur du thème, le bureau ou le bureau flouté. L'opacité de surface et l'intensité du fond décident de ce qui en paraît. Dépoli ressemble à Transparent là où le système ne sait pas flouter
settings-appearance-window-background-clear = Transparent
settings-appearance-window-background-frosted = Dépoli
settings-appearance-window-background-solid = Opaque
settings-appearance-window-rounding = Arrondi des fenêtres
    .description = Arrondir les coins de toutes les fenêtres dont rox dessine le cadre ; un coin contre le bord de l'écran reste droit
settings-appearance-toast-place = Position des messages
    .description = Où les messages de rox s'affichent dans une fenêtre
settings-appearance-bare-child-windows = Fenêtres secondaires sans cadre
    .description = Avec les décorations système désactivées, les réglages, les éditeurs et les panneaux détachés perdent aussi le cadre système et dessinent la barre de titre propre à rox ; la bordure de redimensionnement s'applique à elles aussi
settings-appearance-child-titlebar = Barre de titre des fenêtres secondaires
    .description = La barre de titre que rox dessine sur les fenêtres secondaires sans cadre ; désactivée, elles n'ont plus rien autour, et le raccourci Fermer la fenêtre les ferme
settings-appearance-padding = Remplissage
    .description = Espace à l'intérieur du bord de chaque panneau, gardé dans son propre fond
settings-appearance-palette-export = Exporter
settings-appearance-palette-import = Importer
settings-appearance-panel-seams = Coutures des panneaux
    .description = Le filet entre les tuiles de panneau ; désactivé, les poignées de redimensionnement restent invisibles mais toujours glissables
settings-appearance-resize-border = Bordure de redimensionnement
    .description = Redimensionner les fenêtres principales en glissant leurs bords ; ne s'applique qu'avec les décorations système désactivées, et le désactiver laisse l'accrochage et Win+flèche comme moyen de redimensionner
settings-appearance-rounding = Arrondi
    .description = Arrondir les coins de chaque panneau vers le fond
settings-group-album-art = Pochette
settings-group-edges = Bordures et espacement
settings-group-sliders = Curseurs
settings-group-presets = Préréglages
settings-group-beat = Réaction au rythme
settings-group-performance = Performances
settings-group-look = Apparence
settings-group-device = Périphérique
settings-group-format = Format
settings-group-updates = Mises à jour
settings-appearance-section-colors = Couleurs
settings-appearance-section-frame = Cadre
settings-appearance-section-interface = Interface
settings-appearance-section-window = Fenêtre
settings-appearance-section-milkdrop = Fond Milkdrop
settings-appearance-section-renderer = Fond de moteur de rendu
settings-appearance-section-theming = Thématisation
settings-appearance-section-transparency = Transparence
settings-appearance-section-typography = Typographie
settings-appearance-slider-knob = Bouton du curseur
    .description = La poignée de chaque curseur ; désactivée, seule la piste remplie indique la valeur
settings-appearance-slider-rounding = Arrondi des curseurs
    .description = Arrondir les coins de la piste et du bouton de chaque curseur ; 0 les rend carrés
settings-appearance-song-theming = Couleurs du morceau
    .description = Teinter la palette et habiller les fenêtres avec la pochette de la piste en cours
settings-appearance-song-tint = Teinte du morceau
    .description = Jusqu'où va la couleur de la pochette quand Couleurs du morceau est activé : toute la palette, ou une légère teinte sur les surfaces et les bordures avec l'accent à la couleur de la pochette, qui laisse le texte tel que le thème le définit
settings-appearance-song-tint-palette = Toute la palette
settings-appearance-song-tint-surfaces = Surfaces et accent
settings-appearance-surface-opacity = Opacité de surface
    .description = À quel point les surfaces de l'application paraissent opaques sur le fond. Les fenêtres secondaires comme les Réglages gardent au moins 75 %, tout comme la barre de menus masquée quand elle s'affiche
settings-appearance-theme = Thème
    .description = La palette que l'application affiche et celle que vise l'éditeur de couleurs ci-dessous ; Système suit la préférence claire ou sombre du système
settings-appearance-theme-dark = Sombre
settings-appearance-theme-light = Clair
settings-appearance-theme-system = Système
settings-appearance-ui-scale = Échelle de l'interface
    .description = La taille de tout ce que dessinent les fenêtres principales, texte et menus compris. Espace de travail prend la taille que celui-ci demande ; les réglages, les éditeurs et les autres fenêtres restent à 100 %
settings-appearance-ui-scale-workspace = Espace de travail
settings-appearance-default-ui-scale = Échelle de l'interface de l'espace de travail
    .description = La taille que demande cet espace de travail. Elle est enregistrée et exportée avec lui, et s'applique tant que Échelle de l'interface est sur Espace de travail
settings-appearance-workspace-icons = Icônes de l'espace de travail
    .description = Dessiner les icônes qu'un espace de travail apporte à la place des icônes intégrées ; désactivé garde partout les icônes intégrées

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Base
palette-group-surfaces = Surfaces
palette-group-tints = Teintes
palette-group-ink = Premier plan
palette-role-accent = Accent
palette-role-accent-hover = Accent au survol
palette-role-highlight = Surbrillance
palette-role-border = Bordure
palette-role-border-light = Bordure claire
palette-role-text-bright = Texte vif
palette-role-text-on-accent = Texte sur accent
palette-role-bg-root = Fond
palette-role-bg-panel = Panneau
palette-role-bg-elevated = Relevé
palette-role-bg-header = En-tête
palette-role-bg-menubar = Barre de menus
palette-role-bg-menu = Menu
palette-role-bg-control = Contrôle
palette-role-bg-menu-hover = Menu au survol
palette-role-bg-control-active = Contrôle actif
palette-role-bg-control-hover = Contrôle au survol
palette-role-bg-input = Champ de saisie
palette-role-bg-toolbar = Barre d'outils
palette-role-text = Texte
palette-role-text-secondary = Secondaire
palette-role-text-dim = Estompé
palette-role-text-muted = Atténué
palette-role-text-faint = Pâle
palette-role-gridline = Ligne de repère

## Settings: application
settings-application-refresh-shipped-workspaces = Mettre à jour les espaces de travail fournis
    .description = Quand rox est mis à jour, un look issu d'un de ses espaces de travail prend la nouvelle version de ce que vous n'avez pas changé : dispositions, couleurs, réglages, shaders et fichiers. Ce que vous avez changé reste, et la taille des fenêtres ne bouge jamais
settings-application-check-updates = Rechercher les mises à jour
    .description = Chercher une version plus récente de rox et de ce qui a été installé depuis les modules complémentaires une fois par jour au démarrage ; la fenêtre À propos vérifie tout de suite dans les deux cas
settings-application-prerelease-updates = Inclure les versions candidates
    .description = Proposer aussi les versions candidates, les avant-premières publiées avant une version pour la tester ; une build candidate voit la suivante dans tous les cas
settings-application-download-updates = Télécharger les mises à jour
    .description = Quand une vérification trouve une version plus récente, la télécharger et la préparer en arrière-plan ; le prochain démarrage la lance
settings-application-enable-ai = Activer les fonctions IA
    .description = Laisser les outils d'IA parler à rox : ajoute la prise en charge MCP et les téléchargements de modèles ML, avec leurs pages dans la barre latérale.
settings-application-enable-ctl = Activer rox ctl
    .description = Répondre à rox ctl, l'outil de développement qui pilote un rox lancé depuis un terminal. Il vérifie ce réglage à chaque commande, donc tant qu'il est désactivé chaque commande est refusée avec la raison
settings-application-lock-panel-resize = Verrouiller le redimensionnement des panneaux
    .description = Les séparations de panneaux ne se redimensionnent qu'avec le mode conception actif, pour qu'un glissement près d'une couture ne déplace pas une disposition finie
settings-application-menu-entry = Entrée dans le menu des applications
    .description = Une entrée de lanceur et les associations de fichiers pour cette AppImage, toujours pointées vers l'emplacement actuel du fichier
settings-application-portable-copying = Copie des données
settings-application-portable-mode = Mode portable
    .description = Garder les réglages, la bibliothèque et les caches dans un dossier rox-data à côté de l'exécutable, pour que le lecteur voyage avec ses données. Le désactiver revient au dossier système et laisse rox-data en place
settings-application-portable-not-writable = Le dossier de l'application n'est pas accessible en écriture
settings-application-portable-restart-note = S'applique au prochain lancement ; cette session reste sur son dossier actuel
settings-application-remain-in-tray = Rester dans la zone de notification
    .description = Garder la musique en lecture quand la dernière fenêtre se ferme, avec l'icône de la zone de notification (le dock sur macOS) comme moyen de revenir
settings-application-remain-in-tray-unavailable = Ce bureau n'affiche pas d'icônes dans la zone de notification pour l'instant, donc fermer la dernière fenêtre quittera rox
settings-application-mini-on-top = Mini-lecteur au premier plan
    .description = Garder la fenêtre au-dessus des autres quand elle est sur la disposition mini. C'est le même épinglage que le bouton des contrôles de fenêtre y règle
settings-application-track-notifications = Notifications de piste
    .description = Afficher une notification avec le titre, l'artiste et la pochette quand une nouvelle piste commence. Rien ne s'affiche tant qu'une fenêtre de rox a le focus
settings-application-track-notifications-blocked = Les notifications de rox sont désactivées dans les réglages du système, donc aucune ne s'affichera tant que tu ne les autorises pas là-bas
settings-application-section-ai = IA
settings-application-section-control-socket = Socket de contrôle
settings-application-section-data = Données
settings-application-section-desktop = Bureau
settings-application-section-startup = Démarrage
settings-application-section-search = Recherche
settings-application-section-window = Fenêtre
settings-application-socket-path = Chemin du socket
    .description = L'interface machine de rox pendant qu'il tourne : JSON-RPC sur un socket local, rattaché à ce dossier de données. Le proxy rox-mcp sert les clients MCP par-dessus

## Settings: audio
settings-audio-broadcast-bitrate = Débit
    .description = Ce que l'encodeur MP3 dépense par seconde de flux
settings-audio-broadcast-enable = Diffuser vers Icecast
    .description = Pousser ce que rox joue vers un serveur icecast en tant que client source, encodé en MP3. Le point de montage, les auditeurs et la face réseau appartiennent à icecast ; rox ne fait que se connecter, et un serveur injoignable ne touche jamais à la lecture locale
settings-audio-broadcast-host-placeholder = hôte icecast
settings-audio-broadcast-login = Identifiants source
    .description = Les identifiants source d'icecast, l'utilisateur et le mot de passe que sa config nomme
settings-audio-broadcast-mount = Point de montage
    .description = Le point de montage sur lequel les auditeurs se branchent, et le nom de flux qu'il annonce
settings-audio-broadcast-name-placeholder = Nom du flux
settings-audio-broadcast-password-placeholder = Mot de passe source
settings-audio-broadcast-server = Serveur
    .description = L'hôte et le port du serveur icecast
settings-audio-broadcast-tls = Connexion chiffrée
    .description = Envoie les identifiants source et le flux en TLS. Icecast doit accepter TLS sur ce port, et le certificat doit correspondre à l'hôte et venir d'une autorité publique, sinon rox ne se connecte pas. Désactivé, les identifiants et le flux partent sans chiffrement
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Fondu enchaîné
    .description = Combien de temps une piste chevauche la suivante. Le fondu est là pour l'aléatoire et les sauts, donc les frontières d'un album restent intactes sauf si la ligne ci-dessous en décide autrement. Zéro le désactive
    .keywords = fondu transition enchaine sans blanc
settings-audio-equalizer-note = Dix bandes d'octave sur la sortie. Il s'ouvre dans sa propre fenêtre, parce qu'on le travaille pendant que la musique joue au lieu de le régler une fois pour toutes
settings-audio-exclusive-mode = Mode exclusif
    .description = Réserver le périphérique à rox seul et le faire tourner à la fréquence propre du fichier là où le matériel l'accepte ; désactivé, le mélangeur système est partagé avec tout le reste du bureau
settings-audio-fade-inside-albums = Fondre à l'intérieur des albums
    .description = Faire chevaucher aussi les pistes du même disque. Désactivé, les raccords d'un disque restent exactement comme ils ont été masterisés, là où l'enchaînement sans blanc compte le plus
settings-audio-open-equalizer = Ouvrir l'égaliseur
settings-audio-output-buffer = Tampon
    .description = Combien d'audio la carte garde à la fois. Plus court réagit plus vite et craque plus tôt sur une machine chargée ; plus long est plus sûr et plus mou
settings-audio-output-buffer-default = Par défaut (10 ms)
settings-audio-output-device = Périphérique
    .description-default = Le réglage par défaut du système suit ce qui est configuré sur le bureau
    .description-linux = L'exclusif réserve une carte directement auprès du noyau, donc la liste montre des cartes son plutôt que les sorties du bureau. Le Bluetooth et les autres périphériques de serveur de son n'ont pas de carte à réserver et n'apparaissent qu'avec l'exclusif désactivé
    .description-other = L'exclusif prend le périphérique pour rox seul, donc rien d'autre sur le bureau ne peut sonner par lui tant que le mode est actif
settings-audio-output-device-system-default = Par défaut du système
settings-audio-output-experimental-badge = Expérimental
settings-audio-output-experimental-tooltip = Le moteur exclusif de cette plateforme est écrit d'après le contrat audio documenté de la plateforme, mais il n'a jamais tourné sur du vrai matériel chez les développeurs. Il devrait réserver le périphérique ou retomber en partagé avec une raison, jamais rester muet. S'il se comporte mal, désactive-le et signale ce qui s'est passé avec le bouton à côté de ce badge.
settings-audio-output-format = Format
    .description = Ce que rox passe à la carte. Une carte qui refuse le choix tourne au format le plus large qu'elle a, et l'état ci-dessous indique lequel
settings-audio-output-format-f32 = Flottant 32 bits
settings-audio-output-format-s16 = Entier 16 bits
settings-audio-output-format-s32 = Entier 32 bits
settings-audio-output-format-widest = Le plus large disponible
settings-audio-output-issue-tooltip = Signaler le comportement du mode exclusif sur cette machine. Ouvre un ticket GitHub avec la plateforme et le flux négocié déjà remplis.
settings-audio-output-mode-exclusive = Exclusif
settings-audio-output-mode-shared = Partagé
settings-audio-output-not-built = Non compilé pour cette plateforme
settings-audio-output-rate-follow = Suivre le fichier
settings-audio-output-sample-rate = Fréquence d'échantillonnage
    .description = Suivre rouvre le périphérique à la fréquence propre de chaque fichier, ce qui coûte un blanc à chaque frontière où la fréquence change ; fixer une fréquence ne paie jamais ça et rééchantillonne tout ce qui ne correspond pas
settings-audio-output-status-error-hint = Choisis un autre périphérique, ou désactive l'exclusif
settings-audio-output-status-error-title = Aucune sortie
settings-audio-output-status-idle-hint = Lance une piste pour voir le format que le périphérique a accepté
settings-audio-output-status-idle-title = Rien en lecture
settings-audio-replaygain-level-by = Niveler par
    .description = Jouer chaque piste au volume que ses tags ReplayGain ont mesuré, pour qu'une lecture aléatoire arrête de sauter d'un master à l'autre. Piste nivelle chaque fichier séparément ; Album applique le gain du disque à toutes ses pistes, ce qui garde les passages calmes et forts d'un album là où on les a mis
    .keywords = normalisation sonie volume egalisation
settings-audio-replaygain-measure-missing-button = Mesurer les manquants
settings-audio-replaygain-measure-new = Mesurer les nouveaux fichiers
    .description = Mesure chaque fichier que la surveillance ajoute, une fois la synchro stabilisée, et enregistre les gains là où pointe Enregistrer les gains mesurés. L'activer propose d'abord de mesurer les fichiers qui manquent encore. Ensuite il ne voit que les nouveaux arrivés
settings-audio-replaygain-measuring-progress = Mesure { $done } sur { $total }
settings-audio-replaygain-measuring-start = Mesure : recherche de ce qui manque
settings-audio-replaygain-mode-album = Album
settings-audio-replaygain-mode-off = Désactivé
settings-audio-replaygain-mode-track = Piste
settings-audio-replaygain-preamp = Préampli
    .description = Ajouté à chaque gain taggé. La référence de ReplayGain se situe sous le niveau où les disques modernes sont gravés, donc une bibliothèque nivelée joue plus bas que la même bibliothèque brute ; c'est ici qu'on récupère la différence. Un gain ne sature jamais : le pic taggé le plafonne
settings-audio-replaygain-save = Enregistrer les gains mesurés
    .description = Où la passe de mesure met ses chiffres. La base de la bibliothèque laisse tes fichiers intacts ; les tags mettent les mêmes valeurs là où tous les autres lecteurs les lisent, au prix d'une réécriture des fichiers audio
settings-audio-replaygain-status-measured = { $total ->
    [one] La seule piste analysée a un gain de nivellement mesuré par rox
   *[other]
        Les { $total } pistes analysées ont toutes un gain de nivellement, dont { $measured ->
            [one] { $measured } mesurée par rox
           *[other] { $measured } mesurées par rox
        }
}
settings-audio-replaygain-status-tagged = { $total ->
    [one] La seule piste analysée a des tags ReplayGain
   *[other] Les { $total } pistes analysées ont toutes des tags ReplayGain
}
settings-audio-replaygain-untagged = Fichiers sans tags
    .description = À quel niveau joue un fichier sans tags ReplayGain. Rien ne l'a mesuré, donc c'est une supposition qui en tient lieu. Laisse-le à zéro et les pistes sans tags jouent comme elles l'ont toujours fait
settings-audio-replaygain-status-none = Aucune des { $total } pistes analysées n'a de ReplayGain pour niveler. Mesurer les manquantes les analyse et enregistre les valeurs
settings-audio-replaygain-status-partial = { $covered } des { $total } pistes analysées ont un gain pour niveler, dont { $measured } mesurées par rox. Les { $missing } autres jouent au réglage des pistes sans tag
settings-audio-section-broadcast = Diffusion
settings-audio-section-equalizer = Égaliseur
settings-audio-section-output = Sortie
settings-audio-section-listening = Écoute
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Transport
    .description = Lancer et arrêter sans quitter cette page, puisque ses réglages se jugent à l'oreille
settings-audio-volume-boost = Amplification du volume
    .description = Laisse le volume dépasser 100 %, jusqu'à 200 %. Au-delà de 100 %, les morceaux forts peuvent saturer, car rien ne retient le niveau

## Settings: integrations
settings-integrations-discord-enable = Activer la présence enrichie
    .description = Afficher l'activité de rox sur Discord pendant la lecture
settings-integrations-discord-art-intro = Discord ne peut pas afficher d'images de cet ordinateur : la pochette de la carte est donc cherchée en ligne d'après les tags du morceau, via les services de Fournisseurs, Pochettes. Elle peut différer de celle de rox. Sans correspondance proche, ou avec tous les services coupés, la carte affiche l'icône de rox
settings-integrations-discord-first-line = Première ligne
    .description = La première ligne de la carte, sous rox, et ce que la liste des membres répète par défaut
settings-integrations-discord-hover-line = Infobulle de la pochette
    .description = Le texte derrière la pochette, au survol. Vide laisse la pochette sans infobulle
settings-integrations-discord-line-off = Vide, la carte laisse cette ligne de côté
settings-integrations-discord-line-preview = Aperçu : { $line }
settings-integrations-discord-second-line = Deuxième ligne
    .description = La deuxième ligne de la carte. Laisse-la vide pour la retirer de la carte
settings-integrations-discord-show-lastfm = Afficher le bouton Last.fm
    .description = Inclure un bouton cliquable « Voir sur Last.fm » dans le statut Discord
settings-integrations-discord-show-youtube = Afficher le bouton YouTube
    .description = Inclure un bouton cliquable « Rechercher sur YouTube » dans le statut Discord
settings-integrations-discord-status-line = Ligne de statut
    .description = Ce que Discord affiche à côté de ton nom dans la liste des membres
settings-integrations-discord-status-line-app = Nom de l'application
settings-integrations-discord-status-line-first = Première ligne
settings-integrations-discord-status-line-second = Deuxième ligne
settings-integrations-ffmpeg-binary = Binaire FFmpeg
    .description = Quel ffmpeg effectue les conversions ; laisse vide pour une version placée dans le dossier de données de rox, puis Dossiers de programmes, le PATH et celui téléchargé par rox
settings-integrations-ffmpeg-downloaded = Téléchargé par rox, { $size } sur le disque
settings-integrations-ffmpeg-fail-note = Convertir des fichiers et lire des pochettes vidéo nécessite un ffmpeg qui fonctionne
settings-integrations-ffmpeg-fail-title = Ce ffmpeg n'a pas démarré
settings-integrations-ffmpeg-missing-note = Il est nécessaire pour convertir des fichiers et lire des pochettes vidéo. Installe ffmpeg, pointe le chemin vers un binaire ou configure-le ici.
settings-integrations-ffmpeg-missing-note-flatpak = Il est nécessaire pour convertir des fichiers et lire des pochettes vidéo. Configure-le ici ou dépose une version statique de ffmpeg dans le dossier de données de rox ; celle installée sur ton système ne peut pas tourner dans le bac à sable.
settings-integrations-ffmpeg-missing-title = Aucun ffmpeg fonctionnel trouvé
settings-integrations-ffmpeg-ok-note = ffmpeg marche. Convertir est disponible.
settings-integrations-ffmpeg-reveal = Afficher le dossier de données
settings-integrations-ffmpeg-test = Tester
settings-integrations-lastfm-api-key-row = Clé API
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } cœur
   *[other] { $n } cœurs
}
settings-integrations-lastfm-import-loved = Importer les morceaux aimés
settings-integrations-lastfm-import-plays = Importer les lectures
    .description = Récupérer le nombre d'écoutes et l'historique depuis vos scrobbles Last.fm
settings-integrations-lastfm-import-plays-button = Importer lectures
settings-integrations-lastfm-intro-builtin = Connecte ton compte Last.fm : autorise rox dans le navigateur et les pistes jouées y sont scrobblées
settings-integrations-lastfm-intro-custom = Cette build n'embarque aucune identité api, donc le scrobbling demande ton propre compte api (Last.fm/api/account/create) ; colle sa clé et son secret partagé, puis connecte-toi
settings-integrations-lastfm-key-placeholder = Clé API
settings-integrations-lastfm-love-failed = Le dernier a échoué : { $error }
settings-integrations-lastfm-love-pending = { $hearts } en attente d'envoi
settings-integrations-lastfm-love-pending-failed = { $hearts } en attente d'envoi, dernière tentative : { $error }
settings-integrations-lastfm-secret-placeholder = Secret partagé
settings-integrations-lastfm-secret-row = Secret partagé
settings-integrations-lastfm-status-elsewhere = Connecté sur une autre installation de rox ; chacune autorise sous sa propre identité api, donc connecte celle-ci aussi
settings-integrations-librefm-intro = Connecte ton compte Libre.fm : autorise rox dans le navigateur et les pistes jouées y sont scrobblées une fois le seuil franchi
settings-integrations-listenbrainz-api-url = URL de l'API
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Obtenir le jeton
settings-integrations-listenbrainz-intro = Collez le jeton utilisateur depuis listenbrainz.org/settings. Les écoutes partent dès qu'une piste franchit le seuil de scrobble.
settings-integrations-listenbrainz-token-placeholder = Jeton
settings-integrations-listenbrainz-token-row = Jeton utilisateur
settings-integrations-love-favourites = Aimer les favoris
    .description = Refléter les cœurs sur Last.fm comme morceaux aimés ; reprendre un cœur le retire aussi là-bas
settings-integrations-scrobble-connect = Connecter
settings-integrations-scrobble-disconnect = Déconnecter
settings-integrations-scrobble-finish-connecting = Terminer la connexion
settings-integrations-scrobble-failed-session = impossible de confirmer la connexion : { $reason }
settings-integrations-scrobble-failed-token = impossible d'obtenir un jeton de connexion : { $reason }
settings-integrations-scrobble-reply-missing = la réponse ne contenait pas { $field }
settings-integrations-scrobble-reconnect = Reconnecter
settings-integrations-scrobble-status-checking = Vérification du jeton
settings-integrations-scrobble-status-confirming = Confirmation...
settings-integrations-scrobble-status-connected = Connecté en tant que { $username }
settings-integrations-scrobble-status-failed = La connexion a échoué : { $error }
settings-integrations-scrobble-status-invalid = { $service } a refusé ce jeton
settings-integrations-scrobble-status-not-connected = Non connecté
settings-integrations-scrobble-status-rejected = { $service } a rejeté la session et elle a été abandonnée. Reconnecte-toi pour continuer à scrobbler
settings-integrations-scrobble-status-requesting = Demande d'un jeton...
settings-integrations-scrobble-status-waiting = Autorise rox dans le navigateur, puis termine la connexion
settings-integrations-scrobble-threshold = Seuil de scrobble
    .description = Quelle part d'une piste doit être jouée avant qu'elle scrobble, vers chaque service connecté ; la barre de lecture et la forme d'onde peuvent le marquer
settings-integrations-scrobble-tracks = Scrobbler les pistes
    .description = Envoyer les pistes jouées à chaque service connecté une fois le seuil franchi
settings-integrations-scrobble-working = En cours...
settings-integrations-section-conversion = Conversion
settings-integrations-section-discord = Présence enrichie Discord
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Scrobbling
settings-integrations-subsonic-connect = Connecter
settings-integrations-subsonic-credentials = Identifiants
    .description = Le compte sur le serveur ; le mot de passe est gardé dans accounts.json, jamais dans settings.json
settings-integrations-subsonic-name = Nom
    .description = Le nom que rox donne à ce serveur ; tant qu'il est vide, l'adresse le remplace
settings-integrations-subsonic-name-placeholder = Maison
settings-integrations-subsonic-new = Nouveau serveur
settings-integrations-subsonic-password-placeholder = Mot de passe
settings-integrations-subsonic-remove = Retirer le serveur
    .description = Oublier les identifiants de ce serveur et supprimer ses pistes de la bibliothèque ; le désactiver les garde, masquées
settings-integrations-subsonic-server = Serveur
    .description = L'adresse du serveur avec http:// ou https://, et sans /rest à la fin
settings-integrations-subsonic-status-failed = Serveur injoignable : { $error }
settings-integrations-subsonic-status-ok = Connecté à { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } piste, dernière synchro le { $date }
   *[other] { $n } pistes, dernière synchro le { $date }
}
settings-integrations-subsonic-sync-failed = La synchronisation a échoué : { $error }
settings-integrations-subsonic-sync-never = Jamais synchronisé
settings-integrations-subsonic-sync-now = Synchroniser
    .description = Demander au serveur ce qu'il a et aligner la bibliothèque dessus ; les pistes qu'il ne liste plus sont retirées
settings-integrations-subsonic-syncing = Synchronisation de l'album { $done } sur { $total }
settings-integrations-subsonic-url-placeholder = https://musique.example.com
settings-integrations-subsonic-use = Utiliser ce serveur
    .description = Lire sa bibliothèque et jouer à partir de là ; désactivé, ses pistes restent dans la bibliothèque, masquées
settings-integrations-subsonic-user-placeholder = Nom d'utilisateur
settings-integrations-subsonic-report-plays = Signaler les écoutes
    .description = Dire au serveur ce qui joue, et y compter une écoute dès qu'une piste passe le seuil de scrobble ; seulement tant que Scrobbler les pistes est activé
settings-integrations-subsonic-sync-at-launch = Synchroniser au lancement
    .description = Aligner la bibliothèque sur ce serveur à chaque démarrage de rox ; désactivé, seul Synchroniser le fait

## Settings: keymap
settings-keymap-clash = { $chord } est aussi { $other } ; un seul des deux se déclenchera
settings-keymap-drag-cancel = Annuler un glissement
    .description = Le panneau reste où il était, rien ne bouge
settings-keymap-drag-panel = Déplacer un panneau
    .description = Mode conception activé, appuie n'importe où dans un panneau et fais-le glisser à un nouvel endroit
settings-keymap-drag-tab = Déplacer un onglet
    .description = Mode conception activé, fais glisser un panneau par son onglet
settings-keymap-global = Définir une touche qui marche aussi dans les autres applis
settings-keymap-global-recording = Appuie sur une combinaison ou une touche F
settings-keymap-global-refused = { $chord } n'est pas disponible. Une autre appli l'utilise peut-être.
settings-keymap-global-unavailable = Ce bureau ne propose pas de raccourcis globaux aux applis
settings-keymap-not-bound = Non assigné
settings-keymap-recording = Appuie sur les touches
settings-keymap-recording-held = Maintiens des touches de modification ou appuie sur un raccourci
settings-keymap-restore = Restaurer
settings-keymap-restore-all = Restaurer tous les raccourcis
    .description = Remettre chaque commande sur les touches d'origine, y compris celles dont cette build n'a plus de ligne
settings-keymap-section-defaults = Valeurs par défaut
settings-keymap-section-dragging = Glisser des panneaux
settings-keymap-undo = Annuler
settings-keymap-undo-last = Annuler la dernière réinitialisation
    .description = Ramener les raccourcis que la dernière réinitialisation a jetés, une ligne ou toutes

## Settings: library
settings-library-acoustic-all-described = { $total ->
    [one] La seule piste analysée est décrite par { $label }
   *[other] Les { $total } pistes analysées sont toutes décrites par { $label }
}
settings-library-acoustic-auto = Décrire les nouveaux fichiers
    .description = Décrit chaque fichier que la surveillance ajoute, une fois la synchro stabilisée. Désactivé, les nouveaux fichiers attendent Analyser les manquants. L'activer propose d'abord d'analyser les fichiers qui manquent encore. Ensuite il ne voit que les nouveaux arrivés
settings-library-acoustic-enable = Décrire le son des pistes
    .description = Déterminer à quoi ressemble chaque piste, pour que la bibliothèque puisse trouver de la musique proche de ce qui joue. Tout tourne sur cette machine, et décrire une grande bibliothèque prend un moment
    .keywords = similaire son empreinte decrire
settings-library-acoustic-extractor = Extracteur
settings-library-acoustic-extractor-model = Modèle
settings-library-acoustic-fallback = Analyse
settings-library-acoustic-partial = { $done ->
    [one] { $label } décrit { $done } piste analysée sur { $total }. Analyser les manquants traite le reste
   *[other] { $label } décrit { $done } pistes analysées sur { $total }. Analyser les manquants traite le reste
}
settings-library-acoustic-progress = { $running } en est à { $done } sur { $total }
settings-library-acoustic-progress-start = { $running } : évaluation de ce qui manque
settings-library-acoustic-save = Enregistrer les descriptions
    .description = Où vont les descriptions. La base seule laisse tes fichiers intacts. Les tags écrivent aussi une copie dans chaque fichier, qui survit à une bibliothèque reconstruite ou à un changement de machine, au prix d'une réécriture de l'audio. Les tags marchent pour MP3, FLAC, Opus, WavPack, Monkey's Audio et Musepack ; les autres formats gardent la copie en base
settings-library-add-folder = Dossier...
settings-library-add-subsonic = Serveur Subsonic...
settings-library-col-source = Source
settings-library-duplicates = Doublons...
settings-library-embed-button = Intégrer les métadonnées stockées...
settings-library-exclude-col = Exclus
settings-library-exclude-intro = Fichiers et dossiers que la bibliothèque laisse de côté dans toutes les sources ci-dessus. Un nom comme *.tmp correspond partout, et un chemin comme Live/** part du haut de chaque dossier. La casse ne compte pas, et un dossier qui correspond est ignoré en entier. Les fichiers eux-mêmes restent tranquilles
settings-library-exclude-invalid = Impossible de lire ce motif : { $reason }
settings-library-exclude-none = Rien d'exclu
settings-library-exclude-nudge = Motifs modifiés : la surveillance suit tout de suite. Les pistes déjà dans la bibliothèque restent jusqu'à ce que tu lances Réanalyser dans l'en-tête Sources
settings-library-exclude-placeholder = *.tmp ou Live/**
settings-library-folder-col-albums = Albums
settings-library-folder-col-size = Taille
settings-library-folder-col-tracks = Pistes
settings-library-folders-intro = Dossiers et serveurs d'où la bibliothèque est lue ; en retirer un enlève ses pistes du catalogue et laisse tranquilles les fichiers d'un dossier
settings-library-genre-separator-nudge = Séparateurs modifiés : la navigation suit tout de suite. Les listes de genres stockées par les analyses précédentes gardent leur ancienne forme jusqu'à ce que tu lances Réanalyser dans l'en-tête Sources
settings-library-intake-again = Redéfinir la date d'arrivée...
settings-library-intake-created = Date de création du fichier
    .description = Quand le fichier a été créé sur ce disque. Copier un fichier en crée un nouveau, donc une bibliothèque copiée reçoit la date de la copie. Certains disques ne gardent pas cette date
settings-library-intake-created-note = Copier un fichier en crée un nouveau, donc une bibliothèque copiée reçoit la date de la copie comme date de création. Certains disques ne gardent pas cette date.
settings-library-intake-first = La première disponible
settings-library-intake-modified = Date de modification
    .description = Quand le fichier a été modifié pour la dernière fois
settings-library-intake-oldest = La plus ancienne
settings-library-intake-order = Prend la première de celles-ci qui a une date
settings-library-intake-rule = Choix de la date d'arrivée
    .description = Chaque nouvelle piste reçoit une date, et noter ou taguer son fichier plus tard ne la change pas. Les dates antérieures à 1970 ou dans le futur sont ignorées. Un changement ici vaut pour les pistes ajoutées à partir de maintenant
settings-library-intake-scanned = Date d'analyse
    .description = Quand rox a vu la piste pour la première fois
settings-library-merge-case = Fusionner les variantes de casse
    .description = Rock et rock comptent comme un seul genre, artiste ou album, affiché dans la casse qu'utilise le plus de pistes. Les fichiers gardent leurs tags tels qu'ils sont écrits
settings-library-nameless-last = Trier les artistes et albums inconnus en dernier
    .description = Dans l'ordre par nom, les pistes sans artiste de l'album viennent après tous les artistes nommés, et les pistes sans album après les albums de leur artiste. Un genre, un compositeur ou une année manquant fait de même. Désactivé, elles viennent en premier
settings-library-no-sources = Aucune source pour l'instant
settings-library-portal-hint = Remplace /path/to par l'emplacement réel du dossier.
settings-library-portal-note = Ça fonctionne, mais c'est lent pour une bibliothèque et rox ne peut pas surveiller ses changements. Donne à rox l'emplacement réel du dossier, puis retire-le et ajoute-le à nouveau :
settings-library-portal-title = rox atteint ce dossier via le portail de fichiers
settings-library-repair-tags = Réparer les tags...
settings-library-section-names = Noms et tags
settings-library-section-sources = Sources
settings-library-section-stored-metadata = Métadonnées stockées
settings-library-section-tempo = Analyse du tempo
settings-library-source-off = Désactivé
settings-library-source-on = Activé
settings-library-source-synced = Synchronisé le { $date }
settings-library-split-genres = Séparer les genres aux virgules et aux barres obliques
    .description = « Dubstep, Trap » et « Drum & Bass / Neurofunk » comptent chacun comme deux genres. Les points-virgules séparent toujours. Désactivé, un nom à barre reste entier, pour les tags où il désigne un seul genre. Les fichiers gardent leurs tags tels qu'ils sont écrits
settings-library-subsonic-add-note = Fonctionne avec tout serveur qui parle l'API Subsonic
settings-library-subsonic-add-title = Ajouter un serveur Subsonic
settings-library-tempo-auto = Chronométrer les nouveaux fichiers
    .description = Compte les temps de chaque fichier que la surveillance ajoute, une fois la synchro stabilisée. Désactivé, les nouveaux fichiers attendent Analyser les manquants. L'activer propose d'abord de chronométrer les fichiers qui manquent encore. Ensuite il ne voit que les nouveaux arrivés
settings-library-tempo-embed = Écrire dans les fichiers...
settings-library-tempo-enable = Déterminer le tempo des pistes
    .description = Compter les temps des pistes dont les tags ne le disent pas, pour que la bibliothèque puisse afficher et trier par tempo. Tout tourne sur cette machine, les chiffres vont dans la base de la bibliothèque, et tes fichiers restent intacts
settings-library-tempo-progress = Chronométrage { $done } sur { $total }
settings-library-tempo-progress-start = Recherche de ce qui manque
settings-library-tempo-refused = { $count ->
    [one] . rox n'a pas pu compter le tempo de { $count } piste, Analyser les manquants la laisse de côté
   *[other] . rox n'a pas pu compter le tempo de { $count } pistes, Analyser les manquants les laisse de côté
}
settings-library-tempo-retry = Réessayer les refusées
settings-library-tempo-status-measured = { $total ->
    [one] La seule piste analysée a un tempo trouvé par rox
   *[other]
        Les { $total } pistes analysées ont toutes un tempo, dont { $measured ->
            [one] { $measured } trouvé par rox
           *[other] { $measured } trouvés par rox
        }
}
settings-library-tempo-status-measured-some = { $covered } pistes analysées sur { $total } ont un tempo, dont { $measured } trouvées par rox
settings-library-tempo-status-none = { $total ->
    [one] La seule piste analysée ne dit pas à quelle vitesse elle tourne. Analyser les manquants le détermine
   *[other] Aucune des { $total } pistes analysées ne dit à quelle vitesse elle tourne. Analyser les manquants le détermine
}
settings-library-tempo-status-partial = { $covered } pistes analysées sur { $total } ont un tempo, dont { $measured } trouvées par rox. Analyser les manquants s'occupe des { $missing } autres
settings-library-tempo-status-tagged = { $total ->
    [one] La seule piste analysée a un tag de tempo
   *[other] Les { $total } pistes analysées ont toutes un tag de tempo
}
settings-library-tempo-status-tagged-some = { $covered } pistes analysées sur { $total } ont un tag de tempo
settings-library-unreachable-tip = rox n'atteint pas ce dossier. Ses morceaux restent dans la bibliothèque, mais ne se liront pas avant son retour.
settings-library-watch-folders = Surveiller les dossiers
    .description = Intégrer les fichiers ajoutés, modifiés et supprimés dans la bibliothèque au fil de l'eau, sans réanalyse manuelle
settings-library-write-stored = Écrire ce qui est stocké dans les fichiers
    .description = Les réglages d'enregistrement valent à partir de la prochaine écriture, donc ce qui a été enregistré avant un passage sur Tags est dans rox seul. Ceci écrit les paroles, gains, descriptions et tempos que rox détient dans les fichiers, où d'autres lecteurs peuvent les lire. Rien n'est recalculé
settings-show-readings = Afficher les lectures
    .description = Ajoute la lecture romanisée après un nom dans une écriture que cet alphabet ne sait pas prononcer : 秋ノ風 (Aki no kaze). La lecture est le nom de tri du nom, donc un nom qui n'en a pas, ou un nom latin, n'en affiche aucune
settings-track-leading-zero = Zéro initial sur les numéros de piste
    .description = Affiche 01 là où le tag dit 1, partout où un numéro de piste s'affiche

## Settings: MCP
settings-mcp-client-config = Config client
    .description = À coller dans la liste de serveurs d'un client MCP (Claude Code, Claude Desktop, ou un autre) pour qu'il interroge rox sur la bibliothèque, ce qui joue et le transport. rox doit tourner ; les outils passent par son socket de contrôle
settings-mcp-enable = Activer le serveur MCP
    .description = Répondre aux appels d'outils des clients MCP connectés. Le proxy vérifie ce réglage à chaque appel, donc tant qu'il est désactivé les clients sont refusés avec la raison ; la config ci-dessous se prépare dans les deux cas
settings-mcp-plugins = Laisser les clients MCP utiliser les plugins
    .description = Permettre aux clients connectés de parcourir et de chercher dans les plugins, et de lancer les actions qu'ils déclarent. Ce qu'un plugin répond parvient au modèle tel quel, et une action agit sur le service du plugin comme si elle était choisie dans un menu. Chaque action lancée par un client affiche une notification

## Settings: ML models
settings-mlmodels-checking = Vérification...
settings-mlmodels-choose-file = Choisir un fichier
settings-mlmodels-custom-description-empty = Pointe rox vers ton propre checkpoint PANNs CNN10, en safetensors. Il est lu sur place et nommé par son hash, donc un second checkpoint décrit la bibliothèque à part au lieu de réutiliser les coordonnées du premier
settings-mlmodels-download-failed = { $label } n'a pas pu être téléchargé : { $reason }
settings-mlmodels-downloading = Téléchargement de { $label } : { $done } sur { $total }
settings-mlmodels-stopping = Arrêt du téléchargement de { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = Le dictionnaire n'a pas pu être téléchargé : { $reason }
settings-dictionary-downloading = Téléchargement du dictionnaire : { $done } sur { $total }
settings-dictionary-heading = Romanisation
settings-dictionary-stopping = Arrêt du téléchargement du dictionnaire
settings-mlmodels-fallback-model = modèle
settings-mlmodels-fallback-the-model = Le modèle
settings-mlmodels-kind-custom = Personnalisé
settings-mlmodels-kind-recommended = Recommandé
settings-mlmodels-pass-stopped = La dernière passe s'est arrêtée : { $reason }
settings-mlmodels-weights-file = Fichier de poids

## Settings: playback
settings-playback-continuation-continue = Continuer
    .description = Poursuivre la liste d'où tu es parti, puis le reste de la bibliothèque derrière. Lance un album depuis le milieu d'une vue et la vue continue
settings-playback-continuation-off = Désactivé
    .description = Rien ne remplit la file ; la lecture s'arrête à sa fin
settings-playback-continuation-weighted = Pondéré
    .description = Piocher dans toute la bibliothèque, ce que tu n'as jamais joué en premier et ce que tu as écouté récemment en dernier
settings-playback-keep-groupings = Garder les regroupements ensemble
    .description = Les pistes d'un album qui ont le même regroupement s'enchaînent dans l'ordre de l'album, quand l'ordre de lecture est sur Au hasard ou Proches. Pour créer un groupe, sélectionnez les pistes, modifiez leurs tags et donnez-leur le même regroupement
settings-playback-grouping-adds = Ajout d'une partie d'un regroupement
    .description = Un regroupement, ce sont les pistes d'un album qui ont le même tag Regroupement. Voici ce qui est ajouté quand vous en mettez certaines dans la file ou une playlist sans prendre les autres. Lire une piste n'en ajoute jamais d'autres
settings-playback-keep-playing = Continuer la lecture
    .description = Ce qui joue quand la file se vide. Ce qu'il choisit rejoint la chronologie comme le reste, où tu peux le voir et le retirer. Avec l'Ordre de lecture sur Proches, il continue de trouver des pistes qui sonnent comme celle de départ, quel que soit ce choix
    .keywords = continuer remplir automatique file
settings-playback-resume-long = Reprendre les pistes longues
    .description = Reprend une piste longue là où vous l'avez laissée : un mix, un podcast, un livre audio. Une piste écoutée jusqu'au bout repart du début la fois suivante, tout comme une piste que vous ramenez à son début
settings-playback-resume-minutes = Longue veut dire au moins
    .description = Les pistes plus courtes repartent toujours du début
settings-playback-live-buffer = Tampon du direct
    .description = Jusqu'où une station peut être rembobinée. La connexion reste ouverte pendant une pause et continue de remplir le tampon, donc la lecture reprend là où tu t'es arrêté plutôt qu'au direct. Douze heures, c'est l'infini en pratique : rien de ce que tu laisses tourner d'une traite n'en fait le tour.
settings-playback-live-buffer-memory = Environ { $low } à 128 kbps, { $high } à 320 kbps.
settings-playback-live-buffer-playing = Station en cours : environ { $size }.
settings-playback-live-buffer-cap = Le tampon s'arrête à { $cap } quelle que soit la durée réglée : un dixième de la mémoire de cette machine.
settings-playback-read-ahead = Charger les pistes en mémoire
    .description = Lit chaque piste en mémoire dès qu'elle commence, et la suivante avant son tour, pour qu'un dossier lent ou réseau ne coupe pas la lecture. Utilise à peu près la mémoire de deux pistes.
settings-playback-read-ahead-network = Pour les dossiers réseau
settings-playback-read-ahead-always = Toujours
settings-playback-read-ahead-never = Jamais
settings-playback-capture-album = Album des enregistrements
    .description = Ce que dit l'étiquette d'album d'un morceau enregistré. Vide n'en écrit aucune, ce qui garde les noms de station hors de tes vues par album. %station% y met la station, et un mot comme Radio ou Singles range les morceaux sur une étagère à part. La station et l'URL du flux vont toujours dans le commentaire.
settings-playback-capture-buffer-title = Le tampon du direct est plus court que la plupart des morceaux
settings-playback-capture-buffer-note = Il est à { $buffer }, et un morceau n'est enregistré que s'il tient encore en entier dans le tampon à la fin. { $default } couvre presque tout ce que passe une station.
settings-playback-capture-album-placeholder = Laisser vide
settings-playback-capture-choose = Choisir un dossier...
settings-playback-capture-enable = Enregistrer les morceaux des sources en streaming
    .description = Écrit dans le dossier d'enregistrement chaque morceau qu'un flux joue du début à la fin, tel quel, étiqueté avec la station et avec sa pochette à côté quand il y en a une
settings-playback-capture-caveat = Les limites entre morceaux viennent des titres annoncés par la station, et ceux-ci sont décalés de quelques secondes par rapport à l'audio, donc un enregistrement peut contenir la fin du morceau précédent. Un morceau plus long que le tampon en direct n'est jamais enregistré, un podcast ou un mix reste donc à l'antenne.
settings-playback-capture-folder = Dossier d'enregistrement
settings-playback-capture-library = Ajouter à la bibliothèque
    .description = Fait du dossier de capture une source de la bibliothèque, pour que les chansons enregistrées apparaissent avec le reste. Désactivé, elles quittent la bibliothèque, pas le disque.
settings-playback-capture-library-held = Déjà dans la bibliothèque via { $source }
settings-playback-capture-pattern = Noms des enregistrements
    .description = Comment un morceau enregistré est nommé dans le dossier d'enregistrement. Un / crée un dossier, donc le réglage par défaut classe une soirée de radio par station au lieu de tout empiler à plat. L'extension vient du flux.
settings-playback-capture-pattern-date = %date% est le jour où le morceau a été enregistré, sous la forme 2026-09-18.
settings-playback-capture-pattern-preview = Aperçu : { $name }
settings-playback-capture-pattern-station = %station% est le nom de la station, et %album% dit la même chose.
settings-playback-capture-pattern-source = %source% est le type de source d'où vient le flux, ainsi un nouveau type se range dans son propre dossier.
settings-playback-section-capture = Enregistrement
settings-playback-play-order = Ordre de lecture
    .description = Comment les pistes déjà en file sont rangées quand l'aléatoire est actif. Le bouton aléatoire du transport l'active et le désactive ; ceci décide de ce qu'il fait une fois actif. Les morceaux que vous mettez vous-même en file d'attente restent devant, dans votre ordre
settings-playback-rating-scale = Échelle de note
    .description = Des étoiles pour cliquer vite, des demi-étoiles pour un cran entre deux, 0-10 par demi-points pour des notes de critique plus fines
settings-playback-rating-scale-half-stars = Demi-étoiles
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Étoiles
settings-playback-restore-last-session = Restaurer la dernière session
    .description = Démarrer avec la file de lecture telle que tu l'as laissée, en pause sur la piste qui jouait et là où elle s'est arrêtée. Les pistes en file hors de tes dossiers de bibliothèque ne peuvent pas être restaurées et sortent de l'ordre
settings-playback-section-queue = File
settings-playback-section-transitions = Transitions
settings-playback-section-notifications = Notifications
settings-playback-section-streaming = Streaming
settings-playback-section-files = Fichiers
settings-playback-section-ratings = Notes
settings-playback-section-stepping = Pas à pas
settings-playback-step = Taille du pas
    .description = De combien un appui sur une touche de pas déplace la tête de lecture
settings-playback-step-preview = Aperçu du pas
    .description = Combien de temps un pas joue en pause, pour que tu entendes où il tombe
settings-playback-speed = Vitesse
    .description = À quelle vitesse la file est lue. Une station est toujours lue à vitesse normale
settings-playback-keep-pitch = Conserver la hauteur
    .description = Lit plus vite ou plus lentement à la hauteur de l'enregistrement. Désactivé, la hauteur suit la vitesse : plus vite sonne plus aigu, plus lentement plus grave
settings-playback-pitch = Hauteur
    .description = Monte ou baisse la hauteur par demi-tons, jusqu'à une octave dans chaque sens, sans changer la vitesse de lecture. Quand Conserver la hauteur est désactivé, cela s'ajoute au changement dû à la vitesse
settings-playback-shuffle-random = Au hasard
    .description = L'aléatoire au sens où tout le monde l'entend. Ce qui vient joue dans un ordre quelconque
settings-playback-shuffle-similar = Proches
    .description = Le plus proche d'abord, par le son : ce qui vient est trié selon sa ressemblance avec la piste qui jouait à l'activation, et retrié à chaque saut. Les pistes d'un plugin continuent d'arriver par sa radio. Demande la bibliothèque décrite sur la page Bibliothèque, ou un plugin avec une radio
settings-playback-shuffle-albums = Albums
    .description = Des albums sans ordre particulier, chacun joué en entier dans l'ordre de ses pistes. L'album en cours se termine d'abord, et une file qui se vide se remplit un album entier à la fois
settings-playback-unrated-dots = Points sans note
    .description = Marquer les étoiles non remplies d'un point discret au lieu de les laisser vides

## Settings: plugins
settings-plugins-enable = Activer les plugins
    .description = Laisse s'exécuter les plugins du dossier des plugins. Chacun garde son propre interrupteur ci-dessous et s'exécute dans un bac à sable, sauf si sa ligne dit qu'il n'est pas isolé ou pas dans un bac à sable sur ce système
settings-plugins-intro = Un plugin est un fichier .roxp dans le dossier des plugins, ou un dossier tant que vous l'écrivez. Rien ne s'exécute avant que vous ne l'activiez, et un plugin modifié sur le disque se désactive jusqu'à ce que vous le réactiviez
settings-plugins-install = Installer
settings-plugins-reveal = Afficher le dossier
settings-plugins-guide = Guide des plugins
settings-plugins-empty = Aucun plugin pour l'instant. Installez-en un, ou déposez un .roxp dans le dossier des plugins
settings-plugins-installed = { $name } est installé
settings-plugins-standing-missing = Introuvable
settings-plugins-standing-failed = Échec
settings-plugins-standing-changed = Modifié sur le disque
settings-plugins-standing-stopped = Arrêté après des plantages répétés
settings-plugins-standing-needs = Requiert { $programs }
settings-plugins-failed-title = Ce plugin ne peut pas s'exécuter
settings-plugins-sync-failed = La dernière synchronisation a échoué
settings-plugins-untranslated-title = Certaines de ses traductions ont été écartées
settings-plugins-scrobble = Scrobbler les écoutes
    .description = Envoie ce que ce plugin joue à vos services de scrobbling. Proposé parce que le plugin le demande
settings-plugins-favourites = Synchroniser les favoris
    .description = Un cœur sur une piste d'un plugin la met aussi en favori sur le service du plugin, si le plugin le propose. Les cœurs d'avant l'activation restent tels quels et s'affichent à moitié remplis jusqu'à ce que vous cliquiez dessus
settings-plugins-lookup = Rechercher les titres avec
    .description = Le plugin qui lit les titres que votre bibliothèque ne connaît que par leur nom, comme les écoutes importées d'un service de scrobbling. En choisir un sous Lire depuis le définit aussi
settings-plugins-lookup-ask = Demander
settings-plugins-lyrics = Paroles
settings-plugins-lyrics-own = Demande à ce plugin les paroles de ses pistes avant les fournisseurs de paroles. Proposé parce que le plugin les fournit
settings-plugins-lyrics-library = Inclut les paroles de ce plugin quand rox cherche celles de n'importe quelle piste. Proposé parce que le plugin les fournit
settings-plugins-lyrics-both = Demande d'abord à ce plugin les paroles de ses propres pistes, et inclut les siennes quand rox cherche celles de toute autre piste. Proposé parce que le plugin les fournit
settings-plugins-metadata = Recherche de tags
    .description = Inclut les correspondances de ce plugin quand vous recherchez les tags d'une piste. Proposé parce que le plugin les fournit
settings-plugins-artist = Infos sur l'artiste
    .description = Interroge d'abord ce plugin sur un artiste, et laisse les fournisseurs d'artistes compléter ce qu'il omet. Proposé parce que le plugin les fournit
settings-plugins-domain-lyrics = des paroles
settings-plugins-domain-metadata = la recherche de tags
settings-plugins-domain-artist = des infos sur les artistes
settings-plugins-developer = Mode développeur : jusqu'à ce que vous quittiez rox, une modification du dossier de ce plugin est approuvée d'elle-même et le redémarre. Une modification de son manifeste le désactive toujours
settings-plugins-pack = Empaqueter en .roxp pour le partager
settings-plugins-packed = Empaqueté dans { $path }
settings-plugins-install-failed = Impossible d'installer { $file }
settings-plugins-pack-failed = Impossible d'empaqueter { $name }
settings-plugins-pack-renderer = Empaqueter en .roxr pour le partager
package-wrong-file-plugin = Ceci est un plugin. Un plugin se distribue sous forme de fichier .roxp avec un manifeste plugin.json.
package-wrong-file-renderer = Ceci est un moteur de rendu. Un moteur de rendu se distribue sous forme de fichier .roxr avec un manifeste renderer.json.
package-wrong-folder-plugin = Ceci est un plugin. Son dossier va dans le dossier des plugins et contient un manifeste plugin.json.
package-wrong-folder-renderer = Ceci est un moteur de rendu. Son dossier va dans le dossier des moteurs de rendu et contient un manifeste renderer.json.
package-wrong-place-plugin = Ceci est un plugin. Son fichier .roxp va dans le dossier des plugins.
package-wrong-place-renderer = Ceci est un moteur de rendu. Son fichier .roxr va dans le dossier des moteurs de rendu.
plugin-error-unreadable = Impossible de lire { $file } : { $reason }
plugin-error-not-plain = { $file } n'est pas un fichier ordinaire
plugin-error-too-large = { $file } dépasse { $max } octets
plugin-error-json = { $file } n'est pas du JSON valide : { $detail }
plugin-error-not-utf8 = { $file } n'est pas du texte UTF-8
plugin-error-bad-id = { $kind ->
    [renderer] { $file } : « { $id } » n'est pas un identifiant de moteur de rendu valide
   *[plugin] { $file } : « { $id } » n'est pas un identifiant de plugin valide
}
plugin-error-api = { $file } demande l'API { $api }, et cette version de rox prend en charge { $min } à { $max }
plugin-error-rule = Le manifeste enfreint une règle : { $detail }
plugin-error-no-interpreter = L'interpréteur { $interpreter } est introuvable
plugin-error-no-build = Aucune version n'existe pour { $platform }
plugin-error-entry-leaves = Le chemin d'entrée « { $path } » sort du dossier du plugin
plugin-error-icon-leaves = Le chemin de l'icône « { $path } » sort du dossier du plugin
plugin-error-entry-missing = Le fichier d'entrée { $path } est introuvable
plugin-error-icon-missing = L'icône { $path } est introuvable
plugin-error-icon-not-svg = L'icône { $path } n'est pas un fichier .svg
plugin-error-icon-too-large = L'icône { $path } dépasse { $kib } Kio
plugin-error-icon-unreadable = Impossible de lire l'icône { $path } : { $reason }
plugin-error-icon-embeds-image = L'icône { $path } contient une image, ce qu'une icône ne peut pas faire
plugin-error-action-icon = Action { $action } : { $reason }
plugin-error-package-symlink = Le paquet est un lien symbolique
plugin-error-folder-symlink = Le dossier est un lien symbolique
plugin-error-held-folder = { $kind ->
    [renderer] Le dossier { $holder } contient déjà le moteur de rendu { $id }
   *[plugin] Le dossier { $holder } contient déjà le plugin { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } contient déjà le moteur de rendu { $id }
   *[plugin] { $holder } contient déjà le plugin { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] Le dossier s'appelle { $folder } mais contient le moteur de rendu { $id }
   *[plugin] Le dossier s'appelle { $folder } mais contient le plugin { $id }
}
plugin-error-reserved = Le dossier contient { $name }/, un nom réservé aux signatures
plugin-error-hash = Impossible de lire le dossier pour le vérifier : { $detail }
plugin-error-not-a-package = Ce n'est pas un fichier .roxp ou .roxr
plugin-error-not-readable = Ce n'est pas un paquet que rox sait lire
plugin-error-no-manifest = Le paquet ne contient pas de { $file }
plugin-error-not-at-top = { $file } doit se trouver à la racine du paquet, pas dans { $folder }/
plugin-error-archive = Impossible d'ouvrir le paquet : { $detail }
previews-from = Captures d'écran de { $name }
previews-thumb-tip = Captures d'écran de { $name }. Cliquez pour les agrandir
previews-window-title = Captures d'écran : { $name }
previews-count = { $at } sur { $count }
previews-previous = Précédente
previews-next = Suivante
previews-close = Fermer
previews-failed = Impossible d'afficher cette capture. La raison est dans la fenêtre Console
previews-packed = Empaqueté dans { $path }, avec { $count ->
    [one] une capture d'écran
   *[other] { $count } captures d'écran
} ({ $size })
previews-export-title = Exporter « { $name } »
previews-export-title-unnamed = Exporter cet espace de travail
previews-export-body = Une capture d'écran peut accompagner le fichier, pour voir le thème avant de l'appliquer. Elle montre la fenêtre principale telle qu'elle est maintenant.
previews-export-capture = Exporter avec une capture
previews-export-plain = Exporter sans
previews-export-both = Une par thème
previews-export-caption-light = Légende claire
previews-export-caption-dark = Légende sombre
previews-export-caption-placeholder = Une ligne sous l’image
previews-export-failed = Impossible de faire une capture de la fenêtre
previews-exported = { $name } exporté avec { $count ->
    [one] une capture d'écran
   *[other] { $count } captures d'écran
}
settings-plugins-synced = Collections synchronisées
settings-plugins-synced-none = Rien de synchronisé pour l'instant. Activez la synchronisation d'une collection dans le navigateur de source du plugin
settings-plugins-sync-now = Synchroniser
settings-plugins-library = Dans la bibliothèque
settings-plugins-library-all = Toutes ses pistes
settings-plugins-library-saved = Ajoutées une à une
settings-plugins-show-in-library = Afficher dans la bibliothèque
settings-plugins-card-title = Activer « { $name } » ?
settings-plugins-card-purpose-renderer = Dessine dans un panneau Moteur de rendu, une cible de rendu sur un canevas ou le fond.
settings-plugins-card-listed-as = listé comme « { $label } »
settings-plugins-card-description = Description de l'auteur
package-card-from-author = De l'auteur
settings-plugins-card-not-sandboxed = Pas de bac à sable : il s'exécute avec vos droits et peut lire et modifier vos fichiers, utiliser le réseau, et atteindre votre bureau et vos autres programmes.
settings-plugins-card-sandboxed = Dans un bac à sable : il ne peut ni lire vos fichiers ni utiliser le réseau.
settings-plugins-card-sandboxed-network = Dans un bac à sable : il ne peut pas lire vos fichiers. Il peut joindre n'importe quel ordinateur du réseau.
settings-plugins-card-sandboxed-hosts = Dans un bac à sable : il ne peut pas lire vos fichiers et ne joint que les adresses listées ci-dessous.
settings-plugins-card-sandboxed-folders = Dans un bac à sable : il ne peut pas utiliser le réseau et ne lit que les dossiers listés ci-dessous.
settings-plugins-card-sandboxed-folders-hosts = Dans un bac à sable : il ne lit que les dossiers et ne joint que les adresses listées ci-dessous.
settings-plugins-card-sandboxed-folders-network = Dans un bac à sable : il ne lit que les dossiers listés ci-dessous. Il peut joindre n'importe quel ordinateur du réseau.
settings-plugins-card-sandboxed-uses = Il peut utiliser la carte graphique et un dossier de cache à lui.
settings-plugins-card-sandboxed-uses-plugin = Il peut garder des fichiers dans un dossier de données à lui.
settings-plugins-card-unconfined = Son manifeste demande à s'exécuter hors du bac à sable.
settings-plugins-card-host = rox n'a pas de bac à sable pour les moteurs de rendu sur ce système.
settings-plugins-card-host-plugin = rox n'a pas de bac à sable pour les plugins sur ce système.
settings-plugins-card-no-sandbox-kernel = rox ne peut pas l'isoler sur ce système : le noyau n'a pas Landlock.
settings-plugins-card-no-sandbox-off = rox ne peut pas l'isoler sur ce système : Landlock est désactivé dans le noyau.
settings-plugins-card-no-sandbox-seccomp = rox ne peut pas l'isoler sur ce système : le noyau ne sait pas filtrer ce qu'un programme lui demande.
settings-plugins-card-no-sandbox-failed = rox n'a pas pu l'isoler : { $error }. Jusqu'à ce que rox quitte, l'activer le lance ainsi.
settings-plugins-card-asks = Il demande
settings-plugins-card-ask-network = Le réseau
settings-plugins-card-ask-network-note = N'importe quel ordinateur, sur internet, sur votre réseau local ou celui-ci. Votre bureau et son bus de session restent hors de portée.
settings-plugins-card-ask-library = Les dossiers de votre bibliothèque
settings-plugins-card-ask-folders = Vos dossiers : { $folders }
settings-plugins-card-ask-read-note = En lecture seule : il ne peut pas les modifier.
settings-plugins-card-ask-interpreter = Son interpréteur, hors des dossiers du système
settings-plugins-card-ask-interpreter-note = Pour le lire et l'exécuter : { $paths }
settings-plugins-card-gaps = Le noyau de ce système ne peut pas l'empêcher de
settings-plugins-card-gap-signals = Envoyer des signaux à rox et à vos autres programmes
settings-plugins-card-gap-truncate = Vider des fichiers que vous pouvez modifier
settings-plugins-card-gets = Il aura accès à
settings-plugins-card-gets-loose = De rox, il reçoit aussi
settings-plugins-card-gets-signals = Les signaux de la musique et la position de lecture
settings-plugins-card-gets-pointer = Votre pointeur, quand il est sur son image : mouvements, clics et défilements
settings-plugins-card-gets-wanted = Des signaux qu'il demande à rox de tirer de la musique
settings-plugins-card-gets-wanted-note = Des mesures comme les basses, le niveau ou une grosse caisse. rox propose d'ajouter ceux que vous n'avez pas et n'ajoute rien sans votre accord.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } signal
   *[other] { $count } signaux
}
settings-plugins-card-gets-palette = Les couleurs de votre thème
settings-plugins-card-gets-palette-note = Elles suivent la pochette quand les couleurs du morceau sont actives.
settings-plugins-card-gets-cover = La pochette du morceau en cours
settings-plugins-card-gets-spectrum = Le spectre de la musique et le tempo du morceau en cours
settings-plugins-card-gets-spectrum-note = Le volume de chaque fréquence, jamais le son lui-même. Le tempo vient des tags du morceau ou de l'analyse de rox.
settings-plugins-card-gets-tags = Les tags du morceau en cours
settings-plugins-card-gets-tags-note = Titre, artiste, album, artiste de l'album, genre, date, numéros de piste et de disque, et durée.
settings-plugins-card-adds = Ce qu'il ajoute à rox
settings-plugins-card-adds-source = Une source à parcourir et à écouter
settings-plugins-card-adds-source-note = { $label } : rox la parcourt, la recherche, la synchronise et la lit par le plugin.
settings-plugins-card-adds-scrobbles = Le scrobbling de ce qu'il joue
settings-plugins-card-adds-scrobbles-note = Vers vos services de scrobbling, tant que Scrobbler les écoutes est actif pour lui.
settings-plugins-card-adds-lyrics = Des paroles pour ses pistes
settings-plugins-card-adds-lyrics-note = rox ne les demande qu'une fois que vous les activez.
settings-plugins-card-adds-favourites = Des favoris sur son service
settings-plugins-card-adds-favourites-note = Un cœur sur l'une de ses pistes la met aussi en favori là-bas, une fois que vous activez Synchroniser les favoris.
settings-plugins-card-adds-ratings = Des notes sur son service
settings-plugins-card-adds-ratings-note = Ses pistes affichent la note que son service garde, et une note que vous leur donnez y est enregistrée.
settings-plugins-card-adds-plays = Des écoutes sur son service
settings-plugins-card-adds-plays-note = Il est prévenu quand une de ses pistes démarre et quand elle compte comme une écoute, tant que Scrobbler les écoutes est actif pour lui.
settings-plugins-card-adds-play-counts = Des compteurs d'écoutes de son service
settings-plugins-card-adds-play-counts-note = Ses pistes affichent combien de fois son service les a jouées et quand pour la dernière fois, à la place du compte de rox. L'historique et les statistiques gardent les écoutes de rox.
settings-plugins-card-adds-playlists = Des playlists sur son service
settings-plugins-card-adds-playlists-note-read-only = Les playlists de son service apparaissent dans Playlists pour les écouter. rox ne les modifie pas.
settings-plugins-card-adds-playlists-note = Les playlists de son service apparaissent dans Playlists, et ces modifications faites dans rox y sont envoyées : { $edits }
settings-plugins-card-playlists-create = créer des playlists
settings-plugins-card-playlists-rename = renommer
settings-plugins-card-playlists-items = modifier leurs pistes
settings-plugins-card-playlists-delete = supprimer
settings-plugins-card-adds-actions = Des entrées dans les menus de rox
settings-plugins-card-adds-panels = Des panneaux dans Ajouter un panneau
settings-plugins-card-adds-panels-note = { $panels }, faits des panneaux de rox
settings-plugins-card-panel-runs = Commandes que { $panel } peut lancer
settings-plugins-card-adds-providers = Pour toute piste de votre bibliothèque : { $domains }
settings-plugins-card-adds-providers-note = rox ne demande qu'une fois que vous activez chacun.
settings-plugins-card-programs = Programmes qu'il utilise
settings-plugins-card-program-found = Trouvé sur cet ordinateur
settings-plugins-card-program-missing = Absent du PATH de cet ordinateur
settings-plugins-card-starts-as = Le lance ainsi
settings-plugins-card-grant-signals = Signaux de la musique
settings-plugins-card-grant-pointer = Pointeur
settings-plugins-card-grant-wanted = Signaux à tirer de la musique
settings-plugins-card-grant-palette = Couleurs du thème
settings-plugins-card-grant-cover = Pochette
settings-plugins-card-grant-spectrum = Spectre et tempo
settings-plugins-card-grant-tags = Tags du morceau
settings-plugins-card-grant-network = Réseau
settings-plugins-card-grant-library = Dossiers de la bibliothèque
settings-plugins-card-grant-folders = Vos dossiers
settings-plugins-card-changed = Modifié depuis la dernière activation
settings-plugins-card-unchanged = Le manifeste n'a pas changé. Des fichiers du plugin ont changé.
settings-plugins-change-entry = Démarre autrement
settings-plugins-switch-on = Activer
settings-plugins-remove-title = Retirer « { $name } » ?
settings-plugins-remove-body = Ses morceaux, ses collections synchronisées et ses réglages disparaissent, et il est désactivé. Il reste installé et listé ici.
settings-plugins-remove-body-missing = Ses morceaux, ses collections synchronisées et ses réglages disparaissent. Il n'est déjà plus dans le dossier des plugins, il n'apparaîtra donc plus ici.
settings-plugins-remove-tip = Retirer ses morceaux et ses réglages, et le désactiver
settings-plugins-remove-missing-tip = Retirer ses morceaux et ses réglages
settings-plugins-uninstall = Désinstaller
settings-plugins-uninstall-tip = Désinstaller et mettre ses fichiers à la corbeille du système
settings-plugins-uninstall-title = Désinstaller « { $name } » ?
settings-plugins-uninstall-body = Ses morceaux, ses collections synchronisées et ses réglages disparaissent, et son dossier va à la corbeille du système.
settings-plugins-uninstall-package-body = Ses morceaux, ses collections synchronisées et ses réglages disparaissent, et son fichier .roxp va à la corbeille du système.
settings-plugins-uninstall-data = Les fichiers qu'il a enregistrés restent dans { $path }.
settings-plugins-uninstall-failed = Ses fichiers n'ont pas pu être mis à la corbeille, il est donc toujours installé
settings-plugins-renderers-intro = Un moteur de rendu est un fichier .roxr dans le dossier des moteurs de rendu, ou un dossier pendant que vous l'écrivez. Il dessine dans un panneau Moteur de rendu, une cible de rendu ou le fond. Rien ne s'y exécute avant que vous l'activiez, et ensuite seulement tant qu'il est à l'écran
settings-plugins-renderers-empty = Aucun moteur de rendu pour l'instant. Installez un .roxr, ou déposez le dossier d'un moteur de rendu dans le dossier des moteurs de rendu
settings-plugins-renderers-guide = Guide des moteurs de rendu
settings-plugins-card-unchanged-renderer = Le manifeste n'a pas changé. Des fichiers du moteur de rendu ont changé.
settings-plugins-card-sandbox-changed = Ce que rox peut imposer sur ce système a changé depuis la dernière fois que vous l'avez activé.
settings-plugins-card-interpreter-moved = Son interpréteur se trouve à un autre chemin que la dernière fois que vous l'avez activé.
settings-plugins-card-kind-renderer = Moteur de rendu
settings-plugins-card-kind-plugin = Plugin
settings-plugins-card-kind-plugin-roles = Plugin : { $roles }
settings-plugins-card-role-source = Source
settings-plugins-card-role-panels = Panneaux
settings-plugins-card-role-providers = Fournisseurs
settings-plugins-card-more = Plus
settings-plugins-card-less = Moins
settings-plugins-card-mark-new = Nouveau
settings-plugins-card-mark-removed = Retiré
settings-plugins-card-mark-changed = Modifié
settings-plugins-card-why-manifest = Son manifeste a changé, mais pas dans ce qu'il demande : sa description, sa version ou un autre détail.
settings-plugins-change-capability = Capacité : { $name }
settings-plugins-change-program-item = Programme : { $program }
settings-plugins-change-scrobble = Scrobbler ce qu'il joue
settings-plugins-change-action = Action : { $label }
settings-plugins-change-offers = Propose { $domain } pour votre bibliothèque
settings-plugins-change-unconfined = S'exécuter hors du bac à sable
settings-plugins-folder-music = Musique
settings-plugins-folder-pictures = Images
settings-plugins-folder-videos = Vidéos
settings-plugins-folder-documents = Documents
settings-plugins-folder-downloads = Téléchargements
settings-plugins-tier-unconfined = Non isolé
settings-plugins-tier-sandboxed = Dans un bac à sable
settings-plugins-tier-sandboxed-asks = Dans un bac à sable, demande { $what }
settings-plugins-tier-not-here = Pas de bac à sable sur ce système
settings-plugins-tier-asks = Demande { $what }
settings-plugins-tier-network = le réseau
settings-plugins-tier-library = votre bibliothèque
settings-plugins-standing-sandbox-changed = Désactivé : l'isolation a changé
settings-plugins-card-ask-hosts = { $count ->
    [one] Accès au réseau pour cette adresse seulement
   *[other] Accès au réseau pour ces adresses seulement
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } adresse
   *[other] { $count } adresses
}
settings-plugins-card-host-line = { $host } : { $about }
settings-plugins-card-host-wildcard = toute adresse du type nom.{ $parent }
settings-plugins-card-host-private = un ordinateur de votre propre réseau
settings-plugins-card-host-plain = HTTP simple, non chiffré
settings-plugins-card-gap-hosts = Joindre des adresses qu'il ne nomme pas : ce système ne peut pas lui donner un réseau à lui
settings-plugins-card-gap-store = Lire tout ce qui se trouve dans /nix/store, y compris les dotfiles que Home Manager y garde : rox n'a pas pu demander à Nix quels programmes sont installés
settings-plugins-card-gaps-windows = Windows ne peut pas l'empêcher de
settings-plugins-card-gaps-system = Ce système ne peut pas l'empêcher de
settings-plugins-card-gap-registry-windows = Lire le registre, où Windows et vos programmes gardent leurs réglages
settings-plugins-card-gap-drives-windows = Lire et modifier tout ce qui se trouve sur un lecteur formaté en FAT ou exFAT, comme beaucoup de clés USB et de cartes mémoire
settings-plugins-card-ask-network-note-windows = N'importe quel ordinateur sur internet ou sur votre réseau local. Les programmes de cet ordinateur et votre bureau restent hors de portée.
settings-plugins-card-no-sandbox-permissions-windows = rox ne peut pas l'isoler sur ce système : le dossier de données de rox se trouve sur un lecteur qui ne garde pas de permissions, comme FAT ou exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox ne peut pas l'isoler sur ce système : le dossier de données de rox se trouve sur un lecteur réseau.
settings-plugins-card-ask-picked = Un dossier que vous choisissez dans ses réglages
settings-plugins-card-ask-picked-note = { $fields }. En lecture seule : il ne peut pas modifier le dossier. En choisir un autre sur la page Plugins le redémarre avec celui-là.
settings-plugins-card-grant-hosts = Adresses qu'il joint
settings-plugins-card-grant-picked = Un dossier de votre choix
settings-plugins-card-now-sandboxed = Tourne désormais dans le bac à sable. Vous l'avez activé quand les plugins tournaient avec vos droits.
settings-plugins-tier-hosts = { $count ->
    [one] une adresse
   *[other] { $count } adresses
}
settings-plugins-tier-picked = un dossier de votre choix
settings-plugins-card-sends-listed = Ce qu'il pourrait y envoyer : { $what }.
settings-plugins-card-sends-any = Ce qu'il pourrait envoyer à n'importe quel ordinateur : { $what }.
settings-plugins-card-sends-join = {" ; "}
settings-plugins-card-sends-library = le contenu des dossiers de votre bibliothèque
settings-plugins-card-sends-folders = { $count ->
    [one] le contenu de votre dossier { $folders }
   *[other] le contenu de vos dossiers { $folders }
}
settings-plugins-card-sends-picked = le contenu du dossier que vous choisissez dans ses réglages
settings-plugins-card-sends-settings = ce que vous définissez dans ses réglages sur la page Plugins
settings-plugins-card-sends-settings-secret = ce que vous définissez dans ses réglages sur la page Plugins, y compris les mots de passe que vous y saisissez
settings-plugins-card-sends-browsing = ce que vous ouvrez, cherchez, écoutez et gardez dans { $name }
settings-plugins-card-sends-unknown = l'artiste et le titre des morceaux absents de votre bibliothèque que rox cherche dans { $name }
settings-plugins-card-sends-action-params = ce que vous remplissez en lançant les entrées de menu qu'il ajoute
settings-plugins-card-sends-lyrics = l'artiste, le titre, l'album et la durée des morceaux dont rox cherche les paroles, tant que son interrupteur Paroles est activé
settings-plugins-card-sends-tags = l'artiste, le titre, l'album et la durée des morceaux dont vous cherchez les tags, tant que son interrupteur Recherche de tags est activé
settings-plugins-card-sends-artists = les artistes qu'affiche un panneau biographie, tant que son interrupteur Infos sur l'artiste est activé
settings-plugins-card-sends-cover = la pochette du morceau en cours
settings-plugins-card-sends-signals = les signaux de la musique et la position de lecture
settings-plugins-card-sends-spectrum = le spectre de la musique et le tempo du morceau en cours
settings-plugins-card-sends-playing-tags = les tags du morceau en cours
settings-plugins-card-sends-palette = les couleurs de votre thème
settings-plugins-card-sends-pointer = votre pointeur sur son image
settings-plugins-card-sends-paths = les chemins de ses propres dossiers, qui peuvent montrer votre nom d'utilisateur
settings-plugins-refused-title = Il a tenté de joindre des adresses qui lui sont interdites
settings-plugins-refused-undeclared = { $target } : son manifeste ne le nomme pas
settings-plugins-refused-not-plain = { $target } : déclaré pour HTTPS, demandé en HTTP simple
settings-plugins-refused-private = { $target } : mène à un ordinateur de votre propre réseau
settings-plugins-refused-special = { $target } : mène à cet ordinateur ou à une adresse réservée
settings-plugins-refused-unresolved = { $target } : le nom ne se résout pas
settings-plugins-picked-granted = Le bac à sable le laisse lire { $path }, et rien à côté.
settings-plugins-picked-unset = Aucun dossier choisi, il n'en lit donc aucun.
settings-plugins-picked-relative = Non accordé : écrivez le chemin complet du dossier.
settings-plugins-picked-missing = Non accordé : il n'y a pas de dossier à ce chemin.
settings-plugins-picked-too-wide = Non accordé : c'est votre dossier personnel, un dossier au-dessus, ou les données de rox.
settings-plugins-renderers-unsandboxed-platform = Ici, les moteurs de rendu s'exécutent comme des programmes avec vos droits : rox n'a pas de bac à sable pour eux sur ce système.
settings-plugins-renderers-unsandboxed-kernel = Ici, les moteurs de rendu s'exécutent comme des programmes avec vos droits : le bac à sable de rox a besoin de Landlock, et ce noyau ne l'a pas.
settings-plugins-renderers-unsandboxed-off = Ici, les moteurs de rendu s'exécutent comme des programmes avec vos droits : le bac à sable de rox a besoin de Landlock, et il est désactivé dans le noyau.
settings-plugins-renderers-unsandboxed-seccomp = Ici, les moteurs de rendu s'exécutent comme des programmes avec vos droits : le bac à sable de rox a besoin d'un noyau qui filtre ce qu'un programme lui demande, et celui-ci ne le peut pas.
settings-plugins-renderers-unsandboxed-failed = Les moteurs de rendu s'exécutent comme des programmes avec vos droits jusqu'à ce que vous quittiez rox : le bac à sable n'a pas pu être mis en place. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Ici, les moteurs de rendu s'exécutent comme des programmes avec vos droits : le dossier de données de rox se trouve sur un lecteur qui ne garde pas de permissions, comme FAT ou exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Ici, les moteurs de rendu s'exécutent comme des programmes avec vos droits : le dossier de données de rox se trouve sur un lecteur réseau.
settings-plugins-renderer-failed-title = Ce moteur de rendu ne peut pas s'exécuter
settings-plugins-renderer-developer = Mode développeur : jusqu'à ce que vous quittiez rox, une modification du dossier de ce moteur de rendu est approuvée d'elle-même. Une modification de son manifeste le désactive toujours
settings-plugins-remove-renderer-body-missing = Ses réglages disparaissent. Il n'est déjà plus dans le dossier des moteurs de rendu, il n'apparaîtra donc plus ici.
settings-plugins-remove-renderer-missing-tip = Retirer ses réglages
settings-plugins-uninstall-renderer-body = Ses réglages et son cache disparaissent, et son dossier va à la corbeille du système. Les panneaux et cibles de rendu qui l'utilisent ne dessinent plus rien.
settings-plugins-uninstall-renderer-package-body = Ses réglages et son cache disparaissent, et son fichier .roxr va à la corbeille du système. Les panneaux et cibles de rendu qui l'utilisent ne dessinent plus rien.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Prendre une empreinte du son et demander à acoustid.org de quel enregistrement il s'agit ; le bouton d'identification de la comparaison de métadonnées trouve la sortie d'un fichier dont les tags sont trop faux pour être cherchés
settings-providers-acoustid-key = Clé AcoustID
settings-providers-acoustid-key-hint = Facultatif ; cette version embarque sa propre clé
settings-providers-acoustid-key-placeholder = Clé d'application
settings-providers-artist = Last.fm
    .description = Récupérer biographies, statistiques et artistes proches pour le panneau biographie, avec un portrait depuis Deezer ; tout est gardé dans le dossier de données et se lit hors ligne ensuite
settings-providers-deezer = Deezer
    .description = Chercher des pochettes sur Deezer, jusqu'à 1000 pixels
settings-providers-itunes = iTunes
    .description = Chercher des pochettes sur iTunes ; la recherche de l'éditeur de pochette montre les résultats à choisir avant de définir
settings-providers-lastfm-art = Last.fm
    .description = Chercher des pochettes sur Last.fm
settings-providers-suggest-covers = Suggérer les pochettes manquantes
    .description = Activé, rox va en ligne pendant la lecture : quand un panneau Pochette montre une piste dont l'album n'a pas de pochette, il envoie l'artiste et le titre de l'album aux services ci-dessus et affiche la correspondance la plus proche, estompée. Rien n'est enregistré tant que tu ne l'as pas confirmée. Désactivé, le panneau ne cherche que lorsque tu le demandes
settings-providers-lrclib = LRCLIB
    .description = Récupérer les paroles manquantes sur lrclib.net, synchronisées quand elles existent
settings-providers-lyrics-intro = Les paroles ne sont cherchées en ligne que lorsque tu les demandes, sauf si « Chercher au début d'une piste » est activé
settings-providers-lyrics-on-start = Chercher au début d'une piste
    .description = Activé, rox va en ligne pendant la lecture : chaque fois qu'une piste sans paroles commence, il les cherche et enregistre une correspondance sûre, même sans panneau Paroles ouvert. Désactivé, la lecture ne cherche jamais de paroles
settings-providers-musicbrainz = MusicBrainz
    .description = Chercher les tags sur musicbrainz.org ; la recherche du panneau métadonnées montre les résultats à confirmer champ par champ avant écriture
settings-providers-save-lyrics = Enregistrer les paroles récupérées
    .description = Où va une feuille récupérée : le dossier de données de rox, qui garde la bibliothèque propre, un .lrc à côté de la piste, ou le tag intégré
settings-providers-save-lyrics-data-folder = Dossier de données
settings-providers-save-lyrics-sidecar = Fichier voisin
settings-providers-save-lyrics-tag = Tag
settings-providers-section-artist = Artiste
settings-providers-section-cover-art = Pochettes
settings-providers-section-lyrics = Paroles
settings-providers-section-metadata = Métadonnées

## Settings: shader
settings-shader-backdrop-all-windows = Toutes les fenêtres
    .description = Ombrer le fond de chaque fenêtre : réglages, éditeurs, dialogues, panneaux détachés. Désactivé, il s'en tient aux fenêtres de l'espace de travail
settings-shader-backdrop-enabled = Shader de fond
    .description = Faire tourner un shader WGSL réactif à la musique sur le fond de pochette, sous chaque panneau. Il fait partie de l'espace de travail, donc il voyage avec l'habillage
settings-shader-backdrop-fallback-name = Fond
settings-shader-backdrop-run-idle = Continuer au repos
    .description = Continuer à dessiner quand rien ne joue. L'animation reste figée dans les deux cas
settings-shader-compile-error-title = Ce shader n'a pas compilé
settings-shader-unread-title = Le fichier de ce shader n'a pas pu être lu
settings-shader-eject-error-title = Ce shader n'a pas pu être enregistré comme fichier
settings-shader-image-error-title = Une image de ce shader n'a pas pu être chargée
settings-shader-unapproved-title = Ce shader attend une approbation
settings-shader-unapproved-note = Choisis { shader-edit-here } ci-dessus pour le lire. { workspace-dialog-approve-apply } dans l'éditeur l'approuve et le lance.
settings-shader-legacy-note = Sans aucune route, les signaux remplissent les emplacements dans leur ordre d'ajout : le premier signal dans l'emplacement 0, le deuxième dans le 1, et ainsi de suite. La première route que tu ajoutes prend en charge toute la correspondance.
settings-shader-overlay-enabled = Shader de surcouche
    .description = Faire tourner un shader WGSL réactif à la musique sur toute la fenêtre. Seuls les shaders qui laissent l'application utilisable en dessous sont proposés
settings-shader-scene-covers-window = Ce shader est une scène, il couvre donc la fenêtre au lieu de dessiner par-dessus. Il vient d'un lot ou d'une ancienne config ; la liste ci-dessus ne propose que des shaders qui laissent l'application utilisable.
settings-shader-screen-all-windows = Toutes les fenêtres
    .description = Ombrer aussi les fenêtres enfants : réglages, statistiques, égaliseur, panneaux détachés. Le compte à rebours de retour arrière reste sans ombrage dans les deux cas
settings-shader-screen-fallback-name = Écran
settings-shader-screen-run-idle = Continuer au repos
    .description = Continuer à dessiner quand rien ne joue. L'animation reste figée dans les deux cas. Un shader qui lit la souris suit le curseur même quand la musique est à l'arrêt, sans ce réglage ; il s'arrête juste quelques secondes après le pointeur
settings-shader-section-backdrop = Shader de fond
settings-shader-section-overlay = Shader de surcouche
settings-shader-signals-block = Signaux
    .description = Le signal partagé que suit chacun des seize emplacements du shader
settings-shader-slots-block = Emplacements
    .description = Chaque emplacement tel que le shader le reçoit ; les emplacements sans route sont des boutons réglés à la main

## Settings: sources

settings-sources-section-stations = Stations de radio
settings-sources-stations-find = Trouver des stations...
settings-sources-stations-import = Importer des stations...
settings-sources-stations-intro = Collez l'URL d'un flux et appuyez sur Entrée ou Ajouter. Une station sans nom affiche son URL
settings-sources-stations-name-placeholder = Nom (facultatif)
settings-sources-stations-none = Aucune station pour l'instant
settings-sources-stations-url-placeholder = URL du flux

## Settings: storage
settings-storage-artist-images = Images d'artistes
    .description = Portraits, bannières et biographies récupérés pour les vues artiste (artists/) ; ceux qu'on efface sont récupérés à nouveau à la prochaine ouverture d'une vue
settings-storage-backups = Sauvegardes
    .description = Copies de tes réglages et de ta bibliothèque que rox fait avant qu'une mise à jour les modifie (backup/), un dossier pour chaque version depuis laquelle il s'est mis à jour. Supprime un dossier quand tu ne comptes plus revenir à cette version
settings-storage-catalog = Catalogue
    .description = L'index de pistes que construisent les analyses : une ligne par piste avec ses tags, les détails de son fichier et ses plages cue, dans library.db
settings-storage-cover-thumbnails = Vignettes de pochettes
    .description = Petites pochettes gardées après leur premier rendu (thumbs.db) ; celles qu'on efface se reconstruisent quand elles reviennent à l'écran
settings-storage-listening-history = Historique d'écoute
    .description = Chaque lecture dont la bibliothèque garde trace, les siennes et tout ce qu'un import Last.fm a ramené. C'est ce qui alimente la colonne des lectures, la fenêtre des statistiques, le panneau d'historique et toute playlist intelligente triée sur les lectures
settings-storage-logs = Journaux
    .description = Ce que chaque session écrit pour les rapports de bug (logs/rox.log), avec rotation à une taille plafond pour qu'il ne grossisse jamais
settings-storage-looks-layouts = Habillages et dispositions
    .description = L'habillage qu'utilise l'application (workspace.json) avec tes espaces de travail enregistrés et les fichiers de shader extraits à côté. Petit, et chaque octet est quelque chose que tu as réglé
settings-storage-lyrics = Paroles
    .description = Feuilles récupérées et modifiées gardées dans le magasin de l'application (lyrics/), pour que les dossiers de bibliothèque restent propres
settings-storage-measured-tempos = Tempos mesurés
    .description = Les tempos que rox a comptés depuis l'audio, pour les pistes dont les tags n'en ont pas ; les chiffres des tags ne sont pas touchés. Effacer remet ces pistes sur la liste d'Analyser les manquants dans la page Bibliothèque, pour qu'un meilleur comptage des temps puisse remplacer les chiffres écrits par une passe plus ancienne
settings-storage-model-fallback-this = Ce modèle
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Poids des modèles
    .description = Les modèles téléchargés pour l'analyse acoustique (models/). La page Modèles ML est là où on les récupère et les supprime, une ligne par modèle
settings-storage-ffmpeg = FFmpeg
    .description = Le FFmpeg que rox a téléchargé pour convertir des fichiers et lire des pochettes vidéo (programs/)
settings-storage-models-empty = Modèles
    .description = Rien n'a encore décrit la bibliothèque. Activer l'analyse acoustique sur la page Bibliothèque remplit cette section, et chaque modèle qui a tourné y a sa ligne
settings-storage-music-files = Fichiers de musique
    .description = Ce que contiennent les dossiers analysés ; les fichiers restent où ils sont
settings-storage-none = Aucun
settings-storage-playlists-history = Playlists et historique
    .description = Tes playlists et ce qu'elles contiennent, ce que tu as joué, et les notes de genre de la bibliothèque. Tout ça est petit à côté du reste de library.db
settings-storage-reclaimable = Espace récupérable
    .description = Des pages dans library.db que les suppressions ont laissées derrière elles. Les nouvelles écritures les remplissent, donc le fichier arrête de grossir avant de rétrécir
    .keywords = compacter reduire nettoyer base
settings-storage-section-acoustic = Descriptions acoustiques
settings-storage-section-app-data = Données de l'application
settings-storage-section-caches = Caches
settings-storage-section-diagnostics = Diagnostics
settings-storage-section-library = Bibliothèque
settings-storage-section-tempo = Tempo
settings-storage-vectors = Vecteurs
    .description = Ce que pèsent toutes les descriptions dans library.db. Sur une bibliothèque déjà passée par l'analyse, c'est l'essentiel du fichier, quelques kilo-octets par piste contre quelques centaines d'octets de tags
settings-storage-waveforms = Formes d'onde
    .description = La barre de crêtes de chaque piste, gardée après sa première écoute ; celles qu'on efface se redécodent à la lecture suivante

## Settings: workspace
settings-workspace-apply-failed = Impossible d'appliquer { $name }
settings-workspace-assets-add-failed = Impossible d'ajouter { $file }
settings-workspace-assets-adding = Ajout en cours...
settings-workspace-assets-font-too-large = Cette police dépasse { $size } Mo, le maximum que rox charge
settings-workspace-assets-hint = Les fichiers enregistrés et exportés avec l'espace de travail. Les shaders y lisent leurs images, et une police ajoutée ici rejoint la liste des polices de la page Apparence
settings-workspace-assets-kind-font = Polices
settings-workspace-assets-kind-image = Images
settings-workspace-assets-reveal = Afficher le dossier
settings-workspace-assets-too-many-fonts = Cet espace de travail a déjà autant de polices que rox en charge
settings-workspace-assets-unknown-kind = Un espace de travail peut contenir ici des images et des polices (TTF, OTF). Un SVG va dans la section Icônes, à la place d'une icône intégrée
settings-workspace-icons-doesnt-parse = { $file } ne se lit pas comme un SVG
settings-workspace-icons-embeds-image = { $file } contient une image, et une icône ne peut pas en contenir
settings-workspace-icons-edit = Modifier les icônes
settings-workspace-icons-filter = Filtrer les icônes
settings-workspace-icons-hint = Dessiner n'importe quelle icône intégrée à partir de votre propre SVG. Enregistrer ou exporter l'espace de travail l'inclut
settings-workspace-icons-none = Aucune icône ne correspond
settings-workspace-icons-none-replaced = Aucune icône remplacée
settings-workspace-icons-not-replaceable = { $name } n'est pas une icône qu'un espace de travail peut remplacer
settings-workspace-icons-not-svg = { $file } n'est pas un fichier .svg
settings-workspace-icons-off = Icônes de l'espace de travail est désactivé dans Apparence. En dehors de cette page, rox dessine les icônes intégrées
settings-workspace-icons-replace = Remplacer
settings-workspace-icons-replaced = Remplacées
settings-workspace-icons-reset = Rétablir
settings-workspace-icons-too-large = { $file } dépasse { $kib } Kio
settings-workspace-icons-unreadable = Impossible de lire { $file } : { $reason }
settings-workspace-icons-unsaved = Impossible de garder { $file } : { $reason }
settings-workspace-card-author = Auteur
settings-workspace-card-author-placeholder = Qui l'a fait
settings-workspace-card-created = Créé le { $date }
settings-workspace-card-created-updated = Créé le { $created }, mis à jour le { $updated }
settings-workspace-card-description = Description
settings-workspace-card-description-placeholder = Ce que vise l'habillage
settings-workspace-card-empty = Cet espace de travail n'a pas de fiche
settings-workspace-card-forked = Basé sur { $name }
settings-workspace-card-forked-by = Basé sur { $name } par { $author }
settings-workspace-card-hint = La fiche est stockée dans le fichier, donc ceux avec qui tu partages cet habillage la voient
settings-workspace-card-license = Licence
settings-workspace-card-license-placeholder = Les conditions de partage
settings-workspace-card-save = Enregistrer la fiche
settings-workspace-card-updated = Mis à jour le { $date }
settings-workspace-card-version = Version
settings-workspace-card-version-placeholder = Ta propre version, comme tu comptes
settings-workspace-card-website = Site web
settings-workspace-card-website-placeholder = Où le trouver
settings-workspace-composition-closed = La fenêtre de l'espace de travail est fermée
settings-workspace-composition-hint = Survolez une ligne pour l'entourer dans la fenêtre.
composition-window-title = Composition
icons-window-title = Icônes
composition-convert-title = Convertir en canevas
composition-convert-body = Place la disposition de cette fenêtre sur un canevas, en une seule grille ou avec chaque groupe d'onglets comme élément à part, pour la déplacer, la redimensionner et la superposer parmi des images, du texte, des shaders et des cibles de rendu. Les panneaux restent identiques tant que vous ne commencez pas à les agencer.
composition-convert-undo = Impossible d'annuler. Pour garder cette disposition telle quelle, enregistrez-la d'abord : Espace de travail, puis Enregistrer la disposition.
composition-convert-button = Convertir...
composition-convert-done = Cette fenêtre est déjà un canevas, et ses éléments s'agencent en mode conception.
composition-convert-empty = Cette fenêtre n'a pas encore de panneaux, il n'y a donc rien à convertir.
settings-workspace-empty = Aucun espace de travail pour l'instant
settings-workspace-global-presets-empty = Aucun préréglage global pour l'instant
settings-workspace-global-presets-hint = Les préréglages de panneau enregistrés en global. Tous les espaces de travail les listent, et leurs shaders voyagent avec eux
settings-workspace-heavy = Fait { $size } Mo une fois décompressé, plus que la plupart des habillages
settings-workspace-hint = Un espace de travail est un habillage entier : dispositions, palette, apparence. En appliquer un remplace les trois
settings-workspace-import-failed = Impossible d'importer { $file }
settings-workspace-layout-name-placeholder = Nom de la disposition
settings-workspace-layouts-empty = Aucune disposition pour l'instant
settings-workspace-layouts-hint = Principale et mini sont les deux entre lesquelles bascule le bouton mini-lecteur de la barre de menus. Une disposition avec Taille de fenêtre rend à la fenêtre la taille qu'elle avait en la quittant
settings-workspace-name-placeholder = Nom de l'espace de travail
settings-workspace-panel-preset-unknown-kind = Panneau inconnu
settings-workspace-panel-presets-empty = Aucun préréglage de panneau pour l'instant
settings-workspace-panel-presets-hint-after = dans n'importe quel menu de panneau. Ils ne valent que pour cet espace de travail ; un autre espace ne les aura pas.
settings-workspace-panel-presets-hint-before = Un panneau configuré chacun, enregistré depuis le menu d'un panneau et récupéré depuis
settings-workspace-role-mini = Mini
settings-workspace-role-primary = Principale
settings-workspace-role-size = Taille de fenêtre
settings-workspace-section-assets = Fichiers
settings-workspace-section-composition = Composition
settings-workspace-section-global-presets = Préréglages globaux
settings-workspace-section-icons = Icônes
settings-workspace-section-layouts = Dispositions
settings-workspace-section-panel-presets = Préréglages de panneau
settings-workspace-section-workspaces = Espaces de travail
settings-workspace-tree-empty-slot = Emplacement vide
settings-workspace-tree-split = { $axis ->
        [rows] Lignes
       *[columns] Colonnes
    }
settings-workspace-tree-split-placed = { $place ->
        [top] En haut
        [middle] Milieu
        [bottom] En bas
        [left] Gauche
        [right] Droite
        [row] Ligne { $n }
       *[column] Colonne { $n }
    } : { $axis ->
        [rows] lignes
       *[columns] colonnes
    }
settings-workspace-tree-tabs = Onglets
settings-workspace-tree-tabs-showing = Onglets, { $name } affiché
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Analyse acoustique
settings-analyze-nothing-scanned = Aucune piste analysée à traiter pour l'instant
settings-common-active = Actif
settings-common-add = Ajouter
settings-common-analyze-missing = Analyser les manquants
settings-common-built-in = Intégré
settings-common-cancel = Annuler
settings-common-clear = Effacer
settings-common-copy = Copier
settings-common-database = Base de données
settings-common-delete = Supprimer
settings-common-done = Terminé
settings-common-download = Télécharger
settings-common-program-folders = Dossiers de programmes
    .description = Dossiers où chercher les programmes avant le PATH, séparés comme dans le PATH. Ajoutez-y le dossier de Homebrew si les programmes installés avec lui apparaissent comme manquants
settings-common-remove = Retirer
settings-common-rescan = Réanalyser
settings-common-reveal = Afficher
settings-common-show-card = Voir sa fiche
settings-common-stop = Arrêter
settings-common-stopping = Arrêt en cours...
settings-common-tags = Tags
settings-common-tracks-count = { $count ->
    [one] { $count } piste
   *[other] { $count } pistes
}
settings-common-use = Utiliser
settings-confirm-apply-body = Ceci remplace tes dispositions, ta palette et ton apparence par celles de l'espace de travail.
settings-confirm-apply-imported-body = Il est enregistré dans tes espaces de travail. L'appliquer maintenant remplace tes dispositions, ta palette et ton apparence par les siennes.
settings-confirm-clear = Effacer
settings-confirm-clear-embeddings-body = Les descriptions partent et la place revient. Les retrouver veut dire relancer la passe d'analyse sur chaque piste de la bibliothèque.
settings-confirm-clear-embeddings-title = Effacer ce que « { $model } » a décrit ?
settings-confirm-clear-measured-bpm-body = Chaque tempo trouvé par rox repasse à non mesuré ; les chiffres des tags de tes fichiers restent. Les retrouver veut dire relancer la passe de tempo sur chacune de ces pistes.
settings-confirm-clear-measured-bpm-title = Effacer les tempos mesurés ?
settings-confirm-intake = Redéfinir
settings-confirm-intake-body = Les dates d'arrivée de ta bibliothèque sont remplacées et ne peuvent pas être récupérées. Les dates de modification ont pu changer depuis l'ajout d'une piste, donc un fichier noté ou tagué plus tard peut recevoir une date plus récente.
settings-confirm-intake-title = Redéfinir la date d'arrivée de toutes les pistes ?
settings-confirm-overwrite-workspace-body = Ceci remplace l'espace de travail enregistré par l'état actuel.
settings-confirm-overwrite-workspace-title = Écraser l'espace de travail « { $name } » ?
settings-confirm-remove-subsonic-body = Les identifiants sont oubliés et ses pistes quittent la bibliothèque. Les retrouver veut dire se reconnecter et resynchroniser ; le désactiver les garde plutôt.
settings-confirm-remove-subsonic-title = Retirer « { $name } » ?
settings-library-remove-folder-body = Le dossier et ses pistes quittent la bibliothèque, et les fichiers restent sur le disque.
settings-confirm-delete-workspace-body = Ceci supprime l'espace de travail enregistré et laisse l'habillage actuel tel quel.
settings-confirm-delete-layout-body = Ceci supprime la disposition enregistrée et laisse chaque fenêtre telle quelle.
settings-confirm-delete-panel-preset-body = Ceci supprime le préréglage enregistré et laisse chaque panneau tel quel.
settings-confirm-delete-asset-body = Le fichier quitte l'espace de travail, et tout ce qui l'utilise le perd.
settings-dictionary-delete-body = Ceci supprime le téléchargement de { $size } et garde ce qu'il a déjà romanisé.
settings-ffmpeg-delete-body = Ceci supprime le téléchargement de { $size }. Il faudra ensuite un autre FFmpeg pour convertir des fichiers et lire des pochettes vidéo.
settings-mlmodels-delete-body = Ceci supprime le téléchargement de { $size } et garde les vecteurs déjà calculés.
settings-sidebar-data-folder = Dossier de données
settings-sidebar-settings-file = Fichier de réglages

## Menubar
menu-about = À propos
menu-analyze-tempo = Analyser le tempo...
menu-application = Application
menu-apply-layout = Appliquer la disposition à cette fenêtre
menu-apply-workspace = Appliquer l'espace de travail
menu-build-acoustic = Créer les vecteurs acoustiques...
menu-chat = IRC
menu-close = Fermer
menu-composition = Composition
menu-console = Console
menu-design-mode = Mode conception
menu-discord = Discord
menu-empty-window = Fenêtre vide
menu-equalizer = Égaliseur
menu-exit = Quitter
menu-fill-sort-names = Remplir les noms de tri...
menu-help = Aide
menu-pick-color = Choisir une couleur
menu-romanize-library = Romaniser la bibliothèque...
menu-download-lyrics = Télécharger les paroles manquantes...
menu-find-duplicates = Rechercher les doublons...
menu-go-to-time = Aller à un temps...
menu-tag-genres = Étiqueter les genres...
menu-health = Santé de la bibliothèque
menu-power-search = Recherche avancée
menu-quick-play = Recherche
menu-command-palette = Palette de commandes
menu-hide-menubar = Masquer la barre de menus
menu-show-menubar = Afficher la barre de menus
menu-import-workspace = Importer un espace de travail...
menu-export-workspace = Exporter l'espace de travail...
menu-browse-workspaces = Parcourir les espaces de travail...
menu-restore-earlier-layout = Restaurer une disposition antérieure
menu-earlier-layout = { $when } ({ $ago })
menu-library = Bibliothèque
menu-measure-replaygain = Mesurer le ReplayGain...
menu-new-ellipsis = Nouveau...
menu-new-window = Nouvelle fenêtre
menu-new-window-from-layout = Nouvelle fenêtre depuis une disposition
menu-new-window-from-panel = Nouvelle fenêtre depuis un panneau
menu-no-layouts = Aucune disposition
menu-no-presets = Aucun préréglage
menu-no-workspaces = Aucun espace de travail
menu-os-decorations = Décorations système
menu-overlay-shader = Shader de surcouche
menu-panel-built-in = Intégré
menu-panel-new = Nouveau...
menu-panel-no-layouts = Aucune disposition
menu-panel-no-presets = Aucun préréglage
menu-panel-no-workspaces = Aucun espace de travail
menu-panel-title = Menu
menu-panels = Panneaux
menu-panels-presets = Préréglages
menu-pause = Pause
menu-playback = Lecture
menu-remain-in-tray = Rester dans la zone de notification
menu-report-issue = Signaler un problème
menu-rescan-library = Réanalyser la bibliothèque
menu-save-layout = Enregistrer la disposition
menu-save-workspace = Enregistrer l'espace de travail
menu-section-analyze = Analyser
menu-section-app = App
menu-section-interface = Interface
menu-section-layouts = Dispositions
menu-section-maintain = Entretien
menu-section-listening = Écoute
menu-section-session = Session
menu-section-support = Assistance
menu-section-track = Piste
menu-section-sleep = Minuterie
menu-section-tuning = Réglage
menu-section-built-in-panels = Panneaux intégrés
menu-section-add-on-panels = Panneaux d'extension
menu-section-saved = Enregistrés
menu-settings = Réglages
menu-signals = Signaux
menu-song-theming = Couleurs du morceau
menu-stats = Statistiques
menu-recap = Chronologies
menu-tasks = Tâches
menu-update-available = Mise à jour disponible
menu-welcome = Bienvenue
menu-window = Fenêtre
menu-workspace = Espace de travail
menu-workspace-builtin-tag = Intégré

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Afficher { $what }
native-menu-hide = Masquer { $what }
native-menu-turn-on = Activer { $what }
native-menu-turn-off = Désactiver { $what }
native-menu-about = À propos de { $what }
native-menu-check-updates = Vérifier les mises à jour...
native-menu-show-all = Tout afficher

## Workspaces
workspace-apply-body = Ceci remplace tout l'habillage : dispositions, palette, apparence.
workspace-apply-imported-body = Il est enregistré dans tes espaces de travail. L'appliquer maintenant remplace tout l'habillage : dispositions, palette, apparence.
workspace-apply-updated-versions = Version { $from } à { $to }
workspace-apply-updated-version = Désormais version { $to }
workspace-apply-updated-body = La mise à jour est enregistrée par-dessus ta copie des Modules complémentaires. L’appliquer maintenant remplace tout le look : dispositions, palette, apparence. Restaurer le look précédent ramène celui que tu as maintenant.
workspace-applied-title = « { $name } » appliqué
workspace-restored-title = « { $name } » restauré
workspace-applied-body = Le look remplacé est gardé jusqu’à la prochaine application.
workspace-restore-previous = Restaurer le look précédent
workspace-restore-earlier-failed = Impossible de restaurer cette disposition
workspace-refreshed-title = { $name } mis à jour pour cette version
workspace-refreshed-added = Ajouté : { $names }.
workspace-refreshed-replaced = Mis à jour : { $names }.
workspace-refreshed-removed = Retiré : { $names }.
workspace-refreshed-undo = Annuler
workspace-refreshed-undo-failed = Impossible d'annuler la mise à jour
workspace-refreshed-part-colours = couleurs
workspace-refreshed-part-appearance = apparence
workspace-refreshed-part-files = fichiers
workspace-refreshed-part-icons = icônes
workspace-refreshed-part-signals = signaux
workspace-refreshed-part-backdrop-shader = shader d'arrière-plan
workspace-refreshed-part-backdrop-renderer = rendu d'arrière-plan
workspace-refreshed-part-main-layout = disposition principale
workspace-refreshed-part-mini-layout = disposition mini
workspace-refreshed-part-screen-shader = shader d'écran
settings-workspace-from-addons = Des Modules complémentaires
settings-workspace-update-available = Mise à jour disponible
settings-workspace-previous = La dernière application a remplacé { $name }. Il est gardé jusqu’à la prochaine.
settings-workspace-previous-unnamed = La dernière application a remplacé un look sans nom. Il est gardé jusqu’à la prochaine.
workspace-apply-screen-shader-named = Applique le shader de surcouche { $name } sur toute la fenêtre.
workspace-apply-screen-shader-plain = Applique un shader de surcouche sur toute la fenêtre.
workspace-apply-icons = { $count ->
    [one] Remplace une icône intégrée
   *[other] Remplace { $count } icônes intégrées
}
workspace-apply-shader-count = { $count ->
    [one] Contient { $count } shader : { $names }
   *[other] Contient { $count } shaders : { $names }
}
workspace-apply-shaders-approve-body = Les approuver les laisse tourner sur cette machine. Sans eux, il est plus sobre. Ils restent enregistrés dans l'espace de travail dans les deux cas.
workspace-apply-shaders-plain-body = Une partie de l'habillage utilise des shaders. Sans eux, il est plus sobre. Ils restent enregistrés dans l'espace de travail dans les deux cas.
workspace-byline-author = par { $author }
workspace-byline-version = version { $version }
workspace-context-add-panel = Ajouter un panneau
workspace-dialog-apply = Appliquer
workspace-dialog-apply-title = Appliquer « { $name } » ?
workspace-dialog-approve-apply = Approuver et appliquer
workspace-dialog-cancel = Annuler
workspace-dialog-close = Fermer
workspace-dialog-close-title = Fermer « { $name } » ?
workspace-dialog-convert-title = Convertir cette disposition en canevas ?
workspace-dialog-convert-one = En une seule grille
workspace-dialog-convert-one-body = En une seule grille garde la disposition telle quelle, séparations comprises, dans une grille que vous déplacez et redimensionnez d'un bloc.
workspace-dialog-convert-each = Chaque groupe comme élément
workspace-dialog-convert-each-body = Chaque groupe comme élément fait de chaque groupe d'onglets une grille à part, là où il se trouve, à déplacer, redimensionner et superposer séparément. Les séparations entre les groupes disparaissent : redimensionner l'un ne déplace plus ses voisins.
workspace-dialog-convert-body = Dans les deux cas, les panneaux restent identiques jusqu'à ce que vous les agenciez. Impossible d'annuler, alors enregistrez d'abord la disposition si vous voulez la retrouver.
workspace-convert-already = Cette fenêtre est déjà un canevas.
workspace-convert-empty = Rien à convertir : cette fenêtre n'a pas encore de panneaux.
workspace-export-body = Ces détails vont dans le fichier, donc toute personne qui l'ouvre les voit. Un espace de travail enregistré les garde aussi.
workspace-export-body-once = Ces détails vont dans le fichier, donc toute personne qui l'ouvre les voit.
workspace-export-fork = Exporter comme version dérivée
    .description = Commence avec ses propres détails et cite l'original. Désactive l'option pour garder le nom et les détails de l'original.
workspace-export-unnamed = Une version dérivée a besoin de son propre nom.
workspace-export-name = Nom
workspace-dialog-export = Exporter
workspace-dialog-layout-name-placeholder = Nom de la disposition
workspace-dialog-not-now = Pas maintenant
workspace-dialog-overwrite = Écraser
workspace-dialog-overwrite-title = Écraser « { $name } » ?
workspace-dialog-delete-title = Supprimer « { $name } » ?
workspace-dialog-remove-title = Retirer « { $name } » ?
workspace-dialog-save = Enregistrer
workspace-dialog-save-layout-title = Enregistrer la disposition
workspace-dialog-save-workspace-title = Enregistrer l'espace de travail
workspace-dialog-with-shaders = Avec les shaders
workspace-dialog-without-shaders = Sans les shaders
workspace-dialog-workspace-name-placeholder = Nom de l'espace de travail
workspace-drop-add-queue = Ajouter à la file
workspace-drop-play-now = Lire maintenant
workspace-hint-or = ou
workspace-hint-then = puis
workspace-import = Importer
workspace-launcher-hint = Ajoute ton premier panneau pour commencer, ou choisis un préréglage sous Espace de travail > Appliquer l'espace de travail
workspace-launcher-need-help = Besoin d'aide ?
workspace-launcher-open-welcome = Ouvrir la fenêtre de bienvenue
workspace-launcher-title = Une fenêtre vide
workspaces-window-title = Parcourir les espaces de travail
workspaces-window-heading = Parcourir les espaces de travail
workspaces-window-lead = Choisissez-en un pour l'appliquer. Espace de travail > Restaurer une disposition antérieure ramène ce que vous aviez.
workspaces-window-count = { $count ->
    [one] { $count } espace de travail
   *[other] { $count } espaces de travail
}
workspaces-window-shelf-all = Tous
workspaces-window-shelf-built-in = Intégrés
workspaces-window-shelf-saved = Enregistrés
workspaces-window-find-placeholder = Rechercher des espaces de travail
workspaces-window-none = Aucun espace de travail ne correspond
workspaces-window-tag-live = Utilisé
workspaces-window-export = Exporter
workspaces-window-delete = Supprimer
workspaces-window-delete-ask = Supprimer { $name } ?
workspaces-window-get-more = En obtenir plus
workspace-layout-apply-body = Ceci remplace la disposition actuelle de cette fenêtre.
workspace-layout-overwrite-body = Ceci remplace la disposition enregistrée par l'actuelle.
workspace-layout-preset-restore-failed = Le préréglage de disposition de cette fenêtre n'a pas pu être restauré, donc elle démarre vide.
workspace-layout-restore-failed = La disposition enregistrée n'a pas pu être restaurée, donc cette fenêtre démarre vide.
workspace-mini-tip-back = Retour à la disposition complète
workspace-mini-tip-shrink = Réduire au mini-lecteur
workspace-overwrite-body = Ceci remplace l'espace de travail enregistré par l'habillage actuel.
workspace-panel-locked-close-body = Ce panneau est fixé en place. Le fermer le sort de la disposition.
workspace-trash-title = { $count ->
    [one] Mettre 1 fichier à la corbeille ?
   *[other] Mettre { $count } fichiers à la corbeille ?
}
workspace-trash-body = Les fichiers mis à la corbeille quittent la bibliothèque et leurs dossiers, et y restent jusqu'à ce qu'elle soit vidée.
workspace-dialog-trash = Mettre à la corbeille
workspace-trash-done = { $count ->
    [one] 1 fichier mis à la corbeille
   *[other] { $count } fichiers mis à la corbeille
}
workspace-trash-failed = { $failed } sur { $count } n'ont pas pu être mis à la corbeille
workspace-trash-not-files = Seules les pistes qui sont un fichier à part peuvent aller à la corbeille
workspace-save-current = Enregistrer l'actuel
workspace-screen-shader-hint-before = Désactive-le à tout moment avec
workspace-workspace-restore-failed = La disposition de l'espace de travail n'a pas pu être restaurée, donc cette fenêtre démarre vide.

## Tasks window
tasks-acoustic-all-described = { $count ->
    [one] La seule piste analysée est décrite par { $label }
   *[other] Les { $count } pistes analysées sont toutes décrites par { $label }
}
tasks-acoustic-off = La description du son des pistes est désactivée dans Réglages, sous Bibliothèque
tasks-acoustic-partial = { $embedded ->
    [one] { $label } décrit { $embedded } piste analysée sur { $total }
   *[other] { $label } décrit { $embedded } pistes analysées sur { $total }
}
tasks-analyzing = Analyse { $progress }
tasks-bake-writing = Écriture des tags...
tasks-chip-count = { $count } tâches
tasks-convert-starting = Démarrage de ffmpeg...
tasks-converting = Conversion { $progress }
tasks-count-of-total = { $done } sur { $total }
tasks-embedding = Intégration { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } avec { $workers }
tasks-import-failed = Le dernier import a échoué : { $error }
tasks-import-reading = Lecture de la liste des morceaux aimés...
tasks-import-unmatched = { $count } sans correspondance dans cette bibliothèque
tasks-importing = Import { $progress }
tasks-job-acoustic = Analyse acoustique
tasks-job-convert = Convertir l'audio
tasks-job-loved-import = Morceaux aimés Last.fm
tasks-job-plays-import = Nombre d'écoutes Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Analyse de la bibliothèque
tasks-job-tempo = Analyse du tempo
tasks-last-pass-stopped = La dernière passe s'est arrêtée : { $reason }
tasks-last-run-finished = { $count ->
    [one] Dernière exécution terminée, { $count } traité
   *[other] Dernière exécution terminée, { $count } traités
}
tasks-last-run-stopped = Dernière exécution arrêtée après { $count }
tasks-library-busy = La bibliothèque est occupée
tasks-library-scanning = La bibliothèque est en cours d'analyse
tasks-measuring = Mesure { $progress }
tasks-model-downloading = Un modèle est encore en téléchargement
tasks-no-library-window = Aucune fenêtre de bibliothèque n'est ouverte, donc on ne peut pas les lancer d'ici
tasks-nothing-to-measure = Aucune piste analysée à mesurer pour l'instant
tasks-nothing-to-analyze = Aucune piste analysée à traiter pour l'instant
tasks-rg-all-gain = { $count ->
    [one] La seule piste a un gain de lecture
   *[other] Les { $count } pistes ont toutes un gain de lecture
}
tasks-rg-partial = { $missing ->
    [one] { $missing } piste sur { $total } n'a pas de gain
   *[other] { $missing } pistes sur { $total } n'ont pas de gain
}
tasks-scan-folder-count = { $count ->
    [one] { $count } dossier
   *[other] { $count } dossiers
}
tasks-scan-last-scanned = { $folders }, dernière analyse il y a { $ago }
tasks-scan-never-scanned = { $folders }, jamais analysés
tasks-scan-no-folders = Aucun dossier ajouté pour l'instant. Ajoutes-en un dans Réglages, sous Bibliothèque
tasks-start-analyze-missing = Analyser les manquants
tasks-start-measure-missing = Mesurer les manquants
tasks-start-rescan = Réanalyser
tasks-stop = Arrêter
tasks-stopping = Arrêt en cours...
tasks-tempo-all = { $count ->
    [one] La seule piste a un tempo
   *[other] Les { $count } pistes ont toutes un tempo
}
tasks-tempo-counted = { $count ->
    [one] La seule piste a un tempo
   *[other] { $count } pistes ont un tempo
}
tasks-tempo-off = Le calcul de la vitesse des pistes est désactivé dans les Réglages, sous Bibliothèque
tasks-tempo-partial = { $missing ->
    [one] { $missing } piste sur { $total } n'a pas de tempo
   *[other] { $missing } pistes sur { $total } n'ont pas de tempo
}
tasks-tempo-refused = { $count ->
    [one] rox n'a pas pu compter le tempo de { $count } piste
   *[other] rox n'a pas pu compter le tempo de { $count } pistes
}
tasks-timing = Chronométrage { $progress }
tasks-filling = Remplissage { $progress }
tasks-job-sortnames = Noms de tri
tasks-sortnames-all = { $count ->
    [one] Le seul artiste a un nom de tri
   *[other] Les { $count } artistes ont tous un nom de tri
}
tasks-sortnames-non-latin = , dont { $count } hors alphabet latin, { $estimate }
tasks-sortnames-nothing = Rien d'analysé à chercher pour l'instant
tasks-sortnames-partial = { $missing } artistes sur { $total } n'ont pas de nom de tri
tasks-start-fill-missing = Remplir les manquants
tasks-job-romanize = Romaniser
tasks-reading-takes = , les lire prend { $estimate }
tasks-romanize-all = { $count ->
    [one] Le seul titre, album ou artiste a un nom de tri
   *[other] Les { $count } titres, albums et artistes ont tous un nom de tri
}
tasks-romanize-nothing = Rien d'analysé à lire pour l'instant
tasks-romanize-partial = { $missing } titres, albums et artistes sur { $total } n'ont pas de nom de tri
tasks-romanizing = Lecture { $progress }
tasks-romanize-skipped = { $count } ont été passées faute du dictionnaire japonais
tasks-romanize-skipping = { $kanji } d'entre elles sont en kanji et demandent le dictionnaire japonais de Réglages > Bibliothèque
tasks-start-romanize = Romaniser
tasks-tip = Ouvrir les tâches de la bibliothèque
tasks-window-title = rox - Tâches
tasks-working-out-missing = Recherche de ce qui manque

## Stats window
stats-artist-chip = Artiste : { $artist }
stats-artist-clear = Revenir à tout
stats-artists-aside = clique sur un artiste pour y restreindre la page
stats-bars-daily = Barres quotidiennes, cliquez sur l'une pour l'ouvrir
stats-bars-days = Barres de { $days } jours, cliquez sur l'une pour l'ouvrir
stats-bars-hourly = Barres horaires, la vue la plus fine
stats-bars-hours = Barres de { $hours } heures, cliquez sur l'une pour ouvrir son jour
stats-bars-weekly = Barres hebdomadaires, cliquez sur l'une pour l'ouvrir
stats-bucket-days = du { $from } au { $to }
stats-bucket-hours = { $date }, de { $from } à { $to }
stats-bucket-listens = { $count ->
    [one] { $count } écoute ({ $date })
   *[other] { $count } écoutes ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = et { $rest }
stats-change-against = { $period ->
    [week] par rapport à la semaine d'avant
    [month] par rapport aux 30 jours d'avant
    [year] par rapport à l'année d'avant
    [day] par rapport à la veille
   *[days] par rapport aux { $days } jours d'avant
}
stats-change-none = { $period ->
    [week] rien la semaine d'avant
    [month] rien dans les 30 jours d'avant
    [year] rien l'année d'avant
    [day] rien la veille
   *[days] rien dans les { $days } jours d'avant
}
stats-chart-end-day = Minuit
stats-chart-start-all = Première écoute
stats-chart-start-month = Il y a 30 jours
stats-chart-start-week = Il y a 7 jours
stats-chart-start-year = Il y a un an
stats-click-opens = Le clic ouvre les stats
stats-click-section = Clic
stats-count-menu = Nombre
    .description = Sur quelle fenêtre glissante le nombre compte les écoutes ; la liste au survol les affiche toutes
stats-empty-all = Aucune écoute pour l'instant
stats-empty-range = Aucune écoute sur cette période
stats-empty-repeats = Aucun morceau écouté plus d'une fois sur cette période
stats-headline-artist = { $artist }, { $range }
stats-library-aside = ce que tu as sans l'écouter
stats-library-held = { $tracks } pistes, { $size } en mémoire
stats-library-never = jamais écoutées
stats-library-never-play = Les lire au hasard
stats-library-once = écoutées une fois
stats-library-once-play = Leur donner une autre chance
stats-library-played = { $count ->
    [one] { $played } piste sur { $tracks } écoutée au moins une fois
   *[other] { $played } pistes sur { $tracks } écoutées au moins une fois
}
stats-library-quiet = { $count ->
    [one] album pas écouté depuis un an
   *[other] albums pas écoutés depuis un an
}
stats-library-quiet-play = En lire un
stats-measure-plays = Écoutes
stats-measure-time = Durée
stats-now = Maintenant
stats-open = Ouvrir les stats
stats-open-on-click = Ouvrir les stats au clic
    .description = Cliquer sur le widget pour ouvrir la fenêtre des stats, le relevé d'écoute complet
stats-play-these-tracks = Lire ces pistes
stats-play-this-track = Lire cette piste
stats-plays-count = { $count ->
    [one] { $count } écoute
   *[other] { $count } écoutes
}
stats-range-all = Depuis le début
stats-range-all-short = Tout
stats-range-day-short = Jour
stats-range-month = Ce mois-ci
stats-range-month-short = Mois
stats-range-span = Du { $from } au { $to }
stats-range-today = Aujourd'hui
stats-range-week = Cette semaine
stats-range-week-short = Semaine
stats-range-year = Cette année
stats-range-year-short = Année
stats-rank-new = nouveau
stats-readout-section = Affichage
stats-section-albums-by = Top albums de { $artist }
stats-section-alongside = Écoutés à côté
stats-section-genres-of = Top genres de { $artist }
stats-section-last-listens = Dernières écoutes
stats-section-library = Ta bibliothèque
stats-section-listens = Écoutes
stats-section-listens-over-time = Écoutes dans le temps
stats-section-recent-listens = Écoutes récentes
stats-section-time = Temps d’écoute
stats-section-time-over-time = Écoute dans le temps
stats-section-top-albums = Top albums
stats-section-top-artists = Top artistes
stats-section-top-genres = Top genres
stats-section-top-playlists = Playlists les plus écoutées
stats-section-top-stations = Stations les plus écoutées
stats-section-top-tracks = Top pistes
stats-section-tracks-by = Top pistes de { $artist }
stats-show-change = Afficher l'évolution
    .description = Ajouter une pastille pour dire comment la période se compare à la précédente, en hausse ou en baisse ; Depuis le début n'a rien à quoi se comparer
stats-show-number = Afficher le nombre
    .description = Dessiner le compte à côté de l'icône ; désactivé, il ne reste que l'icône, avec les nombres au survol
stats-since = depuis le { $date }
stats-station-no-songs = Aucun titre entendu sur cette période
stats-title = Widget Stats
stats-tooltip-listens = Écoutes
stats-unknown-row = Absent de votre bibliothèque ; lisez-le depuis le panneau Historique
stats-window-title = rox - Statistiques

## Les chronologies : une année civile d'écoute sur une page

recap-all-headline = Depuis { $year }, tu as écouté { $time }
recap-all-rows = Une ligne par année
recap-all-rows-sub = cliquez sur une année pour l'ouvrir
recap-all-years = Toutes les années
recap-arrivals = Arrivées
recap-arrivals-sub = les albums dans l'ordre où ils sont apparus
recap-breadth = Étendue
recap-breadth-albums = Albums
recap-breadth-artists = Artistes
recap-breadth-before = { $count } en { $year }
recap-breadth-mark = Le repère indique où en était { $year }
recap-breadth-songs = Morceaux
recap-breadth-sub = combien de musique différente
recap-card-day = Plus longue journée
recap-card-hour = Heure la plus chargée
recap-card-measured = Mesuré vs estimé
recap-card-month = Mois le plus chargé
recap-card-new = Écouté pour la première fois
recap-card-weekday = Jour le plus chargé
recap-click-play = Cliquez pour écouter
recap-clock = Horloge d'écoute
recap-clock-usual = D'habitude { $hour }
recap-colours = Couleurs des genres
recap-colours-shift = Décalage
recap-colours-spectrum = Spectre
recap-colours-tonal = Tonal
recap-copy = Copier l'image
recap-day-headline = Le { $day }, tu as écouté { $time }
recap-day-longest = La plus longue journée de { $year }
recap-days = Jour après jour
recap-days-hint = Cliquez sur un jour pour l'ouvrir
recap-days-sub = chaque jour dans la couleur de l'artiste qui l'a pris
recap-decade = Années { $year }
recap-decade-unknown = Inconnu
recap-decades = Musique par décennie
recap-decades-sub = quand ce que vous avez écouté est sorti
recap-empty = Rien n'a encore été écouté
recap-eras = Périodes
recap-eras-sub = à qui l'année a appartenu, et quand
recap-estimated = { $time } comptées à la durée de chaque piste
recap-genres = Les genres au fil de l'année
recap-genres-hint = Cliquez sur un mois pour l'ouvrir
recap-genres-sub = de quoi les mois étaient faits
recap-habit-concentration = Concentration
recap-habit-concentration-means = Temps passé sur vos dix artistes les plus écoutés
recap-habit-consistency = Régularité
recap-habit-consistency-means = Jours avec au moins une écoute
recap-habit-discovery = Découverte
recap-habit-discovery-means = Temps passé sur des morceaux nouveaux pour vous
recap-habit-replay = Réécoute
recap-habit-replay-means = Écoutes qui étaient des répétitions
recap-habit-variance = Variation
recap-habit-variance-means = À quel point les jours étaient inégaux
recap-habits = Empreinte
recap-habits-hint = Régularité : jours avec au moins une écoute. Découverte : temps passé sur des morceaux nouveaux pour vous. Variation : à quel point les jours étaient inégaux. Concentration : temps passé sur vos dix artistes les plus écoutés. Réécoute : écoutes qui étaient des répétitions.
recap-headline = En { $year }, tu as écouté { $time }
recap-hours = Heure par heure
recap-image-failed = Impossible de créer l'image : { $error }
recap-lifelines = Lignes de vie
recap-lifelines-sub = première écoute, dernière écoute et le sommet
recap-measured = { $time } mesurées pendant la lecture
recap-moment-arrival = { $songs ->
    [one] { $artist } arrive : { $songs } titre en une journée, jamais écouté avant
   *[other] { $artist } arrive : { $songs } titres en une journée, aucun écouté avant
}
recap-moment-first = La première écoute de l'année : { $title } par { $artist }
recap-moment-longest = La plus longue journée : { $time }
recap-moment-return = { $months ->
    [one] { $artist } revient après { $months } mois d'absence
   *[other] { $artist } revient après { $months } mois d'absence
}
recap-moment-return-years = { $years ->
    [one] { $artist } revient après { $years } an d'absence
   *[other] { $artist } revient après { $years } ans d'absence
}
recap-moment-whole = { $times ->
    [one] { $album } écouté du début à la fin
   *[other] { $album } écouté du début à la fin { $times } fois
}
recap-moments = Moments
recap-moments-sub = datés, et chacun se réécoute
recap-month-busiest = Le mois le plus chargé de { $year }
recap-month-headline = En { $month }, tu as écouté { $time }
recap-month-of-year = { $month } { $year }
recap-month-share = { $share } de { $year }
recap-new-artists = { $count ->
    [one] { $count } nouvel artiste
   *[other] { $count } nouveaux artistes
}
recap-new-songs = { $count ->
    [one] { $count } nouveau morceau
   *[other] { $count } nouveaux morceaux
}
recap-open = Chronologies
recap-replay = Réécouter
recap-replay-day = Réécouter la journée
recap-replay-nothing = Rien de ce moment n'est dans la bibliothèque pour être lu
recap-replay-week = Réécouter la semaine
recap-ridges = Une ligne par semaine, janvier au fond et décembre devant, du lundi au dimanche de gauche à droite, qui monte avec les heures écoutées
recap-ridges-hint = Pointez une ligne pour voir ce que vous avez écouté cette semaine-là, et cliquez pour l'ouvrir
recap-ridges-rows = Une rangée par semaine, janvier en haut et décembre en bas, du lundi au dimanche de gauche à droite, plus marquée quand vous avez plus écouté
recap-ridges-rows-hint = Pointez une rangée pour voir ce que vous avez écouté cette semaine-là, et cliquez pour l'ouvrir
recap-save = Enregistrer l'image
recap-sittings-hint = Chaque bloc est une séance, et un clic réécoute à partir de là
recap-style = Style
recap-style-plate = Plaque
recap-style-poster = Affiche
recap-style-print = Imprimé
recap-style-vector = Vectoriel
recap-style-wire = Filaire
recap-taste = Comment vos goûts ont évolué
recap-taste-hint = Chaque année est dessinée à la même hauteur : une année calme montre elle aussi de quoi elle était faite
recap-taste-sub = le temps de chaque année par genre, en part de cette année
recap-thats = Soit { $span }
recap-tip-time = { $what } : { $time }
recap-usual-year = Votre année habituelle
recap-weeks = Semaine après semaine
recap-window-title = rox - Chronologies
recap-week = { $from } au { $to }
recap-week-busiest = La semaine la plus chargée de { $year }
recap-week-click = Clique pour ouvrir cette semaine
recap-week-day = { $day } : { $time }
recap-week-day-artist = { $day } : { $time }, surtout { $artist }
recap-week-days-sub = chaque heure est plus marquée quand tu as plus écouté
recap-week-headline = Cette semaine-là, tu as écouté { $time }
recap-week-most = Le plus écouté cette semaine
recap-week-nothing = Rien de cette semaine n'est dans la bibliothèque pour être lu
recap-week-quiet = Rien écouté
recap-week-song = { $title } de { $artist }
recap-year-label = Année
stats-export-range = Exporter les écoutes : { $range }
stats-export-artist = Seulement { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Impossible d'exporter les écoutes

## Panneau d'accueil et cartes du widget de statistiques

greeting-afternoon = Bon après-midi
greeting-afternoon-from = Après-midi à partir de
    .description = L'heure où commence le message de l'après-midi
greeting-evening = Bonsoir
greeting-evening-from = Soir à partir de
    .description = L'heure où commence le message du soir
greeting-hours-section = Heures
greeting-morning = Bonjour
greeting-morning-from = Matin à partir de
    .description = L'heure, sur l'horloge de cet ordinateur, où commence le message du matin
greeting-night = Encore debout ?
greeting-night-from = Nuit à partir de
    .description = L'heure où commence le message de la nuit. Deux messages réglés sur la même heure écartent le plus tôt
greeting-show-totals = Afficher les totaux de la bibliothèque
    .description = Une ligne sous le message avec les pistes, albums, artistes et la durée totale de la bibliothèque
greeting-text-section = Texte
greeting-text-size = Taille du texte
greeting-title = Accueil
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Icônes des cartes
    .description = Une icône à côté du libellé de chaque carte
stats-card-none = Rien pour l'instant
stats-card-plays = Écoutes
stats-card-top-album = Top album
stats-card-top-artist = Top artiste
stats-cards-section = Cartes
stats-layout = Disposition
    .description = Compact met l'icône et le nombre sur une ligne ; Cartes dessine chaque statistique en carte, sur une rangée qui passe à la ligne
stats-layout-cards = Cartes
stats-layout-compact = Compact

## Effacer l'historique d'écoute : la confirmation que posent la fenêtre
## des statistiques et la page de stockage, et le compte de leurs lignes.

listens-clear-body = { $imported } écoutes sur { $total } viennent d'un import Last.fm : datées là où le compte savait quand, réparties sur les années là où il ne restait qu'un compteur. N'effacer que celles-là garde les écoutes que rox a vues passer ; tout effacer laisse la bibliothèque sans aucun historique.
listens-clear-body-plain = { $listens }, aucune venue d'un import : rox les a toutes vues passer. Effacer laisse la bibliothèque sans aucun historique.
listens-clear-button = Effacer l'historique
listens-clear-everything = Tout effacer
listens-clear-imported = Effacer les imports
listens-clear-title = Effacer l'historique d'écoute ?
listens-count = { $count ->
    [one] { $count } écoute
   *[other] { $count } écoutes
}

## Library health window

health-caption-art = { $albums } sur { $total }, { $tracks }
health-caption-duplicates = { $groups } sur { $tracks }
health-caption-formats = { $unwritable } sur { $total }
health-caption-gaps = { $albums } sur { $total }
health-caption-missing = { $missing } manquants sur { $total }
health-caption-sort = Artistes de l'album { $album_artists }, albums { $albums }, titres { $titles }
health-caption-split = { $tagged } tagués, { $measured } mesurés, { $missing } manquants
health-caption-split-refused = { $tagged } tagués, { $measured } mesurés, { $missing } manquants, { $refused } sans tempo
health-checks-menu = Tags comptés
    .description = Lesquels des cinq tags essentiels le relevé compte ; la liste au survol les affiche toujours tous
health-click-opens = Le clic ouvre la santé de la bibliothèque
health-click-section = Clic
health-complete = Rien ne manque
health-count-groups = { $count ->
    [one] { $count } groupe
   *[other] { $count } groupes
}
health-desc-acoustic = Pistes sans empreinte acoustique, impossible donc de leur trouver quoi que ce soit de similaire.
health-desc-art = Albums sans pochette, ni intégrée aux fichiers ni posée à côté sous forme d'image.
health-desc-duplicates = Groupes de pistes qui partagent un artiste et un titre et durent à peu près pareil.
health-desc-gaps = Albums dont la numérotation saute un numéro, ou dont une piste n'en porte aucun.
health-desc-genre = Pistes dont les fichiers ne portent aucun genre.
health-desc-rating = Pistes que tu n'as pas encore notées.
health-desc-replaygain = Pistes sans mesure de volume, elles sortent donc plus fort ou moins fort que le reste.
health-desc-sort-names = Combien de noms portent un nom de tri, l'orthographe qui décide de leur place alphabétique.
health-desc-tempo = Pistes sans tempo, et c'est exactement ce que lisent le tri et la correspondance par BPM.
health-desc-writable = Pistes dans des formats que rox sait lire mais dans lesquels il ne peut pas réécrire les tags. Une variante rare de MP4 fragmenté refuse aussi l'écriture, et elle n'est pas comptée ici.
health-desc-year = Pistes sans année de sortie.
health-drill = Afficher ceux-ci
health-fix-analyze = Analyser les manquants
health-fix-duplicates = Ouvrir les doublons
health-fix-genres = Étiqueter les genres
health-fix-measure = Mesurer les manquants
health-fix-fill = Remplir les manquants
health-measuring-art = Analyse des pochettes, { $done } sur { $total }
health-measuring-duplicates = Recherche de doublons
health-measuring-formats = Lecture des formats de fichiers
health-measuring-gaps = Vérification des numéros de piste
health-open = Ouvrir la santé de la bibliothèque
health-open-on-click = Ouvrir la santé de la bibliothèque au clic
    .description = Cliquer sur le widget pour ouvrir la fenêtre de santé de la bibliothèque, où la couverture est détaillée
health-overview-complete = { $complete } sur { $total } entièrement tagués
health-overview-missing = { $missing } manquants
health-readout-section = Affichage
health-running = En cours
health-section-audio = Audio
health-section-files = Fichiers et structure
health-section-overview = Aperçu
health-section-tags = Tags
health-show-percent = Afficher le pourcentage
    .description = Dessiner la couverture à côté de l'icône ; désactivé, il ne reste que l'icône, avec les nombres au survol
health-tile-acoustic = Vecteurs acoustiques
health-tile-album = Album
health-tile-art = Pochette d'album
health-tile-artist = Artiste
health-tile-duplicates = Doublons
health-tile-gaps = Trous d'album
health-tile-genre = Genre
health-tile-rating = Note
health-tile-replaygain = ReplayGain
health-tile-sort-names = Noms de tri
health-tile-tempo = Tempo
health-tile-writable = Non pris en charge
health-tile-year = Année
health-tile-title = Titre
health-tooltip-missing = Tags manquants
health-waiting = En attente
health-widget-title = Widget Santé
health-window-title = rox - Santé de la bibliothèque

## Power search window

power-search-open = Ouvrir dans la recherche avancée
power-search-hide-column = Masquer la colonne
power-search-save = Enregistrer sous
search-seed-caption = { $source }: { $count }
search-window-title = rox - Recherche avancée

## About window
about-back = Retour
about-check-failed = GitHub est injoignable
about-check-for-updates = Vérifier les mises à jour
about-checking = Vérification...
about-download = Télécharger
about-downloading = Téléchargement... { $percent } %
about-get-it = Récupérer
about-license-lead = rox est un logiciel libre sous GNU AGPLv3. Les sources sont sur
about-major-backup = Une copie de chaque fichier modifié reste dans le dossier backup/{ $current } de ton dossier de données.
about-major-candidate = Il s'agit d'une version candidate.
about-major-confirm = Télécharger et installer
about-major-converts = La v{ $version } convertit tes réglages, espaces de travail et bibliothèque dans un nouveau format que rox v{ $major } ne peut pas lire.
about-major-elsewhere = La v{ $version } est une nouvelle version majeure. Elle s'installe depuis la dernière version de rox v{ $major }.
about-major-update = Mettre à jour vers la v{ $version }
about-notice-lead = Tu devrais avoir reçu une copie de la licence avec ce programme. Sinon, voir
about-release-notes = Notes de version
about-restart-now = Redémarrer maintenant
about-third-party = Licences tierces
about-up-to-date = Tu as la dernière version
about-update-failed = La mise à jour a échoué : { $error }
about-version-available = La version { $version } est disponible
about-version-ready = La version { $version } est prête
about-window-title = rox - À propos

## FFmpeg setup window

ffmpeg-setup-open = Configurer FFmpeg...
ffmpeg-setup-title = Configurer FFmpeg
ffmpeg-setup-about = rox utilise FFmpeg pour convertir des fichiers et lire des pochettes vidéo.
ffmpeg-setup-missing = Il n'est pas installé sur cet ordinateur.
ffmpeg-setup-set-path = Le FFmpeg indiqué dans les Réglages ne démarre pas : { $path }. En télécharger un efface ce réglage.
ffmpeg-setup-label-download = Téléchargement
ffmpeg-setup-label-from = Source
ffmpeg-setup-label-license = Licence
ffmpeg-setup-label-folder = Enregistré dans
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } sur le disque)
ffmpeg-setup-from-imageio = { $host }, empaqueté par le projet imageio
ffmpeg-setup-from-riedl = { $host }, compilé par Martin Riedl
ffmpeg-setup-license = GPL version 3 ou ultérieure
ffmpeg-setup-choose = Choisir un fichier...
ffmpeg-setup-testing = Vérification que le fichier démarre
ffmpeg-setup-downloading = Téléchargement de FFmpeg : { $done } sur { $total }
ffmpeg-setup-wrong-file = Le fichier téléchargé n'est pas celui que rox attend, il a donc été supprimé. Rien n'a été installé.
ffmpeg-setup-wont-run = FFmpeg a été téléchargé mais ne démarre pas sur ce système, il a donc été supprimé.
ffmpeg-setup-failed = FFmpeg n'a pas pu être téléchargé : { $reason }
ffmpeg-setup-no-build = Il n'existe pas de téléchargement de FFmpeg pour ce système. Installe FFmpeg toi-même ou choisis son fichier.
ffmpeg-setup-ready = FFmpeg est prêt.

## Licenses window

licenses-none-match = Rien ne correspond à la recherche.
licenses-repository = Dépôt
licenses-search = Chercher par nom ou licence
licenses-source = Source
licenses-unnamed = Aucune licence indiquée
licenses-window-title = rox - Licences

## Launch failures
launch-window-failed = rox n'a pas pu ouvrir sa fenêtre : { $reason }. Vérifiez que rox a été lancé dans une session de bureau.
launch-no-display = rox n'a aucun écran où ouvrir une fenêtre : ni WAYLAND_DISPLAY ni DISPLAY ne sont définies. Lancez rox depuis une session de bureau.
launch-no-wayland = rox n'a pas pu joindre le compositeur Wayland à { $socket }. Vérifiez que la session de bureau tourne et que WAYLAND_DISPLAY désigne son socket.
launch-no-wayland-x11 = DISPLAY est aussi définie : retirez WAYLAND_DISPLAY pour lancer rox sous X11.
launch-no-x11 = rox n'a pas pu se connecter à l'affichage X11 { $display } : { $reason }. Vérifiez que le serveur X tourne et que cet utilisateur a le droit de s'y connecter.
launch-no-gpu = rox n'a pas pu démarrer le pilote graphique : { $reason }. Vérifiez qu'un pilote Vulkan est installé pour ce GPU.
launch-not-answering = rox tourne déjà sur ce dossier de données mais n'a pas répondu en 5 secondes. Si sa fenêtre ne répond plus, fermez-la ou arrêtez le processus, puis relancez rox.
launch-not-answering-pid = Son identifiant de processus est { $pid }.
launch-consent-title = Convertir ces données pour rox v2 ?
launch-consent = La v{ $version } est la dernière à avoir utilisé ce dossier de données.
launch-consent-copies = D'abord, rox copie les fichiers de la v{ $version } dans le dossier backup/{ $version } du dossier de données.
launch-consent-changes = Ensuite, il convertit vos réglages, espaces de travail et bibliothèque dans un nouveau format que rox v1 ne peut pas lire.
launch-consent-convert = Convertir
launch-consent-no-window = rox a besoin d'une fenêtre pour poser cette question. Rien n'a été modifié.
launch-refused-older-title = Ces données demandent d'abord la v{ $version }
launch-refused-older = rox v2 ouvre les données enregistrées par la v{ $version }. Ce dossier de données a été utilisé en dernier par une version plus ancienne. Mettez à jour vers la v{ $version }, ouvrez-la une fois, puis relancez rox v2. Aucune de vos données n'a été modifiée.
launch-refused-older-files = rox v2 ouvre les données enregistrées par la v{ $version }. Certains fichiers de ce dossier de données viennent d'une version plus ancienne. Ouvrez-le une fois avec la v{ $version }, puis relancez rox v2. Aucune de vos données n'a été modifiée.
launch-refused-older-stamped = rox v2 ouvre les données enregistrées par la v{ $version }. Ce dossier de données a été utilisé en dernier par la v{ $found }. Mettez à jour vers la v{ $version }, ouvrez-la une fois, puis relancez rox v2. Aucune de vos données n'a été modifiée.
launch-refused-newer-title = Ces données viennent d'un rox plus récent
launch-refused-newer = Une version plus récente de rox a enregistré ce dossier de données. Mettez rox à jour pour l'ouvrir. Aucune de vos données n'a été modifiée.
launch-refused-backup-title = rox n'a pas pu sauvegarder vos données
launch-refused-backup = Avant de modifier quoi que ce soit, rox v2 copie les fichiers laissés par la v{ $version } dans backup/{ $version } du dossier de données. Cette copie a échoué : { $reason }. Aucune de vos données n'a été modifiée.
launch-refused-stamp-title = rox v2 n'a pas pu prendre en charge ce dossier de données
launch-refused-stamp = rox v2 a copié vos fichiers de la v{ $version } dans le dossier backup/{ $version }, puis n'a pas pu écrire son propre marqueur dans le dossier de données. Cette écriture a échoué : { $reason }. Rien n'a été converti. Vérifiez que le dossier est accessible en écriture, puis relancez rox v2.
launch-refused-running-title = Quittez d'abord l'ancien rox
launch-refused-running = Un ancien rox tourne sur ce dossier de données. Quittez-le, puis lancez rox v2. Aucune de vos données n'a été modifiée.
launch-refused-folder = Dossier de données : { $folder }
launch-open-folder = Ouvrir le dossier
launch-refused-get = Obtenir la v{ $version }
launch-refused-get-latest = Obtenir la dernière version de rox
launch-refused-quit = Quitter

## Welcome window
welcome-add-folder = Ajouter un dossier
welcome-and = et
welcome-back = Retour
welcome-card-menubar-title = Barre de menus
welcome-card-music-title = Musique
welcome-card-panels-title = Panneaux
welcome-card-playback-title = Lecture
welcome-card-rearranging-title = Réagencement
welcome-card-settings-title = Réglages
welcome-close = Fermer
welcome-design-mode-note = Le mode conception permet d'en ajouter et de les déplacer. Activez-le avec le bouton tout à gauche de la barre de menus.
welcome-done = Terminé
welcome-drop-note = Dépose-le sur le bord d'un panneau pour diviser à cet endroit, au milieu pour partager un groupe d'onglets, ou hors de la fenêtre pour en faire sa propre fenêtre.
welcome-key-left-click = Clic gauche
welcome-key-middle-mouse = Clic milieu
welcome-layout-note = Enregistre un agencement comme disposition ; un espace de travail réunit dispositions et palette en un habillage partageable.
welcome-menu-add = Ajouter au menu des applications
welcome-menu-failed = L'entrée de menu n'a pas pu être ajoutée
welcome-menu-not-now = Pas maintenant
welcome-menu-note = Une AppImage ne s'enregistre pas toute seule. Ceci ajoute une entrée de lanceur et les associations de fichiers audio ; rien ne change en dehors de ton dossier personnel.
welcome-menu-title = Ajouter rox au menu des applications ?
welcome-menubar-after = deux fois pour la garder affichée.
welcome-menubar-before = Barre de menus masquée, maintiens
welcome-menubar-mid = pour la faire flotter au-dessus du dock, ou appuie
welcome-music-note = rox l'analyse dans la bibliothèque et les fichiers restent où ils sont. D'autres dossiers s'ajoutent dans les réglages, sous bibliothèque.
welcome-next = Suivant
welcome-or = ou
welcome-panels-note = Chaque surface est un panneau.
welcome-pick-color-after = et clique sur un élément pour changer sa couleur.
welcome-pick-color-before = Une fois activé, maintiens
welcome-playback-after = pour avancer ou reculer.
welcome-playback-before = bascule la lecture ;
welcome-quickplay-after = et ça joue.
welcome-quickplay-before = ouvre la recherche : tape une piste, appuie sur
welcome-rearrange-after = n'importe où dans un panneau pour le déplacer.
welcome-rearrange-before = Fais glisser un onglet, ou maintiens
welcome-settings-hint-after = ouvre les réglages : la palette, la transparence et le comportement.
welcome-shelf-caption = En choisir un remplace l'habillage de la fenêtre principale et ferme la visite. Cette fenêtre reste là à tout moment sous Aide > Bienvenue.
welcome-stage-lead-quick-start = Choisis un espace de travail et la fenêtre principale bascule dessus : dispositions, palette, tout l'habillage.
welcome-stage-lead-welcome = Foobar s'il avait été fait en 20XX.
welcome-stage-title-quick-start = Démarrage rapide
welcome-stage-title-welcome = Bienvenue dans rox
welcome-step-hint-after = , ou les boutons ci-dessous.
welcome-step-hint-before = Avance d'étape en étape avec
welcome-tile-by = par { $author }
welcome-tour-intro = Un tour rapide de là où la musique entre et là où se règle l'habillage. Ça se termine sur l'étagère des espaces de travail livrés, un clic chacun.
welcome-window-title = rox - Bienvenue

## Console window
console-clear = Effacer
console-copy = Copier
console-empty-filtered = Rien à ces niveaux
console-empty-none = Rien de consigné pour l'instant
console-export = Exporter
console-export-all = Tout
console-export-minutes = { $minutes ->
    [one] Dernière minute
   *[other] { $minutes } dernières minutes
}
console-filter-error = Erreur
console-filter-info = Info
console-filter-warn = Alerte
console-follow = Suivre
console-line-count = { $count ->
    [one] { $count } ligne
   *[other] { $count } lignes
}
console-open-button = Ouvrir la console
console-reveal = Afficher
console-window-title = rox - Console

## Signals window
signals-intro = Un signal transforme la musique en un nombre entre 0 et 1 qui peut faire bouger des choses à l'écran. Choisis quoi suivre :
signals-no-library = Aucune fenêtre de bibliothèque n'est ouverte, donc ceux-ci n'affichent aucun audio. Les modifications s'enregistrent quand même.
signals-use = Pour utiliser un signal, fais un clic droit sur une valeur dans l'inspecteur du canevas, ou ajoute une route dans les réglages d'un panneau de shader. Modifier un signal ici modifie tout ce qui le suit.
signals-window-title = rox - Signaux

## Equaliser
eq-analyzer-bars = Barres
eq-analyzer-off = Pas d'analyseur
eq-analyzer-wave = Onde
eq-band-badge = Pastille de bandes
    .description = Afficher le nombre de bandes écartées du plat, sur une pastille par-dessus l'icône
eq-band-label = Bande { $number }
eq-click-nothing = Rien
eq-click-open = Ouvrir
eq-click-section = Clic
    .description = Ce que fait un clic : ouvrir la fenêtre de l'égaliseur, ou activer et désactiver toute la courbe sur place
eq-click-toggle = Basculer
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Rechercher un casque ou intra-auriculaires (ex. HD 600, AirPods, Zero)...
autoeq-search = Rechercher dans AutoEq
autoeq-searching = Recherche dans AutoEq en cours...
autoeq-loading = Chargement de la base AutoEq
autoeq-none = Aucun profil de casque ne correspond à « { $text } »
autoeq-failed = Erreur AutoEq : { $reason }
autoeq-apply = Appliquer
autoeq-applied = Appliqué
autoeq-import-file = Importer un fichier de préréglage
autoeq-save = Enregistrer
autoeq-saved = Enregistré
autoeq-saved-info = Enregistré sous « { $name } »
autoeq-save-failed = Impossible d'écrire le fichier de préréglage
autoeq-applied-info = Appliqué : { $name } ({ $source })
autoeq-applied-info-preamp = Appliqué : { $name } ({ $source }), préampli { $db } dB
autoeq-imported-info = Importé : { $name }
autoeq-imported-info-preamp = Importé : { $name }, préampli { $db } dB
autoeq-read-failed = Impossible d'ouvrir le fichier : { $reason }
autoeq-parse-failed = Impossible de lire le profil : { $reason }
autoeq-import-untitled = Personnalisé
eq-convolver-spatial = Spatial
eq-convolver-profile-label = Profil
eq-convolver-no-file = Aucun IR chargé (Crossfeed intégré)
eq-convolver-load = Charger IR...
eq-convolver-clear = Effacer
eq-convolver-mode-label = Mode
eq-convolver-mode-virtual-stereo = Stéréo virtuelle
eq-convolver-mode-surround-71 = Surround 7.1
eq-convolver-wet-label = Mixage wet
eq-convolver-width-label = Largeur
eq-convolver-crossfeed-label = Crossfeed
eq-convolver-gain-label = Gain
eq-convolver-speakers-title = Niveaux des haut-parleurs
eq-convolver-reset = Réinitialiser
eq-convolver-fl = Avant G
eq-convolver-fr = Avant D
eq-convolver-fc = Centre
eq-convolver-sl = Côté G
eq-convolver-sr = Côté D
eq-convolver-bl = Arrière G
eq-convolver-br = Arrière D
eq-convolver-layout-hesuvi = HRIR HeSuVi 14 canaux
eq-convolver-layout-true-stereo = True Stereo (4 canaux)
eq-convolver-layout-stereo = Stéréo (2 canaux)
eq-convolver-layout-mono = Mono (1 canal)
eq-convolver-layout-generic = IR multicanal
eq-convolver-error-load = Impossible de charger la réponse impulsionnelle : { $reason }
eq-flatten = Aplatir
eq-freq-label = Fréq
eq-gain-label = Gain
eq-heading = Égaliseur
eq-help-text = Fais glisser une bande pour la déplacer, la molette dessus pour l'élargir ou la resserrer. Le traitement se fait en amont du tampon qui alimente la carte son, donc un geste met environ 120 ms à atteindre les enceintes tant que cette fenêtre est ouverte.
eq-hint-off = Clique pour le désactiver
eq-hint-on = Clique pour l'activer
eq-hint-open = Clique pour ouvrir l'égaliseur
eq-open = Ouvrir l'égaliseur
eq-preset-export = Exporter
eq-preset-export-default = Égaliseur
eq-preset-name = Nom du préréglage
eq-preset-save = Enregistrer le préréglage
eq-presets = Préréglages
eq-preset-delete-body = Ceci supprime le préréglage et laisse la courbe actuelle telle quelle.
eq-preset-overwrite-body = Ceci remplace le préréglage enregistré par la courbe que vous entendez maintenant.
eq-readout-curve = Courbe
eq-readout-icon = Icône
eq-readout-section = Affichage
    .description = L'icône, la courbe de réponse en sparkline, ou les deux. La courbe a besoin d'une cinquantaine de pixels de large pour être lisible
eq-reset-bands = Réinitialiser les bandes
eq-shape-active = { $count ->
    [one] { $count } bande écartée du plat, pic { $peak } dB
   *[other] { $count } bandes écartées du plat, pic { $peak } dB
}
eq-shape-flat = À plat, toutes les bandes à 0 dB
eq-spatial-on = Spatial activé
eq-status-off = Égaliseur désactivé
eq-status-on = Égaliseur activé
eq-title = Widget EQ
eq-widget-section = Widget
eq-width-label = Largeur
eq-window-title = rox - Égaliseur

## Keymap
keymap-close-window = Fermer la fenêtre
    .description = Fermer la fenêtre qui est devant. Assigné partout, panneaux détachés compris
keymap-decrease-font-size = Réduire la taille du texte
    .description = Baisser d'un cran la taille du texte de toute l'appli
keymap-focus-search = Aller à la requête
    .description = Mettre le curseur dans le champ de recherche de la bibliothèque
keymap-go-to-time = Aller à un temps
    .description = Taper un horodatage et y sauter
keymap-step-backward = Pas en arrière
    .description = Reculer la tête de lecture de la taille du pas
keymap-step-forward = Pas en avant
    .description = Avancer la tête de lecture de la taille du pas
keymap-group-browsing = Navigation
keymap-group-editing = Édition
keymap-group-library = Bibliothèque
keymap-group-playback = Lecture
keymap-group-view = Vue
keymap-group-windows = Fenêtres
keymap-increase-font-size = Agrandir la taille du texte
    .description = Monter d'un cran la taille du texte de toute l'appli
keymap-key-backspace = Retour arrière
keymap-key-delete = Suppr
keymap-key-down = Bas
keymap-key-end = Fin
keymap-key-esc = Échap
keymap-key-home = Début
keymap-key-insert = Inser
keymap-key-left = Gauche
keymap-key-page-down = Page suivante
keymap-key-page-up = Page précédente
keymap-key-right = Droite
keymap-key-space = Espace
keymap-key-tab = Tab
keymap-key-up = Haut
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Maj
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Nouvelle fenêtre
    .description = Ouvrir une autre fenêtre de travail avec la disposition enregistrée
keymap-next-track = Piste suivante
    .description = Passer à la piste suivante de la file d'attente
keymap-open-about = À propos
    .description = Afficher la version et les crédits
keymap-report-issue = Signaler un problème
    .description = Ouvre le formulaire de signalement sur le suivi du projet
keymap-open-chat = IRC
    .description = Ouvre le canal IRC du projet
keymap-open-discord = Discord
    .description = Ouvre le serveur Discord du projet
keymap-open-console = Console
    .description = Ouvrir la console de journalisation
keymap-open-equalizer = Égaliseur
    .description = Ouvrir la fenêtre de l'égaliseur
keymap-open-preset-picker = Presets de l'arrière-plan
    .description = Ouvrir le sélecteur de presets Milkdrop pour l'arrière-plan
keymap-open-quick-play = Recherche
    .description = Afficher l'invite de lecture rapide par-dessus la fenêtre
keymap-open-command-palette = Palette de commandes
    .description = Trouver une commande par son nom et la lancer
keymap-open-settings = Ouvrir les réglages
    .description = Ouvrir cette fenêtre
keymap-open-panel-settings = Paramètres du panneau
    .description = Ouvre la fenêtre de paramètres du panneau ciblé
keymap-open-health = Santé de la bibliothèque
    .description = Ouvrir la fenêtre de santé de la bibliothèque, où sont comptés la couverture des tags et les problèmes structurels
keymap-open-power-search = Recherche avancée
    .description = Ouvre une fenêtre de recherche avec sa propre requête, pour qu'une recherche ici laisse l'espace de travail intact
keymap-open-stats = Ouvrir les statistiques
    .description = Ouvrir la fenêtre des statistiques d'écoute
keymap-open-recap = Ouvrir les chronologies
    .description = Ouvrir les chronologies de l'année affichée dans les statistiques, sinon de la dernière année d'écoute
keymap-export-listens = Exporter les écoutes
    .description = Enregistrer chaque écoute de la période des statistiques en CSV ou JSON
keymap-open-tasks = Tâches
    .description = Afficher ce que rox fait en arrière-plan
keymap-open-welcome = Bienvenue
    .description = Rouvrir la fenêtre de bienvenue
keymap-play-random = Lecture aléatoire
    .description = Tirer une piste au hasard dans la bibliothèque et la lire
keymap-play-similar = Lire des pistes proches
    .description = Tire une piste qui sonne comme celle en cours. La bibliothèque doit d'abord être décrite
keymap-previous-track = Piste précédente
    .description = Revenir à la piste précédente
keymap-hide-app = Masquer rox
    .description = Masquer toutes les fenêtres de rox, comme dans toute app Mac. Un clic sur l'icône du Dock les ramène
keymap-hide-others = Masquer les autres
    .description = Masquer toutes les autres apps, comme dans toute app Mac. Tout afficher, dans le menu rox, les ramène
keymap-quit = Quitter
    .description = Quitter rox. Assigné partout, puisqu'il n'y a aucune fenêtre d'où ça ne devrait pas marcher
keymap-reset-font-size = Réinitialiser la taille du texte
    .description = Ramener d'un coup la taille du texte à celle d'origine
keymap-seek-backward = Reculer
    .description = Reculer d'un cran dans la piste en cours
keymap-seek-forward = Avancer
    .description = Avancer d'un cran dans la piste en cours
keymap-stamp-line = Horodater la ligne de paroles
    .description = Écrire la position de lecture sur la ligne de paroles en cours d'édition
keymap-stamp-word = Horodater le mot de paroles
    .description = Écrire la position de lecture avant le mot suivant de la ligne de paroles en cours d'édition
keymap-playlist-cut = Couper la playlist ou le dossier
    .description = Marquer la playlist ou le dossier sous le curseur du panneau Playlists, pour le coller dans un dossier
keymap-playlist-paste = Coller dans le dossier
    .description = Déplacer la playlist ou le dossier coupé dans le dossier où se trouve le curseur
keymap-ab-repeat = Répéter A-B
    .description = Marquez A, puis B, puis effacez
keymap-ab-clear = Effacer la section A-B
    .description = Abandonne la section A-B et toute étape à moitié posée
keymap-bookmark = Ajouter un signet
    .description = Poser un signet à la position de lecture
keymap-bookmark-named = Ajouter un signet nommé
    .description = Poser un signet à la position de lecture et le nommer
keymap-prev-bookmark = Signet précédent
    .description = Revenir au signet avant la position de lecture
keymap-next-bookmark = Signet suivant
    .description = Avancer au signet suivant
keymap-cue = Ajouter un repère
    .description = Poser un repère de session à la position lue. Les repères durent jusqu'à la fermeture de rox
keymap-cue-prev = Repère précédent
    .description = Revenir au repère précédant la tête de lecture
keymap-cue-next = Repère suivant
    .description = Avancer au repère suivant
keymap-cue-clear = Effacer les repères
    .description = Retirer tous les repères de session de la piste en lecture
keymap-stop-playback = Arrêt
    .description = Arrêter la lecture et libérer la piste
keymap-toggle-playback = Lecture / Pause
    .description = Lancer la piste en cours, ou la mettre en pause là où elle est
keymap-toggle-post-shader = Basculer le shader de surcouche
    .description = Éteindre et rallumer le shader d'écran. Assigné partout, puisqu'un shader peut recouvrir les contrôles qui serviraient autrement à l'éteindre
keymap-toggle-zoom = Zoomer le groupe de panneaux
    .description = Remplir le dock avec le dernier groupe de panneaux cliqué, ou en ressortir
keymap-type-ahead-next = Correspondance suivante
    .description = Aller à la ligne suivante qui correspond à ce qui est tapé
keymap-type-ahead-prev = Correspondance précédente
    .description = Revenir à la correspondance précédente de ce qui est tapé
keymap-next-tab = Onglet suivant
    .description = Affiche l'onglet suivant du groupe de panneaux ciblé
keymap-prev-tab = Onglet précédent
    .description = Affiche l'onglet précédent du groupe de panneaux ciblé
keymap-toggle-mute = Couper le son
    .description = Coupe la sortie sans perdre le niveau. Appuyez à nouveau pour le rétablir
keymap-toggle-shuffle = Basculer l'aléatoire
    .description = Active ou désactive la lecture aléatoire de la file
keymap-cycle-shuffle-mode = Faire défiler l'ordre aléatoire
    .description = Passe d'un ordre de lecture aléatoire à l'autre : au hasard, au plus proche à l'oreille, ou album par album
keymap-cycle-loop = Faire défiler la boucle
    .description = Passe la boucle de désactivée à tout, à un, puis revient au début
keymap-toggle-stop-after = Arrêter après
    .description = Laisse le morceau en cours finir, puis met en pause. Appuyez à nouveau pour annuler
keymap-toggle-continuation = Basculer la suite de la lecture
    .description = Désactive la suite de la lecture, ou la réactive avec la dernière stratégie utilisée
keymap-sleep-off = Annuler la minuterie de sommeil
    .description = Annule une minuterie de sommeil en cours, sans toucher à la lecture
keymap-clear-queue = Vider la file
    .description = Vide la file des pistes à suivre. La piste en cours et son contexte restent
keymap-toggle-favourite = Basculer le favori
    .description = Met la piste en cours en favori, ou retire la marque
keymap-rename-track = Renommer la piste
    .description = Modifie le titre de la dernière piste choisie dans une liste
keymap-trash-selection = Mettre la sélection à la corbeille
    .description = Demande s'il faut mettre à la corbeille du système les fichiers des pistes choisies en dernier dans une liste
keymap-edit-tags = Modifier les tags
    .description = Ouvre l'éditeur de tags sur les dernières pistes choisies dans une liste
keymap-play-next = Lire ensuite
    .description = Place les dernières pistes choisies dans une liste juste après celle en cours
keymap-add-to-queue = Ajouter à la file
    .description = Place les dernières pistes choisies dans une liste derrière celles qui attendent déjà
keymap-jump-to-playing = Aller à la lecture en cours
    .description = Fait défiler jusqu'à la piste en cours. Le panneau ciblé saute s'il le peut, sinon tous les panneaux de la fenêtre
keymap-jump-to-playing-in = Aller à la lecture en cours dans { $name }
keymap-pick-order = Choisir l'ordre de tri
    .description = Ouvre la liste des ordres de tri du panneau ciblé
keymap-volume-up = Monter le volume
    .description = Monte le volume d'un cran
keymap-volume-down = Baisser le volume
    .description = Baisse le volume d'un cran
keymap-toggle-crossfade = Basculer le fondu enchaîné
    .description = Désactive le fondu, ou le réactive à la dernière durée utilisée
keymap-toggle-keep-groupings = Basculer Garder les regroupements ensemble
    .description = Active ou désactive le maintien ensemble, en lecture aléatoire, des pistes qui ont le même regroupement
keymap-toggle-crossfade-albums = Basculer le fondu dans les albums
    .description = Bascule la prise en compte des transitions entre pistes contiguës d'un album
keymap-toggle-speed = Basculer la vitesse
    .description = Revient à la vitesse normale, ou à la dernière vitesse réglée
keymap-speed-up = Accélérer
    .description = Lit un cran plus vite, jusqu'au double de la vitesse
keymap-speed-down = Ralentir
    .description = Lit un cran plus lentement, jusqu'à la moitié de la vitesse
keymap-set-speed = Lire à une vitesse
    .description = Lit à une vitesse fixe
keymap-set-speed-to = Lire à { $speed }
keymap-toggle-keep-pitch = Basculer la conservation de la hauteur
    .description = Bascule entre une hauteur qui suit la vitesse et une hauteur qui reste en place
keymap-with-argument = { $command } : { $name }
keymap-nightcore = Nightcore
    .description = Lire à 1,25x sans conserver ni décaler la hauteur, plus vite et plus aigu
keymap-daycore = Daycore
    .description = Lire à 0,85x sans conserver ni décaler la hauteur, plus lentement et plus grave
keymap-normal-speed = Vitesse normale
    .description = Lire à 1x sans décalage de hauteur, en laissant Conserver la hauteur tel quel
keymap-pitch-up = Monter la hauteur
    .description = Monte la hauteur d'un demi-ton, jusqu'à une octave
keymap-pitch-down = Baisser la hauteur
    .description = Baisse la hauteur d'un demi-ton, jusqu'à une octave
keymap-reset-pitch = Réinitialiser la hauteur
    .description = Lit à la hauteur que donne la vitesse, sans décalage
keymap-set-pitch = Régler la hauteur
    .description = Décale la hauteur d'un nombre fixe de demi-tons
keymap-set-volume = Régler le volume
    .description = Mettre le volume au quart, à la moitié, aux trois quarts, au maximum ou à zéro
keymap-eq-preset = Préréglage de l'égaliseur
    .description = Charger un préréglage enregistré dans l'égaliseur et l'activer
keymap-output-device = Périphérique de sortie
    .description = Choisir par où passe le son
keymap-play-playlist = Lire une playlist
    .description = Lire une playlist choisie par son nom
keymap-play-genre = Lire un genre
    .description = Lire tout un genre, comme le fait la recherche
keymap-restart-track = Reprendre la piste au début
    .description = Lire la piste en cours depuis le début
keymap-shuffle-by = Lecture aléatoire par
    .description = Activer la lecture aléatoire dans l'ordre choisi : au hasard, par ressemblance ou par albums
keymap-sleep-timer = Minuterie de sommeil
    .description = Arrêter la lecture une fois le temps choisi écoulé
keymap-undo-queue = Annuler la modification de la file
    .description = Revenir sur la dernière modification de la file
keymap-edit-playing-tags = Modifier les tags de la piste en cours
    .description = Ouvrir l'éditeur de tags sur la piste en cours de lecture
keymap-rate-playing = Noter la piste en cours
    .description = Donner des étoiles à la piste en cours de lecture, ou les retirer
keymap-add-playing-to-playlist = Ajouter la piste en cours à une playlist
    .description = Mettre la piste en cours de lecture à la fin d'une playlist
keymap-copy-playing = Copier l'artiste et le titre de la piste en cours
    .description = Copier l'artiste et le titre de ce qui est en cours de lecture
keymap-reveal-playing = Afficher la piste en cours dans son dossier
    .description = Afficher le fichier de la piste en cours dans le gestionnaire de fichiers
keymap-show-playing-album = Afficher l'album de la piste en cours
    .description = Ouvrir la page de l'album en cours de lecture
keymap-show-playing-artist = Afficher l'artiste de la piste en cours
    .description = Ouvrir la page de l'artiste en cours de lecture
keymap-open-settings-page = Aller à une page des réglages
    .description = Ouvrir les réglages à la page choisie
keymap-open-workspace = Ouvrir un espace de travail
    .description = Appliquer un espace de travail choisi par son nom. Une confirmation est demandée avant de remplacer l'actuel
keymap-set-theme = Thème
    .description = Passer au clair, au sombre ou à celui du système
commands-choose = Faire un choix
commands-minutes = { $minutes } min
commands-no-rating = Aucune note
commands-missing-playlist = Playlist manquante
commands-refused = { $command } ne peut pas utiliser « { $name } »
commands-nothing-playing = Aucune lecture en cours
commands-not-in-library = La piste en cours n'est pas dans la bibliothèque
commands-not-a-file = La piste en cours n'a pas de fichier sur cet ordinateur
commands-nothing-to-undo = Aucune modification de la file à annuler
commands-similar-not-ready = L'ordre par ressemblance demande d'abord que la bibliothèque soit décrite
commands-no-album = La piste en cours n'a pas d'album
commands-no-artist = La piste en cours n'a pas d'artiste
commands-ai-off = Cette page n'existe qu'avec les fonctions d'IA activées
commands-gone-playlist = Cette playlist n'existe plus
commands-empty-playlist = { $name } n'a aucune piste
commands-gone-genre = Aucune piste de la bibliothèque n'a le genre { $name }
commands-gone-preset = Aucun préréglage de l'égaliseur ne s'appelle { $name }
commands-gone-device = Le périphérique de sortie { $name } n'est pas branché
commands-gone-workspace = Aucun espace de travail ne s'appelle { $name }
commands-stars = { $count ->
    [one] { $count } étoile
   *[other] { $count } étoiles
}
keymap-cycle-replaygain-mode = Faire défiler le mode ReplayGain
    .description = Passe d'une règle de nivellement à l'autre : désactivé, piste, album
keymap-toggle-exclusive-output = Basculer la sortie exclusive
    .description = Réserve le périphérique de sortie à rox, ou le rend. Reconstruit la session en cours
keymap-toggle-eq = Basculer l'égaliseur
    .description = Bascule le traitement de la sortie par l'égaliseur
keymap-flatten-eq = Aplanir l'égaliseur
    .description = Remet chaque bande de l'égaliseur à 0 dB
keymap-toggle-scrobbling = Basculer le scrobbling
    .description = Bascule l'envoi des pistes écoutées aux services de scrobble connectés
keymap-toggle-discord = Basculer la présence Discord
    .description = Bascule l'affichage dans Discord de ce que rox joue
keymap-toggle-broadcast = Basculer la diffusion Icecast
    .description = Lance ou arrête la diffusion vers le serveur Icecast défini dans les réglages
keymap-toggle-capture = Basculer l'enregistrement des morceaux
    .description = Bascule l'enregistrement des morceaux des sources en streaming dans le dossier d'enregistrement
keymap-close-panel = Fermer le panneau
    .description = Ferme le panneau actif du groupe de panneaux ciblé
keymap-reopen-closed-panel = Rouvrir le panneau fermé
    .description = Remet à sa place le dernier panneau fermé ; les champs de texte, les canevas, la file et les listes de lecture gardent leur propre annulation sur ces touches
keymap-new-empty-window = Fenêtre vide
    .description = Ouvre une fenêtre d'espace de travail sans rien dedans
keymap-open-signals = Signaux
    .description = Ouvre la fenêtre des signaux, le réservoir derrière les routes de chaque panneau
keymap-open-composition = Composition
    .description = Ouvre la fenêtre de composition : les panneaux de cette fenêtre tels qu'ils sont agencés, et Convertir en canevas
keymap-import-workspace = Importer un espace de travail
    .description = Choisit un fichier d'espace de travail et l'ajoute à la collection
keymap-save-layout = Enregistrer la disposition
    .description = Nomme la disposition actuelle des panneaux et l'enregistre comme préréglage
keymap-save-workspace = Enregistrer l'espace de travail
    .description = Nomme l'apparence actuelle et l'enregistre comme lot d'espace de travail
keymap-toggle-quit-to-tray = Basculer rester dans la zone de notification
    .description = Détermine si fermer la dernière fenêtre laisse rox tourner dans la zone de notification
keymap-toggle-design-mode = Basculer le mode conception
    .description = Détermine si les panneaux peuvent être réorganisés sur place
keymap-pick-color = Choisir une couleur
    .description = En mode conception, maintiens ces touches pour voir quels réglages de couleur dessinent la partie d'un panneau sous le pointeur. Un clic les ouvre
keymap-convert-layout-to-canvas = Convertir la disposition en canevas
    .description = Transforme la disposition de cette fenêtre en canevas, après confirmation
keymap-toggle-theme = Basculer clair / sombre
    .description = Passe à l'autre côté de la palette. Actif partout, puisque toutes les fenêtres partagent le thème
keymap-toggle-resize-lock = Basculer le verrouillage du redimensionnement
    .description = Détermine si le redimensionnement des panneaux est réservé au mode conception
keymap-toggle-menubar = Basculer le masquage de la barre de menus
    .description = Affiche la barre de menus de la fenêtre, ou la masque jusqu'à ce qu'Alt soit maintenu
keymap-toggle-decorations = Basculer les décorations système
    .description = Fait passer les fenêtres d'espace de travail du cadre système à celui de rox
keymap-toggle-art-theming = Basculer les couleurs du morceau
    .description = Détermine si la pochette du morceau en cours teinte la palette
keymap-toggle-art-tint = Basculer les couleurs du morceau sur les surfaces et l'accent
    .description = Choisir si la pochette teinte les surfaces et l'accent ou toute la palette
keymap-toggle-double-size = Basculer la taille double
    .description = Dessine les fenêtres principales deux fois plus grandes que ce que demande l'espace de travail, ou y revient
keymap-toggle-seams = Basculer les coutures des panneaux
    .description = Affiche ou masque les séparations entre les panneaux
keymap-toggle-readings = Basculer les lectures des noms
    .description = Bascule l'affichage de la lecture des noms à la place de la graphie des tags
keymap-toggle-watch-folders = Basculer la surveillance des dossiers
    .description = Intègre les changements de fichiers à la bibliothèque au fil de l'eau, ou revient à l'analyse à la main
keymap-toggle-backdrop-shader = Basculer le shader de fond
    .description = Active ou désactive le shader par-dessus le fond de pochette
keymap-toggle-backdrop-all-windows = Basculer le fond dans toutes les fenêtres
    .description = Met aussi le fond derrière les fenêtres secondaires, ou le garde aux fenêtres d'espace de travail
keymap-toggle-milkdrop-hard-cuts = Basculer les coupes franches Milkdrop
    .description = Laisse un battement fort couper net vers le preset suivant, ou seulement fondre entre eux
keymap-random-milkdrop-preset = Preset Milkdrop au hasard
    .description = Fait passer le fond Milkdrop à un preset au hasard de sa rotation
keymap-toggle-milkdrop-backdrop = Basculer le fond Milkdrop
    .description = Active ou désactive le visuel Milkdrop derrière la fenêtre
keymap-toggle-milkdrop-lock = Basculer le verrou du preset Milkdrop
    .description = Garde le preset Milkdrop actuel, ou le laisse tourner de nouveau
keymap-toggle-mini = Basculer la disposition mini
    .description = Passe de la disposition mini à la principale et inversement
keymap-switch-layout = Changer de disposition
    .description = Passe à une disposition enregistrée par son nom, ou en revient à la principale
keymap-switch-layout-to = Passer à { $name }
keymap-view-back = Précédent
    .description = Affiche la vue que la Navigation montrait avant celle-ci
keymap-view-forward = Suivant
    .description = Affiche de nouveau la vue quittée par Précédent
keymap-next-view = Vue suivante
    .description = Affiche la vue suivante de la bande, et revient à la première après la dernière
keymap-prev-view = Vue précédente
    .description = Affiche la vue précédente de la bande, et passe à la dernière avant la première
keymap-toggle-navigation-fold = Replier ou déplier la Navigation
    .description = Replie le rail de la Navigation en icônes, ou le déplie
keymap-show-view = Afficher une vue/un onglet
    .description = Affiche par son nom une vue de la Navigation ou un panneau dans un onglet
keymap-show-view-to = Afficher { $name }
keymap-run-plugin-action = Lancer une action de plugin
    .description = Lance une action proposée par l'un de vos plugins, sur la source ou sur la piste en cours
keymap-rescan-library = Réanalyser la bibliothèque
    .description = Réanalyser tous les dossiers mémorisés de la bibliothèque
keymap-abort-scan = Arrêter l'analyse
    .description = Arrête une analyse de la bibliothèque au fichier suivant. Ce qui est déjà indexé reste
keymap-measure-replaygain = Mesurer le ReplayGain
    .description = Ouvrir la boîte de dialogue qui mesure le volume des pistes qui n'en portent pas
keymap-analyze-tempo = Analyser le tempo
    .description = Ouvrir la boîte de dialogue qui cherche le rythme des pistes sans BPM
keymap-build-acoustic = Créer les vecteurs acoustiques
    .description = Ouvrir la boîte de dialogue qui construit les vecteurs que lit la recherche acoustique
keymap-fill-sort-names = Remplir les noms de tri
    .description = Ouvrir la boîte de dialogue qui demande à MusicBrainz les noms de tri absents des fichiers
keymap-romanize-library = Romaniser la bibliothèque
    .description = Ouvrir la boîte de dialogue qui lit en lettres latines les titres, albums et artistes qui ne le sont pas
keymap-download-lyrics = Télécharger les paroles manquantes
    .description = Ouvrir la boîte de dialogue qui cherche les paroles de chaque piste qui n'en a pas
keymap-find-duplicates = Rechercher les doublons
    .description = Ouvrir le chercheur de doublons sur la bibliothèque
keymap-tag-genres = Étiqueter les genres
    .description = Ouvrir l'étiqueteur de genres sur les pistes sans genre

## Panel catalog
panel-catalog-album-carousel = Carrousel d'albums
panel-catalog-artist-grid = Grille d'artistes
panel-catalog-biography = Biographie
panel-catalog-cover-art = Pochette
panel-catalog-drawer = Tiroir
panel-catalog-eq-widget = Widget EQ
panel-catalog-filter = Filtre
panel-catalog-folder-tree = Arborescence de dossiers
panel-catalog-genre-grid = Grille de genres
panel-catalog-greeting = Accueil
panel-catalog-health-widget = Widget Santé
panel-catalog-group-application = Application
panel-catalog-group-arrangement = Agencement
panel-catalog-group-catalogue = Catalogue
panel-catalog-group-controls = Contrôles
panel-catalog-group-details = Détails
panel-catalog-group-plugins = Plugins
panel-catalog-group-renderers = Moteurs de rendu
panel-catalog-group-visualizers = Visualiseurs
panel-catalog-group-widgets = Widgets
panel-catalog-history = Historique
panel-catalog-bookmarks = Signets
panel-catalog-stations = Stations
panel-catalog-menu = Menu
panel-catalog-metadata = Métadonnées
panel-catalog-navigation = Navigation
panel-catalog-oscilloscope = Oscilloscope
panel-catalog-overlay = Surcouche
panel-catalog-playlists = Playlists
panel-catalog-queue = File d'attente
panel-catalog-queue-widget = Widget de file
panel-catalog-renderer = Moteur de rendu
panel-catalog-canvas = Canevas
panel-catalog-seek = Progression
panel-catalog-popover = Bulle
panel-catalog-slide = Diaporama
panel-catalog-spectrogram = Spectrogramme
panel-catalog-spectrum = Spectre
panel-catalog-stats-widget = Widget Stats
panel-catalog-status = État
panel-catalog-track-info = Infos de piste
panel-catalog-vu-meter = Vumètre
panel-catalog-waveform = Forme d'onde
panel-catalog-window-controls = Contrôles de fenêtre

## Updater
updater-already-latest = déjà sur la dernière version
updater-checksum-mismatch = la somme de contrôle du téléchargement est { $digest }, pas { $expected } comme l'annonce la version
updater-checksum-missing-entry = { $sums } n'a aucune entrée pour { $name } ; téléchargement invérifiable refusé
updater-no-asset = la version n'a pas de { $name }
updater-no-checksums = la version n'a pas de { $sums } ; téléchargement invérifiable refusé
updater-no-release-build = pas de version compilée pour cette plateforme
updater-overran = le téléchargement a dépassé la taille annoncée par la version
updater-release-changed = la dernière version a changé depuis la vérification ; recherche à nouveau les mises à jour
updater-short = le téléchargement s'est arrêté à { $done } sur { $bytes } octets
updater-size-mismatch = le serveur a proposé { $claimed } octets, la version en annonce { $bytes }

## Last.fm
lastfm-import-matching = Rapprochement avec la bibliothèque
lastfm-import-read = { $count ->
    [one] { $count } piste aimée lue
   *[other] { $count } pistes aimées lues
}
lastfm-import-stopped = { $count ->
    [one] Arrêt après { $count } piste aimée
   *[other] Arrêt après { $count } pistes aimées
}
lastfm-import-matched = , { $count } avec correspondance
lastfm-import-added = { $count ->
    [one] , { $count } ajoutée aux favoris
   *[other] , { $count } ajoutées aux favoris
}
lastfm-import-unknown = , { $count } absents de ta bibliothèque
lastfm-import-plays-read = { $count ->
    [one] { $count } piste avec écoutes lue
   *[other] { $count } pistes avec écoutes lues
}
lastfm-import-plays-stopped = { $count ->
    [one] Arrêt après { $count } piste
   *[other] Arrêt après { $count } pistes
}
lastfm-import-plays-matched = , { $count } avec correspondance
lastfm-import-plays-updated = { $count ->
    [one] , { $count } lecture ajoutée
   *[other] , { $count } lectures ajoutées
}
lastfm-import-history = Lecture de l'historique des scrobbles
lastfm-import-plays-counts = Lecture des compteurs de lectures
lastfm-import-plays-writing = Écriture de l'historique des lectures
lastfm-import-plays-dated = , { $count } avec date réelle
lastfm-import-plays-unknown = , { $count } de titres absents de ta bibliothèque
lastfm-import-plays-stopped-history = Arrêté après { $count } scrobbles

## Tag tools
tags-editor-add-tag = Ajouter
tags-editor-as-column = en colonne
tags-editor-clear-all = tout effacer
tags-editor-form-view = Formulaire
tags-editor-format-unsupported-all = Les tags de ce format ne peuvent pas être lus ni écrits.
tags-editor-format-unsupported-some = Certains de ces fichiers sont dans un format dont les tags ne peuvent pas être lus ni écrits.
tags-editor-guess-button = Deviner
tags-editor-guess-folded = { $count ->
    [one] { $status }, { $count } de plus non affiché
   *[other] { $status }, { $count } de plus non affichés
}
tags-editor-guess-help = / correspond au dossier au-dessus, %skip% écarte
tags-editor-guess-match-count = { $hits ->
    [one] { $hits } sur { $total } correspond
   *[other] { $hits } sur { $total } correspondent
}
tags-editor-guess-no-match = aucune correspondance
tags-editor-guess-pattern-label = Motif
tags-editor-loading = Chargement des tags
tags-editor-look-up = Rechercher
tags-editor-multiple-values = Valeurs multiples
tags-editor-clear-on-save = Effacé à l'enregistrement
tags-editor-additional-tags = Tags supplémentaires ({ $count })
tags-editor-remove = retirer
tags-editor-replace = remplacer
tags-editor-replace-apply = Appliquer
tags-editor-replace-find = Rechercher
tags-editor-replace-help = Chaque occurrence est réécrite. Avec regex, $1 insère le premier groupe. Les résultats sont rognés aux bords.
tags-editor-replace-ignore-case = Ignorer la casse
tags-editor-replace-match-count = { $hits ->
    [one] { $hits } sur { $total } change
   *[other] { $hits } sur { $total } changent
}
tags-editor-replace-regex = Regex
tags-editor-replace-with = Remplacer
tags-editor-reveal = Afficher
tags-editor-save-errors = { $count ->
    [one] { $count } fichier a échoué ; { $error }
   *[other] { $count } fichiers ont échoué ; { $error }
}
tags-editor-saving-progress = Enregistrement { $done }/{ $total }
tags-editor-cue-pinned = Enregistré. Lignes PERFORMER ajoutées à la feuille cue pour que les pistes gardent l'artiste affiché : { $count }
tags-editor-sort-names = Noms de tri
tags-editor-table-view = Tableau
tags-editor-tag-columns = Tags supplémentaires
tags-editor-tag-field-conflict = le champ { $field } écrit ce tag
tags-editor-tag-key-placeholder = Nom du tag
tags-editor-tag-value-placeholder = Valeur
tags-editor-tags-section = Tags
tags-editor-unknown-partial = { $count } sur { $total }
tags-editor-unread-count = { $failed ->
    [one] Les tags de { $failed } fichier sur { $total } n'ont pas pu être lus
   *[other] Les tags de { $failed } fichiers sur { $total } n'ont pas pu être lus
}
tags-editor-will-clear = sera effacé
tags-editor-will-remove = sera retiré
tags-editor-window-title = rox - Éditeur de tags

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = Fichier
tags-field-title = Titre
tags-field-title-sort = Tri du titre
tags-field-artist = Artiste
tags-field-artist-sort = Tri de l'artiste
tags-field-album-artist = Artiste de l'album
tags-field-album-artist-sort = Tri de l'artiste d'album
tags-field-album = Album
tags-field-album-sort = Tri de l'album
tags-field-genre = Genre
tags-field-year = Année
tags-field-original-date = Date d'origine
tags-field-track = N° de piste
tags-field-disc = Disque
tags-field-comment = Commentaire
tags-field-rating = Note
tags-field-composer = Compositeur
tags-field-release-type = Type de sortie
tags-field-label = Label
tags-field-media = Support
tags-field-release-country = Pays de sortie
tags-field-work = Œuvre
tags-field-grouping = Regroupement
tags-field-grouping-tip = Les pistes d'un album qui ont le même regroupement restent ensemble en lecture aléatoire quand « Garder les regroupements ensemble » est activé.
tags-field-conductor = Chef d'orchestre
tags-field-lyricist = Parolier
tags-field-arranger = Arrangeur
tags-field-remixer = Remixeur
tags-field-disc-subtitle = Sous-titre du disque
tags-field-movement = Mouvement
tags-field-movement-number = Numéro de mouvement
tags-field-catalog-number = Numéro de catalogue
tags-field-barcode = Code-barres
tags-field-release-status = Statut de sortie
tags-field-asin = ASIN
tags-field-composer-sort = Compositeur (tri)
tags-field-compilation = Compilation
tags-field-mb-release-id = Sortie MusicBrainz
tags-field-mb-release-group-id = Groupe de sorties MusicBrainz
tags-field-mb-artist-id = Artiste MusicBrainz
tags-field-mb-album-artist-id = Artiste de l'album MusicBrainz
tags-field-mb-disc-id = Disque MusicBrainz
tags-field-lyrics = Paroles
tags-field-tempo = Tempo
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = le motif produit un nom de dossier ou de fichier vide
tags-guess-no-placeholders = aucune variable
tags-guess-placeholders = Variables
tags-guess-skip-renders-nothing = %skip% n'a rien à produire
tags-guess-unclosed = % non fermé
tags-guess-unknown-placeholder = variable inconnue %{ $name }%
tags-matcher-blocked-arm = Active un champ pour appliquer
tags-matcher-blocked-no-match = Aucune correspondance à appliquer
tags-matcher-blocked-pick = Choisis une correspondance
tags-matcher-blocked-writing = Écriture des tags
tags-matcher-identify = Identifier par le son
tags-matcher-identify-no-duration = Pas de durée de piste pour identifier
tags-matcher-match-count = { $count ->
    [one] 1 correspondance
   *[other] { $count } correspondances
}
tags-matcher-no-matches = Aucune correspondance trouvée
tags-matcher-pick-match = Choisis une correspondance
tags-matcher-search-failed = Recherche échouée : { $error }
tags-matcher-searching = Recherche
tags-matcher-tagging = Écriture des tags de { $track }
tags-matcher-window-title = rox - Trouver des métadonnées
tags-rename-blocked-cue = piste cue, pas de fichier à elle
tags-rename-blocked-duplicate = deux pistes tombent sur ce nom
tags-rename-blocked-occupied = un fichier est déjà là
tags-rename-blocked-outside-roots = hors de toutes les racines de la bibliothèque
tags-rename-blocked-unresolved = pas encore au catalogue
tags-rename-move-error = { $name } : { $error }
tags-rename-move-errors = { $count ->
    [one] { $count } fichier a échoué ; { $error }
   *[other] { $count } fichiers ont échoué ; { $error }
}
tags-rename-moving = Déplacement { $done }/{ $total }
tags-rename-nothing-to-move = Rien à déplacer
tags-rename-pattern-help = / crée un dossier depuis la racine de la bibliothèque, sans / le fichier est renommé sur place, l'extension suit le fichier
tags-rename-pattern-section = Motif
tags-rename-preview-section = Aperçu
tags-rename-unchanged = inchangé
tags-rename-will-move = { $count } sur { $total } à déplacer
tags-rename-window-title = rox - Renommer les fichiers
tags-repair-affected-files = Fichiers concernés
tags-repair-section = Réparation
tags-repair-check-to-repair = Coche un fichier pour le réparer
tags-repair-scanning = Analyse en cours
tags-repair-scanning-progress = Analyse { $done }/{ $total }
tags-repair-count = { $count ->
    [one] 1 fichier
   *[other] { $count } fichiers
}
tags-repair-count-so-far = { $count } jusqu'ici
tags-repair-label-scope = Portée
tags-repair-no-affected = Aucun fichier concerné trouvé.
tags-repair-no-folder = Aucun dossier à analyser ; ajoutes-en un à la bibliothèque ou choisis-en un.
tags-repair-pick-folder = Choisir un dossier...
tags-repair-progress = Réparation { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Réparer
   *[other] Réparer ({ $count })
}
tags-repair-result = { $count ->
    [one] 1 fichier réparé
   *[other] { $count } fichiers réparés
}
tags-repair-result-failed = { $count ->
    [one] { $count } réparé, { $failed } en échec
   *[other] { $count } réparés, { $failed } en échec
}
tags-repair-scan-first = Analyser d'abord
tags-repair-scan-hint = Analyse pour trouver les fichiers aux tags abîmés qu'une réécriture répare.
tags-repair-select-all = Tout sélectionner
tags-repair-select-none = Tout désélectionner
tags-repair-whole-library = Toute la bibliothèque
tags-repair-window-title = rox - Réparation des tags

tag-write-failed = Le fichier est resté intact : { $detail }
tag-write-lyrics-wipe-failed = Impossible d'effacer les paroles : { $reason }
tag-write-rating-failed = Impossible d'enregistrer la note de { $file } : { $reason }
tag-write-refused-format = rox ne peut pas écrire de tags dans ce type de fichier. Le fichier n'a pas été modifié.
tag-write-refused-fragmented-mp4 = rox ne peut pas écrire de tags dans un MP4 fragmenté qui utilise des décalages absolus. Le fichier n'a pas été modifié.
tag-write-refused-mp3-frame = Ce MP3 contient une trame { $frame } compressée, chiffrée ou groupée que rox ne peut pas réécrire à l'identique. Le fichier n'a pas été modifié.
tag-write-refused-mp4-atom = Ce MP4 contient un tag { $atom } que rox ne peut pas réécrire à l'identique. Le fichier n'a pas été modifié.
tag-write-refused-mp4-entry = Ce MP4 contient une entrée de tag que rox ne sait pas lire. Le fichier n'a pas été modifié.
tag-write-refused-old-musepack = Ce fichier Musepack date d'avant la version 7, et rox ne peut pas y écrire de tags. Le fichier n'a pas été modifié.
tag-write-refused-opus-comment = Ce fichier Opus contient un commentaire que rox ne peut pas réécrire à l'identique. Le fichier n'a pas été modifié.
tag-write-refused-opus-cover = Ce fichier Opus contient une pochette que rox ne sait pas décoder. Le fichier n'a pas été modifié.
tag-write-refused-opus-header = L'en-tête de commentaires de ce fichier Opus ne peut pas être réécrit à l'identique. Le fichier n'a pas été modifié.
tag-write-refused-opus-replaygain = Les fichiers Opus utilisent des gains R128, donc rox n'y écrit pas de tags ReplayGain. Le fichier n'a pas été modifié.
tag-write-refused-opus-stream = Les pages de ce fichier Opus sont agencées d'une façon que rox ne peut pas réécrire sans risque. Le fichier n'a pas été modifié.
tag-write-refused-tempo = rox ne peut pas écrire de tempo dans un fichier MP4. Le fichier n'a pas été modifié.
tag-write-refused-text-tag = rox ne peut pas écrire { $field } dans ce fichier. Le fichier n'a pas été modifié.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = Ce fichier porte plus d'un nom sur le disque (un lien physique). L'enregistrer séparerait ces noms en copies distinctes, alors rox n'y a pas touché. Le fichier n'a pas été modifié. Pour l'enregistrer quand même, activez « Séparer les liens physiques à l'enregistrement » dans les réglages de la bibliothèque.
settings-library-break-hard-links = Séparer les liens physiques à l'enregistrement
    .description = Un fichier qui porte plus d'un nom sur le disque (un lien physique) est refusé quand vous y enregistrez des tags ou une note. Si cette option est activée, l'enregistrement passe : le nom enregistré reçoit sa propre copie avec les nouveaux tags, et tous les autres noms gardent l'ancien fichier tel quel
tag-write-refused-mp4-cover-kind = Les fichiers MP4 stockent les pochettes sans préciser laquelle est laquelle, alors rox ne peut y définir que la pochette avant. Le fichier n'a pas été modifié.
cover-editor-no-slots = rox ne peut pas écrire de pochettes dans chacun des fichiers sélectionnés, il n'y a donc rien à définir. Les pochettes vont dans les fichiers MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio et Musepack.
cover-editor-front-only = Les fichiers MP4 ne gardent qu'une pochette avant, les autres types sont donc masqués tant qu'un tel fichier est sélectionné.
tag-cue-no-home = Une feuille cue n'a pas de ligne pour { $field }. L'écrire dans le fichier audio changerait toutes les pistes qui en sont découpées.
tag-cue-track-number = Le numéro d'une piste cue est sa ligne TRACK dans la feuille, et rox ne renumérote pas une feuille.
tag-cue-album-wide = Une feuille cue contient { $field } une seule fois pour toutes ses pistes. Sélectionnez toutes les pistes de la feuille avec la même valeur pour le changer.
tag-cue-quote = { $field } contient un guillemet double, qu'une feuille cue ne peut pas stocker.
tag-cue-line-break = { $field } contient un saut de ligne, qu'une feuille cue ne peut pas stocker.
tag-cue-unencodable = { $field } contient { $character }, que le texte { $encoding } de cette feuille cue ne peut pas stocker. Enregistrer la feuille en UTF-8 règle le problème.
tag-cue-guessed-encoding = rox ne peut pas être sûr de l'encodage de cette feuille cue, donc { $field } n'accepte ici que des caractères ASCII simples. Enregistrer la feuille en UTF-8 règle le problème.
tag-cue-clear-title = Une piste cue a besoin d'un titre, donc son titre ne peut pas être effacé.
tag-cue-clear-inherited = { $field } de cette piste est la valeur de la feuille cue pour toutes les pistes, donc il ne peut pas être effacé pour cette seule piste.
tag-cue-single-track = Cette feuille cue n'a qu'une piste, donc la bibliothèque affiche les tags du fichier audio et un changement dans la feuille ne se verrait pas.
tag-cue-utf16 = Cette feuille cue est enregistrée en UTF-16, que rox n'écrit pas. L'enregistrer en UTF-8 règle le problème.
tag-cue-duplicate-track = Cette feuille cue donne le même numéro à deux pistes, donc rox ne peut pas savoir quelles lignes changer.
tag-cue-sheet-changed = La feuille cue a changé depuis la dernière analyse. Réanalysez le dossier puis réessayez.
tag-cue-line-encoding = Une ligne que rox changerait ne se relit pas dans l'encodage trouvé pour cette feuille cue. Enregistrer la feuille en UTF-8 règle le problème.
tag-cue-encoding-would-change = Après ce changement, rox ne pourrait plus reconnaître que cette feuille cue est en { $encoding }, et le reste serait mal lu. Enregistrer la feuille en UTF-8 règle le problème.
tag-cue-cover = La pochette d'une piste cue est enregistrée dans son fichier audio, partagée par toutes les pistes qui en sont découpées. Sélectionnez toutes les pistes de ce fichier dans l'éditeur de pochettes pour la changer.
tag-cue-unchanged = La feuille cue n'a pas été modifiée.
tag-write-failed-missing = Le fichier n'est plus là, donc rien n'a été écrit.
tag-write-failed-not-a-file = C'est un dossier, pas un fichier de musique, donc rien n'a été écrit.
tag-write-failed-unreadable = rox n'a pas pu lire les tags de ce fichier, donc il n'en a écrit aucun. Le fichier n'a pas été modifié : { $detail }
tag-write-failed-read-only = Le fichier est en lecture seule, alors rox n'y a pas touché. Rendez-le modifiable et enregistrez à nouveau.
tag-write-failed-folder-read-only = rox ne peut pas créer de fichiers dans le dossier de ce fichier, et il enregistre via une copie placée là. Le fichier n'a pas été modifié.
tag-write-failed-disk-full = Il n'y a pas assez d'espace libre pour la copie via laquelle rox enregistre. Le fichier n'a pas été modifié.
tag-write-failed-copy = rox n'a pas pu créer la copie via laquelle il enregistre. Le fichier n'a pas été modifié : { $detail }
tag-write-failed-write = rox n'a pas pu écrire les tags dans sa copie. Le fichier n'a pas été modifié : { $detail }
tag-write-failed-verify = La copie enregistrée ne s'est pas relue comme prévu, alors rox a gardé l'original : { $detail }
tag-write-failed-replace = rox n'a pas pu mettre la copie enregistrée à la place du fichier. Le fichier n'a pas été modifié : { $detail }
tag-write-failed-crashed = Le lecteur de tags a buté sur quelque chose dans ce fichier. Le fichier n'a pas été modifié.


## Convert
convert-arg-names-file = « { $token } » nomme un fichier ; la destination vient du dossier et du motif
convert-section-output = Sortie
convert-section-preview = Aperçu
convert-arg-not-flag-or-value = « { $token } » n'est ni une option ni la valeur d'une option
convert-check-wrote-nothing = ffmpeg s'est terminé proprement mais n'a rien écrit
convert-custom-ext-empty = L'extension choisit le conteneur, il en faut donc une
convert-custom-ext-invalid = « { $ext } » n'est pas un nom de conteneur ; lettres et chiffres, pas de point
convert-dialog-browse = Parcourir...
convert-dialog-check-passed = ffmpeg a encodé un instant de silence avec ces arguments, donc ils tournent
convert-dialog-check-waiting = Vérifié auprès de ffmpeg dès que tu arrêtes de taper
convert-dialog-checking = Vérification auprès de ffmpeg
convert-dialog-choose-folder = Choisir un dossier où écrire
convert-dialog-convert-button = Convertir
convert-dialog-custom-label = Personnalisé
convert-dialog-custom-menu-item = Personnalisé...
convert-dialog-custom-note = Les arguments se coupent aux espaces, donc pas de guillemets ; les pochettes intégrées ne sont pas copiées pour les formats personnalisés
convert-dialog-format-not-ready = Le format saisi n'est pas encore passé par ffmpeg
convert-dialog-label-extension = Extension
convert-dialog-label-format = Format
convert-dialog-label-into = Dans
convert-dialog-label-named = Nommé
convert-dialog-mirror = Refléter les dossiers de la bibliothèque
convert-dialog-nothing-to-convert = Rien à convertir : chaque ligne est ignorée
convert-dialog-pattern-help = / crée un dossier, le format fixe l'extension
convert-dialog-pick-folder = Choisis un dossier où écrire
convert-dialog-span-note = { $count ->
    [one] { $count } extrait d'une image cue et tagué depuis la bibliothèque
   *[other] { $count } extraits d'une image cue et tagués depuis la bibliothèque
}
convert-dialog-will-convert = { $count } sur { $total } à convertir
convert-dialog-window-title = rox - Convertir
convert-ffmpeg-silent-failure = ffmpeg a échoué sans dire pourquoi
convert-flag-attach = -attach lit un fichier à lui, ce qui n'est pas permis ici
convert-flag-f = L'extension choisit le conteneur, donc -f ne se règle pas ici
convert-flag-i = L'entrée est la piste que tu as choisie, donc -i ne se règle pas ici
convert-flag-n = -n est déjà appliqué à chaque exécution
convert-flag-y = Rien ici n'écrase, donc -y n'est pas disponible ; une destination qui existe est ignorée
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 kbps
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 kbps
convert-preset-wav = WAV
convert-skip-duplicate = deux pistes tombent sur ce nom
convert-skip-exists = déjà là
convert-summary-failed = , { $count } en échec
convert-summary-files = { $count ->
    [one] { $count } fichier
   *[other] { $count } fichiers
}
convert-summary-line = { $files } vers { $dest }
convert-summary-skipped = { $count ->
    [one] , { $count } ignoré
   *[other] , { $count } ignorés
}
convert-summary-stopped = Arrêt après { $files } vers { $dest }
convert-version-answered = { $binary } s'est lancé, sans annoncer de version

## Duplicates
duplicates-auto-select = Sélection auto
duplicates-check-to-trash = Coche les copies pour les mettre à la corbeille
duplicates-copy-count = { $count ->
    [one] 2 copies
   *[other] { $count } copies
}
duplicates-different-albums = albums différents
duplicates-filter-placeholder = Filtrer par titre, artiste ou dossier
duplicates-groups-summary = { $groups ->
    [one]
        { $groups } groupe, { $extras ->
            [one] { $extras } copie en trop
           *[other] { $extras } copies en trop
        }
   *[other]
        { $groups } groupes, { $extras ->
            [one] { $extras } copie en trop
           *[other] { $extras } copies en trop
        }
}
duplicates-library-loading = La bibliothèque charge encore ; réessaie dans un instant.
duplicates-no-duplicates = Aucun doublon trouvé.
duplicates-no-filter-matches = Aucun groupe ne correspond au filtre.
duplicates-policy-newest = Garder le plus récent
duplicates-policy-oldest = Garder le plus ancien
duplicates-policy-quality = Garder la meilleure qualité
duplicates-scan-hint = Analyse la bibliothèque pour trouver les pistes qui apparaissent plus d'une fois.
duplicates-select-none = Tout désélectionner
duplicates-selected-count = { $count ->
    [one] { $count } sélectionné
   *[other] { $count } sélectionnés
}
duplicates-trash-button = { $count ->
    [0] Mettre à la corbeille
   *[other] Mettre à la corbeille ({ $count })
}
duplicates-trash-error = { $name } : { $error }
duplicates-trash-result = { $count ->
    [one] 1 fichier mis à la corbeille
   *[other] { $count } fichiers mis à la corbeille
}
duplicates-trash-result-failed = { $count } mis à la corbeille, { $failed } en échec
duplicates-trashing = Mise à la corbeille { $done }/{ $total }
duplicates-window-title = rox - Doublons

## Étiqueteur de genres

tag-genres-empty = Toutes les pistes ont un genre. Lance quelque chose pour le réétiqueter.
tag-genres-heading = Étiqueter les genres
tag-genres-input-placeholder = Tape un genre
tag-genres-key-pick = Choisir
tag-genres-key-add = Ajouter au champ
tag-genres-key-album = Tout l'album
tag-genres-library-loading = La bibliothèque charge encore ; réessaie dans un instant.
tag-genres-no-file = La bibliothèque n'a aucun fichier pour cette piste.
tag-genres-no-suggestions = Rien à suggérer ; tape un genre.
tag-genres-progress = { $at } sur { $total } sans genre
tag-genres-skip = Passer
tag-genres-thinking = Lecture du voisinage
tag-genres-undo = Annuler
tag-genres-unwritable = Cette piste vit dans une image cue partagée, son genre ne peut pas être écrit. Passe-la.
tag-genres-window-title = rox - Étiqueter les genres
tag-genres-looking-up = Demande à Last.fm
tag-genres-lookup = Chercher sur Last.fm
tag-genres-auto-lookup = Automatiquement
tag-genres-lookup-found = Last.fm tague { $artist } comme : { $tags }
tag-genres-lookup-none = Last.fm n'a aucun tag pour { $artist }.
tag-genres-lookup-off = La recherche d'artistes en ligne est désactivée dans les Réglages.
tag-genres-why-acoustic = { $count ->
    [one] { $count } piste qui sonne pareil
   *[other] { $count } pistes qui sonnent pareil
}
tag-genres-why-album = { $count ->
    [one] { $count } piste sur cet album
   *[other] { $count } pistes sur cet album
}
tag-genres-why-artist = { $count ->
    [one] { $count } piste de cet artiste
   *[other] { $count } pistes de cet artiste
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Étiqueter tout l'album de la piste et sa { $count } voisine
   *[other] Étiqueter tout l'album de la piste et ses { $count } voisines
}
tag-genres-apply = Appliquer
tag-genres-queue-ask = Lancer la file ?
tag-genres-queue-ask-body = Appuyer sur un chiffre ou cliquer sur une suggestion écrit aussitôt ce genre dans le fichier et passe à la piste suivante. Appliquer un genre que tu as tapé fait de même. Annuler rétablit le dernier.
tag-genres-write-ask = Changer le genre en { $genre } ?
tag-genres-write-ask-body = { $count ->
    [one] Cela écrit le genre dans { $count } fichier. Le bouton Annuler rétablit l'ancien.
   *[other] Cela écrit le genre dans { $count } fichiers. Le bouton Annuler rétablit l'ancien.
}
tag-genres-begin = Lancer la file
tag-genres-col-genre = Genre
tag-genres-col-match = Score
tag-genres-col-why = Pourquoi
tag-genres-current-genre = Genre : { $genre }
tag-genres-idle = Rien ne joue. Lance la file pour parcourir les pistes sans genre, ou joue quelque chose pour le réétiqueter.
tag-genres-idle-selected = Rien n'est sélectionné. Sélectionne une piste pour l'étiqueter, ou lance la file pour parcourir les pistes sans genre.
tag-genres-follow = Suivre
tag-genres-no-genre = Pas encore de genre
tag-genres-stop = Arrêter la file
tag-genres-untagged-count = { $count ->
    [one] { $count } piste sans genre
   *[other] { $count } pistes sans genre
}
tag-genres-write-error = { $name } : { $error }
tag-genres-writing = Écriture de { $done } sur { $total }

## Smart playlists
smart-playlist-damaged = Les règles enregistrées de cette playlist sont endommagées et ne peuvent être ni lues ni modifiées.
smart-playlist-edit-title = Modifier la playlist intelligente
smart-playlist-limit-label = Limite
smart-playlist-limit-placeholder = Sans limite
smart-playlist-locked = Les règles de cette playlist ont été enregistrées par une version plus récente de rox et ne peuvent pas être modifiées ici.
smart-playlist-match-count = { $count ->
    [one] 1 piste correspond
   *[other] { $count } pistes correspondent
}
smart-playlist-matched-tracks = Pistes correspondantes
smart-playlist-new-title = Nouvelle playlist intelligente
smart-playlist-no-matches = Aucune piste ne correspond
smart-playlist-query-label = Requête
smart-playlist-sort-default = Ordre par défaut
smart-playlist-sort-added = Date d'ajout
smart-playlist-sort-label = Tri
smart-playlist-unknown-field = « { $field }: » n'est pas un champ, le terme correspond donc comme texte brut
smart-playlist-any-text = N'importe quel texte
smart-playlist-face-rules = Règles
smart-playlist-face-text = Texte
smart-playlist-find-by = Trouver par
smart-playlist-more-tags = Plus de tags
smart-playlist-no-rule = Les règles ne peuvent pas montrer « { $term } », cette requête reste donc en texte
smart-playlist-op-at-least = est au moins
smart-playlist-op-at-most = est au plus
smart-playlist-op-empty = est vide
smart-playlist-op-has = contient
smart-playlist-op-has-not = ne contient pas
smart-playlist-op-in = est dans
smart-playlist-op-is = est
smart-playlist-op-is-not = n'est pas
smart-playlist-op-less = est moins de
smart-playlist-op-more = est plus de
smart-playlist-op-never = jamais
smart-playlist-op-no = non
smart-playlist-op-not-in = n'est pas dans
smart-playlist-op-not-within = pas dans les derniers
smart-playlist-op-older = il y a plus de
smart-playlist-op-within = dans les derniers
smart-playlist-op-yes = oui
smart-playlist-rule-add = Ajouter une règle
smart-playlist-rule-blank = Sans valeur, la règle est ignorée
smart-playlist-rule-blank-number = Sans nombre, la règle est ignorée
smart-playlist-rule-every = Un titre doit remplir toutes les règles
smart-playlist-rule-never-in = Inclut les titres jamais écoutés
smart-playlist-rule-never-out = Exclut les titres jamais écoutés
smart-playlist-rule-number = Saisissez un nombre entier
smart-playlist-rule-length = Saisissez des minutes et des secondes, comme 3:30
smart-playlist-rule-rate = Saisissez une fréquence en kHz, comme 44.1
smart-playlist-rule-path = Saisissez le chemin complet, comme /Music/Jazz
smart-playlist-rule-quote = La recherche ne trouve pas les guillemets, ils sont donc retirés
smart-playlist-rule-subfolders = Les sous-dossiers comptent aussi
smart-playlist-slip-and = « { $word } » est cherché comme texte. Chaque terme doit déjà correspondre, retirez-le
smart-playlist-slip-days = « { $term } » n'est pas un nombre de jours. Écrivez-le comme lastplayed:<200d
smart-playlist-slip-folder = Pour un seul dossier, mettez son chemin complet après le signe égal, comme folder:="/Music/Jazz"
smart-playlist-slip-hyphen = « { $term } » est cherché comme texte. Un tiret n'exclut que sur un champ, comme -title:live
smart-playlist-slip-lyrics = « { $term } » est cherché comme texte, pas dans les paroles. has:lyrics trouve les pistes avec paroles et -lyrics celles sans paroles
smart-playlist-slip-not = « { $word } » est cherché comme texte. Pour exclure, mettez un tiret devant un champ, comme -genre:rock
smart-playlist-slip-number = « { $term } » n'est pas un nombre. Écrivez-le comme { $field }:>=4
smart-playlist-slip-or = Il n'y a pas de OU, « { $word } » est donc cherché comme texte. Chaque terme doit correspondre
smart-playlist-slip-stars = Les notes vont de 0 à 5
smart-playlist-slip-unit = « { $word } » est cherché comme texte. Les jours s'écrivent avec un d sans espace, comme lastplayed:<200d
smart-playlist-slip-year = Les années ne se comparent pas. year:199 trouve les années 1990
smart-playlist-unit-days = { $count ->
    [one] jour
   *[other] jours
}
smart-playlist-unit-days-ago = { $count ->
    [one] jour
   *[other] jours
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Demander
grouping-add-whole = Tout le regroupement
grouping-add-onward = À partir de la piste
grouping-add-picked = Seulement mon choix
grouping-ask-intro = Les pistes d'un album qui ont le même tag Regroupement peuvent aller ensemble, comme des morceaux qui s'enchaînent. Vous en avez choisi certaines sans prendre les autres.
grouping-ask-name = Regroupement : { $name } ({ $album })
grouping-ask-reach = Ce tag dans votre bibliothèque : { $reach }
grouping-ask-more-tracks = { $count ->
    [one] { $count } autre piste
   *[other] { $count } autres pistes
}
grouping-ask-more-groupings = { $count ->
    [one] { $count } autre regroupement
   *[other] { $count } autres regroupements
}
grouping-ask-others = Autres tags Regroupement dans votre bibliothèque : { $count }
grouping-ask-more = { $count } de plus
grouping-ask-queue = Que faut-il mettre dans la file quand vous ajoutez une partie d'un regroupement ?
grouping-ask-playlist = Que faut-il mettre dans une playlist quand vous ajoutez une partie d'un regroupement ?
grouping-ask-whole = Ajoute toutes ses pistes, dans l'ordre de l'album.
grouping-ask-onward = Ajoute la piste choisie et celles qui la suivent.
grouping-ask-picked = Ajoute les pistes choisies et rien d'autre. Prenez ce choix si vos tags Regroupement sont des genres ou des ambiances.
grouping-ask-adds = Cette fois aussi : { $titles }
grouping-ask-adds-count = { $count ->
    [one] Cette fois, cela fait { $count } piste de plus.
   *[other] Cette fois, cela fait { $count } pistes de plus.
}
grouping-ask-adds-none = Cette fois, rien de plus.
grouping-ask-queue-later = rox fera désormais ainsi quand vous ajoutez à la file, sans redemander. Vous pouvez changer cela dans Réglages > Lecture.
grouping-ask-playlist-later = rox fera désormais ainsi quand vous ajoutez à une playlist, sans redemander. Vous pouvez changer cela dans Réglages > Lecture.
grouping-ask-add = Ajouter
playlist-create-not-savable = Nomme la playlist pour l'enregistrer
playlist-create-placeholder = Nom de la playlist
playlist-create-rename-title = Renommer la playlist
playlist-create-title = Nouvelle playlist
playlist-create-folder-title = Nouveau dossier
playlist-create-folder-rename-title = Renommer le dossier
playlist-create-folder-placeholder = Nom du dossier
playlist-create-folder-not-savable = Nomme le dossier pour l'enregistrer
playlist-create-in-folder = Dans { $folder }
playlist-create-in-rox = Dans rox
playlist-create-on-service = Sur { $service }
playlist-create-where = Où
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Donne un titre à la piste pour l'enregistrer
track-title-saving = Enregistrement du titre
track-title-window-title = rox - Renommer la piste

## Cover tools
cover-art-back = Arrière
cover-art-disc = Disque
cover-art-front = Avant
cover-artwork = Illustration
    .description = Quelle image afficher ; un emplacement absent du fichier retombe sur la pochette avant
cover-animated = Pochette animée
    .description = Lit une pochette animée du dossier de l'album, comme cover.gif, cover.webp ou cover.mp4, pendant que la musique joue
cover-animated-needs-ffmpeg = La pochette animée de cet album est une vidéo, et sa lecture nécessite FFmpeg.
cover-disc-style = Style de disque
    .description = Donner à l'illustration l'aspect d'un CD ou de l'étiquette d'un vinyle
cover-disc-off = Désactivé
cover-disc-cd = CD
cover-disc-vinyl = Vinyle
cover-editor-choose-image = Choisir une image
cover-editor-from-folder = Depuis { $file } dans le dossier, pas dans le morceau
cover-editor-multiple = Multiples
cover-editor-none = Aucune
cover-editor-not-an-image = Ce fichier n'est pas une image que rox peut intégrer
cover-editor-not-decoded = Cette image n'a pas pu être décodée
cover-editor-reading = Lecture de la pochette actuelle
cover-editor-remove = Retirer
cover-editor-replace = Remplacer
cover-editor-revert = Rétablir
cover-editor-save-errors = { $count ->
    [one] { $count } fichier a échoué ; { $error }
   *[other] { $count } fichiers ont échoué ; { $error }
}
cover-editor-saving-progress = Enregistrement { $done }/{ $total }
cover-editor-search-online = Chercher en ligne
cover-editor-section = Pochette
cover-editor-slot-back = Pochette arrière
cover-editor-slot-front = Pochette avant
cover-editor-slot-media = Média
cover-editor-slot-artist = Artiste
cover-inspector-window-title = rox - Pochette
cover-inspector-fit = Ajuster
cover-inspector-actual-size = 1:1
cover-inspector-copy = Copier
cover-inspector-save = Enregistrer
cover-inspector-position = { $index } sur { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent } %
cover-inspect = Voir en taille réelle
shader-read-error = lecture de { $path } : { $error }
plugin-sync-still-paging = { $collection } continue de paginer après { $pages } pages
cover-editor-will-remove = Sera retiré
cover-editor-window-title = rox - Pochette
cover-matcher-blocked-fetching = Récupération de l'image complète
cover-matcher-blocked-no-cover = Aucune pochette à définir
cover-matcher-blocked-pick = Choisis une pochette pour la définir
cover-matcher-cover-count = { $count ->
    [one] 1 pochette
   *[other] { $count } pochettes
}
cover-matcher-editor-closed = L'éditeur de pochette a été fermé
cover-matcher-no-covers = Aucune pochette trouvée
cover-matcher-search-failed = Recherche échouée : { $error }
cover-matcher-searching = Recherche
cover-matcher-set-cover = Définir la pochette
cover-matcher-setting = Application...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Format d'image non pris en charge
cover-matcher-window-title = rox - Trouver une pochette
cover-spin = Rotation
    .description = Faire tourner le disque pendant qu'une piste joue ; s'applique à l'emplacement disque ou à un style de disque
cover-spin-disc = Rotation du disque
cover-spin-ramp = Montée en régime
    .description = Le temps que met le disque à atteindre sa pleine vitesse, et à redescendre
cover-spin-speed = Vitesse de rotation
    .description = Pleine vitesse, en tours par minute
cover-fit = Ajustement
    .description = Ajuster montre l'illustration entière ; Rogner remplit le panneau et coupe le débord ; Étirer le remplit sans tenir compte des proportions
cover-fit-crop = Rogner
cover-fit-letterbox = Ajuster
cover-fit-stretch = Étirer
cover-search-blocked-format = Impossible de chercher une pochette : rox ne peut pas l'enregistrer dans ce fichier ({ $format })
cover-search-blocked-missing = Impossible de chercher une pochette : le fichier de ce morceau est introuvable
cover-search-blocked-offline = Impossible de chercher une pochette : toutes les sources de pochettes sont désactivées dans Réglages > { $page }
cover-search-blocked-remote = Impossible de chercher une pochette : ce morceau n'est pas un fichier de cet ordinateur
cover-search-blocked-unlisted = Impossible de chercher une pochette : ce morceau n'est pas dans votre bibliothèque
cover-suggest-confirm = Confirmer
cover-suggest-confirm-hint = Enregistrer cette pochette dans les fichiers de l'album
cover-suggest-failed = Impossible d'enregistrer la pochette : { $reason }
cover-title = Pochette
cover-preset-turntable = Platine
cover-preset-cd-player = Lecteur CD
cover-preset-disc-scan = Scan du disque
cover-preset-preview = Aperçu

## Lyrics
lyrics-always-centered = Toujours centré
    .description = Compléter les extrémités pour que la première et la dernière ligne se centrent aussi
lyrics-bold = Gras
lyrics-build-word-by-word = Suivre les mots chantés
    .description = Faire courir une tête de lecture dans la ligne active. Synchronisées le fait pour les paroles avec un temps par mot, Toujours l'estime pour les autres
lyrics-edge-bottom = Bas
lyrics-edge-top = Haut
lyrics-edit-clear = Retirer
lyrics-edit-clear-all-times = Tous les temps
lyrics-edit-clear-word-times = Temps des mots
lyrics-edit-detail-by = Feuille par
lyrics-edit-detail-language = Chantée en
lyrics-edit-detail-length = Durée
lyrics-edit-details = Détails
lyrics-edit-details-fill = Reprendre de la piste
lyrics-edit-format-plain = texte brut
lyrics-edit-hint-line = pour horodater une ligne, ou
lyrics-edit-hint-to-save = pour enregistrer,
lyrics-edit-hint-word = pour horodater un mot
lyrics-edit-language-invalid = Un code de langue ressemble à en, ja ou ja-Latn
lyrics-edit-loading = Chargement de la feuille
lyrics-edit-lyrics = Modifier les paroles
lyrics-edit-needs-times = Les traductions, lectures et voix s'affichent dès que les lignes ont des temps
lyrics-edit-offset = Décalage
lyrics-edit-offset-unit = s
lyrics-edit-reading = Lecture
lyrics-edit-reading-for = Lecture de
lyrics-edit-reading-kana = Écris la lecture en hiragana ou en katakana
lyrics-edit-reading-kanji-only = Une lecture se place sur les kanji seuls, alors sélectionne seulement les kanji
lyrics-edit-reading-pick = Sélectionne des kanji dans les paroles, ou place le curseur à côté, pour leur donner une lecture
lyrics-edit-reading-placeholder = Comment ça se lit, en kana
lyrics-edit-saves-beside = S'enregistre en { $format } dans { $file }, le fichier { $old } reste
lyrics-edit-saves-sidecar = S'enregistre en { $format } dans { $file }
lyrics-edit-saves-store = S'enregistre en { $format } dans le dossier de paroles de rox
lyrics-edit-saves-tag = S'enregistre en { $format } dans la balise de paroles de la piste
lyrics-edit-saving = Enregistrement
lyrics-edit-section = Paroles
lyrics-edit-stamp = Horodater
lyrics-edit-stamp-time = Horodater { $time }
lyrics-edit-stamp-word = Horodater un mot
lyrics-edit-translating = Traduction de
lyrics-edit-translation = Traduction
lyrics-edit-translation-no-line = Place le curseur sur une ligne de paroles pour la traduire
lyrics-edit-translation-placeholder = Tape la traduction, puis appuie sur Entrée
lyrics-edit-voice = Voix
lyrics-edit-voice-add = Ajouter
lyrics-edit-voice-for = Voix de
lyrics-edit-voice-no-line = Place le curseur sur une ligne de paroles, ou sélectionnes-en plusieurs, pour leur donner une voix
lyrics-edit-voice-none = Aucune voix
lyrics-edit-voice-placeholder = Nouvelle voix
lyrics-edit-warning-count = { $at } sur { $count }
lyrics-edit-warning-empty-voice = Cette voix n'a pas de nom, la ligne n'en a donc aucune
lyrics-edit-warning-line = Ligne { $line }
lyrics-edit-warning-offset = Le décalage n'est pas un nombre, il est donc ignoré
lyrics-edit-warning-orphan-background = Ces chœurs n'ont pas de ligne de paroles au-dessus, ils ne s'affichent donc pas
lyrics-edit-warning-orphan-translation = Cette traduction n'a pas de ligne de paroles au-dessus, elle ne s'affiche donc pas
lyrics-edit-warning-reading = Une lecture s'écrit en kana au-dessus de kanji seuls, celle-ci s'affiche donc comme du texte
lyrics-edit-warning-time = Ce temps est illisible, la ligne ne s'affiche donc pas
lyrics-edit-warning-translation = Le code de langue de cette traduction est illisible, elle ne s'affiche donc pas
lyrics-edit-warning-translation-voice = Une traduction prend la voix de sa ligne, la voix ici est donc ignorée
lyrics-edit-warning-untimed = Cette ligne n'a pas encore de temps, elle ne s'affiche donc pas pendant la chanson
lyrics-edit-warning-word-time = Un temps de mot sur cette ligne est illisible, il s'affiche donc comme du texte
lyrics-edit-window-title = rox - Modifier les paroles
lyrics-fade-lines-in = Faire apparaître les lignes en fondu
    .description = Éclaircir une ligne en fondu quand elle devient la ligne active
lyrics-falloff-edge = Côté de l'atténuation
    .description = De quel côté de la ligne active l'atténuation assombrit
lyrics-find-online = Trouver des paroles en ligne...
lyrics-follow-playback = Suivre la lecture
    .description = Glisser la ligne active vers le milieu quand une feuille synchronisée défile
lyrics-line-accent = Accentuer la ligne en cours
    .description = Afficher la ligne chantée dans la couleur d'accent
lyrics-wheel = Molette de la souris
    .description = Ce que fait la molette quand une feuille synchronisée suit le morceau. Parcourir les paroles fait défiler la feuille sans toucher au morceau, revient à la ligne chantée après quelques secondes et ne fait rien là où une seule ligne tient. Déplacer la lecture avance dans le morceau ligne par ligne
lyrics-wheel-browse = Parcourir les paroles
lyrics-wheel-seek = Déplacer la lecture
lyrics-font = Police
    .description = La typographie des paroles ; par défaut elle suit la police de l'application
lyrics-furigana = Furigana
    .description = Afficher les lectures d'une feuille en petit au-dessus des kanji qu'elles accompagnent
lyrics-gap-threshold = Seuil de blanc
    .description = Combien de temps une intro ou un blanc doit durer avant d'avoir droit à une pause
lyrics-follow-words-off = Non
lyrics-follow-words-synced = Synchronisées
lyrics-follow-words-always = Toujours
lyrics-head-build = Construction
lyrics-head-fill = Remplissage
lyrics-hide-upcoming = Masquer les lignes à venir
    .description = Garder hors de vue chaque ligne que la tête de lecture n'a pas atteinte, pour que la feuille se découvre à mesure
lyrics-one-line = Une ligne à la fois
    .description = N'affiche que la ligne chantée, centrée dans le panneau, pour qu'un panneau bas puisse la contenir
lyrics-lead-in-rest = Pause d'intro
    .description = Afficher une pause vide avant une longue intro, pour que la première ligne arrive en fondu
lyrics-line-falloff = Atténuation des lignes
    .description = De combien chaque ligne s'assombrit par cran d'écart avec la ligne active
lyrics-line-spacing = Interligne
    .description = L'écart entre les lignes synchronisées, en multiple de la taille du texte
lyrics-look-again = Chercher encore
lyrics-mark-dots = Points
lyrics-mark-note = Note
lyrics-marked-notice = Marqué sans paroles
lyrics-matcher-blocked-no-match = Aucune correspondance à appliquer
lyrics-matcher-blocked-pick = Choisis une correspondance à appliquer
lyrics-matcher-blocked-saving = Enregistrement des paroles
lyrics-matcher-match-count = { $count ->
    [one] 1 correspondance
   *[other] { $count } correspondances
}
lyrics-matcher-no-query = Cette piste n'a ni artiste ni titre sur quoi chercher
lyrics-matcher-pick-preview = Choisis une correspondance pour l'aperçu
lyrics-matcher-raw = Texte brut
lyrics-matcher-search-failed = Recherche échouée : { $error }
lyrics-matcher-searching = Recherche
lyrics-matcher-no-matches = Aucune correspondance trouvée
lyrics-matcher-synced-tag = { $provider }  synchronisé
lyrics-matcher-word-synced-tag = { $provider }  synchronisé mot à mot
lyrics-matcher-window-title = rox - Trouver des paroles
lyrics-no-lyrics-notice = Pas de paroles
lyrics-no-lyrics-track = Pas de paroles pour cette piste
lyrics-pick-match = { $count ->
    [one] Voir { $count } correspondance
   *[other] Choisir parmi { $count } correspondances
}
lyrics-read-head-style = Tête de lecture
    .description = Comment la ligne active montre la tête : un remplissage karaoké qui la balaie, ou chaque mot qui se construit à son tour
lyrics-rest-in-gaps = Pause dans les blancs
    .description = Passer à une pause vide pendant un long passage instrumental au lieu de tenir la dernière ligne
lyrics-rest-marker = Marqueur de pause
    .description = Ce qu'affiche une ligne sans mots dans une feuille synchronisée, les blancs et les lignes vides
lyrics-hide-notices = Masquer les avis vides
    .description = Laisse la face vide sans morceau ou sans paroles ; le bouton de recherche et le nom du morceau suivent toujours leurs propres interrupteurs
lyrics-hide-empty = Replier sans paroles
    .description = Sans morceau ou sans paroles, le panneau ne prend aucune place et les panneaux autour se resserrent
lyrics-search-button = Bouton de recherche en ligne
    .description = Afficher le bouton de recherche sur la face vide ; le menu contextuel trouve toujours les paroles
lyrics-search-online = Chercher en ligne
lyrics-show-song-name = Afficher le nom du morceau
    .description = Afficher le nom de la piste sur la face vide, au-dessus de la mention Pas de paroles
lyrics-text-size = Taille du texte
    .description = Le texte des paroles ; la hauteur des lignes synchronisées le suit
lyrics-title = Paroles
lyrics-title-unsynced = Titre sur feuille non synchronisée
    .description = Épingler le titre de la piste au-dessus d'une feuille non synchronisée, pour qu'un panneau court l'affiche quand même
lyrics-translation = Traduction
lyrics-translations = Traductions
    .description = Afficher la traduction d'une feuille en ligne plus petite sous chaque parole ; le menu choisit la langue quand il y en a plusieurs
lyrics-unsure-notice = Aucune correspondance n'était assez sûre pour être enregistrée
lyrics-unsung-dim = Atténuation du non chanté
    .description = À quel point le remplissage assombrit la part de la ligne active qui n'est pas encore chantée
lyrics-voice-colours = Colorer les voix
    .description = Teinter les lignes de chaque voix d'un duo ou d'un chant à plusieurs pour les distinguer du reste
lyrics-wipe-lyrics = Effacer les paroles
lyrics-word-accent = Accentuer les nouveaux mots
    .description = Avec Construction, chaque mot apparaît dans la couleur d'accent, puis prend la couleur du texte
lyrics-wrap-lines = Renvoyer les lignes longues
    .description = Laisser une ligne trop large pour le panneau passer sur une autre rangée au lieu d'être coupée
lyrics-preset-karaoke = Karaoké
lyrics-preset-teleprompter = Téléprompteur
lyrics-preset-quiet = Discret

## Analysis passes
pass-acoustic-body = { $model } détermine à quoi ressemble chacune, pour que la bibliothèque puisse trouver de la musique proche de ce qui joue. Tout tourne sur cette machine, et tout ce qui est déjà décrit est ignoré. { $lands }
pass-acoustic-lands-database = Les résultats vont dans la base de données de la bibliothèque et tes fichiers ne sont pas touchés.
pass-acoustic-lands-tags = Les résultats vont dans la base de données de la bibliothèque et, pour le MP3, le FLAC, l'Opus, le WavPack, le Monkey's Audio et le Musepack, dans les tags de chaque fichier aussi, pour qu'ils soient conservés si la base est reconstruite. Les autres formats ne gardent que la copie en base.
pass-acoustic-title = { $count ->
    [one] Analyser { $count } piste ?
   *[other] Analyser { $count } pistes ?
}
pass-analyze = Analyser
pass-estimate-at = { $estimate } avec { $workers_phrase }.
pass-estimate-button = Estimer
pass-estimating = Estimation...
pass-measure = Mesurer
pass-no-estimate = Rien n'a encore tourné sur cette machine, donc il n'y a pas d'estimation. Estimer chronomètre quelques pistes et en déduit le reste.
pass-replaygain-body = Chaque fichier est décodé et mesuré pour pouvoir jouer au volume auquel il a été masterisé. Les albums sont mesurés en entier quand aucune de leurs pistes n'a de gain. { $lands }
pass-replaygain-lands-database = Les chiffres vont dans la base de données de la bibliothèque et tes fichiers ne sont pas touchés.
pass-replaygain-lands-tags = Les chiffres sont réécrits dans les tags de chaque fichier, là où tous les autres lecteurs les lisent.
pass-replaygain-title = { $count ->
    [one] Mesurer { $count } piste ?
   *[other] Mesurer { $count } pistes ?
}
pass-tempo-body = Deux fenêtres d'une demi-minute de chaque fichier sont décodées et les temps comptés, et d'autres fenêtres sont lues quand ces deux-là ne s'accordent pas, pour que la bibliothèque puisse montrer à quel tempo tourne une piste. Ça marche mieux sur de la musique enregistrée au clic et ça ignore tout ce qui ne se mesure pas. Les chiffres vont dans la base de données de la bibliothèque et tes fichiers ne sont pas touchés.
pass-tempo-retry-body = Une passe précédente a déjà écouté ces pistes et n'y a trouvé aucun tempo. Réessayer les décode toutes une fois de plus, ça ne vaut donc le coup qu'une fois le comptage des temps amélioré.
pass-tempo-retry-title = { $count ->
    [one] Réécouter { $count } piste refusée ?
   *[other] Réécouter { $count } pistes refusées ?
}
pass-tempo-title = { $count ->
    [one] Trouver le tempo de { $count } piste ?
   *[other] Trouver le tempo de { $count } pistes ?
}
pass-timing = Chronométrage de quelques pistes
pass-timing-failed = Impossible de chronométrer cette bibliothèque : { $error }
pass-fill = Remplir
pass-sortnames-body = Chaque artiste est cherché sur MusicBrainz pour la graphie latine sous laquelle il se classe, afin que 米津玄師 se range à Y. Le service autorise une requête par seconde, et c'est ce qui donne le rythme. Les réponses vont dans la base de la bibliothèque ; vos fichiers ne sont jamais touchés.
pass-sortnames-scope-all = Chercher aussi les noms qui se classent déjà en alphabet latin
pass-romanize = Romaniser
pass-romanize-body = Chaque titre, album et artiste encore sans nom de tri est lu en lettres latines, pour que レモン se trouve en tapant "lemon". Le coréen et le chinois n'ont besoin de rien. Les kanji japonais demandent le dictionnaire de Réglages > Bibliothèque, et IPADIC se trompe assez souvent sur les noms pour que l'éditeur d'étiquettes soit là pour corriger. Les réponses vont dans la base de la bibliothèque ; vos fichiers ne sont jamais touchés.
pass-romanize-title = { $count ->
    [one] Lire 1 nom en lettres latines ?
   *[other] Lire { $count } noms en lettres latines ?
}
pass-romanize-skips-kanji = { $kanji } valeurs sur { $total } sont en kanji et seront passées tant que le dictionnaire japonais n'est pas installé. À récupérer dans Réglages > Bibliothèque.
pass-sortnames-title = { $count ->
    [one] Chercher 1 artiste ?
   *[other] Chercher { $count } artistes ?
}
pass-workers = Processus

## Search
quick-play-comfortable-rows = Lignes aérées
    .description = Donner plus de hauteur à chaque résultat
settings-application-show-in = Clics sur un album ou un artiste
    .description = Adaptatif ajoute un tag au champ de requête si l'espace de travail en a un et ouvre la recherche sinon. Recherche ouvre toujours la recherche, même depuis le champ de requête
settings-application-show-in-search = Recherche
settings-application-show-in-adaptive = Adaptatif
quick-play-whole = Albums, artistes et genres
    .description = Ce que fait un clic sur un album, un artiste ou un genre dans les résultats
quick-play-whole-show = Afficher
quick-play-track = Pistes
    .description = Ce que fait un clic sur une piste dans les résultats
quick-play-dim = Assombrir l'arrière-plan
    .description = Assombrir la fenêtre principale derrière la recherche
quick-play-keep-open = Garder ouverte
    .description = Laisser la recherche ouverte sur la fenêtre principale après un choix
quick-play-terms = Termes de recherche
    .description = Afficher des termes comme title: et year: sous les résultats
quick-play-display = Options d'affichage
quick-play-cover = Pochette
    .description = Afficher une vignette de pochette à gauche de chaque résultat
quick-play-duration = Durée
    .description = Afficher la durée de chaque résultat à droite
quick-play-search-placeholder = Rechercher dans la bibliothèque
quick-play-library-empty = La bibliothèque est vide
quick-play-subtitle = Sous-titre
    .description = Afficher l'artiste et l'album sous chaque résultat
quick-play-syntax-absent = Les lignes sans aucune valeur
    .example = -year
quick-play-syntax-exclude = Tout sauf les correspondances
    .example = -genre:rock
quick-play-syntax-field = Cibler un champ, guillemets pour une valeur avec espaces
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Tout autre tag de vos fichiers, par son nom
    .example = tag:mood:calm
quick-play-syntax-free = Correspond au titre, à l'artiste, à l'artiste de l'album, à l'album ou au genre
    .example = daft punk
quick-play-syntax-numeric = Comparer un nombre ; plays:0 et added:<90d marchent pareil
    .example = rating:>=4
quick-play-syntax-length = Plus de cinq minutes
    .example = length:>5:00
quick-play-syntax-lyrics = Les pistes avec paroles
    .example = has:lyrics
quick-play-syntax-title = Syntaxe de recherche
quick-play-syntax-year = Des chiffres, donc un préfixe prend toute la décennie
    .example = year:199
quick-play-hint-folder = un dossier et ce qu'il contient
quick-play-hint-not-within = { $count ->
    [one] pas dans le dernier jour
   *[other] pas dans les { $count } derniers jours
}
quick-play-hint-not-within-or-never = { $count ->
    [one] pas dans le dernier jour, ou jamais
   *[other] pas en { $count } jours, ou jamais
}
quick-play-hint-older = { $count ->
    [one] il y a plus d'un jour
   *[other] il y a plus de { $count } jours
}
quick-play-hint-played = écouté au moins une fois
quick-play-hint-played-more = { $count ->
    [one] écouté plus d'une fois
   *[other] écouté plus de { $count } fois
}
quick-play-hint-stars = { $count ->
    [one] 1 étoile
   *[other] { $count } étoiles
}
quick-play-hint-stars-up = { $count ->
    [one] 1 étoile ou plus
   *[other] { $count } étoiles ou plus
}
quick-play-hint-unplayed = jamais écouté
quick-play-hint-unrated = sans note
quick-play-hint-within = { $count ->
    [one] dans le dernier jour
   *[other] dans les { $count } derniers jours
}
quick-play-syntax-folder = Un dossier et ce qu'il contient, par n'importe quelle partie de son chemin
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Ce dossier seul et ce qu'il contient, par son chemin complet
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Écouté dans les 30 derniers jours
    .example = lastplayed:<30d
quick-play-syntax-stale = Pas écouté dans les 200 derniers jours, ou jamais
    .example = -lastplayed:<200d
quick-play-tag-album = Album
quick-play-tag-artist = Artiste
quick-play-tag-genre = Genre

## Drawer panel
drawer-add-tooltip = Ajouter un panneau tiroir
drawer-slot-drawer = Panneau du tiroir : { $panel }
drawer-answers = Répond à
    .description = Quels choix ouvrent le tiroir : seulement ceux de son propre panneau principal, ou ceux de n'importe quel panneau hors de lui
drawer-dim = Assombrir
    .description = À quel point le panneau principal s'assombrit derrière le tiroir ouvert
drawer-edge = Bord
    .description = Le bord contre lequel le tiroir se pose et depuis lequel il sort
drawer-edge-bottom = Bas
drawer-edge-top = Haut
drawer-handle = Poignée
    .description = Afficher la prise au bord du panneau. Masquée, rien du tiroir n'apparaît avant un choix, et la prise reste ensuite tant que la sélection tient, pour qu'un tiroir replié puisse être ressorti
drawer-open-on = Ouvrir sur
    .description = Se poser sur la poignée ouvre toujours le tiroir ; la sélection ajoute un choix dans le panneau principal
drawer-pin-open = Garder ouvert
drawer-reveal = Recouvrement
    .description = Quelle part du panneau le tiroir ouvert couvre
drawer-scope-elsewhere = Ailleurs
drawer-scope-main = Panneau principal
drawer-title = Tiroir
drawer-trigger-hover = Survol
drawer-trigger-selection = Sélection

## Popover panel

popover-color = Couleur
popover-empty = Vide. Activez le mode conception pour ajouter un panneau
popover-fit = Ajuster au contenu
    .description = S'ouvre à la hauteur de la liste qu'elle contient, quelle que soit la hauteur ci-dessous. Un panneau sans hauteur propre s'ouvre à la hauteur ci-dessous
popover-height = Hauteur
    .description = La hauteur du panneau à l'ouverture. Elle se réduit dans une fenêtre trop petite
popover-icon = Icône
    .description = L'icône du bouton. Sans icône ni libellé, il prend celle du panneau qu'il ouvre
popover-label = Libellé
    .description = Le texte du bouton, à côté de l'icône ou à sa place
popover-preset-playback-menu = Menu de lecture
popover-slot-panel = Panneau de la bulle : { $panel }
popover-title = Bulle
popover-width = Largeur
    .description = La largeur du panneau à l'ouverture. Elle se réduit dans une fenêtre trop petite

## Mini player
mini-tip-back = Retour à la disposition complète
mini-tip-shrink = Réduire au mini-lecteur

## System tray
tray-open = Ouvrir
tray-pause = Pause
tray-play = Lire
tray-quit = Quitter

## Window controls
window-controls-close = Fermer
window-controls-maximize = Agrandir
window-controls-exit-fullscreen = Quitter le plein écran
window-controls-fullscreen-zoom = Plein écran, ou Option-clic pour zoomer
window-controls-mini-toggle = Bascule mini
window-controls-minimize = Réduire
window-controls-pieces = Boutons
    .description = Fais glisser le long de la barre pour réordonner ; fais glisser entre les rangées, ou utilise le x et le plus d'une pastille, pour masquer et afficher. La bascule mini apparaît dès qu'une disposition mini est assignée
window-controls-pin = Épingler
window-controls-pin-mini-only = Épingler seulement en mini
    .description = Afficher le bouton d'épinglage seulement quand la fenêtre est sur la disposition mini. Sous Wayland, l'épinglage demande KWin et une installation hors Flatpak
window-controls-pin-tip-off = Ne plus garder au-dessus des autres fenêtres
window-controls-pin-tip-on = Garder au-dessus des autres fenêtres
window-controls-style = Style
    .description = Icônes plates, ou les feux tricolores de macOS
window-controls-style-icons = Icônes
window-controls-title = Contrôles de fenêtre
window-controls-traffic-lights = Feux tricolores

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Analyse
viz-section-color = Couleur
viz-section-peaks = Crêtes
viz-section-playback = Lecture
viz-section-scale = Échelle
viz-section-signal = Signal

## Spectrum panel
spectrum-attack = Attaque
    .description = Le temps qu'une bande met pour monter presque jusqu'à un niveau plus fort
spectrum-axis-labels = Étiquettes d'axe
    .description = Marquer la plage sur le panneau : octaves (C1, C2, ...) ou fréquences (100, 1k, 10k)
spectrum-bar-gap = Écart des barres
    .description = Espace entre les barres, des écarts plus larges font tenir moins de barres
spectrum-bar-width = Largeur des barres
    .description = L'épaisseur de chaque barre, des barres plus fines font tenir plus de bandes
spectrum-block-gap = Écart des blocs
    .description = La jointure entre les cellules d'une pile
spectrum-block-height = Hauteur des blocs
    .description = La hauteur de chaque cellule d'une pile
spectrum-cap-gravity = Gravité des crêtes
    .description = À quelle vitesse les marques de crête retombent une fois la bande redescendue
spectrum-ceiling = Plafond
    .description = Niveau qui remplit une bande jusqu'en haut, si bien que tout ce qui est plus fort s'y bloque
spectrum-fft-size = Taille de FFT
    .description = Fenêtre d'analyse ; courte elle réagit vite, longue elle résout plus fin
spectrum-floor = Plancher
    .description = Niveau au pied des bandes, si bien que tout ce qui est plus faible ne dessine rien
spectrum-frequency-scale = Échelle de fréquence
    .description = Comment les bandes se répartissent sur la plage : log donne à chaque octave la même largeur, mel suit la perception de la hauteur, linéaire donne à chaque hertz la même largeur
spectrum-gradient-base-color = Couleur de base
    .description = L'extrémité calme du dégradé personnalisé
spectrum-gradient-cover = Pochette
spectrum-gradient-curve = Courbe
    .description = Le niveau à atteindre avant de prendre la couleur de pointe. 1 mélange uniformément, plus haut la réserve aux crêtes
spectrum-gradient-mode = Dégradé
    .description = Colorer les bandes selon le volume : le dégradé du thème, les couleurs de la pochette quand les couleurs du morceau sont actives, ou une paire personnalisée
spectrum-gradient-theme = Thème
spectrum-gradient-tip-color = Couleur de pointe
    .description = L'extrémité forte du dégradé personnalisé
spectrum-high-bound-description = Fréquence la plus haute analysée par les barres
spectrum-high-fft-size = Taille de FFT haute
    .description = Fenêtre d'analyse pour les bandes au-dessus de la coupure
spectrum-hold-on-pause = Figer en pause
    .description = Garder les barres en place pendant la pause au lieu de les laisser tomber au silence
spectrum-labels-frequency = Fréquence
spectrum-labels-pitch = Hauteur
spectrum-level-lines = Lignes de niveau
    .description = Tracer des lignes en travers du panneau à des niveaux fixes
spectrum-level-marks = Repères de niveau
    .description = Annoter les lignes de niveau en dBFS
spectrum-low-bound-description = Fréquence la plus basse analysée par les barres
spectrum-orientation = Orientation
    .description = Le bord depuis lequel les bandes poussent
spectrum-outline-bars = Barres en contour
    .description = Dessiner chaque barre en contour creux au lieu d'un dégradé plein
spectrum-outline-width = Épaisseur du contour
    .description = L'épaisseur du trait des barres creuses
spectrum-peak-caps = Marques de crête
    .description = Tenir une marque au sommet récent de chaque bande
spectrum-release = Relâchement
    .description = Le temps qu'une bande met pour redescendre presque entièrement une fois le son retombé
spectrum-scale-linear = Linéaire
spectrum-scale-log = Log
spectrum-scale-mel = Mel
spectrum-section-bands = Bandes
spectrum-split-at = Coupure à
    .description = Où les zones se rejoignent, aligné sur la barre la plus proche
spectrum-split-zones = Zones séparées
    .description = Analyser en dessous et au-dessus d'une fréquence de coupure avec des tailles de fenêtre différentes
spectrum-style = Style
    .description = Barres classiques, blocs façon LED, ou une ligne pleine
spectrum-style-bars = Barres
spectrum-style-blocks = Blocs
spectrum-style-line = Ligne
spectrum-symmetry = Symétrie
    .description = Replier le spectre autour du centre ; en avant met les graves sur les bords, en arrière les fait se rejoindre au milieu
spectrum-symmetry-forward = En avant
spectrum-symmetry-reverse = En arrière
spectrum-preset-retro = Rétro
spectrum-preset-smooth = Fluide
spectrum-preset-ambient = Ambiance
spectrum-preset-analyzer = Analyseur

## Waveform panel
waveform-bar-gap = Écart des barres
    .description = Espace entre les barres, zéro les fond en une forme pleine
waveform-bar-width = Largeur des barres
    .description = L'épaisseur de chaque barre
waveform-outline = Contour
    .description = Tracer les barres au lieu de les remplir ; des barres fondues ne font qu'une seule forme
waveform-loudness = Bande de volume
    .description = Tracer le niveau RMS comme une bande plus plate à l'intérieur de l'enveloppe des crêtes
waveform-shade-played = Ombrer la partie lue
    .description = Teinter le fond derrière la partie du morceau déjà lue
waveform-split-bars = Séparer les couleurs des barres
    .description = Choisir soi-même la couleur des barres de chaque côté de la tête de lecture, à la place de la source de couleur
waveform-played-bars = Barres lues
    .description = Les barres derrière la tête de lecture
waveform-unplayed-bars = Barres à venir
    .description = Les barres encore devant la tête de lecture
waveform-gradient-mode = Source des couleurs
    .description = Où l'enveloppe et la bande prennent leurs couleurs : l'accent, le dégradé du thème, la pochette, ou une paire personnalisée
waveform-scrobble-marker = Marque de scrobble
    .description = Une ligne fine là où la piste compte comme scrobblée sur Last.fm
waveform-bookmarks = Signets
    .description = Les signets de la piste en cours en chevrons le long du bord inférieur : clic pour y sauter, clic droit pour modifier
waveform-split-channels = Séparer les canaux
    .description = Une rangée par canal, gauche au-dessus de droite ; les pistes mono restent sur une seule rangée
waveform-live-mode = Forme en direct
    .description = Ce que la bande dessine pendant qu'un flux radio joue : rien, le son du flux lui-même, ou une forme qu'elle dessine seule
waveform-live-trace = Tracé
waveform-live-motion = Mouvement
waveform-live-window = Fenêtre en direct
    .description = Secondes d'un flux radio que couvre le tracé défilant ; une fenêtre plus large réduit la vitesse de défilement
waveform-live-expression = Expression de mouvement
    .description = x va de 0 à 1 sur la largeur de la bande, t est le temps en secondes de l'horloge du panneau ; sin cos tan abs sqrt exp ln floor min max clamp mix, avec + - * / ^ pi et les parenthèses
waveform-live-expression-error = { $reason }, la bande dessine donc la forme par défaut

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = caractère inattendu à la position { $at }
expr-error-unknown = nom inconnu à la position { $at }
expr-error-arity = mauvais nombre d'arguments à la position { $at }
expr-error-unclosed = parenthèse non fermée à la position { $at }
expr-error-ended = l'expression s'arrête trop tôt à la position { $at }
expr-error-trailing = texte en trop à la position { $at }
expr-error-too-deep = imbriqué trop profondément à la position { $at }
expr-error-too-long = trop long à la position { $at }

waveform-section-live = En direct
waveform-streaming = EN STREAMING
waveform-unavailable = Forme d'onde indisponible pour cette piste
waveform-preset-progress = Progression
waveform-preset-solid = Plein
waveform-preset-outline = Contour
waveform-preset-stereo = Stéréo
waveform-preset-blocks = Blocs

## VU panel
vu-ballistics = Balistique
    .description = VU intègre le volume lentement ; Crête monte d'un coup et redescend doucement
vu-ballistics-peak = Crête
vu-ballistics-vu = VU
vu-cap-gravity = Gravité des crêtes
    .description = À quelle vitesse les marques de crête retombent une fois l'indicateur redescendu
vu-channels = Canaux
    .description = Séparer la paire stéréo, ou tout replier sur un seul indicateur
vu-channels-mono = Mono
vu-channels-stereo = Stéréo
vu-db-scale = Échelle dB
    .description = Tracer des lignes de repère étiquetées aux marques de dB derrière les indicateurs
vu-gradient-mode = Dégradé
    .description = Colorer les indicateurs selon le niveau : le dégradé du thème, les couleurs de la pochette quand les couleurs du morceau sont actives, ou une paire personnalisée
vu-hold-on-pause = Figer en pause
    .description = Garder les indicateurs en place pendant la pause au lieu de les laisser tomber au silence
vu-orientation = Orientation
    .description = Le bord depuis lequel les indicateurs poussent
vu-peak-caps = Marques de crête
    .description = Tenir une marque au sommet récent de chaque indicateur
vu-section-meter = Vumètre
vu-segment-gap = Écart des segments
    .description = La jointure entre les cellules d'une pile
vu-segment-height = Hauteur des segments
    .description = La hauteur de chaque cellule d'une pile
vu-style = Style
    .description = Une colonne pleine, ou des segments façon LED
vu-style-continuous = Continu
vu-style-segments = Segments
vu-preset-analog = Analogique
vu-preset-led-ladder = Échelle LED
vu-preset-peak-hold = Maintien crête
vu-preset-mono-strip = Bande mono

## Spectrogram panel
spectrogram-ceiling = Plafond
    .description = Niveau qui correspond à l'extrémité claire de la palette, si bien que tout ce qui est plus fort s'y bloque
spectrogram-colormap = Palette de couleurs
    .description = Comment le volume se traduit en couleur
spectrogram-colormap-cover = Pochette
spectrogram-colormap-grayscale = Niveaux de gris
spectrogram-colormap-ice = Glace
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Thème
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Direction
    .description = Le bord par lequel les nouvelles colonnes entrent, ce qui décide aussi si l'axe des fréquences monte le long du panneau ou le traverse
spectrogram-fft-size = Taille de FFT
    .description = Taille de la fenêtre d'analyse, un compromis entre la rapidité d'une colonne à suivre un transitoire et sa capacité à séparer deux notes graves
spectrogram-floor = Plancher
    .description = Niveau qui correspond à l'extrémité sombre de la palette, si bien que tout ce qui est plus faible se lit comme fond
spectrogram-grid = Grille
    .description = Lignes de fréquence par-dessus l'image
spectrogram-high-bound = Limite haute
    .description = Haut de l'axe des fréquences, plafonné sous Nyquist pour écarter les octaves les plus hautes, presque silencieuses
spectrogram-history = Historique
    .description = Combien de colonnes le panneau garde avant que la plus ancienne ne défile hors champ
spectrogram-hold-on-pause = Figer en pause
    .description = Garder l'image figée pendant la pause au lieu d'y faire défiler du silence
spectrogram-labels = Étiquettes
    .description = Les chiffres de fréquence le long de la règle, là où le panneau a la place pour eux
spectrogram-log-scale = Échelle log
    .description = Donner le même espace à chaque octave, la lecture musicale, plutôt que l'espacement régulier en Hz d'un outil de labo
spectrogram-low-bound = Limite basse
    .description = Bas de l'axe des fréquences
spectrogram-section-picture = Image
spectrogram-speed = Vitesse
    .description = À quelle vitesse l'image défile, en colonnes par seconde
spectrogram-preset-lab = Labo
spectrogram-preset-waterfall = Cascade
spectrogram-preset-ambient = Ambiance
spectrogram-preset-low-end = Graves

## Oscilloscope panel

oscilloscope-channels = Canaux
    .description = Replier en une seule courbe, superposer les deux, ou empiler un cadre pour chacune
oscilloscope-channels-mono = Mono
oscilloscope-channels-overlay = Superposition
oscilloscope-channels-split = Séparé
oscilloscope-fill = Remplissage
    .description = Un remplissage doux entre la courbe et la ligne centrale
oscilloscope-gain = Gain
    .description = Échelle verticale, pour faire remonter un morceau discret jusqu'à une courbe lisible
oscilloscope-gradient-mode = Dégradé
    .description = Colorer la courbe selon l'excursion : le dégradé du thème, les couleurs de la pochette quand les couleurs du morceau sont actives, ou une paire personnalisée
oscilloscope-grid = Grille
    .description = Tracer le réticule derrière la courbe
oscilloscope-hold-on-pause = Figer en pause
    .description = Garder l'image figée pendant la pause au lieu de laisser la courbe s'aplatir
oscilloscope-line-width = Épaisseur du trait
    .description = L'épaisseur du trait de la courbe
oscilloscope-persistence = Persistance
    .description = Combien de temps les images précédentes traînent derrière la courbe, l'effet de rémanence du phosphore
oscilloscope-section-trace = Tracé
oscilloscope-trigger = Déclenchement
    .description = Démarrer chaque image là où le signal croise le niveau de déclenchement, pour que le contenu périodique reste immobile. Hauteur se cale plutôt sur la période de la note et revient à Montant quand aucune note n'est nette
oscilloscope-trigger-falling = Descendant
oscilloscope-trigger-level = Niveau de déclenchement
    .description = Le niveau auquel le franchissement est recherché
oscilloscope-trigger-off = Désactivé
oscilloscope-trigger-pitch = Hauteur
oscilloscope-trigger-rising = Montant
oscilloscope-window = Fenêtre
    .description = Combien de temps la courbe couvre sur toute la largeur du panneau
oscilloscope-preset-phosphor = Phosphore
oscilloscope-preset-sweep = Balayage
oscilloscope-preset-zoom = Zoom
oscilloscope-preset-stereo = Stéréo

## Shader panel
shader-panel-enable = Activer
shader-panel-inspect = Inspecter
shader-panel-note-empty-body = Choisis un exemple, ou pointe le panneau vers un fichier .wgsl qui définit fs_user(uv).
shader-panel-note-empty-title = Aucun shader chargé.
shader-panel-note-missing-body = Ce panneau renvoie à un shader que l'espace de travail n'a pas, donc il n'y a rien à faire tourner.
shader-panel-note-missing-title = { $name } n'est pas dans les shaders de cet espace de travail.
shader-panel-note-off-body = La source et ses liaisons sont toujours là, elles ne tournent simplement pas.
shader-panel-note-off-title = Ce shader est éteint.
shader-panel-note-pending-body = Il est arrivé avec une disposition ou un espace de travail plutôt que depuis cette machine, donc il reste éteint tant que tu ne l'as pas examiné.
shader-panel-note-pending-title = Ce shader n'a pas encore été examiné.
shader-pending-origin-file = Annoncé comme venant de { $path }
shader-pending-origin-inline = Aucun fichier derrière lui ; la source est arrivée avec la disposition
shader-pending-more-lines = { $count ->
    [one] ... { $count } ligne de plus
   *[other] ... { $count } lignes de plus
}
shader-eject-name-taken = { $name } a déjà { $count } copies numérotées dans les shaders de cet espace de travail
shader-eject-not-in-pool = { $name } n'est pas dans les shaders de cet espace de travail
shader-eject-failed = éjection : { $error }
shader-panel-pick = Choisir un shader
shader-panel-run-shader = Faire tourner le shader
    .description = Éteint garde la source, le signet et les liaisons en place et ne peint rien
shader-panel-section-routes = Routes

## Éditeur de shaders

shader-edit-here = Modifier
shader-editor-window-title = rox - Éditeur de shaders
shader-editor-target-screen = Shader d'écran
shader-editor-target-backdrop = Shader d'arrière-plan
shader-editor-origin-pool = Un shader de l'espace de travail : appliquer atteint chaque surface qui l'utilise
shader-editor-origin-pool-file = Un shader de l'espace de travail, avec sa copie de travail dans { $path }
shader-editor-origin-file = Lié à { $path }, écrit lui aussi à l'application
shader-editor-origin-inline = Le code propre à cette surface
shader-editor-apply = Appliquer
shader-editor-revert = Rétablir
shader-editor-close = Fermer
shader-editor-hint-press = Appuyez sur
shader-editor-hint-apply = pour appliquer
shader-editor-status-unchecked = Rien à vérifier pour l'instant
shader-editor-status-ok = Compile
shader-editor-status-error = Ce shader n'a pas compilé :
shader-editor-section-uniforms = Uniforms
shader-editor-section-textures = Textures
shader-editor-section-slots = Slots
shader-editor-section-signals = Signaux
shader-editor-slot-unnamed = Slot { $n }
shader-editor-signals-empty = Le pool n'a pas encore de signaux. Ajoutez-en dans la fenêtre Signaux et ils apparaîtront ici avec des vumètres en direct.
shader-editor-uniform-time = Secondes depuis le lancement du shader, figées quand le flux l'est
shader-editor-uniform-delta = Secondes depuis sa dernière image, 0 à la première
shader-editor-uniform-resolution = La surface en pixels physiques
shader-editor-uniform-mouse = xy le curseur en pixels physiques, z et w les boutons
shader-editor-uniform-meta-0 = x volume, y position dans la piste, z en lecture, w durée de la piste en secondes
shader-editor-uniform-meta-1 = x luminosité de la page, y thème clair, z présence du curseur, w forme du contenu
shader-editor-texture-screen = Ce qui se trouve sous la surface à cette image
shader-editor-texture-prev = La dernière image de cette surface, pour les traînées

## Genre grid panel
genre-grid-clear-picked = Effacer les genres choisis
genre-grid-desaturate = Désaturer pendant la lecture
    .description = Passer en gris toutes les tuiles sauf celle du genre en cours ; le survol rend sa couleur à une tuile
genre-grid-dim-while-playing = Assombrir pendant la lecture
    .description = Estomper toutes les tuiles sauf celle du genre en cours ; le survol rallume une tuile
genre-grid-follow-description = Défiler jusqu'au genre en cours à chaque changement de morceau
genre-grid-merge-many = Fusionner { $count } genres dans « { $target } »
genre-grid-merge-one = Fusionner « { $source } » dans « { $target } »
genre-grid-pick-filters = Le choix filtre la bibliothèque
    .description = Cliquer sur un genre y restreint tous les panneaux qui suivent la recherche partagée ; désactivé, le clic reste une simple sélection
genre-grid-play-genres = Lire { $count } genres
genre-grid-resume-description = Revenir au genre en cours quand tu arrêtes de parcourir
genre-grid-show-names = Afficher les noms
    .description = Afficher le genre sous chaque tuile au lieu de seulement au survol
genre-grid-smooth-description = Glisser jusqu'au genre au lieu de sauter
genre-grid-tally = { $albums ->
    [one] { $albums } album
   *[other] { $albums } albums
}, { $tracks ->
    [one] { $tracks } piste
   *[other] { $tracks } pistes
}
genre-grid-tile-face = Image de la tuile
    .description = Ce qu'affiche une tuile : les pochettes d'albums du genre, les pochettes teintées de la couleur du genre, ou une carte unie avec le nom posé dessus
genre-grid-unmerge = { $count ->
    [one] Séparer { $count } valeur
   *[other] Séparer { $count } valeurs
}
genre-grid-preset-spotlight = Projecteur
genre-grid-preset-compact = Compact
genre-grid-preset-browse = Parcourir
genre-grid-preset-shelf = Étagère
genre-grid-preset-cards = Cartes

## Artist grid panel
artist-grid-clear-picked = Effacer les artistes choisis
artist-grid-desaturate = Désaturer pendant la lecture
    .description = Passer en gris toutes les tuiles sauf celle de l'artiste en cours ; le survol rend sa couleur à une tuile
artist-grid-dim-while-playing = Assombrir pendant la lecture
    .description = Estomper toutes les tuiles sauf celle de l'artiste en cours ; le survol rallume une tuile
artist-grid-follow-description = Défiler jusqu'à l'artiste en cours à chaque changement de morceau
artist-grid-select-description = Sélectionner l'artiste en cours et défiler jusqu'à lui à chaque changement de morceau, pour qu'une liste qui suit la sélection l'affiche. Juste après que tu as fait défiler la grille, il est seulement sélectionné
artist-grid-group-mode = Une tuile par
    .description = L'artiste de l'album crédité garde les invités d'un disque sur l'artiste qui l'a sorti ; l'artiste de la piste met chaque featuring sur sa propre tuile
artist-grid-pick-filters = Le choix filtre la bibliothèque
    .description = Cliquer sur un artiste y restreint tous les panneaux qui suivent la recherche partagée ; désactivé, le clic reste une simple sélection
artist-grid-play-artists = Lire { $count } artistes
artist-grid-portraits = Portraits d'artistes
    .description = Afficher l'image propre à chaque artiste, cherchée une fois par nom et gardée sur le disque ; désactivé, c'est la pochette du premier album
artist-grid-resume-description = Revenir à l'artiste en cours quand tu arrêtes de parcourir
artist-grid-section-grouping = Regroupement
artist-grid-show-names = Afficher les noms
    .description = Afficher l'artiste sous chaque tuile au lieu de seulement au survol
artist-grid-smooth-description = Glisser jusqu'à l'artiste au lieu de sauter
artist-grid-tally = { $albums ->
    [one] { $albums } album
   *[other] { $albums } albums
}, { $tracks ->
    [one] { $tracks } piste
   *[other] { $tracks } pistes
}
artist-grid-track-artist = Artiste de la piste
artist-grid-preset-spotlight = Projecteur
artist-grid-preset-compact = Compact
artist-grid-preset-browse = Parcourir
artist-grid-preset-shelf = Étagère
artist-grid-preset-portraits = Portraits

## Wall panels
wall-dim-always = Toujours
    .description = Garder les tuiles en retrait même quand rien ne joue ; seule une tuile survolée s'affiche en entier
wall-dim-amount = Intensité
    .description = À quel point les autres tuiles s'estompent ; 100 % les masque
wall-gap = Écart
    .description = Espace entre les tuiles
wall-name-alignment = Alignement des noms
    .description = Aligner les légendes sous leurs tuiles
wall-rounding = Arrondi
    .description = Arrondir les coins de chaque tuile ; 100 % donne un cercle
wall-section-picking = Choix
wall-show-counts = Afficher les totaux
    .description = Le compte d'albums et de pistes sous chaque nom
wall-tile-size = Taille des tuiles
    .description = Le plus grand côté des tuiles ; les colonnes se partagent la largeur du panneau à parts égales

## Metadata panel
metadata-always-edit = Toujours modifier
    .description = Affiche les champs de balises comme des champs de saisie et enregistre la saisie quand un champ perd le focus
metadata-copy-field = Copier { $field }
metadata-cover-background = Pochette en fond
    .description = La pochette de la piste derrière les champs
metadata-cover-opacity = Opacité de la pochette
    .description = À quel point la pochette transparaît derrière les champs
metadata-display = Affichage
    .description = La fiche menée par le titre, ou un tableau plat d'étiquettes et de valeurs depuis le haut
metadata-display-sheet = Fiche
metadata-display-table = Tableau
metadata-custom-add = Ajouter une balise par son nom, par exemple MOOD
metadata-custom-owned = { $name } est l'un des champs du panneau. Cochez-le dans la liste.
metadata-custom-shown = { $name } est déjà dans la liste.
metadata-edit-save = Enregistrer
metadata-edit-too-many = Trop de pistes sélectionnées pour les modifier ici ({ $count }). Utilise l'éditeur de tags.
metadata-edit-tracks = Modification de { $count } pistes
metadata-several-tracks = { $count } pistes sélectionnées
metadata-field-album-artist-sort = Tri de l'artiste d'album
metadata-field-album-sort = Tri de l'album
metadata-field-artist-sort = Tri de l'artiste
metadata-field-bit-depth = Profondeur de bits
metadata-field-bitrate = Débit
metadata-field-bookmarks = Signets
metadata-field-bpm-measured = { $bpm } (mesuré par rox)
metadata-field-codec = Codec
metadata-field-comment = Commentaire
metadata-field-copies = Copies
metadata-field-cover = Pochette
metadata-field-source = Source
metadata-source-local = Local
metadata-source-radio = Radio
metadata-source-subsonic = Subsonic
metadata-source-unknown = Inconnu
metadata-field-station = Station
metadata-field-homepage = Site web
metadata-field-disc = Disque
metadata-field-file = Fichier
metadata-field-first-played = Première écoute
metadata-field-folder = Dossier
metadata-field-gain-album = Gain de l'album
metadata-field-gain-track = Gain de la piste
metadata-field-last-played = Dernière écoute
metadata-field-lastfm-listeners = Auditeurs dans le monde
metadata-field-lastfm-loved = Aimé sur Last.fm
metadata-field-lastfm-plays = Écoutes dans le monde
metadata-field-lastfm-tags = Tags Last.fm
metadata-field-lastfm-user-plays = Vos scrobbles
metadata-field-lyrics = Paroles
metadata-field-mb-country = Pays de sortie
metadata-field-mb-date = Sortie
metadata-field-mb-first-release = Première sortie
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Label
metadata-field-missing = Manque
metadata-field-rank = Rang dans la bibliothèque
metadata-field-recent-plays = Écoutes (30 jours)
metadata-field-sample-rate = Fréquence d'échantillonnage
metadata-field-similar = Titres proches
metadata-field-size = Taille
metadata-field-title-sort = Tri du titre
metadata-field-track = Piste
metadata-fields = Champs
    .description = Quels champs la fiche liste ; un champ sans valeur affiche n/d, et un nom de tri n'apparaît que là où il diffère
metadata-find-online = Chercher les métadonnées en ligne...
metadata-no-library = Aucune bibliothèque
metadata-romanize = Romaniser
metadata-romanize-needs-dictionary = Un nom en kanji a besoin du dictionnaire japonais. À récupérer dans Réglages > Bibliothèque.
metadata-romanize-sort-names = Romaniser les noms de tri
metadata-row-borders-description = Le filet sous chaque ligne du tableau
metadata-cover-embedded = Intégrée, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Masquer les champs vides
    .description = Omettre un champ activé sans valeur plutôt que de le lister comme n/d
metadata-loved-no = Non
metadata-loved-yes = Oui
metadata-lyrics-plain = Texte seul
metadata-lyrics-synced = Synchronisées
metadata-missing-none = Rien
metadata-rank-value = n° { $rank }
metadata-tags-scope-album = (tags de l'album)
metadata-tags-scope-artist = (tags de l'artiste)
metadata-track-of = { $track } sur { $total }
metadata-value-none = n/d
metadata-details = Détails
metadata-details-none = Aucune balise enregistrée
metadata-details-yes = Oui
metadata-details-no = Non
metadata-source = Source
    .description = Suivre ce qui joue ou ce qui est sélectionné, ou lire la bibliothèque en entier
metadata-stripes-description = Teinter une ligne du tableau sur deux
metadata-preset-tagging = Étiquetage
metadata-preset-technical = Technique
metadata-preset-listening = Écoutes
metadata-preset-minimal = Minimal
metadata-preset-overview = Vue d'ensemble

## History panel
history-column-last-played = Dernière écoute
history-live-plays-file = Lit ta propre copie de ce morceau
history-live-plays-station = Lit la station ; ta bibliothèque n'a pas ce morceau
history-empty-never = Toutes les pistes ont été écoutées
history-empty-recent = Aucune écoute pour l'instant
history-headings = Découper la liste récente en séries d'albums ; Étendu ajoute la pochette et les stats
history-title = Historique
history-view-most = Les plus écoutées
history-view-never = Jamais écoutées
history-view-recent = Écoutées récemment
history-view-recent-short = Récentes
history-play-from = Lire depuis
history-unknown-row = Absent de ta bibliothèque ; double-clique pour le lire via un plugin
history-finding = Recherche de { $title } sur { $source }
history-not-found = { $source } ne trouve rien pour { $title }
history-find-failed = Impossible de chercher sur { $source } : { $reason }
history-no-plugins = Aucun plugin actif ne peut chercher ce morceau
history-pick-plugin = Choisis un plugin dans Lire depuis, dans le menu de cette ligne
history-view-row = Vue
    .description = Quelle tranche du relevé d'écoutes le panneau montre
history-preset-timeline = Chronologie
history-preset-charts = Palmarès
history-preset-discover = Découverte

## Folder tree panel
folder-tree-clear-scope = Effacer la portée du dossier
folder-tree-collapse-all = Tout replier
folder-tree-collapse-branch = Replier la branche
folder-tree-cover-art = Pochette
    .description = Afficher la pochette à la place de l'icône de la ligne, sur les dossiers ou les morceaux
folder-tree-cover-folders = Dossiers
folder-tree-cover-songs = Morceaux
folder-tree-empty = Aucun dossier dans la bibliothèque pour l'instant
folder-tree-expand-branch = Déplier la branche
folder-tree-follow-description = Révéler la piste en cours et défiler jusqu'à elle à chaque changement
folder-tree-nonmatch-folders = Dossiers sans correspondance
    .description = Masquer les dossiers sans correspondance, ou les garder estompés
folder-tree-nonmatch-songs = Morceaux sans correspondance
    .description = Dans un dossier qui correspond, estomper les morceaux isolés ou les masquer
folder-tree-play-folder = Lire le dossier
folder-tree-play-songs = { $count ->
    [one] Lire
   *[other] Lire { $count } morceaux
}
folder-tree-resume-description = Revenir à la piste en cours quand tu arrêtes de parcourir
folder-tree-scope-to-folder = Restreindre le filtre au dossier
folder-tree-smooth-description = Glisser jusqu'à la piste au lieu de sauter
folder-tree-stripes-description = Teinter une ligne sur deux pour qu'une arborescence profonde se lise d'un coup d'œil
folder-tree-title = Arborescence
folder-tree-preset-covers = Pochettes
folder-tree-preset-search = Recherche
folder-tree-preset-now-playing = En cours

## Art panel
art-animated = Lit une pochette animée depuis le dossier de l'album, comme cover.gif, cover.webp ou cover.mp4. « Au survol » lit celle qui est sous le pointeur, « Toujours » lit aussi celle au premier plan
art-animated-off = Non
art-animated-hover = Au survol
art-animated-always = Toujours
art-always = Garder les pochettes en retrait même quand rien ne joue ; seule une pochette survolée s'affiche en entier
art-covers-section = Pochettes
art-desaturate = Passer en gris toutes les pochettes sauf celle de l'album en cours ; le survol rend sa couleur à une pochette
art-dim-while-playing = Estomper toutes les pochettes sauf celle de l'album en cours ; le survol rallume une pochette
art-disc-style = Style de disque
    .description = Donner à chaque pochette l'aspect d'un CD ou de l'étiquette d'un vinyle
art-fill-panel = Remplir le panneau
    .description = Dimensionner la pochette centrée sur la seule hauteur du panneau (la largeur en vertical) ; les pochettes latérales débordent du bord au lieu de la rétrécir
art-follow-description = Centrer l'album en cours à chaque changement de morceau
art-glow = Lueur
    .description = Étaler la couleur d'accent derrière la pochette centrée ; avec la teinte de pochette active, elle prend la couleur de l'album en cours
art-label-position = Position du libellé
    .description = Où va le libellé de l'album, en haut, sous la pochette, en bas, ou masqué
art-letter-rail = Rail de saut
    .description = Initiales, années ou étoiles au bord de l'étagère, selon le tri, un clic saute au début du repère
art-layout-section = Disposition
art-perspective = Perspective
    .description = Tourner les pochettes latérales selon l'angle ci-dessous ; désactivé, elles restent plates et carrées, le seul mode où l'arrondi des pochettes s'applique
art-recede = Luminosité en profondeur
    .description = À quel point la pochette la plus au fond est éclairée ; celles qui la séparent du centre se partagent l'écart à parts égales
art-spacing = Espacement des pochettes
    .description = À quelle distance de la pochette centrale se place la première de chaque côté ; passé la moitié, elle la dégage et lui laisse de la place
art-stride = Espacement de la pile
    .description = L'écart entre les pochettes situées derrière la première ; il fixe aussi la distance parcourue par pochette lors d'un glissement
art-visible = Pochettes affichées
    .description = Combien de pochettes se tiennent de chaque côté de celle du centre ; la dernière s'efface en partant
art-tilt = Angle de rotation
    .description = De combien les pochettes latérales pivotent en s'éloignant de vous
art-reflections = Reflets
    .description = Refléter chaque pochette dans le sol sous l'étagère
art-resume-description = Recentrer l'album en cours quand tu arrêtes de parcourir
art-shadows = Ombres
    .description = Une ombre douce sous chaque pochette
art-smooth-description = Glisser jusqu'à l'album au lieu de sauter
art-title = Carrousel d'albums
art-vertical-layout = Disposition verticale
    .description = Empiler l'étagère en colonne qui défile de haut en bas au lieu d'une rangée
art-preset-gallery = Galerie
art-preset-spotlight = Projecteur
art-preset-browse = Parcourir
art-preset-jukebox = Juke-box

## Playlists panel
playlists-art-description = La vignette de pochette des en-têtes dépliés
playlists-line-height-description = Une ligne d'en-tête ; elle se dessine dans les rangées que le bloc a déjà, donc réduire une ligne libère de la place au lieu d'agrandir le bloc
playlists-meta-line = Ligne de détails
playlists-meta-line-description = Ce qu'affiche la deuxième rangée en dessous, de la même façon
playlists-name-line = Ligne du nom
playlists-name-line-description = Ce qu'affiche la première rangée de l'en-tête, de gauche à droite ; un espace ou un séparateur répartit les côtés
playlists-columns = Quelles colonnes de piste s'affichent à côté du titre
playlists-delete = Supprimer la playlist
playlists-delete-body = La playlist disparaît et ses morceaux restent dans la bibliothèque.
playlists-delete-body-service = La playlist est aussi supprimée sur { $service }.
playlists-folder-delete = Supprimer le dossier
playlists-folder-delete-body = Ses playlists et ses dossiers passent dans « { $folder } ». Aucune playlist n'est supprimée.
playlists-folder-delete-body-top = Ses playlists et ses dossiers passent au niveau supérieur. Aucune playlist n'est supprimée.
playlists-folder-delete-body-empty = Le dossier est vide.
playlists-refuse-foreign = « { $name } » ne contient que des pistes de { $source }
playlists-refuse-long = « { $name } » contient plus de { $count } pistes, plus que ce que rox envoie à son service
playlists-refuse-not-offered = « { $name } » ne peut pas être modifiée ainsi depuis rox
playlists-refuse-unread = « { $name } » n'a pas encore été lue en entier depuis son service, ses titres ne peuvent donc pas être modifiés
playlists-refuse-failed = Une modification de « { $name } » n'a pas atteint son service, ses titres ne peuvent donc pas changer tant que rox ne l'a pas relue
playlists-refuse-stale = La playlist a changé pendant la modification, rien n'a donc été modifié. Réessayez.
playlists-refused-service = Impossible de modifier « { $name } » sur son service : { $reason }
playlists-refused-offline = Impossible de joindre le plugin pour modifier « { $name } ». rox la relit depuis son service dès que le plugin tourne.
playlists-refused-moved = « { $name } » ne correspondait plus à son service, rox l'a donc relue sans envoyer la modification. Refaites-la si vous la voulez toujours.
playlists-edit-query = Modifier la requête...
playlists-empty = Aucune playlist pour l'instant, ajoute des pistes ou utilise Nouvelle playlist
playlists-export-tooltip = Exporter une playlist
playlists-headings = Découper les pistes de chaque playlist en séries d'albums ; Étendu ajoute la pochette et les stats
playlists-import-tooltip = Importer une playlist
playlists-import = Importer une playlist...
playlists-imported-fallback = Importée
playlists-new = Nouvelle playlist...
playlists-new-smart = Nouvelle playlist intelligente...
playlists-new-folder = Nouveau dossier...
playlists-move-to-folder = Déplacer vers un dossier
playlists-cut = Couper
playlists-paste = Coller
playlists-top-level = Niveau supérieur
playlists-refuse-drag-out = Les pistes d'une playlist intelligente ne peuvent pas être sorties par glissement
playlists-refuse-edit-query = Modifie la requête pour changer ce que contient une playlist intelligente
playlists-refuse-smart-source = Une playlist intelligente tire ses pistes de sa requête
playlists-remove = { $count ->
    [one] Retirer de la playlist
   *[other] Retirer { $count } de la playlist
}
playlists-rename = Renommer...
playlists-reverse-tooltip = Inverser l'ordre
playlists-title = Playlists
playlists-preset-albums = Albums
playlists-preset-classic = Classique
playlists-preset-covers = Pochettes
playlists-preset-minimal = Minimal

## Queue panel
queue-clear = Vider la file
queue-empty = La file est vide
queue-end-stops = La lecture s'arrête ici : Continuer la lecture est désactivé.
queue-end-repeats = La file d'attente reprend depuis le début : la répétition est activée.
queue-end-repeats-track = Le morceau en cours se répète jusqu'à ce que vous désactiviez la répétition.
queue-end-drawing = Continuer la lecture cherche d'autres morceaux...
queue-end-list = Vers la fin, Continuer la lecture ajoute la suite de la liste.
queue-end-random = Vers la fin, Continuer la lecture ajoute des morceaux au hasard.
queue-end-albums = Vers la fin, Continuer la lecture ajoute d'autres albums.
queue-end-similar = Vers la fin, Continuer la lecture ajoute des morceaux proches de celui de départ.
queue-end-unplayed = Vers la fin, Continuer la lecture ajoute des morceaux, les jamais écoutés d'abord.
queue-end-source = Vers la fin, Continuer la lecture ajoute des morceaux de la même source.
queue-headings = Découper la file en séries d'albums ; Étendu ajoute la pochette et les stats
queue-next = À suivre
queue-next-from = À suivre depuis « { $name } »
queue-next-about = Ces morceaux passent après ceux que vous avez mis en file d'attente. Lancer autre chose les remplace.
queue-next-refill = À suivre depuis Continuer la lecture
queue-next-refill-about = Ajoutés par Continuer la lecture. Lancer autre chose les remplace.
queue-playing-row = Morceau en cours en haut
    .description = Le morceau en cours se place au-dessus de la file, marqué d'une icône de lecture
queue-play-now = Lire maintenant
queue-remove = { $count ->
    [one] Retirer de la file
   *[other] Retirer { $count } de la file
}
queue-upcoming-rows = Morceaux à suivre en dessous
    .description = Ce qui passe après la file s'affiche dessous, en estompé
queue-title = File d'attente
queue-preset-albums = Albums
queue-preset-detailed = Détaillé
queue-widget-always-modal = Toujours ouvrir en modale
    .description = Ouvrir la file dans une modale à chaque fois, au lieu de sauter à un panneau de file déjà ouvert
queue-widget-clear-queue = Vider la file
queue-widget-more = +{ $count } de plus
queue-widget-open-on-click = Ouvrir la file au clic
    .description = Cliquer sur le widget saute à un panneau de file ouvert, ou ouvre la file dans une fenêtre s'il n'y en a pas
queue-widget-section-click = Clic
queue-widget-title = Widget de file
queue-widget-up-next = À suivre

## Biography panel
biography-active-between = Actif de { $from } à { $to }
biography-active-since = Actif depuis { $from }
biography-background = Fond
    .description = Le fanart de l'artiste derrière le texte, assombri et disparaissant vers le bas
biography-background-opacity = Opacité de l'arrière-plan
    .description = À quel point le fanart transparaît derrière le texte
biography-bio-fill = La description remplit l'espace disponible
    .description = Étirer le texte de la biographie pour occuper l'espace disponible
biography-cycle = Faire défiler les images d'en-tête
    .description = Faire tourner la bannière et le fanart de l'artiste dans l'en-tête en fondu enchaîné, et passer de l'une à l'autre à la main avec les flèches qui apparaissent au survol
biography-cycle-interval = Intervalle de défilement
    .description = Combien de temps chaque image d'en-tête reste avant que la suivante apparaisse
biography-fill-width = Remplir la largeur
    .description = Laisser un en-tête haut prendre toute la largeur au lieu de rester plafonné et centré
biography-flag = Drapeau du pays
    .description = Afficher le pays par son drapeau plutôt que par son code à deux lettres
biography-from-lastfm = Depuis Last.fm
biography-from-plugin = Depuis { $plugin }
biography-header-banner = Bannière
    .description = La large bande avec le logo que TheAudioDB garde pour l'artiste, dans l'en-tête
biography-header-blur = Ajuster sur fond flouté
    .description = Proportions désactivées, placer l'image entière dans la bande sur une version floutée d'elle-même plutôt que de la rogner
biography-header-fanart = Fanart
    .description = Les fanarts 16:9 de l'artiste depuis TheAudioDB, dans l'en-tête
biography-header-height = Hauteur de l'en-tête
    .description = La hauteur de la bande d'en-tête en px, et le plafond d'une bande gardée à ses proportions
biography-header-image = Image d'en-tête
    .description = La large bannière de l'artiste en haut, ou le portrait quand il n'y a pas de bannière
biography-header-overlay = Titre sur l'en-tête
    .description = Placer le nom, l'origine et les années sur le bas de l'image d'en-tête plutôt qu'en dessous
biography-hide-empty = Replier sans biographie
    .description = Sans morceau, sans tag d'artiste ou si rien n'est trouvé, le panneau ne prend aucune place et les panneaux autour se resserrent
biography-keep-aspect = Garder les proportions
    .description = Afficher l'en-tête à ses propres proportions au lieu de le rogner pour remplir une bande
biography-limit-bio = Limiter la hauteur de la description
biography-listeners-count = { $count ->
    [one] { $count } auditeur
   *[other] { $count } auditeurs
}
biography-looking-up = Recherche de { $name }
biography-min-height = Hauteur minimale de la description
biography-name-source = Nom depuis
    .description = Quel tag nomme l'artiste : celui du morceau, ou l'artiste de l'album pour une compilation ou un disque plein d'invités
biography-no-artist-tag = Aucun tag d'artiste
biography-no-text = Aucune biographie enregistrée
biography-not-found = Rien trouvé pour { $name }
biography-plays-count = { $count ->
    [one] { $count } écoute
   *[other] { $count } écoutes
}
biography-profile = Origine et années
    .description = Le code pays et les années d'activité, depuis TheAudioDB
biography-refresh = Actualiser
biography-seconds = { $count } s
biography-show-less = Afficher moins
biography-show-more = Afficher plus
biography-similar-artists = Artistes proches
    .description = Les artistes proches d'après les données d'écoute, en puces : un clic ouvre leur fiche, et une loupe sur ceux que la bibliothèque possède les sélectionne dans la recherche
biography-similar-heading = Artistes proches
biography-stats = Stats
    .description = Auditeurs et écoutes sur Last.fm, sous le nom
biography-tags = Tags
    .description = Les tags de genre en rangée de pastilles
biography-title = Biographie
biography-top-tracks = Titres phares
    .description = Les titres les plus écoutés sur Last.fm, un clic lit ceux que la bibliothèque possède et le plus les met en file
biography-top-tracks-count = Nombre de titres
    .description = Combien de titres phares afficher
biography-top-tracks-heading = Titres phares
biography-preset-reader = Lecture
biography-preset-poster = Affiche
biography-preset-discover = Découvrir
biography-preset-compact = Compact

## Status panel
status-count-albums = { $count ->
    [one] { $count } album
   *[other] { $count } albums
}
status-count-artists = { $count ->
    [one] { $count } artiste
   *[other] { $count } artistes
}
status-count-genres = { $count ->
    [one] { $count } genre
   *[other] { $count } genres
}
status-count-plays = { $count ->
    [one] { $count } écoute
   *[other] { $count } écoutes
}
status-count-selected = { $count ->
    [one] { $count } sélectionné
   *[other] { $count } sélectionnés
}
status-count-tracks = { $count ->
    [one] { $count } piste
   *[other] { $count } pistes
}
status-readouts = Relevés
    .description = Fais glisser le long de la barre pour réordonner ; fais glisser entre les rangées, ou utilise le x et le plus d'une pastille, pour masquer et afficher
status-scope-selection = Sélection
status-title = État

## Output panel
output-detail-badge = Badge
output-detail-compact = Compact
output-detail-expanded = Étendu
output-detail-label = Détail
    .description = Badge s'en tient à une pastille avec le reste au survol ; compact donne une ligne à part au titre, pour une barre le long d'un bord ; étendu ajoute les raisons à côté, ou en dessous quand le panneau est trop étroit
output-device-name = Nom du périphérique
    .description = Nommer le périphérique en cours dans le titre ; désactivé, la ligne s'en tient au mode, à la fréquence et au format
output-file-rate = Fréquence du fichier
    .description = Confirmer la fréquence propre du fichier en lecture quand rien ne la convertit. Une conversion est signalée dans tous les cas, puisque c'est de ça que parle l'avertissement
output-mode-exclusive = Exclusif
output-mode-shared = Partagé
output-no-output = Aucune sortie
output-nothing-playing = Rien en lecture
output-pick-another-device = Choisis un autre périphérique, ou désactive l'exclusif
output-headline-numbers = { $rate } Hz, { $channels } can., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } sur { $device }, { output-headline-numbers }
output-fell-back-to-shared = Exclusif est retombé en partagé : { $why }
output-replaygain-levelling = ReplayGain nivelle ce fichier de { $db } dB
output-replaygain-short = ReplayGain { $db } dB
output-rate-resampled = Le fichier en lecture est en { $rate } Hz, rééchantillonné pour atteindre le périphérique
output-rate-resampled-short = Fichier { $rate } Hz rééchantillonné
output-rate-native = Le fichier en lecture est en { $rate } Hz, donc rien ne le rééchantillonne
output-rate-native-short = Fichier { $rate } Hz, sans rééchantillonnage
output-start-track-hint = Lance une piste pour voir le format accepté par le périphérique
output-title = Sortie

## Track columns
columns-album-artist-sort = Tri de l'artiste d'album
columns-album-sort = Tri de l'album
columns-artist-sort = Tri de l'artiste
columns-bits = Bits
columns-bpm = BPM
columns-codec = Codec
columns-cover = Pochette
columns-date = Date
columns-fav = Fav
columns-gain = Gain
columns-kbps = Kbps
columns-khz = kHz
columns-name = Nom
columns-number = Numéro
columns-scanned = Analysé
columns-similar = Proches
columns-source = Source
columns-title-sort = Tri du titre

## Filter panel
filter-add-column = Ajouter une colonne
filter-add-column-tooltip = Ajouter une colonne
filter-add-button = Bouton d'ajout de colonne
    .description = Afficher le bouton d'ajout à droite des colonnes ; le menu du panneau permet aussi d'ajouter des colonnes
filter-all = Tous
filter-clear-filters = Effacer les filtres
filter-clear-selection = Effacer la sélection
filter-empty = Choisis un champ pour commencer à filtrer
filter-over-cap = { $count } de plus, cherchez pour affiner
filter-remove-column = Retirer la colonne

## Query panel
search-chips-below = En dessous
search-chips-inline = En ligne
search-filter-chips = Pastilles de filtre
    .description = Où le champ affiche les filtres actifs
search-placeholder = Interroger la bibliothèque
search-placeholder-opens = Clique pour rechercher

## Playback panel
playback-buttons = Boutons
    .description = Fais glisser le long de la barre pour réordonner ; fais glisser entre les rangées, ou utilise le x et le plus d'une pastille, pour masquer et afficher
playback-continue-down-list = Continuer la lecture, en descendant la liste
playback-continue-off = Continuer désactivé
playback-continue-weighted = Continuer la lecture, jamais écoutées d'abord
playback-crossfade-inside-albums = Dans les albums
playback-crossfade-off = Fondu enchaîné désactivé
playback-crossfade-tip = Fondu enchaîné { $length }
playback-speed-normal = Vitesse normale
playback-speed-tip = Vitesse { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Conserver la hauteur
playback-pitch = Hauteur { $pitch }
playback-speed-pitch-tip = Vitesse { $speed }, hauteur { $pitch }
playback-highlight-circle = Cercle
playback-highlight-square = Carré
playback-hold-draw = { $tip }. Maintiens pour choisir un tirage
playback-hold-length = { $tip }. Maintiens pour choisir une durée
playback-hold-speed = { $tip }. Maintiens pour choisir une vitesse
playback-ab-clear = Effacer A-B
playback-ab-set-a = Marquer A
playback-ab-set-b = Marquer B
playback-ab-tip-a = A à { $a }. Appuyez encore pour marquer B
playback-ab-tip-looping = Répétition de { $a } à { $b }
playback-ab-tip-off = Marquez le début de la section à répéter
playback-hold-order = { $tip }. Maintiens pour choisir un ordre
playback-loop-off = Boucle désactivée
playback-loop-queue = Boucler la file
playback-loop-track = Boucler cette piste
playback-pause = Pause
playback-play-highlight = Surbrillance de lecture
    .description = Le fond d'accent du bouton lecture : un cercle, un carré doux, ou rien
playback-random-draws = Bouton aléatoire
    .description = Ce que joue le bouton
playback-random-tip-random = Lire une piste au hasard
playback-random-tip-similar = Lire une piste comme celle-ci
playback-seek-back-tip = 10 secondes en arrière
playback-seek-forward-tip = 10 secondes en avant
playback-shuffle-off = Aléatoire désactivé
playback-shuffle-random = Aléatoire activé, ordre au hasard
playback-shuffle-similar = Aléatoire activé, ordre par proximité
playback-shuffle-albums = Aléatoire activé, ordre par albums
playback-stop-after-armed = Arrêt après cette piste, armé
playback-stop-after-tip = Arrêter après cette piste
playback-stop-tip = Arrêter et décharger la piste
playback-volume-tip-muted = Réactiver le son, { $percent } %. Clic droit pour le curseur
playback-volume-tip-unmuted = Couper le son, { $percent } %. Clic droit pour le curseur
playback-preset-minimal = Minimal
playback-preset-practice = Entraînement
playback-preset-discovery = Découverte

## Track info panel
track-info-color-output-chip = Colorer la pastille de sortie
    .description = Laisser la pastille virer aux couleurs d'avertissement quand la sortie se rabat ou rééchantillonne. Désactivé, elle garde toujours le même ton discret, et la note au survol explique quand même l'état
track-info-cycle-every = Alterner toutes les
    .description = Combien de temps chaque rangée reste avant le fondu
track-info-cycle-rows = Alterner les rangées
    .description = Montrer les rangées de l'arrangement une à une sur une seule ligne, en fondu entre elles ; une rangée seule s'affiche telle quelle
track-info-delay = Délai
    .description = Combien de temps la ligne se repose à chaque bout avant de repartir
track-info-marquee = Défilement
    .description = Ce que fait une ligne trop longue pour le panneau : défiler et revenir, ou boucler sans fin
track-info-next = Suivant : { $line }
track-info-opening = Ouverture de { $title }
track-info-open-source = Ouvrir { $source }
track-info-open-library-settings = Ouvrir les réglages de la bibliothèque
track-info-output-fallback = La sortie exclusive a été refusée par le périphérique, donc la lecture passe par le mixeur partagé. Le périphérique a répondu : { $reason }
track-info-output-exclusive = Exclusif { $rate } kHz { $format }
track-info-queue-finished = (file terminée)
expr-problem-stray = caractère inattendu
expr-problem-unknown = nom inconnu
expr-problem-arity = mauvais nombre d'arguments
expr-problem-unclosed = parenthèse non fermée
expr-problem-ended = l'expression se termine trop tôt
expr-problem-trailing = texte en trop
expr-problem-too-deep = imbrication trop profonde
expr-problem-too-long = trop long
track-info-output-resample-exclusive = Ce fichier est en { $source } kHz et la carte a pris { $device } kHz, donc chaque échantillon est converti en sortie. Le périphérique ne voulait pas tourner à la fréquence propre du fichier.
track-info-output-resample-mixer = Ce fichier est en { $source } kHz et le mixeur tourne à { $device } kHz, donc chaque échantillon est converti en sortie. Le mode exclusif donnerait plutôt à la carte la fréquence propre du fichier.
track-info-output-resample-exclusive-stream = Ce flux est en { $source } kHz et la carte a pris { $device } kHz, donc chaque échantillon est converti en sortie. Le périphérique ne voulait pas tourner à la fréquence propre du flux.
track-info-output-resample-mixer-stream = Ce flux est en { $source } kHz et le mixeur tourne à { $device } kHz, donc chaque échantillon est converti en sortie. Le mode exclusif donnerait plutôt à la carte la fréquence propre du flux.
track-info-overflow-loop = Boucler
track-info-overflow-scroll = Défiler
track-info-queued-count = { $count } en file
track-info-artist-scrobbles = Scrobbles de l'artiste : { $count }
track-info-track-scrobbles = Scrobbles du titre : { $count }
track-info-scrobble-style-text = Texte
track-info-scrobble-style-badge = Badge
track-info-scrobble-style-labelled = Badge étiqueté
track-info-badge-artist = Artiste
track-info-badge-track = Piste
track-info-row-size = Taille de la rangée { $number }
track-info-speed = Vitesse
    .description = À quelle vitesse la ligne défile
track-info-text-size = Taille du texte
track-info-preset-ticker = Bandeau
track-info-preset-stacked = Empilé
track-info-preset-technical = Technique
track-info-preset-rotating = Alterné

## Playback failures

player-stream-refused = Piste ignorée : { $reason }
player-stream-refused-by = Piste de { $source } ignorée : { $reason }
player-refusal-short = { $source } : { $reason }
player-source-off = { $source } n'est pas lancé
player-failed-skipped = Piste ignorée : { $track }
player-failed-run = { $count ->
    [one] Impossible d'ouvrir { $count } piste
   *[other] Impossible d'ouvrir { $count } pistes d'affilée
}
player-failed-run-last = Arrêt sur { $track }. { $reason }
player-failed-folder = { $folder } est inaccessible
player-failed-folder-stopped = Arrêt sur { $track } jusqu'au retour du dossier.
player-failed-retry = Réessayer
player-why-missing = Le fichier est introuvable.
player-why-unreachable = Son dossier est inaccessible.
player-why-denied = rox n'a pas le droit de le lire.
player-why-unsupported = rox ne sait pas lire ce format.
player-why-damaged = Le fichier est endommagé.
player-why-other = { $error }

## Seek panel
seek-ending = Fin
    .description = Décompter le temps restant ou montrer la durée totale
seek-ending-remaining = Restant
seek-ending-total = Totale
seek-playhead = Tête de lecture
    .description = Couvrir toute la hauteur de la barre, coller à la ligne ou la masquer
seek-playhead-full = Pleine
seek-playhead-line = Ligne
seek-playhead-max-height = Hauteur max de la tête de lecture
    .description = Plafonner la tête pleine, centrée sur la ligne ; 0 remplit le panneau
seek-playhead-off = Masquée
seek-playhead-width = Largeur de la tête de lecture
    .description = La largeur du marqueur de position mobile
seek-precise = Horloges précises
    .description = Affiche les millisecondes sur les horloges, pour caler des paroles à la main
seek-rounding = Arrondi
    .description = Le rayon des coins de la ligne, jusqu'à une pilule à la moitié de l'épaisseur
seek-scrobble-marker = Marque de scrobble
    .description = Une ligne fine là où la piste compte comme scrobblée sur Last.fm
seek-bookmarks = Signets
    .description = Les signets de la piste en cours en chevrons sous la ligne : clic pour y sauter, clic droit pour modifier
seek-dash-length = Longueur des tirets
    .description = La longueur d'un tiret de l'amorce, avec un espace de la même taille après lui
seek-lead-in = Amorce du tampon
    .description = Comment est dessinée la partie du tampon de la station qui n'est pas encore remplie, la portion à gauche de la bande
seek-lead-in-dashed = Tirets
seek-lead-in-faint = Pâle
seek-lead-in-hidden = Masquée
seek-lead-in-sweep = Balayage de l'amorce
    .description = Un dégradé qui parcourt la partie qui n'est pas encore remplie, comme sur une barre de chargement
seek-section-live = En direct
seek-thickness = Épaisseur
    .description = La hauteur de la ligne de piste
seek-preset-hairline = Trait fin
seek-preset-stacked = Empilé
seek-preset-pill = Pilule

## Volume panel
volume-hover-slider = Curseur au survol
    .description = Sortir le curseur de la rangée et l'ouvrir à la verticale sous le haut-parleur tant que le pointeur survole le haut-parleur ou le pourcentage. Remettre le curseur dans la rangée désactive cette option
volume-pieces = Éléments
    .description = Fais glisser le long de la barre pour réordonner ; fais glisser entre les rangées, ou utilise le x et le plus d'une pastille, pour masquer et afficher. Avec le pourcentage masqué, l'infobulle du haut-parleur ou le curseur au survol l'affiche. Afficher le curseur désactive « Curseur au survol »
volume-readout = Relevé
    .description = Montrer le niveau en pourcentage ou en décibels de gain appliqué
volume-readout-decibels = Décibels
volume-readout-percent = Pourcentage
volume-stretch = Étirer
    .description = Laisser le curseur remplir le panneau au lieu de plafonner sa largeur
volume-tip-mute = Couper le son
volume-tip-mute-level = Couper le son, { $level }
volume-tip-unmute = Réactiver le son
volume-tip-unmute-level = Réactiver le son, { $level }
volume-preset-fader = Fader
volume-preset-icon-only = Icône seule
volume-preset-hover = Curseur au survol

## Shared panel content
content-filter = Filtre
content-no-track = Aucune piste
content-total-genres = Genres
content-total-time = Durée totale

## Shared panel chrome
panel-columns-description = Quelles colonnes de piste s'affichent
panel-headings = En-têtes
panel-jump-to-playing = Aller à la lecture en cours
panel-menu-display = Affichage
panel-title-artists = Artistes
panel-title-genres = Genres
panel-title-oscilloscope = Oscilloscope
panel-title-playback = Lecture
panel-title-seek = Progression
panel-title-shader = Shader
panel-title-spectrogram = Spectrogramme
panel-title-spectrum = Spectre
panel-title-theme-toggle = Bascule de thème
panel-title-track-info = Infos de piste
panel-title-volume = Volume
panel-title-vu = Vumètre
panel-title-waveform = Forme d'onde

## Everything else
choice-both = Les deux
choice-dim = Estomper
choice-hide = Masquer
composite-add-panel = Ajouter un panneau
composite-host-settings = Réglages de { $host }
composite-move-left = Déplacer à gauche
composite-move-right = Déplacer à droite
composite-remove = Retirer
composite-replace = Remplacer
composite-replace-title = Remplacer « { $panel } » ?
composite-replace-body = { $count ->
    [one] Le panneau qu'il contient est retiré avec lui.
   *[other] Les { $count } panneaux qu'il contient sont retirés avec lui.
}
composite-remove-from = Retirer de { $host }
composite-slot-main = Panneau principal : { $panel }
composite-nesting-limit = Les agencements s'imbriquent sur { $limit } niveaux au plus
composite-kept = { $panel } est imbriqué au-delà de { $limit } agencements, il n'est donc pas affiché. Il reste enregistré tel quel.
group-panel-add-slot = Ajouter un emplacement
group-panel-move-down = Déplacer vers le bas
group-panel-move-up = Déplacer vers le haut
group-panel-remove-slot = Retirer l'emplacement
group-panel-split = Division
    .description = Comment le groupe partage la place entre ses panneaux
group-panel-side-by-side = Côte à côte
group-panel-stacked = Empilés
group-panel-show-titles = Afficher les titres
    .description = Affiche le nom de chaque panneau renommé en titre au-dessus de lui
group-panel-title-action = Ce que fait un clic sur ce titre
group-panel-titles-note = Seuls les panneaux qui ont leur propre nom figurent ici. Pour en ajouter un, ouvrez ses réglages et remplissez Nom sous Apparence.
group-panel-split-side-by-side = Diviser côte à côte
group-panel-split-stacked = Diviser en pile
group-panel-swap-panels = Échanger les panneaux
group-panel-title = Groupe
navigation-active-mark = Marque active
    .description = Comment la vue affichée se distingue : une pastille pleine, une barre sur son bord ou seulement du texte en gras
navigation-add = Ajouter une vue
navigation-add-command = Ajouter une commande
navigation-add-divider = Ajouter un séparateur
navigation-add-end-slot = Ajouter un emplacement final
navigation-add-heading = Ajouter un titre
navigation-add-pins = Ajouter Épinglés
navigation-add-playlists = Ajouter Listes de lecture
navigation-back = Précédent
navigation-block-pins = Épinglés
navigation-block-playlists = Listes de lecture
navigation-case = Casse
    .description = Afficher les noms des entrées tels qu'écrits ou en majuscules
navigation-case-as-written = Telle qu'écrite
navigation-case-upper = Majuscules
navigation-col-icon = Icône
navigation-col-name = Nom
navigation-col-shows = Affiche
navigation-col-shows-tip = Le nombre à côté d'une vue, ou la liste sous un titre
navigation-col-strip = Dans la bande
navigation-command = Commande
navigation-count-albums = Albums
navigation-count-artists = Artistes
navigation-count-genres = Genres
navigation-count-none = Aucun
navigation-count-playlists = Listes de lecture
navigation-count-tracks = Pistes
navigation-counts = Nombres
    .description = Afficher à côté de chaque vue sur le rail le nombre qu'elle indique
navigation-divider = Séparateur
navigation-edge = Bord de la bande
    .description = Le bord où se place la bande des vues. Un côté dessine un rail, le haut ou le bas une rangée d'onglets, et Aucun laisse les vues aux commandes
navigation-edge-none = Aucun
navigation-end-size = Taille de l'emplacement final
    .description = Jusqu'où l'emplacement final s'étend le long de la bande ; 0 l'ajuste à son panneau
navigation-entry-count = Nombre
navigation-entry-hide = Masquer de la bande
navigation-entry-icon = Changer l'icône
navigation-entry-move-down = Descendre
navigation-entry-move-up = Monter
navigation-entry-remove = Retirer
navigation-entry-rename = Renommer
navigation-fold = Replier en icônes
navigation-fold-below = Replier sous
    .description = Sous cette largeur le rail s'affiche en icônes sans changer Replié ; 0 ne le replie jamais
navigation-fold-button = Bouton de repli
    .description = Afficher le bouton en haut du rail qui le replie en icônes
navigation-folded = Replié
    .description = Afficher le rail en icônes seulement, chaque nom dans une infobulle
navigation-forward = Suivant
navigation-heading = Titre
navigation-heading-plus = Un + à côté crée une playlist
navigation-icon-own = Icône de { $plugin }
navigation-kind-command = Commande : { $command }
navigation-mark-bar = Barre
navigation-mark-pill = Pastille
navigation-mark-text = Gras
navigation-more = Autres vues
navigation-pin = Épingler à la navigation
navigation-pin-album = Album
navigation-pin-artist = Artiste
navigation-pin-missing = Absent de la bibliothèque
navigation-pin-missing-playlist = Playlist introuvable
navigation-pin-playlist = Playlist
navigation-pins-empty = Fais un clic droit sur un album, un artiste ou une playlist pour l'épingler.
navigation-rail-width = Largeur du rail
    .description = La largeur du rail quand il n'est pas replié
navigation-section-views = Vues
navigation-show-on-strip = Afficher dans la bande
navigation-show-view = Afficher la vue
navigation-slot-end = Emplacement final : { $panel }
navigation-step-buttons = Précédent et suivant
    .description = Afficher les boutons qui reviennent en arrière et en avant dans les vues affichées
navigation-title = Navigation
navigation-unfold = Afficher les noms
navigation-unpin = Désépingler
navigation-views-intro = Chaque ligne est une entrée de la bande, dans son ordre. Fais un clic droit sur la bande pour ajouter, déplacer ou retirer des entrées.
overlay-dim = Assombrir
    .description = À quel point le panneau principal s'assombrit sous la surcouche révélée
overlay-title = Surcouche
overlay-toggle = Basculer la surcouche
overlay-slot-overlay = Panneau de la surcouche : { $panel }
shader-confirm-hint-after = bascule le shader depuis n'importe où.
shader-confirm-hint-before = Un shader peut rendre les fenêtres difficiles à utiliser. Reviens en arrière ou ferme cette fenêtre pour retrouver l'état d'avant.
shader-confirm-keep = Garder
shader-confirm-question = Garder ce shader d'écran ?
shader-confirm-revert = Revenir en arrière
shader-confirm-window-title = rox - Shader de surcouche
slide-add = Ajouter une diapositive
slide-next = Diapositive suivante
slide-previous = Diapositive précédente
slide-title = Diapositive
theme-toggle-to-dark = Passer au thème sombre
theme-toggle-to-light = Passer au thème clair
transport-favourite-add = Ajouter aux favoris
transport-favourite-half-here = Favori ici, mais pas sur le service du plugin. Cliquez pour l'y ajouter
transport-favourite-half-there = Favori sur le service du plugin, mais pas ici. Cliquez pour l'ajouter ici
transport-favourite-nothing = Rien à mettre en favori
transport-favourite-remove = Retirer des favoris
transport-live = EN DIRECT
transport-live-opening = Connexion à la station
transport-opening-track = Ouverture du morceau
transport-waiting-disk = En attente du disque
transport-live-reconnecting = Le flux a été coupé ; reconnexion
transport-live-dropped = Le flux a disparu
transport-live-jump = Revenir au direct
transport-pieces = Éléments
    .description = Fais glisser le long d'une rangée pour réordonner et entre les rangées pour déplacer ; le x et le plus d'une pastille masquent et affichent

## Stragglers picked up in the final sweep

duplicates-scanning = Analyse en cours
duplicates-section = Doublons
about-copyright = Copyright © 2026
signal-name-placeholder = Nom du signal
signal-add = Ajouter un signal
panel-approve = Approuver
panel-turn-off = Désactiver
shader-from-file = Depuis un fichier...
arrange-add-row = Ajouter une ligne
smart-playlist-name-placeholder = Nom de la playlist
smart-playlist-name-to-save = Nomme la playlist pour l'enregistrer
panel-new-playlist = Nouvelle playlist...
panel-edit-tags = Modifier les tags...
panel-edit-cover = Modifier la pochette...
panel-rename-files = Renommer les fichiers...
panel-convert = Convertir...
panel-catalog-drag-anchor = Poignée de déplacement
panel-catalog-spacer = Espaceur

## Duration and worker phrasing

pace-under-a-minute = moins d'une minute
pace-minutes = { $count ->
    [one] environ une minute
   *[other] environ { $count } minutes
}
pace-hours = { $count ->
    [one] environ une heure
   *[other] environ { $count } heures
}
pace-half-hours = { $value ->
    [one] environ { $value } heure
   *[other] environ { $value } heures
}
pace-days = { $count ->
    [one] environ un jour
   *[other] environ { $count } jours
}
pace-workers = { $count ->
    [one] { $count } processus
   *[other] { $count } processus
}
tasks-rest-takes = , le reste prend { $estimate }
tasks-measuring-takes = , les mesurer prend { $estimate }
tasks-working-out-takes = , les calculer prend { $estimate }
tasks-time-left = , il reste { $left }
tasks-failed-suffix = ({ $count } en échec)
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } sans tempo net)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names

panel-title-art-view = Vue pochette
panel-title-artist-grid = Grille d'artistes
panel-title-genre-grid = Grille de genres
panel-title-biography = Biographie
panel-title-cover-art = Pochette
panel-title-drag-anchor = Poignée de déplacement
panel-title-drawer = Tiroir
panel-title-eq-widget = Widget EQ
panel-title-filter = Filtre
panel-title-folder-tree = Arborescence
panel-title-group = Groupe
panel-title-history = Historique
panel-title-lyrics = Paroles
panel-title-menu = Menu
panel-title-metadata = Métadonnées
panel-title-output = Sortie
panel-title-overlay = Surcouche
panel-title-playlists = Playlists
panel-title-popover = Bulle
panel-title-queue = File d'attente
panel-title-queue-widget = Widget de file
panel-title-canvas = Canevas
panel-title-search = Requête
panel-title-slide = Diapositive
panel-title-spacer = Espaceur
panel-title-stats-widget = Widget Stats
panel-title-vu-meter = Vumètre
panel-title-window-controls = Contrôles de fenêtre

## Relative time and the output headline

ago-just-now = à l'instant
ago-minutes = il y a { $count } min
ago-hours = il y a { $count } h
ago-days = il y a { $count } j
ago-weeks = il y a { $count } sem.
ago-years = { $count ->
    [one] il y a { $count } an
   *[other] il y a { $count } ans
}

span-seconds = { $count ->
    [one] { $count } seconde
   *[other] { $count } secondes
}
span-minutes = { $count ->
    [one] { $count } minute
   *[other] { $count } minutes
}
span-hours = { $count ->
    [one] { $count } heure
   *[other] { $count } heures
}
span-days = { $count ->
    [one] { $count } jour
   *[other] { $count } jours
}
span-weeks = { $count ->
    [one] { $count } semaine
   *[other] { $count } semaines
}
span-months = { $count ->
    [one] { $count } mois
   *[other] { $count } mois
}
span-years = { $count ->
    [one] { $count } an
   *[other] { $count } ans
}
span-pair = { $first }, { $second }
unit-percent = { $value } %
unit-hz = Hz
unit-khz = kHz

settings-audio-output-headline = { $mode }{ $note } sur { $device }, { $rate } Hz, { $channels } can., { $format }
settings-audio-output-experimental =  (expérimental)

## ML model catalog

settings-mlmodels-description = { $summary }. { $dim } valeurs par piste. { $licence }
settings-mlmodels-on-disk = , { $size } sur le disque
settings-mlmodels-to-download = , { $size } à télécharger
model-summary-dsp-timbre-1 = Intégré, sans téléchargement. Un résumé de l'énergie par bande, de la forme spectrale et du taux d'attaques de chaque piste. Grossier à côté d'un réseau entraîné, mais il n'a besoin de rien et tourne partout
model-summary-panns-cnn10 = Un réseau convolutif entraîné sur AudioSet pour reconnaître ce qu'est un son. Sa description d'une piste en 512 valeurs est bien plus riche que l'esquisse intégrée, au prix d'un téléchargement de 24 Mo et d'une analyse plus lente
dictionary-summary-lindera-ipadic = Le dictionnaire japonais derrière les lectures des kanji. Sans lui, les kana et le hangul se romanisent toujours et le chinois se lit toujours en pinyin, mais un titre en kanji est passé

## Shipped workspaces

workspace-shipped-default = (Par défaut)
workspace-shipped-default-blurb = À quoi rox ressemble à la sortie de la boîte : des surfaces translucides sur le bureau, aucune décoration de fenêtre, teinte de pochette désactivée. Le point de départ dont tous les autres habillages s'écartent.
workspace-shipped-catrox-blurb = Le skin foobar2000 qui a tout lancé, reconstruit : un rendu circulaire de la pochette en CD, les champs de métadonnées le long de la gauche, et des pistes groupées par album avec des pastilles de note.
workspace-shipped-critters-blurb = Toute l'application en impression 1 bit : un tramage ordonné sur chaque surface, des tons qui s'écrasent avec les infrabasses, et un mur de bruit qui se tord avec le morceau. D'après Critters for Sale.
workspace-shipped-diffuse-blurb = Juste l'album en cours : la pochette et la carte de lecture en un seul groupe qui remplit la fenêtre, des surfaces transparentes sur le fond, sans couture. La bibliothèque, la file et les paroles attendent dans un tiroir sur le bord droit et glissent par-dessus la musique quand on survole la poignée. Monochrome, donc la couleur vient des pochettes.
workspace-shipped-evergreen-blurb = Une barre de vues à gauche, la piste en cours en bas et une colonne à droite pour la pochette, les paroles ou la file d'attente. Vert profond, et chaque pochette teinte les surfaces et l'accent de sa couleur.
workspace-shipped-foobar-blurb = La disposition avec laquelle ce projet tout entier discute. Panneaux opaques, colonnes de filtre par artiste et par album, une table de pistes dense, et la barre de menus exactement là où elle a toujours été.
workspace-shipped-llama-winamp-blurb = Winamp tel qu'il était : un lecteur aux bords biseautés, avec une bande d'égaliseur et une playlist ancrées dessous, dans un habillage en pixels dessiné à la main. PL range la playlist, une fenêtre large l'ancre à côté, et la disposition mini tient sur une seule ligne.
workspace-shipped-metro-blurb = Panneaux plats et lignes confortables en Segoe UI, avec la teinte de pochette activée pour que toute la palette suive la pochette en cours.
workspace-shipped-phosphor-blurb = Tout en chasse fixe. Consolas, vert sur noir, pas de pochette dans la recherche : un terminal qui joue de la musique.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Préréglages
milkdrop-built-in = rox - intégrés
milkdrop-tuning = Réglages
milkdrop-roots = Dossiers de préréglages
milkdrop-roots-col-folder = Dossier
milkdrop-add-root = Ajouter un dossier
milkdrop-remove-root-tip = L'enlève de cette liste et laisse ses fichiers sur le disque.
milkdrop-roots-note = Tous les panneaux Milkdrop et le fond lisent les préréglages dans ces dossiers.
milkdrop-root-builtin = Dossier de rox
milkdrop-root-missing = Dossier introuvable
milkdrop-open-root = Ouvrir
milkdrop-manage-folders = Gérer les dossiers...
milkdrop-filter-presets = Filtrer les préréglages
milkdrop-preset-count = { $count } préréglages sur { $total }
milkdrop-locked = Verrouiller le préréglage
    .description = Rester sur celui-ci : pas de changement minuté, pas de coupe sur un temps
milkdrop-duration = Durée d'un préréglage
    .description = Combien de temps un préréglage tient avant le suivant
milkdrop-beat-sensitivity = Sensibilité au rythme
    .description = À quel point projectM compte quelque chose comme un temps. Un mixage discret en demande plus qu'un mixage fort
milkdrop-hard-cuts = Coupes franches
    .description = Laisser un temps assez fort couper directement vers le préréglage suivant
milkdrop-fps = Images par seconde maximales
    .description = Ce que vise le thread de rendu. 30 divise par deux le coût de relecture de chaque image
milkdrop-scale = Échelle de rendu
    .description = Rendre en dessous de la taille du panneau puis agrandir. Coûte en netteté, économise autant sur la relecture
milkdrop-tint = Couleur de l'album
    .description = Tourne les teintes du visuel vers la pochette du morceau en cours. Zéro laisse les couleurs du préréglage telles quelles
milkdrop-fade-duration = Durée du fondu
milkdrop-idle = Au repos
    .description = Ce que fait le visuel quand la lecture est en pause ou arrêtée. Figer garde une image fixe à l'écran, même avant la première lecture. Fondu la fait disparaître vers le fond du panneau et la ramène à la lecture
milkdrop-idle-hold = Figer
milkdrop-idle-fade = Fondu
milkdrop-run-focused = Continuer avec le focus
    .description = Le visuel continue tant que le panneau a le focus, qu'il y ait lecture ou non. Désactivé, une image figée reste figée même avec le panneau actif
milkdrop-show-name = Afficher le nom du préréglage
    .description = Afficher le nom du préréglage dans le coin pendant quelques secondes quand il change
milkdrop-next = Préréglage suivant
milkdrop-previous = Préréglage précédent
milkdrop-random = Préréglage au hasard
milkdrop-open-folder = Ouvrir le dossier des préréglages
milkdrop-rescan = Réanalyser
milkdrop-rotation = Rotation
    .description = Les presets que Suivant, Précédent et le changement minuté parcourent
milkdrop-rotation-all = Tous les presets
milkdrop-empty = Aucun preset trouvé.
    .description = Dépose un pack dans le dossier ci-dessous, puis clique sur Réanalyser. Voici les trois qui valent le coup, tous chez projectM-visualizer sur GitHub.
milkdrop-packs-hint = Dépose les packs de préréglages ici. Les trois qui valent le coup sont presets-cream-of-the-crop, presets-milkdrop-original et presets-milkdrop-texture-pack, tous sur GitHub sous projectM-visualizer.
milkdrop-get-more = Obtenir plus de préréglages
milkdrop-get-more-unpack = Décompresse-en un dans le dossier des préréglages
milkdrop-get-more-where = Packs sur GitHub
milkdrop-packs-title = Des préréglages pour le dossier de rox
milkdrop-no-gl = Milkdrop n'a pas pu démarrer.
milkdrop-still-starting = Milkdrop démarre encore.
milkdrop-still-starting-detail = En attente d'un contexte OpenGL du pilote graphique.
milkdrop-no-frames = Milkdrop tourne, mais aucune image n'est arrivée.
milkdrop-no-frames-detail = Rendu sur { $renderer }, { $version }. La console a les détails.
milkdrop-favorite = Preset favori
milkdrop-favorite-short = Favori
milkdrop-favorited = En favoris
milkdrop-favorites-only = Favoris seulement
milkdrop-rotation-favorites = Favoris ({ $count })
milkdrop-no-favorites = Rien n'est encore étoilé, donc ceci mélange toute la bibliothèque. Étoilez un preset depuis la liste, le menu du panneau ou la ligne À l'écran.
milkdrop-reveal = Afficher le preset dans le dossier
milkdrop-reveal-short = Afficher
milkdrop-current = À l'écran
milkdrop-no-preset = Rien de chargé pour l'instant
milkdrop-color = Couleurs
    .description = Preset garde les couleurs du fichier. Palette les repeint avec l'accent et la surbrillance du thème, et avec les couleurs de la pochette sous le thème par morceau. Pochette les repeint avec les couleurs de la pochette en cours, thème par morceau ou non. Les deux laissent la couleur de l'album de côté
milkdrop-color-preset = Preset
milkdrop-color-palette = Palette
milkdrop-color-cover = Pochette
milkdrop-ground = Fond
    .description = Thème pose le visuel sur le fond du thème et l'imprime comme de l'encre sur le thème clair. Sombre garde le fond sombre du préréglage, quel que soit le thème
milkdrop-ground-theme = Thème
milkdrop-ground-dark = Sombre
milkdrop-name-always = Garder le nom à l'écran
    .description = Garder le nom affiché en permanence plutôt que quelques secondes
milkdrop-flip-horizontal = Retourner horizontalement
    .description = Reflète le visuel de gauche à droite
milkdrop-flip-vertical = Retourner verticalement
    .description = Reflète le visuel de haut en bas
milkdrop-choose = Choisir un preset
milkdrop-picker-title = Choisir un preset
milkdrop-picker-backdrop = Arrière-plan
milkdrop-picker-host = Choix pour { $host }
milkdrop-view-tree = Arborescence
milkdrop-view-grid = Grille
milkdrop-nested = Imbriqué
milkdrop-locate-current = Aller à l'actif
milkdrop-load-preset = Charger le preset
milkdrop-unfavorite = Retirer des favoris
milkdrop-reveal-folder = Afficher le dossier
milkdrop-show-controls = Afficher les commandes
    .description = Précédent, Suivant, Aléatoire et l'étoile de favori par-dessus la visualisation tant que le pointeur est sur le panneau
milkdrop-show-frame-rate = Afficher les images par seconde
    .description = Images par seconde dans le coin du panneau, à côté du rythme visé et de celui qu'atteint le thread de rendu
milkdrop-frame-rate-detail = rendues { $made } sur { $target } i/s
milkdrop-preset-ambient = Ambiance
milkdrop-preset-party = Fête
milkdrop-preset-browse = Parcourir
milkdrop-preset-low-power = Économie
milkdrop-skipped = { $count ->
    [one] { $count } fichier de tes dossiers de préréglages n'est pas un preset que rox peut lire : { $kinds }
   *[other] { $count } fichiers de tes dossiers de préréglages ne sont pas des presets que rox peut lire : { $kinds }
}
milkdrop-skipped-archive = Décompresse une archive dans le dossier pour lister les presets qu'elle contient.
milkdrop-empty-picker = rox lit les presets Milkdrop, qui sont des fichiers .milk. Mets-les dans le dossier des préréglages, en vrac ou dans leurs propres dossiers, ou ajoute un dossier où tu les ranges déjà. Ils sont listés quand tu reviens sur cette fenêtre.
milkdrop-scanning = Recherche de presets
milkdrop-preset-failed = { $name } ne s'est pas chargé
milkdrop-preset-missing = Le fichier n'est plus dans son dossier.
milkdrop-empty-panel = Pas encore de presets. Clique pour en ajouter.
milkdrop-note-warp = Son shader de warp n'a pas compilé, il tourne donc sans.
milkdrop-note-composite = Son shader composite n'a pas compilé, il tourne donc avec un shader basique.
milkdrop-note-texture = { $count ->
    [one] Il utilise une texture nommée { $names } qui n'est pas dans ton dossier de textures.
   *[other] Il utilise des textures nommées { $names } qui ne sont pas dans ton dossier de textures.
}
milkdrop-note-texture-where = rox cherche dans { $folder } et dans tout dossier nommé textures à l'intérieur de tes dossiers de préréglages un fichier .jpg, .png, .bmp, .tga ou .dds portant ce nom.
milkdrop-open-textures = Ouvrir le dossier des textures

## Source tree

panel-catalog-source-tree = Arborescence des sources
panel-title-source-tree = Arborescence des sources
source-tree-source = Source
    .description = La source de plugin que liste l'arborescence. Choisir un nœud affiche sa page dans un panneau Sources externes de la même source.
source-tree-node-failed = Impossible de l'ouvrir
source-tree-reload = Recharger
source-tree-title = Arborescence de { $source }
source-tree-cut = L'arborescence s'arrête à { $count } nœuds, la suite n'est pas listée

## Source browser

panel-catalog-source-browser = Sources externes
panel-title-source-browser = Sources externes
source-browser-title = Sources externes
source-browser-search = Rechercher
source-browser-home = Accueil
source-browser-show-home = Afficher la page d'accueil
    .description = Affiche la page d'accueil de la source sous ses collections et ses autres lieux, sans clic de plus. Désactivé, elle reste une entrée de la liste.
source-browser-show-notice = Afficher l'avis de la source
    .description = La ligne qu'un plugin place au-dessus de ses pages pour en dire quelque chose. Désactivé, elle est masquée. Un avis qui demande un réglage, ou seul sur une page vide, s'affiche quand même.
source-browser-hide-notice = Masquer
source-browser-results = Résultats pour { $query }
source-browser-empty = Rien ici
source-browser-pick = Choisir une source
source-browser-no-sources = Aucune source de plugin n'est en cours d'exécution.
source-browser-failed = { $source } n'a pas répondu
source-browser-plugins-off = Les plugins sont désactivés
source-browser-switched-off = { $source } est désactivé
source-browser-changed = { $source } a changé sur le disque. Réactivez-le pour approuver le changement
source-browser-missing = { $source } n'est plus dans le dossier des plugins
source-browser-cant-load = { $source } ne se charge pas. La page Plugins indique pourquoi
source-browser-stopped = { $source } s'est arrêté après des plantages répétés. Désactivez-le puis réactivez-le
source-browser-open-plugins = Ouvrir Plugins
source-browser-open-link = Ouvrir le lien
source-browser-jump-to-playing = Aller à la piste en cours
source-browser-go-to = Aller à
source-browser-go-to-album = Album
source-browser-go-to-artist = Artiste
source-browser-similar-failed = Impossible de lire quelque chose de semblable à { $title }
source-browser-now-playing = En cours de lecture
source-browser-up-next = À suivre
source-browser-sorted-first = Les { $count } premières lignes triées
source-browser-node-empty = Il ne contient aucune piste
source-browser-pick-failed = Impossible de préparer ces pistes pour la lecture
source-browser-add-to-library = Ajouter à la bibliothèque
source-browser-remove-from-library = Retirer de la bibliothèque
panel-stop-keeping = Ne plus garder { $title }
panel-stop-keeping-failed = Impossible de ne plus garder { $title }
source-browser-save-failed = Impossible d'ajouter ces pistes à la bibliothèque
source-browser-unsave-failed = Impossible de retirer ces pistes de la bibliothèque
source-browser-sync-failed = Impossible de synchroniser { $title }
source-browser-sync = Garder dans la bibliothèque. Ses pistes rejoignent ta bibliothèque et suivent ses changements
source-browser-synced = Gardé dans la bibliothèque. Clique pour ne plus le garder
source-browser-library = Bibliothèque
source-browser-library-kept = Collections conservées
source-browser-library-added = Ajoutés un par un
source-browser-library-empty = Rien de { $source } n'est encore dans la bibliothèque. Conservez une collection ou ajoutez des titres pour les voir ici
source-browser-track-save = Ajouter à la bibliothèque
source-browser-track-saved = Dans la bibliothèque. Cliquez pour le retirer
source-browser-track-kept = Dans la bibliothèque avec une collection conservée
source-browser-members = { $count ->
    [one] { $count } piste
   *[other] { $count } pistes
}
source-browser-play = Lire
source-browser-play-count = Lire { $count } pistes
lastfm-import-blocked-running = Une importation est déjà en cours
lastfm-import-blocked-no-key = Cette version n'a pas de clé d'API pour interroger le service
lastfm-no-key = Last.fm a besoin d'une clé d'API et cette version n'en a pas. Ajoute la tienne dans les Réglages, sous Intégrations.
lastfm-import-blocked-no-account = Connecte d'abord un compte Last.fm

## Canvas

canvas-panel-title = Canevas
canvas-tree-grid = Grille, { $name }
canvas-image-missing = Image manquante : { $asset }
canvas-inspector-title = Canevas
canvas-inspector-toggle = Afficher ou masquer l'inspecteur
canvas-inspector-items = Éléments
canvas-menu-section-items = Éléments du canevas
canvas-menu-image = Image
canvas-menu-text = Texte
canvas-menu-shader = Shader
canvas-menu-target = Cible de rendu
canvas-menu-empty-grid = Grille vide
canvas-menu-group = Groupe
canvas-menu-objects = Objets
canvas-menu-add = Ajouter
canvas-menu-show-inspector = Afficher l'inspecteur
canvas-menu-select-all = Tout sélectionner
canvas-menu-items-selected = { $count ->
    [one] { $count } élément
   *[other] { $count } éléments
}
canvas-menu-panel = Panneau { $panel }
canvas-menu-change-panel = Changer de panneau
canvas-menu-choose-panel = Choisir un panneau
canvas-menu-add-tab = Ajouter un onglet
canvas-menu-change-image = Changer l'image
canvas-menu-edit-text = Modifier le texte
canvas-menu-renderer = Moteur de rendu
canvas-menu-rename = Renommer
canvas-menu-hide = Masquer
canvas-menu-show = Afficher
canvas-menu-lock = Verrouiller
canvas-menu-unlock = Déverrouiller
canvas-menu-arrange = Disposer
canvas-menu-export-object = Exporter l'objet...
canvas-menu-canvas-panel = Panneau du canevas
canvas-menu-edit-canvas = Modifier le canevas
canvas-new-grid = Grille
canvas-new-group = Groupe
canvas-new-shader = Shader
canvas-new-text = Texte
canvas-inspector-add = Ajouter au canevas
canvas-inspector-panel = Panneau du canevas
canvas-grid-panels = Panneaux
canvas-grid-panels-menu = Menu du panneau
canvas-grid-empty = Pas encore de panneau
canvas-add-file = Ajouter un fichier...
canvas-add-image-failed = Impossible d'ajouter l'image
canvas-add-image-not-image = Ce fichier n'est pas une image que rox sait afficher.
canvas-stage = Plateau
canvas-stage-size = Taille
canvas-stage-fit = Ajustement
canvas-fit-anchor = Ancré
canvas-fit-contain = Contenir
canvas-fit-cover = Couvrir
canvas-camera = Caméra
canvas-camera-fov = Champ de vision
canvas-camera-parallax = Parallaxe
canvas-signals = Signaux
canvas-idle = Quand la musique s'arrête
    .description = En pause, arrêtée ou en fin de file d'attente. Repos remet chaque élément à ses propres réglages. Figer laisse chacun là où la musique l'a laissé.
canvas-idle-rest = Repos
canvas-idle-hold = Figer
canvas-item-anchor = Ancre
    .description = Le point de l'élément qui reste en place quand le plateau change de taille. Fais glisser son repère ou une poignée avec Ctrl pour déplacer l'ancre. L'élément reste où il est.
canvas-item-width = Largeur
canvas-item-height = Hauteur
canvas-length-units = Unités
canvas-length-percent = Pourcentage
canvas-item-rotation-x = Rotation X
canvas-item-rotation-y = Rotation Y
canvas-item-rotation-z = Rotation Z
canvas-item-scale = Échelle
canvas-item-pivot = Pivot
    .description = Le point autour duquel l'élément tourne et change d'échelle. Fais glisser son anneau pour le déplacer. L'élément reste où il est. Avec Maj, il s'aimante à un coin, un bord ou au centre.
canvas-item-pivot-x = Pivot X
canvas-item-pivot-y = Pivot Y
canvas-item-pivot-centre = Centre
canvas-item-opacity = Opacité
canvas-item-flat-note = Les panneaux en direct ne peuvent pas tourner ni changer d'échelle, car rox les dessine comme une interface normale. Taille les redimensionne.
canvas-bring-forward = Avancer
canvas-send-back = Reculer
canvas-order = Ordre
canvas-bring-to-front = Mettre au premier plan
canvas-send-to-back = Mettre à l'arrière-plan
canvas-align-to-stage = Aligner sur le plateau
canvas-align-to-group = Aligner sur le groupe
canvas-align-left = Aligner à gauche
canvas-align-center-x = Centrer horizontalement
canvas-align-right = Aligner à droite
canvas-align-top = Aligner en haut
canvas-align-center-y = Centrer verticalement
canvas-align-bottom = Aligner en bas
canvas-align-fill = Couvrir
canvas-align-fit = Contenir
canvas-align-turned = Un élément tourné s'aligne sur son cadre avant la rotation.
canvas-group = Grouper
canvas-ungroup = Dégrouper
canvas-delete = Supprimer
canvas-image-asset = Image
canvas-image-fit = Ajustement
canvas-image-fit-contain = Contenir
canvas-image-fit-cover = Couvrir
canvas-image-fit-stretch = Étirer
canvas-image-pixelated = Pixelisé
    .description = Garde des bords de pixels nets quand l'image est dessinée à une autre taille, pour le pixel art. Désactivé, elle est lissée.
canvas-image-slice = Neuf parties
    .description = Marges en pixels de l'image elle-même. Les coins gardent leur taille, les bords s'étirent le long de leur côté et le centre dans les deux sens. Une image découpée remplit son cadre.
canvas-image-slice-left = Gauche
canvas-image-slice-top = Haut
canvas-image-slice-right = Droite
canvas-image-slice-bottom = Bas
canvas-length-limits = Limites
    .description = En unités, le moins et le plus que ce côté peut mesurer. Vide signifie sans limite.
canvas-length-min = Minimum
canvas-length-max = Maximum
canvas-length-no-limit = Aucune
canvas-key-undo = Annuler
    .description = Revenir sur la dernière modification du canevas, de la file d'attente ou des playlists qui ont le focus
canvas-key-redo = Rétablir
    .description = Remettre la modification qui vient d'être annulée
canvas-key-delete = Supprimer l'élément du canevas
    .description = Retirer l'élément sélectionné avec tout ce qu'il contient
canvas-key-group = Grouper l'élément du canevas
    .description = Placer l'élément sélectionné dans un nouveau groupe
canvas-key-ungroup = Dégrouper les éléments du canevas
    .description = Sortir les éléments d'un groupe et retirer le groupe
canvas-key-nudge-left = Décaler l'élément à gauche
    .description = Déplacer l'élément sélectionné d'une unité vers la gauche
canvas-key-nudge-right = Décaler l'élément à droite
    .description = Déplacer l'élément sélectionné d'une unité vers la droite
canvas-key-nudge-up = Décaler l'élément vers le haut
    .description = Déplacer l'élément sélectionné d'une unité vers le haut
canvas-key-nudge-down = Décaler l'élément vers le bas
    .description = Déplacer l'élément sélectionné d'une unité vers le bas
canvas-key-nudge-left-far = Décaler l'élément loin à gauche
    .description = Déplacer l'élément sélectionné de dix unités vers la gauche
canvas-key-nudge-right-far = Décaler l'élément loin à droite
    .description = Déplacer l'élément sélectionné de dix unités vers la droite
canvas-key-nudge-up-far = Décaler l'élément loin vers le haut
    .description = Déplacer l'élément sélectionné de dix unités vers le haut
canvas-key-nudge-down-far = Décaler l'élément loin vers le bas
    .description = Déplacer l'élément sélectionné de dix unités vers le bas
canvas-key-step-out = Sortir de la sélection
    .description = Sélectionner le groupe qui contient l'élément, puis plus rien. Pendant un glissement, l'annuler et remettre l'élément en place
canvas-shader-off = Shader désactivé
canvas-shader-empty = Aucun shader choisi
canvas-shader-flat-note = Ce shader lit l'écran, une image ou sa trame précédente, ou fait plus d'une passe, donc il reste à plat.
canvas-item-position-x = Position X
canvas-item-position-y = Position Y
canvas-item-position-z = Position Z
canvas-item-sway = Balancement
    .units = La distance dont un signal plein le déplace, en unités.
    .degrees = L'angle qu'un signal plein lui fait tourner, en degrés.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Où il se tient dans le silence, en part du balancement de l'élément sur cet axe, compté depuis la valeur du curseur lui-même
canvas-route-sway-loud = Jusqu'où il va à plein signal ; 100 % est le balancement entier, sous Silence il part dans l'autre sens
canvas-route-stacked = Chaque route compte ici. Les décalages s'additionnent et les parts d'un réglage se multiplient.
canvas-place-aspect = Garder la forme
    .description = Garde la boîte à ce rapport largeur sur hauteur, dimensionnée d'après la largeur et la hauteur ci-dessus et placée selon l'ancre
canvas-place-sizing = Taille de la forme
    .description = Contenir garde toute la boîte dans la largeur et la hauteur ci-dessus. Couvrir les remplit entièrement, et ce qui dépasse du groupe ou du plateau qui l'entoure est coupé.
canvas-place-sizing-fit = Contenir
canvas-place-sizing-fill = Couvrir
canvas-place-aspect-picture = Depuis l'image
canvas-place-link = Lier largeur et hauteur
    .description = Taper un côté redimensionne l'autre pour garder la forme de la boîte, et tirer une poignée la garde aussi. Maj inverse cela le temps d'un glissement. Alt redimensionne depuis le centre.
canvas-section-arrange = Disposition
canvas-section-position = Position
canvas-section-size = Taille
canvas-section-rotation = Rotation
canvas-section-look = Apparence
canvas-section-visibility = Visibilité
canvas-section-pointer = Pointeur
canvas-section-state = État
canvas-length-both = Les deux
canvas-stack = Empiler les éléments
    .description = Place les éléments du groupe les uns après les autres, chacun à sa propre taille. Leurs X et Y les décalent ensuite à partir de là.
canvas-stack-axis = Direction
canvas-stack-axis-y = Vers le bas
canvas-stack-axis-x = En travers
canvas-stack-gap = Écart
canvas-stack-justify = Placement
    .description = Où se place la suite d'éléments le long de la direction
canvas-stack-align = Alignement
    .description = Où se place chaque élément en travers de la direction
canvas-stack-start = Début
canvas-stack-center = Centre
canvas-stack-end = Fin
canvas-stack-overflow = Les éléments dépassent le groupe de { $units } unités. Rien ne rétrécit pour tenir.
canvas-stack-offset-note = Dans une pile, X et Y décalent cet élément depuis l'endroit où la pile le pose. L'ancre ne le place pas.
canvas-stack-align-off = { $tool } est désactivé : la pile du groupe place cet élément sur cet axe
canvas-stack-padding = Marge intérieure
    .description = Unités que les éléments gardent depuis les bords du groupe : gauche, haut, droite, bas
canvas-stack-between = Réparti
canvas-stack-reverse = Depuis la fin
    .description = Place les éléments depuis l'autre bout, le premier là-bas
canvas-stack-grow = Grandir
    .description = La part de cet élément dans la place qui reste à la pile le long de sa direction, 0 pour aucune. Il grandit à partir de sa propre taille, et ses limites et sa forme tiennent toujours.
canvas-stack-margin = Marge
    .description = Unités avant et après cet élément le long de la pile, ajoutées à l'écart
canvas-stack-align-self = Alignement
    .description = Où se place cet élément en travers de la pile
canvas-stack-align-self-stack = Comme la pile
canvas-stack-grow-held = Grandir fixe ce côté : la pile donne à l'élément sa part de la place qui reste
canvas-stack-hug = Ajuster aux éléments
    .description = Les côtés qui prennent leur taille des éléments : le long de la direction, la suite des éléments avec leurs écarts et leurs marges, et en travers, l'élément le plus large. La marge intérieure s'ajoute à chacun.
canvas-stack-hug-none = Non
canvas-stack-hug-along = Le long
canvas-stack-hug-across = En travers
canvas-stack-hug-held = Ajusté aux éléments : la taille du groupe de ce côté suit ce qu'il contient
canvas-stack-hug-fraction = Le groupe s'ajuste à ses éléments de ce côté, donc une fraction de sa taille compte pour zéro ici
canvas-item-on-click = Au clic
    .description = S'exécute quand on clique sur l'élément hors du mode conception.
canvas-item-on-click-none = Rien
canvas-text = Texte
canvas-text-font = Police
canvas-text-size = Taille
canvas-text-color = Couleur
canvas-objects-empty = Aucun objet installé
canvas-export-object = Exporter l'objet
canvas-object-export-title = Exporter « { $name } » comme objet
canvas-object-export-hint = La fiche est enregistrée dans le fichier, donc toute personne avec qui vous partagez l'objet la voit
canvas-object-name = Nom
canvas-object-name-placeholder = Comment il s'appelle
canvas-object-description-placeholder = Ce que c'est
canvas-object-exported = { $name } exporté
canvas-object-export-failed = Impossible d'exporter { $name }
canvas-object-place-body = Il arrive au milieu du canevas. Annuler le retire.
canvas-object-remove-body = Ceci supprime l'objet installé et laisse tels quels les canevas où il a été placé.
canvas-object-heavy = Fait { $size } Mo une fois décompressé, plus que la plupart des objets
canvas-object-shaders-body = Approuver les laisse tourner sur cette machine. Placé sans approbation, chaque shader reste éteint et demande l'approbation là où il se trouve.
canvas-object-place = Placer
canvas-object-approve-place = Approuver et placer
canvas-object-place-failed = Impossible de placer { $name }
canvas-object-add-failed = Impossible d'ajouter { $file }
canvas-object-needs-canvas = { $name } ajouté. Les objets vont sur un canevas, et cette disposition n'en a pas encore.
canvas-weight-empty = Rien sur ce canevas pour l'instant. Ajoutez un élément avec le + ci-dessus.
canvas-weight-items = { $count ->
    [one] Dessine { $count } élément
   *[other] Dessine { $count } éléments
}
canvas-weight-tally = { $items } : { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = { $count ->
    [one] { $count } grille de panneaux
   *[other] { $count } grilles de panneaux
}
canvas-weight-grids-moving = { $count ->
    [one] { $count } grille de panneaux, en mouvement
   *[other] { $count } grilles de panneaux, dont { $moving } en mouvement
}
canvas-weight-shaders = { $count ->
    [one] { $count } élément shader
   *[other] { $count } éléments shader
}
canvas-weight-surfaces = { $count ->
    [one] { $count } shader de panneau
   *[other] { $count } shaders de panneau
}
canvas-weight-depth = { $count ->
    [one] imbriqué sur { $count } niveau
   *[other] imbriqué sur { $count } niveaux
}
canvas-weight-many-grids = Éléments grille : { $count }, plus que ce qui s'affiche de façon fluide
canvas-weight-many-shaders = Shaders de panneaux et de la fenêtre : { $count }, plus que ce qui s'affiche de façon fluide
canvas-case-show = Afficher
canvas-case-same-image = Même image
canvas-case-same-color = Même couleur
canvas-case-preview = Voir ce cas sur le canevas
canvas-target-renderer = Moteur de rendu
canvas-target-renderer-none = Aucun choisi
canvas-target-not-installed = { $id }, non installé
canvas-target-renderer-off = { $label }, désactivé
canvas-target-renderer-broken = { $label }, ne peut pas tourner
canvas-target-resolution = Résolution
canvas-target-pixels-wide = Largeur en pixels
canvas-target-pixels-high = Hauteur en pixels
canvas-target-size = Taille
    .description = En suivant l'élément, il dessine à la taille de l'élément à l'écran multipliée par l'échelle de rendu, et un moteur de rendu qui sait changer de taille suit sans redémarrer. Fixe dessine aux pixels ci-dessous
canvas-target-size-follow = Suivre l'élément
canvas-target-scale = Échelle de rendu
    .description = Ses pixels en part de sa taille à l'écran. Plus haut est plus net et coûte plus
canvas-target-fit = Ajustement
    .description = Quand l'image n'a pas la forme du cadre : Contenir la montre en entier avec des bandes, Couvrir remplit le cadre et recadre, Étirer le remplit et déforme
canvas-target-settings = Réglages du moteur de rendu
    .description = Ce que ce moteur de rendu permet de régler, dans ses propres mots
canvas-target-rests = Pause avec la musique
    .description = Tant que la musique est en pause ou arrêtée, la dernière image reste affichée et rien ne tourne jusqu'à la reprise
canvas-target-panel-frame-rate = Afficher les images par seconde
    .description = Images par seconde dans le coin du panneau, à côté du rythme d'envoi du moteur de rendu et des images que rox a écartées, déchirées ou refusées
canvas-target-frame-rate-detail = envoyées { $sent } i/s, { $torn } déchirées, { $refused } refusées
canvas-target-prompt = Expliquer quand vide
    .description = Hors du mode conception, sans image, il dit pourquoi dans son cadre et propose la solution, par exemple choisir un moteur de rendu. Désactivé le laisse vide
canvas-target-status = État
canvas-target-starting = Démarrage
canvas-target-retrying = Démarrage impossible, nouvel essai à venir : { $error }
canvas-target-running = En marche
canvas-target-paused = En pause tant qu'elle est masquée ou hors du plateau
canvas-target-resting = En pause tant que la musique est en pause ou arrêtée
canvas-target-stopped = Arrêtée
canvas-target-refused-missing = Arrêtée : aucun moteur de rendu avec cet identifiant n'est installé
canvas-target-refused-broken = Arrêtée : le moteur de rendu ne se charge pas. La page Moteurs de rendu indique pourquoi
canvas-target-refused-not-renderer = Arrêtée : le paquet avec cet identifiant n'est pas un moteur de rendu
canvas-target-refused-not-approved = Arrêtée : il est nouveau ou a changé sur le disque, et doit être réactivé
canvas-target-refused-never = Arrêtée : il n'a jamais été activé
canvas-target-refused-tier = Arrêtée : ce système l'isole désormais autrement qu'au moment où il a été activé, et il faut le réactiver
canvas-target-refused-off = Arrêtée : il est désactivé
canvas-target-refused-stopped = Arrêtée après qu'il s'est fermé cinq fois en dix minutes
canvas-target-refused-size = Arrêtée : un moteur de rendu dessine de { $min_width } sur { $min_height } jusqu'à { $max_width } sur { $max_height } pixels
canvas-target-refused-start = Arrêtée : il n'a pas pu démarrer. { $error }
canvas-target-share-choice = { $name } (depuis { $system })
canvas-target-share-absent = { $name }, n'envoie rien pour l'instant
canvas-target-share-asks = « { $name } » vient d'un autre programme par { $system }. L'afficher ouvre l'image de ce programme dans rox
canvas-target-share-agree = Afficher
canvas-target-share-waiting = En attente de « { $name } » : aucun programme ne l'envoie pour l'instant
canvas-target-share-own = rox envoie « { $name } » lui-même, il n'est donc pas affiché ici
canvas-target-share-other-card = Arrêtée : « { $name } » est dessiné sur une autre carte graphique, et rox ne l'ouvre que sur la carte où rox dessine
canvas-target-share-too-large = Arrêtée : « { $name } » fait { $width } sur { $height } pixels, au-delà de la limite de { $max } par côté
canvas-target-share-device-lost = Arrêtée : le périphérique graphique qui lit « { $name } » ne répond plus
canvas-target-share-failed = Arrêtée : « { $name } » est illisible. { $error }
canvas-target-start-again = Relancer
canvas-target-switch-on = Activer...
canvas-target-open-settings = Ouvrir les réglages des moteurs de rendu
canvas-target-signals = Signaux
canvas-target-signals-missing = Pas encore parmi vos signaux : { $signals }
canvas-target-signals-add = Ajouter les signaux
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Ajouter les signaux que suit { $name } ?
canvas-target-signals-body = Vous ne les avez pas encore. Une fois ajoutés, la fenêtre Signaux permet de les modifier ou de les supprimer.
canvas-target-signals-not-now = Pas maintenant
canvas-target-signals-confirm = Ajouter
canvas-target-panel-empty = Aucun moteur de rendu choisi
canvas-target-panel-pick = Choisir un moteur de rendu
canvas-target-panel-none = Aucun moteur de rendu n'est installé
canvas-target-panel-renderer = Moteur de rendu
    .description = Le programme qui dessine dans ce panneau
canvas-target-panel-sizing = Taille
    .description = Une résolution fixe, ou la taille du panneau multipliée par l'échelle de rendu. Un moteur de rendu qui sait changer de taille suit le panneau sans redémarrer
canvas-target-panel-fixed = Fixe
canvas-target-panel-match = Suivre le panneau
canvas-target-panel-size = Largeur et hauteur en pixels
canvas-weight-targets = Cibles de rendu { $count }, { $megapixels } mégapixels
canvas-weight-heavy-targets = Cibles de rendu : { $megapixels } mégapixels, plus que ce qui s'affiche de façon fluide
canvas-weight-heavy-targets-following = Cibles de rendu : { $megapixels } mégapixels, plus que ce qui s'affiche de façon fluide. Qui suivent leur élément et ne comptent qu'une fois affichées : { $count }

## Add-ons

addons-window-title = Modules complémentaires
menu-addons = Modules complémentaires
keymap-open-addons = Modules complémentaires
    .description = Parcourir les espaces de travail, moteurs de rendu et plugins à installer
keymap-browse-workspaces = Parcourir les espaces de travail
    .description = Voir tous les espaces de travail avec leur aperçu, et en appliquer, exporter ou supprimer un
addons-placeholder = Chercher par nom, auteur, résumé ou étiquette
addons-tab-all = Tous
addons-tab-workspaces = Espaces de travail
addons-tab-plugins = Plugins
addons-tab-updates = Mises à jour
addons-kind-workspace = Espace de travail
addons-kind-plugin = Plugin
addons-kind-object = Objet
addons-loading = Chargement des modules complémentaires
addons-unreachable = Les modules complémentaires sont injoignables
addons-saved-copy = Les modules complémentaires sont injoignables. Voici la dernière liste enregistrée.
addons-local-only = Les modules complémentaires sont injoignables. La liste ne montre que ce qui se trouve sur cet ordinateur.
addons-retry = Réessayer
addons-empty = Rien ici pour l'instant
addons-none = Rien dans les modules complémentaires ne correspond à « { $text } »
addons-more = Les { $shown } premiers sont affichés. Cherchez pour affiner.
addons-pick = Choisissez un paquet pour le voir ici
addons-by = par { $author }
addons-installed = Installé
addons-install = Installer
addons-update = Mettre à jour
addons-update-available = Mise à jour disponible
addons-cancel = Annuler
addons-downloading = { $done } sur { $total }
addons-busy = { $name } est encore en cours d'installation
addons-install-failed = Installation impossible : { $reason }
addons-installed-quiet = Installé. Ouvrez une fenêtre rox pour l'utiliser.
addons-record-loading = Chargement des détails
addons-record-failed = Impossible de charger les détails : { $reason }
addons-version = Version
addons-published = Publié
addons-license = Licence
addons-size = Taille
addons-size-from = { $size } depuis { $host }
addons-downloads = Téléchargements
addons-stars = Étoiles
addons-platforms = Plateformes
addons-runs-on = Fonctionne sur { $platforms }
addons-tags = Étiquettes
addons-needs = Nécessite
addons-homepage = Site web
addons-notes = Dans cette version
addons-link-unknown = Les modules complémentaires n'ont aucun paquet nommé { $id }
addons-link-too-new = { $name } nécessite un rox plus récent que celui-ci
addons-why-no-connection = pas de connexion au serveur
addons-why-timed-out = le serveur a mis trop de temps à répondre
addons-why-refused = le serveur a refusé la requête ({ $status })
addons-why-redirected = le serveur a renvoyé une redirection, et rox n'en suit aucune ici
addons-why-too-large = la réponse du serveur des modules complémentaires dépasse ce que rox accepte
addons-why-wrong-size = le téléchargement n'a pas la taille indiquée par les modules complémentaires
addons-why-wrong-checksum = le téléchargement ne correspond pas à la somme de contrôle indiquée par les modules complémentaires
addons-why-cancelled = l'installation a été annulée
addons-why-unreadable = la réponse du serveur des modules complémentaires est illisible ({ $detail })
addons-why-no-index = les modules complémentaires ne sont pas encore chargés
addons-why-no-package = les modules complémentaires n'ont aucun paquet nommé { $id }
addons-why-too-new = il faut rox v{ $version } ou plus récent
addons-why-busy = une autre installation est en cours
addons-why-not-package = le téléchargement n'est pas un paquet que rox sait lire ({ $detail })
addons-why-interrupted = l'installation s'est arrêtée avant la fin
addons-updates-chip = { $count ->
    [one] { $count } mise à jour des modules complémentaires
   *[other] { $count } mises à jour des modules complémentaires
}
addons-updates-chip-tip = Des versions plus récentes de ce qui a été installé depuis les modules complémentaires

canvas-look-hover = Au survol
canvas-look-pressed = À l'appui
canvas-look-preview = Voir cet aspect sur le canevas
canvas-weight-animates = Routes temporelles : { $count }. Le canevas continue de se redessiner tant qu'il est visible, même musique arrêtée.
route-time = Temps
route-time-note = Suit l'horloge propre du canevas, pas la musique, et le fait dessiner tant qu'il est visible
route-time-period = Période
    .description = Secondes pour un cycle complet
route-time-shape = Forme
route-time-shape-sine = Sinus
route-time-shape-triangle = Triangle
route-time-shape-saw = Dents de scie
route-time-phase = Phase
    .description = Où elle commence dans le cycle, pour que les éléments d'une même période ne bougent pas ensemble
route-time-low = Bas
    .description = Où le creux de l'onde le place
route-time-high = Haut
    .description = Où le sommet de l'onde le place
route-curve = Courbe
    .description = Comment la valeur s'infléchit entre ses deux bouts
route-curve-linear = Linéaire
route-curve-ease-in = Entrée douce
route-curve-ease-out = Sortie douce
route-curve-ease-in-out = Entrée et sortie douces
route-curve-power = Exposant
unit-seconds = { $value } s

## Canvas multi-selection

canvas-key-select-all = Sélectionner tous les éléments du canevas
    .description = Sélectionne tous les éléments à côté de celui sélectionné, ou tous ceux du plateau
canvas-set-count = { $count ->
    [one] Un élément sélectionné
   *[other] { $count } éléments sélectionnés
}
canvas-set-mixed = Mixte
canvas-set-visible = Visible
canvas-align-to-selection = Aligner sur la sélection
canvas-align-tip-stage = { $tool }, par rapport au plateau
canvas-align-tip-group = { $tool }, par rapport à son groupe
canvas-align-tip-selection = { $tool }, par rapport aux limites de la sélection
canvas-distribute-x = Répartir horizontalement, à espaces égaux
canvas-distribute-y = Répartir verticalement, à espaces égaux

## Reduce Motion

settings-appearance-high-contrast = Contraste élevé
    .description = Contrôles entoure les boutons, interrupteurs et curseurs. Couleurs détache davantage du fond le texte, les bordures et l'accent du thème
settings-appearance-high-contrast-off = Désactivé
settings-appearance-high-contrast-controls = Contrôles
settings-appearance-high-contrast-colors = Couleurs
settings-appearance-high-contrast-both = Les deux
settings-appearance-reduce-motion = Réduire les animations
    .description = Figer le mouvement décoratif : les éléments du canevas qui dérivent sur une route temporelle restent là où ils commencent, et les apparences au survol changent sans transition. Suivre le système reprend la préférence du bureau pour les animations réduites
    .keywords = animation mouvement accessibilite immobile
settings-appearance-reduce-motion-plain = Réduire les animations
    .description = Figer le mouvement décoratif : les éléments du canevas qui dérivent sur une route temporelle restent là où ils commencent, et les apparences au survol changent sans transition
    .keywords = animation mouvement accessibilite immobile
settings-appearance-reduce-motion-system = Suivre le système
settings-appearance-reduce-motion-on = Activé
settings-appearance-reduce-motion-off = Désactivé
canvas-weight-held-still = Routes temporelles : { $count }, figées par Réduire les animations, ce canevas ne dessine donc que quand autre chose change
canvas-case-look-hover = Au survol dans ce cas
canvas-case-look-pressed = À l'appui dans ce cas
canvas-state-heading-player = Lecteur
canvas-state-heading-track = Piste en cours
canvas-state-heading-canvas = Canevas
canvas-state-heading-app = Application
canvas-state-track-title = Titre de la piste
canvas-state-track-artist = Artiste de la piste
canvas-state-track-albumartist = Artiste de l'album
canvas-state-track-album = Album de la piste
canvas-state-track-track = Numéro de piste
canvas-state-track-year = Année de la piste
canvas-state-track-genre = Genre de la piste
canvas-state-track-station = Nom de la station
canvas-state-track-source = Source de la piste
canvas-state-track-format = Format de la piste
canvas-case-field-empty = Vide
canvas-case-field-present = Rempli
canvas-state-art = Pochette
canvas-case-art-present = A une pochette
canvas-case-art-none = Sans pochette
canvas-state-shape = Forme du canevas
canvas-case-shape-wide = Large
canvas-case-shape-tall = Haut
canvas-case-place = Place
canvas-case-stack = Empilement
canvas-case-own = La sienne dans ce cas
canvas-case-items = Celle de l'élément
canvas-case-reset = Réinitialiser
canvas-case-place-hint = Affichez ce cas, puis déplacez ou redimensionnez l'élément pour lui donner ici une place à lui.
canvas-state-add = Ajouter un état
    .description = Suit un état de plus en même temps. Un cas peut alors donner une valeur pour chacun.
canvas-state-also = Suit aussi
canvas-case-any = Peu importe
canvas-case-add = Ajouter un cas
canvas-case-remove = Retirer ce cas
canvas-case-number = Cas { $n }
canvas-case-rule = Parmi les cas qui conviennent, celui qui donne le plus de valeurs s'affiche. À égalité, le premier l'emporte.
canvas-ease-by-state = Par défaut selon ce qui change
canvas-item-hit = Reçoit le pointeur
    .description = Où un clic sur cet élément arrive hors du mode conception. Laisser passer transmet le pointeur à ce qui est derrière.
canvas-hit-box = Tout le cadre
canvas-hit-off = Laisser passer
canvas-hit-picture = Son image
canvas-ease = Changement de cas
    .description = Le temps que met l'élément à passer à un nouveau cas hors du mode conception.
canvas-ease-default = Par défaut ({ $ms } ms)
canvas-ease-cut = Coupe
canvas-ease-ms = { $ms } ms
canvas-visibility-show = Afficher
    .description = Hors du mode conception, l'élément peut rester masqué jusqu'à ce que le pointeur le fasse apparaître.
canvas-visibility-always = Toujours
canvas-visibility-hovered = Au survol
canvas-visibility-moving = Quand le pointeur bouge
canvas-visibility-area = Zone de survol
canvas-visibility-area-item = L'élément
canvas-visibility-area-canvas = Tout le canevas
canvas-visibility-hidden = Une fois masqué
    .description = Son opacité en attendant. À 0 %, il n'est pas dessiné et les clics vont à ce qui est derrière.
canvas-visibility-fade-in = Apparition
canvas-visibility-fade-out = Disparition
canvas-visibility-hide-after = Masquer après
canvas-visibility-hide-after-hovered = Le temps qu'il reste une fois le pointeur parti.
canvas-visibility-hide-after-moving = Le temps qu'il reste une fois le pointeur immobile.
canvas-visibility-effect = Effet
canvas-visibility-effect-fade = Fondu
canvas-visibility-effect-slide = Fondu et glissement
canvas-visibility-preview = Jouer le fondu sur le canevas. Pointez ensuite l'élément pour le faire revenir

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Moteurs de rendu
addons-kind-renderer = Moteur de rendu
addons-install-failed-from = Impossible d'installer depuis { $host } : { $reason }
addons-installed-from-file = Installé depuis un fichier
addons-why-not-a-package = le téléchargement n'est pas un paquet que rox sait lire
addons-tier-sandboxed = Dans un bac à sable
addons-tier-network = Dans un bac à sable, utilise le réseau
addons-tier-folders = Dans un bac à sable, lit vos dossiers
addons-tier-network-folders = Dans un bac à sable, utilise le réseau et vos dossiers
addons-tier-unconfined = S'exécute avec vos droits
addons-tier-unknown = Ne dit pas s'il est dans un bac à sable
addons-tier-here = S'exécute ici avec vos droits
addons-runs-unknown = Sa fiche ne dit pas s'il est dans un bac à sable. Il peut s'exécuter avec vos droits.
addons-hosts = Se connecte à { $hosts }
addons-hosts-more = { $hosts } et { $more } de plus
addons-no-sandbox-here = rox n'a pas de bac à sable sur ce système. Ceux-ci s'exécutent avec vos droits.
addons-source = Source
addons-sandboxed-only = En bac à sable seulement
addons-compatible = Fonctionne sur cet ordinateur
addons-sort = Trier
addons-sort-name = Nom
addons-filters = Filtres
addons-hide-local = Masquer ce qui n'est que sur cet ordinateur
addons-view-filtered = { $sort }, filtré
addons-filtered = Rien ici ne passe les filtres
addons-hidden = { $count ->
    [one] Les filtres en masquent un
   *[other] Les filtres en masquent { $count }
}
addons-rows-tip = Lignes aérées ou compactes
addons-website-tip = Ouvrir le site des modules complémentaires, avec les étapes pour ajouter les vôtres
addons-no-build-why = Pas de version pour { $platform }. Il fonctionne sur { $platforms }.
addons-no-build-none = Pas de version pour { $platform }.
addons-unstable = Instable sur { $platform } : { $note }
addons-update-wider-mark = Demande plus
addons-update-wider = Cette mise à jour demande plus que la version que vous avez :
addons-wider-hosts = Plus d'hôtes que la version que vous avez
addons-update-changed = Cette mise à jour change sa façon de s'exécuter. Elle ne demande rien de nouveau. La version que vous avez : { $was }
addons-update-uncompared = rox ne peut pas savoir si cette mise à jour demande plus que la version que vous avez.
addons-no-listings = Aucune liste de modules complémentaires n'est définie dans les réglages. La liste ne montre que ce qui se trouve sur cet ordinateur.
addons-unreached-saved = { $host } est injoignable. Ses paquets viennent de la dernière liste enregistrée.
addons-unreached-missing = { $host } est injoignable. Ses paquets ne sont pas affichés.
addons-unreached-why = { $host } : { $reason }
addons-refresh-tip = Actualiser les listes
addons-refresh-running = Actualisation des listes
addons-refresh-fetched = { $count ->
    [one] { $host } : un paquet
   *[other] { $host } : { $count } paquets
}
need-missing = { $kind ->
    [renderer] Le moteur de rendu { $name } n'est pas installé
   *[plugin] Le plugin { $name } n'est pas installé
}
need-unlisted = { $kind ->
    [renderer] Le moteur de rendu { $name } n'est pas installé, et les modules complémentaires ne le proposent pas
   *[plugin] Le plugin { $name } n'est pas installé, et les modules complémentaires ne le proposent pas
}
need-unknown = { $kind ->
    [renderer] Le moteur de rendu { $name } n'est pas installé
   *[plugin] Le plugin { $name } n'est pas installé
}
need-off = { $name } ({ $kind }) est désactivé
need-not-running = { $name } ({ $kind }) ne tourne pas
need-broken = { $name } ({ $kind }) ne se charge pas
need-no-program = { $name } ({ $kind }) a besoin d'un programme introuvable
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Chercher dans les modules complémentaires
need-open-plugins = Ouvrir les réglages des plugins
canvas-target-needs = Arrêté : { $need }
canvas-target-last-words = { $reason }. Sa dernière sortie : { $words }
canvas-target-refused-no-program = { $count ->
    [one] Arrêté : il a besoin de { $programs }, introuvable. Ajoutez le dossier qui le contient dans Dossiers de programmes
   *[other] Arrêté : il a besoin de { $programs }, introuvables. Ajoutez les dossiers qui les contiennent dans Dossiers de programmes
}
settings-plugins-standing-quit = Arrêté : il a quitté cinq fois en dix minutes
settings-plugins-standing-restarting = A quitté, redémarrage
settings-plugins-renderer-last-words = Sa dernière sortie
settings-plugins-card-ask-programs = Les programmes qu'il lance, hors des dossiers du système
settings-plugins-card-programs-moved = Un programme qu'il lance se trouve à un autre chemin que lors de votre dernière activation.
settings-application-section-addons = Modules complémentaires
settings-application-addons-listings = Listes de modules complémentaires
    .description = Là où la fenêtre des modules complémentaires et sa recherche de mises à jour lisent. La fenêtre les montre toutes ensemble. Ce que vous avez installé depuis une liste n'est mis à jour que par celle-ci
settings-application-addons-own = celle de rox
settings-application-addons-none = Aucune liste. Les modules complémentaires ne montrent que ce qui se trouve sur cet ordinateur.
settings-application-addons-address-refused = Une adresse https avec seulement un hôte, comme https://addons.example.org
track-info-scrobbles-need-account = Les compteurs de scrobbles apparaissent une fois un compte Last.fm connecté dans Réglages > { $page }
track-info-scrobbles-need-lookups = Les compteurs de scrobbles demandent que Last.fm soit activé dans Réglages > { $page }
lastfm-pro-required-own = Last.fm refuse votre clé d’API : le compte propriétaire d’une clé doit avoir un abonnement Last.fm Pro. Le scrobbling fonctionne toujours. Les titres aimés, l’import de l’historique d’écoute, les infos d’artiste et les compteurs de scrobbles restent vides tant que ce compte n’a pas Pro
lastfm-pro-required-builtin = Last.fm refuse la clé d’API fournie avec cette version de rox, car son propriétaire n’a pas d’abonnement Last.fm Pro actif. Le scrobbling fonctionne toujours. Les titres aimés, l’import de l’historique d’écoute, les infos d’artiste et les compteurs de scrobbles restent vides tant que ce n’est pas réglé du côté de rox
settings-library-link-recordings = Lier les enregistrements identiques
    .description = Un titre présent sur plusieurs sorties compte comme un seul morceau quand ses fichiers partagent l’identifiant d’enregistrement MusicBrainz ou l’ISRC, avec une note, un cœur et un compteur d’écoutes. Les titres peuvent toujours être liés à la main
panel-link-recordings = Lier comme le même enregistrement
panel-unlink-recording = Délier l’enregistrement
panel-set-original = Définir comme enregistrement original
panel-auto-original = Choisir l’original automatiquement
duplicates-link = Lier
duplicates-link-tooltip = Traiter ces copies comme un seul enregistrement : elles partagent une note, un cœur et un compteur d’écoutes, et quittent cette liste
duplicates-leave-out = Pas un doublon : laisser cette copie hors de la liste et non liée
duplicates-left-out = Exclus ({ $count })
duplicates-left-out-tooltip = Titres que tu as marqués comme n’étant pas des doublons
duplicates-left-out-hint = Marqués comme n’étant pas des doublons, affichés avec les copies correspondantes. Remets un titre pour qu’il soit de nouveau comparé et lié.
duplicates-put-back = Remettre
tasks-job-recordings = Recherche d’enregistrements
tasks-start-identify = Identifier
tasks-identifying = Identification { $progress }
tasks-recordings-none = Rien à identifier : chaque titre qui partage son nom avec un titre d’un autre album a un identifiant d’enregistrement ou a déjà été vérifié
tasks-recordings-pending = Fichiers avec doublons possibles à identifier : { $count }
tasks-recordings-pending-estimate = Fichiers avec doublons possibles à identifier : { $count }, { $estimate }
tasks-recordings-found = Identifiés lors du dernier passage : { $count }
tasks-recordings-linking-off = Activez d’abord « Lier les enregistrements identiques » dans les réglages de la bibliothèque
tasks-recordings-no-key = Nécessite AcoustID : activez-le et ajoutez une clé d’application sur la page Fournisseurs
pass-recordings-title = Fichiers à identifier : { $count }
pass-recordings-body = Calcule l’empreinte de chaque fichier et demande à AcoustID de quel enregistrement il s’agit, une requête par fichier. Seuls les fichiers qui partagent titre et artiste avec un titre d’un autre album sont interrogés, et un fichier sans correspondance n’est pas redemandé. Rien n’est écrit dans vos fichiers
pass-identify = Identifier
tasks-job-lyrics = Paroles manquantes
tasks-start-download-missing = Télécharger les manquantes
tasks-lyrics-running = Téléchargement des paroles { $progress }
tasks-lyrics-none = Plus rien à chercher
tasks-lyrics-partial = Pistes sans paroles à chercher : { $missing } sur { $total }
tasks-lyrics-takes = , les chercher prend { $estimate }
tasks-lyrics-no-match = Cherchées sans résultat sûr : { $count }. Elles sont cherchées à nouveau après { $days } jours
tasks-lyrics-found = Paroles enregistrées lors du dernier passage : { $count }
tasks-lyrics-no-provider = Aucun fournisseur de paroles n'est activé. Active d'abord LRCLIB dans Paramètres > { settings-page-providers }
tasks-lyrics-provider-down = le fournisseur de paroles ne répond pas ({ $error }). Le prochain passage reprend ici
tasks-lyrics-save-failed = les paroles n'ont pas pu être enregistrées ({ $error })
pass-lyrics-title = { $count ->
    [one] Chercher les paroles de { $count } piste ?
   *[other] Chercher les paroles de { $count } pistes ?
}
pass-lyrics-body = Chaque piste sans paroles est cherchée en ligne par son artiste, son titre, son album et sa durée, environ une par seconde, et la musique continue. Seul un résultat dont rox est sûr est enregistré, et les paroles qu'une piste a déjà ne sont jamais remplacées. Une piste sans résultat sûr est cherchée à nouveau au plus tôt après { $days } jours. Tu peux arrêter à tout moment, et le prochain passage reprend là. { $lands }
pass-lyrics-lands-store = Les paroles vont dans le dossier de données de rox et tes fichiers ne sont pas touchés.
pass-lyrics-lands-sidecar = Les paroles vont dans un fichier à côté de chaque piste.
pass-lyrics-lands-tag = Les paroles sont écrites dans les tags de tes fichiers de musique.
pass-download = Télécharger
metadata-field-linked = Enregistrements liés
metadata-linked-original = { $album } (original)
settings-providers-acoustid-key-kind = Attend une clé d’application, enregistrée sur acoustid.org/new-application. La clé d’API utilisateur de votre page de compte AcoustID est une autre clé et sera refusée
tasks-recordings-key-refused = AcoustID a refusé la clé. Il faut une clé d’application d’acoustid.org/new-application, pas la clé d’API utilisateur de votre page de compte
settings-key-checking = Vérification de la clé
settings-key-accepted = Clé acceptée
settings-key-failed = Impossible de vérifier la clé : { $error }
settings-integrations-lastfm-bad-key = Last.fm ne connaît pas cette clé d’API, ou l’a suspendue
settings-integrations-lastfm-bad-secret = Last.fm connaît la clé d’API, mais le secret partagé ne lui correspond pas
settings-integrations-subsonic-status-checking = Vérification du serveur...

picker-text = Texte
picker-background = Arrière-plan
picker-border = Bordure
picker-line = Ligne
picker-shape = Forme
picker-picture = Image
picker-shader = Shader
picker-window = Fenêtre
picker-app-role = { $role } (couleur de l'app)
picker-no-role = Aucun réglage de couleur
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
