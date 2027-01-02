### Русский. Отражает en-CA/rox.ftl ключ в ключ; тест на паритет
### в rox-i18n за этим следит. Ключи в kebab-case с префиксом по
### поверхности; описание строки — это атрибут её сообщения.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = ru
language-name = Русский

## Shared widgets
tracking-title = Слежение
tracking-follow = Следовать за воспроизведением
tracking-select = Выделять играющее
tracking-resume = Возвращаться при простое
tracking-smooth = Плавная прокрутка
align-row = Выравнивание
    .description = Где размещается содержимое, когда у панели есть запас места
valign-row = Вертикальное выравнивание
    .description = Где размещается содержимое, когда у панели есть запас высоты
valign-top = Сверху
valign-middle = По центру
valign-bottom = Снизу
letter-rail-compact = Компактная полоса
    .description = Ограничить полосу одной строкой с прокруткой вместо переноса
letter-rail-side = Положение полосы
    .description = На какой стороне стены расположена полоса
toast-copied = Скопировано в буфер обмена
settings-file-reset = Не удалось прочитать { $file }, поэтому эти настройки сброшены. Старый файл сохранён рядом под именем { $copy }
settings-file-held = Не удалось открыть { $file }: { $reason }. Файл оставлен как есть, и изменения в нём не будут сохраняться до следующего запуска.
settings-file-waiting = Сейчас не удаётся прочитать { $file }. Ваши изменения отложены, и если при выходе из rox файл всё ещё не читается, rox вернёт последние рабочие настройки с вашими изменениями, а нечитаемый файл сохранит как копию.
settings-file-reset-kept = Не удалось прочитать { $file }, поэтому эти настройки сброшены, кроме изменений, которые rox для него придерживал. Старый файл сохранён рядом под именем { $copy }
settings-file-accounts-off = Онлайн-запросы выключены, пока их снова не включат в настройках.
settings-data-folder-unusable = Не удаётся использовать папку данных { $path }: { $reason }. Изменения настроек не будут сохраняться.
settings-file-save-failed = Не удалось сохранить { $file }: { $reason }. Следующие изменения тоже могут не сохраниться.
matcher-section-matches = Совпадения

## Panel source and search rows
source-track = Трек
    .description = Следовать за тем, что играет, или за выбранным в медиатеке
source-follow-playing = Следовать за воспроизведением
source-follow-selection = Следовать за выбором
source-playing = Играет
source-selected = Выбрано
query-search = Поиск
query-search-box = Поле поиска
    .description = Показывать поле поиска; запрос действует, только пока оно на экране
query-source = Источник поиска
    .description = Следовать общему поисковому запросу, фильтровать по собственному полю этой панели или показывать то, что выбрано в другой панели
query-source-shared = Общий
query-source-own = Собственный
query-source-selection = Выбор

## Signals and routes
signal-source = Источник
signal-kind-band = Полоса
    .description = Следует за энергией одного диапазона частот
signal-kind-level = Уровень
    .description = Следует за громкостью всей смеси
signal-kind-onset = Атака
    .description = Пульсирует на каждом ударе в диапазоне
signal-kind-trigger = Триггер
    .description = Пульсирует, когда диапазон достигает порога
signal-kind-total = Сумма
    .description = Растёт, пока другой сигнал высокий, а дойдя до 1, начинает снова с 0
signal-kind-track = Новый трек
    .description = Пульсирует, когда начинается новый трек

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } сигнала { $signal }, { $rate }/s

signal-response = Отклик
signal-response-pulse = Как долго звенит каждый импульс, прежде чем затухнуть
signal-response-drift = 0 идёт за музыкой вплотную, 100 тянется следом
signal-threshold = Порог
signal-threshold-trigger = Насколько громким должен стать диапазон для импульса. До следующего он должен снова опуститься ниже
signal-threshold-gate = Всё, что тише, считается нулём
signal-kind-beat = Бит
    .description = Пульсирует на каждом бите в диапазоне, даже в плотной и громкой музыке
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Биты тише этого не считаются
signal-low-bound = Нижняя граница
signal-high-bound = Верхняя граница
signal-adds-up = Что суммируется
signal-aggregate-nothing = Нечему следовать
signal-aggregate-pick = Выбрать сигнал
signal-aggregate-alone = В пуле нет другого сигнала для суммирования, поэтому здесь ноль. Добавьте сигнал, и он появится в списке.
signal-aggregate-unpicked = Ничего не выбрано, поэтому сумма остаётся на нуле. Выберите сигнал выше.
signal-rate = Скорость
    .description = Оборотов в секунду при полном входе; после 1 значение сбрасывается в 0 и растёт дальше, а шейдер читает это как фазу
signal-reset-on-track = Сброс на новом треке
    .description = Плавно спускать значение к нулю, когда начинается новая песня, чтобы фаза не начиналась с суммы прошлой
signal-flush = Обнулить
    .description = Вернуть к нулю прямо сейчас. Значение стекает за мгновение, а не обрывается, так что ничего следящего за ним не дёргается
signal-routes-in-panel = { $count ->
    [one] { $count } маршрут в этой панели
    [few] { $count } маршрута в этой панели
    [many] { $count } маршрутов в этой панели
   *[other] { $count } маршрута в этой панели
}
route-header = Маршрут
route-signal = Сигнал
    .description = За каким общим сигналом идёт этот маршрут; настройка сигнала здесь настраивает каждый маршрут на нём
route-new-signal = Новый сигнал
route-shared-note = Общее для каждого маршрута на этом сигнале
route-signal-gone = Сигнал этого маршрута пропал; регулятор держит значение своего ползунка, пока выше не выбран другой.
route-range-note = Диапазон только для этого параметра
route-quiet = Тишина
    .description = Что показывает регулятор в тишине, как доля от собственной настройки
route-loud = Громко
    .description = Что он показывает при полном сигнале; 100% — это собственное значение ползунка, ниже Тишины модуляция идёт вниз
route-slot = Слот
    .description = Какой из шестнадцати сигнальных слотов шейдера заполняет этот маршрут
route-slot-quiet-description = Что показывает слот в тишине
route-slot-loud-description = Что он показывает при полном сигнале; ниже Тишины слот идёт задом наперёд
route-slot-signal-description = За каким общим сигналом идёт этот маршрут
route-slot-signal-gone = Сигнал этого маршрута пропал; слот показывает ноль, пока не выбран другой.
route-add = Добавить маршрут
route-unrouted = Без маршрута
route-pick-slot = Выбрать слот
route-pick-signal = Выбрать сигнал
route-no-signal = нет сигнала
route-no-signals-yet = Следить пока не за чем, сигналов нет. Создайте сигнал, и он появится здесь; до тех пор слот показывает ноль.
route-open-signals = Открыть сигналы
route-create-signal = Создать новый сигнал

## Panel settings window
panel-settings = Настройки панели
panel-settings-window-title = rox - Настройки: { $panel }
panel-save-as-preset = Сохранить как пресет
panel-save-preset-window-title = rox - Сохранить как пресет: { $panel }
panel-rename = Переименовать
panel-rename-name = Название
panel-rename-note = Показывается на вкладке панели и над ней в группе, где включено «Показывать заголовки». Пустое возвращает встроенное название
panel-rename-hint-after = чтобы переименовать
panel-rename-window-title = rox - Переименовать: { $panel }
shader-confirm-hash = Хеш { $hash }
shader-confirm-arrived = Этот шейдер пришёл внутри макета или рабочего пространства. Он не запустится, пока вы не прочитаете его и не одобрите на этой машине.
signal-routes-none = Ничего не направлено: каждый слот читает ноль, пока маршрут не подаст в него сигнал. Шейдер может назвать свои слоты комментариями `// @slot 0: bass`, и имена появятся здесь.
signal-routes-full = Все шестнадцать слотов заняты маршрутами. Перенаправьте один или удалите его, чтобы добавить ещё.
panel-was-closed = Панель была закрыта
panel-frame-rate = { $fps } кадр/с
panel-max-fps = Предельная частота кадров
    .description = Сколько кадров в секунду самое большее рисует эта визуализация. Если предел приложения ниже, действует он
pace-note-app = Удерживается на { $fps } кадр/с настройкой «Предельная частота кадров» в Настройки > Внешний вид > Визуализации.
pace-note-background = Падает до { $fps } кадр/с, пока rox в фоне.
pace-note-scale = Рисуется ниже разрешения этого экрана ({ $scale }x). «Высокая плотность (HiDPI)» в Настройки > Внешний вид > Визуализации даёт полное разрешение.
pace-held-panel = предел { $fps } задан этой панелью
pace-held-app = предел { $fps } задан приложением
pace-held-background = предел { $fps } в фоне
menubar-lowered-tip = Пока rox в фоне, визуализации идут с частотой { $fps } кадр/с
settings-appearance-section-visuals = Визуализации
settings-visuals-max-fps = Предельная частота кадров
    .description = Сколько кадров в секунду самое большее рисуют Milkdrop, рендереры, шейдеры и встроенные визуализаторы. Выключено: по частоте экрана. Собственный предел визуализации может быть ниже, но не выше
settings-visuals-background = Снижать в фоне
    .description = Пока ни одно окно rox не активно, визуализации рисуют с этой частотой. Отсоединённая панель или окно настроек на переднем плане считается окном rox
settings-visuals-high-dpi = Высокая плотность (HiDPI)
    .description = Milkdrop и рендереры рисуют в полном разрешении экрана. Выключено: на экране с масштабом больше 1x один пиксель на логический пиксель, растянутый до размера, и поверх этого масштаб отрисовки. Шейдеры всегда рисуют в полном разрешении
settings-visuals-now-free = Визуализации рисуют с частотой экрана.
settings-visuals-now-max = Визуализации рисуют не чаще { $fps } кадр/с.
settings-visuals-now-background = Пока rox в фоне, визуализации рисуют не чаще { $fps } кадр/с.
settings-visuals-now-dense = Масштаб этого экрана { $scale }x. Milkdrop и рендереры рисуют в 1x и растягивают.
settings-visuals-now-full = Масштаб этого экрана { $scale }x. Milkdrop и рендереры рисуют в его полном разрешении.
panel-reset = Сбросить
panel-inverse = Инверсия
panel-apply-song-theme = Применить тему трека
panel-page-appearance = Внешний вид
panel-page-behavior = Поведение
panel-page-shader = Шейдер
panel-section-placement = Размещение
panel-section-size = Размер
panel-section-opacity = Непрозрачность
panel-section-frame = Рамка
panel-section-colors = Цвета
panel-colors-overrides-note = Переопределения перекрашивают только эту панель и не меняются при окраске по треку; связь вместо этого следует за другим цветом приложения и меняется вместе с темой. Сбросьте образец, чтобы снова следовать палитре приложения
panel-section-font = Шрифт
panel-section-slider = Ползунок
panel-section-shader = Шейдер
panel-section-signals = Сигналы
panel-section-slots = Слоты
panel-awaiting-approval = Ожидает подтверждения
panel-size-off = Выкл
panel-locked = Закреплена
    .description = Закрепить панель на месте; её нельзя перетащить или переставить в доке
panel-drag-anchor = Область перетаскивания
    .description = Перетаскивание в любом месте панели двигает окно, а обычные клики по-прежнему попадают в её элементы; для макетов без оформления окна
panel-slot-controls = Управление слотами
    .description = Показывать угловые кнопки для замены и удаления панелей, которые размещены внутри этой. Если их скрыть, макет всё равно правится через дерево на странице «Макет» в настройках
panel-min-width = Мин. ширина
    .description = Где изменение размера перестаёт сжимать панель. Берётся как написано, в том числе ниже собственного минимума панели, так что компактная полоса может стать уже стандартной; пустое поле оставляет минимум как есть
panel-max-width = Макс. ширина
    .description = Ограничить ширину панели, чтобы она не растягивалась, когда окно становится шире
panel-min-height = Мин. высота
    .description = Где изменение размера перестаёт сжимать панель по высоте. Берётся как написано, в том числе ниже собственного минимума панели, так что компактная полоса может стать ниже стандартной; пустое поле оставляет минимум как есть
panel-max-height = Макс. высота
    .description = Ограничить высоту панели, чтобы она не растягивалась, когда окно становится выше
panel-section-send = Отправка
panel-send = Отправлять в { $system }
panel-send-description = Показывает эту панель с прозрачным фоном в другой программе на этом компьютере, например в OBS. Отправка идёт, даже когда rox свёрнут, закрыт другими окнами или за другой вкладкой. Переключатель помнит только этот компьютер, поэтому общий рабочий стол никогда ничего не отправляет
panel-send-starting = Запуск
panel-send-live = Отправляется как «{ $name }» через { $system }
panel-send-renamed = Отправляется как «{ $name }»: другая программа уже отправляет как «{ $wanted }»
panel-send-name = Имя отправителя
panel-send-name-description = Имя, под которым другие программы видят её в { $system }
panel-send-width = Ширина
panel-send-size-description = Размер изображения в пикселях. Сначала равен размеру панели в rox
panel-send-height = Высота
panel-send-scale = Масштаб
panel-send-scale-description = От 100 до 400 процентов. Текст и всё, что от него зависит, растут внутри того же изображения, чтобы текст песни в 1920 на 1080 не был крошечным
panel-send-too-large = Остановлено: { $width } на { $height } пикселей больше предела в { $max } по стороне
panel-send-name-taken = Остановлено: другие программы заняли это имя и 99 следующих
panel-send-device-lost = Остановлено: графическое устройство потеряно. Выключите и снова включите отправку, чтобы перезапустить её
panel-send-no-texture = Остановлено: rox не смог создать изображение для отправки
panel-send-failed = Остановлено: { $error }
panel-own-opacity = Своя непрозрачность поверхности
    .description = Дать этой панели собственную непрозрачность поверх подложки вместо общей для приложения
panel-surface-opacity = Непрозрачность поверхности
panel-edge-fade = Затухание краёв прокрутки
    .description = Затемняет край списка или сетки там, где есть что прокрутить
panel-edge-fade-size = Длина затухания
    .description = Как далеко затухание заходит от края. В коротком списке не больше примерно трети его высоты
panel-edge-fade-style = Способ затухания
    .description = «Наложение» закрашивает край цветом панели. «Элементы» приглушают каждую строку и плитку, и фон полупрозрачной панели остаётся открытым. «Автоматически» выбирает «Элементы» на полупрозрачной панели
panel-edge-fade-style-auto = Автоматически
panel-edge-fade-style-overlay = Наложение
panel-edge-fade-style-items = Элементы
panel-text-shadow = Тень текста
    .description = Подкладывает мягкую тень под текст этой панели, чтобы его было видно на пёстром фоне
panel-shadow-strength = Сила тени
    .description = Насколько тёмная тень: слабая даёт лёгкую дымку, сильная держит светлый текст читаемым на светлой картинке
panel-shadow-color = Цвет тени
    .description = Какого цвета тень: фон панели, чёрный или свой
panel-shadow-background = Фон
panel-shadow-black = Чёрный
panel-shadow-custom-color = Свой цвет
    .description = Цвет тени, когда для цвета тени выбран свой
panel-margin = Внешний отступ
    .description = Втянуть панель внутрь её ячейки, чтобы в зазоре просвечивала подложка
panel-padding = Внутренний отступ
    .description = Место внутри края панели, залитое её собственным фоном
panel-rounding = Скругление
    .description = Скруглить углы панели, открывая подложку
panel-border = Граница
    .description = Линия по краю панели в цвете роли «Граница»; сторона с нулём не рисуется
panel-font = Шрифт
    .description = Гарнитура панели; по умолчанию следует шрифту приложения
panel-font-size = Размер шрифта
    .description = Размер текста панели относительно шрифта приложения; строки масштабируются вместе с ним
panel-letter-case = Регистр
    .description = Показывать текст панели заглавными буквами, кроме вводимого; по умолчанию как у группы вокруг
panel-letter-case-default = По умолчанию
panel-letter-case-as-written = Как написано
panel-letter-case-upper = Всё заглавными
panel-slider-rounding = Скругление ползунка
    .description = Скруглить дорожку и бегунок ползунков этой панели; сброс следует рабочему пространству
panel-slider-knob = Бегунок ползунка
    .description = Ручка ползунков этой панели; сброс следует рабочему пространству
panel-surface-shader = Шейдер поверхности
    .description = Выполнять WGSL-шейдер по телу этой панели, под экранным шейдером приложения
panel-run-when-idle = Работать в простое
    .description = Продолжать рисовать кадры, пока звук молчит. Если выключить, шейдер замирает на последнем кадре и панель ничего не стоит
panel-shader-is-scene = Этот шейдер является сценой, поэтому он закрывает тело панели, а не рисует поверх него. Он пришёл из набора или из старой конфигурации; в списке выше только те шейдеры, которые оставляют панель читаемой.

## Shader picker and saving
shader-source = Источник
shader-pick-none = Нет
shader-reload = Перезагрузить
shader-no-pipeline-title = В этой сборке шейдеры не работают
shader-run-when-idle-description = Продолжать рисовать, пока звук молчит. Если выключено, шейдер замирает на последнем кадре и не тратит время GPU
library-busy-loading = Загрузка медиатеки
library-busy-scanning = Сканирование
library-busy-removing = Удаление
library-busy-refreshing = Обновление
library-busy-syncing = Синхронизация
library-busy-stopping = Остановка
library-busy-clearing-vectors = Очистка векторов
library-busy-clearing-tempos = Очистка темпов
library-busy-clearing-listens = Очистка прослушиваний
library-busy-scanning-progress = Сканирование { $done }/{ $total }
shader-no-pipeline-note = У графического бэкенда этой сборки нет шейдерного конвейера, поэтому шейдеры не работают.
shader-unapproved-post = Этот шейдер пришёл вместе с рабочим пространством и на этой машине не одобрен
shader-edit-as-file = Править как файл
shader-make-private-copy = Сделать личную копию
shader-save-replace = Заменить
shader-save-to-workspace = Сохранить в рабочее пространство
shader-save-replaces = Заменяет шейдер, который в этом рабочем пространстве уже называется { $name }. Каждая панель с этим именем изменится вместе с ним
shader-save-adds = Добавляет его к шейдерам этого рабочего пространства под именем { $name }. Его может взять любая панель, и правка обновит их все
shader-group-examples = Примеры
shader-group-this-workspace = Это рабочее пространство
shader-group-scenes = Сцены
shader-group-workspace-scenes = Сцены рабочего пространства
shader-group-overlays = Наложения
shader-group-workspace-overlays = Наложения рабочего пространства

## Saving a panel preset
preset-save = Сохранить пресет
preset-save-name = Название пресета
preset-save-replaces = Заменяет пресет, который в этом рабочем пространстве уже называется { $name }
preset-save-hint-after = чтобы сохранить
preset-back-from = Вернуть его можно через
preset-back-add-panel = Добавить панель
preset-back-then = затем
preset-back-presets = Пресеты
preset-back-tail = в меню любой панели. Пресеты принадлежат только этому рабочему пространству; в другом их не будет.
preset-back-tail-global = в меню любой панели. Глобальные пресеты видны во всех рабочих пространствах.
preset-group-builtin = Встроенные
preset-group-global = Глобальные
preset-group-workspace = Это рабочее пространство
preset-group-other = Из { $workspace }
preset-none-for-kind = Для этой панели пока нет пресетов
preset-reset = Сбросить изменения
preset-save-scope = Сохранить в
    .description = Глобальные пресеты видны во всех рабочих пространствах и несут свои шейдеры с собой
preset-scope-workspace = Это рабочее пространство
preset-scope-global = Глобально
preset-save-replaces-global = Заменяет глобальный пресет, который уже называется { $name }

## Keyboard hints
hint-press = Нажмите
hint-key-enter = Enter
hint-to-save = чтобы сохранить
hint-to-apply = чтобы применить
hint-to-convert = чтобы преобразовать
hint-to-repair = чтобы починить

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Сохранить
dialog-apply = Применить
dialog-scan = Сканировать
dialog-rescan = Пересканировать

# Asked when a window with unsaved changes closes.
unsaved-title = Несохранённые изменения
unsaved-body = Если закрыть это окно сейчас, внесённые в нём изменения будут потеряны.
unsaved-discard = Не сохранять

## Settings: language
settings-language = Язык
    .description = Язык интерфейса. Системный сверяется со списком ОС и откатывается к английскому, когда ничего не совпало
    .keywords = перевод локаль язык интерфейс импорт импортировать ftl
settings-language-system = (Системный язык)
settings-language-search = Поиск языков
settings-language-imported = { $name } (импортирован)
settings-language-missing = { $language } (недоступен)
settings-language-import = Импортировать язык...
settings-language-get = Найти языки
settings-language-imported-title = Импортированные языки
settings-language-count = Переведено текстов: { $done } из { $total }
settings-language-added = Добавлен язык: { $name }
settings-language-added-part = Переведено текстов: { $done } из { $total }. Остальные показаны на английском.
settings-language-left-out = { $count ->
    [one] { $count } текст из файла нельзя использовать.
    [few] { $count } текста из файла нельзя использовать.
    [many] { $count } текстов из файла нельзя использовать.
   *[other] { $count } текста из файла нельзя использовать.
}
settings-language-left-out-first = Строка { $line }, { $key }: { $reason }
settings-language-skipped = Не удалось загрузить { $file }
settings-language-remove-body = Копия, которую хранит rox, удаляется. Импортированный файл остаётся на своём месте.
settings-language-remove-failed = Не удалось удалить { $file }: { $reason }
settings-language-too-large = Файл больше { $mib } МБ
settings-language-not-text = Файл не является текстом в UTF-8
settings-language-character = В строке { $line } есть символ, который нельзя показать
settings-language-syntax = Не удалось прочитать строку { $line }: { $reason }
settings-language-deep = В строке { $line } слишком много вложенных друг в друга частей
settings-language-no-code = В файле не указано, на каком он языке. Добавьте в него сообщение language-code или назовите файл по коду языка, например sv.ftl.
settings-language-bad-code = «{ $code }» не является кодом языка. Он должен выглядеть как sv или pt-BR.
settings-language-nothing = В файле нет ни одного текста, который использует rox
settings-language-why-variable = у rox нет значения для { $name } в этом тексте
settings-language-why-reference = он ссылается на { $name }, а в файле этого нет
settings-language-why-loop = он ссылается сам на себя
settings-language-why-long = он слишком длинный
settings-language-why-function = он использует функцию { $name }, а в rox функций нет
settings-language-why-character = в нём есть символ, который нельзя показать
settings-language-why-number = в нём есть слишком длинное число
settings-language-why-twice = он встречается в файле дважды
picker-no-matches = Нет совпадений
command-palette-recent = Недавние
command-palette-unavailable = Сейчас недоступно
command-palette-change-shortcut = Изменить сочетание клавиш
command-palette-hint = Enter, чтобы выполнить, правый клик, чтобы изменить сочетание клавиш
command-palette-hint-step = Enter, чтобы выбрать, Backspace, чтобы вернуться
picker-icon-none = Нет
picker-icon-search = Поиск значков
picker-font-default = По умолчанию
picker-font-search = Поиск шрифтов
settings-search-no-matches = Нет совпадений для «{ $text }»
settings-search-scope = Искать только на открытой странице

## Embed dialog
bookmark-new-title = Новая закладка
bookmark-edit-title = Изменить закладку
bookmark-window-title = rox - { $verb }
bookmark-name = Название
bookmark-name-placeholder = Необязательно, без названия показывается время
bookmark-position = На { $time }
bookmark-color = Цвет
bookmark-color-accent = Акцент темы
bookmark-color-custom = Свой...
bookmark-color-red = Красный
bookmark-color-orange = Оранжевый
bookmark-color-yellow = Жёлтый
bookmark-color-green = Зелёный
bookmark-color-teal = Бирюзовый
bookmark-color-blue = Синий
bookmark-color-purple = Фиолетовый
bookmark-color-pink = Розовый
bookmark-save = Сохранить
bookmark-hint-before = Нажмите
bookmark-hint-key = Enter
bookmark-hint-after = чтобы сохранить
bookmark-menu-play = Воспроизвести отсюда
bookmark-menu-rename = Переименовать...
bookmark-menu-color = Цвет
bookmark-menu-move = Переместить к позиции воспроизведения
bookmark-menu-remove = Удалить
bookmark-menu-remove-many = Удалить закладки: { $count }
bookmarks-remove-title = { $count ->
    [one] Удалить { $count } закладку?
    [few] Удалить { $count } закладки?
    [many] Удалить { $count } закладок?
   *[other] Удалить { $count } закладки?
}
bookmarks-remove-body = { $count ->
    [one] Закладка удаляется, а её трек остаётся в медиатеке.
    [few] Закладки удаляются, а их треки остаются в медиатеке.
    [many] Закладки удаляются, а их треки остаются в медиатеке.
   *[other] Закладки удаляются, а их треки остаются в медиатеке.
}
bookmarks-title = Закладки
bookmarks-empty = Закладок пока нет. Нажмите M во время воспроизведения, чтобы поставить закладку, или Shift+M, чтобы дать ей название.
cue-menu-insert = Вставить метку здесь
cue-menu-bookmark = Добавить закладку здесь
cue-menu-remove = Удалить метку
position-bound-streaming = Недоступно во время трансляции
bake-window-title = rox - Встроить сохранённые метаданные
bake-title = Встроить сохранённые метаданные
bake-intro = Записывает сохранённые метаданные в сами файлы, чтобы их прочитал и другой плеер. Ничего не пересчитывается.
bake-formats = Только MP3, FLAC, Opus, WavPack, Monkey's Audio и Musepack; другие форматы и треки из CUE пропускаются
bake-source-lyrics = Тексты песен
bake-source-gain = ReplayGain
bake-source-acoustic = Акустические описания
bake-source-tempo = Темп
bake-detail-nothing = встраивать нечего
bake-detail-only-skipped = записывать нечего, пропущено: { $skipped }
bake-detail-writes = { $count ->
    [one] { $count } файл к записи
    [few] { $count } файла к записи
    [many] { $count } файлов к записи
   *[other] { $count } файла к записи
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } файл к записи, пропущено: { $skipped }
    [few] { $count } файла к записи, пропущено: { $skipped }
    [many] { $count } файлов к записи, пропущено: { $skipped }
   *[other] { $count } файла к записи, пропущено: { $skipped }
}
bake-error-read = Не удалось прочитать медиатеку: { $error }
bake-survey-counting = Просмотр медиатеки
bake-survey-progress = Чтение тегов, { $done } из { $total }
bake-nothing-to-embed = Встраивать нечего: в файлах уже есть всё, что хранит rox
bake-rewrites = { $count ->
    [one] Будет перезаписан { $count } файл
    [few] Будет перезаписано { $count } файла
    [many] Будет перезаписано { $count } файлов
   *[other] Будет перезаписано { $count } файла
}
bake-hint-before = Нажмите
bake-hint-key = Enter
bake-hint-after = чтобы встроить
bake-embed = Встроить
bake-cancel = Отмена
bake-summary-files = { $count ->
    [one] { $count } файл
    [few] { $count } файла
    [many] { $count } файлов
   *[other] { $count } файла
}
bake-summary-updated = Обновлено { $files }
bake-summary-stopped = Остановлено, обновлено { $files }
bake-summary-skipped = , пропущено { $count }
bake-summary-failed = , ошибок: { $count }

## Arrange editors and header pieces
arrange-chip-tip = Щёлкните правой кнопкой, чтобы настроить
arrange-shown = Показано
arrange-hidden = Скрыто
tile-face-mosaic = Мозаика обложек
tile-face-tinted = Тонированная мозаика
tile-face-gradient = Градиентная карточка
tile-face-color = Цветная карточка
head-piece-artist = Исполнитель
head-piece-album = Альбом
head-piece-year = Год
head-piece-original-year = Год оригинала
head-piece-genre = Жанр
head-piece-quality = Качество
head-piece-tracks = Треки
head-piece-time = Время
head-piece-spacer = Распорка
head-piece-divider = Разделитель
piece-action = Действие
piece-action-on = Чем запускается
piece-click = Щелчок
piece-click-tip = Щелчок: { $action }
piece-double-click = Двойной щелчок
piece-double-click-tip = Двойной щелчок: { $action }
piece-middle-click = Средняя кнопка
piece-middle-click-tip = Средняя кнопка: { $action }
piece-length-stretch = Растянуто
piece-length-small = Узко
piece-length-medium = Средне
piece-length-large = Широко
piece-length-bar = Черта
head-piece-art = Обложка
head-unknown = Неизвестно
status-item-count = Количество
status-item-time = Время
status-item-albums = Альбомы
status-item-artists = Исполнители
status-item-plays = Прослушивания
volume-item-icon = Значок
volume-item-slider = Ползунок
volume-item-percent = Проценты

## Filter chips and search menus
filter-field-artist = Исполнитель
filter-field-album-artist = Исполнитель альбома
filter-field-album = Альбом
filter-field-genre = Жанр
filter-field-source = Источник
filter-field-year = Год
filter-field-folder = Папка
filter-field-comment = Комментарий
filter-unknown = Неизвестно
filter-clear = Очистить
query-show-search-box = Показать поле поиска
query-own-query = Собственный запрос
query-shared-query = Общий запрос
headers-off = Выкл
headers-compact = Компактные
headers-expanded = Развёрнутые

## Panel context menu
panel-dock-back = Вернуть в док
panel-pop-out = Открыть в окне
panel-close = Закрыть
panel-reopen-nearby = { $panel } вернулась так близко к прежнему месту, как ещё позволяет раскладка
panel-reopen-home = Прежнего места { $panel } больше нет, поэтому панель вернулась в основную раскладку
panel-duplicate = Дублировать
panel-reveal-in-browser = Показать в файловом менеджере
panel-move-to-trash = Отправить в корзину...
panel-play-next = Воспроизвести следующим
panel-add-to-queue = Добавить в очередь
panel-add-to-playlist = Добавить в плейлист
panel-filter-album = Фильтр по альбому
panel-filter-artist = Фильтр по исполнителю
panel-show-album = Показать альбом
panel-show-artist = Показать исполнителя
panel-show-genre = Показать жанр
panel-remove-bookmarks = { $count ->
    [one] Удалить закладку
    [few] Удалить { $count } закладки
    [many] Удалить { $count } закладок
   *[other] Удалить { $count } закладки
}
panel-favourite-add = Добавить в избранное
panel-favourite-remove = Убрать из избранного
panel-copy = Копировать
panel-copy-title = Копировать название
panel-copy-artist = Копировать исполнителя
panel-copy-album = Копировать альбом
panel-copy-artist-album = Копировать исполнителя и альбом
panel-copy-artist-title = Копировать исполнителя и название
panel-copy-filename = Копировать имя файла
panel-copy-path = Копировать путь
panel-copy-link = Копировать ссылку
panel-open-in-browser = Открыть в браузере
panel-link-missing = Нет веб-страницы
panel-link-failed = Не удалось получить ссылку
plugin-action-run = Запустить
plugin-action-options-waiting = Запрос к плагину
plugin-action-options-none = Нечего выбрать
plugin-action-done = { $action }: готово
plugin-action-failed = { $action }: ошибка
plugin-action-stopped = { $action }: остановлено
plugin-action-show-in-folder = Показать в папке
plugin-action-open-link = Открыть ссылку
plugin-action-by-client = { $action }: запущено MCP-клиентом
shader-pick-missing = { $name } (отсутствует)
shader-pick-custom = Свой

## Shipped shader examples
shader-blurb-plasma = Плывущий цвет, взятый из одних только униформ, поэтому обходится в простой квад.
shader-blurb-trails = Размазывает собственный прошлый кадр, поэтому идёт на экранном проходе.
shader-blurb-sheen = Виньетка и плывущий блик, прозрачное наложение для панели, которая и так что-то рисует.
shader-blurb-shadow = Тень, которую отбрасывают собственный текст и элементы панели, считанные с маски.
shader-blurb-cover = Обложка играющего трека, вписанная в поля поверх заливки её же цветом.
shader-blurb-badge = Обложка как небольшая карточка в углу, со слотом, чтобы её подвинуть.
shader-blurb-lamp = Свет, который следует за курсором и отзывается на клики, прозрачное наложение.
shader-blurb-cube = Каркасный куб, кувыркающийся в псевдотрёхмерном пространстве, нарисованный как добавленный свет.
shader-blurb-bloom = Плывущие шары, засвеченные через второй проход половинного размера, вся цепочка в миниатюре.
shader-blurb-tube = Проигрывает панель под собой заново через изогнутое стекло ЭЛТ, со строчными полосами и всем прочим.

## Go-to modal

goto-placeholder = 1:23, 83 или 1:02:03
goto-nothing-playing = Ничего не играет
goto-target = Перейти к { $time }
goto-unreadable = Не время
goto-hint-before = Нажми
goto-hint-key = Enter
goto-hint-after = чтобы перейти

## Transport strip pieces
seek-item-elapsed = Прошло
seek-item-strip = Полоса
seek-item-ending = Остаток
seek-item-duration = Длительность
info-item-track-no = Номер трека
info-item-title = Название
info-item-duration = Длительность
info-item-next = Далее
info-item-queued = В очереди
info-item-artist-scrobbles = Скробблы исполнителя
info-item-track-scrobbles = Скробблы трека
info-item-output = Вывод
info-item-favourite = Избранное
info-item-rating = Оценка
playback-item-previous = Предыдущий
playback-item-seek-back = Перемотка назад
playback-item-play = Воспроизвести
playback-item-seek-forward = Перемотка вперёд
playback-item-next = Следующий
playback-item-stop = Стоп
playback-item-volume = Громкость
playback-item-loop = Повтор
playback-item-shuffle = Перемешивание
playback-item-continue = Продолжение
playback-item-crossfade = Кроссфейд
playback-item-speed = Скорость
playback-item-random = Случайный
playback-item-stop-after = Стоп после
playback-item-ab-repeat = Повтор A-B
playback-item-favourite = Избранное
playback-item-rating = Оценка
playback-sleep-15 = Стоп через 15 минут
playback-sleep-30 = Стоп через 30 минут
playback-sleep-60 = Стоп через час
playback-sleep-90 = Стоп через 90 минут
playback-sleep-off = Без таймера сна
playback-sleep-off-remaining = Отменить таймер сна (осталось { $minutes } мин)
playback-sleep-tip = Таймер сна
playback-sleep-tip-remaining = Таймер сна, осталось { $minutes } мин
menubar-button-tasks = Кнопка задач
menubar-button-sleep = Кнопка таймера сна
menubar-button-rescan = Кнопка пересканирования
menubar-rescan-tip = Пересканировать папки медиатеки
menubar-stop-scan-tip = Остановить сканирование
menubar-design-mode-tip = Режим дизайна: добавлять, расставлять и убирать панели

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = проиндексировано: { $count }
library-status-unchanged = без изменений: { $count }
library-status-untagged = без тегов: { $count }
library-status-removed = удалено: { $count }
library-status-unreachable = недоступных папок: { $count }
library-status-stopped-early = остановлено досрочно
library-status-updated = обновлено: { $count }
library-status-renamed = переименовано: { $count }
library-status-cleared-vectors = Очищено векторов: { $count }
library-status-cleared-tempos = Очищено измеренных темпов: { $count }
library-status-cleared-listens = Очищено прослушиваний: { $count }
library-error-open = Не удалось открыть базу данных библиотеки: { $reason }
library-locked-waiting = Другая программа использует базу данных библиотеки. Ждём, пока она закончит...
library-locked-gave-up = База данных библиотеки осталась занята другой программой. Перезапустите rox, когда она освободится.
library-error-set-aside = Не удалось отложить базу данных библиотеки: { $reason }
library-damaged-title = Не удаётся прочитать базу данных библиотеки
library-damaged-body = rox не может прочитать базу данных библиотеки. Отложить файл, сохранив его, и собрать библиотеку заново из ваших музыкальных папок? Теги и оценки, сохранённые в файлах, вернутся. Счётчики прослушиваний, история, плейлисты, закладки и анализ, хранившиеся только в базе данных, не вернутся.
library-damaged-yes = Отложить и пересобрать
library-error-genre-merge = Не удалось объединить «{ $source }» с «{ $target }»: { $reason }
library-error-genre-unmerge = Не удалось отменить объединение с «{ $target }»: { $reason }
library-error-clear-vectors = Не удалось очистить векторы: { $reason }
library-error-clear-tempos = Не удалось очистить измеренные темпы: { $reason }
library-error-clear-listens = Не удалось очистить историю прослушиваний: { $reason }
library-error-link = Не удалось связать треки: { $reason }
library-error-unlink = Не удалось разорвать связь треков: { $reason }
library-error-apart = Не удалось обновить дубликаты: { $reason }
library-error-original = Не удалось изменить оригинальную запись: { $reason }
library-error-record-edit = Теги сохранены, но библиотека не смогла их учесть: { $reason }
library-error-record-rename = Файлы переименованы, но библиотека не смогла учесть новые имена: { $reason }
library-error-rate = Не удалось сохранить оценку в библиотеке: { $reason }
library-error-load = Не удалось прочитать библиотеку: { $reason }
library-error-favourite = { $count ->
    [one] Не удалось сохранить избранное: { $reason }
    [few] Не удалось сохранить избранное: { $reason }
    [many] Не удалось сохранить избранное: { $reason }
   *[other] Не удалось сохранить избранное: { $reason }
}
library-error-bookmark-save = Не удалось сохранить закладку: { $reason }
library-error-bookmark-remove = { $count ->
    [one] Не удалось удалить закладку: { $reason }
    [few] Не удалось удалить закладки: { $reason }
    [many] Не удалось удалить закладки: { $reason }
   *[other] Не удалось удалить закладки: { $reason }
}
library-error-playlist-create = Не удалось создать «{ $name }»: { $reason }
library-error-playlist-rename = Не удалось переименовать плейлист в «{ $name }»: { $reason }
library-error-playlist-rules = Не удалось сохранить правила плейлиста: { $reason }
library-error-playlist-delete = Не удалось удалить плейлист: { $reason }
library-error-playlist-add = { $count ->
    [one] Не удалось добавить { $count } трек в «{ $name }»: { $reason }
    [few] Не удалось добавить { $count } трека в «{ $name }»: { $reason }
    [many] Не удалось добавить { $count } треков в «{ $name }»: { $reason }
   *[other] Не удалось добавить { $count } трека в «{ $name }»: { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] Не удалось добавить { $count } трек в плейлист: { $reason }
    [few] Не удалось добавить { $count } трека в плейлист: { $reason }
    [many] Не удалось добавить { $count } треков в плейлист: { $reason }
   *[other] Не удалось добавить { $count } трека в плейлист: { $reason }
}
library-error-playlist-place = Треки добавлены в «{ $name }», но не туда, куда их перетащили: { $reason }
library-error-playlist-place-unnamed = Треки добавлены, но не туда, куда их перетащили: { $reason }
library-error-playlist-move = Не удалось переместить треки в плейлисте: { $reason }
library-error-playlist-remove = { $count ->
    [one] Не удалось убрать { $count } трек из плейлиста: { $reason }
    [few] Не удалось убрать { $count } трека из плейлиста: { $reason }
    [many] Не удалось убрать { $count } треков из плейлиста: { $reason }
   *[other] Не удалось убрать { $count } трека из плейлиста: { $reason }
}
library-error-playlist-import = Не удалось импортировать «{ $name }»: { $reason }
library-error-playlist-undo = Не удалось отменить изменение плейлиста: { $reason }
library-error-playlist-redo = Не удалось повторить изменение плейлиста: { $reason }
library-error-playlist-folder-create = Не удалось создать папку «{ $name }»: { $reason }
library-error-playlist-folder-rename = Не удалось переименовать папку в «{ $name }»: { $reason }
library-error-playlist-folder-delete = Не удалось удалить папку: { $reason }
library-error-playlist-folder-file = Не удалось переместить в папку: { $reason }
library-error-station-save = { $count ->
    [one] Не удалось сохранить { $count } станцию: { $reason }
    [few] Не удалось сохранить { $count } станции: { $reason }
    [many] Не удалось сохранить { $count } станций: { $reason }
   *[other] Не удалось сохранить { $count } станции: { $reason }
}
library-error-station-remove = { $count ->
    [one] Не удалось удалить { $count } станцию: { $reason }
    [few] Не удалось удалить { $count } станции: { $reason }
    [many] Не удалось удалить { $count } станций: { $reason }
   *[other] Не удалось удалить { $count } станции: { $reason }
}
library-reason-disk-full = диск заполнен
library-reason-read-only = в папку библиотеки нельзя записать
library-reason-damaged = файл библиотеки повреждён
library-reason-busy = библиотека была занята
library-error-repeated = { $line } ({ $count ->
    [one] { $count } раз
    [few] { $count } раза
    [many] { $count } раз
   *[other] { $count } раза
})
player-error-device-lost = аудиовывод: устройство потеряно
player-error-output = аудиовывод: { $reason }
player-error-output-stuck = Аудиовывод не отвечал { $secs } с. Проверьте звуковое устройство и снова запустите воспроизведение.
sources-error-no-server = сервер не настроен
sources-error-sync-running = синхронизация уже идёт
lastfm-auth-needs-key = сначала введите ключ API и секрет
plugin-radio-empty = радио вернуло пустой ответ
job-nothing-to-measure = измерять больше нечего
job-nothing-decodable = нечего декодировать
job-nothing-to-romanize = романизировать больше нечего
discord-unknown-track = Неизвестный трек
discord-unknown-artist = Неизвестный исполнитель
discord-button-lastfm = Открыть на Last.fm
discord-button-youtube = Искать на YouTube
settings-library-acoustic-extractor-installed = Встроенный не требует загрузки и описывает тембр и ритм. { $model } слышит больше, и именно эту модель предлагает страница «ML-модели». При переключении медиатека описывается заново новой моделью
settings-library-acoustic-extractor-none = Встроенный не требует загрузки и описывает тембр и ритм. Ни одна модель не установлена, так что переключаться пока не на что: скачайте { $model } или выберите свой файл весов на странице «ML-модели»
settings-library-watch-over-limit = Выключено: эта медиатека занимает { $dirs } папок, и каждой нужно одно файловое наблюдение Linux. Это больше, чем { $limit }, которые приложение берёт из общего бюджета системы. Пересканируйте вручную, чтобы внести изменения
settings-storage-vectors-known = { $model }, { $dim } значений на трек. Очистка вернёт место, а чтобы получить описания снова, понадобится полный проход по медиатеке
settings-storage-vectors-orphaned = { $dim } значений на трек, от модели, которую rox не пишет. Очистка ничего не отнимет.
settings-mlmodels-custom-description = { $path }. { $dim } значений на трек, хранятся под { $id }, поэтому его векторы никогда не смешиваются с векторами каталога

## Custom button states

button-state-playback = Воспроизведение
button-state-playback-playing = Играет
button-state-playback-paused = На паузе
button-state-repeat = Повтор
button-state-repeat-off = Выкл
button-state-repeat-all = Очередь
button-state-repeat-one = Трек
button-state-shuffle = Порядок перемешивания
button-state-shuffle-random = Случайный
button-state-shuffle-similar = Похожие
button-state-shuffle-albums = Альбомы
button-state-keep-groupings = Не разделять группировки
button-state-keep-groupings-off = Выкл
button-state-keep-groupings-on = Вкл
button-state-shuffling = Перемешивание
button-state-shuffling-on = Вкл
button-state-shuffling-off = Выкл
button-state-mute = Выключить звук
button-state-mute-muted = Без звука
button-state-mute-unmuted = Со звуком
button-state-stop-after = Стоп после трека
button-state-stop-after-armed = Взведено
button-state-stop-after-off = Выкл
button-state-ab-repeat = Повтор A-B
button-state-ab-repeat-off = Меток нет
button-state-ab-repeat-a-set = A отмечена
button-state-ab-repeat-looping = Повторяется
button-state-continuation = Продолжать играть
button-state-continuation-off = Выкл
button-state-continuation-continue = Дальше по списку
button-state-continuation-weighted = Сначала ни разу не слушанное
button-state-stop = Стоп
button-state-stop-active = Что-то загружено
button-state-stop-idle = Ничего не загружено
button-state-crossfade = Кроссфейд
button-state-crossfade-off = Выкл
button-state-crossfade-on = Вкл
button-state-crossfade-albums = Кроссфейд внутри альбомов
button-state-crossfade-albums-off = Выкл
button-state-crossfade-albums-on = Вкл
button-state-speed = Скорость
button-state-speed-normal = Обычная
button-state-speed-changed = Изменена
button-state-speed-at = Выбранная скорость
button-state-speed-at-inactive = Выкл
button-state-speed-at-active = Вкл
button-state-keep-pitch = Сохранять высоту тона
button-state-keep-pitch-off = Выкл
button-state-keep-pitch-on = Вкл
button-state-pitch = Высота тона
button-state-pitch-normal = Обычная
button-state-pitch-changed = Сдвинута
button-state-sleep = Таймер сна
button-state-sleep-armed = Взведено
button-state-sleep-off = Выкл
button-state-eq = Эквалайзер
button-state-eq-on = Вкл
button-state-eq-off = Выкл
button-state-exclusive-output = Монопольный вывод
button-state-exclusive-output-on = Вкл
button-state-exclusive-output-off = Выкл
button-state-replaygain = ReplayGain
button-state-replaygain-off = Выкл
button-state-replaygain-track = Трек
button-state-replaygain-album = Альбом

button-state-theme = Тема
button-state-theme-dark = Тёмная
button-state-theme-light = Светлая
button-state-design-mode = Режим дизайна
button-state-design-mode-on = Вкл
button-state-design-mode-off = Выкл
button-state-resize-lock = Запрет изменения размера панелей
button-state-resize-lock-locked = Заблокировано
button-state-resize-lock-unlocked = Разблокировано
button-state-menubar = Строка меню
button-state-menubar-shown = Показана
button-state-menubar-hidden = Скрыта
button-state-decorations = Оформление окон ОС
button-state-decorations-on = Вкл
button-state-decorations-off = Выкл
button-state-art-theming = Окраска по треку
button-state-art-theming-on = Вкл
button-state-art-theming-off = Выкл
button-state-quit-to-tray = Оставаться в трее
button-state-quit-to-tray-on = Вкл
button-state-quit-to-tray-off = Выкл
button-state-double-size = Двойной размер
button-state-double-size-on = Вкл
button-state-double-size-off = Выкл
button-state-seams = Швы панелей
button-state-seams-on = Вкл
button-state-seams-off = Выкл
button-state-readings = Чтения имён
button-state-readings-on = Вкл
button-state-readings-off = Выкл
button-state-scrobbling = Скробблинг
button-state-scrobbling-on = Вкл
button-state-scrobbling-off = Выкл
button-state-discord = Статус в Discord
button-state-discord-on = Вкл
button-state-discord-off = Выкл
button-state-broadcast = Вещание на Icecast
button-state-broadcast-on = Вкл
button-state-broadcast-off = Выкл
button-state-capture = Запись песен
button-state-capture-on = Вкл
button-state-capture-off = Выкл
button-state-favourite = Избранное
button-state-favourite-on = Избранное
button-state-favourite-half = В избранном с одной стороны
button-state-favourite-off = Не в избранном
button-state-favourite-none = Отмечать нечего
button-state-mini = Мини-макет
button-state-mini-mini = Мини
button-state-mini-primary = Основной
button-state-layout = Макет
button-state-layout-inactive = Не показан
button-state-layout-active = Показан
button-state-layout-missing = Отсутствует
button-state-view = Вид/вкладка
button-state-view-inactive = Не показан
button-state-view-active = Показан
button-state-watch-folders = Следить за папками
button-state-watch-folders-on = Вкл
button-state-watch-folders-off = Выкл
button-state-post-shader = Шейдер наложения
button-state-post-shader-on = Вкл
button-state-post-shader-off = Выкл
button-state-backdrop-shader = Шейдер подложки
button-state-backdrop-shader-on = Вкл
button-state-backdrop-shader-off = Выкл
button-state-backdrop-all-windows = Подложка во всех окнах
button-state-backdrop-all-windows-on = Вкл
button-state-backdrop-all-windows-off = Выкл
button-state-milkdrop-backdrop = Подложка Milkdrop
button-state-milkdrop-backdrop-on = Вкл
button-state-milkdrop-backdrop-off = Выкл
button-state-milkdrop-hard-cuts = Резкие переходы Milkdrop
button-state-milkdrop-hard-cuts-on = Вкл
button-state-milkdrop-hard-cuts-off = Выкл
button-state-milkdrop-lock = Закрепление пресета Milkdrop
button-state-milkdrop-lock-locked = Закреплён
button-state-milkdrop-lock-unlocked = Не закреплён

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Свои кнопки
panel-title-custom-controls = Свои кнопки
panel-controls-unconfigured = Ещё не настроено

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Кнопки
button-editor-section-layout = Макет
    .description = Кнопки на полосе, по порядку. Каждая кнопка сначала лежит в лотке ниже, а если перетащить её обратно вниз, она уйдёт с полосы, но не удалится.
button-editor-add = Добавить кнопку
button-editor-empty = Кнопок пока нет. Добавьте одну и выберите, что она делает.
button-editor-unnamed = Нет команды
button-editor-action = Команда
    .description = Что делает щелчок по этой кнопке.
button-editor-action-none = Выберите команду
button-editor-action-search = Поиск команд
button-editor-action-empty = Нет совпадений
button-editor-layout = Макет
    .description = Макет, на который переключает щелчок. Щелчок, пока он показан, возвращает к основному макету.
button-editor-layout-none = Выберите макет
button-layout-leave = Выйти из { $name }
button-layout-missing = В этом рабочем пространстве нет макета { $name }
button-layout-unset = Макет ещё не выбран
controls-show-as = Показывать как
    .description = Ряд значков или список с названием и состоянием в каждой строке
controls-show-as-list = Список
controls-show-as-row = Ряд
controls-slider-speed = Ползунок скорости
controls-slider-pitch = Ползунок высоты тона
controls-slider-volume = Ползунок громкости
button-editor-view = Вид/вкладка
    .description = Что показывает щелчок. Сначала ищется вид навигации с этим названием, затем панель во вкладке, ящике, всплывающей панели или слайде.
button-editor-view-none = Выберите вид или вкладку
button-editor-jump-view-description = Вид или вкладка, которые откроются перед переходом, чтобы играющий трек появился там. Без выбора переходят все списки окна, а остальное не меняется.
button-editor-jump-view-none = Оставить текущий вид
button-view-missing = В этом окне нет ничего с названием { $name }
button-editor-speed = Скорость
    .description = Скорость воспроизведения после щелчка.
button-editor-speed-none = Выберите скорость
button-editor-plugin-action = Действие плагина
    .description = Какое действие плагина выполняет щелчок. Действие для трека применяется к играющему треку
button-editor-plugin-action-none = Выберите действие
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = Ни один запущенный плагин не предлагает { $name }
plugin-button-needs-track = Для «{ $action }» должен играть трек этого плагина
button-editor-state = Следит за
    .description = Состояние плеера, за которым следуют значок, цвет и подсказка этой кнопки.
button-editor-state-none = Ничего
button-editor-case-always = Всегда
button-editor-preview = Предпросмотр
button-editor-icon = Значок
button-editor-color = Цвет
button-editor-tip = Подсказка
button-editor-tip-placeholder = Что показать при наведении

## Dock chrome
dock-empty-tab = Пустая вкладка
dock-unnamed = Без названия
dock-tiles = Плитки
dock-zoom-in = Приблизить
dock-zoom-out = Отдалить
dock-collapse = Свернуть
dock-expand = Развернуть

## Shader picker notes
shader-note-empty = Выберите пример для начала или укажите rox файл .wgsl с фрагментной стадией, определяющей fs_user(uv)
shader-note-missing = { $name } больше нет среди шейдеров этого рабочего пространства, поэтому ничего не рисуется. Выберите здесь что-то другое, и у панели появится собственный источник.
shader-note-shared = Общий для всего рабочего пространства. Правка обновит каждую поверхность, которая его использует.
shader-note-file = { $path }. Ваши сохранения перезагружаются прямо во время рисования, а исходник хранится внутри макетов и наборов, так что он работает и на машине, где этого файла никогда не было.
shader-note-custom = Этот источник хранится внутри своего макета или набора, файла за ним нет. «Править как файл» запишет его наружу и подхватит ваши сохранения.

## Panel pages and shared sides
panel-page-layout = Макет
panel-page-view = Вид
panel-page-content = Содержимое
panel-page-source = Источник
panel-page-bindings = Привязки
panel-page-emitters = Эмиттеры
panel-page-forces = Силы
panel-page-scene = Сцена
side-left = Слева
side-right = Справа
genre-face-mosaic = Мозаика
genre-face-tinted = Тонированная
genre-face-gradient = Градиент
genre-face-color = Цвет

## Library panel
panel-title-library = Медиатека
library-play = Воспроизвести
library-play-album = Воспроизвести альбом
library-play-group = Воспроизвести группу
library-play-tracks = Воспроизвести треки: { $count }
library-play-similar = Воспроизвести похожее
library-filter-by-album = Фильтр по альбому
library-filter-by-artist = Фильтр по исполнителю
library-jump-to-playing = Перейти к играющему
library-menu-display = Отображение
library-collapse-all = Свернуть всё
library-expand-all = Развернуть всё
library-disc = Диск { $number }
album-page-missing = Нет в библиотеке
album-page-no-album = Без альбома
album-page-shuffle = Перемешивание
genre-page-years-all = Показать все годы
genre-page-years = с { $from } по { $to }
genre-page-through-years = Воспроизвести по годам
genre-page-undated = Треков без года: { $count }
genre-page-more = Показать больше
genre-page-fewer = Показать меньше
genre-page-related = Похожие жанры
genre-page-empty = В медиатеке нет треков этого жанра.
genre-page-queue-some = Добавить в очередь { $count } из { $total }
library-empty-title = Откройте папку с музыкой
library-empty-note = Она попадёт в медиатеку при сканировании (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = В папках медиатеки музыки не нашлось. Нажмите, чтобы добавить другую папку
library-unopened-title = Не удалось открыть библиотеку
library-unopened-reason = Причина: { $reason }
library-unopened-note = Перезапустите rox, чтобы попробовать снова. Ошибка записана и в журнал
library-selection-empty = Ничего не выбрано
library-selection-empty-note = Выберите альбом, исполнителя или жанр, чтобы увидеть здесь их треки
library-wait-loading = Загрузка медиатеки
library-wait-listing = Поиск музыкальных файлов
library-wait-reading = Прочитано файлов: { $done } из { $total }
library-wait-stopping = Остановка сканирования
library-headers = Заголовки
    .description = Заголовки над каждой группой треков; сортировка переставляет группы целиком
library-group-by = Группировать по
    .description = По чему заголовки группируют треки
library-header-row = Строка заголовка
    .description = Что показывает однострочный заголовок, слева направо; распорка или разделитель разводит стороны
library-header-lines = Строки заголовка
    .description = Строки блока сверху вниз; пустая строка выпадает
library-follow-description = Прокручивать к играющей строке при каждой смене трека
library-select-description = Выделять играющую строку и прокручивать к ней при каждой смене трека. Сразу после того как вы прокрутили список, только выделять
library-resume-description = Прокручивать обратно к играющей строке, когда вы перестали листать
library-smooth-description = Плавно доезжать до строки, а не прыгать
library-columns = Столбцы
    .description = Какие столбцы показывать; перетаскивайте заголовки в панели, чтобы менять их порядок и ширину
column-group-basics = Основное
column-group-sort-names = Имена для сортировки
column-group-release = Релиз
column-group-classical = Классика
column-group-credits = Участники
column-group-file = Файл
column-group-stats = Статистика
column-group-online = Онлайн
column-group-custom = Другие теги
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Заголовки столбцов
    .description = Строка сортируемых заголовков над списком; если её скрыть, столбцы сохранят порядок и ширину
library-column-rename = Переименовать...
library-column-rename-reset = Сбросить название
library-column-rename-name = Заголовок
library-column-rename-note = Показывается вместо встроенного заголовка; пустое поле возвращает его, а один пробел оставляет заголовок пустым
library-column-rename-window-title = rox - Переименовать: { $column }
library-column-fill = Заполнять ширину
library-sort-on-click = Сортировка по клику
    .description = Сортирует по клику в любом месте заголовка, а не по значку; для перестановки столбца теперь нужен Alt и перетаскивание
library-group-search-results = Группировать результаты поиска
    .description = Сохраняет текущие заголовки групп во время поиска; отключите, чтобы показывать найденные треки плоским списком
library-compact-plays = Компактные прослушивания
    .description = Столбец прослушиваний как небольшое число с чёрточкой рядом
source-icon = Значок источника
    .description = Показывать после названия значок плагина или сервера, с которого взят трек. У локальных файлов значка нет
library-line-height = Высота строки заголовка
    .description = Одна строка заголовка; блок и его обложка растут вместе с ней, независимо от строк треков
library-text-size = Размер текста
    .description = Текст строк заголовка, независимо от высоты строки, так что обложка растёт сама по себе
library-flush-background = Фон заподлицо
    .description = Рисовать заголовки на фоне списка, а не на приподнятом оттенке; окраска по треку меняет их вместе
library-gap-above = Зазор сверху
    .description = Отрезается от верха блока; сквозь него виден список, а строки поджимаются, чтобы поместиться
library-gap-below = Зазор снизу
    .description = То же самое под блоком, перед его треками
library-section-rows = Строки
library-row-height = Высота строки
    .description = Строки треков; текст следует за ними, и оба масштабируются со шрифтом приложения
library-row-spacing = Интервал строк
    .description = Дополнительная высота каждой строки; воздух без укрупнения текста
library-stripes = Чередующаяся подсветка
    .description = Подкрашивать каждую вторую строку трека, чтобы длинный список читался
library-row-borders = Границы строк
    .description = Волосяная линия под каждой строкой трека
library-art-description = Плитка развёрнутых заголовков: обложка, портрет исполнителя или оформление жанра. Она высотой с заголовок, поэтому её размер задают строки заголовка на странице Макет и высота строки заголовка
library-art-rounding = Скругление обложки
    .description = Скруглить углы обложки
library-art-position = Положение обложки
    .description = С какой стороны блока размещается плитка развёрнутых заголовков
library-art-margin = Отступ обложки
    .description = Вписать плитку высотой со строки заголовка; их высоту задаёт высота строки заголовка
library-circular-portraits = Круглые портреты
    .description = При группировке по исполнителю скруглять плитки до полного круга, минуя регулятор скругления
library-genre-face = Оформление жанра
    .description = При группировке по жанру плитка показывает обложки, обложки в цвете жанра или цветную карточку под геометрией
library-preset-compact = Компактный
library-preset-showcase = Витрина
library-preset-dj = DJ
library-preset-tagging = Теги
library-preset-audiophile = Аудиофил

## Stations panel

stations-title = Радиостанции
stations-play = Воспроизвести
stations-play-count = Воспроизвести станции: { $count }
stations-remove = Удалить
stations-remove-count = Удалить станции: { $count }
stations-remove-title = { $count ->
    [one] Удалить { $count } станцию?
    [few] Удалить { $count } станции?
    [many] Удалить { $count } станций?
   *[other] Удалить { $count } станции?
}
stations-remove-body = { $count ->
    [one] Станция уходит из медиатеки, пока вы снова не добавите её адрес.
    [few] Станции уходят из медиатеки, пока вы снова не добавите их адреса.
    [many] Станции уходят из медиатеки, пока вы снова не добавите их адреса.
   *[other] Станции уходят из медиатеки, пока вы снова не добавите их адреса.
}
stations-find = Найти станции...
stations-manage = Управление станциями...
stations-import = Импортировать станции...
stations-import-empty = В этом файле нет ни одного URL потока
stations-not-a-stream = Станции играют по http или https; это не URL потока
stations-checking = Проверка потока
stations-is-hls = Это список сегментов HLS; rox играет один непрерывный поток
stations-is-a-playlist = Это список станций; откройте его через Импортировать станции
stations-not-audio = Этот URL отвечает { $kind }, а не аудио
stations-added-unchecked = Добавлена без проверки: поток не ответил ({ $reason })
stations-empty-title = Станций пока нет
stations-empty = Найдите станцию в каталоге или ведите свой список в настройках.
stations-on-air = В эфире
stations-clocks = Время на этом треке и на этой станции
stations-homepage = Открыть сайт
stations-copy-url = Копировать URL потока
stations-copy-url-count = Копировать URL потоков: { $count }

## Station directory

directory-window-title = Каталог радиостанций
directory-placeholder = Найти станции на radio-browser.info
directory-search = Искать в каталоге
directory-add = Добавить
directory-add-play = Добавить и воспроизвести
directory-added = Уже в ваших станциях
directory-searching = Поиск на radio-browser.info
directory-none = На radio-browser.info ничего не найдено по запросу «{ $text }»
directory-failed = radio-browser.info не ответил: { $reason }
directory-bitrate = { $kbps } кбит/с

## Album grid panel
panel-title-album-grid = Сетка альбомов
grid-menu-scroll = Прокрутка
order-key-artist = Исполнитель
order-key-album = Альбом
order-key-track-number = Номер трека
order-key-release-date = Дата выхода
order-key-added = Дата добавления
order-key-last-played = Последнее прослушивание
order-key-modified = Дата изменения
order-key-intake = Дата поступления
order-key-plays = Прослушивания
order-key-rating = Оценка
order-key-length = Длительность
order-key-tracks = Треки
order-key-albums = Альбомы
order-key-file-name = Имя файла
order-then = { $first }, затем { $second }
order-section = Сортировка
order-sort-by = Сортировать по
    .description = Порядок, в котором панель показывает элементы; под заголовками это порядок групп
order-sort-groups-by = Сортировать группы по
order-sort-tracks-by = Сортировать треки по
order-first-in-list = Первые в списке
order-settings = Настройки сортировки
order-reset = Сбросить сортировку
order-turn-tip = Обратить порядок
order-pick-tip = Выбрать сортировку
order-saved = Сохранённые сортировки
order-as-listed = Как в списке
order-fields = Поля
order-apply-note = «Применить ко всем» в Настройки > Медиатека записывает сортировку в каждую панель с таким же списком, как у этой, включая эту. Запись делается один раз, и дальше у каждой панели своя сортировка.
order-kind-tracks = Треки
order-kind-albums = Альбомы
order-kind-artists = Исполнители
order-kind-genres = Жанры
order-kind-years = Годы
order-kind-original-years = Годы оригинала
order-kind-composers = Композиторы
order-kind-release-type = Типы релизов
order-kind-label = Лейблы
order-kind-media = Носители
order-kind-release-country = Страны выпуска
order-kind-work = Произведения
order-kind-grouping = Группировки
order-kind-conductor = Дирижёры
order-kind-lyricist = Авторы текста
order-kind-arranger = Аранжировщики
order-kind-remixer = Ремиксеры
order-saved-intro = Сохранённая здесь сортировка появляется во всех списках сортировки своего вида. Панель, которая её берёт, хранит собственную копию, поэтому изменение или удаление сохранённой сортировки не меняет ни одной панели. Сортировку вручную каждая панель, отсортированная по ней, читает отсюда, поэтому изменение видно во всех.
order-saved-none = Нет сохранённых сортировок
order-new = Новая сортировка
order-editing = Изменение: { $name }
order-start-from = Взять за основу
order-unused = Не используются
order-ascending = По возрастанию
order-descending = По убыванию
order-name = Название
order-apply-all = Применить ко всем
order-apply-title = Применить «{ $order }» ко всем?
order-apply-body = Сортировка будет записана в каждую панель, у которой есть список этого вида, в том числе в сохранённых макетах. Панель «Медиатека» хранит сортировку для каждого вида списка, который может показать, поэтому её получит каждая такая панель. Прежние сортировки этих панелей для этого вида не сохранятся.
order-apply-kind = Список: { $kind }
order-apply-open = Панелей на экране: { $count }
order-apply-stored = Панелей в неоткрытых макетах: { $count }
order-apply-none = Ни на экране, ни в макетах нет панели со списком этого вида
order-delete-body = Это удалит сохранённую сортировку, а все панели останутся как есть.
order-delete-by-hand-body = Это удалит сортировку и имена в ней. Каждая панель, отсортированная по ней, вернётся к сортировке по имени.
order-by-hand = Вручную
order-by-fields = По полям
order-by-hand-names = { $count ->
    [one] { $count } имя
    [few] { $count } имени
    [many] { $count } имён
   *[other] { $count } имени
}
order-by-hand-intro = Отсортируйте панель «Исполнители» по этой сортировке, затем перетащите исполнителя на другого, чтобы поставить его на это место. Исполнители без места идут следом по имени.
order-by-hand-hint = Перетащите исполнителя на другого, чтобы поставить его на это место
order-by-hand-missing = Нет в медиатеке
order-by-hand-take-out = Убрать из «{ $order }»
order-button = Кнопка сортировки
    .description = Показывать кнопку сортировки в шапке панели; сортировка действует в любом случае
grid-letter-rail = Полоса перехода
    .description = Инициалы, годы или звёзды вдоль края стены, смотря по сортировке; клик переходит к началу метки
grid-vertical-scroll = Вертикальная прокрутка
grid-horizontal-scroll = Горизонтальная прокрутка
grid-jump-to-playing = Перейти к играющему
grid-library-empty = Медиатека пуста
grid-play-albums = Воспроизвести альбомы: { $count }
grid-vertical-layout = Вертикальный макет
    .description = Прокручивать стену вверх и вниз, строками по ширине; если выключено, прокрутка идёт влево и вправо, столбцами по высоте
grid-follow-description = Прокручивать к играющему альбому при каждой смене трека
grid-select-description = Выделять играющий альбом и прокручивать к нему при каждой смене трека, чтобы список, следующий за выделением, показывал его. Сразу после того как вы прокрутили сетку, только выделять
grid-resume-description = Возвращаться к играющему альбому, когда вы перестали листать
grid-smooth-description = Плавно доезжать до альбома, а не прыгать
grid-section-dimming = Затемнение
grid-section-tiles = Плитки
grid-dim-while-playing = Затемнять при воспроизведении
    .description = Гасить все обложки, кроме играющего альбома; наведение снова зажигает плитку
grid-dim-amount = Сила затемнения
    .description = Насколько гаснут остальные обложки; 100% скрывает их
grid-desaturate = Обесцвечивать при воспроизведении
    .description = Сводить все обложки, кроме играющего альбома, в оттенки серого; наведение возвращает плитке цвет
grid-animated = Воспроизводит анимированную обложку альбома под указателем или выбранного альбома из его папки, например cover.gif, cover.webp или cover.mp4
grid-always = Всегда
    .description = Держать обложки притушенными, даже когда ничего не играет; в полную силу видна только плитка под курсором
grid-show-titles = Показывать подписи
    .description = Печатать альбом и исполнителя под каждой обложкой, а не только при наведении
grid-source-icon-description = Показывать после названия значок плагина или сервера, с которого взят альбом. У локальных альбомов и альбомов из нескольких источников значка нет
grid-title-alignment = Выравнивание подписей
    .description = Выровнять подписи под их обложками
grid-tile-size = Размер плитки
    .description = Длинная сторона плиток с обложками; столбцы делят ширину панели поровну
grid-gap = Зазор
    .description = Место между обложками; ноль укладывает их вплотную
grid-art-rounding-description = Скруглить углы каждой обложки; 100% даёт круг
grid-preset-spotlight = Прожектор
grid-preset-compact = Компактно
grid-preset-browse = Обзор
grid-preset-shelf = Полка
grid-preset-new-arrivals = Новинки

## Settings: sidebar pages
settings-window-title = rox - Настройки
settings-page-appearance = Внешний вид
settings-page-application = Приложение
settings-page-audio = Звук
settings-page-integrations = Интеграции
settings-page-keymap = Клавиши
settings-page-layout = Макет
settings-page-library = Медиатека
settings-page-mcp = MCP
settings-page-playback = Воспроизведение
settings-page-plugins = Плагины
settings-page-providers = Провайдеры
settings-page-radio = Радио
settings-page-renderers = Рендереры
settings-page-shader = Шейдер
settings-page-storage = Хранилище
settings-page-workspace = Рабочее пространство

## Settings: appearance
settings-appearance-backdrop-all-windows = Все окна
    .description = Подкладывать подложку и под дочерние окна: настройки, редакторы, диалоги, отделённые панели. Если выключить, подложка и прозрачность останутся у окон рабочего пространства
settings-appearance-backdrop-strength = Сила подложки
    .description = Насколько сильно за ними проступает подложка из обложки
settings-appearance-milkdrop-beat-sensitivity = Чувствительность к биту
    .description = Насколько охотно projectM считает что-то битом. Тихому миксу нужно больше, чем громкому
settings-appearance-milkdrop-color = Цвета
    .description = Пресет оставляет цвета файла. Палитра перекрашивает их в акцент и подсветку темы, а при теме по треку и в цвета обложки. Обложка перекрашивает их в цвета играющей обложки, независимо от темы по треку
settings-appearance-milkdrop-duration = Длительность пресета
    .description = Сколько держится пресет, прежде чем придёт следующий
settings-appearance-milkdrop-enabled = Подложка Milkdrop
    .description = Крутить визуализацию Milkdrop позади всего приложения, пока играет музыка
settings-appearance-milkdrop-error-title = Подложка Milkdrop не смогла запуститься
settings-appearance-milkdrop-fade-duration = Длительность затухания
    .description = Сколько длится затухание: на выходе при паузе или остановке и на входе при воспроизведении
settings-appearance-milkdrop-flip-horizontal = Отразить по горизонтали
    .description = Зеркалит визуал слева направо
settings-appearance-milkdrop-flip-vertical = Отразить по вертикали
    .description = Зеркалит визуал сверху вниз
settings-appearance-milkdrop-fps = Предельная частота кадров
    .description = К чему стремится поток отрисовки. 30 вдвое снижает цену обратного чтения каждого кадра, а размытому фону редко нужно больше
settings-appearance-milkdrop-ground = Фон
    .description = Тема кладёт картинку на фон темы, а на светлой теме печатает, как краской. Тёмный оставляет тёмный фон пресета при любой теме
settings-appearance-milkdrop-hard-cuts = Резкие переходы
    .description = Достаточно громкий бит переключает на следующий пресет сразу
settings-appearance-milkdrop-idle = В простое
    .description = Что делает визуализация, пока воспроизведение на паузе или остановлено. Держать оставляет последний кадр за приложением. Затухать уводит его к фону обложки и возвращает при воспроизведении
settings-appearance-milkdrop-locked = Закрепить пресет
    .description = Оставаться на текущем пресете между треками и перезапусками
settings-appearance-milkdrop-preset = Пресет
    .description = Какой пресет показывает подложка. Работает без воспроизведения и возвращается после перезапуска
settings-appearance-milkdrop-rotation = Ротация
    .description = Какие пресеты перебирают «Далее», «Назад» и смена по таймеру
settings-appearance-milkdrop-scale = Масштаб рендера
    .description = Какую долю разрешения окна рендерит визуализация. Меньше стоит дешевле; такой мягкой подложке редко нужно больше
settings-appearance-milkdrop-strength = Сила
    .description = Насколько далеко визуализация проступает поверх размытой обложки
settings-appearance-renderer-all-windows = Все окна
    .description = Рисовать и за отделёнными панелями, настройками и диалогами. Каждое окно запускает свою копию рендерера, и каждая копия обходится так же, как первая
settings-appearance-renderer-enabled = Подложка рендерера
    .description = Пусть рендерер рисует позади всего приложения. Пока подложка видна, окно перерисовывает каждый кадр, как с подложкой Milkdrop
settings-appearance-renderer-renderer = Рендерер
    .description = Программа, которая рисует подложку
settings-appearance-renderer-strength = Сила
    .description = Насколько сильно картинка рендерера перекрывает подложку с обложкой
settings-appearance-border = Граница
    .description = Линия по краю каждой панели в цвете роли «Граница»; сторона с нулём не рисуется
settings-appearance-chrome-side = Сторона кнопок окна
    .description = С какого края собственного заголовка rox стоят кнопки; рисуется там, где композитор не оформляет окно, и на дочерних окнах без рамки
settings-appearance-chrome-side-left = Слева
settings-appearance-chrome-side-right = Справа
settings-appearance-chrome-style = Стиль кнопок окна
    .description = Как рисуются кнопки на собственном заголовке rox; рисуется там, где композитор не оформляет окно, и на дочерних окнах без рамки
settings-appearance-cjk-fonts-note = Для японского, китайского и корейского текста в вашей библиотеке по очереди перебираются все установленные шрифты. Из-за этого прокрутка тормозит, а текст рисуется запасным шрифтом. Установите статические шрифты Noto Sans CJK: noto-fonts-cjk-sans-static в NixOS, google-noto-sans-cjk-fonts в Fedora, noto-fonts-cjk в Arch, fonts-noto-cjk в Debian.
settings-appearance-cjk-fonts-title = Нет шрифта CJK обычного начертания
settings-appearance-colors-locked-note = Окраска по треку включена, поэтому цвета задаёт играющий трек, и экспорт сохраняет именно их. Выключите её выше, чтобы править цвета вручную
settings-appearance-design-mode = Режим дизайна
    .description = Добавлять, перемещать и убирать панели в окне. Если выключить, макет заперт; страница «Макет» по-прежнему его правит
    .keywords = правка макет перестановка блокировка
settings-appearance-font = Шрифт
    .description = Гарнитура для всего приложения; панель может переопределить её в своих настройках
settings-appearance-display-font = Шрифт заголовков
    .description = Гарнитура для крупных заголовков и чисел, как в Хронологии
    .keywords = гарнитура шрифт текст
settings-appearance-font-size = Размер шрифта
    .description = Базовый размер текста, от которого масштабируется текст каждой панели; элементы и значки держат свой размер
settings-appearance-hide-menubar = Скрывать строку меню
    .description = Скрывать строку меню и показывать её над доком, пока зажат Alt. Двойное нажатие Alt оставляет её на экране
settings-appearance-library-totals = Итоги медиатеки
    .description = Что строка меню показывает о медиатеке. Это можно изменить и правым щелчком по числу
settings-appearance-inverse-from-dark = Инверсия из тёмной темы
settings-appearance-inverse-from-light = Инверсия из светлой темы
settings-appearance-keep-theme = Держать тему
    .description = Держать активную тему, даже когда яркость обложки перевернула бы её; окраска по треку всё равно подкрашивает цвет
settings-appearance-margin = Внешний отступ
    .description = Втянуть каждую панель внутрь её ячейки; панель может переопределить это в своих настройках
settings-appearance-os-decorations = Оформление окон ОС
    .description = Заголовок и рамки от ОС на основных окнах; если выключить, остаются кнопки окна и панели с областью перетаскивания
settings-appearance-window-background = Фон окна
    .description = Что находится за подложкой и поверхностями: цвет темы, рабочий стол или размытый рабочий стол. Насколько он виден, решают непрозрачность поверхности и сила подложки. Там, где система не умеет размывать, матовый выглядит как прозрачный
settings-appearance-window-background-clear = Прозрачный
settings-appearance-window-background-frosted = Матовый
settings-appearance-window-background-solid = Сплошной
settings-appearance-window-rounding = Скругление окон
    .description = Скруглить углы всех окон, рамку которых рисует rox; углы у края экрана остаются прямыми
settings-appearance-toast-place = Положение уведомлений
    .description = Где в окне появляются сообщения rox
settings-appearance-bare-child-windows = Дочерние окна без рамки
    .description = При выключенном оформлении ОС настройки, редакторы и вынесенные панели тоже теряют рамку ОС и рисуют собственный заголовок rox; рамка изменения размера действует и на них
settings-appearance-child-titlebar = Заголовок дочерних окон
    .description = Заголовок, который rox рисует на дочерних окнах без рамки; если выключить, вокруг них ничего не останется, а закрывать их будет сочетание «Закрыть окно»
settings-appearance-padding = Внутренний отступ
    .description = Место внутри края каждой панели, залитое её собственным фоном
settings-appearance-palette-export = Экспорт
settings-appearance-palette-import = Импорт
settings-appearance-panel-seams = Швы панелей
    .description = Волосяная линия между плитками панелей; если выключить, манипуляторы размера станут невидимыми, но тянуть их всё равно можно
settings-appearance-resize-border = Рамка изменения размера
    .description = Изменение размера основных окон перетаскиванием их краёв; работает только при выключенном оформлении ОС, а если это выключить, размер меняется прикреплением к краям и Win+стрелка
settings-appearance-rounding = Скругление
    .description = Скруглить углы каждой панели, открывая подложку
settings-group-album-art = Обложка альбома
settings-group-edges = Края и отступы
settings-group-sliders = Ползунки
settings-group-presets = Пресеты
settings-group-beat = Реакция на бит
settings-group-performance = Производительность
settings-group-look = Внешний вид
settings-group-device = Устройство
settings-group-format = Формат
settings-group-updates = Обновления
settings-appearance-section-colors = Цвета
settings-appearance-section-frame = Рамка
settings-appearance-section-interface = Интерфейс
settings-appearance-section-window = Окно
settings-appearance-section-milkdrop = Подложка Milkdrop
settings-appearance-section-renderer = Подложка рендерера
settings-appearance-section-theming = Окраска
settings-appearance-section-transparency = Прозрачность
settings-appearance-section-typography = Типографика
settings-appearance-slider-knob = Бегунок ползунка
    .description = Ручка для перетаскивания на каждом ползунке; без неё значение показывает только заполненная дорожка
settings-appearance-slider-rounding = Скругление ползунков
    .description = Скруглить углы дорожки и бегунка каждого ползунка; 0 делает их квадратными
settings-appearance-song-theming = Окраска по треку
    .description = Подкрашивать палитру и фон окон обложкой играющего трека
settings-appearance-song-tint = Оттенок трека
    .description = Куда доходит цвет обложки, когда включена окраска по треку: вся палитра или лёгкий сдвиг поверхностей и рамок с акцентом в цвете обложки, при котором текст остаётся как в оформлении
settings-appearance-song-tint-palette = Вся палитра
settings-appearance-song-tint-surfaces = Поверхности и акцент
settings-appearance-surface-opacity = Непрозрачность поверхности
    .description = Насколько плотными читаются поверхности приложения поверх подложки. Второстепенные окна, например Настройки, сохраняют не меньше 75 %, как и скрытая строка меню, пока она показана
settings-appearance-theme = Тема
    .description = Палитра, которой рисует приложение, и та, которую правит редактор цветов ниже; Системная следует светлому или тёмному режиму ОС
settings-appearance-theme-dark = Тёмная
settings-appearance-theme-light = Светлая
settings-appearance-theme-system = Системная
settings-appearance-ui-scale = Масштаб интерфейса
    .description = Насколько крупно рисуется всё в главных окнах, включая текст и меню. «Как в пространстве» берёт размер, заданный рабочим пространством; настройки, редакторы и другие окна остаются на 100%
settings-appearance-ui-scale-workspace = Как в пространстве
settings-appearance-default-ui-scale = Масштаб интерфейса рабочего пространства
    .description = Размер, который задаёт это рабочее пространство. Он сохраняется и экспортируется вместе с ним и действует, пока для масштаба интерфейса выбрано «Как в пространстве»
settings-appearance-workspace-icons = Значки рабочего пространства
    .description = Рисовать значки, которые рабочее пространство приносит вместо встроенных; выключено оставляет встроенные значки везде

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Основные
palette-group-surfaces = Поверхности
palette-group-tints = Оттенки
palette-group-ink = Передний план
palette-role-accent = Акцент
palette-role-accent-hover = Акцент при наведении
palette-role-highlight = Подсветка
palette-role-border = Граница
palette-role-border-light = Светлая граница
palette-role-text-bright = Яркий текст
palette-role-text-on-accent = Текст на акценте
palette-role-bg-root = Фон
palette-role-bg-panel = Панель
palette-role-bg-elevated = Приподнятый
palette-role-bg-header = Заголовок
palette-role-bg-menubar = Строка меню
palette-role-bg-menu = Меню
palette-role-bg-control = Элемент управления
palette-role-bg-menu-hover = Меню при наведении
palette-role-bg-control-active = Активный элемент
palette-role-bg-control-hover = Элемент при наведении
palette-role-bg-input = Поле ввода
palette-role-bg-toolbar = Панель инструментов
palette-role-text = Текст
palette-role-text-secondary = Вторичный
palette-role-text-dim = Приглушённый
palette-role-text-muted = Тусклый
palette-role-text-faint = Бледный
palette-role-gridline = Линия сетки

## Settings: application
settings-application-refresh-shipped-workspaces = Обновлять встроенные рабочие пространства
    .description = Когда rox обновляется, вид из встроенного рабочего пространства получает новую версию всего, что вы не меняли: макетов, цветов, настроек, шейдеров и файлов. Изменённое вами остаётся, а размеры окон не меняются
settings-application-check-updates = Проверять обновления
    .description = Раз в день при запуске rox искать более новый выпуск rox и новые версии того, что установлено из дополнений; окно «О программе» проверяет прямо сейчас в любом случае
settings-application-prerelease-updates = Предлагать кандидаты в выпуски
    .description = Предлагать и кандидаты в выпуски, предварительные сборки, которые выходят перед выпуском для проверки; сборка-кандидат видит следующую в любом случае
settings-application-download-updates = Скачивать обновления
    .description = Когда проверка находит более новый выпуск, скачивать и готовить его в фоне; следующий запуск пойдёт уже с ним
settings-application-enable-ai = Включить возможности ИИ
    .description = Разрешить ИИ-инструментам говорить с rox: добавляет поддержку MCP и загрузку ML-моделей, а их страницы появляются в боковой панели.
settings-application-enable-ctl = Включить rox ctl
    .description = Отвечать на rox ctl, инструмент разработчика для управления запущенным rox из терминала. Он проверяет это при каждой команде, так что пока выключено, каждая команда получает отказ с причиной
settings-application-lock-panel-resize = Запретить изменение размера панелей
    .description = Разделители панелей двигаются только при включённом режиме дизайна, чтобы перетаскивание у шва не сбило готовый макет
settings-application-menu-entry = Пункт в меню приложений
    .description = Ярлык запуска и привязки файлов для этого AppImage, которые всегда указывают туда, где сейчас лежит файл
settings-application-portable-copying = Копирование данных
settings-application-portable-mode = Портативный режим
    .description = Держать настройки, медиатеку и кеши в папке rox-data рядом с исполняемым файлом, чтобы плеер переезжал вместе со своими данными. Выключение возвращает системную папку и оставляет rox-data на месте
settings-application-portable-not-writable = Папка приложения недоступна для записи
settings-application-portable-restart-note = Применится при следующем запуске; этот сеанс останется на текущей папке
settings-application-remain-in-tray = Оставаться в трее
    .description = Не останавливать музыку, когда закрыто последнее окно; вернуться можно через значок в трее, на macOS через док
settings-application-remain-in-tray-unavailable = Этот рабочий стол сейчас не показывает значки в трее, поэтому закрытие последнего окна завершит rox
settings-application-mini-on-top = Мини-плеер поверх окон
    .description = Держать окно поверх остальных, пока оно на мини-макете. Это то же закрепление, что ставит там кнопка закрепления в управлении окном
settings-application-track-notifications = Уведомления о треках
    .description = Показывать уведомление с названием, исполнителем и обложкой, когда начинается новый трек. Пока окно rox в фокусе, уведомления не появляются
settings-application-track-notifications-blocked = Уведомления rox отключены в системных настройках, поэтому они не появятся, пока вы не разрешите их там
settings-application-section-ai = ИИ
settings-application-section-control-socket = Управляющий сокет
settings-application-section-data = Данные
settings-application-section-desktop = Рабочий стол
settings-application-section-startup = Запуск
settings-application-section-search = Поиск
settings-application-section-window = Окно
settings-application-socket-path = Путь к сокету
    .description = Машинный интерфейс rox во время работы: JSON-RPC через локальный сокет, привязанный к этой папке данных. Прокси rox-mcp обслуживает через него MCP-клиентов

## Settings: audio
settings-audio-broadcast-bitrate = Битрейт
    .description = Сколько кодировщик MP3 тратит на секунду потока
settings-audio-broadcast-enable = Вещать на Icecast
    .description = Отдавать то, что играет rox, на сервер icecast в роли источника, с кодированием в MP3. Точка монтирования, слушатели и вся сетевая сторона принадлежат icecast; rox только подключается наружу, и недоступный сервер никогда не трогает локальное воспроизведение
settings-audio-broadcast-host-placeholder = хост icecast
settings-audio-broadcast-login = Логин источника
    .description = Учётные данные источника icecast, пользователь и пароль из его конфигурации
settings-audio-broadcast-mount = Точка монтирования
    .description = Точка монтирования, на которую настраиваются слушатели, и имя потока, которое она объявляет
settings-audio-broadcast-name-placeholder = Название потока
settings-audio-broadcast-password-placeholder = Пароль источника
settings-audio-broadcast-server = Сервер
    .description = Хост и порт сервера icecast
settings-audio-broadcast-tls = Шифрованное соединение
    .description = Отправляет логин источника и поток через TLS. На этом порту icecast должен принимать TLS, а сертификат должен соответствовать хосту и быть выдан публичным центром сертификации, иначе rox не подключится. Если выключено, логин и поток передаются без шифрования
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Кроссфейд
    .description = Как долго трек перекрывается со следующим. Затухание нужно для перемешивания и перескоков, поэтому собственные стыки альбома остаются нетронутыми, если строка ниже не говорит иначе. Ноль выключает его
    .keywords = без пауз перекрытие переход затухание
settings-audio-equalizer-note = Десять октавных полос на выходе. Он открывается в отдельном окне, потому что его крутят по ходу музыки, а не настраивают один раз
settings-audio-exclusive-mode = Монопольный режим
    .description = Забрать устройство только для rox и работать на собственной частоте файла там, где железо это принимает; если выключить, звук пойдёт через системный микшер вместе со всем остальным на рабочем столе
settings-audio-fade-inside-albums = Затухание внутри альбомов
    .description = Перекрывать и треки, которые принадлежат одной записи. Если выключить, собственные склейки записи останутся ровно такими, какими их свели, а это как раз то место, где отсутствие пауз важнее всего
settings-audio-open-equalizer = Открыть эквалайзер
settings-audio-output-buffer = Буфер
    .description = Сколько звука карта держит за раз. Короче реагирует быстрее и раньше начинает трещать на загруженной машине; длиннее надёжнее и ленивее
settings-audio-output-buffer-default = По умолчанию (10 мс)
settings-audio-output-device = Устройство
    .description-default = Системное по умолчанию следует за тем, что выбрано в системе
    .description-linux = Монопольный режим забирает карту прямо у ядра, поэтому в списке звуковые карты, а не выходы рабочего стола. У Bluetooth и других устройств звукового сервера карты нет, и они видны только при выключенном монопольном режиме
    .description-other = Монопольный режим забирает устройство только для rox, поэтому ничто другое на рабочем столе не сможет через него звучать, пока режим включён
settings-audio-output-device-system-default = Системное по умолчанию
settings-audio-output-experimental-badge = Экспериментально
settings-audio-output-experimental-tooltip = Монопольный бэкенд для этой платформы написан по её документированному звуковому контракту, но разработчики ни разу не запускали его на реальном железе. Он должен либо забрать устройство, либо откатиться к общему режиму с объяснением причины, но не замолчать. Если он ведёт себя плохо, выключите его и опишите, что случилось, кнопкой рядом с этой пометкой.
settings-audio-output-format = Формат
    .description = Что rox отдаёт карте. Карта, которая не принимает выбранное, работает в самом широком доступном формате, и статус ниже показывает, в каком именно
settings-audio-output-format-f32 = 32 бита, с плавающей точкой
settings-audio-output-format-s16 = 16 бит, целые
settings-audio-output-format-s32 = 32 бита, целые
settings-audio-output-format-widest = Самый широкий доступный
settings-audio-output-issue-tooltip = Сообщить, как монопольный режим повёл себя на этой машине. Откроет issue на GitHub с уже заполненной платформой и согласованным потоком.
settings-audio-output-mode-exclusive = Монопольный
settings-audio-output-mode-shared = Общий
settings-audio-output-not-built = Для этой платформы не собрано
settings-audio-output-rate-follow = Следовать за файлом
settings-audio-output-sample-rate = Частота дискретизации
    .description = Следование заново открывает устройство на собственной частоте каждого файла, а это стоит паузы на стыке, где частота меняется; фиксированная частота никогда не платит эту цену и пересчитывает всё, что не совпало
settings-audio-output-status-error-hint = Выберите другое устройство или выключите монопольный режим
settings-audio-output-status-error-title = Нет вывода
settings-audio-output-status-idle-hint = Запустите трек, чтобы увидеть формат, на который согласилось устройство
settings-audio-output-status-idle-title = Ничего не играет
settings-audio-replaygain-level-by = Выравнивать по
    .description = Играть каждый трек на той громкости, которую измерили его теги ReplayGain, чтобы перемешивание перестало прыгать между мастерингами. Трек измеряет каждый файл сам по себе; Альбом берёт усиление записи по всем её трекам, и это оставляет собственные тихие и громкие места альбома там, где их поставили
    .keywords = нормализация громкость выравнивание уровень
settings-audio-replaygain-measure-missing-button = Измерить недостающее
settings-audio-replaygain-measure-new = Измерять новые файлы
    .description = Измеряет каждый файл, добавленный наблюдателем за папками, когда синхронизация улеглась, и сохраняет усиления туда, куда указывает «Куда сохранять измеренное». При включении сначала будет предложено измерить ещё недостающие файлы. Дальше обрабатываются только новые
settings-audio-replaygain-measuring-progress = Измерено { $done } из { $total }
settings-audio-replaygain-measuring-start = Измерение: разбираемся, чего не хватает
settings-audio-replaygain-mode-album = Альбом
settings-audio-replaygain-mode-off = Выкл
settings-audio-replaygain-mode-track = Трек
settings-audio-replaygain-preamp = Предусиление
    .description = Прибавляется к каждому усилению из тегов. Опорный уровень ReplayGain лежит ниже того, на котором сводят современные записи, поэтому выровненная медиатека играет тише той же медиатеки без обработки; здесь это возвращается. Прибавка никогда не клиппует: её ограничивает пиковое значение из тега
settings-audio-replaygain-save = Куда сохранять измеренное
    .description = Куда проход измерения записывает свои числа. База медиатеки оставляет ваши файлы нетронутыми; теги кладут те же значения туда, где их читает любой другой плеер, ценой перезаписи звуковых файлов
settings-audio-replaygain-status-measured = Усиление для выравнивания есть у всех просканированных треков ({ $total }), из них { $measured } измерил rox
settings-audio-replaygain-status-tagged = Теги ReplayGain есть у всех просканированных треков ({ $total })
settings-audio-replaygain-untagged = Файлы без тегов
    .description = На какой громкости играет файл без тегов ReplayGain. Его никто не мерил, так что это догадка вместо измерения; оставьте ноль, и треки без тегов будут играть как раньше
settings-audio-replaygain-status-none = Ни у одного из { $total } отсканированных треков нет ReplayGain для выравнивания. «Измерить недостающие» анализирует их и сохраняет значения
settings-audio-replaygain-status-partial = У { $covered } из { $total } отсканированных треков есть усиление для выравнивания, { $measured } из них измерены rox. Остальные { $missing } играют с настройкой для треков без тега
settings-audio-section-broadcast = Вещание
settings-audio-section-equalizer = Эквалайзер
settings-audio-section-output = Вывод
settings-audio-section-listening = Прослушивание
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Транспорт
    .description = Запуск и остановка не выходя с этой страницы, ведь её настройки судят на слух
settings-audio-volume-boost = Усиление громкости
    .description = Позволяет поднять громкость выше 100 %, до 200 %. Выше 100 % громкие треки могут искажаться, потому что уровень ничем не сдерживается

## Settings: integrations
settings-integrations-discord-enable = Включить Rich Presence
    .description = Показывать активность rox в Discord во время воспроизведения
settings-integrations-discord-art-intro = Discord не может показывать картинки с этого компьютера, поэтому обложка карточки ищется в сети по тегам трека, через сервисы в разделе Провайдеры, Обложки. Она может отличаться от обложки в rox. Если близкого совпадения нет или все сервисы выключены, карточка показывает значок rox
settings-integrations-discord-first-line = Первая строка
    .description = Первая строка карточки, под rox, и то, что список участников повторяет по умолчанию
settings-integrations-discord-hover-line = Подсказка у обложки
    .description = Текст за обложкой, при наведении. Пусто — обложка без подсказки
settings-integrations-discord-line-off = Пусто, карточка обходится без этой строки
settings-integrations-discord-line-preview = Предпросмотр: { $line }
settings-integrations-discord-second-line = Вторая строка
    .description = Вторая строка карточки. Оставьте пустой, и её не будет на карточке
settings-integrations-discord-show-lastfm = Показывать кнопку Last.fm
    .description = Добавить в статус Discord кликабельную кнопку «Открыть на Last.fm»
settings-integrations-discord-show-youtube = Показывать кнопку YouTube
    .description = Добавить в статус Discord кликабельную кнопку «Искать на YouTube»
settings-integrations-discord-status-line = Строка статуса
    .description = Что Discord показывает рядом с вашим именем в списке участников
settings-integrations-discord-status-line-app = Название приложения
settings-integrations-discord-status-line-first = Первая строка
settings-integrations-discord-status-line-second = Вторая строка
settings-integrations-ffmpeg-binary = Исполняемый файл FFmpeg
    .description = Какой ffmpeg выполняет преобразования; оставьте пустым, чтобы искать сборку в папке данных rox, затем в «Папках программ», в PATH и среди скачанного rox
settings-integrations-ffmpeg-downloaded = Скачан rox, { $size } на диске
settings-integrations-ffmpeg-fail-note = Для преобразования файлов и воспроизведения видеообложек нужен работающий ffmpeg
settings-integrations-ffmpeg-fail-title = Этот ffmpeg не запустился
settings-integrations-ffmpeg-missing-note = Он нужен для преобразования файлов и воспроизведения видеообложек. Установите ffmpeg, укажите путь к исполняемому файлу или настройте его здесь.
settings-integrations-ffmpeg-missing-note-flatpak = Он нужен для преобразования файлов и воспроизведения видеообложек. Настройте его здесь или положите статическую сборку ffmpeg в папку данных rox; установленная в системе внутри песочницы не запустится.
settings-integrations-ffmpeg-missing-title = Рабочий ffmpeg не найден
settings-integrations-ffmpeg-ok-note = ffmpeg работает. Преобразование доступно.
settings-integrations-ffmpeg-reveal = Показать папку данных
settings-integrations-ffmpeg-test = Проверить
settings-integrations-lastfm-api-key-row = API-ключ
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } сердечко
    [few] { $n } сердечка
    [many] { $n } сердечек
   *[other] { $n } сердечка
}
settings-integrations-lastfm-import-loved = Импортировать любимые треки
settings-integrations-lastfm-import-plays = Импорт количества прослушиваний
    .description = Заполнить историю и количество прослушиваний из скробблов Last.fm
settings-integrations-lastfm-import-plays-button = Импортировать прослушивания
settings-integrations-lastfm-intro-builtin = Подключите свой аккаунт Last.fm: разрешите доступ rox в браузере, и прослушанные треки пойдут в скробблинг
settings-integrations-lastfm-intro-custom = В этой сборке нет api-идентичности, поэтому для скробблинга нужен свой api-аккаунт (Last.fm/api/account/create); вставьте его ключ и общий секрет, затем подключитесь
settings-integrations-lastfm-key-placeholder = API-ключ
settings-integrations-lastfm-love-failed = Последняя попытка не удалась: { $error }
settings-integrations-lastfm-love-pending = { $hearts } в очереди на отправку
settings-integrations-lastfm-love-pending-failed = { $hearts } в очереди на отправку, последняя попытка: { $error }
settings-integrations-lastfm-secret-placeholder = Общий секрет
settings-integrations-lastfm-secret-row = Общий секрет
settings-integrations-lastfm-status-elsewhere = Подключено на другой установке rox; каждая авторизуется под своей api-идентичностью, так что подключите и эту
settings-integrations-librefm-intro = Подключите свой аккаунт Libre.fm: разрешите доступ rox в браузере, и прослушанные треки уйдут туда в скробблинг, как только перейдут порог
settings-integrations-listenbrainz-api-url = Адрес API
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Получить токен
settings-integrations-listenbrainz-intro = Вставьте пользовательский токен с listenbrainz.org/settings. Прослушивания отправляются, как только трек переходит порог скробблинга.
settings-integrations-listenbrainz-token-placeholder = Токен
settings-integrations-listenbrainz-token-row = Пользовательский токен
settings-integrations-love-favourites = Отправлять избранное как любимое
    .description = Отражать сердечки на Last.fm как любимые треки; снятое сердечко снимает отметку и там
settings-integrations-scrobble-connect = Подключить
settings-integrations-scrobble-disconnect = Отключить
settings-integrations-scrobble-finish-connecting = Завершить подключение
settings-integrations-scrobble-failed-session = не удалось подтвердить вход: { $reason }
settings-integrations-scrobble-failed-token = не удалось получить токен для входа: { $reason }
settings-integrations-scrobble-reply-missing = в ответе не было { $field }
settings-integrations-scrobble-reconnect = Переподключить
settings-integrations-scrobble-status-checking = Проверка токена
settings-integrations-scrobble-status-confirming = Подтверждение...
settings-integrations-scrobble-status-connected = Подключено как { $username }
settings-integrations-scrobble-status-failed = Подключение не удалось: { $error }
settings-integrations-scrobble-status-invalid = { $service } отклонил этот токен
settings-integrations-scrobble-status-not-connected = Не подключено
settings-integrations-scrobble-status-rejected = { $service } отклонил сессию, и она была сброшена. Подключитесь заново, чтобы скробблинг продолжился
settings-integrations-scrobble-status-requesting = Запрос токена...
settings-integrations-scrobble-status-waiting = Разрешите доступ rox в браузере, затем завершите подключение
settings-integrations-scrobble-threshold = Порог скробблинга
    .description = Какую часть трека надо проиграть, прежде чем он уйдёт в скробблинг во все подключённые сервисы; полоса перемотки и волновая форма умеют это отмечать
settings-integrations-scrobble-tracks = Скробблить треки
    .description = Отправлять прослушанные треки во все подключённые сервисы, как только они перешли порог
settings-integrations-scrobble-working = Выполняется...
settings-integrations-section-conversion = Преобразование
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Скробблинг
settings-integrations-subsonic-connect = Подключить
settings-integrations-subsonic-credentials = Вход
    .description = Учётная запись на сервере; пароль хранится в accounts.json и никогда в settings.json
settings-integrations-subsonic-name = Название
    .description = Как rox называет этот сервер; пока поле пустое, вместо него показывается адрес
settings-integrations-subsonic-name-placeholder = Дом
settings-integrations-subsonic-new = Новый сервер
settings-integrations-subsonic-password-placeholder = Пароль
settings-integrations-subsonic-remove = Удалить сервер
    .description = Забыть вход на этот сервер и удалить его треки из медиатеки; если выключить, треки останутся, но скрытыми
settings-integrations-subsonic-server = Сервер
    .description = Адрес сервера с http:// или https://, и без /rest в конце
settings-integrations-subsonic-status-failed = Не удалось связаться с сервером: { $error }
settings-integrations-subsonic-status-ok = Подключено к { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } трек, синхронизировано { $date }
    [few] { $n } трека, синхронизировано { $date }
    [many] { $n } треков, синхронизировано { $date }
   *[other] { $n } трека, синхронизировано { $date }
}
settings-integrations-subsonic-sync-failed = Синхронизация не удалась: { $error }
settings-integrations-subsonic-sync-never = Ещё не синхронизировано
settings-integrations-subsonic-sync-now = Синхронизировать
    .description = Спросить у сервера, что у него есть, и привести медиатеку к этому; треки, которых он больше не отдаёт, удаляются
settings-integrations-subsonic-syncing = Синхронизация альбома { $done } из { $total }
settings-integrations-subsonic-url-placeholder = https://music.example.com
settings-integrations-subsonic-use = Использовать этот сервер
    .description = Читать его медиатеку и играть с него; если выключить, треки останутся в медиатеке, но скрытыми
settings-integrations-subsonic-user-placeholder = Имя пользователя
settings-integrations-subsonic-report-plays = Сообщать о прослушиваниях
    .description = Сообщать серверу, что играет, и засчитывать там прослушивание, когда трек переходит порог скробблинга; только пока включено «Скробблить треки»
settings-integrations-subsonic-sync-at-launch = Синхронизировать при запуске
    .description = Приводить медиатеку к этому серверу при каждом запуске rox; если выключено, это делает только «Синхронизировать»

## Settings: keymap
settings-keymap-clash = { $chord } — это ещё и { $other }; сработает только одно из двух
settings-keymap-drag-cancel = Отменить перетаскивание
    .description = Панель остаётся на месте, ничего не сдвигается
settings-keymap-drag-panel = Переместить панель
    .description = В режиме дизайна нажмите в любом месте панели и перетащите её на новое место
settings-keymap-drag-tab = Переместить вкладку
    .description = В режиме дизайна перетащите панель за её вкладку
settings-keymap-global = Назначить клавишу, которая работает и в других приложениях
settings-keymap-global-recording = Нажмите сочетание или клавишу F
settings-keymap-global-refused = { $chord } недоступно. Возможно, его использует другое приложение.
settings-keymap-global-unavailable = На этом рабочем столе нет глобальных сочетаний для приложений
settings-keymap-not-bound = Не назначено
settings-keymap-recording = Нажмите клавиши
settings-keymap-recording-held = Удерживайте клавиши-модификаторы или нажмите сочетание
settings-keymap-restore = Восстановить
settings-keymap-restore-all = Восстановить все сочетания
    .description = Вернуть каждую команду на её штатные клавиши, включая те, для которых в этой сборке уже нет строки
settings-keymap-section-defaults = По умолчанию
settings-keymap-section-dragging = Перетаскивание панелей
settings-keymap-undo = Отменить
settings-keymap-undo-last = Отменить последний сброс
    .description = Вернуть сочетания, выброшенные последним сбросом, будь то одна строка или все

## Settings: library
settings-library-acoustic-all-described = { $label } описывает все просканированные треки ({ $total })
settings-library-acoustic-auto = Описывать новые файлы
    .description = Описывает каждый файл, добавленный наблюдателем за папками, когда синхронизация улеглась. Если выключить, новые файлы ждут «Проанализировать недостающее». При включении сначала будет предложено проанализировать ещё недостающие файлы. Дальше обрабатываются только новые
settings-library-acoustic-enable = Описывать, как звучат треки
    .description = Разбирать, как звучит каждый трек, чтобы медиатека умела находить музыку, похожую на играющую. Всё считается на этой машине, и описание большой медиатеки занимает время
    .keywords = похожее звучание отпечаток описание
settings-library-acoustic-extractor = Экстрактор
settings-library-acoustic-extractor-model = Модель
settings-library-acoustic-fallback = Анализ
settings-library-acoustic-partial = { $label } описывает { $done } из { $total } просканированных треков. «Проанализировать недостающее» разберёт остальные
settings-library-acoustic-progress = { $running }: { $done } из { $total }
settings-library-acoustic-progress-start = { $running }: разбираемся, чего не хватает
settings-library-acoustic-save = Куда сохранять описания
    .description = Куда идут описания. Одна база оставляет ваши файлы нетронутыми. Теги ещё и записывают копию в каждый файл, и она переживёт пересборку медиатеки или переезд на другую машину, ценой перезаписи звука. Теги работают для MP3, FLAC, Opus, WavPack, Monkey's Audio и Musepack; у остальных форматов остаётся копия в базе
settings-library-add-folder = Папка...
settings-library-add-subsonic = Сервер Subsonic...
settings-library-col-source = Источник
settings-library-duplicates = Дубликаты...
settings-library-embed-button = Встроить сохранённые метаданные...
settings-library-exclude-col = Исключено
settings-library-exclude-intro = Файлы и папки, которые медиатека пропускает во всех источниках выше. Имя вроде *.tmp совпадает где угодно, а путь вроде Live/** отсчитывается от верха каждой папки. Регистр не важен, а совпавшая папка пропускается целиком. Сами файлы никто не трогает
settings-library-exclude-invalid = Не удаётся прочитать шаблон: { $reason }
settings-library-exclude-none = Ничего не исключено
settings-library-exclude-nudge = Шаблоны изменились: слежение подхватит это сразу. Треки, которые уже в медиатеке, останутся, пока вы не нажмёте «Пересканировать» в шапке раздела «Источники»
settings-library-exclude-placeholder = *.tmp или Live/**
settings-library-folder-col-albums = Альбомы
settings-library-folder-col-size = Размер
settings-library-folder-col-tracks = Треки
settings-library-folders-intro = Папки и серверы, из которых читается медиатека; удаление источника убирает его треки из каталога, а файлы папки не трогает
settings-library-genre-separator-nudge = Разделители изменились: просмотр подхватит это сразу. Списки жанров, сохранённые прошлыми сканированиями, останутся в прежнем виде, пока вы не нажмёте «Пересканировать» в шапке раздела «Источники»
settings-library-intake-again = Задать дату поступления заново...
settings-library-intake-created = Дата создания файла
    .description = Когда файл был создан на этом диске. При копировании создаётся новый файл, поэтому скопированная медиатека получает дату копирования. Некоторые диски не хранят эту дату
settings-library-intake-created-note = При копировании создаётся новый файл, поэтому у скопированной медиатеки датой создания будет дата копирования. Некоторые диски не хранят эту дату.
settings-library-intake-first = Первая доступная
settings-library-intake-modified = Дата изменения
    .description = Когда файл был изменён в последний раз
settings-library-intake-oldest = Самая старая
settings-library-intake-order = Берётся первая из них, у которой есть дата
settings-library-intake-rule = Как выбирается дата поступления
    .description = Каждый новый трек получает одну дату, и если позже оценить файл или изменить его теги, она не меняется. Даты до 1970 года и в будущем пропускаются. Изменение здесь действует для треков, добавленных с этого момента
settings-library-intake-scanned = Дата сканирования
    .description = Когда rox впервые увидел трек
settings-library-merge-case = Объединять варианты регистра
    .description = Rock и rock считаются одним жанром, исполнителем или альбомом и показываются в написании большинства треков. В файлах теги остаются как есть
settings-library-nameless-last = Неизвестных исполнителей и альбомы в конец
    .description = При сортировке по имени треки без исполнителя альбома идут после всех исполнителей с именем, а треки без альбома после альбомов своего исполнителя. С отсутствующим жанром, композитором или годом так же. Если выключено, они идут первыми
settings-library-no-sources = Пока нет источников
settings-library-portal-hint = Замените /path/to на то, где папка находится на самом деле.
settings-library-portal-note = Это работает, но для библиотеки медленно, и rox не может следить за изменениями. Дайте rox доступ к настоящему расположению папки, затем удалите её и добавьте снова:
settings-library-portal-title = rox открывает эту папку через файловый портал
settings-library-repair-tags = Починить теги...
settings-library-section-names = Имена и теги
settings-library-section-sources = Источники
settings-library-section-stored-metadata = Сохранённые метаданные
settings-library-section-tempo = Анализ темпа
settings-library-source-off = Выключен
settings-library-source-on = Включён
settings-library-source-synced = Синхронизирован { $date }
settings-library-split-genres = Делить жанры по запятым и слэшам
    .description = «Dubstep, Trap» и «Drum & Bass / Neurofunk» дают по два жанра. Точка с запятой делит всегда. Если выключить, имя со слэшем останется целым там, где оно означает один жанр. В файлах теги остаются как есть
settings-library-subsonic-add-note = Подходит любой сервер с API Subsonic
settings-library-subsonic-add-title = Добавить сервер Subsonic
settings-library-tempo-auto = Считать темп новых файлов
    .description = Считает удары в каждом файле, добавленном наблюдателем за папками, когда синхронизация улеглась. Если выключить, новые файлы ждут «Проанализировать недостающее». При включении сначала будет предложено посчитать ещё недостающие файлы. Дальше обрабатываются только новые
settings-library-tempo-embed = Записать в файлы...
settings-library-tempo-enable = Определять темп треков
    .description = Считать удары в треках, у которых нет этого в тегах, чтобы медиатека умела показывать темп и сортировать по нему. Всё считается на этой машине, числа идут в базу медиатеки, а ваши файлы остаются нетронутыми
settings-library-tempo-progress = Определение темпа: { $done } из { $total }
settings-library-tempo-progress-start = Разбираемся, чего не хватает
settings-library-tempo-refused = . Треков, в которых rox не расслышал ритм: { $count }. «Проанализировать недостающее» их не трогает
settings-library-tempo-retry = Повторить отклонённые
settings-library-tempo-status-measured = Темп есть у всех просканированных треков ({ $total }), из них { $measured } определил rox
settings-library-tempo-status-measured-some = Темп есть у { $covered } из { $total } просканированных треков, из них { $measured } определил rox
settings-library-tempo-status-none = Ни у одного из просканированных треков ({ $total }) темп не указан. «Проанализировать недостающее» его определит
settings-library-tempo-status-partial = Темп есть у { $covered } из { $total } просканированных треков, из них { $measured } определил rox. «Проанализировать недостающее» займётся остальными ({ $missing })
settings-library-tempo-status-tagged = Тег темпа есть у всех просканированных треков ({ $total })
settings-library-tempo-status-tagged-some = Тег темпа есть у { $covered } из { $total } просканированных треков
settings-library-unreachable-tip = rox не может открыть эту папку. Её треки остаются в библиотеке, но не будут играть, пока она не вернётся.
settings-library-watch-folders = Следить за папками
    .description = Подхватывать добавленные, изменённые и удалённые файлы в медиатеку по мере событий, без ручного пересканирования
settings-library-write-stored = Записать сохранённое в сами файлы
    .description = Настройки сохранения действуют со следующей записи, так что всё, сохранённое до переключения на «Теги», лежит только в rox. Здесь тексты, усиления, описания и темп, которые хранит rox, записываются в файлы, где их прочтут другие плееры. Ничего не пересчитывается
settings-show-readings = Показывать чтения
    .description = Ставит латинское чтение после имени, записанного письмом, которое этот алфавит не прочтёт: 秋ノ風 (Aki no kaze). Чтение берётся из имени для сортировки, поэтому имя без него или латинское имя чтения не показывает
settings-track-leading-zero = Ведущий ноль в номерах треков
    .description = Показывает 01 там, где в теге стоит 1, везде, где виден номер трека

## Settings: MCP
settings-mcp-client-config = Конфигурация клиента
    .description = Вставьте в список серверов MCP-клиента (Claude Code, Claude Desktop или любого другого), чтобы он мог спрашивать rox о медиатеке, о том, что играет, и о транспорте. rox должен быть запущен; инструменты работают через его управляющий сокет
settings-mcp-enable = Включить MCP-сервер
    .description = Отвечать на вызовы инструментов от подключённых MCP-клиентов. Прокси проверяет это на каждом вызове, так что пока выключено, клиенты получают отказ с причиной; конфигурацию ниже можно подготовить в любом случае
settings-mcp-plugins = Разрешить MCP-клиентам использовать плагины
    .description = Позволить подключённым клиентам просматривать плагины, искать в них и запускать объявленные ими действия. Ответ плагина доходит до модели как есть, а действие влияет на сервис плагина так же, как выбранное в меню. О каждом действии клиента сообщает уведомление

## Settings: ML models
settings-mlmodels-checking = Проверка...
settings-mlmodels-choose-file = Выбрать файл
settings-mlmodels-custom-description-empty = Укажите rox свой чекпоинт PANNs CNN10 в формате safetensors. Он читается на месте и именуется по своему хешу, так что второй чекпоинт описывает медиатеку отдельно, а не переиспользует координаты первого
settings-mlmodels-download-failed = Не удалось скачать { $label }: { $reason }
settings-mlmodels-downloading = Скачивание { $label }: { $done } из { $total }
settings-mlmodels-stopping = Остановка скачивания { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = Не удалось скачать словарь: { $reason }
settings-dictionary-downloading = Скачивание словаря: { $done } из { $total }
settings-dictionary-heading = Романизация
settings-dictionary-stopping = Остановка скачивания словаря
settings-mlmodels-fallback-model = модель
settings-mlmodels-fallback-the-model = Модель
settings-mlmodels-kind-custom = Своя
settings-mlmodels-kind-recommended = Рекомендуемая
settings-mlmodels-pass-stopped = Последний проход остановлен: { $reason }
settings-mlmodels-weights-file = Файл весов

## Settings: playback
settings-playback-continuation-continue = Продолжать
    .description = Идти дальше по списку, с которого вы начали, а затем по остальной медиатеке за ним. Запустите альбом из середины представления, и представление продолжится
settings-playback-continuation-off = Выкл
    .description = Очередь ничем не пополняется; воспроизведение останавливается в её конце
settings-playback-continuation-weighted = С весами
    .description = Тянуть из всей медиатеки: сначала то, что вы никогда не слушали, в конце то, что слушали недавно
settings-playback-keep-groupings = Не разделять группировки
    .description = Треки одного альбома с одинаковой группировкой играют подряд в порядке альбома, когда порядок воспроизведения «Случайный» или «Похожие». Чтобы создать группу, выделите треки, откройте правку тегов и задайте им одинаковую группировку
settings-playback-grouping-adds = Добавление части группировки
    .description = Группировка: это треки одного альбома с одинаковым тегом «Группировка». Здесь выбирается, что попадёт в очередь или плейлист, когда вы добавляете только часть таких треков. При воспроизведении другие треки никогда не добавляются
settings-playback-keep-playing = Продолжать играть
    .description = Что играет, когда очередь кончилась. Выбранное попадает на ленту, как и всё остальное: его видно и можно убрать. Если «Порядок воспроизведения» стоит на «Похожие», rox продолжит искать треки, звучащие как тот, с которого вы начали, при любом из этих вариантов
    .keywords = продолжение пополнение автовоспроизведение очередь
settings-playback-resume-long = Продолжать длинные треки
    .description = Продолжает длинный трек с того места, где вы остановились: микс, подкаст, аудиокнигу. Трек, дослушанный до конца, в следующий раз начнётся сначала, как и трек, который вы вернули к началу
settings-playback-resume-minutes = Длинным считать от
    .description = Более короткие треки всегда начинаются сначала
settings-playback-live-buffer = Буфер эфира
    .description = Насколько далеко можно отмотать станцию назад. На паузе соединение остаётся открытым и буфер продолжает заполняться, поэтому воспроизведение продолжится с места остановки, а не с эфира. Двенадцать часов это практическая бесконечность: ничто, оставленное играть за один раз, не успеет его перекрыть.
settings-playback-live-buffer-memory = Около { $low } при 128 kbps, { $high } при 320 kbps.
settings-playback-live-buffer-playing = Текущая станция: около { $size }.
settings-playback-live-buffer-cap = Буфер останавливается на { $cap }, какой бы длины он ни был: десятая часть памяти этой машины.
settings-playback-read-ahead = Загружать треки в память
    .description = Считывает каждый трек в память, как только он начинается, а следующий заранее, чтобы медленная или сетевая папка не прерывала воспроизведение. Занимает примерно столько памяти, сколько два трека.
settings-playback-read-ahead-network = Для сетевых папок
settings-playback-read-ahead-always = Всегда
settings-playback-read-ahead-never = Никогда
settings-playback-capture-album = Альбом для записей
    .description = Что записывается в тег альбома сохранённой песни. Пусто означает без альбома, и названия станций не попадают в ваши представления по альбомам. %station% ставит туда станцию, а слово вроде Radio или Singles складывает песни на отдельную полку. Станция и URL потока всегда идут в комментарий.
settings-playback-capture-buffer-title = Буфер эфира короче большинства песен
settings-playback-capture-buffer-note = Сейчас { $buffer }, а песня сохраняется, только если к её концу она целиком осталась в буфере. { $default } хватает почти на всё, что ставят станции.
settings-playback-capture-album-placeholder = Оставьте пустым
settings-playback-capture-choose = Выбрать папку...
settings-playback-capture-enable = Сохранять песни из потоковых источников
    .description = Записывает в папку для записей каждую песню, которую поток проигрывает от начала до конца, как есть, с тегами станции и обложкой рядом, если её удаётся найти
settings-playback-capture-caveat = Границы между песнями берутся из названий, которые передаёт станция, а они расходятся со звуком на несколько секунд, так что в запись может попасть хвост предыдущей песни. Песня длиннее живого буфера никогда не сохраняется, так что подкаст или микс остаются в эфире.
settings-playback-capture-folder = Папка для записей
settings-playback-capture-library = Добавить в библиотеку
    .description = Делает папку записей источником библиотеки, чтобы сохранённые песни появлялись вместе с остальными. Выключение убирает их из библиотеки, но не с диска.
settings-playback-capture-library-held = Уже в библиотеке через { $source }
settings-playback-capture-pattern = Имена записей
    .description = Как называется сохранённая песня внутри папки для записей. Символ / создаёт папку, поэтому по умолчанию вечер радио раскладывается по станциям, а не сваливается в одну кучу. Расширение берётся из потока.
settings-playback-capture-pattern-date = %date% подставляет день, когда песня была сохранена, в виде 2026-09-18.
settings-playback-capture-pattern-preview = Предпросмотр: { $name }
settings-playback-capture-pattern-station = %station% подставляет название станции, и %album% делает то же самое.
settings-playback-capture-pattern-source = %source% обозначает тип источника, откуда идёт поток, так что новый тип источника попадает в свою папку.
settings-playback-section-capture = Запись
settings-playback-play-order = Порядок воспроизведения
    .description = Как расставлены уже стоящие в очереди треки, пока включено перемешивание. Кнопка перемешивания в транспорте включает и выключает его; здесь настраивается, что оно делает. Треки, которые вы поставили в очередь сами, остаются впереди в вашем порядке
settings-playback-rating-scale = Шкала оценок
    .description = Звёзды для быстрых кликов, полузвёзды для промежуточного шага, 0-10 с половинными шагами для более точных рецензий
settings-playback-rating-scale-half-stars = Полузвёзды
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Звёзды
settings-playback-restore-last-session = Восстанавливать прошлый сеанс
    .description = Запускаться с той очередью, которую вы оставили, на паузе на игравшем треке и на том месте, где он остановился. Треки из очереди вне папок медиатеки восстановить нельзя, и они выпадают из порядка
settings-playback-section-queue = Очередь
settings-playback-section-transitions = Переходы
settings-playback-section-notifications = Уведомления
settings-playback-section-streaming = Стриминг
settings-playback-section-files = Файлы
settings-playback-section-ratings = Оценки
settings-playback-section-stepping = Шаг
settings-playback-step = Размер шага
    .description = Насколько одно нажатие клавиши шага двигает позицию
settings-playback-step-preview = Прослушивание шага
    .description = Сколько шаг звучит на паузе, чтобы было слышно, куда он попал
settings-playback-speed = Скорость
    .description = С какой скоростью играет очередь. Станция всегда играет с обычной скоростью
settings-playback-keep-pitch = Сохранять высоту тона
    .description = Играет быстрее или медленнее с той высотой тона, с какой трек записан. Если выключить, высота тона меняется вместе со скоростью: быстрее звучит выше, медленнее ниже
settings-playback-pitch = Высота тона
    .description = Поднимает или опускает высоту тона по полутонам, до октавы в каждую сторону, не меняя скорость. Если «Сохранять высоту тона» выключено, сдвиг добавляется к изменению от скорости
settings-playback-shuffle-random = Случайный
    .description = То самое перемешивание, которое все и имеют в виду. Дальше играет без всякого порядка
settings-playback-shuffle-similar = Похожие
    .description = Сначала ближайшее по звучанию: дальнейшее сортируется по сходству с треком, который играл при включении, и пересортируется на каждом перескоке. Треки плагина продолжают приходить из его радио. Нужна медиатека, описанная на странице «Медиатека», или плагин с радио
settings-playback-shuffle-albums = Альбомы
    .description = Альбомы в произвольном порядке, каждый целиком и в своём порядке треков. Играющий альбом сначала доигрывает, а опустевшая очередь пополняется целыми альбомами
settings-playback-unrated-dots = Точки без оценки
    .description = Отмечать незаполненные звёзды бледной точкой, а не оставлять их пустыми

## Settings: plugins
settings-plugins-enable = Включить плагины
    .description = Разрешает запуск плагинов из папки плагинов. У каждого по-прежнему свой переключатель ниже, и каждый работает в песочнице, если в его строке не сказано, что он без песочницы или что на этой системе песочницы нет
settings-plugins-intro = Плагин это файл .roxp в папке плагинов или папка, пока вы его пишете. Ничего из него не запускается, пока вы его не включите, а изменившийся на диске плагин выключается, пока вы не включите его снова
settings-plugins-install = Установить
settings-plugins-reveal = Показать папку
settings-plugins-guide = Руководство по плагинам
settings-plugins-empty = Плагинов пока нет. Установите плагин или положите .roxp в папку плагинов
settings-plugins-installed = { $name } установлен
settings-plugins-standing-missing = Не найден
settings-plugins-standing-failed = Ошибка
settings-plugins-standing-changed = Изменён на диске
settings-plugins-standing-stopped = Остановлен после повторных сбоев
settings-plugins-standing-needs = Нужен { $programs }
settings-plugins-failed-title = Этот плагин не может работать
settings-plugins-sync-failed = Последняя синхронизация не удалась
settings-plugins-untranslated-title = Некоторые его переводы не использованы
settings-plugins-scrobble = Скробблить прослушивания
    .description = Отправлять то, что играет этот плагин, в ваши скробблеры. Предлагается, потому что плагин об этом просит
settings-plugins-favourites = Синхронизировать избранное
    .description = Сердце на треке плагина добавляет его в избранное и в сервисе плагина, если плагин это поддерживает. Сердца, поставленные до включения, остаются как есть и показываются наполовину закрашенными, пока вы на них не нажмёте
settings-plugins-lookup = Искать песни через
    .description = Плагин, который воспроизводит песни, известные библиотеке только по названию, например прослушивания, импортированные из сервиса скробблинга. Выбор в «Воспроизвести из» тоже меняет эту настройку
settings-plugins-lookup-ask = Спрашивать
settings-plugins-lyrics = Тексты песен
settings-plugins-lyrics-own = Запрашивать тексты треков у этого плагина раньше, чем у поставщиков текстов. Предлагается, потому что плагин их отдаёт
settings-plugins-lyrics-library = Добавлять тексты этого плагина, когда rox ищет тексты для любого трека. Предлагается, потому что плагин их отдаёт
settings-plugins-lyrics-both = Сначала спрашивать этот плагин о его собственных треках и добавлять его тексты, когда rox ищет тексты для любого другого. Предлагается, потому что плагин их отдаёт
settings-plugins-metadata = Поиск тегов
    .description = Добавлять совпадения этого плагина, когда вы ищете теги трека. Предлагается, потому что плагин их отдаёт
settings-plugins-artist = Сведения об исполнителе
    .description = Сначала спрашивать об исполнителе этот плагин, а недостающее пусть дополнят поставщики сведений об исполнителях. Предлагается, потому что плагин их отдаёт
settings-plugins-domain-lyrics = тексты песен
settings-plugins-domain-metadata = поиск тегов
settings-plugins-domain-artist = сведения об исполнителях
settings-plugins-developer = Режим разработчика: пока rox не закрыт, изменение в папке этого плагина одобряется само и перезапускает его. Изменение его манифеста по-прежнему выключает его
settings-plugins-pack = Упаковать в .roxp, чтобы поделиться
settings-plugins-packed = Упаковано в { $path }
settings-plugins-install-failed = Не удалось установить { $file }
settings-plugins-pack-failed = Не удалось упаковать { $name }
settings-plugins-pack-renderer = Упаковать в .roxr, чтобы поделиться
package-wrong-file-plugin = Это плагин. Плагин распространяется как файл .roxp с манифестом plugin.json.
package-wrong-file-renderer = Это рендерер. Рендерер распространяется как файл .roxr с манифестом renderer.json.
package-wrong-folder-plugin = Это плагин. Его папка должна лежать в папке плагинов и содержать манифест plugin.json.
package-wrong-folder-renderer = Это рендерер. Его папка должна лежать в папке рендереров и содержать манифест renderer.json.
package-wrong-place-plugin = Это плагин. Его файл .roxp должен лежать в папке плагинов.
package-wrong-place-renderer = Это рендерер. Его файл .roxr должен лежать в папке рендереров.
plugin-error-unreadable = Не удалось прочитать { $file }: { $reason }
plugin-error-not-plain = { $file } не является обычным файлом
plugin-error-too-large = { $file } больше { $max } байт
plugin-error-json = { $file } не является корректным JSON: { $detail }
plugin-error-not-utf8 = { $file } не является текстом в UTF-8
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: «{ $id }» не является допустимым id рендерера
   *[plugin] { $file }: «{ $id }» не является допустимым id плагина
}
plugin-error-api = { $file } требует API { $api }, а эта версия rox поддерживает от { $min } до { $max }
plugin-error-rule = Манифест нарушает правило: { $detail }
plugin-error-no-interpreter = Интерпретатор { $interpreter } не найден
plugin-error-no-build = Нет сборки для { $platform }
plugin-error-entry-leaves = Путь запуска «{ $path }» выходит за пределы папки плагина
plugin-error-icon-leaves = Путь к значку «{ $path }» выходит за пределы папки плагина
plugin-error-entry-missing = Файл запуска { $path } отсутствует
plugin-error-icon-missing = Значок { $path } отсутствует
plugin-error-icon-not-svg = Значок { $path } не является файлом .svg
plugin-error-icon-too-large = Значок { $path } больше { $kib } КиБ
plugin-error-icon-unreadable = Не удалось прочитать значок { $path }: { $reason }
plugin-error-icon-embeds-image = Значок { $path } встраивает изображение, а значку это запрещено
plugin-error-action-icon = Действие { $action }: { $reason }
plugin-error-package-symlink = Пакет является символической ссылкой
plugin-error-folder-symlink = Папка является символической ссылкой
plugin-error-held-folder = { $kind ->
    [renderer] Папка { $holder } уже содержит рендерер { $id }
   *[plugin] Папка { $holder } уже содержит плагин { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } уже содержит рендерер { $id }
   *[plugin] { $holder } уже содержит плагин { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] Папка называется { $folder }, но содержит рендерер { $id }
   *[plugin] Папка называется { $folder }, но содержит плагин { $id }
}
plugin-error-reserved = Папка содержит { $name }/, имя, зарезервированное для подписей
plugin-error-hash = Не удалось прочитать папку для проверки: { $detail }
plugin-error-not-a-package = Это не файл .roxp или .roxr
plugin-error-not-readable = Это не пакет, который rox может прочитать
plugin-error-no-manifest = В пакете нет { $file }
plugin-error-not-at-top = { $file } должен лежать в корне пакета, а не в { $folder }/
plugin-error-archive = Не удалось открыть пакет: { $detail }
previews-from = Скриншоты от { $name }
previews-thumb-tip = Скриншоты от { $name }. Нажмите, чтобы увеличить
previews-window-title = Скриншоты: { $name }
previews-count = { $at } из { $count }
previews-previous = Назад
previews-next = Далее
previews-close = Закрыть
previews-failed = Этот скриншот не удаётся показать. Причина есть в окне консоли
previews-packed = Упаковано в { $path }, { $count ->
    [one] { $count } скриншот
    [few] { $count } скриншота
    [many] { $count } скриншотов
   *[other] { $count } скриншота
} ({ $size })
previews-export-title = Экспорт «{ $name }»
previews-export-title-unnamed = Экспорт этого рабочего пространства
previews-export-body = В файл можно добавить скриншот, чтобы тот, кто его откроет, увидел оформление до применения. На нём главное окно в его нынешнем виде.
previews-export-capture = Экспорт со скриншотом
previews-export-plain = Экспорт без него
previews-export-both = По одному в каждой теме
previews-export-caption-light = Подпись к светлому
previews-export-caption-dark = Подпись к тёмному
previews-export-caption-placeholder = Строка под картинкой
previews-export-failed = Не удалось сделать скриншот окна
previews-exported = { $name } экспортировано, { $count ->
    [one] { $count } скриншот
    [few] { $count } скриншота
    [many] { $count } скриншотов
   *[other] { $count } скриншота
}
settings-plugins-synced = Синхронизируемые коллекции
settings-plugins-synced-none = Пока ничего не синхронизировано. Включите синхронизацию коллекции в обозревателе источника плагина
settings-plugins-sync-now = Синхронизировать
settings-plugins-library = В медиатеке
settings-plugins-library-all = Все его треки
settings-plugins-library-saved = Добавлены по одному
settings-plugins-show-in-library = Показать в медиатеке
settings-plugins-card-title = Включить «{ $name }»?
settings-plugins-card-purpose-renderer = Рисует в панели «Рендерер», в цели рендера на холсте или на подложке.
settings-plugins-card-listed-as = в списках как «{ $label }»
settings-plugins-card-description = Описание от автора
package-card-from-author = От автора
settings-plugins-card-not-sandboxed = Без песочницы: он работает с вашими правами и может читать и менять ваши файлы, пользоваться сетью и достучаться до вашего рабочего стола и других программ.
settings-plugins-card-sandboxed = В песочнице: он не может читать ваши файлы и выходить в сеть.
settings-plugins-card-sandboxed-network = В песочнице: он не может читать ваши файлы. Он может обращаться к любому компьютеру в сети.
settings-plugins-card-sandboxed-hosts = В песочнице: он не может читать ваши файлы и обращается только к адресам, перечисленным ниже.
settings-plugins-card-sandboxed-folders = В песочнице: он не может выходить в сеть и читает только папки, перечисленные ниже.
settings-plugins-card-sandboxed-folders-hosts = В песочнице: он читает только папки и обращается только к адресам, перечисленным ниже.
settings-plugins-card-sandboxed-folders-network = В песочнице: он читает только папки, перечисленные ниже. Он может обращаться к любому компьютеру в сети.
settings-plugins-card-sandboxed-uses = Он может пользоваться видеокартой и собственной папкой кэша.
settings-plugins-card-sandboxed-uses-plugin = Он может хранить файлы в собственной папке данных.
settings-plugins-card-unconfined = Его манифест просит работать вне песочницы.
settings-plugins-card-host = В этой системе у rox нет песочницы для рендереров.
settings-plugins-card-host-plugin = В этой системе у rox нет песочницы для плагинов.
settings-plugins-card-no-sandbox-kernel = rox не может поместить его в песочницу в этой системе: в ядре нет Landlock.
settings-plugins-card-no-sandbox-off = rox не может поместить его в песочницу в этой системе: Landlock выключен в ядре.
settings-plugins-card-no-sandbox-seccomp = rox не может поместить его в песочницу в этой системе: ядро не умеет фильтровать то, что программа у него просит.
settings-plugins-card-no-sandbox-failed = rox не удалось поместить его в песочницу: { $error }. Пока вы не закроете rox, включённый он будет работать так.
settings-plugins-card-asks = Он просит
settings-plugins-card-ask-network = Сеть
settings-plugins-card-ask-network-note = Любой компьютер: в интернете, в вашей локальной сети или этот. Ваш рабочий стол и его сеансовая шина остаются недоступны.
settings-plugins-card-ask-library = Папки вашей медиатеки
settings-plugins-card-ask-folders = Ваши папки: { $folders }
settings-plugins-card-ask-read-note = Только чтение: менять их он не может.
settings-plugins-card-ask-interpreter = Свой интерпретатор вне системных папок
settings-plugins-card-ask-interpreter-note = Для чтения и запуска: { $paths }
settings-plugins-card-gaps = Ядро этой системы не может ему помешать
settings-plugins-card-gap-signals = Посылать сигналы rox и другим вашим программам
settings-plugins-card-gap-truncate = Опустошать файлы, которые вы можете менять
settings-plugins-card-gets = Что ему будет доступно
settings-plugins-card-gets-loose = От rox он также получает
settings-plugins-card-gets-signals = Сигналы музыки и позиция воспроизведения
settings-plugins-card-gets-pointer = Ваш указатель, пока он над его изображением: движения, щелчки и прокрутка
settings-plugins-card-gets-wanted = Сигналы, которые rox должен вычислять для него из музыки
settings-plugins-card-gets-wanted-note = Измерения вроде баса, уровня или удара бочки. rox предлагает добавить те, которых у вас нет, и ничего не добавляет без вашего согласия.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } сигнал
    [few] { $count } сигнала
    [many] { $count } сигналов
   *[other] { $count } сигнала
}
settings-plugins-card-gets-palette = Цвета вашей темы
settings-plugins-card-gets-palette-note = Они следуют за обложкой, пока окраска по треку включена.
settings-plugins-card-gets-cover = Обложка текущего трека
settings-plugins-card-gets-spectrum = Спектр музыки и темп текущего трека
settings-plugins-card-gets-spectrum-note = Насколько громка каждая частота, но не сам звук. Темп берётся из тегов трека или из собственного анализа rox.
settings-plugins-card-gets-tags = Теги текущего трека
settings-plugins-card-gets-tags-note = Название, исполнитель, альбом, исполнитель альбома, жанр, дата, номера трека и диска, длительность.
settings-plugins-card-adds = Что он добавляет в rox
settings-plugins-card-adds-source = Источник для просмотра и воспроизведения
settings-plugins-card-adds-source-note = { $label }: rox просматривает, ищет, синхронизирует и воспроизводит его через плагин.
settings-plugins-card-adds-scrobbles = Скробблинг того, что он играет
settings-plugins-card-adds-scrobbles-note = В ваши скробблеры, пока для него включено «Скробблить прослушивания».
settings-plugins-card-adds-lyrics = Тексты песен для его треков
settings-plugins-card-adds-lyrics-note = rox запрашивает их, только когда вы это включите.
settings-plugins-card-adds-favourites = Избранное в его сервисе
settings-plugins-card-adds-favourites-note = Сердечко на его треке добавляет трек в избранное и там, когда вы включите «Синхронизировать избранное».
settings-plugins-card-adds-ratings = Оценки в его сервисе
settings-plugins-card-adds-ratings-note = Его треки показывают оценку из его сервиса, а ваша оценка сохраняется там.
settings-plugins-card-adds-plays = Прослушивания в его сервисе
settings-plugins-card-adds-plays-note = Он узнаёт, когда начинается его трек и когда он засчитывается как прослушивание, пока для него включено «Скробблить прослушивания».
settings-plugins-card-adds-play-counts = Счётчики прослушиваний из его сервиса
settings-plugins-card-adds-play-counts-note = Его треки показывают, сколько раз их проиграл его сервис и когда в последний раз, вместо подсчёта rox. История и статистика хранят прослушивания самого rox.
settings-plugins-card-adds-playlists = Плейлисты в его сервисе
settings-plugins-card-adds-playlists-note-read-only = Плейлисты его сервиса видны в Плейлистах, их можно слушать. rox их не меняет.
settings-plugins-card-adds-playlists-note = Плейлисты его сервиса видны в Плейлистах, и эти изменения в rox доходят до сервиса: { $edits }
settings-plugins-card-playlists-create = создание плейлистов
settings-plugins-card-playlists-rename = переименование
settings-plugins-card-playlists-items = изменение треков
settings-plugins-card-playlists-delete = удаление
settings-plugins-card-adds-actions = Пункты в меню rox
settings-plugins-card-adds-panels = Панели в «Добавить панель»
settings-plugins-card-adds-panels-note = { $panels }, собранные из панелей rox
settings-plugins-card-panel-runs = Команды, которые может выполнять { $panel }
settings-plugins-card-adds-providers = Для любого трека в вашей медиатеке: { $domains }
settings-plugins-card-adds-providers-note = rox спрашивает, только когда вы включите каждое из них.
settings-plugins-card-programs = Программы, которые он использует
settings-plugins-card-program-found = Найдена на этом компьютере
settings-plugins-card-program-missing = Нет в PATH этого компьютера
settings-plugins-card-starts-as = Запускается так
settings-plugins-card-grant-signals = Сигналы музыки
settings-plugins-card-grant-pointer = Указатель
settings-plugins-card-grant-wanted = Сигналы, которые просит вычислять
settings-plugins-card-grant-palette = Цвета темы
settings-plugins-card-grant-cover = Обложка
settings-plugins-card-grant-spectrum = Спектр и темп
settings-plugins-card-grant-tags = Теги трека
settings-plugins-card-grant-network = Сеть
settings-plugins-card-grant-library = Папки медиатеки
settings-plugins-card-grant-folders = Ваши папки
settings-plugins-card-changed = Изменилось с тех пор, как вы включали его в последний раз
settings-plugins-card-unchanged = Манифест не изменился. Изменились файлы плагина.
settings-plugins-change-entry = Запускается по-другому
settings-plugins-switch-on = Включить
settings-plugins-remove-title = Удалить «{ $name }»?
settings-plugins-remove-body = Его треки, синхронизируемые коллекции и настройки удаляются, а сам он выключается. Он остаётся установленным и в этом списке.
settings-plugins-remove-body-missing = Его треки, синхронизируемые коллекции и настройки удаляются. Его уже нет в папке плагинов, так что здесь он больше не появится.
settings-plugins-remove-tip = Удалить его треки и настройки и выключить
settings-plugins-remove-missing-tip = Удалить его треки и настройки
settings-plugins-uninstall = Деинсталлировать
settings-plugins-uninstall-tip = Деинсталлировать и переместить его файлы в системную корзину
settings-plugins-uninstall-title = Деинсталлировать «{ $name }»?
settings-plugins-uninstall-body = Его треки, синхронизируемые коллекции и настройки удаляются, а его папка перемещается в системную корзину.
settings-plugins-uninstall-package-body = Его треки, синхронизируемые коллекции и настройки удаляются, а его файл .roxp перемещается в системную корзину.
settings-plugins-uninstall-data = Файлы, которые он сохранил, остаются в { $path }.
settings-plugins-uninstall-failed = Не удалось переместить его файлы в корзину, поэтому он всё ещё установлен
settings-plugins-renderers-intro = Рендерер это файл .roxr в папке рендереров или папка, пока вы его пишете. Он рисует в панели «Рендерер», в цели рендера или на подложке. Ничего из него не запускается, пока вы его не включите, и тогда только пока он на экране
settings-plugins-renderers-empty = Рендереров пока нет. Установите .roxr или положите папку рендерера в папку рендереров
settings-plugins-renderers-guide = Руководство по рендерерам
settings-plugins-card-unchanged-renderer = Манифест не изменился. Изменились файлы рендерера.
settings-plugins-card-sandbox-changed = С тех пор как вы включали его в последний раз, изменилось то, что rox может обеспечить в этой системе.
settings-plugins-card-interpreter-moved = Его интерпретатор находится по другому пути, чем когда вы включали его в последний раз.
settings-plugins-card-kind-renderer = Рендерер
settings-plugins-card-kind-plugin = Плагин
settings-plugins-card-kind-plugin-roles = Плагин: { $roles }
settings-plugins-card-role-source = Источник
settings-plugins-card-role-panels = Панели
settings-plugins-card-role-providers = Провайдеры
settings-plugins-card-more = Ещё
settings-plugins-card-less = Свернуть
settings-plugins-card-mark-new = Новое
settings-plugins-card-mark-removed = Убрано
settings-plugins-card-mark-changed = Изменено
settings-plugins-card-why-manifest = Его манифест изменился, но не в том, что он просит: в описании, версии или другой мелочи.
settings-plugins-change-capability = Возможность: { $name }
settings-plugins-change-program-item = Программа: { $program }
settings-plugins-change-scrobble = Скробблинг того, что он играет
settings-plugins-change-action = Действие: { $label }
settings-plugins-change-offers = Предлагает { $domain } для вашей библиотеки
settings-plugins-change-unconfined = Работа вне песочницы
settings-plugins-folder-music = Музыка
settings-plugins-folder-pictures = Изображения
settings-plugins-folder-videos = Видео
settings-plugins-folder-documents = Документы
settings-plugins-folder-downloads = Загрузки
settings-plugins-tier-unconfined = Без песочницы
settings-plugins-tier-sandboxed = В песочнице
settings-plugins-tier-sandboxed-asks = В песочнице, просит доступ: { $what }
settings-plugins-tier-not-here = В этой системе без песочницы
settings-plugins-tier-asks = Просит доступ: { $what }
settings-plugins-tier-network = сеть
settings-plugins-tier-library = медиатека
settings-plugins-standing-sandbox-changed = Выключен: песочница изменилась
settings-plugins-card-ask-hosts = { $count ->
    [1] Доступ к сети только по этому адресу
   *[other] Доступ к сети только по этим адресам
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } адрес
    [few] { $count } адреса
    [many] { $count } адресов
   *[other] { $count } адреса
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = любой адрес вида имя.{ $parent }
settings-plugins-card-host-private = компьютер в вашей собственной сети
settings-plugins-card-host-plain = обычный HTTP, без шифрования
settings-plugins-card-gap-hosts = Обращаться к адресам, которых нет в его списке: эта система не может дать ему собственную сеть
settings-plugins-card-gap-store = Читать всё в /nix/store, включая дотфайлы, которые там хранит Home Manager: rox не удалось узнать у Nix, какие программы установлены
settings-plugins-card-gaps-windows = Windows не может ему помешать
settings-plugins-card-gaps-system = Эта система не может ему помешать
settings-plugins-card-gap-registry-windows = Читать реестр, где Windows и ваши программы хранят свои настройки
settings-plugins-card-gap-drives-windows = Читать и изменять всё на дисках с файловой системой FAT или exFAT, как у многих флешек и карт памяти
settings-plugins-card-ask-network-note-windows = Любой компьютер в интернете или в вашей локальной сети. Программы на этом компьютере и ваш рабочий стол остаются недоступны.
settings-plugins-card-no-sandbox-permissions-windows = rox не может поместить его в песочницу в этой системе: папка данных rox находится на диске, который не хранит права доступа, например FAT или exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox не может поместить его в песочницу в этой системе: папка данных rox находится на сетевом диске.
settings-plugins-card-ask-picked = Папку, которую вы выбираете в его настройках
settings-plugins-card-ask-picked-note = { $fields }. Только чтение: менять папку он не может. Если выбрать другую на странице плагинов, он перезапустится с ней.
settings-plugins-card-grant-hosts = Адреса, к которым он обращается
settings-plugins-card-grant-picked = Папка на ваш выбор
settings-plugins-card-now-sandboxed = Теперь работает в песочнице. Вы включили его, когда плагины работали с вашими правами.
settings-plugins-tier-hosts = { $count ->
    [one] { $count } адрес
    [few] { $count } адреса
    [many] { $count } адресов
   *[other] { $count } адреса
}
settings-plugins-tier-picked = папку на ваш выбор
settings-plugins-card-sends-listed = Что он может отправить туда: { $what }.
settings-plugins-card-sends-any = Что он может отправить на любой компьютер: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = содержимое папок вашей медиатеки
settings-plugins-card-sends-folders = { $count ->
    [one] содержимое вашей папки { $folders }
    [few] содержимое ваших папок { $folders }
    [many] содержимое ваших папок { $folders }
   *[other] содержимое ваших папок { $folders }
}
settings-plugins-card-sends-picked = содержимое папки, которую вы выбираете в его настройках
settings-plugins-card-sends-settings = то, что вы задаёте в его настройках на странице плагинов
settings-plugins-card-sends-settings-secret = то, что вы задаёте в его настройках на странице плагинов, включая пароли, которые вы там вводите
settings-plugins-card-sends-browsing = то, что вы открываете, ищете, воспроизводите и сохраняете в { $name }
settings-plugins-card-sends-unknown = исполнителя и название песен, которых нет в вашей медиатеке и которые rox ищет в { $name }
settings-plugins-card-sends-action-params = то, что вы заполняете, запуская пункты меню, которые он добавляет
settings-plugins-card-sends-lyrics = исполнителя, название, альбом и длительность треков, для которых rox ищет тексты, пока включён его переключатель «Тексты песен»
settings-plugins-card-sends-tags = исполнителя, название, альбом и длительность треков, для которых вы ищете теги, пока включён его переключатель «Поиск тегов»
settings-plugins-card-sends-artists = исполнителей, которых показывает панель биографии, пока включён его переключатель «Сведения об исполнителе»
settings-plugins-card-sends-cover = обложку текущего трека
settings-plugins-card-sends-signals = сигналы музыки и позицию воспроизведения
settings-plugins-card-sends-spectrum = спектр музыки и темп текущего трека
settings-plugins-card-sends-playing-tags = теги текущего трека
settings-plugins-card-sends-palette = цвета вашей темы
settings-plugins-card-sends-pointer = ваш указатель над его изображением
settings-plugins-card-sends-paths = пути к его собственным папкам, по которым может быть видно ваше имя пользователя
settings-plugins-refused-title = Он пытался обратиться к адресам, к которым ему нельзя
settings-plugins-refused-undeclared = { $target }: этого нет в его манифесте
settings-plugins-refused-not-plain = { $target }: указан для HTTPS, запрошен по обычному HTTP
settings-plugins-refused-private = { $target }: ведёт к компьютеру в вашей собственной сети
settings-plugins-refused-special = { $target }: ведёт к этому компьютеру или к зарезервированному адресу
settings-plugins-refused-unresolved = { $target }: имя не разрешается
settings-plugins-picked-granted = Песочница даёт ему читать { $path } и ничего рядом.
settings-plugins-picked-unset = Папка не выбрана, поэтому он не читает ни одной.
settings-plugins-picked-relative = Не выдана: укажите полный путь к папке.
settings-plugins-picked-missing = Не выдана: по этому пути нет папки.
settings-plugins-picked-too-wide = Не выдана: это ваша домашняя папка, папка над ней или данные самого rox.
settings-plugins-renderers-unsandboxed-platform = Здесь рендереры работают как программы с вашими правами: в этой системе у rox нет для них песочницы.
settings-plugins-renderers-unsandboxed-kernel = Здесь рендереры работают как программы с вашими правами: песочнице rox нужен Landlock, а в этом ядре его нет.
settings-plugins-renderers-unsandboxed-off = Здесь рендереры работают как программы с вашими правами: песочнице rox нужен Landlock, а он выключен в ядре.
settings-plugins-renderers-unsandboxed-seccomp = Здесь рендереры работают как программы с вашими правами: песочнице rox нужно ядро, которое умеет фильтровать то, что программа у него просит, а это ядро не умеет.
settings-plugins-renderers-unsandboxed-failed = Рендереры работают как программы с вашими правами, пока вы не закроете rox: не удалось подготовить песочницу. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Здесь рендереры работают как программы с вашими правами: папка данных rox находится на диске, который не хранит права доступа, например FAT или exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Здесь рендереры работают как программы с вашими правами: папка данных rox находится на сетевом диске.
settings-plugins-renderer-failed-title = Этот рендерер не может работать
settings-plugins-renderer-developer = Режим разработчика: пока rox не закрыт, изменение в папке этого рендерера одобряется само. Изменение его манифеста по-прежнему выключает его
settings-plugins-remove-renderer-body-missing = Его настройки удаляются. Его уже нет в папке рендереров, так что здесь он больше не появится.
settings-plugins-remove-renderer-missing-tip = Удалить его настройки
settings-plugins-uninstall-renderer-body = Его настройки и кэш удаляются, а его папка перемещается в системную корзину. Панели и цели рендера, которые его используют, ничего не рисуют.
settings-plugins-uninstall-renderer-package-body = Его настройки и кэш удаляются, а его файл .roxr перемещается в системную корзину. Панели и цели рендера, которые его используют, ничего не рисуют.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Снять отпечаток звука и спросить acoustid.org, что это за запись; кнопка распознавания в сравнении метаданных находит издание даже для файла, теги которого слишком неверны для поиска
settings-providers-acoustid-key = Ключ AcoustID
settings-providers-acoustid-key-hint = Необязательно; в этой сборке есть свой ключ
settings-providers-acoustid-key-placeholder = Ключ приложения
settings-providers-artist = Last.fm
    .description = Получать биографии исполнителей, статистику и похожих исполнителей для панели биографии, с портретом из Deezer; всё складывается в папку данных и дальше читается офлайн
settings-providers-deezer = Deezer
    .description = Искать обложки в Deezer, до 1000 пикселей
settings-providers-itunes = iTunes
    .description = Искать обложки в iTunes; поиск в редакторе обложек показывает найденное, чтобы выбрать до установки
settings-providers-lastfm-art = Last.fm
    .description = Искать обложки на Last.fm
settings-providers-suggest-covers = Предлагать недостающие обложки
    .description = Если включено, rox выходит в сеть во время воспроизведения: когда панель «Обложка» показывает трек из альбома без обложки, она отправляет исполнителя и название альбома в сервисы выше и бледно показывает самое близкое совпадение. Ничего не сохраняется, пока вы его не подтвердите. Если выключено, панель ищет только по вашей просьбе
settings-providers-lrclib = LRCLIB
    .description = Получать недостающие тексты с lrclib.net, с синхронизацией, когда она там есть
settings-providers-lyrics-intro = Тексты ищутся в сети только по вашей просьбе, если не включено «Искать при начале трека»
settings-providers-lyrics-on-start = Искать при начале трека
    .description = Если включено, rox выходит в сеть во время воспроизведения: когда начинается трек без текста, он ищет текст и сохраняет уверенное совпадение, даже если панель текста не открыта. Если выключено, воспроизведение никогда не ищет тексты
settings-providers-musicbrainz = MusicBrainz
    .description = Искать теги на musicbrainz.org; поиск в панели метаданных показывает найденное, чтобы подтвердить поле за полем перед записью
settings-providers-save-lyrics = Куда сохранять найденные тексты
    .description = Куда сохраняется найденный текст: в собственную папку данных rox, оставляя медиатеку чистой, в файл .lrc рядом с треком или во встроенный тег
settings-providers-save-lyrics-data-folder = Папка данных
settings-providers-save-lyrics-sidecar = Файл рядом
settings-providers-save-lyrics-tag = Тег
settings-providers-section-artist = Исполнитель
settings-providers-section-cover-art = Обложки
settings-providers-section-lyrics = Тексты песен
settings-providers-section-metadata = Метаданные

## Settings: shader
settings-shader-backdrop-all-windows = Все окна
    .description = Затенять подложку каждого окна: настройки, редакторы, диалоги, отделённые панели. Если выключить, это останется у окон рабочего пространства
settings-shader-backdrop-enabled = Шейдер подложки
    .description = Выполнять реагирующий на музыку WGSL-шейдер поверх подложки из обложки, под всеми панелями. Часть рабочего пространства, так что путешествует вместе с внешним видом
settings-shader-backdrop-fallback-name = Подложка
settings-shader-backdrop-run-idle = Работать в простое
    .description = Продолжать рисовать, когда ничего не играет. Анимация в любом случае остаётся замороженной
settings-shader-compile-error-title = Этот шейдер не скомпилировался
settings-shader-unread-title = Не удалось прочитать файл этого шейдера
settings-shader-eject-error-title = Не удалось сохранить этот шейдер как файл
settings-shader-image-error-title = Не удалось загрузить изображение этого шейдера
settings-shader-unapproved-title = Этот шейдер ожидает одобрения
settings-shader-unapproved-note = Нажмите «{ shader-edit-here }» выше, чтобы прочитать его. Кнопка «{ workspace-dialog-approve-apply }» в редакторе одобрит шейдер и запустит его.
settings-shader-legacy-note = Если ничего не назначено, пул заполняет слоты в собственном порядке: первый сигнал в слот 0, второй в слот 1 и так далее. Первый же добавленный маршрут берёт на себя всё распределение.
settings-shader-overlay-enabled = Шейдер наложения
    .description = Выполнять реагирующий на музыку WGSL-шейдер поверх всего окна. Предлагаются только шейдеры, которые оставляют приложение пригодным для работы
settings-shader-scene-covers-window = Этот шейдер является сценой, поэтому он закрывает окно, а не рисует поверх него. Он пришёл из набора или из старой конфигурации; в списке выше только те шейдеры, которые оставляют приложение пригодным для работы.
settings-shader-screen-all-windows = Все окна
    .description = Затенять и дочерние окна: настройки, статистику, эквалайзер, отделённые панели. Обратный отсчёт до отката в любом случае остаётся незатенённым
settings-shader-screen-fallback-name = Экран
settings-shader-screen-run-idle = Работать в простое
    .description = Продолжать рисовать, когда ничего не играет. Анимация в любом случае остаётся замороженной. Шейдер, который читает мышь, следует за курсором и с остановленной музыкой без этой настройки; он просто замирает через пару секунд после указателя
settings-shader-section-backdrop = Шейдер подложки
settings-shader-section-overlay = Шейдер наложения
settings-shader-signals-block = Сигналы
    .description = Какой общий сигнал читает каждый из шестнадцати слотов шейдера
settings-shader-slots-block = Слоты
    .description = Каждый слот в том виде, в каком его получает шейдер; слоты без маршрута — это регуляторы, выставленные вручную

## Settings: sources

settings-sources-section-stations = Радиостанции
settings-sources-stations-find = Найти станции...
settings-sources-stations-import = Импортировать станции...
settings-sources-stations-intro = Вставьте URL потока и нажмите Enter или «Добавить». Станция без имени показывает свой URL
settings-sources-stations-name-placeholder = Название (необязательно)
settings-sources-stations-none = Станций пока нет
settings-sources-stations-url-placeholder = URL потока

## Settings: storage
settings-storage-artist-images = Изображения исполнителей
    .description = Портреты, баннеры и биографии, скачанные для представлений исполнителей (artists/); очищенное скачивается заново при следующем открытии представления
settings-storage-backups = Резервные копии
    .description = Копии ваших настроек и библиотеки, которые rox делает перед тем, как обновление их изменит (backup/), по одной папке на каждую версию, с которой он обновлялся. Удалите папку, когда возвращаться к этой версии уже не собираетесь
settings-storage-catalog = Каталог
    .description = Индекс треков, который строит сканирование: строка на трек с его тегами, деталями файла и любыми участками из cue, внутри library.db
settings-storage-cover-thumbnails = Миниатюры обложек
    .description = Маленькие обложки, сохранённые после первой отрисовки (thumbs.db); очищенные пересобираются, когда попадают в поле зрения
settings-storage-listening-history = История прослушиваний
    .description = Каждое воспроизведение, о котором знает библиотека: собственные и всё, что принёс импорт из Last.fm. Отсюда берутся столбец воспроизведений, окно статистики, панель истории и любой умный плейлист, который сортирует по воспроизведениям
settings-storage-logs = Журналы
    .description = Что каждый запуск пишет для отчётов об ошибках (logs/rox.log), с ротацией по размеру, так что журнал не разрастается
settings-storage-looks-layouts = Внешний вид и макеты
    .description = Внешний вид, который сейчас использует приложение (workspace.json), рядом с сохранёнными рабочими пространствами и выгруженными файлами шейдеров. Места занимает мало, и каждый байт здесь настроен вами
settings-storage-lyrics = Тексты песен
    .description = Скачанные и отредактированные тексты в собственном хранилище приложения (lyrics/), чтобы папки медиатеки оставались чистыми
settings-storage-measured-tempos = Измеренные темпы
    .description = Темпы, которые rox насчитал из звука для треков, у которых их нет в тегах; собственные числа тегов не трогаются. Очистка вернёт эти треки в список «Проанализировать недостающее» на странице «Медиатека», так что улучшенный подсчёт ударов сможет заменить числа, записанные прошлым проходом
settings-storage-model-fallback-this = Эта модель
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Веса моделей
    .description = Модели, скачанные для акустического анализа (models/). Их скачивают и удаляют на странице «ML-модели», по строке на модель
settings-storage-ffmpeg = FFmpeg
    .description = FFmpeg, который rox скачал для преобразования файлов и воспроизведения видеообложек (programs/)
settings-storage-models-empty = Модели
    .description = Медиатеку ещё никто не описывал. Раздел заполнится, когда вы включите акустический анализ на странице «Медиатека»; каждая отработавшая модель получит здесь свою строку
settings-storage-music-files = Музыкальные файлы
    .description = Всё, что лежит в просканированных папках; файлы остаются на своих местах
settings-storage-none = Нет
settings-storage-playlists-history = Плейлисты и история
    .description = Ваши плейлисты и их состав, что вы слушали, и жанровые пометки медиатеки. На фоне остального library.db всё это мало весит
settings-storage-reclaimable = Освобождаемое место
    .description = Страницы внутри library.db, оставшиеся после удалений. Новые записи заполняют их снова, поэтому файл перестаёт расти раньше, чем начинает уменьшаться
    .keywords = vacuum сжатие уменьшение база данных
settings-storage-section-acoustic = Акустические описания
settings-storage-section-app-data = Данные приложения
settings-storage-section-caches = Кеши
settings-storage-section-diagnostics = Диагностика
settings-storage-section-library = Медиатека
settings-storage-section-tempo = Темп
settings-storage-vectors = Векторы
    .description = Сколько весит каждое описание внутри library.db. В медиатеке, через которую прошёл проход анализа, это большая часть файла: пара килобайт на трек против пары сотен байт тегов
settings-storage-waveforms = Волновые формы
    .description = Полоса пиков каждого трека, сохранённая после первого воспроизведения; очищенные декодируются заново при следующем

## Settings: workspace
settings-workspace-apply-failed = Не удалось применить { $name }
settings-workspace-assets-add-failed = Не удалось добавить { $file }
settings-workspace-assets-adding = Добавление...
settings-workspace-assets-font-too-large = Этот шрифт больше { $size } МБ, а больше rox не загружает
settings-workspace-assets-hint = Файлы, которые сохраняются и экспортируются вместе с рабочим пространством. Шейдеры берут отсюда свои изображения, а добавленный здесь шрифт появляется в списке шрифтов на странице «Внешний вид»
settings-workspace-assets-kind-font = Шрифты
settings-workspace-assets-kind-image = Изображения
settings-workspace-assets-reveal = Показать папку
settings-workspace-assets-too-many-fonts = В этом рабочем пространстве уже столько шрифтов, сколько загружает rox
settings-workspace-assets-unknown-kind = Здесь рабочее пространство может содержать изображения и шрифты (TTF, OTF). SVG добавляется в разделе Значки вместо встроенного значка
settings-workspace-icons-doesnt-parse = { $file } не читается как SVG
settings-workspace-icons-embeds-image = { $file } встраивает изображение, а значок не может его содержать
settings-workspace-icons-edit = Изменить значки
settings-workspace-icons-filter = Фильтр значков
settings-workspace-icons-hint = Нарисуйте любой встроенный значок своим SVG. Сохранение или экспорт рабочего пространства его включает
settings-workspace-icons-none = Подходящих значков нет
settings-workspace-icons-none-replaced = Нет заменённых значков
settings-workspace-icons-not-replaceable = { $name } не является значком, который может заменить рабочее пространство
settings-workspace-icons-not-svg = { $file } не является файлом .svg
settings-workspace-icons-off = Значки рабочего пространства выключены в Оформлении. За пределами этой страницы rox рисует встроенные значки
settings-workspace-icons-replace = Заменить
settings-workspace-icons-replaced = Заменённые
settings-workspace-icons-reset = Сбросить
settings-workspace-icons-too-large = { $file } больше { $kib } КиБ
settings-workspace-icons-unreadable = Не удалось прочитать { $file }: { $reason }
settings-workspace-icons-unsaved = Не удалось сохранить { $file }: { $reason }
settings-workspace-card-author = Автор
settings-workspace-card-author-placeholder = Кто это сделал
settings-workspace-card-created = Создано { $date }
settings-workspace-card-created-updated = Создано { $created }, обновлено { $updated }
settings-workspace-card-description = Описание
settings-workspace-card-description-placeholder = К чему стремится этот внешний вид
settings-workspace-card-empty = У этого рабочего пространства нет карточки
settings-workspace-card-forked = На основе { $name }
settings-workspace-card-forked-by = На основе { $name }, автор { $author }
settings-workspace-card-hint = Карточка хранится в файле, так что её увидит тот, кому вы отдадите этот внешний вид
settings-workspace-card-license = Лицензия
settings-workspace-card-license-placeholder = Условия, на которых вы им делитесь
settings-workspace-card-save = Сохранить карточку
settings-workspace-card-updated = Обновлено { $date }
settings-workspace-card-version = Версия
settings-workspace-card-version-placeholder = Ваша собственная версия, в чём бы вы её ни считали
settings-workspace-card-website = Сайт
settings-workspace-card-website-placeholder = Где это живёт
settings-workspace-composition-closed = Окно рабочего пространства закрыто
settings-workspace-composition-hint = Наведите на строку, чтобы обвести её в окне.
composition-window-title = Композиция
icons-window-title = Значки
composition-convert-title = Преобразовать в холст
composition-convert-body = Кладёт макет этого окна на холст, одной сеткой или каждой группой вкладок как отдельным элементом, чтобы двигать, менять размер и класть слоями среди изображений, текста, шейдеров и целей рендера. Панели выглядят так же, пока вы не начнёте их расставлять.
composition-convert-undo = Отменить нельзя. Чтобы оставить этот макет как есть, сначала сохраните его: «Рабочее пространство», затем «Сохранить макет».
composition-convert-button = Преобразовать...
composition-convert-done = Это окно уже холст, а его элементы расставляются в режиме дизайна.
composition-convert-empty = В этом окне ещё нет панелей, так что преобразовывать нечего.
settings-workspace-empty = Пока нет рабочих пространств
settings-workspace-global-presets-empty = Пока нет глобальных пресетов
settings-workspace-global-presets-hint = Пресеты панелей, сохранённые как глобальные. Их видит каждое рабочее пространство, а шейдеры хранятся внутри них
settings-workspace-heavy = В распакованном виде занимает { $size } МБ, больше большинства оформлений
settings-workspace-hint = Рабочее пространство — это целый внешний вид: макеты, палитра, оформление; применение заменяет все три
settings-workspace-import-failed = Не удалось импортировать { $file }
settings-workspace-layout-name-placeholder = Название макета
settings-workspace-layouts-empty = Пока нет макетов
settings-workspace-layouts-hint = Основной и мини — это те два, между которыми переключает кнопка мини-плеера в строке меню. Макет с размером окна возвращает окну тот размер, с которым его покинули
settings-workspace-name-placeholder = Название рабочего пространства
settings-workspace-panel-preset-unknown-kind = Неизвестная панель
settings-workspace-panel-presets-empty = Пока нет пресетов панелей
settings-workspace-panel-presets-hint-after = в меню любой панели. Они принадлежат только этому рабочему пространству; в другом их не будет.
settings-workspace-panel-presets-hint-before = По одной настроенной панели в каждом, сохраняются из собственного меню панели и возвращаются через
settings-workspace-role-mini = Мини
settings-workspace-role-primary = Основной
settings-workspace-role-size = Размер окна
settings-workspace-section-assets = Файлы
settings-workspace-section-composition = Композиция
settings-workspace-section-global-presets = Глобальные пресеты
settings-workspace-section-icons = Значки
settings-workspace-section-layouts = Макеты
settings-workspace-section-panel-presets = Пресеты панелей
settings-workspace-section-workspaces = Рабочие пространства
settings-workspace-tree-empty-slot = Пустой слот
settings-workspace-tree-split = { $axis ->
        [rows] Строки
       *[columns] Столбцы
    }
settings-workspace-tree-split-placed = { $place ->
        [top] Сверху
        [middle] Посередине
        [bottom] Снизу
        [left] Слева
        [right] Справа
        [row] Строка { $n }
       *[column] Столбец { $n }
    }: { $axis ->
        [rows] строки
       *[columns] столбцы
    }
settings-workspace-tree-tabs = Вкладки
settings-workspace-tree-tabs-showing = Вкладки, на виду: { $name }
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Акустический анализ
settings-analyze-nothing-scanned = Пока нечего анализировать, ничего не просканировано
settings-common-active = Активно
settings-common-add = Добавить
settings-common-analyze-missing = Проанализировать недостающее
settings-common-built-in = Встроенное
settings-common-cancel = Отмена
settings-common-clear = Очистить
settings-common-copy = Копировать
settings-common-database = База данных
settings-common-delete = Удалить
settings-common-done = Готово
settings-common-download = Скачать
settings-common-program-folders = Папки программ
    .description = Папки, в которых программы ищутся раньше, чем в PATH, с разделителями как в PATH. Добавьте сюда папку Homebrew, если установленные через него программы отмечены как отсутствующие
settings-common-remove = Удалить
settings-common-rescan = Пересканировать
settings-common-reveal = Показать
settings-common-show-card = Показать карточку
settings-common-stop = Остановить
settings-common-stopping = Остановка...
settings-common-tags = Теги
settings-common-tracks-count = треков: { $count }
settings-common-use = Использовать
settings-confirm-apply-body = Это заменит ваши макеты, палитру и оформление на те, что в рабочем пространстве.
settings-confirm-apply-imported-body = Оно сохранено в ваши рабочие пространства. Применение прямо сейчас заменит ваши макеты, палитру и оформление на те, что в нём.
settings-confirm-clear = Очистить
settings-confirm-clear-embeddings-body = Описания уйдут, место вернётся. Чтобы получить их снова, придётся заново прогнать проход анализа по всем трекам медиатеки.
settings-confirm-clear-embeddings-title = Очистить то, что описала «{ $model }»?
settings-confirm-clear-measured-bpm-body = Каждый темп, который посчитал rox, вернётся в состояние «не измерено»; числа из тегов ваших файлов останутся. Чтобы получить их снова, придётся заново прогнать проход темпа по всем этим трекам.
settings-confirm-clear-measured-bpm-title = Очистить измеренные темпы?
settings-confirm-intake = Задать заново
settings-confirm-intake-body = Даты поступления в вашей медиатеке будут заменены, и вернуть их нельзя. Даты изменения могли поменяться после добавления трека, поэтому файл, который вы позже оценили или у которого изменили теги, может получить более позднюю дату.
settings-confirm-intake-title = Задать дату поступления заново для всех треков?
settings-confirm-overwrite-workspace-body = Это заменит сохранённое рабочее пространство текущим состоянием.
settings-confirm-overwrite-workspace-title = Перезаписать рабочее пространство «{ $name }»?
settings-confirm-remove-subsonic-body = Вход будет забыт, а треки сервера уйдут из медиатеки. Чтобы вернуть их, придётся снова подключиться и синхронизировать; выключение, наоборот, их сохраняет.
settings-confirm-remove-subsonic-title = Удалить «{ $name }»?
settings-library-remove-folder-body = Папка и её треки уходят из медиатеки, а файлы остаются на диске.
settings-confirm-delete-workspace-body = Это удалит сохранённое рабочее пространство, а текущий внешний вид останется как есть.
settings-confirm-delete-layout-body = Это удалит сохранённый макет, а все окна останутся как есть.
settings-confirm-delete-panel-preset-body = Это удалит сохранённый пресет, а все панели останутся как есть.
settings-confirm-delete-asset-body = Файл уходит из рабочего пространства, и всё, что его использует, останется без него.
settings-dictionary-delete-body = Это удалит загрузку размером { $size }, а уже романизированное останется.
settings-ffmpeg-delete-body = Это удалит загрузку размером { $size }. После этого для преобразования файлов и воспроизведения видеообложек понадобится другой FFmpeg.
settings-mlmodels-delete-body = Это удалит загрузку размером { $size }, а уже построенные векторы останутся.
settings-sidebar-data-folder = Папка данных
settings-sidebar-settings-file = Файл настроек

## Menubar
menu-about = О программе
menu-analyze-tempo = Проанализировать темп...
menu-application = Приложение
menu-apply-layout = Применить макет к этому окну
menu-apply-workspace = Применить рабочее пространство
menu-build-acoustic = Построить акустические векторы...
menu-chat = IRC
menu-close = Закрыть
menu-composition = Композиция
menu-console = Консоль
menu-design-mode = Режим дизайна
menu-discord = Discord
menu-empty-window = Пустое окно
menu-equalizer = Эквалайзер
menu-exit = Выход
menu-fill-sort-names = Заполнить имена для сортировки...
menu-help = Справка
menu-pick-color = Определить цвет
menu-romanize-library = Романизировать медиатеку...
menu-download-lyrics = Скачать недостающие тексты...
menu-find-duplicates = Найти дубликаты...
menu-go-to-time = Перейти к времени...
menu-tag-genres = Проставить жанры...
menu-health = Состояние библиотеки
menu-power-search = Расширенный поиск
menu-quick-play = Поиск
menu-command-palette = Палитра команд
menu-hide-menubar = Скрыть строку меню
menu-show-menubar = Показать строку меню
menu-import-workspace = Импортировать рабочее пространство...
menu-export-workspace = Экспортировать рабочее пространство...
menu-browse-workspaces = Обзор рабочих пространств...
menu-restore-earlier-layout = Вернуть прежний макет
menu-earlier-layout = { $when } ({ $ago })
menu-library = Медиатека
menu-measure-replaygain = Измерить ReplayGain...
menu-new-ellipsis = Создать...
menu-new-window = Новое окно
menu-new-window-from-layout = Новое окно из макета
menu-new-window-from-panel = Новое окно из панели
menu-no-layouts = Нет макетов
menu-no-presets = Нет пресетов
menu-no-workspaces = Нет рабочих пространств
menu-os-decorations = Оформление окон ОС
menu-overlay-shader = Шейдер наложения
menu-panel-built-in = Встроенное
menu-panel-new = Создать...
menu-panel-no-layouts = Нет макетов
menu-panel-no-presets = Нет пресетов
menu-panel-no-workspaces = Нет рабочих пространств
menu-panel-title = Меню
menu-panels = Панели
menu-panels-presets = Пресеты
menu-pause = Пауза
menu-playback = Воспроизведение
menu-remain-in-tray = Оставаться в трее
menu-report-issue = Сообщить о проблеме
menu-rescan-library = Пересканировать медиатеку
menu-save-layout = Сохранить макет
menu-save-workspace = Сохранить рабочее пространство
menu-section-analyze = Анализ
menu-section-app = Приложение
menu-section-interface = Интерфейс
menu-section-layouts = Макеты
menu-section-maintain = Обслуживание
menu-section-listening = Прослушивание
menu-section-session = Сеанс
menu-section-support = Поддержка
menu-section-track = Трек
menu-section-sleep = Таймер сна
menu-section-tuning = Настройка
menu-section-built-in-panels = Встроенные панели
menu-section-add-on-panels = Дополнительные панели
menu-section-saved = Сохранённые
menu-settings = Настройки
menu-signals = Сигналы
menu-song-theming = Окраска по треку
menu-stats = Статистика
menu-recap = Хронология
menu-tasks = Задачи
menu-update-available = Доступно обновление
menu-welcome = Приветствие
menu-window = Окно
menu-workspace = Рабочее пространство
menu-workspace-builtin-tag = Встроенное

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Показать: { $what }
native-menu-hide = Скрыть: { $what }
native-menu-turn-on = Включить: { $what }
native-menu-turn-off = Выключить: { $what }
native-menu-about = О программе { $what }
native-menu-check-updates = Проверить обновления...
native-menu-show-all = Показать все

## Workspaces
workspace-apply-body = Это заменит весь внешний вид: макеты, палитру, оформление.
workspace-apply-imported-body = Оно сохранено в ваши рабочие пространства. Применение прямо сейчас заменит весь внешний вид: макеты, палитру, оформление.
workspace-apply-updated-versions = Версия { $from } → { $to }
workspace-apply-updated-version = Теперь версия { $to }
workspace-apply-updated-body = Обновление сохранено поверх вашей копии из дополнений. Если применить его сейчас, оно заменит весь вид: раскладки, палитру, оформление. «Вернуть прежний вид» вернёт тот, что у вас сейчас.
workspace-applied-title = Применено «{ $name }»
workspace-restored-title = Возвращено «{ $name }»
workspace-applied-body = Заменённый вид хранится до следующего применения.
workspace-restore-previous = Вернуть прежний вид
workspace-restore-earlier-failed = Не удалось вернуть этот макет
workspace-refreshed-title = { $name } обновлено до этой версии
workspace-refreshed-added = Добавлено: { $names }.
workspace-refreshed-replaced = Обновлено: { $names }.
workspace-refreshed-removed = Удалено: { $names }.
workspace-refreshed-undo = Отменить
workspace-refreshed-undo-failed = Не удалось отменить обновление
workspace-refreshed-part-colours = цвета
workspace-refreshed-part-appearance = оформление
workspace-refreshed-part-files = файлы
workspace-refreshed-part-icons = значки
workspace-refreshed-part-signals = сигналы
workspace-refreshed-part-backdrop-shader = шейдер фона
workspace-refreshed-part-backdrop-renderer = рендерер фона
workspace-refreshed-part-main-layout = основной макет
workspace-refreshed-part-mini-layout = мини-макет
workspace-refreshed-part-screen-shader = экранный шейдер
settings-workspace-from-addons = Из дополнений
settings-workspace-update-available = Есть обновление
settings-workspace-previous = Последнее применение заменило «{ $name }». Он хранится до следующего.
settings-workspace-previous-unnamed = Последнее применение заменило вид без названия. Он хранится до следующего.
workspace-apply-screen-shader-named = Накладывает шейдер { $name } поверх всего окна.
workspace-apply-screen-shader-plain = Накладывает шейдер наложения поверх всего окна.
workspace-apply-icons = { $count ->
    [one] Заменяет { $count } встроенный значок
    [few] Заменяет { $count } встроенных значка
    [many] Заменяет { $count } встроенных значков
   *[other] Заменяет { $count } встроенного значка
}
workspace-apply-shader-count = { $count ->
    [one] Включает { $count } шейдер: { $names }
    [few] Включает { $count } шейдера: { $names }
    [many] Включает { $count } шейдеров: { $names }
   *[other] Включает { $count } шейдера: { $names }
}
workspace-apply-shaders-approve-body = Подтверждение позволит им работать на этой машине. Без них он будет проще. В любом случае они останутся сохранены в рабочем пространстве.
workspace-apply-shaders-plain-body = Часть внешнего вида создаётся шейдерами. Без них он будет проще. В любом случае они останутся сохранены в рабочем пространстве.
workspace-byline-author = автор { $author }
workspace-byline-version = версия { $version }
workspace-context-add-panel = Добавить панель
workspace-dialog-apply = Применить
workspace-dialog-apply-title = Применить «{ $name }»?
workspace-dialog-approve-apply = Подтвердить и применить
workspace-dialog-cancel = Отмена
workspace-dialog-close = Закрыть
workspace-dialog-close-title = Закрыть «{ $name }»?
workspace-dialog-convert-title = Преобразовать этот макет в холст?
workspace-dialog-convert-one = Одной сеткой
workspace-dialog-convert-one-body = «Одной сеткой» оставляет макет как есть, вместе с разделителями, в одной сетке, которую вы двигаете и меняете в размере целиком.
workspace-dialog-convert-each = Каждую группу отдельно
workspace-dialog-convert-each-body = «Каждую группу отдельно» превращает каждую группу вкладок в свою сетку, там же, где она сейчас, чтобы двигать её, менять размер и класть слоями по отдельности. Разделителей между группами больше нет, и размер одной группы уже не сдвигает соседей.
workspace-dialog-convert-body = В обоих случаях панели выглядят так же, пока вы их не расставите. Отменить нельзя, поэтому сначала сохраните макет, если захотите к нему вернуться.
workspace-convert-already = Это окно уже холст.
workspace-convert-empty = Преобразовывать нечего: в этом окне ещё нет панелей.
workspace-export-body = Эти сведения попадут в файл, и их увидит каждый, кто его откроет. Сохранённое рабочее пространство тоже их запомнит.
workspace-export-body-once = Эти сведения попадут в файл, и их увидит каждый, кто его откроет.
workspace-export-fork = Экспортировать как свою версию
    .description = Начинается со своих сведений и указывает оригинал. Выключите, чтобы оставить название и сведения оригинала.
workspace-export-unnamed = Своей версии нужно своё название.
workspace-export-name = Название
workspace-dialog-export = Экспорт
workspace-dialog-layout-name-placeholder = Название макета
workspace-dialog-not-now = Не сейчас
workspace-dialog-overwrite = Перезаписать
workspace-dialog-overwrite-title = Перезаписать «{ $name }»?
workspace-dialog-delete-title = Удалить «{ $name }»?
workspace-dialog-remove-title = Удалить «{ $name }»?
workspace-dialog-save = Сохранить
workspace-dialog-save-layout-title = Сохранить макет
workspace-dialog-save-workspace-title = Сохранить рабочее пространство
workspace-dialog-with-shaders = С шейдерами
workspace-dialog-without-shaders = Без шейдеров
workspace-dialog-workspace-name-placeholder = Название рабочего пространства
workspace-drop-add-queue = Добавить в очередь
workspace-drop-play-now = Воспроизвести сейчас
workspace-hint-or = или
workspace-hint-then = затем
workspace-import = Импорт
workspace-launcher-hint = Добавьте первую панель, чтобы начать сборку, или выберите готовое в меню «Рабочее пространство > Применить рабочее пространство»
workspace-launcher-need-help = Нужна помощь?
workspace-launcher-open-welcome = Открыть окно приветствия
workspace-launcher-title = Пустое окно
workspaces-window-title = Обзор рабочих пространств
workspaces-window-heading = Обзор рабочих пространств
workspaces-window-lead = Выберите одно, чтобы применить его. Рабочее пространство > Вернуть прежний макет возвращает то, что было.
workspaces-window-count = { $count ->
    [one] { $count } рабочее пространство
    [few] { $count } рабочих пространства
    [many] { $count } рабочих пространств
   *[other] { $count } рабочих пространств
}
workspaces-window-shelf-all = Все
workspaces-window-shelf-built-in = Встроенные
workspaces-window-shelf-saved = Сохранённые
workspaces-window-find-placeholder = Поиск рабочих пространств
workspaces-window-none = Нет подходящих рабочих пространств
workspaces-window-tag-live = Используется
workspaces-window-export = Экспорт
workspaces-window-delete = Удалить
workspaces-window-delete-ask = Удалить { $name }?
workspaces-window-get-more = Получить ещё
workspace-layout-apply-body = Это заменит текущий макет этого окна.
workspace-layout-overwrite-body = Это заменит сохранённый макет текущим.
workspace-layout-preset-restore-failed = Пресет макета этого окна не удалось восстановить, поэтому оно открылось пустым.
workspace-layout-restore-failed = Сохранённый макет не удалось восстановить, поэтому это окно открылось пустым.
workspace-mini-tip-back = Назад к полному макету
workspace-mini-tip-shrink = Свернуть до мини-плеера
workspace-overwrite-body = Это заменит сохранённое рабочее пространство текущим внешним видом.
workspace-panel-locked-close-body = Эта панель закреплена на месте. Закрытие уберёт её из макета.
workspace-trash-title = { $count ->
    [one] Отправить { $count } файл в корзину?
    [few] Отправить { $count } файла в корзину?
    [many] Отправить { $count } файлов в корзину?
   *[other] Отправить { $count } файла в корзину?
}
workspace-trash-body = Отправленные в корзину файлы уходят из медиатеки и из своих папок и остаются в системной корзине, пока её не очистят.
workspace-dialog-trash = В корзину
workspace-trash-done = { $count ->
    [one] В корзину отправлен { $count } файл
    [few] В корзину отправлено { $count } файла
    [many] В корзину отправлено { $count } файлов
   *[other] В корзину отправлено { $count } файла
}
workspace-trash-failed = Не удалось отправить в корзину: { $failed } из { $count }
workspace-trash-not-files = В корзину можно отправить только треки, которые лежат отдельным файлом
workspace-save-current = Сохранить текущее
workspace-screen-shader-hint-before = Выключить в любой момент можно через
workspace-workspace-restore-failed = Макет рабочего пространства не удалось восстановить, поэтому это окно открылось пустым.

## Tasks window
tasks-acoustic-all-described = { $label } описывает все просканированные треки ({ $count })
tasks-acoustic-off = Описание того, как звучат треки, выключено в настройках, в разделе «Медиатека»
tasks-acoustic-partial = { $label } описывает { $embedded } из { $total } просканированных треков
tasks-analyzing = Анализ { $progress }
tasks-bake-writing = Запись тегов...
tasks-chip-count = задач: { $count }
tasks-convert-starting = Запуск ffmpeg...
tasks-converting = Преобразование { $progress }
tasks-count-of-total = { $done } из { $total }
tasks-embedding = Встраивание { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } в { $workers }
tasks-import-failed = Последний импорт не удался: { $error }
tasks-import-reading = Чтение списка любимого...
tasks-import-unmatched = Без совпадений в этой медиатеке: { $count }
tasks-importing = Импорт { $progress }
tasks-job-acoustic = Акустический анализ
tasks-job-convert = Преобразование звука
tasks-job-loved-import = Любимые треки Last.fm
tasks-job-plays-import = Счетчики прослушиваний Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Сканирование медиатеки
tasks-job-tempo = Анализ темпа
tasks-last-pass-stopped = Последний проход остановлен: { $reason }
tasks-last-run-finished = Последний запуск завершён, сделано: { $count }
tasks-last-run-stopped = Последний запуск остановлен после { $count }
tasks-library-busy = Медиатека занята
tasks-library-scanning = Идёт сканирование медиатеки
tasks-measuring = Измерение { $progress }
tasks-model-downloading = Модель ещё скачивается
tasks-no-library-window = Ни одного окна медиатеки не открыто, поэтому отсюда это не запустить
tasks-nothing-to-measure = Пока нечего измерять, ничего не просканировано
tasks-nothing-to-analyze = Пока нечего анализировать, ничего не просканировано
tasks-rg-all-gain = Усиление для воспроизведения есть у всех треков ({ $count })
tasks-rg-partial = У { $missing } из { $total } треков нет усиления
tasks-scan-folder-count = { $count ->
    [one] { $count } папка
    [few] { $count } папки
    [many] { $count } папок
   *[other] { $count } папки
}
tasks-scan-last-scanned = { $folders }, последнее сканирование { $ago } назад
tasks-scan-never-scanned = { $folders }, ни разу не сканировалось
tasks-scan-no-folders = Пока не добавлено ни одной папки. Добавьте её в настройках, в разделе «Медиатека»
tasks-start-analyze-missing = Проанализировать недостающее
tasks-start-measure-missing = Измерить недостающее
tasks-start-rescan = Пересканировать
tasks-stop = Остановить
tasks-stopping = Остановка...
tasks-tempo-all = Темп есть у всех треков ({ $count })
tasks-tempo-counted = Треков с темпом: { $count }
tasks-tempo-off = Определение темпа треков выключено в настройках, в разделе «Медиатека»
tasks-tempo-partial = У { $missing } из { $total } треков нет темпа
tasks-tempo-refused = Треков, в которых rox не расслышал ритм: { $count }
tasks-timing = Определение темпа { $progress }
tasks-filling = Заполнение { $progress }
tasks-job-sortnames = Имена для сортировки
tasks-sortnames-all = Имя для сортировки есть у всех исполнителей ({ $count })
tasks-sortnames-non-latin = , из них не латиницей: { $count }, { $estimate }
tasks-sortnames-nothing = Пока нечего искать, ничего не просканировано
tasks-sortnames-partial = У { $missing } из { $total } исполнителей нет имени для сортировки
tasks-start-fill-missing = Заполнить недостающее
tasks-job-romanize = Романизация
tasks-reading-takes = , их чтение займёт { $estimate }
tasks-romanize-all = Имена для сортировки есть у всех { $count } названий, альбомов и исполнителей
tasks-romanize-nothing = Пока нечего читать, ничего не просканировано
tasks-romanize-partial = У { $missing } из { $total } названий, альбомов и исполнителей нет имени для сортировки
tasks-romanizing = Чтение { $progress }
tasks-romanize-skipped = Пропущено без японского словаря: { $count }
tasks-romanize-skipping = Из них { $kanji } — кандзи, им нужен японский словарь из Настройки > Медиатека
tasks-start-romanize = Романизировать
tasks-tip = Открыть задачи медиатеки
tasks-window-title = rox - Задачи
tasks-working-out-missing = Разбираемся, чего не хватает

## Stats window
stats-artist-chip = Исполнитель: { $artist }
stats-artist-clear = Вернуться ко всему
stats-artists-aside = нажмите на исполнителя, чтобы показать только его
stats-bars-daily = Столбцы по дням, щёлкните по одному, чтобы открыть день
stats-bars-days = Столбцы по { $days } дн., щёлкните по одному, чтобы открыть период
stats-bars-hourly = Столбцы по часам, ближе не приблизить
stats-bars-hours = Столбцы по { $hours } ч, щёлкните по одному, чтобы открыть его день
stats-bars-weekly = Столбцы по неделям, щёлкните по одному, чтобы открыть неделю
stats-bucket-days = с { $from } по { $to }
stats-bucket-hours = { $date }, с { $from } до { $to }
stats-bucket-listens = { $count ->
    [one] { $count } прослушивание ({ $date })
    [few] { $count } прослушивания ({ $date })
    [many] { $count } прослушиваний ({ $date })
   *[other] { $count } прослушивания ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = и { $rest }
stats-change-against = { $period ->
    [week] по сравнению с неделей до этого
    [month] по сравнению с 30 днями до этого
    [year] по сравнению с годом до этого
    [day] по сравнению с днём до этого
   *[days] { $days ->
        [one] по сравнению с { $days } днём до этого
        [few] по сравнению с { $days } днями до этого
        [many] по сравнению с { $days } днями до этого
       *[other] по сравнению с { $days } днями до этого
    }
}
stats-change-none = { $period ->
    [week] за неделю до этого ничего
    [month] за 30 дней до этого ничего
    [year] за год до этого ничего
    [day] накануне ничего
   *[days] { $days ->
        [one] за { $days } день до этого ничего
        [few] за { $days } дня до этого ничего
        [many] за { $days } дней до этого ничего
       *[other] за { $days } дня до этого ничего
    }
}
stats-chart-end-day = Полночь
stats-chart-start-all = Первое прослушивание
stats-chart-start-month = 30 дней назад
stats-chart-start-week = 7 дней назад
stats-chart-start-year = Год назад
stats-click-opens = Клик открывает статистику
stats-click-section = Клик
stats-count-menu = Счётчик
    .description = За какое скользящее окно число считает прослушивания; во всплывающем списке всегда есть все окна
stats-empty-all = Пока нет прослушиваний
stats-empty-range = В этом диапазоне нет прослушиваний
stats-empty-repeats = В этом диапазоне ни один трек не прослушан больше одного раза
stats-headline-artist = { $artist }, { $range }
stats-library-aside = что у вас есть, но не звучит
stats-library-held = { $tracks } треков, { $size } в памяти
stats-library-never = ни разу не прослушаны
stats-library-never-play = Перемешать
stats-library-once = прослушаны один раз
stats-library-once-play = Дать второй шанс
stats-library-played = { $count ->
    [one] { $played } из { $tracks } трека прослушаны хотя бы раз
    [few] { $played } из { $tracks } треков прослушаны хотя бы раз
    [many] { $played } из { $tracks } треков прослушаны хотя бы раз
   *[other] { $played } из { $tracks } трека прослушаны хотя бы раз
}
stats-library-quiet = { $count ->
    [one] альбом не звучал год
    [few] альбома не звучали год
    [many] альбомов не звучали год
   *[other] альбома не звучали год
}
stats-library-quiet-play = Включить один
stats-measure-plays = Прослушивания
stats-measure-time = Время
stats-now = Сейчас
stats-open = Открыть статистику
stats-open-on-click = Открывать статистику по клику
    .description = Клик по виджету открывает окно статистики, полную запись прослушиваний
stats-play-these-tracks = Воспроизвести эти треки
stats-play-this-track = Воспроизвести этот трек
stats-plays-count = { $count ->
    [one] { $count } прослушивание
    [few] { $count } прослушивания
    [many] { $count } прослушиваний
   *[other] { $count } прослушивания
}
stats-range-all = За всё время
stats-range-all-short = Всё
stats-range-day-short = День
stats-range-month = В этом месяце
stats-range-month-short = Месяц
stats-range-span = С { $from } по { $to }
stats-range-today = Сегодня
stats-range-week = На этой неделе
stats-range-week-short = Неделя
stats-range-year = В этом году
stats-range-year-short = Год
stats-rank-new = новый
stats-readout-section = Показания
stats-section-albums-by = Топ альбомов исполнителя { $artist }
stats-section-alongside = Звучали рядом
stats-section-genres-of = Топ жанров исполнителя { $artist }
stats-section-last-listens = Последние прослушивания
stats-section-library = Ваша медиатека
stats-section-listens = Прослушивания
stats-section-listens-over-time = Прослушивания по времени
stats-section-recent-listens = Недавние прослушивания
stats-section-time = Время прослушивания
stats-section-time-over-time = Время прослушивания по периодам
stats-section-top-albums = Топ альбомов
stats-section-top-artists = Топ исполнителей
stats-section-top-genres = Топ жанров
stats-section-top-playlists = Лучшие плейлисты
stats-section-top-stations = Лучшие станции
stats-section-top-tracks = Топ треков
stats-section-tracks-by = Топ треков исполнителя { $artist }
stats-show-change = Показывать изменение
    .description = Добавить плашку с тем, как окно смотрится против предыдущего, вверх или вниз; у «За всё время» позади ничего нет
stats-show-number = Показывать число
    .description = Рисовать счётчик рядом со значком; если выключить, останется голый значок, а числа появятся при наведении
stats-since = с { $date }
stats-station-no-songs = За этот период названий песен не прозвучало
stats-title = Виджет статистики
stats-tooltip-listens = Прослушивания
stats-unknown-row = Нет в вашей библиотеке; включите его из панели «История»
stats-window-title = rox - Статистика

## Хронология: календарный год прослушивания на одной странице

recap-all-headline = С { $year } года музыка звучала { $time }
recap-all-rows = Одна линия на год
recap-all-rows-sub = нажмите на год, чтобы открыть его
recap-all-years = Все годы
recap-arrivals = Новинки
recap-arrivals-sub = альбомы в том порядке, в котором они появились
recap-breadth = Широта
recap-breadth-albums = Альбомы
recap-breadth-artists = Исполнители
recap-breadth-before = { $count } в { $year }
recap-breadth-mark = Метка показывает уровень { $year } года
recap-breadth-songs = Песни
recap-breadth-sub = сколько разной музыки
recap-card-day = Самый долгий день
recap-card-hour = Самый активный час
recap-card-measured = Измерено vs оценено
recap-card-month = Самый активный месяц
recap-card-new = Впервые услышано
recap-card-weekday = Самый активный день недели
recap-click-play = Нажмите, чтобы воспроизвести
recap-clock = Часы прослушивания
recap-clock-usual = Обычно { $hour }
recap-colours = Цвета жанров
recap-colours-shift = Сдвиг
recap-colours-spectrum = Спектр
recap-colours-tonal = Тональный
recap-copy = Копировать изображение
recap-day-headline = { $day }: музыка звучала { $time }
recap-day-longest = Самый долгий день { $year } года
recap-days = День за днём
recap-days-hint = Нажмите на день, чтобы открыть его
recap-days-sub = каждый день в цвете того, кому он достался
recap-decade = { $year }-е
recap-decade-unknown = Неизвестно
recap-decades = Музыка по десятилетиям
recap-decades-sub = когда вышло то, что вы слушали
recap-empty = Пока ничего не прослушано
recap-eras = Периоды
recap-eras-sub = кому принадлежал год и когда
recap-estimated = { $time } посчитано по длине трека
recap-genres = Жанры в течение года
recap-genres-hint = Нажмите на месяц, чтобы открыть его
recap-genres-sub = из чего состояли месяцы
recap-habit-concentration = Концентрация
recap-habit-concentration-means = Время на десять самых прослушиваемых исполнителей
recap-habit-consistency = Постоянство
recap-habit-consistency-means = Дни, когда вы что-то слушали
recap-habit-discovery = Открытия
recap-habit-discovery-means = Время на песни, новые для вас
recap-habit-replay = Повторы
recap-habit-replay-means = Прослушивания, которые были повторами
recap-habit-variance = Разброс
recap-habit-variance-means = Насколько неровными были дни
recap-habits = Отпечаток
recap-habits-hint = Постоянство: дни, когда вы что-то слушали. Открытия: время на песни, новые для вас. Разброс: насколько неровными были дни. Концентрация: время на десять самых прослушиваемых исполнителей. Повторы: прослушивания, которые были повторами.
recap-headline = В { $year } году музыка звучала { $time }
recap-hours = Час за часом
recap-image-failed = Не удалось создать изображение: { $error }
recap-lifelines = Линии жизни
recap-lifelines-sub = первое прослушивание, последнее и пик
recap-measured = { $time } измерено во время воспроизведения
recap-moment-arrival = { $songs ->
    [one] Появляется { $artist }: { $songs } песня за день, раньше не звучала
    [few] Появляется { $artist }: { $songs } песни за день, раньше ни одна не звучала
    [many] Появляется { $artist }: { $songs } песен за день, раньше ни одна не звучала
   *[other] Появляется { $artist }: { $songs } песни за день, раньше ни одна не звучала
}
recap-moment-first = Первое прослушивание года: { $title }, { $artist }
recap-moment-longest = Самый долгий день: { $time }
recap-moment-return = { $months ->
    [one] { $artist } возвращается после { $months } месяца тишины
    [few] { $artist } возвращается после { $months } месяцев тишины
    [many] { $artist } возвращается после { $months } месяцев тишины
   *[other] { $artist } возвращается после { $months } месяца тишины
}
recap-moment-return-years = { $years ->
    [one] { $artist } возвращается после { $years } года тишины
    [few] { $artist } возвращается после { $years } лет тишины
    [many] { $artist } возвращается после { $years } лет тишины
   *[other] { $artist } возвращается после { $years } года тишины
}
recap-moment-whole = { $times ->
    [one] { $album }: от начала до конца
    [few] { $album }: от начала до конца { $times } раза
    [many] { $album }: от начала до конца { $times } раз
   *[other] { $album }: от начала до конца { $times } раза
}
recap-moments = Моменты
recap-moments-sub = с датой, и каждый можно повторить
recap-month-busiest = Самый насыщенный месяц { $year } года
recap-month-headline = { $month }: музыка звучала { $time }
recap-month-of-year = { $month } { $year }
recap-month-share = { $share } от { $year } года
recap-new-artists = { $count ->
    [one] { $count } новый исполнитель
    [few] { $count } новых исполнителя
    [many] { $count } новых исполнителей
   *[other] { $count } нового исполнителя
}
recap-new-songs = { $count ->
    [one] { $count } новая песня
    [few] { $count } новые песни
    [many] { $count } новых песен
   *[other] { $count } новой песни
}
recap-open = Хронология
recap-replay = Повторить
recap-replay-day = Повторить день
recap-replay-nothing = В библиотеке нет ничего из того, что звучало тогда
recap-replay-week = Повторить неделю
recap-ridges = Одна линия на неделю, январь сзади и декабрь спереди, с понедельника по воскресенье слева направо, поднимается с часами прослушивания
recap-ridges-hint = Наведите на линию, чтобы увидеть, что вы слушали на той неделе, и нажмите, чтобы открыть её
recap-ridges-rows = Одна строка на неделю, январь сверху и декабрь снизу, с понедельника по воскресенье слева направо, тем плотнее, чем больше вы слушали
recap-ridges-rows-hint = Наведите на строку, чтобы увидеть, что вы слушали на той неделе, и нажмите, чтобы открыть её
recap-save = Сохранить изображение
recap-sittings-hint = Каждый блок это один сеанс, а нажатие повторяет с него
recap-style = Стиль
recap-style-plate = Пластина
recap-style-poster = Постер
recap-style-print = Печать
recap-style-vector = Вектор
recap-style-wire = Каркас
recap-taste = Как менялся ваш вкус
recap-taste-hint = Каждый год нарисован одной высоты, поэтому и тихий год показывает, из чего он состоял
recap-taste-sub = время каждого года по жанрам, как доля этого года
recap-thats = Это { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Ваш обычный год
recap-weeks = Неделя за неделей
recap-window-title = rox - Хронология
recap-week = { $from } по { $to }
recap-week-busiest = Самая насыщенная неделя { $year } года
recap-week-click = Нажмите, чтобы открыть эту неделю
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, больше всего { $artist }
recap-week-days-sub = каждый час тем ярче, чем больше вы слушали
recap-week-headline = На той неделе музыка звучала { $time }
recap-week-most = Чаще всего на этой неделе
recap-week-nothing = Из этой недели в библиотеке нечего воспроизвести
recap-week-quiet = Ничего не слушали
recap-week-song = { $title }, { $artist }
recap-year-label = Год
stats-export-range = Экспортировать прослушивания: { $range }
stats-export-artist = Только { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Не удалось экспортировать прослушивания

## Панель приветствия и карточки виджета статистики

greeting-afternoon = Добрый день
greeting-afternoon-from = День с
    .description = Час, с которого начинается дневное приветствие
greeting-evening = Добрый вечер
greeting-evening-from = Вечер с
    .description = Час, с которого начинается вечернее приветствие
greeting-hours-section = Часы
greeting-morning = Доброе утро
greeting-morning-from = Утро с
    .description = Час по часам этого компьютера, с которого начинается утреннее приветствие
greeting-night = Не спится?
greeting-night-from = Ночь с
    .description = Час, с которого начинается ночное приветствие. Два приветствия на один час убирают более раннее
greeting-show-totals = Показывать итоги библиотеки
    .description = Строка под приветствием с числом треков, альбомов, исполнителей и общим временем библиотеки
greeting-text-section = Текст
greeting-text-size = Размер текста
greeting-title = Приветствие
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Значки карточек
    .description = Значок рядом с подписью каждой карточки
stats-card-none = Пока ничего
stats-card-plays = Прослушивания
stats-card-top-album = Главный альбом
stats-card-top-artist = Главный исполнитель
stats-cards-section = Карточки
stats-layout = Вид
    .description = Компактно ставит значок и число в одну строку; Карточки рисует каждый показатель карточкой в ряду с переносом
stats-layout-cards = Карточки
stats-layout-compact = Компактно

## Очистка истории прослушиваний: подтверждение, которое показывают окно
## статистики и страница хранилища, и число в их строках.

listens-clear-body = { $imported } из { $total } прослушиваний пришли из импорта Last.fm: с датой там, где её знал аккаунт, и разбросаны по годам там, где осталось только число. Очистить только их означает сохранить прослушивания, которые rox видел сам; очистить всё означает оставить библиотеку без истории.
listens-clear-body-plain = { $listens }, ни одного из импорта: rox видел каждое сам. Очистка оставит библиотеку без истории.
listens-clear-button = Очистить историю
listens-clear-everything = Очистить всё
listens-clear-imported = Очистить импортированные
listens-clear-title = Очистить историю прослушиваний?
listens-count = { $count ->
    [one] { $count } прослушивание
    [few] { $count } прослушивания
    [many] { $count } прослушиваний
   *[other] { $count } прослушивания
}

## Library health window

health-caption-art = { $albums } из { $total }, { $tracks }
health-caption-duplicates = { $groups } на { $tracks }
health-caption-formats = { $unwritable } из { $total }
health-caption-gaps = { $albums } из { $total }
health-caption-missing = { $missing } отсутствует из { $total }
health-caption-sort = Исполнители альбома { $album_artists }, альбомы { $albums }, названия { $titles }
health-caption-split = { $tagged } с тегами, { $measured } измерено, { $missing } отсутствует
health-caption-split-refused = { $tagged } с тегами, { $measured } измерено, { $missing } отсутствует, { $refused } без ритма
health-checks-menu = Учитываемые теги
    .description = Какие из пяти основных тегов учитывает показание; во всплывающем списке всегда показаны все
health-click-opens = Клик открывает состояние библиотеки
health-click-section = Клик
health-complete = Пропусков нет
health-count-groups = { $count ->
    [one] { $count } группа
    [few] { $count } группы
    [many] { $count } групп
   *[other] { $count } группы
}
health-desc-acoustic = Треки без акустического отпечатка: похожее по звучанию для них не подобрать.
health-desc-art = Альбомы без обложки: ни внутри файлов, ни картинкой рядом с ними.
health-desc-duplicates = Группы треков с одинаковым исполнителем и названием и примерно одинаковой длительностью.
health-desc-gaps = Альбомы, в нумерации треков которых пропущен номер или у трека номера нет вовсе.
health-desc-genre = Треки, в файлах которых не указан жанр.
health-desc-rating = Треки, которым вы ещё не поставили оценку.
health-desc-replaygain = Треки без замера громкости: они звучат громче или тише остальных.
health-desc-sort-names = Сколько имён имеют имя для сортировки, то есть написание, которое определяет место в алфавитном порядке.
health-desc-tempo = Треки без темпа, а именно его читают сортировка и подбор по BPM.
health-desc-writable = Треки в форматах, которые rox читает, но не может записать в них теги. Редкая разновидность фрагментированных MP4 тоже отказывает в записи, и здесь она не учтена.
health-desc-year = Треки без года выпуска.
health-drill = Показать эти
health-fix-analyze = Проанализировать недостающее
health-fix-duplicates = Открыть дубликаты
health-fix-genres = Проставить жанры
health-fix-measure = Измерить недостающее
health-fix-fill = Заполнить недостающее
health-measuring-art = Проверка обложек, { $done } из { $total }
health-measuring-duplicates = Сопоставление дубликатов
health-measuring-formats = Чтение форматов файлов
health-measuring-gaps = Проверка номеров треков
health-open = Открыть состояние библиотеки
health-open-on-click = Открывать состояние библиотеки по клику
    .description = Клик по виджету открывает окно состояния библиотеки, где показано, как разложено покрытие
health-overview-complete = { $complete } из { $total } полностью с тегами
health-overview-missing = { $missing } отсутствует
health-readout-section = Показания
health-running = Выполняется
health-section-audio = Аудио
health-section-files = Файлы и структура
health-section-overview = Обзор
health-section-tags = Теги
health-show-percent = Показывать процент
    .description = Рисовать покрытие рядом со значком; если выключить, останется голый значок, а числа появятся при наведении
health-tile-acoustic = Акустические векторы
health-tile-album = Альбом
health-tile-art = Обложка альбома
health-tile-artist = Исполнитель
health-tile-duplicates = Дубликаты
health-tile-gaps = Пропуски в альбомах
health-tile-genre = Жанр
health-tile-rating = Оценка
health-tile-replaygain = ReplayGain
health-tile-sort-names = Имена для сортировки
health-tile-tempo = Темп
health-tile-writable = Без поддержки
health-tile-year = Год
health-tile-title = Название
health-tooltip-missing = Отсутствующие теги
health-waiting = Ожидание
health-widget-title = Виджет состояния
health-window-title = rox - Состояние библиотеки

## Power search window

power-search-open = Открыть в расширенном поиске
power-search-hide-column = Скрыть столбец
power-search-save = Сохранить как
search-seed-caption = { $source }: { $count }
search-window-title = rox - Расширенный поиск

## About window
about-back = Назад
about-check-failed = Не удалось связаться с GitHub
about-check-for-updates = Проверить обновления
about-checking = Проверка...
about-download = Скачать
about-downloading = Скачивание... { $percent }%
about-get-it = Получить
about-license-lead = rox — это свободное ПО под GNU AGPLv3. Исходный код лежит на
about-major-backup = Копии изменённых файлов остаются в папке backup/{ $current } внутри папки данных.
about-major-candidate = Это кандидат в выпуски.
about-major-confirm = Скачать и установить
about-major-converts = v{ $version } преобразует настройки, рабочие пространства и медиатеку в новый формат, который rox v{ $major } прочитать не сможет.
about-major-elsewhere = Вышла новая основная версия v{ $version }. Она устанавливается из последнего выпуска rox v{ $major }.
about-major-update = Обновить до v{ $version }
about-notice-lead = Копия лицензии должна была прийти вместе с программой. Если нет, смотрите
about-release-notes = Заметки о выпуске
about-restart-now = Перезапустить сейчас
about-third-party = Лицензии компонентов
about-up-to-date = У вас последняя версия
about-update-failed = Обновление не удалось: { $error }
about-version-available = Доступна версия { $version }
about-version-ready = Версия { $version } готова
about-window-title = rox - О программе

## FFmpeg setup window

ffmpeg-setup-open = Настроить FFmpeg...
ffmpeg-setup-title = Настройка FFmpeg
ffmpeg-setup-about = rox использует FFmpeg для преобразования файлов и воспроизведения видеообложек.
ffmpeg-setup-missing = На этом компьютере он не установлен.
ffmpeg-setup-set-path = FFmpeg, указанный в настройках, не запускается: { $path }. При скачивании эта настройка будет очищена.
ffmpeg-setup-label-download = Загрузка
ffmpeg-setup-label-from = Источник
ffmpeg-setup-label-license = Лицензия
ffmpeg-setup-label-folder = Папка
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } на диске)
ffmpeg-setup-from-imageio = { $host }, пакет проекта imageio
ffmpeg-setup-from-riedl = { $host }, сборка Мартина Ридля (Martin Riedl)
ffmpeg-setup-license = GPL версии 3 или новее
ffmpeg-setup-choose = Выбрать файл...
ffmpeg-setup-testing = Проверка, запускается ли файл
ffmpeg-setup-downloading = Скачивание FFmpeg: { $done } из { $total }
ffmpeg-setup-wrong-file = Скачанный файл не тот, который ожидает rox, поэтому он удалён. Ничего не установлено.
ffmpeg-setup-wont-run = FFmpeg скачан, но в этой системе не запускается, поэтому он удалён.
ffmpeg-setup-failed = Не удалось скачать FFmpeg: { $reason }
ffmpeg-setup-no-build = Для этой системы нет загрузки FFmpeg. Установите FFmpeg самостоятельно или выберите его файл.
ffmpeg-setup-ready = FFmpeg готов к работе.

## Licenses window

licenses-none-match = Ничего не найдено.
licenses-repository = Репозиторий
licenses-search = Поиск по названию или лицензии
licenses-source = Источник
licenses-unnamed = Лицензия не указана
licenses-window-title = rox - Лицензии

## Launch failures
launch-window-failed = rox не удалось открыть окно: { $reason }. Проверьте, что rox запущен внутри сеанса рабочего стола.
launch-no-display = rox негде открыть окно: не заданы ни WAYLAND_DISPLAY, ни DISPLAY. Запустите rox внутри сеанса рабочего стола.
launch-no-wayland = rox не удалось подключиться к композитору Wayland по адресу { $socket }. Проверьте, что сеанс рабочего стола запущен и WAYLAND_DISPLAY указывает на его сокет.
launch-no-wayland-x11 = DISPLAY тоже задана: уберите WAYLAND_DISPLAY, чтобы запустить rox под X11.
launch-no-x11 = rox не удалось подключиться к дисплею X11 { $display }: { $reason }. Проверьте, что X-сервер запущен и этому пользователю разрешено подключаться.
launch-no-gpu = rox не удалось запустить графический драйвер: { $reason }. Проверьте, что для этой видеокарты установлен драйвер Vulkan.
launch-not-answering = rox уже запущен с этой папкой данных, но не ответил за 5 секунд. Если его окно не отвечает, закройте его или завершите процесс, затем снова запустите rox.
launch-not-answering-pid = Его идентификатор процесса: { $pid }.
launch-consent-title = Преобразовать эти данные для rox v2?
launch-consent = Эту папку данных последней использовала v{ $version }.
launch-consent-copies = Сначала rox копирует файлы v{ $version } в папку backup/{ $version } внутри папки данных.
launch-consent-changes = Затем он преобразует настройки, рабочие пространства и медиатеку в новый формат, который rox v1 прочитать не сможет.
launch-consent-convert = Преобразовать
launch-consent-no-window = Чтобы спросить об этом, rox нужно окно. Ничего не изменено.
launch-refused-older-title = Для этих данных сначала нужна v{ $version }
launch-refused-older = rox v2 открывает данные, сохранённые v{ $version }. Эту папку данных последней использовала более старая версия. Обновитесь до v{ $version }, откройте её один раз, затем снова запустите rox v2. Ваши данные не изменены.
launch-refused-older-files = rox v2 открывает данные, сохранённые v{ $version }. Некоторые файлы в этой папке данных остались от более старой версии. Откройте её один раз в v{ $version }, затем снова запустите rox v2. Ваши данные не изменены.
launch-refused-older-stamped = rox v2 открывает данные, сохранённые v{ $version }. Эту папку данных последней использовала v{ $found }. Обновитесь до v{ $version }, откройте её один раз, затем снова запустите rox v2. Ваши данные не изменены.
launch-refused-newer-title = Эти данные от более новой версии rox
launch-refused-newer = Эту папку данных сохранила более новая версия rox. Обновите rox, чтобы открыть её. Ваши данные не изменены.
launch-refused-backup-title = rox не удалось создать резервную копию данных
launch-refused-backup = Прежде чем что-либо менять, rox v2 копирует файлы, оставленные v{ $version }, в backup/{ $version } в папке данных. Копирование не удалось: { $reason }. Ваши данные не изменены.
launch-refused-stamp-title = rox v2 не удалось принять эту папку данных
launch-refused-stamp = rox v2 скопировал ваши файлы v{ $version } в папку backup/{ $version }, но затем не смог записать свою отметку в папку данных. Запись не удалась: { $reason }. Ничего не преобразовано. Проверьте, что в папку можно записывать, и снова запустите rox v2.
launch-refused-running-title = Сначала закройте старый rox
launch-refused-running = С этой папкой данных работает старый rox. Закройте его, затем запустите rox v2. Ваши данные не изменены.
launch-refused-folder = Папка данных: { $folder }
launch-open-folder = Открыть папку
launch-refused-get = Скачать v{ $version }
launch-refused-get-latest = Скачать последнюю версию rox
launch-refused-quit = Выйти

## Welcome window
welcome-add-folder = Добавить папку
welcome-and = и
welcome-back = Назад
welcome-card-menubar-title = Строка меню
welcome-card-music-title = Музыка
welcome-card-panels-title = Панели
welcome-card-playback-title = Воспроизведение
welcome-card-rearranging-title = Перестановка
welcome-card-settings-title = Настройки
welcome-close = Закрыть
welcome-design-mode-note = Режим дизайна позволяет добавлять и перемещать панели. Включите его кнопкой у левого края строки меню.
welcome-done = Готово
welcome-drop-note = Бросьте на край панели, чтобы разделить её там, на середину, чтобы попасть в общую группу вкладок, или за пределы окна, чтобы сделать отдельное окно.
welcome-key-left-click = Левый клик
welcome-key-middle-mouse = Средняя кнопка
welcome-layout-note = Сохраните расстановку как макет; рабочее пространство складывает макеты и палитру в один внешний вид, которым можно поделиться.
welcome-menu-add = Добавить в меню приложений
welcome-menu-failed = Не удалось добавить пункт меню
welcome-menu-not-now = Не сейчас
welcome-menu-note = AppImage сам себя не регистрирует. Это добавит ярлык запуска и привязки аудиофайлов; за пределами домашней папки ничего не изменится.
welcome-menu-title = Добавить rox в меню приложений?
welcome-menubar-after = дважды, чтобы она осталась.
welcome-menubar-before = Когда строка меню скрыта, зажмите
welcome-menubar-mid = чтобы вывести её над доком, или нажмите
welcome-music-note = rox просканирует её в медиатеку, а файлы останутся на месте. Другие папки добавляются в настройках, в разделе медиатеки.
welcome-next = Далее
welcome-or = или
welcome-panels-note = Каждая поверхность — это панель.
welcome-pick-color-after = и щёлкните по чему угодно, чтобы изменить цвет.
welcome-pick-color-before = Когда он включён, зажмите
welcome-playback-after = перематывают.
welcome-playback-before = переключает воспроизведение;
welcome-quickplay-after = и он играет.
welcome-quickplay-before = открывает поиск: наберите трек, нажмите
welcome-rearrange-after = в любом месте панели, чтобы её передвинуть.
welcome-rearrange-before = Перетащите вкладку или зажмите
welcome-settings-hint-after = открывает настройки: палитру, прозрачность и поведение.
welcome-shelf-caption = Выбор одного заменит внешний вид основного окна и закроет тур. Это окно всегда доступно через «Справка > Приветствие».
welcome-stage-lead-quick-start = Выберите рабочее пространство, и основное окно переключится на него: макеты, палитра, весь внешний вид.
welcome-stage-lead-welcome = Foobar, если бы его сделали в 20XX.
welcome-stage-title-quick-start = Быстрый старт
welcome-stage-title-welcome = Добро пожаловать в rox
welcome-step-hint-after = , или кнопками ниже.
welcome-step-hint-before = Шагайте по нему с помощью
welcome-tile-by = автор { $author }
welcome-tour-intro = Короткий тур: откуда приходит музыка и где настраивается внешний вид. Он заканчивается полкой готовых рабочих пространств, каждое в один клик.
welcome-window-title = rox - Приветствие

## Console window
console-clear = Очистить
console-copy = Копировать
console-empty-filtered = Ничего на этих уровнях
console-empty-none = Пока ничего не записано
console-export = Экспорт
console-export-all = Всё
console-export-minutes = { $minutes ->
    [one] Последняя минута
    [few] Последние { $minutes } минуты
    [many] Последние { $minutes } минут
   *[other] Последние { $minutes } минуты
}
console-filter-error = Ошибки
console-filter-info = Инфо
console-filter-warn = Предупреждения
console-follow = Следовать
console-line-count = { $count ->
    [one] { $count } строка
    [few] { $count } строки
    [many] { $count } строк
   *[other] { $count } строки
}
console-open-button = Открыть консоль
console-reveal = Показать
console-window-title = rox - Консоль

## Signals window
signals-intro = Сигнал превращает музыку в число от 0 до 1, которое может двигать объекты на экране. Выберите, за чем следить:
signals-no-library = Ни одного окна медиатеки не открыто, поэтому звука здесь нет. Правки всё равно сохраняются.
signals-use = Чтобы использовать сигнал, щёлкните правой кнопкой по значению в инспекторе холста или добавьте маршрут в настройках панели шейдера. Изменение сигнала здесь меняет всё, что за ним следует.
signals-window-title = rox - Сигналы

## Equaliser
eq-analyzer-bars = Полосы
eq-analyzer-off = Без анализатора
eq-analyzer-wave = Волна
eq-band-badge = Значок полос
    .description = Показывать на значке поверх иконки, сколько полос сдвинуто с нуля
eq-band-label = Полоса { $number }
eq-click-nothing = Ничего
eq-click-open = Открыть
eq-click-section = Клик
    .description = Что делает клик: открывает окно эквалайзера или включает и выключает всю кривую прямо на месте
eq-click-toggle = Переключить
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Поиск наушников (напр. HD 600, AirPods, Zero)...
autoeq-search = Искать в AutoEq
autoeq-searching = Поиск в AutoEq...
autoeq-loading = Загрузка базы данных AutoEq
autoeq-none = Профили для «{ $text }» не найдены
autoeq-failed = Ошибка AutoEq: { $reason }
autoeq-apply = Применить
autoeq-applied = Применено
autoeq-import-file = Импортировать файл пресета
autoeq-save = Сохранить
autoeq-saved = Сохранено
autoeq-saved-info = Сохранено как «{ $name }»
autoeq-save-failed = Не удалось записать файл пресета
autoeq-applied-info = Применено: { $name } ({ $source })
autoeq-applied-info-preamp = Применено: { $name } ({ $source }), предусиление { $db } дБ
autoeq-imported-info = Импортировано: { $name }
autoeq-imported-info-preamp = Импортировано: { $name }, предусиление { $db } дБ
autoeq-read-failed = Не удалось открыть файл: { $reason }
autoeq-parse-failed = Не удалось прочитать профиль: { $reason }
autoeq-import-untitled = Свой профиль
eq-convolver-spatial = Пространство
eq-convolver-profile-label = Профиль
eq-convolver-no-file = Импульс не загружен (встроенный кроссфид)
eq-convolver-load = Загрузить IR...
eq-convolver-clear = Очистить
eq-convolver-mode-label = Режим
eq-convolver-mode-virtual-stereo = Виртуальное стерео
eq-convolver-mode-surround-71 = Окружение 7.1
eq-convolver-wet-label = Доля обработки
eq-convolver-width-label = Стереобаза
eq-convolver-crossfeed-label = Кроссфид
eq-convolver-gain-label = Усиление
eq-convolver-speakers-title = Уровни динамиков
eq-convolver-reset = Сбросить
eq-convolver-fl = Фронт Л
eq-convolver-fr = Фронт П
eq-convolver-fc = Центр
eq-convolver-sl = Боковой Л
eq-convolver-sr = Боковой П
eq-convolver-bl = Тыл Л
eq-convolver-br = Тыл П
eq-convolver-layout-hesuvi = 14-канальный HRIR HeSuVi
eq-convolver-layout-true-stereo = True Stereo (4 канала)
eq-convolver-layout-stereo = Стерео (2 канала)
eq-convolver-layout-mono = Моно (1 канал)
eq-convolver-layout-generic = Многоканальный IR
eq-convolver-error-load = Не удалось загрузить импульсную характеристику: { $reason }
eq-flatten = Выровнять
eq-freq-label = Частота
eq-gain-label = Усиление
eq-heading = Эквалайзер
eq-help-text = Тяните полосу, чтобы её сдвинуть, крутите колесо над ней, чтобы расширить или сузить. Обработка идёт до буфера, из которого читает звуковая карта, поэтому, пока это окно открыто, движение доходит до колонок примерно за 120 мс.
eq-hint-off = Клик выключает
eq-hint-on = Клик включает
eq-hint-open = Клик открывает эквалайзер
eq-open = Открыть эквалайзер
eq-preset-export = Экспорт
eq-preset-export-default = Эквалайзер
eq-preset-name = Название пресета
eq-preset-save = Сохранить пресет
eq-presets = Пресеты
eq-preset-delete-body = Это удалит пресет, а текущая кривая останется как есть.
eq-preset-overwrite-body = Это заменит сохранённый пресет кривой, которая звучит сейчас.
eq-readout-curve = Кривая
eq-readout-icon = Значок
eq-readout-section = Показания
    .description = Значок, кривая отклика как спарклайн или и то и другое. Кривой нужно около пятидесяти пикселей ширины, чтобы её можно было прочесть
eq-reset-bands = Сбросить полосы
eq-shape-active = { $count ->
    [one] { $count } полоса сдвинута с нуля, пик { $peak } дБ
    [few] { $count } полосы сдвинуты с нуля, пик { $peak } дБ
    [many] { $count } полос сдвинуто с нуля, пик { $peak } дБ
   *[other] { $count } полосы сдвинуты с нуля, пик { $peak } дБ
}
eq-shape-flat = Ровно, все полосы на 0 дБ
eq-spatial-on = Пространство включено
eq-status-off = Эквалайзер выключен
eq-status-on = Эквалайзер включён
eq-title = Виджет эквалайзера
eq-widget-section = Виджет
eq-width-label = Ширина
eq-window-title = rox - Эквалайзер

## Keymap
keymap-close-window = Закрыть окно
    .description = Закрыть то окно, что впереди. Назначено везде, включая отделённые панели
keymap-decrease-font-size = Уменьшить размер текста
    .description = Шаг вниз по размеру текста для всего приложения
keymap-focus-search = Фокус на запрос
    .description = Поставить курсор в поле поиска медиатеки
keymap-go-to-time = Перейти к времени
    .description = Ввести время и перейти к нему
keymap-step-backward = Шаг назад
    .description = Сдвинуть позицию назад на один шаг
keymap-step-forward = Шаг вперёд
    .description = Сдвинуть позицию вперёд на один шаг
keymap-group-browsing = Навигация
keymap-group-editing = Правка
keymap-group-library = Медиатека
keymap-group-playback = Воспроизведение
keymap-group-view = Вид
keymap-group-windows = Окна
keymap-increase-font-size = Увеличить размер текста
    .description = Шаг вверх по размеру текста для всего приложения
keymap-key-backspace = Backspace
keymap-key-delete = Del
keymap-key-down = Вниз
keymap-key-end = End
keymap-key-esc = Esc
keymap-key-home = Home
keymap-key-insert = Ins
keymap-key-left = Влево
keymap-key-page-down = PgDn
keymap-key-page-up = PgUp
keymap-key-right = Вправо
keymap-key-space = Пробел
keymap-key-tab = Tab
keymap-key-up = Вверх
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Shift
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Новое окно
    .description = Открыть ещё одно рабочее окно с сохранённым макетом
keymap-next-track = Следующий трек
    .description = Перейти к следующему треку в очереди
keymap-open-about = О программе
    .description = Показать версию и благодарности
keymap-report-issue = Сообщить о проблеме
    .description = Открывает форму отчёта в трекере проекта
keymap-open-chat = IRC
    .description = Открывает IRC-канал проекта
keymap-open-discord = Discord
    .description = Открывает Discord-сервер проекта
keymap-open-console = Консоль
    .description = Открыть окно журнала
keymap-open-equalizer = Эквалайзер
    .description = Открыть окно эквалайзера
keymap-open-preset-picker = Пресеты фона
    .description = Открыть выбор пресетов Milkdrop для фона
keymap-open-quick-play = Поиск
    .description = Поднять окно поиска и запуска поверх окна
keymap-open-command-palette = Палитра команд
    .description = Найти команду по названию и выполнить её
keymap-open-settings = Открыть настройки
    .description = Открыть это окно
keymap-open-panel-settings = Настройки панели
    .description = Открывает окно настроек активной панели
keymap-open-health = Состояние библиотеки
    .description = Открыть окно состояния библиотеки, где подсчитываются охват тегов и структурные проблемы
keymap-open-power-search = Расширенный поиск
    .description = Открыть окно поиска с собственным запросом, чтобы поиск здесь не менял рабочее пространство
keymap-open-stats = Открыть статистику
    .description = Открыть окно статистики прослушиваний
keymap-open-recap = Открыть хронологию
    .description = Открыть хронологию года, показанного в статистике, или последнего года с прослушиваниями
keymap-export-listens = Экспортировать прослушивания
    .description = Сохранить все прослушивания за период статистики в CSV или JSON
keymap-open-tasks = Задачи
    .description = Показать, чем rox занят в фоне
keymap-open-welcome = Приветствие
    .description = Снова открыть окно приветствия
keymap-play-random = Случайный трек
    .description = Взять случайный трек из фонотеки и включить его
keymap-play-similar = Воспроизвести похожее
    .description = Достаёт трек, который звучит как играющий. Сначала медиатеку нужно описать
keymap-previous-track = Предыдущий трек
    .description = Вернуться к предыдущему треку
keymap-hide-app = Скрыть rox
    .description = Скрыть все окна rox, как в любой программе на Mac. Щелчок по значку в Dock возвращает их
keymap-hide-others = Скрыть остальные
    .description = Скрыть все остальные программы, как в любой программе на Mac. «Показать все» в меню rox возвращает их
keymap-quit = Выход
    .description = Выйти из rox. Назначено везде, ведь нет окна, из которого это не должно работать
keymap-reset-font-size = Сбросить размер текста
    .description = Вернуть размер текста к штатному
keymap-seek-backward = Перемотать назад
    .description = Шаг назад по играющему треку
keymap-seek-forward = Перемотать вперёд
    .description = Шаг вперёд по играющему треку
keymap-stamp-line = Отметить строку текста
    .description = Записать текущую позицию воспроизведения в редактируемую строку текста
keymap-stamp-word = Отметить слово текста
    .description = Записать текущую позицию воспроизведения перед следующим словом редактируемой строки текста
keymap-playlist-cut = Вырезать плейлист или папку
    .description = Отметить плейлист или папку под курсором на панели плейлистов, чтобы вставить в папку
keymap-playlist-paste = Вставить в папку
    .description = Переместить вырезанный плейлист или папку в папку, где стоит курсор
keymap-ab-repeat = Повтор A-B
    .description = Отметьте A, затем B, затем сбросьте
keymap-ab-clear = Сбросить отрезок A-B
    .description = Убирает отрезок A-B и наполовину поставленную метку вместе с ним
keymap-bookmark = Добавить закладку
    .description = Поставить закладку на текущей позиции
keymap-bookmark-named = Добавить закладку с названием
    .description = Поставить закладку на текущей позиции и дать ей название
keymap-prev-bookmark = Предыдущая закладка
    .description = Вернуться к закладке перед позицией воспроизведения
keymap-next-bookmark = Следующая закладка
    .description = Перейти к следующей закладке
keymap-cue = Добавить метку
    .description = Поставить сеансовую метку в текущей позиции. Метки живут до закрытия rox
keymap-cue-prev = Предыдущая метка
    .description = Вернуться к метке перед курсором
keymap-cue-next = Следующая метка
    .description = Перейти к следующей метке
keymap-cue-clear = Очистить метки
    .description = Убрать все сеансовые метки с играющего трека
keymap-stop-playback = Стоп
    .description = Остановить воспроизведение и освободить трек
keymap-toggle-playback = Воспроизведение / Пауза
    .description = Запустить текущий трек или поставить его на паузу там, где он есть
keymap-toggle-post-shader = Переключить шейдер наложения
    .description = Выключить и включить экранный шейдер. Назначено везде: шейдер может закрыть собой те элементы, через которые его иначе выключают
keymap-toggle-zoom = Развернуть группу панелей
    .description = Заполнить док последней нажатой группой панелей или выйти обратно
keymap-type-ahead-next = Следующее совпадение
    .description = Перейти к следующей строке, совпадающей с набранным
keymap-type-ahead-prev = Предыдущее совпадение
    .description = Вернуться к предыдущему совпадению с набранным
keymap-next-tab = Следующая вкладка
    .description = Показывает следующую вкладку в активной группе панелей
keymap-prev-tab = Предыдущая вкладка
    .description = Показывает предыдущую вкладку в активной группе панелей
keymap-toggle-mute = Выключить звук
    .description = Отключает вывод, не сбрасывая уровень. Нажмите ещё раз, чтобы вернуть его
keymap-toggle-shuffle = Переключить перемешивание
    .description = Включает или выключает перемешивание очереди
keymap-cycle-shuffle-mode = Переключить порядок перемешивания
    .description = Переключает порядок, в котором перемешивается очередь: случайный, по близости звучания или альбом за альбомом
keymap-cycle-loop = Переключить повтор
    .description = Переключает повтор с выключенного на все, на один и снова по кругу
keymap-toggle-stop-after = Стоп после
    .description = Даёт текущему треку доиграть, затем ставит паузу. Нажмите ещё раз, чтобы отменить
keymap-toggle-continuation = Переключить «Продолжать играть»
    .description = Выключает продолжение или включает его снова с последней стратегией
keymap-sleep-off = Отменить таймер сна
    .description = Отменяет запущенный таймер сна, не трогая воспроизведение
keymap-clear-queue = Очистить очередь
    .description = Очищает очередь следующих треков. Играющий трек и его окружение остаются
keymap-toggle-favourite = Переключить избранное
    .description = Добавляет играющий трек в избранное или снимает с него отметку
keymap-rename-track = Переименовать трек
    .description = Правит название трека, выбранного последним в любом списке
keymap-trash-selection = Отправить выбранное в корзину
    .description = Спрашивает, отправить ли в системную корзину файлы треков, выбранных последними в любом списке
keymap-edit-tags = Править теги
    .description = Открывает редактор тегов для треков, выбранных последними в любом списке
keymap-play-next = Воспроизвести следующим
    .description = Ставит треки, выбранные последними в любом списке, сразу после играющего
keymap-add-to-queue = Добавить в очередь
    .description = Ставит треки, выбранные последними в любом списке, за уже ждущими
keymap-jump-to-playing = Перейти к играющему
    .description = Прокручивает к играющему треку. Переходит активная панель, если может, иначе все панели окна
keymap-jump-to-playing-in = Перейти к играющему в { $name }
keymap-pick-order = Выбрать сортировку
    .description = Открывает список сортировок активной панели
keymap-volume-up = Громче
    .description = Повышает громкость на один шаг
keymap-volume-down = Тише
    .description = Понижает громкость на один шаг
keymap-toggle-crossfade = Переключить кроссфейд
    .description = Выключает кроссфейд или включает его снова с последней длиной
keymap-toggle-keep-groupings = Переключить «Не разделять группировки»
    .description = Включает или выключает воспроизведение подряд треков с одинаковой группировкой при перемешивании
keymap-toggle-crossfade-albums = Переключить кроссфейд внутри альбомов
    .description = Переключает, затрагивает ли кроссфейд стыки соседних треков одного альбома
keymap-toggle-speed = Переключить скорость
    .description = Возвращает обычную скорость или последнюю заданную
keymap-speed-up = Быстрее
    .description = Ускоряет воспроизведение на один шаг, не более чем вдвое
keymap-speed-down = Медленнее
    .description = Замедляет воспроизведение на один шаг, не более чем вдвое
keymap-set-speed = Играть с заданной скоростью
    .description = Включает одну заданную скорость
keymap-set-speed-to = Играть со скоростью { $speed }
keymap-toggle-keep-pitch = Переключить сохранение высоты тона
    .description = Переключает, остаётся ли высота тона прежней при другой скорости
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Найткор
    .description = Играть на скорости 1,25x без сохранения и сдвига высоты тона: быстрее и выше
keymap-daycore = Дейкор
    .description = Играть на скорости 0,85x без сохранения и сдвига высоты тона: медленнее и ниже
keymap-normal-speed = Обычная скорость
    .description = Играть на скорости 1x без сдвига высоты тона, не меняя настройку её сохранения
keymap-pitch-up = Поднять высоту тона
    .description = Поднимает высоту тона на полутон, не более чем на октаву
keymap-pitch-down = Опустить высоту тона
    .description = Опускает высоту тона на полутон, не более чем на октаву
keymap-reset-pitch = Сбросить высоту тона
    .description = Играет без сдвига, с той высотой тона, которую даёт скорость
keymap-set-pitch = Задать высоту тона
    .description = Сдвигает высоту тона на заданное число полутонов
keymap-set-volume = Задать громкость
    .description = Поставить громкость на четверть, половину, три четверти, максимум или ноль
keymap-eq-preset = Пресет эквалайзера
    .description = Загрузить сохранённый пресет в эквалайзер и включить его
keymap-output-device = Устройство вывода
    .description = Выбрать, через что идёт звук
keymap-play-playlist = Играть плейлист
    .description = Играть выбранный по названию плейлист
keymap-play-genre = Играть жанр
    .description = Играть весь жанр, как это делает поиск
keymap-restart-track = Начать трек сначала
    .description = Играть текущий трек с самого начала
keymap-shuffle-by = Перемешать по
    .description = Включить перемешивание в выбранном порядке: случайно, по сходству или по альбомам
keymap-sleep-timer = Таймер сна
    .description = Остановить воспроизведение, когда пройдёт выбранное время
keymap-undo-queue = Отменить изменение очереди
    .description = Отменить последнее изменение в очереди
keymap-edit-playing-tags = Править теги играющего трека
    .description = Открыть редактор тегов для трека, который сейчас играет
keymap-rate-playing = Оценить играющий трек
    .description = Поставить звёзды треку, который сейчас играет, или убрать их
keymap-add-playing-to-playlist = Добавить играющий трек в плейлист
    .description = Поставить трек, который сейчас играет, в конец плейлиста
keymap-copy-playing = Копировать исполнителя и название играющего трека
    .description = Скопировать исполнителя и название того, что сейчас играет
keymap-reveal-playing = Показать играющий трек в папке
    .description = Показать файл играющего трека в файловом менеджере
keymap-show-playing-album = Показать альбом играющего трека
    .description = Открыть страницу альбома, который сейчас играет
keymap-show-playing-artist = Показать исполнителя играющего трека
    .description = Открыть страницу исполнителя, который сейчас играет
keymap-open-settings-page = Перейти на страницу настроек
    .description = Открыть настройки на выбранной странице
keymap-open-workspace = Открыть рабочее пространство
    .description = Применить выбранное по названию рабочее пространство. Перед заменой текущего будет вопрос
keymap-set-theme = Тема
    .description = Перейти на светлую, тёмную или системную
commands-choose = Выберите вариант
commands-minutes = { $minutes } мин
commands-no-rating = Без оценки
commands-missing-playlist = Плейлист не найден
commands-refused = { $command }: значение «{ $name }» не подходит
commands-nothing-playing = Ничего не играет
commands-not-in-library = Играющего трека нет в библиотеке
commands-not-a-file = У играющего трека нет файла на этом компьютере
commands-nothing-to-undo = В очереди нет изменений, которые можно отменить
commands-similar-not-ready = Для порядка по сходству библиотеку сначала нужно описать
commands-no-album = У играющего трека нет альбома
commands-no-artist = У играющего трека нет исполнителя
commands-ai-off = Эта страница есть только при включённых функциях ИИ
commands-gone-playlist = Этого плейлиста больше нет
commands-empty-playlist = В плейлисте { $name } нет треков
commands-gone-genre = В библиотеке нет треков с жанром { $name }
commands-gone-preset = Нет пресета эквалайзера с названием { $name }
commands-gone-device = Устройство вывода { $name } не подключено
commands-gone-workspace = Нет рабочего пространства с названием { $name }
commands-stars = { $count ->
    [one] { $count } звезда
    [few] { $count } звезды
    [many] { $count } звёзд
   *[other] { $count } звезды
}
keymap-cycle-replaygain-mode = Переключить режим ReplayGain
    .description = Перебирает правило выравнивания, которое читает движок: выкл, трек, альбом
keymap-toggle-exclusive-output = Переключить монопольный вывод
    .description = Занимает устройство вывода только под rox или отдаёт его обратно. Пересобирает текущий сеанс
keymap-toggle-eq = Переключить эквалайзер
    .description = Переключает, обрабатывает ли эквалайзер вывод
keymap-flatten-eq = Обнулить эквалайзер
    .description = Возвращает каждую полосу эквалайзера на 0 дБ
keymap-toggle-scrobbling = Переключить скробблинг
    .description = Переключает, уходят ли сыгранные треки в подключённые сервисы скробблинга
keymap-toggle-discord = Переключить статус в Discord
    .description = Переключает, показывает ли Discord, что играет в rox
keymap-toggle-broadcast = Переключить вещание на Icecast
    .description = Запускает или останавливает вещание на сервер Icecast из настроек
keymap-toggle-capture = Переключить запись песен
    .description = Переключает, сохраняются ли песни из потоковых источников в папку для записей
keymap-close-panel = Закрыть панель
    .description = Закрывает активную панель в активной группе панелей
keymap-reopen-closed-panel = Вернуть закрытую панель
    .description = Возвращает последнюю закрытую панель на её место; текстовые поля, холсты, очередь и плейлисты оставляют на этих клавишах свою отмену
keymap-new-empty-window = Пустое окно
    .description = Открывает окно рабочего пространства без содержимого
keymap-open-signals = Сигналы
    .description = Открывает окно сигналов, общий пул за маршрутами каждой панели
keymap-open-composition = Композиция
    .description = Открывает окно композиции: панели этого окна в том виде, как они расставлены, и преобразование в холст
keymap-import-workspace = Импортировать рабочее пространство
    .description = Выбирает файл рабочего пространства и добавляет его в коллекцию
keymap-save-layout = Сохранить макет
    .description = Даёт имя текущему расположению панелей и сохраняет его как пресет макета
keymap-save-workspace = Сохранить рабочее пространство
    .description = Даёт имя текущему виду и сохраняет его как набор рабочего пространства
keymap-toggle-quit-to-tray = Переключить «Оставаться в трее»
    .description = Переключает, останется ли rox в трее после закрытия последнего окна
keymap-toggle-design-mode = Переключить режим дизайна
    .description = Переключает, можно ли переставлять панели прямо в раскладке
keymap-pick-color = Определить цвет
    .description = В режиме дизайна удерживайте, чтобы увидеть, какие настройки цвета рисуют часть панели под указателем. Щелчок открывает их
keymap-convert-layout-to-canvas = Преобразовать макет в холст
    .description = Превращает макет этого окна в холст после подтверждения
keymap-toggle-theme = Переключить светлую / тёмную
    .description = Переключает на другую сторону палитры. Действует везде, так как все окна делят одну тему
keymap-toggle-resize-lock = Переключить запрет изменения размера панелей
    .description = Переключает, доступно ли изменение размера панелей только в режиме дизайна
keymap-toggle-menubar = Переключить скрытие строки меню
    .description = Показывает строку меню в окне или скрывает её, пока не удерживается Alt
keymap-toggle-decorations = Переключить оформление окон ОС
    .description = Переключает окна рабочего пространства между рамкой ОС и собственной рамкой rox
keymap-toggle-art-theming = Переключить окраску по треку
    .description = Переключает, окрашивает ли обложка текущего трека палитру
keymap-toggle-art-tint = Переключить окраску поверхностей и акцента
    .description = Переключает, красит ли обложка поверхности и акцент или всю палитру
keymap-toggle-double-size = Переключить двойной размер
    .description = Рисует главные окна вдвое крупнее, чем задаёт рабочее пространство, или возвращает прежний размер
keymap-toggle-seams = Переключить швы панелей
    .description = Показывает или скрывает разделители между панелями
keymap-toggle-readings = Переключить чтения имён
    .description = Переключает, показывают ли имена чтение вместо написания из тегов
keymap-toggle-watch-folders = Переключить слежение за папками
    .description = Вносит изменения файлов в медиатеку по мере их появления или возвращает пересканирование вручную
keymap-toggle-backdrop-shader = Переключить шейдер подложки
    .description = Включает или выключает шейдер поверх подложки из обложки
keymap-toggle-backdrop-all-windows = Переключить подложку во всех окнах
    .description = Подкладывает подложку и под дочерние окна или оставляет её только окнам рабочего пространства
keymap-toggle-milkdrop-hard-cuts = Переключить резкие переходы Milkdrop
    .description = Разрешает громкому биту сразу переключать на следующий пресет или оставляет только плавное смешивание
keymap-random-milkdrop-preset = Случайный пресет Milkdrop
    .description = Переводит подложку Milkdrop на случайный пресет из ротации
keymap-toggle-milkdrop-backdrop = Переключить подложку Milkdrop
    .description = Включает или выключает визуализацию Milkdrop за окном
keymap-toggle-milkdrop-lock = Переключить закрепление пресета Milkdrop
    .description = Удерживает текущий пресет Milkdrop или снова пускает ротацию
keymap-toggle-mini = Переключить мини-макет
    .description = Переключает между мини-макетом и основным
keymap-switch-layout = Сменить макет
    .description = Переключает на сохранённый макет по имени, а из него возвращает к основному
keymap-switch-layout-to = Переключить на { $name }
keymap-view-back = Назад
    .description = Показывает вид, который навигация показывала перед этим
keymap-view-forward = Вперёд
    .description = Снова показывает вид, с которого ушла команда «Назад»
keymap-next-view = Следующий вид
    .description = Показывает следующий вид на полосе, после последнего снова первый
keymap-prev-view = Предыдущий вид
    .description = Показывает предыдущий вид на полосе, перед первым последний
keymap-toggle-navigation-fold = Свернуть или развернуть навигацию
    .description = Сворачивает колонку навигации до значков или разворачивает её
keymap-show-view = Показать вид/вкладку
    .description = Показывает по названию вид навигации или панель во вкладке
keymap-show-view-to = Показать { $name }
keymap-run-plugin-action = Выполнить действие плагина
    .description = Выполнить действие одного из ваших плагинов для источника или для играющего трека
keymap-rescan-library = Пересканировать медиатеку
    .description = Заново просканировать все запомненные папки медиатеки
keymap-abort-scan = Остановить сканирование
    .description = Останавливает идущее сканирование медиатеки на следующем файле. Уже проиндексированное остаётся
keymap-measure-replaygain = Измерить ReplayGain
    .description = Открыть диалог, который измеряет громкость треков без неё
keymap-analyze-tempo = Проанализировать темп
    .description = Открыть диалог, который слушает бит в треках без BPM
keymap-build-acoustic = Построить акустические векторы
    .description = Открыть диалог, который строит векторы для акустического поиска
keymap-fill-sort-names = Заполнить имена для сортировки
    .description = Открыть диалог, который запрашивает у MusicBrainz имена для сортировки, которых нет в файлах
keymap-romanize-library = Романизировать медиатеку
    .description = Открыть диалог, который читает латиницей нелатинские названия, альбомы и имена исполнителей
keymap-download-lyrics = Скачать недостающие тексты
    .description = Открыть диалог, который ищет тексты для всех треков без них
keymap-find-duplicates = Найти дубликаты
    .description = Открыть поиск дубликатов по медиатеке
keymap-tag-genres = Проставить жанры
    .description = Открыть простановку жанров по трекам без жанра

## Panel catalog
panel-catalog-album-carousel = Карусель альбомов
panel-catalog-artist-grid = Сетка исполнителей
panel-catalog-biography = Биография
panel-catalog-cover-art = Обложка
panel-catalog-drawer = Выдвижная панель
panel-catalog-eq-widget = Виджет эквалайзера
panel-catalog-filter = Фильтр
panel-catalog-folder-tree = Дерево папок
panel-catalog-genre-grid = Сетка жанров
panel-catalog-greeting = Приветствие
panel-catalog-health-widget = Виджет состояния
panel-catalog-group-application = Приложение
panel-catalog-group-arrangement = Расстановка
panel-catalog-group-catalogue = Каталог
panel-catalog-group-controls = Управление
panel-catalog-group-details = Детали
panel-catalog-group-plugins = Плагины
panel-catalog-group-renderers = Рендереры
panel-catalog-group-visualizers = Визуализация
panel-catalog-group-widgets = Виджеты
panel-catalog-history = История
panel-catalog-bookmarks = Закладки
panel-catalog-stations = Радиостанции
panel-catalog-menu = Меню
panel-catalog-metadata = Метаданные
panel-catalog-navigation = Навигация
panel-catalog-oscilloscope = Осциллограф
panel-catalog-overlay = Наложение
panel-catalog-playlists = Плейлисты
panel-catalog-queue = Очередь
panel-catalog-queue-widget = Виджет очереди
panel-catalog-renderer = Рендерер
panel-catalog-canvas = Холст
panel-catalog-seek = Перемотка
panel-catalog-popover = Всплывающая панель
panel-catalog-slide = Слайд
panel-catalog-spectrogram = Спектрограмма
panel-catalog-spectrum = Спектр
panel-catalog-stats-widget = Виджет статистики
panel-catalog-status = Статус
panel-catalog-track-info = Информация о треке
panel-catalog-vu-meter = VU-метр
panel-catalog-waveform = Волновая форма
panel-catalog-window-controls = Кнопки окна

## Updater
updater-already-latest = уже стоит последняя версия
updater-checksum-mismatch = контрольная сумма загрузки { $digest }, а не { $expected }, как заявлено в выпуске
updater-checksum-missing-entry = в { $sums } нет записи для { $name }; непроверяемая загрузка отклонена
updater-no-asset = в выпуске нет { $name }
updater-no-checksums = в выпуске нет { $sums }; непроверяемая загрузка отклонена
updater-no-release-build = для этой платформы нет сборки в выпуске
updater-overran = загрузка вышла за размер, заявленный в выпуске
updater-release-changed = после проверки последний выпуск сменился; проверьте обновления ещё раз
updater-short = { $bytes ->
    [one] загрузка остановилась на { $done } из { $bytes } байта
    [few] загрузка остановилась на { $done } из { $bytes } байт
    [many] загрузка остановилась на { $done } из { $bytes } байт
   *[other] загрузка остановилась на { $done } из { $bytes } байта
}
updater-size-mismatch = сервер предложил { $claimed } байт, а выпуск заявляет { $bytes }

## Last.fm
lastfm-import-matching = Сверка с медиатекой
lastfm-import-read = Прочитано любимых треков: { $count }
lastfm-import-stopped = Остановлено, прочитано любимых треков: { $count }
lastfm-import-matched = , совпадений: { $count }
lastfm-import-added = , добавлено в избранное: { $count }
lastfm-import-unknown = , нет в медиатеке: { $count }
lastfm-import-plays-read = Прочитано треков с прослушиваниями: { $count }
lastfm-import-plays-stopped = Остановлено после { $count } треков
lastfm-import-plays-matched = , совпадений: { $count }
lastfm-import-plays-updated = , добавлено прослушиваний: { $count }
lastfm-import-history = Чтение истории скробблов
lastfm-import-plays-counts = Чтение счётчиков прослушиваний
lastfm-import-plays-writing = Запись истории прослушиваний
lastfm-import-plays-dated = , с реальными датами: { $count }
lastfm-import-plays-unknown = , для песен не из медиатеки: { $count }
lastfm-import-plays-stopped-history = Остановлено после { $count } скробблов

## Tag tools
tags-editor-add-tag = Добавить
tags-editor-as-column = в столбец
tags-editor-clear-all = очистить всё
tags-editor-form-view = Форма
tags-editor-format-unsupported-all = Теги этого формата нельзя ни читать, ни писать.
tags-editor-format-unsupported-some = Часть этих файлов в формате, теги которого нельзя ни читать, ни писать.
tags-editor-guess-button = Разобрать
tags-editor-guess-folded = { $status }, ещё { $count } не показано
tags-editor-guess-help = / соответствует папке выше, %skip% отбрасывает
tags-editor-guess-match-count = совпадений { $hits } из { $total }
tags-editor-guess-no-match = нет совпадений
tags-editor-guess-pattern-label = Шаблон
tags-editor-loading = Загрузка тегов
tags-editor-look-up = Найти
tags-editor-clear-on-save = Очищается при сохранении
tags-editor-multiple-values = Несколько значений
tags-editor-additional-tags = Дополнительные теги ({ $count })
tags-editor-remove = удалить
tags-editor-replace = заменить
tags-editor-replace-apply = Применить
tags-editor-replace-find = Найти
tags-editor-replace-help = Каждое совпадение переписывается. С regex $1 вставляет первую группу. Результаты обрезаются по краям.
tags-editor-replace-ignore-case = Без учёта регистра
tags-editor-replace-match-count = изменится { $hits } из { $total }
tags-editor-replace-regex = Regex
tags-editor-replace-with = Заменить на
tags-editor-reveal = Показать
tags-editor-save-errors = Файлов с ошибкой: { $count }; { $error }
tags-editor-saving-progress = Сохранение { $done }/{ $total }
tags-editor-cue-pinned = Сохранено. Строк PERFORMER добавлено в cue-файл, чтобы треки сохранили показанного исполнителя: { $count }
tags-editor-sort-names = Имена для сортировки
tags-editor-table-view = Таблица
tags-editor-tag-columns = Дополнительные теги
tags-editor-tag-field-conflict = поле { $field } записывает этот тег
tags-editor-tag-key-placeholder = Имя тега
tags-editor-tag-value-placeholder = Значение
tags-editor-tags-section = Теги
tags-editor-unknown-partial = { $count } из { $total }
tags-editor-unread-count = Не удалось прочитать теги файлов: { $failed } из { $total }
tags-editor-will-clear = будет очищено
tags-editor-will-remove = будет удалено
tags-editor-window-title = rox - Редактор тегов

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = Файл
tags-field-title = Название
tags-field-title-sort = Сортировка названия
tags-field-artist = Исполнитель
tags-field-artist-sort = Сортировка исполнителя
tags-field-album-artist = Исполнитель альбома
tags-field-album-artist-sort = Сортировка исполнителя альбома
tags-field-album = Альбом
tags-field-album-sort = Сортировка альбома
tags-field-genre = Жанр
tags-field-year = Год
tags-field-original-date = Дата оригинала
tags-field-track = Номер трека
tags-field-disc = Диск
tags-field-comment = Комментарий
tags-field-rating = Оценка
tags-field-composer = Композитор
tags-field-release-type = Тип релиза
tags-field-label = Лейбл
tags-field-media = Носитель
tags-field-release-country = Страна выпуска
tags-field-work = Произведение
tags-field-grouping = Группировка
tags-field-grouping-tip = Треки одного альбома с одинаковой группировкой играют подряд при перемешивании, когда включено «Не разделять группировки».
tags-field-conductor = Дирижёр
tags-field-lyricist = Автор текста
tags-field-arranger = Аранжировщик
tags-field-remixer = Ремиксер
tags-field-disc-subtitle = Подзаголовок диска
tags-field-movement = Часть
tags-field-movement-number = Номер части
tags-field-catalog-number = Каталожный номер
tags-field-barcode = Штрихкод
tags-field-release-status = Статус релиза
tags-field-asin = ASIN
tags-field-composer-sort = Композитор (сортировка)
tags-field-compilation = Сборник
tags-field-mb-release-id = Релиз MusicBrainz
tags-field-mb-release-group-id = Группа релизов MusicBrainz
tags-field-mb-artist-id = Исполнитель MusicBrainz
tags-field-mb-album-artist-id = Исполнитель альбома MusicBrainz
tags-field-mb-disc-id = Диск MusicBrainz
tags-field-lyrics = Текст песни
tags-field-tempo = Темп
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = шаблон даёт пустое имя папки или файла
tags-guess-no-placeholders = нет подстановок
tags-guess-placeholders = Подстановки
tags-guess-skip-renders-nothing = %skip% нечего подставить
tags-guess-unclosed = незакрытый %
tags-guess-unknown-placeholder = неизвестная подстановка %{ $name }%
tags-matcher-blocked-arm = Включите поле, чтобы применить
tags-matcher-blocked-no-match = Нечего применять, совпадений нет
tags-matcher-blocked-pick = Выберите совпадение
tags-matcher-blocked-writing = Запись тегов
tags-matcher-identify = Узнать по звуку
tags-matcher-identify-no-duration = Нет длительности трека для распознавания
tags-matcher-match-count = { $count ->
    [one] { $count } совпадение
    [few] { $count } совпадения
    [many] { $count } совпадений
   *[other] { $count } совпадения
}
tags-matcher-no-matches = Совпадений не найдено
tags-matcher-pick-match = Выберите совпадение
tags-matcher-search-failed = Поиск не удался: { $error }
tags-matcher-searching = Поиск
tags-matcher-tagging = Запись тегов: { $track }
tags-matcher-window-title = rox - Поиск метаданных
tags-rename-blocked-cue = трек из cue, своего файла нет
tags-rename-blocked-duplicate = два трека дают одно и то же имя
tags-rename-blocked-occupied = файл уже там
tags-rename-blocked-outside-roots = вне всех корней медиатеки
tags-rename-blocked-unresolved = ещё не в каталоге
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = Файлов с ошибкой: { $count }; { $error }
tags-rename-moving = Перемещение { $done }/{ $total }
tags-rename-nothing-to-move = Нечего перемещать
tags-rename-pattern-help = / создаёт папку от корня библиотеки, без / переименовывает на месте, расширение берётся от файла
tags-rename-pattern-section = Шаблон
tags-rename-preview-section = Предпросмотр
tags-rename-unchanged = без изменений
tags-rename-will-move = будет перемещено { $count } из { $total }
tags-rename-window-title = rox - Переименование файлов
tags-repair-affected-files = Затронутые файлы
tags-repair-section = Починка
tags-repair-check-to-repair = Отметьте файл, чтобы починить его
tags-repair-scanning = Сканирование
tags-repair-scanning-progress = Сканирование { $done }/{ $total }
tags-repair-count = { $count ->
    [one] { $count } файл
    [few] { $count } файла
    [many] { $count } файлов
   *[other] { $count } файла
}
tags-repair-count-so-far = пока { $count }
tags-repair-label-scope = Область
tags-repair-no-affected = Затронутых файлов не найдено.
tags-repair-no-folder = Нет папки для сканирования; добавьте её в медиатеку или выберите вручную.
tags-repair-pick-folder = Выбрать папку...
tags-repair-progress = Починка { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Починить
   *[other] Починить ({ $count })
}
tags-repair-result = { $count ->
    [one] Починен { $count } файл
    [few] Починено { $count } файла
    [many] Починено { $count } файлов
   *[other] Починено { $count } файла
}
tags-repair-result-failed = Починено { $count }, ошибок: { $failed }
tags-repair-scan-first = Сначала просканируйте
tags-repair-scan-hint = Просканируйте, чтобы найти файлы с повреждениями тегов, которые чинит перезапись.
tags-repair-select-all = Выбрать всё
tags-repair-select-none = Снять выбор
tags-repair-whole-library = Вся медиатека
tags-repair-window-title = rox - Починка тегов

tag-write-failed = Файл остался нетронутым: { $detail }
tag-write-lyrics-wipe-failed = Не удалось стереть текст: { $reason }
tag-write-rating-failed = Не удалось сохранить оценку для { $file }: { $reason }
tag-write-refused-format = rox не умеет записывать теги в файлы такого типа. Файл не изменён.
tag-write-refused-fragmented-mp4 = rox не умеет записывать теги во фрагментированный MP4 с абсолютными смещениями. Файл не изменён.
tag-write-refused-mp3-frame = В этом MP3 есть сжатый, зашифрованный или сгруппированный фрейм { $frame }, который rox не может записать обратно без изменений. Файл не изменён.
tag-write-refused-mp4-atom = В этом MP4 есть тег { $atom }, который rox не может записать обратно без изменений. Файл не изменён.
tag-write-refused-mp4-entry = В этом MP4 есть запись тега, которую rox не может прочитать. Файл не изменён.
tag-write-refused-old-musepack = Этот файл Musepack создан до версии 7, и rox не умеет записывать в него теги. Файл не изменён.
tag-write-refused-opus-comment = В этом файле Opus есть комментарий, который rox не может записать обратно без изменений. Файл не изменён.
tag-write-refused-opus-cover = В этом файле Opus есть обложка, которую rox не может декодировать. Файл не изменён.
tag-write-refused-opus-header = Заголовок комментариев этого файла Opus нельзя записать обратно без изменений. Файл не изменён.
tag-write-refused-opus-replaygain = Файлы Opus используют усиление R128, поэтому rox не записывает в них теги ReplayGain. Файл не изменён.
tag-write-refused-opus-stream = Страницы этого файла Opus расположены так, что rox не может безопасно их перезаписать. Файл не изменён.
tag-write-refused-tempo = rox не умеет записывать темп в файл MP4. Файл не изменён.
tag-write-refused-text-tag = rox не умеет записывать «{ $field }» в этот файл. Файл не изменён.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = У этого файла больше одного имени на диске (жёсткая ссылка). Сохранение разделило бы эти имена на отдельные копии, поэтому rox его не тронул. Файл не изменён. Чтобы всё равно сохранить, включите «Разделять жёсткие ссылки при сохранении» в настройках библиотеки.
settings-library-break-hard-links = Разделять жёсткие ссылки при сохранении
    .description = Файл с несколькими именами на диске (жёсткая ссылка) отклоняется при сохранении в него тегов или оценки. Если это включено, сохранение проходит: сохранённое имя получает собственную копию с новыми тегами, а все остальные имена сохраняют старый файл без изменений
tag-write-refused-mp4-cover-kind = Файлы MP4 хранят обложки, не указывая, какая из них какая, поэтому rox может задать в них только переднюю обложку. Файл не изменён.
cover-editor-no-slots = rox не может записать обложки в каждый из выбранных файлов, поэтому здесь нечего задать. Обложки записываются в файлы MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio и Musepack.
cover-editor-front-only = Файлы MP4 хранят только переднюю обложку, поэтому остальные виды скрыты, пока выбран такой файл.
tag-cue-no-home = В cue-файле нет строки для поля «{ $field }». Запись в аудиофайл изменила бы все треки, вырезанные из него.
tag-cue-track-number = Номер cue-трека задаётся его строкой TRACK, а rox не перенумеровывает cue-файл.
tag-cue-album-wide = Поле «{ $field }» хранится в cue-файле один раз для всех треков. Чтобы изменить его, выберите все треки файла с одинаковым значением.
tag-cue-quote = Поле «{ $field }» содержит двойную кавычку, которую cue-файл не может хранить.
tag-cue-line-break = Поле «{ $field }» содержит перенос строки, который cue-файл не может хранить.
tag-cue-unencodable = Поле «{ $field }» содержит { $character }, а текст этого cue-файла в кодировке { $encoding } не может это хранить. Сохранение файла в UTF-8 решит проблему.
tag-cue-guessed-encoding = rox не может точно определить кодировку этого cue-файла, поэтому поле «{ $field }» здесь принимает только простые символы ASCII. Сохранение файла в UTF-8 решит проблему.
tag-cue-clear-title = У cue-трека должно быть название, поэтому его нельзя очистить.
tag-cue-clear-inherited = Поле «{ $field }» у этого трека берётся из cue-файла для всех треков, поэтому его нельзя очистить только у одного трека.
tag-cue-single-track = В этом cue-файле один трек, поэтому библиотека показывает теги самого аудиофайла, и изменение cue-файла не было бы видно.
tag-cue-utf16 = Этот cue-файл сохранён в UTF-16, которую rox не записывает. Сохранение файла в UTF-8 решит проблему.
tag-cue-duplicate-track = В этом cue-файле у двух треков один номер, поэтому rox не может понять, какие строки менять.
tag-cue-sheet-changed = Cue-файл изменился с последнего сканирования. Пересканируйте папку и попробуйте снова.
tag-cue-line-encoding = Строка, которую rox изменил бы, не читается обратно в кодировке, найденной для этого cue-файла. Сохранение файла в UTF-8 решит проблему.
tag-cue-encoding-would-change = После этого изменения rox уже не смог бы понять, что cue-файл в кодировке { $encoding }, и остальное читалось бы неверно. Сохранение файла в UTF-8 решит проблему.
tag-cue-cover = Обложка cue-трека хранится в его аудиофайле и общая для всех треков, вырезанных из него. Чтобы изменить её, выберите в редакторе обложек все треки этого файла.
tag-cue-unchanged = Cue-файл не изменён.
tag-write-failed-missing = Файла больше нет, поэтому ничего не записано.
tag-write-failed-not-a-file = Это папка, а не музыкальный файл, поэтому ничего не записано.
tag-write-failed-unreadable = rox не смог прочитать теги этого файла, поэтому ничего не записал. Файл не изменён: { $detail }
tag-write-failed-read-only = Файл доступен только для чтения, поэтому rox его не тронул. Разрешите запись и сохраните снова.
tag-write-failed-folder-read-only = rox не может создавать файлы в папке этого файла, а сохраняет он через копию в ней. Файл не изменён.
tag-write-failed-disk-full = Не хватает свободного места для копии, через которую rox сохраняет. Файл не изменён.
tag-write-failed-copy = rox не смог создать копию, через которую сохраняет. Файл не изменён: { $detail }
tag-write-failed-write = rox не смог записать теги в свою копию. Файл не изменён: { $detail }
tag-write-failed-verify = Сохранённая копия прочиталась не так, как должна, поэтому rox оставил оригинал: { $detail }
tag-write-failed-replace = rox не смог поставить сохранённую копию на место файла. Файл не изменён: { $detail }
tag-write-failed-crashed = Чтение тегов остановилось на чём-то в этом файле. Файл не изменён.


## Convert
convert-arg-names-file = «{ $token }» называет файл; путь назначения берётся из папки и шаблона
convert-section-output = Вывод
convert-section-preview = Предпросмотр
convert-arg-not-flag-or-value = «{ $token }» не флаг и не значение для флага
convert-check-wrote-nothing = ffmpeg завершился чисто, но ничего не записал
convert-custom-ext-empty = Контейнер задаётся расширением, поэтому его нужно указать
convert-custom-ext-invalid = «{ $ext }» не имя контейнера; буквы и цифры, без точки
convert-dialog-browse = Обзор...
convert-dialog-check-passed = ffmpeg закодировал с этими параметрами мгновение тишины, значит они работают
convert-dialog-check-waiting = Проверяется через ffmpeg, как только вы перестанете печатать
convert-dialog-checking = Проверка через ffmpeg
convert-dialog-choose-folder = Выберите папку для записи
convert-dialog-convert-button = Преобразовать
convert-dialog-custom-label = Свой
convert-dialog-custom-menu-item = Свой...
convert-dialog-custom-note = Аргументы делятся по пробелам, кавычек нет; встроенные обложки для своих форматов не копируются
convert-dialog-format-not-ready = Набранный формат ещё не прошёл через ffmpeg
convert-dialog-label-extension = Расширение
convert-dialog-label-format = Формат
convert-dialog-label-into = В
convert-dialog-label-named = С именем
convert-dialog-mirror = Повторить структуру папок медиатеки
convert-dialog-nothing-to-convert = Преобразовывать нечего: все строки пропущены
convert-dialog-pattern-help = / создаёт папку, расширение задаёт формат
convert-dialog-pick-folder = Укажите папку для записи
convert-dialog-span-note = { $count } вырезано из образа cue и снабжено тегами из медиатеки
convert-dialog-will-convert = будет преобразовано { $count } из { $total }
convert-dialog-window-title = rox - Преобразование
convert-ffmpeg-silent-failure = ffmpeg упал, не сказав почему
convert-flag-attach = -attach читает отдельный файл, а это здесь не разрешено
convert-flag-f = Контейнер задаётся расширением, поэтому -f задавать нельзя
convert-flag-i = Вход — это выбранный вами трек, так что -i задавать нельзя
convert-flag-n = -n уже стоит на каждом запуске
convert-flag-y = Здесь ничего не перезаписывается, поэтому -y недоступен; существующий файл назначения пропускается
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 кбит/с
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 кбит/с
convert-preset-wav = WAV
convert-skip-duplicate = два трека дают одно и то же имя
convert-skip-exists = уже там
convert-summary-failed = , ошибок: { $count }
convert-summary-files = { $count ->
    [one] { $count } файл
    [few] { $count } файла
    [many] { $count } файлов
   *[other] { $count } файла
}
convert-summary-line = { $files } в { $dest }
convert-summary-skipped = , пропущено { $count }
convert-summary-stopped = Остановлено, преобразовано { $files } в { $dest }
convert-version-answered = { $binary } запустился, но версию не сообщил

## Duplicates
duplicates-auto-select = Выбрать автоматически
duplicates-check-to-trash = Отметьте копии, чтобы отправить их в корзину
duplicates-copy-count = { $count ->
    [one] { $count } копия
    [few] { $count } копии
    [many] { $count } копий
   *[other] { $count } копии
}
duplicates-different-albums = разные альбомы
duplicates-filter-placeholder = Фильтр по названию, исполнителю или папке
duplicates-groups-summary = { $groups ->
    [one] { $groups } группа, лишних копий { $extras }
    [few] { $groups } группы, лишних копий { $extras }
    [many] { $groups } групп, лишних копий { $extras }
   *[other] { $groups } группы, лишних копий { $extras }
}
duplicates-library-loading = Медиатека ещё загружается; попробуйте чуть позже.
duplicates-no-duplicates = Дубликатов не найдено.
duplicates-no-filter-matches = Ни одна группа не подходит под фильтр.
duplicates-policy-newest = Оставить самое новое
duplicates-policy-oldest = Оставить самое старое
duplicates-policy-quality = Оставить лучшее качество
duplicates-scan-hint = Просканируйте медиатеку на треки, которые встречаются больше одного раза.
duplicates-select-none = Снять выбор
duplicates-selected-count = выбрано: { $count }
duplicates-trash-button = { $count ->
    [0] В корзину
   *[other] В корзину ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] В корзину отправлен { $count } файл
    [few] В корзину отправлено { $count } файла
    [many] В корзину отправлено { $count } файлов
   *[other] В корзину отправлено { $count } файла
}
duplicates-trash-result-failed = В корзину отправлено { $count }, ошибок: { $failed }
duplicates-trashing = Отправка в корзину { $done }/{ $total }
duplicates-window-title = rox - Дубликаты

## Простановка жанров

tag-genres-empty = У каждого трека есть жанр. Включите что-нибудь, чтобы пометить заново.
tag-genres-heading = Проставить жанры
tag-genres-input-placeholder = Введите жанр
tag-genres-key-pick = Выбрать
tag-genres-key-add = В поле
tag-genres-key-album = Весь альбом
tag-genres-library-loading = Медиатека ещё загружается; попробуйте чуть позже.
tag-genres-no-file = В медиатеке нет файла для этого трека.
tag-genres-no-suggestions = Предложить нечего; введите жанр.
tag-genres-progress = { $at } из { $total } без жанра
tag-genres-skip = Пропустить
tag-genres-thinking = Читаем соседей
tag-genres-undo = Отменить
tag-genres-unwritable = Этот трек лежит внутри общего cue-образа, поэтому его жанр не записать. Пропустите его.
tag-genres-window-title = rox - Проставить жанры
tag-genres-looking-up = Спрашиваем Last.fm
tag-genres-lookup = Найти на Last.fm
tag-genres-auto-lookup = Автоматически
tag-genres-lookup-found = Last.fm помечает { $artist } как: { $tags }
tag-genres-lookup-none = У Last.fm нет тегов для { $artist }.
tag-genres-lookup-off = Онлайн-поиск исполнителей выключен в настройках.
tag-genres-why-acoustic = { $count ->
    [one] { $count } трек с похожим звучанием
    [few] { $count } трека с похожим звучанием
    [many] { $count } треков с похожим звучанием
   *[other] { $count } трека с похожим звучанием
}
tag-genres-why-album = { $count ->
    [one] { $count } трек в этом альбоме
    [few] { $count } трека в этом альбоме
    [many] { $count } треков в этом альбоме
   *[other] { $count } трека в этом альбоме
}
tag-genres-why-artist = { $count ->
    [one] { $count } трек этого исполнителя
    [few] { $count } трека этого исполнителя
    [many] { $count } треков этого исполнителя
   *[other] { $count } трека этого исполнителя
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Пометить весь альбом трека и { $count } соседний трек
    [few] Пометить весь альбом трека и { $count } соседних трека
    [many] Пометить весь альбом трека и { $count } соседних треков
   *[other] Пометить весь альбом трека и { $count } соседних трека
}
tag-genres-apply = Применить
tag-genres-queue-ask = Запустить очередь?
tag-genres-queue-ask-body = Нажатие цифры или щелчок по варианту сразу записывает жанр в файл и открывает следующий трек. То же происходит, если применить набранный жанр. «Отменить» возвращает последний.
tag-genres-write-ask = Поменять жанр на { $genre }?
tag-genres-write-ask-body = { $count ->
    [one] Жанр будет записан в { $count } файл. «Отменить» вернёт прежний.
    [few] Жанр будет записан в { $count } файла. «Отменить» вернёт прежний.
    [many] Жанр будет записан в { $count } файлов. «Отменить» вернёт прежний.
   *[other] Жанр будет записан в { $count } файла. «Отменить» вернёт прежний.
}
tag-genres-begin = Запустить очередь
tag-genres-col-genre = Жанр
tag-genres-col-match = Совпадение
tag-genres-col-why = Почему
tag-genres-current-genre = Жанр: { $genre }
tag-genres-idle = Ничего не играет. Запустите очередь, чтобы пройти треки без жанра, или включите что-нибудь, чтобы пометить заново.
tag-genres-idle-selected = Ничего не выбрано. Выберите трек, чтобы пометить его, или запустите очередь, чтобы пройти треки без жанра.
tag-genres-follow = Следовать
tag-genres-no-genre = Жанра пока нет
tag-genres-stop = Остановить очередь
tag-genres-untagged-count = { $count ->
    [one] { $count } трек без жанра
    [few] { $count } трека без жанра
    [many] { $count } треков без жанра
   *[other] { $count } трека без жанра
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Запись { $done } из { $total }

## Smart playlists
smart-playlist-damaged = Сохранённые правила этого плейлиста повреждены, поэтому их нельзя прочитать или изменить.
smart-playlist-edit-title = Правка умного плейлиста
smart-playlist-limit-label = Лимит
smart-playlist-limit-placeholder = Без лимита
smart-playlist-locked = Правила этого плейлиста сохранены более новой версией rox, поэтому здесь их нельзя изменить.
smart-playlist-match-count = { $count ->
    [one] { $count } трек подходит
    [few] { $count } трека подходят
    [many] { $count } треков подходит
   *[other] { $count } трека подходят
}
smart-playlist-matched-tracks = Подошедшие треки
smart-playlist-new-title = Новый умный плейлист
smart-playlist-no-matches = Подходящих треков нет
smart-playlist-query-label = Запрос
smart-playlist-sort-default = Порядок по умолчанию
smart-playlist-sort-added = Добавлено
smart-playlist-sort-label = Сортировка
smart-playlist-unknown-field = «{ $field }:» — это не поле, поэтому оно ищется как обычный текст
smart-playlist-any-text = Любой текст
smart-playlist-face-rules = Правила
smart-playlist-face-text = Текст
smart-playlist-find-by = Искать по
smart-playlist-more-tags = Другие теги
smart-playlist-no-rule = Правила не могут показать «{ $term }», поэтому запрос остаётся текстом
smart-playlist-op-at-least = не меньше
smart-playlist-op-at-most = не больше
smart-playlist-op-empty = пусто
smart-playlist-op-has = содержит
smart-playlist-op-has-not = не содержит
smart-playlist-op-in = находится в
smart-playlist-op-is = равно
smart-playlist-op-is-not = не равно
smart-playlist-op-less = меньше
smart-playlist-op-more = больше
smart-playlist-op-never = никогда
smart-playlist-op-no = нет
smart-playlist-op-not-in = не находится в
smart-playlist-op-not-within = не за последние
smart-playlist-op-older = более
smart-playlist-op-within = за последние
smart-playlist-op-yes = да
smart-playlist-rule-add = Добавить правило
smart-playlist-rule-blank = Без значения правило не действует
smart-playlist-rule-blank-number = Без числа правило не действует
smart-playlist-rule-every = Трек должен подходить под каждое правило
smart-playlist-rule-never-in = Включает ни разу не игравшие треки
smart-playlist-rule-never-out = Без ни разу не игравших треков
smart-playlist-rule-number = Введите целое число
smart-playlist-rule-length = Введите минуты и секунды, например 3:30
smart-playlist-rule-rate = Введите частоту в кГц, например 44.1
smart-playlist-rule-path = Введите полный путь, например /Music/Jazz
smart-playlist-rule-quote = Поиск не находит кавычки, поэтому они убираются
smart-playlist-rule-subfolders = Вложенные папки тоже учитываются
smart-playlist-slip-and = «{ $word }» ищется как текст. Все условия и так должны совпасть, уберите его
smart-playlist-slip-days = «{ $term }» не задаёт число дней. Пишите так: lastplayed:<200d
smart-playlist-slip-folder = Чтобы выбрать одну папку, укажите полный путь после знака равенства, например folder:="/Music/Jazz"
smart-playlist-slip-hyphen = «{ $term }» ищется как текст. Дефис исключает только с полем, например -title:live
smart-playlist-slip-lyrics = «{ $term }» ищется как текст, а не в текстах песен. has:lyrics находит треки с текстом, а -lyrics без него
smart-playlist-slip-not = «{ $word }» ищется как текст. Чтобы исключить, поставьте дефис перед полем, например -genre:rock
smart-playlist-slip-number = «{ $term }» не задаёт число. Пишите так: { $field }:>=4
smart-playlist-slip-or = Условия ИЛИ нет, поэтому «{ $word }» ищется как текст. Совпасть должно всё
smart-playlist-slip-stars = Оценки идут от 0 до 5
smart-playlist-slip-unit = «{ $word }» ищется как текст. Дни пишутся буквой d без пробела, например lastplayed:<200d
smart-playlist-slip-year = Годы нельзя сравнивать. year:199 находит 1990-е
smart-playlist-unit-days = { $count ->
    [one] день
    [few] дня
    [many] дней
   *[other] дня
}
smart-playlist-unit-days-ago = { $count ->
    [one] дня назад
    [few] дней назад
    [many] дней назад
   *[other] дня назад
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Спрашивать
grouping-add-whole = Вся группировка
grouping-add-onward = Начиная с трека
grouping-add-picked = Только выбранное
grouping-ask-intro = Треки одного альбома с одинаковым тегом «Группировка» могут быть связаны, например когда песни переходят одна в другую. Вы выбрали только часть таких треков.
grouping-ask-name = Группировка: { $name } ({ $album })
grouping-ask-reach = Этот тег в медиатеке: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] Ещё { $count } трек
    [few] Ещё { $count } трека
    [many] Ещё { $count } треков
   *[other] Ещё { $count } трека
}
grouping-ask-more-groupings = { $count ->
    [one] Ещё { $count } группировка
    [few] Ещё { $count } группировки
    [many] Ещё { $count } группировок
   *[other] Ещё { $count } группировки
}
grouping-ask-others = Другие теги «Группировка» в медиатеке: { $count }
grouping-ask-more = Ещё { $count }
grouping-ask-queue = Что добавлять в очередь, когда вы выбрали часть группировки?
grouping-ask-playlist = Что добавлять в плейлист, когда вы выбрали часть группировки?
grouping-ask-whole = Добавляет все её треки в порядке альбома.
grouping-ask-onward = Добавляет выбранный трек и те, что идут после него.
grouping-ask-picked = Добавляет выбранные треки и ничего больше. Подойдёт, если в теге «Группировка» у вас жанры или настроения.
grouping-ask-adds = В этот раз также: { $titles }
grouping-ask-adds-count = { $count ->
    [one] В этот раз это ещё { $count } трек.
    [few] В этот раз это ещё { $count } трека.
    [many] В этот раз это ещё { $count } треков.
   *[other] В этот раз это ещё { $count } трека.
}
grouping-ask-adds-none = В этот раз больше добавлять нечего.
grouping-ask-queue-later = Теперь rox будет так делать при добавлении в очередь и больше не спросит. Изменить это можно в Настройки > Воспроизведение.
grouping-ask-playlist-later = Теперь rox будет так делать при добавлении в плейлист и больше не спросит. Изменить это можно в Настройки > Воспроизведение.
grouping-ask-add = Добавить
playlist-create-not-savable = Назовите плейлист, чтобы сохранить его
playlist-create-placeholder = Название плейлиста
playlist-create-rename-title = Переименовать плейлист
playlist-create-title = Новый плейлист
playlist-create-folder-title = Новая папка
playlist-create-folder-rename-title = Переименовать папку
playlist-create-folder-placeholder = Название папки
playlist-create-folder-not-savable = Назовите папку, чтобы сохранить её
playlist-create-in-folder = В папке { $folder }
playlist-create-in-rox = В rox
playlist-create-on-service = В { $service }
playlist-create-where = Где
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Дайте треку название, чтобы сохранить его
track-title-saving = Сохранение названия
track-title-window-title = rox - Переименование трека

## Cover tools
cover-art-back = Задняя
cover-art-disc = Диск
cover-art-front = Передняя
cover-artwork = Изображение
    .description = Какую картинку показывать; слот, которого нет в файле, откатывается к передней обложке
cover-animated = Анимированная обложка
    .description = Воспроизводит анимированную обложку из папки альбома, например cover.gif, cover.webp или cover.mp4, пока играет музыка
cover-animated-needs-ffmpeg = Анимированная обложка этого альбома представляет собой видео, и для воспроизведения нужен FFmpeg.
cover-disc-style = Стиль диска
    .description = Оформить изображение как компакт-диск или как этикетку винила
cover-disc-off = Выкл
cover-disc-cd = CD
cover-disc-vinyl = Винил
cover-editor-choose-image = Выбрать изображение
cover-editor-from-folder = Из файла { $file } в папке, в треке обложки нет
cover-editor-multiple = Несколько
cover-editor-none = Нет
cover-editor-not-an-image = Этот файл не изображение, которое rox умеет встраивать
cover-editor-not-decoded = Это изображение не удалось декодировать
cover-editor-reading = Чтение текущей обложки
cover-editor-remove = Удалить
cover-editor-replace = Заменить
cover-editor-revert = Откатить
cover-editor-save-errors = Файлов с ошибкой: { $count }; { $error }
cover-editor-saving-progress = Сохранение { $done }/{ $total }
cover-editor-search-online = Искать в сети
cover-editor-section = Обложка
cover-editor-slot-back = Задняя обложка
cover-editor-slot-front = Передняя обложка
cover-editor-slot-media = Носитель
cover-editor-slot-artist = Исполнитель
cover-inspector-window-title = rox - Обложка
cover-inspector-fit = Вписать
cover-inspector-actual-size = 1:1
cover-inspector-copy = Копировать
cover-inspector-save = Сохранить
cover-inspector-position = { $index } из { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent }%
cover-inspect = Открыть в полном размере
shader-read-error = чтение { $path }: { $error }
plugin-sync-still-paging = { $collection } всё ещё отдаёт страницы после { $pages }
cover-editor-will-remove = Будет удалено
cover-editor-window-title = rox - Обложка
cover-matcher-blocked-fetching = Загрузка полного изображения
cover-matcher-blocked-no-cover = Ставить нечего, обложек нет
cover-matcher-blocked-pick = Выберите обложку, чтобы поставить её
cover-matcher-cover-count = { $count ->
    [one] { $count } обложка
    [few] { $count } обложки
    [many] { $count } обложек
   *[other] { $count } обложки
}
cover-matcher-editor-closed = Редактор обложек был закрыт
cover-matcher-no-covers = Обложек не найдено
cover-matcher-search-failed = Поиск не удался: { $error }
cover-matcher-searching = Поиск
cover-matcher-set-cover = Поставить обложку
cover-matcher-setting = Установка...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Неподдерживаемый формат изображения
cover-matcher-window-title = rox - Поиск обложек
cover-spin = Вращение
    .description = Крутить диск, пока играет трек; действует на слот диска или на стиль диска
cover-spin-disc = Крутить диск
cover-spin-ramp = Разгон вращения
    .description = Сколько диску нужно, чтобы выйти на полную скорость и накатом сбросить её обратно
cover-spin-speed = Скорость вращения
    .description = Полная скорость, в оборотах в минуту
cover-fit = Масштабирование
    .description = Вписать показывает изображение целиком; Обрезать заполняет панель и срезает лишнее; Растянуть заполняет её, не считаясь с пропорциями
cover-fit-crop = Обрезать
cover-fit-letterbox = Вписать
cover-fit-stretch = Растянуть
cover-search-blocked-format = Поиск обложки недоступен: rox не может сохранить её в этот файл ({ $format })
cover-search-blocked-missing = Поиск обложки недоступен: файл этого трека отсутствует
cover-search-blocked-offline = Поиск обложки недоступен: все источники обложек выключены в разделе Настройки > { $page }
cover-search-blocked-remote = Поиск обложки недоступен: этот трек не является файлом на этом компьютере
cover-search-blocked-unlisted = Поиск обложки недоступен: этого трека нет в медиатеке
cover-suggest-confirm = Подтвердить
cover-suggest-confirm-hint = Сохранить эту обложку в файлы альбома
cover-suggest-failed = Не удалось сохранить обложку: { $reason }
cover-title = Обложка
cover-preset-turntable = Проигрыватель
cover-preset-cd-player = CD-плеер
cover-preset-disc-scan = Скан диска
cover-preset-preview = Предпросмотр

## Lyrics
lyrics-always-centered = Всегда по центру
    .description = Добить концы пустотой, чтобы первая и последняя строки тоже вставали по центру
lyrics-bold = Жирный
lyrics-build-word-by-word = Следовать за словами
    .description = Вести указатель чтения по активной строке. «С таймингами» работает только для текстов со временем каждого слова, «Всегда» оценивает его и для остальных
lyrics-edge-bottom = Снизу
lyrics-edge-top = Сверху
lyrics-edit-clear = Убрать
lyrics-edit-clear-all-times = Все отметки
lyrics-edit-clear-word-times = Отметки слов
lyrics-edit-detail-by = Разметка
lyrics-edit-detail-language = Язык песни
lyrics-edit-detail-length = Длительность
lyrics-edit-details = Сведения
lyrics-edit-details-fill = Взять из трека
lyrics-edit-format-plain = обычный текст
lyrics-edit-hint-line = чтобы отметить строку, или
lyrics-edit-hint-to-save = чтобы сохранить,
lyrics-edit-hint-word = чтобы отметить слово
lyrics-edit-language-invalid = Код языка выглядит как en, ja или ja-Latn
lyrics-edit-loading = Загрузка текста
lyrics-edit-lyrics = Править текст
lyrics-edit-needs-times = Переводы, чтения и голоса появятся, когда у строк будет время
lyrics-edit-offset = Смещение
lyrics-edit-offset-unit = с
lyrics-edit-reading = Чтение
lyrics-edit-reading-for = Чтение для
lyrics-edit-reading-kana = Запишите чтение хираганой или катаканой
lyrics-edit-reading-kanji-only = Чтение ставится только над кандзи, поэтому выделите одни кандзи
lyrics-edit-reading-pick = Выделите кандзи в тексте или поставьте курсор рядом, чтобы задать им чтение
lyrics-edit-reading-placeholder = Как читается, каной
lyrics-edit-saves-beside = Сохраняется как { $format } в { $file }, файл { $old } остаётся
lyrics-edit-saves-sidecar = Сохраняется как { $format } в { $file }
lyrics-edit-saves-store = Сохраняется как { $format } в папке текстов rox
lyrics-edit-saves-tag = Сохраняется как { $format } в теге текста трека
lyrics-edit-saving = Сохранение
lyrics-edit-section = Текст песни
lyrics-edit-stamp = Отметить
lyrics-edit-stamp-time = Отметить { $time }
lyrics-edit-stamp-word = Отметить слово
lyrics-edit-translating = Перевод строки
lyrics-edit-translation = Перевод
lyrics-edit-translation-no-line = Поставьте курсор на строку текста, чтобы перевести её
lyrics-edit-translation-placeholder = Введите перевод и нажмите Enter
lyrics-edit-voice = Голос
lyrics-edit-voice-add = Добавить
lyrics-edit-voice-for = Голос для
lyrics-edit-voice-no-line = Поставьте курсор на строку текста или выделите несколько, чтобы задать им голос
lyrics-edit-voice-none = Без голоса
lyrics-edit-voice-placeholder = Новый голос
lyrics-edit-warning-count = { $at } из { $count }
lyrics-edit-warning-empty-voice = У этого голоса нет имени, поэтому у строки нет голоса
lyrics-edit-warning-line = Строка { $line }
lyrics-edit-warning-offset = Смещение не является числом, поэтому оно не учитывается
lyrics-edit-warning-orphan-background = Над этим бэк-вокалом нет строки текста, поэтому он не показывается
lyrics-edit-warning-orphan-translation = Над этим переводом нет строки текста, поэтому он не показывается
lyrics-edit-warning-reading = Чтение пишется каной только над кандзи, поэтому это показано как текст
lyrics-edit-warning-time = Это время не читается, поэтому строка не показывается
lyrics-edit-warning-translation = Код языка этого перевода не читается, поэтому он не показывается
lyrics-edit-warning-translation-voice = Перевод берёт голос своей строки, поэтому голос здесь не учитывается
lyrics-edit-warning-untimed = У этой строки ещё нет времени, поэтому она не показывается во время песни
lyrics-edit-warning-word-time = Время слова в этой строке не читается, поэтому оно показано как текст
lyrics-edit-window-title = rox - Правка текста
lyrics-fade-lines-in = Проявлять строки
    .description = Выводить строку из полутени, когда она становится активной
lyrics-falloff-edge = Край затухания
    .description = С какой стороны от активной строки затухание гасит текст
lyrics-find-online = Найти текст в сети...
lyrics-follow-playback = Следовать за воспроизведением
    .description = Плавно выводить активную строку к середине, пока играет синхронизированный текст
lyrics-line-accent = Выделять текущую строку
    .description = Показывать строку, которая сейчас поётся, акцентным цветом
lyrics-wheel = Колесо мыши
    .description = Что делает прокрутка, пока синхронизированный текст следует за песней. «Листать текст» прокручивает лист, не трогая песню, через несколько секунд возвращается к поющейся строке и ничего не делает там, где помещается одна строка. «Перематывать песню» переходит по песне строка за строкой
lyrics-wheel-browse = Листать текст
lyrics-wheel-seek = Перематывать песню
lyrics-font = Шрифт
    .description = Гарнитура текста песни; по умолчанию следует шрифту приложения
lyrics-furigana = Фуригана
    .description = Показывать чтения мелким шрифтом над кандзи, к которым они относятся
lyrics-gap-threshold = Порог паузы
    .description = Сколько должно длиться вступление или пауза, чтобы получить отдых
lyrics-follow-words-off = Выкл.
lyrics-follow-words-synced = С таймингами
lyrics-follow-words-always = Всегда
lyrics-head-build = Сборка
lyrics-head-fill = Заливка
lyrics-hide-upcoming = Скрывать следующие строки
    .description = Держать скрытой каждую строку, до которой указатель ещё не дошёл, чтобы лист открывался по ходу
lyrics-one-line = По одной строке
    .description = Показывает только поющуюся строку по центру панели, чтобы она поместилась и в низкой панели
lyrics-lead-in-rest = Отдых перед вступлением
    .description = Показывать пустой отдых перед длинным вступлением, чтобы первая строка проявилась, когда до неё дойдёт
lyrics-line-falloff = Затухание строк
    .description = Насколько каждая строка тускнеет с каждым шагом от активной
lyrics-line-spacing = Межстрочный интервал
    .description = Расстояние между синхронизированными строками, кратное размеру текста
lyrics-look-again = Искать снова
lyrics-mark-dots = Точки
lyrics-mark-note = Нота
lyrics-marked-notice = Отмечено: без текста
lyrics-matcher-blocked-no-match = Нечего применять, совпадений нет
lyrics-matcher-blocked-pick = Выберите совпадение, чтобы применить
lyrics-matcher-blocked-saving = Сохранение слов
lyrics-matcher-match-count = { $count ->
    [one] { $count } совпадение
    [few] { $count } совпадения
    [many] { $count } совпадений
   *[other] { $count } совпадения
}
lyrics-matcher-no-query = У этого трека нет исполнителя и названия, по которым можно искать
lyrics-matcher-pick-preview = Выберите совпадение для предпросмотра
lyrics-matcher-raw = Исходный текст
lyrics-matcher-search-failed = Поиск не удался: { $error }
lyrics-matcher-searching = Поиск
lyrics-matcher-no-matches = Совпадений не найдено
lyrics-matcher-synced-tag = { $provider }  синхронизировано
lyrics-matcher-word-synced-tag = { $provider }  синхронизировано по словам
lyrics-matcher-window-title = rox - Поиск текстов
lyrics-no-lyrics-notice = Нет текста
lyrics-no-lyrics-track = Для этого трека нет текста
lyrics-pick-match = { $count ->
    [one] Выбрать из { $count } совпадения
    [few] Выбрать из { $count } совпадений
    [many] Выбрать из { $count } совпадений
   *[other] Выбрать из { $count } совпадения
}
lyrics-read-head-style = Указатель чтения
    .description = Как активная строка показывает указатель: караоке-заливкой по всей строке или словами, собирающимися по очереди
lyrics-rest-in-gaps = Отдых в паузах
    .description = Переходить на пустой отдых на длинном проигрыше вместо того, чтобы держать последнюю строку
lyrics-rest-marker = Знак отдыха
    .description = Что показывает строка без слов в синхронизированном тексте, в паузах и на пустых строках
lyrics-hide-notices = Скрывать пустые подсказки
    .description = Оставляет панель пустой без трека или без текста; кнопка поиска и название песни следуют своим переключателям
lyrics-hide-empty = Сворачивать без текста
    .description = Без трека или без текста панель не занимает места, и соседние панели смыкаются
lyrics-search-button = Кнопка поиска в сети
    .description = Показывать кнопку поиска на пустой панели; контекстное меню всё равно умеет искать текст
lyrics-search-online = Искать в сети
lyrics-show-song-name = Показывать название песни
    .description = Показывать название трека на пустой панели, над строкой об отсутствии текста
lyrics-text-size = Размер текста
    .description = Текст песни; высота синхронизированной строки следует за ним
lyrics-title = Текст песни
lyrics-title-unsynced = Название над несинхронизированным
    .description = Закрепить название трека над несинхронизированным текстом, чтобы его было видно и в короткой панели
lyrics-translation = Перевод
lyrics-translations = Переводы
    .description = Показывать перевод мелкой строкой под каждой строкой текста; если языков несколько, язык выбирается в меню
lyrics-unsure-notice = Ни одно совпадение не было достаточно уверенным, чтобы его сохранить
lyrics-unsung-dim = Затемнение неспетого
    .description = Насколько заливка гасит ещё не спетую часть активной строки
lyrics-voice-colours = Цвета голосов
    .description = Подкрашивать строки каждого голоса в дуэте или хоровой песне, чтобы отличать их от остальных
lyrics-wipe-lyrics = Стереть текст
lyrics-word-accent = Выделять новые слова
    .description = В режиме «Сборка» каждое слово появляется акцентным цветом, а затем принимает цвет текста
lyrics-wrap-lines = Переносить длинные строки
    .description = Пусть слишком широкая для панели строка переходит на следующую, а не обрезается
lyrics-preset-karaoke = Караоке
lyrics-preset-teleprompter = Телесуфлёр
lyrics-preset-quiet = Тихий

## Analysis passes
pass-acoustic-body = { $model } разбирает, как звучит каждый из них, чтобы медиатека умела находить музыку, похожую на играющую. Всё считается на этой машине, а уже описанное пропускается. { $lands }
pass-acoustic-lands-database = Результаты идут в базу медиатеки, а ваши файлы остаются нетронутыми.
pass-acoustic-lands-tags = Результаты идут в базу медиатеки, а для MP3, FLAC, Opus, WavPack, Monkey's Audio и Musepack ещё и в теги каждого файла, так что сохранятся при пересборке базы. У остальных форматов остаётся только копия в базе.
pass-acoustic-title = { $count ->
    [one] Проанализировать { $count } трек?
    [few] Проанализировать { $count } трека?
    [many] Проанализировать { $count } треков?
   *[other] Проанализировать { $count } трека?
}
pass-analyze = Проанализировать
pass-estimate-at = { $estimate } в { $workers_phrase }.
pass-estimate-button = Оценить
pass-estimating = Оценка...
pass-measure = Измерить
pass-no-estimate = На этой машине ещё ничего не запускалось, поэтому оценки нет. «Оценить» прогонит несколько треков и посчитает остальное по ним.
pass-replaygain-body = Каждый файл декодируется и измеряется, чтобы играть на той громкости, на которую его свели. Альбомы меряются целиком там, где усиления нет ни у одного их трека. { $lands }
pass-replaygain-lands-database = Числа идут в базу медиатеки, а ваши файлы остаются нетронутыми.
pass-replaygain-lands-tags = Числа записываются обратно в теги каждого файла, туда, где их читает любой другой плеер.
pass-replaygain-title = { $count ->
    [one] Измерить { $count } трек?
    [few] Измерить { $count } трека?
    [many] Измерить { $count } треков?
   *[other] Измерить { $count } трека?
}
pass-tempo-body = Из каждого файла декодируются два окна по полминуты и в них считаются удары, а если эти два расходятся, читаются ещё окна, чтобы медиатека умела показать, на какой скорости идёт трек. Лучше всего работает на музыке, записанной под клик, и пропускает то, что измерить не выходит. Числа идут в базу медиатеки, а ваши файлы остаются нетронутыми.
pass-tempo-retry-body = Эти треки прошлый проход уже прослушал и ритма в них не нашёл. Повтор снова декодирует каждый из них, так что смысл в нём появляется только после того, как подсчёт ударов стал лучше.
pass-tempo-retry-title = Прослушать заново отклонённые треки ({ $count })?
pass-tempo-title = { $count ->
    [one] Определить темп { $count } трека?
    [few] Определить темп { $count } треков?
    [many] Определить темп { $count } треков?
   *[other] Определить темп { $count } треков?
}
pass-timing = Считаем темп на нескольких треках
pass-timing-failed = Не удалось определить темп для этой медиатеки: { $error }
pass-fill = Заполнить
pass-sortnames-body = Каждый исполнитель ищется на MusicBrainz ради латинского написания, по которому он сортируется, чтобы 米津玄師 попал на букву Y. Сервис разрешает один запрос в секунду, и это задаёт темп. Ответы попадают в базу медиатеки, файлы не трогаются никогда.
pass-sortnames-scope-all = Искать и те имена, которые уже сортируются латиницей
pass-romanize = Романизировать
pass-romanize-body = Каждое название, альбом и исполнитель без имени для сортировки читается латиницей, чтобы レモン находилось по запросу "lemon". Корейскому и китайскому больше ничего не нужно. Японским кандзи нужен словарь из Настройки > Медиатека, а IPADIC ошибается в именах достаточно часто, чтобы редактор тегов был на месте для правки. Ответы попадают в базу медиатеки, файлы не трогаются никогда.
pass-romanize-title = Прочитать латиницей названий: { $count }?
pass-romanize-skips-kanji = { $kanji } из { $total } значений — кандзи, они будут пропущены, пока не установлен японский словарь. Возьмите его в Настройки > Медиатека.
pass-sortnames-title = Найти исполнителей: { $count }?
pass-workers = Потоки

## Search
quick-play-comfortable-rows = Просторные строки
    .description = Дать каждому результату больше высоты
settings-application-show-in = Щелчки по альбому и исполнителю
    .description = «Авто» добавляет тег в поле запроса, если оно есть в рабочем пространстве, иначе открывает поиск. «Поиск» всегда открывает поиск, в том числе из поля запроса
settings-application-show-in-search = Поиск
settings-application-show-in-adaptive = Авто
quick-play-whole = Альбомы, исполнители и жанры
    .description = Что делает щелчок по альбому, исполнителю или жанру в результатах
quick-play-whole-show = Показать
quick-play-track = Треки
    .description = Что делает щелчок по треку в результатах
quick-play-dim = Затемнять фон
    .description = Затемнять главное окно позади поиска
quick-play-keep-open = Не закрывать
    .description = Оставлять поиск поверх главного окна открытым после выбора
quick-play-terms = Условия поиска
    .description = Показывать условия вроде title: и year: под результатами
quick-play-display = Параметры отображения
quick-play-cover = Обложка
    .description = Показывать миниатюру обложки слева от каждого результата
quick-play-duration = Длительность
    .description = Показывать длину каждого результата справа
quick-play-search-placeholder = Поиск по медиатеке
quick-play-library-empty = Медиатека пуста
quick-play-subtitle = Подпись
    .description = Показывать исполнителя и альбом под каждым результатом
quick-play-syntax-absent = Строки вообще без значения
    .example = -year
quick-play-syntax-exclude = Всё, кроме совпадений
    .example = -genre:rock
quick-play-syntax-field = Закрепить одно поле, значения с пробелами в кавычках
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Любой другой тег из ваших файлов, по его имени
    .example = tag:mood:calm
quick-play-syntax-free = Совпадает с названием, исполнителем, исполнителем альбома, альбомом или жанром
    .example = daft punk
quick-play-syntax-numeric = Сравнение числа; plays:0 и added:<90d работают так же
    .example = rating:>=4
quick-play-syntax-length = Длиннее пяти минут
    .example = length:>5:00
quick-play-syntax-lyrics = Треки с текстом песни
    .example = has:lyrics
quick-play-syntax-title = Синтаксис поиска
quick-play-syntax-year = Это цифры, поэтому префикс берёт всё десятилетие
    .example = year:199
quick-play-hint-folder = одна папка со всем содержимым
quick-play-hint-not-within = { $count ->
    [one] не за последний { $count } день
    [few] не за последние { $count } дня
    [many] не за последние { $count } дней
   *[other] не за последние { $count } дня
}
quick-play-hint-not-within-or-never = { $count ->
    [one] не за { $count } день или никогда
    [few] не за { $count } дня или никогда
    [many] не за { $count } дней или никогда
   *[other] не за { $count } дня или никогда
}
quick-play-hint-older = { $count ->
    [one] более { $count } дня назад
    [few] более { $count } дней назад
    [many] более { $count } дней назад
   *[other] более { $count } дня назад
}
quick-play-hint-played = играл хотя бы раз
quick-play-hint-played-more = { $count ->
    [one] играл более { $count } раза
    [few] играл более { $count } раз
    [many] играл более { $count } раз
   *[other] играл более { $count } раза
}
quick-play-hint-stars = { $count ->
    [one] { $count } звезда
    [few] { $count } звезды
    [many] { $count } звёзд
   *[other] { $count } звезды
}
quick-play-hint-stars-up = { $count ->
    [one] { $count } звезда и больше
    [few] { $count } звезды и больше
    [many] { $count } звёзд и больше
   *[other] { $count } звезды и больше
}
quick-play-hint-unplayed = ни разу не играл
quick-play-hint-unrated = без оценки
quick-play-hint-within = { $count ->
    [one] за последний { $count } день
    [few] за последние { $count } дня
    [many] за последние { $count } дней
   *[other] за последние { $count } дня
}
quick-play-syntax-folder = Папка со всем содержимым, по любой части пути
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Только эта папка со всем содержимым, по полному пути
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Играло за последние 30 дней
    .example = lastplayed:<30d
quick-play-syntax-stale = Не играло за последние 200 дней или никогда
    .example = -lastplayed:<200d
quick-play-tag-album = Альбом
quick-play-tag-artist = Исполнитель
quick-play-tag-genre = Жанр

## Drawer panel
drawer-add-tooltip = Добавить выдвижную панель
drawer-slot-drawer = Выдвигаемая панель: { $panel }
drawer-answers = Откликается на
    .description = Какие выборы открывают ящик: только его собственная основная панель или любая панель за её пределами
drawer-dim = Затемнение
    .description = Насколько сильно тускнеет основная панель за открытым ящиком
drawer-edge = Край
    .description = Край, к которому прижат ящик и от которого он выезжает
drawer-edge-bottom = Снизу
drawer-edge-top = Сверху
drawer-handle = Ручка
    .description = Показывать зацеп у края панели. Если скрыть, до выбора от ящика не видно ничего, а потом зацеп остаётся, пока держится выбор, так что закрывшийся ящик можно вытянуть обратно
drawer-open-on = Открывать по
    .description = Задержка на ручке открывает ящик всегда; выбор добавляет к этому клик в основной панели
drawer-pin-open = Закрепить открытым
drawer-reveal = Раскрытие
    .description = Какую часть панели закрывает открытый ящик
drawer-scope-elsewhere = В других панелях
drawer-scope-main = Основная панель
drawer-title = Выдвижная панель
drawer-trigger-hover = Наведение
drawer-trigger-selection = Выбор

## Popover panel

popover-color = Цвет
popover-empty = Пусто. Включите режим дизайна, чтобы добавить панель
popover-fit = По содержимому
    .description = Открывается по высоте списка внутри, какая бы высота ни стояла ниже. Панель без собственной высоты открывается на высоту, заданную ниже
popover-height = Высота
    .description = Высота открытой панели. В тесном окне она уменьшается
popover-icon = Значок
    .description = Значок на кнопке. Без значка и подписи кнопка показывает значок панели, которую открывает
popover-label = Подпись
    .description = Текст на кнопке, рядом со значком или вместо него
popover-preset-playback-menu = Меню воспроизведения
popover-slot-panel = Панель во всплывающем окне: { $panel }
popover-title = Всплывающая панель
popover-width = Ширина
    .description = Ширина открытой панели. В тесном окне она уменьшается

## Mini player
mini-tip-back = Назад к полному макету
mini-tip-shrink = Свернуть до мини-плеера

## System tray
tray-open = Открыть
tray-pause = Пауза
tray-play = Воспроизвести
tray-quit = Выход

## Window controls
window-controls-close = Закрыть
window-controls-maximize = Развернуть
window-controls-exit-fullscreen = Выйти из полноэкранного режима
window-controls-fullscreen-zoom = Полный экран, или щелчок с Option для увеличения
window-controls-mini-toggle = Переключатель мини
window-controls-minimize = Свернуть
window-controls-pieces = Кнопки
    .description = Тяните вдоль полосы, чтобы менять порядок; тяните между строками либо жмите x и плюс на плашке, чтобы скрывать и показывать. Переключатель мини появляется, как только мини-макет назначен
window-controls-pin = Закрепить
window-controls-pin-mini-only = Закреплять только в мини
    .description = Показывать кнопку закрепления, только пока окно на мини-макете. В Wayland для закрепления нужен KWin и установка не из Flatpak
window-controls-pin-tip-off = Больше не держать поверх других окон
window-controls-pin-tip-on = Держать поверх других окон
window-controls-style = Стиль
    .description = Плоские значки или светофор macOS
window-controls-style-icons = Значки
window-controls-title = Кнопки окна
window-controls-traffic-lights = Светофор

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Анализ
viz-section-color = Цвет
viz-section-peaks = Пики
viz-section-playback = Воспроизведение
viz-section-scale = Шкала
viz-section-signal = Сигнал

## Spectrum panel
spectrum-attack = Атака
    .description = Сколько времени полоса поднимается почти до более громкого уровня
spectrum-axis-labels = Подписи осей
    .description = Отметить диапазон по ширине панели: октавы (C1, C2, ...) или частоты (100, 1k, 10k)
spectrum-bar-gap = Зазор между полосами
    .description = Место между полосами, чем шире зазор, тем меньше полос помещается
spectrum-bar-width = Ширина полосы
    .description = Насколько толстой рисуется каждая полоса, чем тоньше, тем больше полос помещается
spectrum-block-gap = Зазор между блоками
    .description = Шов между ячейками в столбце
spectrum-block-height = Высота блока
    .description = Насколько высокой рисуется каждая ячейка в столбце
spectrum-cap-gravity = Гравитация пиков
    .description = Насколько резко падают метки пиков, когда полоса опускается
spectrum-ceiling = Потолок
    .description = Уровень, который заполняет полосу доверху, так что всё громче него упирается туда
spectrum-fft-size = Размер FFT
    .description = Окно анализа; короткое реагирует быстро, длинное различает точнее
spectrum-floor = Пол
    .description = Уровень у основания полос, так что всё тише него ничего не рисует
spectrum-frequency-scale = Шкала частот
    .description = Как полосы распределяются по диапазону: логарифмическая даёт каждой октаве одну ширину, мел следует восприятию высоты, линейная даёт каждому герцу одну ширину
spectrum-gradient-base-color = Базовый цвет
    .description = Тихий конец своей шкалы
spectrum-gradient-cover = Обложка
spectrum-gradient-curve = Кривая
    .description = Насколько громким должен быть уровень, чтобы принять цвет вершины. 1 смешивает равномерно, большие значения оставляют его для пиков
spectrum-gradient-mode = Градиент
    .description = Красить полосы по громкости: шкалой темы, цветами обложки при окраске по треку или своей парой цветов
spectrum-gradient-theme = Тема
spectrum-gradient-tip-color = Цвет вершины
    .description = Громкий конец своей шкалы
spectrum-high-bound-description = Самая высокая частота, которую анализируют полосы
spectrum-high-fft-size = Размер FFT сверху
    .description = Окно анализа для полос выше точки разделения
spectrum-hold-on-pause = Держать на паузе
    .description = Заморозить полосы на паузе, а не давать им упасть в тишину
spectrum-labels-frequency = Частота
spectrum-labels-pitch = Ноты
spectrum-level-lines = Линии уровня
    .description = Рисовать линии поперёк панели на заданных уровнях
spectrum-level-marks = Отметки уровня
    .description = Подписать линии уровня в dBFS
spectrum-low-bound-description = Самая низкая частота, которую анализируют полосы
spectrum-orientation = Ориентация
    .description = Край, от которого растут полосы
spectrum-outline-bars = Контурные полосы
    .description = Рисовать каждую полосу пустым контуром вместо заливки градиентом
spectrum-outline-width = Толщина контура
    .description = Толщина обводки пустых полос
spectrum-peak-caps = Метки пиков
    .description = Держать метку на недавнем пике каждой полосы
spectrum-release = Спад
    .description = Сколько времени полоса опускается почти до конца, когда звук стихает
spectrum-scale-linear = Линейная
spectrum-scale-log = Логарифмическая
spectrum-scale-mel = Мел
spectrum-section-bands = Полосы
spectrum-split-at = Делить на
    .description = Где встречаются зоны, с привязкой к ближайшей полосе
spectrum-split-zones = Разделить зоны
    .description = Анализировать ниже и выше частоты разделения окнами разного размера
spectrum-style = Стиль
    .description = Классические полосы, блоки в стиле LED или сплошная линия
spectrum-style-bars = Полосы
spectrum-style-blocks = Блоки
spectrum-style-line = Линия
spectrum-symmetry = Симметрия
    .description = Сложить спектр вокруг центра; прямая ставит низы по краям, обратная сводит их в середину
spectrum-symmetry-forward = Прямая
spectrum-symmetry-reverse = Обратная
spectrum-preset-retro = Ретро
spectrum-preset-smooth = Плавный
spectrum-preset-ambient = Эмбиент
spectrum-preset-analyzer = Анализатор

## Waveform panel
waveform-bar-gap = Зазор между полосами
    .description = Место между полосами, ноль сливает их в сплошную фигуру
waveform-bar-width = Ширина полосы
    .description = Насколько толстой рисуется каждая полоса
waveform-outline = Контур
    .description = Обводить полосы вместо заливки; слитые полосы читаются как одна фигура
waveform-loudness = Полоса громкости
    .description = Рисовать уровень RMS более плоской полосой внутри огибающей пиков
waveform-shade-played = Затенять проигранное
    .description = Подкрашивать фон за уже проигранной частью трека
waveform-split-bars = Разделить цвета полос
    .description = Самому выбрать цвет полос по каждую сторону от указателя вместо источника цвета
waveform-played-bars = Проигранные полосы
    .description = Полосы позади указателя воспроизведения
waveform-unplayed-bars = Непроигранные полосы
    .description = Полосы, которые ещё впереди указателя
waveform-gradient-mode = Источник цвета
    .description = Откуда огибающая и полоса берут цвета: акцент, шкала темы, обложка или своя пара
waveform-scrobble-marker = Метка скробблинга
    .description = Тонкая линия там, где трек засчитывается как отскробленный на Last.fm
waveform-bookmarks = Закладки
    .description = Закладки текущего трека в виде галочек вдоль нижнего края: клик переходит к ним, правый клик открывает правку
waveform-split-channels = Разделить каналы
    .description = По строке на канал, левый над правым; моно-треки остаются одной строкой
waveform-live-mode = Вид в эфире
    .description = Что рисует полоса, пока идёт радиопоток: ничего, звук самого потока или фигуру, которую она рисует сама
waveform-live-trace = Дорожка
waveform-live-motion = Движение
waveform-live-window = Окно эфира
    .description = Сколько секунд радиопотока охватывает бегущая дорожка; шире окно, медленнее прокрутка
waveform-live-expression = Формула движения
    .description = x идёт от 0 до 1 по ширине полосы, t — это секунды по часам панели; sin cos tan abs sqrt exp ln floor min max clamp mix, а также + - * / ^ pi и скобки
waveform-live-expression-error = { $reason }, поэтому полоса рисует фигуру по умолчанию

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = неожиданный символ в позиции { $at }
expr-error-unknown = неизвестное имя в позиции { $at }
expr-error-arity = неверное число аргументов в позиции { $at }
expr-error-unclosed = незакрытая скобка в позиции { $at }
expr-error-ended = выражение обрывается в позиции { $at }
expr-error-trailing = лишний текст в позиции { $at }
expr-error-too-deep = слишком глубокая вложенность в позиции { $at }
expr-error-too-long = слишком длинно в позиции { $at }

waveform-section-live = Эфир
waveform-streaming = ПОТОК
waveform-unavailable = Волновая форма для этого трека недоступна
waveform-preset-progress = Прогресс
waveform-preset-solid = Сплошной
waveform-preset-outline = Контур
waveform-preset-stereo = Стерео
waveform-preset-blocks = Блоки

## VU panel
vu-ballistics = Баллистика
    .description = VU набирает громкость медленно; Пик вскакивает и плавно опадает
vu-ballistics-peak = Пик
vu-ballistics-vu = VU
vu-cap-gravity = Гравитация пиков
    .description = Насколько резко падают метки пиков, когда индикатор опускается
vu-channels = Каналы
    .description = Разделить стереопару или свести в один индикатор
vu-channels-mono = Моно
vu-channels-stereo = Стерео
vu-db-scale = Шкала дБ
    .description = Рисовать подписанную сетку по отметкам дБ за индикаторами
vu-gradient-mode = Градиент
    .description = Красить индикаторы по уровню: шкалой темы, цветами обложки при окраске по треку или своей парой цветов
vu-hold-on-pause = Держать на паузе
    .description = Заморозить индикаторы на паузе, а не давать им упасть в тишину
vu-orientation = Ориентация
    .description = Край, от которого растут индикаторы
vu-peak-caps = Метки пиков
    .description = Держать метку на недавнем пике каждого индикатора
vu-section-meter = Индикатор
vu-segment-gap = Зазор между сегментами
    .description = Шов между ячейками в столбце
vu-segment-height = Высота сегмента
    .description = Насколько высокой рисуется каждая ячейка в столбце
vu-style = Стиль
    .description = Сплошной столбец или сегменты в стиле LED
vu-style-continuous = Сплошной
vu-style-segments = Сегменты
vu-preset-analog = Аналоговый
vu-preset-led-ladder = LED-шкала
vu-preset-peak-hold = Удержание пиков
vu-preset-mono-strip = Моно-полоса

## Spectrogram panel
spectrogram-ceiling = Потолок
    .description = Уровень, который отображается на светлый конец цветовой карты, так что всё громче него упирается туда
spectrogram-colormap = Цветовая карта
    .description = Как громкость переводится в цвет
spectrogram-colormap-cover = Обложка
spectrogram-colormap-grayscale = Оттенки серого
spectrogram-colormap-ice = Лёд
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Тема
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Направление
    .description = Край, с которого входят новые столбцы, что также определяет, идёт ли ось частот вверх по панели или поперёк неё
spectrogram-fft-size = Размер FFT
    .description = Размер окна анализа, компромисс между тем, как быстро столбец реагирует на переходный процесс, и тем, насколько хорошо он разделяет две низкие ноты
spectrogram-floor = Пол
    .description = Уровень, который отображается на тёмный конец цветовой карты, так что всё тише него читается как фон
spectrogram-grid = Сетка
    .description = Частотные линии поверх картинки
spectrogram-high-bound = Верхняя граница
    .description = Верх оси частот, ограниченный ниже частоты Найквиста, чтобы отбросить почти беззвучные верхние октавы
spectrogram-history = История
    .description = Сколько столбцов панель хранит, прежде чем самый старый уйдёт за край
spectrogram-hold-on-pause = Держать на паузе
    .description = Держать неподвижную картинку на паузе, а не давать тишине наползать на неё
spectrogram-labels = Подписи
    .description = Числа частот вдоль линейки, там, где на панели есть для них место
spectrogram-log-scale = Логарифмическая шкала
    .description = Дать каждой октаве одинаковое место, музыкальное чтение, вместо равномерного шага в Гц, как в лабораторном приборе
spectrogram-low-bound = Нижняя граница
    .description = Низ оси частот
spectrogram-section-picture = Изображение
spectrogram-speed = Скорость
    .description = Как быстро прокручивается картинка, в столбцах в секунду
spectrogram-preset-lab = Лаборатория
spectrogram-preset-waterfall = Водопад
spectrogram-preset-ambient = Эмбиент
spectrogram-preset-low-end = Низы

## Oscilloscope panel

oscilloscope-channels = Каналы
    .description = Свести в одну кривую, наложить друг на друга, или сложить в стопку с отдельной рамкой для каждого
oscilloscope-channels-mono = Моно
oscilloscope-channels-overlay = Наложение
oscilloscope-channels-split = Раздельно
oscilloscope-fill = Заливка
    .description = Мягкая заливка между кривой и центральной линией
oscilloscope-gain = Усиление
    .description = Вертикальный масштаб, чтобы поднять тихий трек до читаемой кривой
oscilloscope-gradient-mode = Градиент
    .description = Красить кривую по размаху: шкалой темы, цветами обложки при окраске по треку или своей парой цветов
oscilloscope-grid = Сетка
    .description = Рисовать сетку за кривой
oscilloscope-hold-on-pause = Держать на паузе
    .description = Держать неподвижный кадр на паузе, а не давать кривой лечь ровной линией
oscilloscope-line-width = Толщина линии
    .description = Насколько толстой рисуется кривая
oscilloscope-persistence = Послесвечение
    .description = Как долго предыдущие кадры задерживаются за кривой, тот самый эффект послесвечения люминофора
oscilloscope-section-trace = Кривая
oscilloscope-trigger = Триггер
    .description = Начинать каждый кадр там, где сигнал пересекает уровень триггера, чтобы периодический материал стоял на месте. Высота тона вместо этого привязывается к периоду ноты, а без чёткой ноты переходит на нарастающий
oscilloscope-trigger-falling = Спадающий
oscilloscope-trigger-level = Уровень триггера
    .description = Уровень, на котором ищется пересечение
oscilloscope-trigger-off = Выкл
oscilloscope-trigger-pitch = Высота тона
oscilloscope-trigger-rising = Нарастающий
oscilloscope-window = Окно
    .description = Сколько времени охватывает кривая по ширине панели
oscilloscope-preset-phosphor = Люминофор
oscilloscope-preset-sweep = Развёртка
oscilloscope-preset-zoom = Крупно
oscilloscope-preset-stereo = Стерео

## Shader panel
shader-panel-enable = Включить
shader-panel-inspect = Осмотреть
shader-panel-note-empty-body = Выберите пример или укажите панели файл .wgsl, определяющий fs_user(uv).
shader-panel-note-empty-title = Шейдер не загружен.
shader-panel-note-missing-body = Эта панель ссылается на шейдер, которого в рабочем пространстве нет, так что выполнять нечего.
shader-panel-note-missing-title = { $name } нет среди шейдеров этого рабочего пространства.
shader-panel-note-off-body = Исходник и его привязки на месте, просто не выполняются.
shader-panel-note-off-title = Этот шейдер выключен.
shader-panel-note-pending-body = Он пришёл с макетом или рабочим пространством, а не с этой машины, поэтому остаётся выключенным, пока вы его не просмотрите.
shader-panel-note-pending-title = Этот шейдер ещё не прочитан.
shader-pending-origin-file = Утверждается, что он пришёл из { $path }
shader-pending-origin-inline = Файла за ним нет; исходник пришёл вместе с макетом
shader-pending-more-lines = { $count ->
    [one] ... ещё { $count } строка
    [few] ... ещё { $count } строки
    [many] ... ещё { $count } строк
   *[other] ... ещё { $count } строки
}
shader-eject-name-taken = { $count ->
    [one] У { $name } уже { $count } пронумерованная копия среди шейдеров этого рабочего пространства
    [few] У { $name } уже { $count } пронумерованные копии среди шейдеров этого рабочего пространства
    [many] У { $name } уже { $count } пронумерованных копий среди шейдеров этого рабочего пространства
   *[other] У { $name } уже { $count } пронумерованной копии среди шейдеров этого рабочего пространства
}
shader-eject-not-in-pool = { $name } нет среди шейдеров этого рабочего пространства
shader-eject-failed = запись наружу: { $error }
shader-panel-pick = Выбрать шейдер
shader-panel-run-shader = Выполнять шейдер
    .description = Если выключить, исходник, закладка и привязки останутся на месте, а рисоваться ничего не будет
shader-panel-section-routes = Маршруты

## Редактор шейдеров

shader-edit-here = Изменить
shader-editor-window-title = rox - Редактор шейдеров
shader-editor-target-screen = Шейдер экрана
shader-editor-target-backdrop = Шейдер фона
shader-editor-origin-pool = Шейдер рабочего пространства: применение доходит до каждой поверхности, которая его использует
shader-editor-origin-pool-file = Шейдер рабочего пространства, рабочая копия в { $path }
shader-editor-origin-file = Привязан к { $path }, при применении файл тоже записывается
shader-editor-origin-inline = Собственный код этой поверхности
shader-editor-apply = Применить
shader-editor-revert = Откатить
shader-editor-close = Закрыть
shader-editor-hint-press = Нажмите
shader-editor-hint-apply = чтобы применить
shader-editor-status-unchecked = Пока нечего проверять
shader-editor-status-ok = Компилируется
shader-editor-status-error = Этот шейдер не скомпилировался:
shader-editor-section-uniforms = Uniform-переменные
shader-editor-section-textures = Текстуры
shader-editor-section-slots = Слоты
shader-editor-section-signals = Сигналы
shader-editor-slot-unnamed = Слот { $n }
shader-editor-signals-empty = В пуле пока нет сигналов. Добавьте их в окне «Сигналы», и они появятся здесь с живыми индикаторами.
shader-editor-uniform-time = Секунды работы шейдера, замирают вместе с потоком
shader-editor-uniform-delta = Секунды с его прошлого кадра, 0 на первом
shader-editor-uniform-resolution = Поверхность в пикселях устройства
shader-editor-uniform-mouse = xy курсор в пикселях устройства, z и w кнопки
shader-editor-uniform-meta-0 = x громкость, y позиция в треке, z воспроизведение, w длина трека в секундах
shader-editor-uniform-meta-1 = x яркость страницы, y светлая тема, z присутствие курсора, w форма содержимого
shader-editor-texture-screen = То, что под поверхностью в этом кадре
shader-editor-texture-prev = Прошлый кадр этой поверхности, для шлейфов

## Genre grid panel
genre-grid-clear-picked = Очистить выбранные жанры
genre-grid-desaturate = Обесцвечивать при воспроизведении
    .description = Сводить все плитки, кроме играющего жанра, в оттенки серого; наведение возвращает плитке цвет
genre-grid-dim-while-playing = Затемнять при воспроизведении
    .description = Гасить все плитки, кроме играющего жанра; наведение снова зажигает плитку
genre-grid-follow-description = Прокручивать к играющему жанру при каждой смене трека
genre-grid-merge-many = { $count ->
    [one] Объединить { $count } жанр в «{ $target }»
    [few] Объединить { $count } жанра в «{ $target }»
    [many] Объединить { $count } жанров в «{ $target }»
   *[other] Объединить { $count } жанра в «{ $target }»
}
genre-grid-merge-one = Объединить «{ $source }» с «{ $target }»
genre-grid-pick-filters = Выбор фильтрует медиатеку
    .description = Клик по жанру сужает до него каждую панель, следящую за общим поиском; если выключить, клик останется обычным выбором
genre-grid-play-genres = Воспроизвести жанры: { $count }
genre-grid-resume-description = Возвращаться к играющему жанру, когда вы перестали листать
genre-grid-show-names = Показывать названия
    .description = Печатать жанр под каждой плиткой, а не только при наведении
genre-grid-smooth-description = Плавно доезжать до жанра, а не прыгать
genre-grid-tally = { $albums ->
    [one] { $albums } альбом, треков: { $tracks }
    [few] { $albums } альбома, треков: { $tracks }
    [many] { $albums } альбомов, треков: { $tracks }
   *[other] { $albums } альбома, треков: { $tracks }
}
genre-grid-tile-face = Оформление плитки
    .description = Что показывает плитка: обложки альбомов жанра, обложки в его собственном цвете или плоскую цветную карточку с названием на ней
genre-grid-unmerge = { $count ->
    [one] Разъединить { $count } значение
    [few] Разъединить { $count } значения
    [many] Разъединить { $count } значений
   *[other] Разъединить { $count } значения
}
genre-grid-preset-spotlight = Прожектор
genre-grid-preset-compact = Компактно
genre-grid-preset-browse = Обзор
genre-grid-preset-shelf = Полка
genre-grid-preset-cards = Карточки

## Artist grid panel
artist-grid-clear-picked = Очистить выбранных исполнителей
artist-grid-desaturate = Обесцвечивать при воспроизведении
    .description = Сводить все плитки, кроме играющего исполнителя, в оттенки серого; наведение возвращает плитке цвет
artist-grid-dim-while-playing = Затемнять при воспроизведении
    .description = Гасить все плитки, кроме играющего исполнителя; наведение снова зажигает плитку
artist-grid-follow-description = Прокручивать к играющему исполнителю при каждой смене трека
artist-grid-select-description = Выделять играющего исполнителя и прокручивать к нему при каждой смене трека, чтобы список, следующий за выделением, показывал его. Сразу после того как вы прокрутили сетку, только выделять
artist-grid-group-mode = Одна плитка на
    .description = Указанный исполнитель альбома оставляет гостей записи за тем, кто её выпустил; исполнитель трека разводит каждое участие на свою плитку
artist-grid-pick-filters = Выбор фильтрует медиатеку
    .description = Клик по исполнителю сужает до него каждую панель, следящую за общим поиском; если выключить, клик останется обычным выбором
artist-grid-play-artists = Воспроизвести исполнителей: { $count }
artist-grid-portraits = Портреты исполнителей
    .description = Показывать собственное фото исполнителя, найденное один раз на имя и сохранённое на диск; если выключить, показывается обложка первого альбома
artist-grid-resume-description = Возвращаться к играющему исполнителю, когда вы перестали листать
artist-grid-section-grouping = Группировка
artist-grid-show-names = Показывать имена
    .description = Печатать исполнителя под каждой плиткой, а не только при наведении
artist-grid-smooth-description = Плавно доезжать до исполнителя, а не прыгать
artist-grid-tally = { $albums ->
    [one] { $albums } альбом, треков: { $tracks }
    [few] { $albums } альбома, треков: { $tracks }
    [many] { $albums } альбомов, треков: { $tracks }
   *[other] { $albums } альбома, треков: { $tracks }
}
artist-grid-track-artist = Исполнитель трека
artist-grid-preset-spotlight = Прожектор
artist-grid-preset-compact = Компактно
artist-grid-preset-browse = Обзор
artist-grid-preset-shelf = Полка
artist-grid-preset-portraits = Портреты

## Wall panels
wall-dim-always = Всегда
    .description = Держать плитки притушенными, даже когда ничего не играет; в полную силу видна только плитка под курсором
wall-dim-amount = Сила затемнения
    .description = Насколько гаснут остальные плитки; 100% скрывает их
wall-gap = Зазор
    .description = Место между плитками
wall-name-alignment = Выравнивание имён
    .description = Выровнять подписи под их плитками
wall-rounding = Скругление
    .description = Скруглить углы каждой плитки; 100% даёт круг
wall-section-picking = Выбор
wall-show-counts = Показывать счётчики
    .description = Счёт альбомов и треков под каждым именем
wall-tile-size = Размер плитки
    .description = Длинная сторона плиток; столбцы делят ширину панели поровну

## Metadata panel
metadata-always-edit = Всегда редактировать
    .description = Показывает поля тегов как поля ввода и сохраняет введённое, когда поле теряет фокус
metadata-copy-field = Копировать { $field }
metadata-cover-background = Обложка фоном
    .description = Обложка трека за полями
metadata-cover-opacity = Непрозрачность обложки
    .description = Насколько сильно обложка проступает за полями
metadata-display = Отображение
    .description = Лист с названием во главе или плоская таблица из полей и значений с самого верха
metadata-display-sheet = Лист
metadata-display-table = Таблица
metadata-custom-add = Добавьте тег по имени, например MOOD
metadata-custom-owned = Поле { $name } уже есть у панели. Отметьте его в списке.
metadata-custom-shown = { $name } уже есть в списке.
metadata-edit-save = Сохранить
metadata-edit-too-many = Выбрано слишком много треков, чтобы редактировать их здесь ({ $count }). Используйте редактор тегов.
metadata-edit-tracks = Редактируется треков: { $count }
metadata-several-tracks = Выбрано треков: { $count }
metadata-field-album-artist-sort = Сортировка исполнителя альбома
metadata-field-album-sort = Сортировка альбома
metadata-field-artist-sort = Сортировка исполнителя
metadata-field-bit-depth = Разрядность
metadata-field-bitrate = Битрейт
metadata-field-bookmarks = Закладки
metadata-field-bpm-measured = { $bpm } (измерено rox)
metadata-field-codec = Кодек
metadata-field-comment = Комментарий
metadata-field-copies = Копии
metadata-field-cover = Обложка
metadata-field-source = Источник
metadata-source-local = Локально
metadata-source-radio = Радио
metadata-source-subsonic = Subsonic
metadata-source-unknown = Неизвестно
metadata-field-station = Радиостанция
metadata-field-homepage = Сайт
metadata-field-disc = Диск
metadata-field-file = Файл
metadata-field-first-played = Первое прослушивание
metadata-field-folder = Папка
metadata-field-gain-album = Усиление альбома
metadata-field-gain-track = Усиление трека
metadata-field-last-played = Последнее прослушивание
metadata-field-lastfm-listeners = Слушателей в мире
metadata-field-lastfm-loved = Любимый на Last.fm
metadata-field-lastfm-plays = Прослушиваний в мире
metadata-field-lastfm-tags = Теги Last.fm
metadata-field-lastfm-user-plays = Ваши скробблы
metadata-field-lyrics = Текст
metadata-field-mb-country = Страна выпуска
metadata-field-mb-date = Выпущен
metadata-field-mb-first-release = Первый выпуск
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Лейбл
metadata-field-missing = Не хватает
metadata-field-rank = Место в библиотеке
metadata-field-recent-plays = Прослушиваний (30 дней)
metadata-field-sample-rate = Частота дискретизации
metadata-field-similar = Похожие треки
metadata-field-size = Размер
metadata-field-title-sort = Сортировка названия
metadata-field-track = Трек
metadata-fields = Поля
    .description = Какие поля показывает лист; поле без значения показывает н/д, а имя для сортировки появляется только там, где отличается
metadata-find-online = Найти метаданные в сети...
metadata-no-library = Нет медиатеки
metadata-romanize = Романизировать
metadata-romanize-needs-dictionary = Для имени с кандзи нужен японский словарь. Возьмите его в Настройки > Медиатека.
metadata-romanize-sort-names = Романизировать имена для сортировки
metadata-row-borders-description = Волосяная линия под каждой строкой таблицы
metadata-cover-embedded = Встроенная, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Скрывать пустые поля
    .description = Не показывать включённое поле без значения вместо строки н/д
metadata-loved-no = Нет
metadata-loved-yes = Да
metadata-lyrics-plain = Только текст
metadata-lyrics-synced = С таймингом
metadata-missing-none = Ничего
metadata-rank-value = № { $rank }
metadata-tags-scope-album = (теги альбома)
metadata-tags-scope-artist = (теги исполнителя)
metadata-track-of = { $track } из { $total }
metadata-value-none = н/д
metadata-details = Подробности
metadata-details-none = Сохранённых тегов нет
metadata-details-yes = Да
metadata-details-no = Нет
metadata-source = Источник
    .description = Следовать за играющим или выбранным либо читать медиатеку целиком
metadata-stripes-description = Подкрашивать каждую вторую строку таблицы
metadata-preset-tagging = Теги
metadata-preset-technical = Технические
metadata-preset-listening = Прослушивания
metadata-preset-minimal = Минимум
metadata-preset-overview = Сводка

## History panel
history-column-last-played = Последнее прослушивание
history-live-plays-file = Сыграет вашу копию этой песни
history-live-plays-station = Сыграет радиостанцию: этой песни нет в медиатеке
history-empty-never = Каждый трек уже прослушан
history-empty-recent = Пока нет прослушиваний
history-headings = Разбивать недавний список на серии по альбомам; Развёрнутые добавляют обложку и статистику
history-title = История
history-view-most = Самые слушаемые
history-view-never = Ни разу не слушанные
history-view-recent = Недавно прослушанные
history-view-recent-short = Недавние
history-play-from = Воспроизвести из
history-unknown-row = Нет в медиатеке: двойной щелчок воспроизведёт через плагин
history-finding = Поиск { $title } в { $source }
history-not-found = В { $source } нет совпадений для { $title }
history-find-failed = Не удалось выполнить поиск в { $source }: { $reason }
history-no-plugins = Ни один запущенный плагин не может найти эту песню
history-pick-plugin = Выберите плагин в пункте Воспроизвести из в меню этой строки
history-view-row = Вид
    .description = Какой срез записи прослушиваний показывает панель
history-preset-timeline = Хроника
history-preset-charts = Чарты
history-preset-discover = Открытия

## Folder tree panel
folder-tree-clear-scope = Очистить область папки
folder-tree-collapse-all = Свернуть всё
folder-tree-collapse-branch = Свернуть ветку
folder-tree-cover-art = Обложка
    .description = Показывать обложку вместо значка строки, на папках или на песнях
folder-tree-cover-folders = Папки
folder-tree-cover-songs = Песни
folder-tree-empty = В медиатеке пока нет папок
folder-tree-expand-branch = Развернуть ветку
folder-tree-follow-description = Раскрывать и прокручивать к играющему треку при каждой его смене
folder-tree-nonmatch-folders = Неподходящие папки
    .description = Скрывать папки без совпадений или оставлять их притушенными
folder-tree-nonmatch-songs = Неподходящие песни
    .description = Внутри подходящей папки притушить посторонние песни или скрыть их
folder-tree-play-folder = Воспроизвести папку
folder-tree-play-songs = { $count ->
    [one] Воспроизвести { $count } песню
    [few] Воспроизвести { $count } песни
    [many] Воспроизвести { $count } песен
   *[other] Воспроизвести { $count } песни
}
folder-tree-resume-description = Прокручивать обратно к играющему треку, когда вы перестали листать
folder-tree-scope-to-folder = Сузить фильтр до папки
folder-tree-smooth-description = Плавно доезжать до трека, а не прыгать
folder-tree-stripes-description = Подкрашивать каждую вторую строку, чтобы глубокое дерево читалось
folder-tree-title = Дерево
folder-tree-preset-covers = Обложки
folder-tree-preset-search = Поиск
folder-tree-preset-now-playing = Сейчас играет

## Art panel
art-animated = Воспроизводит анимированную обложку из папки альбома, например cover.gif, cover.webp или cover.mp4. «При наведении» воспроизводит обложку под указателем, «Всегда» также обложку на переднем плане
art-animated-off = Выкл.
art-animated-hover = При наведении
art-animated-always = Всегда
art-always = Держать обложки притушенными, даже когда ничего не играет; в полную силу видна только обложка под курсором
art-covers-section = Обложки
art-desaturate = Сводить все обложки, кроме играющего альбома, в оттенки серого; наведение возвращает обложке цвет
art-dim-while-playing = Гасить все обложки, кроме играющего альбома; наведение снова зажигает обложку
art-disc-style = Стиль диска
    .description = Оформить каждую обложку как компакт-диск или как этикетку винила
art-fill-panel = Заполнять панель
    .description = Считать размер центральной обложки только по высоте панели, а в вертикальном режиме по ширине; боковые обложки при этом уходят за край, а не ужимают её
art-follow-description = Ставить играющий альбом в центр при каждой смене трека
art-glow = Свечение
    .description = Собрать акцентный цвет за центральной обложкой; при окраске по обложке берётся цвет играющего альбома
art-label-position = Положение подписи
    .description = Где стоит подпись альбома: сверху, под обложкой, у нижнего края или скрыта
art-letter-rail = Полоса перехода
    .description = Инициалы, годы или звёзды вдоль края полки, смотря по сортировке; клик переходит к началу метки
art-layout-section = Макет
art-perspective = Перспектива
    .description = Разворачивать боковые обложки на угол ниже; выключено они остаются плоскими и квадратными, единственный режим, где работает скругление обложек
art-recede = Яркость в глубине
    .description = Насколько освещена самая дальняя обложка стопки; обложки между ней и центром делят расстояние поровну
art-spacing = Расстояние между обложками
    .description = Насколько далеко от центральной обложки стоит первая с каждой стороны; после половины она отходит от центральной и оставляет ей место
art-stride = Шаг стопки
    .description = Насколько далеко друг от друга стоят обложки за первой; этим же задаётся, сколько проходит перетаскивание на одну обложку
art-visible = Показывать обложек
    .description = Сколько обложек стоит с каждой стороны от центральной; последняя гаснет на выходе
art-tilt = Угол поворота
    .description = Насколько боковые обложки отворачиваются от вас
art-reflections = Отражения
    .description = Отражать каждую обложку в полу под полкой
art-resume-description = Снова ставить играющий альбом в центр, когда вы перестали листать
art-shadows = Тени
    .description = Мягкая тень под каждой обложкой
art-smooth-description = Плавно доезжать до альбома, а не прыгать
art-title = Карусель альбомов
art-vertical-layout = Вертикальный макет
    .description = Сложить полку в столбец, который прокручивается вверх и вниз, а не в строку
art-preset-gallery = Галерея
art-preset-spotlight = Прожектор
art-preset-browse = Обзор
art-preset-jukebox = Музыкальный автомат

## Playlists panel
playlists-art-description = Плитка обложки в развёрнутых заголовках
playlists-line-height-description = Одна строка заголовка; она рисуется в строках, которые у блока уже есть, поэтому уменьшение строки освобождает место, а не увеличивает блок
playlists-meta-line = Строка сведений
playlists-meta-line-description = Что показывает вторая строка под ней, тем же способом
playlists-name-line = Строка названия
playlists-name-line-description = Что показывает первая строка заголовка, слева направо; распорка или разделитель разводит стороны
playlists-columns = Какие столбцы трека показывать рядом с названием
playlists-delete = Удалить плейлист
playlists-delete-body = Плейлист удаляется, а его треки остаются в медиатеке.
playlists-delete-body-service = Плейлист удаляется и в { $service }.
playlists-folder-delete = Удалить папку
playlists-folder-delete-body = Её плейлисты и папки переместятся в «{ $folder }». Ни один плейлист не удаляется.
playlists-folder-delete-body-top = Её плейлисты и папки переместятся на верхний уровень. Ни один плейлист не удаляется.
playlists-folder-delete-body-empty = Папка пуста.
playlists-refuse-foreign = В «{ $name }» могут быть только треки из { $source }
playlists-refuse-long = В «{ $name }» больше { $count } треков, это больше, чем rox отправляет его сервису
playlists-refuse-not-offered = «{ $name }» нельзя так изменить из rox
playlists-refuse-unread = «{ $name }» ещё не прочитан из его сервиса целиком, поэтому его треки нельзя изменить
playlists-refuse-failed = Правка «{ $name }» не дошла до сервиса, поэтому его треки нельзя изменить, пока rox не перечитает его
playlists-refuse-stale = Плейлист изменился, пока вносилась правка, поэтому ничего не изменено. Попробуйте ещё раз.
playlists-refused-service = Не удалось изменить «{ $name }» в его сервисе: { $reason }
playlists-refused-offline = Не удалось связаться с плагином, чтобы изменить «{ $name }». rox перечитает его из сервиса, когда плагин запустится.
playlists-refused-moved = «{ $name }» больше не совпадал со своим сервисом, поэтому rox перечитал его и не отправил правку. Внесите её снова, если она ещё нужна.
playlists-edit-query = Править запрос...
playlists-empty = Пока нет плейлистов, добавьте треки или воспользуйтесь пунктом «Новый плейлист»
playlists-export-tooltip = Экспортировать плейлист
playlists-headings = Разбивать треки каждого плейлиста на серии по альбомам; Развёрнутые добавляют обложку и статистику
playlists-import-tooltip = Импортировать плейлист
playlists-import = Импортировать плейлист...
playlists-imported-fallback = Импортированный
playlists-new = Новый плейлист...
playlists-new-smart = Новый умный плейлист...
playlists-new-folder = Новая папка...
playlists-move-to-folder = Переместить в папку
playlists-cut = Вырезать
playlists-paste = Вставить
playlists-top-level = Верхний уровень
playlists-refuse-drag-out = Треки из умного плейлиста нельзя вытащить перетаскиванием
playlists-refuse-edit-query = Правьте запрос, чтобы изменить состав умного плейлиста
playlists-refuse-smart-source = Умный плейлист берёт свои треки из запроса
playlists-remove = { $count ->
    [one] Убрать { $count } трек из плейлиста
    [few] Убрать { $count } трека из плейлиста
    [many] Убрать { $count } треков из плейлиста
   *[other] Убрать { $count } трека из плейлиста
}
playlists-rename = Переименовать...
playlists-reverse-tooltip = Обратить порядок
playlists-title = Плейлисты
playlists-preset-albums = Альбомы
playlists-preset-classic = Классика
playlists-preset-covers = Обложки
playlists-preset-minimal = Минимум

## Queue panel
queue-clear = Очистить очередь
queue-empty = Очередь пуста
queue-end-stops = Здесь воспроизведение остановится: «Продолжать играть» выключено.
queue-end-repeats = Очередь начнётся сначала: включён повтор.
queue-end-repeats-track = Текущий трек повторяется, пока вы не выключите повтор.
queue-end-drawing = «Продолжать играть» ищет ещё треки...
queue-end-list = Ближе к концу «Продолжать играть» добавит следующие треки из списка.
queue-end-random = Ближе к концу «Продолжать играть» добавит случайные треки.
queue-end-albums = Ближе к концу «Продолжать играть» добавит ещё альбомы.
queue-end-similar = Ближе к концу «Продолжать играть» добавит треки, похожие на тот, с которого вы начали.
queue-end-unplayed = Ближе к концу «Продолжать играть» добавит ещё треки, сначала ни разу не игравшие.
queue-end-source = Ближе к концу «Продолжать играть» добавит треки из того же источника.
queue-headings = Разбивать очередь на серии по альбомам; Развёрнутые добавляют обложку и статистику
queue-next = Далее
queue-next-from = Далее из «{ $name }»
queue-next-about = Эти треки сыграют после тех, что вы поставили в очередь. Если включить что-то другое, они заменятся.
queue-next-refill = Далее из «Продолжать играть»
queue-next-refill-about = Их добавила настройка «Продолжать играть». Если включить что-то другое, они заменятся.
queue-playing-row = Текущий трек сверху
    .description = Играющий трек стоит над очередью и отмечен значком воспроизведения
queue-play-now = Воспроизвести сейчас
queue-remove = { $count ->
    [one] Убрать { $count } трек из очереди
    [few] Убрать { $count } трека из очереди
    [many] Убрать { $count } треков из очереди
   *[other] Убрать { $count } трека из очереди
}
queue-upcoming-rows = Следующие треки снизу
    .description = То, что сыграет после очереди, стоит под ней приглушённым цветом
queue-title = Очередь
queue-preset-albums = Альбомы
queue-preset-detailed = Подробно
queue-widget-always-modal = Всегда открывать модальным окном
    .description = Каждый раз открывать очередь модальным окном, а не переходить к уже открытой панели очереди
queue-widget-clear-queue = Очистить очередь
queue-widget-more = +ещё { $count }
queue-widget-open-on-click = Открывать очередь по клику
    .description = Клик по виджету переходит к открытой панели очереди или открывает очередь в окне, если такой панели нет
queue-widget-section-click = Клик
queue-widget-title = Виджет очереди
queue-widget-up-next = Далее

## Biography panel
biography-active-between = Годы активности: с { $from } по { $to }
biography-active-since = Годы активности: с { $from }
biography-background = Фон
    .description = Фанарт исполнителя за текстом, притушенный и растворяющийся книзу
biography-background-opacity = Непрозрачность фона
    .description = Насколько сильно фанарт проступает за текстом
biography-bio-fill = Описание заполняет свободное место
    .description = Растягивать текст биографии на доступное место
biography-cycle = Сменять изображения шапки
    .description = Перебирать баннер и фанарт исполнителя в шапке с плавным переходом, а стрелками, появляющимися при наведении, листать вручную
biography-cycle-interval = Интервал смены
    .description = Сколько держится каждое изображение шапки, прежде чем проявится следующее
biography-fill-width = На всю ширину
    .description = Дать высокой шапке занять всю ширину, а не держать её ограниченной по ширине и по центру
biography-flag = Флаг страны
    .description = Показывать страну флагом, а не двухбуквенным кодом
biography-from-lastfm = С Last.fm
biography-from-plugin = С { $plugin }
biography-header-banner = Баннер
    .description = Широкая полоса с логотипом, которую TheAudioDB хранит для исполнителя, в шапке
biography-header-blur = Вписать на размытом фоне
    .description = При выключенных пропорциях вписывать изображение целиком в полосу поверх размытой копии, а не обрезать
biography-header-fanart = Фанарт
    .description = Фанарты 16:9 исполнителя с TheAudioDB, в шапке
biography-header-height = Высота шапки
    .description = Высота полосы шапки в px, а при сохранении пропорций её потолок
biography-header-image = Изображение шапки
    .description = Широкий баннер исполнителя сверху или портрет, когда баннера нет
biography-header-overlay = Заголовок на шапке
    .description = Положить имя, страну и годы поверх нижней части изображения шапки, а не под ним
biography-hide-empty = Сворачивать без биографии
    .description = Без трека, без тега исполнителя или если ничего не найдено, панель не занимает места, и соседние панели смыкаются
biography-keep-aspect = Сохранять пропорции
    .description = Показывать шапку в её собственных пропорциях, а не обрезать под полосу
biography-limit-bio = Ограничить высоту описания
biography-listeners-count = слушателей: { $count }
biography-looking-up = Поиск: { $name }
biography-min-height = Минимальная высота описания
biography-name-source = Имя из
    .description = Какой тег называет исполнителя: исполнитель трека или исполнитель альбома для сборника или записи с множеством гостей
biography-no-artist-tag = Нет тега исполнителя
biography-no-text = Биографии нет
biography-not-found = Для { $name } ничего не найдено
biography-plays-count = прослушиваний: { $count }
biography-profile = Страна и годы
    .description = Код страны и годы активности, с TheAudioDB
biography-refresh = Обновить
biography-seconds = { $count } с
biography-show-less = Свернуть
biography-show-more = Показать больше
biography-similar-artists = Похожие исполнители
    .description = Похожие исполнители по данным прослушиваний, в виде чипов: клик открывает их страницу, а значок поиска у тех, что есть в библиотеке, выбирает их в поиске
biography-similar-heading = Похожие исполнители
biography-stats = Статистика
    .description = Слушатели и прослушивания на Last.fm, под именем
biography-tags = Теги
    .description = Жанровые теги строкой плашек
biography-title = Биография
biography-top-tracks = Популярные треки
    .description = Самые прослушиваемые треки на Last.fm, щелчок запускает те, что есть в библиотеке, а плюс ставит их в очередь
biography-top-tracks-count = Число треков
    .description = Сколько популярных треков показывать
biography-top-tracks-heading = Популярные треки
biography-preset-reader = Чтение
biography-preset-poster = Постер
biography-preset-discover = Открытия
biography-preset-compact = Компактно

## Status panel
status-count-albums = { $count ->
    [one] { $count } альбом
    [few] { $count } альбома
    [many] { $count } альбомов
   *[other] { $count } альбома
}
status-count-artists = { $count ->
    [one] { $count } исполнитель
    [few] { $count } исполнителя
    [many] { $count } исполнителей
   *[other] { $count } исполнителя
}
status-count-genres = { $count ->
    [one] { $count } жанр
    [few] { $count } жанра
    [many] { $count } жанров
   *[other] { $count } жанра
}
status-count-plays = { $count ->
    [one] { $count } прослушивание
    [few] { $count } прослушивания
    [many] { $count } прослушиваний
   *[other] { $count } прослушивания
}
status-count-selected = выбрано: { $count }
status-count-tracks = { $count ->
    [one] { $count } трек
    [few] { $count } трека
    [many] { $count } треков
   *[other] { $count } трека
}
status-readouts = Показания
    .description = Тяните вдоль полосы, чтобы менять порядок; тяните между строками либо жмите x и плюс на плашке, чтобы скрывать и показывать
status-scope-selection = Выбор
status-title = Статус

## Output panel
output-detail-badge = Значок
output-detail-compact = Компактно
output-detail-expanded = Развёрнуто
output-detail-label = Детализация
    .description = Значок сводит всё к одной плашке, остальное показывает при наведении; компактный даёт заголовку отдельную строку, для полосы вдоль края; развёрнутый добавляет причины рядом, а в узкой панели под ним
output-device-name = Имя устройства
    .description = Называть работающее устройство в заголовке; если выключить, в строке останутся режим, частота и формат
output-file-rate = Частота файла
    .description = Подтверждать собственную частоту играющего файла, когда её ничто не преобразует. Про преобразование сказано в любом случае, ведь предупреждение именно о нём
output-mode-exclusive = Монопольный
output-mode-shared = Общий
output-no-output = Нет вывода
output-nothing-playing = Ничего не играет
output-pick-another-device = Выберите другое устройство или выключите монопольный режим
output-headline-numbers = { $rate } Гц, { $channels } кан., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } на { $device }, { output-headline-numbers }
output-fell-back-to-shared = Монопольный откатился к общему: { $why }
output-replaygain-levelling = ReplayGain выравнивает этот файл на { $db } дБ
output-replaygain-short = ReplayGain { $db } дБ
output-rate-resampled = Играющий файл на { $rate } Гц, преобразован для устройства
output-rate-resampled-short = Файл { $rate } Гц преобразован
output-rate-native = Играющий файл на { $rate } Гц, поэтому ничего не преобразуется
output-rate-native-short = Файл { $rate } Гц, без преобразования
output-start-track-hint = Запустите трек, чтобы увидеть формат, на который согласилось устройство
output-title = Вывод

## Track columns
columns-album-artist-sort = Сортировка исполнителя альбома
columns-album-sort = Сортировка альбома
columns-artist-sort = Сортировка исполнителя
columns-bits = Биты
columns-bpm = BPM
columns-codec = Кодек
columns-cover = Обложка
columns-date = Дата
columns-fav = Изб.
columns-gain = Усиление
columns-kbps = Кбит/с
columns-khz = кГц
columns-name = Название
columns-number = Номер
columns-scanned = Просканировано
columns-similar = Похожесть
columns-source = Источник
columns-title-sort = Сортировка названия

## Filter panel
filter-add-column = Добавить столбец
filter-add-column-tooltip = Добавить столбец
filter-add-button = Кнопка добавления столбца
    .description = Показывать кнопку добавления справа от столбцов; столбцы можно добавить и из меню панели
filter-all = Все
filter-clear-filters = Очистить фильтры
filter-clear-selection = Снять выбор
filter-empty = Выберите поле, чтобы начать фильтровать
filter-over-cap = Ещё { $count }, уточните поиском
filter-remove-column = Удалить столбец

## Query panel
search-chips-below = Снизу
search-chips-inline = В строке
search-filter-chips = Плашки фильтров
    .description = Где поле показывает активные фильтры
search-placeholder = Запрос к медиатеке
search-placeholder-opens = Нажмите для поиска

## Playback panel
playback-buttons = Кнопки
    .description = Тяните вдоль полосы, чтобы менять порядок; тяните между строками либо жмите x и плюс на плашке, чтобы скрывать и показывать
playback-continue-down-list = Продолжать играть дальше по списку
playback-continue-off = Продолжение выключено
playback-continue-weighted = Продолжать играть, сначала ни разу не слушанное
playback-crossfade-inside-albums = Внутри альбомов
playback-crossfade-off = Кроссфейд выключен
playback-crossfade-tip = Кроссфейд { $length }
playback-speed-normal = Обычная скорость
playback-speed-tip = Скорость { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Сохранять высоту тона
playback-pitch = Высота тона { $pitch }
playback-speed-pitch-tip = Скорость { $speed }, высота тона { $pitch }
playback-highlight-circle = Круг
playback-highlight-square = Квадрат
playback-hold-draw = { $tip }. Удерживайте, чтобы выбрать подсветку
playback-hold-length = { $tip }. Удерживайте, чтобы выбрать длительность
playback-hold-speed = { $tip }. Удерживайте, чтобы выбрать скорость
playback-ab-clear = Сбросить A-B
playback-ab-set-a = Отметить A
playback-ab-set-b = Отметить B
playback-ab-tip-a = A на { $a }. Нажмите ещё раз, чтобы отметить B
playback-ab-tip-looping = Повтор с { $a } до { $b }
playback-ab-tip-off = Отметьте начало отрезка для повтора
playback-hold-order = { $tip }. Удерживайте, чтобы выбрать порядок
playback-loop-off = Повтор выключен
playback-loop-queue = Повторять очередь
playback-loop-track = Повторять этот трек
playback-pause = Пауза
playback-play-highlight = Подсветка воспроизведения
    .description = Акцентная заливка кнопки воспроизведения: круг, мягкий квадрат или ничего
playback-random-draws = Кнопка случайного трека
    .description = Что включает кнопка
playback-random-tip-random = Воспроизвести случайный трек
playback-random-tip-similar = Воспроизвести трек, похожий на этот
playback-seek-back-tip = Назад на 10 секунд
playback-seek-forward-tip = Вперёд на 10 секунд
playback-shuffle-off = Перемешивание выключено
playback-shuffle-random = Перемешивание включено, порядок: случайный
playback-shuffle-similar = Перемешивание включено, порядок: похожие
playback-shuffle-albums = Перемешивание включено, порядок: по альбомам
playback-stop-after-armed = Стоп после этого трека, взведено
playback-stop-after-tip = Стоп после этого трека
playback-stop-tip = Остановить и выгрузить трек
playback-volume-tip-muted = Включить звук, { $percent }%. Правый клик даёт ползунок
playback-volume-tip-unmuted = Выключить звук, { $percent }%. Правый клик даёт ползунок
playback-preset-minimal = Минимум
playback-preset-practice = Практика
playback-preset-discovery = Открытия

## Track info panel
track-info-color-output-chip = Цветная плашка вывода
    .description = Разрешить плашке окрашиваться в предупреждающие цвета, когда вывод откатывается или пересчитывает частоту. Если выключить, она всегда останется в одном приглушённом тоне, а подсказка при наведении всё равно объяснит состояние
track-info-cycle-every = Менять каждые
    .description = Сколько каждая строка держится до затухания
track-info-cycle-rows = Чередовать строки
    .description = Показывать строки расстановки по одной в единственной строке, растворяя их друг в друге; одна строка читается сама по себе
track-info-delay = Задержка
    .description = Сколько строка стоит на каждом краю, прежде чем двинуться дальше
track-info-marquee = Бегущая строка
    .description = Что делает строка, которая не влезает в панель: ползёт и возвращается или идёт по кругу без конца
track-info-next = Далее: { $line }
track-info-opening = Открываем { $title }
track-info-open-source = Открыть { $source }
track-info-open-library-settings = Открыть настройки библиотеки
track-info-output-fallback = Устройство отказало в монопольном выводе, поэтому воспроизведение идёт через общий микшер. Устройство сообщило: { $reason }
track-info-output-exclusive = Монопольный { $rate } кГц { $format }
track-info-queue-finished = (очередь закончилась)
expr-problem-stray = неожиданный символ
expr-problem-unknown = неизвестное имя
expr-problem-arity = неверное число аргументов
expr-problem-unclosed = незакрытая скобка
expr-problem-ended = выражение обрывается
expr-problem-trailing = лишний текст
expr-problem-too-deep = слишком глубокая вложенность
expr-problem-too-long = слишком длинно
track-info-output-resample-exclusive = Этот файл на { $source } кГц, а карта взяла { $device } кГц, так что каждый сэмпл преобразуется по пути наружу. Устройство отказалось работать на собственной частоте файла.
track-info-output-resample-mixer = Этот файл на { $source } кГц, а микшер работает на { $device } кГц, так что каждый сэмпл преобразуется по пути наружу. Монопольный режим отдал бы карте собственную частоту файла.
track-info-output-resample-exclusive-stream = Этот поток на { $source } кГц, а карта взяла { $device } кГц, так что каждый сэмпл преобразуется по пути наружу. Устройство отказалось работать на собственной частоте потока.
track-info-output-resample-mixer-stream = Этот поток на { $source } кГц, а микшер работает на { $device } кГц, так что каждый сэмпл преобразуется по пути наружу. Монопольный режим отдал бы карте собственную частоту потока.
track-info-overflow-loop = По кругу
track-info-overflow-scroll = Прокрутка
track-info-queued-count = в очереди: { $count }
track-info-artist-scrobbles = Скробблы исполнителя: { $count }
track-info-track-scrobbles = Скробблы трека: { $count }
track-info-scrobble-style-text = Текст
track-info-scrobble-style-badge = Значок
track-info-scrobble-style-labelled = Значок с подписью
track-info-badge-artist = Исполнитель
track-info-badge-track = Трек
track-info-row-size = Размер строки { $number }
track-info-speed = Скорость
    .description = Как быстро ползёт строка
track-info-text-size = Размер текста
track-info-preset-ticker = Тикер
track-info-preset-stacked = В два ряда
track-info-preset-technical = Технический
track-info-preset-rotating = Чередование

## Playback failures

player-stream-refused = Трек пропущен: { $reason }
player-stream-refused-by = Трек пропущен ({ $source }): { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } не запущен
player-failed-skipped = Пропущен: { $track }
player-failed-run = Не открылось треков подряд: { $count }
player-failed-run-last = Остановлено на { $track }. { $reason }
player-failed-folder = Нет доступа к { $folder }
player-failed-folder-stopped = Остановлено на { $track }, пока папка не вернётся.
player-failed-retry = Повторить
player-why-missing = Файл отсутствует.
player-why-unreachable = Его папка недоступна.
player-why-denied = У rox нет прав на чтение файла.
player-why-unsupported = rox не умеет читать этот формат.
player-why-damaged = Файл повреждён.
player-why-other = { $error }

## Seek panel
seek-ending = Остаток
    .description = Отсчитывать оставшееся время или показывать полную длину
seek-ending-remaining = Осталось
seek-ending-total = Всего
seek-playhead = Указатель
    .description = Растянуть на всю высоту полосы, прижать к линии или скрыть
seek-playhead-full = На всю высоту
seek-playhead-line = По линии
seek-playhead-max-height = Макс. высота указателя
    .description = Ограничить полный указатель, по центру относительно линии; 0 заполняет панель
seek-playhead-off = Скрыт
seek-playhead-width = Ширина указателя
    .description = Ширина движущейся метки позиции
seek-precise = Точное время
    .description = Показывать миллисекунды на часах, чтобы вручную расставлять тайминги текста
seek-rounding = Скругление
    .description = Радиус углов линии, вплоть до пилюли при половине толщины
seek-scrobble-marker = Метка скробблинга
    .description = Тонкая линия там, где трек засчитывается как отскробленный на Last.fm
seek-bookmarks = Закладки
    .description = Закладки текущего трека в виде галочек под линией: клик переходит к ним, правый клик открывает правку
seek-dash-length = Длина штриха
    .description = Длина одного штриха в начале буфера, с таким же промежутком после него
seek-lead-in = Начало буфера
    .description = Как рисуется ещё не заполненная часть буфера станции, отрезок слева от плёнки
seek-lead-in-dashed = Пунктир
seek-lead-in-faint = Бледная
seek-lead-in-hidden = Скрыта
seek-lead-in-sweep = Бегущий градиент
    .description = Градиент пробегает по ещё не заполненной части, как у полосы загрузки
seek-section-live = Эфир
seek-thickness = Толщина
    .description = Высота линии трека
seek-preset-hairline = Тонкая линия
seek-preset-stacked = В два ряда
seek-preset-pill = Капсула

## Volume panel
volume-hover-slider = Ползунок при наведении
    .description = Вынести ползунок из строки и открывать его вертикально под динамиком, пока указатель над динамиком или процентами. Если снова показать ползунок в строке, это выключится
volume-pieces = Части
    .description = Тяните вдоль полосы, чтобы менять порядок; тяните между строками либо жмите x и плюс на плашке, чтобы скрывать и показывать. Если проценты скрыты, их показывает подсказка динамика или ползунок при наведении. Показ ползунка выключает «Ползунок при наведении»
volume-readout = Показания
    .description = Показывать уровень в процентах или в децибелах усиления, которое он даёт
volume-readout-decibels = Децибелы
volume-readout-percent = Проценты
volume-stretch = Растягивать
    .description = Дать ползунку заполнить панель вместо ограничения по ширине
volume-tip-mute = Выключить звук
volume-tip-mute-level = Выключить звук, { $level }
volume-tip-unmute = Включить звук
volume-tip-unmute-level = Включить звук, { $level }
volume-preset-fader = Фейдер
volume-preset-icon-only = Только значок
volume-preset-hover = Всплывающий ползунок

## Shared panel content
content-filter = Фильтр
content-no-track = Нет трека
content-total-genres = Жанры
content-total-time = Общее время

## Shared panel chrome
panel-columns-description = Какие столбцы трека показывать
panel-headings = Заголовки
panel-jump-to-playing = Перейти к играющему
panel-menu-display = Отображение
panel-title-artists = Исполнители
panel-title-genres = Жанры
panel-title-oscilloscope = Осциллограф
panel-title-playback = Воспроизведение
panel-title-seek = Перемотка
panel-title-shader = Шейдер
panel-title-spectrogram = Спектрограмма
panel-title-spectrum = Спектр
panel-title-theme-toggle = Переключатель темы
panel-title-track-info = Информация о треке
panel-title-volume = Громкость
panel-title-vu = VU-метр
panel-title-waveform = Волновая форма

## Everything else
choice-both = Оба
choice-dim = Затемнить
choice-hide = Скрыть
composite-add-panel = Добавить панель
composite-host-settings = Настройки: { $host }
composite-move-left = Сдвинуть влево
composite-move-right = Сдвинуть вправо
composite-remove = Удалить
composite-replace = Заменить
composite-replace-title = Заменить «{ $panel }»?
composite-replace-body = { $count ->
    [one] { $count } панель внутри будет убрана вместе с ней.
    [few] { $count } панели внутри будут убраны вместе с ней.
    [many] { $count } панелей внутри будут убраны вместе с ней.
   *[other] { $count } панели внутри будут убраны вместе с ней.
}
composite-remove-from = Убрать из «{ $host }»
composite-slot-main = Основная панель: { $panel }
composite-nesting-limit = Расстановки вкладываются не глубже { $limit } уровней
composite-kept = { $panel } вложена глубже { $limit } расстановок, поэтому не показывается. Она сохранена как была.
group-panel-add-slot = Добавить слот
group-panel-move-down = Сдвинуть вниз
group-panel-move-up = Сдвинуть вверх
group-panel-remove-slot = Удалить слот
group-panel-split = Разделение
    .description = Как группа делит место между своими панелями
group-panel-side-by-side = Рядом
group-panel-stacked = Друг над другом
group-panel-show-titles = Показывать заголовки
    .description = Показывает название каждой переименованной панели заголовком над ней
group-panel-title-action = Что делает щелчок по этому заголовку
group-panel-titles-note = Здесь показаны только панели с собственным названием. Чтобы добавить панель, откройте её настройки и заполните поле «Название» в разделе «Внешний вид».
group-panel-split-side-by-side = Разделить бок о бок
group-panel-split-stacked = Разделить друг над другом
group-panel-swap-panels = Поменять панели местами
group-panel-title = Группа
navigation-active-mark = Отметка активного
    .description = Как выделяется показанный вид: заполненная плашка, полоса у края или только жирный текст
navigation-add = Добавить вид
navigation-add-command = Добавить команду
navigation-add-divider = Добавить разделитель
navigation-add-end-slot = Добавить конечный слот
navigation-add-heading = Добавить заголовок
navigation-add-pins = Добавить «Закреплённое»
navigation-add-playlists = Добавить «Плейлисты»
navigation-back = Назад
navigation-block-pins = Закреплённое
navigation-block-playlists = Плейлисты
navigation-case = Регистр
    .description = Показывать названия пунктов как написано или заглавными буквами
navigation-case-as-written = Как написано
navigation-case-upper = Заглавные
navigation-col-icon = Значок
navigation-col-name = Название
navigation-col-shows = Показ
navigation-col-shows-tip = Число рядом с видом или список под заголовком
navigation-col-strip = На полосе
navigation-command = Команда
navigation-count-albums = Альбомы
navigation-count-artists = Исполнители
navigation-count-genres = Жанры
navigation-count-none = Нет
navigation-count-playlists = Плейлисты
navigation-count-tracks = Треки
navigation-counts = Счётчики
    .description = Показывать рядом с каждым видом на колонке число, которое он указывает
navigation-divider = Разделитель
navigation-edge = Край полосы
    .description = Край, у которого стоит полоса видов. Сбоку она рисуется колонкой, сверху или снизу рядом вкладок, а Нет оставляет переключение командам
navigation-edge-none = Нет
navigation-end-size = Размер конечного слота
    .description = Сколько места конечный слот занимает вдоль полосы; 0 подгоняет его под панель
navigation-entry-count = Счётчик
navigation-entry-hide = Скрыть с полосы
navigation-entry-icon = Сменить значок
navigation-entry-move-down = Переместить вниз
navigation-entry-move-up = Переместить вверх
navigation-entry-remove = Убрать
navigation-entry-rename = Переименовать
navigation-fold = Свернуть до значков
navigation-fold-below = Сворачивать уже
    .description = Уже этой ширины колонка рисуется значками, не меняя Свёрнуто; 0 никогда не сворачивает
navigation-fold-button = Кнопка сворачивания
    .description = Показывать вверху колонки кнопку, сворачивающую её до значков
navigation-folded = Свёрнуто
    .description = Рисовать колонку только значками, с названием в подсказке
navigation-forward = Вперёд
navigation-heading = Заголовок
navigation-heading-plus = + рядом создаёт плейлист
navigation-icon-own = Значок { $plugin }
navigation-kind-command = Команда: { $command }
navigation-mark-bar = Полоса
navigation-mark-pill = Плашка
navigation-mark-text = Жирный
navigation-more = Другие виды
navigation-pin = Закрепить в навигации
navigation-pin-album = Альбом
navigation-pin-artist = Исполнитель
navigation-pin-missing = Нет в библиотеке
navigation-pin-missing-playlist = Пропавший плейлист
navigation-pin-playlist = Плейлист
navigation-pins-empty = Щёлкните правой кнопкой по альбому, исполнителю или плейлисту, чтобы закрепить.
navigation-rail-width = Ширина колонки
    .description = Ширина колонки, когда она не свёрнута
navigation-section-views = Виды
navigation-show-on-strip = Показать на полосе
navigation-show-view = Показать вид
navigation-slot-end = Конечный слот: { $panel }
navigation-step-buttons = Назад и вперёд
    .description = Показывать кнопки, которые идут назад и вперёд по показанным видам
navigation-title = Навигация
navigation-unfold = Показать названия
navigation-unpin = Открепить
navigation-views-intro = Каждая строка соответствует записи полосы, в её порядке. Щёлкните полосу правой кнопкой, чтобы добавить, переместить или убрать записи.
overlay-dim = Затемнение
    .description = Насколько сильно тускнеет основная панель под раскрытым наложением
overlay-title = Наложение
overlay-toggle = Переключить наложение
overlay-slot-overlay = Панель наложения: { $panel }
shader-confirm-hint-after = переключает шейдер откуда угодно.
shader-confirm-hint-before = Шейдер может сделать окна неудобными. Откатите или закройте это окно, чтобы вернуть всё как было.
shader-confirm-keep = Оставить
shader-confirm-question = Оставить этот экранный шейдер?
shader-confirm-revert = Откатить
shader-confirm-window-title = rox - Шейдер наложения
slide-add = Добавить слайд
slide-next = Следующий слайд
slide-previous = Предыдущий слайд
slide-title = Слайд
theme-toggle-to-dark = Переключить на тёмную тему
theme-toggle-to-light = Переключить на светлую тему
transport-favourite-add = Добавить в избранное
transport-favourite-half-here = В избранном здесь, но не в сервисе плагина. Нажмите, чтобы добавить туда
transport-favourite-half-there = В избранном в сервисе плагина, но не здесь. Нажмите, чтобы добавить сюда
transport-favourite-nothing = Нечего добавить в избранное
transport-favourite-remove = Убрать из избранного
transport-live = ЭФИР
transport-live-opening = Подключение к станции
transport-opening-track = Открываем трек
transport-waiting-disk = Ждём диск
transport-live-reconnecting = Поток оборвался, идёт переподключение
transport-live-dropped = Поток пропал
transport-live-jump = Перейти к эфиру
transport-pieces = Части
    .description = Тяните вдоль строки, чтобы менять порядок, и между строками, чтобы переносить; x и плюс на плашке скрывают и показывают

## Stragglers picked up in the final sweep
duplicates-scanning = Сканирование
duplicates-section = Дубликаты
about-copyright = Copyright © 2026
signal-name-placeholder = Название сигнала
signal-add = Добавить сигнал
panel-approve = Подтвердить
panel-turn-off = Выключить
shader-from-file = Из файла...
arrange-add-row = Добавить строку
smart-playlist-name-placeholder = Название плейлиста
smart-playlist-name-to-save = Назовите плейлист, чтобы сохранить его
panel-new-playlist = Новый плейлист...
panel-edit-tags = Править теги...
panel-edit-cover = Править обложку...
panel-rename-files = Переименовать файлы...
panel-convert = Преобразовать...
panel-catalog-drag-anchor = Область перетаскивания
panel-catalog-spacer = Распорка

## Duration and worker phrasing
pace-under-a-minute = меньше минуты
pace-minutes = { $count ->
    [one] около { $count } минуты
    [few] около { $count } минут
    [many] около { $count } минут
   *[other] около { $count } минут
}
pace-hours = { $count ->
    [one] около { $count } часа
    [few] около { $count } часов
    [many] около { $count } часов
   *[other] около { $count } часов
}
pace-half-hours = около { $value } часа
pace-days = { $count ->
    [one] около { $count } дня
    [few] около { $count } дней
    [many] около { $count } дней
   *[other] около { $count } дней
}
pace-workers = { $count ->
    [one] { $count } поток
    [few] { $count } потока
    [many] { $count } потоков
   *[other] { $count } потока
}
tasks-rest-takes = , остальное займёт { $estimate }
tasks-measuring-takes = , их измерение займёт { $estimate }
tasks-working-out-takes = , их расчёт займёт { $estimate }
tasks-time-left = , осталось { $left }
tasks-failed-suffix = (ошибок: { $count })
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = (без чёткого ритма: { $count })
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names
panel-title-art-view = Просмотр обложек
panel-title-artist-grid = Сетка исполнителей
panel-title-genre-grid = Сетка жанров
panel-title-biography = Биография
panel-title-cover-art = Обложка
panel-title-drag-anchor = Область перетаскивания
panel-title-drawer = Выдвижная панель
panel-title-eq-widget = Виджет эквалайзера
panel-title-filter = Фильтр
panel-title-folder-tree = Дерево папок
panel-title-group = Группа
panel-title-history = История
panel-title-lyrics = Текст песни
panel-title-menu = Меню
panel-title-metadata = Метаданные
panel-title-output = Вывод
panel-title-overlay = Наложение
panel-title-playlists = Плейлисты
panel-title-popover = Всплывающая панель
panel-title-queue = Очередь
panel-title-queue-widget = Виджет очереди
panel-title-canvas = Холст
panel-title-search = Запрос
panel-title-slide = Слайд
panel-title-spacer = Распорка
panel-title-stats-widget = Виджет статистики
panel-title-vu-meter = VU-метр
panel-title-window-controls = Кнопки окна

## Relative time and the output headline
ago-just-now = только что
ago-minutes = { $count } мин назад
ago-hours = { $count } ч назад
ago-days = { $count } д назад
ago-weeks = { $count } нед назад
ago-years = { $count } г назад

## Long spans spelled out, for the library totals. The short clocks stop
## meaning much past a day, so these carry the noun with them.
span-seconds = { $count ->
    [one] { $count } секунда
    [few] { $count } секунды
    [many] { $count } секунд
   *[other] { $count } секунды
}
span-minutes = { $count ->
    [one] { $count } минута
    [few] { $count } минуты
    [many] { $count } минут
   *[other] { $count } минуты
}
span-hours = { $count ->
    [one] { $count } час
    [few] { $count } часа
    [many] { $count } часов
   *[other] { $count } часа
}
span-days = { $count ->
    [one] { $count } день
    [few] { $count } дня
    [many] { $count } дней
   *[other] { $count } дня
}
span-weeks = { $count ->
    [one] { $count } неделя
    [few] { $count } недели
    [many] { $count } недель
   *[other] { $count } недели
}
span-months = { $count ->
    [one] { $count } месяц
    [few] { $count } месяца
    [many] { $count } месяцев
   *[other] { $count } месяца
}
span-years = { $count ->
    [one] { $count } год
    [few] { $count } года
    [many] { $count } лет
   *[other] { $count } года
}

## How a span joins its second unit: "3 weeks, 2 days".
span-pair = { $first }, { $second }

## A percentage. The space before the sign is a locale question, not a
## notation one, so each locale spells the whole thing out.
unit-percent = { $value }%
unit-hz = Гц
unit-khz = кГц

settings-audio-output-headline = { $mode }{ $note } на { $device }, { $rate } Гц, каналов: { $channels }, { $format }
settings-audio-output-experimental =  (экспериментально)

## ML model catalog
settings-mlmodels-description = { $summary }. { $dim } значений на трек. { $licence }
settings-mlmodels-on-disk = , { $size } на диске
settings-mlmodels-to-download = , { $size } к загрузке
model-summary-dsp-timbre-1 = Встроено, скачивать нечего. Сводка по энергии логарифмических полос, спектральной форме и частоте атак каждого трека. Грубо на фоне обученной сети, но ей ничего не нужно и она работает везде
model-summary-panns-cnn10 = Свёрточная сеть, обученная на AudioSet распознавать, что за звук перед ней. Её описание трека из 512 значений намного богаче встроенного наброска, ценой загрузки в 24 МБ и более медленного прохода анализа
dictionary-summary-lindera-ipadic = Японский словарь, на котором держатся чтения кандзи. Без него кана и хангыль всё равно романизируются, а китайский всё равно читается пиньинем, но название в кандзи пропускается

## Shipped workspaces
workspace-shipped-default = (По умолчанию)
workspace-shipped-default-blurb = Как rox выглядит из коробки: полупрозрачные поверхности над рабочим столом, без рамки окна, окраска по обложке выключена. Точка отсчёта, от которой отходит каждый другой внешний вид здесь.
workspace-shipped-catrox-blurb = Скин foobar2000, с которого всё началось, собранный заново: круглая отрисовка обложки как компакт-диска, поля метаданных слева и сгруппированные по альбомам треки с точками оценки.
workspace-shipped-critters-blurb = Всё приложение как однобитная печать: упорядоченный дизеринг по каждой поверхности, тона, которые схлопываются с сабом, и стена шума, которая извивается вместе с песней. По мотивам Critters for Sale.
workspace-shipped-diffuse-blurb = Только играющий альбом: обложка и карточка воспроизведения одной группой на всё окно, прозрачные поверхности над подложкой, без швов. Медиатека, очередь и текст песни ждут в ящике у правого края и выезжают поверх музыки, когда на ручку наводят курсор. Монохром, поэтому цвет идёт от обложек.
workspace-shipped-evergreen-blurb = Слева панель видов, внизу играющий трек, справа колонка для обложки, текста песни или очереди. Глубокий зелёный, и каждая обложка окрашивает поверхности и акцент в свой цвет.
workspace-shipped-foobar-blurb = Тот самый макет, с которым спорит весь этот проект. Непрозрачные панели, столбцы фильтров по исполнителю и альбому, плотная таблица треков и строка меню ровно там, где она всегда была.
workspace-shipped-llama-winamp-blurb = Winamp таким, каким он был: плеер с фасками, под ним полоса эквалайзера и плейлист, в пиксельном скине, нарисованном вручную. PL убирает плейлист, в широком окне он встаёт сбоку, а мини-макет свёрнут в одну строку.
workspace-shipped-metro-blurb = Плоские панели и просторные строки в Segoe UI, с включённой окраской по обложке, так что вся палитра следует за играющей обложкой.
workspace-shipped-phosphor-blurb = Всё моноширинным. Consolas, зелёное на чёрном, без обложки в поиске: терминал, который по случайности играет музыку.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Пресеты
milkdrop-built-in = rox - встроенные
milkdrop-tuning = Настройка
milkdrop-roots = Папки с пресетами
milkdrop-roots-col-folder = Папка
milkdrop-add-root = Добавить папку
milkdrop-remove-root-tip = Папка исчезнет только из этого списка, а её файлы останутся на диске.
milkdrop-roots-note = Все панели Milkdrop и подложка читают пресеты из этих папок.
milkdrop-root-builtin = Собственная папка rox
milkdrop-root-missing = Папка не найдена
milkdrop-open-root = Открыть
milkdrop-manage-folders = Управление папками...
milkdrop-filter-presets = Фильтр пресетов
milkdrop-preset-count = { $count } из { $total } пресетов
milkdrop-locked = Закрепить пресет
    .description = Остаться на этом: без смены по времени и без переключения на бите
milkdrop-duration = Длительность пресета
    .description = Сколько пресет держится, пока не придёт следующий
milkdrop-beat-sensitivity = Чувствительность к биту
    .description = Насколько охотно projectM считает что-то битом. Тихому миксу нужно больше, чем громкому
milkdrop-hard-cuts = Резкие переходы
    .description = Достаточно громкий бит переключает на следующий пресет сразу
milkdrop-fps = Предельная частота кадров
    .description = К чему стремится поток отрисовки. 30 вдвое снижает цену обратного чтения каждого кадра
milkdrop-scale = Масштаб отрисовки
    .description = Рисовать меньше размера панели и растягивать. Стоит резкости и экономит ту же долю обратного чтения
milkdrop-tint = Цвет альбома
    .description = Поворачивает оттенки картинки к обложке звучащего трека. Ноль оставляет цвета пресета как есть
milkdrop-fade-duration = Длительность затухания
milkdrop-idle = В простое
    .description = Что делает визуализация, пока воспроизведение на паузе или остановлено. Держать оставляет на экране неподвижный кадр, даже до первого воспроизведения. Затухать уводит его к фону панели и возвращает при воспроизведении
milkdrop-idle-hold = Держать
milkdrop-idle-fade = Затухать
milkdrop-run-focused = Продолжать при фокусе
    .description = Визуализация продолжает двигаться, пока панель в фокусе, идёт воспроизведение или нет. Выключено: удержанный кадр остаётся неподвижным, даже если панель в фокусе
milkdrop-show-name = Показывать имя пресета
    .description = Показывать имя пресета в углу несколько секунд при смене
milkdrop-next = Следующий пресет
milkdrop-previous = Предыдущий пресет
milkdrop-random = Случайный пресет
milkdrop-open-folder = Открыть папку с пресетами
milkdrop-rescan = Пересканировать
milkdrop-rotation = Ротация
    .description = Какие пресеты перебирают «Далее», «Назад» и смена по таймеру
milkdrop-rotation-all = Все пресеты
milkdrop-empty = Пресеты не найдены.
    .description = Положи пак в папку ниже и нажми «Пересканировать». Вот три, которые стоит взять, все у projectM-visualizer на GitHub.
milkdrop-packs-hint = Складывай наборы пресетов сюда. Три стоящих: presets-cream-of-the-crop, presets-milkdrop-original и presets-milkdrop-texture-pack, все на GitHub у projectM-visualizer.
milkdrop-get-more = Больше пресетов
milkdrop-get-more-unpack = Распакуй набор в папку с пресетами
milkdrop-get-more-where = Наборы на GitHub
milkdrop-packs-title = Пресеты для собственной папки rox
milkdrop-no-gl = Milkdrop не смог запуститься.
milkdrop-still-starting = Milkdrop всё ещё запускается.
milkdrop-still-starting-detail = Ожидание контекста OpenGL от графического драйвера.
milkdrop-no-frames = Milkdrop работает, но ни одного кадра не пришло.
milkdrop-no-frames-detail = Рендеринг на { $renderer }, { $version }. Подробности в консоли.
milkdrop-favorite = Пресет в избранное
milkdrop-favorite-short = В избранное
milkdrop-favorited = В избранном
milkdrop-favorites-only = Только избранное
milkdrop-rotation-favorites = Избранное ({ $count })
milkdrop-no-favorites = Пока ничего не отмечено, так что перемешивается вся библиотека. Отметьте пресет в списке, в меню панели или в строке «Сейчас показывается».
milkdrop-reveal = Показать пресет в папке
milkdrop-reveal-short = Показать
milkdrop-current = Сейчас показывается
milkdrop-no-preset = Пока ничего не загружено
milkdrop-color = Цвета
    .description = Пресет оставляет цвета файла. Палитра перекрашивает их в акцент и подсветку темы, а при теме по треку и в цвета обложки. Обложка перекрашивает их в цвета играющей обложки, независимо от темы по треку. Обе не трогают цвет альбома
milkdrop-color-preset = Пресет
milkdrop-color-palette = Палитра
milkdrop-color-cover = Обложка
milkdrop-ground = Фон
    .description = Тема кладёт картинку на фон темы, а на светлой теме печатает, как краской. Тёмный оставляет тёмный фон пресета при любой теме
milkdrop-ground-theme = Тема
milkdrop-ground-dark = Тёмный
milkdrop-name-always = Держать имя на экране
    .description = Держать имя на экране всё время, а не несколько секунд
milkdrop-flip-horizontal = Отразить по горизонтали
    .description = Зеркалит визуал слева направо
milkdrop-flip-vertical = Отразить по вертикали
    .description = Зеркалит визуал сверху вниз
milkdrop-choose = Выбрать пресет
milkdrop-picker-title = Выбрать пресет
milkdrop-picker-backdrop = Фон
milkdrop-picker-host = Выбор для { $host }
milkdrop-view-tree = Дерево
milkdrop-view-grid = Сетка
milkdrop-nested = По папкам
milkdrop-locate-current = К активному
milkdrop-load-preset = Загрузить пресет
milkdrop-unfavorite = Убрать из избранного
milkdrop-reveal-folder = Показать папку
milkdrop-show-controls = Показывать управление
    .description = Назад, Вперёд, Случайный и звезда избранного поверх визуализации, пока указатель на панели
milkdrop-show-frame-rate = Показывать частоту кадров
    .description = Кадры в секунду в углу панели, рядом с целевой частотой и той, что выдаёт поток отрисовки
milkdrop-frame-rate-detail = отрисовано { $made } из { $target } кадр/с
milkdrop-preset-ambient = Эмбиент
milkdrop-preset-party = Вечеринка
milkdrop-preset-browse = Обзор
milkdrop-preset-low-power = Экономия
milkdrop-skipped = { $count ->
    [one] rox не может показать { $count } файл из твоих папок с пресетами: { $kinds }
    [few] rox не может показать { $count } файла из твоих папок с пресетами: { $kinds }
    [many] rox не может показать { $count } файлов из твоих папок с пресетами: { $kinds }
   *[other] rox не может показать { $count } файла из твоих папок с пресетами: { $kinds }
}
milkdrop-skipped-archive = Распакуй архив в папку, и пресеты из него появятся в списке.
milkdrop-empty-picker = rox показывает пресеты Milkdrop, это файлы .milk. Положи их в папку с пресетами, россыпью или в отдельных папках, или добавь папку, где они у тебя уже лежат. Они появятся в списке, когда ты вернёшься в это окно.
milkdrop-scanning = Поиск пресетов
milkdrop-preset-failed = { $name } не загрузился
milkdrop-preset-missing = Файла больше нет в его папке.
milkdrop-empty-panel = Пресетов пока нет. Нажми, чтобы добавить.
milkdrop-note-warp = Его warp-шейдер не скомпилировался, поэтому пресет идёт без него.
milkdrop-note-composite = Его композитный шейдер не скомпилировался, поэтому пресет идёт на простом.
milkdrop-note-texture = { $count ->
    [one] Ему нужна текстура { $names }, а в твоей папке с текстурами её нет.
    [few] Ему нужны текстуры { $names }, а в твоей папке с текстурами их нет.
    [many] Ему нужны текстуры { $names }, а в твоей папке с текстурами их нет.
   *[other] Ему нужны текстуры { $names }, а в твоей папке с текстурами их нет.
}
milkdrop-note-texture-where = rox ищет файл .jpg, .png, .bmp, .tga или .dds с таким именем в { $folder } и в любой папке textures внутри твоих папок с пресетами.
milkdrop-open-textures = Открыть папку с текстурами

## Source tree

panel-catalog-source-tree = Дерево источника
panel-title-source-tree = Дерево источника
source-tree-source = Источник
    .description = Источник плагина, узлы которого показывает дерево. Выбранный узел открывает свою страницу на панели «Внешние источники» того же источника.
source-tree-node-failed = Не удалось открыть
source-tree-reload = Перезагрузить
source-tree-title = Дерево { $source }
source-tree-cut = Дерево ограничено { $count } узлами, остальное не показано

## Source browser

panel-catalog-source-browser = Внешние источники
panel-title-source-browser = Внешние источники
source-browser-title = Внешние источники
source-browser-search = Поиск
source-browser-home = Главная
source-browser-show-home = Показывать главную
    .description = Показывает главную страницу источника под его коллекциями и другими разделами, без лишнего щелчка. Если выключено, она остаётся отдельным пунктом списка.
source-browser-show-notice = Показывать заметку источника
    .description = Строка, которую плагин ставит над своими страницами, чтобы что-то о них сказать. Если выключено, она скрыта. Заметка с просьбой о настройке или единственная на пустой странице показывается всё равно.
source-browser-hide-notice = Скрыть
source-browser-results = Результаты по запросу { $query }
source-browser-empty = Здесь ничего нет
source-browser-pick = Выберите источник
source-browser-no-sources = Ни один источник-плагин не запущен.
source-browser-failed = { $source } не ответил
source-browser-plugins-off = Плагины выключены
source-browser-switched-off = { $source } выключен
source-browser-changed = { $source } изменился на диске. Включите его снова, чтобы одобрить изменение
source-browser-missing = { $source } больше нет в папке плагинов
source-browser-cant-load = { $source } не загружается. Причина указана на странице «Плагины»
source-browser-stopped = { $source } остановлен после повторяющихся сбоев. Выключите и снова включите его
source-browser-open-plugins = Открыть «Плагины»
source-browser-open-link = Открыть ссылку
source-browser-jump-to-playing = Перейти к играющему
source-browser-go-to = Перейти
source-browser-go-to-album = Альбом
source-browser-go-to-artist = Исполнитель
source-browser-similar-failed = Не удалось включить похожее на { $title }
source-browser-now-playing = Сейчас играет
source-browser-up-next = Далее
source-browser-sorted-first = Отсортированы первые { $count } строк
source-browser-node-empty = В нём нет треков
source-browser-pick-failed = Не удалось подготовить эти треки к воспроизведению
source-browser-add-to-library = Добавить в медиатеку
source-browser-remove-from-library = Убрать из медиатеки
panel-stop-keeping = Перестать хранить { $title }
panel-stop-keeping-failed = Не удалось перестать хранить { $title }
source-browser-save-failed = Не удалось добавить эти треки в медиатеку
source-browser-unsave-failed = Не удалось убрать эти треки из медиатеки
source-browser-sync-failed = Не удалось синхронизировать { $title }
source-browser-sync = Хранить в библиотеке. Треки добавятся в библиотеку и будут следовать за изменениями
source-browser-synced = Хранится в библиотеке. Нажмите, чтобы перестать хранить
source-browser-library = Медиатека
source-browser-library-kept = Сохранённые коллекции
source-browser-library-added = Добавлены по одной
source-browser-library-empty = В медиатеке пока нет ничего из { $source }. Сохраните коллекцию или добавьте треки, чтобы увидеть их здесь
source-browser-track-save = Добавить в медиатеку
source-browser-track-saved = В медиатеке. Нажмите, чтобы убрать
source-browser-track-kept = В медиатеке как часть сохранённой коллекции
source-browser-members = { $count ->
    [one] { $count } трек
    [few] { $count } трека
    [many] { $count } треков
   *[other] { $count } трека
}
source-browser-play = Воспроизвести
source-browser-play-count = Воспроизвести треки: { $count }
lastfm-import-blocked-running = Импорт уже идёт
lastfm-import-blocked-no-key = В этой сборке нет ключа API для запросов
lastfm-no-key = Last.fm требует ключ API, а в этой сборке его нет. Добавьте свой в настройках, в разделе «Интеграции».
lastfm-import-blocked-no-account = Сначала подключите аккаунт Last.fm

## Canvas

canvas-panel-title = Холст
canvas-tree-grid = Сетка: { $name }
canvas-image-missing = Нет изображения: { $asset }
canvas-inspector-title = Холст
canvas-inspector-toggle = Показать или скрыть инспектор
canvas-inspector-items = Элементы
canvas-menu-section-items = Элементы холста
canvas-menu-image = Изображение
canvas-menu-text = Текст
canvas-menu-shader = Шейдер
canvas-menu-target = Цель рендера
canvas-menu-empty-grid = Пустая сетка
canvas-menu-group = Группа
canvas-menu-objects = Объекты
canvas-menu-add = Добавить
canvas-menu-show-inspector = Показать инспектор
canvas-menu-select-all = Выбрать всё
canvas-menu-items-selected = { $count ->
    [one] { $count } элемент
    [few] { $count } элемента
    [many] { $count } элементов
   *[other] { $count } элемента
}
canvas-menu-panel = Панель { $panel }
canvas-menu-change-panel = Сменить панель
canvas-menu-choose-panel = Выбрать панель
canvas-menu-add-tab = Добавить вкладку
canvas-menu-change-image = Сменить изображение
canvas-menu-edit-text = Изменить текст
canvas-menu-renderer = Рендерер
canvas-menu-rename = Переименовать
canvas-menu-hide = Скрыть
canvas-menu-show = Показать
canvas-menu-lock = Заблокировать
canvas-menu-unlock = Разблокировать
canvas-menu-arrange = Расположить
canvas-menu-export-object = Экспорт объекта...
canvas-menu-canvas-panel = Панель холста
canvas-menu-edit-canvas = Редактировать холст
canvas-new-grid = Сетка
canvas-new-group = Группа
canvas-new-shader = Шейдер
canvas-new-text = Текст
canvas-inspector-add = Добавить на холст
canvas-inspector-panel = Панель холста
canvas-grid-panels = Панели
canvas-grid-panels-menu = Меню панели
canvas-grid-empty = Панели пока нет
canvas-add-file = Добавить файл...
canvas-add-image-failed = Не удалось добавить изображение
canvas-add-image-not-image = Этот файл не является изображением, которое rox может показать.
canvas-stage = Площадка
canvas-stage-size = Размер
canvas-stage-fit = Вписывание
canvas-fit-anchor = По якорям
canvas-fit-contain = Вписать
canvas-fit-cover = Заполнить
canvas-camera = Камера
canvas-camera-fov = Угол обзора
canvas-camera-parallax = Параллакс
canvas-signals = Сигналы
canvas-idle = Когда музыка стоит
    .description = На паузе, остановлена или очередь доиграна. Покой возвращает каждый элемент к его собственным настройкам. Удержание оставляет каждый там, где его оставила музыка.
canvas-idle-rest = Покой
canvas-idle-hold = Удержание
canvas-item-anchor = Якорь
    .description = Точка элемента, которая остаётся на месте, когда площадка меняет размер. Перетащите её метку или ручку с Ctrl, чтобы сдвинуть якорь. Сам элемент останется на месте.
canvas-item-width = Ширина
canvas-item-height = Высота
canvas-length-units = Единицы
canvas-length-percent = Проценты
canvas-item-rotation-x = Поворот X
canvas-item-rotation-y = Поворот Y
canvas-item-rotation-z = Поворот Z
canvas-item-scale = Масштаб
canvas-item-pivot = Опорная точка
    .description = Точка, вокруг которой элемент поворачивается и масштабируется. Перетащите её кольцо, чтобы сдвинуть её. Сам элемент останется на месте. С Shift она прилипает к углу, краю или центру.
canvas-item-pivot-x = Опорная точка X
canvas-item-pivot-y = Опорная точка Y
canvas-item-pivot-centre = По центру
canvas-item-opacity = Непрозрачность
canvas-item-flat-note = Живые панели нельзя поворачивать или масштабировать: rox рисует их как обычный интерфейс. Их размер меняется в разделе «Размер».
canvas-bring-forward = Вперёд на один слой
canvas-send-back = Назад на один слой
canvas-order = Порядок
canvas-bring-to-front = На передний план
canvas-send-to-back = На задний план
canvas-align-to-stage = Выровнять по площадке
canvas-align-to-group = Выровнять по группе
canvas-align-left = По левому краю
canvas-align-center-x = По центру по горизонтали
canvas-align-right = По правому краю
canvas-align-top = По верхнему краю
canvas-align-center-y = По центру по вертикали
canvas-align-bottom = По нижнему краю
canvas-align-fill = Заполнить
canvas-align-fit = Вписать
canvas-align-turned = Повёрнутый элемент выравнивается по своей рамке до поворота.
canvas-group = Сгруппировать
canvas-ungroup = Разгруппировать
canvas-delete = Удалить
canvas-image-asset = Изображение
canvas-image-fit = Вписывание
canvas-image-fit-contain = Вписать
canvas-image-fit-cover = Заполнить
canvas-image-fit-stretch = Растянуть
canvas-image-pixelated = Пиксельный вид
    .description = Сохраняет чёткие границы пикселей, когда изображение рисуется в другом размере, для пиксель-арта. Если выключено, оно сглаживается.
canvas-image-slice = Девять частей
    .description = Отступы в пикселях самого изображения. Углы сохраняют размер, края растягиваются вдоль своей стороны, а середина в обе стороны. Разрезанное изображение заполняет свою рамку.
canvas-image-slice-left = Слева
canvas-image-slice-top = Сверху
canvas-image-slice-right = Справа
canvas-image-slice-bottom = Снизу
canvas-length-limits = Пределы
    .description = В единицах, наименьший и наибольший размер этой стороны. Пусто значит без предела.
canvas-length-min = Минимум
canvas-length-max = Максимум
canvas-length-no-limit = Нет
canvas-key-undo = Отменить
    .description = Отменить последнее изменение холста, очереди или плейлистов в фокусе
canvas-key-redo = Повторить
    .description = Вернуть только что отменённое изменение
canvas-key-delete = Удалить элемент холста
    .description = Убрать выбранный элемент вместе со всем содержимым
canvas-key-group = Сгруппировать элемент холста
    .description = Поместить выбранный элемент в новую группу
canvas-key-ungroup = Разгруппировать элементы холста
    .description = Вынуть элементы из группы и убрать группу
canvas-key-nudge-left = Сдвинуть элемент влево
    .description = Сдвинуть выбранный элемент на одну единицу влево
canvas-key-nudge-right = Сдвинуть элемент вправо
    .description = Сдвинуть выбранный элемент на одну единицу вправо
canvas-key-nudge-up = Сдвинуть элемент вверх
    .description = Сдвинуть выбранный элемент на одну единицу вверх
canvas-key-nudge-down = Сдвинуть элемент вниз
    .description = Сдвинуть выбранный элемент на одну единицу вниз
canvas-key-nudge-left-far = Сдвинуть элемент далеко влево
    .description = Сдвинуть выбранный элемент на десять единиц влево
canvas-key-nudge-right-far = Сдвинуть элемент далеко вправо
    .description = Сдвинуть выбранный элемент на десять единиц вправо
canvas-key-nudge-up-far = Сдвинуть элемент далеко вверх
    .description = Сдвинуть выбранный элемент на десять единиц вверх
canvas-key-nudge-down-far = Сдвинуть элемент далеко вниз
    .description = Сдвинуть выбранный элемент на десять единиц вниз
canvas-key-step-out = Выйти из выделения
    .description = Выбрать группу, в которой лежит элемент, затем снять выделение. Во время перетаскивания отменить его и вернуть элемент на место
canvas-shader-off = Шейдер выключен
canvas-shader-empty = Шейдер не выбран
canvas-shader-flat-note = Этот шейдер читает экран, изображение или свой прошлый кадр либо работает в несколько проходов, поэтому остаётся плоским.
canvas-item-position-x = Положение X
canvas-item-position-y = Положение Y
canvas-item-position-z = Положение Z
canvas-item-sway = Размах
    .units = Насколько далеко его сдвигает полный сигнал, в единицах.
    .degrees = Насколько его поворачивает полный сигнал, в градусах.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Где он стоит в тишине, как доля размаха элемента по этой оси, от собственного значения ползунка
canvas-route-sway-loud = Куда он доходит при полном сигнале; 100% означает весь размах, ниже Тишины он уходит в другую сторону
canvas-route-stacked = Здесь учитывается каждый маршрут. Смещения складываются, доли настройки перемножаются.
canvas-place-aspect = Держать форму
    .description = Держит рамку в этом отношении ширины к высоте, с размером по ширине и высоте выше и положением по якорю
canvas-place-sizing = Размер формы
    .description = «Вписать» держит всю рамку внутри ширины и высоты выше. «Заполнить» покрывает их целиком, а то, что выходит за группу или площадку вокруг, обрезается.
canvas-place-sizing-fit = Вписать
canvas-place-sizing-fill = Заполнить
canvas-place-aspect-picture = По картинке
canvas-place-link = Связать ширину и высоту
    .description = При вводе одной стороны другая меняется так, чтобы форма рамки сохранилась, и перетаскивание ручки тоже её сохраняет. Shift меняет это на одно перетаскивание. Alt меняет размер от центра.
canvas-section-arrange = Расположение
canvas-section-position = Положение
canvas-section-size = Размер
canvas-section-rotation = Поворот
canvas-section-look = Вид
canvas-section-visibility = Видимость
canvas-section-pointer = Указатель
canvas-section-state = Состояние
canvas-length-both = Оба
canvas-stack = Складывать элементы
    .description = Выстраивает элементы группы один за другим, каждый в своём размере. X и Y затем сдвигают их оттуда.
canvas-stack-axis = Направление
canvas-stack-axis-y = Вниз
canvas-stack-axis-x = Поперёк
canvas-stack-gap = Отступ
canvas-stack-justify = Размещение
    .description = Где ряд элементов стоит вдоль направления
canvas-stack-align = Выравнивание
    .description = Где каждый элемент стоит поперёк направления
canvas-stack-start = Начало
canvas-stack-center = Центр
canvas-stack-end = Конец
canvas-stack-overflow = Элементы выходят за группу на { $units } ед. Ничто не сжимается, чтобы поместиться.
canvas-stack-offset-note = В стопке X и Y сдвигают этот элемент от места, куда его ставит стопка. Якорь его не размещает.
canvas-stack-align-off = { $tool } выключено: стопка группы размещает этот элемент вдоль этой оси
canvas-stack-padding = Внутренний отступ
    .description = Сколько единиц элементы держат от краёв группы: слева, сверху, справа, снизу
canvas-stack-between = Распределить
canvas-stack-reverse = С конца
    .description = Выстраивает элементы с дальнего конца, первый стоит там
canvas-stack-grow = Рост
    .description = Доля этого элемента в месте, которое остаётся у стопки вдоль её направления; при 0 доли нет. Он растёт от своего размера, а его пределы и форма по-прежнему действуют.
canvas-stack-margin = Поля
    .description = Единицы до и после этого элемента вдоль стопки, сверх отступа
canvas-stack-align-self = Выравнивание
    .description = Где этот элемент стоит поперёк стопки
canvas-stack-align-self-stack = Как у стопки
canvas-stack-grow-held = Эту сторону задаёт рост: стопка отдаёт элементу его долю оставшегося места
canvas-stack-hug = По элементам
    .description = Стороны, которые берут размер от элементов. Вдоль направления это ряд элементов с отступами и полями, поперёк это самый широкий элемент. К каждой прибавляется внутренний отступ.
canvas-stack-hug-none = Нет
canvas-stack-hug-along = Вдоль
canvas-stack-hug-across = Поперёк
canvas-stack-hug-held = По элементам: размер группы с этой стороны следует за тем, что в ней
canvas-stack-hug-fraction = Группа с этой стороны подстраивается под элементы, поэтому доля от неё здесь считается нулём
canvas-item-on-click = По щелчку
    .description = Срабатывает при щелчке по элементу вне режима дизайна.
canvas-item-on-click-none = Ничего
canvas-text = Текст
canvas-text-font = Шрифт
canvas-text-size = Размер
canvas-text-color = Цвет
canvas-objects-empty = Объекты не установлены
canvas-export-object = Экспорт объекта
canvas-object-export-title = Экспортировать «{ $name }» как объект
canvas-object-export-hint = Карточка сохраняется в файле, так что её увидит каждый, с кем вы поделитесь объектом
canvas-object-name = Название
canvas-object-name-placeholder = Как он называется
canvas-object-description-placeholder = Что это
canvas-object-exported = { $name } экспортирован
canvas-object-export-failed = Не удалось экспортировать { $name }
canvas-object-place-body = Он появится в центре холста. Отмена уберёт его обратно.
canvas-object-remove-body = Это удалит установленный объект, а холсты, куда он помещён, останутся как есть.
canvas-object-heavy = В распакованном виде занимает { $size } МБ, больше большинства объектов
canvas-object-shaders-body = Подтверждение разрешает им работать на этом компьютере. Без подтверждения каждый шейдер остаётся выключенным и просит подтверждения там, где стоит.
canvas-object-place = Поместить
canvas-object-approve-place = Подтвердить и поместить
canvas-object-place-failed = Не удалось поместить { $name }
canvas-object-add-failed = Не удалось добавить { $file }
canvas-object-needs-canvas = { $name } добавлен. Объекты помещаются на холст, а в этом макете его пока нет.
canvas-weight-empty = На этом холсте пока ничего нет. Добавьте элемент кнопкой + выше.
canvas-weight-items = Рисует элементов: { $count }
canvas-weight-tally = { $items }; { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = сеток панелей: { $count }
canvas-weight-grids-moving = сеток панелей: { $count }, из них движутся: { $moving }
canvas-weight-shaders = элементов-шейдеров: { $count }
canvas-weight-surfaces = шейдеров панелей: { $count }
canvas-weight-depth = уровней вложенности: { $count }
canvas-weight-many-grids = Элементы-сетки: { $count }, больше, чем рисуется плавно
canvas-weight-many-shaders = Шейдеры панелей и окна: { $count }, больше, чем рисуется плавно
canvas-case-show = Показывать
canvas-case-same-image = То же изображение
canvas-case-same-color = Тот же цвет
canvas-case-preview = Показать этот случай на холсте
canvas-target-renderer = Рендерер
canvas-target-renderer-none = Не выбран
canvas-target-not-installed = { $id }, не установлен
canvas-target-renderer-off = { $label }, выключен
canvas-target-renderer-broken = { $label }, не может работать
canvas-target-resolution = Разрешение
canvas-target-pixels-wide = Ширина в пикселях
canvas-target-pixels-high = Высота в пикселях
canvas-target-size = Размер
    .description = По элементу он рисует в размере элемента на экране, умноженном на масштаб рендера, и рендерер, который умеет менять размер, подстраивается без перезапуска. Фиксированный рисует в пикселях ниже
canvas-target-size-follow = По элементу
canvas-target-scale = Масштаб рендера
    .description = Его пиксели как доля размера на экране. Выше значит чётче и дороже
canvas-target-fit = Вписывание
    .description = Когда форма картинки не совпадает с рамкой: «Вписать» показывает её целиком с полями, «Заполнить» закрывает рамку и обрезает, «Растянуть» закрывает её и искажает
canvas-target-settings = Настройки рендерера
    .description = То, что этот рендерер даёт настроить, его собственными словами
canvas-target-rests = Пауза вместе с музыкой
    .description = Пока музыка на паузе или остановлена, последний кадр остаётся на месте и ничего не работает, пока она снова не заиграет
canvas-target-panel-frame-rate = Показывать частоту кадров
    .description = Кадры в секунду в углу панели, рядом с частотой, с которой шлёт рендерер, и кадрами, которые rox отбросил как разорванные или отклонённые
canvas-target-frame-rate-detail = прислано { $sent } кадр/с, разорвано { $torn }, отклонено { $refused }
canvas-target-prompt = Пояснять, когда пусто
    .description = Вне режима дизайна, когда картинки нет, он пишет в своей рамке, почему, и предлагает решение, например выбрать рендерер. Выключено оставляет его пустым
canvas-target-status = Состояние
canvas-target-starting = Запускается
canvas-target-retrying = Не запустился, будет новая попытка: { $error }
canvas-target-running = Работает
canvas-target-paused = На паузе, пока скрыт или вне площадки
canvas-target-resting = На паузе, пока музыка на паузе или остановлена
canvas-target-stopped = Остановлен
canvas-target-refused-missing = Остановлен: рендерер с таким id не установлен
canvas-target-refused-broken = Остановлен: рендерер не загружается. Причина указана на странице «Рендереры»
canvas-target-refused-not-renderer = Остановлен: пакет с таким id не рендерер
canvas-target-refused-not-approved = Остановлен: он новый или изменился на диске, и его нужно снова включить
canvas-target-refused-never = Остановлен: его ещё ни разу не включали
canvas-target-refused-tier = Остановлен: эта система теперь запускает его в другой песочнице, чем при включении, и его нужно снова включить
canvas-target-refused-off = Остановлен: он выключен
canvas-target-refused-stopped = Остановлен: закрылся пять раз за десять минут
canvas-target-refused-size = Остановлен: рендерер рисует от { $min_width } на { $min_height } до { $max_width } на { $max_height } пикселей
canvas-target-refused-start = Остановлен: не смог запуститься. { $error }
canvas-target-share-choice = { $name } (из { $system })
canvas-target-share-absent = { $name }, сейчас не отправляется
canvas-target-share-asks = «{ $name }» приходит из другой программы через { $system }. Если показать его, rox откроет изображение этой программы у себя
canvas-target-share-agree = Показать
canvas-target-share-waiting = Ждём «{ $name }»: сейчас его не отправляет ни одна программа
canvas-target-share-own = «{ $name }» отправляет сам rox, поэтому здесь он не показывается
canvas-target-share-other-card = Остановлено: «{ $name }» рисуется на другой видеокарте, а rox открывает его только на той, где рисует сам
canvas-target-share-too-large = Остановлено: «{ $name }» размером { $width } на { $height } пикселей, больше предела в { $max } по стороне
canvas-target-share-device-lost = Остановлено: графическое устройство, читающее «{ $name }», перестало отвечать
canvas-target-share-failed = Остановлено: не удаётся прочитать «{ $name }». { $error }
canvas-target-start-again = Запустить снова
canvas-target-switch-on = Включить...
canvas-target-open-settings = Открыть настройки рендереров
canvas-target-signals = Сигналы
canvas-target-signals-missing = Ещё нет в пуле: { $signals }
canvas-target-signals-add = Добавить сигналы
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Добавить сигналы, за которыми следует { $name }?
canvas-target-signals-body = В пуле их ещё нет. После добавления их можно изменить или удалить в окне сигналов.
canvas-target-signals-not-now = Не сейчас
canvas-target-signals-confirm = Добавить
canvas-target-panel-empty = Рендерер не выбран
canvas-target-panel-pick = Выбрать рендерер
canvas-target-panel-none = Рендереры не установлены
canvas-target-panel-renderer = Рендерер
    .description = Программа, которая рисует в этой панели
canvas-target-panel-sizing = Размер
    .description = Фиксированное разрешение или размер панели, умноженный на масштаб рендера. Рендерер, который умеет менять размер, следует за панелью без перезапуска
canvas-target-panel-fixed = Фиксированный
canvas-target-panel-match = По панели
canvas-target-panel-size = Ширина и высота в пикселях
canvas-weight-targets = Цели рендера { $count }, { $megapixels } Мп
canvas-weight-heavy-targets = Цели рендера: { $megapixels } Мп, больше, чем рисуется плавно
canvas-weight-heavy-targets-following = Цели рендера: { $megapixels } Мп, больше, чем рисуется плавно. По элементу, не считаются, пока не рисуют: { $count }

## Add-ons

addons-window-title = Дополнения
menu-addons = Дополнения
keymap-open-addons = Дополнения
    .description = Рабочие пространства, рендереры и плагины для установки
keymap-browse-workspaces = Обзор рабочих пространств
    .description = Посмотреть все рабочие пространства с превью и применить, экспортировать или удалить одно
addons-placeholder = Поиск по названию, автору, описанию или тегу
addons-tab-all = Все
addons-tab-workspaces = Рабочие пространства
addons-tab-plugins = Плагины
addons-tab-updates = Обновления
addons-kind-workspace = Рабочее пространство
addons-kind-plugin = Плагин
addons-kind-object = Объект
addons-loading = Загрузка дополнений
addons-unreachable = Не удалось связаться с сервером дополнений
addons-saved-copy = Не удалось связаться с сервером дополнений. Это последний сохранённый список.
addons-local-only = Не удалось связаться с сервером дополнений. В списке только то, что есть на этом компьютере.
addons-retry = Повторить
addons-empty = Здесь пока ничего нет
addons-none = В дополнениях ничего не найдено по запросу «{ $text }»
addons-more = Показаны первые { $shown }. Уточните поиск.
addons-pick = Выберите пакет, чтобы увидеть его здесь
addons-by = автор { $author }
addons-installed = Установлено
addons-install = Установить
addons-update = Обновить
addons-update-available = Доступно обновление
addons-cancel = Отмена
addons-downloading = { $done } из { $total }
addons-busy = { $name } ещё устанавливается
addons-install-failed = Не удалось установить: { $reason }
addons-installed-quiet = Установлено. Откройте окно rox, чтобы использовать.
addons-record-loading = Загрузка подробностей
addons-record-failed = Не удалось загрузить подробности: { $reason }
addons-version = Версия
addons-published = Опубликовано
addons-license = Лицензия
addons-size = Размер
addons-size-from = { $size } с { $host }
addons-downloads = Загрузки
addons-stars = Звёзды
addons-platforms = Платформы
addons-runs-on = Работает на { $platforms }
addons-tags = Теги
addons-needs = Требует
addons-homepage = Сайт
addons-notes = В этой версии
addons-link-unknown = В дополнениях нет пакета { $id }
addons-link-too-new = Для { $name } нужна более новая версия rox
addons-why-no-connection = нет соединения с сервером
addons-why-timed-out = сервер слишком долго не отвечал
addons-why-refused = сервер отклонил запрос ({ $status })
addons-why-redirected = сервер прислал перенаправление, а rox здесь перенаправлениям не следует
addons-why-too-large = ответ сервера дополнений больше, чем принимает rox
addons-why-wrong-size = размер загрузки не совпадает с указанным в дополнениях
addons-why-wrong-checksum = загрузка не совпадает с контрольной суммой из дополнений
addons-why-cancelled = установка отменена
addons-why-unreadable = ответ сервера дополнений не читается ({ $detail })
addons-why-no-index = дополнения ещё не загружены
addons-why-no-package = в дополнениях нет пакета { $id }
addons-why-too-new = нужен rox v{ $version } или новее
addons-why-busy = ещё идёт другая установка
addons-why-not-package = загрузка не является пакетом, который rox может прочитать ({ $detail })
addons-why-interrupted = установка остановилась, не завершившись
addons-updates-chip = { $count ->
    [one] { $count } обновление дополнений
    [few] { $count } обновления дополнений
    [many] { $count } обновлений дополнений
   *[other] { $count } обновления дополнений
}
addons-updates-chip-tip = Новые версии того, что установлено из дополнений

canvas-look-hover = При наведении
canvas-look-pressed = При нажатии
canvas-look-preview = Показать этот вид на холсте
canvas-weight-animates = Маршруты по времени: { $count }. Холст перерисовывается, пока виден, даже без музыки.
route-time = Время
route-time-note = Идёт по собственным часам холста, а не по музыке, и заставляет холст рисовать, пока он виден
route-time-period = Период
    .description = Секунды на полный цикл
route-time-shape = Форма
route-time-shape-sine = Синус
route-time-shape-triangle = Треугольник
route-time-shape-saw = Пила
route-time-phase = Фаза
    .description = Где в цикле он начинается, чтобы элементы с одним периодом не двигались вместе
route-time-low = Низ
    .description = Куда его ставит нижняя точка волны
route-time-high = Верх
    .description = Куда его ставит верхняя точка волны
route-curve = Кривая
    .description = Как значение изгибается между двумя концами
route-curve-linear = Линейная
route-curve-ease-in = Плавный вход
route-curve-ease-out = Плавный выход
route-curve-ease-in-out = Плавные вход и выход
route-curve-power = Степень
unit-seconds = { $value } с

## Canvas multi-selection

canvas-key-select-all = Выбрать все элементы холста
    .description = Выбрать все элементы рядом с выбранным или все элементы на площадке
canvas-set-count = { $count ->
    [one] Выбран { $count } элемент
    [few] Выбрано { $count } элемента
   *[many] Выбрано { $count } элементов
}
canvas-set-mixed = Разные
canvas-set-visible = Видимость
canvas-align-to-selection = Выровнять по выделению
canvas-align-tip-stage = { $tool }, по площадке
canvas-align-tip-group = { $tool }, по группе
canvas-align-tip-selection = { $tool }, по границам выделения
canvas-distribute-x = Распределить по горизонтали, с равными промежутками
canvas-distribute-y = Распределить по вертикали, с равными промежутками

## Reduce Motion

settings-appearance-high-contrast = Высокий контраст
    .description = «Элементы» обводит кнопки, переключатели и ползунки. «Цвета» сильнее отделяет текст, рамки и акцент темы от фона
settings-appearance-high-contrast-off = Выкл
settings-appearance-high-contrast-controls = Элементы
settings-appearance-high-contrast-colors = Цвета
settings-appearance-high-contrast-both = Всё
settings-appearance-reduce-motion = Уменьшить движение
    .description = Остановить декоративное движение: элементы холста, которые плывут по маршруту по времени, замирают там, где начинают, а вид при наведении меняется без плавного перехода. «Как в системе» берёт настройку уменьшения движения из рабочего стола
    .keywords = анимация движение доступность неподвижно
settings-appearance-reduce-motion-plain = Уменьшить движение
    .description = Остановить декоративное движение: элементы холста, которые плывут по маршруту по времени, замирают там, где начинают, а вид при наведении меняется без плавного перехода
    .keywords = анимация движение доступность неподвижно
settings-appearance-reduce-motion-system = Как в системе
settings-appearance-reduce-motion-on = Вкл
settings-appearance-reduce-motion-off = Выкл
canvas-weight-held-still = Маршруты по времени: { $count }, остановлены настройкой «Уменьшить движение», поэтому холст рисует, только когда меняется что-то другое
canvas-case-look-hover = При наведении в этом случае
canvas-case-look-pressed = При нажатии в этом случае
canvas-state-heading-player = Плеер
canvas-state-heading-track = Текущий трек
canvas-state-heading-canvas = Холст
canvas-state-heading-app = Приложение
canvas-state-track-title = Название трека
canvas-state-track-artist = Исполнитель трека
canvas-state-track-albumartist = Исполнитель альбома
canvas-state-track-album = Альбом трека
canvas-state-track-track = Номер трека
canvas-state-track-year = Год трека
canvas-state-track-genre = Жанр трека
canvas-state-track-station = Название станции
canvas-state-track-source = Источник трека
canvas-state-track-format = Формат трека
canvas-case-field-empty = Пусто
canvas-case-field-present = Заполнено
canvas-state-art = Обложка
canvas-case-art-present = Есть обложка
canvas-case-art-none = Нет обложки
canvas-state-shape = Форма холста
canvas-case-shape-wide = Широкий
canvas-case-shape-tall = Высокий
canvas-case-place = Место
canvas-case-stack = Стопка
canvas-case-own = Своё в этом случае
canvas-case-items = Как у элемента
canvas-case-reset = Сбросить
canvas-case-place-hint = Покажите этот случай, затем переместите элемент или измените его размер, чтобы дать ему здесь своё место.
canvas-state-add = Добавить состояние
    .description = Следит ещё за одним состоянием одновременно. Тогда случай может задать значение для каждого.
canvas-state-also = Следит и за
canvas-case-any = Любое
canvas-case-add = Добавить случай
canvas-case-remove = Убрать этот случай
canvas-case-number = Случай { $n }
canvas-case-rule = Из подходящих случаев действует тот, где задано больше значений. При равенстве действует более ранний.
canvas-ease-by-state = По умолчанию для того, что изменилось
canvas-item-hit = Принимает указатель
    .description = Куда попадает щелчок по элементу вне режима дизайна. «Пропускать» отдаёт указатель тому, что лежит позади.
canvas-hit-box = Вся рамка
canvas-hit-off = Пропускать
canvas-hit-picture = По изображению
canvas-ease = Смена случая
    .description = Сколько длится переход элемента в новый случай вне режима дизайна.
canvas-ease-default = По умолчанию ({ $ms } мс)
canvas-ease-cut = Сразу
canvas-ease-ms = { $ms } мс
canvas-visibility-show = Показывать
    .description = Вне режима дизайна элемент может оставаться скрытым, пока его не вызовет указатель.
canvas-visibility-always = Всегда
canvas-visibility-hovered = При наведении
canvas-visibility-moving = Пока указатель движется
canvas-visibility-area = Область наведения
canvas-visibility-area-item = Сам элемент
canvas-visibility-area-canvas = Весь холст
canvas-visibility-hidden = В скрытом виде
    .description = Непрозрачность до появления. При 0% элемент не рисуется, а щелчки достаются тому, что лежит позади.
canvas-visibility-fade-in = Появление
canvas-visibility-fade-out = Исчезновение
canvas-visibility-hide-after = Скрывать через
canvas-visibility-hide-after-hovered = Сколько элемент остаётся после ухода указателя.
canvas-visibility-hide-after-moving = Сколько элемент остаётся после остановки указателя.
canvas-visibility-effect = Эффект
canvas-visibility-effect-fade = Затухание
canvas-visibility-effect-slide = Затухание и сдвиг
canvas-visibility-preview = Проиграть затухание на холсте. Затем наведите указатель на элемент, чтобы вернуть его

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Рендереры
addons-kind-renderer = Рендерер
addons-install-failed-from = Не удалось установить с { $host }: { $reason }
addons-installed-from-file = Установлено из файла
addons-why-not-a-package = загруженный файл не является пакетом, который rox может прочитать
addons-tier-sandboxed = В песочнице
addons-tier-network = В песочнице, пользуется сетью
addons-tier-folders = В песочнице, читает ваши папки
addons-tier-network-folders = В песочнице, пользуется сетью и вашими папками
addons-tier-unconfined = Работает с вашими правами
addons-tier-unknown = Не сообщает, в песочнице ли он
addons-tier-here = Здесь работает с вашими правами
addons-runs-unknown = В описании не указано, работает ли он в песочнице. Он может работать с вашими правами.
addons-hosts = Подключается к { $hosts }
addons-hosts-more = { $hosts } и ещё { $more }
addons-no-sandbox-here = У rox нет песочницы на этой системе. Они работают с вашими правами.
addons-source = Источник
addons-sandboxed-only = Только в песочнице
addons-compatible = Работает на этом компьютере
addons-sort = Сортировка
addons-sort-name = Название
addons-filters = Фильтры
addons-hide-local = Скрыть то, что есть только на этом компьютере
addons-view-filtered = { $sort }, с фильтром
addons-filtered = Здесь ничего не проходит фильтры
addons-hidden = { $count ->
    [one] Фильтры скрывают { $count } пакет
    [few] Фильтры скрывают { $count } пакета
    [many] Фильтры скрывают { $count } пакетов
   *[other] Фильтры скрывают { $count } пакета
}
addons-rows-tip = Просторные или компактные строки
addons-website-tip = Открыть сайт дополнений с инструкцией, как добавить свои
addons-no-build-why = Нет сборки для { $platform }. Работает на { $platforms }.
addons-no-build-none = Нет сборки для { $platform }.
addons-unstable = Нестабильно на { $platform }: { $note }
addons-update-wider-mark = Просит больше
addons-update-wider = Это обновление просит больше, чем ваша версия:
addons-wider-hosts = Больше хостов, чем у вашей версии
addons-update-changed = Это обновление меняет то, как он работает, но не получает доступа ни к чему новому. Ваша версия: { $was }
addons-update-uncompared = rox не может определить, требует ли это обновление больше, чем ваша версия.
addons-no-listings = В настройках не задано ни одного списка дополнений. В списке только то, что есть на этом компьютере.
addons-unreached-saved = Не удалось связаться с { $host }. Его пакеты взяты из последнего сохранённого списка.
addons-unreached-missing = Не удалось связаться с { $host }. Его пакетов нет в списке.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Обновить списки
addons-refresh-running = Списки обновляются
addons-refresh-fetched = { $count ->
    [one] { $host }: { $count } пакет
    [few] { $host }: { $count } пакета
    [many] { $host }: { $count } пакетов
   *[other] { $host }: { $count } пакета
}
need-missing = { $kind ->
    [renderer] Рендерер { $name } не установлен
   *[plugin] Плагин { $name } не установлен
}
need-unlisted = { $kind ->
    [renderer] Рендерер { $name } не установлен, и в дополнениях его нет
   *[plugin] Плагин { $name } не установлен, и в дополнениях его нет
}
need-unknown = { $kind ->
    [renderer] Рендерер { $name } не установлен
   *[plugin] Плагин { $name } не установлен
}
need-off = { $name } ({ $kind }) выключен
need-not-running = { $name } ({ $kind }) не запущен
need-broken = { $name } ({ $kind }) не загружается
need-no-program = { $name } ({ $kind }) нужна программа, которая не найдена
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Найти в дополнениях
need-open-plugins = Открыть настройки плагинов
canvas-target-needs = Остановлен: { $need }
canvas-target-last-words = { $reason }. Последний вывод: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Остановлен: нужна программа { $programs }, она не найдена. Добавьте папку с ней в «Папки программ»
    [few] Остановлен: нужны программы { $programs }, они не найдены. Добавьте папки с ними в «Папки программ»
    [many] Остановлен: нужны программы { $programs }, они не найдены. Добавьте папки с ними в «Папки программ»
   *[other] Остановлен: нужны программы { $programs }, они не найдены. Добавьте папки с ними в «Папки программ»
}
settings-plugins-standing-quit = Остановлен: завершился пять раз за десять минут
settings-plugins-standing-restarting = Завершился, запускается снова
settings-plugins-renderer-last-words = Последний вывод
settings-plugins-card-ask-programs = Программы, которые он запускает, вне системных папок
settings-plugins-card-programs-moved = Программа, которую он запускает, находится по другому пути, чем при последнем включении.
settings-application-section-addons = Дополнения
settings-application-addons-listings = Списки дополнений
    .description = Откуда читают окно дополнений и его проверка обновлений. Окно показывает их все вместе. Установленное из одного списка получает обновления только из него
settings-application-addons-own = собственный список rox
settings-application-addons-none = Списков нет. В дополнениях только то, что есть на этом компьютере.
settings-application-addons-address-refused = Адрес https только с хостом, например https://addons.example.org
track-info-scrobbles-need-account = Счётчики скробблов появятся, когда в «Настройки > { $page }» будет подключён аккаунт Last.fm
track-info-scrobbles-need-lookups = Счётчикам скробблов нужен Last.fm, включённый в «Настройки > { $page }»
lastfm-pro-required-own = Last.fm отклоняет ваш API-ключ: аккаунту, которому принадлежит ключ, нужна подписка Last.fm Pro. Скробблинг по-прежнему работает. Любимые треки, импорт истории прослушиваний, сведения об исполнителях и счётчики скробблов остаются пустыми, пока у этого аккаунта нет Pro
lastfm-pro-required-builtin = Last.fm отклоняет API-ключ, встроенный в эту сборку rox, потому что у владельца ключа нет активной подписки Last.fm Pro. Скробблинг по-прежнему работает. Любимые треки, импорт истории прослушиваний, сведения об исполнителях и счётчики скробблов остаются пустыми, пока это не будет исправлено на стороне rox
settings-library-link-recordings = Связывать одинаковые записи
    .description = Трек с нескольких релизов считается одной песней, если в его файлах один и тот же идентификатор записи MusicBrainz или ISRC: одна оценка, одно сердечко, один счётчик прослушиваний. Вручную треки можно связать в любом случае
panel-link-recordings = Связать как одну запись
panel-unlink-recording = Разорвать связь записи
panel-set-original = Сделать оригинальной записью
panel-auto-original = Выбирать оригинал автоматически
duplicates-link = Связать
duplicates-link-tooltip = Считать эти копии одной записью: у них общие оценка, сердечко и счётчик прослушиваний, и они уходят из этого списка
duplicates-leave-out = Не дубликат: убрать эту копию из списка и не связывать
duplicates-left-out = Исключено: { $count }
duplicates-left-out-tooltip = Треки, которые вы отметили как не дубликаты
duplicates-left-out-hint = Отмечены как не дубликаты и показаны рядом с совпавшими копиями. Верните трек, чтобы его снова сравнивали и связывали.
duplicates-put-back = Вернуть
tasks-job-recordings = Поиск записей
tasks-start-identify = Определить
tasks-identifying = Определение { $progress }
tasks-recordings-none = Определять нечего: у каждого трека, чьё название совпадает с треком из другого альбома, есть идентификатор записи или он уже проверен
tasks-recordings-pending = Файлов с возможными дубликатами к определению: { $count }
tasks-recordings-pending-estimate = Файлов с возможными дубликатами к определению: { $count }, { $estimate }
tasks-recordings-found = Определено за последний проход: { $count }
tasks-recordings-linking-off = Сначала включите «Связывать одинаковые записи» в настройках медиатеки
tasks-recordings-no-key = Нужен AcoustID: включите его и добавьте ключ приложения на странице «Провайдеры»
pass-recordings-title = Файлов к определению: { $count }
pass-recordings-body = Снимает отпечаток с каждого файла и спрашивает у AcoustID, какая это запись, по одному запросу на файл. Запрашиваются только файлы, у которых название и исполнитель совпадают с треком из другого альбома, а файл без совпадения повторно не запрашивается. В ваши файлы ничего не записывается
pass-identify = Определить
tasks-job-lyrics = Недостающие тексты
tasks-start-download-missing = Скачать недостающее
tasks-lyrics-running = Скачивание текстов { $progress }
tasks-lyrics-none = Искать больше нечего
tasks-lyrics-partial = Треки без текста, которые нужно найти: { $missing } из { $total }
tasks-lyrics-takes = , их поиск займёт { $estimate }
tasks-lyrics-no-match = Треков без надёжного совпадения: { $count }. Их поиск повторится через { $days } дней
tasks-lyrics-found = Текстов сохранено за последний проход: { $count }
tasks-lyrics-no-provider = Ни один провайдер текстов не включён. Сначала включите LRCLIB в разделе «Настройки > { settings-page-providers }»
tasks-lyrics-provider-down = провайдер текстов не отвечает ({ $error }). Следующий проход продолжит отсюда
tasks-lyrics-save-failed = не удалось сохранить тексты ({ $error })
pass-lyrics-title = Найти тексты для треков: { $count }?
pass-lyrics-body = Каждый трек без текста ищется в сети по исполнителю, названию, альбому и длительности, примерно один в секунду, а музыка продолжает играть. Сохраняется только совпадение, в котором rox уверен, а уже имеющиеся тексты никогда не заменяются. Трек без надёжного совпадения ищется снова не раньше чем через { $days } дней. Остановить можно в любой момент, следующий проход продолжит с того же места. { $lands }
pass-lyrics-lands-store = Тексты попадают в папку данных rox, а ваши файлы остаются нетронутыми.
pass-lyrics-lands-sidecar = Тексты попадают в файл рядом с каждым треком.
pass-lyrics-lands-tag = Тексты записываются в теги ваших музыкальных файлов.
pass-download = Скачать
metadata-field-linked = Связанные записи
metadata-linked-original = { $album } (оригинал)
settings-providers-acoustid-key-kind = Нужен ключ приложения, зарегистрированный на acoustid.org/new-application. Пользовательский API-ключ со страницы вашего аккаунта AcoustID — другой ключ, и он будет отклонён
tasks-recordings-key-refused = AcoustID отклонил ключ. Нужен ключ приложения с acoustid.org/new-application, а не пользовательский API-ключ со страницы аккаунта
settings-key-checking = Проверка ключа
settings-key-accepted = Ключ принят
settings-key-failed = Не удалось проверить ключ: { $error }
settings-integrations-lastfm-bad-key = Last.fm не знает этот API-ключ или заблокировал его
settings-integrations-lastfm-bad-secret = Last.fm знает API-ключ, но общий секрет к нему не подходит
settings-integrations-subsonic-status-checking = Проверка сервера...

picker-text = Текст
picker-background = Фон
picker-border = Граница
picker-line = Линия
picker-shape = Фигура
picker-picture = Изображение
picker-shader = Шейдер
picker-window = Окно
picker-app-role = { $role } (цвет приложения)
picker-no-role = Нет настройки цвета
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
