### Español. Refleja en-CA/rox.ftl clave por clave; la prueba de
### paridad en rox-i18n es lo que lo mantiene así.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = es
language-name = Español

## Shared widgets
tracking-title = Seguimiento
tracking-follow = Seguir la reproducción
tracking-select = Seleccionar lo que suena
tracking-resume = Volver al dejar de navegar
tracking-smooth = Desplazamiento suave
align-row = Alineación
    .description = Dónde se coloca el contenido cuando al panel le sobra espacio
valign-row = Alineación vertical
    .description = Dónde se coloca el contenido cuando al panel le sobra altura
valign-top = Arriba
valign-middle = Centro
valign-bottom = Abajo
letter-rail-compact = Barra compacta
    .description = Limita la barra a una sola línea que se desplaza en vez de envolverse
letter-rail-side = Posición de la barra
    .description = En qué borde de la pared cuelga la barra
toast-copied = Copiado al portapapeles
settings-file-reset = No se pudo leer { $file }, así que esos ajustes se restablecieron. El archivo anterior se guarda al lado como { $copy }
settings-file-held = No se pudo abrir { $file }: { $reason }. Se deja tal cual, y sus cambios no se guardarán hasta el próximo inicio.
settings-file-waiting = No se puede leer { $file } ahora mismo. Tus cambios quedan retenidos, y si sigue sin poder leerse cuando rox se cierre, rox restaura los últimos ajustes que funcionaban con tus cambios aplicados y guarda el archivo ilegible como copia.
settings-file-reset-kept = No se pudo leer { $file }, así que esos ajustes se restablecieron, salvo los cambios que rox tenía en espera para él. El archivo anterior se guarda al lado como { $copy }
settings-file-accounts-off = Las búsquedas en línea quedan desactivadas hasta que se vuelvan a activar en Ajustes.
settings-data-folder-unusable = No se puede usar la carpeta de datos { $path }: { $reason }. Los cambios en los ajustes no se guardarán.
settings-file-save-failed = No se pudo guardar { $file }: { $reason }. Puede que los cambios posteriores tampoco se guarden.
matcher-section-matches = Coincidencias

## Panel source and search rows
source-track = Pista
    .description = Sigue lo que suena, o lo que está seleccionado en la biblioteca
source-follow-playing = Seguir la reproducción
source-follow-selection = Seguir la selección
source-playing = En reproducción
source-selected = Seleccionado
query-search = Búsqueda
query-search-box = Campo de búsqueda
    .description = Muestra el campo de búsqueda; la consulta solo se aplica mientras está visible
query-source = Origen de la búsqueda
    .description = Sigue la consulta compartida, filtra por el campo propio de este panel, o muestra lo que otro panel tenga seleccionado
query-source-shared = Compartida
query-source-own = Propia
query-source-selection = Selección

## Signals and routes
signal-source = Origen
signal-kind-band = Banda
    .description = Sigue la energía de un rango de frecuencias
signal-kind-level = Nivel
    .description = Sigue el volumen de toda la mezcla
signal-kind-onset = Ataque
    .description = Pulsa en cada golpe del rango
signal-kind-trigger = Disparo
    .description = Pulsa cuando el rango alcanza el umbral
signal-kind-total = Total
    .description = Sube mientras otra señal está alta y vuelve a empezar desde 0 al llegar a 1
signal-kind-track = Pista nueva
    .description = Pulsa cuando empieza otra pista

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } de { $signal }, { $rate }/s

signal-response = Respuesta
signal-response-pulse = Cuánto resuena cada pulso antes de apagarse
signal-response-drift = 0 se pega a la música, 100 va a la zaga
signal-threshold = Umbral
signal-threshold-trigger = El volumen que tiene que alcanzar el rango para pulsar. Debe volver a bajar de ahí antes de pulsar otra vez
signal-threshold-gate = Todo lo que suene más bajo cuenta como cero
signal-kind-beat = Beat
    .description = Pulsa en cada beat del rango, incluso con música densa y fuerte
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Los beats más flojos no cuentan
signal-low-bound = Límite inferior
signal-high-bound = Límite superior
signal-adds-up = Suma
signal-aggregate-nothing = No hay nada que seguir
signal-aggregate-pick = Elige una señal
signal-aggregate-alone = No hay otra señal en el conjunto que sumar, así que esto se queda en cero. Añade una y aparecerá en la lista.
signal-aggregate-unpicked = No hay nada elegido, así que este total se queda en cero. Elige una señal arriba.
signal-rate = Tasa
    .description = Vueltas por segundo a plena entrada; pasa de 1 a 0 y sigue subiendo, que es lo que un shader lee como fase
signal-reset-on-track = Reiniciar al cambiar de pista
    .description = Vuelve a cero cuando empieza una canción nueva, para que una fase no arrastre el total de la anterior
signal-flush = Vaciar
    .description = Devuélvelo a cero ahora. Se vacía poco a poco en vez de saltar, así nada de lo que lo sigue pega un tirón
signal-routes-in-panel = { $count ->
    [one] { $count } ruta en este panel
   *[other] { $count } rutas en este panel
}
route-header = Ruta
route-signal = Señal
    .description = Qué señal compartida sigue esta ruta; ajustarla aquí ajusta todas las rutas que cuelgan de ella
route-new-signal = Nueva señal
route-shared-note = Compartido por todas las rutas de esta señal
route-signal-gone = La señal de esta ruta ya no está; el mando mantiene el valor de su deslizador hasta que elijas otra arriba.
route-range-note = Rango solo para este parámetro
route-quiet = Suave
    .description = Qué marca el mando en silencio, como fracción de su propio ajuste
route-loud = Fuerte
    .description = Qué marca a plena señal; 100% es el valor del propio deslizador, por debajo de Suave modula hacia abajo
route-slot = Slot
    .description = Cuál de los dieciséis slots de señal del shader llena esta ruta
route-slot-quiet-description = Qué marca el slot en silencio
route-slot-loud-description = Qué marca a plena señal; por debajo de Suave el slot corre al revés
route-slot-signal-description = Qué señal compartida sigue esta ruta
route-slot-signal-gone = La señal de esta ruta ya no está; el slot marca cero hasta que elijas otra.
route-add = Añadir ruta
route-unrouted = Sin ruta
route-pick-slot = Elige un slot
route-pick-signal = Elige una señal
route-no-signal = sin señal
route-no-signals-yet = Todavía no hay señales que seguir. Crea una y aparecerá aquí; hasta entonces el slot marca cero.
route-open-signals = Abrir señales
route-create-signal = Crear señal nueva

## Panel settings window
panel-settings = Ajustes del panel
panel-settings-window-title = rox - Ajustes de { $panel }
panel-save-as-preset = Guardar como preajuste
panel-save-preset-window-title = rox - Guardar { $panel } como preajuste
panel-rename = Renombrar
panel-rename-name = Nombre
panel-rename-note = Se muestra en la pestaña del panel y encima de él en un grupo con Mostrar títulos activado. En blanco vuelve al nombre integrado
panel-rename-hint-after = para renombrar
panel-rename-window-title = rox - Renombrar { $panel }
shader-confirm-hash = Hash { $hash }
shader-confirm-arrived = Este shader llegó dentro de una disposición o un espacio de trabajo. No se ejecuta hasta que lo leas y lo apruebes en este equipo.
signal-routes-none = Nada enrutado: cada ranura lee cero hasta que una ruta le da una señal. Un shader puede nombrar sus ranuras con comentarios `// @slot 0: bass` y los nombres aparecen aquí.
signal-routes-full = Las dieciséis ranuras están enrutadas. Apunta una a otro sitio o bórrala para añadir otra.
panel-was-closed = El panel se cerró
panel-frame-rate = { $fps } fps
panel-max-fps = Fotogramas máximos
    .description = Los fotogramas por segundo que como mucho dibuja este visual. Si el límite de la aplicación es menor, manda ese
pace-note-app = Limitado a { $fps } fps por Fotogramas máximos en Ajustes > Apariencia > Visuales.
pace-note-background = Baja a { $fps } fps mientras rox está en segundo plano.
pace-note-scale = Dibujado por debajo de la resolución { $scale }x de esta pantalla. Alta densidad (HiDPI) en Ajustes > Apariencia > Visuales lo dibuja a resolución completa.
pace-held-panel = limitado a { $fps } por este panel
pace-held-app = limitado a { $fps } por la aplicación
pace-held-background = limitado a { $fps } en segundo plano
menubar-lowered-tip = Los visuales van a { $fps } fps mientras rox está en segundo plano
settings-appearance-section-visuals = Visuales
settings-visuals-max-fps = Fotogramas máximos
    .description = Los fotogramas por segundo que como mucho dibujan Milkdrop, los renderizadores, los shaders y los visualizadores integrados. Desactivado sigue a la pantalla. El máximo propio de un visual puede quedar por debajo, nunca por encima
settings-visuals-background = Bajar en segundo plano
    .description = Los visuales bajan a esta tasa mientras no haya una ventana de rox activa. Un panel desacoplado o la ventana de ajustes en primer plano cuenta como rox
settings-visuals-high-dpi = Alta densidad (HiDPI)
    .description = Milkdrop y los renderizadores dibujan a la resolución completa de la pantalla. Desactivado, una pantalla por encima de 1x recibe un píxel por píxel lógico, escalado para encajar, con la escala de render encima. Los shaders dibujan siempre a resolución completa
settings-visuals-now-free = Los visuales dibujan al ritmo de la pantalla.
settings-visuals-now-max = Los visuales dibujan a { $fps } fps como mucho.
settings-visuals-now-background = Mientras rox está en segundo plano, los visuales dibujan a { $fps } fps como mucho.
settings-visuals-now-dense = Esta pantalla está a { $scale }x. Milkdrop y los renderizadores dibujan a 1x y se escalan.
settings-visuals-now-full = Esta pantalla está a { $scale }x. Milkdrop y los renderizadores dibujan a su resolución completa.
panel-reset = Restablecer
panel-inverse = Invertir
panel-apply-song-theme = Aplicar el color de la canción
panel-page-appearance = Apariencia
panel-page-behavior = Comportamiento
panel-page-shader = Shader
panel-section-placement = Colocación
panel-section-size = Tamaño
panel-section-opacity = Opacidad
panel-section-frame = Marco
panel-section-colors = Colores
panel-colors-overrides-note = Las sustituciones recolorean solo este panel y no se mueven con el color de la canción; un enlace sigue en cambio otro color de la app y cambia con el tema. Restablece una muestra para volver a seguir la paleta de la app
panel-section-font = Fuente
panel-section-slider = Deslizador
panel-section-shader = Shader
panel-section-signals = Señales
panel-section-slots = Slots
panel-awaiting-approval = Esperando aprobación
panel-size-off = Desactivado
panel-locked = Bloqueado
    .description = Fija el panel en su sitio; no se puede arrastrar ni reordenar en el dock
panel-drag-anchor = Ancla de arrastre
    .description = Arrastrar desde cualquier punto del panel mueve la ventana, mientras que los clics normales siguen llegando a sus controles; para disposiciones sin decoraciones
panel-slot-controls = Controles de slot
    .description = Muestra los botones de esquina para intercambiar y quitar los paneles que este aloja. Ocultos, la disposición se sigue editando desde el árbol de la página Disposición en los ajustes
panel-min-width = Ancho mínimo
    .description = Dónde deja de estrecharse el panel al redimensionarlo. Se toma tal cual, incluso por debajo del mínimo propio del panel, así una tira compacta puede quedar más ajustada de lo normal; en blanco deja el mínimo en paz
panel-max-width = Ancho máximo
    .description = Limita el ancho del panel para que no se estire cuando la ventana se ensancha
panel-min-height = Altura mínima
    .description = Dónde deja de acortarse el panel al redimensionarlo. Se toma tal cual, incluso por debajo del mínimo propio del panel, así una tira compacta puede quedar más ajustada de lo normal; en blanco deja el mínimo en paz
panel-max-height = Altura máxima
    .description = Limita la altura del panel para que no se estire cuando la ventana crece
panel-section-send = Envío
panel-send = Enviar a { $system }
panel-send-description = Muestra este panel con fondo transparente en otro programa de este equipo, como OBS. Sigue enviando aunque rox esté minimizado, tapado o detrás de otra pestaña. Solo este equipo recuerda el interruptor, así que un espacio de trabajo compartido nunca envía
panel-send-starting = Iniciando
panel-send-live = Enviando como «{ $name }» por { $system }
panel-send-renamed = Enviando como «{ $name }»: otro programa ya envía como «{ $wanted }»
panel-send-name = Nombre del emisor
panel-send-name-description = El nombre con el que otros programas lo listan en { $system }
panel-send-width = Ancho
panel-send-size-description = El tamaño de la imagen en píxeles. Empieza en el tamaño que tiene el panel en rox
panel-send-height = Alto
panel-send-scale = Escala
panel-send-scale-description = De 100 a 400 por ciento. El texto y todo lo que depende de él crecen dentro de la misma imagen, para que una letra enviada a 1920 por 1080 no quede diminuta
panel-send-too-large = Detenido: { $width } por { $height } píxeles supera el límite de { $max } por lado
panel-send-name-taken = Detenido: otros programas ocupan este nombre y los 99 siguientes
panel-send-device-lost = Detenido: se perdió el dispositivo gráfico. Apaga y vuelve a encender el envío para reiniciarlo
panel-send-no-texture = Detenido: rox no pudo crear la imagen que envía
panel-send-failed = Detenido: { $error }
panel-own-opacity = Opacidad de superficie propia
    .description = Dale a este panel su propia opacidad sobre el fondo en lugar de la de la aplicación
panel-surface-opacity = Opacidad de la superficie
panel-edge-fade = Desvanecer los bordes al desplazar
    .description = Desvanece el borde de una lista o cuadrícula donde hay más por recorrer
panel-edge-fade-size = Longitud del desvanecido
    .description = Cuánto se adentra el desvanecido desde el borde. En una lista corta, como mucho cerca de un tercio de su altura
panel-edge-fade-style = Estilo del desvanecido
    .description = Superposición pinta el color del panel sobre el borde. Elementos atenúa cada fila y mosaico por separado, y así el fondo de un panel translúcido queda libre. Automático usa Elementos en un panel translúcido
panel-edge-fade-style-auto = Automático
panel-edge-fade-style-overlay = Superposición
panel-edge-fade-style-items = Elementos
panel-text-shadow = Sombra del texto
    .description = Pone una sombra suave bajo el texto de este panel para que se lea sobre un fondo cargado
panel-shadow-strength = Intensidad de la sombra
    .description = Qué tan oscura es la sombra: baja para un velo tenue, alta para que el texto claro se lea sobre una imagen clara
panel-shadow-color = Color de la sombra
    .description = Qué color toma la sombra: el fondo del panel, negro o uno que elijas
panel-shadow-background = Fondo
panel-shadow-black = Negro
panel-shadow-custom-color = Color personalizado
    .description = El color de la sombra cuando el color de la sombra es Personalizado
panel-margin = Margen
    .description = Mete el panel hacia dentro de su celda, dejando que el fondo se vea por el hueco
panel-padding = Relleno
    .description = Espacio dentro del borde del panel, con su propio fondo
panel-rounding = Redondeo
    .description = Redondea las esquinas del panel contra el fondo
panel-border = Borde
    .description = Una línea alrededor del borde del panel, en el color del rol Borde; un lado a cero no dibuja ninguna
panel-font = Fuente
    .description = La tipografía del panel; el valor predeterminado sigue la fuente de la aplicación
panel-font-size = Tamaño de fuente
    .description = El tamaño del texto del panel respecto a la fuente de la aplicación; las filas escalan con él
panel-letter-case = Mayúsculas
    .description = Muestra el texto del panel en mayúsculas, salvo el que se escribe; la opción predeterminada sigue al grupo que lo contiene
panel-letter-case-default = Predeterminado
panel-letter-case-as-written = Como está escrito
panel-letter-case-upper = Todo en mayúsculas
panel-slider-rounding = Redondeo del deslizador
    .description = Redondea la pista y el botón de los deslizadores de este panel; restablecer sigue al espacio de trabajo
panel-slider-knob = Botón del deslizador
    .description = El tirador de los deslizadores de este panel; restablecer sigue al espacio de trabajo
panel-surface-shader = Shader de superficie
    .description = Ejecuta un shader WGSL sobre el cuerpo de este panel, por debajo del shader de pantalla de la aplicación
panel-run-when-idle = Seguir en reposo
    .description = Sigue dibujando fotogramas mientras el audio está en silencio. Desactivado, el shader se congela en su último fotograma y el panel no cuesta nada
panel-shader-is-scene = Este shader es una escena, así que cubre el cuerpo del panel en vez de dibujar encima. Vino de un paquete o de una configuración antigua; la lista de arriba solo ofrece shaders que dejan el panel legible.

## Shader picker and saving
shader-source = Origen
shader-pick-none = Ninguno
shader-reload = Recargar
shader-no-pipeline-title = Los shaders no funcionan en esta compilación
shader-run-when-idle-description = Sigue dibujando mientras el audio está en silencio. Desactivado, el shader se congela en su último fotograma y no usa tiempo de GPU
library-busy-loading = Cargando la biblioteca
library-busy-scanning = Escaneando
library-busy-removing = Quitando
library-busy-refreshing = Actualizando
library-busy-syncing = Sincronizando
library-busy-stopping = Deteniendo
library-busy-clearing-vectors = Borrando vectores
library-busy-clearing-tempos = Borrando tempos
library-busy-clearing-listens = Borrando escuchas
library-busy-scanning-progress = Escaneando { $done }/{ $total }
shader-no-pipeline-note = El backend gráfico de esta compilación no tiene canal de shaders, así que los shaders no pueden ejecutarse.
shader-unapproved-post = Este shader llegó con un espacio de trabajo y aún no se ha aprobado en este equipo
shader-edit-as-file = Editar como archivo
shader-make-private-copy = Hacer copia privada
shader-save-replace = Reemplazar
shader-save-to-workspace = Guardar en el espacio de trabajo
shader-save-replaces = Reemplaza el shader que este espacio de trabajo ya llama { $name }. Todos los paneles que usan ese nombre cambian con él
shader-save-adds = Lo añade a los shaders de este espacio de trabajo bajo { $name }. Cualquier panel puede usarlo, y editarlo los actualiza todos
shader-group-examples = Ejemplos
shader-group-this-workspace = Este espacio de trabajo
shader-group-scenes = Escenas
shader-group-workspace-scenes = Escenas del espacio de trabajo
shader-group-overlays = Superposiciones
shader-group-workspace-overlays = Superposiciones del espacio de trabajo

## Saving a panel preset
preset-save = Guardar preajuste
preset-save-name = Nombre del preajuste
preset-save-replaces = Reemplaza el preajuste que este espacio de trabajo ya llama { $name }
preset-save-hint-after = para guardar
preset-back-from = Vuelve a añadirlo desde
preset-back-add-panel = Añadir panel
preset-back-then = y luego
preset-back-presets = Preajustes
preset-back-tail = en cualquier menú de panel. Los preajustes son solo de este espacio de trabajo; otro no los tendrá.
preset-back-tail-global = en cualquier menú de panel. Los preajustes globales aparecen en todos los espacios de trabajo.
preset-group-builtin = Incluidos
preset-group-global = Globales
preset-group-workspace = Este espacio de trabajo
preset-group-other = De { $workspace }
preset-none-for-kind = Todavía no hay preajustes para este panel
preset-reset = Restablecer cambios
preset-save-scope = Guardar en
    .description = Los preajustes globales aparecen en todos los espacios de trabajo y llevan sus shaders consigo
preset-scope-workspace = Este espacio de trabajo
preset-scope-global = Global
preset-save-replaces-global = Reemplaza el preajuste global que ya se llama { $name }

## Keyboard hints
hint-press = Pulsa
hint-key-enter = Intro
hint-to-save = para guardar
hint-to-apply = para aplicar
hint-to-convert = para convertir
hint-to-repair = para reparar

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Guardar
dialog-apply = Aplicar
dialog-scan = Escanear
dialog-rescan = Volver a escanear

# Asked when a window with unsaved changes closes.
unsaved-title = Cambios sin guardar
unsaved-body = Si cierras esta ventana ahora, se pierden los cambios que hiciste en ella.
unsaved-discard = Descartar

## Settings: language
settings-language = Idioma
    .description = El idioma de la interfaz. Sistema compara con la lista del sistema operativo y recurre al inglés cuando no coincide nada
    .keywords = traducción idioma lengua configuración regional importar ftl
settings-language-system = (Idioma del sistema)
settings-language-search = Buscar idiomas
settings-language-imported = { $name } (importado)
settings-language-missing = { $language } (no disponible)
settings-language-import = Importar un idioma...
settings-language-get = Obtener idiomas
settings-language-imported-title = Idiomas importados
settings-language-count = { $done } de { $total } textos traducidos
settings-language-added = { $name } añadido
settings-language-added-part = { $done } de { $total } textos están traducidos. El resto está en inglés.
settings-language-left-out = { $count ->
    [one] { $count } texto del archivo no se puede usar.
   *[other] { $count } textos del archivo no se pueden usar.
}
settings-language-left-out-first = Línea { $line }, { $key }: { $reason }
settings-language-skipped = No se pudo cargar { $file }
settings-language-remove-body = Se elimina la copia que guarda rox. El archivo que importaste se queda donde está.
settings-language-remove-failed = No se pudo quitar { $file }: { $reason }
settings-language-too-large = El archivo ocupa más de { $mib } MB
settings-language-not-text = El archivo no es texto UTF-8
settings-language-character = La línea { $line } contiene un carácter que no se puede mostrar
settings-language-syntax = No se puede leer la línea { $line }: { $reason }
settings-language-deep = La línea { $line } tiene demasiadas partes una dentro de otra
settings-language-no-code = El archivo no dice en qué idioma está. Añádele un mensaje language-code, o ponle como nombre el código del idioma, por ejemplo sv.ftl.
settings-language-bad-code = "{ $code }" no es un código de idioma. Debería ser como sv o pt-BR.
settings-language-nothing = El archivo no tiene ninguno de los textos que usa rox
settings-language-why-variable = rox no tiene un valor para { $name } en este texto
settings-language-why-reference = remite a { $name }, que no está en el archivo
settings-language-why-loop = remite a sí mismo
settings-language-why-long = es demasiado largo
settings-language-why-function = usa la función { $name }, y rox no tiene ninguna
settings-language-why-character = contiene un carácter que no se puede mostrar
settings-language-why-number = contiene un número demasiado largo
settings-language-why-twice = está dos veces en el archivo
picker-no-matches = Sin coincidencias
command-palette-recent = Recientes
command-palette-unavailable = No disponible ahora
command-palette-change-shortcut = Cambiar el atajo
command-palette-hint = Intro para ejecutar, clic derecho para cambiar el atajo
command-palette-hint-step = Intro para elegir, Retroceso para volver
picker-icon-none = Ninguno
picker-icon-search = Buscar iconos
picker-font-default = Predeterminada
picker-font-search = Buscar fuentes
settings-search-no-matches = Nada coincide con "{ $text }"
settings-search-scope = Buscar solo en la página abierta

## Embed dialog
bookmark-new-title = Nuevo marcador
bookmark-edit-title = Editar marcador
bookmark-window-title = rox - { $verb }
bookmark-name = Nombre
bookmark-name-placeholder = Opcional, sin nombre se muestra la hora
bookmark-position = En { $time }
bookmark-color = Color
bookmark-color-accent = Acento del tema
bookmark-color-custom = Personalizado...
bookmark-color-red = Rojo
bookmark-color-orange = Naranja
bookmark-color-yellow = Amarillo
bookmark-color-green = Verde
bookmark-color-teal = Turquesa
bookmark-color-blue = Azul
bookmark-color-purple = Morado
bookmark-color-pink = Rosa
bookmark-save = Guardar
bookmark-hint-before = Pulsa
bookmark-hint-key = Intro
bookmark-hint-after = para guardar
bookmark-menu-play = Reproducir desde aquí
bookmark-menu-rename = Renombrar...
bookmark-menu-color = Color
bookmark-menu-move = Mover a la posición actual
bookmark-menu-remove = Quitar
bookmark-menu-remove-many = Quitar { $count } marcadores
bookmarks-remove-title = { $count ->
    [one] ¿Quitar 1 marcador?
   *[other] ¿Quitar { $count } marcadores?
}
bookmarks-remove-body = { $count ->
    [one] El marcador desaparece y su pista se queda en la biblioteca.
   *[other] Los marcadores desaparecen y sus pistas se quedan en la biblioteca.
}
bookmarks-title = Marcadores
bookmarks-empty = Aún no hay marcadores. Pulsa M mientras suena una pista para poner uno, o Mayús+M para darle nombre.
cue-menu-insert = Insertar punto aquí
cue-menu-bookmark = Añadir marcador aquí
cue-menu-remove = Quitar punto
position-bound-streaming = No disponible durante la emisión
bake-window-title = rox - Incrustar metadatos guardados
bake-title = Incrustar metadatos guardados
bake-intro = Escribe los metadatos guardados en los propios archivos, para que otro reproductor también los lea. No se recalcula nada.
bake-formats = Solo MP3, FLAC, Opus, WavPack, Monkey's Audio y Musepack; se omiten los demás formatos y las pistas de CUE
bake-source-lyrics = Letras
bake-source-gain = ReplayGain
bake-source-acoustic = Descripciones acústicas
bake-source-tempo = Tempo
bake-detail-nothing = no hay nada guardado que incrustar
bake-detail-only-skipped = { $skipped ->
    [one] nada que escribir, { $skipped } omitido
   *[other] nada que escribir, { $skipped } omitidos
}
bake-detail-writes = { $count ->
    [one] { $count } archivo por escribir
   *[other] { $count } archivos por escribir
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } archivo por escribir, { $skipped ->
        [one] { $skipped } omitido
       *[other] { $skipped } omitidos
    }
   *[other] { $count } archivos por escribir, { $skipped ->
        [one] { $skipped } omitido
       *[other] { $skipped } omitidos
    }
}
bake-error-read = No se pudo leer la biblioteca: { $error }
bake-survey-counting = Revisando la biblioteca
bake-survey-progress = Leyendo etiquetas, { $done } de { $total }
bake-nothing-to-embed = Nada que incrustar: los archivos ya tienen todo lo que rox guarda
bake-rewrites = { $count ->
    [one] Se reescribirá { $count } archivo
   *[other] Se reescribirán { $count } archivos
}
bake-hint-before = Pulsa
bake-hint-key = Intro
bake-hint-after = para incrustar
bake-embed = Incrustar
bake-cancel = Cancelar
bake-summary-files = { $count ->
    [one] 1 archivo
   *[other] { $count } archivos
}
bake-summary-updated = Actualización de { $files }
bake-summary-stopped = Detenido tras actualizar { $files }
bake-summary-skipped = { $count ->
    [one] , { $count } omitido
   *[other] , { $count } omitidos
}
bake-summary-failed = { $count ->
    [one] , { $count } falló
   *[other] , { $count } fallaron
}

## Arrange editors and header pieces
arrange-chip-tip = Clic derecho para configurar
arrange-shown = Visible
arrange-hidden = Oculto
tile-face-mosaic = Mosaico de carátulas
tile-face-tinted = Mosaico teñido
tile-face-gradient = Tarjeta de degradado
tile-face-color = Tarjeta de color
head-piece-artist = Artista
head-piece-album = Álbum
head-piece-year = Año
head-piece-original-year = Año original
head-piece-genre = Género
head-piece-quality = Calidad
head-piece-tracks = Pistas
head-piece-time = Duración
head-piece-spacer = Separador
head-piece-divider = Divisor
piece-action = Acción
piece-action-on = Se ejecuta con
piece-click = Clic
piece-click-tip = Clic: { $action }
piece-double-click = Doble clic
piece-double-click-tip = Doble clic: { $action }
piece-middle-click = Clic central
piece-middle-click-tip = Clic central: { $action }
piece-length-stretch = Extendido
piece-length-small = Pequeño
piece-length-medium = Mediano
piece-length-large = Grande
piece-length-bar = Barra
head-piece-art = Carátula
head-unknown = Desconocido
status-item-count = Cantidad
status-item-time = Duración
status-item-albums = Álbumes
status-item-artists = Artistas
status-item-plays = Reproducciones
volume-item-icon = Icono
volume-item-slider = Deslizador
volume-item-percent = Porcentaje

## Filter chips and search menus
filter-field-artist = Artista
filter-field-album-artist = Artista del álbum
filter-field-album = Álbum
filter-field-genre = Género
filter-field-source = Fuente
filter-field-year = Año
filter-field-folder = Carpeta
filter-field-comment = Comentario
filter-unknown = Desconocido
filter-clear = Borrar
query-show-search-box = Mostrar el campo de búsqueda
query-own-query = Consulta propia
query-shared-query = Consulta compartida
headers-off = Desactivados
headers-compact = Compactos
headers-expanded = Ampliados

## Panel context menu
panel-dock-back = Volver a acoplar
panel-pop-out = Sacar a ventana
panel-close = Cerrar
panel-reopen-nearby = { $panel } ha vuelto, tan cerca de su sitio como el diseño todavía permite
panel-reopen-home = El sitio anterior de { $panel } ya no existe, así que ha vuelto al diseño principal
panel-duplicate = Duplicar
panel-reveal-in-browser = Mostrar en el explorador de archivos
panel-move-to-trash = Mover a la papelera...
panel-play-next = Reproducir a continuación
panel-add-to-queue = Añadir a la cola
panel-add-to-playlist = Añadir a una lista
panel-filter-album = Filtrar por álbum
panel-filter-artist = Filtrar por artista
panel-show-album = Ver el álbum
panel-show-artist = Ver el artista
panel-show-genre = Ver el género
panel-remove-bookmarks = { $count ->
    [one] Quitar marcador
   *[other] Quitar { $count } marcadores
}
panel-favourite-add = Añadir a favoritos
panel-favourite-remove = Quitar de favoritos
panel-copy = Copiar
panel-copy-title = Copiar título
panel-copy-artist = Copiar artista
panel-copy-album = Copiar álbum
panel-copy-artist-album = Copiar artista y álbum
panel-copy-artist-title = Copiar artista y título
panel-copy-filename = Copiar nombre de archivo
panel-copy-path = Copiar ruta
panel-copy-link = Copiar enlace
panel-open-in-browser = Abrir en el navegador
panel-link-missing = No tiene página web
panel-link-failed = No se pudo obtener el enlace
plugin-action-run = Ejecutar
plugin-action-options-waiting = Preguntando al plugin
plugin-action-options-none = Nada que elegir
plugin-action-done = { $action } terminó
plugin-action-failed = { $action } falló
plugin-action-stopped = { $action } se detuvo
plugin-action-show-in-folder = Mostrar en la carpeta
plugin-action-open-link = Abrir enlace
plugin-action-by-client = { $action }, ejecutada por un cliente MCP
shader-pick-missing = { $name } (falta)
shader-pick-custom = Personalizado

## Shipped shader examples
shader-blurb-plasma = Color a la deriva sacado solo de sus uniforms, así que cuesta lo que un quad simple.
shader-blurb-trails = Emborrona su propio fotograma anterior, así que corre en la pasada de pantalla.
shader-blurb-sheen = Un viñeteado y un brillo errante, superposición transparente para un panel que ya dibuja.
shader-blurb-shadow = Una sombra proyectada por el propio texto y los controles del panel, leída de la captura de máscara.
shader-blurb-cover = La carátula de la pista en reproducción, con bandas sobre un baño de su propio color.
shader-blurb-badge = La carátula como una tarjeta pequeña en una esquina, con un slot para moverla de sitio.
shader-blurb-lamp = Una luz que sigue al cursor y reacciona a los clics, superposición transparente.
shader-blurb-cube = Un cubo de alambre dando vueltas en 3D falso, dibujado como luz aditiva.
shader-blurb-bloom = Orbes a la deriva con bloom a través de una segunda pasada a media resolución, la cadena en miniatura.
shader-blurb-tube = Repite el panel de debajo a través de una pantalla CRT curva, con líneas de barrido incluidas.

## Go-to modal

goto-placeholder = 1:23, 83 o 1:02:03
goto-nothing-playing = No se está reproduciendo nada
goto-target = Ir a { $time }
goto-unreadable = No es un tiempo
goto-hint-before = Pulsa
goto-hint-key = Intro
goto-hint-after = para ir

## Transport strip pieces
seek-item-elapsed = Transcurrido
seek-item-strip = Barra
seek-item-ending = Final
seek-item-duration = Duración
info-item-track-no = N.º de pista
info-item-title = Título
info-item-duration = Duración
info-item-next = Siguiente
info-item-queued = En cola
info-item-artist-scrobbles = Scrobbles del artista
info-item-track-scrobbles = Scrobbles de la pista
info-item-output = Salida
info-item-favourite = Favorito
info-item-rating = Valoración
playback-item-previous = Anterior
playback-item-seek-back = Retroceder
playback-item-play = Reproducir
playback-item-seek-forward = Avanzar
playback-item-next = Siguiente
playback-item-stop = Detener
playback-item-volume = Volumen
playback-item-loop = Repetir
playback-item-shuffle = Aleatorio
playback-item-continue = Continuar
playback-item-crossfade = Fundido encadenado
playback-item-speed = Velocidad
playback-item-random = Al azar
playback-item-stop-after = Parar después
playback-item-ab-repeat = Repetir A-B
playback-item-favourite = Favorito
playback-item-rating = Valoración
playback-sleep-15 = Parar después de 15 minutos
playback-sleep-30 = Parar después de 30 minutos
playback-sleep-60 = Parar después de una hora
playback-sleep-90 = Parar después de 90 minutos
playback-sleep-off = Sin temporizador
playback-sleep-off-remaining = Cancelar el temporizador (quedan { $minutes } min)
playback-sleep-tip = Temporizador de sueño
playback-sleep-tip-remaining = Temporizador, quedan { $minutes } min
menubar-button-tasks = Botón de tareas
menubar-button-sleep = Botón del temporizador
menubar-button-rescan = Botón de reescaneo
menubar-rescan-tip = Volver a escanear las carpetas de la biblioteca
menubar-stop-scan-tip = Detener el escaneo
menubar-design-mode-tip = Modo de diseño: añadir, ordenar y quitar paneles

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = { $count } indexadas
library-status-unchanged = { $count } sin cambios
library-status-untagged = { $count } sin etiquetas
library-status-removed = { $count } quitadas
library-status-unreachable = { $count ->
    [one] { $count } carpeta inaccesible
   *[other] { $count } carpetas inaccesibles
}
library-status-stopped-early = detenido antes de tiempo
library-status-updated = { $count } actualizadas
library-status-renamed = { $count } renombradas
library-status-cleared-vectors = Vectores borrados: { $count }
library-status-cleared-tempos = Tempos medidos borrados: { $count }
library-status-cleared-listens = Escuchas borradas: { $count }
library-error-open = No se pudo abrir la base de datos de la biblioteca: { $reason }
library-locked-waiting = Otro programa está usando la base de datos de la biblioteca. Esperando a que termine...
library-locked-gave-up = Otro programa mantuvo ocupada la base de datos de la biblioteca. Reinicia rox cuando quede libre.
library-error-set-aside = No se pudo apartar la base de datos de la biblioteca: { $reason }
library-damaged-title = No se puede leer la base de datos de la biblioteca
library-damaged-body = rox no puede leer la base de datos de la biblioteca. ¿Apartar el archivo, conservándolo, y reconstruir la biblioteca desde tus carpetas de música? Las etiquetas y valoraciones guardadas en tus archivos vuelven. Los contadores de reproducción, el historial, las listas, los marcadores y los análisis guardados solo en la base de datos, no.
library-damaged-yes = Apartar y reconstruir
library-error-genre-merge = No se pudo fusionar "{ $source }" en "{ $target }": { $reason }
library-error-genre-unmerge = No se pudo deshacer la fusión en "{ $target }": { $reason }
library-error-clear-vectors = No se pudieron borrar los vectores: { $reason }
library-error-clear-tempos = No se pudieron borrar los tempos medidos: { $reason }
library-error-clear-listens = No se pudo borrar el historial de escucha: { $reason }
library-error-link = No se pudieron vincular las pistas: { $reason }
library-error-unlink = No se pudieron desvincular las pistas: { $reason }
library-error-apart = No se pudieron actualizar los duplicados: { $reason }
library-error-original = No se pudo cambiar la grabación original: { $reason }
library-error-record-edit = Las etiquetas se guardaron, pero la biblioteca no pudo registrarlas: { $reason }
library-error-record-rename = Los archivos se renombraron, pero la biblioteca no pudo registrar los nombres nuevos: { $reason }
library-error-rate = No se pudo guardar la valoración en la biblioteca: { $reason }
library-error-load = No se pudo leer la biblioteca: { $reason }
library-error-favourite = { $count ->
    [one] No se pudo guardar el favorito: { $reason }
   *[other] No se pudieron guardar los favoritos: { $reason }
}
library-error-bookmark-save = No se pudo guardar el marcador: { $reason }
library-error-bookmark-remove = { $count ->
    [one] No se pudo quitar el marcador: { $reason }
   *[other] No se pudieron quitar los marcadores: { $reason }
}
library-error-playlist-create = No se pudo crear "{ $name }": { $reason }
library-error-playlist-rename = No se pudo cambiar el nombre de la lista a "{ $name }": { $reason }
library-error-playlist-rules = No se pudieron guardar las reglas de la lista: { $reason }
library-error-playlist-delete = No se pudo eliminar la lista: { $reason }
library-error-playlist-add = { $count ->
    [one] No se pudo añadir 1 pista a "{ $name }": { $reason }
   *[other] No se pudieron añadir { $count } pistas a "{ $name }": { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] No se pudo añadir 1 pista a la lista: { $reason }
   *[other] No se pudieron añadir { $count } pistas a la lista: { $reason }
}
library-error-playlist-place = Las pistas se añadieron a "{ $name }", pero no se pudieron colocar donde se soltaron: { $reason }
library-error-playlist-place-unnamed = Las pistas se añadieron, pero no se pudieron colocar donde se soltaron: { $reason }
library-error-playlist-move = No se pudieron mover las pistas de la lista: { $reason }
library-error-playlist-remove = { $count ->
    [one] No se pudo quitar la pista de la lista: { $reason }
   *[other] No se pudieron quitar { $count } pistas de la lista: { $reason }
}
library-error-playlist-import = No se pudo importar "{ $name }": { $reason }
library-error-playlist-undo = No se pudo deshacer el cambio en la lista: { $reason }
library-error-playlist-redo = No se pudo rehacer el cambio en la lista: { $reason }
library-error-playlist-folder-create = No se pudo crear la carpeta "{ $name }": { $reason }
library-error-playlist-folder-rename = No se pudo cambiar el nombre de la carpeta a "{ $name }": { $reason }
library-error-playlist-folder-delete = No se pudo eliminar la carpeta: { $reason }
library-error-playlist-folder-file = No se pudo mover a la carpeta: { $reason }
library-error-station-save = { $count ->
    [one] No se pudo guardar la emisora: { $reason }
   *[other] No se pudieron guardar { $count } emisoras: { $reason }
}
library-error-station-remove = { $count ->
    [one] No se pudo quitar la emisora: { $reason }
   *[other] No se pudieron quitar { $count } emisoras: { $reason }
}
library-reason-disk-full = el disco está lleno
library-reason-read-only = no se puede escribir en la carpeta de la biblioteca
library-reason-damaged = el archivo de la biblioteca está dañado
library-reason-busy = la biblioteca estaba ocupada
library-error-repeated = { $line } ({ $count ->
    [one] { $count } vez
   *[other] { $count } veces
})
player-error-device-lost = salida de audio: dispositivo perdido
player-error-output = salida de audio: { $reason }
player-error-output-stuck = La salida de audio no respondió en { $secs } s. Revisa tu dispositivo de sonido y vuelve a iniciar la reproducción.
sources-error-no-server = no hay ningún servidor configurado
sources-error-sync-running = ya hay una sincronización en curso
lastfm-auth-needs-key = introduce primero una clave de API y un secreto
plugin-radio-empty = la radio volvió vacía
job-nothing-to-measure = no queda nada por medir
job-nothing-decodable = nada decodificable
job-nothing-to-romanize = no queda nada por romanizar
discord-unknown-track = Pista desconocida
discord-unknown-artist = Artista desconocido
discord-button-lastfm = Ver en Last.fm
discord-button-youtube = Buscar en YouTube
settings-library-acoustic-extractor-installed = El integrado no necesita descarga y describe timbre y ritmo. { $model } oye más y es el modelo que ofrece la página Modelos ML. Al cambiar, la biblioteca se vuelve a describir con el nuevo
settings-library-acoustic-extractor-none = El integrado no necesita descarga y describe timbre y ritmo. No hay ningún modelo instalado, así que aún no hay a qué cambiar: descarga { $model }, o elige un archivo de pesos propio, en la página Modelos ML
settings-library-watch-over-limit = Desactivado: esta biblioteca abarca { $dirs } carpetas y cada una necesita una vigilancia de archivos de Linux, más de las { $limit } que la app toma del presupuesto compartido del sistema. Vuelve a escanear a mano para incorporar los cambios
settings-storage-vectors-known = { $model }, { $dim } valores por pista. Borrar devuelve el espacio, y volver a tener las descripciones supone una pasada entera por la biblioteca
settings-storage-vectors-orphaned = { $dim } valores por pista, de un modelo que rox no escribe. Borrarlos no hace perder nada.
settings-mlmodels-custom-description = { $path }. { $dim } valores por pista, guardados bajo { $id }, así sus vectores nunca se mezclan con los del catálogo

## Custom button states

button-state-playback = Reproducción
button-state-playback-playing = En reproducción
button-state-playback-paused = En pausa
button-state-repeat = Repetir
button-state-repeat-off = Desactivado
button-state-repeat-all = Cola
button-state-repeat-one = Pista
button-state-shuffle = Orden aleatorio
button-state-shuffle-random = Al azar
button-state-shuffle-similar = Parecido
button-state-shuffle-albums = Álbumes
button-state-keep-groupings = Mantener juntas las agrupaciones
button-state-keep-groupings-off = Desactivado
button-state-keep-groupings-on = Activado
button-state-shuffling = Aleatorio
button-state-shuffling-on = Activado
button-state-shuffling-off = Desactivado
button-state-mute = Silenciar
button-state-mute-muted = Silenciado
button-state-mute-unmuted = Con sonido
button-state-stop-after = Parar después de la pista
button-state-stop-after-armed = Armado
button-state-stop-after-off = Desactivado
button-state-ab-repeat = Repetir A-B
button-state-ab-repeat-off = Sin marcas
button-state-ab-repeat-a-set = A marcado
button-state-ab-repeat-looping = Repitiendo
button-state-continuation = Seguir reproduciendo
button-state-continuation-off = Desactivado
button-state-continuation-continue = Lista abajo
button-state-continuation-weighted = Primero lo nunca puesto
button-state-stop = Detener
button-state-stop-active = Algo cargado
button-state-stop-idle = Nada cargado
button-state-crossfade = Fundido encadenado
button-state-crossfade-off = Desactivado
button-state-crossfade-on = Activado
button-state-crossfade-albums = Fundido dentro de los álbumes
button-state-crossfade-albums-off = Desactivado
button-state-crossfade-albums-on = Activado
button-state-speed = Velocidad
button-state-speed-normal = Normal
button-state-speed-changed = Cambiada
button-state-speed-at = Velocidad elegida
button-state-speed-at-inactive = Desactivada
button-state-speed-at-active = Activada
button-state-keep-pitch = Mantener el tono
button-state-keep-pitch-off = Desactivado
button-state-keep-pitch-on = Activado
button-state-pitch = Tono
button-state-pitch-normal = Normal
button-state-pitch-changed = Cambiado
button-state-sleep = Temporizador de sueño
button-state-sleep-armed = Armado
button-state-sleep-off = Desactivado
button-state-eq = Ecualizador
button-state-eq-on = Activado
button-state-eq-off = Desactivado
button-state-exclusive-output = Salida exclusiva
button-state-exclusive-output-on = Activado
button-state-exclusive-output-off = Desactivado
button-state-replaygain = ReplayGain
button-state-replaygain-off = Desactivado
button-state-replaygain-track = Pista
button-state-replaygain-album = Álbum

button-state-theme = Tema
button-state-theme-dark = Oscuro
button-state-theme-light = Claro
button-state-design-mode = Modo de diseño
button-state-design-mode-on = Activado
button-state-design-mode-off = Desactivado
button-state-resize-lock = Bloqueo del tamaño de los paneles
button-state-resize-lock-locked = Bloqueado
button-state-resize-lock-unlocked = Desbloqueado
button-state-menubar = Barra de menús
button-state-menubar-shown = Visible
button-state-menubar-hidden = Oculta
button-state-decorations = Decoraciones del sistema
button-state-decorations-on = Activado
button-state-decorations-off = Desactivado
button-state-art-theming = Color de la canción
button-state-art-theming-on = Activado
button-state-art-theming-off = Desactivado
button-state-quit-to-tray = Quedarse en la bandeja
button-state-quit-to-tray-on = Activado
button-state-quit-to-tray-off = Desactivado
button-state-double-size = Tamaño doble
button-state-double-size-on = Activado
button-state-double-size-off = Desactivado
button-state-seams = Juntas entre paneles
button-state-seams-on = Activado
button-state-seams-off = Desactivado
button-state-readings = Lecturas de los nombres
button-state-readings-on = Activado
button-state-readings-off = Desactivado
button-state-scrobbling = Scrobbling
button-state-scrobbling-on = Activado
button-state-scrobbling-off = Desactivado
button-state-discord = Presencia en Discord
button-state-discord-on = Activado
button-state-discord-off = Desactivado
button-state-broadcast = Emisión por Icecast
button-state-broadcast-on = Activado
button-state-broadcast-off = Desactivado
button-state-capture = Captura de canciones
button-state-capture-on = Activado
button-state-capture-off = Desactivado
button-state-favourite = Favorito
button-state-favourite-on = Favorito
button-state-favourite-half = Favorito en un solo lado
button-state-favourite-off = No es favorito
button-state-favourite-none = Nada que marcar
button-state-mini = Disposición mini
button-state-mini-mini = Mini
button-state-mini-primary = Principal
button-state-layout = Disposición
button-state-layout-inactive = No visible
button-state-layout-active = Visible
button-state-layout-missing = Falta
button-state-view = Vista/pestaña
button-state-view-inactive = No visible
button-state-view-active = Visible
button-state-watch-folders = Vigilar carpetas
button-state-watch-folders-on = Activado
button-state-watch-folders-off = Desactivado
button-state-post-shader = Shader de superposición
button-state-post-shader-on = Activado
button-state-post-shader-off = Desactivado
button-state-backdrop-shader = Shader de fondo
button-state-backdrop-shader-on = Activado
button-state-backdrop-shader-off = Desactivado
button-state-backdrop-all-windows = Fondo en todas las ventanas
button-state-backdrop-all-windows-on = Activado
button-state-backdrop-all-windows-off = Desactivado
button-state-milkdrop-backdrop = Fondo Milkdrop
button-state-milkdrop-backdrop-on = Activado
button-state-milkdrop-backdrop-off = Desactivado
button-state-milkdrop-hard-cuts = Cortes duros de Milkdrop
button-state-milkdrop-hard-cuts-on = Activado
button-state-milkdrop-hard-cuts-off = Desactivado
button-state-milkdrop-lock = Bloqueo del preset de Milkdrop
button-state-milkdrop-lock-locked = Bloqueado
button-state-milkdrop-lock-unlocked = Desbloqueado

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Controles propios
panel-title-custom-controls = Controles propios
panel-controls-unconfigured = Aún sin configurar

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Botones
button-editor-section-layout = Disposición
    .description = Los botones de la tira, en orden. Todos empiezan en la bandeja de abajo, y arrastrar uno de vuelta lo quita de la tira sin borrarlo.
button-editor-add = Añadir botón
button-editor-empty = Aún no hay botones. Añade uno y elige qué hace.
button-editor-unnamed = Sin comando
button-editor-action = Comando
    .description = Lo que hace un clic en este botón.
button-editor-action-none = Elige un comando
button-editor-action-search = Buscar comandos
button-editor-action-empty = Sin coincidencias
button-editor-layout = Disposición
    .description = La disposición a la que cambia un clic. Un clic mientras se ve vuelve a la disposición principal.
button-editor-layout-none = Elige una disposición
button-layout-leave = Volver desde { $name }
button-layout-missing = Este espacio de trabajo no tiene una disposición llamada { $name }
button-layout-unset = Aún no hay disposición elegida
controls-show-as = Mostrar como
    .description = Una fila de iconos o una lista con un nombre y un estado en cada línea
controls-show-as-list = Lista
controls-show-as-row = Fila
controls-slider-speed = Deslizador de velocidad
controls-slider-pitch = Deslizador de tono
controls-slider-volume = Deslizador de volumen
button-editor-view = Vista/pestaña
    .description = Lo que muestra un clic. Primero se busca una vista de la Navegación con ese nombre y después un panel en una pestaña, un cajón, una ventana emergente o una diapositiva.
button-editor-view-none = Elige una vista o pestaña
button-editor-jump-view-description = La vista o pestaña que se muestra antes del salto, para que la pista que suena aparezca ahí. Sin ella, saltan todas las listas de la ventana y no cambia nada más.
button-editor-jump-view-none = Mantener la vista actual
button-view-missing = Nada en esta ventana se llama { $name }
button-editor-speed = Velocidad
    .description = La velocidad a la que se reproduce tras un clic.
button-editor-speed-none = Elige una velocidad
button-editor-plugin-action = Acción de plugin
    .description = Qué acción de plugin ejecuta un clic. Una acción de pista se aplica a la pista que suena
button-editor-plugin-action-none = Elige una acción
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = Ningún plugin en ejecución ofrece { $name }
plugin-button-needs-track = { $action } necesita que suene una pista del plugin
button-editor-state = Sigue
    .description = El estado del reproductor que siguen el icono, el color y el tooltip de este botón.
button-editor-state-none = Nada
button-editor-case-always = Siempre
button-editor-preview = Vista previa
button-editor-icon = Icono
button-editor-color = Color
button-editor-tip = Tooltip
button-editor-tip-placeholder = Lo que dice al pasar el puntero

## Dock chrome
dock-empty-tab = Pestaña vacía
dock-unnamed = Sin nombre
dock-tiles = Mosaicos
dock-zoom-in = Acercar
dock-zoom-out = Alejar
dock-collapse = Contraer
dock-expand = Expandir

## Shader picker notes
shader-note-empty = Elige un ejemplo para empezar, o apunta rox a un archivo .wgsl con una etapa de fragmento que defina fs_user(uv)
shader-note-missing = { $name } ya no está en los shaders de este espacio de trabajo, así que no se pinta nada. Elige otra cosa aquí y este panel tendrá un origen propio.
shader-note-shared = Compartido en este espacio de trabajo. Editarlo actualiza todas las superficies que lo usan.
shader-note-file = { $path }. Lo que guardas se recarga mientras el shader dibuja, y el código queda guardado dentro de las disposiciones y los paquetes, así que sigue funcionando en una máquina que nunca tuvo el archivo.
shader-note-custom = Este código está guardado dentro de su disposición o paquete, sin ningún archivo detrás. Editar como archivo lo vuelca fuera y recoge lo que guardes.

## Panel pages and shared sides
panel-page-layout = Disposición
panel-page-view = Vista
panel-page-content = Contenido
panel-page-source = Origen
panel-page-bindings = Enlaces
panel-page-emitters = Emisores
panel-page-forces = Fuerzas
panel-page-scene = Escena
side-left = Izquierda
side-right = Derecha
genre-face-mosaic = Mosaico
genre-face-tinted = Teñido
genre-face-gradient = Degradado
genre-face-color = Color

## Library panel
panel-title-library = Biblioteca
library-play = Reproducir
library-play-album = Reproducir el álbum
library-play-group = Reproducir el grupo
library-play-tracks = Reproducir { $count } pistas
library-play-similar = Reproducir algo parecido
library-filter-by-album = Filtrar por álbum
library-filter-by-artist = Filtrar por artista
library-jump-to-playing = Ir a lo que suena
library-menu-display = Presentación
library-collapse-all = Contraer todo
library-expand-all = Expandir todo
library-disc = Disco { $number }
album-page-missing = No está en la biblioteca
album-page-no-album = Sin álbum
album-page-shuffle = Aleatorio
genre-page-years-all = Ver todos los años
genre-page-years = { $from } a { $to }
genre-page-through-years = Reproducir a través de los años
genre-page-undated = { $count ->
    [one] { $count } pista no tiene año
   *[other] { $count } pistas no tienen año
}
genre-page-more = Ver más
genre-page-fewer = Ver menos
genre-page-related = Géneros relacionados
genre-page-empty = Ninguna pista de la biblioteca tiene este género.
genre-page-queue-some = Añadir { $count } de { $total } a la cola
library-empty-title = Abre una carpeta de música
library-empty-note = Se escanea a la biblioteca (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = No se encontró música en las carpetas de la biblioteca. Haz clic para añadir otra
library-unopened-title = No se pudo abrir la biblioteca
library-unopened-reason = Motivo: { $reason }
library-unopened-note = Reinicia rox para volver a intentarlo. El error también está en el registro
library-selection-empty = Nada seleccionado
library-selection-empty-note = Elige un álbum, un artista o un género para ver aquí sus canciones
library-wait-loading = Cargando la biblioteca
library-wait-listing = Buscando archivos de música
library-wait-reading = Leídos { $done } de { $total } archivos
library-wait-stopping = Deteniendo el escaneo
library-headers = Encabezados
    .description = Encabezados sobre cada grupo de pistas; al ordenar se mueven grupos enteros
library-group-by = Agrupar por
    .description = Por qué agrupan las pistas los encabezados
library-header-row = Fila de encabezado
    .description = Qué muestran los encabezados de una fila, de izquierda a derecha; un separador o un divisor parte los lados
library-header-lines = Líneas del encabezado
    .description = Las filas del bloque, de arriba abajo; una línea vacía desaparece
library-follow-description = Desplázate a la fila que suena cada vez que cambia la pista
library-select-description = Selecciona la fila que suena y desplázate a ella cada vez que cambia la pista. Justo después de desplazar la lista solo la selecciona
library-resume-description = Vuelve a la fila que suena cuando dejas de navegar
library-smooth-description = Deslízate hasta la fila en vez de saltar
library-columns = Columnas
    .description = Qué columnas se ven; arrastra los encabezados en el panel para reordenarlas y ajustar su ancho
column-group-basics = Básicos
column-group-sort-names = Nombres de orden
column-group-release = Lanzamiento
column-group-classical = Clásica
column-group-credits = Créditos
column-group-file = Archivo
column-group-stats = Estadísticas
column-group-online = En línea
column-group-custom = Etiquetas personalizadas
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Encabezados de columna
    .description = La fila de encabezados ordenables sobre la lista; ocúltala y las columnas conservan su orden y su ancho
library-column-rename = Renombrar...
library-column-rename-reset = Restablecer nombre
library-column-rename-name = Encabezado
library-column-rename-note = Se muestra en lugar del encabezado integrado; vacío lo devuelve, y un solo espacio deja el encabezado en blanco
library-column-rename-window-title = rox - Renombrar { $column }
library-column-fill = Llenar el ancho
library-sort-on-click = Ordenar al hacer clic
    .description = Ordena al hacer clic en cualquier parte del encabezado en vez de en su icono; reordenar una columna pasa a pedir Alt y arrastrar
library-group-search-results = Agrupar resultados de búsqueda
    .description = Mantiene los encabezados de grupo actuales durante la búsqueda; desactívalo para mostrar las pistas coincidentes como una lista plana
library-compact-plays = Reproducciones compactas
    .description = La columna de reproducciones como un número pequeño con un guion al lado
source-icon = Icono de la fuente
    .description = Muestra tras el título el icono del plugin o servidor del que viene la pista. Los archivos locales no llevan icono
library-line-height = Altura de línea
    .description = Una línea de encabezado; el bloque y su carátula crecen con ella, al margen de las filas de pista
library-text-size = Tamaño del texto
    .description = El texto de las líneas de encabezado, al margen de la altura de línea, para que la carátula crezca sola
library-flush-background = Fondo a ras
    .description = Coloca los encabezados sobre el fondo de la lista en vez del tono elevado; el color de la canción los mueve juntos
library-gap-above = Espacio arriba
    .description = Recortado de la parte alta del bloque; la lista se ve a través, y las líneas se aprietan para caber
library-gap-below = Espacio abajo
    .description = Lo mismo debajo del bloque, antes de sus pistas
library-section-rows = Filas
library-row-height = Altura de fila
    .description = Las filas de pista; el texto las acompaña, y ambos escalan con la fuente de la aplicación
library-row-spacing = Espaciado de filas
    .description = Altura extra que llena cada fila; aire sin agrandar el texto
library-stripes = Resaltado alterno
    .description = Tiñe una fila de pista sí y otra no para que una lista larga se lea de un vistazo
library-row-borders = Líneas de fila
    .description = La línea fina bajo cada fila de pista
library-art-description = El mosaico de los encabezados ampliados: la carátula, el retrato del artista o la cara del género. Es tan alto como el encabezado, así que su tamaño lo fijan las líneas de encabezado de la página Disposición y la altura de línea
library-art-rounding = Redondeo de la carátula
    .description = Redondea las esquinas de la carátula
library-art-position = Posición de la carátula
    .description = En qué lado del bloque se coloca el mosaico de los encabezados ampliados
library-art-margin = Margen de la carátula
    .description = Mete el mosaico hacia dentro; es tan alto como las líneas del encabezado, que fija la altura de línea
library-circular-portraits = Retratos circulares
    .description = Agrupado por artista, redondea los mosaicos hasta el círculo completo del muro en vez de usar el mando de redondeo
library-genre-face = Cara del género
    .description = Agrupado por género, qué muestra el mosaico: las carátulas, las carátulas bañadas en el color del género, o una tarjeta de color bajo su geometría
library-preset-compact = Compacto
library-preset-showcase = Escaparate
library-preset-dj = DJ
library-preset-tagging = Etiquetado
library-preset-audiophile = Audiófilo

## Stations panel

stations-title = Emisoras
stations-play = Reproducir
stations-play-count = Reproducir { $count } emisoras
stations-remove = Quitar
stations-remove-count = Quitar { $count } emisoras
stations-remove-title = { $count ->
    [one] ¿Quitar 1 emisora?
   *[other] ¿Quitar { $count } emisoras?
}
stations-remove-body = { $count ->
    [one] La emisora sale de la biblioteca hasta que vuelvas a añadir su URL.
   *[other] Las emisoras salen de la biblioteca hasta que vuelvas a añadir sus URL.
}
stations-find = Buscar emisoras...
stations-manage = Gestionar emisoras...
stations-import = Importar emisoras...
stations-import-empty = Ese archivo no contiene ninguna URL de flujo
stations-not-a-stream = Las emisoras se escuchan por http o https; eso no es una URL de flujo
stations-checking = Comprobando el flujo
stations-is-hls = Eso es una lista de segmentos HLS; rox reproduce un flujo continuo
stations-is-a-playlist = Eso es una lista de emisoras; léela con Importar emisoras
stations-not-audio = Esa URL responde con { $kind }, no con audio
stations-added-unchecked = Añadida sin comprobar: el flujo no respondió ({ $reason })
stations-empty-title = Aún no hay emisoras
stations-empty = Busca una en el directorio, o lleva tu lista en los ajustes.
stations-on-air = En el aire
stations-clocks = Tiempo en esta canción y en esta emisora
stations-homepage = Abrir la web
stations-copy-url = Copiar URL del flujo
stations-copy-url-count = Copiar { $count } URL de flujo

## Station directory

directory-window-title = Directorio de emisoras
directory-placeholder = Buscar emisoras en radio-browser.info
directory-search = Buscar en el directorio
directory-add = Añadir
directory-add-play = Añadir y reproducir
directory-added = Ya está en tus emisoras
directory-searching = Buscando en radio-browser.info
directory-none = Nada en radio-browser.info coincide con "{ $text }"
directory-failed = radio-browser.info no respondió: { $reason }
directory-bitrate = { $kbps } kbps

## Album grid panel
panel-title-album-grid = Cuadrícula de álbumes
grid-menu-scroll = Desplazamiento
order-key-artist = Artista
order-key-album = Álbum
order-key-track-number = Número de pista
order-key-release-date = Fecha de lanzamiento
order-key-added = Fecha de incorporación
order-key-last-played = Última reproducción
order-key-modified = Fecha de modificación
order-key-intake = Fecha de llegada
order-key-plays = Reproducciones
order-key-rating = Valoración
order-key-length = Duración
order-key-tracks = Pistas
order-key-albums = Álbumes
order-key-file-name = Nombre de archivo
order-then = { $first }, luego { $second }
order-section = Orden
order-sort-by = Ordenar por
    .description = El orden en que este panel muestra sus elementos; con encabezados, el orden de los grupos
order-sort-groups-by = Ordenar grupos por
order-sort-tracks-by = Ordenar pistas por
order-first-in-list = Primero en la lista
order-settings = Ajustes de orden
order-reset = Restablecer orden
order-turn-tip = Invertir el orden
order-pick-tip = Elegir un orden
order-saved = Órdenes guardados
order-as-listed = Como se lista
order-fields = Campos
order-apply-note = Aplicar a todos, en Ajustes > Biblioteca, escribe un orden en cada panel que lista lo mismo que este, incluido este. Se escribe una vez, y el orden de cada panel sigue siendo suyo.
order-kind-tracks = Pistas
order-kind-albums = Álbumes
order-kind-artists = Artistas
order-kind-genres = Géneros
order-kind-years = Años
order-kind-original-years = Años originales
order-kind-composers = Compositores
order-kind-release-type = Tipos de lanzamiento
order-kind-label = Sellos
order-kind-media = Soportes
order-kind-release-country = Países de lanzamiento
order-kind-work = Obras
order-kind-grouping = Agrupaciones
order-kind-conductor = Directores
order-kind-lyricist = Letristas
order-kind-arranger = Arreglistas
order-kind-remixer = Remezcladores
order-saved-intro = Un orden guardado aquí se ofrece en todas las listas de orden de su tipo. El panel que lo toma se queda con su propia copia, así que cambiar o eliminar un orden guardado no cambia ningún panel. Un orden a mano lo lee de aquí cada panel ordenado por él, así que un cambio se ve en todos.
order-saved-none = No hay órdenes guardados
order-new = Orden nuevo
order-editing = Editando { $name }
order-start-from = Partir de
order-unused = Sin usar
order-ascending = Ascendente
order-descending = Descendente
order-name = Nombre
order-apply-all = Aplicar a todos
order-apply-title = ¿Aplicar "{ $order }" a todos?
order-apply-body = El orden se escribe en cada panel que tiene este tipo de lista, también en las disposiciones guardadas. Un panel Biblioteca guarda un orden para cada tipo de lista que puede mostrar, así que todos lo reciben. Los órdenes que esos paneles tenían para este tipo no se conservan.
order-apply-kind = Lista: { $kind }
order-apply-open = Paneles en pantalla: { $count }
order-apply-stored = Paneles en disposiciones que no están abiertas: { $count }
order-apply-none = Ningún panel en pantalla ni en una disposición tiene una lista de este tipo
order-delete-body = Esto elimina el orden guardado y deja cada panel como está.
order-delete-by-hand-body = Esto elimina el orden y los nombres que contiene. Cada panel ordenado por él vuelve a ordenarse por nombre.
order-by-hand = A mano
order-by-fields = Por campos
order-by-hand-names = { $count ->
    [one] { $count } nombre
   *[other] { $count } nombres
}
order-by-hand-intro = Ordena un panel Artistas por este orden y luego arrastra un artista sobre otro para ponerlo en ese lugar. Los artistas sin lugar siguen por orden de nombre.
order-by-hand-hint = Arrastra un artista sobre otro para ponerlo en ese lugar
order-by-hand-missing = No está en la biblioteca
order-by-hand-take-out = Quitar de "{ $order }"
order-button = Botón de orden
    .description = Muestra el botón de orden en la cabecera del panel; el orden se aplica igualmente
grid-letter-rail = Barra de salto
    .description = Iniciales, años o estrellas en el borde del muro, según el orden; un clic salta al comienzo de esa marca
grid-vertical-scroll = Desplazamiento vertical
grid-horizontal-scroll = Desplazamiento horizontal
grid-jump-to-playing = Ir a lo que suena
grid-library-empty = La biblioteca está vacía
grid-play-albums = Reproducir { $count } álbumes
grid-vertical-layout = Disposición vertical
    .description = Desplaza el muro arriba y abajo, con las filas llenando el ancho; desactivado se desplaza a izquierda y derecha, con las columnas llenando la altura
grid-follow-description = Desplázate al álbum que suena cada vez que cambia la pista
grid-select-description = Selecciona el álbum que suena y desplázate a él cada vez que cambia la pista, para que una lista que sigue la selección lo muestre. Justo después de desplazar la cuadrícula solo lo selecciona
grid-resume-description = Vuelve al álbum que suena cuando dejas de navegar
grid-smooth-description = Deslízate hasta el álbum en vez de saltar
grid-section-dimming = Atenuación
grid-section-tiles = Mosaicos
grid-dim-while-playing = Atenuar durante la reproducción
    .description = Apaga todas las carátulas salvo la del álbum que suena; al pasar el cursor un mosaico vuelve a encenderse
grid-dim-amount = Intensidad
    .description = Cuánto se apagan las demás carátulas; al 100% desaparecen
grid-desaturate = Desaturar durante la reproducción
    .description = Pasa a escala de grises todas las carátulas salvo la del álbum que suena; al pasar el cursor vuelve el color de un mosaico
grid-animated = Reproduce la carátula animada del álbum que está bajo el puntero, o del seleccionado, desde la carpeta del álbum, como cover.gif, cover.webp o cover.mp4
grid-always = Siempre
    .description = Mantén las carátulas atrás incluso cuando no suena nada; solo el mosaico bajo el cursor se ve entero
grid-show-titles = Mostrar títulos
    .description = Escribe el álbum y el artista bajo cada carátula en vez de solo al pasar el cursor
grid-source-icon-description = Muestra tras el título el icono del plugin o servidor del que viene el álbum. Los álbumes locales y los de varias fuentes no llevan icono
grid-title-alignment = Alineación de títulos
    .description = Alinea los pies de foto bajo sus carátulas
grid-tile-size = Tamaño del mosaico
    .description = El lado más largo de los mosaicos de carátula; las columnas reparten el ancho del panel por igual
grid-gap = Separación
    .description = Espacio entre las carátulas; cero las junta borde con borde
grid-art-rounding-description = Redondea las esquinas de cada carátula; al 100% es un círculo
grid-preset-spotlight = Foco
grid-preset-compact = Compacto
grid-preset-browse = Explorar
grid-preset-shelf = Estante
grid-preset-new-arrivals = Novedades

## Settings: sidebar pages
settings-window-title = rox - Ajustes
settings-page-appearance = Apariencia
settings-page-application = Aplicación
settings-page-audio = Audio
settings-page-integrations = Integraciones
settings-page-keymap = Atajos de teclado
settings-page-layout = Disposición
settings-page-library = Biblioteca
settings-page-mcp = MCP
settings-page-playback = Reproducción
settings-page-plugins = Plugins
settings-page-providers = Proveedores
settings-page-radio = Radio
settings-page-renderers = Renderizadores
settings-page-shader = Shader
settings-page-storage = Almacenamiento
settings-page-workspace = Espacio de trabajo

## Settings: appearance
settings-appearance-backdrop-all-windows = Todas las ventanas
    .description = Pon fondo también a las ventanas secundarias: ajustes, editores, diálogos, paneles sacados a ventana. Desactivado deja el fondo y la transparencia solo en las ventanas del espacio de trabajo
settings-appearance-backdrop-strength = Intensidad del fondo
    .description = Con cuánta fuerza se ve el fondo de carátula detrás de ellas
settings-appearance-milkdrop-beat-sensitivity = Sensibilidad al beat
    .description = Con qué facilidad projectM cuenta algo como beat. Una mezcla suave necesita más que una fuerte
settings-appearance-milkdrop-color = Colores
    .description = Preset conserva los colores del archivo. Paleta los vuelve a pintar con el acento y el resalte del tema, y con los colores de la carátula si hay tematización por canción. Carátula los vuelve a pintar con los colores de la carátula en reproducción, con o sin tematización por canción
settings-appearance-milkdrop-duration = Duración del preset
    .description = Cuánto se mantiene un preset antes de que aparezca el siguiente
settings-appearance-milkdrop-enabled = Fondo Milkdrop
    .description = Ejecutar una visualización Milkdrop detrás de toda la app mientras suena música
settings-appearance-milkdrop-error-title = El fondo Milkdrop no pudo arrancar
settings-appearance-milkdrop-fade-duration = Duración del fundido
    .description = Cuánto dura el fundido, de salida al pausar o parar y de entrada al reproducir
settings-appearance-milkdrop-flip-horizontal = Voltear horizontalmente
    .description = Refleja el visual de izquierda a derecha
settings-appearance-milkdrop-flip-vertical = Voltear verticalmente
    .description = Refleja el visual de arriba abajo
settings-appearance-milkdrop-fps = Fotogramas máximos
    .description = Lo que busca el hilo de render. 30 reduce a la mitad lo que cuesta leer cada fotograma, y un fondo desenfocado rara vez necesita más
settings-appearance-milkdrop-ground = Fondo
    .description = Tema pone el visual sobre el fondo del tema y lo imprime como tinta en el tema claro. Oscuro conserva el fondo oscuro del preset, sea cual sea el tema
settings-appearance-milkdrop-hard-cuts = Cortes duros
    .description = Dejar que un beat lo bastante fuerte corte directo al siguiente preset
settings-appearance-milkdrop-idle = En reposo
    .description = Qué hace el visual mientras la reproducción está en pausa o detenida. Mantener deja el último fotograma detrás de la app. Fundir lo lleva al fondo de la portada y lo trae de vuelta al reproducir
settings-appearance-milkdrop-locked = Bloquear preset
    .description = Quedarse en el preset actual, entre pistas y reinicios
settings-appearance-milkdrop-preset = Preset
    .description = Qué preset muestra el fondo. Funciona sin reproducción y vuelve tras un reinicio
settings-appearance-milkdrop-rotation = Rotación
    .description = Qué presets recorren Siguiente, Anterior y el cambio por tiempo
settings-appearance-milkdrop-scale = Escala de renderizado
    .description = A qué fracción de la resolución de la ventana se renderiza la visualización. Menos cuesta menos; un fondo tan suave rara vez necesita más
settings-appearance-milkdrop-strength = Intensidad
    .description = Hasta dónde llega la visualización sobre la carátula desenfocada
settings-appearance-renderer-all-windows = Todas las ventanas
    .description = Dibujarlo también detrás de los paneles sacados a ventana, los ajustes y los diálogos. Cada ventana ejecuta su propia copia del renderizador, y cada copia cuesta tanto como la primera
settings-appearance-renderer-enabled = Fondo de renderizador
    .description = Que un renderizador dibuje detrás de toda la app. Mientras se ve, la ventana dibuja cada fotograma, como con el fondo Milkdrop
settings-appearance-renderer-renderer = Renderizador
    .description = El programa que dibuja el fondo
settings-appearance-renderer-strength = Intensidad
    .description = Con cuánta fuerza la imagen del renderizador cubre el fondo de la carátula
settings-appearance-border = Borde
    .description = Una línea alrededor del borde de cada panel, en el color del rol Borde; un lado a cero no dibuja ninguna
settings-appearance-chrome-side = Lado de los botones de ventana
    .description = En qué extremo de la barra de título propia de rox van los botones; se dibuja donde el compositor no decora la ventana y en las ventanas secundarias sin marco
settings-appearance-chrome-side-left = Izquierda
settings-appearance-chrome-side-right = Derecha
settings-appearance-chrome-style = Estilo de los botones de ventana
    .description = Cómo se dibujan los botones de la barra de título propia de rox; se dibuja donde el compositor no decora la ventana y en las ventanas secundarias sin marco
settings-appearance-cjk-fonts-note = El texto en japonés, chino o coreano de tu biblioteca prueba todas las fuentes instaladas una por una. Eso ralentiza el desplazamiento y lo dibuja con una fuente de reemplazo. Instala las fuentes Noto Sans CJK estáticas: noto-fonts-cjk-sans-static en NixOS, google-noto-sans-cjk-fonts en Fedora, noto-fonts-cjk en Arch, fonts-noto-cjk en Debian.
settings-appearance-cjk-fonts-title = No hay una fuente CJK de peso normal
settings-appearance-colors-locked-note = El color de la canción está activado, así que la pista en reproducción manda sobre estos colores y la exportación los guarda. Desactívalo arriba para editarlos
settings-appearance-design-mode = Modo de diseño
    .description = Añade, mueve y quita paneles en la ventana. Desactivado bloquea la disposición; la página Disposición sigue editándola
    .keywords = editar disposición reordenar bloquear
settings-appearance-font = Fuente
    .description = La tipografía de toda la aplicación; los paneles pueden sustituirla en sus propios ajustes
settings-appearance-display-font = Fuente de titulares
    .description = La tipografía de los titulares grandes y las cifras, como en Líneas de tiempo
    .keywords = tipografía familia texto
settings-appearance-font-size = Tamaño de fuente
    .description = El tamaño base desde el que escala el texto de cada panel; los controles y los iconos mantienen su tamaño
settings-appearance-hide-menubar = Ocultar la barra de menús
    .description = Oculta la barra de menús y muéstrala sobre el dock mientras mantienes pulsado Alt. Pulsa Alt dos veces para dejarla visible
settings-appearance-library-totals = Totales de la biblioteca
    .description = Qué muestra la barra de menús sobre la biblioteca. Haz clic derecho en el número para cambiarlo allí
settings-appearance-inverse-from-dark = Invertir desde el tema oscuro
settings-appearance-inverse-from-light = Invertir desde el tema claro
settings-appearance-keep-theme = Mantener el tema
    .description = Mantén el tema activo aunque el brillo de una carátula lo haría cambiar; el color de la canción sigue tiñendo
settings-appearance-margin = Margen
    .description = Mete cada panel hacia dentro de su celda; un panel puede sustituirlo en sus propios ajustes
settings-appearance-os-decorations = Decoraciones del sistema
    .description = La barra de título y los bordes del sistema en las ventanas principales; desactivadas, todo recae en los controles de ventana y los paneles con ancla de arrastre
settings-appearance-window-background = Fondo de la ventana
    .description = Qué hay detrás del fondo de carátula y de las superficies: el color del tema, el escritorio o el escritorio desenfocado. La opacidad de las superficies y la intensidad del fondo deciden cuánto se ve. Esmerilado se ve como Transparente donde el sistema no puede desenfocar
settings-appearance-window-background-clear = Transparente
settings-appearance-window-background-frosted = Esmerilado
settings-appearance-window-background-solid = Sólido
settings-appearance-window-rounding = Redondeo de las ventanas
    .description = Redondea las esquinas de todas las ventanas cuyo marco dibuja rox; las que tocan el borde de la pantalla siguen rectas
settings-appearance-toast-place = Posición de los avisos
    .description = Dónde aparecen los mensajes de rox en una ventana
settings-appearance-bare-child-windows = Ventanas secundarias sin marco
    .description = Con las decoraciones del sistema desactivadas, los ajustes, los editores y los paneles desacoplados también pierden el marco del sistema y dibujan la barra de título propia de rox; el borde de redimensión se les aplica igual
settings-appearance-child-titlebar = Barra de título de las ventanas secundarias
    .description = La barra de título que rox dibuja en las ventanas secundarias sin marco; desactivada, se quedan sin nada alrededor y el atajo Cerrar la ventana las cierra
settings-appearance-padding = Relleno
    .description = Espacio dentro del borde de cada panel, con su propio fondo
settings-appearance-palette-export = Exportar
settings-appearance-palette-import = Importar
settings-appearance-panel-seams = Juntas entre paneles
    .description = La línea fina entre mosaicos de panel; desactivada deja los tiradores de redimensión invisibles pero igual de arrastrables
settings-appearance-resize-border = Borde de redimensión
    .description = Redimensionar las ventanas principales arrastrando sus bordes; solo se aplica con las decoraciones del sistema desactivadas, y al apagarlo el ajuste a bordes y Win+flecha quedan como la forma de redimensionar
settings-appearance-rounding = Redondeo
    .description = Redondea las esquinas de cada panel contra el fondo
settings-group-album-art = Carátula
settings-group-edges = Bordes y espaciado
settings-group-sliders = Deslizadores
settings-group-presets = Preajustes
settings-group-beat = Respuesta al ritmo
settings-group-performance = Rendimiento
settings-group-look = Aspecto
settings-group-device = Dispositivo
settings-group-format = Formato
settings-group-updates = Actualizaciones
settings-appearance-section-colors = Colores
settings-appearance-section-frame = Marco
settings-appearance-section-interface = Interfaz
settings-appearance-section-window = Ventana
settings-appearance-section-milkdrop = Fondo Milkdrop
settings-appearance-section-renderer = Fondo de renderizador
settings-appearance-section-theming = Coloreado
settings-appearance-section-transparency = Transparencia
settings-appearance-section-typography = Tipografía
settings-appearance-slider-knob = Botón del deslizador
    .description = El tirador de cada deslizador; desactivado, solo la pista rellena muestra el valor
settings-appearance-slider-rounding = Redondeo de deslizadores
    .description = Redondea las esquinas de la pista y el botón de cada deslizador; 0 las deja rectas
settings-appearance-song-theming = Color de la canción
    .description = Tiñe la paleta y pon de fondo la carátula de la pista en reproducción
settings-appearance-song-tint = Tinte de la canción
    .description = Hasta dónde llega el color de la carátula con Color de la canción activado: toda la paleta, o un leve tinte en superficies y bordes con el acento en el color de la carátula, que deja el texto como lo tiene el aspecto
settings-appearance-song-tint-palette = Toda la paleta
settings-appearance-song-tint-surfaces = Superficies y acento
settings-appearance-surface-opacity = Opacidad de las superficies
    .description = Cuán opacas se ven las superficies de la aplicación sobre el fondo. Las ventanas secundarias como Ajustes conservan al menos un 75 %, igual que la barra de menús oculta mientras se muestra
settings-appearance-theme = Tema
    .description = La paleta que dibuja la aplicación y la que apunta el editor de color de abajo; Sistema sigue la preferencia clara u oscura del sistema operativo
settings-appearance-theme-dark = Oscuro
settings-appearance-theme-light = Claro
settings-appearance-theme-system = Sistema
settings-appearance-ui-scale = Escala de la interfaz
    .description = Qué tan grande se dibuja todo en las ventanas principales, incluidos el texto y los menús. Espacio de trabajo usa el tamaño que este pide; Ajustes, los editores y las demás ventanas se quedan al 100 %
settings-appearance-ui-scale-workspace = Espacio de trabajo
settings-appearance-default-ui-scale = Escala de la interfaz del espacio de trabajo
    .description = El tamaño que pide este espacio de trabajo. Se guarda y se exporta con él, y se aplica mientras Escala de la interfaz esté en Espacio de trabajo
settings-appearance-workspace-icons = Iconos del espacio de trabajo
    .description = Dibuja los iconos que trae un espacio de trabajo en lugar de los integrados; desactivado deja los integrados en todas partes

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Base
palette-group-surfaces = Superficies
palette-group-tints = Tonos
palette-group-ink = Primer plano
palette-role-accent = Acento
palette-role-accent-hover = Acento al pasar
palette-role-highlight = Resalte
palette-role-border = Borde
palette-role-border-light = Borde claro
palette-role-text-bright = Texto brillante
palette-role-text-on-accent = Texto sobre acento
palette-role-bg-root = Fondo
palette-role-bg-panel = Panel
palette-role-bg-elevated = Elevado
palette-role-bg-header = Encabezado
palette-role-bg-menubar = Barra de menús
palette-role-bg-menu = Menú
palette-role-bg-control = Control
palette-role-bg-menu-hover = Menú al pasar
palette-role-bg-control-active = Control activo
palette-role-bg-control-hover = Control al pasar
palette-role-bg-input = Campo de entrada
palette-role-bg-toolbar = Barra de herramientas
palette-role-text = Texto
palette-role-text-secondary = Secundario
palette-role-text-dim = Atenuado
palette-role-text-muted = Apagado
palette-role-text-faint = Tenue
palette-role-gridline = Línea de rejilla

## Settings: application
settings-application-refresh-shipped-workspaces = Actualizar los espacios de trabajo incluidos
    .description = Cuando rox se actualiza, un aspecto de uno de sus espacios de trabajo toma la nueva versión de lo que no cambiaste: diseños, colores, ajustes, shaders y archivos. Lo que cambiaste se queda, y el tamaño de las ventanas nunca se mueve
settings-application-check-updates = Buscar actualizaciones
    .description = Busca una versión más nueva de rox y de lo instalado desde los complementos una vez al día cuando arranca rox; la ventana Acerca de comprueba al momento de todas formas
settings-application-prerelease-updates = Incluir versiones candidatas
    .description = Ofrecer también las versiones candidatas, los adelantos publicados antes de una versión para probarla; una compilación candidata ve la siguiente de todas formas
settings-application-download-updates = Descargar actualizaciones
    .description = Cuando una comprobación encuentra una versión más nueva, la descarga y la deja lista en segundo plano; el siguiente arranque la ejecuta
settings-application-enable-ai = Activar funciones de IA
    .description = Deja que las herramientas de IA hablen con rox: añade soporte MCP y las descargas de modelos de ML, con sus páginas en la barra lateral.
settings-application-enable-ctl = Activar rox ctl
    .description = Responde a rox ctl, la herramienta para desarrolladores que maneja un rox en marcha desde una terminal. Lo comprueba en cada orden, así que mientras esté apagado cada orden recibe el rechazo con su motivo
settings-application-lock-panel-resize = Bloquear el tamaño de los paneles
    .description = Las divisiones de panel solo se redimensionan con el modo de diseño activado, para que un arrastre cerca de una junta no descoloque una disposición terminada
settings-application-menu-entry = Entrada en el menú de aplicaciones
    .description = Una entrada de lanzador y las asociaciones de archivos para este AppImage, siempre apuntando a donde esté el archivo
settings-application-portable-copying = Copiando datos
settings-application-portable-mode = Modo portátil
    .description = Guarda los ajustes, la biblioteca y las cachés en una carpeta rox-data junto al ejecutable, para que el reproductor viaje con sus datos. Desactivarlo vuelve a la carpeta del sistema y deja rox-data donde está
settings-application-portable-not-writable = No se puede escribir en la carpeta de la aplicación
settings-application-portable-restart-note = Se aplica en el siguiente arranque; esta ejecución sigue con su carpeta actual
settings-application-remain-in-tray = Quedarse en la bandeja
    .description = Mantén la música sonando cuando se cierra la última ventana, con el icono de la bandeja (el dock en macOS) como forma de volver
settings-application-remain-in-tray-unavailable = Este escritorio no muestra iconos de bandeja ahora mismo, así que cerrar la última ventana cerrará rox
settings-application-mini-on-top = Reproductor mini siempre encima
    .description = Mantén la ventana sobre las demás mientras está en la disposición mini. Es el mismo fijado que pone ahí el botón de fijar de los controles de ventana
settings-application-track-notifications = Notificaciones de pista
    .description = Muestra una notificación con el título, el artista y la portada cuando empieza una pista nueva. No aparece ninguna mientras una ventana de rox tiene el foco
settings-application-track-notifications-blocked = Las notificaciones de rox están desactivadas en los ajustes del sistema, así que no aparecerá ninguna hasta que las permitas allí
settings-application-section-ai = IA
settings-application-section-control-socket = Socket de control
settings-application-section-data = Datos
settings-application-section-desktop = Escritorio
settings-application-section-startup = Arranque
settings-application-section-search = Búsqueda
settings-application-section-window = Ventana
settings-application-socket-path = Ruta del socket
    .description = La interfaz de máquina de rox mientras corre: JSON-RPC sobre un socket local, atado a esta carpeta de datos. El proxy rox-mcp atiende con ella a los clientes MCP

## Settings: audio
settings-audio-broadcast-bitrate = Tasa de bits
    .description = Lo que gasta el codificador MP3 por segundo de emisión
settings-audio-broadcast-enable = Emitir a Icecast
    .description = Empuja lo que rox reproduce a un servidor icecast como cliente de origen, codificado a MP3. El punto de montaje, los oyentes y la cara de red son todos de icecast; rox solo conecta hacia fuera, y un servidor inalcanzable nunca toca la reproducción local
settings-audio-broadcast-host-placeholder = servidor icecast
settings-audio-broadcast-login = Credenciales de origen
    .description = Las credenciales de origen de icecast, el usuario y la contraseña que nombra su configuración
settings-audio-broadcast-mount = Punto de montaje
    .description = El punto de montaje al que sintonizan los oyentes, y el nombre de emisión que anuncia
settings-audio-broadcast-name-placeholder = Nombre de la emisión
settings-audio-broadcast-password-placeholder = Contraseña de origen
settings-audio-broadcast-server = Servidor
    .description = El servidor y el puerto de icecast
settings-audio-broadcast-tls = Conexión cifrada
    .description = Envía las credenciales de origen y la emisión por TLS. El puerto debe ser uno en el que icecast acepte TLS, y el certificado debe coincidir con el servidor y venir de una autoridad pública; si no, rox no se conecta. Desactivado, las credenciales y la emisión salen sin cifrar
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Fundido encadenado
    .description = Cuánto se solapa una pista con la siguiente. El fundido está pensado para el modo aleatorio y los saltos, así que las fronteras propias de un álbum quedan intactas salvo que la fila de abajo diga otra cosa. Cero lo desactiva
    .keywords = sin huecos solape transición fundido
settings-audio-equalizer-note = Diez bandas de octava sobre la salida. Se abre en su propia ventana, porque se trabaja mientras suena la música en vez de ajustarse una sola vez
settings-audio-exclusive-mode = Modo exclusivo
    .description = Reclama el dispositivo solo para rox y hazlo funcionar a la frecuencia del propio archivo donde el hardware la acepte; desactivado comparte el mezclador del sistema con todo lo demás del escritorio
settings-audio-fade-inside-albums = Fundir dentro de los álbumes
    .description = Solapa también las pistas que pertenecen al mismo disco. Desactivado deja los empalmes propios de un disco exactamente como se masterizaron, que es donde más importa la reproducción sin huecos
settings-audio-open-equalizer = Abrir el ecualizador
settings-audio-output-buffer = Búfer
    .description = Cuánto audio guarda la tarjeta de una vez. Más corto reacciona antes y chasquea antes en una máquina ocupada; más largo es más seguro y más perezoso
settings-audio-output-buffer-default = Predeterminado (10 ms)
settings-audio-output-device = Dispositivo
    .description-default = El predeterminado del sistema sigue lo que tenga configurado el escritorio
    .description-linux = El modo exclusivo reclama una tarjeta directamente al kernel, así que la lista son tarjetas de sonido y no las salidas del escritorio. Bluetooth y otros dispositivos del servidor de sonido no tienen tarjeta que reclamar y solo aparecen con el modo exclusivo desactivado
    .description-other = El modo exclusivo toma el dispositivo solo para rox, así que nada más del escritorio puede sonar por él hasta que lo desactives
settings-audio-output-device-system-default = Predeterminado del sistema
settings-audio-output-experimental-badge = Experimental
settings-audio-output-experimental-tooltip = El backend exclusivo de esta plataforma está escrito a partir de su contrato de audio documentado, pero los desarrolladores nunca lo han ejecutado en hardware real. Debería reclamar el dispositivo o volver al modo compartido con un motivo, nunca quedarse mudo. Si se porta mal, desactívalo y cuenta qué pasó con el botón que hay junto a este distintivo.
settings-audio-output-format = Formato
    .description = Lo que rox le entrega a la tarjeta. Una tarjeta que no acepte la elección usa el formato más ancho que tenga, y el estado de abajo muestra cuál
settings-audio-output-format-f32 = Coma flotante de 32 bits
settings-audio-output-format-s16 = Entero de 16 bits
settings-audio-output-format-s32 = Entero de 32 bits
settings-audio-output-format-widest = El más ancho disponible
settings-audio-output-issue-tooltip = Cuenta cómo se comportó el modo exclusivo en esta máquina. Abre un issue en GitHub con la plataforma y el flujo negociado ya rellenados.
settings-audio-output-mode-exclusive = Exclusivo
settings-audio-output-mode-shared = Compartido
settings-audio-output-not-built = No compilado para esta plataforma
settings-audio-output-rate-follow = Seguir el archivo
settings-audio-output-sample-rate = Frecuencia de muestreo
    .description = Seguirla reabre el dispositivo con la frecuencia propia de cada archivo, lo que cuesta un hueco en una frontera donde la frecuencia cambia; fijar una frecuencia no paga eso nunca y remuestrea todo lo que no encaje
settings-audio-output-status-error-hint = Elige otro dispositivo, o desactiva el modo exclusivo
settings-audio-output-status-error-title = Sin salida
settings-audio-output-status-idle-hint = Pon una pista para ver el formato que aceptó el dispositivo
settings-audio-output-status-idle-title = No suena nada
settings-audio-replaygain-level-by = Nivelar por
    .description = Reproduce cada pista con la sonoridad que midieron sus etiquetas ReplayGain, para que el modo aleatorio deje de saltar entre masterizaciones. Pista nivela cada archivo por su cuenta; Álbum usa la ganancia del disco en todas sus pistas, lo que deja los pasajes suaves y fuertes de un álbum donde los pusieron
    .keywords = normalización sonoridad nivelado volumen
settings-audio-replaygain-measure-missing-button = Medir lo que falta
settings-audio-replaygain-measure-new = Medir archivos nuevos
    .description = Mide cada archivo que añade el vigilante una vez asentada la sincronización, y guarda las ganancias donde apunte Guardar las ganancias medidas. Al activarlo se ofrece medir primero los archivos que aún faltan. Después solo ve lo que llega nuevo
settings-audio-replaygain-measuring-progress = Midiendo { $done } de { $total }
settings-audio-replaygain-measuring-start = Midiendo: calculando lo que falta
settings-audio-replaygain-mode-album = Álbum
settings-audio-replaygain-mode-off = Desactivado
settings-audio-replaygain-mode-track = Pista
settings-audio-replaygain-preamp = Preamplificación
    .description = Se suma a cada ganancia etiquetada. La referencia de ReplayGain queda por debajo de donde se cortan los discos modernos, así que una biblioteca nivelada suena más floja que la misma biblioteca en crudo; aquí es donde eso vuelve. Un realce nunca satura: el pico etiquetado lo limita
settings-audio-replaygain-save = Guardar las ganancias medidas
    .description = Dónde deja sus números la pasada de medición. La base de datos de la biblioteca deja tus archivos intactos; las etiquetas ponen los mismos valores donde los lee cualquier otro reproductor, a costa de reescribir los archivos de audio
settings-audio-replaygain-status-measured = { $total ->
    [one] La única pista escaneada tiene una ganancia con la que nivelar, y rox midió { $measured }
   *[other] Las { $total } pistas escaneadas tienen una ganancia con la que nivelar, y rox midió { $measured }
}
settings-audio-replaygain-status-tagged = { $total ->
    [one] La única pista escaneada tiene etiquetas ReplayGain
   *[other] Las { $total } pistas escaneadas tienen etiquetas ReplayGain
}
settings-audio-replaygain-untagged = Archivos sin etiquetar
    .description = Con qué ganancia suena un archivo sin etiquetas ReplayGain. Nadie lo midió, así que esto es una suposición que hace las veces de medida. Déjalo en cero y las pistas sin etiquetar sonarán como siempre
settings-audio-replaygain-status-none = Ninguna de las { $total } pistas escaneadas tiene un ReplayGain con el que nivelar. Medir las que faltan las analiza y guarda los valores
settings-audio-replaygain-status-partial = { $covered } de { $total } pistas escaneadas tienen una ganancia con la que nivelar, { $measured } de ellas medidas por rox. Las otras { $missing } suenan con el ajuste para pistas sin etiqueta
settings-audio-section-broadcast = Emisión
settings-audio-section-equalizer = Ecualizador
settings-audio-section-output = Salida
settings-audio-section-listening = Escucha
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Transporte
    .description = Arranca y para sin salir de esta página, porque sus ajustes se juzgan de oído
settings-audio-volume-boost = Refuerzo de volumen
    .description = Deja que el volumen pase del 100 %, hasta el 200 %. Por encima del 100 % las pistas fuertes pueden distorsionar, porque nada contiene el nivel

## Settings: integrations
settings-integrations-discord-enable = Activar Rich Presence
    .description = Muestra la actividad de rox en Discord mientras suena la música
settings-integrations-discord-art-intro = Discord no puede mostrar imágenes de este equipo, así que la carátula de la tarjeta se busca en línea a partir de las etiquetas de la pista, con los servicios de Proveedores, Carátulas. Puede no coincidir con la de rox. Sin una coincidencia cercana, o con todos los servicios apagados, la tarjeta muestra el icono de rox
settings-integrations-discord-first-line = Primera línea
    .description = La primera línea de la tarjeta, debajo de rox, y lo que la lista de miembros repite por defecto
settings-integrations-discord-hover-line = Tooltip de la portada
    .description = El texto detrás de la portada, al pasar el puntero. Vacío deja la portada sin tooltip
settings-integrations-discord-line-off = Vacía, así que la tarjeta deja esta línea fuera
settings-integrations-discord-line-preview = Vista previa: { $line }
settings-integrations-discord-second-line = Segunda línea
    .description = La segunda línea de la tarjeta. Déjala vacía para quitarla de la tarjeta
settings-integrations-discord-show-lastfm = Mostrar el botón de Last.fm
    .description = Incluye un botón 'Ver en Last.fm' en el estado de Discord
settings-integrations-discord-show-youtube = Mostrar el botón de YouTube
    .description = Incluye un botón 'Buscar en YouTube' en el estado de Discord
settings-integrations-discord-status-line = Línea de estado
    .description = Lo que Discord muestra junto a tu nombre en la lista de miembros
settings-integrations-discord-status-line-app = Nombre de la app
settings-integrations-discord-status-line-first = Primera línea
settings-integrations-discord-status-line-second = Segunda línea
settings-integrations-ffmpeg-binary = Binario de FFmpeg
    .description = Qué ffmpeg hace las conversiones; déjalo vacío para usar una compilación en la carpeta de datos de rox, luego Carpetas de programas, el PATH y el que descargó rox
settings-integrations-ffmpeg-downloaded = Descargado por rox, { $size } en disco
settings-integrations-ffmpeg-fail-note = Para convertir archivos y reproducir carátulas de vídeo hace falta un ffmpeg que funcione
settings-integrations-ffmpeg-fail-title = Este ffmpeg no se ejecutó
settings-integrations-ffmpeg-missing-note = Hace falta para convertir archivos y reproducir carátulas de vídeo. Instala ffmpeg, apunta la ruta a un binario o configúralo aquí.
settings-integrations-ffmpeg-missing-note-flatpak = Hace falta para convertir archivos y reproducir carátulas de vídeo. Configúralo aquí o deja una compilación estática de ffmpeg en la carpeta de datos de rox; una instalada en el sistema no puede ejecutarse dentro del sandbox.
settings-integrations-ffmpeg-missing-title = No se encontró un ffmpeg que funcione
settings-integrations-ffmpeg-ok-note = ffmpeg funciona. Convertir está disponible.
settings-integrations-ffmpeg-reveal = Mostrar carpeta de datos
settings-integrations-ffmpeg-test = Probar
settings-integrations-lastfm-api-key-row = Clave de API
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } corazón
   *[other] { $n } corazones
}
settings-integrations-lastfm-import-loved = Importar pistas favoritas
settings-integrations-lastfm-import-plays = Importar reproducciones
    .description = Rellenar reproducciones e historial de escuchas desde tus scrobbles de Last.fm
settings-integrations-lastfm-import-plays-button = Importar reproducciones
settings-integrations-lastfm-intro-builtin = Conecta tu cuenta de Last.fm: autoriza rox en el navegador y las pistas reproducidas se scrobblean allí
settings-integrations-lastfm-intro-custom = Esta compilación no trae identidad de api, así que el scrobbling necesita tu propia cuenta de api (Last.fm/api/account/create); pega su clave y su secreto compartido, y luego conecta
settings-integrations-lastfm-key-placeholder = Clave de API
settings-integrations-lastfm-love-failed = El último falló: { $error }
settings-integrations-lastfm-love-pending = { $hearts } esperando a enviarse
settings-integrations-lastfm-love-pending-failed = { $hearts } esperando a enviarse, último intento: { $error }
settings-integrations-lastfm-secret-placeholder = Secreto compartido
settings-integrations-lastfm-secret-row = Secreto compartido
settings-integrations-lastfm-status-elsewhere = Conectado en otra instalación de rox; cada una autoriza con su propia identidad de api, así que conecta también esta
settings-integrations-librefm-intro = Conecta tu cuenta de Libre.fm: autoriza rox en el navegador y las pistas reproducidas se scrobblean allí en cuanto cruzan el umbral
settings-integrations-listenbrainz-api-url = URL de la API
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Obtener token
settings-integrations-listenbrainz-intro = Pega el token de usuario de listenbrainz.org/settings. Las escuchas se envían en cuanto una pista cruza el umbral de scrobble.
settings-integrations-listenbrainz-token-placeholder = Token
settings-integrations-listenbrainz-token-row = Token de usuario
settings-integrations-love-favourites = Marcar favoritos en Last.fm
    .description = Refleja los corazones en Last.fm como pistas favoritas; quitar un corazón también lo quita allí
settings-integrations-scrobble-connect = Conectar
settings-integrations-scrobble-disconnect = Desconectar
settings-integrations-scrobble-finish-connecting = Terminar de conectar
settings-integrations-scrobble-failed-session = no se pudo confirmar el inicio de sesión: { $reason }
settings-integrations-scrobble-failed-token = no se pudo obtener un token de inicio de sesión: { $reason }
settings-integrations-scrobble-reply-missing = la respuesta no traía { $field }
settings-integrations-scrobble-reconnect = Reconectar
settings-integrations-scrobble-status-checking = Comprobando el token
settings-integrations-scrobble-status-confirming = Confirmando...
settings-integrations-scrobble-status-connected = Conectado como { $username }
settings-integrations-scrobble-status-failed = Falló la conexión: { $error }
settings-integrations-scrobble-status-invalid = { $service } rechazó ese token
settings-integrations-scrobble-status-not-connected = Sin conectar
settings-integrations-scrobble-status-rejected = { $service } rechazó la sesión y se descartó. Vuelve a conectar para seguir scrobbleando
settings-integrations-scrobble-status-requesting = Pidiendo un token...
settings-integrations-scrobble-status-waiting = Autoriza rox en el navegador y luego termina de conectar
settings-integrations-scrobble-threshold = Umbral de scrobble
    .description = Cuánto tiene que sonar una pista antes de scrobblearse, en todos los servicios conectados; la barra de posición y la forma de onda pueden marcarlo
settings-integrations-scrobble-tracks = Scrobblear pistas
    .description = Envía las pistas reproducidas a todos los servicios conectados en cuanto cruzan el umbral
settings-integrations-scrobble-working = Trabajando...
settings-integrations-section-conversion = Conversión
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Scrobbling
settings-integrations-subsonic-connect = Conectar
settings-integrations-subsonic-credentials = Acceso
    .description = La cuenta en el servidor; la contraseña se guarda en accounts.json, nunca en settings.json
settings-integrations-subsonic-name = Nombre
    .description = Cómo llama rox a este servidor; mientras esté vacío, la dirección ocupa su lugar
settings-integrations-subsonic-name-placeholder = Casa
settings-integrations-subsonic-new = Servidor nuevo
settings-integrations-subsonic-password-placeholder = Contraseña
settings-integrations-subsonic-remove = Quitar servidor
    .description = Olvida el acceso a este servidor y borra sus pistas de la biblioteca; desactivarlo las conserva, ocultas
settings-integrations-subsonic-server = Servidor
    .description = La dirección del servidor con http:// o https://, y sin /rest al final
settings-integrations-subsonic-status-failed = No se pudo contactar con el servidor: { $error }
settings-integrations-subsonic-status-ok = Conectado a { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } pista, última sincronización el { $date }
   *[other] { $n } pistas, última sincronización el { $date }
}
settings-integrations-subsonic-sync-failed = Falló la sincronización: { $error }
settings-integrations-subsonic-sync-never = Sin sincronizar todavía
settings-integrations-subsonic-sync-now = Sincronizar ahora
    .description = Pregunta al servidor qué tiene y ajusta la biblioteca a eso; las pistas que ya no aparecen se quitan
settings-integrations-subsonic-syncing = Sincronizando el álbum { $done } de { $total }
settings-integrations-subsonic-url-placeholder = https://musica.example.com
settings-integrations-subsonic-use = Usar este servidor
    .description = Lee su biblioteca y reproduce desde ahí; desactivado, sus pistas se quedan en la biblioteca, ocultas
settings-integrations-subsonic-user-placeholder = Usuario
settings-integrations-subsonic-report-plays = Informar de reproducciones
    .description = Dice al servidor qué suena y cuenta allí una reproducción cuando una pista pasa el umbral de scrobble; solo mientras Scrobblear pistas está activado
settings-integrations-subsonic-sync-at-launch = Sincronizar al iniciar
    .description = Ajusta la biblioteca a este servidor cada vez que rox arranca; apagado, solo lo hace Sincronizar ahora

## Settings: keymap
settings-keymap-clash = { $chord } también es { $other }; solo uno de los dos se disparará
settings-keymap-drag-cancel = Cancelar un arrastre
    .description = El panel se queda donde estaba, sin mover nada
settings-keymap-drag-panel = Mover un panel
    .description = Con el modo de diseño activado, pulsa en cualquier punto de un panel y arrástralo a otro sitio
settings-keymap-drag-tab = Mover una pestaña
    .description = Con el modo de diseño activado, arrastra un panel por su pestaña
settings-keymap-global = Asignar una tecla que también funcione en otras aplicaciones
settings-keymap-global-recording = Pulsa una combinación o una tecla F
settings-keymap-global-refused = { $chord } no está disponible. Puede que otra aplicación lo use.
settings-keymap-global-unavailable = Este escritorio no ofrece atajos globales a las aplicaciones
settings-keymap-not-bound = Sin asignar
settings-keymap-recording = Pulsa las teclas
settings-keymap-recording-held = Mantén teclas modificadoras o pulsa un atajo
settings-keymap-restore = Restaurar
settings-keymap-restore-all = Restaurar todas las combinaciones
    .description = Devuelve cada comando a las teclas con las que viene de fábrica, incluidos los que esta compilación ya no tiene en una fila
settings-keymap-section-defaults = Predeterminados
settings-keymap-section-dragging = Arrastrar paneles
settings-keymap-undo = Deshacer
settings-keymap-undo-last = Deshacer el último restablecimiento
    .description = Recupera las combinaciones que descartó el último restablecimiento, de una fila o de todas

## Settings: library
settings-library-acoustic-all-described = { $total ->
    [one] La única pista escaneada está descrita por { $label }
   *[other] Las { $total } pistas escaneadas están descritas por { $label }
}
settings-library-acoustic-auto = Describir archivos nuevos
    .description = Describe cada archivo que añade el vigilante una vez asentada la sincronización. Desactivado, los archivos nuevos esperan a Analizar lo que falta. Al activarlo se ofrece analizar primero los archivos que aún faltan. Después solo ve lo que llega nuevo
settings-library-acoustic-enable = Describir cómo suenan las pistas
    .description = Averigua a qué suena cada pista, para que la biblioteca pueda encontrar música parecida a lo que está sonando. Todo corre en esta máquina, y describir una biblioteca grande lleva un rato
    .keywords = parecido sonido huella describir
settings-library-acoustic-extractor = Extractor
settings-library-acoustic-extractor-model = Modelo
settings-library-acoustic-fallback = Analizando
settings-library-acoustic-partial = { $label } describe { $done } de { $total } pistas escaneadas. Analizar lo que falta se ocupa del resto
settings-library-acoustic-progress = { $running } va por { $done } de { $total }
settings-library-acoustic-progress-start = { $running }: calculando lo que falta
settings-library-acoustic-save = Guardar las descripciones
    .description = Dónde van las descripciones. La base de datos sola deja tus archivos intactos. Las etiquetas también escriben una copia en cada archivo, que sobrevive a una biblioteca reconstruida o a un cambio de máquina, a costa de reescribir el audio. Las etiquetas funcionan en MP3, FLAC, Opus, WavPack, Monkey's Audio y Musepack; los demás formatos se quedan con la copia de la base de datos
settings-library-add-folder = Carpeta...
settings-library-add-subsonic = Servidor Subsonic...
settings-library-col-source = Fuente
settings-library-duplicates = Duplicados...
settings-library-embed-button = Incrustar metadatos guardados...
settings-library-exclude-col = Excluido
settings-library-exclude-intro = Archivos y carpetas que la biblioteca deja fuera de todas las fuentes de arriba. Un nombre como *.tmp coincide en cualquier sitio, y una ruta como Live/** empieza en lo alto de cada carpeta. Da igual mayúsculas o minúsculas, y una carpeta que coincide se salta entera. Los archivos en sí se quedan como están
settings-library-exclude-invalid = No se puede leer ese patrón: { $reason }
settings-library-exclude-none = Nada excluido
settings-library-exclude-nudge = Patrones cambiados: la vigilancia lo sigue al momento. Las pistas que ya están en la biblioteca se quedan hasta que pulses Volver a escanear arriba, en la cabecera de Fuentes
settings-library-exclude-placeholder = *.tmp o Live/**
settings-library-folder-col-albums = Álbumes
settings-library-folder-col-size = Tamaño
settings-library-folder-col-tracks = Pistas
settings-library-folders-intro = Carpetas y servidores de los que se lee la biblioteca; quitar uno saca sus pistas del catálogo y deja en paz los archivos de una carpeta
settings-library-genre-separator-nudge = Separadores cambiados: la navegación lo sigue al momento. Las listas de géneros guardadas por escaneos anteriores conservan su forma antigua hasta que pulses Volver a escanear arriba, en la cabecera de Fuentes
settings-library-intake-again = Volver a fijar la fecha de llegada...
settings-library-intake-created = Fecha de creación del archivo
    .description = Cuándo se creó el archivo en esta unidad. Copiar un archivo crea uno nuevo, así que una biblioteca copiada recibe la fecha de la copia. Algunas unidades no guardan esta fecha
settings-library-intake-created-note = Copiar un archivo crea uno nuevo, así que una biblioteca copiada recibe la fecha de la copia como fecha de creación. Algunas unidades no guardan esa fecha.
settings-library-intake-first = La primera disponible
settings-library-intake-modified = Fecha de modificación
    .description = Cuándo se cambió el archivo por última vez
settings-library-intake-oldest = La más antigua
settings-library-intake-order = Usa la primera de estas que tenga fecha
settings-library-intake-rule = Cómo se fija la fecha de llegada
    .description = Cada pista nueva recibe una fecha, y valorar o etiquetar el archivo después no la cambia. Las fechas anteriores a 1970 o futuras se saltan. Un cambio aquí cuenta para las pistas que se añadan desde ahora
settings-library-intake-scanned = Fecha de escaneo
    .description = Cuándo vio rox la pista por primera vez
settings-library-merge-case = Unificar variantes de mayúsculas
    .description = Rock y rock cuentan como un mismo género, artista o álbum, mostrado con la grafía que llevan más pistas. Los archivos conservan sus etiquetas tal como están escritas
settings-library-nameless-last = Ordenar al final los artistas y álbumes desconocidos
    .description = En el orden por nombre, las pistas sin artista del álbum van después de todos los artistas con nombre, y las pistas sin álbum después de los álbumes de su artista. Un género, compositor o año que falta hace lo mismo. Desactivado, van primero
settings-library-no-sources = Todavía no hay fuentes
settings-library-portal-hint = Sustituye /path/to por la ubicación real de la carpeta.
settings-library-portal-note = Funciona, pero es lento para una biblioteca y rox no puede vigilar sus cambios. Dale a rox la ubicación real de la carpeta, luego quítala y vuelve a añadirla:
settings-library-portal-title = rox llega a esta carpeta a través del portal de archivos
settings-library-repair-tags = Reparar etiquetas...
settings-library-section-names = Nombres y etiquetas
settings-library-section-sources = Fuentes
settings-library-section-stored-metadata = Metadatos guardados
settings-library-section-tempo = Análisis de tempo
settings-library-source-off = Desactivado
settings-library-source-on = Activado
settings-library-source-synced = Sincronizado el { $date }
settings-library-split-genres = Separar géneros en comas y barras
    .description = "Dubstep, Trap" y "Drum & Bass / Neurofunk" cuentan como dos géneros cada uno. El punto y coma siempre separa. Desactivado deja entero un nombre con barra, para las etiquetas donde significa un solo género. Los archivos conservan sus etiquetas tal como están escritas
settings-library-subsonic-add-note = Funciona con cualquier servidor que hable la API de Subsonic
settings-library-subsonic-add-title = Añadir un servidor Subsonic
settings-library-tempo-auto = Contar archivos nuevos
    .description = Cuenta los tiempos de cada archivo que añade el vigilante una vez asentada la sincronización. Desactivado, los archivos nuevos esperan a Analizar lo que falta. Al activarlo se ofrece medir primero los archivos que aún faltan. Después solo ve lo que llega nuevo
settings-library-tempo-embed = Escribir en los archivos...
settings-library-tempo-enable = Averiguar a qué velocidad van las pistas
    .description = Cuenta los tiempos de las pistas cuyas etiquetas no lo dicen, para que la biblioteca pueda mostrar y ordenar por tempo. Todo corre en esta máquina, los números van a la base de datos de la biblioteca, y tus archivos quedan intactos
settings-library-tempo-progress = Contando { $done } de { $total }
settings-library-tempo-progress-start = Calculando lo que falta
settings-library-tempo-refused = { $count ->
    [one] . rox no pudo contar el pulso de 1 pista, así que Analizar lo que falta la deja de lado
   *[other] . rox no pudo contar el pulso de { $count } pistas, así que Analizar lo que falta las deja de lado
}
settings-library-tempo-retry = Reintentar las rechazadas
settings-library-tempo-status-measured = { $total ->
    [one] La única pista escaneada tiene tempo, y rox calculó { $measured }
   *[other] Las { $total } pistas escaneadas tienen tempo, y rox calculó { $measured }
}
settings-library-tempo-status-measured-some = { $covered } de { $total } pistas escaneadas tienen tempo, y rox calculó { $measured }
settings-library-tempo-status-none = { $total ->
    [one] La única pista escaneada no dice a qué velocidad va. Analizar lo que falta lo averigua
   *[other] Ninguna de las { $total } pistas escaneadas dice a qué velocidad va. Analizar lo que falta lo averigua
}
settings-library-tempo-status-partial = { $covered } de { $total } pistas escaneadas tienen tempo, y rox calculó { $measured }. Analizar lo que falta se encarga de las otras { $missing }
settings-library-tempo-status-tagged = { $total ->
    [one] La única pista escaneada tiene una etiqueta de tempo
   *[other] Las { $total } pistas escaneadas tienen una etiqueta de tempo
}
settings-library-tempo-status-tagged-some = { $covered } de { $total } pistas escaneadas tienen una etiqueta de tempo
settings-library-unreachable-tip = rox no llega a esta carpeta. Sus pistas siguen en la biblioteca, pero no sonarán hasta que vuelva.
settings-library-watch-folders = Vigilar carpetas
    .description = Incorpora a la biblioteca los archivos añadidos, editados y borrados según ocurre, sin volver a escanear a mano
settings-library-write-stored = Escribir lo guardado en los archivos
    .description = Los ajustes de guardado valen desde la siguiente escritura, así que lo guardado antes de pasar a Etiquetas está solo en rox. Esto escribe las letras, ganancias, descripciones y tempos que tiene rox en los archivos, donde otros reproductores pueden leerlos. No se recalcula nada
settings-show-readings = Mostrar lecturas
    .description = Añade la lectura romanizada después de un nombre en una grafía que este alfabeto no sabe pronunciar: 秋ノ風 (Aki no kaze). La lectura es el nombre de ordenación del nombre, así que un nombre sin él, o un nombre latino, no muestra ninguna
settings-track-leading-zero = Cero inicial en los números de pista
    .description = Muestra 01 donde la etiqueta dice 1, en cualquier sitio donde se vea un número de pista

## Settings: MCP
settings-mcp-client-config = Configuración del cliente
    .description = Pégalo en la lista de servidores de un cliente MCP (Claude Code, Claude Desktop o cualquier otro) para que pueda preguntarle a rox por la biblioteca, por lo que suena y por el transporte. rox tiene que estar en marcha; las herramientas van por su socket de control
settings-mcp-enable = Activar el servidor MCP
    .description = Responde a las llamadas de herramientas de los clientes MCP conectados. El proxy lo comprueba en cada llamada, así que mientras esté apagado los clientes reciben el rechazo con su motivo; la configuración de abajo se puede preparar igualmente
settings-mcp-plugins = Dejar que los clientes MCP usen plugins
    .description = Permite a los clientes conectados explorar y buscar en los plugins y ejecutar las acciones que declaran. Lo que responde un plugin llega al modelo tal cual, y una acción actúa sobre el servicio del plugin igual que si se eligiera en un menú. Cada acción que ejecuta un cliente muestra un aviso

## Settings: ML models
settings-mlmodels-checking = Comprobando...
settings-mlmodels-choose-file = Elegir archivo
settings-mlmodels-custom-description-empty = Apunta rox a un checkpoint propio de PANNs CNN10, en safetensors. Se lee donde está y se nombra por su hash, así que un segundo checkpoint describe la biblioteca por separado en vez de reutilizar las coordenadas del primero
settings-mlmodels-download-failed = No se pudo descargar { $label }: { $reason }
settings-mlmodels-downloading = Descargando { $label }: { $done } de { $total }
settings-mlmodels-stopping = Deteniendo la descarga de { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = No se pudo descargar el diccionario: { $reason }
settings-dictionary-downloading = Descargando el diccionario: { $done } de { $total }
settings-dictionary-heading = Romanización
settings-dictionary-stopping = Deteniendo la descarga del diccionario
settings-mlmodels-fallback-model = modelo
settings-mlmodels-fallback-the-model = El modelo
settings-mlmodels-kind-custom = Personalizado
settings-mlmodels-kind-recommended = Recomendado
settings-mlmodels-pass-stopped = La última pasada se detuvo: { $reason }
settings-mlmodels-weights-file = Archivo de pesos

## Settings: playback
settings-playback-continuation-continue = Continuar
    .description = Sigue bajando por la lista desde la que empezaste, y luego el resto de la biblioteca detrás. Reproduce un álbum desde la mitad de una vista y la vista sigue adelante
settings-playback-continuation-off = Desactivado
    .description = Nada rellena la cola; la reproducción se para al final
settings-playback-continuation-weighted = Ponderado
    .description = Toma de toda la biblioteca, primero lo que nunca has puesto y al final lo que has oído hace poco
settings-playback-keep-groupings = Mantener juntas las agrupaciones
    .description = Las pistas de un álbum con la misma agrupación suenan seguidas y en el orden del álbum, con el orden de reproducción en Al azar o Parecido. Para crear un grupo, selecciona las pistas, edita sus etiquetas y ponles la misma agrupación
settings-playback-grouping-adds = Añadir parte de una agrupación
    .description = Una agrupación son las pistas de un álbum con la misma etiqueta Agrupación. Esto es lo que entra cuando añades algunas a la cola o a una lista y dejas fuera el resto. Reproducir una pista nunca añade otras
settings-playback-keep-playing = Seguir reproduciendo
    .description = Qué suena cuando se acaba la cola. Lo que elija entra en la línea de tiempo como todo lo demás, donde puedes verlo y quitarlo. Con el Orden de reproducción en Parecido sigue buscando pistas que suenen como la pista con la que empezaste, sea cual sea esta opción
    .keywords = continuación rellenar reproducción automática cola
settings-playback-resume-long = Reanudar pistas largas
    .description = Retoma una pista larga donde la dejaste: una mezcla, un pódcast, un audiolibro. La que escuchas hasta el final empieza desde el principio la próxima vez, igual que la que devuelves a su inicio
settings-playback-resume-minutes = Larga significa al menos
    .description = Las pistas más cortas siempre empiezan desde el principio
settings-playback-live-buffer = Búfer del directo
    .description = Cuánto se puede rebobinar una emisora. La conexión sigue abierta mientras la emisora está en pausa y sigue llenando el búfer, así que al reanudar continúa donde lo dejaste en vez de en el directo. Doce horas son el infinito práctico: nada que dejes puesto de una sentada llega a darle la vuelta.
settings-playback-live-buffer-memory = Unos { $low } a 128 kbps, { $high } a 320 kbps.
settings-playback-live-buffer-playing = Emisora en reproducción: unos { $size }.
settings-playback-live-buffer-cap = El búfer se detiene en { $cap } por mucho que se alargue: una décima parte de la memoria de este equipo.
settings-playback-read-ahead = Cargar las pistas en memoria
    .description = Lee cada pista en memoria al empezar, y la siguiente antes de que toque, para que una carpeta lenta o de red no corte la reproducción. Usa más o menos la memoria de dos pistas.
settings-playback-read-ahead-network = En carpetas de red
settings-playback-read-ahead-always = Siempre
settings-playback-read-ahead-never = Nunca
settings-playback-capture-album = Álbum de las capturas
    .description = Lo que dice la etiqueta de álbum de una canción guardada. En blanco no escribe ninguno, lo que deja los nombres de emisora fuera de tus vistas por álbum. %station% pone ahí la emisora, y una palabra como Radio o Singles archiva las canciones en un estante propio. La emisora y la URL del flujo siempre van en el comentario.
settings-playback-capture-buffer-title = El búfer del directo es más corto que la mayoría de las canciones
settings-playback-capture-buffer-note = Está en { $buffer }, y una canción solo se guarda si al terminar sigue entera en el búfer. { $default } cubre casi todo lo que pone una emisora.
settings-playback-capture-album-placeholder = Dejar en blanco
settings-playback-capture-choose = Elegir carpeta...
settings-playback-capture-enable = Guardar canciones de fuentes en streaming
    .description = Escribe en la carpeta de capturas cada canción que un stream reproduce de principio a fin, tal como llega, etiquetada con la emisora y con su portada al lado cuando se encuentra alguna
settings-playback-capture-caveat = Los límites entre canciones vienen de los títulos que anuncia la emisora, y esos van unos segundos desfasados del audio, así que una captura puede llevar el final de la canción anterior. Una canción más larga que el búfer en directo nunca se guarda, así que un pódcast o una mezcla se quedan en el aire.
settings-playback-capture-folder = Carpeta de capturas
settings-playback-capture-library = Añadir a la biblioteca
    .description = Convierte la carpeta de capturas en una fuente de la biblioteca, para que las canciones guardadas aparezcan con el resto. Desactivado las quita de la biblioteca, no del disco.
settings-playback-capture-library-held = Ya está en la biblioteca a través de { $source }
settings-playback-capture-pattern = Nombres de las capturas
    .description = Cómo se llama una canción guardada dentro de la carpeta de capturas. Una / crea una carpeta, así que la opción predeterminada archiva una noche de radio por emisora en vez de amontonarlo todo. La extensión viene del stream.
settings-playback-capture-pattern-date = %date% es el día en que se guardó la canción, como 2026-09-18.
settings-playback-capture-pattern-preview = Vista previa: { $name }
settings-playback-capture-pattern-station = %station% es el nombre de la emisora, y %album% dice lo mismo.
settings-playback-capture-pattern-source = %source% es el tipo de fuente de la que viene la transmisión, así que un tipo nuevo se guarda en su propia carpeta.
settings-playback-section-capture = Captura
settings-playback-play-order = Orden de reproducción
    .description = Cómo se ordenan las pistas ya encoladas mientras el modo aleatorio está activo. El botón de aleatorio del transporte lo activa y lo desactiva; esto es lo que hace una vez activo. Las pistas que pones tú en la cola siguen delante, en el orden en que las pusiste
settings-playback-rating-scale = Escala de valoración
    .description = Estrellas para clics rápidos, medias estrellas para un paso intermedio, 0-10 en medios pasos para notas de reseña más finas
settings-playback-rating-scale-half-stars = Medias estrellas
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Estrellas
settings-playback-restore-last-session = Restaurar la última sesión
    .description = Arranca con la cola tal como la dejaste, en pausa sobre la pista que sonaba y por donde se quedó. Las pistas encoladas fuera de tus carpetas de biblioteca no se pueden restaurar y caen del orden
settings-playback-section-queue = Cola
settings-playback-section-transitions = Transiciones
settings-playback-section-notifications = Notificaciones
settings-playback-section-streaming = Streaming
settings-playback-section-files = Archivos
settings-playback-section-ratings = Valoraciones
settings-playback-section-stepping = Avance por pasos
settings-playback-step = Tamaño del paso
    .description = Cuánto mueve la cabeza de reproducción cada pulsación de una tecla de paso
settings-playback-step-preview = Vista previa del paso
    .description = Cuánto suena un paso en pausa, para que oigas dónde cayó
settings-playback-speed = Velocidad
    .description = A qué velocidad suena la cola. Una emisora siempre suena a velocidad normal
settings-playback-keep-pitch = Mantener el tono
    .description = Suena más rápido o más lento en el tono original de la grabación. Desactivado, el tono sigue a la velocidad: más rápido suena más agudo y más lento, más grave
settings-playback-pitch = Tono
    .description = Sube o baja el tono por semitonos, hasta una octava en cada sentido, sin cambiar la velocidad. Con Mantener el tono desactivado, se suma al cambio que hace la velocidad
settings-playback-shuffle-random = Al azar
    .description = El aleatorio que todo el mundo quiere decir con la palabra. Lo que viene suena sin ningún orden concreto
settings-playback-shuffle-similar = Parecido
    .description = Lo más cercano primero por sonido: lo que viene se ordena por cuánto se parece a la pista que sonaba al activarlo, y se reordena en cada salto. Las pistas de un plugin siguen llegando de su radio. Necesita la biblioteca descrita en la página Biblioteca, o un plugin con radio
settings-playback-shuffle-albums = Álbumes
    .description = Álbumes sin ningún orden concreto, cada uno entero y en el orden de sus pistas. El álbum que suena termina primero, y una cola que se queda vacía se rellena de álbum en álbum
settings-playback-unrated-dots = Puntos sin valorar
    .description = Marca los huecos de estrella sin rellenar con un punto tenue en vez de dejarlos vacíos

## Settings: plugins
settings-plugins-enable = Activar plugins
    .description = Deja que se ejecuten los plugins de la carpeta de plugins. Cada uno sigue teniendo su propio interruptor debajo y se ejecuta aislado, salvo que su fila diga que está sin aislar o que no se aísla en este sistema
settings-plugins-intro = Un plugin es un archivo .roxp en la carpeta de plugins, o una carpeta mientras lo escribes. Nada de él se ejecuta hasta que lo actives, y uno que cambia en el disco se desactiva hasta que lo vuelvas a activar
settings-plugins-install = Instalar
settings-plugins-reveal = Mostrar carpeta
settings-plugins-guide = Guía de plugins
settings-plugins-empty = Aún no hay plugins. Instala uno o deja un .roxp en la carpeta de plugins
settings-plugins-installed = { $name } instalado
settings-plugins-standing-missing = No está
settings-plugins-standing-failed = Falló
settings-plugins-standing-changed = Cambiado en el disco
settings-plugins-standing-stopped = Detenido tras fallos repetidos
settings-plugins-standing-needs = Necesita { $programs }
settings-plugins-failed-title = Este plugin no puede ejecutarse
settings-plugins-sync-failed = La última sincronización falló
settings-plugins-untranslated-title = Se descartaron algunas de sus traducciones
settings-plugins-scrobble = Hacer scrobble
    .description = Envía lo que reproduce este plugin a tus servicios de scrobbling. Se ofrece porque el plugin lo pide
settings-plugins-favourites = Sincronizar favoritos
    .description = Un corazón en una pista de un plugin también la marca como favorita en el servicio del plugin, si el plugin lo ofrece. Los corazones de antes de activarlo se quedan como están y aparecen medio llenos hasta que haces clic en ellos
settings-plugins-lookup = Buscar canciones con
    .description = El plugin que reproduce las canciones que tu biblioteca solo conoce por su nombre, como las escuchas importadas de un servicio de scrobble. Elegir uno en Reproducir desde también lo cambia
settings-plugins-lookup-ask = Preguntar
settings-plugins-lyrics = Letras
settings-plugins-lyrics-own = Pide a este plugin las letras de sus pistas antes que a los proveedores de letras. Se ofrece porque el plugin las proporciona
settings-plugins-lyrics-library = Incluye las letras de este plugin cuando rox busca las de cualquier pista. Se ofrece porque el plugin las proporciona
settings-plugins-lyrics-both = Pide primero a este plugin las letras de sus propias pistas e incluye las suyas cuando rox busca las de cualquier otra. Se ofrece porque el plugin las proporciona
settings-plugins-metadata = Búsqueda de etiquetas
    .description = Incluye las coincidencias de este plugin cuando consultas las etiquetas de una pista. Se ofrece porque el plugin las proporciona
settings-plugins-artist = Información del artista
    .description = Pregunta primero a este plugin por un artista y deja que los proveedores de artistas completen lo que falte. Se ofrece porque el plugin la proporciona
settings-plugins-domain-lyrics = letras
settings-plugins-domain-metadata = búsqueda de etiquetas
settings-plugins-domain-artist = información de artistas
settings-plugins-developer = Modo desarrollador: hasta que cierres rox, un cambio en la carpeta de este plugin se aprueba solo y lo reinicia. Un cambio en su manifiesto lo sigue desactivando
settings-plugins-pack = Empaquetar en un .roxp para compartirlo
settings-plugins-packed = Empaquetado en { $path }
settings-plugins-install-failed = No se pudo instalar { $file }
settings-plugins-pack-failed = No se pudo empaquetar { $name }
settings-plugins-pack-renderer = Empaquetar en un .roxr para compartirlo
package-wrong-file-plugin = Esto es un plugin. Un plugin se distribuye como un archivo .roxp con un manifiesto plugin.json.
package-wrong-file-renderer = Esto es un renderizador. Un renderizador se distribuye como un archivo .roxr con un manifiesto renderer.json.
package-wrong-folder-plugin = Esto es un plugin. Su carpeta va en la carpeta de plugins y contiene un manifiesto plugin.json.
package-wrong-folder-renderer = Esto es un renderizador. Su carpeta va en la carpeta de renderizadores y contiene un manifiesto renderer.json.
package-wrong-place-plugin = Esto es un plugin. Su archivo .roxp va en la carpeta de plugins.
package-wrong-place-renderer = Esto es un renderizador. Su archivo .roxr va en la carpeta de renderizadores.
plugin-error-unreadable = No se pudo leer { $file }: { $reason }
plugin-error-not-plain = { $file } no es un archivo normal
plugin-error-too-large = { $file } ocupa más de { $max } bytes
plugin-error-json = { $file } no es JSON válido: { $detail }
plugin-error-not-utf8 = { $file } no es texto UTF-8
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: «{ $id }» no es un id de renderizador válido
   *[plugin] { $file }: «{ $id }» no es un id de plugin válido
}
plugin-error-api = { $file } pide la API { $api }, y este rox admite de { $min } a { $max }
plugin-error-rule = El manifiesto incumple una regla: { $detail }
plugin-error-no-interpreter = No se encontró el intérprete { $interpreter }
plugin-error-no-build = No hay una compilación para { $platform }
plugin-error-entry-leaves = La ruta de entrada «{ $path }» sale de la carpeta del plugin
plugin-error-icon-leaves = La ruta del icono «{ $path }» sale de la carpeta del plugin
plugin-error-entry-missing = Falta el archivo de entrada { $path }
plugin-error-icon-missing = Falta el icono { $path }
plugin-error-icon-not-svg = El icono { $path } no es un archivo .svg
plugin-error-icon-too-large = El icono { $path } ocupa más de { $kib } KiB
plugin-error-icon-unreadable = No se pudo leer el icono { $path }: { $reason }
plugin-error-icon-embeds-image = El icono { $path } incrusta una imagen, y un icono no puede hacerlo
plugin-error-action-icon = Acción { $action }: { $reason }
plugin-error-package-symlink = El paquete es un enlace simbólico
plugin-error-folder-symlink = La carpeta es un enlace simbólico
plugin-error-held-folder = { $kind ->
    [renderer] La carpeta { $holder } ya contiene el renderizador { $id }
   *[plugin] La carpeta { $holder } ya contiene el plugin { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } ya contiene el renderizador { $id }
   *[plugin] { $holder } ya contiene el plugin { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] La carpeta se llama { $folder } pero contiene el renderizador { $id }
   *[plugin] La carpeta se llama { $folder } pero contiene el plugin { $id }
}
plugin-error-reserved = La carpeta contiene { $name }/, un nombre reservado para firmas
plugin-error-hash = No se pudo leer la carpeta para comprobarla: { $detail }
plugin-error-not-a-package = No es un archivo .roxp ni .roxr
plugin-error-not-readable = No es un paquete que rox pueda leer
plugin-error-no-manifest = El paquete no contiene { $file }
plugin-error-not-at-top = { $file } tiene que estar en la raíz del paquete, no dentro de { $folder }/
plugin-error-archive = No se pudo abrir el paquete: { $detail }
previews-from = Capturas de { $name }
previews-thumb-tip = Capturas de { $name }. Haz clic para verlas más grandes
previews-window-title = Capturas: { $name }
previews-count = { $at } de { $count }
previews-previous = Anterior
previews-next = Siguiente
previews-close = Cerrar
previews-failed = Esta captura no se puede mostrar. El motivo está en la ventana de la consola
previews-packed = Empaquetado en { $path }, con { $count ->
    [one] una captura
   *[other] { $count } capturas
} ({ $size })
previews-export-title = Exportar «{ $name }»
previews-export-title-unnamed = Exportar este espacio de trabajo
previews-export-body = Puede ir una captura en el archivo, para que quien lo abra vea el aspecto antes de aplicarlo. Muestra la ventana principal tal como está ahora.
previews-export-capture = Exportar con una captura
previews-export-plain = Exportar sin ella
previews-export-both = Una en cada tema
previews-export-caption-light = Pie de foto claro
previews-export-caption-dark = Pie de foto oscuro
previews-export-caption-placeholder = Una línea bajo la imagen
previews-export-failed = No se pudo capturar la ventana
previews-exported = { $name } exportado con { $count ->
    [one] una captura
   *[other] { $count } capturas
}
settings-plugins-synced = Colecciones sincronizadas
settings-plugins-synced-none = Aún no hay nada sincronizado. Activa la sincronización de una colección en el explorador de la fuente del plugin
settings-plugins-sync-now = Sincronizar ahora
settings-plugins-library = En la biblioteca
settings-plugins-library-all = Todas sus pistas
settings-plugins-library-saved = Añadidas una a una
settings-plugins-show-in-library = Mostrar en la biblioteca
settings-plugins-card-title = ¿Activar "{ $name }"?
settings-plugins-card-purpose-renderer = Dibuja en un panel Renderizador, en un destino de render de un lienzo o en el fondo.
settings-plugins-card-listed-as = listado como "{ $label }"
settings-plugins-card-description = Descripción del autor
package-card-from-author = Del autor
settings-plugins-card-not-sandboxed = Sin entorno aislado: se ejecuta con tus permisos y puede leer y cambiar tus archivos, usar la red y llegar a tu escritorio y a tus otros programas.
settings-plugins-card-sandboxed = Aislado: no puede leer tus archivos ni usar la red.
settings-plugins-card-sandboxed-network = Aislado: no puede leer tus archivos. Puede llegar a cualquier equipo de la red.
settings-plugins-card-sandboxed-hosts = Aislado: no puede leer tus archivos y solo llega a las direcciones que se indican abajo.
settings-plugins-card-sandboxed-folders = Aislado: no puede usar la red y solo lee las carpetas que se indican abajo.
settings-plugins-card-sandboxed-folders-hosts = Aislado: solo lee las carpetas y solo llega a las direcciones que se indican abajo.
settings-plugins-card-sandboxed-folders-network = Aislado: solo lee las carpetas que se indican abajo. Puede llegar a cualquier equipo de la red.
settings-plugins-card-sandboxed-uses = Puede usar la tarjeta gráfica y una carpeta de caché propia.
settings-plugins-card-sandboxed-uses-plugin = Puede guardar archivos en una carpeta de datos propia.
settings-plugins-card-unconfined = Su manifiesto pide ejecutarse fuera del entorno aislado.
settings-plugins-card-host = rox no tiene entorno aislado para renderizadores en este sistema.
settings-plugins-card-host-plugin = rox no tiene entorno aislado para plugins en este sistema.
settings-plugins-card-no-sandbox-kernel = rox no puede aislarlo en este sistema: el kernel no tiene Landlock.
settings-plugins-card-no-sandbox-off = rox no puede aislarlo en este sistema: Landlock está desactivado en el kernel.
settings-plugins-card-no-sandbox-seccomp = rox no puede aislarlo en este sistema: el kernel no puede filtrar lo que un programa le pide.
settings-plugins-card-no-sandbox-failed = rox no pudo aislarlo: { $error }. Hasta que cierres rox, activarlo lo ejecuta así.
settings-plugins-card-asks = Pide
settings-plugins-card-ask-network = La red
settings-plugins-card-ask-network-note = Cualquier equipo, en internet, en tu red local o este mismo. Tu escritorio y su bus de sesión siguen fuera de su alcance.
settings-plugins-card-ask-library = Las carpetas de tu biblioteca
settings-plugins-card-ask-folders = Tus carpetas: { $folders }
settings-plugins-card-ask-read-note = Solo lectura: no puede cambiarlas.
settings-plugins-card-ask-interpreter = Su intérprete, fuera de las carpetas del sistema
settings-plugins-card-ask-interpreter-note = Para leerlo y ejecutarlo: { $paths }
settings-plugins-card-gaps = El kernel de este sistema no puede impedirle
settings-plugins-card-gap-signals = Enviar señales a rox y a tus otros programas
settings-plugins-card-gap-truncate = Vaciar archivos que puedes cambiar
settings-plugins-card-gets = Tendrá acceso a
settings-plugins-card-gets-loose = De rox, además recibe
settings-plugins-card-gets-signals = Las señales de la música y la posición de reproducción
settings-plugins-card-gets-pointer = Tu puntero, mientras está sobre su imagen: movimientos, clics y desplazamientos
settings-plugins-card-gets-wanted = Señales que pide a rox que calcule a partir de la música
settings-plugins-card-gets-wanted-note = Medidas como los graves, el nivel o un bombo. rox ofrece añadir las que no tienes y no añade nada sin tu permiso.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } señal
   *[other] { $count } señales
}
settings-plugins-card-gets-palette = Los colores de tu tema
settings-plugins-card-gets-palette-note = Siguen a la portada mientras el color de la canción está activado.
settings-plugins-card-gets-cover = La portada de la pista que suena
settings-plugins-card-gets-spectrum = El espectro de la música y el tempo de la pista que suena
settings-plugins-card-gets-spectrum-note = Lo fuerte que suena cada frecuencia, nunca el sonido en sí. El tempo viene de las etiquetas de la pista o del propio análisis de rox.
settings-plugins-card-gets-tags = Las etiquetas de la pista que suena
settings-plugins-card-gets-tags-note = Título, artista, álbum, artista del álbum, género, fecha, números de pista y de disco, y duración.
settings-plugins-card-adds = Lo que añade a rox
settings-plugins-card-adds-source = Una fuente para explorar y reproducir
settings-plugins-card-adds-source-note = { $label }: rox la explora, busca, sincroniza y reproduce a través del plugin.
settings-plugins-card-adds-scrobbles = Scrobble de lo que reproduce
settings-plugins-card-adds-scrobbles-note = A tus servicios de scrobble, mientras Hacer scrobble esté activado para él.
settings-plugins-card-adds-lyrics = Letras para sus pistas
settings-plugins-card-adds-lyrics-note = rox solo las pide cuando las activas.
settings-plugins-card-adds-favourites = Favoritos en su servicio
settings-plugins-card-adds-favourites-note = Un corazón en una de sus pistas también la marca como favorita allí, cuando activas Sincronizar favoritos.
settings-plugins-card-adds-ratings = Valoraciones en su servicio
settings-plugins-card-adds-ratings-note = Sus pistas muestran la valoración que tiene su servicio, y la que tú les des se guarda allí.
settings-plugins-card-adds-plays = Reproducciones en su servicio
settings-plugins-card-adds-plays-note = Se le avisa cuando una de sus pistas empieza y cuando cuenta como reproducción, mientras Hacer scrobble esté activado para él.
settings-plugins-card-adds-play-counts = Recuentos de reproducción de su servicio
settings-plugins-card-adds-play-counts-note = Sus pistas muestran cuántas veces las reprodujo su servicio y cuándo fue la última, en lugar de lo que contó rox. El historial y las estadísticas conservan las reproducciones de rox.
settings-plugins-card-adds-playlists = Listas en su servicio
settings-plugins-card-adds-playlists-note-read-only = Las listas de su servicio aparecen en Listas de reproducción para escucharlas. rox no las cambia.
settings-plugins-card-adds-playlists-note = Las listas de su servicio aparecen en Listas de reproducción, y estos cambios hechos en rox llegan a él: { $edits }
settings-plugins-card-playlists-create = crear listas
settings-plugins-card-playlists-rename = cambiar el nombre
settings-plugins-card-playlists-items = cambiar sus pistas
settings-plugins-card-playlists-delete = eliminar
settings-plugins-card-adds-actions = Entradas en los menús de rox
settings-plugins-card-adds-panels = Paneles en Añadir panel
settings-plugins-card-adds-panels-note = { $panels }, hechos con los paneles de rox
settings-plugins-card-panel-runs = Comandos que { $panel } puede ejecutar
settings-plugins-card-adds-providers = Para cualquier pista de tu biblioteca: { $domains }
settings-plugins-card-adds-providers-note = rox solo pregunta cuando activas cada uno.
settings-plugins-card-programs = Programas que usa
settings-plugins-card-program-found = Encontrado en este equipo
settings-plugins-card-program-missing = No está en el PATH de este equipo
settings-plugins-card-starts-as = Lo inicia así
settings-plugins-card-grant-signals = Señales de la música
settings-plugins-card-grant-pointer = Puntero
settings-plugins-card-grant-wanted = Señales que pide calcular
settings-plugins-card-grant-palette = Colores del tema
settings-plugins-card-grant-cover = Portada
settings-plugins-card-grant-spectrum = Espectro y tempo
settings-plugins-card-grant-tags = Etiquetas de la pista
settings-plugins-card-grant-network = Red
settings-plugins-card-grant-library = Carpetas de la biblioteca
settings-plugins-card-grant-folders = Tus carpetas
settings-plugins-card-changed = Cambios desde la última vez que lo activaste
settings-plugins-card-unchanged = El manifiesto no ha cambiado. Cambiaron archivos del plugin.
settings-plugins-change-entry = Se inicia de otra forma
settings-plugins-switch-on = Activar
settings-plugins-remove-title = ¿Quitar "{ $name }"?
settings-plugins-remove-body = Se van sus pistas, colecciones sincronizadas y ajustes, y se apaga. Sigue instalado y en esta lista.
settings-plugins-remove-body-missing = Se van sus pistas, colecciones sincronizadas y ajustes. Ya no está en la carpeta de plugins, así que no volverá a aparecer aquí.
settings-plugins-remove-tip = Quitar sus pistas y ajustes, y apagarlo
settings-plugins-remove-missing-tip = Quitar sus pistas y ajustes
settings-plugins-uninstall = Desinstalar
settings-plugins-uninstall-tip = Desinstalar y mover sus archivos a la papelera del sistema
settings-plugins-uninstall-title = ¿Desinstalar "{ $name }"?
settings-plugins-uninstall-body = Se van sus pistas, colecciones sincronizadas y ajustes, y su carpeta pasa a la papelera del sistema.
settings-plugins-uninstall-package-body = Se van sus pistas, colecciones sincronizadas y ajustes, y su archivo .roxp pasa a la papelera del sistema.
settings-plugins-uninstall-data = Los archivos que guardó se quedan en { $path }.
settings-plugins-uninstall-failed = No se pudieron mover sus archivos a la papelera, así que sigue instalado
settings-plugins-renderers-intro = Un renderizador es un archivo .roxr en la carpeta de renderizadores, o una carpeta mientras lo escribes. Dibuja en un panel Renderizador, en un destino de render o en el fondo. Nada de él se ejecuta hasta que lo activas, y entonces solo mientras está en pantalla
settings-plugins-renderers-empty = Aún no hay renderizadores. Instala un .roxr o deja la carpeta de un renderizador en la carpeta de renderizadores
settings-plugins-renderers-guide = Guía de renderizadores
settings-plugins-card-unchanged-renderer = El manifiesto no ha cambiado. Cambiaron archivos del renderizador.
settings-plugins-card-sandbox-changed = Lo que rox puede hacer cumplir en este sistema cambió desde la última vez que lo activaste.
settings-plugins-card-interpreter-moved = Su intérprete está en otra ruta que la última vez que lo activaste.
settings-plugins-card-kind-renderer = Renderizador
settings-plugins-card-kind-plugin = Plugin
settings-plugins-card-kind-plugin-roles = Plugin: { $roles }
settings-plugins-card-role-source = Fuente
settings-plugins-card-role-panels = Paneles
settings-plugins-card-role-providers = Proveedores
settings-plugins-card-more = Más
settings-plugins-card-less = Menos
settings-plugins-card-mark-new = Nuevo
settings-plugins-card-mark-removed = Quitado
settings-plugins-card-mark-changed = Cambiado
settings-plugins-card-why-manifest = Su manifiesto cambió, pero no en nada que pida: su descripción, su versión u otro detalle.
settings-plugins-change-capability = Capacidad: { $name }
settings-plugins-change-program-item = Programa: { $program }
settings-plugins-change-scrobble = Hacer scrobble de lo que reproduce
settings-plugins-change-action = Acción: { $label }
settings-plugins-change-offers = Ofrece { $domain } para tu biblioteca
settings-plugins-change-unconfined = Ejecutarse fuera del entorno aislado
settings-plugins-folder-music = Música
settings-plugins-folder-pictures = Imágenes
settings-plugins-folder-videos = Vídeos
settings-plugins-folder-documents = Documentos
settings-plugins-folder-downloads = Descargas
settings-plugins-tier-unconfined = Sin aislar
settings-plugins-tier-sandboxed = Aislado
settings-plugins-tier-sandboxed-asks = Aislado, pide { $what }
settings-plugins-tier-not-here = Sin aislar en este sistema
settings-plugins-tier-asks = Pide { $what }
settings-plugins-tier-network = la red
settings-plugins-tier-library = tu biblioteca
settings-plugins-standing-sandbox-changed = Desactivado: cambió el aislamiento
settings-plugins-card-ask-hosts = { $count ->
    [one] Acceso a la red solo a esta dirección
   *[other] Acceso a la red solo a estas direcciones
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } dirección
   *[other] { $count } direcciones
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = cualquier dirección como nombre.{ $parent }
settings-plugins-card-host-private = un equipo de tu propia red
settings-plugins-card-host-plain = HTTP simple, sin cifrar
settings-plugins-card-gap-hosts = Llegar a direcciones que no nombra: este sistema no puede darle una red propia
settings-plugins-card-gap-store = Leer todo lo que hay en /nix/store, con los dotfiles que Home Manager guarda ahí: rox no pudo preguntarle a Nix qué programas están instalados
settings-plugins-card-gaps-windows = Windows no puede impedirle
settings-plugins-card-gaps-system = Este sistema no puede impedirle
settings-plugins-card-gap-registry-windows = Leer el registro, donde Windows y tus programas guardan su configuración
settings-plugins-card-gap-drives-windows = Leer y cambiar cualquier cosa en una unidad con formato FAT o exFAT, como muchas memorias USB y tarjetas de memoria
settings-plugins-card-ask-network-note-windows = Cualquier equipo en internet o en tu red local. Los programas de este equipo y tu escritorio siguen fuera de su alcance.
settings-plugins-card-no-sandbox-permissions-windows = rox no puede aislarlo en este sistema: la carpeta de datos de rox está en una unidad que no guarda permisos, como FAT o exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox no puede aislarlo en este sistema: la carpeta de datos de rox está en una unidad de red.
settings-plugins-card-ask-picked = Una carpeta que eliges en sus ajustes
settings-plugins-card-ask-picked-note = { $fields }. Solo lectura: no puede cambiar la carpeta. Elegir otra en la página de plugins lo reinicia con esa.
settings-plugins-card-grant-hosts = Direcciones a las que llega
settings-plugins-card-grant-picked = Una carpeta que eliges
settings-plugins-card-now-sandboxed = Ahora se ejecuta aislado. Lo activaste cuando los plugins se ejecutaban con tus permisos.
settings-plugins-tier-hosts = { $count ->
    [one] una dirección
   *[other] { $count } direcciones
}
settings-plugins-tier-picked = una carpeta que eliges
settings-plugins-card-sends-listed = Lo que podría enviar allí: { $what }.
settings-plugins-card-sends-any = Lo que podría enviar a cualquier equipo: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = lo que hay en las carpetas de tu biblioteca
settings-plugins-card-sends-folders = { $count ->
    [one] lo que hay en tu carpeta { $folders }
   *[other] lo que hay en tus carpetas { $folders }
}
settings-plugins-card-sends-picked = lo que hay en la carpeta que eliges en sus ajustes
settings-plugins-card-sends-settings = lo que configuras en sus ajustes en la página de plugins
settings-plugins-card-sends-settings-secret = lo que configuras en sus ajustes en la página de plugins, incluidas las contraseñas que escribes allí
settings-plugins-card-sends-browsing = lo que abres, buscas, reproduces y guardas en { $name }
settings-plugins-card-sends-unknown = el artista y el título de las canciones que no están en tu biblioteca y que rox busca en { $name }
settings-plugins-card-sends-action-params = lo que rellenas al usar las entradas de menú que añade
settings-plugins-card-sends-lyrics = el artista, el título, el álbum y la duración de las pistas cuya letra busca rox, mientras su interruptor Letras esté activado
settings-plugins-card-sends-tags = el artista, el título, el álbum y la duración de las pistas cuyas etiquetas buscas, mientras su interruptor Búsqueda de etiquetas esté activado
settings-plugins-card-sends-artists = los artistas que muestra un panel de biografía, mientras su interruptor Información del artista esté activado
settings-plugins-card-sends-cover = la portada de la pista que suena
settings-plugins-card-sends-signals = las señales de la música y la posición de reproducción
settings-plugins-card-sends-spectrum = el espectro de la música y el tempo de la pista que suena
settings-plugins-card-sends-playing-tags = las etiquetas de la pista que suena
settings-plugins-card-sends-palette = los colores de tu tema
settings-plugins-card-sends-pointer = tu puntero sobre su imagen
settings-plugins-card-sends-paths = las rutas de sus propias carpetas, que pueden mostrar tu nombre de usuario
settings-plugins-refused-title = Intentó llegar a direcciones que no tiene permitidas
settings-plugins-refused-undeclared = { $target }: su manifiesto no lo nombra
settings-plugins-refused-not-plain = { $target }: declarado para HTTPS, pedido por HTTP simple
settings-plugins-refused-private = { $target }: lleva a un equipo de tu propia red
settings-plugins-refused-special = { $target }: lleva a este equipo o a una dirección reservada
settings-plugins-refused-unresolved = { $target }: el nombre no se resuelve
settings-plugins-picked-granted = El aislamiento le deja leer { $path } y nada a su lado.
settings-plugins-picked-unset = No hay carpeta elegida, así que no lee ninguna.
settings-plugins-picked-relative = No concedida: escribe la ruta completa de la carpeta.
settings-plugins-picked-missing = No concedida: no hay ninguna carpeta en esa ruta.
settings-plugins-picked-too-wide = No concedida: es tu carpeta personal, una carpeta por encima o los datos de rox.
settings-plugins-renderers-unsandboxed-platform = Aquí los renderizadores se ejecutan como programas con tus permisos: rox no tiene un entorno aislado para ellos en este sistema.
settings-plugins-renderers-unsandboxed-kernel = Aquí los renderizadores se ejecutan como programas con tus permisos: el aislamiento de rox necesita Landlock, y este kernel no lo tiene.
settings-plugins-renderers-unsandboxed-off = Aquí los renderizadores se ejecutan como programas con tus permisos: el aislamiento de rox necesita Landlock, y está desactivado en el kernel.
settings-plugins-renderers-unsandboxed-seccomp = Aquí los renderizadores se ejecutan como programas con tus permisos: el aislamiento de rox necesita que el kernel filtre lo que un programa le pide, y este no puede.
settings-plugins-renderers-unsandboxed-failed = Los renderizadores se ejecutan como programas con tus permisos hasta que cierres rox: no pudo preparar el aislamiento. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Aquí los renderizadores se ejecutan como programas con tus permisos: la carpeta de datos de rox está en una unidad que no guarda permisos, como FAT o exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Aquí los renderizadores se ejecutan como programas con tus permisos: la carpeta de datos de rox está en una unidad de red.
settings-plugins-renderer-failed-title = Este renderizador no puede ejecutarse
settings-plugins-renderer-developer = Modo desarrollador: hasta que cierres rox, un cambio en la carpeta de este renderizador se aprueba solo. Un cambio en su manifiesto lo sigue desactivando
settings-plugins-remove-renderer-body-missing = Se van sus ajustes. Ya no está en la carpeta de renderizadores, así que no volverá a aparecer aquí.
settings-plugins-remove-renderer-missing-tip = Quitar sus ajustes
settings-plugins-uninstall-renderer-body = Se van sus ajustes y su caché, y su carpeta pasa a la papelera del sistema. Los paneles y destinos de render que lo usan no dibujan nada.
settings-plugins-uninstall-renderer-package-body = Se van sus ajustes y su caché, y su archivo .roxr pasa a la papelera del sistema. Los paneles y destinos de render que lo usan no dibujan nada.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Tomar una huella del audio y preguntar a acoustid.org de qué grabación se trata; el botón de identificar de la comparación de metadatos encuentra la edición de un archivo con etiquetas demasiado erróneas para buscarlas
settings-providers-acoustid-key = Clave de AcoustID
settings-providers-acoustid-key-hint = Opcional; esta compilación trae su propia clave
settings-providers-acoustid-key-placeholder = Clave de aplicación
settings-providers-artist = Last.fm
    .description = Trae biografías de artistas, estadísticas y artistas parecidos para el panel de biografía, con un retrato de Deezer; todo se guarda en la carpeta de datos y luego se lee sin conexión
settings-providers-deezer = Deezer
    .description = Busca carátulas en Deezer, hasta 1000 píxeles
settings-providers-itunes = iTunes
    .description = Busca carátulas en iTunes; la búsqueda del editor de carátulas muestra las coincidencias para elegir antes de fijar una
settings-providers-lastfm-art = Last.fm
    .description = Busca carátulas en Last.fm
settings-providers-suggest-covers = Sugerir carátulas que faltan
    .description = Activado, rox se conecta a internet durante la reproducción: cuando un panel Carátula muestra una pista cuyo álbum no tiene carátula, envía el artista y el título del álbum a los servicios de arriba y muestra atenuada la coincidencia más cercana. No se guarda nada hasta que la confirmes. Desactivado, el panel solo busca cuando lo pides
settings-providers-lrclib = LRCLIB
    .description = Trae las letras que faltan de lrclib.net, sincronizadas cuando las tiene
settings-providers-lyrics-intro = Las letras solo se buscan en línea cuando las pides, salvo que «Buscar al empezar una pista» esté activado
settings-providers-lyrics-on-start = Buscar al empezar una pista
    .description = Activado, rox se conecta a internet durante la reproducción: cada vez que empieza una pista sin letra, la busca y guarda una coincidencia segura, aunque no haya ningún panel de letras abierto. Desactivado, reproducir música nunca busca letras
settings-providers-musicbrainz = MusicBrainz
    .description = Consulta etiquetas en musicbrainz.org; la búsqueda del panel de metadatos muestra las coincidencias para confirmarlas campo por campo antes de escribir
settings-providers-save-lyrics = Guardar las letras descargadas
    .description = Dónde se guarda una letra descargada: la carpeta de datos propia de rox, que mantiene la biblioteca limpia, un .lrc junto a la pista, o la etiqueta incrustada
settings-providers-save-lyrics-data-folder = Carpeta de datos
settings-providers-save-lyrics-sidecar = Archivo adjunto
settings-providers-save-lyrics-tag = Etiqueta
settings-providers-section-artist = Artista
settings-providers-section-cover-art = Carátulas
settings-providers-section-lyrics = Letras
settings-providers-section-metadata = Metadatos

## Settings: shader
settings-shader-backdrop-all-windows = Todas las ventanas
    .description = Sombrea el fondo de cada ventana: ajustes, editores, diálogos, paneles sacados a ventana. Desactivado lo deja en las ventanas del espacio de trabajo
settings-shader-backdrop-enabled = Shader de fondo
    .description = Ejecuta un shader WGSL reactivo a la música sobre el fondo de carátula, por debajo de todos los paneles. Forma parte del espacio de trabajo, así que viaja con el aspecto
settings-shader-backdrop-fallback-name = Fondo
settings-shader-backdrop-run-idle = Seguir en reposo
    .description = Sigue dibujando cuando no suena nada. La animación se queda congelada de todas formas
settings-shader-compile-error-title = Este shader no compiló
settings-shader-unread-title = No se pudo leer el archivo de este shader
settings-shader-eject-error-title = No se pudo guardar este shader como archivo
settings-shader-image-error-title = No se pudo cargar una imagen de este shader
settings-shader-unapproved-title = Este shader espera aprobación
settings-shader-unapproved-note = Elige { shader-edit-here } arriba para leerlo. { workspace-dialog-approve-apply } en el editor lo aprueba y lo ejecuta.
settings-shader-legacy-note = Sin nada enrutado, el conjunto llena los slots en su propio orden: la primera señal al slot 0, la segunda al slot 1, y así sucesivamente. La primera ruta que añadas se queda con toda la asignación.
settings-shader-overlay-enabled = Shader de superposición
    .description = Ejecuta un shader WGSL reactivo a la música sobre toda la ventana. Solo se ofrecen shaders que dejan la aplicación usable por debajo
settings-shader-scene-covers-window = Este shader es una escena, así que cubre la ventana en vez de dibujar encima. Vino de un paquete o de una configuración antigua; la lista de arriba solo ofrece shaders que dejan la aplicación usable.
settings-shader-screen-all-windows = Todas las ventanas
    .description = Sombrea también las ventanas secundarias: ajustes, estadísticas, ecualizador, paneles sacados a ventana. La cuenta atrás para revertir se queda sin sombrear de todas formas
settings-shader-screen-fallback-name = Pantalla
settings-shader-screen-run-idle = Seguir en reposo
    .description = Sigue dibujando cuando no suena nada. La animación se queda congelada de todas formas. Un shader que lee el ratón sigue al cursor con la música parada sin necesidad de esto; solo se detiene un par de segundos después que el puntero
settings-shader-section-backdrop = Shader de fondo
settings-shader-section-overlay = Shader de superposición
settings-shader-signals-block = Señales
    .description = Qué señal compartida lee cada uno de los dieciséis slots del shader
settings-shader-slots-block = Slots
    .description = Cada slot tal como llega al shader; los slots sin ruta son mandos que se ponen a mano

## Settings: sources

settings-sources-section-stations = Emisoras de radio
settings-sources-stations-find = Buscar emisoras...
settings-sources-stations-import = Importar emisoras...
settings-sources-stations-intro = Pega la URL de un stream y pulsa Intro o Añadir. Una emisora sin nombre muestra su URL
settings-sources-stations-name-placeholder = Nombre (opcional)
settings-sources-stations-none = Aún no hay emisoras
settings-sources-stations-url-placeholder = URL del flujo

## Settings: storage
settings-storage-artist-images = Imágenes de artistas
    .description = Retratos, banners y biografías descargados para las vistas de artista (artists/); los que borres se vuelven a descargar la próxima vez que se abra una vista
settings-storage-backups = Copias de seguridad
    .description = Copias de tus ajustes y tu biblioteca que rox hace antes de que una actualización los cambie (backup/), una carpeta por cada versión desde la que actualizó. Borra una carpeta cuando ya no vayas a volver a esa versión
settings-storage-catalog = Catálogo
    .description = El índice de pistas que construyen los escaneos: una fila por pista con sus etiquetas, los datos de su archivo y cualquier tramo de cue, dentro de library.db
settings-storage-cover-thumbnails = Miniaturas de carátula
    .description = Carátulas pequeñas guardadas tras su primer dibujado (thumbs.db); las que borres se rehacen según entran en pantalla
settings-storage-listening-history = Historial de escucha
    .description = Cada reproducción de la que la biblioteca guarda constancia, las suyas y todo lo que haya traído una importación de Last.fm. De ahí salen la columna de reproducciones, la ventana de estadísticas, el panel de historial y cualquier lista inteligente que ordene por reproducciones
settings-storage-logs = Registros
    .description = Lo que escribe cada ejecución para informes de fallos (logs/rox.log), rotado con un límite de tamaño para que nunca crezca mucho
settings-storage-looks-layouts = Aspectos y disposiciones
    .description = El aspecto que está usando la aplicación (workspace.json) con tus espacios de trabajo guardados y los archivos de shader volcados al lado. Pequeño, y cada byte es algo que configuraste tú
settings-storage-lyrics = Letras
    .description = Letras descargadas y editadas guardadas en el almacén propio de la aplicación (lyrics/), para que las carpetas de la biblioteca queden limpias
settings-storage-measured-tempos = Tempos medidos
    .description = Los tempos que rox contó del audio, para pistas cuyas etiquetas no llevan ninguno; los números propios de las etiquetas no se tocan. Borrarlos devuelve esas pistas a la lista de Analizar lo que falta de la página Biblioteca, para que un conteo de tiempos mejorado pueda reemplazar los números que escribió una pasada anterior
settings-storage-model-fallback-this = Este modelo
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Pesos del modelo
    .description = Los modelos descargados para el análisis acústico (models/). La página Modelos de ML es donde se descargan y se borran, una fila por modelo
settings-storage-ffmpeg = FFmpeg
    .description = El FFmpeg que rox descargó para convertir archivos y reproducir carátulas de vídeo (programs/)
settings-storage-models-empty = Modelos
    .description = Todavía nada ha descrito la biblioteca. Activar el análisis acústico en la página Biblioteca es lo que rellena esto, y cada modelo que se haya ejecutado tiene aquí su fila
settings-storage-music-files = Archivos de música
    .description = Lo que contienen las carpetas escaneadas; los archivos se quedan donde están
settings-storage-none = Ninguno
settings-storage-playlists-history = Listas e historial
    .description = Tus listas de reproducción y sus miembros, lo que has escuchado, y las notas de género de la biblioteca. Todo pequeño al lado del resto de library.db
settings-storage-reclaimable = Espacio recuperable
    .description = Páginas dentro de library.db que dejaron atrás los borrados. Las escrituras nuevas las vuelven a llenar, así que el archivo deja de crecer antes de empezar a encoger
    .keywords = vaciar compactar encoger base de datos
settings-storage-section-acoustic = Descripciones acústicas
settings-storage-section-app-data = Datos de la aplicación
settings-storage-section-caches = Cachés
settings-storage-section-diagnostics = Diagnóstico
settings-storage-section-library = Biblioteca
settings-storage-section-tempo = Tempo
settings-storage-vectors = Vectores
    .description = Lo que pesa cada descripción dentro de library.db. En una biblioteca por la que ha pasado el análisis esto es la mayor parte del archivo, un par de kilobytes por pista frente a unos cientos de bytes de etiquetas
settings-storage-waveforms = Formas de onda
    .description = La tira de picos de cada pista, guardada tras su primera reproducción; las que borres se vuelven a decodificar la próxima vez

## Settings: workspace
settings-workspace-apply-failed = No se pudo aplicar { $name }
settings-workspace-assets-add-failed = No se pudo añadir { $file }
settings-workspace-assets-adding = Añadiendo...
settings-workspace-assets-font-too-large = Esta fuente pasa de { $size } MB, lo máximo que carga rox
settings-workspace-assets-hint = Archivos que se guardan y exportan con el espacio de trabajo. Los shaders leen sus imágenes de aquí, y una fuente añadida aquí aparece en la lista de fuentes de la página Apariencia
settings-workspace-assets-kind-font = Fuentes
settings-workspace-assets-kind-image = Imágenes
settings-workspace-assets-reveal = Mostrar carpeta
settings-workspace-assets-too-many-fonts = Este espacio de trabajo ya tiene tantas fuentes como carga rox
settings-workspace-assets-unknown-kind = Un espacio de trabajo puede contener aquí imágenes y fuentes (TTF, OTF). Un SVG va en la sección Iconos, en lugar de un icono integrado
settings-workspace-icons-doesnt-parse = { $file } no se puede leer como SVG
settings-workspace-icons-embeds-image = { $file } incrusta una imagen, y un icono no puede contener una
settings-workspace-icons-edit = Editar iconos
settings-workspace-icons-filter = Filtrar iconos
settings-workspace-icons-hint = Dibuja cualquier icono integrado con un SVG propio. Guardar o exportar el espacio de trabajo lo incluye
settings-workspace-icons-none = Ningún icono coincide
settings-workspace-icons-none-replaced = Ningún icono reemplazado
settings-workspace-icons-not-replaceable = { $name } no es un icono que un espacio de trabajo pueda reemplazar
settings-workspace-icons-not-svg = { $file } no es un archivo .svg
settings-workspace-icons-off = Iconos del espacio de trabajo está desactivado en Apariencia. Fuera de esta página, rox dibuja los iconos integrados
settings-workspace-icons-replace = Reemplazar
settings-workspace-icons-replaced = Reemplazados
settings-workspace-icons-reset = Restablecer
settings-workspace-icons-too-large = { $file } ocupa más de { $kib } KiB
settings-workspace-icons-unreadable = No se pudo leer { $file }: { $reason }
settings-workspace-icons-unsaved = No se pudo guardar { $file }: { $reason }
settings-workspace-card-author = Autor
settings-workspace-card-author-placeholder = Quién lo hizo
settings-workspace-card-created = Creado el { $date }
settings-workspace-card-created-updated = Creado el { $created }, actualizado el { $updated }
settings-workspace-card-description = Descripción
settings-workspace-card-description-placeholder = A qué apunta el aspecto
settings-workspace-card-empty = Este espacio de trabajo no tiene ficha
settings-workspace-card-forked = Basado en { $name }
settings-workspace-card-forked-by = Basado en { $name } de { $author }
settings-workspace-card-hint = La ficha va dentro del archivo, así que la ve cualquiera con quien compartas este aspecto
settings-workspace-card-license = Licencia
settings-workspace-card-license-placeholder = Los términos con los que lo compartes
settings-workspace-card-save = Guardar la ficha
settings-workspace-card-updated = Actualizado el { $date }
settings-workspace-card-version = Versión
settings-workspace-card-version-placeholder = Tu propia versión, como quieras contarla
settings-workspace-card-website = Sitio web
settings-workspace-card-website-placeholder = Dónde vive
settings-workspace-composition-closed = La ventana del espacio de trabajo está cerrada
settings-workspace-composition-hint = Pasa el puntero por una fila para resaltarla en la ventana.
composition-window-title = Composición
icons-window-title = Iconos
composition-convert-title = Convertir en lienzo
composition-convert-body = Pone la disposición de esta ventana sobre un lienzo, como una sola cuadrícula o con cada grupo de pestañas como elemento propio, para mover, redimensionar y apilar entre imágenes, texto, shaders y destinos de render. Los paneles se ven igual hasta que empiezas a ordenarlos.
composition-convert-undo = No se puede deshacer. Para conservar esta disposición tal como está, guárdala antes: Espacio de trabajo y luego Guardar disposición.
composition-convert-button = Convertir...
composition-convert-done = Esta ventana ya es un lienzo, y sus elementos se ordenan en el modo de diseño.
composition-convert-empty = Esta ventana aún no tiene paneles, así que no hay nada que convertir.
settings-workspace-empty = Todavía no hay espacios de trabajo
settings-workspace-global-presets-empty = Todavía no hay preajustes globales
settings-workspace-global-presets-hint = Preajustes de panel guardados como globales. Todos los espacios de trabajo los muestran, y sus shaders viajan dentro de ellos
settings-workspace-heavy = Ocupa { $size } MB al desempaquetarse, más que la mayoría de los aspectos
settings-workspace-hint = Un espacio de trabajo es un aspecto entero: disposiciones, paleta, apariencia. Aplicar uno reemplaza los tres
settings-workspace-import-failed = No se pudo importar { $file }
settings-workspace-layout-name-placeholder = Nombre de la disposición
settings-workspace-layouts-empty = Todavía no hay disposiciones
settings-workspace-layouts-hint = Principal y mini son las dos entre las que alterna el botón de mini reproductor de la barra de menús. Una disposición con Tamaño de ventana devuelve la ventana al tamaño con que se dejó
settings-workspace-name-placeholder = Nombre del espacio de trabajo
settings-workspace-panel-preset-unknown-kind = Panel desconocido
settings-workspace-panel-presets-empty = Todavía no hay preajustes de panel
settings-workspace-panel-presets-hint-after = en cualquier menú de panel. Son solo de este espacio de trabajo; otro no los tendrá.
settings-workspace-panel-presets-hint-before = Un panel configurado cada uno, guardado desde el menú del propio panel y recuperado desde
settings-workspace-role-mini = Mini
settings-workspace-role-primary = Principal
settings-workspace-role-size = Tamaño de ventana
settings-workspace-section-assets = Archivos
settings-workspace-section-composition = Composición
settings-workspace-section-global-presets = Preajustes globales
settings-workspace-section-icons = Iconos
settings-workspace-section-layouts = Disposiciones
settings-workspace-section-panel-presets = Preajustes de panel
settings-workspace-section-workspaces = Espacios de trabajo
settings-workspace-tree-empty-slot = Slot vacío
settings-workspace-tree-split = { $axis ->
        [rows] Filas
       *[columns] Columnas
    }
settings-workspace-tree-split-placed = { $place ->
        [top] Arriba
        [middle] Centro
        [bottom] Abajo
        [left] Izquierda
        [right] Derecha
        [row] Fila { $n }
       *[column] Columna { $n }
    }: { $axis ->
        [rows] filas
       *[columns] columnas
    }
settings-workspace-tree-tabs = Pestañas
settings-workspace-tree-tabs-showing = Pestañas, se ve { $name }
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Análisis acústico
settings-analyze-nothing-scanned = Todavía no hay nada escaneado que analizar
settings-common-active = Activo
settings-common-add = Añadir
settings-common-analyze-missing = Analizar lo que falta
settings-common-built-in = Integrado
settings-common-cancel = Cancelar
settings-common-clear = Borrar
settings-common-copy = Copiar
settings-common-database = Base de datos
settings-common-delete = Eliminar
settings-common-done = Listo
settings-common-download = Descargar
settings-common-program-folders = Carpetas de programas
    .description = Carpetas donde se buscan programas antes que en el PATH, separadas como en el PATH. Añade aquí la carpeta de Homebrew si los programas que instalaste con él aparecen como ausentes
settings-common-remove = Quitar
settings-common-rescan = Volver a escanear
settings-common-reveal = Mostrar
settings-common-show-card = Ver su ficha
settings-common-stop = Detener
settings-common-stopping = Deteniendo...
settings-common-tags = Etiquetas
settings-common-tracks-count = { $count ->
    [one] { $count } pista
   *[other] { $count } pistas
}
settings-common-use = Usar
settings-confirm-apply-body = Esto reemplaza tus disposiciones, tu paleta y tu apariencia por las del espacio de trabajo.
settings-confirm-apply-imported-body = Está guardado en tus espacios de trabajo. Aplicarlo ahora reemplaza tus disposiciones, tu paleta y tu apariencia por las del espacio de trabajo.
settings-confirm-clear = Borrar
settings-confirm-clear-embeddings-body = Las descripciones se van y el espacio vuelve. Tenerlas de nuevo significa volver a pasar el análisis por todas las pistas de la biblioteca.
settings-confirm-clear-embeddings-title = ¿Borrar lo que describió "{ $model }"?
settings-confirm-clear-measured-bpm-body = Cada tempo que calculó rox vuelve a quedar sin medir; los números de las etiquetas de tus archivos se quedan. Tenerlos de nuevo significa volver a pasar el análisis de tempo por cada una de esas pistas.
settings-confirm-clear-measured-bpm-title = ¿Borrar los tempos medidos?
settings-confirm-intake = Volver a fijar
settings-confirm-intake-body = Las fechas de llegada de tu biblioteca se reemplazan y no se pueden recuperar. Las fechas de modificación pueden haber cambiado desde que se añadió una pista, así que un archivo que valoraste o etiquetaste más tarde puede recibir una fecha posterior.
settings-confirm-intake-title = ¿Volver a fijar la fecha de llegada de todas las pistas?
settings-confirm-overwrite-workspace-body = Esto reemplaza el espacio de trabajo guardado por el estado actual.
settings-confirm-overwrite-workspace-title = ¿Sobrescribir el espacio de trabajo "{ $name }"?
settings-confirm-remove-subsonic-body = Se olvida el acceso y sus pistas salen de la biblioteca. Tenerlas de nuevo significa conectar y sincronizar otra vez; desactivarlo, en cambio, las conserva.
settings-confirm-remove-subsonic-title = ¿Quitar "{ $name }"?
settings-library-remove-folder-body = La carpeta y sus pistas salen de la biblioteca, y los archivos se quedan en el disco.
settings-confirm-delete-workspace-body = Esto elimina el espacio de trabajo guardado y deja el aspecto actual como está.
settings-confirm-delete-layout-body = Esto elimina la disposición guardada y deja cada ventana como está.
settings-confirm-delete-panel-preset-body = Esto elimina el preajuste guardado y deja cada panel como está.
settings-confirm-delete-asset-body = El archivo sale del espacio de trabajo, y todo lo que lo usa lo pierde.
settings-dictionary-delete-body = Esto elimina la descarga de { $size } y conserva lo que ya romanizó.
settings-ffmpeg-delete-body = Esto elimina la descarga de { $size }. Después hará falta otro FFmpeg para convertir archivos y reproducir carátulas de vídeo.
settings-mlmodels-delete-body = Esto elimina la descarga de { $size } y conserva los vectores que ya calculó.
settings-sidebar-data-folder = Carpeta de datos
settings-sidebar-settings-file = Archivo de ajustes

## Menubar
menu-about = Acerca de
menu-analyze-tempo = Analizar el tempo...
menu-application = Aplicación
menu-apply-layout = Aplicar disposición a esta ventana
menu-apply-workspace = Aplicar espacio de trabajo
menu-build-acoustic = Crear vectores acústicos...
menu-chat = IRC
menu-close = Cerrar
menu-composition = Composición
menu-console = Consola
menu-design-mode = Modo de diseño
menu-discord = Discord
menu-empty-window = Ventana vacía
menu-equalizer = Ecualizador
menu-exit = Salir
menu-fill-sort-names = Rellenar los nombres de ordenación...
menu-help = Ayuda
menu-pick-color = Elegir un color
menu-romanize-library = Romanizar la biblioteca...
menu-download-lyrics = Descargar las letras que faltan...
menu-find-duplicates = Buscar duplicados...
menu-go-to-time = Ir a un tiempo...
menu-tag-genres = Etiquetar géneros...
menu-health = Salud de la biblioteca
menu-power-search = Búsqueda avanzada
menu-quick-play = Búsqueda
menu-command-palette = Paleta de comandos
menu-hide-menubar = Ocultar la barra de menús
menu-show-menubar = Mostrar la barra de menús
menu-import-workspace = Importar espacio de trabajo...
menu-export-workspace = Exportar espacio de trabajo...
menu-browse-workspaces = Explorar espacios de trabajo...
menu-restore-earlier-layout = Restaurar disposición anterior
menu-earlier-layout = { $when } ({ $ago })
menu-library = Biblioteca
menu-measure-replaygain = Medir ReplayGain...
menu-new-ellipsis = Nuevo...
menu-new-window = Ventana nueva
menu-new-window-from-layout = Ventana nueva desde una disposición
menu-new-window-from-panel = Ventana nueva desde un panel
menu-no-layouts = No hay disposiciones
menu-no-presets = No hay preajustes
menu-no-workspaces = No hay espacios de trabajo
menu-os-decorations = Decoraciones del sistema
menu-overlay-shader = Shader de superposición
menu-panel-built-in = Integrado
menu-panel-new = Nuevo...
menu-panel-no-layouts = No hay disposiciones
menu-panel-no-presets = No hay preajustes
menu-panel-no-workspaces = No hay espacios de trabajo
menu-panel-title = Menú
menu-panels = Paneles
menu-panels-presets = Preajustes
menu-pause = Pausa
menu-playback = Reproducción
menu-remain-in-tray = Quedarse en la bandeja
menu-report-issue = Informar de un problema
menu-rescan-library = Volver a escanear la biblioteca
menu-save-layout = Guardar disposición
menu-save-workspace = Guardar espacio de trabajo
menu-section-analyze = Analizar
menu-section-app = App
menu-section-interface = Interfaz
menu-section-layouts = Disposiciones
menu-section-maintain = Mantener
menu-section-listening = Escucha
menu-section-session = Sesión
menu-section-support = Soporte
menu-section-track = Pista
menu-section-sleep = Temporizador
menu-section-tuning = Ajuste
menu-section-built-in-panels = Paneles integrados
menu-section-add-on-panels = Paneles complementarios
menu-section-saved = Guardados
menu-settings = Ajustes
menu-signals = Señales
menu-song-theming = Color de la canción
menu-stats = Estadísticas
menu-recap = Líneas de tiempo
menu-tasks = Tareas
menu-update-available = Actualización disponible
menu-welcome = Bienvenida
menu-window = Ventana
menu-workspace = Espacio de trabajo
menu-workspace-builtin-tag = Integrado

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Mostrar { $what }
native-menu-hide = Ocultar { $what }
native-menu-turn-on = Activar { $what }
native-menu-turn-off = Desactivar { $what }
native-menu-about = Acerca de { $what }
native-menu-check-updates = Buscar actualizaciones...
native-menu-show-all = Mostrar todo

## Workspaces
workspace-apply-body = Esto reemplaza el aspecto entero: disposiciones, paleta, apariencia.
workspace-apply-imported-body = Está guardado en tus espacios de trabajo. Aplicarlo ahora reemplaza el aspecto entero: disposiciones, paleta, apariencia.
workspace-apply-updated-versions = Versión { $from } a { $to }
workspace-apply-updated-version = Ahora versión { $to }
workspace-apply-updated-body = La actualización se guardó sobre tu copia de los Complementos. Aplicarla ahora reemplaza todo el aspecto: diseños, paleta, apariencia. Restaurar aspecto anterior recupera el que tienes ahora.
workspace-applied-title = "{ $name }" aplicado
workspace-restored-title = "{ $name }" restaurado
workspace-applied-body = El aspecto que reemplazó se guarda hasta la próxima aplicación.
workspace-restore-previous = Restaurar aspecto anterior
workspace-restore-earlier-failed = No se pudo restaurar esa disposición
workspace-refreshed-title = { $name } actualizado a esta versión
workspace-refreshed-added = Añadido: { $names }.
workspace-refreshed-replaced = Actualizado: { $names }.
workspace-refreshed-removed = Quitado: { $names }.
workspace-refreshed-undo = Deshacer
workspace-refreshed-undo-failed = No se pudo deshacer la actualización
workspace-refreshed-part-colours = colores
workspace-refreshed-part-appearance = apariencia
workspace-refreshed-part-files = archivos
workspace-refreshed-part-icons = iconos
workspace-refreshed-part-signals = señales
workspace-refreshed-part-backdrop-shader = shader de fondo
workspace-refreshed-part-backdrop-renderer = renderizador de fondo
workspace-refreshed-part-main-layout = diseño principal
workspace-refreshed-part-mini-layout = diseño mini
workspace-refreshed-part-screen-shader = shader de pantalla
settings-workspace-from-addons = De los Complementos
settings-workspace-update-available = Actualización disponible
settings-workspace-previous = La última aplicación reemplazó { $name }. Se guarda hasta la próxima.
settings-workspace-previous-unnamed = La última aplicación reemplazó un aspecto sin nombre. Se guarda hasta la próxima.
workspace-apply-screen-shader-named = Aplica el shader de superposición { $name } sobre toda la ventana.
workspace-apply-screen-shader-plain = Aplica un shader de superposición sobre toda la ventana.
workspace-apply-icons = { $count ->
    [one] Reemplaza un icono integrado
   *[other] Reemplaza { $count } iconos integrados
}
workspace-apply-shader-count = { $count ->
    [one] Incluye { $count } shader: { $names }
   *[other] Incluye { $count } shaders: { $names }
}
workspace-apply-shaders-approve-body = Aprobarlos les deja correr en esta máquina. Sin ellos se ve más sencillo. En ambos casos siguen guardados en él.
workspace-apply-shaders-plain-body = Parte del aspecto de este espacio de trabajo usa shaders. Sin ellos se ve más sencillo. En ambos casos siguen guardados en él.
workspace-byline-author = de { $author }
workspace-byline-version = versión { $version }
workspace-context-add-panel = Añadir panel
workspace-dialog-apply = Aplicar
workspace-dialog-apply-title = ¿Aplicar "{ $name }"?
workspace-dialog-approve-apply = Aprobar y aplicar
workspace-dialog-cancel = Cancelar
workspace-dialog-close = Cerrar
workspace-dialog-close-title = ¿Cerrar "{ $name }"?
workspace-dialog-convert-title = ¿Convertir esta disposición en un lienzo?
workspace-dialog-convert-one = Como una cuadrícula
workspace-dialog-convert-one-body = Como una cuadrícula deja la disposición tal como está, con sus líneas divisorias, en una cuadrícula que mueves y redimensionas entera.
workspace-dialog-convert-each = Cada grupo como elemento
workspace-dialog-convert-each-body = Cada grupo como elemento convierte cada grupo de pestañas en una cuadrícula propia, donde está ahora, para moverla, redimensionarla y apilarla por separado. Las líneas divisorias entre grupos desaparecen, así que redimensionar uno ya no mueve a sus vecinos.
workspace-dialog-convert-body = En los dos casos los paneles se ven igual hasta que los ordenas. No se puede deshacer, así que guarda antes la disposición si quieres recuperarla.
workspace-convert-already = Esta ventana ya es un lienzo.
workspace-convert-empty = No hay nada que convertir: esta ventana aún no tiene paneles.
workspace-export-body = Estos datos van en el archivo, así que los verá quien lo abra. Un espacio de trabajo guardado también los conserva.
workspace-export-body-once = Estos datos van en el archivo, así que los verá quien lo abra.
workspace-export-fork = Exportar como versión propia
    .description = Empieza con sus propios datos y menciona el original. Desactívalo para conservar el nombre y los datos del original.
workspace-export-unnamed = Una versión propia necesita su propio nombre.
workspace-export-name = Nombre
workspace-dialog-export = Exportar
workspace-dialog-layout-name-placeholder = Nombre de la disposición
workspace-dialog-not-now = Ahora no
workspace-dialog-overwrite = Sobrescribir
workspace-dialog-overwrite-title = ¿Sobrescribir "{ $name }"?
workspace-dialog-delete-title = ¿Eliminar "{ $name }"?
workspace-dialog-remove-title = ¿Quitar "{ $name }"?
workspace-dialog-save = Guardar
workspace-dialog-save-layout-title = Guardar disposición
workspace-dialog-save-workspace-title = Guardar espacio de trabajo
workspace-dialog-with-shaders = Con shaders
workspace-dialog-without-shaders = Sin shaders
workspace-dialog-workspace-name-placeholder = Nombre del espacio de trabajo
workspace-drop-add-queue = Añadir a la cola
workspace-drop-play-now = Reproducir ahora
workspace-hint-or = o
workspace-hint-then = y luego
workspace-import = Importar
workspace-launcher-hint = Añade tu primer panel para empezar a construir, o elige un preajuste en Espacio de trabajo > Aplicar espacio de trabajo
workspace-launcher-need-help = ¿Necesitas ayuda?
workspace-launcher-open-welcome = Abrir la ventana de bienvenida
workspace-launcher-title = Una ventana vacía
workspaces-window-title = Explorar espacios de trabajo
workspaces-window-heading = Explorar espacios de trabajo
workspaces-window-lead = Elige uno para aplicarlo. Espacio de trabajo > Restaurar disposición anterior recupera lo que tenías.
workspaces-window-count = { $count ->
    [one] { $count } espacio de trabajo
   *[other] { $count } espacios de trabajo
}
workspaces-window-shelf-all = Todos
workspaces-window-shelf-built-in = Integrados
workspaces-window-shelf-saved = Guardados
workspaces-window-find-placeholder = Buscar espacios de trabajo
workspaces-window-none = Ningún espacio de trabajo coincide
workspaces-window-tag-live = En uso
workspaces-window-export = Exportar
workspaces-window-delete = Eliminar
workspaces-window-delete-ask = ¿Eliminar { $name }?
workspaces-window-get-more = Obtener más
workspace-layout-apply-body = Esto reemplaza la disposición actual de esta ventana.
workspace-layout-overwrite-body = Esto reemplaza la disposición guardada por la actual.
workspace-layout-preset-restore-failed = No se pudo restaurar el preajuste de disposición de esta ventana, así que arranca vacía.
workspace-layout-restore-failed = No se pudo restaurar la disposición guardada, así que esta ventana arranca vacía.
workspace-mini-tip-back = Volver a la disposición completa
workspace-mini-tip-shrink = Encoger al mini reproductor
workspace-overwrite-body = Esto reemplaza el espacio de trabajo guardado por el aspecto actual.
workspace-panel-locked-close-body = Este panel está fijado en su sitio. Cerrarlo lo saca de la disposición.
workspace-trash-title = { $count ->
    [one] ¿Mover 1 archivo a la papelera?
   *[other] ¿Mover { $count } archivos a la papelera?
}
workspace-trash-body = Los archivos de la papelera salen de la biblioteca y de sus carpetas, y se quedan en ella hasta que se vacíe.
workspace-dialog-trash = Mover a la papelera
workspace-trash-done = { $count ->
    [one] 1 archivo movido a la papelera
   *[other] { $count } archivos movidos a la papelera
}
workspace-trash-failed = { $failed } de { $count } no se pudieron mover a la papelera
workspace-trash-not-files = Solo las pistas que son un archivo propio pueden ir a la papelera
workspace-save-current = Guardar el actual
workspace-screen-shader-hint-before = Desactívalo cuando quieras con
workspace-workspace-restore-failed = No se pudo restaurar la disposición del espacio de trabajo, así que esta ventana arranca vacía.

## Tasks window
tasks-acoustic-all-described = { $count ->
    [one] La única pista escaneada está descrita por { $label }
   *[other] Las { $count } pistas escaneadas están descritas por { $label }
}
tasks-acoustic-off = Describir cómo suenan las pistas está desactivado en Ajustes, dentro de Biblioteca
tasks-acoustic-partial = { $label } describe { $embedded } de { $total } pistas escaneadas
tasks-analyzing = Analizando { $progress }
tasks-bake-writing = Escribiendo etiquetas...
tasks-chip-count = { $count } tareas
tasks-convert-starting = Arrancando ffmpeg...
tasks-converting = Convirtiendo { $progress }
tasks-count-of-total = { $done } de { $total }
tasks-embedding = Incrustando { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } con { $workers }
tasks-import-failed = La última importación falló: { $error }
tasks-import-reading = Leyendo la lista de favoritas...
tasks-import-unmatched = { $count ->
    [one] { $count } no tenía equivalente en esta biblioteca
   *[other] { $count } no tenían equivalente en esta biblioteca
}
tasks-importing = Importando { $progress }
tasks-job-acoustic = Análisis acústico
tasks-job-convert = Convertir audio
tasks-job-loved-import = Pistas favoritas de Last.fm
tasks-job-plays-import = Recuentos de reproducciones de Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Escaneo de la biblioteca
tasks-job-tempo = Análisis de tempo
tasks-last-pass-stopped = La última pasada se detuvo: { $reason }
tasks-last-run-finished = { $count ->
    [one] La última ejecución terminó, { $count } hecha
   *[other] La última ejecución terminó, { $count } hechas
}
tasks-last-run-stopped = La última ejecución se detuvo tras { $count }
tasks-library-busy = La biblioteca está ocupada
tasks-library-scanning = La biblioteca está escaneando
tasks-measuring = Midiendo { $progress }
tasks-model-downloading = Todavía se está descargando un modelo
tasks-no-library-window = No hay ninguna ventana de biblioteca abierta, así que esto no se puede arrancar desde aquí
tasks-nothing-to-measure = Todavía no hay nada escaneado que medir
tasks-nothing-to-analyze = Todavía no hay nada escaneado que analizar
tasks-rg-all-gain = { $count ->
    [one] La única pista tiene una ganancia con la que sonar
   *[other] Las { $count } pistas tienen una ganancia con la que sonar
}
tasks-rg-partial = { $missing ->
    [one] { $missing } de { $total } pistas no tiene ganancia
   *[other] { $missing } de { $total } pistas no tienen ganancia
}
tasks-scan-folder-count = { $count ->
    [one] { $count } carpeta
   *[other] { $count } carpetas
}
tasks-scan-last-scanned = { $folders }, escaneadas hace { $ago }
tasks-scan-never-scanned = { $folders }, nunca escaneadas
tasks-scan-no-folders = Todavía no has añadido carpetas. Añade una en Ajustes, dentro de Biblioteca
tasks-start-analyze-missing = Analizar lo que falta
tasks-start-measure-missing = Medir lo que falta
tasks-start-rescan = Volver a escanear
tasks-stop = Detener
tasks-stopping = Deteniendo...
tasks-tempo-all = { $count ->
    [one] La única pista tiene tempo
   *[other] Las { $count } pistas tienen tempo
}
tasks-tempo-counted = { $count ->
    [one] La única pista tiene tempo
   *[other] { $count } pistas tienen tempo
}
tasks-tempo-off = Averiguar a qué velocidad van las pistas está desactivado en Ajustes, dentro de Biblioteca
tasks-tempo-partial = { $missing ->
    [one] { $missing } de { $total } pistas no tiene tempo
   *[other] { $missing } de { $total } pistas no tienen tempo
}
tasks-tempo-refused = { $count ->
    [one] rox no pudo contar el pulso de 1 pista
   *[other] rox no pudo contar el pulso de { $count } pistas
}
tasks-timing = Contando { $progress }
tasks-filling = Rellenando { $progress }
tasks-job-sortnames = Nombres de ordenación
tasks-sortnames-all = { $count ->
    [one] El único artista tiene nombre de ordenación
   *[other] Los { $count } artistas tienen nombre de ordenación
}
tasks-sortnames-non-latin = , { $count } de ellos fuera del alfabeto latino, { $estimate }
tasks-sortnames-nothing = Todavía no hay nada escaneado que buscar
tasks-sortnames-partial = { $missing } de { $total } artistas no tienen nombre de ordenación
tasks-start-fill-missing = Rellenar lo que falta
tasks-job-romanize = Romanizar
tasks-reading-takes = , leerlos tarda { $estimate }
tasks-romanize-all = { $count ->
    [one] El único título, álbum o artista tiene nombre de ordenación
   *[other] Los { $count } títulos, álbumes y artistas tienen nombre de ordenación
}
tasks-romanize-nothing = Todavía no hay nada escaneado que leer
tasks-romanize-partial = { $missing } de { $total } títulos, álbumes y artistas no tienen nombre de ordenación
tasks-romanizing = Leyendo { $progress }
tasks-romanize-skipped = Se omitieron { $count } por falta del diccionario japonés
tasks-romanize-skipping = { $kanji } de ellos son kanji y necesitan el diccionario japonés de Ajustes > Biblioteca
tasks-start-romanize = Romanizar
tasks-tip = Abrir las tareas de la biblioteca
tasks-window-title = rox - Tareas
tasks-working-out-missing = Calculando lo que falta

## Stats window
stats-artist-chip = Artista: { $artist }
stats-artist-clear = Volver a todo
stats-artists-aside = haz clic en uno para centrar la página en él
stats-bars-daily = Barras diarias, haz clic en una para abrirla
stats-bars-days = Barras de { $days } días, haz clic en una para abrirlas
stats-bars-hourly = Barras por hora, la vista más cercana
stats-bars-hours = Barras de { $hours } horas, haz clic en una para abrir su día
stats-bars-weekly = Barras semanales, haz clic en una para abrirla
stats-bucket-days = del { $from } al { $to }
stats-bucket-hours = { $date }, de { $from } a { $to }
stats-bucket-listens = { $count ->
    [one] { $count } escucha ({ $date })
   *[other] { $count } escuchas ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = y { $rest }
stats-change-against = { $period ->
    [week] frente a la semana anterior
    [month] frente a los 30 días anteriores
    [year] frente al año anterior
    [day] frente al día anterior
   *[days] frente a los { $days } días anteriores
}
stats-change-none = { $period ->
    [week] nada la semana anterior
    [month] nada en los 30 días anteriores
    [year] nada el año anterior
    [day] nada el día anterior
   *[days] nada en los { $days } días anteriores
}
stats-chart-end-day = Medianoche
stats-chart-start-all = Primera escucha
stats-chart-start-month = Hace 30 días
stats-chart-start-week = Hace 7 días
stats-chart-start-year = Hace un año
stats-click-opens = El clic abre las estadísticas
stats-click-section = Clic
stats-count-menu = Cantidad
    .description = Sobre qué ventana de tiempo cuenta escuchas el número; la lista al pasar el cursor las muestra siempre todas
stats-empty-all = Todavía no hay escuchas
stats-empty-range = No hay escuchas en este rango
stats-empty-repeats = Ninguna canción se escuchó más de una vez en este rango
stats-headline-artist = { $artist }, { $range }
stats-library-aside = lo que tienes y no escuchas
stats-library-held = { $tracks } pistas, { $size } en memoria
stats-library-never = nunca reproducidas
stats-library-never-play = Mezclarlas
stats-library-once = reproducidas una vez
stats-library-once-play = Darles otra oportunidad
stats-library-played = { $count ->
    [one] { $played } de { $tracks } pista reproducida al menos una vez
   *[other] { $played } de { $tracks } pistas reproducidas al menos una vez
}
stats-library-quiet = { $count ->
    [one] álbum sin escuchar desde hace un año
   *[other] álbumes sin escuchar desde hace un año
}
stats-library-quiet-play = Poner uno
stats-measure-plays = Reproducciones
stats-measure-time = Tiempo
stats-now = Ahora
stats-open = Abrir estadísticas
stats-open-on-click = Abrir las estadísticas al hacer clic
    .description = Haz clic en el widget para abrir la ventana de estadísticas, el registro completo de escuchas
stats-play-these-tracks = Reproducir estas pistas
stats-play-this-track = Reproducir esta pista
stats-plays-count = { $count ->
    [one] { $count } reproducción
   *[other] { $count } reproducciones
}
stats-range-all = Desde siempre
stats-range-all-short = Todo
stats-range-day-short = Día
stats-range-month = Este mes
stats-range-month-short = Mes
stats-range-span = Del { $from } al { $to }
stats-range-today = Hoy
stats-range-week = Esta semana
stats-range-week-short = Semana
stats-range-year = Este año
stats-range-year-short = Año
stats-rank-new = nuevo
stats-readout-section = Lectura
stats-section-albums-by = Álbumes más escuchados de { $artist }
stats-section-alongside = Escuchados a la vez
stats-section-genres-of = Géneros más escuchados de { $artist }
stats-section-last-listens = Últimas escuchas
stats-section-library = Tu biblioteca
stats-section-listens = Escuchas
stats-section-listens-over-time = Escuchas a lo largo del tiempo
stats-section-recent-listens = Escuchas recientes
stats-section-time = Tiempo escuchado
stats-section-time-over-time = Escucha en el tiempo
stats-section-top-albums = Álbumes más escuchados
stats-section-top-artists = Artistas más escuchados
stats-section-top-genres = Géneros más escuchados
stats-section-top-playlists = Listas más escuchadas
stats-section-top-stations = Emisoras más escuchadas
stats-section-top-tracks = Pistas más escuchadas
stats-section-tracks-by = Pistas más escuchadas de { $artist }
stats-show-change = Mostrar el cambio
    .description = Añade una ficha con cómo se compara el periodo con el anterior, arriba o abajo; Desde siempre no tiene nada detrás
stats-show-number = Mostrar el número
    .description = Dibuja la cantidad junto al icono; desactivado deja un icono a secas con las cantidades al pasar el cursor
stats-since = desde el { $date }
stats-station-no-songs = No se oyó ningún título en este periodo
stats-title = Widget de estadísticas
stats-tooltip-listens = Escuchas
stats-unknown-row = No está en tu biblioteca; reprodúcela desde el panel Historial
stats-window-title = rox - Estadísticas

## Las líneas de tiempo: un año natural de escucha en una página

recap-all-headline = Desde { $year } has escuchado { $time }
recap-all-rows = Una línea por año
recap-all-rows-sub = haz clic en un año para abrirlo
recap-all-years = Todos los años
recap-arrivals = Llegadas
recap-arrivals-sub = álbumes en el orden en que aparecieron
recap-breadth = Amplitud
recap-breadth-albums = Álbumes
recap-breadth-artists = Artistas
recap-breadth-before = { $count } en { $year }
recap-breadth-mark = La marca indica dónde quedó { $year }
recap-breadth-songs = Canciones
recap-breadth-sub = cuánta música distinta
recap-card-day = Día más largo
recap-card-hour = Hora con más escucha
recap-card-measured = Medido vs. estimado
recap-card-month = Mes con más escucha
recap-card-new = Escuchado por primera vez
recap-card-weekday = Día de la semana con más escucha
recap-click-play = Haz clic para reproducir
recap-clock = Reloj de escucha
recap-clock-usual = Normalmente { $hour }
recap-colours = Colores de género
recap-colours-shift = Desplazamiento
recap-colours-spectrum = Espectro
recap-colours-tonal = Tonal
recap-copy = Copiar imagen
recap-day-headline = El { $day } escuchaste { $time }
recap-day-longest = El día más largo de { $year }
recap-days = Día a día
recap-days-hint = Haz clic en un día para abrirlo
recap-days-sub = cada día en el color de quien se lo llevó
recap-decade = Años { $year }
recap-decade-unknown = Desconocido
recap-decades = Música por década
recap-decades-sub = cuándo se publicó lo que escuchaste
recap-empty = Todavía no se ha escuchado nada
recap-eras = Etapas
recap-eras-sub = de quién fue el año, y cuándo
recap-estimated = { $time } contado con la duración de cada pista
recap-genres = Géneros a lo largo del año
recap-genres-hint = Haz clic en un mes para abrirlo
recap-genres-sub = de qué estuvieron hechos los meses
recap-habit-concentration = Concentración
recap-habit-concentration-means = Tiempo con tus diez artistas más escuchados
recap-habit-consistency = Constancia
recap-habit-consistency-means = Días con alguna escucha
recap-habit-discovery = Descubrimiento
recap-habit-discovery-means = Tiempo con canciones nuevas para ti
recap-habit-replay = Repetición
recap-habit-replay-means = Reproducciones que fueron repeticiones
recap-habit-variance = Variación
recap-habit-variance-means = Lo desiguales que fueron los días
recap-habits = Huella
recap-habits-hint = Constancia: días con alguna escucha. Descubrimiento: tiempo con canciones nuevas para ti. Variación: lo desiguales que fueron los días. Concentración: tiempo con tus diez artistas más escuchados. Repetición: reproducciones que fueron repeticiones.
recap-headline = En { $year } escuchaste { $time }
recap-hours = Hora a hora
recap-image-failed = No se pudo crear la imagen: { $error }
recap-lifelines = Líneas de vida
recap-lifelines-sub = primera escucha, última escucha y el pico
recap-measured = { $time } medido al reproducirse
recap-moment-arrival = { $songs ->
    [one] Llega { $artist }: { $songs } canción en un día, nunca escuchada antes
   *[other] Llega { $artist }: { $songs } canciones en un día, ninguna escuchada antes
}
recap-moment-first = La primera escucha del año fue { $title } de { $artist }
recap-moment-longest = El día más largo: { $time }
recap-moment-return = { $months ->
    [one] { $artist } vuelve tras { $months } mes de ausencia
   *[other] { $artist } vuelve tras { $months } meses de ausencia
}
recap-moment-return-years = { $years ->
    [one] { $artist } vuelve tras { $years } año de ausencia
   *[other] { $artist } vuelve tras { $years } años de ausencia
}
recap-moment-whole = { $times ->
    [one] { $album } sonó de principio a fin
   *[other] { $album } sonó de principio a fin { $times } veces
}
recap-moments = Momentos
recap-moments-sub = con fecha, y cada uno se vuelve a reproducir
recap-month-busiest = El mes con más escucha de { $year }
recap-month-headline = En { $month } escuchaste { $time }
recap-month-of-year = { $month } de { $year }
recap-month-share = { $share } de { $year }
recap-new-artists = { $count ->
    [one] { $count } artista nuevo
   *[other] { $count } artistas nuevos
}
recap-new-songs = { $count ->
    [one] { $count } canción nueva
   *[other] { $count } canciones nuevas
}
recap-open = Líneas de tiempo
recap-replay = Volver a reproducir
recap-replay-day = Volver a reproducir el día
recap-replay-nothing = Nada de entonces está en la biblioteca para reproducir
recap-replay-week = Volver a reproducir la semana
recap-ridges = Una línea por semana, enero al fondo y diciembre delante, de lunes a domingo de izquierda a derecha, que sube con las horas escuchadas
recap-ridges-hint = Señala una línea para ver lo que escuchaste esa semana y haz clic para abrirla
recap-ridges-rows = Una fila por semana, enero arriba y diciembre abajo, de lunes a domingo de izquierda a derecha, más intensa cuanto más escuchaste
recap-ridges-rows-hint = Señala una fila para ver lo que escuchaste esa semana y haz clic para abrirla
recap-save = Guardar imagen
recap-sittings-hint = Cada bloque es una sesión, y un clic vuelve a reproducir desde ahí
recap-style = Estilo
recap-style-plate = Placa
recap-style-poster = Póster
recap-style-print = Impresión
recap-style-vector = Vectorial
recap-style-wire = Alambre
recap-taste = Cómo cambió tu gusto
recap-taste-hint = Cada año se dibuja con la misma altura, así un año tranquilo también muestra de qué estuvo hecho
recap-taste-sub = el tiempo de cada año por género, como parte de ese año
recap-thats = Equivale a { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Tu año habitual
recap-weeks = Semana a semana
recap-window-title = rox - Líneas de tiempo
recap-week = { $from } a { $to }
recap-week-busiest = La semana con más escucha de { $year }
recap-week-click = Haz clic para abrir esta semana
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, sobre todo { $artist }
recap-week-days-sub = cada hora más marcada cuanto más escuchaste
recap-week-headline = Esa semana escuchaste { $time }
recap-week-most = Lo más escuchado esta semana
recap-week-nothing = No hay nada de esta semana en la biblioteca para reproducir
recap-week-quiet = Nada escuchado
recap-week-song = { $title } de { $artist }
recap-year-label = Año
stats-export-range = Exportar escuchas: { $range }
stats-export-artist = Solo { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = No se pudieron exportar las escuchas

## Panel de saludo y tarjetas del widget de estadísticas

greeting-afternoon = Buenas tardes
greeting-afternoon-from = Tarde desde
    .description = La hora en que empieza el saludo de la tarde
greeting-evening = Buenas noches
greeting-evening-from = Noche desde
    .description = La hora en que empieza el saludo de la noche
greeting-hours-section = Horas
greeting-morning = Buenos días
greeting-morning-from = Mañana desde
    .description = La hora, en el reloj de este equipo, en que empieza el saludo de la mañana
greeting-night = ¿Aún en pie?
greeting-night-from = Madrugada desde
    .description = La hora en que empieza el saludo de la madrugada. Dos saludos en la misma hora dejan fuera el anterior
greeting-show-totals = Mostrar los totales de la biblioteca
    .description = Una línea bajo el saludo con las pistas, álbumes, artistas y el tiempo total de la biblioteca
greeting-text-section = Texto
greeting-text-size = Tamaño del texto
greeting-title = Saludo
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Iconos de las tarjetas
    .description = Un icono junto a la etiqueta de cada tarjeta
stats-card-none = Nada todavía
stats-card-plays = Reproducciones
stats-card-top-album = Álbum más escuchado
stats-card-top-artist = Artista más escuchado
stats-cards-section = Tarjetas
stats-layout = Disposición
    .description = Compacto pone el icono y el número en una línea; Tarjetas dibuja cada estadística como una tarjeta, en una fila que salta de línea
stats-layout-cards = Tarjetas
stats-layout-compact = Compacto

## Borrar el historial de escucha: la confirmación que levantan la
## ventana de estadísticas y la página de almacenamiento.

listens-clear-body = { $imported } de { $total } escuchas vienen de una importación de Last.fm: con fecha donde la cuenta sabía cuándo, repartidas por los años donde solo quedaba un recuento. Borrar solo esas mantiene las escuchas que rox vio ocurrir; borrarlo todo deja la biblioteca sin ningún historial.
listens-clear-body-plain = { $listens }, ninguna de una importación: rox las vio ocurrir todas. Borrar deja la biblioteca sin ningún historial.
listens-clear-button = Borrar historial
listens-clear-everything = Borrarlo todo
listens-clear-imported = Borrar importadas
listens-clear-title = ¿Borrar el historial de escucha?
listens-count = { $count ->
    [one] { $count } escucha
   *[other] { $count } escuchas
}

## Library health window

health-caption-art = { $albums } de { $total }, { $tracks }
health-caption-duplicates = { $groups } en { $tracks }
health-caption-formats = { $unwritable } de { $total }
health-caption-gaps = { $albums } de { $total }
health-caption-missing = { $missing } que faltan de { $total }
health-caption-sort = Artistas del álbum { $album_artists }, álbumes { $albums }, títulos { $titles }
health-caption-split = { $tagged } etiquetados, { $measured } medidos, { $missing } faltantes
health-caption-split-refused = { $tagged } etiquetados, { $measured } medidos, { $missing } faltantes, { $refused } sin pulso
health-checks-menu = Etiquetas contadas
    .description = Cuáles de las cinco etiquetas principales cuenta la lectura; la lista al pasar el cursor siempre las muestra todas
health-click-opens = El clic abre la salud de la biblioteca
health-click-section = Clic
health-complete = No falta nada
health-count-groups = { $count ->
    [one] { $count } grupo
   *[other] { $count } grupos
}
health-desc-acoustic = Pistas sin huella acústica, así que no se les puede encontrar nada parecido.
health-desc-art = Álbumes sin carátula, ni incrustada en los archivos ni junto a ellos como imagen.
health-desc-duplicates = Grupos de pistas que comparten artista y título y duran más o menos lo mismo.
health-desc-gaps = Álbumes cuya numeración de pistas se salta un número, o donde alguna pista no lleva ninguno.
health-desc-genre = Pistas cuyos archivos no llevan género.
health-desc-rating = Pistas que aún no has valorado.
health-desc-replaygain = Pistas sin medición de volumen, así que suenan más altas o más bajas que el resto.
health-desc-sort-names = Cuántos nombres llevan nombre de ordenación, la grafía que decide su lugar alfabético.
health-desc-tempo = Pistas sin tempo, que es justo lo que leen la ordenación y la coincidencia por BPM.
health-desc-writable = Pistas en formatos que rox puede leer pero en los que no puede escribir etiquetas. Una variante rara de MP4 fragmentado también rechaza la escritura y no se cuenta aquí.
health-desc-year = Pistas sin año de publicación.
health-drill = Mostrar estos
health-fix-analyze = Analizar lo que falta
health-fix-duplicates = Abrir duplicados
health-fix-genres = Etiquetar géneros
health-fix-measure = Medir lo que falta
health-fix-fill = Rellenar lo que falta
health-measuring-art = Explorando carátulas de álbum, { $done } de { $total }
health-measuring-duplicates = Comparando duplicados
health-measuring-formats = Leyendo formatos de archivo
health-measuring-gaps = Comprobando números de pista
health-open = Abrir la salud de la biblioteca
health-open-on-click = Abrir la salud de la biblioteca al hacer clic
    .description = Haz clic en el widget para abrir la ventana de salud de la biblioteca, donde se desglosa la cobertura
health-overview-complete = { $complete } de { $total } totalmente etiquetados
health-overview-missing = { $missing } faltantes
health-readout-section = Lectura
health-running = En curso
health-section-audio = Audio
health-section-files = Archivos y estructura
health-section-overview = Resumen
health-section-tags = Etiquetas
health-show-percent = Mostrar el porcentaje
    .description = Dibuja la cobertura junto al icono; desactivado deja un icono a secas con las cantidades al pasar el cursor
health-tile-acoustic = Vectores acústicos
health-tile-album = Álbum
health-tile-art = Carátula del álbum
health-tile-artist = Artista
health-tile-duplicates = Duplicados
health-tile-gaps = Huecos de álbum
health-tile-genre = Género
health-tile-rating = Valoración
health-tile-replaygain = ReplayGain
health-tile-sort-names = Nombres de ordenación
health-tile-tempo = Tempo
health-tile-writable = No compatibles
health-tile-year = Año
health-tile-title = Título
health-tooltip-missing = Etiquetas faltantes
health-waiting = En espera
health-widget-title = Widget de salud
health-window-title = rox - Salud de la biblioteca

## Power search window

power-search-open = Abrir en Búsqueda avanzada
power-search-hide-column = Ocultar la columna
power-search-save = Guardar como
search-seed-caption = { $source }: { $count }
search-window-title = rox - Búsqueda avanzada

## About window
about-back = Atrás
about-check-failed = No se pudo llegar a GitHub
about-check-for-updates = Buscar actualizaciones
about-checking = Comprobando...
about-download = Descargar
about-downloading = Descargando... { $percent }%
about-get-it = Conseguirla
about-license-lead = rox es software libre bajo la GNU AGPLv3. El código está en
about-major-backup = Una copia de cada archivo que cambia queda en la carpeta backup/{ $current } dentro de tu carpeta de datos.
about-major-candidate = Esta es una versión candidata.
about-major-confirm = Descargar e instalar
about-major-converts = La v{ $version } convierte tus ajustes, espacios de trabajo y biblioteca a un formato nuevo que rox v{ $major } no puede leer.
about-major-elsewhere = La v{ $version } es una nueva versión mayor. Se instala desde la última versión de rox v{ $major }.
about-major-update = Actualizar a la v{ $version }
about-notice-lead = Deberías haber recibido una copia de la licencia con este programa. Si no, mira en
about-release-notes = Notas de la versión
about-restart-now = Reiniciar ahora
about-third-party = Licencias de terceros
about-up-to-date = Tienes la última versión
about-update-failed = La actualización falló: { $error }
about-version-available = La versión { $version } está disponible
about-version-ready = La versión { $version } está lista
about-window-title = rox - Acerca de

## FFmpeg setup window

ffmpeg-setup-open = Configurar FFmpeg...
ffmpeg-setup-title = Configurar FFmpeg
ffmpeg-setup-about = rox usa FFmpeg para convertir archivos y reproducir carátulas de vídeo.
ffmpeg-setup-missing = No está instalado en este equipo.
ffmpeg-setup-set-path = El FFmpeg indicado en Ajustes no se ejecuta: { $path }. Al descargar uno se borra ese ajuste.
ffmpeg-setup-label-download = Descarga
ffmpeg-setup-label-from = Origen
ffmpeg-setup-label-license = Licencia
ffmpeg-setup-label-folder = Se guarda en
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } en disco)
ffmpeg-setup-from-imageio = { $host }, empaquetado por el proyecto imageio
ffmpeg-setup-from-riedl = { $host }, compilado por Martin Riedl
ffmpeg-setup-license = GPL versión 3 o posterior
ffmpeg-setup-choose = Elegir un archivo...
ffmpeg-setup-testing = Comprobando que el archivo se ejecuta
ffmpeg-setup-downloading = Descargando FFmpeg: { $done } de { $total }
ffmpeg-setup-wrong-file = El archivo descargado no es el que rox espera, así que se eliminó. No se instaló nada.
ffmpeg-setup-wont-run = FFmpeg se descargó, pero no se ejecuta en este sistema, así que se eliminó.
ffmpeg-setup-failed = No se pudo descargar FFmpeg: { $reason }
ffmpeg-setup-no-build = No hay ninguna descarga de FFmpeg para este sistema. Instala FFmpeg por tu cuenta o elige su archivo.
ffmpeg-setup-ready = FFmpeg está listo.

## Licenses window

licenses-none-match = Nada coincide con la búsqueda.
licenses-repository = Repositorio
licenses-search = Buscar por nombre o licencia
licenses-source = Origen
licenses-unnamed = Sin licencia indicada
licenses-window-title = rox - Licencias

## Launch failures
launch-window-failed = rox no pudo abrir su ventana: { $reason }. Comprueba que rox se inició dentro de una sesión de escritorio.
launch-no-display = rox no tiene una pantalla donde abrir una ventana: no están definidas ni WAYLAND_DISPLAY ni DISPLAY. Inicia rox dentro de una sesión de escritorio.
launch-no-wayland = rox no pudo conectar con el compositor Wayland en { $socket }. Comprueba que la sesión de escritorio está en marcha y que WAYLAND_DISPLAY indica su socket.
launch-no-wayland-x11 = DISPLAY también está definida: quita WAYLAND_DISPLAY para iniciar rox en X11.
launch-no-x11 = rox no pudo conectar con la pantalla X11 { $display }: { $reason }. Comprueba que el servidor X está en marcha y que este usuario puede conectarse.
launch-no-gpu = rox no pudo iniciar el controlador gráfico: { $reason }. Comprueba que hay un controlador Vulkan instalado para esta GPU.
launch-not-answering = rox ya se está ejecutando con esta carpeta de datos, pero no respondió en 5 segundos. Si su ventana dejó de responder, ciérrala o termina el proceso y vuelve a iniciar rox.
launch-not-answering-pid = Su identificador de proceso es { $pid }.
launch-consent-title = ¿Convertir estos datos para rox v2?
launch-consent = La v{ $version } fue la última en usar esta carpeta de datos.
launch-consent-copies = Primero, rox copia los archivos de la v{ $version } en la carpeta backup/{ $version } dentro de la carpeta de datos.
launch-consent-changes = Después convierte tus ajustes, espacios de trabajo y biblioteca a un formato nuevo que rox v1 no puede leer.
launch-consent-convert = Convertir
launch-consent-no-window = rox necesita una ventana para preguntarlo. No se cambió nada.
launch-refused-older-title = Estos datos necesitan primero la v{ $version }
launch-refused-older = rox v2 abre datos guardados por la v{ $version }. Esta carpeta de datos la usó por última vez una versión anterior. Actualiza a la v{ $version }, ábrela una vez y vuelve a iniciar rox v2. Ninguno de tus datos se modificó.
launch-refused-older-files = rox v2 abre datos guardados por la v{ $version }. Algunos archivos de esta carpeta de datos son de una versión anterior. Ábrela una vez con la v{ $version } y vuelve a iniciar rox v2. Ninguno de tus datos se modificó.
launch-refused-older-stamped = rox v2 abre datos guardados por la v{ $version }. Esta carpeta de datos la usó por última vez la v{ $found }. Actualiza a la v{ $version }, ábrela una vez y vuelve a iniciar rox v2. Ninguno de tus datos se modificó.
launch-refused-newer-title = Estos datos son de un rox más reciente
launch-refused-newer = Una versión más reciente de rox guardó esta carpeta de datos. Actualiza rox para abrirla. Ninguno de tus datos se modificó.
launch-refused-backup-title = rox no pudo hacer una copia de seguridad de tus datos
launch-refused-backup = Antes de cambiar nada, rox v2 copia los archivos que dejó la v{ $version } en backup/{ $version } dentro de la carpeta de datos. Esa copia falló: { $reason }. Ninguno de tus datos se modificó.
launch-refused-stamp-title = rox v2 no pudo hacerse cargo de esta carpeta de datos
launch-refused-stamp = rox v2 copió tus archivos de la v{ $version } en la carpeta backup/{ $version }, pero después no pudo escribir su propia marca en la carpeta de datos. Esa escritura falló: { $reason }. No se convirtió nada. Comprueba que se pueda escribir en la carpeta y vuelve a iniciar rox v2.
launch-refused-running-title = Cierra primero el rox anterior
launch-refused-running = Un rox anterior se está ejecutando con esta carpeta de datos. Ciérralo y luego inicia rox v2. Ninguno de tus datos se modificó.
launch-refused-folder = Carpeta de datos: { $folder }
launch-open-folder = Abrir carpeta
launch-refused-get = Obtener la v{ $version }
launch-refused-get-latest = Obtener el rox más reciente
launch-refused-quit = Salir

## Welcome window
welcome-add-folder = Añadir carpeta
welcome-and = y
welcome-back = Atrás
welcome-card-menubar-title = Barra de menús
welcome-card-music-title = Música
welcome-card-panels-title = Paneles
welcome-card-playback-title = Reproducción
welcome-card-rearranging-title = Reorganizar
welcome-card-settings-title = Ajustes
welcome-close = Cerrar
welcome-design-mode-note = El modo de diseño permite añadirlos y moverlos. Actívalo con el botón del extremo izquierdo de la barra de menús.
welcome-done = Listo
welcome-drop-note = Suéltalo en el borde de un panel para dividir ahí, en el medio para compartir un grupo de pestañas, o fuera de la ventana para que sea su propia ventana.
welcome-key-left-click = Clic izquierdo
welcome-key-middle-mouse = Botón central
welcome-layout-note = Guarda una organización como disposición; un espacio de trabajo junta disposiciones y paleta en un aspecto que se puede compartir.
welcome-menu-add = Añadir al menú de aplicaciones
welcome-menu-failed = No se pudo añadir la entrada del menú
welcome-menu-not-now = Ahora no
welcome-menu-note = Un AppImage no se registra solo. Esto añade una entrada de lanzador y las asociaciones de archivos de audio; nada fuera de tu carpeta personal cambia.
welcome-menu-title = ¿Añadir rox al menú de aplicaciones?
welcome-menubar-after = dos veces para dejarla fija.
welcome-menubar-before = Con la barra de menús oculta, mantén
welcome-menubar-mid = para hacerla flotar sobre el dock, o pulsa
welcome-music-note = rox la escanea a la biblioteca y los archivos se quedan donde están. Más carpetas se añaden en los ajustes, dentro de biblioteca.
welcome-next = Siguiente
welcome-or = o
welcome-panels-note = Cada superficie es un panel.
welcome-pick-color-after = y haz clic en cualquier cosa para cambiar su color.
welcome-pick-color-before = Con él activado, mantén
welcome-playback-after = busca.
welcome-playback-before = alterna la reproducción;
welcome-quickplay-after = y suena.
welcome-quickplay-before = abre la búsqueda: escribe una pista, pulsa
welcome-rearrange-after = en cualquier punto de un panel para moverlo.
welcome-rearrange-before = Arrastra una pestaña, o mantén
welcome-settings-hint-after = abre los ajustes: la paleta, la transparencia y el comportamiento.
welcome-shelf-caption = Elegir uno reemplaza el aspecto de la ventana principal y cierra el recorrido. Esta ventana está siempre disponible en Ayuda > Bienvenida.
welcome-stage-lead-quick-start = Elige un espacio de trabajo y la ventana principal cambia a él: disposiciones, paleta, el aspecto entero.
welcome-stage-lead-welcome = Foobar si se hubiera hecho en 20XX.
welcome-stage-title-quick-start = Inicio rápido
welcome-stage-title-welcome = Bienvenido a rox
welcome-step-hint-after = , o con los botones de abajo.
welcome-step-hint-before = Avanza paso a paso con
welcome-tile-by = de { $author }
welcome-tour-intro = Un recorrido rápido por dónde entra la música y dónde se configura el aspecto. Termina en el estante de espacios de trabajo incluidos, a un clic cada uno.
welcome-window-title = rox - Bienvenida

## Console window
console-clear = Vaciar
console-copy = Copiar
console-empty-filtered = Nada en estos niveles
console-empty-none = Todavía no hay nada registrado
console-export = Exportar
console-export-all = Todo
console-export-minutes = { $minutes ->
    [one] Último minuto
   *[other] Últimos { $minutes } minutos
}
console-filter-error = Error
console-filter-info = Info
console-filter-warn = Aviso
console-follow = Seguir
console-line-count = { $count ->
    [one] { $count } línea
   *[other] { $count } líneas
}
console-open-button = Abrir la consola
console-reveal = Mostrar
console-window-title = rox - Consola

## Signals window
signals-intro = Una señal convierte la música en un número entre 0 y 1 que puede mover cosas en pantalla. Elige qué seguir:
signals-no-library = No hay ninguna ventana de biblioteca abierta, así que estas no muestran audio. Los cambios se guardan igual.
signals-use = Para usar una señal, haz clic derecho en un valor del inspector del lienzo o añade una ruta en los ajustes de un panel de shader. Cambiar una señal aquí cambia todo lo que la sigue.
signals-window-title = rox - Señales

## Equaliser
eq-analyzer-bars = Barras
eq-analyzer-off = Sin analizador
eq-analyzer-wave = Onda
eq-band-badge = Distintivo de bandas
    .description = Muestra cuántas bandas están fuera de plano, en un distintivo sobre el icono
eq-band-label = Banda { $number }
eq-click-nothing = Nada
eq-click-open = Abrir
eq-click-section = Clic
    .description = Qué hace un clic: abrir la ventana del ecualizador, o activar y desactivar toda la curva sin salir de aquí
eq-click-toggle = Alternar
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Buscar auriculares o IEMs (ej. HD 600, AirPods, Zero)...
autoeq-search = Buscar en AutoEq
autoeq-searching = Buscando en AutoEq...
autoeq-loading = Cargando base de datos de AutoEq
autoeq-none = Ningún perfil de auriculares coincide con "{ $text }"
autoeq-failed = Error de AutoEq: { $reason }
autoeq-apply = Aplicar
autoeq-applied = Aplicado
autoeq-import-file = Importar archivo de ajustes
autoeq-save = Guardar
autoeq-saved = Guardado
autoeq-saved-info = Guardado como "{ $name }"
autoeq-save-failed = No se pudo escribir el archivo de preajuste
autoeq-applied-info = Aplicado: { $name } ({ $source })
autoeq-applied-info-preamp = Aplicado: { $name } ({ $source }), preamplificación { $db } dB
autoeq-imported-info = Importado: { $name }
autoeq-imported-info-preamp = Importado: { $name }, preamplificación { $db } dB
autoeq-read-failed = No se pudo abrir el archivo: { $reason }
autoeq-parse-failed = No se pudo leer el perfil: { $reason }
autoeq-import-untitled = Personalizado
eq-convolver-spatial = Espacial
eq-convolver-profile-label = Perfil
eq-convolver-no-file = Sin IR cargado (Crossfeed integrado)
eq-convolver-load = Cargar IR...
eq-convolver-clear = Borrar
eq-convolver-mode-label = Modo
eq-convolver-mode-virtual-stereo = Estéreo virtual
eq-convolver-mode-surround-71 = Envolvente 7.1
eq-convolver-wet-label = Mezcla procesada
eq-convolver-width-label = Amplitud
eq-convolver-crossfeed-label = Crossfeed
eq-convolver-gain-label = Ganancia
eq-convolver-speakers-title = Niveles de altavoces
eq-convolver-reset = Restablecer
eq-convolver-fl = Frontal I
eq-convolver-fr = Frontal D
eq-convolver-fc = Central
eq-convolver-sl = Lateral I
eq-convolver-sr = Lateral D
eq-convolver-bl = Trasero I
eq-convolver-br = Trasero D
eq-convolver-layout-hesuvi = HRIR HeSuVi de 14 canales
eq-convolver-layout-true-stereo = True Stereo (4 canales)
eq-convolver-layout-stereo = Estéreo (2 canales)
eq-convolver-layout-mono = Mono (1 canal)
eq-convolver-layout-generic = IR multicanal
eq-convolver-error-load = No se pudo cargar la respuesta al impulso: { $reason }
eq-flatten = Aplanar
eq-freq-label = Frec
eq-gain-label = Ganancia
eq-heading = Ecualizador
eq-help-text = Arrastra una banda para moverla, desplaza la rueda sobre ella para ensancharla o estrecharla. El procesado va por delante del búfer que alimenta la tarjeta de sonido, así que un movimiento tarda unos 120 ms en llegar a los altavoces mientras esta ventana está abierta.
eq-hint-off = Haz clic para desactivarlo
eq-hint-on = Haz clic para activarlo
eq-hint-open = Haz clic para abrir el ecualizador
eq-open = Abrir el ecualizador
eq-preset-export = Exportar
eq-preset-export-default = Ecualizador
eq-preset-name = Nombre del preajuste
eq-preset-save = Guardar preajuste
eq-presets = Preajustes
eq-preset-delete-body = Esto elimina el preajuste y deja la curva actual como está.
eq-preset-overwrite-body = Esto reemplaza el preajuste guardado por la curva que suena ahora.
eq-readout-curve = Curva
eq-readout-icon = Icono
eq-readout-section = Lectura
    .description = El icono, la curva de respuesta como minigráfico, o ambos. La curva necesita unos cincuenta píxeles de ancho para leerse
eq-reset-bands = Restablecer bandas
eq-shape-active = { $count ->
    [one] { $count } banda fuera de plano, pico { $peak } dB
   *[other] { $count } bandas fuera de plano, pico { $peak } dB
}
eq-shape-flat = Plano, todas las bandas a 0 dB
eq-spatial-on = Espacial activado
eq-status-off = Ecualizador desactivado
eq-status-on = Ecualizador activado
eq-title = Widget de EQ
eq-widget-section = Widget
eq-width-label = Ancho
eq-window-title = rox - Ecualizador

## Keymap
keymap-close-window = Cerrar la ventana
    .description = Cierra la ventana que esté delante. Asignado en todas partes, paneles sacados a ventana incluidos
keymap-decrease-font-size = Reducir el tamaño del texto
    .description = Baja un paso el tamaño del texto de toda la aplicación
keymap-focus-search = Enfocar la consulta
    .description = Pon el cursor en el campo de búsqueda de la biblioteca
keymap-go-to-time = Ir a un tiempo
    .description = Escribir una marca de tiempo y saltar a ella
keymap-step-backward = Paso atrás
    .description = Retroceder la cabeza de reproducción el tamaño del paso
keymap-step-forward = Paso adelante
    .description = Adelantar la cabeza de reproducción el tamaño del paso
keymap-group-browsing = Navegación
keymap-group-editing = Edición
keymap-group-library = Biblioteca
keymap-group-playback = Reproducción
keymap-group-view = Vista
keymap-group-windows = Ventanas
keymap-increase-font-size = Aumentar el tamaño del texto
    .description = Sube un paso el tamaño del texto de toda la aplicación
keymap-key-backspace = Retroceso
keymap-key-delete = Supr
keymap-key-down = Abajo
keymap-key-end = Fin
keymap-key-esc = Esc
keymap-key-home = Inicio
keymap-key-insert = Insert
keymap-key-left = Izquierda
keymap-key-page-down = Av Pág
keymap-key-page-up = Re Pág
keymap-key-right = Derecha
keymap-key-space = Espacio
keymap-key-tab = Tab
keymap-key-up = Arriba
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Mayús
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Ventana nueva
    .description = Abre otra ventana de trabajo con la disposición guardada
keymap-next-track = Pista siguiente
    .description = Salta a la pista siguiente de la cola
keymap-open-about = Acerca de
    .description = Muestra la versión y los créditos
keymap-report-issue = Informar de un problema
    .description = Abre el formulario de incidencias en el gestor del proyecto
keymap-open-chat = IRC
    .description = Abre el canal de IRC del proyecto
keymap-open-discord = Discord
    .description = Abre el servidor de Discord del proyecto
keymap-open-console = Consola
    .description = Abre la consola de registro
keymap-open-equalizer = Ecualizador
    .description = Abre la ventana del ecualizador
keymap-open-preset-picker = Presets del fondo
    .description = Abre el selector de presets de Milkdrop para el fondo
keymap-open-quick-play = Búsqueda
    .description = Levanta sobre la ventana el cuadro de buscar y reproducir
keymap-open-command-palette = Paleta de comandos
    .description = Busca un comando por su nombre y ejecútalo
keymap-open-settings = Abrir los ajustes
    .description = Abre esta ventana
keymap-open-panel-settings = Ajustes del panel
    .description = Abre la ventana de ajustes del panel enfocado
keymap-open-health = Salud de la biblioteca
    .description = Abre la ventana de salud de la biblioteca, donde se cuentan la cobertura de etiquetas y los problemas estructurales
keymap-open-power-search = Búsqueda avanzada
    .description = Abre una ventana de búsqueda con su propia consulta, para que buscar aquí no altere el espacio de trabajo
keymap-open-stats = Abrir las estadísticas
    .description = Abre la ventana de estadísticas de escucha
keymap-open-recap = Abrir las líneas de tiempo
    .description = Abre las líneas de tiempo del año que muestran las estadísticas, o del último año con escuchas
keymap-export-listens = Exportar escuchas
    .description = Guarda cada escucha del periodo de las estadísticas como CSV o JSON
keymap-open-tasks = Tareas
    .description = Muestra en qué está trabajando rox en segundo plano
keymap-open-welcome = Bienvenida
    .description = Vuelve a abrir la ventana de bienvenida
keymap-play-random = Reproducir al azar
    .description = Saca una pista al azar de la biblioteca y la reproduce
keymap-play-similar = Reproducir algo parecido
    .description = Saca una pista que suena como la que está sonando. Antes hay que describir la biblioteca
keymap-previous-track = Pista anterior
    .description = Vuelve a la pista anterior
keymap-hide-app = Ocultar rox
    .description = Oculta todas las ventanas de rox, como en cualquier app de Mac. Un clic en el icono del Dock las recupera
keymap-hide-others = Ocultar otros
    .description = Oculta todas las demás apps, como en cualquier app de Mac. Mostrar todo, en el menú de rox, las recupera
keymap-quit = Salir
    .description = Cierra rox. Asignado en todas partes, porque no hay ventana desde la que no deba funcionar
keymap-reset-font-size = Restablecer el tamaño del texto
    .description = Devuelve el tamaño del texto al de fábrica
keymap-seek-backward = Retroceder
    .description = Retrocede un paso dentro de la pista en reproducción
keymap-seek-forward = Avanzar
    .description = Avanza un paso dentro de la pista en reproducción
keymap-stamp-line = Marcar la línea de letra
    .description = Escribe la posición de reproducción en la línea de letra que estés editando
keymap-stamp-word = Marcar la palabra de la letra
    .description = Escribe la posición de reproducción antes de la siguiente palabra de la línea de letra que estés editando
keymap-playlist-cut = Cortar lista o carpeta
    .description = Marca la lista o carpeta en la que está el cursor del panel Listas de reproducción, para pegarla en una carpeta
keymap-playlist-paste = Pegar en la carpeta
    .description = Mueve la lista o carpeta cortada a la carpeta en la que está el cursor
keymap-ab-repeat = Repetir A-B
    .description = Marca A, luego B, luego borra
keymap-ab-clear = Borrar la sección A-B
    .description = Descarta la sección A-B y cualquier paso a medio marcar
keymap-bookmark = Añadir marcador
    .description = Poner un marcador en la posición actual
keymap-bookmark-named = Añadir marcador con nombre
    .description = Poner un marcador en la posición actual y darle nombre
keymap-prev-bookmark = Marcador anterior
    .description = Volver al marcador anterior a la posición actual
keymap-next-bookmark = Marcador siguiente
    .description = Saltar al siguiente marcador
keymap-cue = Añadir punto
    .description = Poner un punto de sesión en la posición que suena. Los puntos duran hasta que se cierra rox
keymap-cue-prev = Punto anterior
    .description = Volver al punto anterior al cabezal
keymap-cue-next = Punto siguiente
    .description = Saltar al siguiente punto
keymap-cue-clear = Borrar puntos
    .description = Quitar todos los puntos de sesión de la pista en reproducción
keymap-stop-playback = Detener
    .description = Detiene la reproducción y libera la pista
keymap-toggle-playback = Reproducir / Pausar
    .description = Arranca la pista actual, o la pausa donde esté
keymap-toggle-post-shader = Alternar el shader de superposición
    .description = Activa y desactiva el shader de pantalla. Asignado en todas partes, porque un shader puede tapar los controles con los que normalmente lo desactivarías
keymap-toggle-zoom = Ampliar el grupo de paneles
    .description = Llena el dock con el último grupo de paneles en el que hiciste clic, o sal de ahí
keymap-type-ahead-next = Coincidencia siguiente
    .description = Salta a la fila siguiente que coincide con lo escrito
keymap-type-ahead-prev = Coincidencia anterior
    .description = Vuelve a la coincidencia anterior de lo escrito
keymap-next-tab = Pestaña siguiente
    .description = Muestra la pestaña siguiente del grupo de paneles enfocado
keymap-prev-tab = Pestaña anterior
    .description = Muestra la pestaña anterior del grupo de paneles enfocado
keymap-toggle-mute = Silenciar
    .description = Silencia la salida sin perder el nivel. Pulsa otra vez para recuperarla
keymap-toggle-shuffle = Alternar aleatorio
    .description = Activa o desactiva la reproducción aleatoria de la cola
keymap-cycle-shuffle-mode = Alternar orden aleatorio
    .description = Pasa por los órdenes del modo aleatorio: al azar, lo más parecido por sonido o álbum por álbum
keymap-cycle-loop = Alternar repetición
    .description = Pasa la repetición de apagada a todo, a una y vuelta a empezar
keymap-toggle-stop-after = Parar después
    .description = Deja terminar la pista actual y luego pausa. Pulsa otra vez para desactivarlo
keymap-toggle-continuation = Alternar seguir reproduciendo
    .description = Desactiva la continuación o la vuelve a activar con la última estrategia usada
keymap-sleep-off = Cancelar el temporizador de sueño
    .description = Cancela un temporizador de sueño en marcha, sin tocar la reproducción
keymap-clear-queue = Vaciar la cola
    .description = Vacía la cola de lo siguiente. La pista que suena y su contexto se quedan
keymap-toggle-favourite = Alternar favorito
    .description = Marca como favorita la pista que suena o le quita la marca
keymap-rename-track = Renombrar pista
    .description = Edita el título de la última pista elegida en cualquier lista
keymap-trash-selection = Mover la selección a la papelera
    .description = Pregunta si mover a la papelera del sistema los archivos de las pistas elegidas por última vez en cualquier lista
keymap-edit-tags = Editar etiquetas
    .description = Abre el editor de etiquetas con las últimas pistas elegidas en cualquier lista
keymap-play-next = Reproducir a continuación
    .description = Pone las últimas pistas elegidas en cualquier lista justo después de la que suena
keymap-add-to-queue = Añadir a la cola
    .description = Pone las últimas pistas elegidas en cualquier lista detrás de las que ya esperan
keymap-jump-to-playing = Ir a lo que suena
    .description = Desplaza la vista hasta la pista que suena. Salta el panel enfocado si puede, y si no, todos los paneles de la ventana
keymap-jump-to-playing-in = Ir a lo que suena en { $name }
keymap-pick-order = Elegir el orden
    .description = Abre la lista de órdenes del panel enfocado
keymap-volume-up = Subir volumen
    .description = Sube el volumen un paso
keymap-volume-down = Bajar volumen
    .description = Baja el volumen un paso
keymap-toggle-crossfade = Alternar fundido encadenado
    .description = Desactiva el fundido o lo vuelve a activar con la última duración usada
keymap-toggle-keep-groupings = Alternar mantener juntas las agrupaciones
    .description = Activa o desactiva que las pistas con la misma agrupación sigan juntas en el modo aleatorio
keymap-toggle-crossfade-albums = Alternar fundido dentro de los álbumes
    .description = Cambia si el fundido alcanza también los cortes entre pistas contiguas de un álbum
keymap-toggle-speed = Alternar velocidad
    .description = Vuelve a la velocidad normal o a la última que se eligió
keymap-speed-up = Más rápido
    .description = Reproduce un paso más rápido, hasta el doble de velocidad
keymap-speed-down = Más lento
    .description = Reproduce un paso más lento, hasta la mitad de velocidad
keymap-set-speed = Reproducir a una velocidad
    .description = Reproduce a una velocidad fija
keymap-set-speed-to = Reproducir a { $speed }
keymap-toggle-keep-pitch = Alternar mantener el tono
    .description = Cambia si una velocidad distinta deja el tono como estaba
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Nightcore
    .description = Reproducir a 1,25x sin mantener ni cambiar el tono, más rápido y más agudo
keymap-daycore = Daycore
    .description = Reproducir a 0,85x sin mantener ni cambiar el tono, más lento y más grave
keymap-normal-speed = Velocidad normal
    .description = Reproducir a 1x y sin cambio de tono, dejando Mantener el tono como está
keymap-pitch-up = Subir el tono
    .description = Sube el tono un semitono, hasta una octava
keymap-pitch-down = Bajar el tono
    .description = Baja el tono un semitono, hasta una octava
keymap-reset-pitch = Restablecer el tono
    .description = Reproduce en el tono que da la velocidad, sin ningún cambio
keymap-set-pitch = Fijar el tono
    .description = Cambia el tono un número fijo de semitonos
keymap-set-volume = Fijar el volumen
    .description = Poner el volumen a un cuarto, la mitad, tres cuartos, al máximo o en silencio
keymap-eq-preset = Preajuste del ecualizador
    .description = Cargar un preajuste guardado en el ecualizador y activarlo
keymap-output-device = Dispositivo de salida
    .description = Elegir por dónde suena la música
keymap-play-playlist = Reproducir una lista
    .description = Reproducir una lista elegida por su nombre
keymap-play-genre = Reproducir un género
    .description = Reproducir un género entero, como hace la búsqueda
keymap-restart-track = Reiniciar la pista
    .description = Reproducir la pista actual desde el principio
keymap-shuffle-by = Aleatorio por
    .description = Activar el modo aleatorio en el orden que elijas: al azar, por parecido o por álbumes
keymap-sleep-timer = Temporizador de sueño
    .description = Parar la reproducción cuando pase el tiempo elegido
keymap-undo-queue = Deshacer el cambio en la cola
    .description = Deshacer el último cambio hecho en la cola
keymap-edit-playing-tags = Editar las etiquetas de la pista que suena
    .description = Abrir el editor de etiquetas con la pista que está sonando
keymap-rate-playing = Valorar la pista que suena
    .description = Dar estrellas a la pista que está sonando, o quitárselas
keymap-add-playing-to-playlist = Añadir la pista que suena a una lista
    .description = Poner la pista que está sonando al final de una lista
keymap-copy-playing = Copiar artista y título de la pista que suena
    .description = Copiar el artista y el título de lo que está sonando
keymap-reveal-playing = Mostrar la pista que suena en su carpeta
    .description = Mostrar el archivo de la pista que está sonando en el explorador de archivos
keymap-show-playing-album = Ver el álbum de la pista que suena
    .description = Abrir la página del álbum que está sonando
keymap-show-playing-artist = Ver el artista de la pista que suena
    .description = Abrir la página del artista que está sonando
keymap-open-settings-page = Ir a una página de ajustes
    .description = Abrir los ajustes en la página que elijas
keymap-open-workspace = Abrir un espacio de trabajo
    .description = Aplicar un espacio de trabajo elegido por su nombre. Pregunta antes de reemplazar el actual
keymap-set-theme = Tema
    .description = Cambiar al claro, al oscuro o al que use el sistema
commands-choose = Elige una opción
commands-minutes = { $minutes } min
commands-no-rating = Sin valoración
commands-missing-playlist = Falta la lista
commands-refused = { $command } no puede usar «{ $name }»
commands-nothing-playing = No suena nada
commands-not-in-library = La pista que suena no está en la biblioteca
commands-not-a-file = La pista que suena no tiene archivo en este equipo
commands-nothing-to-undo = No hay ningún cambio en la cola que deshacer
commands-similar-not-ready = Para el orden por parecido, antes hay que describir la biblioteca
commands-no-album = La pista que suena no tiene álbum
commands-no-artist = La pista que suena no tiene artista
commands-ai-off = Esa página solo aparece con las funciones de IA activadas
commands-gone-playlist = Esa lista ya no existe
commands-empty-playlist = { $name } no tiene pistas
commands-gone-genre = Ninguna pista de la biblioteca tiene el género { $name }
commands-gone-preset = No hay ningún preajuste del ecualizador llamado { $name }
commands-gone-device = El dispositivo de salida { $name } no está conectado
commands-gone-workspace = No hay ningún espacio de trabajo llamado { $name }
commands-stars = { $count ->
    [one] { $count } estrella
   *[other] { $count } estrellas
}
keymap-cycle-replaygain-mode = Alternar modo de ReplayGain
    .description = Pasa por la regla de nivelado que lee el motor: desactivado, pista, álbum
keymap-toggle-exclusive-output = Alternar salida exclusiva
    .description = Reserva el dispositivo de salida solo para rox o lo devuelve. Reconstruye la sesión en curso
keymap-toggle-eq = Alternar ecualizador
    .description = Cambia si el ecualizador da forma a la salida
keymap-flatten-eq = Aplanar ecualizador
    .description = Devuelve todas las bandas del ecualizador a 0 dB
keymap-toggle-scrobbling = Alternar scrobbling
    .description = Cambia si las pistas reproducidas van a los servicios de scrobble conectados
keymap-toggle-discord = Alternar presencia en Discord
    .description = Cambia si Discord muestra lo que rox está reproduciendo
keymap-toggle-broadcast = Alternar emisión por Icecast
    .description = Inicia o detiene la emisión al servidor Icecast configurado en los ajustes
keymap-toggle-capture = Alternar captura de canciones
    .description = Cambia si las canciones de fuentes en streaming se guardan en la carpeta de capturas
keymap-close-panel = Cerrar panel
    .description = Cierra el panel activo del grupo de paneles enfocado
keymap-reopen-closed-panel = Reabrir panel cerrado
    .description = Devuelve el último panel que cerraste a su sitio; los campos de texto, los lienzos, la cola y las listas de reproducción conservan su propio deshacer en estas teclas
keymap-new-empty-window = Ventana vacía
    .description = Abre una ventana de espacio de trabajo sin nada dentro
keymap-open-signals = Señales
    .description = Abre la ventana de señales, el conjunto detrás de las rutas de cada panel
keymap-open-composition = Composición
    .description = Abre la ventana de composición: los paneles de esta ventana tal como están, y Convertir en lienzo
keymap-import-workspace = Importar espacio de trabajo
    .description = Elige un archivo de espacio de trabajo y lo añade a la colección
keymap-save-layout = Guardar disposición
    .description = Pone nombre a la disposición actual de los paneles y la guarda como preajuste
keymap-save-workspace = Guardar espacio de trabajo
    .description = Pone nombre al aspecto actual y lo guarda como paquete de espacio de trabajo
keymap-toggle-quit-to-tray = Alternar quedarse en la bandeja
    .description = Cambia si cerrar la última ventana deja a rox en la bandeja
keymap-toggle-design-mode = Alternar modo de diseño
    .description = Cambia si los paneles se pueden reorganizar en el sitio
keymap-pick-color = Elegir un color
    .description = En modo de diseño, mantén pulsado para ver qué ajustes de color dibujan la parte de un panel bajo el puntero. Un clic los abre
keymap-convert-layout-to-canvas = Convertir disposición en lienzo
    .description = Convierte la disposición de esta ventana en un lienzo, tras una confirmación
keymap-toggle-theme = Alternar claro / oscuro
    .description = Cambia al otro lado de la paleta. Vinculado en todas partes, ya que todas las ventanas comparten el tema
keymap-toggle-resize-lock = Alternar bloqueo del tamaño de los paneles
    .description = Cambia si el tamaño de los paneles solo se ajusta en modo de diseño
keymap-toggle-menubar = Alternar ocultar la barra de menús
    .description = Muestra la barra de menús de la ventana, o la oculta hasta que se mantenga Alt
keymap-toggle-decorations = Alternar decoraciones del sistema
    .description = Cambia las ventanas del espacio de trabajo entre el marco del sistema y el propio de rox
keymap-toggle-art-theming = Alternar color de la canción
    .description = Cambia si la carátula de la pista actual tiñe la paleta
keymap-toggle-art-tint = Alternar color de la canción en superficies y acento
    .description = Cambia entre teñir las superficies y el acento o toda la paleta con la carátula
keymap-toggle-double-size = Alternar tamaño doble
    .description = Dibuja las ventanas principales al doble del tamaño que pide el espacio de trabajo, o vuelve a él
keymap-toggle-seams = Alternar juntas entre paneles
    .description = Muestra u oculta las líneas divisorias entre paneles
keymap-toggle-readings = Alternar lecturas de los nombres
    .description = Cambia si los nombres muestran su lectura en lugar de la grafía etiquetada
keymap-toggle-watch-folders = Alternar vigilancia de carpetas
    .description = Incorpora los cambios de archivos a la biblioteca según ocurren, o vuelve a escanear a mano
keymap-toggle-backdrop-shader = Alternar shader de fondo
    .description = Activa o desactiva el shader sobre el fondo de carátula
keymap-toggle-backdrop-all-windows = Alternar fondo en todas las ventanas
    .description = Pone el fondo también tras las ventanas secundarias o lo deja solo en las de espacio de trabajo
keymap-toggle-milkdrop-hard-cuts = Alternar cortes duros de Milkdrop
    .description = Deja que un golpe fuerte corte directo al siguiente preset, o solo funde entre ellos
keymap-random-milkdrop-preset = Preset de Milkdrop al azar
    .description = Salta en el fondo Milkdrop a un preset al azar de su rotación
keymap-toggle-milkdrop-backdrop = Alternar fondo Milkdrop
    .description = Activa o desactiva el visual de Milkdrop detrás de la ventana
keymap-toggle-milkdrop-lock = Alternar bloqueo del preset de Milkdrop
    .description = Fija el preset actual de Milkdrop o lo deja rotar de nuevo
keymap-toggle-mini = Alternar disposición mini
    .description = Cambia entre la disposición mini y la principal
keymap-switch-layout = Cambiar de disposición
    .description = Cambia a una disposición guardada por su nombre, o desde ella vuelve a la principal
keymap-switch-layout-to = Cambiar a { $name }
keymap-view-back = Atrás
    .description = Muestra la vista que la Navegación mostraba antes de esta
keymap-view-forward = Adelante
    .description = Vuelve a mostrar la vista que dejó Atrás
keymap-next-view = Vista siguiente
    .description = Muestra la siguiente vista de la tira, y tras la última vuelve a la primera
keymap-prev-view = Vista anterior
    .description = Muestra la vista anterior de la tira, y antes de la primera va a la última
keymap-toggle-navigation-fold = Plegar o desplegar la Navegación
    .description = Pliega el riel de la Navegación a iconos, o lo despliega
keymap-show-view = Mostrar vista/pestaña
    .description = Muestra por su nombre una vista de la Navegación o un panel en una pestaña
keymap-show-view-to = Mostrar { $name }
keymap-run-plugin-action = Ejecutar acción de plugin
    .description = Ejecuta una acción que ofrece uno de tus plugins, sobre la fuente o sobre la pista que suena
keymap-rescan-library = Volver a escanear la biblioteca
    .description = Escanear otra vez todas las carpetas recordadas de la biblioteca
keymap-abort-scan = Detener el escaneo
    .description = Detiene un escaneo de la biblioteca en el siguiente archivo. Lo ya indexado se queda
keymap-measure-replaygain = Medir ReplayGain
    .description = Abrir el diálogo que mide el volumen de las pistas que no lo llevan
keymap-analyze-tempo = Analizar el tempo
    .description = Abrir el diálogo que escucha el pulso de las pistas sin BPM
keymap-build-acoustic = Crear vectores acústicos
    .description = Abrir el diálogo que construye los vectores que lee la búsqueda acústica
keymap-fill-sort-names = Rellenar los nombres de ordenación
    .description = Abrir el diálogo que pide a MusicBrainz los nombres de ordenación que faltan en los archivos
keymap-romanize-library = Romanizar la biblioteca
    .description = Abrir el diálogo que lee en letras latinas los títulos, álbumes y artistas que no lo están
keymap-download-lyrics = Descargar las letras que faltan
    .description = Abrir el diálogo que busca la letra de cada pista que no la tiene
keymap-find-duplicates = Buscar duplicados
    .description = Abrir el buscador de duplicados sobre la biblioteca
keymap-tag-genres = Etiquetar géneros
    .description = Abrir el etiquetador de géneros sobre las pistas sin género

## Panel catalog
panel-catalog-album-carousel = Carrusel de álbumes
panel-catalog-artist-grid = Cuadrícula de artistas
panel-catalog-biography = Biografía
panel-catalog-cover-art = Carátula
panel-catalog-drawer = Cajón
panel-catalog-eq-widget = Widget de EQ
panel-catalog-filter = Filtro
panel-catalog-folder-tree = Árbol de carpetas
panel-catalog-genre-grid = Cuadrícula de géneros
panel-catalog-greeting = Saludo
panel-catalog-health-widget = Widget de salud
panel-catalog-group-application = Aplicación
panel-catalog-group-arrangement = Organización
panel-catalog-group-catalogue = Catálogo
panel-catalog-group-controls = Controles
panel-catalog-group-details = Detalles
panel-catalog-group-plugins = Plugins
panel-catalog-group-renderers = Renderizadores
panel-catalog-group-visualizers = Visualizadores
panel-catalog-group-widgets = Widgets
panel-catalog-history = Historial
panel-catalog-bookmarks = Marcadores
panel-catalog-stations = Emisoras
panel-catalog-menu = Menú
panel-catalog-metadata = Metadatos
panel-catalog-navigation = Navegación
panel-catalog-oscilloscope = Osciloscopio
panel-catalog-overlay = Superposición
panel-catalog-playlists = Listas de reproducción
panel-catalog-queue = Cola
panel-catalog-queue-widget = Widget de cola
panel-catalog-renderer = Renderizador
panel-catalog-canvas = Lienzo
panel-catalog-seek = Posición
panel-catalog-popover = Ventana emergente
panel-catalog-slide = Diapositiva
panel-catalog-spectrogram = Espectrograma
panel-catalog-spectrum = Espectro
panel-catalog-stats-widget = Widget de estadísticas
panel-catalog-status = Estado
panel-catalog-track-info = Info de la pista
panel-catalog-vu-meter = Medidor VU
panel-catalog-waveform = Forma de onda
panel-catalog-window-controls = Controles de ventana

## Updater
updater-already-latest = ya estás en la última versión
updater-checksum-mismatch = la suma de comprobación de la descarga es { $digest }, no la { $expected } que indica la publicación
updater-checksum-missing-entry = { $sums } no tiene entrada para { $name }; se rechaza una descarga que no se puede verificar
updater-no-asset = la publicación no tiene { $name }
updater-no-checksums = la publicación no tiene { $sums }; se rechaza una descarga que no se puede verificar
updater-no-release-build = no hay compilación publicada para esta plataforma
updater-overran = la descarga se pasó del tamaño que indica la publicación
updater-release-changed = la última versión cambió desde la comprobación; vuelve a buscar actualizaciones
updater-short = la descarga se detuvo en { $done } de { $bytes } bytes
updater-size-mismatch = el servidor ofreció { $claimed } bytes, la publicación indica { $bytes }

## Last.fm
lastfm-import-matching = Buscando coincidencias en la biblioteca
lastfm-import-read = { $count ->
    [one] Leída { $count } pista favorita
   *[other] Leídas { $count } pistas favoritas
}
lastfm-import-stopped = { $count ->
    [one] Detenido tras { $count } pista favorita
   *[other] Detenido tras { $count } pistas favoritas
}
lastfm-import-matched = , { $count } con coincidencia
lastfm-import-added = { $count ->
    [one] , { $count } añadida a favoritos
   *[other] , { $count } añadidas a favoritos
}
lastfm-import-unknown = , { $count } que no están en tu biblioteca
lastfm-import-plays-read = { $count ->
    [one] Leída { $count } pista con reproducciones
   *[other] Leídas { $count } pistas con reproducciones
}
lastfm-import-plays-stopped = { $count ->
    [one] Detenido tras { $count } pista
   *[other] Detenido tras { $count } pistas
}
lastfm-import-plays-matched = , { $count } con coincidencia
lastfm-import-plays-updated = { $count ->
    [one] , { $count } reproducción añadida
   *[other] , { $count } reproducciones añadidas
}
lastfm-import-history = Leyendo el historial de scrobbles
lastfm-import-plays-counts = Leyendo los recuentos de reproducción
lastfm-import-plays-writing = Escribiendo el historial de reproducción
lastfm-import-plays-dated = , { $count } con fecha real
lastfm-import-plays-unknown = , { $count } de canciones que no están en tu biblioteca
lastfm-import-plays-stopped-history = Detenido tras { $count } scrobbles

## Tag tools
tags-editor-add-tag = Añadir
tags-editor-as-column = como columna
tags-editor-clear-all = borrar todo
tags-editor-form-view = Formulario
tags-editor-format-unsupported-all = Las etiquetas de este formato no se pueden leer ni escribir.
tags-editor-format-unsupported-some = Algunos de estos archivos están en un formato cuyas etiquetas no se pueden leer ni escribir.
tags-editor-guess-button = Deducir
tags-editor-guess-folded = { $status }, { $count } más sin mostrar
tags-editor-guess-help = / coincide con la carpeta de arriba, %skip% descarta
tags-editor-guess-match-count = { $hits ->
    [one] { $hits } de { $total } coincide
   *[other] { $hits } de { $total } coinciden
}
tags-editor-guess-no-match = sin coincidencias
tags-editor-guess-pattern-label = Patrón
tags-editor-loading = Cargando etiquetas
tags-editor-look-up = Consultar
tags-editor-multiple-values = Varios valores
tags-editor-clear-on-save = Se vacía al guardar
tags-editor-additional-tags = Etiquetas adicionales ({ $count })
tags-editor-remove = quitar
tags-editor-replace = reemplazar
tags-editor-replace-apply = Aplicar
tags-editor-replace-find = Buscar
tags-editor-replace-help = Cada coincidencia se reemplaza. Con regex, $1 inserta el primer grupo. Los resultados se recortan en los bordes.
tags-editor-replace-ignore-case = Ignorar mayúsculas
tags-editor-replace-match-count = { $hits ->
    [one] { $hits } de { $total } cambia
   *[other] { $hits } de { $total } cambian
}
tags-editor-replace-regex = Regex
tags-editor-replace-with = Reemplazar
tags-editor-reveal = Mostrar
tags-editor-save-errors = { $count ->
    [one] falló { $count } archivo; { $error }
   *[other] fallaron { $count } archivos; { $error }
}
tags-editor-saving-progress = Guardando { $done }/{ $total }
tags-editor-cue-pinned = Guardado. Líneas PERFORMER añadidas a la hoja cue para que las pistas conserven el artista que mostraban: { $count }
tags-editor-sort-names = Nombres de ordenación
tags-editor-table-view = Tabla
tags-editor-tag-columns = Etiquetas adicionales
tags-editor-tag-field-conflict = el campo { $field } escribe esta etiqueta
tags-editor-tag-key-placeholder = Nombre de etiqueta
tags-editor-tag-value-placeholder = Valor
tags-editor-tags-section = Etiquetas
tags-editor-unknown-partial = { $count } de { $total }
tags-editor-unread-count = No se pudieron leer las etiquetas de { $failed } de { $total } archivos
tags-editor-will-clear = se borrará
tags-editor-will-remove = se quitará
tags-editor-window-title = rox - Editor de etiquetas

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = Archivo
tags-field-title = Título
tags-field-title-sort = Orden de título
tags-field-artist = Artista
tags-field-artist-sort = Orden de artista
tags-field-album-artist = Artista del álbum
tags-field-album-artist-sort = Orden de artista del álbum
tags-field-album = Álbum
tags-field-album-sort = Orden de álbum
tags-field-genre = Género
tags-field-year = Año
tags-field-original-date = Fecha original
tags-field-track = N.º de pista
tags-field-disc = Disco
tags-field-comment = Comentario
tags-field-rating = Valoración
tags-field-composer = Compositor
tags-field-release-type = Tipo de lanzamiento
tags-field-label = Sello
tags-field-media = Soporte
tags-field-release-country = País de lanzamiento
tags-field-work = Obra
tags-field-grouping = Agrupación
tags-field-grouping-tip = Las pistas de un álbum con la misma agrupación siguen juntas en el modo aleatorio cuando «Mantener juntas las agrupaciones» está activado.
tags-field-conductor = Director
tags-field-lyricist = Letrista
tags-field-arranger = Arreglista
tags-field-remixer = Remezclador
tags-field-disc-subtitle = Subtítulo del disco
tags-field-movement = Movimiento
tags-field-movement-number = Número de movimiento
tags-field-catalog-number = Número de catálogo
tags-field-barcode = Código de barras
tags-field-release-status = Estado del lanzamiento
tags-field-asin = ASIN
tags-field-composer-sort = Compositor (orden)
tags-field-compilation = Recopilatorio
tags-field-mb-release-id = Lanzamiento de MusicBrainz
tags-field-mb-release-group-id = Grupo de lanzamientos de MusicBrainz
tags-field-mb-artist-id = Artista de MusicBrainz
tags-field-mb-album-artist-id = Artista del álbum de MusicBrainz
tags-field-mb-disc-id = Disco de MusicBrainz
tags-field-lyrics = Letra
tags-field-tempo = Tempo
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = el patrón deja un nombre de carpeta o de archivo vacío
tags-guess-no-placeholders = sin marcadores
tags-guess-placeholders = Marcadores
tags-guess-skip-renders-nothing = %skip% no tiene nada que representar
tags-guess-unclosed = % sin cerrar
tags-guess-unknown-placeholder = marcador desconocido %{ $name }%
tags-matcher-blocked-arm = Activa un campo para aplicar
tags-matcher-blocked-no-match = No hay coincidencia que aplicar
tags-matcher-blocked-pick = Elige una coincidencia
tags-matcher-blocked-writing = Escribiendo las etiquetas
tags-matcher-identify = Identificar por sonido
tags-matcher-identify-no-duration = No hay duración de la pista para identificarla
tags-matcher-match-count = { $count ->
    [one] 1 coincidencia
   *[other] { $count } coincidencias
}
tags-matcher-no-matches = No se encontraron coincidencias
tags-matcher-pick-match = Elige una coincidencia
tags-matcher-search-failed = Falló la búsqueda: { $error }
tags-matcher-searching = Buscando
tags-matcher-tagging = Etiquetando { $track }
tags-matcher-window-title = rox - Buscar metadatos
tags-rename-blocked-cue = pista de cue, sin archivo propio
tags-rename-blocked-duplicate = dos pistas dan el mismo nombre
tags-rename-blocked-occupied = ya hay un archivo ahí
tags-rename-blocked-outside-roots = fuera de todas las raíces de la biblioteca
tags-rename-blocked-unresolved = todavía no está en el catálogo
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = { $count ->
    [one] falló { $count } archivo; { $error }
   *[other] fallaron { $count } archivos; { $error }
}
tags-rename-moving = Moviendo { $done }/{ $total }
tags-rename-nothing-to-move = No hay nada que mover
tags-rename-pattern-help = / crea una carpeta desde la raíz de la biblioteca, sin / se renombra en el sitio, la extensión sigue al archivo
tags-rename-pattern-section = Patrón
tags-rename-preview-section = Vista previa
tags-rename-unchanged = sin cambios
tags-rename-will-move = { $count ->
    [one] { $count } de { $total } se moverá
   *[other] { $count } de { $total } se moverán
}
tags-rename-window-title = rox - Renombrar archivos
tags-repair-affected-files = Archivos afectados
tags-repair-section = Reparación
tags-repair-check-to-repair = Marca un archivo para repararlo
tags-repair-scanning = Escaneando
tags-repair-scanning-progress = Escaneando { $done }/{ $total }
tags-repair-count = { $count ->
    [one] 1 archivo
   *[other] { $count } archivos
}
tags-repair-count-so-far = { $count } hasta ahora
tags-repair-label-scope = Alcance
tags-repair-no-affected = No se encontraron archivos afectados.
tags-repair-no-folder = No hay carpeta que escanear; añade una a la biblioteca o elige una.
tags-repair-pick-folder = Elige una carpeta...
tags-repair-progress = Reparando { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Reparar
   *[other] Reparar ({ $count })
}
tags-repair-result = { $count ->
    [one] Reparado 1 archivo
   *[other] Reparados { $count } archivos
}
tags-repair-result-failed = { $count ->
    [one] Reparado { $count }, { $failed ->
        [one] { $failed } falló
       *[other] { $failed } fallaron
    }
   *[other] Reparados { $count }, { $failed ->
        [one] { $failed } falló
       *[other] { $failed } fallaron
    }
}
tags-repair-scan-first = Escanea primero
tags-repair-scan-hint = Escanea para encontrar archivos con daños en las etiquetas que una reescritura repara.
tags-repair-select-all = Seleccionar todo
tags-repair-select-none = No seleccionar nada
tags-repair-whole-library = Toda la biblioteca
tags-repair-window-title = rox - Reparar etiquetas

tag-write-failed = El archivo quedó intacto: { $detail }
tag-write-lyrics-wipe-failed = No se pudo borrar la letra: { $reason }
tag-write-rating-failed = No se pudo guardar la valoración de { $file }: { $reason }
tag-write-refused-format = rox no puede escribir etiquetas en este tipo de archivo. El archivo no se modificó.
tag-write-refused-fragmented-mp4 = rox no puede escribir etiquetas en un MP4 fragmentado con desplazamientos absolutos. El archivo no se modificó.
tag-write-refused-mp3-frame = Este MP3 tiene un marco { $frame } comprimido, cifrado o agrupado que rox no puede volver a escribir sin cambios. El archivo no se modificó.
tag-write-refused-mp4-atom = Este MP4 tiene una etiqueta { $atom } que rox no puede volver a escribir sin cambios. El archivo no se modificó.
tag-write-refused-mp4-entry = Este MP4 tiene una entrada de etiqueta que rox no puede leer. El archivo no se modificó.
tag-write-refused-old-musepack = Este archivo Musepack es anterior a la versión 7 y rox no puede escribir etiquetas en él. El archivo no se modificó.
tag-write-refused-opus-comment = Este archivo Opus tiene un comentario que rox no puede volver a escribir sin cambios. El archivo no se modificó.
tag-write-refused-opus-cover = Este archivo Opus tiene una portada que rox no puede decodificar. El archivo no se modificó.
tag-write-refused-opus-header = La cabecera de comentarios de este archivo Opus no se puede volver a escribir sin cambios. El archivo no se modificó.
tag-write-refused-opus-replaygain = Los archivos Opus usan ganancias R128, así que rox no les escribe etiquetas ReplayGain. El archivo no se modificó.
tag-write-refused-opus-stream = Las páginas de este archivo Opus están dispuestas de una forma que rox no puede reescribir con seguridad. El archivo no se modificó.
tag-write-refused-tempo = rox no puede escribir un tempo en un archivo MP4. El archivo no se modificó.
tag-write-refused-text-tag = rox no puede escribir { $field } en este archivo. El archivo no se modificó.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = Este archivo tiene más de un nombre en el disco (un enlace duro). Guardarlo separaría esos nombres en copias distintas, así que rox no lo tocó. El archivo no se modificó. Para guardarlo de todos modos, activa «Separar enlaces duros al guardar» en los ajustes de la biblioteca.
settings-library-break-hard-links = Separar enlaces duros al guardar
    .description = Un archivo con más de un nombre en el disco (un enlace duro) se rechaza al guardar en él etiquetas o una valoración. Con esto activado, el guardado sigue adelante: el nombre guardado recibe su propia copia con las etiquetas nuevas, y todos los demás nombres conservan el archivo anterior tal cual
tag-write-refused-mp4-cover-kind = Los archivos MP4 guardan las portadas sin indicar cuál es cuál, así que rox solo puede poner la portada frontal en ellos. El archivo no se modificó.
cover-editor-no-slots = rox no puede escribir carátulas en todos los archivos seleccionados, así que no hay nada que poner. Las carátulas van en archivos MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio y Musepack.
cover-editor-front-only = Los archivos MP4 solo guardan una carátula frontal, así que los demás tipos se ocultan mientras haya uno seleccionado.
tag-cue-no-home = Una hoja cue no tiene línea para { $field }. Escribirlo en el archivo de audio cambiaría todas las pistas cortadas de él.
tag-cue-track-number = El número de una pista cue es su línea TRACK en la hoja, y rox no renumera una hoja.
tag-cue-album-wide = Una hoja cue guarda { $field } una sola vez para todas sus pistas. Selecciona todas las pistas de la hoja con el mismo valor para cambiarlo.
tag-cue-quote = { $field } contiene una comilla doble, que una hoja cue no puede guardar.
tag-cue-line-break = { $field } contiene un salto de línea, que una hoja cue no puede guardar.
tag-cue-unencodable = { $field } contiene { $character }, que el texto { $encoding } de esta hoja cue no puede guardar. Guardar la hoja como UTF-8 lo soluciona.
tag-cue-guessed-encoding = rox no puede estar seguro de la codificación de esta hoja cue, así que { $field } solo admite aquí caracteres ASCII simples. Guardar la hoja como UTF-8 lo soluciona.
tag-cue-clear-title = Una pista cue necesita un título, así que no se puede borrar.
tag-cue-clear-inherited = { $field } de esta pista es el valor de la hoja cue para todas las pistas, así que no se puede borrar solo en esta pista.
tag-cue-single-track = Esta hoja cue tiene una sola pista, así que la biblioteca muestra las etiquetas del propio archivo de audio y un cambio en la hoja no se vería.
tag-cue-utf16 = Esta hoja cue está guardada en UTF-16, que rox no escribe. Guardarla como UTF-8 lo soluciona.
tag-cue-duplicate-track = Esta hoja cue da el mismo número a dos pistas, así que rox no sabe qué líneas cambiar.
tag-cue-sheet-changed = La hoja cue cambió desde el último escaneo. Vuelve a escanear la carpeta e inténtalo de nuevo.
tag-cue-line-encoding = Una línea que rox cambiaría no se vuelve a leer en la codificación que rox encontró para esta hoja cue. Guardar la hoja como UTF-8 lo soluciona.
tag-cue-encoding-would-change = Tras este cambio rox ya no podría saber que esta hoja cue está en { $encoding }, y el resto se leería mal. Guardar la hoja como UTF-8 lo soluciona.
tag-cue-cover = La carátula de una pista cue se guarda en su archivo de audio, compartida por todas las pistas cortadas de él. Selecciona todas las pistas de ese archivo en el editor de carátulas para cambiarla.
tag-cue-unchanged = La hoja cue no se modificó.
tag-write-failed-missing = El archivo ya no está, así que no se escribió nada.
tag-write-failed-not-a-file = Esto es una carpeta, no un archivo de música, así que no se escribió nada.
tag-write-failed-unreadable = rox no pudo leer las etiquetas de este archivo, así que no escribió ninguna. El archivo no se modificó: { $detail }
tag-write-failed-read-only = El archivo es de solo lectura, así que rox no lo tocó. Hazlo editable y vuelve a guardar.
tag-write-failed-folder-read-only = rox no puede crear archivos en la carpeta de este archivo, y guarda a través de una copia allí. El archivo no se modificó.
tag-write-failed-disk-full = No hay espacio libre suficiente para la copia a través de la que guarda rox. El archivo no se modificó.
tag-write-failed-copy = rox no pudo crear la copia a través de la que guarda. El archivo no se modificó: { $detail }
tag-write-failed-write = rox no pudo escribir las etiquetas en su copia. El archivo no se modificó: { $detail }
tag-write-failed-verify = La copia guardada no se leyó como debía, así que rox conservó el original: { $detail }
tag-write-failed-replace = rox no pudo poner la copia guardada en lugar del archivo. El archivo no se modificó: { $detail }
tag-write-failed-crashed = El lector de etiquetas se detuvo por algo de este archivo. El archivo no se modificó.


## Convert
convert-arg-names-file = "{ $token }" nombra un archivo; el destino sale de la carpeta y del patrón
convert-section-output = Salida
convert-section-preview = Vista previa
convert-arg-not-flag-or-value = "{ $token }" no es una opción ni el valor de una
convert-check-wrote-nothing = ffmpeg terminó sin errores pero no escribió nada
convert-custom-ext-empty = La extensión es lo que elige el contenedor, así que hace falta una
convert-custom-ext-invalid = "{ $ext }" no es un nombre de contenedor; letras y dígitos, sin punto
convert-dialog-browse = Examinar...
convert-dialog-check-passed = ffmpeg codificó un instante de silencio con esto, así que funciona
convert-dialog-check-waiting = Se comprueba con ffmpeg en cuanto dejes de escribir
convert-dialog-checking = Comprobando con ffmpeg
convert-dialog-choose-folder = Elige una carpeta donde escribir
convert-dialog-convert-button = Convertir
convert-dialog-custom-label = Personalizado
convert-dialog-custom-menu-item = Personalizado...
convert-dialog-custom-note = Los argumentos se separan por espacios, así que no hay comillas; la carátula incrustada no se copia en los formatos personalizados
convert-dialog-format-not-ready = El formato escrito todavía no ha pasado por ffmpeg
convert-dialog-label-extension = Extensión
convert-dialog-label-format = Formato
convert-dialog-label-into = En
convert-dialog-label-named = Llamado
convert-dialog-mirror = Reflejar las carpetas de la biblioteca
convert-dialog-nothing-to-convert = Nada que convertir: se omiten todas las filas
convert-dialog-pattern-help = / crea una carpeta, el formato pone la extensión
convert-dialog-pick-folder = Elige una carpeta donde escribir
convert-dialog-span-note = { $count ->
    [one] { $count } recortado de una imagen de cue y etiquetado desde la biblioteca
   *[other] { $count } recortados de una imagen de cue y etiquetados desde la biblioteca
}
convert-dialog-will-convert = { $count ->
    [one] { $count } de { $total } se convertirá
   *[other] { $count } de { $total } se convertirán
}
convert-dialog-window-title = rox - Convertir
convert-ffmpeg-silent-failure = ffmpeg falló sin decir por qué
convert-flag-attach = -attach lee un archivo aparte, y eso aquí no se permite
convert-flag-f = La extensión elige el contenedor, así que -f no te toca a ti
convert-flag-i = La entrada es la pista que elegiste, así que -i no te toca a ti
convert-flag-n = -n ya va en todas las ejecuciones
convert-flag-y = Aquí no se sobrescribe nada, así que -y no está disponible; un destino que ya existe se omite
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 kbps
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 kbps
convert-preset-wav = WAV
convert-skip-duplicate = dos pistas dan el mismo nombre
convert-skip-exists = ya está ahí
convert-summary-failed = { $count ->
    [one] , { $count } falló
   *[other] , { $count } fallaron
}
convert-summary-files = { $count ->
    [one] 1 archivo
   *[other] { $count } archivos
}
convert-summary-line = { $files } a { $dest }
convert-summary-skipped = { $count ->
    [one] , { $count } omitido
   *[other] , { $count } omitidos
}
convert-summary-stopped = Detenido tras { $files } a { $dest }
convert-version-answered = { $binary } se ejecutó, pero no dijo su versión

## Duplicates
duplicates-auto-select = Selección automática
duplicates-check-to-trash = Marca las copias para mandarlas a la papelera
duplicates-copy-count = { $count ->
    [one] 2 copias
   *[other] { $count } copias
}
duplicates-different-albums = álbumes distintos
duplicates-filter-placeholder = Filtrar por título, artista o carpeta
duplicates-groups-summary = { $groups ->
    [one] 1 grupo, { $extras ->
        [one] { $extras } copia de más
       *[other] { $extras } copias de más
    }
   *[other] { $groups } grupos, { $extras ->
        [one] { $extras } copia de más
       *[other] { $extras } copias de más
    }
}
duplicates-library-loading = La biblioteca todavía está cargando; inténtalo dentro de un momento.
duplicates-no-duplicates = No se encontraron duplicados.
duplicates-no-filter-matches = Ningún grupo coincide con el filtro.
duplicates-policy-newest = Quedarse con el más nuevo
duplicates-policy-oldest = Quedarse con el más antiguo
duplicates-policy-quality = Quedarse con la mejor calidad
duplicates-scan-hint = Escanea la biblioteca en busca de pistas que aparecen más de una vez.
duplicates-select-none = No seleccionar nada
duplicates-selected-count = { $count ->
    [one] { $count } seleccionado
   *[other] { $count } seleccionados
}
duplicates-trash-button = { $count ->
    [0] A la papelera
   *[other] A la papelera ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] 1 archivo movido a la papelera
   *[other] { $count } archivos movidos a la papelera
}
duplicates-trash-result-failed = { $count ->
    [one] { $count } movido a la papelera, { $failed ->
        [one] { $failed } falló
       *[other] { $failed } fallaron
    }
   *[other] { $count } movidos a la papelera, { $failed ->
        [one] { $failed } falló
       *[other] { $failed } fallaron
    }
}
duplicates-trashing = Moviendo a la papelera { $done }/{ $total }
duplicates-window-title = rox - Duplicados

## Etiquetador de géneros

tag-genres-empty = Todas las pistas tienen género. Reproduce algo para reetiquetarlo.
tag-genres-heading = Etiquetar géneros
tag-genres-input-placeholder = Escribe un género
tag-genres-key-pick = Elegir
tag-genres-key-add = Añadir al cuadro
tag-genres-key-album = Todo el álbum
tag-genres-library-loading = La biblioteca todavía está cargando; inténtalo dentro de un momento.
tag-genres-no-file = La biblioteca no tiene ningún archivo para esta pista.
tag-genres-no-suggestions = Nada que sugerir; escribe un género.
tag-genres-progress = { $at } de { $total } sin género
tag-genres-skip = Saltar
tag-genres-thinking = Leyendo el vecindario
tag-genres-undo = Deshacer
tag-genres-unwritable = Esta pista vive dentro de una imagen cue compartida, así que su género no se puede escribir. Sáltala.
tag-genres-window-title = rox - Etiquetar géneros
tag-genres-looking-up = Consultando Last.fm
tag-genres-lookup = Buscar en Last.fm
tag-genres-auto-lookup = Automáticamente
tag-genres-lookup-found = Last.fm etiqueta a { $artist } como: { $tags }
tag-genres-lookup-none = Last.fm no tiene etiquetas para { $artist }.
tag-genres-lookup-off = La búsqueda de artistas en línea está desactivada en Ajustes.
tag-genres-why-acoustic = { $count ->
    [one] { $count } pista que suena parecido
   *[other] { $count } pistas que suenan parecido
}
tag-genres-why-album = { $count ->
    [one] { $count } pista en este álbum
   *[other] { $count } pistas en este álbum
}
tag-genres-why-artist = { $count ->
    [one] { $count } pista de este artista
   *[other] { $count } pistas de este artista
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Etiquetar todo el álbum de la pista y su { $count } vecina
   *[other] Etiquetar todo el álbum de la pista y sus { $count } vecinas
}
tag-genres-apply = Aplicar
tag-genres-queue-ask = ¿Iniciar la cola?
tag-genres-queue-ask-body = Pulsar un número o hacer clic en una sugerencia escribe ese género en el archivo al momento y pasa a la siguiente pista. Aplicar uno escrito por ti hace lo mismo. Deshacer revierte el último.
tag-genres-write-ask = ¿Cambiar el género a { $genre }?
tag-genres-write-ask-body = { $count ->
    [one] Esto escribe el género en { $count } archivo. Deshacer lo revierte.
   *[other] Esto escribe el género en { $count } archivos. Deshacer lo revierte.
}
tag-genres-begin = Iniciar cola
tag-genres-col-genre = Género
tag-genres-col-match = Coincidencia
tag-genres-col-why = Por qué
tag-genres-current-genre = Género: { $genre }
tag-genres-idle = No suena nada. Inicia la cola para recorrer las pistas sin género, o reproduce algo para reetiquetarlo.
tag-genres-idle-selected = No hay nada seleccionado. Selecciona una pista para etiquetarla, o inicia la cola para recorrer las pistas sin género.
tag-genres-follow = Seguir
tag-genres-no-genre = Aún sin género
tag-genres-stop = Detener cola
tag-genres-untagged-count = { $count ->
    [one] { $count } pista sin género
   *[other] { $count } pistas sin género
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Escribiendo { $done } de { $total }

## Smart playlists
smart-playlist-damaged = Las reglas guardadas de esta lista están dañadas y no se pueden leer ni editar.
smart-playlist-edit-title = Editar lista inteligente
smart-playlist-limit-label = Límite
smart-playlist-limit-placeholder = Sin límite
smart-playlist-locked = Las reglas de esta lista las guardó una versión más reciente de rox y no se pueden editar aquí.
smart-playlist-match-count = { $count ->
    [one] 1 pista coincide
   *[other] { $count } pistas coinciden
}
smart-playlist-matched-tracks = Pistas coincidentes
smart-playlist-new-title = Nueva lista inteligente
smart-playlist-no-matches = Ninguna pista coincide
smart-playlist-query-label = Consulta
smart-playlist-sort-default = Orden predeterminado
smart-playlist-sort-added = Añadido
smart-playlist-sort-label = Orden
smart-playlist-unknown-field = "{ $field }:" no es un campo, así que el término se busca como texto normal
smart-playlist-any-text = Cualquier texto
smart-playlist-face-rules = Reglas
smart-playlist-face-text = Texto
smart-playlist-find-by = Buscar pistas por
smart-playlist-more-tags = Más etiquetas
smart-playlist-no-rule = Las reglas no pueden mostrar "{ $term }", así que esta consulta se queda como texto
smart-playlist-op-at-least = es al menos
smart-playlist-op-at-most = es como máximo
smart-playlist-op-empty = está vacío
smart-playlist-op-has = contiene
smart-playlist-op-has-not = no contiene
smart-playlist-op-in = está en
smart-playlist-op-is = es
smart-playlist-op-is-not = no es
smart-playlist-op-less = es menos de
smart-playlist-op-more = es más de
smart-playlist-op-never = nunca
smart-playlist-op-no = no
smart-playlist-op-not-in = no está en
smart-playlist-op-not-within = no en los últimos
smart-playlist-op-older = hace más de
smart-playlist-op-within = en los últimos
smart-playlist-op-yes = sí
smart-playlist-rule-add = Añadir regla
smart-playlist-rule-blank = Sin valor, la regla se omite
smart-playlist-rule-blank-number = Sin número, la regla se omite
smart-playlist-rule-every = Una pista tiene que cumplir todas las reglas
smart-playlist-rule-never-in = Incluye las pistas nunca reproducidas
smart-playlist-rule-never-out = Deja fuera las pistas nunca reproducidas
smart-playlist-rule-number = Escribe un número entero
smart-playlist-rule-length = Escribe minutos y segundos, como 3:30
smart-playlist-rule-rate = Escribe una frecuencia en kHz, como 44.1
smart-playlist-rule-path = Escribe la ruta completa, como /Music/Jazz
smart-playlist-rule-quote = La búsqueda no encuentra comillas, así que se omiten
smart-playlist-rule-subfolders = Las subcarpetas también cuentan
smart-playlist-slip-and = "{ $word }" se busca como texto. Todos los términos ya tienen que coincidir, así que quítalo
smart-playlist-slip-days = "{ $term }" no es un número de días. Escríbelo como lastplayed:<200d
smart-playlist-slip-folder = Para una sola carpeta, escribe su ruta completa después del signo igual, como folder:="/Music/Jazz"
smart-playlist-slip-hyphen = "{ $term }" se busca como texto. El guion solo excluye en un campo, como -title:live
smart-playlist-slip-lyrics = "{ $term }" se busca como texto, no dentro de las letras. has:lyrics encuentra las pistas con letra y -lyrics las que no la tienen
smart-playlist-slip-not = "{ $word }" se busca como texto. Para excluir, pon un guion en un campo, como -genre:rock
smart-playlist-slip-number = "{ $term }" no es un número. Escríbelo como { $field }:>=4
smart-playlist-slip-or = No hay un O, así que "{ $word }" se busca como texto. Todos los términos tienen que coincidir
smart-playlist-slip-stars = Las valoraciones van de 0 a 5
smart-playlist-slip-unit = "{ $word }" se busca como texto. Los días se escriben con una d sin espacio, como lastplayed:<200d
smart-playlist-slip-year = Los años no se pueden comparar. year:199 encuentra los noventa
smart-playlist-unit-days = { $count ->
    [one] día
   *[other] días
}
smart-playlist-unit-days-ago = { $count ->
    [one] día
   *[other] días
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Preguntar
grouping-add-whole = Toda la agrupación
grouping-add-onward = Desde la pista en adelante
grouping-add-picked = Solo lo que elijo
grouping-ask-intro = Las pistas de un álbum con la misma etiqueta Agrupación pueden ir juntas, como las canciones que se enlazan entre sí. Has elegido algunas y has dejado fuera el resto.
grouping-ask-name = Agrupación: { $name } ({ $album })
grouping-ask-reach = Esta etiqueta en tu biblioteca: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] { $count } pista más
   *[other] { $count } pistas más
}
grouping-ask-more-groupings = { $count ->
    [one] { $count } agrupación más
   *[other] { $count } agrupaciones más
}
grouping-ask-others = Otras etiquetas Agrupación en tu biblioteca: { $count }
grouping-ask-more = { $count } más
grouping-ask-queue = ¿Qué debe entrar en la cola cuando añades parte de una agrupación?
grouping-ask-playlist = ¿Qué debe entrar en una lista cuando añades parte de una agrupación?
grouping-ask-whole = Añade todas sus pistas, en el orden del álbum.
grouping-ask-onward = Añade la pista que elegiste y las que van después.
grouping-ask-picked = Añade las pistas que elegiste y nada más. Elige esto si tus etiquetas Agrupación son géneros o estados de ánimo.
grouping-ask-adds = Esta vez también: { $titles }
grouping-ask-adds-count = { $count ->
    [one] Esta vez es { $count } pista más.
   *[other] Esta vez son { $count } pistas más.
}
grouping-ask-adds-none = Esta vez no hay nada más que añadir.
grouping-ask-queue-later = A partir de ahora rox hace esto cuando añades algo a la cola y no vuelve a preguntar. Puedes cambiarlo en Ajustes > Reproducción.
grouping-ask-playlist-later = A partir de ahora rox hace esto cuando añades algo a una lista y no vuelve a preguntar. Puedes cambiarlo en Ajustes > Reproducción.
grouping-ask-add = Añadir
playlist-create-not-savable = Ponle nombre a la lista para guardarla
playlist-create-placeholder = Nombre de la lista
playlist-create-rename-title = Renombrar lista
playlist-create-title = Nueva lista
playlist-create-folder-title = Nueva carpeta
playlist-create-folder-rename-title = Renombrar carpeta
playlist-create-folder-placeholder = Nombre de la carpeta
playlist-create-folder-not-savable = Ponle nombre a la carpeta para guardarla
playlist-create-in-folder = En { $folder }
playlist-create-in-rox = En rox
playlist-create-on-service = En { $service }
playlist-create-where = Dónde
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Ponle un título a la pista para guardarla
track-title-saving = Guardando el título
track-title-window-title = rox - Renombrar pista

## Cover tools
cover-art-back = Contraportada
cover-art-disc = Disco
cover-art-front = Portada
cover-artwork = Ilustración
    .description = Qué imagen mostrar; si el archivo no tiene la elegida, se usa la portada
cover-animated = Carátula animada
    .description = Reproduce una carátula animada de la carpeta del álbum, como cover.gif, cover.webp o cover.mp4, mientras suena la música
cover-animated-needs-ffmpeg = La carátula animada de este álbum es un vídeo, y para reproducirla hace falta FFmpeg.
cover-disc-style = Estilo de disco
    .description = Presenta la ilustración como un CD o como la etiqueta de un vinilo
cover-disc-off = Desactivado
cover-disc-cd = CD
cover-disc-vinyl = Vinilo
cover-editor-choose-image = Elegir imagen
cover-editor-from-folder = De { $file } en la carpeta, no en la pista
cover-editor-multiple = Varias
cover-editor-none = Ninguna
cover-editor-not-an-image = Ese archivo no es una imagen que rox pueda incrustar
cover-editor-not-decoded = No se pudo decodificar esa imagen
cover-editor-reading = Leyendo la carátula actual
cover-editor-remove = Quitar
cover-editor-replace = Reemplazar
cover-editor-revert = Revertir
cover-editor-save-errors = { $count ->
    [one] falló { $count } archivo; { $error }
   *[other] fallaron { $count } archivos; { $error }
}
cover-editor-saving-progress = Guardando { $done }/{ $total }
cover-editor-search-online = Buscar en línea
cover-editor-section = Carátula
cover-editor-slot-back = Contraportada
cover-editor-slot-front = Portada
cover-editor-slot-media = Soporte
cover-editor-slot-artist = Artista
cover-inspector-window-title = rox - Carátula
cover-inspector-fit = Ajustar
cover-inspector-actual-size = 1:1
cover-inspector-copy = Copiar
cover-inspector-save = Guardar
cover-inspector-position = { $index } de { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent }%
cover-inspect = Ver a tamaño completo
shader-read-error = al leer { $path }: { $error }
plugin-sync-still-paging = { $collection } sigue paginando después de { $pages } páginas
cover-editor-will-remove = Se quitará
cover-editor-window-title = rox - Carátula
cover-matcher-blocked-fetching = Descargando la imagen completa
cover-matcher-blocked-no-cover = No hay carátula que poner
cover-matcher-blocked-pick = Elige una carátula para ponerla
cover-matcher-cover-count = { $count ->
    [one] 1 carátula
   *[other] { $count } carátulas
}
cover-matcher-editor-closed = El editor de carátulas se cerró
cover-matcher-no-covers = No se encontraron carátulas
cover-matcher-search-failed = Falló la búsqueda: { $error }
cover-matcher-searching = Buscando
cover-matcher-set-cover = Poner la carátula
cover-matcher-setting = Poniendo...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Formato de imagen no admitido
cover-matcher-window-title = rox - Buscar carátulas
cover-spin = Giro
    .description = Gira el disco mientras suena una pista; se aplica a la imagen de disco o a un estilo de disco
cover-spin-disc = Girar el disco
cover-spin-ramp = Rampa de giro
    .description = Cuánto tarda el disco en llegar a plena velocidad, y en volver a pararse
cover-spin-speed = Velocidad de giro
    .description = Velocidad máxima, en revoluciones por minuto
cover-fit = Ajuste
    .description = Encajar muestra la ilustración completa; Recortar llena el panel y recorta lo que sobra; Estirar lo llena ignorando la proporción
cover-fit-crop = Recortar
cover-fit-letterbox = Encajar
cover-fit-stretch = Estirar
cover-search-blocked-format = No se puede buscar una carátula: rox no puede guardarla en este archivo ({ $format })
cover-search-blocked-missing = No se puede buscar una carátula: falta el archivo de esta pista
cover-search-blocked-offline = No se puede buscar una carátula: todas las fuentes de carátulas están desactivadas en Ajustes > { $page }
cover-search-blocked-remote = No se puede buscar una carátula: esta pista no es un archivo de este ordenador
cover-search-blocked-unlisted = No se puede buscar una carátula: esta pista no está en tu biblioteca
cover-suggest-confirm = Confirmar
cover-suggest-confirm-hint = Guardar esta carátula en los archivos del álbum
cover-suggest-failed = No se pudo guardar la carátula: { $reason }
cover-title = Carátula
cover-preset-turntable = Tocadiscos
cover-preset-cd-player = Reproductor de CD
cover-preset-disc-scan = Disco escaneado
cover-preset-preview = Vista previa

## Lyrics
lyrics-always-centered = Siempre centrado
    .description = Rellena los extremos para que la primera y la última línea también puedan centrarse
lyrics-bold = Negrita
lyrics-build-word-by-word = Seguir las palabras cantadas
    .description = Recorre la línea activa con un cursor de lectura. Sincronizadas lo hace con las letras que tienen un tiempo por palabra, Siempre lo estima en las demás
lyrics-edge-bottom = Abajo
lyrics-edge-top = Arriba
lyrics-edit-clear = Quitar
lyrics-edit-clear-all-times = Todos los tiempos
lyrics-edit-clear-word-times = Tiempos de palabras
lyrics-edit-detail-by = Hoja de
lyrics-edit-detail-language = Cantada en
lyrics-edit-detail-length = Duración
lyrics-edit-details = Detalles
lyrics-edit-details-fill = Tomar de la pista
lyrics-edit-format-plain = texto plano
lyrics-edit-hint-line = para marcar una línea, o
lyrics-edit-hint-to-save = para guardar,
lyrics-edit-hint-word = para marcar una palabra
lyrics-edit-language-invalid = Un código de idioma es como en, ja o ja-Latn
lyrics-edit-loading = Cargando la letra
lyrics-edit-lyrics = Editar la letra
lyrics-edit-needs-times = Las traducciones, lecturas y voces se muestran cuando las líneas tienen tiempos
lyrics-edit-offset = Desfase
lyrics-edit-offset-unit = s
lyrics-edit-reading = Lectura
lyrics-edit-reading-for = Lectura de
lyrics-edit-reading-kana = Escribe la lectura en hiragana o katakana
lyrics-edit-reading-kanji-only = Una lectura va sobre los kanji solos, así que selecciona solo los kanji
lyrics-edit-reading-pick = Selecciona kanji en la letra, o pon el cursor junto a ellos, para darles una lectura
lyrics-edit-reading-placeholder = Cómo se lee, en kana
lyrics-edit-saves-beside = Se guarda como { $format } en { $file }, el archivo { $old } se queda
lyrics-edit-saves-sidecar = Se guarda como { $format } en { $file }
lyrics-edit-saves-store = Se guarda como { $format } en la carpeta de letras de rox
lyrics-edit-saves-tag = Se guarda como { $format } en la etiqueta de letra de la pista
lyrics-edit-saving = Guardando
lyrics-edit-section = Letras
lyrics-edit-stamp = Marcar
lyrics-edit-stamp-time = Marcar { $time }
lyrics-edit-stamp-word = Marcar palabra
lyrics-edit-translating = Traduciendo
lyrics-edit-translation = Traducción
lyrics-edit-translation-no-line = Pon el cursor en una línea de letra para traducirla
lyrics-edit-translation-placeholder = Escribe la traducción y pulsa Intro
lyrics-edit-voice = Voz
lyrics-edit-voice-add = Añadir
lyrics-edit-voice-for = Voz de
lyrics-edit-voice-no-line = Pon el cursor en una línea de letra, o selecciona varias, para darles una voz
lyrics-edit-voice-none = Sin voz
lyrics-edit-voice-placeholder = Voz nueva
lyrics-edit-warning-count = { $at } de { $count }
lyrics-edit-warning-empty-voice = Esta voz no tiene nombre, así que la línea no tiene ninguna
lyrics-edit-warning-line = Línea { $line }
lyrics-edit-warning-offset = El desfase no es un número, así que se ignora
lyrics-edit-warning-orphan-background = Este coro no tiene una línea de letra encima, así que no se muestra
lyrics-edit-warning-orphan-translation = Esta traducción no tiene una línea de letra encima, así que no se muestra
lyrics-edit-warning-reading = Una lectura va en kana sobre kanji solos, así que esta se muestra como texto
lyrics-edit-warning-time = No se puede leer este tiempo, así que la línea no se muestra
lyrics-edit-warning-translation = No se puede leer el código de idioma de esta traducción, así que no se muestra
lyrics-edit-warning-translation-voice = Una traducción toma la voz de su línea, así que la voz de aquí se ignora
lyrics-edit-warning-untimed = Esta línea aún no tiene tiempo, así que no se muestra mientras suena la canción
lyrics-edit-warning-word-time = No se puede leer un tiempo de palabra de esta línea, así que se muestra como texto
lyrics-edit-window-title = rox - Editar la letra
lyrics-fade-lines-in = Aparecer con fundido
    .description = Sube una línea desde tenue según pasa a ser la activa
lyrics-falloff-edge = Lado de la caída
    .description = En qué lado de la línea activa atenúa la caída
lyrics-find-online = Buscar letras en línea...
lyrics-follow-playback = Seguir la reproducción
    .description = Desliza la línea activa hasta el centro según suena una letra sincronizada
lyrics-line-accent = Resaltar la línea actual
    .description = Dibuja la línea que se está cantando en el color de acento
lyrics-wheel = Rueda del ratón
    .description = Qué hace la rueda mientras una letra sincronizada sigue la canción. Recorrer la letra desplaza la hoja sin tocar la canción, vuelve a la línea que se canta tras unos segundos y no hace nada donde solo cabe una línea. Mover la reproducción salta por la canción línea a línea
lyrics-wheel-browse = Recorrer la letra
lyrics-wheel-seek = Mover la reproducción
lyrics-font = Fuente
    .description = La tipografía de la letra; el valor predeterminado sigue la fuente de la aplicación
lyrics-furigana = Furigana
    .description = Muestra las lecturas de la letra en tamaño pequeño sobre los kanji a los que pertenecen
lyrics-gap-threshold = Umbral de hueco
    .description = Cuánto tiene que durar una intro o un hueco antes de recibir un descanso
lyrics-follow-words-off = No
lyrics-follow-words-synced = Sincronizadas
lyrics-follow-words-always = Siempre
lyrics-head-build = Construcción
lyrics-head-fill = Relleno
lyrics-hide-upcoming = Ocultar las líneas siguientes
    .description = Mantén fuera de vista cada línea a la que el cursor no ha llegado, para que la hoja se vaya descubriendo sola
lyrics-one-line = Una línea cada vez
    .description = Muestra solo la línea que se canta, centrada en el panel, para que quepa en un panel bajo
lyrics-lead-in-rest = Descanso de entrada
    .description = Muestra un descanso en blanco antes de una intro larga, para que la primera línea aparezca con fundido cuando llegue
lyrics-line-falloff = Caída de línea
    .description = Cuánto se atenúa cada línea por paso de distancia respecto a la activa
lyrics-line-spacing = Espaciado de líneas
    .description = Cuánto se separan las líneas sincronizadas, como múltiplo del tamaño del texto
lyrics-look-again = Buscar de nuevo
lyrics-mark-dots = Puntos
lyrics-mark-note = Nota
lyrics-marked-notice = Marcada sin letra
lyrics-matcher-blocked-no-match = No hay coincidencia que aplicar
lyrics-matcher-blocked-pick = Elige una coincidencia para aplicarla
lyrics-matcher-blocked-saving = Guardando la letra
lyrics-matcher-match-count = { $count ->
    [one] 1 coincidencia
   *[other] { $count } coincidencias
}
lyrics-matcher-no-query = Esta pista no tiene artista ni título con los que buscar
lyrics-matcher-pick-preview = Elige una coincidencia para verla
lyrics-matcher-raw = Texto sin procesar
lyrics-matcher-search-failed = Falló la búsqueda: { $error }
lyrics-matcher-searching = Buscando
lyrics-matcher-no-matches = No se encontraron coincidencias
lyrics-matcher-synced-tag = { $provider }  sincronizada
lyrics-matcher-word-synced-tag = { $provider }  sincronizada palabra por palabra
lyrics-matcher-window-title = rox - Buscar letras
lyrics-no-lyrics-notice = Sin letra
lyrics-no-lyrics-track = Esta pista no tiene letra
lyrics-pick-match = { $count ->
    [one] Ver { $count } coincidencia
   *[other] Elegir entre { $count } coincidencias
}
lyrics-read-head-style = Cursor de lectura
    .description = Cómo muestra el cursor la línea activa: un relleno de karaoke que la barre, o cada palabra construyéndose a su turno
lyrics-rest-in-gaps = Descansar en los huecos
    .description = Pasa a un descanso en blanco durante un hueco instrumental largo en vez de mantener la última línea
lyrics-rest-marker = Marca de descanso
    .description = Qué muestra una línea sin palabras en una letra sincronizada, los huecos y las líneas en blanco
lyrics-hide-notices = Ocultar avisos vacíos
    .description = Deja la cara en blanco sin pista o sin letra; el botón de búsqueda y el nombre de la canción siguen sus propios interruptores
lyrics-hide-empty = Plegar sin letra
    .description = Sin pista o sin letra el panel no ocupa sitio, y los paneles de alrededor se juntan
lyrics-search-button = Botón de búsqueda en línea
    .description = Muestra el botón de búsqueda en la cara vacía; el menú del clic derecho sigue encontrando letras
lyrics-search-online = Buscar en línea
lyrics-show-song-name = Mostrar el nombre de la canción
    .description = Muestra el nombre de la pista en la cara vacía, sobre la línea de sin letra
lyrics-text-size = Tamaño del texto
    .description = El texto de la letra; la altura de la línea sincronizada lo sigue
lyrics-title = Letras
lyrics-title-unsynced = Título en las no sincronizadas
    .description = Fija el título de la pista sobre una letra sin sincronizar, para que un panel bajo lo siga mostrando
lyrics-translation = Traducción
lyrics-translations = Traducciones
    .description = Muestra la traducción de la letra en una línea más pequeña bajo cada verso; el menú elige el idioma cuando hay varios
lyrics-unsure-notice = Ninguna coincidencia era lo bastante segura para guardarla
lyrics-unsung-dim = Atenuación de lo no cantado
    .description = Cuánto atena el relleno la parte de la línea activa que todava no se ha cantado
lyrics-voice-colours = Colorear las voces
    .description = Tiñe las líneas de cada voz de un dueto o una canción a varias voces para distinguirlas del resto
lyrics-wipe-lyrics = Borrar la letra
lyrics-word-accent = Resaltar palabras nuevas
    .description = Con Construcción, cada palabra aparece en el color de acento y pasa después al color del texto
lyrics-wrap-lines = Ajustar las líneas largas
    .description = Deja que una línea demasiado ancha para el panel pase a otra fila en vez de cortarse
lyrics-preset-karaoke = Karaoke
lyrics-preset-teleprompter = Teleprompter
lyrics-preset-quiet = Discreto

## Analysis passes
pass-acoustic-body = { $model } averigua a qué suena cada una, para que la biblioteca pueda encontrar música parecida a lo que está sonando. Todo corre en esta máquina, y se omite lo que ya esté descrito. { $lands }
pass-acoustic-lands-database = Los resultados van a la base de datos de la biblioteca y tus archivos quedan intactos.
pass-acoustic-lands-tags = Los resultados van a la base de datos de la biblioteca y, en MP3, FLAC, Opus, WavPack, Monkey's Audio y Musepack, también a las etiquetas de cada archivo, así que se conservan si se reconstruye la base de datos. Los demás formatos se quedan solo con la copia de la base de datos.
pass-acoustic-title = { $count ->
    [one] ¿Analizar 1 pista?
   *[other] ¿Analizar { $count } pistas?
}
pass-analyze = Analizar
pass-estimate-at = { $estimate } con { $workers_phrase }.
pass-estimate-button = Estimar
pass-estimating = Estimando...
pass-measure = Medir
pass-no-estimate = Todavía no se ha ejecutado nada en esta máquina, así que no hay estimación. Estimar mide unas cuantas pistas y saca el resto de ahí.
pass-replaygain-body = Cada archivo se decodifica y se mide para que pueda sonar con la sonoridad a la que se masterizó. Los álbumes se miden enteros cuando a todas sus pistas les falta la ganancia. { $lands }
pass-replaygain-lands-database = Los números van a la base de datos de la biblioteca y tus archivos quedan intactos.
pass-replaygain-lands-tags = Los números se escriben en las etiquetas de cada archivo, donde los lee cualquier otro reproductor.
pass-replaygain-title = { $count ->
    [one] ¿Medir 1 pista?
   *[other] ¿Medir { $count } pistas?
}
pass-tempo-body = Se decodifican dos ventanas de medio minuto de cada archivo y se cuentan los tiempos, y se leen más ventanas cuando esas dos no coinciden, para que la biblioteca pueda mostrar a qué velocidad va una pista. Funciona mejor con música grabada a claqueta y omite lo que no puede medir. Los números van a la base de datos de la biblioteca y tus archivos quedan intactos.
pass-tempo-retry-body = Una pasada anterior ya escuchó estas pistas y no encontró pulso en ninguna. Reintentarlo vuelve a decodificarlas todas, así que solo compensa cuando el conteo de pulsos ha mejorado.
pass-tempo-retry-title = { $count ->
    [one] ¿Volver a escuchar 1 pista rechazada?
   *[other] ¿Volver a escuchar { $count } pistas rechazadas?
}
pass-tempo-title = { $count ->
    [one] ¿Averiguar el tempo de 1 pista?
   *[other] ¿Averiguar el tempo de { $count } pistas?
}
pass-timing = Contando unas cuantas pistas
pass-timing-failed = No se pudo medir esta biblioteca: { $error }
pass-fill = Rellenar
pass-sortnames-body = Cada artista se busca en MusicBrainz para dar con la grafía latina bajo la que se ordena, de modo que 米津玄師 acabe en la Y. El servicio permite una petición por segundo, y eso marca el ritmo. Las respuestas van a la base de datos de la biblioteca; tus archivos no se tocan nunca.
pass-sortnames-scope-all = Buscar también los nombres que ya se ordenan en alfabeto latino
pass-romanize = Romanizar
pass-romanize-body = Cada título, álbum y artista que sigue sin nombre de ordenación se lee en letras latinas, de modo que レモン se encuentre escribiendo "lemon". El coreano y el chino no necesitan nada más. Los kanji japoneses necesitan el diccionario de Ajustes > Biblioteca, e IPADIC se equivoca con los nombres lo bastante a menudo como para que el editor de etiquetas esté ahí para corregirlo. Las respuestas van a la base de datos de la biblioteca; tus archivos no se tocan nunca.
pass-romanize-title = { $count ->
    [one] ¿Leer 1 nombre en letras latinas?
   *[other] ¿Leer { $count } nombres en letras latinas?
}
pass-romanize-skips-kanji = { $kanji } de { $total } valores son kanji y se omitirán hasta que se instale el diccionario japonés. Consíguelo en Ajustes > Biblioteca.
pass-sortnames-title = { $count ->
    [one] ¿Buscar 1 artista?
   *[other] ¿Buscar { $count } artistas?
}
pass-workers = Procesos

## Search
quick-play-comfortable-rows = Filas holgadas
    .description = Dale más altura a cada resultado
settings-application-show-in = Clics en álbumes y artistas
    .description = Adaptable añade una etiqueta al campo de consulta si el espacio de trabajo tiene uno y, si no, abre la búsqueda. Búsqueda siempre abre la búsqueda, también desde el campo de consulta
settings-application-show-in-search = Búsqueda
settings-application-show-in-adaptive = Adaptable
quick-play-whole = Álbumes, artistas y géneros
    .description = Qué hace un clic en un álbum, artista o género de los resultados
quick-play-whole-show = Mostrar
quick-play-track = Pistas
    .description = Qué hace un clic en una pista de los resultados
quick-play-dim = Oscurecer el fondo
    .description = Oscurecer la ventana principal detrás de la búsqueda
quick-play-keep-open = Mantener abierta
    .description = Dejar abierta la búsqueda sobre la ventana principal después de elegir
quick-play-terms = Términos de búsqueda
    .description = Muestra términos como title: y year: bajo los resultados
quick-play-display = Opciones de presentación
quick-play-cover = Carátula
    .description = Muestra una miniatura de carátula a la izquierda de cada resultado
quick-play-duration = Duración
    .description = Muestra a la derecha la duración de cada resultado
quick-play-search-placeholder = Buscar en la biblioteca
quick-play-library-empty = La biblioteca está vacía
quick-play-subtitle = Subtítulo
    .description = Muestra el artista y el álbum bajo cada resultado
quick-play-syntax-absent = Filas sin ningún valor
    .example = -year
quick-play-syntax-exclude = Todo menos las coincidencias
    .example = -genre:rock
quick-play-syntax-field = Fija un campo; entrecomilla los valores con espacios
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Cualquier otra etiqueta de tus archivos, por su nombre
    .example = tag:mood:calm
quick-play-syntax-free = Coincide con el título, el artista, el artista del álbum, el álbum o el género
    .example = daft punk
quick-play-syntax-numeric = Compara un número; plays:0 y added:<90d funcionan igual
    .example = rating:>=4
quick-play-syntax-length = De más de cinco minutos
    .example = length:>5:00
quick-play-syntax-lyrics = Pistas con letra
    .example = has:lyrics
quick-play-syntax-title = Sintaxis de búsqueda
quick-play-syntax-year = Son dígitos, así que un prefijo toma toda la década
    .example = year:199
quick-play-hint-folder = una carpeta y lo que contiene
quick-play-hint-not-within = { $count ->
    [one] no en el último día
   *[other] no en los últimos { $count } días
}
quick-play-hint-not-within-or-never = { $count ->
    [one] no en el último día, o nunca
   *[other] no en { $count } días, o nunca
}
quick-play-hint-older = { $count ->
    [one] hace más de un día
   *[other] hace más de { $count } días
}
quick-play-hint-played = reproducida al menos una vez
quick-play-hint-played-more = { $count ->
    [one] reproducida más de una vez
   *[other] reproducida más de { $count } veces
}
quick-play-hint-stars = { $count ->
    [one] 1 estrella
   *[other] { $count } estrellas
}
quick-play-hint-stars-up = { $count ->
    [one] 1 estrella o más
   *[other] { $count } estrellas o más
}
quick-play-hint-unplayed = nunca reproducida
quick-play-hint-unrated = sin valorar
quick-play-hint-within = { $count ->
    [one] en el último día
   *[other] en los últimos { $count } días
}
quick-play-syntax-folder = Una carpeta y lo que contiene, por cualquier parte de su ruta
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Solo esa carpeta y lo que contiene, por su ruta completa
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Reproducido en los últimos 30 días
    .example = lastplayed:<30d
quick-play-syntax-stale = No reproducido en los últimos 200 días, o nunca
    .example = -lastplayed:<200d
quick-play-tag-album = Álbum
quick-play-tag-artist = Artista
quick-play-tag-genre = Género

## Drawer panel
drawer-add-tooltip = Añadir un panel de cajón
drawer-slot-drawer = Panel del cajón: { $panel }
drawer-answers = Responde a
    .description = Qué selecciones abren el cajón: solo las de su propio panel principal, o las de cualquier panel de fuera
drawer-dim = Atenuar
    .description = Cuánto se atenúa el panel principal detrás del cajón abierto
drawer-edge = Borde
    .description = El borde contra el que descansa el cajón y del que sale deslizándose
drawer-edge-bottom = Abajo
drawer-edge-top = Arriba
drawer-handle = Tirador
    .description = Muestra el agarre en el borde del panel. Oculto, no se ve nada del cajón hasta que hay una selección, y entonces el agarre se queda mientras dure, así que un cajón que se cerró se puede volver a sacar
drawer-open-on = Abrir con
    .description = Descansar sobre el tirador siempre abre el cajón; selección añade elegir algo en el panel principal
drawer-pin-open = Fijar abierto
drawer-reveal = Apertura
    .description = Cuánto del panel cubre el cajón abierto
drawer-scope-elsewhere = En otro sitio
drawer-scope-main = Panel principal
drawer-title = Cajón
drawer-trigger-hover = Cursor encima
drawer-trigger-selection = Selección

## Popover panel

popover-color = Color
popover-empty = Vacío. Activa el modo de diseño para añadir un panel
popover-fit = Ajustar al contenido
    .description = Se abre con el alto de la lista que contiene, sea cual sea el alto de abajo. Un panel sin alto propio se abre con el alto de abajo
popover-height = Alto
    .description = El alto con el que se abre el panel. Se encoge en una ventana con menos espacio
popover-icon = Icono
    .description = El icono del botón. Sin icono ni etiqueta, muestra el icono del panel que abre
popover-label = Etiqueta
    .description = El texto del botón, junto al icono o en su lugar
popover-preset-playback-menu = Menú de reproducción
popover-slot-panel = Panel de la ventana emergente: { $panel }
popover-title = Ventana emergente
popover-width = Ancho
    .description = El ancho con el que se abre el panel. Se encoge en una ventana con menos espacio

## Mini player
mini-tip-back = Volver a la disposición completa
mini-tip-shrink = Encoger al mini reproductor

## System tray
tray-open = Abrir
tray-pause = Pausa
tray-play = Reproducir
tray-quit = Salir

## Window controls
window-controls-close = Cerrar
window-controls-maximize = Maximizar
window-controls-exit-fullscreen = Salir de pantalla completa
window-controls-fullscreen-zoom = Pantalla completa, u Opción-clic para ampliar
window-controls-mini-toggle = Alternar mini
window-controls-minimize = Minimizar
window-controls-pieces = Botones
    .description = Arrastra a lo largo de la barra para reordenar; arrastra entre las filas, o usa la x y el más de una ficha, para ocultar y mostrar. El botón mini aparece en cuanto hay una disposición mini asignada
window-controls-pin = Fijar
window-controls-pin-mini-only = Fijar solo en mini
    .description = Muestra el botón de fijar solo mientras la ventana está en la disposición mini. En Wayland, fijar necesita KWin y una instalación fuera de Flatpak
window-controls-pin-tip-off = Dejar de mantener sobre las demás ventanas
window-controls-pin-tip-on = Mantener sobre las demás ventanas
window-controls-style = Estilo
    .description = Iconos planos, o los semáforos de macOS
window-controls-style-icons = Iconos
window-controls-title = Controles de ventana
window-controls-traffic-lights = Semáforos

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Análisis
viz-section-color = Color
viz-section-peaks = Picos
viz-section-playback = Reproducción
viz-section-scale = Escala
viz-section-signal = Señal

## Spectrum panel
spectrum-attack = Ataque
    .description = Cuánto tarda una banda en subir casi todo el camino hacia un nivel más fuerte
spectrum-axis-labels = Etiquetas de eje
    .description = Marca el rango a lo ancho del panel: octavas (C1, C2, ...) o frecuencias (100, 1k, 10k)
spectrum-bar-gap = Separación entre barras
    .description = Espacio entre barras; cuanto mayor sea, menos barras caben
spectrum-bar-width = Ancho de barra
    .description = Cuán gruesa se dibuja cada barra; las barras finas dejan sitio a más bandas
spectrum-block-gap = Separación entre bloques
    .description = La junta entre celdas de una columna
spectrum-block-height = Altura de bloque
    .description = Cuán alta se dibuja cada celda de una columna
spectrum-cap-gravity = Gravedad de los picos
    .description = Con cuánta fuerza caen las marcas de pico una vez que la banda baja
spectrum-ceiling = Techo
    .description = Nivel que llena una banda hasta arriba, así que todo lo más fuerte se queda ahí
spectrum-fft-size = Tamaño de FFT
    .description = Ventana de análisis; corta reacciona rápido, larga resuelve más fino
spectrum-floor = Suelo
    .description = Nivel en la base de las bandas, así que todo lo más suave no dibuja nada
spectrum-frequency-scale = Escala de frecuencia
    .description = Cómo se reparten las bandas en el rango: log da a cada octava el mismo ancho, mel sigue cómo se oye el tono, lineal da a cada hercio el mismo ancho
spectrum-gradient-base-color = Color base
    .description = El extremo suave de la rampa personalizada
spectrum-gradient-cover = Carátula
spectrum-gradient-curve = Curva
    .description = Cuánto debe subir el nivel antes de tomar el color de la punta. 1 mezcla de forma uniforme, un valor mayor lo reserva para los picos
spectrum-gradient-mode = Degradado
    .description = Colorea las bandas por sonoridad: la rampa del tema, los colores de la carátula con el color de la canción activado, o un par personalizado
spectrum-gradient-theme = Tema
spectrum-gradient-tip-color = Color de la punta
    .description = El extremo fuerte de la rampa personalizada
spectrum-high-bound-description = La frecuencia más alta que analizan las barras
spectrum-high-fft-size = Tamaño de FFT alto
    .description = Ventana de análisis para las bandas por encima del corte
spectrum-hold-on-pause = Mantener en pausa
    .description = Congela las barras mientras está en pausa en vez de dejarlas caer al silencio
spectrum-labels-frequency = Frecuencia
spectrum-labels-pitch = Tono
spectrum-level-lines = Líneas de nivel
    .description = Dibujar líneas a lo ancho del panel en niveles fijos
spectrum-level-marks = Marcas de nivel
    .description = Rotular las líneas de nivel en dBFS
spectrum-low-bound-description = La frecuencia más baja que analizan las barras
spectrum-orientation = Orientación
    .description = El borde desde el que crecen las bandas
spectrum-outline-bars = Barras de contorno
    .description = Dibuja cada barra como un contorno hueco en vez de una rampa rellena
spectrum-outline-width = Grosor del contorno
    .description = Grosor del trazo de las barras huecas
spectrum-peak-caps = Marcas de pico
    .description = Mantén una marca en el pico reciente de cada banda
spectrum-release = Liberación
    .description = Cuánto tarda una banda en bajar casi todo el camino cuando se calma
spectrum-scale-linear = Lineal
spectrum-scale-log = Log
spectrum-scale-mel = Mel
spectrum-section-bands = Bandas
spectrum-split-at = Cortar en
    .description = Dónde se juntan las zonas, ajustado a la barra más cercana
spectrum-split-zones = Zonas partidas
    .description = Analiza por debajo y por encima de una frecuencia de corte con ventanas de distinto tamaño
spectrum-style = Estilo
    .description = Barras clásicas, bloques estilo LED, o una línea continua
spectrum-style-bars = Barras
spectrum-style-blocks = Bloques
spectrum-style-line = Línea
spectrum-symmetry = Simetría
    .description = Pliega el espectro sobre el centro; hacia delante pone los graves en los bordes, al revés los junta en el medio
spectrum-symmetry-forward = Hacia delante
spectrum-symmetry-reverse = Al revés
spectrum-preset-retro = Retro
spectrum-preset-smooth = Suave
spectrum-preset-ambient = Ambiente
spectrum-preset-analyzer = Analizador

## Waveform panel
waveform-bar-gap = Separación entre barras
    .description = Espacio entre barras; cero las funde en una sola forma
waveform-bar-width = Ancho de barra
    .description = Cuán gruesa se dibuja cada barra
waveform-outline = Contorno
    .description = Traza las barras en vez de rellenarlas; las barras fundidas se leen como una sola forma
waveform-loudness = Banda de volumen
    .description = Dibuja el nivel RMS como una banda más plana dentro de la envolvente de picos
waveform-shade-played = Sombrear lo reproducido
    .description = Tiñe el fondo detrás de la parte de la pista que ya sonó
waveform-split-bars = Dividir colores de barras
    .description = Elige tú el color de las barras a cada lado del cabezal, en lugar de la fuente de color
waveform-played-bars = Barras reproducidas
    .description = Las barras detrás del cabezal
waveform-unplayed-bars = Barras pendientes
    .description = Las barras que aún están delante del cabezal
waveform-gradient-mode = Origen del color
    .description = De dónde toman su color la envolvente y la banda: el acento, la rampa del tema, la carátula, o un par personalizado
waveform-scrobble-marker = Marca de scrobble
    .description = Una línea fina donde la pista cuenta como scrobbleada a Last.fm
waveform-bookmarks = Marcadores
    .description = Los marcadores de la pista actual como flechas en el borde inferior: clic para saltar, clic derecho para editar
waveform-split-channels = Separar canales
    .description = Una fila por canal, izquierdo sobre derecho; las pistas mono se quedan en una sola fila
waveform-live-mode = Forma en vivo
    .description = Qué dibuja la franja mientras suena una emisora de radio: nada, el sonido de la propia emisora, o una forma que se dibuja sola
waveform-live-trace = Traza
waveform-live-motion = Movimiento
waveform-live-window = Ventana en vivo
    .description = Segundos de una emisora de radio que abarca la traza en movimiento; una ventana más amplia significa menos velocidad
waveform-live-expression = Expresión de movimiento
    .description = x va de 0 a 1 a lo ancho de la franja, t son los segundos del reloj del panel; sin cos tan abs sqrt exp ln floor min max clamp mix, con + - * / ^ pi y paréntesis
waveform-live-expression-error = { $reason }, así que la franja dibuja la forma por defecto

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = carácter inesperado en la posición { $at }
expr-error-unknown = nombre desconocido en la posición { $at }
expr-error-arity = número de argumentos incorrecto en la posición { $at }
expr-error-unclosed = paréntesis sin cerrar en la posición { $at }
expr-error-ended = la expresión termina antes de tiempo en la posición { $at }
expr-error-trailing = texto sobrante en la posición { $at }
expr-error-too-deep = anidado demasiado hondo en la posición { $at }
expr-error-too-long = demasiado largo en la posición { $at }

waveform-section-live = En vivo
waveform-streaming = EN STREAMING
waveform-unavailable = No hay forma de onda para esta pista
waveform-preset-progress = Progreso
waveform-preset-solid = Sólido
waveform-preset-outline = Contorno
waveform-preset-stereo = Estéreo
waveform-preset-blocks = Bloques

## VU panel
vu-ballistics = Balística
    .description = VU integra la sonoridad despacio; Pico salta arriba y baja suave
vu-ballistics-peak = Pico
vu-ballistics-vu = VU
vu-cap-gravity = Gravedad de los picos
    .description = Con cuánta fuerza caen las marcas de pico una vez que el medidor baja
vu-channels = Canales
    .description = Separa el par estéreo, o pliégalo en un solo medidor
vu-channels-mono = Mono
vu-channels-stereo = Estéreo
vu-db-scale = Escala en dB
    .description = Dibuja líneas de rejilla etiquetadas en las marcas de dB detrás de los medidores
vu-gradient-mode = Degradado
    .description = Colorea los medidores por nivel: la rampa del tema, los colores de la carátula con el color de la canción activado, o un par personalizado
vu-hold-on-pause = Mantener en pausa
    .description = Congela los medidores mientras está en pausa en vez de dejarlos caer al silencio
vu-orientation = Orientación
    .description = El borde desde el que crecen los medidores
vu-peak-caps = Marcas de pico
    .description = Mantén una marca en el pico reciente de cada medidor
vu-section-meter = Medidor
vu-segment-gap = Separación entre segmentos
    .description = La junta entre celdas de una columna
vu-segment-height = Altura de segmento
    .description = Cuán alta se dibuja cada celda de una columna
vu-style = Estilo
    .description = Una columna continua, o segmentos estilo LED
vu-style-continuous = Continuo
vu-style-segments = Segmentos
vu-preset-analog = Analógico
vu-preset-led-ladder = Escalera LED
vu-preset-peak-hold = Retener picos
vu-preset-mono-strip = Barra mono

## Spectrogram panel
spectrogram-ceiling = Techo
    .description = Nivel que corresponde al extremo claro del mapa de colores, así que todo lo más fuerte se queda ahí
spectrogram-colormap = Mapa de colores
    .description = Cómo se traduce el volumen a color
spectrogram-colormap-cover = Carátula
spectrogram-colormap-grayscale = Escala de grises
spectrogram-colormap-ice = Hielo
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Tema
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Dirección
    .description = El borde por el que entran las columnas nuevas, que también decide si el eje de frecuencias sube por el panel o lo cruza
spectrogram-fft-size = Tamaño de FFT
    .description = Tamaño de la ventana de análisis, un equilibrio entre lo rápido que una columna sigue un transitorio y lo bien que separa dos notas graves
spectrogram-floor = Suelo
    .description = Nivel que corresponde al extremo oscuro del mapa de colores, así que todo lo más suave se lee como fondo
spectrogram-grid = Cuadrícula
    .description = Líneas de frecuencia sobre la imagen
spectrogram-high-bound = Límite superior
    .description = Parte alta del eje de frecuencias, limitada por debajo de Nyquist para descartar las octavas más altas, casi silenciosas
spectrogram-history = Historial
    .description = Cuántas columnas conserva el panel antes de que la más antigua salga por el borde
spectrogram-hold-on-pause = Mantener en pausa
    .description = Mantener la imagen fija en pausa en vez de dejar que le entre silencio deslizándose
spectrogram-labels = Etiquetas
    .description = Los números de frecuencia a lo largo de la regla, donde el panel tiene sitio para ellos
spectrogram-log-scale = Escala logarítmica
    .description = Dar a cada octava el mismo espacio, la lectura musical, en vez del espaciado uniforme en Hz de un instrumento de laboratorio
spectrogram-low-bound = Límite inferior
    .description = Parte baja del eje de frecuencias
spectrogram-section-picture = Imagen
spectrogram-speed = Velocidad
    .description = Con qué rapidez se desplaza la imagen, en columnas por segundo
spectrogram-preset-lab = Laboratorio
spectrogram-preset-waterfall = Cascada
spectrogram-preset-ambient = Ambiente
spectrogram-preset-low-end = Graves

## Oscilloscope panel

oscilloscope-channels = Canales
    .description = Pliega en una sola traza, superpón ambas, o apila un recuadro para cada una
oscilloscope-channels-mono = Mono
oscilloscope-channels-overlay = Superposición
oscilloscope-channels-split = Separado
oscilloscope-fill = Relleno
    .description = Un relleno suave entre la traza y la línea central
oscilloscope-gain = Ganancia
    .description = Escala vertical, para llevar una pista silenciosa a una traza legible
oscilloscope-gradient-mode = Degradado
    .description = Colorea la traza por excursión: la rampa del tema, los colores de la carátula con el color de la canción activado, o un par personalizado
oscilloscope-grid = Cuadrícula
    .description = Dibuja la retícula detrás de la traza
oscilloscope-hold-on-pause = Mantener en pausa
    .description = Mantén el fotograma detenido en pausa en vez de dejar que la traza se aplane
oscilloscope-line-width = Grosor de la línea
    .description = Con qué grosor se dibuja la traza
oscilloscope-persistence = Persistencia
    .description = Cuánto tiempo quedan visibles los fotogramas anteriores detrás de la traza, el efecto de persistencia fosforescente
oscilloscope-section-trace = Trazo
oscilloscope-trigger = Disparo
    .description = Inicia cada fotograma donde la señal cruza el nivel de disparo, para que el material periódico se quede quieto. Tono se fija en el periodo de la nota y vuelve a Ascendente cuando no hay una nota clara
oscilloscope-trigger-falling = Descendente
oscilloscope-trigger-level = Nivel de disparo
    .description = El nivel en el que se busca el cruce
oscilloscope-trigger-off = Desactivado
oscilloscope-trigger-pitch = Tono
oscilloscope-trigger-rising = Ascendente
oscilloscope-window = Ventana
    .description = Cuánto tiempo abarca la traza a lo largo del panel
oscilloscope-preset-phosphor = Fósforo
oscilloscope-preset-sweep = Barrido
oscilloscope-preset-zoom = Zoom
oscilloscope-preset-stereo = Estéreo

## Shader panel
shader-panel-enable = Activar
shader-panel-inspect = Inspeccionar
shader-panel-note-empty-body = Elige un ejemplo, o apunta el panel a un archivo .wgsl que defina fs_user(uv).
shader-panel-note-empty-title = No hay ningún shader cargado.
shader-panel-note-missing-body = Este panel hace referencia a un shader que el espacio de trabajo no tiene, así que no hay nada que ejecutar.
shader-panel-note-missing-title = { $name } no está en los shaders de este espacio de trabajo.
shader-panel-note-off-body = El código y sus enlaces siguen aquí, solo que no se están ejecutando.
shader-panel-note-off-title = Este shader está desactivado.
shader-panel-note-pending-body = Llegó con una disposición o un espacio de trabajo en vez de salir de esta máquina, así que sigue desactivado hasta que lo revises.
shader-panel-note-pending-title = Este shader todavía no se ha revisado.
shader-pending-origin-file = Dice venir de { $path }
shader-pending-origin-inline = No hay ningún archivo detrás; el código vino con la disposición
shader-pending-more-lines = { $count ->
    [one] ... { $count } línea más
   *[other] ... { $count } líneas más
}
shader-eject-name-taken = { $count ->
    [one] { $name } ya tiene { $count } copia numerada en los shaders de este espacio de trabajo
   *[other] { $name } ya tiene { $count } copias numeradas en los shaders de este espacio de trabajo
}
shader-eject-not-in-pool = { $name } no está en los shaders de este espacio de trabajo
shader-eject-failed = al volcar: { $error }
shader-panel-pick = Elegir un shader
shader-panel-run-shader = Ejecutar el shader
    .description = Desactivado mantiene el código, el marcador y los enlaces en su sitio y no pinta nada
shader-panel-section-routes = Rutas

## Editor de shaders

shader-edit-here = Editar
shader-editor-window-title = rox - Editor de shaders
shader-editor-target-screen = Shader de pantalla
shader-editor-target-backdrop = Shader de fondo
shader-editor-origin-pool = Un shader del espacio de trabajo: aplicar llega a cada superficie que lo usa
shader-editor-origin-pool-file = Un shader del espacio de trabajo, con su copia de trabajo en { $path }
shader-editor-origin-file = Vinculado a { $path }, que también se escribe al aplicar
shader-editor-origin-inline = El código propio de esta superficie
shader-editor-apply = Aplicar
shader-editor-revert = Revertir
shader-editor-close = Cerrar
shader-editor-hint-press = Pulsa
shader-editor-hint-apply = para aplicar
shader-editor-status-unchecked = Nada que comprobar todavía
shader-editor-status-ok = Compila
shader-editor-status-error = Este shader no compiló:
shader-editor-section-uniforms = Uniforms
shader-editor-section-textures = Texturas
shader-editor-section-slots = Slots
shader-editor-section-signals = Señales
shader-editor-slot-unnamed = Slot { $n }
shader-editor-signals-empty = El pool aún no tiene señales. Añade algunas en la ventana Señales y aparecerán aquí con medidores en vivo.
shader-editor-uniform-time = Segundos que lleva el shader, congelado mientras el feed lo esté
shader-editor-uniform-delta = Segundos desde su último fotograma, 0 en el primero
shader-editor-uniform-resolution = La superficie en píxeles de dispositivo
shader-editor-uniform-mouse = xy el cursor en píxeles de dispositivo, z y w los botones
shader-editor-uniform-meta-0 = x volumen, y posición de la pista, z reproduciendo, w duración de la pista en segundos
shader-editor-uniform-meta-1 = x brillo de la página, y tema claro, z presencia del cursor, w forma del contenido
shader-editor-texture-screen = Lo que hay bajo la superficie en este fotograma
shader-editor-texture-prev = El último fotograma de esta superficie, para estelas

## Genre grid panel
genre-grid-clear-picked = Borrar los géneros elegidos
genre-grid-desaturate = Desaturar durante la reproducción
    .description = Pasa a escala de grises todos los mosaicos salvo el del género que suena; al pasar el cursor vuelve el color de un mosaico
genre-grid-dim-while-playing = Atenuar durante la reproducción
    .description = Apaga todos los mosaicos salvo el del género que suena; al pasar el cursor un mosaico vuelve a encenderse
genre-grid-follow-description = Desplázate al género que suena cada vez que cambia la pista
genre-grid-merge-many = Fusionar { $count } géneros en "{ $target }"
genre-grid-merge-one = Fusionar "{ $source }" en "{ $target }"
genre-grid-pick-filters = Elegir filtra la biblioteca
    .description = Hacer clic en un género acota a él todos los paneles que siguen la búsqueda compartida; desactivado deja el clic como una selección normal
genre-grid-play-genres = Reproducir { $count } géneros
genre-grid-resume-description = Vuelve al género que suena cuando dejas de navegar
genre-grid-show-names = Mostrar nombres
    .description = Escribe el género bajo cada mosaico en vez de solo al pasar el cursor
genre-grid-smooth-description = Deslízate hasta el género en vez de saltar
genre-grid-tally = { $albums ->
    [one] { $albums } álbum
   *[other] { $albums } álbumes
}, { $tracks ->
    [one] { $tracks } pista
   *[other] { $tracks } pistas
}
genre-grid-tile-face = Cara del mosaico
    .description = Qué muestra un mosaico: las carátulas de los álbumes del género, las carátulas bañadas en el color propio del género, o una tarjeta de color plano con el nombre encima
genre-grid-unmerge = { $count ->
    [one] Deshacer la fusión de { $count } valor
   *[other] Deshacer la fusión de { $count } valores
}
genre-grid-preset-spotlight = Foco
genre-grid-preset-compact = Compacto
genre-grid-preset-browse = Explorar
genre-grid-preset-shelf = Estante
genre-grid-preset-cards = Tarjetas

## Artist grid panel
artist-grid-clear-picked = Borrar los artistas elegidos
artist-grid-desaturate = Desaturar durante la reproducción
    .description = Pasa a escala de grises todos los mosaicos salvo el del artista que suena; al pasar el cursor vuelve el color de un mosaico
artist-grid-dim-while-playing = Atenuar durante la reproducción
    .description = Apaga todos los mosaicos salvo el del artista que suena; al pasar el cursor un mosaico vuelve a encenderse
artist-grid-follow-description = Desplázate al artista que suena cada vez que cambia la pista
artist-grid-select-description = Selecciona el artista que suena y desplázate a él cada vez que cambia la pista, para que una lista que sigue la selección lo muestre. Justo después de desplazar la cuadrícula solo lo selecciona
artist-grid-group-mode = Un mosaico por
    .description = El artista del álbum acreditado deja los invitados de un disco en el acto que lo publicó; el artista de la pista pone cada colaboración en un mosaico propio
artist-grid-pick-filters = Elegir filtra la biblioteca
    .description = Hacer clic en un artista acota a él todos los paneles que siguen la búsqueda compartida; desactivado deja el clic como una selección normal
artist-grid-play-artists = Reproducir { $count } artistas
artist-grid-portraits = Retratos de artista
    .description = Muestra la foto de cada artista, buscada una vez por nombre y guardada en disco; desactivado muestra la carátula del primer álbum
artist-grid-resume-description = Vuelve al artista que suena cuando dejas de navegar
artist-grid-section-grouping = Agrupación
artist-grid-show-names = Mostrar nombres
    .description = Escribe el artista bajo cada mosaico en vez de solo al pasar el cursor
artist-grid-smooth-description = Deslízate hasta el artista en vez de saltar
artist-grid-tally = { $albums ->
    [one] { $albums } álbum
   *[other] { $albums } álbumes
}, { $tracks ->
    [one] { $tracks } pista
   *[other] { $tracks } pistas
}
artist-grid-track-artist = Artista de la pista
artist-grid-preset-spotlight = Foco
artist-grid-preset-compact = Compacto
artist-grid-preset-browse = Explorar
artist-grid-preset-shelf = Estante
artist-grid-preset-portraits = Retratos

## Wall panels
wall-dim-always = Siempre
    .description = Mantén los mosaicos atrás incluso cuando no suena nada; solo el mosaico bajo el cursor se ve entero
wall-dim-amount = Intensidad
    .description = Cuánto se apagan los demás mosaicos; al 100% desaparecen
wall-gap = Separación
    .description = Espacio entre los mosaicos
wall-name-alignment = Alineación de nombres
    .description = Alinea los pies de foto bajo sus mosaicos
wall-rounding = Redondeo
    .description = Redondea las esquinas de cada mosaico; al 100% es un círculo
wall-section-picking = Selección
wall-show-counts = Mostrar recuentos
    .description = El recuento de álbumes y pistas bajo cada nombre
wall-tile-size = Tamaño del mosaico
    .description = El lado más largo de los mosaicos; las columnas reparten el ancho del panel por igual

## Metadata panel
metadata-always-edit = Editar siempre
    .description = Muestra los campos de etiquetas como entradas y guarda lo escrito cuando una entrada pierde el foco
metadata-copy-field = Copiar { $field }
metadata-cover-background = Carátula de fondo
    .description = La carátula de la pista detrás de los campos
metadata-cover-opacity = Opacidad de la portada
    .description = Cuánto se ve la portada detrás de los campos
metadata-display = Presentación
    .description = La ficha encabezada por el título, o una tabla plana de etiqueta y valor desde arriba
metadata-display-sheet = Ficha
metadata-display-table = Tabla
metadata-custom-add = Añade una etiqueta por nombre, como MOOD
metadata-custom-owned = { $name } es uno de los campos propios del panel. Márcalo en la lista.
metadata-custom-shown = { $name } ya está en la lista.
metadata-edit-save = Guardar
metadata-edit-too-many = Demasiadas pistas seleccionadas para editarlas aquí ({ $count }). Usa el editor de etiquetas.
metadata-edit-tracks = Editando { $count } pistas
metadata-several-tracks = { $count } pistas seleccionadas
metadata-field-album-artist-sort = Orden de artista del álbum
metadata-field-album-sort = Orden de álbum
metadata-field-artist-sort = Orden de artista
metadata-field-bit-depth = Profundidad de bits
metadata-field-bitrate = Tasa de bits
metadata-field-bookmarks = Marcadores
metadata-field-bpm-measured = { $bpm } (medido por rox)
metadata-field-codec = Códec
metadata-field-comment = Comentario
metadata-field-copies = Copias
metadata-field-cover = Portada
metadata-field-source = Fuente
metadata-source-local = Local
metadata-source-radio = Radio
metadata-source-subsonic = Subsonic
metadata-source-unknown = Desconocido
metadata-field-station = Emisora
metadata-field-homepage = Sitio web
metadata-field-disc = Disco
metadata-field-file = Archivo
metadata-field-first-played = Primera reproducción
metadata-field-folder = Carpeta
metadata-field-gain-album = Ganancia del álbum
metadata-field-gain-track = Ganancia de la pista
metadata-field-last-played = Última reproducción
metadata-field-lastfm-listeners = Oyentes globales
metadata-field-lastfm-loved = Favorita en Last.fm
metadata-field-lastfm-plays = Reproducciones globales
metadata-field-lastfm-tags = Etiquetas de Last.fm
metadata-field-lastfm-user-plays = Tus scrobbles
metadata-field-lyrics = Letra
metadata-field-mb-country = País de lanzamiento
metadata-field-mb-date = Lanzamiento
metadata-field-mb-first-release = Primer lanzamiento
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Sello
metadata-field-missing = Falta
metadata-field-rank = Puesto en la biblioteca
metadata-field-recent-plays = Reproducciones (30 días)
metadata-field-sample-rate = Frecuencia de muestreo
metadata-field-similar = Pistas parecidas
metadata-field-size = Tamaño
metadata-field-title-sort = Orden de título
metadata-field-track = Pista
metadata-fields = Campos
    .description = Qué campos lista la hoja; un campo sin valor muestra n/d, y un nombre de ordenación solo aparece donde difiere
metadata-find-online = Buscar metadatos en línea...
metadata-no-library = Sin biblioteca
metadata-romanize = Romanizar
metadata-romanize-needs-dictionary = Un nombre en kanji necesita el diccionario japonés. Consíguelo en Ajustes > Biblioteca.
metadata-romanize-sort-names = Romanizar los nombres de ordenación
metadata-row-borders-description = La línea fina bajo cada fila de la tabla
metadata-cover-embedded = Incrustada, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Ocultar campos vacíos
    .description = Omitir un campo activado sin valor en vez de listarlo como n/d
metadata-loved-no = No
metadata-loved-yes = Sí
metadata-lyrics-plain = Sin tiempos
metadata-lyrics-synced = Sincronizada
metadata-missing-none = Nada
metadata-rank-value = n.º { $rank }
metadata-tags-scope-album = (etiquetas del álbum)
metadata-tags-scope-artist = (etiquetas del artista)
metadata-track-of = { $track } de { $total }
metadata-value-none = n/d
metadata-details = Detalles
metadata-details-none = Sin etiquetas guardadas
metadata-details-yes = Sí
metadata-details-no = No
metadata-source = Origen
    .description = Sigue lo que suena o lo seleccionado, o lee la biblioteca en conjunto
metadata-stripes-description = Tiñe una fila de la tabla sí y otra no
metadata-preset-tagging = Etiquetado
metadata-preset-technical = Técnico
metadata-preset-listening = Escuchas
metadata-preset-minimal = Mínimo
metadata-preset-overview = Resumen

## History panel
history-column-last-played = Última reproducción
history-live-plays-file = Reproduce tu propia copia de esta canción
history-live-plays-station = Reproduce la emisora; tu biblioteca no tiene esta canción
history-empty-never = Todas las pistas se han reproducido
history-empty-recent = Todavía no hay escuchas
history-headings = Parte la lista reciente en tandas por álbum; Ampliado añade la carátula y las estadísticas
history-title = Historial
history-view-most = Más reproducidas
history-view-never = Nunca reproducidas
history-view-recent = Reproducidas hace poco
history-view-recent-short = Recientes
history-play-from = Reproducir desde
history-unknown-row = No está en tu biblioteca; haz doble clic para reproducirla desde un plugin
history-finding = Buscando { $title } en { $source }
history-not-found = { $source } no tiene resultados para { $title }
history-find-failed = No se pudo buscar en { $source }: { $reason }
history-no-plugins = Ningún plugin en ejecución puede buscar esta canción
history-pick-plugin = Elige un plugin en Reproducir desde, en el menú de esta fila
history-view-row = Vista
    .description = Qué corte del registro de escuchas muestra el panel
history-preset-timeline = Cronología
history-preset-charts = Éxitos
history-preset-discover = Descubrir

## Folder tree panel
folder-tree-clear-scope = Borrar el alcance de carpeta
folder-tree-collapse-all = Contraer todo
folder-tree-collapse-branch = Contraer rama
folder-tree-cover-art = Carátula
    .description = Muestra la carátula en lugar del icono de la fila, en carpetas o en canciones
folder-tree-cover-folders = Carpetas
folder-tree-cover-songs = Canciones
folder-tree-empty = Todavía no hay carpetas en la biblioteca
folder-tree-expand-branch = Expandir rama
folder-tree-follow-description = Revela la pista que suena y desplázate a ella cada vez que cambia
folder-tree-nonmatch-folders = Carpetas sin coincidencias
    .description = Oculta las carpetas sin coincidencias, o déjalas atenuadas
folder-tree-nonmatch-songs = Canciones sin coincidencias
    .description = Dentro de una carpeta que coincide, atenúa las canciones sueltas u ocúltalas
folder-tree-play-folder = Reproducir la carpeta
folder-tree-play-songs = { $count ->
    [one] Reproducir
   *[other] Reproducir { $count } canciones
}
folder-tree-resume-description = Vuelve a la pista que suena cuando dejas de navegar
folder-tree-scope-to-folder = Acotar el filtro a la carpeta
folder-tree-smooth-description = Deslízate hasta la pista en vez de saltar
folder-tree-stripes-description = Tiñe una fila sí y otra no para que un árbol profundo se lea de un vistazo
folder-tree-title = Árbol
folder-tree-preset-covers = Portadas
folder-tree-preset-search = Búsqueda
folder-tree-preset-now-playing = Sonando

## Art panel
art-animated = Reproduce una carátula animada desde la carpeta del álbum, como cover.gif, cover.webp o cover.mp4. «Al pasar el puntero» reproduce la que está bajo el puntero, «Siempre» también la que está al frente
art-animated-off = No
art-animated-hover = Al pasar el puntero
art-animated-always = Siempre
art-always = Mantén las carátulas atrás incluso cuando no suena nada; solo la carátula bajo el cursor se ve entera
art-covers-section = Carátulas
art-desaturate = Pasa a escala de grises todas las carátulas salvo la del álbum que suena; al pasar el cursor vuelve el color de una carátula
art-dim-while-playing = Apaga todas las carátulas salvo la del álbum que suena; al pasar el cursor una carátula vuelve a encenderse
art-disc-style = Estilo de disco
    .description = Presenta cada carátula como un CD o como la etiqueta de un vinilo
art-fill-panel = Llenar el panel
    .description = Dimensiona la carátula centrada solo por la altura del panel (por el ancho cuando está vertical); las carátulas laterales se salen del borde en vez de encogerla
art-follow-description = Centra el álbum que suena cada vez que cambia la pista
art-glow = Resplandor
    .description = Concentra el color de acento detrás de la carátula centrada; con el tinte de carátula activado toma el color del álbum que suena
art-label-position = Posición de la etiqueta
    .description = Dónde va el rótulo del álbum: arriba, bajo la carátula, en el borde inferior u oculto
art-letter-rail = Barra de salto
    .description = Iniciales, años o estrellas en el borde del estante, según el orden; un clic salta al comienzo de esa marca
art-layout-section = Disposición
art-perspective = Perspectiva
    .description = Gira las carátulas laterales con el ángulo de abajo; apagada quedan planas y cuadradas, el único modo donde se aplica el redondeo de carátulas
art-recede = Luz de fondo
    .description = Cuánta luz recibe la carátula más al fondo; las que hay entre ella y el centro se reparten la distancia por igual
art-spacing = Separación de carátulas
    .description = A qué distancia de la carátula central queda la primera de cada lado; pasada la mitad la despeja y le deja sitio
art-stride = Separación de la pila
    .description = Cuánto se separan entre sí las carátulas detrás de la primera; también fija cuánto recorre un arrastre por carátula
art-visible = Carátulas visibles
    .description = Cuántas carátulas hay a cada lado de la central; la última se desvanece al salir
art-tilt = Ángulo de giro
    .description = Cuánto giran las carátulas laterales alejándose de ti
art-reflections = Reflejos
    .description = Refleja cada carátula en el suelo bajo el estante
art-resume-description = Vuelve a centrar el álbum que suena cuando dejas de navegar
art-shadows = Sombras
    .description = Una sombra suave bajo cada carátula
art-smooth-description = Deslízate hasta el álbum en vez de saltar
art-title = Carrusel de álbumes
art-vertical-layout = Disposición vertical
    .description = Apila el estante como una columna que se desplaza arriba y abajo en vez de una fila
art-preset-gallery = Galería
art-preset-spotlight = Foco
art-preset-browse = Explorar
art-preset-jukebox = Rocola

## Playlists panel
playlists-art-description = La carátula de los encabezados desplegados
playlists-line-height-description = Una línea de encabezado; se dibuja dentro de las filas que el bloque ya tiene, así que encoger una línea abre espacio en vez de agrandar el bloque
playlists-meta-line = Línea de datos
playlists-meta-line-description = Lo que muestra la segunda fila bajo ella, del mismo modo
playlists-name-line = Línea del nombre
playlists-name-line-description = Lo que muestra la primera fila del encabezado, de izquierda a derecha; un separador o divisor reparte los lados
playlists-columns = Qué columnas de pista se ven junto al título
playlists-delete = Eliminar la lista
playlists-delete-body = La lista desaparece y sus pistas se quedan en la biblioteca.
playlists-delete-body-service = La lista también se elimina en { $service }.
playlists-folder-delete = Eliminar la carpeta
playlists-folder-delete-body = Sus listas y carpetas pasan a "{ $folder }". No se elimina ninguna lista.
playlists-folder-delete-body-top = Sus listas y carpetas pasan al nivel superior. No se elimina ninguna lista.
playlists-folder-delete-body-empty = La carpeta está vacía.
playlists-refuse-foreign = "{ $name }" solo admite pistas de { $source }
playlists-refuse-long = "{ $name }" tiene más de { $count } pistas, más de lo que rox envía a su servicio
playlists-refuse-not-offered = "{ $name }" no se puede cambiar así desde rox
playlists-refuse-unread = "{ $name }" aún no se ha leído entera desde su servicio, así que sus pistas no se pueden cambiar
playlists-refuse-failed = Un cambio en "{ $name }" no llegó a su servicio, así que sus pistas no se pueden cambiar hasta que rox la vuelva a leer
playlists-refuse-stale = La lista cambió mientras se hacía el cambio, así que no se cambió nada. Inténtalo de nuevo.
playlists-refused-service = No se pudo cambiar "{ $name }" en su servicio: { $reason }
playlists-refused-offline = No se pudo contactar con el plugin para cambiar "{ $name }". rox la vuelve a leer desde su servicio cuando el plugin esté en marcha.
playlists-refused-moved = "{ $name }" ya no coincidía con su servicio, así que rox la volvió a leer y no envió el cambio. Vuelve a hacerlo si aún lo quieres.
playlists-edit-query = Editar la consulta...
playlists-empty = Todavía no hay listas; añade pistas o usa Nueva lista
playlists-export-tooltip = Exportar una lista
playlists-headings = Parte las pistas de cada lista en tandas por álbum; Ampliado añade la carátula y las estadísticas
playlists-import-tooltip = Importar una lista
playlists-import = Importar una lista...
playlists-imported-fallback = Importada
playlists-new = Nueva lista...
playlists-new-smart = Nueva lista inteligente...
playlists-new-folder = Nueva carpeta...
playlists-move-to-folder = Mover a carpeta
playlists-cut = Cortar
playlists-paste = Pegar
playlists-top-level = Nivel superior
playlists-refuse-drag-out = Las pistas de una lista inteligente no se pueden arrastrar fuera
playlists-refuse-edit-query = Edita la consulta para cambiar lo que tiene una lista inteligente
playlists-refuse-smart-source = Una lista inteligente saca sus pistas de su consulta
playlists-remove = { $count ->
    [one] Quitar de la lista
   *[other] Quitar { $count } de la lista
}
playlists-rename = Renombrar...
playlists-reverse-tooltip = Invertir el orden
playlists-title = Listas de reproducción
playlists-preset-albums = Álbumes
playlists-preset-classic = Clásico
playlists-preset-covers = Portadas
playlists-preset-minimal = Mínimo

## Queue panel
queue-clear = Vaciar la cola
queue-empty = La cola está vacía
queue-end-stops = La reproducción termina aquí: Seguir reproduciendo está desactivado.
queue-end-repeats = La cola vuelve a empezar desde el principio: la repetición está activada.
queue-end-repeats-track = La pista actual se repite hasta que desactives la repetición.
queue-end-drawing = Seguir reproduciendo está buscando más pistas...
queue-end-list = Cerca del final, Seguir reproduciendo añade las siguientes de la lista.
queue-end-random = Cerca del final, Seguir reproduciendo añade más al azar.
queue-end-albums = Cerca del final, Seguir reproduciendo añade más álbumes.
queue-end-similar = Cerca del final, Seguir reproduciendo añade pistas que suenan parecido a la pista con la que empezaste.
queue-end-unplayed = Cerca del final, Seguir reproduciendo añade más, primero las nunca reproducidas.
queue-end-source = Cerca del final, Seguir reproduciendo añade más de la misma fuente.
queue-headings = Parte la cola en tandas por álbum; Ampliado añade la carátula y las estadísticas
queue-next = A continuación
queue-next-from = A continuación, de «{ $name }»
queue-next-about = Suenan cuando terminan las pistas que pusiste en la cola. Si reproduces otra cosa, se sustituyen.
queue-next-refill = A continuación, de Seguir reproduciendo
queue-next-refill-about = Las añadió Seguir reproduciendo. Si reproduces otra cosa, se sustituyen.
queue-playing-row = Pista en curso arriba
    .description = La pista que suena va encima de la cola, marcada con un icono de reproducción
queue-play-now = Reproducir ahora
queue-remove = { $count ->
    [one] Quitar de la cola
   *[other] Quitar { $count } de la cola
}
queue-upcoming-rows = Pistas siguientes debajo
    .description = Lo que suena después de la cola aparece debajo, atenuado
queue-title = Cola
queue-preset-albums = Álbumes
queue-preset-detailed = Detallado
queue-widget-always-modal = Abrir siempre como ventana modal
    .description = Abre la cola en una ventana modal siempre, en vez de saltar a un panel de cola que ya esté abierto
queue-widget-clear-queue = Vaciar la cola
queue-widget-more = +{ $count } más
queue-widget-open-on-click = Abrir la cola al hacer clic
    .description = Haz clic en el widget para saltar a un panel de cola abierto, o abrir la cola en una ventana cuando no haya ninguno
queue-widget-section-click = Clic
queue-widget-title = Widget de cola
queue-widget-up-next = A continuación

## Biography panel
biography-active-between = Activo de { $from } a { $to }
biography-active-since = Activo desde { $from }
biography-background = Fondo
    .description = El fanart del artista detrás del texto, atenuado y desvaneciéndose hacia abajo
biography-background-opacity = Opacidad del fondo
    .description = Cuánto se ve el fanart detrás del texto
biography-bio-fill = La descripción llena el espacio disponible
    .description = Estirar el texto de la biografía para ocupar el espacio disponible
biography-cycle = Rotar imágenes de cabecera
    .description = Recorre el banner y el fanart del artista en la cabecera con un fundido, y pasa de una a otra a mano con las flechas que aparecen al pasar el ratón
biography-cycle-interval = Intervalo de rotación
    .description = Cuánto se mantiene cada imagen de cabecera antes de que aparezca la siguiente
biography-fill-width = Llenar el ancho
    .description = Deja que una cabecera alta ocupe todo el ancho en vez de quedarse limitada y centrada
biography-flag = Bandera del país
    .description = Mostrar el país como bandera en vez de su código de dos letras
biography-from-lastfm = De Last.fm
biography-from-plugin = De { $plugin }
biography-header-banner = Banner
    .description = La franja ancha con el logo que TheAudioDB guarda del artista, en la cabecera
biography-header-blur = Ajustar con fondo difuminado
    .description = Con las proporciones apagadas, encajar la imagen entera en la franja sobre una versión difuminada de sí misma en vez de recortarla
biography-header-fanart = Fanart
    .description = Los fanarts 16:9 del artista de TheAudioDB, en la cabecera
biography-header-height = Altura de la cabecera
    .description = La altura de la franja de cabecera en px, y el tope para una que mantiene sus proporciones
biography-header-image = Imagen de cabecera
    .description = El banner ancho del artista de arriba, o el retrato cuando no hay banner
biography-header-overlay = Título sobre la cabecera
    .description = Poner el nombre, el origen y los años sobre la parte baja de la imagen de cabecera en vez de debajo
biography-hide-empty = Plegar sin biografía
    .description = Sin pista, sin etiqueta de artista o si no se encuentra nada, el panel no ocupa sitio, y los paneles de alrededor se juntan
biography-keep-aspect = Mantener la proporción
    .description = Muestra la cabecera con sus proporciones en vez de recortarla para llenar una franja
biography-limit-bio = Limitar la altura de la descripción
biography-listeners-count = { $count ->
    [one] { $count } oyente
   *[other] { $count } oyentes
}
biography-looking-up = Buscando { $name }
biography-min-height = Altura mínima de la descripción
biography-name-source = Nombre desde
    .description = Qué etiqueta nombra al artista: el artista de la pista, o el artista del álbum en un recopilatorio o un disco lleno de invitados
biography-no-artist-tag = Sin etiqueta de artista
biography-no-text = No hay biografía guardada
biography-not-found = No se encontró nada de { $name }
biography-plays-count = { $count ->
    [one] { $count } reproducción
   *[other] { $count } reproducciones
}
biography-profile = Origen y años
    .description = El código de país y los años en activo, de TheAudioDB
biography-refresh = Actualizar
biography-seconds = { $count } s
biography-show-less = Mostrar menos
biography-show-more = Mostrar más
biography-similar-artists = Artistas parecidos
    .description = Artistas relacionados según los datos de escucha, como fichas: un clic abre su ficha, y una lupa en los que la biblioteca tiene los selecciona en la búsqueda
biography-similar-heading = Artistas parecidos
biography-stats = Estadísticas
    .description = Oyentes y reproducciones en Last.fm, bajo el nombre
biography-tags = Etiquetas
    .description = Las etiquetas de género como una fila de fichas
biography-title = Biografía
biography-top-tracks = Pistas más escuchadas
    .description = Las pistas más reproducidas en Last.fm, un clic reproduce las que tenga la biblioteca y el más las pone en cola
biography-top-tracks-count = Número de pistas
    .description = Cuántas de las pistas más escuchadas listar
biography-top-tracks-heading = Pistas más escuchadas
biography-preset-reader = Lectura
biography-preset-poster = Póster
biography-preset-discover = Descubrir
biography-preset-compact = Compacto

## Status panel
status-count-albums = { $count ->
    [one] 1 álbum
   *[other] { $count } álbumes
}
status-count-artists = { $count ->
    [one] 1 artista
   *[other] { $count } artistas
}
status-count-genres = { $count ->
    [one] 1 género
   *[other] { $count } géneros
}
status-count-plays = { $count ->
    [one] 1 reproducción
   *[other] { $count } reproducciones
}
status-count-selected = { $count ->
    [one] { $count } seleccionado
   *[other] { $count } seleccionados
}
status-count-tracks = { $count ->
    [one] 1 pista
   *[other] { $count } pistas
}
status-readouts = Lecturas
    .description = Arrastra a lo largo de la barra para reordenar; arrastra entre las filas, o usa la x y el más de una ficha, para ocultar y mostrar
status-scope-selection = Selección
status-title = Estado

## Output panel
output-detail-badge = Distintivo
output-detail-compact = Compacto
output-detail-expanded = Ampliado
output-detail-label = Detalle
    .description = Distintivo lo deja en una ficha con el resto al pasar el cursor; compacto le da al titular una línea propia, para una tira a lo largo de un borde; ampliado añade los motivos al lado, o debajo cuando el panel es demasiado estrecho
output-device-name = Nombre del dispositivo
    .description = Nombra el dispositivo activo en el titular; desactivado deja la línea con el modo, la frecuencia y el formato
output-file-rate = Frecuencia del archivo
    .description = Confirma la frecuencia propia del archivo en reproducción cuando nada la está convirtiendo. Una conversión se señala de todas formas, porque de eso trata el aviso
output-mode-exclusive = Exclusivo
output-mode-shared = Compartido
output-no-output = Sin salida
output-nothing-playing = No suena nada
output-pick-another-device = Elige otro dispositivo, o desactiva el modo exclusivo
output-headline-numbers = { $rate } Hz, { $channels } can., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } en { $device }, { output-headline-numbers }
output-fell-back-to-shared = Exclusivo pasó a compartido: { $why }
output-replaygain-levelling = ReplayGain está nivelando este archivo en { $db } dB
output-replaygain-short = ReplayGain { $db } dB
output-rate-resampled = El archivo en reproducción es de { $rate } Hz, remuestreado para alcanzar el dispositivo
output-rate-resampled-short = Archivo de { $rate } Hz remuestreado
output-rate-native = El archivo en reproducción es de { $rate } Hz, así que nada lo remuestrea
output-rate-native-short = Archivo de { $rate } Hz, sin remuestreo
output-start-track-hint = Pon una pista para ver el formato que aceptó el dispositivo
output-title = Salida

## Track columns
columns-album-artist-sort = Orden de artista del álbum
columns-album-sort = Orden de álbum
columns-artist-sort = Orden de artista
columns-bits = Bits
columns-bpm = BPM
columns-codec = Códec
columns-cover = Carátula
columns-date = Fecha
columns-fav = Fav
columns-gain = Ganancia
columns-kbps = Kbps
columns-khz = kHz
columns-name = Nombre
columns-number = Número
columns-scanned = Escaneada
columns-similar = Parecido
columns-source = Fuente
columns-title-sort = Orden de título

## Filter panel
filter-add-column = Añadir columna
filter-add-column-tooltip = Añadir columna
filter-add-button = Botón para añadir columnas
    .description = Muestra el botón de añadir a la derecha de las columnas; también se pueden añadir columnas desde el menú del panel
filter-all = Todo
filter-clear-filters = Borrar los filtros
filter-clear-selection = Borrar la selección
filter-empty = Elige un campo para empezar a filtrar
filter-over-cap = { $count } más, busca para acotar
filter-remove-column = Quitar columna

## Query panel
search-chips-below = Debajo
search-chips-inline = En línea
search-filter-chips = Fichas de filtro
    .description = Dónde muestra el cuadro los filtros en uso
search-placeholder = Consultar la biblioteca
search-placeholder-opens = Haz clic para buscar

## Playback panel
playback-buttons = Botones
    .description = Arrastra a lo largo de la barra para reordenar; arrastra entre las filas, o usa la x y el más de una ficha, para ocultar y mostrar
playback-continue-down-list = Seguir reproduciendo, lista abajo
playback-continue-off = Seguir reproduciendo desactivado
playback-continue-weighted = Seguir reproduciendo, primero lo nunca puesto
playback-crossfade-inside-albums = Dentro de los álbumes
playback-crossfade-off = Fundido encadenado desactivado
playback-crossfade-tip = Fundido encadenado de { $length }
playback-speed-normal = Velocidad normal
playback-speed-tip = Velocidad { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Mantener el tono
playback-pitch = Tono { $pitch }
playback-speed-pitch-tip = Velocidad { $speed }, tono { $pitch }
playback-highlight-circle = Círculo
playback-highlight-square = Cuadrado
playback-hold-draw = { $tip }. Mantén pulsado para elegir un sorteo
playback-hold-length = { $tip }. Mantén pulsado para elegir una duración
playback-hold-speed = { $tip }. Mantén pulsado para elegir una velocidad
playback-ab-clear = Borrar A-B
playback-ab-set-a = Marcar A
playback-ab-set-b = Marcar B
playback-ab-tip-a = A en { $a }. Pulsa otra vez para marcar B
playback-ab-tip-looping = Repitiendo de { $a } a { $b }
playback-ab-tip-off = Marca el inicio de la sección que quieres repetir
playback-hold-order = { $tip }. Mantén pulsado para elegir un orden
playback-loop-off = Repetición desactivada
playback-loop-queue = Repetir la cola
playback-loop-track = Repetir esta pista
playback-pause = Pausa
playback-play-highlight = Resalte de reproducir
    .description = El relleno de acento del botón de reproducir: un círculo, un cuadrado suave, o ninguno
playback-random-draws = Botón aleatorio
    .description = Qué reproduce el botón
playback-random-tip-random = Reproducir una pista al azar
playback-random-tip-similar = Reproducir una pista parecida a esta
playback-seek-back-tip = 10 segundos atrás
playback-seek-forward-tip = 10 segundos adelante
playback-shuffle-off = Aleatorio desactivado
playback-shuffle-random = Aleatorio activado, orden al azar
playback-shuffle-similar = Aleatorio activado, orden parecido
playback-shuffle-albums = Aleatorio activado, orden por álbumes
playback-stop-after-armed = Parar después de esta pista, armado
playback-stop-after-tip = Parar después de esta pista
playback-stop-tip = Detener y descargar la pista
playback-volume-tip-muted = Quitar el silencio, { $percent }%. Clic derecho para el deslizador
playback-volume-tip-unmuted = Silenciar, { $percent }%. Clic derecho para el deslizador
playback-preset-minimal = Mínimo
playback-preset-practice = Práctica
playback-preset-discovery = Descubrir

## Track info panel
track-info-color-output-chip = Colorear la ficha de salida
    .description = Deja que la ficha se ponga de color de aviso cuando la salida cae a compartida o remuestrea. Desactivado la deja siempre en el mismo tono apagado, y la nota al pasar el cursor sigue explicando el estado
track-info-cycle-every = Rotar cada
    .description = Cuánto se queda cada fila antes del fundido
track-info-cycle-rows = Rotar las filas
    .description = Muestra las filas de la organización de una en una en una sola línea, con fundido entre ellas; una fila sola se lee tal cual
track-info-delay = Retardo
    .description = Cuánto descansa la línea en cada extremo antes de volver a moverse
track-info-marquee = Marquesina
    .description = Qué hace una línea demasiado larga para el panel: recorrer y volver, o girar sin fin
track-info-next = Siguiente: { $line }
track-info-opening = Abriendo { $title }
track-info-open-source = Abrir { $source }
track-info-open-library-settings = Abrir ajustes de la biblioteca
track-info-output-fallback = El dispositivo rechazó la salida exclusiva, así que la reproducción va por el mezclador compartido. El dispositivo dijo: { $reason }
track-info-output-exclusive = Exclusivo { $rate } kHz { $format }
track-info-queue-finished = (cola terminada)
expr-problem-stray = carácter inesperado
expr-problem-unknown = nombre desconocido
expr-problem-arity = número de argumentos incorrecto
expr-problem-unclosed = paréntesis sin cerrar
expr-problem-ended = la expresión termina antes de tiempo
expr-problem-trailing = texto sobrante
expr-problem-too-deep = anidado demasiado profundo
expr-problem-too-long = demasiado largo
track-info-output-resample-exclusive = Este archivo es de { $source } kHz y la tarjeta aceptó { $device } kHz, así que cada muestra se convierte de camino a la salida. El dispositivo no quiso funcionar a la frecuencia propia del archivo.
track-info-output-resample-mixer = Este archivo es de { $source } kHz y el mezclador va a { $device } kHz, así que cada muestra se convierte de camino a la salida. El modo exclusivo le daría a la tarjeta la frecuencia propia del archivo.
track-info-output-resample-exclusive-stream = Esta emisión es de { $source } kHz y la tarjeta aceptó { $device } kHz, así que cada muestra se convierte de camino a la salida. El dispositivo no quiso funcionar a la frecuencia propia de la emisión.
track-info-output-resample-mixer-stream = Esta emisión es de { $source } kHz y el mezclador va a { $device } kHz, así que cada muestra se convierte de camino a la salida. El modo exclusivo le daría a la tarjeta la frecuencia propia de la emisión.
track-info-overflow-loop = Girar
track-info-overflow-scroll = Recorrer
track-info-queued-count = { $count } en cola
track-info-artist-scrobbles = Scrobbles del artista: { $count }
track-info-track-scrobbles = Scrobbles de la pista: { $count }
track-info-scrobble-style-text = Texto
track-info-scrobble-style-badge = Insignia
track-info-scrobble-style-labelled = Insignia con etiqueta
track-info-badge-artist = Artista
track-info-badge-track = Pista
track-info-row-size = Tamaño de la fila { $number }
track-info-speed = Velocidad
    .description = A qué velocidad recorre la línea
track-info-text-size = Tamaño del texto
track-info-preset-ticker = Cinta
track-info-preset-stacked = Apilado
track-info-preset-technical = Técnico
track-info-preset-rotating = Rotativo

## Playback failures

player-stream-refused = Pista omitida: { $reason }
player-stream-refused-by = Pista de { $source } omitida: { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } no está en marcha
player-failed-skipped = Pista omitida: { $track }
player-failed-run = { $count ->
    [one] No se pudo abrir { $count } pista
   *[other] No se pudieron abrir { $count } pistas seguidas
}
player-failed-run-last = Detenido en { $track }. { $reason }
player-failed-folder = No se puede acceder a { $folder }
player-failed-folder-stopped = Detenido en { $track } hasta que vuelva la carpeta.
player-failed-retry = Reintentar
player-why-missing = Falta el archivo.
player-why-unreachable = No se puede acceder a su carpeta.
player-why-denied = rox no tiene permiso para leerlo.
player-why-unsupported = rox no puede leer este formato.
player-why-damaged = El archivo está dañado.
player-why-other = { $error }

## Seek panel
seek-ending = Final
    .description = Cuenta atrás el tiempo restante o muestra la duración completa
seek-ending-remaining = Restante
seek-ending-total = Total
seek-playhead = Cursor de reproducción
    .description = Ocupa toda la altura de la barra, cíñete a la línea u ocúltalo
seek-playhead-full = Completo
seek-playhead-line = Línea
seek-playhead-max-height = Altura máxima del cursor
    .description = Limita el cursor completo, centrado en la línea; 0 llena el panel
seek-playhead-off = Oculto
seek-playhead-width = Ancho del cursor
    .description = El ancho del marcador de posición que se mueve
seek-precise = Relojes precisos
    .description = Muestra los milisegundos en los relojes, para sincronizar letras a mano
seek-rounding = Redondeo
    .description = El radio de esquina de la línea, hasta una cápsula a la mitad del grosor
seek-scrobble-marker = Marca de scrobble
    .description = Una línea fina donde la pista cuenta como scrobbleada a Last.fm
seek-bookmarks = Marcadores
    .description = Los marcadores de la pista actual como flechas bajo la línea: clic para saltar, clic derecho para editar
seek-dash-length = Largo del trazo
    .description = El largo de cada trazo de la entrada, con un hueco del mismo tamaño después
seek-lead-in = Entrada del búfer
    .description = Cómo se dibuja la parte del búfer de la emisora que aún no se ha llenado, el tramo a la izquierda de la cinta
seek-lead-in-dashed = Discontinua
seek-lead-in-faint = Tenue
seek-lead-in-hidden = Oculta
seek-lead-in-sweep = Barrido de la entrada
    .description = Un degradado que recorre la parte que aún no se ha llenado, como en una barra de carga
seek-section-live = En vivo
seek-thickness = Grosor
    .description = La altura de la línea de la pista
seek-preset-hairline = Línea fina
seek-preset-stacked = Apilado
seek-preset-pill = Píldora

## Volume panel
volume-hover-slider = Deslizador al pasar el puntero
    .description = Saca el deslizador de la fila y lo abre en vertical bajo el altavoz mientras el puntero está sobre el altavoz o el porcentaje. Volver a mostrar el deslizador en la fila lo desactiva
volume-pieces = Piezas
    .description = Arrastra a lo largo de la barra para reordenar; arrastra entre las filas, o usa la x y el más de una ficha, para ocultar y mostrar. Con el porcentaje oculto lo muestra la ayuda emergente del altavoz o el deslizador al pasar el puntero. Mostrar el deslizador desactiva «Deslizador al pasar el puntero»
volume-readout = Lectura
    .description = Muestra el nivel como porcentaje o como la ganancia en decibelios que aplica
volume-readout-decibels = Decibelios
volume-readout-percent = Porcentaje
volume-stretch = Estirar
    .description = Deja que el deslizador llene el panel en vez de limitar su ancho
volume-tip-mute = Silenciar
volume-tip-mute-level = Silenciar, { $level }
volume-tip-unmute = Quitar el silencio
volume-tip-unmute-level = Quitar el silencio, { $level }
volume-preset-fader = Fader
volume-preset-icon-only = Solo icono
volume-preset-hover = Deslizador emergente

## Shared panel content
content-filter = Filtro
content-no-track = Sin pista
content-total-genres = Géneros
content-total-time = Tiempo total

## Shared panel chrome
panel-columns-description = Qué columnas de pista se ven
panel-headings = Encabezados
panel-jump-to-playing = Ir a lo que suena
panel-menu-display = Presentación
panel-title-artists = Artistas
panel-title-genres = Géneros
panel-title-oscilloscope = Osciloscopio
panel-title-playback = Reproducción
panel-title-seek = Posición
panel-title-shader = Shader
panel-title-spectrogram = Espectrograma
panel-title-spectrum = Espectro
panel-title-theme-toggle = Alternar tema
panel-title-track-info = Info de la pista
panel-title-volume = Volumen
panel-title-vu = Medidor VU
panel-title-waveform = Forma de onda

## Everything else
choice-both = Ambos
choice-dim = Atenuar
choice-hide = Ocultar
composite-add-panel = Añadir panel
composite-host-settings = Ajustes de { $host }
composite-move-left = Mover a la izquierda
composite-move-right = Mover a la derecha
composite-remove = Quitar
composite-replace = Reemplazar
composite-replace-title = ¿Reemplazar "{ $panel }"?
composite-replace-body = { $count ->
    [one] El panel que contiene se quita con él.
   *[other] Los { $count } paneles que contiene se quitan con él.
}
composite-remove-from = Quitar de { $host }
composite-slot-main = Panel principal: { $panel }
composite-nesting-limit = Las organizaciones se anidan como mucho { $limit } niveles
composite-kept = { $panel } está anidado a más de { $limit } organizaciones de profundidad, así que no se muestra. Se conserva tal como se guardó.
group-panel-add-slot = Añadir slot
group-panel-move-down = Mover abajo
group-panel-move-up = Mover arriba
group-panel-remove-slot = Quitar slot
group-panel-split = División
    .description = Cómo reparte el grupo el espacio entre sus paneles
group-panel-side-by-side = Lado a lado
group-panel-stacked = Apilados
group-panel-show-titles = Mostrar títulos
    .description = Muestra el nombre de cada panel renombrado como encabezado encima de él
group-panel-title-action = Qué hace un clic en este encabezado
group-panel-titles-note = Aquí solo aparecen los paneles con nombre propio. Para añadir uno, abre sus ajustes y rellena Nombre en Apariencia.
group-panel-split-side-by-side = Dividir lado a lado
group-panel-split-stacked = Dividir apilado
group-panel-swap-panels = Intercambiar paneles
group-panel-title = Grupo
navigation-active-mark = Marca activa
    .description = Cómo destaca la vista que se muestra: una píldora rellena, una barra en su borde o solo texto en negrita
navigation-add = Añadir vista
navigation-add-command = Añadir comando
navigation-add-divider = Añadir separador
navigation-add-end-slot = Añadir hueco final
navigation-add-heading = Añadir encabezado
navigation-add-pins = Añadir Fijados
navigation-add-playlists = Añadir Listas de reproducción
navigation-back = Atrás
navigation-block-pins = Fijados
navigation-block-playlists = Listas de reproducción
navigation-case = Mayúsculas
    .description = Mostrar los nombres de las entradas tal como están escritos o en mayúsculas
navigation-case-as-written = Como está escrito
navigation-case-upper = Mayúsculas
navigation-col-icon = Icono
navigation-col-name = Nombre
navigation-col-shows = Muestra
navigation-col-shows-tip = El recuento junto a una vista o la lista bajo un encabezado
navigation-col-strip = En la tira
navigation-command = Comando
navigation-count-albums = Álbumes
navigation-count-artists = Artistas
navigation-count-genres = Géneros
navigation-count-none = Ninguno
navigation-count-playlists = Listas de reproducción
navigation-count-tracks = Pistas
navigation-counts = Recuentos
    .description = Mostrar junto a cada vista en el riel el recuento que indica
navigation-divider = Separador
navigation-edge = Borde de la tira
    .description = El borde donde se coloca la tira de vistas. Un lado dibuja un riel, arriba o abajo una fila de pestañas, y Ninguno deja las vistas a los comandos
navigation-edge-none = Ninguno
navigation-end-size = Tamaño del hueco final
    .description = Cuánto ocupa el hueco final a lo largo de la tira; 0 lo ajusta a su panel
navigation-entry-count = Recuento
navigation-entry-hide = Ocultar de la tira
navigation-entry-icon = Cambiar icono
navigation-entry-move-down = Bajar
navigation-entry-move-up = Subir
navigation-entry-remove = Quitar
navigation-entry-rename = Renombrar
navigation-fold = Plegar a iconos
navigation-fold-below = Plegar por debajo de
    .description = Por debajo de este ancho el riel se dibuja con iconos sin cambiar Plegado; 0 nunca lo pliega
navigation-fold-button = Botón de plegar
    .description = Mostrar el botón arriba del riel que lo pliega a iconos
navigation-folded = Plegado
    .description = Dibujar el riel solo con iconos, con cada nombre en una información emergente
navigation-forward = Adelante
navigation-heading = Encabezado
navigation-heading-plus = Un + a su lado crea una lista
navigation-icon-own = Icono de { $plugin }
navigation-kind-command = Comando: { $command }
navigation-mark-bar = Barra
navigation-mark-pill = Píldora
navigation-mark-text = Negrita
navigation-more = Más vistas
navigation-pin = Fijar en la navegación
navigation-pin-album = Álbum
navigation-pin-artist = Artista
navigation-pin-missing = No está en la biblioteca
navigation-pin-missing-playlist = Lista que falta
navigation-pin-playlist = Lista
navigation-pins-empty = Haz clic derecho en un álbum, artista o lista para fijarlo.
navigation-rail-width = Ancho del riel
    .description = Qué tan ancho es el riel cuando no está plegado
navigation-section-views = Vistas
navigation-show-on-strip = Mostrar en la tira
navigation-show-view = Mostrar vista
navigation-slot-end = Hueco final: { $panel }
navigation-step-buttons = Atrás y adelante
    .description = Mostrar los botones que recorren hacia atrás y adelante las vistas mostradas
navigation-title = Navegación
navigation-unfold = Mostrar nombres
navigation-unpin = Dejar de fijar
navigation-views-intro = Cada fila es una entrada de la tira, en su orden. Haz clic derecho en la tira para añadir, mover o quitar entradas.
overlay-dim = Atenuar
    .description = Cuánto se atenúa el panel principal bajo la superposición revelada
overlay-title = Superposición
overlay-toggle = Alternar la superposición
overlay-slot-overlay = Panel de la superposición: { $panel }
shader-confirm-hint-after = alterna el shader desde cualquier sitio.
shader-confirm-hint-before = Un shader puede hacer que las ventanas cuesten de usar. Revierte o cierra esta ventana para volver a como estaba todo.
shader-confirm-keep = Mantener
shader-confirm-question = ¿Mantener este shader de pantalla?
shader-confirm-revert = Revertir
shader-confirm-window-title = rox - Shader de superposición
slide-add = Añadir diapositiva
slide-next = Diapositiva siguiente
slide-previous = Diapositiva anterior
slide-title = Diapositiva
theme-toggle-to-dark = Cambiar al tema oscuro
theme-toggle-to-light = Cambiar al tema claro
transport-favourite-add = Añadir a favoritos
transport-favourite-half-here = Favorito aquí, pero no en el servicio del plugin. Haz clic para añadirlo allí
transport-favourite-half-there = Favorito en el servicio del plugin, pero no aquí. Haz clic para añadirlo aquí
transport-favourite-nothing = No hay nada que marcar como favorito
transport-favourite-remove = Quitar de favoritos
transport-live = EN VIVO
transport-live-opening = Conectando con la emisora
transport-opening-track = Abriendo la pista
transport-waiting-disk = Esperando al disco
transport-live-reconnecting = Se cortó la emisión; reconectando
transport-live-dropped = La emisión se perdió
transport-live-jump = Ir al directo
transport-pieces = Piezas
    .description = Arrastra a lo largo de una fila para reordenar y entre filas para mover; la x y el más de una ficha ocultan y muestran

## Stragglers picked up in the final sweep

duplicates-scanning = Escaneando
duplicates-section = Duplicados
about-copyright = Copyright © 2026
signal-name-placeholder = Nombre de la señal
signal-add = Añadir señal
panel-approve = Aprobar
panel-turn-off = Desactivar
shader-from-file = Desde un archivo...
arrange-add-row = Añadir fila
smart-playlist-name-placeholder = Nombre de la lista
smart-playlist-name-to-save = Ponle nombre a la lista para guardarla
panel-new-playlist = Nueva lista...
panel-edit-tags = Editar etiquetas...
panel-edit-cover = Editar la carátula...
panel-rename-files = Renombrar archivos...
panel-convert = Convertir...
panel-catalog-drag-anchor = Ancla de arrastre
panel-catalog-spacer = Separador

## Duration and worker phrasing

pace-under-a-minute = menos de un minuto
pace-minutes = { $count ->
    [one] alrededor de un minuto
   *[other] unos { $count } minutos
}
pace-hours = { $count ->
    [one] alrededor de una hora
   *[other] unas { $count } horas
}
pace-half-hours = unas { $value } horas
pace-days = { $count ->
    [one] alrededor de un día
   *[other] unos { $count } días
}
pace-workers = { $count ->
    [one] { $count } proceso
   *[other] { $count } procesos
}
tasks-rest-takes = , el resto tarda { $estimate }
tasks-measuring-takes = , medirlas tarda { $estimate }
tasks-working-out-takes = , calcularlas tarda { $estimate }
tasks-time-left = , { $left } para terminar
tasks-failed-suffix = { $count ->
    [one] ({ $count } falló)
   *[other] ({ $count } fallaron)
}
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } sin tempo claro)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names

panel-title-art-view = Vista de carátulas
panel-title-artist-grid = Cuadrícula de artistas
panel-title-genre-grid = Cuadrícula de géneros
panel-title-biography = Biografía
panel-title-cover-art = Carátula
panel-title-drag-anchor = Ancla de arrastre
panel-title-drawer = Cajón
panel-title-eq-widget = Widget de EQ
panel-title-filter = Filtro
panel-title-folder-tree = Árbol de carpetas
panel-title-group = Grupo
panel-title-history = Historial
panel-title-lyrics = Letras
panel-title-menu = Menú
panel-title-metadata = Metadatos
panel-title-output = Salida
panel-title-overlay = Superposición
panel-title-playlists = Listas de reproducción
panel-title-popover = Ventana emergente
panel-title-queue = Cola
panel-title-queue-widget = Widget de cola
panel-title-canvas = Lienzo
panel-title-search = Consulta
panel-title-slide = Diapositiva
panel-title-spacer = Separador
panel-title-stats-widget = Widget de estadísticas
panel-title-vu-meter = Medidor VU
panel-title-window-controls = Controles de ventana

## Relative time and the output headline

ago-just-now = ahora mismo
ago-minutes = hace { $count } min
ago-hours = hace { $count } h
ago-days = hace { $count } d
ago-weeks = hace { $count } sem
ago-years = hace { $count } a

span-seconds = { $count ->
    [one] { $count } segundo
   *[other] { $count } segundos
}
span-minutes = { $count ->
    [one] { $count } minuto
   *[other] { $count } minutos
}
span-hours = { $count ->
    [one] { $count } hora
   *[other] { $count } horas
}
span-days = { $count ->
    [one] { $count } día
   *[other] { $count } días
}
span-weeks = { $count ->
    [one] { $count } semana
   *[other] { $count } semanas
}
span-months = { $count ->
    [one] { $count } mes
   *[other] { $count } meses
}
span-years = { $count ->
    [one] { $count } año
   *[other] { $count } años
}
span-pair = { $first }, { $second }
unit-percent = { $value } %
unit-hz = Hz
unit-khz = kHz

settings-audio-output-headline = { $mode }{ $note } en { $device }, { $rate } Hz, { $channels } can., { $format }
settings-audio-output-experimental =  (experimental)

## ML model catalog

settings-mlmodels-description = { $summary }. { $dim } valores por pista. { $licence }
settings-mlmodels-on-disk = , { $size } en disco
settings-mlmodels-to-download = , { $size } por descargar
model-summary-dsp-timbre-1 = Integrado, sin descarga. Un resumen de la energía por bandas logarítmicas, la forma espectral y la tasa de ataques de cada pista. Tosco al lado de una red entrenada, pero no necesita nada y funciona en todas partes
model-summary-panns-cnn10 = Una red convolucional entrenada con AudioSet para reconocer qué es un sonido. Su descripción de una pista en 512 valores es mucho más rica que el boceto integrado, a costa de una descarga de 24 MB y un análisis más lento
dictionary-summary-lindera-ipadic = El diccionario japonés que hay detrás de las lecturas de los kanji. Sin él, el kana y el hangul se siguen romanizando y el chino se sigue leyendo como pinyin, pero un título en kanji se omite

## Shipped workspaces

workspace-shipped-default = (Predeterminado)
workspace-shipped-default-blurb = Cómo se ve rox recién instalado: superficies translúcidas sobre el escritorio, sin marco de ventana, sin tinte de carátula. El punto de partida del que se aparta cualquier otro aspecto de aquí.
workspace-shipped-catrox-blurb = La skin de foobar2000 con la que empezó todo, reconstruida: una representación circular de la carátula como CD, los campos de metadatos por la izquierda, y pistas agrupadas por álbum con puntos de valoración.
workspace-shipped-critters-blurb = Toda la aplicación como una impresión de 1 bit: un dithering ordenado sobre cada superficie, tonos que se aplastan con los subgraves, y un muro de ruido que se retuerce con la canción. Inspirado en Critters for Sale.
workspace-shipped-diffuse-blurb = Solo el álbum en reproducción: la carátula y la tarjeta de reproducción como un único grupo que llena la ventana, superficies transparentes sobre el fondo, sin juntas. La biblioteca, la cola y las letras esperan en un cajón del borde derecho y salen deslizándose sobre la música cuando el cursor toca el tirador. Monocromo, así que el color lo ponen las carátulas.
workspace-shipped-evergreen-blurb = Una barra de vistas a la izquierda, la pista en reproducción abajo y una columna a la derecha para la carátula, la letra o la cola. Verde profundo, y cada carátula tiñe las superficies y el acento de su color.
workspace-shipped-foobar-blurb = La disposición con la que discute todo este proyecto. Paneles opacos, columnas de filtro por artista y álbum, una tabla de pistas densa, y la barra de menús justo donde estuvo siempre.
workspace-shipped-llama-winamp-blurb = Winamp tal como era: un reproductor biselado con una franja de ecualizador y una lista de reproducción acopladas debajo, en una piel de píxeles dibujada a mano. PL guarda la lista, una ventana ancha la acopla al lado, y la disposición mini es una sola fila.
workspace-shipped-metro-blurb = Paneles planos y filas holgadas en Segoe UI, con el tinte de carátula activado para que toda la paleta siga a la carátula que esté sonando.
workspace-shipped-phosphor-blurb = Todo en monoespaciada. Consolas, verde sobre negro, sin carátula en la búsqueda: un terminal que resulta que reproduce música.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Presets
milkdrop-built-in = rox - integrados
milkdrop-tuning = Ajustes
milkdrop-roots = Carpetas de presets
milkdrop-roots-col-folder = Carpeta
milkdrop-add-root = Añadir carpeta
milkdrop-remove-root-tip = La saca de esta lista y deja sus archivos en el disco.
milkdrop-roots-note = Todos los paneles Milkdrop y el fondo leen los presets de estas carpetas.
milkdrop-root-builtin = Carpeta propia de rox
milkdrop-root-missing = Carpeta no encontrada
milkdrop-open-root = Abrir
milkdrop-manage-folders = Gestionar carpetas...
milkdrop-filter-presets = Filtrar presets
milkdrop-preset-count = { $count } de { $total } presets
milkdrop-locked = Fijar preset
    .description = Quedarse en este: sin cambio por tiempo ni corte con un beat
milkdrop-duration = Duración del preset
    .description = Cuánto aguanta un preset antes de que llegue el siguiente
milkdrop-beat-sensitivity = Sensibilidad al beat
    .description = Con qué facilidad projectM cuenta algo como beat. Una mezcla suave necesita más que una fuerte
milkdrop-hard-cuts = Cortes duros
    .description = Dejar que un beat lo bastante fuerte corte directo al siguiente preset
milkdrop-fps = Fotogramas máximos
    .description = Lo que busca el hilo de render. 30 reduce a la mitad lo que cuesta leer cada fotograma
milkdrop-scale = Escala de render
    .description = Renderizar por debajo del tamaño del panel y escalar. Cuesta nitidez y ahorra la misma fracción de la lectura
milkdrop-tint = Color del álbum
    .description = Gira los tonos del visual hacia la portada de la pista que suena. Cero deja los colores del preset tal cual
milkdrop-fade-duration = Duración del fundido
milkdrop-idle = En reposo
    .description = Qué hace el visual mientras la reproducción está en pausa o detenida. Mantener deja un fotograma fijo en pantalla, incluso antes de la primera reproducción. Fundir lo lleva al fondo del panel y lo trae de vuelta al reproducir
milkdrop-idle-hold = Mantener
milkdrop-idle-fade = Fundir
milkdrop-run-focused = Seguir con el foco
    .description = El visual sigue en movimiento mientras el panel tenga el foco, haya reproducción o no. Desactivado, un fotograma retenido sigue quieto aunque el panel tenga el foco
milkdrop-show-name = Mostrar el nombre del preset
    .description = Mostrar el nombre del preset en la esquina unos segundos cuando cambia
milkdrop-next = Preset siguiente
milkdrop-previous = Preset anterior
milkdrop-random = Preset al azar
milkdrop-open-folder = Abrir la carpeta de presets
milkdrop-rescan = Volver a analizar
milkdrop-rotation = Rotación
    .description = Qué presets recorren Siguiente, Anterior y el cambio por tiempo
milkdrop-rotation-all = Todos los presets
milkdrop-empty = No se encontraron presets.
    .description = Pon un paquete en la carpeta de abajo y pulsa Volver a analizar. Estos son los tres que valen la pena, todos en projectM-visualizer en GitHub.
milkdrop-packs-hint = Deja aquí los packs de presets. Los tres que valen la pena son presets-cream-of-the-crop, presets-milkdrop-original y presets-milkdrop-texture-pack, todos en GitHub bajo projectM-visualizer.
milkdrop-get-more = Conseguir más presets
milkdrop-get-more-unpack = Descomprime uno en la carpeta de presets
milkdrop-get-more-where = Packs en GitHub
milkdrop-packs-title = Presets para la carpeta propia de rox
milkdrop-no-gl = Milkdrop no pudo arrancar.
milkdrop-still-starting = Milkdrop sigue arrancando.
milkdrop-still-starting-detail = Esperando un contexto OpenGL del controlador gráfico.
milkdrop-no-frames = Milkdrop está en marcha, pero no ha llegado ningún fotograma.
milkdrop-no-frames-detail = Renderizando en { $renderer }, { $version }. La consola tiene los detalles.
milkdrop-favorite = Preset favorito
milkdrop-favorite-short = Favorito
milkdrop-favorited = En favoritos
milkdrop-favorites-only = Solo favoritos
milkdrop-rotation-favorites = Favoritos ({ $count })
milkdrop-no-favorites = Aún no hay nada marcado, así que esto mezcla toda la biblioteca. Marca un preset desde la lista, el menú del panel o la fila Sonando ahora.
milkdrop-reveal = Mostrar preset en la carpeta
milkdrop-reveal-short = Mostrar
milkdrop-current = Sonando ahora
milkdrop-no-preset = Nada cargado todavía
milkdrop-color = Colores
    .description = Preset conserva los colores del archivo. Paleta los vuelve a pintar con el acento y el resalte del tema, y con los colores de la carátula si hay tematización por canción. Carátula los vuelve a pintar con los colores de la carátula en reproducción, con o sin tematización por canción. Ambos omiten el color del álbum
milkdrop-color-preset = Preset
milkdrop-color-palette = Paleta
milkdrop-color-cover = Carátula
milkdrop-ground = Fondo
    .description = Tema pone el visual sobre el fondo del tema y lo imprime como tinta en el tema claro. Oscuro conserva el fondo oscuro del preset, sea cual sea el tema
milkdrop-ground-theme = Tema
milkdrop-ground-dark = Oscuro
milkdrop-name-always = Mantener el nombre en pantalla
    .description = Mantener el nombre en pantalla todo el tiempo en vez de unos segundos
milkdrop-flip-horizontal = Voltear horizontalmente
    .description = Refleja el visual de izquierda a derecha
milkdrop-flip-vertical = Voltear verticalmente
    .description = Refleja el visual de arriba abajo
milkdrop-choose = Elegir preset
milkdrop-picker-title = Elegir preset
milkdrop-picker-backdrop = Fondo
milkdrop-picker-host = Eligiendo para { $host }
milkdrop-view-tree = Árbol
milkdrop-view-grid = Cuadrícula
milkdrop-nested = Anidado
milkdrop-locate-current = Ir al activo
milkdrop-load-preset = Cargar preset
milkdrop-unfavorite = Quitar de favoritos
milkdrop-reveal-folder = Mostrar carpeta
milkdrop-show-controls = Mostrar controles
    .description = Anterior, Siguiente, Aleatorio y la estrella de favorito sobre la visualización mientras el puntero está en el panel
milkdrop-show-frame-rate = Mostrar fotogramas por segundo
    .description = Fotogramas por segundo en la esquina del panel, junto al ritmo que busca y al que alcanza el hilo de render
milkdrop-frame-rate-detail = renderizados { $made } de { $target } fps
milkdrop-preset-ambient = Ambiente
milkdrop-preset-party = Fiesta
milkdrop-preset-browse = Explorar
milkdrop-preset-low-power = Bajo consumo
milkdrop-skipped = { $count ->
    [one] { $count } archivo de tus carpetas de presets no es un preset que rox pueda reproducir: { $kinds }
   *[other] { $count } archivos de tus carpetas de presets no son presets que rox pueda reproducir: { $kinds }
}
milkdrop-skipped-archive = Descomprime un archivo comprimido en la carpeta para listar los presets que contiene.
milkdrop-empty-picker = rox reproduce presets de Milkdrop, que son archivos .milk. Ponlos en la carpeta de presets, sueltos o en carpetas propias, o añade una carpeta donde ya los tengas. Aparecen en la lista cuando vuelves a esta ventana.
milkdrop-scanning = Buscando presets
milkdrop-preset-failed = { $name } no se cargó
milkdrop-preset-missing = El archivo ya no está en su carpeta.
milkdrop-empty-panel = Aún no hay presets. Haz clic para añadir alguno.
milkdrop-note-warp = Su shader de warp no compiló, así que funciona sin él.
milkdrop-note-composite = Su shader de composición no compiló, así que funciona con uno básico.
milkdrop-note-texture = { $count ->
    [one] Usa una textura llamada { $names } que no está en tu carpeta de texturas.
   *[other] Usa texturas llamadas { $names } que no están en tu carpeta de texturas.
}
milkdrop-note-texture-where = rox busca en { $folder } y en cualquier carpeta llamada textures dentro de tus carpetas de presets un archivo .jpg, .png, .bmp, .tga o .dds con ese nombre.
milkdrop-open-textures = Abrir la carpeta de texturas

## Source tree

panel-catalog-source-tree = Árbol de fuentes
panel-title-source-tree = Árbol de fuentes
source-tree-source = Fuente
    .description = La fuente de plugin que lista el árbol. Al elegir un nodo, su página se muestra en un panel de Fuentes externas de la misma fuente.
source-tree-node-failed = No se pudo abrir
source-tree-reload = Recargar
source-tree-title = Árbol de { $source }
source-tree-cut = El árbol se detiene en { $count } nodos, así que el resto no aparece

## Source browser

panel-catalog-source-browser = Fuentes externas
panel-title-source-browser = Fuentes externas
source-browser-title = Fuentes externas
source-browser-search = Buscar
source-browser-home = Inicio
source-browser-show-home = Mostrar la página de inicio
    .description = Muestra la página de inicio de la fuente bajo sus colecciones y otros lugares, sin un clic más. Desactivado, queda como una entrada más de la lista.
source-browser-show-notice = Mostrar el aviso de la fuente
    .description = La línea que un plugin pone sobre sus páginas para decir algo de ellas. Desactivado la oculta. Un aviso que pide un ajuste, o que está solo en una página vacía, se muestra igualmente.
source-browser-hide-notice = Ocultar
source-browser-results = Resultados para { $query }
source-browser-empty = No hay nada aquí
source-browser-pick = Elige una fuente
source-browser-no-sources = No hay ninguna fuente de plugin en marcha.
source-browser-failed = { $source } no respondió
source-browser-plugins-off = Los plugins están desactivados
source-browser-switched-off = { $source } está desactivado
source-browser-changed = { $source } cambió en el disco. Vuelve a activarlo para aprobar el cambio
source-browser-missing = { $source } ya no está en la carpeta de plugins
source-browser-cant-load = { $source } no se puede cargar. La página Plugins dice por qué
source-browser-stopped = { $source } se detuvo tras fallar varias veces. Desactívalo y vuelve a activarlo
source-browser-open-plugins = Abrir Plugins
source-browser-open-link = Abrir enlace
source-browser-jump-to-playing = Ir a lo que suena
source-browser-go-to = Ir a
source-browser-go-to-album = Álbum
source-browser-go-to-artist = Artista
source-browser-similar-failed = No se pudo reproducir nada parecido a { $title }
source-browser-now-playing = Sonando ahora
source-browser-up-next = A continuación
source-browser-sorted-first = Se ordenaron las primeras { $count } filas
source-browser-node-empty = No contiene pistas
source-browser-pick-failed = No se pudieron preparar estas pistas para reproducir
source-browser-add-to-library = Añadir a la biblioteca
source-browser-remove-from-library = Quitar de la biblioteca
panel-stop-keeping = Dejar de conservar { $title }
panel-stop-keeping-failed = No se pudo dejar de conservar { $title }
source-browser-save-failed = No se pudieron añadir estas pistas a la biblioteca
source-browser-unsave-failed = No se pudieron quitar estas pistas de la biblioteca
source-browser-sync-failed = No se pudo sincronizar { $title }
source-browser-sync = Conservar en la biblioteca. Sus pistas se añaden a tu biblioteca y siguen sus cambios
source-browser-synced = Conservado en la biblioteca. Haz clic para dejar de conservarlo
source-browser-library = Biblioteca
source-browser-library-kept = Colecciones guardadas
source-browser-library-added = Añadidas una a una
source-browser-library-empty = Todavía no hay nada de { $source } en la biblioteca. Guarda una colección o añade pistas para verlas aquí
source-browser-track-save = Añadir a la biblioteca
source-browser-track-saved = En la biblioteca. Haz clic para quitarla
source-browser-track-kept = En la biblioteca como parte de una colección guardada
source-browser-members = { $count ->
    [one] { $count } pista
   *[other] { $count } pistas
}
source-browser-play = Reproducir
source-browser-play-count = Reproducir { $count } pistas
lastfm-import-blocked-running = Ya hay una importación en curso
lastfm-import-blocked-no-key = Esta compilación no tiene clave de API con la que preguntar
lastfm-no-key = Last.fm necesita una clave de API y esta compilación no tiene ninguna. Añade la tuya en Ajustes, en Integraciones.
lastfm-import-blocked-no-account = Conecta primero una cuenta de Last.fm

## Canvas

canvas-panel-title = Lienzo
canvas-tree-grid = Cuadrícula, { $name }
canvas-image-missing = Falta la imagen: { $asset }
canvas-inspector-title = Lienzo
canvas-inspector-toggle = Mostrar u ocultar el inspector
canvas-inspector-items = Elementos
canvas-menu-section-items = Elementos del lienzo
canvas-menu-image = Imagen
canvas-menu-text = Texto
canvas-menu-shader = Shader
canvas-menu-target = Destino de render
canvas-menu-empty-grid = Cuadrícula vacía
canvas-menu-group = Grupo
canvas-menu-objects = Objetos
canvas-menu-add = Añadir
canvas-menu-show-inspector = Mostrar inspector
canvas-menu-select-all = Seleccionar todo
canvas-menu-items-selected = { $count ->
    [one] { $count } elemento
   *[other] { $count } elementos
}
canvas-menu-panel = Panel { $panel }
canvas-menu-change-panel = Cambiar panel
canvas-menu-choose-panel = Elegir panel
canvas-menu-add-tab = Añadir pestaña
canvas-menu-change-image = Cambiar imagen
canvas-menu-edit-text = Editar texto
canvas-menu-renderer = Renderizador
canvas-menu-rename = Renombrar
canvas-menu-hide = Ocultar
canvas-menu-show = Mostrar
canvas-menu-lock = Bloquear
canvas-menu-unlock = Desbloquear
canvas-menu-arrange = Organizar
canvas-menu-export-object = Exportar objeto...
canvas-menu-canvas-panel = Panel del lienzo
canvas-menu-edit-canvas = Editar lienzo
canvas-new-grid = Cuadrícula
canvas-new-group = Grupo
canvas-new-shader = Shader
canvas-new-text = Texto
canvas-inspector-add = Añadir al lienzo
canvas-inspector-panel = Panel del lienzo
canvas-grid-panels = Paneles
canvas-grid-panels-menu = Menú del panel
canvas-grid-empty = Aún sin panel
canvas-add-file = Añadir archivo...
canvas-add-image-failed = No se pudo añadir la imagen
canvas-add-image-not-image = Ese archivo no es una imagen que rox pueda mostrar.
canvas-stage = Escenario
canvas-stage-size = Tamaño
canvas-stage-fit = Ajuste
canvas-fit-anchor = Anclado
canvas-fit-contain = Contener
canvas-fit-cover = Cubrir
canvas-camera = Cámara
canvas-camera-fov = Campo de visión
canvas-camera-parallax = Paralaje
canvas-signals = Señales
canvas-idle = Cuando para la música
    .description = En pausa, detenida o al final de la cola. Reposo devuelve cada elemento a sus propios ajustes. Mantener deja cada uno donde lo dejó la música.
canvas-idle-rest = Reposo
canvas-idle-hold = Mantener
canvas-item-anchor = Ancla
    .description = El punto del elemento que se queda fijo cuando el escenario cambia de tamaño. Arrastra su marca o un tirador con Ctrl para mover el ancla. El elemento se queda donde está.
canvas-item-width = Ancho
canvas-item-height = Alto
canvas-length-units = Unidades
canvas-length-percent = Porcentaje
canvas-item-rotation-x = Rotación X
canvas-item-rotation-y = Rotación Y
canvas-item-rotation-z = Rotación Z
canvas-item-scale = Escala
canvas-item-pivot = Pivote
    .description = El punto sobre el que el elemento gira y se escala. Arrastra su anillo para moverlo. El elemento se queda donde está. Con Mayús se ajusta a una esquina, un borde o el centro.
canvas-item-pivot-x = Pivote X
canvas-item-pivot-y = Pivote Y
canvas-item-pivot-centre = Centro
canvas-item-opacity = Opacidad
canvas-item-flat-note = Los paneles en vivo no se pueden girar ni escalar, porque rox los dibuja como interfaz normal. Su tamaño se cambia en Tamaño.
canvas-bring-forward = Traer adelante
canvas-send-back = Enviar atrás
canvas-order = Orden
canvas-bring-to-front = Traer al frente
canvas-send-to-back = Enviar al fondo
canvas-align-to-stage = Alinear con el escenario
canvas-align-to-group = Alinear con el grupo
canvas-align-left = Alinear a la izquierda
canvas-align-center-x = Centrar en horizontal
canvas-align-right = Alinear a la derecha
canvas-align-top = Alinear arriba
canvas-align-center-y = Centrar en vertical
canvas-align-bottom = Alinear abajo
canvas-align-fill = Cubrir
canvas-align-fit = Contener
canvas-align-turned = Un elemento girado se alinea por su caja antes del giro.
canvas-group = Agrupar
canvas-ungroup = Desagrupar
canvas-delete = Eliminar
canvas-image-asset = Imagen
canvas-image-fit = Ajuste
canvas-image-fit-contain = Contener
canvas-image-fit-cover = Cubrir
canvas-image-fit-stretch = Estirar
canvas-image-pixelated = Pixelado
    .description = Conserva los bordes nítidos de los píxeles cuando la imagen se dibuja a otro tamaño, para pixel art. Desactivado, se suaviza.
canvas-image-slice = Nueve partes
    .description = Márgenes en los píxeles de la propia imagen. Las esquinas conservan su tamaño, los bordes se estiran a lo largo de su lado y el centro en ambos sentidos. Una imagen dividida llena su caja.
canvas-image-slice-left = Izquierda
canvas-image-slice-top = Arriba
canvas-image-slice-right = Derecha
canvas-image-slice-bottom = Abajo
canvas-length-limits = Límites
    .description = En unidades, lo mínimo y lo máximo que puede medir este lado. Vacío es sin límite.
canvas-length-min = Mínimo
canvas-length-max = Máximo
canvas-length-no-limit = Ninguno
canvas-key-undo = Deshacer
    .description = Deshace el último cambio en el lienzo, la cola o las listas de reproducción que tienen el foco
canvas-key-redo = Rehacer
    .description = Vuelve a aplicar el cambio que acabas de deshacer
canvas-key-delete = Eliminar elemento de lienzo
    .description = Quita el elemento seleccionado con todo lo que contiene
canvas-key-group = Agrupar elemento de lienzo
    .description = Envuelve el elemento seleccionado en un grupo nuevo
canvas-key-ungroup = Desagrupar elementos de lienzo
    .description = Saca los elementos de un grupo y quita el grupo
canvas-key-nudge-left = Mover elemento a la izquierda
    .description = Mueve el elemento seleccionado una unidad a la izquierda
canvas-key-nudge-right = Mover elemento a la derecha
    .description = Mueve el elemento seleccionado una unidad a la derecha
canvas-key-nudge-up = Mover elemento arriba
    .description = Mueve el elemento seleccionado una unidad hacia arriba
canvas-key-nudge-down = Mover elemento abajo
    .description = Mueve el elemento seleccionado una unidad hacia abajo
canvas-key-nudge-left-far = Mover elemento lejos a la izquierda
    .description = Mueve el elemento seleccionado diez unidades a la izquierda
canvas-key-nudge-right-far = Mover elemento lejos a la derecha
    .description = Mueve el elemento seleccionado diez unidades a la derecha
canvas-key-nudge-up-far = Mover elemento lejos arriba
    .description = Mueve el elemento seleccionado diez unidades hacia arriba
canvas-key-nudge-down-far = Mover elemento lejos abajo
    .description = Mueve el elemento seleccionado diez unidades hacia abajo
canvas-key-step-out = Salir de la selección
    .description = Selecciona el grupo que contiene el elemento y luego nada. Durante un arrastre, lo cancela y devuelve el elemento a su sitio
canvas-shader-off = Shader apagado
canvas-shader-empty = Ningún shader elegido
canvas-shader-flat-note = Este shader lee la pantalla, una imagen o su fotograma anterior, o usa más de una pasada, así que queda plano.
canvas-item-position-x = Posición X
canvas-item-position-y = Posición Y
canvas-item-position-z = Posición Z
canvas-item-sway = Vaivén
    .units = Cuánto lo desplaza una señal completa, en unidades.
    .degrees = Cuánto lo gira una señal completa, en grados.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Dónde queda en silencio, como fracción del vaivén del elemento en este eje, contado desde el valor del propio deslizador
canvas-route-sway-loud = Hasta dónde llega a plena señal; 100% es el vaivén entero, por debajo de Suave oscila hacia el otro lado
canvas-route-stacked = Aquí cuenta cada ruta. Los desplazamientos se suman y las proporciones de un ajuste se multiplican.
canvas-place-aspect = Mantener forma
    .description = Mantiene la caja en esta proporción de ancho entre alto, con el tamaño según el ancho y el alto de arriba y colocada según el ancla
canvas-place-sizing = Tamaño de la forma
    .description = Contener deja toda la caja dentro del ancho y el alto de arriba. Cubrir los llena por completo, y se recorta lo que sobresale del grupo o del escenario que la contiene.
canvas-place-sizing-fit = Contener
canvas-place-sizing-fill = Cubrir
canvas-place-aspect-picture = Desde la imagen
canvas-place-link = Vincular ancho y alto
    .description = Al escribir un lado, el otro cambia para mantener la forma de la caja, y arrastrar un tirador también la mantiene. Mayús lo invierte durante un arrastre. Alt cambia el tamaño desde el centro.
canvas-section-arrange = Organizar
canvas-section-position = Posición
canvas-section-size = Tamaño
canvas-section-rotation = Rotación
canvas-section-look = Aspecto
canvas-section-visibility = Visibilidad
canvas-section-pointer = Puntero
canvas-section-state = Estado
canvas-length-both = Ambos
canvas-stack = Apilar elementos
    .description = Coloca los elementos del grupo uno tras otro, cada uno con su propio tamaño. Su X y su Y los desplazan después desde ahí.
canvas-stack-axis = Dirección
canvas-stack-axis-y = Hacia abajo
canvas-stack-axis-x = A lo ancho
canvas-stack-gap = Separación
canvas-stack-justify = Posición
    .description = Dónde se sitúa la fila de elementos a lo largo de la dirección
canvas-stack-align = Alineación
    .description = Dónde se sitúa cada elemento de través a la dirección
canvas-stack-start = Inicio
canvas-stack-center = Centro
canvas-stack-end = Final
canvas-stack-overflow = Los elementos sobrepasan el grupo en { $units } unidades. Nada se encoge para caber.
canvas-stack-offset-note = En una pila, X e Y desplazan este elemento desde donde lo pone la pila. El ancla no lo coloca.
canvas-stack-align-off = { $tool } está desactivado: la pila del grupo coloca este elemento en ese eje
canvas-stack-padding = Relleno
    .description = Unidades que los elementos guardan desde los bordes del grupo: izquierda, arriba, derecha, abajo
canvas-stack-between = Repartidos
canvas-stack-reverse = Desde el final
    .description = Coloca los elementos desde el otro extremo, con el primero allí
canvas-stack-grow = Crecer
    .description = La parte de este elemento en el espacio que le queda a la pila a lo largo de su dirección, 0 para ninguna. Crece desde su propio tamaño, y sus límites y su forma se mantienen.
canvas-stack-margin = Margen
    .description = Unidades antes y después de este elemento a lo largo de la pila, sumadas a la separación
canvas-stack-align-self = Alineación
    .description = Dónde se sitúa este elemento de través a la pila
canvas-stack-align-self-stack = Como la pila
canvas-stack-grow-held = Crecer fija este lado: la pila le da al elemento su parte del espacio que queda
canvas-stack-hug = Ajustar a los elementos
    .description = Los lados que toman su tamaño de los elementos: a lo largo de la dirección, la fila de elementos con sus separaciones y márgenes, y a lo ancho, el elemento más ancho. A cada uno se le suma el relleno.
canvas-stack-hug-none = No
canvas-stack-hug-along = A lo largo
canvas-stack-hug-across = A lo ancho
canvas-stack-hug-held = Se ajusta a los elementos: el tamaño del grupo en este lado sigue lo que contiene
canvas-stack-hug-fraction = El grupo se ajusta a sus elementos en este lado, así que una fracción de él cuenta como cero aquí
canvas-item-on-click = Al hacer clic
    .description = Se ejecuta al hacer clic en el elemento fuera del modo de diseño.
canvas-item-on-click-none = Nada
canvas-text = Texto
canvas-text-font = Fuente
canvas-text-size = Tamaño
canvas-text-color = Color
canvas-objects-empty = No hay objetos instalados
canvas-export-object = Exportar objeto
canvas-object-export-title = Exportar "{ $name }" como objeto
canvas-object-export-hint = La ficha se guarda en el archivo, así que la ve cualquiera con quien compartas el objeto
canvas-object-name = Nombre
canvas-object-name-placeholder = Cómo se llama
canvas-object-description-placeholder = Qué es
canvas-object-exported = { $name } exportado
canvas-object-export-failed = No se pudo exportar { $name }
canvas-object-place-body = Entra en el centro del escenario. Deshacer lo vuelve a quitar.
canvas-object-remove-body = Esto elimina el objeto instalado y deja como está cada lienzo donde se colocó.
canvas-object-heavy = Ocupa { $size } MB al desempaquetarse, más que la mayoría de los objetos
canvas-object-shaders-body = Aprobarlos los deja ejecutarse en este equipo. Sin aprobación, cada shader queda apagado y pide aprobación donde está.
canvas-object-place = Colocar
canvas-object-approve-place = Aprobar y colocar
canvas-object-place-failed = No se pudo colocar { $name }
canvas-object-add-failed = No se pudo añadir { $file }
canvas-object-needs-canvas = { $name } añadido. Los objetos van en un lienzo, y esta disposición aún no tiene ninguno.
canvas-weight-empty = Aún no hay nada en este lienzo. Añade un elemento con el + de arriba.
canvas-weight-items = { $count ->
    [one] Dibuja { $count } elemento
   *[other] Dibuja { $count } elementos
}
canvas-weight-tally = { $items }: { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = { $count ->
    [one] { $count } cuadrícula de paneles
   *[other] { $count } cuadrículas de paneles
}
canvas-weight-grids-moving = { $count ->
    [one] { $count } cuadrícula de paneles, en movimiento
   *[other] { $count } cuadrículas de paneles, { $moving } en movimiento
}
canvas-weight-shaders = { $count ->
    [one] { $count } elemento shader
   *[other] { $count } elementos shader
}
canvas-weight-surfaces = { $count ->
    [one] { $count } shader de panel
   *[other] { $count } shaders de panel
}
canvas-weight-depth = { $count ->
    [one] anidado { $count } nivel
   *[other] anidado { $count } niveles
}
canvas-weight-many-grids = Elementos de cuadrícula: { $count }, más de los que se dibujan con fluidez
canvas-weight-many-shaders = Shaders de paneles y de la ventana: { $count }, más de los que se dibujan con fluidez
canvas-case-show = Mostrar
canvas-case-same-image = La misma imagen
canvas-case-same-color = El mismo color
canvas-case-preview = Ver este caso en el lienzo
canvas-target-renderer = Renderizador
canvas-target-renderer-none = Ninguno elegido
canvas-target-not-installed = { $id }, no instalado
canvas-target-renderer-off = { $label }, desactivado
canvas-target-renderer-broken = { $label }, no puede ejecutarse
canvas-target-resolution = Resolución
canvas-target-pixels-wide = Ancho en píxeles
canvas-target-pixels-high = Alto en píxeles
canvas-target-size = Tamaño
    .description = Si sigue al elemento, dibuja al tamaño del elemento en pantalla por la escala de renderizado, y un renderizador que puede cambiar de tamaño lo sigue sin reiniciarse. Fijo dibuja con los píxeles de abajo
canvas-target-size-follow = Seguir al elemento
canvas-target-scale = Escala de renderizado
    .description = Sus píxeles como proporción de su tamaño en pantalla. Más alta es más nítida y cuesta más
canvas-target-fit = Ajuste
    .description = Cuando la forma de la imagen no es la del recuadro: Contener la muestra entera con bandas, Cubrir llena el recuadro y recorta, Estirar lo llena y deforma
canvas-target-settings = Ajustes del renderizador
    .description = Lo que este renderizador permite ajustar, con sus propias palabras
canvas-target-rests = Pausar con la música
    .description = Mientras la música está en pausa o detenida, se queda el último fotograma y no se ejecuta nada hasta que vuelva a sonar
canvas-target-panel-frame-rate = Mostrar fotogramas por segundo
    .description = Fotogramas por segundo en la esquina del panel, junto al ritmo al que envía el renderizador y los fotogramas que rox descartó por rotos o rechazados
canvas-target-frame-rate-detail = enviados { $sent } fps, { $torn } rotos, { $refused } rechazados
canvas-target-prompt = Explicar cuando esté vacío
    .description = Fuera del modo de diseño, sin imagen, dice por qué en su recuadro y ofrece la solución, como elegir un renderizador. Desactivado lo deja en blanco
canvas-target-status = Estado
canvas-target-starting = Arrancando
canvas-target-retrying = No pudo arrancar, se vuelve a intentar: { $error }
canvas-target-running = En marcha
canvas-target-paused = En pausa mientras está oculto o fuera del escenario
canvas-target-resting = En pausa mientras la música está en pausa o detenida
canvas-target-stopped = Detenido
canvas-target-refused-missing = Detenido: no hay ningún renderizador instalado con este id
canvas-target-refused-broken = Detenido: el renderizador no carga. La página Renderizadores dice por qué
canvas-target-refused-not-renderer = Detenido: el paquete con este id no es un renderizador
canvas-target-refused-not-approved = Detenido: es nuevo o cambió en el disco, y hay que volver a activarlo
canvas-target-refused-never = Detenido: nunca se ha activado
canvas-target-refused-tier = Detenido: este sistema ahora lo aísla de otra forma que cuando se activó, y hay que volver a activarlo
canvas-target-refused-off = Detenido: está desactivado
canvas-target-refused-stopped = Detenido tras cerrarse cinco veces en diez minutos
canvas-target-refused-size = Detenido: un renderizador dibuja desde { $min_width } por { $min_height } hasta { $max_width } por { $max_height } píxeles
canvas-target-refused-start = Detenido: no pudo arrancar. { $error }
canvas-target-share-choice = { $name } (desde { $system })
canvas-target-share-absent = { $name }, no está enviando ahora
canvas-target-share-asks = «{ $name }» llega de otro programa por { $system }. Mostrarlo abre la imagen de ese programa dentro de rox
canvas-target-share-agree = Mostrar
canvas-target-share-waiting = Esperando a «{ $name }»: ningún programa lo envía ahora
canvas-target-share-own = rox envía «{ $name }» por sí mismo, así que aquí no se muestra
canvas-target-share-other-card = Detenido: «{ $name }» se dibuja en otra tarjeta gráfica, y rox solo lo abre en la tarjeta en la que dibuja rox
canvas-target-share-too-large = Detenido: «{ $name }» mide { $width } por { $height } píxeles, más que el límite de { $max } por lado
canvas-target-share-device-lost = Detenido: el dispositivo gráfico que lee «{ $name }» dejó de responder
canvas-target-share-failed = Detenido: no se puede leer «{ $name }». { $error }
canvas-target-start-again = Volver a arrancar
canvas-target-switch-on = Activar...
canvas-target-open-settings = Abrir ajustes de renderizadores
canvas-target-signals = Señales
canvas-target-signals-missing = Aún no están en el conjunto: { $signals }
canvas-target-signals-add = Añadir señales
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = ¿Añadir las señales que sigue { $name }?
canvas-target-signals-body = El conjunto aún no las tiene. Una vez añadidas, la ventana Señales puede cambiarlas o borrarlas.
canvas-target-signals-not-now = Ahora no
canvas-target-signals-confirm = Añadir
canvas-target-panel-empty = Ningún renderizador elegido
canvas-target-panel-pick = Elegir un renderizador
canvas-target-panel-none = No hay renderizadores instalados
canvas-target-panel-renderer = Renderizador
    .description = El programa que dibuja en este panel
canvas-target-panel-sizing = Tamaño
    .description = Una resolución fija, o el tamaño del panel por la escala de renderizado. Un renderizador que puede cambiar de tamaño sigue al panel sin reiniciarse
canvas-target-panel-fixed = Fijo
canvas-target-panel-match = Seguir al panel
canvas-target-panel-size = Ancho y alto en píxeles
canvas-weight-targets = Destinos de render { $count }, { $megapixels } megapíxeles
canvas-weight-heavy-targets = Destinos de render: { $megapixels } megapíxeles, más de los que se dibujan con fluidez
canvas-weight-heavy-targets-following = Destinos de render: { $megapixels } megapíxeles, más de los que se dibujan con fluidez. Siguen a su elemento y no cuentan hasta que dibujan: { $count }

## Add-ons

addons-window-title = Complementos
menu-addons = Complementos
keymap-open-addons = Complementos
    .description = Explora espacios de trabajo, renderizadores y plugins para instalar
keymap-browse-workspaces = Explorar espacios de trabajo
    .description = Ver todos los espacios de trabajo con su vista previa y aplicar, exportar o eliminar uno
addons-placeholder = Buscar por nombre, autor, resumen o etiqueta
addons-tab-all = Todo
addons-tab-workspaces = Espacios de trabajo
addons-tab-plugins = Plugins
addons-tab-updates = Actualizaciones
addons-kind-workspace = Espacio de trabajo
addons-kind-plugin = Plugin
addons-kind-object = Objeto
addons-loading = Cargando los complementos
addons-unreachable = No se pudo llegar a los complementos
addons-saved-copy = No se pudo llegar a los complementos. Esta es la última lista guardada.
addons-local-only = No se pudo llegar a los complementos. La lista muestra solo lo que hay en este equipo.
addons-retry = Reintentar
addons-empty = Aún no hay nada aquí
addons-none = Nada en los complementos coincide con "{ $text }"
addons-more = Se muestran los primeros { $shown }. Busca para acotarlos.
addons-pick = Elige un paquete para verlo aquí
addons-by = de { $author }
addons-installed = Instalado
addons-install = Instalar
addons-update = Actualizar
addons-update-available = Actualización disponible
addons-cancel = Cancelar
addons-downloading = { $done } de { $total }
addons-busy = { $name } todavía se está instalando
addons-install-failed = No se pudo instalar: { $reason }
addons-installed-quiet = Instalado. Abre una ventana de rox para usarlo.
addons-record-loading = Cargando los detalles
addons-record-failed = No se pudieron cargar los detalles: { $reason }
addons-version = Versión
addons-published = Publicado
addons-license = Licencia
addons-size = Tamaño
addons-size-from = { $size } desde { $host }
addons-downloads = Descargas
addons-stars = Estrellas
addons-platforms = Plataformas
addons-runs-on = Funciona en { $platforms }
addons-tags = Etiquetas
addons-needs = Necesita
addons-homepage = Sitio web
addons-notes = En esta versión
addons-link-unknown = Los complementos no tienen ningún paquete llamado { $id }
addons-link-too-new = { $name } necesita un rox más nuevo que este
addons-why-no-connection = no hay conexión con el servidor
addons-why-timed-out = el servidor tardó demasiado en responder
addons-why-refused = el servidor rechazó la solicitud ({ $status })
addons-why-redirected = el servidor envió una redirección, y rox no sigue ninguna aquí
addons-why-too-large = la respuesta del servidor de complementos es más grande de lo que rox acepta
addons-why-wrong-size = la descarga no tiene el tamaño que indican los complementos
addons-why-wrong-checksum = la descarga no coincide con la suma de comprobación que indican los complementos
addons-why-cancelled = se canceló la instalación
addons-why-unreadable = la respuesta del servidor de complementos no se puede leer ({ $detail })
addons-why-no-index = los complementos aún no se han cargado
addons-why-no-package = los complementos no tienen ningún paquete llamado { $id }
addons-why-too-new = necesita rox v{ $version } o posterior
addons-why-busy = otra instalación sigue en curso
addons-why-not-package = la descarga no es un paquete que rox pueda leer ({ $detail })
addons-why-interrupted = la instalación se detuvo antes de terminar
addons-updates-chip = { $count ->
    [one] { $count } actualización de complementos
   *[other] { $count } actualizaciones de complementos
}
addons-updates-chip-tip = Versiones más nuevas de lo instalado desde los complementos

canvas-look-hover = Al pasar el puntero
canvas-look-pressed = Al pulsar
canvas-look-preview = Ver este aspecto en el lienzo
canvas-weight-animates = Rutas de tiempo: { $count }. El lienzo sigue redibujándose mientras se ve, incluso con la música parada.
route-time = Tiempo
route-time-note = Sigue el reloj propio del lienzo, no la música, y mantiene el lienzo dibujando mientras se ve
route-time-period = Período
    .description = Segundos de un ciclo completo
route-time-shape = Forma
route-time-shape-sine = Seno
route-time-shape-triangle = Triángulo
route-time-shape-saw = Diente de sierra
route-time-phase = Fase
    .description = Dónde empieza dentro del ciclo, para que los elementos con el mismo período no se muevan a la vez
route-time-low = Bajo
    .description = Adónde lo lleva el punto más bajo de la onda
route-time-high = Alto
    .description = Adónde lo lleva el punto más alto de la onda
route-curve = Curva
    .description = Cómo se curva la lectura entre sus dos extremos
route-curve-linear = Lineal
route-curve-ease-in = Entrada suave
route-curve-ease-out = Salida suave
route-curve-ease-in-out = Entrada y salida suaves
route-curve-power = Exponente
unit-seconds = { $value } s

## Canvas multi-selection

canvas-key-select-all = Seleccionar todos los elementos del lienzo
    .description = Selecciona todos los elementos junto al seleccionado, o todos los del escenario
canvas-set-count = { $count ->
    [one] Un elemento seleccionado
   *[other] { $count } elementos seleccionados
}
canvas-set-mixed = Mixto
canvas-set-visible = Visible
canvas-align-to-selection = Alinear a la selección
canvas-align-tip-stage = { $tool }, respecto al escenario
canvas-align-tip-group = { $tool }, respecto a su grupo
canvas-align-tip-selection = { $tool }, respecto a los límites de la selección
canvas-distribute-x = Distribuir horizontalmente, con espacios iguales
canvas-distribute-y = Distribuir verticalmente, con espacios iguales

## Reduce Motion

settings-appearance-high-contrast = Alto contraste
    .description = Controles traza un contorno en botones, interruptores y deslizadores. Colores separa más del fondo el texto, los bordes y el acento del tema
settings-appearance-high-contrast-off = Desactivado
settings-appearance-high-contrast-controls = Controles
settings-appearance-high-contrast-colors = Colores
settings-appearance-high-contrast-both = Ambos
settings-appearance-reduce-motion = Reducir el movimiento
    .description = Detén el movimiento decorativo: los elementos del lienzo que se desplazan con una ruta de tiempo se quedan donde empiezan, y los aspectos al pasar el puntero cambian sin transición. Seguir al sistema toma la preferencia de movimiento reducido del escritorio
    .keywords = animacion movimiento accesibilidad quieto
settings-appearance-reduce-motion-plain = Reducir el movimiento
    .description = Detén el movimiento decorativo: los elementos del lienzo que se desplazan con una ruta de tiempo se quedan donde empiezan, y los aspectos al pasar el puntero cambian sin transición
    .keywords = animacion movimiento accesibilidad quieto
settings-appearance-reduce-motion-system = Seguir al sistema
settings-appearance-reduce-motion-on = Activado
settings-appearance-reduce-motion-off = Desactivado
canvas-weight-held-still = Rutas de tiempo: { $count }, detenidas por Reducir el movimiento, así que este lienzo solo dibuja cuando cambia otra cosa
canvas-case-look-hover = Al pasar el puntero en este caso
canvas-case-look-pressed = Al pulsar en este caso
canvas-state-heading-player = Reproductor
canvas-state-heading-track = Pista en curso
canvas-state-heading-canvas = Lienzo
canvas-state-heading-app = Aplicación
canvas-state-track-title = Título de la pista
canvas-state-track-artist = Artista de la pista
canvas-state-track-albumartist = Artista del álbum
canvas-state-track-album = Álbum de la pista
canvas-state-track-track = Número de pista
canvas-state-track-year = Año de la pista
canvas-state-track-genre = Género de la pista
canvas-state-track-station = Nombre de la emisora
canvas-state-track-source = Origen de la pista
canvas-state-track-format = Formato de la pista
canvas-case-field-empty = Vacío
canvas-case-field-present = Con valor
canvas-state-art = Portada
canvas-case-art-present = Tiene portada
canvas-case-art-none = Sin portada
canvas-state-shape = Forma del lienzo
canvas-case-shape-wide = Ancho
canvas-case-shape-tall = Alto
canvas-case-place = Posición
canvas-case-stack = Apilado
canvas-case-own = Propia en este caso
canvas-case-items = La del elemento
canvas-case-reset = Restablecer
canvas-case-place-hint = Ve este caso y luego mueve o redimensiona el elemento para darle aquí una posición propia.
canvas-state-add = Añadir estado
    .description = Sigue un estado más al mismo tiempo. Un caso puede indicar entonces un valor para cada uno.
canvas-state-also = También sigue
canvas-case-any = Cualquiera
canvas-case-add = Añadir caso
canvas-case-remove = Quitar este caso
canvas-case-number = Caso { $n }
canvas-case-rule = De los casos que encajan se muestra el que indica más valores. En caso de empate, el anterior.
canvas-ease-by-state = Predeterminado según lo que cambia
canvas-item-hit = Recibe el puntero
    .description = Dónde cae un clic en este elemento fuera del modo de diseño. Dejar pasar entrega el puntero a lo que hay detrás.
canvas-hit-box = Todo el recuadro
canvas-hit-off = Dejar pasar
canvas-hit-picture = Su imagen
canvas-ease = Cambio de caso
    .description = Cuánto tarda el elemento en pasar a un caso nuevo fuera del modo de diseño.
canvas-ease-default = Predeterminado ({ $ms } ms)
canvas-ease-cut = Corte
canvas-ease-ms = { $ms } ms
canvas-visibility-show = Mostrar
    .description = Fuera del modo de diseño, el elemento puede quedar oculto hasta que el puntero lo haga aparecer.
canvas-visibility-always = Siempre
canvas-visibility-hovered = Al pasar el puntero
canvas-visibility-moving = Mientras se mueve el puntero
canvas-visibility-area = Zona del puntero
canvas-visibility-area-item = El elemento
canvas-visibility-area-canvas = Todo el lienzo
canvas-visibility-hidden = Cuando está oculto
    .description = Su opacidad hasta entonces. Al 0 % no se dibuja y los clics llegan a lo que haya detrás.
canvas-visibility-fade-in = Aparición
canvas-visibility-fade-out = Desaparición
canvas-visibility-hide-after = Ocultar tras
canvas-visibility-hide-after-hovered = Cuánto permanece una vez que el puntero ha salido.
canvas-visibility-hide-after-moving = Cuánto permanece una vez que el puntero se ha detenido.
canvas-visibility-effect = Efecto
canvas-visibility-effect-fade = Fundido
canvas-visibility-effect-slide = Fundido y deslizamiento
canvas-visibility-preview = Reproduce el fundido en el lienzo. Después apunta al elemento para que vuelva

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Renderizadores
addons-kind-renderer = Renderizador
addons-install-failed-from = No se pudo instalar desde { $host }: { $reason }
addons-installed-from-file = Instalado desde un archivo
addons-why-not-a-package = la descarga no es un paquete que rox pueda leer
addons-tier-sandboxed = Aislado
addons-tier-network = Aislado, usa la red
addons-tier-folders = Aislado, lee tus carpetas
addons-tier-network-folders = Aislado, usa la red y tus carpetas
addons-tier-unconfined = Se ejecuta con tus permisos
addons-tier-unknown = No dice si está aislado
addons-tier-here = Aquí se ejecuta con tus permisos
addons-runs-unknown = Su ficha no dice si está aislado. Puede que se ejecute con tus permisos.
addons-hosts = Se conecta a { $hosts }
addons-hosts-more = { $hosts } y { $more } más
addons-no-sandbox-here = rox no tiene entorno aislado en este sistema. Estos se ejecutan con tus permisos.
addons-source = Origen
addons-sandboxed-only = Solo aislados
addons-compatible = Funciona en este equipo
addons-sort = Ordenar
addons-sort-name = Nombre
addons-filters = Filtros
addons-hide-local = Ocultar lo que solo está en este equipo
addons-view-filtered = { $sort }, filtrado
addons-filtered = Nada de aquí pasa los filtros
addons-hidden = { $count ->
    [one] Los filtros ocultan uno
   *[other] Los filtros ocultan { $count }
}
addons-rows-tip = Filas amplias o compactas
addons-website-tip = Abrir el sitio web de complementos, con los pasos para añadir los tuyos
addons-no-build-why = No hay versión para { $platform }. Funciona en { $platforms }.
addons-no-build-none = No hay versión para { $platform }.
addons-unstable = Inestable en { $platform }: { $note }
addons-update-wider-mark = Pide más
addons-update-wider = Esta actualización pide más que la versión que tienes:
addons-wider-hosts = Más hosts que la versión que tienes
addons-update-changed = Esta actualización cambia cómo se ejecuta. No pide nada nuevo. La versión que tienes: { $was }
addons-update-uncompared = rox no puede saber si esta actualización pide más que la versión que tienes.
addons-no-listings = No hay listas de complementos en Ajustes. La lista muestra solo lo que hay en este equipo.
addons-unreached-saved = No se pudo llegar a { $host }. Sus paquetes son de la última lista guardada.
addons-unreached-missing = No se pudo llegar a { $host }. Sus paquetes no aparecen.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Actualizar las listas
addons-refresh-running = Actualizando las listas
addons-refresh-fetched = { $count ->
    [one] { $host }: un paquete
   *[other] { $host }: { $count } paquetes
}
need-missing = { $kind ->
    [renderer] El renderizador { $name } no está instalado
   *[plugin] El plugin { $name } no está instalado
}
need-unlisted = { $kind ->
    [renderer] El renderizador { $name } no está instalado y los complementos no lo incluyen
   *[plugin] El plugin { $name } no está instalado y los complementos no lo incluyen
}
need-unknown = { $kind ->
    [renderer] El renderizador { $name } no está instalado
   *[plugin] El plugin { $name } no está instalado
}
need-off = { $name } ({ $kind }) está desactivado
need-not-running = { $name } ({ $kind }) no está en marcha
need-broken = { $name } ({ $kind }) no se carga
need-no-program = { $name } ({ $kind }) necesita un programa que no se encuentra
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Buscar en los complementos
need-open-plugins = Abrir ajustes de plugins
canvas-target-needs = Detenido: { $need }
canvas-target-last-words = { $reason }. Lo último que escribió: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Detenido: necesita { $programs }, que no se encuentra. Añade la carpeta que lo contiene en Carpetas de programas
   *[other] Detenido: necesita { $programs }, que no se encuentran. Añade las carpetas que los contienen en Carpetas de programas
}
settings-plugins-standing-quit = Detenido: se cerró cinco veces en diez minutos
settings-plugins-standing-restarting = Se cerró, arrancando de nuevo
settings-plugins-renderer-last-words = Lo último que escribió
settings-plugins-card-ask-programs = Los programas que ejecuta, fuera de las carpetas del sistema
settings-plugins-card-programs-moved = Un programa que ejecuta está en otra ruta que cuando lo activaste por última vez.
settings-application-section-addons = Complementos
settings-application-addons-listings = Listas de complementos
    .description = De dónde leen la ventana de complementos y su búsqueda de actualizaciones. La ventana las muestra todas juntas. Lo que instalaste desde una lista solo recibe actualizaciones de esa
settings-application-addons-own = la propia de rox
settings-application-addons-none = No hay listas. Los complementos muestran solo lo que hay en este equipo.
settings-application-addons-address-refused = Una dirección https con solo un host, como https://addons.example.org
track-info-scrobbles-need-account = Los recuentos de scrobbles aparecen al conectar una cuenta de Last.fm en Ajustes > { $page }
track-info-scrobbles-need-lookups = Los recuentos de scrobbles necesitan Last.fm activado en Ajustes > { $page }
lastfm-pro-required-own = Last.fm rechaza tu clave de API: la cuenta propietaria de una clave necesita una suscripción a Last.fm Pro. El scrobbling sigue funcionando. Las pistas favoritas, la importación del historial de reproducción, la información de artistas y los recuentos de scrobbles quedan vacíos hasta que esa cuenta tenga Pro
lastfm-pro-required-builtin = Last.fm rechaza la clave de API que trae esta versión de rox, porque su propietario no tiene una suscripción activa a Last.fm Pro. El scrobbling sigue funcionando. Las pistas favoritas, la importación del historial de reproducción, la información de artistas y los recuentos de scrobbles quedan vacíos hasta que se resuelva del lado de rox
settings-library-link-recordings = Enlazar grabaciones iguales
    .description = Una pista en varios lanzamientos cuenta como una sola canción cuando sus archivos comparten el ID de grabación de MusicBrainz o el ISRC, con una valoración, un corazón y un contador de reproducciones. Enlazar a mano funciona en cualquier caso
panel-link-recordings = Enlazar como la misma grabación
panel-unlink-recording = Desenlazar grabación
panel-set-original = Establecer como grabación original
panel-auto-original = Elegir la original automáticamente
duplicates-link = Enlazar
duplicates-link-tooltip = Tratar estas copias como una sola grabación: comparten valoración, corazón y contador de reproducciones, y salen de esta lista
duplicates-leave-out = No es un duplicado: dejar esta copia fuera de la lista y sin enlazar
duplicates-left-out = Excluidas ({ $count })
duplicates-left-out-tooltip = Pistas que marcaste como no duplicadas
duplicates-left-out-hint = Marcadas como no duplicadas, junto a las copias con las que coinciden. Devuelve una para que se vuelva a comparar y enlazar.
duplicates-put-back = Devolver
tasks-job-recordings = Búsqueda de grabaciones
tasks-start-identify = Identificar
tasks-identifying = Identificando { $progress }
tasks-recordings-none = Nada que identificar: cada pista que comparte título con una de otro álbum tiene un ID de grabación o ya se comprobó
tasks-recordings-pending = Archivos con posibles duplicados por identificar: { $count }
tasks-recordings-pending-estimate = Archivos con posibles duplicados por identificar: { $count }, { $estimate }
tasks-recordings-found = Identificados en la última pasada: { $count }
tasks-recordings-linking-off = Activa primero «Enlazar grabaciones iguales» en los ajustes de la biblioteca
tasks-recordings-no-key = Necesita AcoustID: actívalo y añade una clave de aplicación en la página Proveedores
pass-recordings-title = Archivos por identificar: { $count }
pass-recordings-body = Calcula la huella de cada archivo y pregunta a AcoustID qué grabación es, una petición por archivo. Solo se pregunta por archivos que comparten título y artista con una pista de otro álbum, y un archivo sin coincidencia no se vuelve a consultar. No se escribe nada en tus archivos
pass-identify = Identificar
tasks-job-lyrics = Letras que faltan
tasks-start-download-missing = Descargar lo que falta
tasks-lyrics-running = Descargando letras { $progress }
tasks-lyrics-none = No queda nada por buscar
tasks-lyrics-partial = Pistas sin letra por buscar: { $missing } de { $total }
tasks-lyrics-takes = , buscarlas tarda { $estimate }
tasks-lyrics-no-match = Buscadas sin una coincidencia segura: { $count }. Se vuelven a buscar después de { $days } días
tasks-lyrics-found = Letras guardadas en la última pasada: { $count }
tasks-lyrics-no-provider = No hay ningún proveedor de letras activado. Activa antes LRCLIB en Ajustes > { settings-page-providers }
tasks-lyrics-provider-down = el proveedor de letras no responde ({ $error }). La próxima pasada sigue desde aquí
tasks-lyrics-save-failed = no se pudieron guardar las letras ({ $error })
pass-lyrics-title = { $count ->
    [one] ¿Buscar la letra de 1 pista?
   *[other] ¿Buscar la letra de { $count } pistas?
}
pass-lyrics-body = Cada pista sin letra se busca en línea por su artista, título, álbum y duración, más o menos una por segundo, y la música sigue sonando. Solo se guarda una coincidencia de la que rox está seguro, y la letra que una pista ya tiene nunca se reemplaza. Una pista sin coincidencia segura se vuelve a buscar como pronto después de { $days } días. Puedes parar cuando quieras, y la próxima pasada sigue desde ahí. { $lands }
pass-lyrics-lands-store = Las letras van a la carpeta de datos de rox y tus archivos quedan intactos.
pass-lyrics-lands-sidecar = Las letras van en un archivo junto a cada pista.
pass-lyrics-lands-tag = Las letras se escriben en las etiquetas de tus archivos de música.
pass-download = Descargar
metadata-field-linked = Grabaciones enlazadas
metadata-linked-original = { $album } (original)
settings-providers-acoustid-key-kind = Requiere una clave de aplicación, registrada en acoustid.org/new-application. La clave de API de usuario de tu página de cuenta de AcoustID es otra clave y se rechaza
tasks-recordings-key-refused = AcoustID rechazó la clave. Hace falta una clave de aplicación de acoustid.org/new-application, no la clave de API de usuario de tu página de cuenta
settings-key-checking = Comprobando la clave
settings-key-accepted = Clave aceptada
settings-key-failed = No se pudo comprobar la clave: { $error }
settings-integrations-lastfm-bad-key = Last.fm no conoce esa clave de API o la ha suspendido
settings-integrations-lastfm-bad-secret = Last.fm conoce la clave de API, pero el secreto compartido no coincide con ella
settings-integrations-subsonic-status-checking = Comprobando el servidor...

picker-text = Texto
picker-background = Fondo
picker-border = Borde
picker-line = Línea
picker-shape = Forma
picker-picture = Imagen
picker-shader = Shader
picker-window = Ventana
picker-app-role = { $role } (color de la app)
picker-no-role = Sin ajuste de color
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
