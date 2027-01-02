### Українська. Дзеркалить en-CA/rox.ftl ключ у ключ; тест на паритет
### у rox-i18n за цим стежить. Ключі - kebab-case із префіксом поверхні;
### опис рядка задається атрибутом повідомлення-мітки.

## Language

# Which language this file is in. An imported file is read by these two:
# language-code is the language's BCP 47 tag, like sv, pt-BR or zh-Hans, and
# language-name is the language's own name for itself.
language-code = uk
language-name = Українська

## Shared widgets
tracking-title = Стеження
tracking-follow = Стежити за відтворенням
tracking-select = Виділяти те, що грає
tracking-resume = Повертатися при простої
tracking-smooth = Плавне прокручування
align-row = Вирівнювання
    .description = Де розміщується вміст, коли в панелі є запас місця
valign-row = Вертикальне вирівнювання
    .description = Де розміщується вміст, коли в панелі є запас висоти
valign-top = Згори
valign-middle = По центру
valign-bottom = Знизу
letter-rail-compact = Компактна смуга
    .description = Обмежити смугу одним рядком із прокручуванням замість перенесення
letter-rail-side = Положення смуги
    .description = На якому боці стіни розташована смуга
toast-copied = Скопійовано в буфер обміну
settings-file-reset = Не вдалося прочитати { $file }, тому ці налаштування скинуто. Старий файл збережено поруч під назвою { $copy }
settings-file-held = Не вдалося відкрити { $file }: { $reason }. Файл залишено як є, і зміни в ньому не зберігатимуться до наступного запуску.
settings-file-waiting = Зараз не вдається прочитати { $file }. Ваші зміни відкладено, і якщо під час виходу з rox файл усе ще не читається, rox поверне останні робочі налаштування з вашими змінами, а нечитабельний файл збереже як копію.
settings-file-reset-kept = Не вдалося прочитати { $file }, тому ці налаштування скинуто, окрім змін, які rox для нього притримував. Старий файл збережено поруч під назвою { $copy }
settings-file-accounts-off = Онлайн-запити вимкнено, доки їх знову не ввімкнуть у налаштуваннях.
settings-data-folder-unusable = Не вдається використати теку даних { $path }: { $reason }. Зміни налаштувань не зберігатимуться.
settings-file-save-failed = Не вдалося зберегти { $file }: { $reason }. Наступні зміни теж можуть не зберегтися.
matcher-section-matches = Збіги

## Panel source and search rows
source-track = Трек
    .description = Стежити за тим, що грає, або за вибраним у медіатеці
source-follow-playing = Стежити за відтворенням
source-follow-selection = Стежити за вибором
source-playing = Грає
source-selected = Вибрано
query-search = Пошук
query-search-box = Поле пошуку
    .description = Показувати поле пошуку; запит діє, лише поки воно на екрані
query-source = Джерело пошуку
    .description = Стежити за спільним пошуковим запитом, фільтрувати за власним полем цієї панелі або показувати те, що вибрано в іншій панелі
query-source-shared = Спільний
query-source-own = Власний
query-source-selection = Вибір

## Signals and routes
signal-source = Джерело
signal-kind-band = Смуга
    .description = Стежить за енергією одного діапазону частот
signal-kind-level = Рівень
    .description = Стежить за гучністю всього міксу
signal-kind-onset = Атака
    .description = Пульсує на кожному ударі в діапазоні
signal-kind-trigger = Тригер
    .description = Пульсує, коли діапазон досягає порога
signal-kind-total = Сума
    .description = Росте, поки інший сигнал високий, а дійшовши до 1, починає знову з 0
signal-kind-track = Новий трек
    .description = Пульсує, коли починається новий трек

# A signal's name until the user gives it one, worded from its source.
# $range is a band's span in hertz, the unit written once when both ends
# share it; $rate is a total's laps a second.
signal-range = { $lo }–{ $hi }
signal-label-band = { signal-kind-band } { $range }
signal-label-onset = { signal-kind-onset } { $range }
signal-label-trigger = { signal-kind-trigger } { $range }
signal-label-total = { signal-kind-total } { $rate }/s
signal-label-total-of = { signal-kind-total } сигналу { $signal }, { $rate }/s

signal-response = Відгук
signal-response-pulse = Як довго дзвенить кожен імпульс, перш ніж згаснути
signal-response-drift = 0 тримається музики впритул, 100 тягнеться за нею
signal-threshold = Поріг
signal-threshold-trigger = Наскільки гучним має стати діапазон для імпульсу. До наступного він має знову опуститися нижче
signal-threshold-gate = Усе, що тихіше, вважається нулем
signal-kind-beat = Біт
    .description = Пульсує на кожному біті в діапазоні, навіть у щільній і гучній музиці
signal-label-beat = { signal-kind-beat } { $range }
signal-threshold-beat = Біти, тихіші за це, не рахуються
signal-low-bound = Нижня межа
signal-high-bound = Верхня межа
signal-adds-up = Що підсумовується
signal-aggregate-nothing = Немає за чим стежити
signal-aggregate-pick = Вибрати сигнал
signal-aggregate-alone = У пулі немає іншого сигналу, щоб його підсумувати, тож тут нуль. Додайте сигнал, і він з'явиться в списку.
signal-aggregate-unpicked = Нічого не вибрано, тож ця сума стоїть на нулі. Виберіть сигнал вище.
signal-rate = Швидкість
    .description = Обертів на секунду при повному вході; після 1 значення скидається в 0 і росте далі, а шейдер читає це як фазу
signal-reset-on-track = Скидати на новому треку
    .description = Повертатися до нуля, коли починається нова пісня, щоб фаза не починалася з суми попередньої
signal-flush = Обнулити
    .description = Повернути до нуля просто зараз. Значення стікає за мить, а не обривається, тож ніщо з того, що за ним стежить, не смикається
signal-routes-in-panel = { $count ->
    [one] { $count } маршрут у цій панелі
    [few] { $count } маршрути в цій панелі
    [many] { $count } маршрутів у цій панелі
   *[other] { $count } маршруту в цій панелі
}
route-header = Маршрут
route-signal = Сигнал
    .description = За яким спільним сигналом іде цей маршрут; налаштування сигналу тут налаштовує кожен маршрут на ньому
route-new-signal = Новий сигнал
route-shared-note = Спільне для кожного маршруту на цьому сигналі
route-signal-gone = Сигнал цього маршруту зник; регулятор тримає значення свого повзунка, поки вище не вибрано інший.
route-range-note = Діапазон лише для цього параметра
route-quiet = Тиша
    .description = Що регулятор читає в тиші, як частка його власного налаштування
route-loud = Гучно
    .description = Що він читає при повному сигналі; 100% - це власне значення повзунка, нижче за Тишу модулює вниз
route-slot = Слот
    .description = Який із шістнадцяти сигнальних слотів шейдера заповнює цей маршрут
route-slot-quiet-description = Що слот читає в тиші
route-slot-loud-description = Що він читає при повному сигналі; нижче за Тишу пускає слот назад
route-slot-signal-description = За яким спільним сигналом іде цей маршрут
route-slot-signal-gone = Сигнал цього маршруту зник; слот читає нуль, поки не вибрано інший.
route-add = Додати маршрут
route-unrouted = Без маршруту
route-pick-slot = Вибрати слот
route-pick-signal = Вибрати сигнал
route-no-signal = немає сигналу
route-no-signals-yet = Ще немає сигналів, за якими можна стежити. Створіть сигнал, і він з'явиться тут; доти слот читає нуль.
route-open-signals = Відкрити сигнали
route-create-signal = Створити новий сигнал

## Panel settings window
panel-settings = Налаштування панелі
panel-settings-window-title = rox - Налаштування: { $panel }
panel-save-as-preset = Зберегти як пресет
panel-save-preset-window-title = rox - Зберегти як пресет: { $panel }
panel-rename = Перейменувати
panel-rename-name = Назва
panel-rename-note = Показується на вкладці панелі та над нею в групі, де увімкнено «Показувати заголовки». Порожнє повертає вбудовану назву
panel-rename-hint-after = щоб перейменувати
panel-rename-window-title = rox - Перейменувати: { $panel }
shader-confirm-hash = Хеш { $hash }
shader-confirm-arrived = Цей шейдер прийшов усередині розкладки або робочого простору. Він не запуститься, доки ви не прочитаєте його й не схвалите на цій машині.
signal-routes-none = Нічого не спрямовано: кожен слот читає нуль, доки маршрут не подасть у нього сигнал. Шейдер може назвати свої слоти коментарями `// @slot 0: bass`, і назви з'являться тут.
signal-routes-full = Усі шістнадцять слотів зайняті маршрутами. Перенаправте один або видаліть його, щоб додати ще.
panel-was-closed = Панель було закрито
panel-frame-rate = { $fps } кадр/с
panel-max-fps = Гранична частота кадрів
    .description = Скільки кадрів на секунду щонайбільше малює ця візуалізація. Якщо межа застосунку нижча, діє вона
pace-note-app = Утримується на { $fps } кадр/с налаштуванням «Гранична частота кадрів» у Налаштування > Оформлення > Візуалізації.
pace-note-background = Падає до { $fps } кадр/с, поки rox у фоні.
pace-note-scale = Малюється нижче роздільності цього екрана ({ $scale }x). «Висока щільність (HiDPI)» у Налаштування > Оформлення > Візуалізації дає повну роздільність.
pace-held-panel = межа { $fps } від цієї панелі
pace-held-app = межа { $fps } від застосунку
pace-held-background = межа { $fps } у фоні
menubar-lowered-tip = Поки rox у фоні, візуалізації йдуть із частотою { $fps } кадр/с
settings-appearance-section-visuals = Візуалізації
settings-visuals-max-fps = Гранична частота кадрів
    .description = Скільки кадрів на секунду щонайбільше малюють Milkdrop, рендерери, шейдери та вбудовані візуалізатори. Вимкнено: за частотою екрана. Власна межа візуалізації може бути нижчою, але не вищою
settings-visuals-background = Знижувати у фоні
    .description = Поки жодне вікно rox не активне, візуалізації малюють із цією частотою. Від'єднана панель або вікно налаштувань на передньому плані вважається вікном rox
settings-visuals-high-dpi = Висока щільність (HiDPI)
    .description = Milkdrop і рендерери малюють у повній роздільності екрана. Вимкнено: на екрані з масштабом понад 1x один піксель на логічний піксель, розтягнутий до розміру, а зверху масштаб відтворення. Шейдери завжди малюють у повній роздільності
settings-visuals-now-free = Візуалізації малюють із частотою екрана.
settings-visuals-now-max = Візуалізації малюють не частіше { $fps } кадр/с.
settings-visuals-now-background = Поки rox у фоні, візуалізації малюють не частіше { $fps } кадр/с.
settings-visuals-now-dense = Масштаб цього екрана { $scale }x. Milkdrop і рендерери малюють у 1x і розтягують.
settings-visuals-now-full = Масштаб цього екрана { $scale }x. Milkdrop і рендерери малюють у його повній роздільності.
panel-reset = Скинути
panel-inverse = Інверсія
panel-apply-song-theme = Застосувати тему пісні
panel-page-appearance = Оформлення
panel-page-behavior = Поведінка
panel-page-shader = Шейдер
panel-section-placement = Розміщення
panel-section-size = Розмір
panel-section-opacity = Непрозорість
panel-section-frame = Рамка
panel-section-colors = Кольори
panel-colors-overrides-note = Перевизначення перефарбовують лише цю панель і не змінюються під темою пісні; зв'язок натомість іде за іншим кольором застосунку й змінюється разом із темою. Скиньте зразок, щоб знову йти за палітрою застосунку
panel-section-font = Шрифт
panel-section-slider = Повзунок
panel-section-shader = Шейдер
panel-section-signals = Сигнали
panel-section-slots = Слоти
panel-awaiting-approval = Очікує підтвердження
panel-size-off = Вимк.
panel-locked = Закріплено
    .description = Зафіксувати панель на місці; у доку її не перетягнути й не переставити
panel-drag-anchor = Якір перетягування
    .description = Перетягування будь-де по панелі рухає вікно, а звичайні кліки й далі потрапляють на її елементи; для розкладок без рамок вікна
panel-slot-controls = Кнопки слотів
    .description = Показувати кутові кнопки для заміни й прибирання панелей, які ця панель тримає. Приховані, розкладка все одно редагується з дерева на сторінці Розкладка у Налаштуваннях
panel-min-width = Мін. ширина
    .description = Де зміна розміру перестає стискати панель вужче. Береться як написано, зокрема й нижче за власну межу панелі, тож компактна смуга може стати тіснішою за стандарт; порожнє лишає межу як є
panel-max-width = Макс. ширина
    .description = Обмежити ширину панелі, щоб вона не розтягувалася, коли вікно ширшає
panel-min-height = Мін. висота
    .description = Де зміна розміру перестає стискати панель нижче. Береться як написано, зокрема й нижче за власну межу панелі, тож компактна смуга може стати тіснішою за стандарт; порожнє лишає межу як є
panel-max-height = Макс. висота
    .description = Обмежити висоту панелі, щоб вона не розтягувалася, коли вікно вищає
panel-section-send = Надсилання
panel-send = Надсилати в { $system }
panel-send-description = Показує цю панель із прозорим тлом в іншій програмі на цьому комп'ютері, наприклад в OBS. Надсилання триває, навіть коли rox згорнуто, закрито іншими вікнами або він за іншою вкладкою. Перемикач пам'ятає лише цей комп'ютер, тож спільний робочий простір ніколи нічого не надсилає
panel-send-starting = Запуск
panel-send-live = Надсилається як «{ $name }» через { $system }
panel-send-renamed = Надсилається як «{ $name }»: інша програма вже надсилає як «{ $wanted }»
panel-send-name = Ім'я відправника
panel-send-name-description = Ім'я, під яким інші програми бачать її в { $system }
panel-send-width = Ширина
panel-send-size-description = Розмір зображення в пікселях. Спочатку дорівнює розміру панелі в rox
panel-send-height = Висота
panel-send-scale = Масштаб
panel-send-scale-description = Від 100 до 400 відсотків. Текст і все, що від нього залежить, ростуть у тому самому зображенні, щоб текст пісні у 1920 на 1080 не був крихітним
panel-send-too-large = Зупинено: { $width } на { $height } пікселів більше межі в { $max } на сторону
panel-send-name-taken = Зупинено: інші програми зайняли це ім'я і 99 наступних
panel-send-device-lost = Зупинено: графічний пристрій втрачено. Вимкніть і знову ввімкніть надсилання, щоб перезапустити його
panel-send-no-texture = Зупинено: rox не зміг створити зображення для надсилання
panel-send-failed = Зупинено: { $error }
panel-own-opacity = Власна непрозорість поверхні
    .description = Дати цій панелі власну непрозорість над тлом замість застосункової
panel-surface-opacity = Непрозорість поверхні
panel-edge-fade = Згасання країв прокрутки
    .description = Затінює край списку чи сітки там, де є що прокрутити
panel-edge-fade-size = Довжина згасання
    .description = Як далеко згасання заходить від краю. У короткому списку не більше ніж приблизно третина його висоти
panel-edge-fade-style = Спосіб згасання
    .description = «Накладання» зафарбовує край кольором панелі. «Елементи» приглушують кожен рядок і плитку, тож тло напівпрозорої панелі лишається відкритим. «Автоматично» вибирає «Елементи» на напівпрозорій панелі
panel-edge-fade-style-auto = Автоматично
panel-edge-fade-style-overlay = Накладання
panel-edge-fade-style-items = Елементи
panel-text-shadow = Тінь тексту
    .description = Підкладає м'яку тінь під текст цієї панелі, щоб його було видно на строкатому тлі
panel-shadow-strength = Сила тіні
    .description = Наскільки темна тінь: слабка дає легкий серпанок, сильна тримає світлий текст читабельним на світлому зображенні
panel-shadow-color = Колір тіні
    .description = Якого кольору тінь: тло панелі, чорний або власний
panel-shadow-background = Тло
panel-shadow-black = Чорний
panel-shadow-custom-color = Власний колір
    .description = Колір тіні, коли для кольору тіні вибрано власний
panel-margin = Зовнішній відступ
    .description = Підтягнути панель усередину її комірки, щоб у проміжку просвічувало тло
panel-padding = Внутрішній відступ
    .description = Місце всередині краю панелі, лишається в її власному тлі
panel-rounding = Заокруглення
    .description = Заокруглити кути панелі в тло
panel-border = Рамка
    .description = Лінія по краю панелі, кольором ролі Рамка; сторона на нулі не малюється
panel-font = Шрифт
    .description = Гарнітура панелі; типова йде за шрифтом застосунку
panel-font-size = Розмір шрифту
    .description = Розмір тексту панелі відносно шрифту застосунку; рядки масштабуються разом із ним
panel-letter-case = Регістр
    .description = Показувати текст панелі великими літерами, крім того, що вводиться; типово як у групи довкола
panel-letter-case-default = Типовий
panel-letter-case-as-written = Як написано
panel-letter-case-upper = Усе великими
panel-slider-rounding = Заокруглення повзунка
    .description = Заокруглити доріжку та бігунок повзунків цієї панелі; скидання слідує робочому простору
panel-slider-knob = Бігунок повзунка
    .description = Ручка повзунків цієї панелі; скидання слідує робочому простору
panel-surface-shader = Шейдер поверхні
    .description = Пустити шейдер WGSL по тілу цієї панелі, під екранним шейдером застосунку
panel-run-when-idle = Працювати в простої
    .description = Малювати кадри й далі, поки звук мовчить. Вимкнено, шейдер завмирає на останньому кадрі, і панель нічого не коштує
panel-shader-is-scene = Цей шейдер - сцена, тож він накриває тіло панелі, а не малює поверх нього. Він прийшов із набору або зі старішого конфігу; список вище пропонує лише шейдери, які лишають панель читабельною.

## Shader picker and saving
shader-source = Джерело
shader-pick-none = Немає
shader-reload = Перезавантажити
shader-no-pipeline-title = У цій збірці шейдери не працюють
shader-run-when-idle-description = Малювати далі, поки звук мовчить. Якщо вимкнено, шейдер завмирає на останньому кадрі й не витрачає час GPU
library-busy-loading = Завантаження медіатеки
library-busy-scanning = Сканування
library-busy-removing = Вилучення
library-busy-refreshing = Оновлення
library-busy-syncing = Синхронізація
library-busy-stopping = Зупинка
library-busy-clearing-vectors = Очищення векторів
library-busy-clearing-tempos = Очищення темпів
library-busy-clearing-listens = Очищення прослуховувань
library-busy-scanning-progress = Сканування { $done }/{ $total }
shader-no-pipeline-note = Графічний бекенд цієї збірки не має шейдерного конвеєра, тож шейдери не працюють.
shader-unapproved-post = Цей шейдер прийшов разом із робочим простором і на цій машині не схвалений
shader-edit-as-file = Редагувати як файл
shader-make-private-copy = Зробити власну копію
shader-save-replace = Замінити
shader-save-to-workspace = Зберегти в робочий простір
shader-save-replaces = Замінює шейдер, який цей робочий простір уже зве { $name }. Кожна панель, що бере цю назву, зміниться разом із ним
shader-save-adds = Додає його до шейдерів цього робочого простору під назвою { $name }. Його може взяти будь-яка панель, і правка оновить їх усі
shader-group-examples = Приклади
shader-group-this-workspace = Цей робочий простір
shader-group-scenes = Сцени
shader-group-workspace-scenes = Сцени робочого простору
shader-group-overlays = Накладки
shader-group-workspace-overlays = Накладки робочого простору

## Saving a panel preset
preset-save = Зберегти пресет
preset-save-name = Назва пресету
preset-save-replaces = Замінює пресет, який цей робочий простір уже зве { $name }
preset-save-hint-after = щоб зберегти
preset-back-from = Поверніть його через
preset-back-add-panel = Додати панель
preset-back-then = потім
preset-back-presets = Пресети
preset-back-tail = у меню будь-якої панелі. Пресети належать лише цьому робочому простору; в іншому їх не буде.
preset-back-tail-global = у меню будь-якої панелі. Глобальні пресети видно в усіх робочих просторах.
preset-group-builtin = Вбудовані
preset-group-global = Глобальні
preset-group-workspace = Цей робочий простір
preset-group-other = З { $workspace }
preset-none-for-kind = Для цієї панелі ще немає пресетів
preset-reset = Скинути зміни
preset-save-scope = Зберегти в
    .description = Глобальні пресети видно в усіх робочих просторах, і вони несуть свої шейдери з собою
preset-scope-workspace = Цей робочий простір
preset-scope-global = Глобально
preset-save-replaces-global = Замінює глобальний пресет, який уже зветься { $name }

## Keyboard hints
hint-press = Натисніть
hint-key-enter = Enter
hint-to-save = щоб зберегти
hint-to-apply = щоб застосувати
hint-to-convert = щоб конвертувати
hint-to-repair = щоб полагодити

## Dialog buttons

# The commit and scan buttons the small editor windows share.
dialog-save = Зберегти
dialog-apply = Застосувати
dialog-scan = Сканувати
dialog-rescan = Пересканувати

# Asked when a window with unsaved changes closes.
unsaved-title = Незбережені зміни
unsaved-body = Якщо закрити це вікно зараз, внесені в ньому зміни буде втрачено.
unsaved-discard = Не зберігати

## Settings: language
settings-language = Мова
    .description = Мова інтерфейсу. Системна звіряється зі списком ОС і відкочується до англійської, коли нічого не збіглося
    .keywords = переклад локаль мова інтерфейс імпорт імпортувати ftl
settings-language-system = (Системна мова)
settings-language-search = Пошук мов
settings-language-imported = { $name } (імпортовано)
settings-language-missing = { $language } (недоступна)
settings-language-import = Імпортувати мову...
settings-language-get = Знайти мови
settings-language-imported-title = Імпортовані мови
settings-language-count = Перекладено текстів: { $done } із { $total }
settings-language-added = Додано мову: { $name }
settings-language-added-part = Перекладено текстів: { $done } із { $total }. Решту показано англійською.
settings-language-left-out = { $count ->
    [one] { $count } текст із файлу не можна використати.
    [few] { $count } тексти з файлу не можна використати.
    [many] { $count } текстів із файлу не можна використати.
   *[other] { $count } тексту з файлу не можна використати.
}
settings-language-left-out-first = Рядок { $line }, { $key }: { $reason }
settings-language-skipped = Не вдалося завантажити { $file }
settings-language-remove-body = Копію, яку зберігає rox, буде видалено. Імпортований файл лишається на місці.
settings-language-remove-failed = Не вдалося вилучити { $file }: { $reason }
settings-language-too-large = Файл більший за { $mib } МБ
settings-language-not-text = Файл не є текстом у UTF-8
settings-language-character = У рядку { $line } є символ, який не можна показати
settings-language-syntax = Не вдалося прочитати рядок { $line }: { $reason }
settings-language-deep = У рядку { $line } забагато вкладених одна в одну частин
settings-language-no-code = У файлі не вказано, якою він мовою. Додайте до нього повідомлення language-code або назвіть файл за кодом мови, наприклад sv.ftl.
settings-language-bad-code = «{ $code }» не є кодом мови. Він має виглядати як sv або pt-BR.
settings-language-nothing = У файлі немає жодного тексту, який використовує rox
settings-language-why-variable = rox не має значення для { $name } у цьому тексті
settings-language-why-reference = він посилається на { $name }, а у файлі цього немає
settings-language-why-loop = він посилається сам на себе
settings-language-why-long = він задовгий
settings-language-why-function = він використовує функцію { $name }, а в rox функцій немає
settings-language-why-character = у ньому є символ, який не можна показати
settings-language-why-number = у ньому є задовге число
settings-language-why-twice = він трапляється у файлі двічі
picker-no-matches = Збігів немає
command-palette-recent = Недавні
command-palette-unavailable = Зараз недоступно
command-palette-change-shortcut = Змінити сполучення клавіш
command-palette-hint = Enter, щоб виконати, правий клік, щоб змінити сполучення клавіш
command-palette-hint-step = Enter, щоб вибрати, Backspace, щоб повернутися
picker-icon-none = Немає
picker-icon-search = Пошук значків
picker-font-default = Типовий
picker-font-search = Пошук шрифтів
settings-search-no-matches = Немає збігів для «{ $text }»
settings-search-scope = Шукати лише на відкритій сторінці

## Embed dialog
bookmark-new-title = Нова закладка
bookmark-edit-title = Змінити закладку
bookmark-window-title = rox - { $verb }
bookmark-name = Назва
bookmark-name-placeholder = Необов'язково, без назви показується час
bookmark-position = На { $time }
bookmark-color = Колір
bookmark-color-accent = Акцент теми
bookmark-color-custom = Власний...
bookmark-color-red = Червоний
bookmark-color-orange = Помаранчевий
bookmark-color-yellow = Жовтий
bookmark-color-green = Зелений
bookmark-color-teal = Бірюзовий
bookmark-color-blue = Синій
bookmark-color-purple = Фіолетовий
bookmark-color-pink = Рожевий
bookmark-save = Зберегти
bookmark-hint-before = Натисніть
bookmark-hint-key = Enter
bookmark-hint-after = щоб зберегти
bookmark-menu-play = Відтворити звідси
bookmark-menu-rename = Перейменувати...
bookmark-menu-color = Колір
bookmark-menu-move = Перемістити до позиції відтворення
bookmark-menu-remove = Вилучити
bookmark-menu-remove-many = Вилучити закладки: { $count }
bookmarks-remove-title = { $count ->
    [one] Вилучити { $count } закладку?
    [few] Вилучити { $count } закладки?
    [many] Вилучити { $count } закладок?
   *[other] Вилучити { $count } закладки?
}
bookmarks-remove-body = { $count ->
    [one] Закладка зникає, а її трек лишається в медіатеці.
    [few] Закладки зникають, а їхні треки лишаються в медіатеці.
    [many] Закладки зникають, а їхні треки лишаються в медіатеці.
   *[other] Закладки зникають, а їхні треки лишаються в медіатеці.
}
bookmarks-title = Закладки
bookmarks-empty = Закладок ще немає. Натисніть M під час відтворення, щоб поставити закладку, або Shift+M, щоб дати їй назву.
cue-menu-insert = Вставити позначку тут
cue-menu-bookmark = Додати закладку тут
cue-menu-remove = Вилучити позначку
position-bound-streaming = Недоступно під час трансляції
bake-window-title = rox - Вписати збережені метадані
bake-title = Вписати збережені метадані
bake-intro = Записує збережені метадані в самі файли, щоб їх прочитав і інший програвач. Нічого не перераховується.
bake-formats = Лише MP3, FLAC, Opus, WavPack, Monkey's Audio і Musepack; інші формати та треки CUE пропускаються
bake-source-lyrics = Текст пісні
bake-source-gain = ReplayGain
bake-source-acoustic = Акустичні описи
bake-source-tempo = Темп
bake-detail-nothing = немає нічого збереженого, щоб вписати
bake-detail-only-skipped = нічого записувати, пропущено: { $skipped }
bake-detail-writes = { $count ->
    [one] { $count } файл до запису
    [few] { $count } файли до запису
    [many] { $count } файлів до запису
   *[other] { $count } файлу до запису
}
bake-detail-writes-skipped = { $count ->
    [one] { $count } файл до запису, пропущено: { $skipped }
    [few] { $count } файли до запису, пропущено: { $skipped }
    [many] { $count } файлів до запису, пропущено: { $skipped }
   *[other] { $count } файлу до запису, пропущено: { $skipped }
}
bake-error-read = Не вдалося прочитати медіатеку: { $error }
bake-survey-counting = Переглядаємо медіатеку
bake-survey-progress = Читаємо теги, { $done } з { $total }
bake-nothing-to-embed = Вписувати нічого: у файлах уже є все, що зберіг rox
bake-rewrites = { $count ->
    [one] Буде перезаписано { $count } файл
    [few] Буде перезаписано { $count } файли
    [many] Буде перезаписано { $count } файлів
   *[other] Буде перезаписано { $count } файлу
}
bake-hint-before = Натисніть
bake-hint-key = Enter
bake-hint-after = щоб вписати
bake-embed = Вписати
bake-cancel = Скасувати
## Звіт одним рядком після вписування. Показуються всі три числа, нулі теж,
## бо пропуски найбільше цікавлять опісля. Голова рядка збирається першою,
## а два хвости дописуються за нею, тож кожне число сидить у власному
## повідомленні й мова, яка навколо нього відмінюється, може вибирати
## саме за ним, не чіпаючи інших.
bake-summary-files = { $count ->
    [one] { $count } файл
    [few] { $count } файли
    [many] { $count } файлів
   *[other] { $count } файла
}
bake-summary-updated = Оновлено { $files }
bake-summary-stopped = Спинилося, оновлено { $files }
bake-summary-skipped = , пропущено { $count }
bake-summary-failed = , не вдалося { $count }

## Arrange editors and header pieces
arrange-chip-tip = Натисніть правою кнопкою, щоб налаштувати
arrange-shown = Показано
arrange-hidden = Приховано
tile-face-mosaic = Мозаїка обкладинок
tile-face-tinted = Тонована мозаїка
tile-face-gradient = Градієнтна картка
tile-face-color = Кольорова картка
head-piece-artist = Виконавець
head-piece-album = Альбом
head-piece-year = Рік
head-piece-original-year = Рік оригіналу
head-piece-genre = Жанр
head-piece-quality = Якість
head-piece-tracks = Треки
head-piece-time = Час
head-piece-spacer = Проміжок
head-piece-divider = Роздільник
piece-action = Дія
piece-action-on = Чим запускається
piece-click = Клацання
piece-click-tip = Клацання: { $action }
piece-double-click = Подвійне клацання
piece-double-click-tip = Подвійне клацання: { $action }
piece-middle-click = Середня кнопка
piece-middle-click-tip = Середня кнопка: { $action }
piece-length-stretch = Розтягнутий
piece-length-small = Малий
piece-length-medium = Середній
piece-length-large = Великий
piece-length-bar = Риска
head-piece-art = Обкладинка
head-unknown = Невідомо
status-item-count = Кількість
status-item-time = Час
status-item-albums = Альбоми
status-item-artists = Виконавці
status-item-plays = Прослуховування
volume-item-icon = Значок
volume-item-slider = Повзунок
volume-item-percent = Відсоток

## Filter chips and search menus
filter-field-artist = Виконавець
filter-field-album-artist = Виконавець альбому
filter-field-album = Альбом
filter-field-genre = Жанр
filter-field-source = Джерело
filter-field-year = Рік
filter-field-folder = Тека
filter-field-comment = Коментар
filter-unknown = Невідомо
filter-clear = Очистити
query-show-search-box = Показати поле пошуку
query-own-query = Власний запит
query-shared-query = Спільний запит
headers-off = Вимк.
headers-compact = Компактні
headers-expanded = Розгорнуті

## Panel context menu
panel-dock-back = Повернути в док
panel-pop-out = Відділити
panel-close = Закрити
panel-reopen-nearby = { $panel } повернулася так близько до колишнього місця, як іще дозволяє розкладка
panel-reopen-home = Колишнього місця { $panel } більше немає, тож панель повернулася в основну розкладку
panel-duplicate = Дублювати
panel-reveal-in-browser = Показати у файловому менеджері
panel-move-to-trash = Перенести у смітник...
panel-play-next = Відтворити наступним
panel-add-to-queue = Додати в чергу
panel-add-to-playlist = Додати до списку відтворення
panel-filter-album = Фільтр за альбомом
panel-filter-artist = Фільтр за виконавцем
panel-show-album = Показати альбом
panel-show-artist = Показати виконавця
panel-show-genre = Показати жанр
panel-remove-bookmarks = { $count ->
    [one] Вилучити закладку
    [few] Вилучити { $count } закладки
    [many] Вилучити { $count } закладок
   *[other] Вилучити { $count } закладки
}
panel-favourite-add = Додати в улюблене
panel-favourite-remove = Прибрати з улюбленого
panel-copy = Копіювати
panel-copy-title = Копіювати назву
panel-copy-artist = Копіювати виконавця
panel-copy-album = Копіювати альбом
panel-copy-artist-album = Копіювати виконавця й альбом
panel-copy-artist-title = Копіювати виконавця й назву
panel-copy-filename = Копіювати ім'я файлу
panel-copy-path = Копіювати шлях
panel-copy-link = Копіювати посилання
panel-open-in-browser = Відкрити в браузері
panel-link-missing = Немає вебсторінки
panel-link-failed = Не вдалося отримати посилання
plugin-action-run = Запустити
plugin-action-options-waiting = Запит до плагіна
plugin-action-options-none = Нічого вибрати
plugin-action-done = { $action }: готово
plugin-action-failed = { $action }: помилка
plugin-action-stopped = { $action }: зупинено
plugin-action-show-in-folder = Показати в теці
plugin-action-open-link = Відкрити посилання
plugin-action-by-client = { $action }: запущено MCP-клієнтом
shader-pick-missing = { $name } (немає)
shader-pick-custom = Власний

## Shipped shader examples
shader-blurb-plasma = Пливучий колір, зібраний лише з власних уніформ, тож коштує як звичайний квад.
shader-blurb-trails = Розмазує свій попередній кадр, тож іде на екранному проході.
shader-blurb-sheen = Віньєтка й пливучий полиск, прозора накладка для панелі, яка вже щось малює.
shader-blurb-shadow = Тінь, яку відкидають власний текст і елементи панелі, знята з маски.
shader-blurb-cover = Обкладинка треку, що грає, у леттербоксі поверх заливки її ж кольором.
shader-blurb-badge = Обкладинка як маленька картка, припаркована в кутку, зі слотом, щоб її пересувати.
shader-blurb-lamp = Світло, яке йде за курсором і відгукується на кліки, прозора накладка.
shader-blurb-cube = Каркасний куб, що перевертається в підробленому 3D, намальований доданим світлом.
shader-blurb-bloom = Пливучі кулі, розмиті другим проходом удвічі меншого розміру, увесь ланцюг у мініатюрі.
shader-blurb-tube = Переграє панель під собою крізь вигнутий екран ЕПТ, разом зі рядками розгортки.

## Go-to modal

goto-placeholder = 1:23, 83 або 1:02:03
goto-nothing-playing = Нічого не грає
goto-target = Перейти до { $time }
goto-unreadable = Не час
goto-hint-before = Натисни
goto-hint-key = Enter
goto-hint-after = щоб перейти

## Transport strip pieces
seek-item-elapsed = Минуло
seek-item-strip = Смуга
seek-item-ending = Лишилось
seek-item-duration = Тривалість
info-item-track-no = Номер треку
info-item-title = Назва
info-item-duration = Тривалість
info-item-next = Далі
info-item-queued = У черзі
info-item-artist-scrobbles = Скробли виконавця
info-item-track-scrobbles = Скробли треку
info-item-output = Вихід
info-item-favourite = Улюблене
info-item-rating = Оцінка
playback-item-previous = Попередній
playback-item-seek-back = Перемотати назад
playback-item-play = Відтворити
playback-item-seek-forward = Перемотати вперед
playback-item-next = Наступний
playback-item-stop = Зупинити
playback-item-volume = Гучність
playback-item-loop = Повтор
playback-item-shuffle = Перемішати
playback-item-continue = Продовження
playback-item-crossfade = Кросфейд
playback-item-speed = Швидкість
playback-item-random = Випадково
playback-item-stop-after = Зупинити після
playback-item-ab-repeat = Повтор A-B
playback-item-favourite = Улюблене
playback-item-rating = Оцінка
playback-sleep-15 = Зупинити через 15 хвилин
playback-sleep-30 = Зупинити через 30 хвилин
playback-sleep-60 = Зупинити через годину
playback-sleep-90 = Зупинити через 90 хвилин
playback-sleep-off = Без таймера сну
playback-sleep-off-remaining = Скасувати таймер сну (лишилось { $minutes } хв)
playback-sleep-tip = Таймер сну
playback-sleep-tip-remaining = Таймер сну, лишилось { $minutes } хв
menubar-button-tasks = Кнопка завдань
menubar-button-sleep = Кнопка таймера сну
menubar-button-rescan = Кнопка пересканування
menubar-rescan-tip = Пересканувати теки медіатеки
menubar-stop-scan-tip = Зупинити сканування
menubar-design-mode-tip = Режим дизайну: додавати, розставляти й прибирати панелі

# The menubar's line after a scan: the track count, then what changed.
library-status-with-details = { $tracks } ({ $details })
library-status-joiner = { ", " }
library-status-indexed = проіндексовано: { $count }
library-status-unchanged = без змін: { $count }
library-status-untagged = без тегів: { $count }
library-status-removed = вилучено: { $count }
library-status-unreachable = недоступних тек: { $count }
library-status-stopped-early = зупинено достроково
library-status-updated = оновлено: { $count }
library-status-renamed = перейменовано: { $count }
library-status-cleared-vectors = Очищено векторів: { $count }
library-status-cleared-tempos = Очищено виміряних темпів: { $count }
library-status-cleared-listens = Очищено прослуховувань: { $count }
library-error-open = Не вдалося відкрити базу даних бібліотеки: { $reason }
library-locked-waiting = Інша програма використовує базу даних бібліотеки. Чекаємо, доки вона закінчить...
library-locked-gave-up = База даних бібліотеки лишилася зайнятою іншою програмою. Перезапустіть rox, коли вона звільниться.
library-error-set-aside = Не вдалося відкласти базу даних бібліотеки: { $reason }
library-damaged-title = Не вдається прочитати базу даних бібліотеки
library-damaged-body = rox не може прочитати базу даних бібліотеки. Відкласти файл, зберігши його, і зібрати бібліотеку заново з ваших музичних тек? Теги й оцінки, збережені у файлах, повернуться. Лічильники прослуховувань, історія, плейлисти, закладки та аналіз, що зберігалися лише в базі даних, не повернуться.
library-damaged-yes = Відкласти й перезібрати
library-error-genre-merge = Не вдалося злити «{ $source }» у «{ $target }»: { $reason }
library-error-genre-unmerge = Не вдалося скасувати злиття у «{ $target }»: { $reason }
library-error-clear-vectors = Не вдалося очистити вектори: { $reason }
library-error-clear-tempos = Не вдалося очистити виміряні темпи: { $reason }
library-error-clear-listens = Не вдалося очистити історію прослуховувань: { $reason }
library-error-link = Не вдалося пов'язати треки: { $reason }
library-error-unlink = Не вдалося розірвати зв'язок треків: { $reason }
library-error-apart = Не вдалося оновити дублікати: { $reason }
library-error-original = Не вдалося змінити оригінальний запис: { $reason }
library-error-record-edit = Теги збережено, але бібліотека не змогла їх врахувати: { $reason }
library-error-record-rename = Файли перейменовано, але бібліотека не змогла врахувати нові імена: { $reason }
library-error-rate = Не вдалося зберегти оцінку в бібліотеці: { $reason }
library-error-load = Не вдалося прочитати бібліотеку: { $reason }
library-error-favourite = { $count ->
    [one] Не вдалося зберегти улюблене: { $reason }
    [few] Не вдалося зберегти улюблене: { $reason }
    [many] Не вдалося зберегти улюблене: { $reason }
   *[other] Не вдалося зберегти улюблене: { $reason }
}
library-error-bookmark-save = Не вдалося зберегти закладку: { $reason }
library-error-bookmark-remove = { $count ->
    [one] Не вдалося вилучити закладку: { $reason }
    [few] Не вдалося вилучити закладки: { $reason }
    [many] Не вдалося вилучити закладки: { $reason }
   *[other] Не вдалося вилучити закладки: { $reason }
}
library-error-playlist-create = Не вдалося створити «{ $name }»: { $reason }
library-error-playlist-rename = Не вдалося перейменувати список відтворення на «{ $name }»: { $reason }
library-error-playlist-rules = Не вдалося зберегти правила списку відтворення: { $reason }
library-error-playlist-delete = Не вдалося видалити список відтворення: { $reason }
library-error-playlist-add = { $count ->
    [one] Не вдалося додати { $count } трек до «{ $name }»: { $reason }
    [few] Не вдалося додати { $count } треки до «{ $name }»: { $reason }
    [many] Не вдалося додати { $count } треків до «{ $name }»: { $reason }
   *[other] Не вдалося додати { $count } треку до «{ $name }»: { $reason }
}
library-error-playlist-add-unnamed = { $count ->
    [one] Не вдалося додати { $count } трек до списку відтворення: { $reason }
    [few] Не вдалося додати { $count } треки до списку відтворення: { $reason }
    [many] Не вдалося додати { $count } треків до списку відтворення: { $reason }
   *[other] Не вдалося додати { $count } треку до списку відтворення: { $reason }
}
library-error-playlist-place = Треки додано до «{ $name }», але не туди, куди їх перетягнули: { $reason }
library-error-playlist-place-unnamed = Треки додано, але не туди, куди їх перетягнули: { $reason }
library-error-playlist-move = Не вдалося перемістити треки в списку відтворення: { $reason }
library-error-playlist-remove = { $count ->
    [one] Не вдалося вилучити { $count } трек зі списку відтворення: { $reason }
    [few] Не вдалося вилучити { $count } треки зі списку відтворення: { $reason }
    [many] Не вдалося вилучити { $count } треків зі списку відтворення: { $reason }
   *[other] Не вдалося вилучити { $count } треку зі списку відтворення: { $reason }
}
library-error-playlist-import = Не вдалося імпортувати «{ $name }»: { $reason }
library-error-playlist-undo = Не вдалося скасувати зміну списку відтворення: { $reason }
library-error-playlist-redo = Не вдалося повторити зміну списку відтворення: { $reason }
library-error-playlist-folder-create = Не вдалося створити папку «{ $name }»: { $reason }
library-error-playlist-folder-rename = Не вдалося перейменувати папку на «{ $name }»: { $reason }
library-error-playlist-folder-delete = Не вдалося видалити папку: { $reason }
library-error-playlist-folder-file = Не вдалося перемістити до папки: { $reason }
library-error-station-save = { $count ->
    [one] Не вдалося зберегти { $count } станцію: { $reason }
    [few] Не вдалося зберегти { $count } станції: { $reason }
    [many] Не вдалося зберегти { $count } станцій: { $reason }
   *[other] Не вдалося зберегти { $count } станції: { $reason }
}
library-error-station-remove = { $count ->
    [one] Не вдалося вилучити { $count } станцію: { $reason }
    [few] Не вдалося вилучити { $count } станції: { $reason }
    [many] Не вдалося вилучити { $count } станцій: { $reason }
   *[other] Не вдалося вилучити { $count } станції: { $reason }
}
library-reason-disk-full = диск заповнений
library-reason-read-only = до теки бібліотеки не можна записати
library-reason-damaged = файл бібліотеки пошкоджено
library-reason-busy = бібліотека була зайнята
library-error-repeated = { $line } ({ $count ->
    [one] { $count } раз
    [few] { $count } рази
    [many] { $count } разів
   *[other] { $count } рази
})
player-error-device-lost = аудіовивід: пристрій втрачено
player-error-output = аудіовивід: { $reason }
player-error-output-stuck = Аудіовивід не відповідав { $secs } с. Перевірте звуковий пристрій і знову запустіть відтворення.
sources-error-no-server = сервер не налаштовано
sources-error-sync-running = синхронізація вже триває
lastfm-auth-needs-key = спершу введіть ключ API і секрет
plugin-radio-empty = радіо повернуло порожню відповідь
job-nothing-to-measure = вимірювати більше нічого
job-nothing-decodable = нічого декодувати
job-nothing-to-romanize = романізувати більше нічого
discord-unknown-track = Невідомий трек
discord-unknown-artist = Невідомий виконавець
discord-button-lastfm = Відкрити на Last.fm
discord-button-youtube = Шукати на YouTube
settings-library-acoustic-extractor-installed = Вбудований не потребує завантаження й описує тембр і ритм. { $model } чує більше, і саме цю модель пропонує сторінка «ML-моделі». Після перемикання медіатека описується заново новою моделлю
settings-library-acoustic-extractor-none = Вбудований не потребує завантаження й описує тембр і ритм. Жодної моделі не встановлено, тож перемикатися поки нема на що: завантажте { $model } або виберіть власний файл ваг на сторінці «ML-моделі»
settings-library-watch-over-limit = Вимкнено: ця медіатека займає { $dirs } тек, і кожній потрібне одне файлове спостереження Linux. Це більше, ніж { $limit }, які застосунок бере зі спільного бюджету системи. Перескануйте вручну, щоб внести зміни
settings-storage-vectors-known = { $model }, { $dim } значень на трек. Очищення поверне місце, а щоб мати описи знову, потрібен повний прохід медіатекою
settings-storage-vectors-orphaned = { $dim } значень на трек, від моделі, яку rox не пише. Очищення нічого не забере.
settings-mlmodels-custom-description = { $path }. { $dim } значень на трек, зберігаються під { $id }, тож його вектори ніколи не змішуються з векторами каталогу

## Custom button states

button-state-playback = Відтворення
button-state-playback-playing = Грає
button-state-playback-paused = На паузі
button-state-repeat = Повтор
button-state-repeat-off = Вимк.
button-state-repeat-all = Черга
button-state-repeat-one = Трек
button-state-shuffle = Порядок перемішування
button-state-shuffle-random = Випадково
button-state-shuffle-similar = Схоже
button-state-shuffle-albums = Альбоми
button-state-keep-groupings = Не розділяти групування
button-state-keep-groupings-off = Вимк.
button-state-keep-groupings-on = Увімк.
button-state-shuffling = Перемішування
button-state-shuffling-on = Увімк.
button-state-shuffling-off = Вимк.
button-state-mute = Вимкнути звук
button-state-mute-muted = Без звуку
button-state-mute-unmuted = Зі звуком
button-state-stop-after = Зупинити після треку
button-state-stop-after-armed = Зведено
button-state-stop-after-off = Вимк.
button-state-ab-repeat = Повтор A-B
button-state-ab-repeat-off = Позначок немає
button-state-ab-repeat-a-set = A позначено
button-state-ab-repeat-looping = Повторюється
button-state-continuation = Далі грати
button-state-continuation-off = Вимк.
button-state-continuation-continue = Вниз по списку
button-state-continuation-weighted = Спершу те, що не грало
button-state-stop = Зупинити
button-state-stop-active = Щось завантажено
button-state-stop-idle = Нічого не завантажено
button-state-crossfade = Кросфейд
button-state-crossfade-off = Вимк.
button-state-crossfade-on = Увімк.
button-state-crossfade-albums = Кросфейд усередині альбомів
button-state-crossfade-albums-off = Вимк.
button-state-crossfade-albums-on = Увімк.
button-state-speed = Швидкість
button-state-speed-normal = Звичайна
button-state-speed-changed = Змінена
button-state-speed-at = Вибрана швидкість
button-state-speed-at-inactive = Вимк.
button-state-speed-at-active = Увімк.
button-state-keep-pitch = Зберігати висоту тону
button-state-keep-pitch-off = Вимк.
button-state-keep-pitch-on = Увімк.
button-state-pitch = Висота тону
button-state-pitch-normal = Звичайна
button-state-pitch-changed = Зсунута
button-state-sleep = Таймер сну
button-state-sleep-armed = Зведено
button-state-sleep-off = Вимк.
button-state-eq = Еквалайзер
button-state-eq-on = Увімк.
button-state-eq-off = Вимк.
button-state-exclusive-output = Ексклюзивний вивід
button-state-exclusive-output-on = Увімк.
button-state-exclusive-output-off = Вимк.
button-state-replaygain = ReplayGain
button-state-replaygain-off = Вимк.
button-state-replaygain-track = Трек
button-state-replaygain-album = Альбом

button-state-theme = Тема
button-state-theme-dark = Темна
button-state-theme-light = Світла
button-state-design-mode = Режим дизайну
button-state-design-mode-on = Увімк.
button-state-design-mode-off = Вимк.
button-state-resize-lock = Блокування зміни розміру панелей
button-state-resize-lock-locked = Заблоковано
button-state-resize-lock-unlocked = Розблоковано
button-state-menubar = Смуга меню
button-state-menubar-shown = Показано
button-state-menubar-hidden = Приховано
button-state-decorations = Оформлення ОС
button-state-decorations-on = Увімк.
button-state-decorations-off = Вимк.
button-state-art-theming = Тема пісні
button-state-art-theming-on = Увімк.
button-state-art-theming-off = Вимк.
button-state-quit-to-tray = Лишатися в лотку
button-state-quit-to-tray-on = Увімк.
button-state-quit-to-tray-off = Вимк.
button-state-double-size = Подвійний розмір
button-state-double-size-on = Увімк.
button-state-double-size-off = Вимк.
button-state-seams = Шви панелей
button-state-seams-on = Увімк.
button-state-seams-off = Вимк.
button-state-readings = Читання імен
button-state-readings-on = Увімк.
button-state-readings-off = Вимк.
button-state-scrobbling = Скробл
button-state-scrobbling-on = Увімк.
button-state-scrobbling-off = Вимк.
button-state-discord = Статус у Discord
button-state-discord-on = Увімк.
button-state-discord-off = Вимк.
button-state-broadcast = Трансляція на Icecast
button-state-broadcast-on = Увімк.
button-state-broadcast-off = Вимк.
button-state-capture = Запис пісень
button-state-capture-on = Увімк.
button-state-capture-off = Вимк.
button-state-favourite = Улюблене
button-state-favourite-on = Улюблене
button-state-favourite-half = Улюблене з одного боку
button-state-favourite-off = Не в улюблених
button-state-favourite-none = Нема що позначати
button-state-mini = Міні-розкладка
button-state-mini-mini = Міні
button-state-mini-primary = Основна
button-state-layout = Розкладка
button-state-layout-inactive = Не показана
button-state-layout-active = Показана
button-state-layout-missing = Відсутня
button-state-view = Вигляд/вкладка
button-state-view-inactive = Не показаний
button-state-view-active = Показаний
button-state-watch-folders = Стежити за теками
button-state-watch-folders-on = Увімк.
button-state-watch-folders-off = Вимк.
button-state-post-shader = Шейдер накладки
button-state-post-shader-on = Увімк.
button-state-post-shader-off = Вимк.
button-state-backdrop-shader = Шейдер тла
button-state-backdrop-shader-on = Увімк.
button-state-backdrop-shader-off = Вимк.
button-state-backdrop-all-windows = Тло в усіх вікнах
button-state-backdrop-all-windows-on = Увімк.
button-state-backdrop-all-windows-off = Вимк.
button-state-milkdrop-backdrop = Тло Milkdrop
button-state-milkdrop-backdrop-on = Увімк.
button-state-milkdrop-backdrop-off = Вимк.
button-state-milkdrop-hard-cuts = Різкі переходи Milkdrop
button-state-milkdrop-hard-cuts-on = Увімк.
button-state-milkdrop-hard-cuts-off = Вимк.
button-state-milkdrop-lock = Закріплення пресета Milkdrop
button-state-milkdrop-lock-locked = Закріплено
button-state-milkdrop-lock-unlocked = Не закріплено

## Custom controls panel

# The panel of user-built buttons: its name in the catalog and on its tab,
# and the placeholder a button with no command wears.
panel-catalog-custom-controls = Власні кнопки
panel-title-custom-controls = Власні кнопки
panel-controls-unconfigured = Ще не налаштовано

## Custom button editor

# The panel's settings page: the button list, what each button does, the
# state it follows, and the look it wears in each case of that state.
button-editor-section-buttons = Кнопки
button-editor-section-layout = Розкладка
    .description = Кнопки на смузі, по порядку. Кожна кнопка спершу лежить у лотку нижче, а якщо перетягнути її назад униз, вона зникне зі смуги, але не видалиться.
button-editor-add = Додати кнопку
button-editor-empty = Кнопок ще немає. Додайте одну й виберіть, що вона робить.
button-editor-unnamed = Немає команди
button-editor-action = Команда
    .description = Що робить клацання по цій кнопці.
button-editor-action-none = Виберіть команду
button-editor-action-search = Пошук команд
button-editor-action-empty = Збігів немає
button-editor-layout = Розкладка
    .description = Розкладка, на яку перемикає клацання. Клацання, поки вона показана, повертає до основної розкладки.
button-editor-layout-none = Виберіть розкладку
button-layout-leave = Вийти з { $name }
button-layout-missing = У цьому робочому просторі немає розкладки { $name }
button-layout-unset = Розкладку ще не вибрано
controls-show-as = Показувати як
    .description = Ряд значків або список із назвою та станом у кожному рядку
controls-show-as-list = Список
controls-show-as-row = Ряд
controls-slider-speed = Повзунок швидкості
controls-slider-pitch = Повзунок висоти тону
controls-slider-volume = Повзунок гучності
button-editor-view = Вигляд/вкладка
    .description = Що показує клацання. Спершу шукається вигляд навігації з цією назвою, потім панель у вкладці, шухляді, спливній панелі або слайді.
button-editor-view-none = Виберіть вигляд або вкладку
button-editor-jump-view-description = Вигляд або вкладка, які відкриються перед переходом, щоб трек, що грає, з'явився там. Без вибору переходять усі списки вікна, а решта не змінюється.
button-editor-jump-view-none = Лишити поточний вигляд
button-view-missing = У цьому вікні немає нічого з назвою { $name }
button-editor-speed = Швидкість
    .description = Швидкість відтворення після клацання.
button-editor-speed-none = Виберіть швидкість
button-editor-plugin-action = Дія плагіна
    .description = Яку дію плагіна виконує клацання. Дія для треку застосовується до треку, що грає
button-editor-plugin-action-none = Виберіть дію
plugin-button-label = { $plugin }: { $action }
plugin-button-missing = Жоден запущений плагін не пропонує { $name }
plugin-button-needs-track = Для «{ $action }» має грати трек цього плагіна
button-editor-state = Стежить за
    .description = Стан програвача, за яким ідуть значок, колір і підказка цієї кнопки.
button-editor-state-none = Нічого
button-editor-case-always = Завжди
button-editor-preview = Попередній перегляд
button-editor-icon = Значок
button-editor-color = Колір
button-editor-tip = Підказка
button-editor-tip-placeholder = Що показати при наведенні

## Dock chrome
dock-empty-tab = Порожня вкладка
dock-unnamed = Без назви
dock-tiles = Плитки
dock-zoom-in = Наблизити
dock-zoom-out = Віддалити
dock-collapse = Згорнути
dock-expand = Розгорнути

## Shader picker notes
shader-note-empty = Виберіть приклад для початку або вкажіть rox файл .wgsl із фрагментною стадією, що визначає fs_user(uv)
shader-note-missing = { $name } більше немає серед шейдерів цього робочого простору, тож нічого не малюється. Виберіть тут щось інше, і ця панель дістане власне джерело.
shader-note-shared = Спільний для всього робочого простору. Правка оновить кожну поверхню, яка його бере.
shader-note-file = { $path }. Ваші збереження перезавантажуються, поки шейдер малює, а джерело зберігається всередині розкладок і наборів, тож він працює й на машині, де цього файлу ніколи не було.
shader-note-custom = Це джерело зберігається всередині своєї розкладки чи набору, файлу за ним немає. Редагувати як файл випише його назовні й підхопить ваші збереження.

## Panel pages and shared sides
panel-page-layout = Розкладка
panel-page-view = Вигляд
panel-page-content = Вміст
panel-page-source = Джерело
panel-page-bindings = Прив'язки
panel-page-emitters = Емітери
panel-page-forces = Сили
panel-page-scene = Сцена
side-left = Ліворуч
side-right = Праворуч
genre-face-mosaic = Мозаїка
genre-face-tinted = Тонована
genre-face-gradient = Градієнт
genre-face-color = Колір

## Library panel
panel-title-library = Медіатека
library-play = Відтворити
library-play-album = Відтворити альбом
library-play-group = Відтворити групу
library-play-tracks = Відтворити треки: { $count }
library-play-similar = Відтворити схоже
library-filter-by-album = Фільтрувати за альбомом
library-filter-by-artist = Фільтрувати за виконавцем
library-jump-to-playing = Перейти до того, що грає
library-menu-display = Показ
library-collapse-all = Згорнути все
library-expand-all = Розгорнути все
library-disc = Диск { $number }
album-page-missing = Немає в бібліотеці
album-page-no-album = Без альбому
album-page-shuffle = Перемішати
genre-page-years-all = Показати всі роки
genre-page-years = з { $from } по { $to }
genre-page-through-years = Відтворити за роками
genre-page-undated = Треків без року: { $count }
genre-page-more = Показати більше
genre-page-fewer = Показати менше
genre-page-related = Схожі жанри
genre-page-empty = У медіатеці немає треків цього жанру.
genre-page-queue-some = Додати в чергу { $count } з { $total }
library-empty-title = Відкрийте музичну теку
library-empty-note = Вона потрапить у медіатеку при скануванні (flac, mp3, ogg, opus, m4a, aac, wav, aiff, wv, ape, mpc)
library-empty-found-nothing = У теках медіатеки музики не знайшлося. Натисніть, щоб додати іншу теку
library-unopened-title = Не вдалося відкрити бібліотеку
library-unopened-reason = Причина: { $reason }
library-unopened-note = Перезапустіть rox, щоб спробувати ще раз. Помилку записано й у журнал
library-selection-empty = Нічого не вибрано
library-selection-empty-note = Виберіть альбом, виконавця або жанр, щоб побачити тут їхні треки
library-wait-loading = Завантаження медіатеки
library-wait-listing = Пошук музичних файлів
library-wait-reading = Прочитано файлів: { $done } з { $total }
library-wait-stopping = Зупинення сканування
library-headers = Заголовки
    .description = Заголовки над кожною групою треків; сортування переставляє групи цілими
library-group-by = Групувати за
    .description = За чим заголовки групують треки
library-header-row = Рядок заголовка
    .description = Що показують однорядкові заголовки, зліва направо; проміжок або роздільник ділить боки
library-header-lines = Рядки заголовка
    .description = Рядки блока, згори вниз; порожній рядок випадає
library-follow-description = Прокручувати до рядка, що грає, щоразу коли змінюється трек
library-select-description = Виділяти рядок, що грає, і прокручувати до нього щоразу коли змінюється трек. Одразу після того як ви прокрутили список, лише виділяти
library-resume-description = Прокручувати назад до рядка, що грає, коли ви перестали гортати
library-smooth-description = Плавно ковзати до рядка замість стрибка
library-columns = Стовпці
    .description = Які стовпці показані; перетягніть заголовки в панелі, щоб змінити їхній порядок і ширину
column-group-basics = Основне
column-group-sort-names = Імена для сортування
column-group-release = Реліз
column-group-classical = Класика
column-group-credits = Учасники
column-group-file = Файл
column-group-stats = Статистика
column-group-online = Онлайн
column-group-custom = Інші теги
column-group-count = { $group } ({ $on }/{ $total })
library-column-headers = Заголовки стовпців
    .description = Рядок заголовків над списком, за якими сортують; приховайте його, і стовпці збережуть порядок та ширину
library-column-rename = Перейменувати...
library-column-rename-reset = Скинути назву
library-column-rename-name = Заголовок
library-column-rename-note = Показується замість вбудованого заголовка; порожнє поле повертає його, а один пробіл лишає заголовок порожнім
library-column-rename-window-title = rox - Перейменувати: { $column }
library-column-fill = Заповнювати ширину
library-sort-on-click = Сортування кліком
    .description = Сортує кліком будь-де в заголовку, а не на його значку; щоб переставити стовпець, потрібні Alt і перетягування
library-group-search-results = Групувати результати пошуку
    .description = Зберігає поточні заголовки груп під час пошуку; вимкніть, щоб показувати знайдені треки плоским списком
library-compact-plays = Компактні прослуховування
    .description = Стовпець прослуховувань як маленьке число з рискою поруч
source-icon = Значок джерела
    .description = Показувати після назви значок плагіна або сервера, з якого взято трек. Локальні файли значка не мають
library-line-height = Висота рядка
    .description = Один рядок заголовка; блок і його обкладинка ростуть разом із ним, незалежно від рядків треків
library-text-size = Розмір тексту
    .description = Текст рядків заголовка, незалежно від висоти рядка, тож обкладинка росте сама
library-flush-background = Урівень із тлом
    .description = Показувати заголовки на тлі списку замість піднятого відтінку; тема пісні змінює їх разом
library-gap-above = Проміжок згори
    .description = Відрізаний від верху блока; крізь нього видно список, а рядки стискаються, щоб влізти
library-gap-below = Проміжок знизу
    .description = Те саме під блоком, перед його треками
library-section-rows = Рядки
library-row-height = Висота рядка
    .description = Рядки треків; текст іде за ними, і обидва масштабуються зі шрифтом застосунку
library-row-spacing = Інтервал рядків
    .description = Додаткова висота, яку добирає кожен рядок; вільніше, без збільшення тексту
library-stripes = Смуги через рядок
    .description = Тонувати кожен другий рядок треку, щоб довгий список читався
library-row-borders = Лінії рядків
    .description = Волосяна лінія під кожним рядком треку
library-art-description = Плитка розгорнутих заголовків: обкладинка, портрет виконавця або обличчя жанру. Вона заввишки із заголовок, тож її розмір задають рядки заголовка на сторінці Розкладка та висота рядка
library-art-rounding = Заокруглення обкладинки
    .description = Заокруглити кути обкладинки
library-art-position = Розташування обкладинки
    .description = З якого боку блока розміщується плитка розгорнутих заголовків
library-art-margin = Відступ обкладинки
    .description = Втиснути плитку заввишки з рядки заголовка; їхню висоту задає висота рядка
library-circular-portraits = Круглі портрети
    .description = При групуванні за виконавцем заокруглювати плитки до повного кола стіни, а не за регулятором заокруглення
library-genre-face = Обличчя жанру
    .description = При групуванні за жанром - що показує плитка: обкладинки, обкладинки, залиті кольором жанру, або кольорову картку під його геометрією
library-preset-compact = Компактний
library-preset-showcase = Вітрина
library-preset-dj = DJ
library-preset-tagging = Теги
library-preset-audiophile = Аудіофіл

## Stations panel

stations-title = Радіостанції
stations-play = Відтворити
stations-play-count = Відтворити станції: { $count }
stations-remove = Вилучити
stations-remove-count = Вилучити станції: { $count }
stations-remove-title = { $count ->
    [one] Вилучити { $count } станцію?
    [few] Вилучити { $count } станції?
    [many] Вилучити { $count } станцій?
   *[other] Вилучити { $count } станції?
}
stations-remove-body = { $count ->
    [one] Станція зникає з медіатеки, доки ви знову не додасте її адресу.
    [few] Станції зникають з медіатеки, доки ви знову не додасте їхні адреси.
    [many] Станції зникають з медіатеки, доки ви знову не додасте їхні адреси.
   *[other] Станції зникають з медіатеки, доки ви знову не додасте їхні адреси.
}
stations-find = Знайти станції...
stations-manage = Керування станціями...
stations-import = Імпортувати станції...
stations-import-empty = У цьому файлі немає жодного URL потоку
stations-not-a-stream = Станції відтворюються через http або https; це не URL потоку
stations-checking = Перевірка потоку
stations-is-hls = Це список сегментів HLS; rox грає один неперервний потік
stations-is-a-playlist = Це список станцій; відкрийте його через Імпортувати станції
stations-not-audio = Цей URL відповідає { $kind }, а не аудіо
stations-added-unchecked = Додано без перевірки: потік не відповів ({ $reason })
stations-empty-title = Станцій ще немає
stations-empty = Знайдіть станцію в каталозі або ведіть свій список у налаштуваннях.
stations-on-air = В ефірі
stations-clocks = Час на цьому треку і на цій станції
stations-homepage = Відкрити сайт
stations-copy-url = Копіювати URL потоку
stations-copy-url-count = Копіювати URL потоків: { $count }

## Station directory

directory-window-title = Каталог радіостанцій
directory-placeholder = Знайти станції на radio-browser.info
directory-search = Шукати в каталозі
directory-add = Додати
directory-add-play = Додати і відтворити
directory-added = Вже серед ваших станцій
directory-searching = Пошук на radio-browser.info
directory-none = На radio-browser.info нічого не знайдено за запитом «{ $text }»
directory-failed = radio-browser.info не відповів: { $reason }
directory-bitrate = { $kbps } кбіт/с

## Album grid panel
panel-title-album-grid = Сітка альбомів
grid-menu-scroll = Прокручування
order-key-artist = Виконавець
order-key-album = Альбом
order-key-track-number = Номер треку
order-key-release-date = Дата виходу
order-key-added = Дата додавання
order-key-last-played = Останнє прослуховування
order-key-modified = Дата змінення
order-key-intake = Дата надходження
order-key-plays = Прослуховування
order-key-rating = Оцінка
order-key-length = Тривалість
order-key-tracks = Треки
order-key-albums = Альбоми
order-key-file-name = Назва файлу
order-then = { $first }, потім { $second }
order-section = Сортування
order-sort-by = Сортувати за
    .description = Порядок, у якому панель показує елементи; під заголовками це порядок груп
order-sort-groups-by = Сортувати групи за
order-sort-tracks-by = Сортувати треки за
order-first-in-list = Перші у списку
order-settings = Налаштування сортування
order-reset = Скинути сортування
order-turn-tip = Обернути порядок
order-pick-tip = Вибрати сортування
order-saved = Збережені сортування
order-as-listed = Як у списку
order-fields = Поля
order-apply-note = «Застосувати до всіх» у Налаштування > Медіатека записує сортування в кожну панель з таким самим списком, як у цієї, разом із цією. Запис робиться один раз, і далі кожна панель має власне сортування.
order-kind-tracks = Треки
order-kind-albums = Альбоми
order-kind-artists = Виконавці
order-kind-genres = Жанри
order-kind-years = Роки
order-kind-original-years = Роки оригіналу
order-kind-composers = Композитори
order-kind-release-type = Типи релізів
order-kind-label = Лейбли
order-kind-media = Носії
order-kind-release-country = Країни випуску
order-kind-work = Твори
order-kind-grouping = Групування
order-kind-conductor = Диригенти
order-kind-lyricist = Автори текстів
order-kind-arranger = Аранжувальники
order-kind-remixer = Реміксери
order-saved-intro = Збережене тут сортування з'являється в усіх списках сортування свого виду. Панель, яка його бере, зберігає власну копію, тому зміна чи видалення збереженого сортування не змінює жодної панелі. Сортування вручну кожна панель, відсортована за ним, читає звідси, тому зміну видно в усіх.
order-saved-none = Немає збережених сортувань
order-new = Нове сортування
order-editing = Змінення: { $name }
order-start-from = Взяти за основу
order-unused = Не використовуються
order-ascending = За зростанням
order-descending = За спаданням
order-name = Назва
order-apply-all = Застосувати до всіх
order-apply-title = Застосувати «{ $order }» до всіх?
order-apply-body = Сортування буде записано в кожну панель, яка має список цього виду, зокрема у збережених розкладках. Панель «Медіатека» зберігає сортування для кожного виду списку, який може показати, тому його отримає кожна така панель. Попередні сортування цих панелей для цього виду не збережуться.
order-apply-kind = Список: { $kind }
order-apply-open = Панелей на екрані: { $count }
order-apply-stored = Панелей у невідкритих розкладках: { $count }
order-apply-none = Ні на екрані, ні в розкладках немає панелі зі списком цього виду
order-delete-body = Це видалить збережене сортування, а всі панелі лишаться як є.
order-delete-by-hand-body = Це видалить сортування та імена в ньому. Кожна панель, відсортована за ним, повернеться до сортування за ім'ям.
order-by-hand = Вручну
order-by-fields = За полями
order-by-hand-names = { $count ->
    [one] { $count } ім'я
    [few] { $count } імені
    [many] { $count } імен
   *[other] { $count } імені
}
order-by-hand-intro = Відсортуйте панель «Виконавці» за цим сортуванням, потім перетягніть виконавця на іншого, щоб поставити його на це місце. Виконавці без місця йдуть слідом за ім'ям.
order-by-hand-hint = Перетягніть виконавця на іншого, щоб поставити його на це місце
order-by-hand-missing = Немає в медіатеці
order-by-hand-take-out = Прибрати з «{ $order }»
order-button = Кнопка сортування
    .description = Показувати кнопку сортування в шапці панелі; сортування діє в будь-якому разі
grid-letter-rail = Смуга переходу
    .description = Ініціали, роки або зірки вздовж краю стіни, залежно від сортування; клік переходить до початку позначки
grid-vertical-scroll = Вертикальне прокручування
grid-horizontal-scroll = Горизонтальне прокручування
grid-jump-to-playing = Перейти до того, що грає
grid-library-empty = Медіатека порожня
grid-play-albums = Відтворити альбоми: { $count }
grid-vertical-layout = Вертикальна розкладка
    .description = Гортати стіну вгору й вниз, рядами по ширині; вимкнено гортає її ліворуч і праворуч, стовпцями по висоті
grid-follow-description = Прокручувати до альбому, що грає, щоразу коли змінюється трек
grid-select-description = Виділяти альбом, що грає, і прокручувати до нього щоразу коли змінюється трек, щоб список, який стежить за виділенням, показував його. Одразу після того як ви прокрутили сітку, лише виділяти
grid-resume-description = Ковзати назад до альбому, що грає, коли ви перестали гортати
grid-smooth-description = Плавно ковзати до альбому замість стрибка
grid-section-dimming = Притлумлення
grid-section-tiles = Плитки
grid-dim-while-playing = Тьмяніти під час відтворення
    .description = Пригасити кожну обкладинку, крім альбому, що грає; наведення повертає плитці світло
grid-dim-amount = Сила притлумлення
    .description = Наскільки гаснуть інші обкладинки; 100% ховає їх
grid-desaturate = Знебарвлювати під час відтворення
    .description = Злити колір з кожної обкладинки, крім альбому, що грає; наведення повертає плитці колір
grid-animated = Відтворює анімовану обкладинку альбому під вказівником або вибраного альбому з його папки, наприклад cover.gif, cover.webp або cover.mp4
grid-always = Завжди
    .description = Тримати обкладинки притлумленими, навіть коли нічого не грає; на повну показується лише плитка під курсором
grid-show-titles = Показувати назви
    .description = Друкувати альбом і виконавця під кожною обкладинкою, а не лише при наведенні
grid-source-icon-description = Показувати після назви значок плагіна або сервера, з якого взято альбом. Локальні альбоми й альбоми з кількох джерел значка не мають
grid-title-alignment = Вирівнювання назв
    .description = Вирівняти підписи під їхніми обкладинками
grid-tile-size = Розмір плитки
    .description = Найдовший бік плиток з обкладинками; стовпці ділять ширину панелі порівну
grid-gap = Проміжок
    .description = Місце між обкладинками; нуль пакує їх впритул
grid-art-rounding-description = Заокруглити кути кожної обкладинки; 100% - це коло
grid-preset-spotlight = Прожектор
grid-preset-compact = Компактно
grid-preset-browse = Огляд
grid-preset-shelf = Полиця
grid-preset-new-arrivals = Новинки

## Settings: sidebar pages
settings-window-title = rox - Налаштування
settings-page-appearance = Оформлення
settings-page-application = Застосунок
settings-page-audio = Звук
settings-page-integrations = Інтеграції
settings-page-keymap = Клавіші
settings-page-layout = Розкладка
settings-page-library = Медіатека
settings-page-mcp = MCP
settings-page-playback = Відтворення
settings-page-plugins = Плагіни
settings-page-providers = Постачальники
settings-page-radio = Радіо
settings-page-renderers = Рендерери
settings-page-shader = Шейдер
settings-page-storage = Сховище
settings-page-workspace = Робочий простір

## Settings: appearance
settings-appearance-backdrop-all-windows = Усі вікна
    .description = Підкладати тло й під дочірні вікна: налаштування, редактори, діалоги, відділені панелі. Вимкнено лишає тло й прозорість вікнам робочого простору
settings-appearance-backdrop-strength = Сила тла
    .description = Наскільки сильно тло з обкладинки проступає за ними
settings-appearance-milkdrop-beat-sensitivity = Чутливість до біту
    .description = Наскільки охоче projectM вважає щось бітом. Тихому міксу треба більше, ніж гучному
settings-appearance-milkdrop-color = Кольори
    .description = Пресет лишає кольори файлу. Палітра перефарбовує їх в акцент і підсвітку теми, а з темою за треком ще й у кольори обкладинки. Обкладинка перефарбовує їх у кольори обкладинки, що грає, незалежно від теми за треком
settings-appearance-milkdrop-duration = Тривалість пресету
    .description = Скільки тримається пресет, перш ніж прийде наступний
settings-appearance-milkdrop-enabled = Тло Milkdrop
    .description = Крутити візуалізацію Milkdrop позаду всього застосунку, поки грає музика
settings-appearance-milkdrop-error-title = Тло Milkdrop не змогло запуститися
settings-appearance-milkdrop-fade-duration = Тривалість згасання
    .description = Скільки триває згасання: на виході при паузі чи зупинці та на вході при відтворенні
settings-appearance-milkdrop-flip-horizontal = Віддзеркалити по горизонталі
    .description = Дзеркалить візуал зліва направо
settings-appearance-milkdrop-flip-vertical = Віддзеркалити по вертикалі
    .description = Дзеркалить візуал згори донизу
settings-appearance-milkdrop-fps = Гранична частота кадрів
    .description = До чого прагне потік малювання. 30 удвічі зменшує ціну зворотного читання кожного кадру, а розмитому тлу рідко треба більше
settings-appearance-milkdrop-ground = Тло
    .description = Тема кладе картинку на тло теми, а на світлій темі друкує, як фарбою. Темне лишає темне тло пресета за будь-якої теми
settings-appearance-milkdrop-hard-cuts = Різкі переходи
    .description = Досить гучний біт одразу перемикає на наступний пресет
settings-appearance-milkdrop-idle = У простої
    .description = Що робить візуалізація, поки відтворення на паузі або зупинене. Тримати залишає останній кадр за застосунком. Згасати зводить його до фону обкладинки й повертає при відтворенні
settings-appearance-milkdrop-locked = Закріпити пресет
    .description = Лишатися на поточному пресеті між треками й перезапусками
settings-appearance-milkdrop-preset = Пресет
    .description = Який пресет показує тло. Працює без відтворення й повертається після перезапуску
settings-appearance-milkdrop-rotation = Ротація
    .description = Які пресети перебирають «Далі», «Назад» і зміна за таймером
settings-appearance-milkdrop-scale = Масштаб рендеру
    .description = Яку частку роздільності вікна рендерить візуалізація. Менше коштує дешевше; такому м'якому тлу рідко треба більше
settings-appearance-milkdrop-strength = Сила
    .description = Наскільки далеко візуалізація проступає поверх розмитої обкладинки
settings-appearance-renderer-all-windows = Усі вікна
    .description = Малювати й за відділеними панелями, налаштуваннями та діалогами. Кожне вікно запускає власну копію рендерера, і кожна коштує стільки ж, скільки перша
settings-appearance-renderer-enabled = Тло рендерера
    .description = Нехай рендерер малює позаду всього застосунку. Поки тло видно, вікно перемальовує кожен кадр, як із тлом Milkdrop
settings-appearance-renderer-renderer = Рендерер
    .description = Програма, яка малює тло
settings-appearance-renderer-strength = Сила
    .description = Наскільки сильно картинка рендерера перекриває тло з обкладинкою
settings-appearance-border = Рамка
    .description = Лінія по краю кожної панелі, кольором ролі Рамка; сторона на нулі не малюється
settings-appearance-chrome-side = Сторона кнопок вікна
    .description = З якого краю власного заголовка rox стоять кнопки; малюється там, де композитор не оформлює вікно, і на дочірніх вікнах без рамки
settings-appearance-chrome-side-left = Ліворуч
settings-appearance-chrome-side-right = Праворуч
settings-appearance-chrome-style = Стиль кнопок вікна
    .description = Як малюються кнопки на власному заголовку rox; малюється там, де композитор не оформлює вікно, і на дочірніх вікнах без рамки
settings-appearance-cjk-fonts-note = Для японського, китайського й корейського тексту у вашій бібліотеці по черзі перебираються всі встановлені шрифти. Через це прокручування гальмує, а текст малюється запасним шрифтом. Установіть статичні шрифти Noto Sans CJK: noto-fonts-cjk-sans-static у NixOS, google-noto-sans-cjk-fonts у Fedora, noto-fonts-cjk в Arch, fonts-noto-cjk у Debian.
settings-appearance-cjk-fonts-title = Немає шрифту CJK звичайної товщини
settings-appearance-colors-locked-note = Тема пісні увімкнена, тож ці кольори задає трек, що грає, і експорт зберігає саме їх. Вимкніть її вище, щоб редагувати
settings-appearance-design-mode = Режим дизайну
    .description = Додавати, переміщати й прибирати панелі у вікні. Вимкнено замикає розкладку; сторінка Розкладка усе одно її править
    .keywords = правка розкладка перестановка блокування
settings-appearance-font = Шрифт
    .description = Гарнітура для всього застосунку; панелі можуть перекрити її у власних налаштуваннях
settings-appearance-display-font = Шрифт заголовків
    .description = Гарнітура для великих заголовків і чисел, як у Хронології
    .keywords = гарнітура шрифт текст
settings-appearance-font-size = Розмір шрифту
    .description = Базовий розмір тексту, від якого масштабується текст кожної панелі; елементи й значки тримають свій розмір
settings-appearance-hide-menubar = Ховати смугу меню
    .description = Ховати смугу меню й показувати її над доком, поки затиснуто Alt. Подвійне натискання Alt лишає її на екрані
settings-appearance-library-totals = Підсумки медіатеки
    .description = Що смуга меню показує про медіатеку. Це можна змінити й правим клацанням по числу
settings-appearance-inverse-from-dark = Інверсія з темної теми
settings-appearance-inverse-from-light = Інверсія зі світлої теми
settings-appearance-keep-theme = Тримати тему
    .description = Тримати активну тему, навіть коли яскравість обкладинки її перекинула б; тема пісні все одно тонує колір
settings-appearance-margin = Зовнішній відступ
    .description = Підтягнути кожну панель усередину її комірки; панель може перекрити це у власних налаштуваннях
settings-appearance-os-decorations = Оформлення ОС
    .description = Заголовок вікна й рамки ОС на головних вікнах; вимкнено покладається на кнопки вікна й панелі з якорем перетягування
settings-appearance-window-background = Фон вікна
    .description = Що є за тлом і поверхнями: колір теми, стільниця або розмита стільниця. Наскільки її видно, вирішують непрозорість поверхні та сила тла. Там, де система не вміє розмивати, матовий виглядає як прозорий
settings-appearance-window-background-clear = Прозорий
settings-appearance-window-background-frosted = Матовий
settings-appearance-window-background-solid = Суцільний
settings-appearance-window-rounding = Заокруглення вікон
    .description = Заокруглити кути всіх вікон, рамку яких малює rox; кути біля краю екрана лишаються прямими
settings-appearance-toast-place = Розташування сповіщень
    .description = Де у вікні з’являються повідомлення rox
settings-appearance-bare-child-windows = Дочірні вікна без рамки
    .description = З вимкненим Оформленням ОС налаштування, редактори й винесені панелі теж втрачають рамку ОС і малюють власний заголовок rox; Рамка зміни розміру діє й на них
settings-appearance-child-titlebar = Заголовок дочірніх вікон
    .description = Заголовок, який rox малює на дочірніх вікнах без рамки; вимкнено, довкола них нічого не лишається, а закриває їх комбінація «Закрити вікно»
settings-appearance-padding = Внутрішній відступ
    .description = Місце всередині краю кожної панелі, лишається в її власному тлі
settings-appearance-palette-export = Експорт
settings-appearance-palette-import = Імпорт
settings-appearance-panel-seams = Шви панелей
    .description = Волосяна лінія між плитками панелей; вимкнено лишає межі для зміни розміру невидимими, але їх усе одно можна тягнути
settings-appearance-resize-border = Рамка зміни розміру
    .description = Зміна розміру головних вікон перетягуванням за краї; діє лише з вимкненим Оформленням ОС, а якщо це вимкнути, лишаються прилипання і Win+стрілки
settings-appearance-rounding = Заокруглення
    .description = Заокруглити кути кожної панелі в тло
settings-group-album-art = Обкладинка альбому
settings-group-edges = Краї та відступи
settings-group-sliders = Повзунки
settings-group-presets = Пресети
settings-group-beat = Реакція на біт
settings-group-performance = Продуктивність
settings-group-look = Вигляд
settings-group-device = Пристрій
settings-group-format = Формат
settings-group-updates = Оновлення
settings-appearance-section-colors = Кольори
settings-appearance-section-frame = Рамка
settings-appearance-section-interface = Інтерфейс
settings-appearance-section-window = Вікно
settings-appearance-section-milkdrop = Тло Milkdrop
settings-appearance-section-renderer = Тло рендерера
settings-appearance-section-theming = Теми
settings-appearance-section-transparency = Прозорість
settings-appearance-section-typography = Типографіка
settings-appearance-slider-knob = Бігунок повзунка
    .description = Ручка для перетягування на кожному повзунку; без неї значення показує лише заповнена доріжка
settings-appearance-slider-rounding = Заокруглення повзунків
    .description = Заокруглити кути доріжки та бігунка кожного повзунка; 0 робить їх квадратними
settings-appearance-song-theming = Тема пісні
    .description = Тонувати палітру й підкладати тло під вікна обкладинкою треку, що грає
settings-appearance-song-tint = Відтінок пісні
    .description = Куди сягає колір обкладинки, коли тема пісні ввімкнена: уся палітра або легкий зсув поверхонь і рамок з акцентом у кольорі обкладинки, за якого текст лишається як в оформленні
settings-appearance-song-tint-palette = Уся палітра
settings-appearance-song-tint-surfaces = Поверхні й акцент
settings-appearance-surface-opacity = Непрозорість поверхні
    .description = Наскільки непрозорими читаються поверхні застосунку над тлом. Другорядні вікна, як-от Налаштування, зберігають щонайменше 75 %, як і прихована смуга меню, поки її показано
settings-appearance-theme = Тема
    .description = Палітра, якою малює застосунок, і та, яку править редактор кольорів нижче; Системна йде за світлим чи темним налаштуванням ОС
settings-appearance-theme-dark = Темна
settings-appearance-theme-light = Світла
settings-appearance-theme-system = Системна
settings-appearance-ui-scale = Масштаб інтерфейсу
    .description = Наскільки великим малюється все в головних вікнах, разом із текстом і меню. «Як у просторі» бере розмір, заданий робочим простором; налаштування, редактори та інші вікна лишаються на 100%
settings-appearance-ui-scale-workspace = Як у просторі
settings-appearance-default-ui-scale = Масштаб інтерфейсу робочого простору
    .description = Розмір, який задає цей робочий простір. Він зберігається й експортується разом із ним і діє, поки для масштабу інтерфейсу вибрано «Як у просторі»
settings-appearance-workspace-icons = Значки робочого простору
    .description = Малювати значки, які робочий простір приносить замість вбудованих; вимкнено лишає вбудовані значки всюди

## Palette roles

# The colour roles a palette is made of, named in the Appearance page's
# grid, the panel colour overrides and every colour picker, with the
# groups the grid heads them with. Keyed by the role's saved name.
palette-group-core = Основні
palette-group-surfaces = Поверхні
palette-group-tints = Відтінки
palette-group-ink = Передній план
palette-role-accent = Акцент
palette-role-accent-hover = Акцент при наведенні
palette-role-highlight = Підсвітка
palette-role-border = Рамка
palette-role-border-light = Світла рамка
palette-role-text-bright = Яскравий текст
palette-role-text-on-accent = Текст на акценті
palette-role-bg-root = Тло
palette-role-bg-panel = Панель
palette-role-bg-elevated = Піднятий
palette-role-bg-header = Заголовок
palette-role-bg-menubar = Смуга меню
palette-role-bg-menu = Меню
palette-role-bg-control = Елемент керування
palette-role-bg-menu-hover = Меню при наведенні
palette-role-bg-control-active = Активний елемент
palette-role-bg-control-hover = Елемент при наведенні
palette-role-bg-input = Поле введення
palette-role-bg-toolbar = Панель інструментів
palette-role-text = Текст
palette-role-text-secondary = Вторинний
palette-role-text-dim = Приглушений
palette-role-text-muted = Тьмяний
palette-role-text-faint = Блідий
palette-role-gridline = Лінія сітки

## Settings: application
settings-application-refresh-shipped-workspaces = Оновлювати вбудовані робочі простори
    .description = Коли rox оновлюється, вигляд із вбудованого робочого простору отримує нову версію всього, чого ви не змінювали: макетів, кольорів, налаштувань, шейдерів і файлів. Змінене вами лишається, а розміри вікон не змінюються
settings-application-check-updates = Перевіряти оновлення
    .description = Раз на день при запуску rox шукати новіший випуск rox і новіші версії того, що встановлено з додатків; вікно Про програму перевіряє зараз у будь-якому разі
settings-application-prerelease-updates = Пропонувати кандидати у випуски
    .description = Пропонувати й кандидати у випуски, попередні збірки, що виходять перед випуском для перевірки; збірка-кандидат бачить наступну у будь-якому разі
settings-application-download-updates = Завантажувати оновлення
    .description = Коли перевірка знаходить новіший випуск, завантажити й підготувати його у фоні; наступний запуск його застосує
settings-application-enable-ai = Увімкнути функції ШІ
    .description = Дозволити інструментам ШІ говорити з rox: додає підтримку MCP і завантаження моделей ML, а їхні сторінки з'являються на бічній панелі.
settings-application-enable-ctl = Увімкнути rox ctl
    .description = Відповідати на rox ctl, інструмент розробника для керування запущеним rox із термінала. Він перевіряє це на кожній команді, тож поки вимкнено, кожна команда дістає відмову з поясненням
settings-application-lock-panel-resize = Заблокувати зміну розміру панелей
    .description = Розділювачі панелей рухаються лише в Режимі дизайну, тож перетягування біля шва не зрушить готову розкладку
settings-application-menu-entry = Пункт у меню програм
    .description = Ярлик запуску й прив'язки файлів для цього AppImage, які завжди вказують туди, де зараз лежить файл
settings-application-portable-copying = Копіюємо дані
settings-application-portable-mode = Портативний режим
    .description = Тримати налаштування, медіатеку й кеші в теці rox-data поруч із виконуваним файлом, щоб програвач переїжджав разом зі своїми даними. Вимкнення повертає системну теку й лишає rox-data на місці
settings-application-portable-not-writable = Тека застосунку недоступна для запису
settings-application-portable-restart-note = Застосується при наступному запуску; цей сеанс лишається на поточній теці
settings-application-remain-in-tray = Лишатися в лотку
    .description = Не спиняти музику, коли закрито останнє вікно; значок у лотку (док на macOS) - шлях назад
settings-application-remain-in-tray-unavailable = Ця стільниця зараз не показує значків у лотку, тож закриття останнього вікна завершить rox
settings-application-mini-on-top = Міні-плеєр поверх вікон
    .description = Тримати вікно поверх інших, поки воно на міні-розкладці. Це те саме закріплення, що його там ставить кнопка закріплення в керуванні вікном
settings-application-track-notifications = Сповіщення про треки
    .description = Показувати сповіщення з назвою, виконавцем і обкладинкою, коли починається новий трек. Поки вікно rox у фокусі, сповіщення не з'являються
settings-application-track-notifications-blocked = Сповіщення rox вимкнено в системних налаштуваннях, тому вони не з'являться, доки ви не дозволите їх там
settings-application-section-ai = ШІ
settings-application-section-control-socket = Керувальний сокет
settings-application-section-data = Дані
settings-application-section-desktop = Робочий стіл
settings-application-section-startup = Запуск
settings-application-section-search = Пошук
settings-application-section-window = Вікно
settings-application-socket-path = Шлях до сокета
    .description = Машинний інтерфейс rox, поки він працює: JSON-RPC через локальний сокет, прив'язаний до цієї теки даних. Проксі rox-mcp обслуговує через нього клієнтів MCP

## Settings: audio
settings-audio-broadcast-bitrate = Бітрейт
    .description = Скільки кодувальник MP3 витрачає на секунду потоку
settings-audio-broadcast-enable = Транслювати на Icecast
    .description = Надсилати те, що грає rox, на сервер icecast як клієнт-джерело, кодуючи в MP3. Точка монтування, слухачі й мережевий бік належать icecast; rox лише під'єднується назовні, а недоступний сервер ніколи не чіпає локальне відтворення
settings-audio-broadcast-host-placeholder = хост icecast
settings-audio-broadcast-login = Вхід джерела
    .description = Облікові дані джерела icecast, користувач і пароль, які називає його конфіг
settings-audio-broadcast-mount = Точка монтування
    .description = Точка, на яку налаштовуються слухачі, і назва потоку, яку вона оголошує
settings-audio-broadcast-name-placeholder = Назва потоку
settings-audio-broadcast-password-placeholder = Пароль джерела
settings-audio-broadcast-server = Сервер
    .description = Хост і порт сервера icecast
settings-audio-broadcast-tls = Шифроване з'єднання
    .description = Надсилає вхід джерела й потік через TLS. На цьому порту icecast має приймати TLS, а сертифікат має відповідати хосту й бути виданим публічним центром сертифікації, інакше rox не під'єднається. Якщо вимкнено, вхід і потік передаються без шифрування
settings-audio-broadcast-user-placeholder = source
settings-audio-crossfade = Кросфейд
    .description = Як довго трек накладається на наступний. Згасання потрібне саме для перемішування й перемикань, тож власні межі альбому лишаються недоторканими, поки рядок нижче не скаже інакше. Нуль вимикає це
    .keywords = без пауз накладання перехід згасання
settings-audio-equalizer-note = Десять октавних смуг на виході. Відкривається у власному вікні, бо з ним працюють під музику, а не налаштовують один раз
settings-audio-exclusive-mode = Ексклюзивний режим
    .description = Забрати пристрій під сам лише rox і пустити його на власній частоті файлу там, де залізо це приймає; вимкнено ділить системний мікшер з усім іншим на робочому столі
settings-audio-fade-inside-albums = Згасання всередині альбомів
    .description = Накладати й треки, що належать одному запису. Вимкнено лишає власні склейки запису точно такими, як їх зведено, а саме там безперервність між треками важить найбільше
settings-audio-open-equalizer = Відкрити еквалайзер
settings-audio-output-buffer = Буфер
    .description = Скільки звуку карта тримає за раз. Коротший реагує швидше й раніше тріщить на завантаженій машині; довший безпечніший і лінивіший
settings-audio-output-buffer-default = Типовий (10 мс)
settings-audio-output-device = Пристрій
    .description-default = Системний типовий іде за тим, що виставлено на робочому столі
    .description-linux = Ексклюзивний забирає карту просто з ядра, тож у списку звукові карти, а не виходи робочого столу. Bluetooth та інші пристрої звукового сервера не мають карти, яку можна забрати, і показуються лише з вимкненим ексклюзивним режимом
    .description-other = Ексклюзивний забирає пристрій під сам лише rox, тож ніщо інше на робочому столі не звучатиме крізь нього, поки режим не вимкнути
settings-audio-output-device-system-default = Системний типовий
settings-audio-output-experimental-badge = Експериментальне
settings-audio-output-experimental-tooltip = Ексклюзивний бекенд для цієї платформи написано за задокументованим звуковим контрактом платформи, але розробники ніколи не ганяли його на справжньому залізі. Він має або забрати пристрій, або відкотитися до спільного режиму з поясненням, і ніколи не мовчати. Якщо він поводиться дивно, вимкніть його й розкажіть, що сталося, кнопкою поруч із цією позначкою.
settings-audio-output-format = Формат
    .description = Що rox передає карті. Карта, яка не бере вибране, працює в найширшому форматі, який має, а статус нижче показує, у якому саме
settings-audio-output-format-f32 = 32-бітний float
settings-audio-output-format-s16 = 16-бітний integer
settings-audio-output-format-s32 = 32-бітний integer
settings-audio-output-format-widest = Найширший доступний
settings-audio-output-issue-tooltip = Розкажіть, як ексклюзивний режим повівся на цій машині. Відкриває issue на GitHub із заповненою платформою й узгодженим потоком.
settings-audio-output-mode-exclusive = Ексклюзивний
settings-audio-output-mode-shared = Спільний
settings-audio-output-not-built = Не зібрано для цієї платформи
settings-audio-output-rate-follow = Іти за файлом
settings-audio-output-sample-rate = Частота дискретизації
    .description = Режим Іти за файлом перевідкриває пристрій на власній частоті кожного файлу, що коштує паузи на межі, де частота змінюється; закріплена частота цього не коштує й передискретизує все, що не збігається
settings-audio-output-status-error-hint = Виберіть інший пристрій або вимкніть ексклюзивний режим
settings-audio-output-status-error-title = Немає виходу
settings-audio-output-status-idle-hint = Запустіть трек, щоб побачити формат, який прийняв пристрій
settings-audio-output-status-idle-title = Нічого не грає
settings-audio-replaygain-level-by = Вирівнювати за
    .description = Грати кожен трек із гучністю, яку виміряли його теги ReplayGain, щоб перемішування перестало стрибати між зведеннями. Трек міряє кожен файл окремо; Альбом бере підсилення запису на всі його треки, що лишає тихі й гучні місця альбому там, де їх поставили
    .keywords = нормалізація гучність вирівнювання рівень
settings-audio-replaygain-measure-missing-button = Виміряти те, чого бракує
settings-audio-replaygain-measure-new = Міряти нові файли
    .description = Міряє кожен файл, який додає спостерігач, щойно синхронізація вляжеться, і зберігає підсилення туди, куди вказує Зберігати виміряні підсилення. Увімкнення спершу запропонує виміряти файли, яких ще бракує. Після цього воно бачить лише нові
settings-audio-replaygain-measuring-progress = Міряємо { $done } з { $total }
settings-audio-replaygain-measuring-start = Міряємо: з'ясовуємо, чого бракує
settings-audio-replaygain-mode-album = Альбом
settings-audio-replaygain-mode-off = Вимк.
settings-audio-replaygain-mode-track = Трек
settings-audio-replaygain-preamp = Попереднє підсилення
    .description = Додається до кожного підсилення з тегів. Опорний рівень ReplayGain нижчий за той, на якому зводять сучасні записи, тож вирівняна медіатека грає тихіше за ту саму медіатеку без обробки; тут це повертається. Підйом ніколи не кліпує: виміряний пік його обмежує
settings-audio-replaygain-save = Зберігати виміряні підсилення
    .description = Куди прохід вимірювання кладе свої числа. База медіатеки лишає ваші файли недоторканими; теги кладуть ті самі значення туди, звідки їх читає кожен інший програвач, ціною перезапису звукових файлів
settings-audio-replaygain-status-measured = Усі скановані треки ({ $total }) мають підсилення для вирівнювання, з них { $measured } виміряв rox
settings-audio-replaygain-status-tagged = Усі скановані треки ({ $total }) мають теги ReplayGain
settings-audio-replaygain-untagged = Файли без тегів
    .description = З яким рівнем грає файл без тегів ReplayGain. Його ніхто не міряв, тож це здогад замість виміру. Лишіть нуль, і треки без тегів гратимуть, як завжди
settings-audio-replaygain-status-none = У жодного з { $total } просканованих треків немає ReplayGain для вирівнювання. «Виміряти відсутні» аналізує їх і зберігає значення
settings-audio-replaygain-status-partial = У { $covered } з { $total } просканованих треків є підсилення для вирівнювання, { $measured } з них виміряв rox. Решта { $missing } грають із налаштуванням для треків без тегу
settings-audio-section-broadcast = Мовлення
settings-audio-section-equalizer = Еквалайзер
settings-audio-section-output = Вихід
settings-audio-section-listening = Прослуховування
settings-audio-section-replaygain = ReplayGain
settings-audio-transport = Керування
    .description = Пуск і зупинка, не покидаючи цієї сторінки, бо її налаштування оцінюють на слух
settings-audio-volume-boost = Підсилення гучності
    .description = Дозволяє підняти гучність понад 100 %, до 200 %. Понад 100 % гучні треки можуть спотворюватися, бо рівень нічим не стримується

## Settings: integrations
settings-integrations-discord-enable = Увімкнути Rich Presence
    .description = Показувати активність rox у Discord, коли грає музика
settings-integrations-discord-art-intro = Discord не може показувати зображення з цього комп'ютера, тому обкладинку картки шукають у мережі за тегами треку, через сервіси в розділі Постачальники, Обкладинки. Вона може відрізнятися від обкладинки в rox. Якщо близького збігу немає або всі сервіси вимкнено, картка показує значок rox
settings-integrations-discord-first-line = Перший рядок
    .description = Перший рядок картки, під rox, і те, що список учасників повторює за замовчуванням
settings-integrations-discord-hover-line = Підказка обкладинки
    .description = Текст за обкладинкою, коли навести вказівник. Порожньо — обкладинка без підказки
settings-integrations-discord-line-off = Порожньо, картка обходиться без цього рядка
settings-integrations-discord-line-preview = Перегляд: { $line }
settings-integrations-discord-second-line = Другий рядок
    .description = Другий рядок картки. Залиште порожнім, і його не буде на картці
settings-integrations-discord-show-lastfm = Показувати кнопку Last.fm
    .description = Додати в статус Discord клікабельну кнопку «Переглянути на Last.fm»
settings-integrations-discord-show-youtube = Показувати кнопку YouTube
    .description = Додати в статус Discord клікабельну кнопку «Шукати на YouTube»
settings-integrations-discord-status-line = Рядок статусу
    .description = Що Discord показує біля вашого імені у списку учасників
settings-integrations-discord-status-line-app = Назва застосунку
settings-integrations-discord-status-line-first = Перший рядок
settings-integrations-discord-status-line-second = Другий рядок
settings-integrations-ffmpeg-binary = Виконуваний файл FFmpeg
    .description = Який ffmpeg виконує конвертації; лишіть порожнім, щоб шукати збірку в теці даних rox, потім у «Теках програм», у PATH і серед завантаженого rox
settings-integrations-ffmpeg-downloaded = Завантажено rox, { $size } на диску
settings-integrations-ffmpeg-fail-note = Для конвертації файлів і відтворення відеообкладинок потрібен робочий ffmpeg
settings-integrations-ffmpeg-fail-title = Цей ffmpeg не запустився
settings-integrations-ffmpeg-missing-note = Він потрібен для конвертації файлів і відтворення відеообкладинок. Установіть ffmpeg, вкажіть шлях до виконуваного файлу або налаштуйте його тут.
settings-integrations-ffmpeg-missing-note-flatpak = Він потрібен для конвертації файлів і відтворення відеообкладинок. Налаштуйте його тут або покладіть статичну збірку ffmpeg до теки даних rox; встановлена в системі всередині пісочниці не запуститься.
settings-integrations-ffmpeg-missing-title = Робочого ffmpeg не знайдено
settings-integrations-ffmpeg-ok-note = ffmpeg працює. Конвертація доступна.
settings-integrations-ffmpeg-reveal = Показати теку даних
settings-integrations-ffmpeg-test = Перевірити
settings-integrations-lastfm-api-key-row = Ключ API
settings-integrations-lastfm-hearts = { $n ->
    [one] { $n } сердечко
    [few] { $n } сердечка
    [many] { $n } сердечок
   *[other] { $n } сердечка
}
settings-integrations-lastfm-import-loved = Імпортувати улюблені треки
settings-integrations-lastfm-import-plays = Імпорт кількості прослуховувань
    .description = Заповнити історію та кількість прослуховувань зі скробблів Last.fm
settings-integrations-lastfm-import-plays-button = Імпортувати прослуховування
settings-integrations-lastfm-intro-builtin = Під'єднайте свій акаунт Last.fm: авторизуйте rox у браузері, і прослухані треки підуть у скробл
settings-integrations-lastfm-intro-custom = У цій збірці немає власної api-ідентичності, тож для скроблу потрібен ваш власний акаунт api (Last.fm/api/account/create); вставте його ключ і спільний секрет, а потім під'єднайтеся
settings-integrations-lastfm-key-placeholder = Ключ API
settings-integrations-lastfm-love-failed = Остання спроба не вдалася: { $error }
settings-integrations-lastfm-love-pending = У черзі на надсилання: { $hearts }
settings-integrations-lastfm-love-pending-failed = У черзі на надсилання: { $hearts }, остання спроба: { $error }
settings-integrations-lastfm-secret-placeholder = Спільний секрет
settings-integrations-lastfm-secret-row = Спільний секрет
settings-integrations-lastfm-status-elsewhere = Під'єднано в іншій копії rox; кожна авторизується під власною api-ідентичністю, тож під'єднайте й цю
settings-integrations-librefm-intro = Під'єднайте свій акаунт Libre.fm: авторизуйте rox у браузері, і прослухані треки підуть туди у скробл, щойно перетнуть поріг
settings-integrations-listenbrainz-api-url = Адреса API
settings-integrations-listenbrainz-api-url-placeholder = https://api.listenbrainz.org/1/
settings-integrations-listenbrainz-get-token = Отримати токен
settings-integrations-listenbrainz-intro = Вставте користувацький токен із listenbrainz.org/settings. Прослуховування надсилаються, щойно трек перетне поріг скроблу.
settings-integrations-listenbrainz-token-placeholder = Токен
settings-integrations-listenbrainz-token-row = Користувацький токен
settings-integrations-love-favourites = Улюблені як Loved
    .description = Дзеркалити сердечка на Last.fm як loved-треки; зняте сердечко знімає його й там
settings-integrations-scrobble-connect = Під'єднати
settings-integrations-scrobble-disconnect = Від'єднати
settings-integrations-scrobble-finish-connecting = Завершити під'єднання
settings-integrations-scrobble-failed-session = не вдалося підтвердити вхід: { $reason }
settings-integrations-scrobble-failed-token = не вдалося отримати токен для входу: { $reason }
settings-integrations-scrobble-reply-missing = у відповіді не було { $field }
settings-integrations-scrobble-reconnect = Під'єднатися знову
settings-integrations-scrobble-status-checking = Перевірка токена
settings-integrations-scrobble-status-confirming = Підтверджуємо...
settings-integrations-scrobble-status-connected = Під'єднано як { $username }
settings-integrations-scrobble-status-failed = Не вдалося під'єднатися: { $error }
settings-integrations-scrobble-status-invalid = { $service } відхилив цей токен
settings-integrations-scrobble-status-not-connected = Не під'єднано
settings-integrations-scrobble-status-rejected = { $service } відхилив сеанс, і його скинуто. Під'єднайтеся знову, щоб скробл тривав
settings-integrations-scrobble-status-requesting = Запитуємо токен...
settings-integrations-scrobble-status-waiting = Авторизуйте rox у браузері, а потім завершіть під'єднання
settings-integrations-scrobble-threshold = Поріг скроблу
    .description = Скільки треку має відіграти, перш ніж він піде у скробл до кожного під'єднаного сервісу; смуга перемотки й хвиля можуть це позначити
settings-integrations-scrobble-tracks = Скроблити треки
    .description = Надсилати прослухані треки до кожного під'єднаного сервісу, щойно вони перетнуть поріг
settings-integrations-scrobble-working = Працюємо...
settings-integrations-section-conversion = Конвертація
settings-integrations-section-discord = Discord Rich Presence
settings-integrations-section-lastfm = Last.fm
settings-integrations-section-librefm = Libre.fm
settings-integrations-section-listenbrainz = ListenBrainz
settings-integrations-section-scrobbling = Скробл
settings-integrations-subsonic-connect = Підключити
settings-integrations-subsonic-credentials = Вхід
    .description = Обліковий запис на сервері; пароль зберігається в accounts.json і ніколи в settings.json
settings-integrations-subsonic-name = Назва
    .description = Як rox називає цей сервер; поки поле порожнє, замість нього показується адреса
settings-integrations-subsonic-name-placeholder = Дім
settings-integrations-subsonic-new = Новий сервер
settings-integrations-subsonic-password-placeholder = Пароль
settings-integrations-subsonic-remove = Вилучити сервер
    .description = Забути вхід на цей сервер і видалити його треки з медіатеки; якщо вимкнути, треки лишаться, але приховані
settings-integrations-subsonic-server = Сервер
    .description = Адреса сервера з http:// або https://, і без /rest у кінці
settings-integrations-subsonic-status-failed = Не вдалося зв'язатися із сервером: { $error }
settings-integrations-subsonic-status-ok = Підключено до { $server }
settings-integrations-subsonic-sync-count = { $n ->
    [one] { $n } трек, синхронізовано { $date }
    [few] { $n } треки, синхронізовано { $date }
    [many] { $n } треків, синхронізовано { $date }
   *[other] { $n } трека, синхронізовано { $date }
}
settings-integrations-subsonic-sync-failed = Синхронізація не вдалася: { $error }
settings-integrations-subsonic-sync-never = Ще не синхронізовано
settings-integrations-subsonic-sync-now = Синхронізувати
    .description = Запитати в сервера, що він має, і привести медіатеку до цього; треки, яких він більше не віддає, видаляються
settings-integrations-subsonic-syncing = Синхронізація альбому { $done } з { $total }
settings-integrations-subsonic-url-placeholder = https://music.example.com
settings-integrations-subsonic-use = Використовувати цей сервер
    .description = Читати його медіатеку і грати з нього; якщо вимкнути, треки лишаться в медіатеці, але приховані
settings-integrations-subsonic-user-placeholder = Ім'я користувача
settings-integrations-subsonic-report-plays = Повідомляти про прослуховування
    .description = Повідомляти серверу, що грає, і зараховувати там прослуховування, коли трек переходить поріг скроблу; лише поки ввімкнено «Скроблити треки»
settings-integrations-subsonic-sync-at-launch = Синхронізувати під час запуску
    .description = Приводити медіатеку до цього сервера під час кожного запуску rox; якщо вимкнено, це робить лише «Синхронізувати»

## Settings: keymap
settings-keymap-clash = { $chord } - це також { $other }; спрацює лише одне з них
settings-keymap-drag-cancel = Скасувати перетягування
    .description = Панель лишається на місці, нічого не зсувається
settings-keymap-drag-panel = Пересунути панель
    .description = У режимі дизайну натисніть будь-де в панелі й перетягніть її на нове місце
settings-keymap-drag-tab = Пересунути вкладку
    .description = У режимі дизайну перетягніть панель за її вкладку
settings-keymap-global = Призначити клавішу, що працює і в інших програмах
settings-keymap-global-recording = Натисніть комбінацію або клавішу F
settings-keymap-global-refused = { $chord } недоступна. Можливо, її використовує інша програма.
settings-keymap-global-unavailable = Ця стільниця не має глобальних комбінацій для програм
settings-keymap-not-bound = Не призначено
settings-keymap-recording = Натисніть клавіші
settings-keymap-recording-held = Утримуйте клавіші-модифікатори або натисніть сполучення
settings-keymap-restore = Відновити
settings-keymap-restore-all = Відновити всі поєднання
    .description = Повернути кожну команду на клавіші, з якими вона постачається, зокрема й ті, для яких у цій збірці вже немає рядка
settings-keymap-section-defaults = Типові
settings-keymap-section-dragging = Перетягування панелей
settings-keymap-undo = Скасувати
settings-keymap-undo-last = Скасувати останнє скидання
    .description = Повернути поєднання, які викинуло останнє скидання, чи то рядка, чи то всіх

## Settings: library
settings-library-acoustic-all-described = Усі скановані треки ({ $total }) описано моделлю { $label }
settings-library-acoustic-auto = Описувати нові файли
    .description = Описує кожен файл, який додає спостерігач, щойно синхронізація вляжеться. Вимкнено, нові файли чекають на Проаналізувати те, чого бракує. Увімкнення спершу запропонує проаналізувати файли, яких ще бракує. Після цього воно бачить лише нові
settings-library-acoustic-enable = Описувати, як звучать треки
    .description = З'ясувати, як звучить кожен трек, щоб медіатека могла знаходити музику, схожу на ту, що грає. Усе працює на цій машині, а опис великої медіатеки триває довго
    .keywords = схоже звучання відбиток опис
settings-library-acoustic-extractor = Екстрактор
settings-library-acoustic-extractor-model = Модель
settings-library-acoustic-fallback = Аналіз
settings-library-acoustic-partial = { $label } описує { $done } з { $total } сканованих треків. Проаналізувати те, чого бракує, візьметься за решту
settings-library-acoustic-progress = { $running } на { $done } з { $total }
settings-library-acoustic-progress-start = { $running }: з'ясовуємо, чого бракує
settings-library-acoustic-save = Зберігати описи
    .description = Куди йдуть описи. Сама база лишає ваші файли недоторканими. Теги ще й записують копію в кожен файл, і вона переживе перебудову медіатеки чи переїзд на іншу машину, ціною перезапису звуку. Теги працюють для MP3, FLAC, Opus, WavPack, Monkey's Audio і Musepack; інші формати лишаються з копією в базі
settings-library-add-folder = Тека...
settings-library-add-subsonic = Сервер Subsonic...
settings-library-col-source = Джерело
settings-library-duplicates = Дублікати...
settings-library-embed-button = Вписати збережені метадані...
settings-library-exclude-col = Виключено
settings-library-exclude-intro = Файли й теки, які медіатека пропускає в усіх джерелах вище. Назва на кшталт *.tmp збігається будь-де, а шлях на кшталт Live/** рахується від верху кожної теки. Регістр не важить, а теку, що збіглася, пропущено цілком. Самі файли лишаються на місці
settings-library-exclude-invalid = Не вдається прочитати шаблон: { $reason }
settings-library-exclude-none = Нічого не виключено
settings-library-exclude-nudge = Шаблони змінилися: стеження підхопить це одразу. Треки, що вже є в медіатеці, лишаються, поки ви не натиснете Пересканувати вгорі, у заголовку Джерела
settings-library-exclude-placeholder = *.tmp або Live/**
settings-library-folder-col-albums = Альбоми
settings-library-folder-col-size = Розмір
settings-library-folder-col-tracks = Треки
settings-library-folders-intro = Теки й сервери, з яких читається медіатека; прибране джерело прибирає свої треки з каталогу, а файли теки лишає на місці
settings-library-genre-separator-nudge = Роздільники змінилися: перегляд підхопить це одразу. Списки жанрів, збережені попередніми скануваннями, тримають стару форму, поки ви не натиснете Пересканувати вгорі, у заголовку Джерела
settings-library-intake-again = Задати дату надходження знову...
settings-library-intake-created = Дата створення файлу
    .description = Коли файл було створено на цьому диску. Під час копіювання створюється новий файл, тому скопійована медіатека отримує дату копіювання. Деякі диски не зберігають цю дату
settings-library-intake-created-note = Під час копіювання створюється новий файл, тому в скопійованої медіатеки датою створення буде дата копіювання. Деякі диски не зберігають цю дату.
settings-library-intake-first = Перша доступна
settings-library-intake-modified = Дата змінення
    .description = Коли файл востаннє змінювали
settings-library-intake-oldest = Найстаріша
settings-library-intake-order = Береться перша з них, у якої є дата
settings-library-intake-rule = Як вибирається дата надходження
    .description = Кожен новий трек отримує одну дату, і якщо пізніше оцінити файл або змінити його теги, вона не міняється. Дати до 1970 року та в майбутньому пропускаються. Зміна тут діє для треків, доданих відтепер
settings-library-intake-scanned = Дата сканування
    .description = Коли rox уперше побачив трек
settings-library-merge-case = Зливати варіанти регістру
    .description = Rock і rock рахуються одним жанром, виконавцем чи альбомом і показуються в написанні більшості треків. Файли тримають свої теги як написано
settings-library-nameless-last = Невідомих виконавців і альбоми в кінець
    .description = У порядку за назвою треки без виконавця альбому йдуть після всіх виконавців з іменем, а треки без альбому після альбомів свого виконавця. З відсутнім жанром, композитором чи роком так само. Якщо вимкнено, вони йдуть першими
settings-library-no-sources = Ще немає джерел
settings-library-portal-hint = Замініть /path/to на те, де тека насправді розташована.
settings-library-portal-note = Це працює, але для бібліотеки повільно, і rox не може стежити за змінами. Дайте rox доступ до справжнього розташування теки, потім вилучіть її та додайте знову:
settings-library-portal-title = rox відкриває цю теку через файловий портал
settings-library-repair-tags = Полагодити теги...
settings-library-section-names = Імена й теги
settings-library-section-sources = Джерела
settings-library-section-stored-metadata = Збережені метадані
settings-library-section-tempo = Аналіз темпу
settings-library-source-off = Вимкнено
settings-library-source-on = Увімкнено
settings-library-source-synced = Синхронізовано { $date }
settings-library-split-genres = Ділити жанри по комах і скісних
    .description = «Dubstep, Trap» і «Drum & Bass / Neurofunk» дають по два жанри. Крапка з комою ділить завжди. Вимкнено лишає назву зі скісною цілою для тегів, де вона означає один жанр. Файли тримають свої теги як написано
settings-library-subsonic-add-note = Підходить будь-який сервер з API Subsonic
settings-library-subsonic-add-title = Додати сервер Subsonic
settings-library-tempo-auto = Міряти час нових файлів
    .description = Рахує біти в кожному файлі, який додає спостерігач, щойно синхронізація вляжеться. Вимкнено, нові файли чекають на Проаналізувати те, чого бракує. Увімкнення спершу запропонує зміряти файли, яких ще бракує. Після цього воно бачить лише нові
settings-library-tempo-embed = Записати у файли...
settings-library-tempo-enable = З'ясовувати, як швидко йдуть треки
    .description = Рахувати біти в треках, чиї теги про це мовчать, щоб медіатека могла показувати темп і сортувати за ним. Усе працює на цій машині, числа лягають у базу медіатеки, а ваші файли лишаються недоторканими
settings-library-tempo-progress = З'ясовуємо темп, { $done } з { $total }
settings-library-tempo-progress-start = З'ясовуємо, чого бракує
settings-library-tempo-refused = . Треків, у яких rox не розчув ритму: { $count }. «Проаналізувати те, чого бракує» їх не чіпає
settings-library-tempo-retry = Повторити відхилені
settings-library-tempo-status-measured = Усі скановані треки ({ $total }) мають темп, з них { $measured } з'ясував rox
settings-library-tempo-status-measured-some = Темп мають { $covered } зі { $total } сканованих треків, з них { $measured } з'ясував rox
settings-library-tempo-status-none = Жоден зі сканованих треків ({ $total }) не каже, як швидко він грає. «Проаналізувати те, чого бракує» це з'ясує
settings-library-tempo-status-partial = Темп мають { $covered } зі { $total } сканованих треків, з них { $measured } з'ясував rox. «Проаналізувати те, чого бракує» візьметься за решту ({ $missing })
settings-library-tempo-status-tagged = Усі скановані треки ({ $total }) мають тег темпу
settings-library-tempo-status-tagged-some = Тег темпу мають { $covered } зі { $total } сканованих треків
settings-library-unreachable-tip = rox не може відкрити цю теку. Її треки лишаються в бібліотеці, але не гратимуть, доки вона не повернеться.
settings-library-watch-folders = Стежити за теками
    .description = Вносити додані, змінені й видалені файли в медіатеку в міру того, як це стається, без ручного пересканування
settings-library-write-stored = Записати збережене у файли
    .description = Налаштування збереження діють з наступного запису, тож усе, збережене до перемикання на Теги, лишається тільки в rox. Це записує тексти пісень, підсилення, описи й темп, які тримає rox, у файли, де їх прочитають інші програвачі. Нічого не перераховується
settings-show-readings = Показувати читання
    .description = Ставить латинське читання після імені, записаного письмом, яке ця абетка не прочитає: 秋ノ風 (Aki no kaze). Читання береться з імені для сортування, тож імʼя без нього чи латинське імʼя читання не показує
settings-track-leading-zero = Початковий нуль у номерах треків
    .description = Показує 01 там, де в тезі стоїть 1, скрізь, де видно номер треку

## Settings: MCP
settings-mcp-client-config = Конфіг клієнта
    .description = Вставте в список серверів MCP-клієнта (Claude Code, Claude Desktop чи будь-якого іншого), щоб він міг питати rox про медіатеку, те, що грає, і керування відтворенням. rox має бути запущеним; інструменти працюють через його керувальний сокет
settings-mcp-enable = Увімкнути сервер MCP
    .description = Відповідати на виклики інструментів від під'єднаних MCP-клієнтів. Проксі перевіряє це на кожному виклику, тож поки вимкнено, клієнти дістають відмову з поясненням; конфіг нижче можна налаштувати в будь-якому разі
settings-mcp-plugins = Дозволити MCP-клієнтам використовувати плагіни
    .description = Дозволити підключеним клієнтам переглядати плагіни, шукати в них і запускати оголошені ними дії. Відповідь плагіна доходить до моделі як є, а дія впливає на сервіс плагіна так само, як вибрана в меню. Про кожну дію клієнта повідомляє сповіщення

## Settings: ML models
settings-mlmodels-checking = Перевіряємо...
settings-mlmodels-choose-file = Вибрати файл
settings-mlmodels-custom-description-empty = Укажіть rox власний чекпоінт PANNs CNN10 у форматі safetensors. Він читається на місці й називається за своїм хешем, тож другий чекпоінт описує медіатеку окремо, а не перевикористовує координати першого
settings-mlmodels-download-failed = Не вдалося завантажити { $label }: { $reason }
settings-mlmodels-downloading = Завантажуємо { $label }: { $done } з { $total }
settings-mlmodels-stopping = Спиняємо завантаження { $label }
settings-dictionary-description = { $summary }. { $licence }
settings-dictionary-download-failed = Не вдалося завантажити словник: { $reason }
settings-dictionary-downloading = Завантажуємо словник: { $done } з { $total }
settings-dictionary-heading = Романізація
settings-dictionary-stopping = Спиняємо завантаження словника
settings-mlmodels-fallback-model = модель
settings-mlmodels-fallback-the-model = Модель
settings-mlmodels-kind-custom = Власна
settings-mlmodels-kind-recommended = Рекомендована
settings-mlmodels-pass-stopped = Останній прохід спинився: { $reason }
settings-mlmodels-weights-file = Файл ваг

## Settings: playback
settings-playback-continuation-continue = Продовжувати
    .description = Іти далі списком, з якого ви почали, а потім рештою медіатеки за ним. Запустіть альбом із середини вигляду, і вигляд піде далі
settings-playback-continuation-off = Вимк.
    .description = Ніщо не поповнює чергу; відтворення спиняється в її кінці
settings-playback-continuation-weighted = Зважено
    .description = Брати з усієї медіатеки: спершу те, чого ви ніколи не грали, наостанок те, що чули нещодавно
settings-playback-keep-groupings = Не розділяти групування
    .description = Треки одного альбому з однаковим групуванням грають поспіль у порядку альбому, коли порядок відтворення «Випадково» або «Схоже». Щоб створити групу, виділіть треки, відкрийте редагування тегів і задайте їм однакове групування
settings-playback-grouping-adds = Додавання частини групування
    .description = Групування: це треки одного альбому з однаковим тегом «Групування». Тут вибирається, що потрапить у чергу або список відтворення, коли ви додаєте лише частину таких треків. Під час відтворення інші треки ніколи не додаються
settings-playback-keep-playing = Далі грати
    .description = Що грає, коли черга скінчилася. Вибране потрапляє в стрічку, як і все інше: його видно й можна прибрати. Коли Порядок відтворення стоїть на Схоже, воно й далі шукає треки, що звучать як той, з якого ви почали, хоч би що тут було вибрано
    .keywords = продовження поповнення автовідтворення черга
settings-playback-resume-long = Продовжувати довгі треки
    .description = Продовжує довгий трек з того місця, де ви зупинилися: мікс, подкаст, аудіокнигу. Трек, дослуханий до кінця, наступного разу почнеться спочатку, як і трек, який ви повернули на початок
settings-playback-resume-minutes = Довгим вважати від
    .description = Коротші треки завжди починаються спочатку
settings-playback-live-buffer = Буфер ефіру
    .description = Наскільки далеко можна відмотати станцію назад. На паузі з'єднання лишається відкритим і буфер далі заповнюється, тож відтворення продовжиться з місця зупинки, а не з ефіру. Дванадцять годин це практична нескінченність: ніщо, залишене грати за один раз, не встигне його перекрити.
settings-playback-live-buffer-memory = Близько { $low } при 128 kbps, { $high } при 320 kbps.
settings-playback-live-buffer-playing = Поточна станція: близько { $size }.
settings-playback-live-buffer-cap = Буфер зупиняється на { $cap }, хоч би яку довжину було задано: десята частина пам'яті цієї машини.
settings-playback-read-ahead = Завантажувати треки в пам'ять
    .description = Зчитує кожен трек у пам'ять, щойно він починається, а наступний заздалегідь, щоб повільна чи мережева тека не переривала відтворення. Займає приблизно стільки пам'яті, скільки два треки.
settings-playback-read-ahead-network = Для мережевих тек
settings-playback-read-ahead-always = Завжди
settings-playback-read-ahead-never = Ніколи
settings-playback-capture-album = Альбом для записів
    .description = Що записується в тег альбому збереженої пісні. Порожньо означає без альбому, і назви станцій не потрапляють у ваші подання за альбомами. %station% ставить туди станцію, а слово на кшталт Radio чи Singles складає пісні на окрему полицю. Станція та URL потоку завжди йдуть у коментар.
settings-playback-capture-buffer-title = Буфер ефіру коротший за більшість пісень
settings-playback-capture-buffer-note = Зараз { $buffer }, а пісня зберігається, лише якщо наприкінці вона цілком лишилася в буфері. { $default } вистачає майже на все, що ставлять станції.
settings-playback-capture-album-placeholder = Залиште порожнім
settings-playback-capture-choose = Вибрати теку...
settings-playback-capture-enable = Зберігати пісні з потокових джерел
    .description = Записує до теки для записів кожну пісню, яку потік відтворює від початку до кінця, як є, з тегами станції та обкладинкою поруч, якщо її вдається знайти
settings-playback-capture-caveat = Межі між піснями беруться з назв, які надсилає станція, а вони розходяться зі звуком на кілька секунд, тож до запису може потрапити хвіст попередньої пісні. Пісня, довша за живий буфер, ніколи не зберігається, тож подкаст чи мікс лишаються в ефірі.
settings-playback-capture-folder = Тека для записів
settings-playback-capture-library = Додати до бібліотеки
    .description = Робить теку записів джерелом бібліотеки, щоб збережені пісні з'являлися разом з рештою. Вимкнення прибирає їх із бібліотеки, але не з диска.
settings-playback-capture-library-held = Уже в бібліотеці через { $source }
settings-playback-capture-pattern = Імена записів
    .description = Як називається збережена пісня в теці для записів. Символ / створює теку, тому типово вечір радіо розкладається за станціями, а не звалюється в одну купу. Розширення береться з потоку.
settings-playback-capture-pattern-date = %date% підставляє день, коли пісню було збережено, у вигляді 2026-09-18.
settings-playback-capture-pattern-preview = Перегляд: { $name }
settings-playback-capture-pattern-station = %station% підставляє назву станції, і %album% робить те саме.
settings-playback-capture-pattern-source = %source% позначає тип джерела, звідки йде потік, тож новий тип джерела потрапляє до власної теки.
settings-playback-section-capture = Запис
settings-playback-play-order = Порядок відтворення
    .description = Як розставлені вже поставлені в чергу треки, поки ввімкнено перемішування. Кнопка перемішування в керуванні вмикає й вимикає його; тут задається, що саме воно робить, коли ввімкнене. Треки, які ви самі поставили в чергу, лишаються попереду у вашому порядку
settings-playback-rating-scale = Шкала оцінок
    .description = Зірки для швидких кліків, півзірки для проміжного кроку, 0-10 із половинними кроками для точніших рецензій
settings-playback-rating-scale-half-stars = Півзірки
settings-playback-rating-scale-numeric = 0-10
settings-playback-rating-scale-stars = Зірки
settings-playback-restore-last-session = Відновлювати останній сеанс
    .description = Запускатися з чергою в тому вигляді, в якому ви її лишили, на паузі на треку, що грав, і там, де він спинився. Треки з черги поза теками вашої медіатеки відновити не вийде, і вони випадають із порядку
settings-playback-section-queue = Черга
settings-playback-section-transitions = Переходи
settings-playback-section-notifications = Сповіщення
settings-playback-section-streaming = Стримінг
settings-playback-section-files = Файли
settings-playback-section-ratings = Оцінки
settings-playback-section-stepping = Крок
settings-playback-step = Розмір кроку
    .description = Наскільки одне натискання клавіші кроку рухає позицію
settings-playback-step-preview = Прослуховування кроку
    .description = Скільки крок звучить на паузі, щоб було чути, куди він потрапив
settings-playback-speed = Швидкість
    .description = З якою швидкістю грає черга. Станція завжди грає зі звичайною швидкістю
settings-playback-keep-pitch = Зберігати висоту тону
    .description = Грає швидше або повільніше з тією висотою тону, з якою трек записано. Якщо вимкнути, висота тону змінюється разом зі швидкістю: швидше звучить вище, повільніше нижче
settings-playback-pitch = Висота тону
    .description = Підвищує або знижує висоту тону за півтонами, до октави в кожен бік, не змінюючи швидкість. Якщо «Зберігати висоту тону» вимкнено, зсув додається до зміни від швидкості
settings-playback-shuffle-random = Випадково
    .description = Те перемішування, яке всі й мають на увазі. Те, що попереду, грає без жодного порядку
settings-playback-shuffle-similar = Схоже
    .description = Спершу найближче за звучанням: те, що попереду, відсортовано за схожістю на трек, який грав при ввімкненні, і пересортовується на кожному перемиканні. Треки плагіна й далі надходять з його радіо. Потребує описаної медіатеки на сторінці Медіатека або плагіна з радіо
settings-playback-shuffle-albums = Альбоми
    .description = Альбоми в довільному порядку, кожен повністю й у власному порядку треків. Альбом, що грає, спершу дограє, а спорожніла черга поповнюється цілими альбомами
settings-playback-unrated-dots = Крапки замість порожніх зірок
    .description = Позначати незаповнені місця під зірки блідою крапкою, а не лишати їх порожніми

## Settings: plugins
settings-plugins-enable = Увімкнути плагіни
    .description = Дозволяє запуск плагінів із теки плагінів. Кожен і далі має власний перемикач нижче й працює в пісочниці, якщо в його рядку не сказано, що він без пісочниці або що на цій системі пісочниці немає
settings-plugins-intro = Плагін це файл .roxp у теці плагінів або тека, доки ви його пишете. Нічого з нього не запускається, доки ви його не ввімкнете, а плагін, що змінився на диску, вимикається, доки ви не ввімкнете його знову
settings-plugins-install = Встановити
settings-plugins-reveal = Показати теку
settings-plugins-guide = Посібник із плагінів
settings-plugins-empty = Плагінів поки немає. Встановіть плагін або покладіть .roxp у теку плагінів
settings-plugins-installed = { $name } встановлено
settings-plugins-standing-missing = Не знайдено
settings-plugins-standing-failed = Помилка
settings-plugins-standing-changed = Змінено на диску
settings-plugins-standing-stopped = Зупинено після повторних збоїв
settings-plugins-standing-needs = Потрібен { $programs }
settings-plugins-failed-title = Цей плагін не може працювати
settings-plugins-sync-failed = Остання синхронізація не вдалася
settings-plugins-untranslated-title = Деякі його переклади не використано
settings-plugins-scrobble = Скробблити прослуховування
    .description = Надсилати те, що грає цей плагін, у ваші скробблери. Пропонується, бо плагін про це просить
settings-plugins-favourites = Синхронізувати улюблене
    .description = Серце на треку плагіна додає його в улюблене і в сервісі плагіна, якщо плагін це підтримує. Серця, поставлені до ввімкнення, лишаються як є і показуються наполовину зафарбованими, доки ви на них не натиснете
settings-plugins-lookup = Шукати пісні через
    .description = Плагін, який відтворює пісні, відомі бібліотеці лише за назвою, наприклад прослуховування, імпортовані з сервісу скробблінгу. Вибір у «Відтворити з» теж змінює це налаштування
settings-plugins-lookup-ask = Питати
settings-plugins-lyrics = Тексти пісень
settings-plugins-lyrics-own = Запитувати тексти треків у цього плагіна раніше, ніж у постачальників текстів. Пропонується, бо плагін їх надає
settings-plugins-lyrics-library = Додавати тексти цього плагіна, коли rox шукає тексти для будь-якого треку. Пропонується, бо плагін їх надає
settings-plugins-lyrics-both = Спершу питати цей плагін про його власні треки й додавати його тексти, коли rox шукає тексти для будь-якого іншого. Пропонується, бо плагін їх надає
settings-plugins-metadata = Пошук тегів
    .description = Додавати збіги цього плагіна, коли ви шукаєте теги треку. Пропонується, бо плагін їх надає
settings-plugins-artist = Відомості про виконавця
    .description = Спершу питати про виконавця цей плагін, а те, чого бракує, хай доповнять постачальники відомостей про виконавців. Пропонується, бо плагін їх надає
settings-plugins-domain-lyrics = тексти пісень
settings-plugins-domain-metadata = пошук тегів
settings-plugins-domain-artist = відомості про виконавців
settings-plugins-developer = Режим розробника: доки rox не закрито, зміна в теці цього плагіна схвалюється сама й перезапускає його. Зміна його маніфесту і далі вимикає його
settings-plugins-pack = Запакувати в .roxp, щоб поділитися
settings-plugins-packed = Запаковано в { $path }
settings-plugins-install-failed = Не вдалося встановити { $file }
settings-plugins-pack-failed = Не вдалося запакувати { $name }
settings-plugins-pack-renderer = Запакувати в .roxr, щоб поділитися
package-wrong-file-plugin = Це плагін. Плагін поширюється як файл .roxp з маніфестом plugin.json.
package-wrong-file-renderer = Це рендерер. Рендерер поширюється як файл .roxr з маніфестом renderer.json.
package-wrong-folder-plugin = Це плагін. Його тека має лежати в теці плагінів і містити маніфест plugin.json.
package-wrong-folder-renderer = Це рендерер. Його тека має лежати в теці рендерерів і містити маніфест renderer.json.
package-wrong-place-plugin = Це плагін. Його файл .roxp має лежати в теці плагінів.
package-wrong-place-renderer = Це рендерер. Його файл .roxr має лежати в теці рендерерів.
plugin-error-unreadable = Не вдалося прочитати { $file }: { $reason }
plugin-error-not-plain = { $file } не є звичайним файлом
plugin-error-too-large = { $file } більший за { $max } байт
plugin-error-json = { $file } не є коректним JSON: { $detail }
plugin-error-not-utf8 = { $file } не є текстом у UTF-8
plugin-error-bad-id = { $kind ->
    [renderer] { $file }: «{ $id }» не є допустимим id рендерера
   *[plugin] { $file }: «{ $id }» не є допустимим id плагіна
}
plugin-error-api = { $file } вимагає API { $api }, а ця версія rox підтримує від { $min } до { $max }
plugin-error-rule = Маніфест порушує правило: { $detail }
plugin-error-no-interpreter = Інтерпретатор { $interpreter } не знайдено
plugin-error-no-build = Немає збірки для { $platform }
plugin-error-entry-leaves = Шлях запуску «{ $path }» виходить за межі теки плагіна
plugin-error-icon-leaves = Шлях до значка «{ $path }» виходить за межі теки плагіна
plugin-error-entry-missing = Файл запуску { $path } відсутній
plugin-error-icon-missing = Значок { $path } відсутній
plugin-error-icon-not-svg = Значок { $path } не є файлом .svg
plugin-error-icon-too-large = Значок { $path } більший за { $kib } КіБ
plugin-error-icon-unreadable = Не вдалося прочитати значок { $path }: { $reason }
plugin-error-icon-embeds-image = Значок { $path } вбудовує зображення, а значку це заборонено
plugin-error-action-icon = Дія { $action }: { $reason }
plugin-error-package-symlink = Пакет є символічним посиланням
plugin-error-folder-symlink = Тека є символічним посиланням
plugin-error-held-folder = { $kind ->
    [renderer] Тека { $holder } уже містить рендерер { $id }
   *[plugin] Тека { $holder } уже містить плагін { $id }
}
plugin-error-held-package = { $kind ->
    [renderer] { $holder } уже містить рендерер { $id }
   *[plugin] { $holder } уже містить плагін { $id }
}
plugin-error-folder-named = { $kind ->
    [renderer] Тека називається { $folder }, але містить рендерер { $id }
   *[plugin] Тека називається { $folder }, але містить плагін { $id }
}
plugin-error-reserved = Тека містить { $name }/, ім'я, зарезервоване для підписів
plugin-error-hash = Не вдалося прочитати теку для перевірки: { $detail }
plugin-error-not-a-package = Це не файл .roxp чи .roxr
plugin-error-not-readable = Це не пакет, який rox може прочитати
plugin-error-no-manifest = У пакеті немає { $file }
plugin-error-not-at-top = { $file } має лежати в корені пакета, а не в { $folder }/
plugin-error-archive = Не вдалося відкрити пакет: { $detail }
previews-from = Знімки екрана від { $name }
previews-thumb-tip = Знімки екрана від { $name }. Натисніть, щоб збільшити
previews-window-title = Знімки екрана: { $name }
previews-count = { $at } з { $count }
previews-previous = Назад
previews-next = Далі
previews-close = Закрити
previews-failed = Цей знімок не вдається показати. Причина є у вікні консолі
previews-packed = Запаковано в { $path }, { $count ->
    [one] { $count } знімок
    [few] { $count } знімки
    [many] { $count } знімків
   *[other] { $count } знімка
} ({ $size })
previews-export-title = Експорт «{ $name }»
previews-export-title-unnamed = Експорт цього робочого простору
previews-export-body = До файлу можна додати знімок екрана, щоб той, хто його відкриє, побачив оформлення до застосування. На ньому головне вікно в теперішньому вигляді.
previews-export-capture = Експорт зі знімком
previews-export-plain = Експорт без нього
previews-export-both = По одному в кожній темі
previews-export-caption-light = Підпис до світлого
previews-export-caption-dark = Підпис до темного
previews-export-caption-placeholder = Рядок під зображенням
previews-export-failed = Не вдалося зробити знімок вікна
previews-exported = { $name } експортовано, { $count ->
    [one] { $count } знімок
    [few] { $count } знімки
    [many] { $count } знімків
   *[other] { $count } знімка
}
settings-plugins-synced = Синхронізовані колекції
settings-plugins-synced-none = Поки нічого не синхронізовано. Увімкніть синхронізацію колекції в оглядачі джерела плагіна
settings-plugins-sync-now = Синхронізувати
settings-plugins-library = У медіатеці
settings-plugins-library-all = Усі його треки
settings-plugins-library-saved = Додані по одному
settings-plugins-show-in-library = Показати в медіатеці
settings-plugins-card-title = Увімкнути «{ $name }»?
settings-plugins-card-purpose-renderer = Малює в панелі «Рендерер», у цілі рендеру на полотні або на тлі.
settings-plugins-card-listed-as = у списках як «{ $label }»
settings-plugins-card-description = Опис від автора
package-card-from-author = Від автора
settings-plugins-card-not-sandboxed = Без пісочниці: він працює з вашими правами й може читати та змінювати ваші файли, користуватися мережею та дістатися вашої стільниці й інших програм.
settings-plugins-card-sandboxed = У пісочниці: він не може читати ваші файли й виходити в мережу.
settings-plugins-card-sandboxed-network = У пісочниці: він не може читати ваші файли. Він може звертатися до будь-якого комп'ютера в мережі.
settings-plugins-card-sandboxed-hosts = У пісочниці: він не може читати ваші файли й звертається лише до адрес, перелічених нижче.
settings-plugins-card-sandboxed-folders = У пісочниці: він не може виходити в мережу й читає лише теки, перелічені нижче.
settings-plugins-card-sandboxed-folders-hosts = У пісочниці: він читає лише теки й звертається лише до адрес, перелічених нижче.
settings-plugins-card-sandboxed-folders-network = У пісочниці: він читає лише теки, перелічені нижче. Він може звертатися до будь-якого комп'ютера в мережі.
settings-plugins-card-sandboxed-uses = Він може користуватися відеокартою та власною папкою кешу.
settings-plugins-card-sandboxed-uses-plugin = Він може зберігати файли у власній папці даних.
settings-plugins-card-unconfined = Його маніфест просить працювати поза пісочницею.
settings-plugins-card-host = У цій системі rox не має пісочниці для рендерерів.
settings-plugins-card-host-plugin = У цій системі rox не має пісочниці для плагінів.
settings-plugins-card-no-sandbox-kernel = rox не може помістити його в пісочницю в цій системі: у ядрі немає Landlock.
settings-plugins-card-no-sandbox-off = rox не може помістити його в пісочницю в цій системі: Landlock вимкнено в ядрі.
settings-plugins-card-no-sandbox-seccomp = rox не може помістити його в пісочницю в цій системі: ядро не вміє фільтрувати те, що програма в нього просить.
settings-plugins-card-no-sandbox-failed = rox не вдалося помістити його в пісочницю: { $error }. Доки ви не закриєте rox, увімкнений він працюватиме так.
settings-plugins-card-asks = Він просить
settings-plugins-card-ask-network = Мережу
settings-plugins-card-ask-network-note = Будь-який комп'ютер: в інтернеті, у вашій локальній мережі або цей. Ваша стільниця та її сеансова шина лишаються недосяжними.
settings-plugins-card-ask-library = Папки вашої медіатеки
settings-plugins-card-ask-folders = Ваші папки: { $folders }
settings-plugins-card-ask-read-note = Лише читання: змінювати їх він не може.
settings-plugins-card-ask-interpreter = Свій інтерпретатор поза системними папками
settings-plugins-card-ask-interpreter-note = Для читання й запуску: { $paths }
settings-plugins-card-gaps = Ядро цієї системи не може йому завадити
settings-plugins-card-gap-signals = Надсилати сигнали rox та іншим вашим програмам
settings-plugins-card-gap-truncate = Спорожнювати файли, які ви можете змінювати
settings-plugins-card-gets = Що йому буде доступно
settings-plugins-card-gets-loose = Від rox він також отримує
settings-plugins-card-gets-signals = Сигнали музики та позиція відтворення
settings-plugins-card-gets-pointer = Ваш вказівник, доки він над його зображенням: рухи, клацання й прокручування
settings-plugins-card-gets-wanted = Сигнали, які rox має обчислювати для нього з музики
settings-plugins-card-gets-wanted-note = Вимірювання на кшталт басу, рівня чи удару бочки. rox пропонує додати ті, яких у вас немає, і нічого не додає без вашої згоди.
settings-plugins-card-gets-wanted-count = { $count ->
    [one] { $count } сигнал
    [few] { $count } сигнали
    [many] { $count } сигналів
   *[other] { $count } сигналу
}
settings-plugins-card-gets-palette = Кольори вашої теми
settings-plugins-card-gets-palette-note = Вони слідують за обкладинкою, доки тема пісні увімкнена.
settings-plugins-card-gets-cover = Обкладинка поточного треку
settings-plugins-card-gets-spectrum = Спектр музики й темп поточного треку
settings-plugins-card-gets-spectrum-note = Наскільки гучна кожна частота, але не сам звук. Темп береться з тегів треку або з власного аналізу rox.
settings-plugins-card-gets-tags = Теги поточного треку
settings-plugins-card-gets-tags-note = Назва, виконавець, альбом, виконавець альбому, жанр, дата, номери треку й диска, тривалість.
settings-plugins-card-adds = Що він додає в rox
settings-plugins-card-adds-source = Джерело для перегляду й відтворення
settings-plugins-card-adds-source-note = { $label }: rox переглядає, шукає, синхронізує й відтворює його через плагін.
settings-plugins-card-adds-scrobbles = Скробблінг того, що він грає
settings-plugins-card-adds-scrobbles-note = У ваші скробблери, доки для нього увімкнено «Скробблити прослуховування».
settings-plugins-card-adds-lyrics = Тексти пісень для його треків
settings-plugins-card-adds-lyrics-note = rox запитує їх, лише коли ви це ввімкнете.
settings-plugins-card-adds-favourites = Улюблене в його сервісі
settings-plugins-card-adds-favourites-note = Сердечко на його треку додає трек в улюблене й там, коли ви ввімкнете «Синхронізувати улюблене».
settings-plugins-card-adds-ratings = Оцінки в його сервісі
settings-plugins-card-adds-ratings-note = Його треки показують оцінку з його сервісу, а ваша оцінка зберігається там.
settings-plugins-card-adds-plays = Прослуховування в його сервісі
settings-plugins-card-adds-plays-note = Він дізнається, коли починається його трек і коли він зараховується як прослуховування, доки для нього увімкнено «Скробблити прослуховування».
settings-plugins-card-adds-play-counts = Лічильники прослуховувань з його сервісу
settings-plugins-card-adds-play-counts-note = Його треки показують, скільки разів їх відтворив його сервіс і коли востаннє, замість підрахунку rox. Історія та статистика зберігають прослуховування самого rox.
settings-plugins-card-adds-playlists = Списки відтворення в його сервісі
settings-plugins-card-adds-playlists-note-read-only = Списки відтворення його сервісу видно в Списках відтворення, їх можна слухати. rox їх не змінює.
settings-plugins-card-adds-playlists-note = Списки відтворення його сервісу видно в Списках відтворення, і ці зміни в rox доходять до сервісу: { $edits }
settings-plugins-card-playlists-create = створення списків
settings-plugins-card-playlists-rename = перейменування
settings-plugins-card-playlists-items = зміна треків
settings-plugins-card-playlists-delete = видалення
settings-plugins-card-adds-actions = Пункти в меню rox
settings-plugins-card-adds-panels = Панелі в «Додати панель»
settings-plugins-card-adds-panels-note = { $panels }, зібрані з панелей rox
settings-plugins-card-panel-runs = Команди, які може виконувати { $panel }
settings-plugins-card-adds-providers = Для будь-якого треку у вашій бібліотеці: { $domains }
settings-plugins-card-adds-providers-note = rox питає, лише коли ви ввімкнете кожне з них.
settings-plugins-card-programs = Програми, які він використовує
settings-plugins-card-program-found = Знайдено на цьому комп'ютері
settings-plugins-card-program-missing = Немає в PATH цього комп'ютера
settings-plugins-card-starts-as = Запускається так
settings-plugins-card-grant-signals = Сигнали музики
settings-plugins-card-grant-pointer = Вказівник
settings-plugins-card-grant-wanted = Сигнали, які просить обчислювати
settings-plugins-card-grant-palette = Кольори теми
settings-plugins-card-grant-cover = Обкладинка
settings-plugins-card-grant-spectrum = Спектр і темп
settings-plugins-card-grant-tags = Теги треку
settings-plugins-card-grant-network = Мережа
settings-plugins-card-grant-library = Папки медіатеки
settings-plugins-card-grant-folders = Ваші папки
settings-plugins-card-changed = Змінилося відтоді, як ви вмикали його востаннє
settings-plugins-card-unchanged = Маніфест не змінився. Змінилися файли плагіна.
settings-plugins-change-entry = Запускається інакше
settings-plugins-switch-on = Увімкнути
settings-plugins-remove-title = Прибрати «{ $name }»?
settings-plugins-remove-body = Його треки, синхронізовані колекції та налаштування зникають, а сам він вимикається. Він лишається встановленим і в цьому списку.
settings-plugins-remove-body-missing = Його треки, синхронізовані колекції та налаштування зникають. Його вже немає в теці плагінів, тож тут він більше не з'явиться.
settings-plugins-remove-tip = Прибрати його треки й налаштування та вимкнути
settings-plugins-remove-missing-tip = Прибрати його треки й налаштування
settings-plugins-uninstall = Видалити
settings-plugins-uninstall-tip = Видалити й перенести його файли в системний смітник
settings-plugins-uninstall-title = Видалити «{ $name }»?
settings-plugins-uninstall-body = Його треки, синхронізовані колекції та налаштування зникають, а його тека переноситься в системний смітник.
settings-plugins-uninstall-package-body = Його треки, синхронізовані колекції та налаштування зникають, а його файл .roxp переноситься в системний смітник.
settings-plugins-uninstall-data = Файли, які він зберіг, лишаються в { $path }.
settings-plugins-uninstall-failed = Не вдалося перенести його файли в смітник, тож він досі встановлений
settings-plugins-renderers-intro = Рендерер це файл .roxr у теці рендерерів або тека, доки ви його пишете. Він малює в панелі «Рендерер», у цілі рендеру або на тлі. Нічого з нього не запускається, доки ви його не ввімкнете, і тоді лише доки він на екрані
settings-plugins-renderers-empty = Рендерерів поки немає. Встановіть .roxr або покладіть теку рендерера в теку рендерерів
settings-plugins-renderers-guide = Посібник із рендерерів
settings-plugins-card-unchanged-renderer = Маніфест не змінився. Змінилися файли рендерера.
settings-plugins-card-sandbox-changed = Відколи ви вмикали його востаннє, змінилося те, що rox може забезпечити в цій системі.
settings-plugins-card-interpreter-moved = Його інтерпретатор лежить за іншим шляхом, ніж коли ви востаннє його вмикали.
settings-plugins-card-kind-renderer = Рендерер
settings-plugins-card-kind-plugin = Плагін
settings-plugins-card-kind-plugin-roles = Плагін: { $roles }
settings-plugins-card-role-source = Джерело
settings-plugins-card-role-panels = Панелі
settings-plugins-card-role-providers = Постачальники
settings-plugins-card-more = Ще
settings-plugins-card-less = Згорнути
settings-plugins-card-mark-new = Нове
settings-plugins-card-mark-removed = Прибрано
settings-plugins-card-mark-changed = Змінено
settings-plugins-card-why-manifest = Його маніфест змінився, але не в тому, про що він просить: в описі, версії чи іншій дрібниці.
settings-plugins-change-capability = Можливість: { $name }
settings-plugins-change-program-item = Програма: { $program }
settings-plugins-change-scrobble = Скробблінг того, що він грає
settings-plugins-change-action = Дія: { $label }
settings-plugins-change-offers = Пропонує { $domain } для вашої бібліотеки
settings-plugins-change-unconfined = Робота поза пісочницею
settings-plugins-folder-music = Музика
settings-plugins-folder-pictures = Зображення
settings-plugins-folder-videos = Відео
settings-plugins-folder-documents = Документи
settings-plugins-folder-downloads = Завантаження
settings-plugins-tier-unconfined = Без пісочниці
settings-plugins-tier-sandboxed = У пісочниці
settings-plugins-tier-sandboxed-asks = У пісочниці, просить доступ: { $what }
settings-plugins-tier-not-here = У цій системі без пісочниці
settings-plugins-tier-asks = Просить доступ: { $what }
settings-plugins-tier-network = мережа
settings-plugins-tier-library = медіатека
settings-plugins-standing-sandbox-changed = Вимкнено: пісочниця змінилася
settings-plugins-card-ask-hosts = { $count ->
    [1] Доступ до мережі лише за цією адресою
   *[other] Доступ до мережі лише за цими адресами
}
settings-plugins-card-hosts-count = { $count ->
    [one] { $count } адреса
    [few] { $count } адреси
    [many] { $count } адрес
   *[other] { $count } адреси
}
settings-plugins-card-host-line = { $host }: { $about }
settings-plugins-card-host-wildcard = будь-яка адреса виду назва.{ $parent }
settings-plugins-card-host-private = комп'ютер у вашій власній мережі
settings-plugins-card-host-plain = звичайний HTTP, без шифрування
settings-plugins-card-gap-hosts = Звертатися до адрес, яких немає в його списку: ця система не може дати йому власну мережу
settings-plugins-card-gap-store = Читати все в /nix/store, разом із дотфайлами, які там зберігає Home Manager: rox не вдалося дізнатися в Nix, які програми встановлено
settings-plugins-card-gaps-windows = Windows не може йому завадити
settings-plugins-card-gaps-system = Ця система не може йому завадити
settings-plugins-card-gap-registry-windows = Читати реєстр, де Windows і ваші програми зберігають свої налаштування
settings-plugins-card-gap-drives-windows = Читати й змінювати все на дисках із файловою системою FAT або exFAT, як у багатьох флешок і карт пам'яті
settings-plugins-card-ask-network-note-windows = Будь-який комп'ютер в інтернеті або у вашій локальній мережі. Програми на цьому комп'ютері та ваша стільниця лишаються недосяжними.
settings-plugins-card-no-sandbox-permissions-windows = rox не може помістити його в пісочницю в цій системі: тека даних rox лежить на диску, який не зберігає дозволів, як-от FAT або exFAT.
settings-plugins-card-no-sandbox-network-drive-windows = rox не може помістити його в пісочницю в цій системі: тека даних rox лежить на мережевому диску.
settings-plugins-card-ask-picked = Теку, яку ви вибираєте в його налаштуваннях
settings-plugins-card-ask-picked-note = { $fields }. Лише читання: змінювати теку він не може. Якщо вибрати іншу на сторінці плагінів, він перезапуститься з нею.
settings-plugins-card-grant-hosts = Адреси, до яких він звертається
settings-plugins-card-grant-picked = Тека на ваш вибір
settings-plugins-card-now-sandboxed = Тепер працює в пісочниці. Ви ввімкнули його, коли плагіни працювали з вашими правами.
settings-plugins-tier-hosts = { $count ->
    [one] { $count } адреса
    [few] { $count } адреси
    [many] { $count } адрес
   *[other] { $count } адреси
}
settings-plugins-tier-picked = теку на ваш вибір
settings-plugins-card-sends-listed = Що він може надіслати туди: { $what }.
settings-plugins-card-sends-any = Що він може надіслати на будь-який комп'ютер: { $what }.
settings-plugins-card-sends-join = {"; "}
settings-plugins-card-sends-library = вміст папок вашої медіатеки
settings-plugins-card-sends-folders = { $count ->
    [one] вміст вашої папки { $folders }
    [few] вміст ваших папок { $folders }
    [many] вміст ваших папок { $folders }
   *[other] вміст ваших папок { $folders }
}
settings-plugins-card-sends-picked = вміст теки, яку ви вибираєте в його налаштуваннях
settings-plugins-card-sends-settings = те, що ви задаєте в його налаштуваннях на сторінці плагінів
settings-plugins-card-sends-settings-secret = те, що ви задаєте в його налаштуваннях на сторінці плагінів, зокрема паролі, які ви там вводите
settings-plugins-card-sends-browsing = те, що ви відкриваєте, шукаєте, відтворюєте й зберігаєте в { $name }
settings-plugins-card-sends-unknown = виконавця й назву пісень, яких немає у вашій медіатеці і які rox шукає в { $name }
settings-plugins-card-sends-action-params = те, що ви заповнюєте, запускаючи пункти меню, які він додає
settings-plugins-card-sends-lyrics = виконавця, назву, альбом і тривалість треків, для яких rox шукає тексти, доки ввімкнено його перемикач «Тексти пісень»
settings-plugins-card-sends-tags = виконавця, назву, альбом і тривалість треків, для яких ви шукаєте теги, доки ввімкнено його перемикач «Пошук тегів»
settings-plugins-card-sends-artists = виконавців, яких показує панель біографії, доки ввімкнено його перемикач «Відомості про виконавця»
settings-plugins-card-sends-cover = обкладинку поточного треку
settings-plugins-card-sends-signals = сигнали музики та позицію відтворення
settings-plugins-card-sends-spectrum = спектр музики й темп поточного треку
settings-plugins-card-sends-playing-tags = теги поточного треку
settings-plugins-card-sends-palette = кольори вашої теми
settings-plugins-card-sends-pointer = ваш вказівник над його зображенням
settings-plugins-card-sends-paths = шляхи до його власних папок, з яких може бути видно ваше ім'я користувача
settings-plugins-refused-title = Він намагався звернутися до адрес, до яких йому не можна
settings-plugins-refused-undeclared = { $target }: цього немає в його маніфесті
settings-plugins-refused-not-plain = { $target }: указаний для HTTPS, запитаний через звичайний HTTP
settings-plugins-refused-private = { $target }: веде до комп'ютера у вашій власній мережі
settings-plugins-refused-special = { $target }: веде до цього комп'ютера або до зарезервованої адреси
settings-plugins-refused-unresolved = { $target }: ім'я не розв'язується
settings-plugins-picked-granted = Пісочниця дає йому читати { $path } і нічого поруч.
settings-plugins-picked-unset = Теку не вибрано, тож він не читає жодної.
settings-plugins-picked-relative = Не надано: укажіть повний шлях до теки.
settings-plugins-picked-missing = Не надано: за цим шляхом немає теки.
settings-plugins-picked-too-wide = Не надано: це ваша домашня тека, тека над нею або дані самого rox.
settings-plugins-renderers-unsandboxed-platform = Тут рендерери працюють як програми з вашими правами: у цій системі rox не має для них пісочниці.
settings-plugins-renderers-unsandboxed-kernel = Тут рендерери працюють як програми з вашими правами: пісочниці rox потрібен Landlock, а в цьому ядрі його немає.
settings-plugins-renderers-unsandboxed-off = Тут рендерери працюють як програми з вашими правами: пісочниці rox потрібен Landlock, а його вимкнено в ядрі.
settings-plugins-renderers-unsandboxed-seccomp = Тут рендерери працюють як програми з вашими правами: пісочниці rox потрібне ядро, яке вміє фільтрувати те, що програма в нього просить, а це ядро не вміє.
settings-plugins-renderers-unsandboxed-failed = Рендерери працюють як програми з вашими правами, доки ви не закриєте rox: не вдалося підготувати пісочницю. { $error }
settings-plugins-renderers-unsandboxed-permissions-windows = Тут рендерери працюють як програми з вашими правами: тека даних rox лежить на диску, який не зберігає дозволів, як-от FAT або exFAT.
settings-plugins-renderers-unsandboxed-network-drive-windows = Тут рендерери працюють як програми з вашими правами: тека даних rox лежить на мережевому диску.
settings-plugins-renderer-failed-title = Цей рендерер не може працювати
settings-plugins-renderer-developer = Режим розробника: доки rox не закрито, зміна в теці цього рендерера схвалюється сама. Зміна його маніфесту і далі вимикає його
settings-plugins-remove-renderer-body-missing = Його налаштування зникають. Його вже немає в теці рендерерів, тож тут він більше не з'явиться.
settings-plugins-remove-renderer-missing-tip = Прибрати його налаштування
settings-plugins-uninstall-renderer-body = Його налаштування й кеш зникають, а його тека переноситься в системний смітник. Панелі й цілі рендеру, які його використовують, нічого не малюють.
settings-plugins-uninstall-renderer-package-body = Його налаштування й кеш зникають, а його файл .roxr переноситься в системний смітник. Панелі й цілі рендеру, які його використовують, нічого не малюють.

## Settings: providers
settings-providers-acoustid = AcoustID
    .description = Зняти відбиток звуку й спитати acoustid.org, що це за запис; кнопка розпізнавання у порівнянні метаданих знаходить видання навіть для файлу, теги якого надто хибні для пошуку
settings-providers-acoustid-key = Ключ AcoustID
settings-providers-acoustid-key-hint = Необов'язково; ця збірка має власний ключ
settings-providers-acoustid-key-placeholder = Ключ застосунку
settings-providers-artist = Last.fm
    .description = Тягнути біографії виконавців, статистику й схожих виконавців для панелі біографії, а портрет - з Deezer; усе лягає в теку даних і потім читається офлайн
settings-providers-deezer = Deezer
    .description = Шукати обкладинки на Deezer, до 1000 пікселів
settings-providers-itunes = iTunes
    .description = Шукати обкладинки в iTunes; пошук у редакторі обкладинок показує збіги, з яких можна вибрати, перш ніж ставити
settings-providers-lastfm-art = Last.fm
    .description = Шукати обкладинки на Last.fm
settings-providers-suggest-covers = Пропонувати відсутні обкладинки
    .description = Якщо ввімкнено, rox виходить у мережу під час відтворення: коли панель «Обкладинка» показує трек з альбому без обкладинки, вона надсилає виконавця й назву альбому до сервісів вище й блідо показує найближчий збіг. Нічого не зберігається, доки ви його не підтвердите. Якщо вимкнено, панель шукає лише на ваше прохання
settings-providers-lrclib = LRCLIB
    .description = Тягнути тексти пісень, яких бракує, з lrclib.net, синхронізовані аркуші там, де вони є
settings-providers-lyrics-intro = Тексти шукаються онлайн лише на ваше прохання, якщо не ввімкнено «Шукати на початку треку»
settings-providers-lyrics-on-start = Шукати на початку треку
    .description = Якщо ввімкнено, rox виходить у мережу під час відтворення: коли починається трек без тексту, він шукає текст і зберігає впевнений збіг, навіть якщо панель тексту не відкрито. Якщо вимкнено, відтворення ніколи не шукає тексти
settings-providers-musicbrainz = MusicBrainz
    .description = Шукати теги на musicbrainz.org; пошук у панелі метаданих показує збіги, які можна підтвердити поле за полем перед записом
settings-providers-save-lyrics = Зберігати завантажені тексти
    .description = Куди зберігається завантажений аркуш: у власну теку даних rox, лишаючи медіатеку чистою, у файл .lrc поруч із треком або у вбудований тег
settings-providers-save-lyrics-data-folder = Тека даних
settings-providers-save-lyrics-sidecar = Файл поруч
settings-providers-save-lyrics-tag = Тег
settings-providers-section-artist = Виконавець
settings-providers-section-cover-art = Обкладинки
settings-providers-section-lyrics = Тексти пісень
settings-providers-section-metadata = Метадані

## Settings: shader
settings-shader-backdrop-all-windows = Усі вікна
    .description = Затінювати тло кожного вікна: налаштування, редактори, діалоги, відділені панелі. Вимкнено лишає це вікнам робочого простору
settings-shader-backdrop-enabled = Шейдер тла
    .description = Пустити музично-реактивний шейдер WGSL по тлу з обкладинки, під усіма панелями. Частина робочого простору, тож він мандрує разом із виглядом
settings-shader-backdrop-fallback-name = Тло
settings-shader-backdrop-run-idle = Працювати в простої
    .description = Малювати й далі, коли нічого не грає. Анімація в будь-якому разі лишається на місці
settings-shader-compile-error-title = Цей шейдер не скомпілювався
settings-shader-unread-title = Не вдалося прочитати файл цього шейдера
settings-shader-eject-error-title = Не вдалося зберегти цей шейдер як файл
settings-shader-image-error-title = Не вдалося завантажити зображення цього шейдера
settings-shader-unapproved-title = Цей шейдер очікує схвалення
settings-shader-unapproved-note = Натисніть «{ shader-edit-here }» вище, щоб прочитати його. Кнопка «{ workspace-dialog-approve-apply }» у редакторі схвалить шейдер і запустить його.
settings-shader-legacy-note = Коли нічого не змаршрутовано, пул заповнює слоти у власному порядку: перший сигнал у слот 0, другий у слот 1 і так далі. Перший доданий вами маршрут перебирає на себе все зіставлення.
settings-shader-overlay-enabled = Шейдер накладки
    .description = Пустити музично-реактивний шейдер WGSL по всьому вікну. Пропонуються лише шейдери, які лишають застосунок під собою придатним до роботи
settings-shader-scene-covers-window = Цей шейдер - сцена, тож він накриває вікно, а не малює поверх нього. Він прийшов із набору або зі старішого конфігу; список вище пропонує лише шейдери, які лишають застосунок придатним до роботи.
settings-shader-screen-all-windows = Усі вікна
    .description = Затінювати й дочірні вікна: налаштування, статистику, еквалайзер, відділені панелі. Зворотний відлік до відкату в будь-якому разі лишається незатіненим
settings-shader-screen-fallback-name = Екран
settings-shader-screen-run-idle = Працювати в простої
    .description = Малювати й далі, коли нічого не грає. Анімація в будь-якому разі лишається на місці. Шейдер, який читає мишу, іде за курсором і зі спиненою музикою без цього; він просто спиняється за пару секунд після вказівника
settings-shader-section-backdrop = Шейдер тла
settings-shader-section-overlay = Шейдер накладки
settings-shader-signals-block = Сигнали
    .description = Який спільний сигнал читає кожен із шістнадцяти слотів шейдера
settings-shader-slots-block = Слоти
    .description = Кожен слот таким, яким він доходить до шейдера; слоти без маршруту - це регулятори, виставлені вручну

## Settings: sources

settings-sources-section-stations = Радіостанції
settings-sources-stations-find = Знайти станції...
settings-sources-stations-import = Імпортувати станції...
settings-sources-stations-intro = Вставте URL потоку й натисніть Enter або «Додати». Станція без назви показує свій URL
settings-sources-stations-name-placeholder = Назва (необов'язково)
settings-sources-stations-none = Станцій ще немає
settings-sources-stations-url-placeholder = URL потоку

## Settings: storage
settings-storage-artist-images = Зображення виконавців
    .description = Портрети, банери й біографії, завантажені для виглядів виконавців (artists/); очищені завантажаться знову, коли вигляд відкриється наступного разу
settings-storage-backups = Резервні копії
    .description = Копії ваших налаштувань і бібліотеки, які rox робить перед тим, як оновлення їх змінить (backup/), по одній теці на кожну версію, з якої він оновлювався. Видаліть теку, коли повертатися до цієї версії вже не збираєтеся
settings-storage-catalog = Каталог
    .description = Індекс треків, який будують сканування: рядок - трек із його тегами, подробицями файлу й будь-якими проміжками з cue, усередині library.db
settings-storage-cover-thumbnails = Мініатюри обкладинок
    .description = Маленькі обкладинки, збережені після першого малювання (thumbs.db); очищені перебудуються, коли доскролите до них
settings-storage-listening-history = Історія прослуховувань
    .description = Кожне відтворення, про яке знає бібліотека: власні та все, що приніс імпорт із Last.fm. Звідси беруться стовпець відтворень, вікно статистики, панель історії й будь-який розумний список, що сортує за відтвореннями
settings-storage-logs = Журнали
    .description = Те, що кожен запуск пише для звітів про вади (logs/rox.log), із перекиданням за розміром, тож файл ніколи не розростається
settings-storage-looks-layouts = Вигляд і розкладки
    .description = Вигляд, яким зараз користується застосунок (workspace.json), а поруч ваші збережені робочі простори й вивантажені файли шейдерів. Мало місця, і кожен байт цього ви налаштували самі
settings-storage-lyrics = Тексти пісень
    .description = Завантажені й відредаговані аркуші, збережені у власному сховищі застосунку (lyrics/), тож теки медіатеки лишаються чистими
settings-storage-measured-tempos = Виміряні темпи
    .description = Темпи, які rox нарахував зі звуку, для треків, у чиїх тегах їх немає; власні числа тегів не чіпаються. Очищення повертає ці треки в список кнопки Проаналізувати те, чого бракує, на сторінці Медіатека, щоб покращений підрахунок бітів міг замінити числа, які записав старіший прохід
settings-storage-model-fallback-this = Ця модель
settings-storage-music-summary = { $tracks }, { $albums }, { $size }
settings-storage-model-weights = Ваги моделей
    .description = Моделі, завантажені для акустичного аналізу (models/). Тягнуть і видаляють їх на сторінці Моделі ML, рядок на модель
settings-storage-ffmpeg = FFmpeg
    .description = FFmpeg, який rox завантажив для конвертації файлів і відтворення відеообкладинок (programs/)
settings-storage-models-empty = Моделі
    .description = Медіатеку ще ніщо не описувало. Це заповниться, коли ввімкнути акустичний аналіз на сторінці Медіатека, і кожна модель, яка відпрацювала, дістане тут свій рядок
settings-storage-music-files = Музичні файли
    .description = Те, що тримають скановані теки; файли лишаються там, де вони є
settings-storage-none = Немає
settings-storage-playlists-history = Списки відтворення й історія
    .description = Ваші списки відтворення з їхнім вмістом, те, що ви грали, і жанрові нотатки медіатеки. Усе це дрібниця поруч із рештою library.db
settings-storage-reclaimable = Місце, яке можна повернути
    .description = Сторінки всередині library.db, які лишили по собі видалення. Нові записи заповнять їх знову, тож файл перестає рости раніше, ніж починає меншати
    .keywords = vacuum стиснення зменшення база даних
settings-storage-section-acoustic = Акустичні описи
settings-storage-section-app-data = Дані застосунку
settings-storage-section-caches = Кеші
settings-storage-section-diagnostics = Діагностика
settings-storage-section-library = Медіатека
settings-storage-section-tempo = Темп
settings-storage-vectors = Вектори
    .description = Скільки важить кожен опис усередині library.db. На медіатеці, якою пройшовся аналіз, це більша частина файлу: пара кілобайтів на трек проти кількох сотень байтів тегів
settings-storage-waveforms = Форми хвилі
    .description = Смуга піків кожного треку, збережена після першого відтворення; очищені декодуються знову при наступному

## Settings: workspace
settings-workspace-apply-failed = Не вдалося застосувати { $name }
settings-workspace-assets-add-failed = Не вдалося додати { $file }
settings-workspace-assets-adding = Додаємо...
settings-workspace-assets-font-too-large = Цей шрифт більший за { $size } МБ, а більше rox не завантажує
settings-workspace-assets-hint = Файли, які зберігаються й експортуються разом із робочим простором. Шейдери беруть звідси свої зображення, а доданий тут шрифт з'являється у списку шрифтів на сторінці «Оформлення»
settings-workspace-assets-kind-font = Шрифти
settings-workspace-assets-kind-image = Зображення
settings-workspace-assets-reveal = Показати теку
settings-workspace-assets-too-many-fonts = У цьому робочому просторі вже стільки шрифтів, скільки завантажує rox
settings-workspace-assets-unknown-kind = Тут робочий простір може містити зображення і шрифти (TTF, OTF). SVG додається в розділі Значки замість вбудованого значка
settings-workspace-icons-doesnt-parse = { $file } не читається як SVG
settings-workspace-icons-embeds-image = { $file } вбудовує зображення, а значок не може його містити
settings-workspace-icons-edit = Змінити значки
settings-workspace-icons-filter = Фільтр значків
settings-workspace-icons-hint = Намалюйте будь-який вбудований значок власним SVG. Збереження чи експорт робочого простору його містить
settings-workspace-icons-none = Жоден значок не підходить
settings-workspace-icons-none-replaced = Немає замінених значків
settings-workspace-icons-not-replaceable = { $name } не є значком, який може замінити робочий простір
settings-workspace-icons-not-svg = { $file } не є файлом .svg
settings-workspace-icons-off = Значки робочого простору вимкнено в Оформленні. Поза цією сторінкою rox малює вбудовані значки
settings-workspace-icons-replace = Замінити
settings-workspace-icons-replaced = Замінені
settings-workspace-icons-reset = Скинути
settings-workspace-icons-too-large = { $file } більший за { $kib } КіБ
settings-workspace-icons-unreadable = Не вдалося прочитати { $file }: { $reason }
settings-workspace-icons-unsaved = Не вдалося зберегти { $file }: { $reason }
settings-workspace-card-author = Автор
settings-workspace-card-author-placeholder = Хто це зробив
settings-workspace-card-created = Створено { $date }
settings-workspace-card-created-updated = Створено { $created }, оновлено { $updated }
settings-workspace-card-description = Опис
settings-workspace-card-description-placeholder = До чого прагне цей вигляд
settings-workspace-card-empty = У цього робочого простору немає картки
settings-workspace-card-forked = На основі { $name }
settings-workspace-card-forked-by = На основі { $name } від { $author }
settings-workspace-card-hint = Картка зберігається у файлі, тож її побачить кожен, з ким ви поділитеся цим виглядом
settings-workspace-card-license = Ліцензія
settings-workspace-card-license-placeholder = Умови, на яких ви цим ділитеся
settings-workspace-card-save = Зберегти картку
settings-workspace-card-updated = Оновлено { $date }
settings-workspace-card-version = Версія
settings-workspace-card-version-placeholder = Ваша власна версія, у чому б ви її не рахували
settings-workspace-card-website = Сайт
settings-workspace-card-website-placeholder = Де це живе
settings-workspace-composition-closed = Вікно робочого простору закрито
settings-workspace-composition-hint = Наведіть на рядок, щоб обвести його у вікні.
composition-window-title = Композиція
icons-window-title = Значки
composition-convert-title = Перетворити на полотно
composition-convert-body = Кладе розкладку цього вікна на полотно, однією сіткою або кожною групою вкладок як окремим елементом, щоб рухати, змінювати розмір і класти шарами серед зображень, тексту, шейдерів і цілей рендеру. Панелі виглядають так само, доки ви не почнете їх розставляти.
composition-convert-undo = Скасувати не можна. Щоб залишити цю розкладку як є, спершу збережіть її: «Робочий простір», потім «Зберегти розкладку».
composition-convert-button = Перетворити...
composition-convert-done = Це вікно вже полотно, а його елементи розставляються в режимі дизайну.
composition-convert-empty = У цьому вікні ще немає панелей, тож перетворювати нічого.
settings-workspace-empty = Ще немає робочих просторів
settings-workspace-global-presets-empty = Ще немає глобальних пресетів
settings-workspace-global-presets-hint = Пресети панелей, збережені як глобальні. Їх бачить кожен робочий простір, а шейдери зберігаються всередині них
settings-workspace-heavy = У розпакованому вигляді займає { $size } МБ, більше за більшість виглядів
settings-workspace-hint = Робочий простір - це цілий вигляд: розкладки, палітра, оформлення. Застосування замінює всі три
settings-workspace-import-failed = Не вдалося імпортувати { $file }
settings-workspace-layout-name-placeholder = Назва розкладки
settings-workspace-layouts-empty = Ще немає розкладок
settings-workspace-layouts-hint = Основна й міні - це ті дві, між якими перемикає кнопка міні-програвача на смузі меню. Розкладка з розміром вікна повертає вікну розмір, з яким її покинули
settings-workspace-name-placeholder = Назва робочого простору
settings-workspace-panel-preset-unknown-kind = Невідома панель
settings-workspace-panel-presets-empty = Ще немає пресетів панелей
settings-workspace-panel-presets-hint-after = у меню будь-якої панелі. Вони належать лише цьому робочому простору; в іншому їх не буде.
settings-workspace-panel-presets-hint-before = По одній налаштованій панелі, збережені з меню самої панелі; повернути їх можна через
settings-workspace-role-mini = Міні
settings-workspace-role-primary = Основна
settings-workspace-role-size = Розмір вікна
settings-workspace-section-assets = Файли
settings-workspace-section-composition = Композиція
settings-workspace-section-global-presets = Глобальні пресети
settings-workspace-section-icons = Значки
settings-workspace-section-layouts = Розкладки
settings-workspace-section-panel-presets = Пресети панелей
settings-workspace-section-workspaces = Робочі простори
settings-workspace-tree-empty-slot = Порожній слот
settings-workspace-tree-split = { $axis ->
        [rows] Рядки
       *[columns] Стовпці
    }
settings-workspace-tree-split-placed = { $place ->
        [top] Угорі
        [middle] Посередині
        [bottom] Унизу
        [left] Ліворуч
        [right] Праворуч
        [row] Рядок { $n }
       *[column] Стовпець { $n }
    }: { $axis ->
        [rows] рядки
       *[columns] стовпці
    }
settings-workspace-tree-tabs = Вкладки
settings-workspace-tree-tabs-showing = Вкладки, на виду: { $name }
settings-workspace-tree-summary-join = { $before }, { $after }
settings-workspace-tree-summary-more = +{ $count }

## Settings: shared
settings-acoustic-analysis-heading = Акустичний аналіз
settings-analyze-nothing-scanned = Ще нічого не скановано для аналізу
settings-common-active = Активна
settings-common-add = Додати
settings-common-analyze-missing = Проаналізувати те, чого бракує
settings-common-built-in = Вбудоване
settings-common-cancel = Скасувати
settings-common-clear = Очистити
settings-common-copy = Копіювати
settings-common-database = База даних
settings-common-delete = Видалити
settings-common-done = Готово
settings-common-download = Завантажити
settings-common-program-folders = Теки програм
    .description = Теки, у яких програми шукаються раніше, ніж у PATH, з розділювачами як у PATH. Додайте сюди теку Homebrew, якщо встановлені через нього програми позначено як відсутні
settings-common-remove = Вилучити
settings-common-rescan = Пересканувати
settings-common-reveal = Показати
settings-common-show-card = Показати картку
settings-common-stop = Спинити
settings-common-stopping = Спиняємо...
settings-common-tags = Теги
settings-common-tracks-count = { $count ->
    [one] { $count } трек
    [few] { $count } треки
    [many] { $count } треків
   *[other] { $count } трека
}
settings-common-use = Узяти
settings-confirm-apply-body = Це замінить ваші розкладки, палітру й оформлення на ті, що в робочому просторі.
settings-confirm-apply-imported-body = Його збережено до ваших робочих просторів. Застосування зараз замінить ваші розкладки, палітру й оформлення на ті, що в ньому.
settings-confirm-clear = Очистити
settings-confirm-clear-embeddings-body = Описи зникнуть, а місце повернеться. Щоб мати їх знову, доведеться прогнати аналіз по кожному треку в медіатеці.
settings-confirm-clear-embeddings-title = Очистити те, що описала «{ $model }»?
settings-confirm-clear-measured-bpm-body = Кожен темп, який з'ясував rox, стане невиміряним; числа з власних тегів ваших файлів лишаться. Щоб мати їх знову, доведеться прогнати прохід темпу по кожному з цих треків.
settings-confirm-clear-measured-bpm-title = Очистити виміряні темпи?
settings-confirm-intake = Задати знову
settings-confirm-intake-body = Дати надходження у вашій медіатеці буде замінено, і повернути їх не можна. Дати змінення могли помінятися після додавання треку, тому файл, який ви пізніше оцінили або в якому змінили теги, може отримати пізнішу дату.
settings-confirm-intake-title = Задати дату надходження знову для всіх треків?
settings-confirm-overwrite-workspace-body = Це замінить збережений робочий простір поточним станом.
settings-confirm-overwrite-workspace-title = Перезаписати робочий простір «{ $name }»?
settings-confirm-remove-subsonic-body = Вхід буде забуто, а треки сервера зникнуть із медіатеки. Щоб повернути їх, доведеться знову підключитися й синхронізувати; вимкнення натомість їх зберігає.
settings-confirm-remove-subsonic-title = Вилучити «{ $name }»?
settings-library-remove-folder-body = Тека та її треки зникають із медіатеки, а файли лишаються на диску.
settings-confirm-delete-workspace-body = Це видалить збережений робочий простір, а поточний вигляд лишиться як є.
settings-confirm-delete-layout-body = Це видалить збережену розкладку, а всі вікна лишаться як є.
settings-confirm-delete-panel-preset-body = Це видалить збережений пресет, а всі панелі лишаться як є.
settings-confirm-delete-asset-body = Файл зникає з робочого простору, і все, що його використовує, лишиться без нього.
settings-dictionary-delete-body = Це видалить завантаження розміром { $size }, а вже романізоване лишиться.
settings-ffmpeg-delete-body = Це видалить завантаження розміром { $size }. Після цього для конвертації файлів і відтворення відеообкладинок знадобиться інший FFmpeg.
settings-mlmodels-delete-body = Це видалить завантаження розміром { $size }, а вже побудовані вектори лишаться.
settings-sidebar-data-folder = Тека даних
settings-sidebar-settings-file = Файл налаштувань

## Menubar
menu-about = Про програму
menu-analyze-tempo = Проаналізувати темп...
menu-application = Застосунок
menu-apply-layout = Застосувати розкладку до цього вікна
menu-apply-workspace = Застосувати робочий простір
menu-build-acoustic = Побудувати акустичні вектори...
menu-chat = IRC
menu-close = Закрити
menu-composition = Композиція
menu-console = Консоль
menu-design-mode = Режим дизайну
menu-discord = Discord
menu-empty-window = Порожнє вікно
menu-equalizer = Еквалайзер
menu-exit = Вийти
menu-fill-sort-names = Заповнити імена для сортування...
menu-help = Довідка
menu-pick-color = Визначити колір
menu-romanize-library = Романізувати медіатеку...
menu-download-lyrics = Завантажити відсутні тексти...
menu-find-duplicates = Знайти дублікати...
menu-go-to-time = Перейти до часу...
menu-tag-genres = Проставити жанри...
menu-health = Стан бібліотеки
menu-power-search = Розширений пошук
menu-quick-play = Пошук
menu-command-palette = Палітра команд
menu-hide-menubar = Ховати смугу меню
menu-show-menubar = Показувати смугу меню
menu-import-workspace = Імпортувати робочий простір...
menu-export-workspace = Експортувати робочий простір...
menu-browse-workspaces = Огляд робочих просторів...
menu-restore-earlier-layout = Повернути попередню розкладку
menu-earlier-layout = { $when } ({ $ago })
menu-library = Медіатека
menu-measure-replaygain = Виміряти ReplayGain...
menu-new-ellipsis = Новий...
menu-new-window = Нове вікно
menu-new-window-from-layout = Нове вікно з розкладки
menu-new-window-from-panel = Нове вікно з панелі
menu-no-layouts = Немає розкладок
menu-no-presets = Немає пресетів
menu-no-workspaces = Немає робочих просторів
menu-os-decorations = Оформлення ОС
menu-overlay-shader = Шейдер накладки
menu-panel-built-in = Вбудовані
menu-panel-new = Нова...
menu-panel-no-layouts = Немає розкладок
menu-panel-no-presets = Немає пресетів
menu-panel-no-workspaces = Немає робочих просторів
menu-panel-title = Меню
menu-panels = Панелі
menu-panels-presets = Пресети
menu-pause = Пауза
menu-playback = Відтворення
menu-remain-in-tray = Лишатися в лотку
menu-report-issue = Повідомити про проблему
menu-rescan-library = Пересканувати медіатеку
menu-save-layout = Зберегти розкладку
menu-save-workspace = Зберегти робочий простір
menu-section-analyze = Аналіз
menu-section-app = Застосунок
menu-section-interface = Інтерфейс
menu-section-layouts = Розкладки
menu-section-maintain = Обслуговування
menu-section-listening = Прослуховування
menu-section-session = Сеанс
menu-section-support = Підтримка
menu-section-track = Трек
menu-section-sleep = Таймер сну
menu-section-tuning = Налаштування
menu-section-built-in-panels = Вбудовані панелі
menu-section-add-on-panels = Додаткові панелі
menu-section-saved = Збережені
menu-settings = Налаштування
menu-signals = Сигнали
menu-song-theming = Тема пісні
menu-stats = Статистика
menu-recap = Хронологія
menu-tasks = Завдання
menu-update-available = Доступне оновлення
menu-welcome = Вітання
menu-window = Вікно
menu-workspace = Робочий простір
menu-workspace-builtin-tag = Вбудований

# The macOS menu bar has no checkmarks, so a toggle row names what picking
# it does to the setting it carries.
native-menu-show = Показати: { $what }
native-menu-hide = Сховати: { $what }
native-menu-turn-on = Увімкнути: { $what }
native-menu-turn-off = Вимкнути: { $what }
native-menu-about = Про програму { $what }
native-menu-check-updates = Перевірити оновлення...
native-menu-show-all = Показати всі

## Workspaces
workspace-apply-body = Це замінить увесь вигляд: розкладки, палітру, оформлення.
workspace-apply-imported-body = Його збережено до ваших робочих просторів. Застосування зараз замінить увесь вигляд: розкладки, палітру, оформлення.
workspace-apply-updated-versions = Версія { $from } → { $to }
workspace-apply-updated-version = Тепер версія { $to }
workspace-apply-updated-body = Оновлення збережено поверх вашої копії з додатків. Якщо застосувати його зараз, воно замінить увесь вигляд: розкладки, палітру, оформлення. «Повернути попередній вигляд» поверне той, що у вас зараз.
workspace-applied-title = Застосовано «{ $name }»
workspace-restored-title = Повернуто «{ $name }»
workspace-applied-body = Замінений вигляд зберігається до наступного застосування.
workspace-restore-previous = Повернути попередній вигляд
workspace-restore-earlier-failed = Не вдалося повернути цю розкладку
workspace-refreshed-title = { $name } оновлено до цієї версії
workspace-refreshed-added = Додано: { $names }.
workspace-refreshed-replaced = Оновлено: { $names }.
workspace-refreshed-removed = Вилучено: { $names }.
workspace-refreshed-undo = Скасувати
workspace-refreshed-undo-failed = Не вдалося скасувати оновлення
workspace-refreshed-part-colours = кольори
workspace-refreshed-part-appearance = оформлення
workspace-refreshed-part-files = файли
workspace-refreshed-part-icons = значки
workspace-refreshed-part-signals = сигнали
workspace-refreshed-part-backdrop-shader = шейдер тла
workspace-refreshed-part-backdrop-renderer = рендерер тла
workspace-refreshed-part-main-layout = основний макет
workspace-refreshed-part-mini-layout = міні-макет
workspace-refreshed-part-screen-shader = екранний шейдер
settings-workspace-from-addons = З додатків
settings-workspace-update-available = Є оновлення
settings-workspace-previous = Останнє застосування замінило «{ $name }». Він зберігається до наступного.
settings-workspace-previous-unnamed = Останнє застосування замінило вигляд без назви. Він зберігається до наступного.
workspace-apply-screen-shader-named = Застосовує шейдер накладки { $name } на все вікно.
workspace-apply-screen-shader-plain = Застосовує шейдер накладки на все вікно.
workspace-apply-icons = { $count ->
    [one] Замінює { $count } вбудований значок
    [few] Замінює { $count } вбудовані значки
    [many] Замінює { $count } вбудованих значків
   *[other] Замінює { $count } вбудованого значка
}
workspace-apply-shader-count = { $count ->
    [one] Містить { $count } шейдер: { $names }
    [few] Містить { $count } шейдери: { $names }
    [many] Містить { $count } шейдерів: { $names }
   *[other] Містить { $count } шейдера: { $names }
}
workspace-apply-shaders-approve-body = Підтвердження дозволяє їм працювати на цій машині. Без них він буде простішим. У будь-якому разі вони лишаться збереженими в робочому просторі.
workspace-apply-shaders-plain-body = Частину вигляду створюють шейдери. Без них він буде простішим. У будь-якому разі вони лишаться збереженими в робочому просторі.
workspace-byline-author = від { $author }
workspace-byline-version = версія { $version }
workspace-context-add-panel = Додати панель
workspace-dialog-apply = Застосувати
workspace-dialog-apply-title = Застосувати «{ $name }»?
workspace-dialog-approve-apply = Підтвердити й застосувати
workspace-dialog-cancel = Скасувати
workspace-dialog-close = Закрити
workspace-dialog-close-title = Закрити «{ $name }»?
workspace-dialog-convert-title = Перетворити цю розкладку на полотно?
workspace-dialog-convert-one = Однією сіткою
workspace-dialog-convert-one-body = «Однією сіткою» лишає розкладку як є, разом із роздільниками, в одній сітці, яку ви рухаєте й змінюєте в розмірі цілком.
workspace-dialog-convert-each = Кожну групу окремо
workspace-dialog-convert-each-body = «Кожну групу окремо» робить із кожної групи вкладок власну сітку, там само, де вона зараз, щоб рухати її, змінювати розмір і класти шарами окремо. Роздільників між групами більше немає, і розмір однієї групи вже не зсуває сусідів.
workspace-dialog-convert-body = В обох випадках панелі виглядають так само, доки ви їх не розставите. Скасувати не можна, тож спершу збережіть розкладку, якщо захочете до неї повернутися.
workspace-convert-already = Це вікно вже полотно.
workspace-convert-empty = Перетворювати нічого: у цьому вікні ще немає панелей.
workspace-export-body = Ці відомості потраплять у файл, і їх побачить кожен, хто його відкриє. Збережений робочий простір теж їх запам’ятає.
workspace-export-body-once = Ці відомості потраплять у файл, і їх побачить кожен, хто його відкриє.
workspace-export-fork = Експортувати як власну версію
    .description = Починається з власних відомостей і вказує оригінал. Вимкніть, щоб залишити назву й відомості оригіналу.
workspace-export-unnamed = Власній версії потрібна власна назва.
workspace-export-name = Назва
workspace-dialog-export = Експорт
workspace-dialog-layout-name-placeholder = Назва розкладки
workspace-dialog-not-now = Не зараз
workspace-dialog-overwrite = Перезаписати
workspace-dialog-overwrite-title = Перезаписати «{ $name }»?
workspace-dialog-delete-title = Видалити «{ $name }»?
workspace-dialog-remove-title = Вилучити «{ $name }»?
workspace-dialog-save = Зберегти
workspace-dialog-save-layout-title = Зберегти розкладку
workspace-dialog-save-workspace-title = Зберегти робочий простір
workspace-dialog-with-shaders = Із шейдерами
workspace-dialog-without-shaders = Без шейдерів
workspace-dialog-workspace-name-placeholder = Назва робочого простору
workspace-drop-add-queue = Додати в чергу
workspace-drop-play-now = Відтворити зараз
workspace-hint-or = або
workspace-hint-then = потім
workspace-import = Імпорт
workspace-launcher-hint = Додайте першу панель, щоб почати збирати, або виберіть готовий вигляд у Робочий простір > Застосувати робочий простір
workspace-launcher-need-help = Потрібна допомога?
workspace-launcher-open-welcome = Відкрити вікно вітання
workspace-launcher-title = Порожнє вікно
workspaces-window-title = Огляд робочих просторів
workspaces-window-heading = Огляд робочих просторів
workspaces-window-lead = Виберіть один, щоб застосувати його. Робочий простір > Повернути попередню розкладку повертає те, що було.
workspaces-window-count = { $count ->
    [one] { $count } робочий простір
    [few] { $count } робочі простори
    [many] { $count } робочих просторів
   *[other] { $count } робочих просторів
}
workspaces-window-shelf-all = Усі
workspaces-window-shelf-built-in = Вбудовані
workspaces-window-shelf-saved = Збережені
workspaces-window-find-placeholder = Пошук робочих просторів
workspaces-window-none = Немає відповідних робочих просторів
workspaces-window-tag-live = Використовується
workspaces-window-export = Експорт
workspaces-window-delete = Видалити
workspaces-window-delete-ask = Видалити { $name }?
workspaces-window-get-more = Отримати ще
workspace-layout-apply-body = Це замінить поточну розкладку цього вікна.
workspace-layout-overwrite-body = Це замінить збережену розкладку поточною.
workspace-layout-preset-restore-failed = Не вдалося відновити пресет розкладки цього вікна, тож воно починає порожнім.
workspace-layout-restore-failed = Не вдалося відновити збережену розкладку, тож це вікно починає порожнім.
workspace-mini-tip-back = Назад до повної розкладки
workspace-mini-tip-shrink = Стиснути до міні-програвача
workspace-overwrite-body = Це замінить збережений робочий простір поточним виглядом.
workspace-panel-locked-close-body = Цю панель зафіксовано на місці. Закриття прибирає її з розкладки.
workspace-trash-title = { $count ->
    [one] Перенести { $count } файл у смітник?
    [few] Перенести { $count } файли у смітник?
    [many] Перенести { $count } файлів у смітник?
   *[other] Перенести { $count } файла у смітник?
}
workspace-trash-body = Перенесені у смітник файли зникають із медіатеки та зі своїх тек і лишаються в системному смітнику, доки його не очистять.
workspace-dialog-trash = У смітник
workspace-trash-done = { $count ->
    [one] Перенесено в смітник { $count } файл
    [few] Перенесено в смітник { $count } файли
    [many] Перенесено в смітник { $count } файлів
   *[other] Перенесено в смітник { $count } файла
}
workspace-trash-failed = Не вдалося перенести у смітник: { $failed } із { $count }
workspace-trash-not-files = У смітник можна перенести лише треки, що є окремим файлом
workspace-save-current = Зберегти поточний
workspace-screen-shader-hint-before = Вимкнути можна будь-коли через
workspace-workspace-restore-failed = Не вдалося відновити розкладку робочого простору, тож це вікно починає порожнім.

## Tasks window
tasks-acoustic-all-described = Усі скановані треки ({ $count }) описано моделлю { $label }
tasks-acoustic-off = Опис того, як звучать треки, вимкнено в Налаштуваннях, у розділі Медіатека
tasks-acoustic-partial = { $label } описує { $embedded } з { $total } сканованих треків
tasks-analyzing = Аналізуємо { $progress }
tasks-bake-writing = Записуємо теги...
tasks-chip-count = { $count ->
    [one] { $count } завдання
    [few] { $count } завдання
    [many] { $count } завдань
   *[other] { $count } завдання
}
tasks-convert-starting = Запускаємо ffmpeg...
tasks-converting = Конвертуємо { $progress }
tasks-count-of-total = { $done } з { $total }
tasks-embedding = Вписуємо { $progress }
tasks-plugin-job = { $action } { $progress }
tasks-estimate-at = { $estimate } при { $workers }
tasks-import-failed = Останній імпорт не вдався: { $error }
tasks-import-reading = Читаємо список loved...
tasks-import-unmatched = Без пари в цій медіатеці: { $count }
tasks-importing = Імпортуємо { $progress }
tasks-job-acoustic = Акустичний аналіз
tasks-job-convert = Конвертація звуку
tasks-job-loved-import = Loved-треки Last.fm
tasks-job-plays-import = Кількість прослуховувань Last.fm
tasks-job-replaygain = ReplayGain
tasks-job-scan = Сканування медіатеки
tasks-job-tempo = Аналіз темпу
tasks-last-pass-stopped = Останній прохід спинився: { $reason }
tasks-last-run-finished = Останній запуск завершено, зроблено { $count }
tasks-last-run-stopped = Останній запуск спинився після { $count }
tasks-library-busy = Медіатека зайнята
tasks-library-scanning = Медіатека сканується
tasks-measuring = Міряємо { $progress }
tasks-model-downloading = Модель ще завантажується
tasks-no-library-window = Жодного вікна медіатеки не відкрито, тож звідси це не запустити
tasks-nothing-to-measure = Ще нічого не скановано для вимірювання
tasks-nothing-to-analyze = Ще нічого не скановано для аналізу
tasks-rg-all-gain = Усі треки ({ $count }) мають підсилення, з яким грати
tasks-rg-partial = { $missing } з { $total } треків без підсилення
tasks-scan-folder-count = { $count ->
    [one] { $count } тека
    [few] { $count } теки
    [many] { $count } тек
   *[other] { $count } теки
}
tasks-scan-last-scanned = { $folders }, скановано { $ago } тому
tasks-scan-never-scanned = { $folders }, жодного разу не скановано
tasks-scan-no-folders = Ще не додано жодної теки. Додайте її в Налаштуваннях, у розділі Медіатека
tasks-start-analyze-missing = Проаналізувати те, чого бракує
tasks-start-measure-missing = Виміряти те, чого бракує
tasks-start-rescan = Пересканувати
tasks-stop = Спинити
tasks-stopping = Спиняємо...
tasks-tempo-all = Усі треки ({ $count }) мають темп
tasks-tempo-counted = Треків із темпом: { $count }
tasks-tempo-off = З'ясування того, як швидко йдуть треки, вимкнено в Налаштуваннях, у розділі Медіатека
tasks-tempo-partial = { $missing } з { $total } треків без темпу
tasks-tempo-refused = Треків, у яких rox не розчув ритму: { $count }
tasks-timing = Міряємо час { $progress }
tasks-filling = Заповнення { $progress }
tasks-job-sortnames = Імена для сортування
tasks-sortnames-all = Усі виконавці ({ $count }) мають ім'я для сортування
tasks-sortnames-non-latin = , з них не латиницею: { $count }, { $estimate }
tasks-sortnames-nothing = Ще нічого не скановано для пошуку
tasks-sortnames-partial = { $missing } з { $total } виконавців без імені для сортування
tasks-start-fill-missing = Заповнити те, чого бракує
tasks-job-romanize = Романізація
tasks-reading-takes = , їх читання займе { $estimate }
tasks-romanize-all = Імена для сортування є в усіх { $count } назв, альбомів та виконавців
tasks-romanize-nothing = Ще нічого не скановано для читання
tasks-romanize-partial = { $missing } з { $total } назв, альбомів та виконавців без імені для сортування
tasks-romanizing = Читання { $progress }
tasks-romanize-skipped = Пропущено без японського словника: { $count }
tasks-romanize-skipping = Із них { $kanji } — кандзі, їм потрібен японський словник із Налаштування > Медіатека
tasks-start-romanize = Романізувати
tasks-tip = Відкрити завдання медіатеки
tasks-window-title = rox - Завдання
tasks-working-out-missing = З'ясовуємо, чого бракує

## Stats window
stats-artist-chip = Виконавець: { $artist }
stats-artist-clear = Повернутися до всього
stats-artists-aside = натисніть на виконавця, щоб показати лише його
stats-bars-daily = Стовпці по днях, клацніть один, щоб відкрити день
stats-bars-days = Стовпці по { $days } дн., клацніть один, щоб відкрити період
stats-bars-hourly = Стовпці по годинах, ближче не наблизити
stats-bars-hours = Стовпці по { $hours } год, клацніть один, щоб відкрити його день
stats-bars-weekly = Стовпці по тижнях, клацніть один, щоб відкрити тиждень
stats-bucket-days = з { $from } по { $to }
stats-bucket-hours = { $date }, з { $from } до { $to }
stats-bucket-listens = { $count ->
    [one] { $count } прослуховування ({ $date })
    [few] { $count } прослуховування ({ $date })
    [many] { $count } прослуховувань ({ $date })
   *[other] { $count } прослуховування ({ $date })
}
stats-bucket-time = { $time } ({ $date })
stats-card-and = і { $rest }
stats-change-against = { $period ->
    [week] порівняно з тижнем до того
    [month] порівняно з 30 днями до того
    [year] порівняно з роком до того
    [day] порівняно з днем до того
   *[days] { $days ->
        [one] порівняно з { $days } днем до того
        [few] порівняно з { $days } днями до того
        [many] порівняно з { $days } днями до того
       *[other] порівняно з { $days } днями до того
    }
}
stats-change-none = { $period ->
    [week] за тиждень до того нічого
    [month] за 30 днів до того нічого
    [year] за рік до того нічого
    [day] напередодні нічого
   *[days] { $days ->
        [one] за { $days } день до того нічого
        [few] за { $days } дні до того нічого
        [many] за { $days } днів до того нічого
       *[other] за { $days } дня до того нічого
    }
}
stats-chart-end-day = Північ
stats-chart-start-all = Перше прослуховування
stats-chart-start-month = 30 днів тому
stats-chart-start-week = 7 днів тому
stats-chart-start-year = Рік тому
stats-click-opens = Клік відкриває статистику
stats-click-section = Клік
stats-count-menu = Підрахунок
    .description = За яким останнім проміжком число рахує прослуховування; список при наведенні завжди показує їх усі
stats-empty-all = Ще немає прослуховувань
stats-empty-range = У цьому проміжку немає прослуховувань
stats-empty-repeats = У цьому проміжку жоден трек не прослухано більше одного разу
stats-headline-artist = { $artist }, { $range }
stats-library-aside = що у вас є, але не звучить
stats-library-held = { $tracks } треків, { $size } у пам'яті
stats-library-never = жодного разу не прослухані
stats-library-never-play = Перемішати
stats-library-once = прослухані один раз
stats-library-once-play = Дати другий шанс
stats-library-played = { $count ->
    [one] { $played } з { $tracks } треку прослухані хоча б раз
    [few] { $played } з { $tracks } треків прослухані хоча б раз
    [many] { $played } з { $tracks } треків прослухані хоча б раз
   *[other] { $played } з { $tracks } треку прослухані хоча б раз
}
stats-library-quiet = { $count ->
    [one] альбом не звучав рік
    [few] альбоми не звучали рік
    [many] альбомів не звучали рік
   *[other] альбому не звучали рік
}
stats-library-quiet-play = Увімкнути один
stats-measure-plays = Прослуховування
stats-measure-time = Час
stats-now = Зараз
stats-open = Відкрити статистику
stats-open-on-click = Відкривати статистику кліком
    .description = Клікніть віджет, щоб відкрити вікно статистики, повний запис прослуханого
stats-play-these-tracks = Відтворити ці треки
stats-play-this-track = Відтворити цей трек
stats-plays-count = { $count ->
    [one] { $count } прослуховування
    [few] { $count } прослуховування
    [many] { $count } прослуховувань
   *[other] { $count } прослуховування
}
stats-range-all = За весь час
stats-range-all-short = Усе
stats-range-day-short = День
stats-range-month = Цього місяця
stats-range-month-short = Місяць
stats-range-span = З { $from } по { $to }
stats-range-today = Сьогодні
stats-range-week = Цього тижня
stats-range-week-short = Тиждень
stats-range-year = Цього року
stats-range-year-short = Рік
stats-rank-new = новий
stats-readout-section = Показник
stats-section-albums-by = Топ альбомів виконавця { $artist }
stats-section-alongside = Звучали поруч
stats-section-genres-of = Топ жанрів виконавця { $artist }
stats-section-last-listens = Останні прослуховування
stats-section-library = Ваша медіатека
stats-section-listens = Прослуховування
stats-section-listens-over-time = Прослуховування з часом
stats-section-recent-listens = Недавні прослуховування
stats-section-time = Час прослуховування
stats-section-time-over-time = Час прослуховування за періодами
stats-section-top-albums = Топ альбомів
stats-section-top-artists = Топ виконавців
stats-section-top-genres = Топ жанрів
stats-section-top-playlists = Найкращі плейлисти
stats-section-top-stations = Найкращі станції
stats-section-top-tracks = Топ треків
stats-section-tracks-by = Топ треків виконавця { $artist }
stats-show-change = Показувати зміну
    .description = Додати позначку про те, як проміжок виглядає проти попереднього, вгору чи вниз; за весь час позаду нічого немає
stats-show-number = Показувати число
    .description = Малювати число поруч зі значком; вимкнено лишає голий значок, а числа показує при наведенні
stats-since = з { $date }
stats-station-no-songs = За цей період назв пісень не прозвучало
stats-title = Віджет статистики
stats-tooltip-listens = Прослуховування
stats-unknown-row = Немає у вашій бібліотеці; увімкніть його з панелі «Історія»
stats-window-title = rox - Статистика

## Хронологія: календарний рік слухання на одній сторінці

recap-all-headline = З { $year } року музика звучала { $time }
recap-all-rows = Одна лінія на рік
recap-all-rows-sub = натисніть на рік, щоб відкрити його
recap-all-years = Усі роки
recap-arrivals = Новинки
recap-arrivals-sub = альбоми в тому порядку, в якому вони з'явилися
recap-breadth = Широта
recap-breadth-albums = Альбоми
recap-breadth-artists = Виконавці
recap-breadth-before = { $count } у { $year }
recap-breadth-mark = Позначка показує рівень { $year } року
recap-breadth-songs = Пісні
recap-breadth-sub = скільки різної музики
recap-card-day = Найдовший день
recap-card-hour = Найактивніша година
recap-card-measured = Виміряно vs оцінено
recap-card-month = Найактивніший місяць
recap-card-new = Вперше почуте
recap-card-weekday = Найактивніший день тижня
recap-click-play = Натисніть, щоб відтворити
recap-clock = Годинник прослуховування
recap-clock-usual = Зазвичай { $hour }
recap-colours = Кольори жанрів
recap-colours-shift = Зсув
recap-colours-spectrum = Спектр
recap-colours-tonal = Тональний
recap-copy = Копіювати зображення
recap-day-headline = { $day }: музика звучала { $time }
recap-day-longest = Найдовший день { $year } року
recap-days = День за днем
recap-days-hint = Натисніть на день, щоб відкрити його
recap-days-sub = кожен день у кольорі того, кому він дістався
recap-decade = { $year }-ті
recap-decade-unknown = Невідомо
recap-decades = Музика за десятиліттями
recap-decades-sub = коли вийшло те, що ви слухали
recap-empty = Ще нічого не прослухано
recap-eras = Періоди
recap-eras-sub = кому належав рік і коли
recap-estimated = { $time } пораховано за довжиною треку
recap-genres = Жанри протягом року
recap-genres-hint = Натисніть на місяць, щоб відкрити його
recap-genres-sub = з чого складалися місяці
recap-habit-concentration = Концентрація
recap-habit-concentration-means = Час на десять найпрослуховуваніших виконавців
recap-habit-consistency = Сталість
recap-habit-consistency-means = Дні, коли ви щось слухали
recap-habit-discovery = Відкриття
recap-habit-discovery-means = Час на пісні, нові для вас
recap-habit-replay = Повтори
recap-habit-replay-means = Прослуховування, які були повторами
recap-habit-variance = Розкид
recap-habit-variance-means = Наскільки нерівними були дні
recap-habits = Відбиток
recap-habits-hint = Сталість: дні, коли ви щось слухали. Відкриття: час на пісні, нові для вас. Розкид: наскільки нерівними були дні. Концентрація: час на десять найпрослуховуваніших виконавців. Повтори: прослуховування, які були повторами.
recap-headline = У { $year } році музика звучала { $time }
recap-hours = Година за годиною
recap-image-failed = Не вдалося створити зображення: { $error }
recap-lifelines = Лінії життя
recap-lifelines-sub = перше прослуховування, останнє і пік
recap-measured = { $time } виміряно під час відтворення
recap-moment-arrival = { $songs ->
    [one] З'являється { $artist }: { $songs } пісня за день, раніше не звучала
    [few] З'являється { $artist }: { $songs } пісні за день, раніше жодна не звучала
    [many] З'являється { $artist }: { $songs } пісень за день, раніше жодна не звучала
   *[other] З'являється { $artist }: { $songs } пісні за день, раніше жодна не звучала
}
recap-moment-first = Перше прослуховування року: { $title }, { $artist }
recap-moment-longest = Найдовший день: { $time }
recap-moment-return = { $months ->
    [one] { $artist } повертається після { $months } місяця тиші
    [few] { $artist } повертається після { $months } місяців тиші
    [many] { $artist } повертається після { $months } місяців тиші
   *[other] { $artist } повертається після { $months } місяця тиші
}
recap-moment-return-years = { $years ->
    [one] { $artist } повертається після { $years } року тиші
    [few] { $artist } повертається після { $years } років тиші
    [many] { $artist } повертається після { $years } років тиші
   *[other] { $artist } повертається після { $years } року тиші
}
recap-moment-whole = { $times ->
    [one] { $album }: від початку до кінця
    [few] { $album }: від початку до кінця { $times } рази
    [many] { $album }: від початку до кінця { $times } разів
   *[other] { $album }: від початку до кінця { $times } рази
}
recap-moments = Моменти
recap-moments-sub = з датою, і кожен можна повторити
recap-month-busiest = Найнасиченіший місяць { $year } року
recap-month-headline = { $month }: музика звучала { $time }
recap-month-of-year = { $month } { $year }
recap-month-share = { $share } від { $year } року
recap-new-artists = { $count ->
    [one] { $count } новий виконавець
    [few] { $count } нові виконавці
    [many] { $count } нових виконавців
   *[other] { $count } нового виконавця
}
recap-new-songs = { $count ->
    [one] { $count } нова пісня
    [few] { $count } нові пісні
    [many] { $count } нових пісень
   *[other] { $count } нової пісні
}
recap-open = Хронологія
recap-replay = Повторити
recap-replay-day = Повторити день
recap-replay-nothing = У бібліотеці немає нічого з того, що звучало тоді
recap-replay-week = Повторити тиждень
recap-ridges = Одна лінія на тиждень, січень позаду і грудень попереду, з понеділка до неділі зліва направо, піднімається з годинами слухання
recap-ridges-hint = Наведіть на лінію, щоб побачити, що ви слухали того тижня, і натисніть, щоб відкрити його
recap-ridges-rows = Один рядок на тиждень, січень угорі і грудень унизу, з понеділка до неділі зліва направо, тим щільніше, що більше ви слухали
recap-ridges-rows-hint = Наведіть на рядок, щоб побачити, що ви слухали того тижня, і натисніть, щоб відкрити його
recap-save = Зберегти зображення
recap-sittings-hint = Кожен блок це один сеанс, а натискання повторює з нього
recap-style = Стиль
recap-style-plate = Пластина
recap-style-poster = Постер
recap-style-print = Друк
recap-style-vector = Вектор
recap-style-wire = Каркас
recap-taste = Як змінювався ваш смак
recap-taste-hint = Кожен рік намальовано однакової висоти, тож і тихий рік показує, з чого він складався
recap-taste-sub = час кожного року за жанрами, як частка цього року
recap-thats = Це { $span }
recap-tip-time = { $what }: { $time }
recap-usual-year = Ваш звичайний рік
recap-weeks = Тиждень за тижнем
recap-window-title = rox - Хронологія
recap-week = { $from } до { $to }
recap-week-busiest = Найнасиченіший тиждень { $year } року
recap-week-click = Натисніть, щоб відкрити цей тиждень
recap-week-day = { $day }: { $time }
recap-week-day-artist = { $day }: { $time }, найбільше { $artist }
recap-week-days-sub = кожна година тим яскравіша, що більше ви слухали
recap-week-headline = Того тижня музика звучала { $time }
recap-week-most = Найчастіше цього тижня
recap-week-nothing = З цього тижня в бібліотеці нічого відтворити
recap-week-quiet = Нічого не слухали
recap-week-song = { $title }, { $artist }
recap-year-label = Рік
stats-export-range = Експортувати прослуховування: { $range }
stats-export-artist = Лише { $artist }
stats-export-csv = CSV
stats-export-json = JSON
stats-export-failed = Не вдалося експортувати прослуховування

## Панель привітання і картки віджета статистики

greeting-afternoon = Доброго дня
greeting-afternoon-from = День з
    .description = Година, з якої починається денне привітання
greeting-evening = Доброго вечора
greeting-evening-from = Вечір з
    .description = Година, з якої починається вечірнє привітання
greeting-hours-section = Години
greeting-morning = Доброго ранку
greeting-morning-from = Ранок з
    .description = Година за годинником цього комп'ютера, з якої починається ранкове привітання
greeting-night = Не спиться?
greeting-night-from = Ніч з
    .description = Година, з якої починається нічне привітання. Два привітання на одну годину прибирають раніше
greeting-show-totals = Показувати підсумки бібліотеки
    .description = Рядок під привітанням із кількістю треків, альбомів, виконавців і загальним часом бібліотеки
greeting-text-section = Текст
greeting-text-size = Розмір тексту
greeting-title = Привітання
greeting-totals = { $tracks }, { $albums }, { $artists }, { $time }
stats-card-icons = Значки карток
    .description = Значок поруч із підписом кожної картки
stats-card-none = Поки нічого
stats-card-plays = Прослуховування
stats-card-top-album = Головний альбом
stats-card-top-artist = Головний виконавець
stats-cards-section = Картки
stats-layout = Вигляд
    .description = Компактно ставить значок і число в один рядок; Картки малює кожен показник карткою в ряду з переносом
stats-layout-cards = Картки
stats-layout-compact = Компактно

## Очищення історії прослуховувань: підтвердження, яке показують вікно
## статистики та сторінка сховища, і число в їхніх рядках.

listens-clear-body = { $imported } з { $total } прослуховувань надійшли з імпорту Last.fm: з датою там, де її знав обліковий запис, і розкидані по роках там, де лишилося саме число. Очистити лише їх означає зберегти прослуховування, які rox бачив сам; очистити все означає лишити бібліотеку без історії.
listens-clear-body-plain = { $listens }, жодного з імпорту: rox бачив кожне сам. Очищення лишить бібліотеку без історії.
listens-clear-button = Очистити історію
listens-clear-everything = Очистити все
listens-clear-imported = Очистити імпортовані
listens-clear-title = Очистити історію прослуховувань?
listens-count = { $count ->
    [one] { $count } прослуховування
    [few] { $count } прослуховування
    [many] { $count } прослуховувань
   *[other] { $count } прослуховування
}

## Library health window

health-caption-art = { $albums } з { $total }, { $tracks }
health-caption-duplicates = { $groups } на { $tracks }
health-caption-formats = { $unwritable } з { $total }
health-caption-gaps = { $albums } з { $total }
health-caption-missing = { $missing } відсутні з { $total }
health-caption-sort = Виконавці альбому { $album_artists }, альбоми { $albums }, назви { $titles }
health-caption-split = { $tagged } з тегами, { $measured } виміряно, { $missing } відсутні
health-caption-split-refused = { $tagged } з тегами, { $measured } виміряно, { $missing } відсутні, { $refused } без ритму
health-checks-menu = Теги, які рахуються
    .description = Які з п'яти основних тегів рахує показник; список при наведенні завжди показує їх усі
health-click-opens = Клік відкриває стан бібліотеки
health-click-section = Клік
health-complete = Пропусків немає
health-count-groups = { $count ->
    [one] { $count } група
    [few] { $count } групи
    [many] { $count } груп
   *[other] { $count } групи
}
health-desc-acoustic = Треки без акустичного відбитка: схоже за звучанням для них не підібрати.
health-desc-art = Альбоми без обкладинки: ні всередині файлів, ні картинкою поруч із ними.
health-desc-duplicates = Групи треків з однаковим виконавцем і назвою та приблизно однаковою тривалістю.
health-desc-gaps = Альбоми, у нумерації треків яких пропущено номер або трек не має номера взагалі.
health-desc-genre = Треки, у файлах яких не вказано жанр.
health-desc-rating = Треки, яким ви ще не поставили оцінку.
health-desc-replaygain = Треки без заміру гучності: вони звучать гучніше або тихіше за решту.
health-desc-sort-names = Скільки імен мають ім'я для сортування, тобто написання, яке визначає місце в алфавітному порядку.
health-desc-tempo = Треки без темпу, і саме його читають сортування та добір за BPM.
health-desc-writable = Треки у форматах, які rox читає, але не може записати в них теги. Рідкісний різновид фрагментованих MP4 теж відмовляє у записі, і тут він не врахований.
health-desc-year = Треки без року випуску.
health-drill = Показати ці
health-fix-analyze = Проаналізувати те, чого бракує
health-fix-duplicates = Відкрити дублікати
health-fix-genres = Проставити жанри
health-fix-measure = Виміряти те, чого бракує
health-fix-fill = Заповнити те, чого бракує
health-measuring-art = Перевіряємо обкладинки, { $done } з { $total }
health-measuring-duplicates = Шукаємо збіги дублікатів
health-measuring-formats = Читаємо формати файлів
health-measuring-gaps = Перевіряємо номери треків
health-open = Відкрити стан бібліотеки
health-open-on-click = Відкривати стан бібліотеки кліком
    .description = Клікніть віджет, щоб відкрити вікно стану бібліотеки, де розкладено покриття
health-overview-complete = { $complete } з { $total } повністю з тегами
health-overview-missing = { $missing } відсутні
health-readout-section = Показник
health-running = Виконується
health-section-audio = Аудіо
health-section-files = Файли та структура
health-section-overview = Огляд
health-section-tags = Теги
health-show-percent = Показувати відсоток
    .description = Малювати покриття поруч зі значком; вимкнено лишає голий значок, а числа показує при наведенні
health-tile-acoustic = Акустичні вектори
health-tile-album = Альбом
health-tile-art = Обкладинка альбому
health-tile-artist = Виконавець
health-tile-duplicates = Дублікати
health-tile-gaps = Пропуски в альбомах
health-tile-genre = Жанр
health-tile-rating = Оцінка
health-tile-replaygain = ReplayGain
health-tile-sort-names = Імена для сортування
health-tile-tempo = Темп
health-tile-writable = Без підтримки
health-tile-year = Рік
health-tile-title = Назва
health-tooltip-missing = Відсутні теги
health-waiting = Очікування
health-widget-title = Віджет стану
health-window-title = rox - Стан бібліотеки

## Power search window

power-search-open = Відкрити в розширеному пошуку
power-search-hide-column = Сховати стовпець
power-search-save = Зберегти як
search-seed-caption = { $source }: { $count }
search-window-title = rox - Розширений пошук

## About window
about-back = Назад
about-check-failed = Не вдалося дістатися GitHub
about-check-for-updates = Перевірити оновлення
about-checking = Перевіряємо...
about-download = Завантажити
about-downloading = Завантажуємо... { $percent }%
about-get-it = Отримати
about-license-lead = rox - вільне програмне забезпечення під GNU AGPLv3. Вихідний код на
about-major-backup = Копії змінених файлів лишаються в теці backup/{ $current } у вашій теці даних.
about-major-candidate = Це кандидат у випуски.
about-major-confirm = Завантажити й установити
about-major-converts = v{ $version } перетворює налаштування, робочі простори й медіатеку на новий формат, який rox v{ $major } не зможе прочитати.
about-major-elsewhere = Вийшла нова основна версія v{ $version }. Вона встановлюється з останнього випуску rox v{ $major }.
about-major-update = Оновити до v{ $version }
about-notice-lead = Разом із програмою ви мали отримати копію ліцензії. Якщо ні, дивіться
about-release-notes = Нотатки випуску
about-restart-now = Перезапустити зараз
about-third-party = Ліцензії компонентів
about-up-to-date = У вас найновіша версія
about-update-failed = Оновлення не вдалося: { $error }
about-version-available = Доступна версія { $version }
about-version-ready = Версія { $version } готова
about-window-title = rox - Про програму

## FFmpeg setup window

ffmpeg-setup-open = Налаштувати FFmpeg...
ffmpeg-setup-title = Налаштування FFmpeg
ffmpeg-setup-about = rox використовує FFmpeg, щоб конвертувати файли й відтворювати відеообкладинки.
ffmpeg-setup-missing = На цьому комп'ютері його не встановлено.
ffmpeg-setup-set-path = FFmpeg, указаний у налаштуваннях, не запускається: { $path }. Завантаження очистить це налаштування.
ffmpeg-setup-label-download = Завантаження
ffmpeg-setup-label-from = Джерело
ffmpeg-setup-label-license = Ліцензія
ffmpeg-setup-label-folder = Тека
ffmpeg-setup-download = FFmpeg { $version }, { $size } ({ $disk } на диску)
ffmpeg-setup-from-imageio = { $host }, пакет проєкту imageio
ffmpeg-setup-from-riedl = { $host }, збірка Мартіна Рідля (Martin Riedl)
ffmpeg-setup-license = GPL версії 3 або новішої
ffmpeg-setup-choose = Вибрати файл...
ffmpeg-setup-testing = Перевіряємо, чи запускається файл
ffmpeg-setup-downloading = Завантажуємо FFmpeg: { $done } з { $total }
ffmpeg-setup-wrong-file = Завантажений файл не той, якого очікує rox, тому його видалено. Нічого не встановлено.
ffmpeg-setup-wont-run = FFmpeg завантажено, але в цій системі він не запускається, тому його видалено.
ffmpeg-setup-failed = Не вдалося завантажити FFmpeg: { $reason }
ffmpeg-setup-no-build = Для цієї системи немає завантаження FFmpeg. Установіть FFmpeg самостійно або виберіть його файл.
ffmpeg-setup-ready = FFmpeg готовий.

## Licenses window

licenses-none-match = Нічого не знайдено.
licenses-repository = Репозиторій
licenses-search = Пошук за назвою або ліцензією
licenses-source = Джерело
licenses-unnamed = Ліцензію не вказано
licenses-window-title = rox - Ліцензії

## Launch failures
launch-window-failed = rox не вдалося відкрити вікно: { $reason }. Перевірте, що rox запущено всередині сеансу робочого столу.
launch-no-display = rox ніде відкрити вікно: не задано ні WAYLAND_DISPLAY, ні DISPLAY. Запустіть rox усередині сеансу робочого столу.
launch-no-wayland = rox не вдалося під'єднатися до композитора Wayland за адресою { $socket }. Перевірте, що сеанс робочого столу запущено і WAYLAND_DISPLAY вказує на його сокет.
launch-no-wayland-x11 = DISPLAY теж задано: приберіть WAYLAND_DISPLAY, щоб запустити rox під X11.
launch-no-x11 = rox не вдалося під'єднатися до дисплея X11 { $display }: { $reason }. Перевірте, що X-сервер запущено і цьому користувачу дозволено під'єднуватися.
launch-no-gpu = rox не вдалося запустити графічний драйвер: { $reason }. Перевірте, що для цієї відеокарти встановлено драйвер Vulkan.
launch-not-answering = rox уже запущено з цією текою даних, але він не відповів за 5 секунд. Якщо його вікно не відповідає, закрийте його або завершіть процес, а тоді знову запустіть rox.
launch-not-answering-pid = Його ідентифікатор процесу: { $pid }.
launch-consent-title = Перетворити ці дані для rox v2?
launch-consent = Цю теку даних востаннє використовувала v{ $version }.
launch-consent-copies = Спочатку rox копіює файли v{ $version } до теки backup/{ $version } у теці даних.
launch-consent-changes = Потім він перетворює налаштування, робочі простори й медіатеку на новий формат, який rox v1 не зможе прочитати.
launch-consent-convert = Перетворити
launch-consent-no-window = Щоб запитати про це, rox потрібне вікно. Нічого не змінено.
launch-refused-older-title = Для цих даних спершу потрібна v{ $version }
launch-refused-older = rox v2 відкриває дані, збережені v{ $version }. Цю теку даних востаннє використовувала старіша версія. Оновіться до v{ $version }, відкрийте її один раз, а тоді знову запустіть rox v2. Ваші дані не змінено.
launch-refused-older-files = rox v2 відкриває дані, збережені v{ $version }. Деякі файли в цій теці даних лишилися від старішої версії. Відкрийте її один раз у v{ $version }, а тоді знову запустіть rox v2. Ваші дані не змінено.
launch-refused-older-stamped = rox v2 відкриває дані, збережені v{ $version }. Цю теку даних востаннє використовувала v{ $found }. Оновіться до v{ $version }, відкрийте її один раз, а тоді знову запустіть rox v2. Ваші дані не змінено.
launch-refused-newer-title = Ці дані від новішої версії rox
launch-refused-newer = Цю теку даних зберегла новіша версія rox. Оновіть rox, щоб відкрити її. Ваші дані не змінено.
launch-refused-backup-title = rox не вдалося створити резервну копію даних
launch-refused-backup = Перш ніж щось змінювати, rox v2 копіює файли, залишені v{ $version }, до backup/{ $version } у теці даних. Копіювання не вдалося: { $reason }. Ваші дані не змінено.
launch-refused-stamp-title = rox v2 не вдалося прийняти цю теку даних
launch-refused-stamp = rox v2 скопіював ваші файли v{ $version } до теки backup/{ $version }, але потім не зміг записати свою позначку в теку даних. Запис не вдався: { $reason }. Нічого не перетворено. Перевірте, що в теку можна записувати, і знову запустіть rox v2.
launch-refused-running-title = Спершу закрийте старий rox
launch-refused-running = З цією текою даних працює старий rox. Закрийте його, а тоді запустіть rox v2. Ваші дані не змінено.
launch-refused-folder = Тека даних: { $folder }
launch-open-folder = Відкрити теку
launch-refused-get = Завантажити v{ $version }
launch-refused-get-latest = Завантажити найновіший rox
launch-refused-quit = Вийти

## Welcome window
welcome-add-folder = Додати теку
welcome-and = і
welcome-back = Назад
welcome-card-menubar-title = Смуга меню
welcome-card-music-title = Музика
welcome-card-panels-title = Панелі
welcome-card-playback-title = Відтворення
welcome-card-rearranging-title = Перестановка
welcome-card-settings-title = Налаштування
welcome-close = Закрити
welcome-design-mode-note = Режим дизайну дає змогу додавати й переміщувати панелі. Увімкніть його кнопкою біля лівого краю смуги меню.
welcome-done = Готово
welcome-drop-note = Киньте її на край панелі, щоб поділити там, на середину, щоб стати в одну групу вкладок, або поза вікно, щоб зробити з неї власне вікно.
welcome-key-left-click = Лівий клік
welcome-key-middle-mouse = Середня кнопка
welcome-layout-note = Збережіть розстановку як розкладку; робочий простір збирає розкладки й палітру в один вигляд, яким можна поділитися.
welcome-menu-add = Додати до меню програм
welcome-menu-failed = Не вдалося додати пункт меню
welcome-menu-not-now = Не зараз
welcome-menu-note = AppImage сам себе не реєструє. Це додасть ярлик запуску й прив'язки аудіофайлів; поза домашньою текою нічого не зміниться.
welcome-menu-title = Додати rox до меню програм?
welcome-menubar-after = двічі, щоб вона лишилася.
welcome-menubar-before = Коли смугу меню приховано, затисніть
welcome-menubar-mid = щоб підняти її над доком, або натисніть
welcome-music-note = rox сканує її в медіатеку, а файли лишаються там, де вони є. Більше тек - у налаштуваннях, у розділі медіатеки.
welcome-next = Далі
welcome-or = або
welcome-panels-note = Кожна поверхня - це панель.
welcome-pick-color-after = і клацніть будь-що, щоб змінити колір.
welcome-pick-color-before = Коли його ввімкнено, затисніть
welcome-playback-after = перемотують.
welcome-playback-before = перемикає відтворення;
welcome-quickplay-after = і він заграє.
welcome-quickplay-before = відкриває пошук: наберіть трек, натисніть
welcome-rearrange-after = будь-де в панелі, щоб її пересунути.
welcome-rearrange-before = Перетягніть вкладку або затисніть
welcome-settings-hint-after = відкриває налаштування: палітру, прозорість і поведінку.
welcome-shelf-caption = Вибір одного замінює вигляд головного вікна й закриває тур. Це вікно доступне будь-коли через Довідка > Вітання.
welcome-stage-lead-quick-start = Виберіть робочий простір, і головне вікно перемкнеться на нього: розкладки, палітра, увесь вигляд.
welcome-stage-lead-welcome = Foobar, якби його зробили у 20XX.
welcome-stage-title-quick-start = Швидкий старт
welcome-stage-title-welcome = Вітаємо в rox
welcome-step-hint-after = , або кнопками нижче.
welcome-step-hint-before = Крокуйте по ньому через
welcome-tile-by = від { $author }
welcome-tour-intro = Короткий тур по тому, звідки береться музика і де налаштовується вигляд. Він закінчується полицею з готовими робочими просторами, по одному кліку кожен.
welcome-window-title = rox - Вітання

## Console window
console-clear = Очистити
console-copy = Копіювати
console-empty-filtered = Нічого на цих рівнях
console-empty-none = Ще нічого не записано
console-export = Експорт
console-export-all = Усе
console-export-minutes = { $minutes ->
    [one] Остання хвилина
    [few] Останні { $minutes } хвилини
    [many] Останніх { $minutes } хвилин
   *[other] Останні { $minutes } хвилини
}
console-filter-error = Помилки
console-filter-info = Інфо
console-filter-warn = Попередження
console-follow = Стежити
console-line-count = { $count ->
    [one] { $count } рядок
    [few] { $count } рядки
    [many] { $count } рядків
   *[other] { $count } рядка
}
console-open-button = Відкрити консоль
console-reveal = Показати
console-window-title = rox - Консоль

## Signals window
signals-intro = Сигнал перетворює музику на число від 0 до 1, яке може рухати об'єкти на екрані. Виберіть, за чим стежити:
signals-no-library = Жодного вікна медіатеки не відкрито, тож тут немає звуку. Правки все одно зберігаються.
signals-use = Щоб використати сигнал, клацніть правою кнопкою по значенню в інспекторі полотна або додайте маршрут у налаштуваннях панелі шейдера. Зміна сигналу тут змінює все, що за ним стежить.
signals-window-title = rox - Сигнали

## Equaliser
eq-analyzer-bars = Смуги
eq-analyzer-off = Без аналізатора
eq-analyzer-wave = Хвиля
eq-band-badge = Позначка смуг
    .description = Показувати, скільки смуг зсунуто з нуля, на позначці над значком
eq-band-label = Смуга { $number }
eq-click-nothing = Нічого
eq-click-open = Відкрити
eq-click-section = Клік
    .description = Що робить клік: відкриває вікно еквалайзера або вмикає й вимикає всю криву просто на місці
eq-click-toggle = Перемкнути
eq-autoeq = AutoEq
autoeq-window-title = AutoEq
autoeq-placeholder = Пошук навушників (напр. HD 600, AirPods, Zero)...
autoeq-search = Шукати в AutoEq
autoeq-searching = Пошук в AutoEq...
autoeq-loading = Завантаження бази даних AutoEq
autoeq-none = Профілі для «{ $text }» не знайдені
autoeq-failed = Помилка AutoEq: { $reason }
autoeq-apply = Застосувати
autoeq-applied = Застосовано
autoeq-import-file = Імпортувати файл пресету
autoeq-save = Зберегти
autoeq-saved = Збережено
autoeq-saved-info = Збережено як «{ $name }»
autoeq-save-failed = Не вдалося записати файл пресету
autoeq-applied-info = Застосовано: { $name } ({ $source })
autoeq-applied-info-preamp = Застосовано: { $name } ({ $source }), попереднє підсилення { $db } дБ
autoeq-imported-info = Імпортовано: { $name }
autoeq-imported-info-preamp = Імпортовано: { $name }, попереднє підсилення { $db } дБ
autoeq-read-failed = Не вдалося відкрити файл: { $reason }
autoeq-parse-failed = Не вдалося прочитати профіль: { $reason }
autoeq-import-untitled = Власний профіль
eq-convolver-spatial = Просторовість
eq-convolver-profile-label = Профіль
eq-convolver-no-file = Імпульс не завантажено (вбудований кросфід)
eq-convolver-load = Завантажити IR...
eq-convolver-clear = Очистити
eq-convolver-mode-label = Режим
eq-convolver-mode-virtual-stereo = Віртуальне стерео
eq-convolver-mode-surround-71 = Об'ємний 7.1
eq-convolver-wet-label = Рівень обробки
eq-convolver-width-label = Стереобаза
eq-convolver-crossfeed-label = Кросфід
eq-convolver-gain-label = Підсилення
eq-convolver-speakers-title = Рівні динаміків
eq-convolver-reset = Скинути
eq-convolver-fl = Фронт Л
eq-convolver-fr = Фронт П
eq-convolver-fc = Центр
eq-convolver-sl = Бічний Л
eq-convolver-sr = Бічний П
eq-convolver-bl = Тил Л
eq-convolver-br = Тил П
eq-convolver-layout-hesuvi = 14-канальний HRIR HeSuVi
eq-convolver-layout-true-stereo = True Stereo (4 канали)
eq-convolver-layout-stereo = Стерео (2 канали)
eq-convolver-layout-mono = Моно (1 канал)
eq-convolver-layout-generic = Багатоканальний IR
eq-convolver-error-load = Не вдалося завантажити імпульсну характеристику: { $reason }
eq-flatten = Вирівняти
eq-freq-label = Частота
eq-gain-label = Підсилення
eq-heading = Еквалайзер
eq-help-text = Тягніть смугу, щоб її пересунути, крутіть колесо над нею, щоб розширити чи звузити. Обробка працює перед буфером, який подає звук на карту, тож, поки це вікно відкрите, рухові треба близько 120 мс, щоб дійти до колонок.
eq-hint-off = Клікніть, щоб вимкнути
eq-hint-on = Клікніть, щоб увімкнути
eq-hint-open = Клікніть, щоб відкрити еквалайзер
eq-open = Відкрити еквалайзер
eq-preset-export = Експорт
eq-preset-export-default = Еквалайзер
eq-preset-name = Назва пресету
eq-preset-save = Зберегти пресет
eq-presets = Пресети
eq-preset-delete-body = Це видалить пресет, а поточна крива лишиться як є.
eq-preset-overwrite-body = Це замінить збережений пресет кривою, яку чути зараз.
eq-readout-curve = Крива
eq-readout-icon = Значок
eq-readout-section = Показник
    .description = Значок, крива відгуку як спарклайн або обидва. Кривій треба близько п'ятдесяти пікселів ширини, щоб її можна було читати
eq-reset-bands = Скинути смуги
eq-shape-active = { $count ->
    [one] { $count } смуга не на нулі, пік { $peak } дБ
    [few] { $count } смуги не на нулі, пік { $peak } дБ
    [many] { $count } смуг не на нулі, пік { $peak } дБ
   *[other] { $count } смуги не на нулі, пік { $peak } дБ
}
eq-shape-flat = Рівно, кожна смуга на 0 дБ
eq-spatial-on = Просторовість увімкнено
eq-status-off = Еквалайзер вимкнено
eq-status-on = Еквалайзер увімкнено
eq-title = Віджет еквалайзера
eq-widget-section = Віджет
eq-width-label = Ширина
eq-window-title = rox - Еквалайзер

## Keymap
keymap-close-window = Закрити вікно
    .description = Закрити те вікно, що спереду. Прив'язано всюди, зокрема й до відділених панелей
keymap-decrease-font-size = Зменшити розмір тексту
    .description = Зсунути розмір тексту всього застосунку на крок вниз
keymap-focus-search = Фокус на запит
    .description = Поставити курсор у поле пошуку медіатеки
keymap-go-to-time = Перейти до часу
    .description = Ввести час і перейти до нього
keymap-step-backward = Крок назад
    .description = Зсунути позицію назад на один крок
keymap-step-forward = Крок вперед
    .description = Зсунути позицію вперед на один крок
keymap-group-browsing = Навігація
keymap-group-editing = Редагування
keymap-group-library = Медіатека
keymap-group-playback = Відтворення
keymap-group-view = Вигляд
keymap-group-windows = Вікна
keymap-increase-font-size = Збільшити розмір тексту
    .description = Зсунути розмір тексту всього застосунку на крок вгору
keymap-key-backspace = Backspace
keymap-key-delete = Delete
keymap-key-down = Вниз
keymap-key-end = End
keymap-key-esc = Esc
keymap-key-home = Home
keymap-key-insert = Insert
keymap-key-left = Ліворуч
keymap-key-page-down = Page Down
keymap-key-page-up = Page Up
keymap-key-right = Праворуч
keymap-key-space = Пробіл
keymap-key-tab = Tab
keymap-key-up = Вгору
keymap-mod-alt = Alt
keymap-mod-cmd = Cmd
keymap-mod-ctrl = Ctrl
keymap-mod-fn = Fn
keymap-mod-option = Option
keymap-mod-shift = Shift
keymap-mod-super = Super
keymap-mod-win = Win
keymap-new-window = Нове вікно
    .description = Відкрити ще одне робоче вікно зі збереженою розкладкою
keymap-next-track = Наступний трек
    .description = Перейти до наступного треку в черзі
keymap-open-about = Про програму
    .description = Показати версію та подяки
keymap-report-issue = Повідомити про проблему
    .description = Відкриває форму звіту в трекері проєкту
keymap-open-chat = IRC
    .description = Відкриває IRC-канал проєкту
keymap-open-discord = Discord
    .description = Відкриває Discord-сервер проєкту
keymap-open-console = Консоль
    .description = Відкрити вікно журналу
keymap-open-equalizer = Еквалайзер
    .description = Відкрити вікно еквалайзера
keymap-open-preset-picker = Пресети тла
    .description = Відкрити вибір пресетів Milkdrop для тла
keymap-open-quick-play = Пошук
    .description = Підняти над вікном рядок пошуку й відтворення
keymap-open-command-palette = Палітра команд
    .description = Знайти команду за назвою і виконати її
keymap-open-settings = Відкрити налаштування
    .description = Відкрити це вікно
keymap-open-panel-settings = Налаштування панелі
    .description = Відкриває вікно налаштувань активної панелі
keymap-open-health = Стан бібліотеки
    .description = Відкрити вікно стану бібліотеки, де підраховуються охоплення тегів і структурні проблеми
keymap-open-power-search = Розширений пошук
    .description = Відкрити вікно пошуку з власним запитом, щоб пошук тут не змінював робочий простір
keymap-open-stats = Відкрити статистику
    .description = Відкрити вікно статистики прослуханого
keymap-open-recap = Відкрити хронологію
    .description = Відкрити хронологію року, показаного в статистиці, або останнього року з прослуховуваннями
keymap-export-listens = Експортувати прослуховування
    .description = Зберегти всі прослуховування за період статистики у CSV або JSON
keymap-open-tasks = Завдання
    .description = Показати, чим rox зайнятий у фоні
keymap-open-welcome = Вітання
    .description = Знову відкрити вікно вітання
keymap-play-random = Випадковий трек
    .description = Узяти випадковий трек із фонотеки й увімкнути його
keymap-play-similar = Відтворити схоже
    .description = Дістає трек, що звучить як той, що грає. Спершу медіатеку треба описати
keymap-previous-track = Попередній трек
    .description = Повернутися до попереднього треку
keymap-hide-app = Сховати rox
    .description = Сховати всі вікна rox, як у будь-якій програмі для Mac. Клацання на значку в Dock повертає їх
keymap-hide-others = Сховати інші
    .description = Сховати всі інші програми, як у будь-якій програмі для Mac. «Показати всі» в меню rox повертає їх
keymap-quit = Вийти
    .description = Покинути rox. Прив'язано всюди, бо немає вікна, з якого це не мало б працювати
keymap-reset-font-size = Скинути розмір тексту
    .description = Повернути розмір тексту до стандартного
keymap-seek-backward = Перемотати назад
    .description = Крок назад по треку, що грає
keymap-seek-forward = Перемотати вперед
    .description = Крок вперед по треку, що грає
keymap-stamp-line = Позначити рядок тексту
    .description = Записати позицію відтворення в рядок тексту, який редагується
keymap-stamp-word = Позначити слово тексту
    .description = Записати позицію відтворення перед наступним словом рядка тексту, який редагується
keymap-playlist-cut = Вирізати список або папку
    .description = Позначити список або папку під курсором на панелі списків, щоб вставити в папку
keymap-playlist-paste = Вставити в папку
    .description = Перемістити вирізаний список або папку до папки, де стоїть курсор
keymap-ab-repeat = Повтор A-B
    .description = Позначте A, потім B, потім скиньте
keymap-ab-clear = Скинути відрізок A-B
    .description = Прибирає відрізок A-B разом із наполовину поставленою позначкою
keymap-bookmark = Додати закладку
    .description = Поставити закладку на поточній позиції
keymap-bookmark-named = Додати закладку з назвою
    .description = Поставити закладку на поточній позиції та дати їй назву
keymap-prev-bookmark = Попередня закладка
    .description = Повернутися до закладки перед позицією відтворення
keymap-next-bookmark = Наступна закладка
    .description = Перейти до наступної закладки
keymap-cue = Додати позначку
    .description = Поставити сеансову позначку в поточній позиції. Позначки живуть до закриття rox
keymap-cue-prev = Попередня позначка
    .description = Повернутися до позначки перед курсором
keymap-cue-next = Наступна позначка
    .description = Перейти до наступної позначки
keymap-cue-clear = Очистити позначки
    .description = Прибрати всі сеансові позначки з треку, що грає
keymap-stop-playback = Зупинити
    .description = Зупинити відтворення і звільнити трек
keymap-toggle-playback = Відтворити / Пауза
    .description = Запустити поточний трек або спинити його там, де він є
keymap-toggle-post-shader = Перемкнути шейдер накладки
    .description = Вимкнути й увімкнути екранний шейдер. Прив'язано всюди, бо шейдер може сховати під собою ті елементи, якими його інакше було б вимкнути
keymap-toggle-zoom = Збільшити групу панелей
    .description = Заповнити док групою панелей, яку клікнули останньою, або вийти з неї
keymap-type-ahead-next = Наступний збіг
    .description = Перейти до наступного рядка, що збігається з набраним
keymap-type-ahead-prev = Попередній збіг
    .description = Повернутися до попереднього збігу з набраним
keymap-next-tab = Наступна вкладка
    .description = Показує наступну вкладку в активній групі панелей
keymap-prev-tab = Попередня вкладка
    .description = Показує попередню вкладку в активній групі панелей
keymap-toggle-mute = Вимкнути звук
    .description = Вимикає вивід, не скидаючи рівень. Натисніть ще раз, щоб повернути його
keymap-toggle-shuffle = Перемкнути перемішування
    .description = Вмикає або вимикає перемішування черги
keymap-cycle-shuffle-mode = Перемкнути порядок перемішування
    .description = Перемикає порядок, у якому перемішується черга: випадковий, за близькістю звучання або альбом за альбомом
keymap-cycle-loop = Перемкнути повтор
    .description = Перемикає повтор з вимкненого на всі, на один і знову по колу
keymap-toggle-stop-after = Зупинити після
    .description = Дає поточному треку дограти, потім ставить паузу. Натисніть ще раз, щоб скасувати
keymap-toggle-continuation = Перемкнути «Далі грати»
    .description = Вимикає продовження або вмикає його знову з останньою стратегією
keymap-sleep-off = Скасувати таймер сну
    .description = Скасовує запущений таймер сну, не чіпаючи відтворення
keymap-clear-queue = Очистити чергу
    .description = Очищає чергу наступних треків. Трек, що грає, і його оточення лишаються
keymap-toggle-favourite = Перемкнути улюблене
    .description = Додає трек, що грає, до улюблених або знімає з нього позначку
keymap-rename-track = Перейменувати трек
    .description = Редагує назву треку, вибраного останнім у будь-якому списку
keymap-trash-selection = Перенести вибране у смітник
    .description = Запитує, чи перенести в системний смітник файли треків, вибраних останніми в будь-якому списку
keymap-edit-tags = Редагувати теги
    .description = Відкриває редактор тегів для треків, вибраних останніми в будь-якому списку
keymap-play-next = Відтворити наступним
    .description = Ставить треки, вибрані останніми в будь-якому списку, одразу після того, що грає
keymap-add-to-queue = Додати в чергу
    .description = Ставить треки, вибрані останніми в будь-якому списку, за тими, що вже чекають
keymap-jump-to-playing = Перейти до того, що грає
    .description = Прокручує до треку, що грає. Переходить активна панель, якщо може, інакше всі панелі вікна
keymap-jump-to-playing-in = Перейти до того, що грає, у { $name }
keymap-pick-order = Вибрати сортування
    .description = Відкриває список сортувань активної панелі
keymap-volume-up = Гучніше
    .description = Підвищує гучність на один крок
keymap-volume-down = Тихіше
    .description = Знижує гучність на один крок
keymap-toggle-crossfade = Перемкнути кросфейд
    .description = Вимикає кросфейд або вмикає його знову з останньою тривалістю
keymap-toggle-keep-groupings = Перемкнути «Не розділяти групування»
    .description = Вмикає або вимикає відтворення поспіль треків з однаковим групуванням під час перемішування
keymap-toggle-crossfade-albums = Перемкнути кросфейд усередині альбомів
    .description = Перемикає, чи зачіпає кросфейд стики сусідніх треків одного альбому
keymap-toggle-speed = Перемкнути швидкість
    .description = Повертає звичайну швидкість або останню задану
keymap-speed-up = Швидше
    .description = Пришвидшує відтворення на один крок, щонайбільше вдвічі
keymap-speed-down = Повільніше
    .description = Сповільнює відтворення на один крок, щонайбільше вдвічі
keymap-set-speed = Грати із заданою швидкістю
    .description = Вмикає одну задану швидкість
keymap-set-speed-to = Грати зі швидкістю { $speed }
keymap-toggle-keep-pitch = Перемкнути збереження висоти тону
    .description = Перемикає, чи лишається висота тону незмінною за іншої швидкості
keymap-with-argument = { $command }: { $name }
keymap-nightcore = Найткор
    .description = Грати зі швидкістю 1,25x без збереження й зсуву висоти тону: швидше й вище
keymap-daycore = Дейкор
    .description = Грати зі швидкістю 0,85x без збереження й зсуву висоти тону: повільніше й нижче
keymap-normal-speed = Звичайна швидкість
    .description = Грати зі швидкістю 1x без зсуву висоти тону, не змінюючи налаштування її збереження
keymap-pitch-up = Підвищити висоту тону
    .description = Підвищує висоту тону на півтон, щонайбільше на октаву
keymap-pitch-down = Знизити висоту тону
    .description = Знижує висоту тону на півтон, щонайбільше на октаву
keymap-reset-pitch = Скинути висоту тону
    .description = Грає без зсуву, з тією висотою тону, яку дає швидкість
keymap-set-pitch = Задати висоту тону
    .description = Зсуває висоту тону на задану кількість півтонів
keymap-set-volume = Задати гучність
    .description = Поставити гучність на чверть, половину, три чверті, максимум або нуль
keymap-eq-preset = Пресет еквалайзера
    .description = Завантажити збережений пресет в еквалайзер і ввімкнути його
keymap-output-device = Пристрій виведення
    .description = Вибрати, через що йде звук
keymap-play-playlist = Грати список відтворення
    .description = Грати вибраний за назвою список відтворення
keymap-play-genre = Грати жанр
    .description = Грати весь жанр, як це робить пошук
keymap-restart-track = Почати трек спочатку
    .description = Грати поточний трек із самого початку
keymap-shuffle-by = Перемішати за
    .description = Увімкнути перемішування у вибраному порядку: випадково, за схожістю чи за альбомами
keymap-sleep-timer = Таймер сну
    .description = Зупинити відтворення, коли мине вибраний час
keymap-undo-queue = Скасувати зміну черги
    .description = Скасувати останню зміну в черзі
keymap-edit-playing-tags = Редагувати теги треку, що грає
    .description = Відкрити редактор тегів для треку, який зараз грає
keymap-rate-playing = Оцінити трек, що грає
    .description = Поставити зірки треку, який зараз грає, або прибрати їх
keymap-add-playing-to-playlist = Додати трек, що грає, до списку відтворення
    .description = Поставити трек, який зараз грає, у кінець списку відтворення
keymap-copy-playing = Копіювати виконавця й назву треку, що грає
    .description = Скопіювати виконавця й назву того, що зараз грає
keymap-reveal-playing = Показати трек, що грає, у папці
    .description = Показати файл треку, який зараз грає, у файловому менеджері
keymap-show-playing-album = Показати альбом треку, що грає
    .description = Відкрити сторінку альбому, який зараз грає
keymap-show-playing-artist = Показати виконавця треку, що грає
    .description = Відкрити сторінку виконавця, який зараз грає
keymap-open-settings-page = Перейти на сторінку налаштувань
    .description = Відкрити налаштування на вибраній сторінці
keymap-open-workspace = Відкрити робочий простір
    .description = Застосувати вибраний за назвою робочий простір. Перед заміною поточного буде запитання
keymap-set-theme = Тема
    .description = Перейти на світлу, темну або системну
commands-choose = Виберіть варіант
commands-minutes = { $minutes } хв
commands-no-rating = Без оцінки
commands-missing-playlist = Список відтворення не знайдено
commands-refused = { $command }: значення «{ $name }» не підходить
commands-nothing-playing = Нічого не грає
commands-not-in-library = Треку, що грає, немає в бібліотеці
commands-not-a-file = Трек, що грає, не має файлу на цьому комп'ютері
commands-nothing-to-undo = У черзі немає змін, які можна скасувати
commands-similar-not-ready = Для порядку за схожістю бібліотеку спершу треба описати
commands-no-album = Трек, що грає, не має альбому
commands-no-artist = Трек, що грає, не має виконавця
commands-ai-off = Ця сторінка є лише з увімкненими функціями ШІ
commands-gone-playlist = Цього списку відтворення більше немає
commands-empty-playlist = У списку { $name } немає треків
commands-gone-genre = У бібліотеці немає треків із жанром { $name }
commands-gone-preset = Немає пресета еквалайзера з назвою { $name }
commands-gone-device = Пристрій виведення { $name } не під'єднано
commands-gone-workspace = Немає робочого простору з назвою { $name }
commands-stars = { $count ->
    [one] { $count } зірка
    [few] { $count } зірки
    [many] { $count } зірок
   *[other] { $count } зірки
}
keymap-cycle-replaygain-mode = Перемкнути режим ReplayGain
    .description = Перебирає правило вирівнювання, яке читає рушій: вимк., трек, альбом
keymap-toggle-exclusive-output = Перемкнути ексклюзивний вивід
    .description = Займає пристрій виводу лише для rox або віддає його назад. Перебудовує поточний сеанс
keymap-toggle-eq = Перемкнути еквалайзер
    .description = Перемикає, чи обробляє еквалайзер вивід
keymap-flatten-eq = Обнулити еквалайзер
    .description = Повертає кожну смугу еквалайзера на 0 дБ
keymap-toggle-scrobbling = Перемкнути скробл
    .description = Перемикає, чи йдуть зіграні треки до під'єднаних сервісів скроблу
keymap-toggle-discord = Перемкнути статус у Discord
    .description = Перемикає, чи показує Discord, що грає в rox
keymap-toggle-broadcast = Перемкнути трансляцію на Icecast
    .description = Запускає або зупиняє трансляцію на сервер Icecast із налаштувань
keymap-toggle-capture = Перемкнути запис пісень
    .description = Перемикає, чи зберігаються пісні з потокових джерел у теку для записів
keymap-close-panel = Закрити панель
    .description = Закриває активну панель в активній групі панелей
keymap-reopen-closed-panel = Повернути закриту панель
    .description = Повертає останню закриту панель на її місце; текстові поля, полотна, черга й плейлисти лишають на цих клавішах своє скасування
keymap-new-empty-window = Порожнє вікно
    .description = Відкриває вікно робочого простору без вмісту
keymap-open-signals = Сигнали
    .description = Відкриває вікно сигналів, спільний пул за маршрутами кожної панелі
keymap-open-composition = Композиція
    .description = Відкриває вікно композиції: панелі цього вікна так, як вони розставлені, і перетворення на полотно
keymap-import-workspace = Імпортувати робочий простір
    .description = Вибирає файл робочого простору та додає його до колекції
keymap-save-layout = Зберегти розкладку
    .description = Дає назву поточному розташуванню панелей і зберігає його як пресет розкладки
keymap-save-workspace = Зберегти робочий простір
    .description = Дає назву поточному вигляду і зберігає його як набір робочого простору
keymap-toggle-quit-to-tray = Перемкнути «Лишатися в лотку»
    .description = Перемикає, чи лишається rox у лотку після закриття останнього вікна
keymap-toggle-design-mode = Перемкнути режим дизайну
    .description = Перемикає, чи можна переставляти панелі прямо в розкладці
keymap-pick-color = Визначити колір
    .description = У режимі дизайну утримуйте, щоб побачити, які налаштування кольору малюють частину панелі під вказівником. Клацання відкриває їх
keymap-convert-layout-to-canvas = Перетворити розкладку на полотно
    .description = Перетворює розкладку цього вікна на полотно після підтвердження
keymap-toggle-theme = Перемкнути світлу / темну
    .description = Перемикає на інший бік палітри. Діє всюди, бо всі вікна ділять одну тему
keymap-toggle-resize-lock = Перемкнути блокування зміни розміру панелей
    .description = Перемикає, чи доступна зміна розміру панелей лише в режимі дизайну
keymap-toggle-menubar = Перемкнути приховування смуги меню
    .description = Показує смугу меню у вікні або ховає її, поки не утримується Alt
keymap-toggle-decorations = Перемкнути оформлення ОС
    .description = Перемикає вікна робочого простору між рамкою ОС і власною рамкою rox
keymap-toggle-art-theming = Перемкнути тему пісні
    .description = Перемикає, чи обкладинка поточного треку забарвлює палітру
keymap-toggle-art-tint = Перемкнути тему пісні на поверхнях і акценті
    .description = Перемикає, чи обкладинка тонує поверхні й акцент, чи всю палітру
keymap-toggle-double-size = Перемкнути подвійний розмір
    .description = Малює головні вікна вдвічі більшими, ніж задає робочий простір, або повертає попередній розмір
keymap-toggle-seams = Перемкнути шви панелей
    .description = Показує або ховає роздільники між панелями
keymap-toggle-readings = Перемкнути читання імен
    .description = Перемикає, чи показують імена читання замість написання з тегів
keymap-toggle-watch-folders = Перемкнути стеження за теками
    .description = Вносить зміни файлів до медіатеки одразу, щойно вони стаються, або повертає пересканування вручну
keymap-toggle-backdrop-shader = Перемкнути шейдер тла
    .description = Вмикає або вимикає шейдер поверх тла з обкладинки
keymap-toggle-backdrop-all-windows = Перемкнути тло в усіх вікнах
    .description = Підкладає тло й під дочірні вікна або лишає його тільки вікнам робочого простору
keymap-toggle-milkdrop-hard-cuts = Перемкнути різкі переходи Milkdrop
    .description = Дозволяє гучному біту одразу перемикати на наступний пресет або лишає тільки плавне змішування
keymap-random-milkdrop-preset = Випадковий пресет Milkdrop
    .description = Переводить тло Milkdrop на випадковий пресет із ротації
keymap-toggle-milkdrop-backdrop = Перемкнути тло Milkdrop
    .description = Вмикає або вимикає візуалізацію Milkdrop за вікном
keymap-toggle-milkdrop-lock = Перемкнути закріплення пресета Milkdrop
    .description = Утримує поточний пресет Milkdrop або знову пускає ротацію
keymap-toggle-mini = Перемкнути міні-розкладку
    .description = Перемикає між міні-розкладкою та основною
keymap-switch-layout = Змінити розкладку
    .description = Перемикає на збережену розкладку за назвою, а з неї повертає до основної
keymap-switch-layout-to = Перемкнути на { $name }
keymap-view-back = Назад
    .description = Показує вигляд, який навігація показувала перед цим
keymap-view-forward = Вперед
    .description = Знову показує вигляд, з якого пішла команда «Назад»
keymap-next-view = Наступний вигляд
    .description = Показує наступний вигляд на смузі, після останнього знову перший
keymap-prev-view = Попередній вигляд
    .description = Показує попередній вигляд на смузі, перед першим останній
keymap-toggle-navigation-fold = Згорнути або розгорнути навігацію
    .description = Згортає колонку навігації до значків або розгортає її
keymap-show-view = Показати вигляд/вкладку
    .description = Показує за назвою вигляд навігації або панель у вкладці
keymap-show-view-to = Показати { $name }
keymap-run-plugin-action = Виконати дію плагіна
    .description = Виконати дію одного з ваших плагінів для джерела або для треку, що грає
keymap-rescan-library = Пересканувати медіатеку
    .description = Заново просканувати всі запам’ятовані теки медіатеки
keymap-abort-scan = Зупинити сканування
    .description = Зупиняє поточне сканування медіатеки на наступному файлі. Уже проіндексоване лишається
keymap-measure-replaygain = Виміряти ReplayGain
    .description = Відкрити діалог, який вимірює гучність треків без неї
keymap-analyze-tempo = Проаналізувати темп
    .description = Відкрити діалог, який слухає біт у треках без BPM
keymap-build-acoustic = Побудувати акустичні вектори
    .description = Відкрити діалог, який будує вектори для акустичного пошуку
keymap-fill-sort-names = Заповнити імена для сортування
    .description = Відкрити діалог, який запитує в MusicBrainz імена для сортування, яких немає у файлах
keymap-romanize-library = Романізувати медіатеку
    .description = Відкрити діалог, який читає латинкою нелатинські назви, альбоми та імена виконавців
keymap-download-lyrics = Завантажити відсутні тексти
    .description = Відкрити діалог, який шукає тексти для всіх треків без них
keymap-find-duplicates = Знайти дублікати
    .description = Відкрити пошук дублікатів у медіатеці
keymap-tag-genres = Проставити жанри
    .description = Відкрити простановку жанрів за треками без жанру

## Panel catalog
panel-catalog-album-carousel = Карусель альбомів
panel-catalog-artist-grid = Сітка виконавців
panel-catalog-biography = Біографія
panel-catalog-cover-art = Обкладинка
panel-catalog-drawer = Шухляда
panel-catalog-eq-widget = Віджет еквалайзера
panel-catalog-filter = Фільтр
panel-catalog-folder-tree = Дерево тек
panel-catalog-genre-grid = Сітка жанрів
panel-catalog-greeting = Привітання
panel-catalog-health-widget = Віджет стану
panel-catalog-group-application = Застосунок
panel-catalog-group-arrangement = Розстановка
panel-catalog-group-catalogue = Каталог
panel-catalog-group-controls = Керування
panel-catalog-group-details = Подробиці
panel-catalog-group-plugins = Плагіни
panel-catalog-group-renderers = Рендерери
panel-catalog-group-visualizers = Візуалізації
panel-catalog-group-widgets = Віджети
panel-catalog-history = Історія
panel-catalog-bookmarks = Закладки
panel-catalog-stations = Радіостанції
panel-catalog-menu = Меню
panel-catalog-metadata = Метадані
panel-catalog-navigation = Навігація
panel-catalog-oscilloscope = Осцилограф
panel-catalog-overlay = Накладка
panel-catalog-playlists = Списки відтворення
panel-catalog-queue = Черга
panel-catalog-queue-widget = Віджет черги
panel-catalog-renderer = Рендерер
panel-catalog-canvas = Полотно
panel-catalog-seek = Перемотка
panel-catalog-popover = Спливна панель
panel-catalog-slide = Слайд
panel-catalog-spectrogram = Спектрограма
panel-catalog-spectrum = Спектр
panel-catalog-stats-widget = Віджет статистики
panel-catalog-status = Статус
panel-catalog-track-info = Про трек
panel-catalog-vu-meter = Індикатор VU
panel-catalog-waveform = Форма хвилі
panel-catalog-window-controls = Кнопки вікна

## Updater
updater-already-latest = уже найновіша версія
updater-checksum-mismatch = контрольна сума завантаженого - { $digest }, а не { $expected }, яку заявляє випуск
updater-checksum-missing-entry = у { $sums } немає запису для { $name }; відмовляємося від завантаження, яке не перевірити
updater-no-asset = у випуску немає { $name }
updater-no-checksums = у випуску немає { $sums }; відмовляємося від завантаження, яке не перевірити
updater-no-release-build = для цієї платформи немає збірки випуску
updater-overran = завантаження вийшло за розмір, який заявляє випуск
updater-release-changed = після перевірки останній випуск змінився; перевірте оновлення ще раз
updater-short = завантаження спинилося на { $done } з { $bytes } байтів
updater-size-mismatch = сервер запропонував { $claimed } байтів, випуск заявляє { $bytes }

## Last.fm
lastfm-import-matching = Звіряємо з медіатекою
lastfm-import-read = Прочитано loved-треків: { $count }
lastfm-import-stopped = Спинилося, прочитано loved-треків: { $count }
lastfm-import-matched = , зіставлено: { $count }
lastfm-import-added = , додано в улюблене: { $count }
lastfm-import-unknown = , немає в медіатеці: { $count }
lastfm-import-plays-read = Прочитано треків із прослуховуваннями: { $count }
lastfm-import-plays-stopped = Спинилося після { $count } треків
lastfm-import-plays-matched = , зіставлено: { $count }
lastfm-import-plays-updated = , додано прослуховувань: { $count }
lastfm-import-history = Читаємо історію скроблів
lastfm-import-plays-counts = Читаємо лічильники прослуховувань
lastfm-import-plays-writing = Записуємо історію прослуховувань
lastfm-import-plays-dated = , з реальними датами: { $count }
lastfm-import-plays-unknown = , для пісень поза медіатекою: { $count }
lastfm-import-plays-stopped-history = Зупинено після { $count } скроблів

## Tag tools
tags-editor-add-tag = Додати
tags-editor-as-column = у стовпець
tags-editor-clear-all = очистити все
tags-editor-form-view = Форма
tags-editor-format-unsupported-all = Теги цього формату не читаються й не записуються.
tags-editor-format-unsupported-some = Частина цих файлів у форматі, чиї теги не читаються й не записуються.
tags-editor-guess-button = Вгадати
tags-editor-guess-folded = { $status }, ще { $count } не показано
tags-editor-guess-help = / збігається з текою вище, %skip% відкидає
tags-editor-guess-match-count = Збігів: { $hits } з { $total }
tags-editor-guess-no-match = немає збігу
tags-editor-guess-pattern-label = Шаблон
tags-editor-loading = Читаємо теги
tags-editor-look-up = Знайти
tags-editor-multiple-values = Кілька значень
tags-editor-clear-on-save = Очиститься при збереженні
tags-editor-additional-tags = Додаткові теги ({ $count })
tags-editor-remove = прибрати
tags-editor-replace = замінити
tags-editor-replace-apply = Застосувати
tags-editor-replace-find = Знайти
tags-editor-replace-help = Кожен збіг переписується. З regex $1 вставляє першу групу. Результати обрізаються по краях.
tags-editor-replace-ignore-case = Без урахування регістру
tags-editor-replace-match-count = Зміниться: { $hits } з { $total }
tags-editor-replace-regex = Regex
tags-editor-replace-with = Замінити на
tags-editor-reveal = Показати
tags-editor-save-errors = Файлів з помилкою: { $count }; { $error }
tags-editor-saving-progress = Зберігаємо { $done }/{ $total }
tags-editor-cue-pinned = Збережено. Рядків PERFORMER додано до cue-файлу, щоб треки зберегли показаного виконавця: { $count }
tags-editor-sort-names = Імена для сортування
tags-editor-table-view = Таблиця
tags-editor-tag-columns = Додаткові теги
tags-editor-tag-field-conflict = поле { $field } записує цей тег
tags-editor-tag-key-placeholder = Назва тега
tags-editor-tag-value-placeholder = Значення
tags-editor-tags-section = Теги
tags-editor-unknown-partial = { $count } з { $total }
tags-editor-unread-count = Не вдалося прочитати теги { $failed } з { $total } файлів
tags-editor-will-clear = буде очищено
tags-editor-will-remove = буде прибрано
tags-editor-window-title = rox - Редактор тегів

# The tag fields as the tag editor and the release matcher name them.
tags-field-file = Файл
tags-field-title = Назва
tags-field-title-sort = Сортування назви
tags-field-artist = Виконавець
tags-field-artist-sort = Сортування виконавця
tags-field-album-artist = Виконавець альбому
tags-field-album-artist-sort = Сортування виконавця альбому
tags-field-album = Альбом
tags-field-album-sort = Сортування альбому
tags-field-genre = Жанр
tags-field-year = Рік
tags-field-original-date = Дата оригіналу
tags-field-track = Номер треку
tags-field-disc = Диск
tags-field-comment = Коментар
tags-field-rating = Оцінка
tags-field-composer = Композитор
tags-field-release-type = Тип релізу
tags-field-label = Лейбл
tags-field-media = Носій
tags-field-release-country = Країна випуску
tags-field-work = Твір
tags-field-grouping = Групування
tags-field-grouping-tip = Треки одного альбому з однаковим групуванням грають поспіль під час перемішування, коли ввімкнено «Не розділяти групування».
tags-field-conductor = Диригент
tags-field-lyricist = Автор тексту
tags-field-arranger = Аранжувальник
tags-field-remixer = Реміксер
tags-field-disc-subtitle = Підзаголовок диска
tags-field-movement = Частина
tags-field-movement-number = Номер частини
tags-field-catalog-number = Каталожний номер
tags-field-barcode = Штрихкод
tags-field-release-status = Статус релізу
tags-field-asin = ASIN
tags-field-composer-sort = Композитор (сортування)
tags-field-compilation = Збірка
tags-field-mb-release-id = Реліз MusicBrainz
tags-field-mb-release-group-id = Група релізів MusicBrainz
tags-field-mb-artist-id = Виконавець MusicBrainz
tags-field-mb-album-artist-id = Виконавець альбому MusicBrainz
tags-field-mb-disc-id = Диск MusicBrainz
tags-field-lyrics = Текст пісні
tags-field-tempo = Темп
tags-field-replay-gain = ReplayGain

tags-guess-empty-segment = шаблон дає порожню назву теки або файлу
tags-guess-no-placeholders = немає підстановок
tags-guess-placeholders = Підстановки
tags-guess-skip-renders-nothing = %skip% нічого не дає
tags-guess-unclosed = незакритий %
tags-guess-unknown-placeholder = невідома підстановка %{ $name }%
tags-matcher-blocked-arm = Увімкніть поле, щоб застосувати
tags-matcher-blocked-no-match = Немає збігу, який застосувати
tags-matcher-blocked-pick = Виберіть збіг
tags-matcher-blocked-writing = Записуємо теги
tags-matcher-identify = Упізнати за звуком
tags-matcher-identify-no-duration = Немає тривалості треку для розпізнавання
tags-matcher-match-count = { $count ->
    [one] { $count } збіг
    [few] { $count } збіги
    [many] { $count } збігів
   *[other] { $count } збіга
}
tags-matcher-no-matches = Збігів не знайдено
tags-matcher-pick-match = Виберіть збіг
tags-matcher-search-failed = Пошук не вдався: { $error }
tags-matcher-searching = Шукаємо
tags-matcher-tagging = Теги для { $track }
tags-matcher-window-title = rox - Пошук метаданих
tags-rename-blocked-cue = трек із cue, власного файлу немає
tags-rename-blocked-duplicate = два треки лягають на цю назву
tags-rename-blocked-occupied = там уже є файл
tags-rename-blocked-outside-roots = поза всіма коренями медіатеки
tags-rename-blocked-unresolved = ще не в каталозі
tags-rename-move-error = { $name }: { $error }
tags-rename-move-errors = Файлів з помилкою: { $count }; { $error }
tags-rename-moving = Переносимо { $done }/{ $total }
tags-rename-nothing-to-move = Немає чого переносити
tags-rename-pattern-help = / робить теку від кореня бібліотеки, без / перейменовує на місці, розширення йде за файлом
tags-rename-pattern-section = Шаблон
tags-rename-preview-section = Перегляд
tags-rename-unchanged = без змін
tags-rename-will-move = { $count } з { $total } буде перенесено
tags-rename-window-title = rox - Перейменування файлів
tags-repair-affected-files = Зачеплені файли
tags-repair-section = Лагодження
tags-repair-check-to-repair = Позначте файл, щоб його полагодити
tags-repair-scanning = Сканування
tags-repair-scanning-progress = Сканування { $done }/{ $total }
tags-repair-count = { $count ->
    [one] { $count } файл
    [few] { $count } файли
    [many] { $count } файлів
   *[other] { $count } файла
}
tags-repair-count-so-far = { $count } поки що
tags-repair-label-scope = Обсяг
tags-repair-no-affected = Зачеплених файлів не знайдено.
tags-repair-no-folder = Немає теки для сканування; додайте її в медіатеку або виберіть.
tags-repair-pick-folder = Вибрати теку...
tags-repair-progress = Лагодимо { $done }/{ $total }
tags-repair-repair-button = { $count ->
    [0] Полагодити
   *[other] Полагодити ({ $count })
}
tags-repair-result = { $count ->
    [one] Полагоджено { $count } файл
    [few] Полагоджено { $count } файли
    [many] Полагоджено { $count } файлів
   *[other] Полагоджено { $count } файла
}
tags-repair-result-failed = Полагоджено { $count }, не вдалося { $failed }
tags-repair-scan-first = Спершу скануйте
tags-repair-scan-hint = Скануйте, щоб знайти файли з пошкодженими тегами, які лагодить перезапис.
tags-repair-select-all = Вибрати все
tags-repair-select-none = Зняти вибір
tags-repair-whole-library = Уся медіатека
tags-repair-window-title = rox - Лагодження тегів

tag-write-failed = Файл лишився недоторканим: { $detail }
tag-write-lyrics-wipe-failed = Не вдалося стерти текст: { $reason }
tag-write-rating-failed = Не вдалося зберегти оцінку для { $file }: { $reason }
tag-write-refused-format = rox не вміє записувати теги у файли такого типу. Файл не змінено.
tag-write-refused-fragmented-mp4 = rox не вміє записувати теги у фрагментований MP4 з абсолютними зміщеннями. Файл не змінено.
tag-write-refused-mp3-frame = У цьому MP3 є стиснений, зашифрований або згрупований фрейм { $frame }, який rox не може записати назад без змін. Файл не змінено.
tag-write-refused-mp4-atom = У цьому MP4 є тег { $atom }, який rox не може записати назад без змін. Файл не змінено.
tag-write-refused-mp4-entry = У цьому MP4 є запис тегу, який rox не може прочитати. Файл не змінено.
tag-write-refused-old-musepack = Цей файл Musepack створено до версії 7, і rox не вміє записувати в нього теги. Файл не змінено.
tag-write-refused-opus-comment = У цьому файлі Opus є коментар, який rox не може записати назад без змін. Файл не змінено.
tag-write-refused-opus-cover = У цьому файлі Opus є обкладинка, яку rox не може декодувати. Файл не змінено.
tag-write-refused-opus-header = Заголовок коментарів цього файлу Opus не можна записати назад без змін. Файл не змінено.
tag-write-refused-opus-replaygain = Файли Opus використовують підсилення R128, тому rox не записує в них теги ReplayGain. Файл не змінено.
tag-write-refused-opus-stream = Сторінки цього файлу Opus розташовані так, що rox не може безпечно їх переписати. Файл не змінено.
tag-write-refused-tempo = rox не вміє записувати темп у файл MP4. Файл не змінено.
tag-write-refused-text-tag = rox не вміє записувати «{ $field }» у цей файл. Файл не змінено.

## Tag write refusals: links, layouts and file access
tag-write-refused-hard-linked = Цей файл має більше одного імені на диску (жорстке посилання). Збереження розділило б ці імена на окремі копії, тому rox його не чіпав. Файл не змінено. Щоб усе одно зберегти, увімкніть «Розділяти жорсткі посилання під час збереження» в налаштуваннях бібліотеки.
settings-library-break-hard-links = Розділяти жорсткі посилання під час збереження
    .description = Файл із кількома іменами на диску (жорстке посилання) відхиляється під час збереження в нього тегів або оцінки. Якщо це увімкнено, збереження проходить: збережене ім'я отримує власну копію з новими тегами, а всі інші імена зберігають старий файл без змін
tag-write-refused-mp4-cover-kind = Файли MP4 зберігають обкладинки, не вказуючи, яка з них яка, тому rox може задати в них лише передню обкладинку. Файл не змінено.
cover-editor-no-slots = rox не може записати обкладинки в кожен із вибраних файлів, тому тут нічого задати. Обкладинки записуються у файли MP3, FLAC, Opus, M4A, WavPack, Monkey's Audio і Musepack.
cover-editor-front-only = Файли MP4 зберігають лише передню обкладинку, тому інші види приховано, поки вибрано такий файл.
tag-cue-no-home = У cue-файлі немає рядка для поля «{ $field }». Запис в аудіофайл змінив би всі треки, вирізані з нього.
tag-cue-track-number = Номер cue-трека задає його рядок TRACK, а rox не перенумеровує cue-файл.
tag-cue-album-wide = Поле «{ $field }» зберігається в cue-файлі один раз для всіх треків. Щоб змінити його, виберіть усі треки файлу з однаковим значенням.
tag-cue-quote = Поле «{ $field }» містить подвійні лапки, які cue-файл не може зберегти.
tag-cue-line-break = Поле «{ $field }» містить перенесення рядка, яке cue-файл не може зберегти.
tag-cue-unencodable = Поле «{ $field }» містить { $character }, а текст цього cue-файлу в кодуванні { $encoding } не може цього зберегти. Збереження файлу в UTF-8 це виправить.
tag-cue-guessed-encoding = rox не може напевно визначити кодування цього cue-файлу, тому поле «{ $field }» тут приймає лише прості символи ASCII. Збереження файлу в UTF-8 це виправить.
tag-cue-clear-title = Cue-трек мусить мати назву, тому її не можна очистити.
tag-cue-clear-inherited = Поле «{ $field }» цього трека береться з cue-файлу для всіх треків, тому його не можна очистити лише в одного трека.
tag-cue-single-track = У цьому cue-файлі один трек, тому бібліотека показує теги самого аудіофайлу, і зміну cue-файлу не було б видно.
tag-cue-utf16 = Цей cue-файл збережено в UTF-16, якого rox не записує. Збереження файлу в UTF-8 це виправить.
tag-cue-duplicate-track = У цьому cue-файлі два треки мають однаковий номер, тому rox не може зрозуміти, які рядки змінювати.
tag-cue-sheet-changed = Cue-файл змінився після останнього сканування. Проскануйте теку знову й спробуйте ще раз.
tag-cue-line-encoding = Рядок, який rox змінив би, не читається назад у кодуванні, знайденому для цього cue-файлу. Збереження файлу в UTF-8 це виправить.
tag-cue-encoding-would-change = Після цієї зміни rox уже не зміг би визначити, що cue-файл у кодуванні { $encoding }, і решта читалася б неправильно. Збереження файлу в UTF-8 це виправить.
tag-cue-cover = Обкладинка cue-трека зберігається в його аудіофайлі й спільна для всіх треків, вирізаних з нього. Щоб змінити її, виберіть у редакторі обкладинок усі треки цього файлу.
tag-cue-unchanged = Cue-файл не змінено.
tag-write-failed-missing = Файлу більше немає, тому нічого не записано.
tag-write-failed-not-a-file = Це тека, а не музичний файл, тому нічого не записано.
tag-write-failed-unreadable = rox не зміг прочитати теги цього файлу, тому нічого не записав. Файл не змінено: { $detail }
tag-write-failed-read-only = Файл доступний лише для читання, тому rox його не чіпав. Дозвольте запис і збережіть знову.
tag-write-failed-folder-read-only = rox не може створювати файли в теці цього файлу, а зберігає він через копію в ній. Файл не змінено.
tag-write-failed-disk-full = Бракує вільного місця для копії, через яку rox зберігає. Файл не змінено.
tag-write-failed-copy = rox не зміг створити копію, через яку зберігає. Файл не змінено: { $detail }
tag-write-failed-write = rox не зміг записати теги у свою копію. Файл не змінено: { $detail }
tag-write-failed-verify = Збережена копія прочиталася не так, як мала, тому rox залишив оригінал: { $detail }
tag-write-failed-replace = rox не зміг поставити збережену копію на місце файлу. Файл не змінено: { $detail }
tag-write-failed-crashed = Читання тегів зупинилося на чомусь у цьому файлі. Файл не змінено.


## Convert
convert-arg-names-file = «{ $token }» називає файл; призначення береться з теки й шаблону
convert-section-output = Вихід
convert-section-preview = Перегляд
convert-arg-not-flag-or-value = «{ $token }» - це не прапорець і не значення до нього
convert-check-wrote-nothing = ffmpeg вийшов чисто, але нічого не записав
convert-custom-ext-empty = Саме розширення задає контейнер, тож воно потрібне
convert-custom-ext-invalid = «{ $ext }» - не назва контейнера; літери й цифри, без крапки
convert-dialog-browse = Огляд...
convert-dialog-check-passed = ffmpeg закодував із цим мить тиші, тож воно працює
convert-dialog-check-waiting = Перевіримо через ffmpeg, щойно ви перестанете набирати
convert-dialog-checking = Перевіряємо через ffmpeg
convert-dialog-choose-folder = Виберіть теку для запису
convert-dialog-convert-button = Конвертувати
convert-dialog-custom-label = Власний
convert-dialog-custom-menu-item = Власний...
convert-dialog-custom-note = Аргументи діляться по пробілах, тож без лапок; вбудовані обкладинки для власних форматів не копіюються
convert-dialog-format-not-ready = Набраний формат ще не пройшов через ffmpeg
convert-dialog-label-extension = Розширення
convert-dialog-label-format = Формат
convert-dialog-label-into = У
convert-dialog-label-named = З назвою
convert-dialog-mirror = Дзеркалити теки медіатеки
convert-dialog-nothing-to-convert = Немає чого конвертувати: кожен рядок пропущено
convert-dialog-pattern-help = / робить теку, розширення задає формат
convert-dialog-pick-folder = Оберіть теку для запису
convert-dialog-span-note = { $count } вирізано з cue-образу й протеговано з медіатеки
convert-dialog-will-convert = { $count } з { $total } буде сконвертовано
convert-dialog-window-title = rox - Конвертація
convert-ffmpeg-silent-failure = ffmpeg упав, не сказавши чому
convert-flag-attach = -attach читає власний файл, а це тут не дозволено
convert-flag-f = Розширення задає контейнер, тож -f виставляти не вам
convert-flag-i = Вхід - це вибраний вами трек, тож -i виставляти не вам
convert-flag-n = -n і так стоїть на кожному запуску
convert-flag-y = Тут ніщо не перезаписує, тож -y недоступний; наявне призначення пропускається
convert-preset-flac = FLAC
convert-preset-mp3-320 = MP3 320 кбіт/с
convert-preset-mp3-v0 = MP3 V0
convert-preset-opus-192 = Opus 192 кбіт/с
convert-preset-wav = WAV
convert-skip-duplicate = два треки лягають на цю назву
convert-skip-exists = уже є
convert-summary-failed = , не вдалося { $count }
convert-summary-files = { $count ->
    [one] { $count } файл
    [few] { $count } файли
    [many] { $count } файлів
   *[other] { $count } файла
}
convert-summary-line = { $files } у { $dest }
convert-summary-skipped = , пропущено { $count }
convert-summary-stopped = Спинилося, сконвертовано { $files } у { $dest }
convert-version-answered = { $binary } запустився, але не повідомив версію

## Duplicates
duplicates-auto-select = Вибрати автоматично
duplicates-check-to-trash = Позначте копії, щоб викинути їх у смітник
duplicates-copy-count = { $count ->
    [one] { $count } копія
    [few] { $count } копії
    [many] { $count } копій
   *[other] { $count } копії
}
duplicates-different-albums = різні альбоми
duplicates-filter-placeholder = Фільтр за назвою, виконавцем або текою
duplicates-groups-summary = { $groups ->
    [one] { $groups } група, зайвих копій: { $extras }
    [few] { $groups } групи, зайвих копій: { $extras }
    [many] { $groups } груп, зайвих копій: { $extras }
   *[other] { $groups } групи, зайвих копій: { $extras }
}
duplicates-library-loading = Медіатека ще завантажується; спробуйте трохи згодом.
duplicates-no-duplicates = Дублікатів не знайдено.
duplicates-no-filter-matches = Жодна група не збігається з фільтром.
duplicates-policy-newest = Лишати найновіші
duplicates-policy-oldest = Лишати найстаріші
duplicates-policy-quality = Лишати найкращі за якістю
duplicates-scan-hint = Проскануйте медіатеку на треки, які трапляються більше ніж раз.
duplicates-select-none = Зняти вибір
duplicates-selected-count = вибрано: { $count }
duplicates-trash-button = { $count ->
    [0] У смітник
   *[other] У смітник ({ $count })
}
duplicates-trash-error = { $name }: { $error }
duplicates-trash-result = { $count ->
    [one] Перенесено в смітник { $count } файл
    [few] Перенесено в смітник { $count } файли
    [many] Перенесено в смітник { $count } файлів
   *[other] Перенесено в смітник { $count } файла
}
duplicates-trash-result-failed = Перенесено в смітник { $count }, не вдалося { $failed }
duplicates-trashing = Переносимо в смітник { $done }/{ $total }
duplicates-window-title = rox - Дублікати

## Простановка жанрів

tag-genres-empty = У кожного треку є жанр. Увімкніть щось, щоб позначити заново.
tag-genres-heading = Проставити жанри
tag-genres-input-placeholder = Введіть жанр
tag-genres-key-pick = Обрати
tag-genres-key-add = У поле
tag-genres-key-album = Весь альбом
tag-genres-library-loading = Медіатека ще завантажується; спробуйте трохи згодом.
tag-genres-no-file = У медіатеці немає файлу для цього треку.
tag-genres-no-suggestions = Немає що запропонувати; введіть жанр.
tag-genres-progress = { $at } з { $total } без жанру
tag-genres-skip = Пропустити
tag-genres-thinking = Читаємо сусідів
tag-genres-undo = Скасувати
tag-genres-unwritable = Цей трек лежить усередині спільного cue-образу, тож його жанр не записати. Пропустіть його.
tag-genres-window-title = rox - Проставити жанри
tag-genres-looking-up = Питаємо Last.fm
tag-genres-lookup = Знайти на Last.fm
tag-genres-auto-lookup = Автоматично
tag-genres-lookup-found = Last.fm позначає { $artist } як: { $tags }
tag-genres-lookup-none = У Last.fm немає тегів для { $artist }.
tag-genres-lookup-off = Онлайн-пошук виконавців вимкнено в налаштуваннях.
tag-genres-why-acoustic = { $count ->
    [one] { $count } трек зі схожим звучанням
    [few] { $count } треки зі схожим звучанням
    [many] { $count } треків зі схожим звучанням
   *[other] { $count } треки зі схожим звучанням
}
tag-genres-why-album = { $count ->
    [one] { $count } трек у цьому альбомі
    [few] { $count } треки у цьому альбомі
    [many] { $count } треків у цьому альбомі
   *[other] { $count } треки у цьому альбомі
}
tag-genres-why-artist = { $count ->
    [one] { $count } трек цього виконавця
    [few] { $count } треки цього виконавця
    [many] { $count } треків цього виконавця
   *[other] { $count } треки цього виконавця
}
tag-genres-why-lookup = Last.fm
tag-genres-album-too = { $count ->
    [one] Позначити весь альбом треку і { $count } сусідній трек
    [few] Позначити весь альбом треку і { $count } сусідні треки
    [many] Позначити весь альбом треку і { $count } сусідніх треків
   *[other] Позначити весь альбом треку і { $count } сусіднього треку
}
tag-genres-apply = Застосувати
tag-genres-queue-ask = Запустити чергу?
tag-genres-queue-ask-body = Натискання цифри або клацання варіанта одразу записує жанр у файл і відкриває наступний трек. Те саме стається, якщо застосувати набраний жанр. «Скасувати» повертає останній.
tag-genres-write-ask = Змінити жанр на { $genre }?
tag-genres-write-ask-body = { $count ->
    [one] Жанр буде записано в { $count } файл. «Скасувати» поверне попередній.
    [few] Жанр буде записано в { $count } файли. «Скасувати» поверне попередній.
    [many] Жанр буде записано в { $count } файлів. «Скасувати» поверне попередній.
   *[other] Жанр буде записано в { $count } файлу. «Скасувати» поверне попередній.
}
tag-genres-begin = Запустити чергу
tag-genres-col-genre = Жанр
tag-genres-col-match = Збіг
tag-genres-col-why = Чому
tag-genres-current-genre = Жанр: { $genre }
tag-genres-idle = Нічого не грає. Запустіть чергу, щоб пройти треки без жанру, або увімкніть щось, щоб позначити заново.
tag-genres-idle-selected = Нічого не вибрано. Виберіть трек, щоб позначити його, або запустіть чергу, щоб пройти треки без жанру.
tag-genres-follow = Стежити
tag-genres-no-genre = Жанру ще немає
tag-genres-stop = Зупинити чергу
tag-genres-untagged-count = { $count ->
    [one] { $count } трек без жанру
    [few] { $count } треки без жанру
    [many] { $count } треків без жанру
   *[other] { $count } треку без жанру
}
tag-genres-write-error = { $name }: { $error }
tag-genres-writing = Запис { $done } з { $total }

## Smart playlists
smart-playlist-damaged = Збережені правила цього списку пошкоджено, тому їх не можна прочитати чи змінити.
smart-playlist-edit-title = Редагувати розумний список
smart-playlist-limit-label = Обмеження
smart-playlist-limit-placeholder = Без обмеження
smart-playlist-locked = Правила цього списку збережено новішою версією rox, тому тут їх не можна змінити.
smart-playlist-match-count = { $count ->
    [one] { $count } трек збігається
    [few] { $count } треки збігаються
    [many] { $count } треків збігається
   *[other] { $count } трека збігається
}
smart-playlist-matched-tracks = Треки, що збіглися
smart-playlist-new-title = Новий розумний список
smart-playlist-no-matches = Жоден трек не збігається
smart-playlist-query-label = Запит
smart-playlist-sort-default = Типовий порядок
smart-playlist-sort-added = Додано
smart-playlist-sort-label = Сортування
smart-playlist-unknown-field = «{ $field }:» - це не поле, тож термін збігається як звичайний текст
smart-playlist-any-text = Будь-який текст
smart-playlist-face-rules = Правила
smart-playlist-face-text = Текст
smart-playlist-find-by = Шукати за
smart-playlist-more-tags = Інші теги
smart-playlist-no-rule = Правила не можуть показати «{ $term }», тож запит лишається текстом
smart-playlist-op-at-least = не менше
smart-playlist-op-at-most = не більше
smart-playlist-op-empty = порожньо
smart-playlist-op-has = містить
smart-playlist-op-has-not = не містить
smart-playlist-op-in = міститься в
smart-playlist-op-is = дорівнює
smart-playlist-op-is-not = не дорівнює
smart-playlist-op-less = менше
smart-playlist-op-more = більше
smart-playlist-op-never = ніколи
smart-playlist-op-no = ні
smart-playlist-op-not-in = не міститься в
smart-playlist-op-not-within = не за останні
smart-playlist-op-older = понад
smart-playlist-op-within = за останні
smart-playlist-op-yes = так
smart-playlist-rule-add = Додати правило
smart-playlist-rule-blank = Без значення правило не діє
smart-playlist-rule-blank-number = Без числа правило не діє
smart-playlist-rule-every = Трек має відповідати кожному правилу
smart-playlist-rule-never-in = Містить жодного разу не відтворені треки
smart-playlist-rule-never-out = Без жодного разу не відтворених треків
smart-playlist-rule-number = Введіть ціле число
smart-playlist-rule-length = Введіть хвилини й секунди, наприклад 3:30
smart-playlist-rule-rate = Введіть частоту в кГц, наприклад 44.1
smart-playlist-rule-path = Введіть повний шлях, наприклад /Music/Jazz
smart-playlist-rule-quote = Пошук не знаходить лапок, тож їх прибрано
smart-playlist-rule-subfolders = Вкладені папки теж враховуються
smart-playlist-slip-and = «{ $word }» шукається як текст. Усі умови й так мають збігтися, приберіть його
smart-playlist-slip-days = «{ $term }» не задає кількість днів. Пишіть так: lastplayed:<200d
smart-playlist-slip-folder = Щоб вибрати одну папку, вкажіть повний шлях після знака рівності, наприклад folder:="/Music/Jazz"
smart-playlist-slip-hyphen = «{ $term }» шукається як текст. Дефіс виключає лише з полем, наприклад -title:live
smart-playlist-slip-lyrics = «{ $term }» шукається як текст, а не в текстах пісень. has:lyrics знаходить треки з текстом, а -lyrics без нього
smart-playlist-slip-not = «{ $word }» шукається як текст. Щоб виключити, поставте дефіс перед полем, наприклад -genre:rock
smart-playlist-slip-number = «{ $term }» не задає число. Пишіть так: { $field }:>=4
smart-playlist-slip-or = Умови АБО немає, тож «{ $word }» шукається як текст. Збігтися має все
smart-playlist-slip-stars = Оцінки йдуть від 0 до 5
smart-playlist-slip-unit = «{ $word }» шукається як текст. Дні пишуться літерою d без пробілу, наприклад lastplayed:<200d
smart-playlist-slip-year = Роки не можна порівнювати. year:199 знаходить 1990-ті
smart-playlist-unit-days = { $count ->
    [one] день
    [few] дні
    [many] днів
   *[other] дня
}
smart-playlist-unit-days-ago = { $count ->
    [one] день тому
    [few] дні тому
    [many] днів тому
   *[other] дня тому
}
smart-playlist-window-title = rox - { $verb }

## Playlist creation
grouping-add-ask = Питати
grouping-add-whole = Усе групування
grouping-add-onward = Починаючи з трека
grouping-add-picked = Лише вибране
grouping-ask-intro = Треки одного альбому з однаковим тегом «Групування» можуть бути пов'язані, наприклад коли пісні переходять одна в одну. Ви вибрали лише частину таких треків.
grouping-ask-name = Групування: { $name } ({ $album })
grouping-ask-reach = Цей тег у бібліотеці: { $reach }
grouping-ask-more-tracks = { $count ->
    [one] Ще { $count } трек
    [few] Ще { $count } треки
    [many] Ще { $count } треків
   *[other] Ще { $count } треки
}
grouping-ask-more-groupings = { $count ->
    [one] Ще { $count } групування
    [few] Ще { $count } групування
    [many] Ще { $count } групувань
   *[other] Ще { $count } групування
}
grouping-ask-others = Інші теги «Групування» в бібліотеці: { $count }
grouping-ask-more = Ще { $count }
grouping-ask-queue = Що додавати в чергу, коли ви вибрали частину групування?
grouping-ask-playlist = Що додавати до списку відтворення, коли ви вибрали частину групування?
grouping-ask-whole = Додає всі його треки в порядку альбому.
grouping-ask-onward = Додає вибраний трек і ті, що йдуть після нього.
grouping-ask-picked = Додає вибрані треки й більше нічого. Підійде, якщо в тегу «Групування» у вас жанри або настрої.
grouping-ask-adds = Цього разу також: { $titles }
grouping-ask-adds-count = { $count ->
    [one] Цього разу це ще { $count } трек.
    [few] Цього разу це ще { $count } треки.
    [many] Цього разу це ще { $count } треків.
   *[other] Цього разу це ще { $count } треки.
}
grouping-ask-adds-none = Цього разу більше додавати нічого.
grouping-ask-queue-later = Відтепер rox робитиме так під час додавання в чергу й більше не питатиме. Змінити це можна в Налаштування > Відтворення.
grouping-ask-playlist-later = Відтепер rox робитиме так під час додавання до списку відтворення й більше не питатиме. Змінити це можна в Налаштування > Відтворення.
grouping-ask-add = Додати
playlist-create-not-savable = Назвіть список, щоб його зберегти
playlist-create-placeholder = Назва списку
playlist-create-rename-title = Перейменувати список
playlist-create-title = Новий список відтворення
playlist-create-folder-title = Нова папка
playlist-create-folder-rename-title = Перейменувати папку
playlist-create-folder-placeholder = Назва папки
playlist-create-folder-not-savable = Назвіть папку, щоб її зберегти
playlist-create-in-folder = У папці { $folder }
playlist-create-in-rox = У rox
playlist-create-on-service = У { $service }
playlist-create-where = Де
playlist-create-window-title = rox - { $verb }
track-title-not-savable = Дайте треку назву, щоб зберегти його
track-title-saving = Збереження назви
track-title-window-title = rox - Перейменування треку

## Cover tools
cover-art-back = Зворот
cover-art-disc = Диск
cover-art-front = Лице
cover-artwork = Зображення
    .description = Яку картинку показувати; слот, якого у файлі немає, відкочується до лицьової обкладинки
cover-animated = Анімована обкладинка
    .description = Відтворює анімовану обкладинку з папки альбому, наприклад cover.gif, cover.webp або cover.mp4, поки грає музика
cover-animated-needs-ffmpeg = Анімована обкладинка цього альбому є відео, і для відтворення потрібен FFmpeg.
cover-disc-style = Стиль диска
    .description = Оформити зображення як CD або як етикетку вінілової платівки
cover-disc-off = Вимк.
cover-disc-cd = CD
cover-disc-vinyl = Вініл
cover-editor-choose-image = Вибрати зображення
cover-editor-from-folder = З файлу { $file } у теці, у треку обкладинки немає
cover-editor-multiple = Кілька
cover-editor-none = Немає
cover-editor-not-an-image = Цей файл - не зображення, яке rox може вбудувати
cover-editor-not-decoded = Це зображення не вдалося декодувати
cover-editor-reading = Читаємо поточну обкладинку
cover-editor-remove = Прибрати
cover-editor-replace = Замінити
cover-editor-revert = Повернути як було
cover-editor-save-errors = Файлів з помилкою: { $count }; { $error }
cover-editor-saving-progress = Зберігаємо { $done }/{ $total }
cover-editor-search-online = Шукати онлайн
cover-editor-section = Обкладинка
cover-editor-slot-back = Задня обкладинка
cover-editor-slot-front = Лицьова обкладинка
cover-editor-slot-media = Носій
cover-editor-slot-artist = Виконавець
cover-inspector-window-title = rox - Обкладинка
cover-inspector-fit = Вписати
cover-inspector-actual-size = 1:1
cover-inspector-copy = Копіювати
cover-inspector-save = Зберегти
cover-inspector-position = { $index } з { $count }
cover-inspector-pixels = { $width } x { $height }
cover-inspector-zoom = { $percent }%
cover-inspect = Відкрити в повному розмірі
shader-read-error = читання { $path }: { $error }
plugin-sync-still-paging = { $collection } досі віддає сторінки після { $pages }
cover-editor-will-remove = Буде прибрано
cover-editor-window-title = rox - Обкладинка
cover-matcher-blocked-fetching = Тягнемо повне зображення
cover-matcher-blocked-no-cover = Немає обкладинки, яку поставити
cover-matcher-blocked-pick = Виберіть обкладинку, щоб її поставити
cover-matcher-cover-count = { $count ->
    [one] { $count } обкладинка
    [few] { $count } обкладинки
    [many] { $count } обкладинок
   *[other] { $count } обкладинки
}
cover-matcher-editor-closed = Редактор обкладинок було закрито
cover-matcher-no-covers = Обкладинок не знайдено
cover-matcher-search-failed = Пошук не вдався: { $error }
cover-matcher-searching = Шукаємо
cover-matcher-set-cover = Поставити обкладинку
cover-matcher-setting = Ставимо...
cover-matcher-tile-info = { $provider }  { $width }px
cover-matcher-unsupported-format = Формат зображення не підтримується
cover-matcher-window-title = rox - Пошук обкладинок
cover-spin = Обертання
    .description = Крутити диск, поки грає трек; діє для слота диска або для стилю диска
cover-spin-disc = Крутити диск
cover-spin-ramp = Розгін
    .description = Скільки диску треба, щоб набрати повну швидкість і щоб зупинитися
cover-spin-speed = Швидкість обертання
    .description = Повна швидкість, обертів на хвилину
cover-fit = Масштабування
    .description = Вписати показує зображення повністю; Обрізати заповнює панель і зрізає зайве; Розтягнути заповнює її, не зважаючи на пропорції
cover-fit-crop = Обрізати
cover-fit-letterbox = Вписати
cover-fit-stretch = Розтягнути
cover-search-blocked-format = Пошук обкладинки недоступний: rox не може зберегти її у цей файл ({ $format })
cover-search-blocked-missing = Пошук обкладинки недоступний: файл цього треку відсутній
cover-search-blocked-offline = Пошук обкладинки недоступний: усі джерела обкладинок вимкнено в розділі Налаштування > { $page }
cover-search-blocked-remote = Пошук обкладинки недоступний: цей трек не є файлом на цьому комп'ютері
cover-search-blocked-unlisted = Пошук обкладинки недоступний: цього треку немає в медіатеці
cover-suggest-confirm = Підтвердити
cover-suggest-confirm-hint = Зберегти цю обкладинку у файли альбому
cover-suggest-failed = Не вдалося зберегти обкладинку: { $reason }
cover-title = Обкладинка
cover-preset-turntable = Програвач
cover-preset-cd-player = CD-плеєр
cover-preset-disc-scan = Скан диска
cover-preset-preview = Попередній перегляд

## Lyrics
lyrics-always-centered = Завжди по центру
    .description = Додати відступи з країв, щоб перший і останній рядки теж могли стати по центру
lyrics-bold = Жирний
lyrics-build-word-by-word = Стежити за словами
    .description = Вести позначку читання по активному рядку. «З таймінгами» лише для текстів із часом кожного слова, «Завжди» оцінює його і для решти
lyrics-edge-bottom = Знизу
lyrics-edge-top = Згори
lyrics-edit-clear = Прибрати
lyrics-edit-clear-all-times = Усі позначки
lyrics-edit-clear-word-times = Позначки слів
lyrics-edit-detail-by = Розмітка
lyrics-edit-detail-language = Мова пісні
lyrics-edit-detail-length = Тривалість
lyrics-edit-details = Відомості
lyrics-edit-details-fill = Узяти з треку
lyrics-edit-format-plain = звичайний текст
lyrics-edit-hint-line = щоб позначити рядок, або
lyrics-edit-hint-to-save = щоб зберегти,
lyrics-edit-hint-word = щоб позначити слово
lyrics-edit-language-invalid = Код мови має вигляд en, ja або ja-Latn
lyrics-edit-loading = Читаємо аркуш
lyrics-edit-lyrics = Редагувати текст
lyrics-edit-needs-times = Переклади, читання й голоси з'являться, щойно рядки матимуть час
lyrics-edit-offset = Зсув
lyrics-edit-offset-unit = с
lyrics-edit-reading = Читання
lyrics-edit-reading-for = Читання для
lyrics-edit-reading-kana = Запишіть читання хіраганою або катаканою
lyrics-edit-reading-kanji-only = Читання ставиться лише над кандзі, тож виділіть самі кандзі
lyrics-edit-reading-pick = Виділіть кандзі в тексті або поставте курсор поруч, щоб задати їм читання
lyrics-edit-reading-placeholder = Як читається, каною
lyrics-edit-saves-beside = Зберігається як { $format } у { $file }, файл { $old } лишається
lyrics-edit-saves-sidecar = Зберігається як { $format } у { $file }
lyrics-edit-saves-store = Зберігається як { $format } у теці текстів rox
lyrics-edit-saves-tag = Зберігається як { $format } у тезі тексту треку
lyrics-edit-saving = Зберігаємо
lyrics-edit-section = Текст пісні
lyrics-edit-stamp = Позначити
lyrics-edit-stamp-time = Позначити { $time }
lyrics-edit-stamp-word = Позначити слово
lyrics-edit-translating = Переклад рядка
lyrics-edit-translation = Переклад
lyrics-edit-translation-no-line = Поставте курсор на рядок тексту, щоб перекласти його
lyrics-edit-translation-placeholder = Введіть переклад і натисніть Enter
lyrics-edit-voice = Голос
lyrics-edit-voice-add = Додати
lyrics-edit-voice-for = Голос для
lyrics-edit-voice-no-line = Поставте курсор на рядок тексту або виділіть кілька, щоб задати їм голос
lyrics-edit-voice-none = Без голосу
lyrics-edit-voice-placeholder = Новий голос
lyrics-edit-warning-count = { $at } з { $count }
lyrics-edit-warning-empty-voice = Цей голос не має імені, тож у рядка голосу немає
lyrics-edit-warning-line = Рядок { $line }
lyrics-edit-warning-offset = Зсув не є числом, тож його не враховано
lyrics-edit-warning-orphan-background = Над цим бек-вокалом немає рядка тексту, тож він не показується
lyrics-edit-warning-orphan-translation = Над цим перекладом немає рядка тексту, тож він не показується
lyrics-edit-warning-reading = Читання пишеться каною лише над кандзі, тож це показане як текст
lyrics-edit-warning-time = Цей час не читається, тож рядок не показується
lyrics-edit-warning-translation = Код мови цього перекладу не читається, тож він не показується
lyrics-edit-warning-translation-voice = Переклад бере голос свого рядка, тож голос тут не враховано
lyrics-edit-warning-untimed = Цей рядок ще не має часу, тож він не показується під час пісні
lyrics-edit-warning-word-time = Час слова в цьому рядку не читається, тож він показаний як текст
lyrics-edit-window-title = rox - Редагування тексту
lyrics-fade-lines-in = Проявляти рядки
    .description = Виводити рядок із тьмяного, коли він стає активним
lyrics-falloff-edge = Бік згасання
    .description = З якого боку від активного рядка згасання тьмянить
lyrics-find-online = Знайти текст онлайн...
lyrics-follow-playback = Стежити за відтворенням
    .description = Плавно вести активний рядок до середини, поки грає синхронізований аркуш
lyrics-line-accent = Виділяти поточний рядок
    .description = Показувати рядок, який зараз співають, акцентним кольором
lyrics-wheel = Коліща миші
    .description = Що робить прокручування, поки синхронізований аркуш стежить за піснею. «Гортати текст» прокручує аркуш, не чіпаючи пісні, за кілька секунд повертається до рядка, що звучить, і нічого не робить там, де вміщується один рядок. «Перемотувати пісню» переходить піснею рядок за рядком
lyrics-wheel-browse = Гортати текст
lyrics-wheel-seek = Перемотувати пісню
lyrics-font = Шрифт
    .description = Гарнітура тексту пісні; типова йде за шрифтом застосунку
lyrics-furigana = Фурігана
    .description = Показувати читання дрібним шрифтом над кандзі, до яких вони належать
lyrics-gap-threshold = Поріг паузи
    .description = Скільки має тривати вступ чи пауза, перш ніж вона дістане перепочинок
lyrics-follow-words-off = Вимк.
lyrics-follow-words-synced = З таймінгами
lyrics-follow-words-always = Завжди
lyrics-head-build = Збирання
lyrics-head-fill = Заливка
lyrics-hide-upcoming = Приховувати наступні рядки
    .description = Тримати прихованим кожен рядок, до якого позначка ще не дійшла, щоб аркуш відкривався по ходу
lyrics-one-line = По одному рядку
    .description = Показує лише рядок, що звучить, по центру панелі, щоб він умістився й у низькій панелі
lyrics-lead-in-rest = Перепочинок на вступі
    .description = Показувати порожній перепочинок перед довгим вступом, щоб перший рядок проявився, коли він настане
lyrics-line-falloff = Згасання рядків
    .description = Наскільки кожен рядок тьмяніє з кожним кроком від активного
lyrics-line-spacing = Міжрядковий інтервал
    .description = Наскільки далеко стоять один від одного синхронізовані рядки, кратно розміру тексту
lyrics-look-again = Шукати знову
lyrics-mark-dots = Крапки
lyrics-mark-note = Нота
lyrics-marked-notice = Позначено: без тексту
lyrics-matcher-blocked-no-match = Немає збігу, який застосувати
lyrics-matcher-blocked-pick = Виберіть збіг, щоб застосувати
lyrics-matcher-blocked-saving = Зберігаємо слова
lyrics-matcher-match-count = { $count ->
    [one] { $count } збіг
    [few] { $count } збіги
    [many] { $count } збігів
   *[other] { $count } збіга
}
lyrics-matcher-no-query = У цього треку немає виконавця й назви, за якими шукати збіг
lyrics-matcher-pick-preview = Виберіть збіг, щоб переглянути
lyrics-matcher-raw = Початковий текст
lyrics-matcher-search-failed = Пошук не вдався: { $error }
lyrics-matcher-searching = Шукаємо
lyrics-matcher-no-matches = Збігів не знайдено
lyrics-matcher-synced-tag = { $provider }  синхронізовано
lyrics-matcher-word-synced-tag = { $provider }  синхронізовано за словами
lyrics-matcher-window-title = rox - Пошук тексту
lyrics-no-lyrics-notice = Немає тексту
lyrics-no-lyrics-track = Для цього треку немає тексту
lyrics-pick-match = { $count ->
    [one] Вибрати з { $count } збігу
    [few] Вибрати з { $count } збігів
    [many] Вибрати з { $count } збігів
   *[other] Вибрати з { $count } збігу
}
lyrics-read-head-style = Позначка читання
    .description = Як активний рядок показує позначку: караоке-заливкою по всьому рядку чи словами, що збираються по черзі
lyrics-rest-in-gaps = Перепочинок у паузах
    .description = Переходити на порожній перепочинок у довгому інструментальному програші замість того, щоб тримати останній рядок
lyrics-rest-marker = Позначка перепочинку
    .description = Що показує безслівний рядок у синхронізованому аркуші: паузи й порожні рядки
lyrics-hide-notices = Приховувати порожні підказки
    .description = Залишає панель порожньою без треку чи без тексту; кнопка пошуку й назва пісні слідують своїм перемикачам
lyrics-hide-empty = Згортати без тексту
    .description = Без треку чи без тексту панель не займає місця, і сусідні панелі змикаються
lyrics-search-button = Кнопка пошуку онлайн
    .description = Показувати кнопку пошуку на порожній панелі; меню правої кнопки все одно знаходить текст
lyrics-search-online = Шукати онлайн
lyrics-show-song-name = Показувати назву пісні
    .description = Показувати назву треку на порожній панелі, над рядком про відсутній текст
lyrics-text-size = Розмір тексту
    .description = Текст пісні; висота синхронізованого рядка йде за ним
lyrics-title = Текст пісні
lyrics-title-unsynced = Назва над несинхронізованим
    .description = Закріпити назву треку над несинхронізованим аркушем, щоб її було видно й на низькій панелі
lyrics-translation = Переклад
lyrics-translations = Переклади
    .description = Показувати переклад дрібнішим рядком під кожним рядком тексту; якщо мов кілька, мову обирають у меню
lyrics-unsure-notice = Жоден збіг не був достатньо впевненим, щоб його зберегти
lyrics-unsung-dim = Затемнення неспіваного
    .description = Наскільки заливка гасить ще не співану частину активного рядка
lyrics-voice-colours = Кольори голосів
    .description = Підфарбовувати рядки кожного голосу в дуеті чи хоровій пісні, щоб відрізняти їх від решти
lyrics-wipe-lyrics = Стерти текст
lyrics-word-accent = Виділяти нові слова
    .description = У режимі «Збирання» кожне слово з'являється акцентним кольором, а потім набуває кольору тексту
lyrics-wrap-lines = Переносити довгі рядки
    .description = Хай заширокий для панелі рядок переходить на наступний, а не обрізається
lyrics-preset-karaoke = Караоке
lyrics-preset-teleprompter = Телесуфлер
lyrics-preset-quiet = Тихий

## Analysis passes
pass-acoustic-body = { $model } з'ясовує, як звучить кожен із них, щоб медіатека могла знаходити музику, схожу на ту, що грає. Усе працює на цій машині, а вже описане пропускається. { $lands }
pass-acoustic-lands-database = Результати лягають у базу медіатеки, а ваші файли лишаються недоторканими.
pass-acoustic-lands-tags = Результати лягають у базу медіатеки, а для MP3, FLAC, Opus, WavPack, Monkey's Audio і Musepack ще й у власні теги кожного файлу, тож вони збережуться, якщо базу перебудують. Інші формати лишаються з копією в базі.
pass-acoustic-title = { $count ->
    [one] Проаналізувати { $count } трек?
    [few] Проаналізувати { $count } треки?
    [many] Проаналізувати { $count } треків?
   *[other] Проаналізувати { $count } трека?
}
pass-analyze = Проаналізувати
pass-estimate-at = { $estimate } при { $workers_phrase }.
pass-estimate-button = Оцінити
pass-estimating = Оцінюємо...
pass-measure = Виміряти
pass-no-estimate = На цій машині ще нічого не працювало, тож оцінки немає. Кнопка Оцінити прожене кілька треків і порахує решту звідти.
pass-replaygain-body = Кожен файл декодується й міряється, щоб він грав із тією гучністю, під яку його зводили. Альбоми міряються цілком там, де жоден із їхніх треків не має підсилення. { $lands }
pass-replaygain-lands-database = Числа лягають у базу медіатеки, а ваші файли лишаються недоторканими.
pass-replaygain-lands-tags = Числа записуються назад у теги кожного файлу, звідки їх читає кожен інший програвач.
pass-replaygain-title = { $count ->
    [one] Виміряти { $count } трек?
    [few] Виміряти { $count } треки?
    [many] Виміряти { $count } треків?
   *[other] Виміряти { $count } трека?
}
pass-tempo-body = З кожного файлу декодуються два вікна по пів хвилини, і в них рахуються біти, а якщо ці два розходяться, читаються ще вікна, щоб медіатека могла показати, з якою швидкістю йде трек. Найкраще це працює на музиці, записаній під клік, а те, що зміряти не вдається, пропускається. Числа лягають у базу медіатеки, а ваші файли лишаються недоторканими.
pass-tempo-retry-body = Ці треки попередній прохід уже прослухав і ритму в них не знайшов. Повтор знову декодує кожен із них, тож сенс у ньому з'являється лише після того, як рахування ударів стало кращим.
pass-tempo-retry-title = Прослухати заново відхилені треки ({ $count })?
pass-tempo-title = { $count ->
    [one] Знайти темп { $count } треку?
    [few] Знайти темп { $count } треків?
    [many] Знайти темп { $count } треків?
   *[other] Знайти темп { $count } трека?
}
pass-timing = Міряємо час кількох треків
pass-timing-failed = Не вдалося зміряти цю медіатеку: { $error }
pass-fill = Заповнити
pass-sortnames-body = Кожного виконавця шукаємо на MusicBrainz заради латинського написання, за яким він сортується, щоб 米津玄師 потрапив на літеру Y. Сервіс дозволяє один запит на секунду, і саме це задає темп. Відповіді потрапляють у базу медіатеки, файли не чіпаються ніколи.
pass-sortnames-scope-all = Шукати й ті імена, які вже сортуються латиницею
pass-romanize = Романізувати
pass-romanize-body = Кожну назву, альбом і виконавця без імені для сортування читаємо латинкою, щоб レモン знаходилося за запитом "lemon". Корейській та китайській більше нічого не потрібно. Японським кандзі потрібен словник із Налаштування > Медіатека, а IPADIC помиляється в іменах досить часто, щоб редактор тегів був на місці для виправлення. Відповіді потрапляють у базу медіатеки, файли не чіпаються ніколи.
pass-romanize-title = Прочитати латинкою назв: { $count }?
pass-romanize-skips-kanji = { $kanji } із { $total } значень — це кандзі, їх буде пропущено, доки не встановлено японський словник. Візьміть його в Налаштування > Медіатека.
pass-sortnames-title = Знайти виконавців: { $count }?
pass-workers = Потоки

## Search
quick-play-comfortable-rows = Просторі рядки
    .description = Дати кожному результату більше висоти
settings-application-show-in = Клацання альбому та виконавця
    .description = «Авто» додає тег у поле запиту, якщо воно є в робочому просторі, інакше відкриває пошук. «Пошук» завжди відкриває пошук, зокрема з поля запиту
settings-application-show-in-search = Пошук
settings-application-show-in-adaptive = Авто
quick-play-whole = Альбоми, виконавці та жанри
    .description = Що робить клацання альбому, виконавця або жанру в результатах
quick-play-whole-show = Показати
quick-play-track = Треки
    .description = Що робить клацання треку в результатах
quick-play-dim = Затемнювати тло
    .description = Затемнювати головне вікно позаду пошуку
quick-play-keep-open = Не закривати
    .description = Залишати пошук поверх головного вікна відкритим після вибору
quick-play-terms = Умови пошуку
    .description = Показувати умови на зразок title: і year: під результатами
quick-play-display = Параметри показу
quick-play-cover = Обкладинка
    .description = Показувати мініатюру обкладинки ліворуч від кожного результату
quick-play-duration = Тривалість
    .description = Показувати довжину кожного результату праворуч
quick-play-search-placeholder = Пошук у медіатеці
quick-play-library-empty = Медіатека порожня
quick-play-subtitle = Підпис
    .description = Показувати виконавця й альбом під кожним результатом
quick-play-syntax-absent = Рядки взагалі без значення
    .example = -year
quick-play-syntax-exclude = Усе, крім збігів
    .example = -genre:rock
quick-play-syntax-field = Закріпити одне поле, значення з пробілами в лапках
    .example = artist:"Daft Punk"
quick-play-syntax-custom = Будь-який інший тег із ваших файлів, за його назвою
    .example = tag:mood:calm
quick-play-syntax-free = Збігається з назвою, виконавцем, виконавцем альбому, альбомом або жанром
    .example = daft punk
quick-play-syntax-numeric = Порівняння числа; plays:0 і added:<90d працюють так само
    .example = rating:>=4
quick-play-syntax-length = Довші за п’ять хвилин
    .example = length:>5:00
quick-play-syntax-lyrics = Треки з текстом пісні
    .example = has:lyrics
quick-play-syntax-title = Синтаксис пошуку
quick-play-syntax-year = Це цифри, тож префікс бере ціле десятиліття
    .example = year:199
quick-play-hint-folder = одна папка з усім вмістом
quick-play-hint-not-within = { $count ->
    [one] не за останній { $count } день
    [few] не за останні { $count } дні
    [many] не за останні { $count } днів
   *[other] не за останні { $count } дня
}
quick-play-hint-not-within-or-never = { $count ->
    [one] не за { $count } день або ніколи
    [few] не за { $count } дні або ніколи
    [many] не за { $count } днів або ніколи
   *[other] не за { $count } дня або ніколи
}
quick-play-hint-older = { $count ->
    [one] понад { $count } день тому
    [few] понад { $count } дні тому
    [many] понад { $count } днів тому
   *[other] понад { $count } дня тому
}
quick-play-hint-played = відтворено хоча б раз
quick-play-hint-played-more = { $count ->
    [one] відтворено понад { $count } раз
    [few] відтворено понад { $count } рази
    [many] відтворено понад { $count } разів
   *[other] відтворено понад { $count } разу
}
quick-play-hint-stars = { $count ->
    [one] { $count } зірка
    [few] { $count } зірки
    [many] { $count } зірок
   *[other] { $count } зірки
}
quick-play-hint-stars-up = { $count ->
    [one] { $count } зірка й більше
    [few] { $count } зірки й більше
    [many] { $count } зірок і більше
   *[other] { $count } зірки й більше
}
quick-play-hint-unplayed = жодного разу не відтворено
quick-play-hint-unrated = без оцінки
quick-play-hint-within = { $count ->
    [one] за останній { $count } день
    [few] за останні { $count } дні
    [many] за останні { $count } днів
   *[other] за останні { $count } дня
}
quick-play-syntax-folder = Папка з усім вмістом, за будь-якою частиною шляху
    .example = folder:"Music/Jazz"
quick-play-syntax-folder-whole = Лише ця папка з усім вмістом, за повним шляхом
    .example = folder:="/Music/Jazz"
quick-play-syntax-recent = Відтворено за останні 30 днів
    .example = lastplayed:<30d
quick-play-syntax-stale = Не відтворено за останні 200 днів або ніколи
    .example = -lastplayed:<200d
quick-play-tag-album = Альбом
quick-play-tag-artist = Виконавець
quick-play-tag-genre = Жанр

## Drawer panel
drawer-add-tooltip = Додати панель-шухляду
drawer-slot-drawer = Панель шухляди: { $panel }
drawer-answers = Відгукується на
    .description = Які вибори відкривають шухляду: лише її власна головна панель чи будь-яка панель поза нею
drawer-dim = Притлумлення
    .description = Наскільки сильно головна панель тьмяніє за відкритою шухлядою
drawer-edge = Край
    .description = Край, до якого шухляда тулиться і з якого висувається
drawer-edge-bottom = Знизу
drawer-edge-top = Згори
drawer-handle = Ручка
    .description = Показувати ручку на краю панелі. Прихована, від шухляди нічого не видно до вибору, а далі ручка лишається, поки тримається вибір, тож складену шухляду можна витягти назад
drawer-open-on = Відкривати за
    .description = Затримка на ручці відкриває шухляду завжди; вибір додає до цього вибір у головній панелі
drawer-pin-open = Тримати відкритою
drawer-reveal = Розкриття
    .description = Яку частину панелі накриває відкрита шухляда
drawer-scope-elsewhere = Деінде
drawer-scope-main = Головна панель
drawer-title = Шухляда
drawer-trigger-hover = Наведення
drawer-trigger-selection = Вибір

## Popover panel

popover-color = Колір
popover-empty = Порожньо. Увімкніть режим дизайну, щоб додати панель
popover-fit = За вмістом
    .description = Відкривається на висоту списку всередині, незалежно від висоти нижче. Панель без власної висоти відкривається на висоту, задану нижче
popover-height = Висота
    .description = Висота відкритої панелі. У тісному вікні вона зменшується
popover-icon = Значок
    .description = Значок на кнопці. Без значка й підпису кнопка показує значок панелі, яку відкриває
popover-label = Підпис
    .description = Текст на кнопці, поруч зі значком або замість нього
popover-preset-playback-menu = Меню відтворення
popover-slot-panel = Панель у спливному вікні: { $panel }
popover-title = Спливна панель
popover-width = Ширина
    .description = Ширина відкритої панелі. У тісному вікні вона зменшується

## Mini player
mini-tip-back = Назад до повної розкладки
mini-tip-shrink = Стиснути до міні-програвача

## System tray
tray-open = Відкрити
tray-pause = Пауза
tray-play = Відтворити
tray-quit = Вийти

## Window controls
window-controls-close = Закрити
window-controls-maximize = Розгорнути
window-controls-exit-fullscreen = Вийти з повноекранного режиму
window-controls-fullscreen-zoom = Повний екран, або клацання з Option для збільшення
window-controls-mini-toggle = Перемикач міні
window-controls-minimize = Згорнути
window-controls-pieces = Кнопки
    .description = Тягніть уздовж смуги, щоб змінити порядок; тягніть між рядками або беріть x і плюс на позначці, щоб ховати й показувати. Перемикач міні показується, щойно призначено міні-розкладку
window-controls-pin = Закріпити
window-controls-pin-mini-only = Закріплювати лише в міні
    .description = Показувати кнопку закріплення, лише поки вікно на міні-розкладці. У Wayland для закріплення потрібен KWin і встановлення не з Flatpak
window-controls-pin-tip-off = Більше не тримати поверх інших вікон
window-controls-pin-tip-on = Тримати поверх інших вікон
window-controls-style = Стиль
    .description = Плоскі значки або світлофори macOS
window-controls-style-icons = Значки
window-controls-title = Кнопки вікна
window-controls-traffic-lights = Світлофори

## Section names the audio panels share. Each one heads the same kind of
## rows in the spectrum, VU, oscilloscope and spectrogram settings, so
## they're defined once rather than per panel.
viz-section-analysis = Аналіз
viz-section-color = Колір
viz-section-peaks = Піки
viz-section-playback = Відтворення
viz-section-scale = Шкала
viz-section-signal = Сигнал

## Spectrum panel
spectrum-attack = Атака
    .description = Скільки часу смуга піднімається майже до гучнішого рівня
spectrum-axis-labels = Підписи осі
    .description = Позначати діапазон поперек панелі: октави (C1, C2, ...) або частоти (100, 1k, 10k)
spectrum-bar-gap = Проміжок між смугами
    .description = Місце між смугами, ширші проміжки вміщують менше смуг
spectrum-bar-width = Ширина смуги
    .description = Наскільки товстою малюється кожна смуга, тонші вміщують більше діапазонів
spectrum-block-gap = Проміжок між блоками
    .description = Шов між комірками в стовпчику
spectrum-block-height = Висота блока
    .description = Наскільки високою малюється кожна комірка в стовпчику
spectrum-cap-gravity = Тяжіння позначок
    .description = Наскільки різко падають позначки піків, коли смуга опускається
spectrum-ceiling = Стеля
    .description = Рівень, що заповнює смугу доверху, тож усе гучніше за нього впирається туди
spectrum-fft-size = Розмір FFT
    .description = Вікно аналізу; коротке реагує швидко, довге розрізняє тонше
spectrum-floor = Підлога
    .description = Рівень біля основи смуг, тож усе тихіше за нього нічого не малює
spectrum-frequency-scale = Шкала частот
    .description = Як смуги розподіляються діапазоном: логарифмічна дає кожній октаві однакову ширину, мел іде за сприйняттям висоти, лінійна дає кожному герцу однакову ширину
spectrum-gradient-base-color = Основний колір
    .description = Тихий кінець власної шкали
spectrum-gradient-cover = Обкладинка
spectrum-gradient-curve = Крива
    .description = Наскільки гучним має бути рівень, щоб набути кольору вершини. 1 змішує рівномірно, більші значення залишають його для піків
spectrum-gradient-mode = Градієнт
    .description = Забарвлювати смуги за гучністю: шкалою теми, кольорами обкладинки при темі пісні або власною парою
spectrum-gradient-theme = Тема
spectrum-gradient-tip-color = Колір вершини
    .description = Гучний кінець власної шкали
spectrum-high-bound-description = Найвища частота, яку аналізують смуги
spectrum-high-fft-size = Високий розмір FFT
    .description = Вікно аналізу для смуг вище за розділ
spectrum-hold-on-pause = Тримати на паузі
    .description = Заморозити смуги на паузі замість того, щоб дати їм упасти в тишу
spectrum-labels-frequency = Частота
spectrum-labels-pitch = Висота тону
spectrum-level-lines = Лінії рівня
    .description = Малювати лінії поперек панелі на заданих рівнях
spectrum-level-marks = Позначки рівня
    .description = Підписати лінії рівня в dBFS
spectrum-low-bound-description = Найнижча частота, яку аналізують смуги
spectrum-orientation = Орієнтація
    .description = Край, від якого ростуть смуги
spectrum-outline-bars = Контурні смуги
    .description = Малювати кожну смугу порожнім контуром замість заливки
spectrum-outline-width = Товщина контуру
    .description = Товщина обведення порожніх смуг
spectrum-peak-caps = Позначки піків
    .description = Тримати позначку на недавньому піку кожної смуги
spectrum-release = Спад
    .description = Скільки часу смуга опускається майже до кінця, коли звук стихає
spectrum-scale-linear = Лінійна
spectrum-scale-log = Логарифмічна
spectrum-scale-mel = Мел
spectrum-section-bands = Смуги
spectrum-split-at = Розділ на
    .description = Де сходяться зони, прив'язано до найближчої смуги
spectrum-split-zones = Розділити зони
    .description = Аналізувати нижче й вище за частоту розділу з різними розмірами вікна
spectrum-style = Стиль
    .description = Класичні смуги, блоки в стилі LED або суцільна лінія
spectrum-style-bars = Смуги
spectrum-style-blocks = Блоки
spectrum-style-line = Лінія
spectrum-symmetry = Симетрія
    .description = Скласти спектр навколо центру; вперед ставить низи по краях, назад зводить їх посередині
spectrum-symmetry-forward = Вперед
spectrum-symmetry-reverse = Назад
spectrum-preset-retro = Ретро
spectrum-preset-smooth = Плавний
spectrum-preset-ambient = Ембієнт
spectrum-preset-analyzer = Аналізатор

## Waveform panel
waveform-bar-gap = Проміжок між смугами
    .description = Місце між смугами, нуль зливає їх у суцільну форму
waveform-bar-width = Ширина смуги
    .description = Наскільки товстою малюється кожна смуга
waveform-outline = Контур
    .description = Обводити смуги замість того, щоб їх заливати; злиті смуги читаються як одна форма
waveform-loudness = Смуга гучності
    .description = Малювати рівень RMS пласкішою смугою всередині обвідної піків
waveform-shade-played = Затіняти програне
    .description = Підфарбовувати тло за вже програною частиною треку
waveform-split-bars = Розділити кольори смуг
    .description = Самому вибрати колір смуг з кожного боку від вказівника замість джерела кольору
waveform-played-bars = Програні смуги
    .description = Смуги позаду вказівника відтворення
waveform-unplayed-bars = Непрограні смуги
    .description = Смуги, що ще попереду вказівника
waveform-gradient-mode = Джерело кольору
    .description = Звідки обвідна та смуга беруть кольори: акцент, шкала теми, обкладинка або власна пара
waveform-scrobble-marker = Позначка скроблу
    .description = Тонка лінія там, де трек зараховується у скробл на Last.fm
waveform-bookmarks = Закладки
    .description = Закладки поточного треку у вигляді галочок уздовж нижнього краю: клік переходить до них, правий клік відкриває редагування
waveform-split-channels = Розділити канали
    .description = По рядку на канал, лівий над правим; моно-треки лишаються одним рядком
waveform-live-mode = Вигляд в ефірі
    .description = Що малює смуга, поки йде радіопотік: нічого, звук самого потоку або фігуру, яку вона малює сама
waveform-live-trace = Доріжка
waveform-live-motion = Рух
waveform-live-window = Вікно ефіру
    .description = Скільки секунд радіопотоку охоплює рухома доріжка; ширше вікно, повільніша прокрутка
waveform-live-expression = Формула руху
    .description = x іде від 0 до 1 по ширині смуги, t — це секунди за годинником панелі; sin cos tan abs sqrt exp ln floor min max clamp mix, а також + - * / ^ pi і дужки
waveform-live-expression-error = { $reason }, тому смуга малює фігуру за умовчанням

# Why a motion expression didn't parse; $at is the character position.
expr-error-stray = неочікуваний символ на позиції { $at }
expr-error-unknown = невідоме ім'я на позиції { $at }
expr-error-arity = неправильна кількість аргументів на позиції { $at }
expr-error-unclosed = незакрита дужка на позиції { $at }
expr-error-ended = вираз обривається на позиції { $at }
expr-error-trailing = зайвий текст на позиції { $at }
expr-error-too-deep = надто глибоке вкладення на позиції { $at }
expr-error-too-long = задовго на позиції { $at }

waveform-section-live = Ефір
waveform-streaming = ПОТІК
waveform-unavailable = Для цього треку форма хвилі недоступна
waveform-preset-progress = Прогрес
waveform-preset-solid = Суцільний
waveform-preset-outline = Контур
waveform-preset-stereo = Стерео
waveform-preset-blocks = Блоки

## VU panel
vu-ballistics = Балістика
    .description = VU інтегрує гучність повільно; Пік підскакує вгору й плавно спадає
vu-ballistics-peak = Пік
vu-ballistics-vu = VU
vu-cap-gravity = Тяжіння позначок
    .description = Наскільки різко падають позначки піків, коли індикатор опускається
vu-channels = Канали
    .description = Розділити стереопару або скласти в один індикатор
vu-channels-mono = Моно
vu-channels-stereo = Стерео
vu-db-scale = Шкала дБ
    .description = Малювати за індикаторами підписані лінії сітки на позначках дБ
vu-gradient-mode = Градієнт
    .description = Забарвлювати індикатори за рівнем: шкалою теми, кольорами обкладинки при темі пісні або власною парою
vu-hold-on-pause = Тримати на паузі
    .description = Заморозити індикатори на паузі замість того, щоб дати їм упасти в тишу
vu-orientation = Орієнтація
    .description = Край, від якого ростуть індикатори
vu-peak-caps = Позначки піків
    .description = Тримати позначку на недавньому піку кожного індикатора
vu-section-meter = Індикатор
vu-segment-gap = Проміжок між сегментами
    .description = Шов між комірками в стовпчику
vu-segment-height = Висота сегмента
    .description = Наскільки високою малюється кожна комірка в стовпчику
vu-style = Стиль
    .description = Суцільний стовпчик або сегменти в стилі LED
vu-style-continuous = Суцільний
vu-style-segments = Сегменти
vu-preset-analog = Аналоговий
vu-preset-led-ladder = LED-шкала
vu-preset-peak-hold = Утримання піків
vu-preset-mono-strip = Моно-смуга

## Spectrogram panel
spectrogram-ceiling = Стеля
    .description = Рівень, що відповідає світлому краю кольорової карти, тож усе гучніше за нього впирається туди
spectrogram-colormap = Кольорова карта
    .description = Як гучність перетворюється на колір
spectrogram-colormap-cover = Обкладинка
spectrogram-colormap-grayscale = Відтінки сірого
spectrogram-colormap-ice = Лід
spectrogram-colormap-magma = Magma
spectrogram-colormap-theme = Тема
spectrogram-colormap-viridis = Viridis
spectrogram-direction = Напрямок
    .description = Край, з якого заходять нові стовпці, що також визначає, чи вісь частот іде вгору панеллю, чи впоперек неї
spectrogram-fft-size = Розмір FFT
    .description = Розмір вікна аналізу, компроміс між тим, наскільки швидко стовпець реагує на перехідний процес, і тим, наскільки добре він розділяє дві низькі ноти
spectrogram-floor = Підлога
    .description = Рівень, що відповідає темному краю кольорової карти, тож усе тихіше за нього читається як фон
spectrogram-grid = Сітка
    .description = Лінії частот поверх зображення
spectrogram-high-bound = Верхня межа
    .description = Верх осі частот, обмежений нижче частоти Найквіста, щоб відкинути майже беззвучні найвищі октави
spectrogram-history = Історія
    .description = Скільки стовпців панель тримає, перш ніж найстаріший піде за край
spectrogram-hold-on-pause = Тримати на паузі
    .description = Тримати нерухоме зображення на паузі, а не давати тиші наповзати на нього
spectrogram-labels = Підписи
    .description = Числа частот уздовж лінійки, там, де на панелі є для них місце
spectrogram-log-scale = Логарифмічна шкала
    .description = Давати кожній октаві однакове місце, музичне читання, замість рівномірного кроку в Гц, як у лабораторному приладі
spectrogram-low-bound = Нижня межа
    .description = Низ осі частот
spectrogram-section-picture = Зображення
spectrogram-speed = Швидкість
    .description = Наскільки швидко прокручується зображення, у стовпцях за секунду
spectrogram-preset-lab = Лабораторія
spectrogram-preset-waterfall = Водоспад
spectrogram-preset-ambient = Ембієнт
spectrogram-preset-low-end = Низи

## Oscilloscope panel
oscilloscope-channels = Канали
    .description = Звести в одну криву, накласти одну на одну, або скласти в окрему рамку для кожного
oscilloscope-channels-mono = Моно
oscilloscope-channels-overlay = Накладання
oscilloscope-channels-split = Окремо
oscilloscope-fill = Заливка
    .description = М'яка заливка між кривою та центральною лінією
oscilloscope-gain = Підсилення
    .description = Вертикальний масштаб, щоб підняти тихий трек до читабельної кривої
oscilloscope-gradient-mode = Градієнт
    .description = Забарвлювати криву за розмахом: шкалою теми, кольорами обкладинки при темі пісні або власною парою
oscilloscope-grid = Сітка
    .description = Малювати сітку за кривою
oscilloscope-hold-on-pause = Тримати на паузі
    .description = Тримати нерухомий кадр на паузі, а не давати кривій лягти рівною лінією
oscilloscope-line-width = Товщина лінії
    .description = Наскільки товстою малюється крива
oscilloscope-persistence = Післясвітіння
    .description = Як довго попередні кадри затримуються за кривою, той самий ефект післясвітіння люмінофору
oscilloscope-section-trace = Крива
oscilloscope-trigger = Тригер
    .description = Починати кожен кадр там, де сигнал перетинає рівень тригера, щоб періодичний матеріал стояв на місці. Висота тону натомість прив’язується до періоду ноти, а без чіткої ноти переходить на висхідний
oscilloscope-trigger-falling = Спадний
oscilloscope-trigger-level = Рівень тригера
    .description = Рівень, на якому шукається перетин
oscilloscope-trigger-off = Вимк.
oscilloscope-trigger-pitch = Висота тону
oscilloscope-trigger-rising = Висхідний
oscilloscope-window = Вікно
    .description = Скільки часу охоплює крива по ширині панелі
oscilloscope-preset-phosphor = Люмінофор
oscilloscope-preset-sweep = Розгортка
oscilloscope-preset-zoom = Наближення
oscilloscope-preset-stereo = Стерео

## Shader panel
shader-panel-enable = Увімкнути
shader-panel-inspect = Оглянути
shader-panel-note-empty-body = Виберіть приклад або вкажіть панелі файл .wgsl, який визначає fs_user(uv).
shader-panel-note-empty-title = Шейдер не завантажено.
shader-panel-note-missing-body = Ця панель посилається на шейдер, якого в робочому просторі немає, тож запускати нічого.
shader-panel-note-missing-title = { $name } немає серед шейдерів цього робочого простору.
shader-panel-note-off-body = Джерело і його прив'язки лишаються на місці, просто не працюють.
shader-panel-note-off-title = Цей шейдер вимкнено.
shader-panel-note-pending-body = Він прийшов із розкладкою чи робочим простором, а не з цієї машини, тож лишається вимкненим, поки ви його не переглянете.
shader-panel-note-pending-title = Цей шейдер ще не читали.
## Картка перегляду шейдера, який чекає: звідки прийшло джерело і як
## виглядає обрізаний хвіст лістингу, коли той не влазить у рамку.
shader-pending-origin-file = Нібито прийшов із { $path }
shader-pending-origin-inline = Файлу за ним немає; джерело прийшло з розкладкою
shader-pending-more-lines = { $count ->
    [one] ... ще { $count } рядок
    [few] ... ще { $count } рядки
    [many] ... ще { $count } рядків
   *[other] ... ще { $count } рядка
}
## Виписування шейдера назад у файл.
shader-eject-name-taken = { $count ->
    [one] { $name } уже має { $count } пронумеровану копію серед шейдерів цього робочого простору
    [few] { $name } уже має { $count } пронумеровані копії серед шейдерів цього робочого простору
    [many] { $name } уже має { $count } пронумерованих копій серед шейдерів цього робочого простору
   *[other] { $name } уже має { $count } пронумерованої копії серед шейдерів цього робочого простору
}
shader-eject-not-in-pool = { $name } немає серед шейдерів цього робочого простору
shader-eject-failed = виписування: { $error }
shader-panel-pick = Вибрати шейдер
shader-panel-run-shader = Запустити шейдер
    .description = Вимкнено лишає джерело, закладку й прив'язки на місці й нічого не малює
shader-panel-section-routes = Маршрути

## Редактор шейдерів

shader-edit-here = Редагувати
shader-editor-window-title = rox - Редактор шейдерів
shader-editor-target-screen = Шейдер екрана
shader-editor-target-backdrop = Шейдер тла
shader-editor-origin-pool = Шейдер робочого простору: застосування доходить до кожної поверхні, що його використовує
shader-editor-origin-pool-file = Шейдер робочого простору, робоча копія в { $path }
shader-editor-origin-file = Прив'язаний до { $path }, при застосуванні файл теж записується
shader-editor-origin-inline = Власний код цієї поверхні
shader-editor-apply = Застосувати
shader-editor-revert = Відкотити
shader-editor-close = Закрити
shader-editor-hint-press = Натисніть
shader-editor-hint-apply = щоб застосувати
shader-editor-status-unchecked = Поки нічого перевіряти
shader-editor-status-ok = Компілюється
shader-editor-status-error = Цей шейдер не скомпілювався:
shader-editor-section-uniforms = Uniform-змінні
shader-editor-section-textures = Текстури
shader-editor-section-slots = Слоти
shader-editor-section-signals = Сигнали
shader-editor-slot-unnamed = Слот { $n }
shader-editor-signals-empty = У пулі ще немає сигналів. Додайте їх у вікні «Сигнали», і вони з'являться тут із живими індикаторами.
shader-editor-uniform-time = Секунди роботи шейдера, завмирають разом із потоком
shader-editor-uniform-delta = Секунди з його минулого кадру, 0 на першому
shader-editor-uniform-resolution = Поверхня в пікселях пристрою
shader-editor-uniform-mouse = xy курсор у пікселях пристрою, z і w кнопки
shader-editor-uniform-meta-0 = x гучність, y позиція в треку, z відтворення, w довжина треку в секундах
shader-editor-uniform-meta-1 = x яскравість сторінки, y світла тема, z присутність курсора, w форма вмісту
shader-editor-texture-screen = Те, що під поверхнею в цьому кадрі
shader-editor-texture-prev = Минулий кадр цієї поверхні, для шлейфів

## Genre grid panel
genre-grid-clear-picked = Очистити вибрані жанри
genre-grid-desaturate = Знебарвлювати під час відтворення
    .description = Злити колір з кожної плитки, крім жанру, що грає; наведення повертає плитці колір
genre-grid-dim-while-playing = Тьмяніти під час відтворення
    .description = Пригасити кожну плитку, крім жанру, що грає; наведення повертає плитці світло
genre-grid-follow-description = Прокручувати до жанру, що грає, щоразу коли змінюється трек
genre-grid-merge-many = { $count ->
    [one] Злити { $count } жанр у «{ $target }»
    [few] Злити { $count } жанри у «{ $target }»
    [many] Злити { $count } жанрів у «{ $target }»
   *[other] Злити { $count } жанру у «{ $target }»
}
genre-grid-merge-one = Злити «{ $source }» у «{ $target }»
genre-grid-pick-filters = Вибір фільтрує медіатеку
    .description = Клік по жанру звужує до нього кожну панель, що йде за спільним пошуком; вимкнено лишає клік звичайним вибором
genre-grid-play-genres = Відтворити жанри: { $count }
genre-grid-resume-description = Ковзати назад до жанру, що грає, коли ви перестали гортати
genre-grid-show-names = Показувати назви жанрів
    .description = Друкувати жанр під кожною плиткою, а не лише при наведенні
genre-grid-smooth-description = Плавно ковзати до жанру замість стрибка
genre-grid-tally = { $albums ->
    [one] { $albums } альбом, треків: { $tracks }
    [few] { $albums } альбоми, треків: { $tracks }
    [many] { $albums } альбомів, треків: { $tracks }
   *[other] { $albums } альбому, треків: { $tracks }
}
genre-grid-tile-face = Обличчя плитки
    .description = Що показує плитка: обкладинки альбомів жанру, обкладинки, залиті власним кольором жанру, або рівну кольорову картку з назвою на ній
genre-grid-unmerge = { $count ->
    [one] Роз'єднати { $count } значення
    [few] Роз'єднати { $count } значення
    [many] Роз'єднати { $count } значень
   *[other] Роз'єднати { $count } значення
}
genre-grid-preset-spotlight = Прожектор
genre-grid-preset-compact = Компактно
genre-grid-preset-browse = Огляд
genre-grid-preset-shelf = Полиця
genre-grid-preset-cards = Картки

## Artist grid panel
artist-grid-clear-picked = Очистити вибраних виконавців
artist-grid-desaturate = Знебарвлювати під час відтворення
    .description = Злити колір з кожної плитки, крім виконавця, що грає; наведення повертає плитці колір
artist-grid-dim-while-playing = Тьмяніти під час відтворення
    .description = Пригасити кожну плитку, крім виконавця, що грає; наведення повертає плитці світло
artist-grid-follow-description = Прокручувати до виконавця, що грає, щоразу коли змінюється трек
artist-grid-select-description = Виділяти виконавця, що грає, і прокручувати до нього щоразу коли змінюється трек, щоб список, який стежить за виділенням, показував його. Одразу після того як ви прокрутили сітку, лише виділяти
artist-grid-group-mode = Одна плитка на
    .description = Зазначений виконавець альбому тримає гостей запису на тому, хто його випустив; виконавець треку розводить кожну участь на окрему плитку
artist-grid-pick-filters = Вибір фільтрує медіатеку
    .description = Клік по виконавцю звужує до нього кожну панель, що йде за спільним пошуком; вимкнено лишає клік звичайним вибором
artist-grid-play-artists = Відтворити виконавців: { $count }
artist-grid-portraits = Портрети виконавців
    .description = Показувати власне фото кожного виконавця, знайдене один раз на ім'я й збережене на диску; вимкнено показує обкладинку першого альбому
artist-grid-resume-description = Ковзати назад до виконавця, що грає, коли ви перестали гортати
artist-grid-section-grouping = Групування
artist-grid-show-names = Показувати імена
    .description = Друкувати виконавця під кожною плиткою, а не лише при наведенні
artist-grid-smooth-description = Плавно ковзати до виконавця замість стрибка
artist-grid-tally = { $albums ->
    [one] { $albums } альбом, треків: { $tracks }
    [few] { $albums } альбоми, треків: { $tracks }
    [many] { $albums } альбомів, треків: { $tracks }
   *[other] { $albums } альбому, треків: { $tracks }
}
artist-grid-track-artist = Виконавець треку
artist-grid-preset-spotlight = Прожектор
artist-grid-preset-compact = Компактно
artist-grid-preset-browse = Огляд
artist-grid-preset-shelf = Полиця
artist-grid-preset-portraits = Портрети

## Wall panels
wall-dim-always = Завжди
    .description = Тримати плитки притлумленими, навіть коли нічого не грає; на повну показується лише плитка під курсором
wall-dim-amount = Сила притлумлення
    .description = Наскільки гаснуть інші плитки; 100% ховає їх
wall-gap = Проміжок
    .description = Місце між плитками
wall-name-alignment = Вирівнювання імен
    .description = Вирівняти підписи під їхніми плитками
wall-rounding = Заокруглення
    .description = Заокруглити кути кожної плитки; 100% - це коло
wall-section-picking = Вибір
wall-show-counts = Показувати кількість
    .description = Підсумок альбомів і треків під кожним іменем
wall-tile-size = Розмір плитки
    .description = Найдовший бік плиток; стовпці ділять ширину панелі порівну

## Metadata panel
metadata-always-edit = Завжди редагувати
    .description = Показує поля тегів як поля введення і зберігає введене, коли поле втрачає фокус
metadata-copy-field = Копіювати { $field }
metadata-cover-background = Обкладинка на тлі
    .description = Обкладинка треку за полями
metadata-cover-opacity = Непрозорість обкладинки
    .description = Наскільки сильно обкладинка проступає за полями
metadata-display = Показ
    .description = Аркуш, який починається з назви, або рівна таблиця підписів і значень від самого верху
metadata-display-sheet = Аркуш
metadata-display-table = Таблиця
metadata-custom-add = Додайте тег за назвою, наприклад MOOD
metadata-custom-owned = Поле { $name } уже є в панелі. Позначте його у списку.
metadata-custom-shown = { $name } уже є у списку.
metadata-edit-save = Зберегти
metadata-edit-too-many = Вибрано забагато треків, щоб редагувати їх тут ({ $count }). Скористайтеся редактором тегів.
metadata-edit-tracks = Редагується треків: { $count }
metadata-several-tracks = Вибрано треків: { $count }
metadata-field-album-artist-sort = Сортування виконавця альбому
metadata-field-album-sort = Сортування альбому
metadata-field-artist-sort = Сортування виконавця
metadata-field-bit-depth = Глибина біт
metadata-field-bitrate = Бітрейт
metadata-field-bookmarks = Закладки
metadata-field-bpm-measured = { $bpm } (виміряно rox)
metadata-field-codec = Кодек
metadata-field-comment = Коментар
metadata-field-copies = Копії
metadata-field-cover = Обкладинка
metadata-field-source = Джерело
metadata-source-local = Локально
metadata-source-radio = Радіо
metadata-source-subsonic = Subsonic
metadata-source-unknown = Невідомо
metadata-field-station = Радіостанція
metadata-field-homepage = Сайт
metadata-field-disc = Диск
metadata-field-file = Файл
metadata-field-first-played = Перше прослуховування
metadata-field-folder = Тека
metadata-field-gain-album = Підсилення альбому
metadata-field-gain-track = Підсилення треку
metadata-field-last-played = Останнє прослуховування
metadata-field-lastfm-listeners = Слухачів у світі
metadata-field-lastfm-loved = Улюблений на Last.fm
metadata-field-lastfm-plays = Прослуховувань у світі
metadata-field-lastfm-tags = Теги Last.fm
metadata-field-lastfm-user-plays = Ваші скробли
metadata-field-lyrics = Текст
metadata-field-mb-country = Країна випуску
metadata-field-mb-date = Випущено
metadata-field-mb-first-release = Перший випуск
metadata-field-mb-isrc = ISRC
metadata-field-mb-label = Лейбл
metadata-field-missing = Бракує
metadata-field-rank = Місце в бібліотеці
metadata-field-recent-plays = Прослуховувань (30 днів)
metadata-field-sample-rate = Частота дискретизації
metadata-field-similar = Схожі треки
metadata-field-size = Розмір
metadata-field-title-sort = Сортування назви
metadata-field-track = Трек
metadata-fields = Поля
    .description = Які поля показує аркуш; поле без значення показує н/д, а імʼя для сортування зʼявляється лише там, де відрізняється
metadata-find-online = Знайти метадані онлайн...
metadata-no-library = Немає медіатеки
metadata-romanize = Романізувати
metadata-romanize-needs-dictionary = Для назви з кандзі потрібен японський словник. Візьміть його в Налаштування > Медіатека.
metadata-romanize-sort-names = Романізувати імена для сортування
metadata-row-borders-description = Волосяна лінія під кожним рядком таблиці
metadata-cover-embedded = Вбудована, { $px }
metadata-cover-folder = { $file }, { $px }
metadata-hide-empty = Ховати порожні поля
    .description = Не показувати ввімкнене поле без значення замість рядка н/д
metadata-loved-no = Ні
metadata-loved-yes = Так
metadata-lyrics-plain = Лише текст
metadata-lyrics-synced = З таймінгом
metadata-missing-none = Нічого
metadata-rank-value = № { $rank }
metadata-tags-scope-album = (теги альбому)
metadata-tags-scope-artist = (теги виконавця)
metadata-track-of = { $track } з { $total }
metadata-value-none = н/д
metadata-details = Подробиці
metadata-details-none = Збережених тегів немає
metadata-details-yes = Так
metadata-details-no = Ні
metadata-source = Джерело
    .description = Стежити за тим, що грає чи вибрано, або читати медіатеку загалом
metadata-stripes-description = Тонувати кожен другий рядок таблиці
metadata-preset-tagging = Теги
metadata-preset-technical = Технічні
metadata-preset-listening = Прослуховування
metadata-preset-minimal = Мінімум
metadata-preset-overview = Зведення

## History panel
history-column-last-played = Востаннє грав
history-live-plays-file = Відтворить вашу копію цієї пісні
history-live-plays-station = Відтворить радіостанцію: цієї пісні немає в медіатеці
history-empty-never = Кожен трек уже грав
history-empty-recent = Ще немає прослуховувань
history-headings = Ламати недавній список на ряди альбомів; Розгорнуті додають обкладинку й статистику
history-title = Історія
history-view-most = Найчастіше грали
history-view-never = Жодного разу не грали
history-view-recent = Недавно грали
history-view-recent-short = Недавнє
history-play-from = Відтворити з
history-unknown-row = Немає в медіатеці: подвійний клік відтворить через плагін
history-finding = Пошук { $title } у { $source }
history-not-found = У { $source } немає збігів для { $title }
history-find-failed = Не вдалося виконати пошук у { $source }: { $reason }
history-no-plugins = Жоден запущений плагін не може знайти цю пісню
history-pick-plugin = Виберіть плагін у пункті Відтворити з у меню цього рядка
history-view-row = Вигляд
    .description = Який зріз запису прослуханого показує панель
history-preset-timeline = Хроніка
history-preset-charts = Чарти
history-preset-discover = Відкриття

## Folder tree panel
folder-tree-clear-scope = Очистити обсяг теки
folder-tree-collapse-all = Згорнути все
folder-tree-collapse-branch = Згорнути гілку
folder-tree-cover-art = Обкладинка
    .description = Показувати обкладинку альбому замість значка рядка, на теках або на піснях
folder-tree-cover-folders = Теки
folder-tree-cover-songs = Пісні
folder-tree-empty = У медіатеці ще немає тек
folder-tree-expand-branch = Розгорнути гілку
folder-tree-follow-description = Розкривати й прокручувати до треку, що грає, щоразу коли він змінюється
folder-tree-nonmatch-folders = Теки без збігу
    .description = Ховати теки без збігу або тримати їх тьмяними
folder-tree-nonmatch-songs = Пісні без збігу
    .description = Усередині теки, яка збіглася, тьмянити чужі пісні або ховати їх
folder-tree-play-folder = Відтворити теку
folder-tree-play-songs = { $count ->
    [one] Відтворити { $count } пісню
    [few] Відтворити { $count } пісні
    [many] Відтворити { $count } пісень
   *[other] Відтворити { $count } пісні
}
folder-tree-resume-description = Прокручувати назад до треку, що грає, коли ви перестали гортати
folder-tree-scope-to-folder = Звузити фільтр до теки
folder-tree-smooth-description = Плавно ковзати до треку замість стрибка
folder-tree-stripes-description = Тонувати кожен другий рядок, щоб глибоке дерево читалося
folder-tree-title = Дерево
folder-tree-preset-covers = Обкладинки
folder-tree-preset-search = Пошук
folder-tree-preset-now-playing = Зараз грає

## Art panel
art-animated = Відтворює анімовану обкладинку з папки альбому, наприклад cover.gif, cover.webp або cover.mp4. «При наведенні» відтворює обкладинку під вказівником, «Завжди» також обкладинку на передньому плані
art-animated-off = Вимк.
art-animated-hover = При наведенні
art-animated-always = Завжди
art-always = Тримати обкладинки притлумленими, навіть коли нічого не грає; на повну показується лише обкладинка під курсором
art-covers-section = Обкладинки
art-desaturate = Злити колір з кожної обкладинки, крім альбому, що грає; наведення повертає обкладинці колір
art-dim-while-playing = Пригасити кожну обкладинку, крім альбому, що грає; наведення повертає обкладинці світло
art-disc-style = Стиль диска
    .description = Оформити кожну обкладинку як CD або як етикетку вінілової платівки
art-fill-panel = Заповнити панель
    .description = Рахувати розмір центральної обкладинки лише з висоти панелі (з ширини, коли вона вертикальна); бічні обкладинки тоді йдуть за край, а не стискають її
art-follow-description = Ставити альбом, що грає, у центр щоразу коли змінюється трек
art-glow = Сяйво
    .description = Розлити акцентний колір за центральною обкладинкою; при тонуванні обкладинкою бере колір альбому, що грає
art-label-position = Розташування підпису
    .description = Де стоїть підпис альбому: зверху, під обкладинкою, біля нижнього краю або прихований
art-letter-rail = Смуга переходу
    .description = Ініціали, роки або зірки вздовж краю полиці, залежно від сортування; клік переходить до початку позначки
art-layout-section = Розкладка
art-perspective = Перспектива
    .description = Повертати бічні обкладинки на кут нижче; вимкнено вони лишаються плоскими та квадратними, єдиний режим, де працює заокруглення обкладинок
art-recede = Яскравість у глибині
    .description = Наскільки освітлена найдальша обкладинка стосу; обкладинки між нею та центром ділять відстань порівну
art-spacing = Відстань між обкладинками
    .description = Наскільки далеко від центральної обкладинки стоїть перша з кожного боку; після половини вона відходить від центральної та лишає їй місце
art-stride = Крок стосу
    .description = Наскільки далеко одна від одної стоять обкладинки за першою; це ж задає, скільки проходить перетягування на одну обкладинку
art-visible = Показувати обкладинок
    .description = Скільки обкладинок стоїть з кожного боку від центральної; остання згасає на виході
art-tilt = Кут повороту
    .description = Наскільки бічні обкладинки відвертаються від вас
art-reflections = Відбиття
    .description = Віддзеркалювати кожну обкладинку в підлогу під полицею
art-resume-description = Знову ставити альбом, що грає, у центр, коли ви перестали гортати
art-shadows = Тіні
    .description = М'яка тінь під кожною обкладинкою
art-smooth-description = Плавно ковзати до альбому замість стрибка
art-title = Карусель альбомів
art-vertical-layout = Вертикальна розкладка
    .description = Скласти полицю стовпцем, що гортається вгору й вниз, замість ряду
art-preset-gallery = Галерея
art-preset-spotlight = Прожектор
art-preset-browse = Огляд
art-preset-jukebox = Музичний автомат

## Playlists panel
playlists-art-description = Плитка обкладинки в розгорнутих заголовках
playlists-line-height-description = Один рядок заголовка; він малюється в рядках, які блок уже має, тож зменшення рядка звільняє місце, а не збільшує блок
playlists-meta-line = Рядок відомостей
playlists-meta-line-description = Що показує другий рядок під ним, у той самий спосіб
playlists-name-line = Рядок назви
playlists-name-line-description = Що показує перший рядок заголовка, зліва направо; проміжок або роздільник розводить сторони
playlists-columns = Які стовпці треку показані поруч із назвою
playlists-delete = Видалити список
playlists-delete-body = Список зникає, а його треки лишаються в медіатеці.
playlists-delete-body-service = Список відтворення видаляється і в { $service }.
playlists-folder-delete = Видалити папку
playlists-folder-delete-body = Її списки й папки перемістяться до «{ $folder }». Жоден список не видаляється.
playlists-folder-delete-body-top = Її списки й папки перемістяться на верхній рівень. Жоден список не видаляється.
playlists-folder-delete-body-empty = Папка порожня.
playlists-refuse-foreign = У «{ $name }» можуть бути лише треки з { $source }
playlists-refuse-long = У «{ $name }» понад { $count } треків, більше, ніж rox надсилає його сервісу
playlists-refuse-not-offered = «{ $name }» не можна так змінити з rox
playlists-refuse-unread = «{ $name }» ще не прочитано з його сервісу повністю, тому його треки не можна змінити
playlists-refuse-failed = Правка «{ $name }» не дійшла до сервісу, тому його треки не можна змінити, доки rox не перечитає його
playlists-refuse-stale = Плейлист змінився, поки вносилася правка, тому нічого не змінено. Спробуйте ще раз.
playlists-refused-service = Не вдалося змінити «{ $name }» у його сервісі: { $reason }
playlists-refused-offline = Не вдалося зв'язатися з плагіном, щоб змінити «{ $name }». rox перечитає його із сервісу, коли плагін запуститься.
playlists-refused-moved = «{ $name }» більше не збігався зі своїм сервісом, тому rox перечитав його й не надіслав правку. Внесіть її знову, якщо вона ще потрібна.
playlists-edit-query = Редагувати запит...
playlists-empty = Ще немає списків, додайте треки або скористайтеся Новим списком
playlists-export-tooltip = Експортувати список
playlists-headings = Ламати треки кожного списку на ряди альбомів; Розгорнуті додають обкладинку й статистику
playlists-import-tooltip = Імпортувати список
playlists-import = Імпортувати список...
playlists-imported-fallback = Імпортовано
playlists-new = Новий список...
playlists-new-smart = Новий розумний список...
playlists-new-folder = Нова папка...
playlists-move-to-folder = Перемістити до папки
playlists-cut = Вирізати
playlists-paste = Вставити
playlists-top-level = Верхній рівень
playlists-refuse-drag-out = Треки в розумному списку не витягнути перетягуванням
playlists-refuse-edit-query = Щоб змінити вміст розумного списку, відредагуйте запит
playlists-refuse-smart-source = Розумний список бере свої треки зі свого запиту
playlists-remove = { $count ->
    [one] Прибрати { $count } трек зі списку
    [few] Прибрати { $count } треки зі списку
    [many] Прибрати { $count } треків зі списку
   *[other] Прибрати { $count } трека зі списку
}
playlists-rename = Перейменувати...
playlists-reverse-tooltip = Обернути порядок
playlists-title = Списки відтворення
playlists-preset-albums = Альбоми
playlists-preset-classic = Класика
playlists-preset-covers = Обкладинки
playlists-preset-minimal = Мінімум

## Queue panel
queue-clear = Очистити чергу
queue-empty = Черга порожня
queue-end-stops = Тут відтворення зупиниться: «Далі грати» вимкнено.
queue-end-repeats = Черга почнеться спочатку: увімкнено повтор.
queue-end-repeats-track = Поточний трек повторюється, доки ви не вимкнете повтор.
queue-end-drawing = «Далі грати» шукає ще треки...
queue-end-list = Ближче до кінця «Далі грати» додасть наступні треки зі списку.
queue-end-random = Ближче до кінця «Далі грати» додасть випадкові треки.
queue-end-albums = Ближче до кінця «Далі грати» додасть ще альбоми.
queue-end-similar = Ближче до кінця «Далі грати» додасть треки, схожі на той, з якого ви почали.
queue-end-unplayed = Ближче до кінця «Далі грати» додасть ще треки, спершу ті, що ще не грали.
queue-end-source = Ближче до кінця «Далі грати» додасть треки з того самого джерела.
queue-headings = Ламати чергу на ряди альбомів; Розгорнуті додають обкладинку й статистику
queue-next = Далі
queue-next-from = Далі з «{ $name }»
queue-next-about = Ці треки зіграють після тих, що ви поставили в чергу. Якщо ввімкнути щось інше, вони заміняться.
queue-next-refill = Далі з «Далі грати»
queue-next-refill-about = Їх додало налаштування «Далі грати». Якщо ввімкнути щось інше, вони заміняться.
queue-playing-row = Поточний трек угорі
    .description = Трек, що грає, стоїть над чергою й позначений значком відтворення
queue-play-now = Відтворити зараз
queue-remove = { $count ->
    [one] Прибрати { $count } трек із черги
    [few] Прибрати { $count } треки з черги
    [many] Прибрати { $count } треків із черги
   *[other] Прибрати { $count } трека з черги
}
queue-upcoming-rows = Наступні треки знизу
    .description = Те, що зіграє після черги, стоїть під нею приглушеним кольором
queue-title = Черга
queue-preset-albums = Альбоми
queue-preset-detailed = Докладно
queue-widget-always-modal = Завжди відкривати модально
    .description = Відкривати чергу в модальному вікні щоразу, замість переходу до вже відкритої панелі черги
queue-widget-clear-queue = Очистити чергу
queue-widget-more = +{ $count } ще
queue-widget-open-on-click = Відкривати чергу кліком
    .description = Клікніть віджет, щоб перейти до відкритої панелі черги, або відкрити чергу у вікні, коли жодної немає
queue-widget-section-click = Клік
queue-widget-title = Віджет черги
queue-widget-up-next = Далі в черзі

## Biography panel
biography-active-between = Роки активності: з { $from } по { $to }
biography-active-since = Роки активності: з { $from }
biography-background = Тло
    .description = Фанарт виконавця за текстом, притлумлений і згасає донизу
biography-background-opacity = Непрозорість тла
    .description = Наскільки сильно фанарт проступає за текстом
biography-bio-fill = Опис заповнює вільне місце
    .description = Розтягувати текст біографії на доступне місце
biography-cycle = Змінювати зображення шапки
    .description = Перебирати банер і фанарт виконавця в шапці з плавним переходом, а стрілками, що зʼявляються при наведенні, гортати вручну
biography-cycle-interval = Інтервал зміни
    .description = Скільки тримається кожне зображення шапки, перш ніж проявиться наступне
biography-fill-width = На всю ширину
    .description = Дати високій шапці зайняти всю ширину замість того, щоб стояти обмеженою й по центру
biography-flag = Прапор країни
    .description = Показувати країну прапором, а не дволітерним кодом
biography-from-lastfm = З Last.fm
biography-from-plugin = З { $plugin }
biography-header-banner = Банер
    .description = Широка смуга з логотипом, яку TheAudioDB зберігає для виконавця, у шапці
biography-header-blur = Вписати на розмитому тлі
    .description = З вимкненими пропорціями вписувати зображення цілком у смугу поверх розмитої копії замість обрізання
biography-header-fanart = Фанарт
    .description = Фанарти 16:9 виконавця з TheAudioDB, у шапці
biography-header-height = Висота шапки
    .description = Висота смуги шапки в px, а зі збереженими пропорціями її стеля
biography-header-image = Зображення шапки
    .description = Широкий банер виконавця вгорі або портрет, коли банера немає
biography-header-overlay = Заголовок на шапці
    .description = Покласти ім'я, країну й роки поверх нижньої частини зображення шапки, а не під ним
biography-hide-empty = Згортати без біографії
    .description = Без треку, без тегу виконавця або якщо нічого не знайдено, панель не займає місця, і сусідні панелі змикаються
biography-keep-aspect = Тримати співвідношення сторін
    .description = Показувати шапку в її власних пропорціях замість того, щоб обрізати її під смугу
biography-limit-bio = Обмежити висоту опису
biography-listeners-count = { $count ->
    [one] { $count } слухач
    [few] { $count } слухачі
    [many] { $count } слухачів
   *[other] { $count } слухача
}
biography-looking-up = Шукаємо { $name }
biography-min-height = Мінімальна висота опису
biography-name-source = Імʼя з
    .description = Який тег називає виконавця: виконавець треку або виконавець альбому для збірки чи запису з багатьма гостями
biography-no-artist-tag = Немає тегу виконавця
biography-no-text = Біографії немає
biography-not-found = Нічого не знайдено для { $name }
biography-plays-count = { $count ->
    [one] { $count } прослуховування
    [few] { $count } прослуховування
    [many] { $count } прослуховувань
   *[other] { $count } прослуховування
}
biography-profile = Країна й роки
    .description = Код країни та роки активності, з TheAudioDB
biography-refresh = Оновити
biography-seconds = { $count } с
biography-show-less = Згорнути
biography-show-more = Показати більше
biography-similar-artists = Схожі виконавці
    .description = Споріднені виконавці за даними прослуховувань, у вигляді чипів: клік відкриває їхню сторінку, а значок пошуку в тих, що є в бібліотеці, обирає їх у пошуку
biography-similar-heading = Схожі виконавці
biography-stats = Статистика
    .description = Слухачі й прослуховування на Last.fm, під іменем
biography-tags = Теги
    .description = Жанрові теги як ряд позначок
biography-title = Біографія
biography-top-tracks = Популярні треки
    .description = Найбільш прослуховувані треки на Last.fm, клік запускає ті, що є в бібліотеці, а плюс ставить їх у чергу
biography-top-tracks-count = Кількість треків
    .description = Скільки популярних треків показувати
biography-top-tracks-heading = Популярні треки
biography-preset-reader = Читання
biography-preset-poster = Постер
biography-preset-discover = Відкриття
biography-preset-compact = Компактно

## Status panel
status-count-albums = { $count ->
    [one] { $count } альбом
    [few] { $count } альбоми
    [many] { $count } альбомів
   *[other] { $count } альбому
}
status-count-artists = { $count ->
    [one] { $count } виконавець
    [few] { $count } виконавці
    [many] { $count } виконавців
   *[other] { $count } виконавця
}
status-count-genres = { $count ->
    [one] { $count } жанр
    [few] { $count } жанри
    [many] { $count } жанрів
   *[other] { $count } жанру
}
status-count-plays = { $count ->
    [one] { $count } прослуховування
    [few] { $count } прослуховування
    [many] { $count } прослуховувань
   *[other] { $count } прослуховування
}
status-count-selected = вибрано: { $count }
status-count-tracks = { $count ->
    [one] { $count } трек
    [few] { $count } треки
    [many] { $count } треків
   *[other] { $count } трека
}
status-readouts = Показники
    .description = Тягніть уздовж смуги, щоб змінити порядок; тягніть між рядками або беріть x і плюс на позначці, щоб ховати й показувати
status-scope-selection = Вибір
status-title = Статус

## Output panel
output-detail-badge = Позначка
output-detail-compact = Компактно
output-detail-expanded = Розгорнуто
output-detail-label = Подробиці
    .description = Позначка тримає все в одній мітці, а решту показує при наведенні; компактно дає заголовку власний рядок, для смуги вздовж краю; розгорнуто додає причини поруч, або під ним, коли панель завузька
output-device-name = Назва пристрою
    .description = Називати робочий пристрій у заголовку; вимкнено лишає в рядку режим, частоту й формат
output-file-rate = Частота файлу
    .description = Підтверджувати власну частоту файлу, що грає, коли ніщо її не перетворює. Про перетворення сказано в будь-якому разі, бо саме про це попередження
output-mode-exclusive = Ексклюзивний
output-mode-shared = Спільний
output-no-output = Немає виходу
output-nothing-playing = Нічого не грає
output-pick-another-device = Виберіть інший пристрій або вимкніть ексклюзивний режим
output-headline-numbers = { $rate } Гц, { $channels } кан., { $format }
output-headline = { $mode }, { output-headline-numbers }
output-headline-device = { $mode } на { $device }, { output-headline-numbers }
output-fell-back-to-shared = Ексклюзивний відкотився до спільного: { $why }
output-replaygain-levelling = ReplayGain вирівнює цей файл на { $db } дБ
output-replaygain-short = ReplayGain { $db } дБ
output-rate-resampled = Файл, що грає, має { $rate } Гц, передискретизовано, щоб дійти до пристрою
output-rate-resampled-short = файл { $rate } Гц передискретизовано
output-rate-native = Файл, що грає, має { $rate } Гц, тож ніщо його не передискретизує
output-rate-native-short = файл { $rate } Гц, без передискретизації
output-start-track-hint = Запустіть трек, щоб побачити формат, який прийняв пристрій
output-title = Вихід

## Track columns
columns-album-artist-sort = Сортування виконавця альбому
columns-album-sort = Сортування альбому
columns-artist-sort = Сортування виконавця
columns-bits = Біти
columns-bpm = BPM
columns-codec = Кодек
columns-cover = Обкладинка
columns-date = Дата
columns-fav = Улюб.
columns-gain = Підсил.
columns-kbps = Кбіт/с
columns-khz = кГц
columns-name = Назва
columns-number = Номер
columns-scanned = Скановано
columns-similar = Схожість
columns-source = Джерело
columns-title-sort = Сортування назви

## Filter panel
filter-add-column = Додати стовпець
filter-add-column-tooltip = Додати стовпець
filter-add-button = Кнопка додавання стовпця
    .description = Показувати кнопку додавання праворуч від стовпців; стовпці можна додати й через меню панелі
filter-all = Усі
filter-clear-filters = Очистити фільтри
filter-clear-selection = Зняти вибір
filter-empty = Виберіть поле, щоб почати фільтрувати
filter-over-cap = Ще { $count }, уточніть пошуком
filter-remove-column = Прибрати стовпець

## Query panel
search-chips-below = Знизу
search-chips-inline = У рядку
search-filter-chips = Позначки фільтрів
    .description = Де поле показує активні фільтри
search-placeholder = Запит до медіатеки
search-placeholder-opens = Натисніть для пошуку

## Playback panel
playback-buttons = Кнопки
    .description = Тягніть уздовж смуги, щоб змінити порядок; тягніть між рядками або беріть x і плюс на позначці, щоб ховати й показувати
playback-continue-down-list = Грати далі, вниз по списку
playback-continue-off = Грати далі вимкнено
playback-continue-weighted = Грати далі, спершу те, що не грало
playback-crossfade-inside-albums = Усередині альбомів
playback-crossfade-off = Кросфейд вимкнено
playback-crossfade-tip = Кросфейд { $length }
playback-speed-normal = Звичайна швидкість
playback-speed-tip = Швидкість { $speed }
playback-speed-value = { $speed }x
playback-speed-keep-pitch = Зберігати висоту тону
playback-pitch = Висота тону { $pitch }
playback-speed-pitch-tip = Швидкість { $speed }, висота тону { $pitch }
playback-highlight-circle = Коло
playback-highlight-square = Квадрат
playback-hold-draw = { $tip }. Затисніть, щоб вибрати вигляд
playback-hold-length = { $tip }. Затисніть, щоб вибрати довжину
playback-hold-speed = { $tip }. Затисніть, щоб вибрати швидкість
playback-ab-clear = Скинути A-B
playback-ab-set-a = Позначити A
playback-ab-set-b = Позначити B
playback-ab-tip-a = A на { $a }. Натисніть ще раз, щоб позначити B
playback-ab-tip-looping = Повтор з { $a } до { $b }
playback-ab-tip-off = Позначте початок відрізка для повтору
playback-hold-order = { $tip }. Затисніть, щоб вибрати порядок
playback-loop-off = Повтор вимкнено
playback-loop-queue = Повторювати чергу
playback-loop-track = Повторювати цей трек
playback-pause = Пауза
playback-play-highlight = Підсвітка відтворення
    .description = Акцентна заливка кнопки відтворення: коло, м'який квадрат або нічого
playback-random-draws = Кнопка випадкового треку
    .description = Що вмикає кнопка
playback-random-tip-random = Відтворити випадковий трек
playback-random-tip-similar = Відтворити трек, схожий на цей
playback-seek-back-tip = Назад на 10 секунд
playback-seek-forward-tip = Вперед на 10 секунд
playback-shuffle-off = Перемішування вимкнено
playback-shuffle-random = Перемішування ввімкнено, порядок випадковий
playback-shuffle-similar = Перемішування ввімкнено, порядок за схожістю
playback-shuffle-albums = Перемішування ввімкнено, порядок за альбомами
playback-stop-after-armed = Зупинитися після цього треку, зведено
playback-stop-after-tip = Зупинитися після цього треку
playback-stop-tip = Зупинити й вивантажити трек
playback-volume-tip-muted = Увімкнути звук, { $percent }%. Права кнопка дає повзунок
playback-volume-tip-unmuted = Вимкнути звук, { $percent }%. Права кнопка дає повзунок
playback-preset-minimal = Мінімум
playback-preset-practice = Практика
playback-preset-discovery = Відкриття

## Track info panel
track-info-color-output-chip = Кольорова позначка виходу
    .description = Дати позначці набирати попереджувальних кольорів, коли вихід відкочується чи передискретизує. Вимкнено лишає її в тому самому приглушеному тоні завжди, а підказка при наведенні все одно пояснює стан
track-info-cycle-every = Міняти кожні
    .description = Скільки часу тримається кожен рядок перед згасанням
track-info-cycle-rows = Міняти рядки
    .description = Показувати рядки розстановки по одному в одному рядку, згасаючи між ними; один рядок сам по собі читається як він є
track-info-delay = Затримка
    .description = Скільки рядок стоїть на кожному краю, перш ніж рушити знову
track-info-marquee = Біжучий рядок
    .description = Що робить рядок, задовгий для панелі: повзе й вертається або крутиться без кінця
track-info-next = Далі: { $line }
track-info-opening = Відкриваємо { $title }
track-info-open-source = Відкрити { $source }
track-info-open-library-settings = Відкрити налаштування бібліотеки
track-info-output-fallback = Пристрій відмовив ексклюзивному виходу, тож відтворення йде через спільний мікшер. Пристрій повідомив: { $reason }
track-info-output-exclusive = Ексклюзивний { $rate } кГц { $format }
track-info-queue-finished = (черга скінчилася)
expr-problem-stray = неочікуваний символ
expr-problem-unknown = невідоме ім'я
expr-problem-arity = хибна кількість аргументів
expr-problem-unclosed = незакрита дужка
expr-problem-ended = вираз обривається
expr-problem-trailing = зайвий текст
expr-problem-too-deep = надто глибока вкладеність
expr-problem-too-long = задовго
track-info-output-resample-exclusive = Цей файл має { $source } кГц, а карта взяла { $device } кГц, тож кожен семпл перетворюється на виході. Пристрій не погодився працювати на власній частоті файлу.
track-info-output-resample-mixer = Цей файл має { $source } кГц, а мікшер працює на { $device } кГц, тож кожен семпл перетворюється на виході. Ексклюзивний режим віддав би карті власну частоту файлу.
track-info-output-resample-exclusive-stream = Цей потік має { $source } кГц, а карта взяла { $device } кГц, тож кожен семпл перетворюється на виході. Пристрій не погодився працювати на власній частоті потоку.
track-info-output-resample-mixer-stream = Цей потік має { $source } кГц, а мікшер працює на { $device } кГц, тож кожен семпл перетворюється на виході. Ексклюзивний режим віддав би карті власну частоту потоку.
track-info-overflow-loop = Кільце
track-info-overflow-scroll = Прокручування
track-info-queued-count = у черзі: { $count }
track-info-artist-scrobbles = Скробли виконавця: { $count }
track-info-track-scrobbles = Скробли треку: { $count }
track-info-scrobble-style-text = Текст
track-info-scrobble-style-badge = Значок
track-info-scrobble-style-labelled = Значок з підписом
track-info-badge-artist = Виконавець
track-info-badge-track = Трек
track-info-row-size = Розмір рядка { $number }
track-info-speed = Швидкість
    .description = Як швидко повзе рядок
track-info-text-size = Розмір тексту
track-info-preset-ticker = Тікер
track-info-preset-stacked = У два ряди
track-info-preset-technical = Технічний
track-info-preset-rotating = Чергування

## Playback failures

player-stream-refused = Трек пропущено: { $reason }
player-stream-refused-by = Трек пропущено ({ $source }): { $reason }
player-refusal-short = { $source }: { $reason }
player-source-off = { $source } не запущено
player-failed-skipped = Пропущено: { $track }
player-failed-run = Не відкрилося треків поспіль: { $count }
player-failed-run-last = Зупинено на { $track }. { $reason }
player-failed-folder = Немає доступу до { $folder }
player-failed-folder-stopped = Зупинено на { $track }, доки тека не повернеться.
player-failed-retry = Повторити
player-why-missing = Файл відсутній.
player-why-unreachable = Його тека недоступна.
player-why-denied = rox не має дозволу читати файл.
player-why-unsupported = rox не вміє читати цей формат.
player-why-damaged = Файл пошкоджено.
player-why-other = { $error }

## Seek panel
seek-ending = Кінець
    .description = Відлічувати час, що лишився, або показувати повну довжину
seek-ending-remaining = Лишилось
seek-ending-total = Усього
seek-playhead = Позиція
    .description = Займати всю висоту смуги, тулитися до лінії або сховати
seek-playhead-full = На всю
seek-playhead-line = Лінія
seek-playhead-max-height = Макс. висота позиції
    .description = Обмежити повну позицію, по центру лінії; 0 заповнює панель
seek-playhead-off = Приховано
seek-playhead-width = Ширина позиції
    .description = Ширина рухомої позначки позиції
seek-precise = Точний час
    .description = Показувати мілісекунди на годинниках, щоб вручну розставляти таймінги тексту
seek-rounding = Заокруглення
    .description = Радіус кутів лінії, аж до пігулки на половині товщини
seek-scrobble-marker = Позначка скроблу
    .description = Тонка лінія там, де трек зараховується у скробл на Last.fm
seek-bookmarks = Закладки
    .description = Закладки поточного треку у вигляді галочок під лінією: клік переходить до них, правий клік відкриває редагування
seek-dash-length = Довжина штриха
    .description = Довжина одного штриха на початку буфера, з таким самим проміжком після нього
seek-lead-in = Початок буфера
    .description = Як малюється ще не заповнена частина буфера станції, відрізок ліворуч від плівки
seek-lead-in-dashed = Пунктир
seek-lead-in-faint = Бліда
seek-lead-in-hidden = Схована
seek-lead-in-sweep = Біжучий градієнт
    .description = Градієнт пробігає ще не заповненою частиною, як у смужки завантаження
seek-section-live = Ефір
seek-thickness = Товщина
    .description = Висота лінії треку
seek-preset-hairline = Тонка лінія
seek-preset-stacked = У два ряди
seek-preset-pill = Капсула

## Volume panel
volume-hover-slider = Повзунок при наведенні
    .description = Винести повзунок із рядка й відкривати його вертикально під динаміком, поки вказівник над динаміком або відсотком. Якщо знову показати повзунок у рядку, це вимкнеться
volume-pieces = Частини
    .description = Тягніть уздовж смуги, щоб змінити порядок; тягніть між рядками або беріть x і плюс на позначці, щоб ховати й показувати. Коли відсоток приховано, його показує підказка динаміка або повзунок при наведенні. Показ повзунка вимикає «Повзунок при наведенні»
volume-readout = Показник
    .description = Показувати рівень як відсоток або як підсилення в децибелах, яке він дає
volume-readout-decibels = Децибели
volume-readout-percent = Відсоток
volume-stretch = Розтягнути
    .description = Дати повзунку заповнити панель замість того, щоб обмежувати його ширину
volume-tip-mute = Вимкнути звук
volume-tip-mute-level = Вимкнути звук, { $level }
volume-tip-unmute = Увімкнути звук
volume-tip-unmute-level = Увімкнути звук, { $level }
volume-preset-fader = Фейдер
volume-preset-icon-only = Лише значок
volume-preset-hover = Спливний повзунок

## Shared panel content
content-filter = Фільтр
content-no-track = Немає треку
content-total-genres = Жанри
content-total-time = Загальний час

## Shared panel chrome
panel-columns-description = Які стовпці треку показані
panel-headings = Заголовки
panel-jump-to-playing = Перейти до того, що грає
panel-menu-display = Показ
panel-title-artists = Виконавці
panel-title-genres = Жанри
panel-title-oscilloscope = Осцилограф
panel-title-playback = Відтворення
panel-title-seek = Перемотка
panel-title-shader = Шейдер
panel-title-spectrogram = Спектрограма
panel-title-spectrum = Спектр
panel-title-theme-toggle = Перемикач теми
panel-title-track-info = Про трек
panel-title-volume = Гучність
panel-title-vu = Індикатор VU
panel-title-waveform = Форма хвилі

## Everything else
choice-both = Обидва
choice-dim = Притлумити
choice-hide = Приховати
composite-add-panel = Додати панель
composite-host-settings = Налаштування { $host }
composite-move-left = Пересунути ліворуч
composite-move-right = Пересунути праворуч
composite-remove = Прибрати
composite-replace = Замінити
composite-replace-title = Замінити «{ $panel }»?
composite-replace-body = { $count ->
    [one] { $count } панель всередині буде прибрано разом із нею.
    [few] { $count } панелі всередині буде прибрано разом із нею.
    [many] { $count } панелей всередині буде прибрано разом із нею.
   *[other] { $count } панелі всередині буде прибрано разом із нею.
}
composite-remove-from = Прибрати з «{ $host }»
composite-slot-main = Основна панель: { $panel }
composite-nesting-limit = Розстановки вкладаються не глибше { $limit } рівнів
composite-kept = { $panel } вкладено глибше за { $limit } розстановки, тож її не показано. Вона збережена як була.
group-panel-add-slot = Додати слот
group-panel-move-down = Пересунути вниз
group-panel-move-up = Пересунути вгору
group-panel-remove-slot = Прибрати слот
group-panel-split = Поділ
    .description = Як група ділить місце між своїми панелями
group-panel-side-by-side = Поруч
group-panel-stacked = Одна над одною
group-panel-show-titles = Показувати заголовки
    .description = Показує назву кожної перейменованої панелі заголовком над нею
group-panel-title-action = Що робить клацання на цьому заголовку
group-panel-titles-note = Тут показано лише панелі з власною назвою. Щоб додати панель, відкрийте її налаштування й заповніть поле «Назва» в розділі «Оформлення».
group-panel-split-side-by-side = Поділити поруч
group-panel-split-stacked = Поділити один над одним
group-panel-swap-panels = Поміняти панелі місцями
group-panel-title = Група
navigation-active-mark = Позначка активного
    .description = Як виділяється показаний вигляд: заповнена плашка, смуга біля краю або лише жирний текст
navigation-add = Додати вигляд
navigation-add-command = Додати команду
navigation-add-divider = Додати розділювач
navigation-add-end-slot = Додати кінцевий слот
navigation-add-heading = Додати заголовок
navigation-add-pins = Додати «Закріплене»
navigation-add-playlists = Додати «Плейлисти»
navigation-back = Назад
navigation-block-pins = Закріплене
navigation-block-playlists = Плейлисти
navigation-case = Регістр
    .description = Показувати назви пунктів як написано або великими літерами
navigation-case-as-written = Як написано
navigation-case-upper = Великі літери
navigation-col-icon = Значок
navigation-col-name = Назва
navigation-col-shows = Показ
navigation-col-shows-tip = Число поруч із виглядом або список під заголовком
navigation-col-strip = На смузі
navigation-command = Команда
navigation-count-albums = Альбоми
navigation-count-artists = Виконавці
navigation-count-genres = Жанри
navigation-count-none = Немає
navigation-count-playlists = Плейлисти
navigation-count-tracks = Треки
navigation-counts = Лічильники
    .description = Показувати поруч із кожним виглядом на колонці число, яке він вказує
navigation-divider = Розділювач
navigation-edge = Край смуги
    .description = Край, біля якого стоїть смуга виглядів. Збоку вона малюється колонкою, згори чи знизу рядом вкладок, а Немає лишає перемикання командам
navigation-edge-none = Немає
navigation-end-size = Розмір кінцевого слота
    .description = Скільки місця кінцевий слот займає вздовж смуги; 0 підганяє його під панель
navigation-entry-count = Лічильник
navigation-entry-hide = Сховати зі смуги
navigation-entry-icon = Змінити значок
navigation-entry-move-down = Перемістити вниз
navigation-entry-move-up = Перемістити вгору
navigation-entry-remove = Прибрати
navigation-entry-rename = Перейменувати
navigation-fold = Згорнути до значків
navigation-fold-below = Згортати вужче
    .description = Вужче цієї ширини колонка малюється значками, не змінюючи Згорнуто; 0 ніколи не згортає
navigation-fold-button = Кнопка згортання
    .description = Показувати вгорі колонки кнопку, що згортає її до значків
navigation-folded = Згорнуто
    .description = Малювати колонку лише значками, з назвою в підказці
navigation-forward = Вперед
navigation-heading = Заголовок
navigation-heading-plus = + поруч створює плейлист
navigation-icon-own = Значок { $plugin }
navigation-kind-command = Команда: { $command }
navigation-mark-bar = Смуга
navigation-mark-pill = Плашка
navigation-mark-text = Жирний
navigation-more = Інші вигляди
navigation-pin = Закріпити в навігації
navigation-pin-album = Альбом
navigation-pin-artist = Виконавець
navigation-pin-missing = Немає в бібліотеці
navigation-pin-missing-playlist = Зниклий плейлист
navigation-pin-playlist = Плейлист
navigation-pins-empty = Натисніть правою кнопкою на альбом, виконавця чи плейлист, щоб закріпити.
navigation-rail-width = Ширина колонки
    .description = Ширина колонки, коли вона не згорнута
navigation-section-views = Вигляди
navigation-show-on-strip = Показати на смузі
navigation-show-view = Показати вигляд
navigation-slot-end = Кінцевий слот: { $panel }
navigation-step-buttons = Назад і вперед
    .description = Показувати кнопки, що йдуть назад і вперед показаними виглядами
navigation-title = Навігація
navigation-unfold = Показати назви
navigation-unpin = Відкріпити
navigation-views-intro = Кожен рядок відповідає запису смуги, у її порядку. Натисніть на смугу правою кнопкою, щоб додати, перемістити чи прибрати записи.
overlay-dim = Притлумлення
    .description = Наскільки сильно головна панель тьмяніє під розкритою накладкою
overlay-title = Накладка
overlay-toggle = Перемкнути накладку
overlay-slot-overlay = Панель накладки: { $panel }
shader-confirm-hint-after = перемикає шейдер звідусіль.
shader-confirm-hint-before = Шейдер може зробити вікна незручними. Поверніть як було або закрийте це вікно, щоб повернутися до попереднього стану.
shader-confirm-keep = Лишити
shader-confirm-question = Лишити цей екранний шейдер?
shader-confirm-revert = Повернути як було
shader-confirm-window-title = rox - Шейдер накладки
slide-add = Додати слайд
slide-next = Наступний слайд
slide-previous = Попередній слайд
slide-title = Слайд
theme-toggle-to-dark = Перемкнути на темну тему
theme-toggle-to-light = Перемкнути на світлу тему
transport-favourite-add = Додати в улюблене
transport-favourite-half-here = В улюбленому тут, але не в сервісі плагіна. Натисніть, щоб додати туди
transport-favourite-half-there = В улюбленому в сервісі плагіна, але не тут. Натисніть, щоб додати сюди
transport-favourite-nothing = Немає чого додати в улюблене
transport-favourite-remove = Прибрати з улюбленого
transport-live = ЕФІР
transport-live-opening = Підключення до станції
transport-opening-track = Відкриваємо трек
transport-waiting-disk = Чекаємо на диск
transport-live-reconnecting = Потік обірвався, триває перепідключення
transport-live-dropped = Потік зник
transport-live-jump = Перейти до ефіру
transport-pieces = Частини
    .description = Тягніть уздовж рядка, щоб змінити порядок, і між рядками, щоб пересунути; x і плюс на позначці ховають і показують

## Stragglers picked up in the final sweep
duplicates-scanning = Скануємо
duplicates-section = Дублікати
about-copyright = Copyright © 2026
signal-name-placeholder = Назва сигналу
signal-add = Додати сигнал
panel-approve = Підтвердити
panel-turn-off = Вимкнути
shader-from-file = З файлу...
arrange-add-row = Додати рядок
smart-playlist-name-placeholder = Назва списку
smart-playlist-name-to-save = Назвіть список, щоб його зберегти
panel-new-playlist = Новий список відтворення...
panel-edit-tags = Редагувати теги...
panel-edit-cover = Редагувати обкладинку...
panel-rename-files = Перейменувати файли...
panel-convert = Конвертувати...
panel-catalog-drag-anchor = Якір перетягування
panel-catalog-spacer = Проміжок

## Duration and worker phrasing
pace-under-a-minute = менше за хвилину
pace-minutes = { $count ->
    [one] близько { $count } хвилини
    [few] близько { $count } хвилин
    [many] близько { $count } хвилин
   *[other] близько { $count } хвилини
}
pace-hours = { $count ->
    [one] близько { $count } години
    [few] близько { $count } годин
    [many] близько { $count } годин
   *[other] близько { $count } години
}
pace-half-hours = близько { $value } години
pace-days = { $count ->
    [one] близько { $count } дня
    [few] близько { $count } днів
    [many] близько { $count } днів
   *[other] близько { $count } дня
}
pace-workers = { $count ->
    [one] { $count } потоці
    [few] { $count } потоках
    [many] { $count } потоках
   *[other] { $count } потоках
}
tasks-rest-takes = , решта займе { $estimate }
tasks-measuring-takes = , зміряти їх займе { $estimate }
tasks-working-out-takes = , з'ясувати їх займе { $estimate }
tasks-time-left = , лишилось { $left }
tasks-failed-suffix = (не вдалося { $count })
tasks-file-suffix = - { $file }
tasks-no-beat-suffix = ({ $count } без чіткого біту)
tasks-estimate-at-workers = ({ tasks-estimate-at })

## Panel vanity names
panel-title-art-view = Вигляд обкладинок
panel-title-artist-grid = Сітка виконавців
panel-title-genre-grid = Сітка жанрів
panel-title-biography = Біографія
panel-title-cover-art = Обкладинка
panel-title-drag-anchor = Якір перетягування
panel-title-drawer = Шухляда
panel-title-eq-widget = Віджет еквалайзера
panel-title-filter = Фільтр
panel-title-folder-tree = Дерево тек
panel-title-group = Група
panel-title-history = Історія
panel-title-lyrics = Текст пісні
panel-title-menu = Меню
panel-title-metadata = Метадані
panel-title-output = Вихід
panel-title-overlay = Накладка
panel-title-playlists = Списки відтворення
panel-title-popover = Спливна панель
panel-title-queue = Черга
panel-title-queue-widget = Віджет черги
panel-title-canvas = Полотно
panel-title-search = Запит
panel-title-slide = Слайд
panel-title-spacer = Проміжок
panel-title-stats-widget = Віджет статистики
panel-title-vu-meter = Індикатор VU
panel-title-window-controls = Кнопки вікна

## Relative time and the output headline
ago-just-now = щойно
ago-minutes = { $count } хв тому
ago-hours = { $count } год тому
ago-days = { $count } д тому
ago-weeks = { $count } тиж тому
ago-years = { $count } р тому

## Long spans spelled out, for the library totals. The short clocks stop
## meaning much past a day, so these carry the noun with them.
span-seconds = { $count ->
    [one] { $count } секунда
    [few] { $count } секунди
    [many] { $count } секунд
   *[other] { $count } секунди
}
span-minutes = { $count ->
    [one] { $count } хвилина
    [few] { $count } хвилини
    [many] { $count } хвилин
   *[other] { $count } хвилини
}
span-hours = { $count ->
    [one] { $count } година
    [few] { $count } години
    [many] { $count } годин
   *[other] { $count } години
}
span-days = { $count ->
    [one] { $count } день
    [few] { $count } дні
    [many] { $count } днів
   *[other] { $count } дня
}
span-weeks = { $count ->
    [one] { $count } тиждень
    [few] { $count } тижні
    [many] { $count } тижнів
   *[other] { $count } тижня
}
span-months = { $count ->
    [one] { $count } місяць
    [few] { $count } місяці
    [many] { $count } місяців
   *[other] { $count } місяця
}
span-years = { $count ->
    [one] { $count } рік
    [few] { $count } роки
    [many] { $count } років
   *[other] { $count } року
}

## How a span joins its second unit: "3 weeks, 2 days".
span-pair = { $first }, { $second }

## A percentage. The space before the sign is a locale question, not a
## notation one, so each locale spells the whole thing out.
unit-percent = { $value }%
unit-hz = Гц
unit-khz = кГц

settings-audio-output-headline = { $mode }{ $note } на { $device }, { $rate } Гц, { $channels } кан., { $format }
settings-audio-output-experimental =  (експериментальний)

## ML model catalog
settings-mlmodels-description = { $summary }. { $dim } значень на трек. { $licence }
settings-mlmodels-on-disk = , { $size } на диску
settings-mlmodels-to-download = , { $size } до завантаження
model-summary-dsp-timbre-1 = Вбудована, без завантаження. Зведення енергії по логарифмічних смугах, спектральної форми й частоти атак кожного треку. Грубо порівняно з навченою мережею, але їй нічого не треба і вона працює всюди
model-summary-panns-cnn10 = Згорткова мережа, навчена на AudioSet розпізнавати, що це за звук. Її опис треку з 512 значень набагато багатший за вбудований ескіз, ціною завантаження на 24 МБ і повільнішого проходу аналізу
dictionary-summary-lindera-ipadic = Японський словник, на якому тримаються читання кандзі. Без нього кана й хангиль усе одно романізуються, а китайська усе одно читається піньїнем, але назва в кандзі пропускається

## Shipped workspaces
workspace-shipped-default = (Типовий)
workspace-shipped-default-blurb = Який вигляд має rox із коробки: напівпрозорі поверхні над робочим столом, без рамок вікна, тонування обкладинкою вимкнено. Відправна точка, від якої відходить кожен інший вигляд тут.
workspace-shipped-catrox-blurb = Той самий скін для foobar2000, з якого все почалося, зібраний наново: круглий рендер обкладинки як CD, поля метаданих ліворуч і треки, згруповані за альбомами, з крапками оцінок.
workspace-shipped-critters-blurb = Увесь застосунок як 1-бітний друк: упорядкований дизеринг по кожній поверхні, тони, що стискаються з саббасом, і стіна шуму, яка звивається під пісню. За мотивами Critters for Sale.
workspace-shipped-diffuse-blurb = Лише альбом, що грає: обкладинка й картка відтворення однією групою на все вікно, прозорі поверхні над тлом, без швів. Медіатека, черга й текст пісні чекають у шухляді біля правого краю й висуваються над музикою, коли навести на ручку. Монохром, тож колір дають обкладинки.
workspace-shipped-evergreen-blurb = Ліворуч панель видів, унизу трек, що грає, праворуч колонка для обкладинки, тексту пісні чи черги. Глибокий зелений, і кожна обкладинка тонує поверхні й акцент у свій колір.
workspace-shipped-foobar-blurb = Та розкладка, з якою сперечається весь цей проєкт. Непрозорі панелі, стовпці фільтрів за виконавцем і альбомом, щільна таблиця треків і смуга меню рівно там, де вона завжди була.
workspace-shipped-llama-winamp-blurb = Winamp таким, яким він був: плеєр із фасками, під ним смуга еквалайзера й плейлист, у піксельному скіні, намальованому вручну. PL ховає плейлист, у широкому вікні він стає збоку, а міні-розкладка згорнута в один рядок.
workspace-shipped-metro-blurb = Плоскі панелі й просторі рядки в Segoe UI, з увімкненим тонуванням обкладинкою, тож уся палітра йде за тим, яка обкладинка грає.
workspace-shipped-phosphor-blurb = Усе моноширинним. Consolas, зелене на чорному, без обкладинки у пошуку: термінал, який випадково грає музику.

## Milkdrop panel

panel-title-milkdrop = Milkdrop
milkdrop-presets = Пресети
milkdrop-built-in = rox - вбудовані
milkdrop-tuning = Налаштування
milkdrop-roots = Теки з пресетами
milkdrop-roots-col-folder = Тека
milkdrop-add-root = Додати теку
milkdrop-remove-root-tip = Тека зникне лише з цього списку, а її файли залишаться на диску.
milkdrop-roots-note = Усі панелі Milkdrop і тло читають пресети з цих тек.
milkdrop-root-builtin = Власна тека rox
milkdrop-root-missing = Теку не знайдено
milkdrop-open-root = Відкрити
milkdrop-manage-folders = Керування теками...
milkdrop-filter-presets = Фільтр пресетів
milkdrop-preset-count = { $count } з { $total } пресетів
milkdrop-locked = Закріпити пресет
    .description = Лишитися на цьому: без зміни за часом і без перемикання на біті
milkdrop-duration = Тривалість пресета
    .description = Скільки пресет тримається, поки не прийде наступний
milkdrop-beat-sensitivity = Чутливість до біту
    .description = Наскільки охоче projectM вважає щось бітом. Тихому міксу треба більше, ніж гучному
milkdrop-hard-cuts = Різкі переходи
    .description = Досить гучний біт одразу перемикає на наступний пресет
milkdrop-fps = Гранична частота кадрів
    .description = До чого прагне потік малювання. 30 удвічі зменшує ціну зворотного читання кожного кадру
milkdrop-scale = Масштаб малювання
    .description = Малювати менше за розмір панелі й розтягувати. Коштує різкості й економить ту саму частку зворотного читання
milkdrop-tint = Колір альбому
    .description = Повертає відтінки картинки до обкладинки треку, що звучить. Нуль лишає кольори пресета як є
milkdrop-fade-duration = Тривалість згасання
milkdrop-idle = У простої
    .description = Що робить візуалізація, поки відтворення на паузі або зупинене. Тримати залишає на екрані нерухомий кадр, навіть до першого відтворення. Згасати зводить його до фону панелі й повертає при відтворенні
milkdrop-idle-hold = Тримати
milkdrop-idle-fade = Згасати
milkdrop-run-focused = Продовжувати при фокусі
    .description = Візуалізація продовжує рухатися, поки панель у фокусі, незалежно від відтворення. Вимкнено: утриманий кадр лишається нерухомим, навіть якщо панель у фокусі
milkdrop-show-name = Показувати назву пресета
    .description = Показувати назву пресета в кутку кілька секунд при зміні
milkdrop-next = Наступний пресет
milkdrop-previous = Попередній пресет
milkdrop-random = Випадковий пресет
milkdrop-open-folder = Відкрити теку з пресетами
milkdrop-rescan = Пересканувати
milkdrop-rotation = Ротація
    .description = Які пресети перебирають «Далі», «Назад» і зміна за таймером
milkdrop-rotation-all = Усі пресети
milkdrop-empty = Пресетів не знайдено.
    .description = Поклади пак у теку нижче й натисни «Пересканувати». Ось три, які варто взяти, усі в projectM-visualizer на GitHub.
milkdrop-packs-hint = Складай набори пресетів сюди. Три вартісні: presets-cream-of-the-crop, presets-milkdrop-original і presets-milkdrop-texture-pack, усі на GitHub у projectM-visualizer.
milkdrop-get-more = Більше пресетів
milkdrop-get-more-unpack = Розпакуй набір у теку з пресетами
milkdrop-get-more-where = Набори на GitHub
milkdrop-packs-title = Пресети для власної теки rox
milkdrop-no-gl = Milkdrop не зміг запуститися.
milkdrop-still-starting = Milkdrop ще запускається.
milkdrop-still-starting-detail = Очікування контексту OpenGL від графічного драйвера.
milkdrop-no-frames = Milkdrop працює, але жодного кадру не надійшло.
milkdrop-no-frames-detail = Рендеринг на { $renderer }, { $version }. Подробиці в консолі.
milkdrop-favorite = Пресет в обране
milkdrop-favorite-short = В обране
milkdrop-favorited = В обраному
milkdrop-favorites-only = Лише обране
milkdrop-rotation-favorites = Обране ({ $count })
milkdrop-no-favorites = Поки нічого не позначено, тож перемішується вся бібліотека. Позначте пресет у списку, в меню панелі або в рядку «Зараз показується».
milkdrop-reveal = Показати пресет у теці
milkdrop-reveal-short = Показати
milkdrop-current = Зараз показується
milkdrop-no-preset = Поки нічого не завантажено
milkdrop-color = Кольори
    .description = Пресет лишає кольори файлу. Палітра перефарбовує їх в акцент і підсвітку теми, а з темою за треком ще й у кольори обкладинки. Обкладинка перефарбовує їх у кольори обкладинки, що грає, незалежно від теми за треком. Обидві не чіпають колір альбому
milkdrop-color-preset = Пресет
milkdrop-color-palette = Палітра
milkdrop-color-cover = Обкладинка
milkdrop-ground = Тло
    .description = Тема кладе картинку на тло теми, а на світлій темі друкує, як фарбою. Темне лишає темне тло пресета за будь-якої теми
milkdrop-ground-theme = Тема
milkdrop-ground-dark = Темне
milkdrop-name-always = Тримати назву на екрані
    .description = Тримати назву на екрані весь час, а не кілька секунд
milkdrop-flip-horizontal = Віддзеркалити по горизонталі
    .description = Дзеркалить візуал зліва направо
milkdrop-flip-vertical = Віддзеркалити по вертикалі
    .description = Дзеркалить візуал згори донизу
milkdrop-choose = Вибрати пресет
milkdrop-picker-title = Вибрати пресет
milkdrop-picker-backdrop = Тло
milkdrop-picker-host = Вибір для { $host }
milkdrop-view-tree = Дерево
milkdrop-view-grid = Сітка
milkdrop-nested = За теками
milkdrop-locate-current = До активного
milkdrop-load-preset = Завантажити пресет
milkdrop-unfavorite = Прибрати з обраного
milkdrop-reveal-folder = Показати теку
milkdrop-show-controls = Показувати керування
    .description = Назад, Далі, Випадковий і зірка обраного поверх візуалізації, поки вказівник на панелі
milkdrop-show-frame-rate = Показувати частоту кадрів
    .description = Кадри за секунду в куті панелі, поруч із цільовою частотою і тією, що видає потік малювання
milkdrop-frame-rate-detail = намальовано { $made } з { $target } кадр/с
milkdrop-preset-ambient = Ембієнт
milkdrop-preset-party = Вечірка
milkdrop-preset-browse = Огляд
milkdrop-preset-low-power = Економія
milkdrop-skipped = { $count ->
    [one] rox не може показати { $count } файл із твоїх тек із пресетами: { $kinds }
    [few] rox не може показати { $count } файли з твоїх тек із пресетами: { $kinds }
    [many] rox не може показати { $count } файлів із твоїх тек із пресетами: { $kinds }
   *[other] rox не може показати { $count } файла з твоїх тек із пресетами: { $kinds }
}
milkdrop-skipped-archive = Розпакуй архів у теку, і пресети з нього з'являться у списку.
milkdrop-empty-picker = rox показує пресети Milkdrop, це файли .milk. Поклади їх у теку з пресетами, окремо або у власних теках, або додай теку, де вони в тебе вже лежать. Вони з'являться у списку, коли ти повернешся до цього вікна.
milkdrop-scanning = Шукаємо пресети
milkdrop-preset-failed = { $name } не завантажився
milkdrop-preset-missing = Файлу більше немає в його теці.
milkdrop-empty-panel = Пресетів поки немає. Натисни, щоб додати.
milkdrop-note-warp = Його warp-шейдер не скомпілювався, тому пресет іде без нього.
milkdrop-note-composite = Його композитний шейдер не скомпілювався, тому пресет іде на простому.
milkdrop-note-texture = { $count ->
    [one] Йому потрібна текстура { $names }, а у твоїй теці з текстурами її немає.
    [few] Йому потрібні текстури { $names }, а у твоїй теці з текстурами їх немає.
    [many] Йому потрібні текстури { $names }, а у твоїй теці з текстурами їх немає.
   *[other] Йому потрібні текстури { $names }, а у твоїй теці з текстурами їх немає.
}
milkdrop-note-texture-where = rox шукає файл .jpg, .png, .bmp, .tga або .dds з такою назвою в { $folder } і в будь-якій теці textures усередині твоїх тек з пресетами.
milkdrop-open-textures = Відкрити теку з текстурами

## Source tree

panel-catalog-source-tree = Дерево джерела
panel-title-source-tree = Дерево джерела
source-tree-source = Джерело
    .description = Джерело плагіна, вузли якого показує дерево. Вибраний вузол відкриває свою сторінку на панелі «Зовнішні джерела» того ж джерела.
source-tree-node-failed = Не вдалося відкрити
source-tree-reload = Перезавантажити
source-tree-title = Дерево { $source }
source-tree-cut = Дерево обмежене { $count } вузлами, решту не показано

## Source browser

panel-catalog-source-browser = Зовнішні джерела
panel-title-source-browser = Зовнішні джерела
source-browser-title = Зовнішні джерела
source-browser-search = Пошук
source-browser-home = Головна
source-browser-show-home = Показувати головну
    .description = Показує головну сторінку джерела під його колекціями та іншими розділами, без зайвого клацання. Якщо вимкнено, вона лишається окремим пунктом списку.
source-browser-show-notice = Показувати примітку джерела
    .description = Рядок, який плагін ставить над своїми сторінками, щоб щось про них сказати. Якщо вимкнено, він прихований. Примітка з проханням про налаштування або єдина на порожній сторінці показується все одно.
source-browser-hide-notice = Сховати
source-browser-results = Результати за запитом { $query }
source-browser-empty = Тут нічого немає
source-browser-pick = Виберіть джерело
source-browser-no-sources = Жодне джерело-плагін не запущене.
source-browser-failed = { $source } не відповів
source-browser-plugins-off = Плагіни вимкнено
source-browser-switched-off = { $source } вимкнено
source-browser-changed = { $source } змінився на диску. Увімкніть його знову, щоб схвалити зміну
source-browser-missing = { $source } більше немає в теці плагінів
source-browser-cant-load = { $source } не завантажується. Причину вказано на сторінці «Плагіни»
source-browser-stopped = { $source } зупинено після повторних збоїв. Вимкніть і знову ввімкніть його
source-browser-open-plugins = Відкрити «Плагіни»
source-browser-open-link = Відкрити посилання
source-browser-jump-to-playing = Перейти до того, що грає
source-browser-go-to = Перейти
source-browser-go-to-album = Альбом
source-browser-go-to-artist = Виконавець
source-browser-similar-failed = Не вдалося увімкнути схоже на { $title }
source-browser-now-playing = Зараз грає
source-browser-up-next = Далі
source-browser-sorted-first = Відсортовано перші { $count } рядків
source-browser-node-empty = У ньому немає треків
source-browser-pick-failed = Не вдалося підготувати ці треки до відтворення
source-browser-add-to-library = Додати до медіатеки
source-browser-remove-from-library = Прибрати з медіатеки
panel-stop-keeping = Перестати зберігати { $title }
panel-stop-keeping-failed = Не вдалося перестати зберігати { $title }
source-browser-save-failed = Не вдалося додати ці треки до медіатеки
source-browser-unsave-failed = Не вдалося прибрати ці треки з медіатеки
source-browser-sync-failed = Не вдалося синхронізувати { $title }
source-browser-sync = Зберігати в бібліотеці. Треки додадуться до бібліотеки й стежитимуть за змінами
source-browser-synced = Зберігається в бібліотеці. Натисніть, щоб перестати зберігати
source-browser-library = Медіатека
source-browser-library-kept = Збережені колекції
source-browser-library-added = Додані по одній
source-browser-library-empty = У медіатеці ще немає нічого з { $source }. Збережіть колекцію або додайте треки, щоб побачити їх тут
source-browser-track-save = Додати до медіатеки
source-browser-track-saved = У медіатеці. Натисніть, щоб прибрати
source-browser-track-kept = У медіатеці як частина збереженої колекції
source-browser-members = { $count ->
    [one] { $count } трек
    [few] { $count } треки
    [many] { $count } треків
   *[other] { $count } треку
}
source-browser-play = Відтворити
source-browser-play-count = Відтворити треки: { $count }
lastfm-import-blocked-running = Імпорт уже триває
lastfm-import-blocked-no-key = У цій збірці немає ключа API для запитів
lastfm-no-key = Last.fm потребує ключ API, а в цій збірці його немає. Додайте свій у налаштуваннях, у розділі «Інтеграції».
lastfm-import-blocked-no-account = Спершу під'єднайте обліковий запис Last.fm

## Canvas

canvas-panel-title = Полотно
canvas-tree-grid = Сітка: { $name }
canvas-image-missing = Немає зображення: { $asset }
canvas-inspector-title = Полотно
canvas-inspector-toggle = Показати або сховати інспектор
canvas-inspector-items = Елементи
canvas-menu-section-items = Елементи полотна
canvas-menu-image = Зображення
canvas-menu-text = Текст
canvas-menu-shader = Шейдер
canvas-menu-target = Ціль рендеру
canvas-menu-empty-grid = Порожня сітка
canvas-menu-group = Група
canvas-menu-objects = Об'єкти
canvas-menu-add = Додати
canvas-menu-show-inspector = Показати інспектор
canvas-menu-select-all = Вибрати все
canvas-menu-items-selected = { $count ->
    [one] { $count } елемент
    [few] { $count } елементи
    [many] { $count } елементів
   *[other] { $count } елемента
}
canvas-menu-panel = Панель { $panel }
canvas-menu-change-panel = Змінити панель
canvas-menu-choose-panel = Вибрати панель
canvas-menu-add-tab = Додати вкладку
canvas-menu-change-image = Змінити зображення
canvas-menu-edit-text = Редагувати текст
canvas-menu-renderer = Рендерер
canvas-menu-rename = Перейменувати
canvas-menu-hide = Сховати
canvas-menu-show = Показати
canvas-menu-lock = Заблокувати
canvas-menu-unlock = Розблокувати
canvas-menu-arrange = Розташувати
canvas-menu-export-object = Експорт об'єкта...
canvas-menu-canvas-panel = Панель полотна
canvas-menu-edit-canvas = Редагувати полотно
canvas-new-grid = Сітка
canvas-new-group = Група
canvas-new-shader = Шейдер
canvas-new-text = Текст
canvas-inspector-add = Додати на полотно
canvas-inspector-panel = Панель полотна
canvas-grid-panels = Панелі
canvas-grid-panels-menu = Меню панелі
canvas-grid-empty = Панелі ще немає
canvas-add-file = Додати файл...
canvas-add-image-failed = Не вдалося додати зображення
canvas-add-image-not-image = Цей файл не є зображенням, яке rox може показати.
canvas-stage = Майданчик
canvas-stage-size = Розмір
canvas-stage-fit = Припасування
canvas-fit-anchor = За якорями
canvas-fit-contain = Вмістити
canvas-fit-cover = Заповнити
canvas-camera = Камера
canvas-camera-fov = Кут огляду
canvas-camera-parallax = Паралакс
canvas-signals = Сигнали
canvas-idle = Коли музика стоїть
    .description = На паузі, зупинена або черга дограна. Спокій повертає кожен елемент до його власних налаштувань. Утримання лишає кожен там, де його лишила музика.
canvas-idle-rest = Спокій
canvas-idle-hold = Утримання
canvas-item-anchor = Якір
    .description = Точка елемента, що лишається на місці, коли майданчик змінює розмір. Перетягніть її позначку або ручку з Ctrl, щоб зсунути якір. Сам елемент лишиться на місці.
canvas-item-width = Ширина
canvas-item-height = Висота
canvas-length-units = Одиниці
canvas-length-percent = Відсотки
canvas-item-rotation-x = Поворот X
canvas-item-rotation-y = Поворот Y
canvas-item-rotation-z = Поворот Z
canvas-item-scale = Масштаб
canvas-item-pivot = Опорна точка
    .description = Точка, навколо якої елемент обертається і масштабується. Перетягніть її кільце, щоб зсунути її. Сам елемент лишиться на місці. Із Shift вона прилипає до кута, краю чи центру.
canvas-item-pivot-x = Опорна точка X
canvas-item-pivot-y = Опорна точка Y
canvas-item-pivot-centre = По центру
canvas-item-opacity = Непрозорість
canvas-item-flat-note = Живі панелі не можна обертати чи масштабувати: rox малює їх як звичайний інтерфейс. Їхній розмір змінюється в розділі «Розмір».
canvas-bring-forward = Вперед на один шар
canvas-send-back = Назад на один шар
canvas-order = Порядок
canvas-bring-to-front = На передній план
canvas-send-to-back = На задній план
canvas-align-to-stage = Вирівняти за майданчиком
canvas-align-to-group = Вирівняти за групою
canvas-align-left = За лівим краєм
canvas-align-center-x = По центру горизонтально
canvas-align-right = За правим краєм
canvas-align-top = За верхнім краєм
canvas-align-center-y = По центру вертикально
canvas-align-bottom = За нижнім краєм
canvas-align-fill = Заповнити
canvas-align-fit = Вмістити
canvas-align-turned = Повернутий елемент вирівнюється за своєю рамкою до повороту.
canvas-group = Згрупувати
canvas-ungroup = Розгрупувати
canvas-delete = Видалити
canvas-image-asset = Зображення
canvas-image-fit = Припасування
canvas-image-fit-contain = Вмістити
canvas-image-fit-cover = Заповнити
canvas-image-fit-stretch = Розтягти
canvas-image-pixelated = Піксельний вигляд
    .description = Зберігає чіткі межі пікселів, коли зображення малюється в іншому розмірі, для піксель-арту. Якщо вимкнено, воно згладжується.
canvas-image-slice = Дев'ять частин
    .description = Відступи в пікселях самого зображення. Кути зберігають розмір, краї розтягуються вздовж своєї сторони, а середина в обидва боки. Розрізане зображення заповнює свою рамку.
canvas-image-slice-left = Ліворуч
canvas-image-slice-top = Згори
canvas-image-slice-right = Праворуч
canvas-image-slice-bottom = Знизу
canvas-length-limits = Межі
    .description = В одиницях, найменший і найбільший розмір цієї сторони. Порожньо означає без межі.
canvas-length-min = Мінімум
canvas-length-max = Максимум
canvas-length-no-limit = Немає
canvas-key-undo = Скасувати
    .description = Скасувати останню зміну полотна, черги або списків відтворення у фокусі
canvas-key-redo = Повторити
    .description = Повернути щойно скасовану зміну
canvas-key-delete = Видалити елемент полотна
    .description = Прибрати вибраний елемент разом з усім, що він містить
canvas-key-group = Згрупувати елемент полотна
    .description = Помістити вибраний елемент у нову групу
canvas-key-ungroup = Розгрупувати елементи полотна
    .description = Вийняти елементи з групи й прибрати групу
canvas-key-nudge-left = Зсунути елемент ліворуч
    .description = Зсунути вибраний елемент на одну одиницю ліворуч
canvas-key-nudge-right = Зсунути елемент праворуч
    .description = Зсунути вибраний елемент на одну одиницю праворуч
canvas-key-nudge-up = Зсунути елемент угору
    .description = Зсунути вибраний елемент на одну одиницю вгору
canvas-key-nudge-down = Зсунути елемент униз
    .description = Зсунути вибраний елемент на одну одиницю вниз
canvas-key-nudge-left-far = Зсунути елемент далеко ліворуч
    .description = Зсунути вибраний елемент на десять одиниць ліворуч
canvas-key-nudge-right-far = Зсунути елемент далеко праворуч
    .description = Зсунути вибраний елемент на десять одиниць праворуч
canvas-key-nudge-up-far = Зсунути елемент далеко вгору
    .description = Зсунути вибраний елемент на десять одиниць угору
canvas-key-nudge-down-far = Зсунути елемент далеко вниз
    .description = Зсунути вибраний елемент на десять одиниць униз
canvas-key-step-out = Вийти з виділення
    .description = Вибрати групу, у якій лежить елемент, потім зняти виділення. Під час перетягування скасувати його й повернути елемент на місце
canvas-shader-off = Шейдер вимкнено
canvas-shader-empty = Шейдер не вибрано
canvas-shader-flat-note = Цей шейдер читає екран, зображення або свій попередній кадр чи працює в кілька проходів, тому лишається пласким.
canvas-item-position-x = Положення X
canvas-item-position-y = Положення Y
canvas-item-position-z = Положення Z
canvas-item-sway = Розмах
    .units = Наскільки далеко його зсуває повний сигнал, в одиницях.
    .degrees = Наскільки його повертає повний сигнал, у градусах.
canvas-route-target = { $item } { $property }
canvas-route-sway-quiet = Де він стоїть у тиші, як частка розмаху елемента по цій осі, від власного значення повзунка
canvas-route-sway-loud = Куди він доходить при повному сигналі; 100% означає весь розмах, нижче за Тишу він іде в інший бік
canvas-route-stacked = Тут враховується кожен маршрут. Зсуви додаються, частки налаштування перемножуються.
canvas-place-aspect = Тримати форму
    .description = Тримає рамку в цьому відношенні ширини до висоти, з розміром за шириною й висотою вище та положенням за якорем
canvas-place-sizing = Розмір форми
    .description = «Вмістити» тримає всю рамку всередині ширини й висоти вище. «Заповнити» покриває їх повністю, а те, що виходить за групу чи майданчик навколо, обрізається.
canvas-place-sizing-fit = Вмістити
canvas-place-sizing-fill = Заповнити
canvas-place-aspect-picture = За зображенням
canvas-place-link = Зв'язати ширину й висоту
    .description = Коли вводите одну сторону, інша змінюється так, щоб форма рамки зберігалася, і перетягування ручки теж її зберігає. Shift змінює це на одне перетягування. Alt змінює розмір від центру.
canvas-section-arrange = Розташування
canvas-section-position = Положення
canvas-section-size = Розмір
canvas-section-rotation = Поворот
canvas-section-look = Вигляд
canvas-section-visibility = Видимість
canvas-section-pointer = Вказівник
canvas-section-state = Стан
canvas-length-both = Обидва
canvas-stack = Складати елементи
    .description = Шикує елементи групи один за одним, кожен у своєму розмірі. X і Y потім зсувають їх звідти.
canvas-stack-axis = Напрямок
canvas-stack-axis-y = Донизу
canvas-stack-axis-x = Упоперек
canvas-stack-gap = Відступ
canvas-stack-justify = Розміщення
    .description = Де ряд елементів стоїть уздовж напрямку
canvas-stack-align = Вирівнювання
    .description = Де кожен елемент стоїть упоперек напрямку
canvas-stack-start = Початок
canvas-stack-center = Центр
canvas-stack-end = Кінець
canvas-stack-overflow = Елементи виходять за групу на { $units } од. Ніщо не стискається, щоб поміститися.
canvas-stack-offset-note = У стосі X і Y зсувають цей елемент від місця, куди його ставить стос. Якір його не розміщує.
canvas-stack-align-off = { $tool } вимкнено: стос групи розміщує цей елемент уздовж цієї осі
canvas-stack-padding = Внутрішній відступ
    .description = Скільки одиниць елементи тримають від країв групи: ліворуч, згори, праворуч, знизу
canvas-stack-between = Розподілити
canvas-stack-reverse = З кінця
    .description = Шикує елементи з дальнього кінця, перший стоїть там
canvas-stack-grow = Ріст
    .description = Частка цього елемента в місці, що лишається в стопки вздовж її напрямку; за 0 частки немає. Він росте від свого розміру, а його межі й форма й далі діють.
canvas-stack-margin = Поля
    .description = Одиниці до і після цього елемента вздовж стопки, понад відступ
canvas-stack-align-self = Вирівнювання
    .description = Де цей елемент стоїть упоперек стопки
canvas-stack-align-self-stack = Як у стопки
canvas-stack-grow-held = Цю сторону задає ріст: стопка віддає елементу його частку місця, що лишилося
canvas-stack-hug = За елементами
    .description = Сторони, що беруть розмір від елементів. Уздовж напрямку це ряд елементів із відступами й полями, упоперек це найширший елемент. До кожної додається внутрішній відступ.
canvas-stack-hug-none = Ні
canvas-stack-hug-along = Уздовж
canvas-stack-hug-across = Упоперек
canvas-stack-hug-held = За елементами: розмір групи з цього боку йде за тим, що в ній
canvas-stack-hug-fraction = Група з цього боку підлаштовується під елементи, тож частка від неї тут рахується як нуль
canvas-item-on-click = За клацанням
    .description = Спрацьовує, коли елемент клацають поза режимом дизайну.
canvas-item-on-click-none = Нічого
canvas-text = Текст
canvas-text-font = Шрифт
canvas-text-size = Розмір
canvas-text-color = Колір
canvas-objects-empty = Об'єктів не встановлено
canvas-export-object = Експорт об'єкта
canvas-object-export-title = Експортувати «{ $name }» як об'єкт
canvas-object-export-hint = Картка зберігається у файлі, тож її побачить кожен, із ким ви поділитеся об'єктом
canvas-object-name = Назва
canvas-object-name-placeholder = Як він називається
canvas-object-description-placeholder = Що це
canvas-object-exported = { $name } експортовано
canvas-object-export-failed = Не вдалося експортувати { $name }
canvas-object-place-body = Він з'явиться в центрі полотна. Скасування прибере його назад.
canvas-object-remove-body = Це видалить встановлений об'єкт, а полотна, куди його розміщено, лишаться як є.
canvas-object-heavy = У розпакованому вигляді займає { $size } МБ, більше за більшість об'єктів
canvas-object-shaders-body = Підтвердження дозволяє їм працювати на цьому комп'ютері. Без підтвердження кожен шейдер лишається вимкненим і просить підтвердження там, де стоїть.
canvas-object-place = Розмістити
canvas-object-approve-place = Підтвердити й розмістити
canvas-object-place-failed = Не вдалося розмістити { $name }
canvas-object-add-failed = Не вдалося додати { $file }
canvas-object-needs-canvas = { $name } додано. Об'єкти розміщують на полотні, а в цій розкладці його ще немає.
canvas-weight-empty = На цьому полотні поки нічого немає. Додайте елемент кнопкою + вище.
canvas-weight-items = Малює елементів: { $count }
canvas-weight-tally = { $items }; { $parts }
canvas-weight-joiner = { ", " }
canvas-weight-grids = сіток панелей: { $count }
canvas-weight-grids-moving = сіток панелей: { $count }, з них рухаються: { $moving }
canvas-weight-shaders = елементів-шейдерів: { $count }
canvas-weight-surfaces = шейдерів панелей: { $count }
canvas-weight-depth = рівнів вкладеності: { $count }
canvas-weight-many-grids = Елементи-сітки: { $count }, більше, ніж малюється плавно
canvas-weight-many-shaders = Шейдери панелей і вікна: { $count }, більше, ніж малюється плавно
canvas-case-show = Показувати
canvas-case-same-image = Те саме зображення
canvas-case-same-color = Той самий колір
canvas-case-preview = Показати цей випадок на полотні
canvas-target-renderer = Рендерер
canvas-target-renderer-none = Не вибрано
canvas-target-not-installed = { $id }, не встановлено
canvas-target-renderer-off = { $label }, вимкнено
canvas-target-renderer-broken = { $label }, не може працювати
canvas-target-resolution = Роздільність
canvas-target-pixels-wide = Ширина в пікселях
canvas-target-pixels-high = Висота в пікселях
canvas-target-size = Розмір
    .description = За елементом він малює в розмірі елемента на екрані, помноженому на масштаб рендера, і рендерер, що вміє змінювати розмір, підлаштовується без перезапуску. Фіксований малює в пікселях нижче
canvas-target-size-follow = За елементом
canvas-target-scale = Масштаб рендера
    .description = Його пікселі як частка розміру на екрані. Вищий означає чіткіше й дорожче
canvas-target-fit = Припасування
    .description = Коли форма картинки не збігається з рамкою: «Вмістити» показує її цілком із полями, «Заповнити» закриває рамку й обрізає, «Розтягти» закриває її та спотворює
canvas-target-settings = Налаштування рендерера
    .description = Те, що цей рендерер дає налаштувати, його власними словами
canvas-target-rests = Пауза разом із музикою
    .description = Доки музика на паузі або зупинена, останній кадр лишається на місці й нічого не працює, доки вона знову не заграє
canvas-target-panel-frame-rate = Показувати частоту кадрів
    .description = Кадри за секунду в куті панелі, поруч із частотою, з якою шле рендерер, і кадрами, які rox відкинув як розірвані чи відхилені
canvas-target-frame-rate-detail = надіслано { $sent } кадр/с, розірвано { $torn }, відхилено { $refused }
canvas-target-prompt = Пояснювати, коли порожньо
    .description = Поза режимом дизайну, коли картинки немає, він пише у своїй рамці, чому, і пропонує рішення, наприклад вибрати рендерер. Вимкнено лишає його порожнім
canvas-target-status = Стан
canvas-target-starting = Запускається
canvas-target-retrying = Не запустився, буде нова спроба: { $error }
canvas-target-running = Працює
canvas-target-paused = На паузі, доки прихований або поза майданчиком
canvas-target-resting = На паузі, доки музика на паузі або зупинена
canvas-target-stopped = Зупинено
canvas-target-refused-missing = Зупинено: рендерер із таким id не встановлено
canvas-target-refused-broken = Зупинено: рендерер не завантажується. Причину вказано на сторінці «Рендерери»
canvas-target-refused-not-renderer = Зупинено: пакет із таким id не рендерер
canvas-target-refused-not-approved = Зупинено: він новий або змінився на диску, і його треба знову ввімкнути
canvas-target-refused-never = Зупинено: його ще жодного разу не вмикали
canvas-target-refused-tier = Зупинено: ця система тепер запускає його в іншій пісочниці, ніж під час увімкнення, і його треба ввімкнути знову
canvas-target-refused-off = Зупинено: його вимкнено
canvas-target-refused-stopped = Зупинено: закрився п'ять разів за десять хвилин
canvas-target-refused-size = Зупинено: рендерер малює від { $min_width } на { $min_height } до { $max_width } на { $max_height } пікселів
canvas-target-refused-start = Зупинено: не зміг запуститися. { $error }
canvas-target-share-choice = { $name } (з { $system })
canvas-target-share-absent = { $name }, зараз не надсилається
canvas-target-share-asks = «{ $name }» надходить з іншої програми через { $system }. Якщо показати його, rox відкриє зображення цієї програми в себе
canvas-target-share-agree = Показати
canvas-target-share-waiting = Чекаємо на «{ $name }»: зараз його не надсилає жодна програма
canvas-target-share-own = «{ $name }» надсилає сам rox, тож тут він не показується
canvas-target-share-other-card = Зупинено: «{ $name }» малюється на іншій відеокарті, а rox відкриває його лише на тій, де малює сам
canvas-target-share-too-large = Зупинено: «{ $name }» має { $width } на { $height } пікселів, більше межі в { $max } на сторону
canvas-target-share-device-lost = Зупинено: графічний пристрій, що читає «{ $name }», перестав відповідати
canvas-target-share-failed = Зупинено: не вдається прочитати «{ $name }». { $error }
canvas-target-start-again = Запустити знову
canvas-target-switch-on = Увімкнути...
canvas-target-open-settings = Відкрити налаштування рендерерів
canvas-target-signals = Сигнали
canvas-target-signals-missing = Ще немає в пулі: { $signals }
canvas-target-signals-add = Додати сигнали
canvas-target-signal-named = { $name } ({ $signal })
canvas-target-signals-title = Додати сигнали, за якими стежить { $name }?
canvas-target-signals-body = У пулі їх ще немає. Після додавання їх можна змінити чи видалити у вікні сигналів.
canvas-target-signals-not-now = Не зараз
canvas-target-signals-confirm = Додати
canvas-target-panel-empty = Рендерер не вибрано
canvas-target-panel-pick = Вибрати рендерер
canvas-target-panel-none = Рендерери не встановлено
canvas-target-panel-renderer = Рендерер
    .description = Програма, яка малює в цій панелі
canvas-target-panel-sizing = Розмір
    .description = Фіксована роздільність або розмір панелі, помножений на масштаб рендера. Рендерер, що вміє змінювати розмір, іде за панеллю без перезапуску
canvas-target-panel-fixed = Фіксований
canvas-target-panel-match = За панеллю
canvas-target-panel-size = Ширина й висота в пікселях
canvas-weight-targets = Цілі рендеру { $count }, { $megapixels } Мп
canvas-weight-heavy-targets = Цілі рендеру: { $megapixels } Мп, більше, ніж малюється плавно
canvas-weight-heavy-targets-following = Цілі рендеру: { $megapixels } Мп, більше, ніж малюється плавно. За елементом, не враховуються, доки не малюють: { $count }

## Add-ons

addons-window-title = Додатки
menu-addons = Додатки
keymap-open-addons = Додатки
    .description = Робочі простори, рендерери й плагіни для встановлення
keymap-browse-workspaces = Огляд робочих просторів
    .description = Переглянути всі робочі простори з попереднім переглядом і застосувати, експортувати або видалити один
addons-placeholder = Пошук за назвою, автором, описом або тегом
addons-tab-all = Усі
addons-tab-workspaces = Робочі простори
addons-tab-plugins = Плагіни
addons-tab-updates = Оновлення
addons-kind-workspace = Робочий простір
addons-kind-plugin = Плагін
addons-kind-object = Об'єкт
addons-loading = Завантажуємо додатки
addons-unreachable = Не вдалося дістатися сервера додатків
addons-saved-copy = Не вдалося дістатися сервера додатків. Це останній збережений список.
addons-local-only = Не вдалося дістатися сервера додатків. У списку лише те, що є на цьому комп'ютері.
addons-retry = Повторити
addons-empty = Тут поки нічого немає
addons-none = У додатках нічого не знайдено за запитом «{ $text }»
addons-more = Показано перші { $shown }. Уточніть пошук.
addons-pick = Виберіть пакет, щоб побачити його тут
addons-by = від { $author }
addons-installed = Встановлено
addons-install = Встановити
addons-update = Оновити
addons-update-available = Доступне оновлення
addons-cancel = Скасувати
addons-downloading = { $done } з { $total }
addons-busy = { $name } ще встановлюється
addons-install-failed = Не вдалося встановити: { $reason }
addons-installed-quiet = Встановлено. Відкрийте вікно rox, щоб користуватися.
addons-record-loading = Завантажуємо подробиці
addons-record-failed = Не вдалося завантажити подробиці: { $reason }
addons-version = Версія
addons-published = Опубліковано
addons-license = Ліцензія
addons-size = Розмір
addons-size-from = { $size } з { $host }
addons-downloads = Завантаження
addons-stars = Зірки
addons-platforms = Платформи
addons-runs-on = Працює на { $platforms }
addons-tags = Теги
addons-needs = Потребує
addons-homepage = Сайт
addons-notes = У цій версії
addons-link-unknown = У додатках немає пакета { $id }
addons-link-too-new = Для { $name } потрібна новіша версія rox
addons-why-no-connection = немає з'єднання з сервером
addons-why-timed-out = сервер надто довго не відповідав
addons-why-refused = сервер відхилив запит ({ $status })
addons-why-redirected = сервер надіслав переспрямування, а rox тут переспрямувань не виконує
addons-why-too-large = відповідь сервера додатків більша, ніж приймає rox
addons-why-wrong-size = розмір завантаженого не збігається з указаним у додатках
addons-why-wrong-checksum = завантажене не збігається з контрольною сумою з додатків
addons-why-cancelled = встановлення скасовано
addons-why-unreadable = відповідь сервера додатків не читається ({ $detail })
addons-why-no-index = додатки ще не завантажено
addons-why-no-package = у додатках немає пакета { $id }
addons-why-too-new = потрібен rox v{ $version } або новіший
addons-why-busy = ще триває інше встановлення
addons-why-not-package = завантажене не є пакетом, який rox може прочитати ({ $detail })
addons-why-interrupted = встановлення зупинилося, не завершившись
addons-updates-chip = { $count ->
    [one] { $count } оновлення додатків
    [few] { $count } оновлення додатків
    [many] { $count } оновлень додатків
   *[other] { $count } оновлення додатків
}
addons-updates-chip-tip = Новіші версії того, що встановлено з додатків

canvas-look-hover = При наведенні
canvas-look-pressed = При натисканні
canvas-look-preview = Показати цей вигляд на полотні
canvas-weight-animates = Маршрути за часом: { $count }. Полотно перемальовується, поки його видно, навіть без музики.
route-time = Час
route-time-note = Іде за власним годинником полотна, а не за музикою, і змушує полотно малювати, поки його видно
route-time-period = Період
    .description = Секунди на повний цикл
route-time-shape = Форма
route-time-shape-sine = Синус
route-time-shape-triangle = Трикутник
route-time-shape-saw = Пилка
route-time-phase = Фаза
    .description = Де в циклі він починається, щоб елементи з одним періодом не рухалися разом
route-time-low = Низ
    .description = Куди його ставить нижня точка хвилі
route-time-high = Верх
    .description = Куди його ставить верхня точка хвилі
route-curve = Крива
    .description = Як значення вигинається між двома кінцями
route-curve-linear = Лінійна
route-curve-ease-in = Плавний вхід
route-curve-ease-out = Плавний вихід
route-curve-ease-in-out = Плавні вхід і вихід
route-curve-power = Степінь
unit-seconds = { $value } с

## Canvas multi-selection

canvas-key-select-all = Вибрати всі елементи полотна
    .description = Вибрати всі елементи поруч із вибраним або всі елементи на майданчику
canvas-set-count = { $count ->
    [one] Вибрано { $count } елемент
    [few] Вибрано { $count } елементи
   *[many] Вибрано { $count } елементів
}
canvas-set-mixed = Різні
canvas-set-visible = Видимість
canvas-align-to-selection = Вирівняти за виділенням
canvas-align-tip-stage = { $tool }, за майданчиком
canvas-align-tip-group = { $tool }, за групою
canvas-align-tip-selection = { $tool }, за межами виділення
canvas-distribute-x = Розподілити по горизонталі, з рівними проміжками
canvas-distribute-y = Розподілити по вертикалі, з рівними проміжками

## Reduce Motion

settings-appearance-high-contrast = Високий контраст
    .description = «Елементи» обводить кнопки, перемикачі й повзунки. «Кольори» сильніше відділяє текст, рамки й акцент теми від тла
settings-appearance-high-contrast-off = Вимк.
settings-appearance-high-contrast-controls = Елементи
settings-appearance-high-contrast-colors = Кольори
settings-appearance-high-contrast-both = Усе
settings-appearance-reduce-motion = Зменшити рух
    .description = Зупинити декоративний рух: елементи полотна, що пливуть за маршрутом за часом, завмирають там, де починають, а вигляд при наведенні змінюється без плавного переходу. «Як у системі» бере налаштування зменшення руху з робочого столу
    .keywords = анімація рух доступність нерухомо
settings-appearance-reduce-motion-plain = Зменшити рух
    .description = Зупинити декоративний рух: елементи полотна, що пливуть за маршрутом за часом, завмирають там, де починають, а вигляд при наведенні змінюється без плавного переходу
    .keywords = анімація рух доступність нерухомо
settings-appearance-reduce-motion-system = Як у системі
settings-appearance-reduce-motion-on = Увімк.
settings-appearance-reduce-motion-off = Вимк.
canvas-weight-held-still = Маршрути за часом: { $count }, зупинені налаштуванням «Зменшити рух», тож полотно малює, лише коли змінюється щось інше
canvas-case-look-hover = При наведенні в цьому випадку
canvas-case-look-pressed = При натисканні в цьому випадку
canvas-state-heading-player = Плеєр
canvas-state-heading-track = Поточний трек
canvas-state-heading-canvas = Полотно
canvas-state-heading-app = Застосунок
canvas-state-track-title = Назва треку
canvas-state-track-artist = Виконавець треку
canvas-state-track-albumartist = Виконавець альбому
canvas-state-track-album = Альбом треку
canvas-state-track-track = Номер треку
canvas-state-track-year = Рік треку
canvas-state-track-genre = Жанр треку
canvas-state-track-station = Назва станції
canvas-state-track-source = Джерело треку
canvas-state-track-format = Формат треку
canvas-case-field-empty = Порожньо
canvas-case-field-present = Заповнено
canvas-state-art = Обкладинка
canvas-case-art-present = Є обкладинка
canvas-case-art-none = Немає обкладинки
canvas-state-shape = Форма полотна
canvas-case-shape-wide = Широке
canvas-case-shape-tall = Високе
canvas-case-place = Місце
canvas-case-stack = Стос
canvas-case-own = Своє в цьому випадку
canvas-case-items = Як в елемента
canvas-case-reset = Скинути
canvas-case-place-hint = Покажіть цей випадок, потім перемістіть елемент або змініть його розмір, щоб дати йому тут власне місце.
canvas-state-add = Додати стан
    .description = Стежить ще за одним станом одночасно. Тоді випадок може задати значення для кожного.
canvas-state-also = Стежить і за
canvas-case-any = Будь-яке
canvas-case-add = Додати випадок
canvas-case-remove = Прибрати цей випадок
canvas-case-number = Випадок { $n }
canvas-case-rule = З відповідних випадків діє той, де задано більше значень. За рівності діє раніший.
canvas-ease-by-state = Типово для того, що змінилося
canvas-item-hit = Приймає вказівник
    .description = Куди потрапляє клацання по елементу поза режимом дизайну. «Пропускати» віддає вказівник тому, що лежить позаду.
canvas-hit-box = Уся рамка
canvas-hit-off = Пропускати
canvas-hit-picture = За зображенням
canvas-ease = Зміна випадку
    .description = Скільки триває перехід елемента в новий випадок поза режимом дизайну.
canvas-ease-default = Типово ({ $ms } мс)
canvas-ease-cut = Одразу
canvas-ease-ms = { $ms } мс
canvas-visibility-show = Показувати
    .description = Поза режимом дизайну елемент може лишатися схованим, доки його не викличе вказівник.
canvas-visibility-always = Завжди
canvas-visibility-hovered = При наведенні
canvas-visibility-moving = Поки вказівник рухається
canvas-visibility-area = Область наведення
canvas-visibility-area-item = Сам елемент
canvas-visibility-area-canvas = Усе полотно
canvas-visibility-hidden = У схованому вигляді
    .description = Непрозорість до появи. При 0% елемент не малюється, а клацання дістаються тому, що лежить позаду.
canvas-visibility-fade-in = Поява
canvas-visibility-fade-out = Зникнення
canvas-visibility-hide-after = Ховати через
canvas-visibility-hide-after-hovered = Скільки елемент лишається після того, як вказівник пішов.
canvas-visibility-hide-after-moving = Скільки елемент лишається після зупинки вказівника.
canvas-visibility-effect = Ефект
canvas-visibility-effect-fade = Згасання
canvas-visibility-effect-slide = Згасання і зсув
canvas-visibility-preview = Програти згасання на полотні. Потім наведіть вказівник на елемент, щоб повернути його

## Add-ons: renderers, what a look needs, and the Add-ons address

addons-tab-renderers = Рендерери
addons-kind-renderer = Рендерер
addons-install-failed-from = Не вдалося встановити з { $host }: { $reason }
addons-installed-from-file = Встановлено з файлу
addons-why-not-a-package = завантажений файл не є пакетом, який rox може прочитати
addons-tier-sandboxed = У пісочниці
addons-tier-network = У пісочниці, користується мережею
addons-tier-folders = У пісочниці, читає ваші папки
addons-tier-network-folders = У пісочниці, користується мережею й вашими папками
addons-tier-unconfined = Працює з вашими правами
addons-tier-unknown = Не повідомляє, чи він у пісочниці
addons-tier-here = Тут працює з вашими правами
addons-runs-unknown = В описі не вказано, чи працює він у пісочниці. Він може працювати з вашими правами.
addons-hosts = Підключається до { $hosts }
addons-hosts-more = { $hosts } і ще { $more }
addons-no-sandbox-here = У rox немає пісочниці на цій системі. Вони працюють з вашими правами.
addons-source = Джерело
addons-sandboxed-only = Лише в пісочниці
addons-compatible = Працює на цьому комп'ютері
addons-sort = Сортування
addons-sort-name = Назва
addons-filters = Фільтри
addons-hide-local = Сховати те, що є лише на цьому комп'ютері
addons-view-filtered = { $sort }, з фільтром
addons-filtered = Тут нічого не проходить фільтри
addons-hidden = { $count ->
    [one] Фільтри приховують { $count } пакет
    [few] Фільтри приховують { $count } пакети
    [many] Фільтри приховують { $count } пакетів
   *[other] Фільтри приховують { $count } пакета
}
addons-rows-tip = Просторі або компактні рядки
addons-website-tip = Відкрити сайт додатків з інструкцією, як додати власні
addons-no-build-why = Немає збірки для { $platform }. Працює на { $platforms }.
addons-no-build-none = Немає збірки для { $platform }.
addons-unstable = Нестабільно на { $platform }: { $note }
addons-update-wider-mark = Просить більше
addons-update-wider = Це оновлення просить більше, ніж ваша версія:
addons-wider-hosts = Більше хостів, ніж у вашої версії
addons-update-changed = Це оновлення змінює те, як він працює, але не отримує доступу ні до чого нового. Ваша версія: { $was }
addons-update-uncompared = rox не може визначити, чи потребує це оновлення більше, ніж ваша версія.
addons-no-listings = У налаштуваннях не задано жодного списку додатків. У списку лише те, що є на цьому комп'ютері.
addons-unreached-saved = Не вдалося дістатися { $host }. Його пакети взято з останнього збереженого списку.
addons-unreached-missing = Не вдалося дістатися { $host }. Його пакетів немає у списку.
addons-unreached-why = { $host }: { $reason }
addons-refresh-tip = Оновити списки
addons-refresh-running = Списки оновлюються
addons-refresh-fetched = { $count ->
    [one] { $host }: { $count } пакет
    [few] { $host }: { $count } пакети
    [many] { $host }: { $count } пакетів
   *[other] { $host }: { $count } пакета
}
need-missing = { $kind ->
    [renderer] Рендерер { $name } не встановлено
   *[plugin] Плагін { $name } не встановлено
}
need-unlisted = { $kind ->
    [renderer] Рендерер { $name } не встановлено, і в додатках його немає
   *[plugin] Плагін { $name } не встановлено, і в додатках його немає
}
need-unknown = { $kind ->
    [renderer] Рендерер { $name } не встановлено
   *[plugin] Плагін { $name } не встановлено
}
need-off = { $name } ({ $kind }) вимкнено
need-not-running = { $name } ({ $kind }) не запущено
need-broken = { $name } ({ $kind }) не завантажується
need-no-program = { $name } ({ $kind }) потрібна програма, якої не знайдено
need-ready = { $name } ({ $kind })
need-ready-bare = { $id }
need-find = Знайти в додатках
need-open-plugins = Відкрити налаштування плагінів
canvas-target-needs = Зупинено: { $need }
canvas-target-last-words = { $reason }. Останній вивід: { $words }
canvas-target-refused-no-program = { $count ->
    [one] Зупинено: потрібна програма { $programs }, її не знайдено. Додайте теку з нею в «Теки програм»
    [few] Зупинено: потрібні програми { $programs }, їх не знайдено. Додайте теки з ними в «Теки програм»
    [many] Зупинено: потрібні програми { $programs }, їх не знайдено. Додайте теки з ними в «Теки програм»
   *[other] Зупинено: потрібні програми { $programs }, їх не знайдено. Додайте теки з ними в «Теки програм»
}
settings-plugins-standing-quit = Зупинено: завершився п’ять разів за десять хвилин
settings-plugins-standing-restarting = Завершився, запускається знову
settings-plugins-renderer-last-words = Останній вивід
settings-plugins-card-ask-programs = Програми, які він запускає, поза системними теками
settings-plugins-card-programs-moved = Програма, яку він запускає, лежить за іншим шляхом, ніж коли ви востаннє його вмикали.
settings-application-section-addons = Додатки
settings-application-addons-listings = Списки додатків
    .description = Звідки читають вікно додатків та його перевірка оновлень. Вікно показує їх усі разом. Встановлене з одного списку отримує оновлення лише з нього
settings-application-addons-own = власний список rox
settings-application-addons-none = Списків немає. У додатках лише те, що є на цьому комп'ютері.
settings-application-addons-address-refused = Адреса https лише з хостом, наприклад https://addons.example.org
track-info-scrobbles-need-account = Лічильники скроблів з’являться, коли в «Налаштування > { $page }» буде під’єднано обліковий запис Last.fm
track-info-scrobbles-need-lookups = Лічильникам скроблів потрібен Last.fm, увімкнений у «Налаштування > { $page }»
lastfm-pro-required-own = Last.fm відхиляє ваш API-ключ: обліковому запису, якому належить ключ, потрібна підписка Last.fm Pro. Скроблінг і далі працює. Улюблені треки, імпорт історії прослуховувань, відомості про виконавців і лічильники скроблів лишаються порожніми, доки цей обліковий запис не має Pro
lastfm-pro-required-builtin = Last.fm відхиляє API-ключ, вбудований у цю збірку rox, бо власник ключа не має активної підписки Last.fm Pro. Скроблінг і далі працює. Улюблені треки, імпорт історії прослуховувань, відомості про виконавців і лічильники скроблів лишаються порожніми, доки це не буде виправлено на боці rox
settings-library-link-recordings = Пов’язувати однакові записи
    .description = Трек із кількох релізів рахується однією піснею, якщо в його файлах той самий ідентифікатор запису MusicBrainz або ISRC: одна оцінка, одне сердечко, один лічильник прослуховувань. Вручну треки можна пов’язати в будь-якому разі
panel-link-recordings = Пов’язати як один запис
panel-unlink-recording = Розірвати зв’язок запису
panel-set-original = Зробити оригінальним записом
panel-auto-original = Вибирати оригінал автоматично
duplicates-link = Пов’язати
duplicates-link-tooltip = Вважати ці копії одним записом: у них спільні оцінка, сердечко й лічильник прослуховувань, і вони зникають із цього списку
duplicates-leave-out = Не дублікат: прибрати цю копію зі списку й не пов’язувати
duplicates-left-out = Вилучено: { $count }
duplicates-left-out-tooltip = Треки, які ви позначили як не дублікати
duplicates-left-out-hint = Позначені як не дублікати й показані поруч зі збіжними копіями. Поверніть трек, щоб його знову порівнювали та пов’язували.
duplicates-put-back = Повернути
tasks-job-recordings = Пошук записів
tasks-start-identify = Визначити
tasks-identifying = Визначення { $progress }
tasks-recordings-none = Визначати нічого: кожен трек, назва якого збігається з треком з іншого альбому, має ідентифікатор запису або вже перевірений
tasks-recordings-pending = Файлів з можливими дублікатами до визначення: { $count }
tasks-recordings-pending-estimate = Файлів з можливими дублікатами до визначення: { $count }, { $estimate }
tasks-recordings-found = Визначено за останній прохід: { $count }
tasks-recordings-linking-off = Спершу ввімкніть «Пов’язувати однакові записи» в налаштуваннях медіатеки
tasks-recordings-no-key = Потрібен AcoustID: увімкніть його й додайте ключ застосунку на сторінці «Провайдери»
pass-recordings-title = Файлів до визначення: { $count }
pass-recordings-body = Знімає відбиток із кожного файлу й питає в AcoustID, який це запис, по одному запиту на файл. Запитуються лише файли, у яких назва й виконавець збігаються з треком з іншого альбому, а файл без збігу повторно не запитується. У ваші файли нічого не записується
pass-identify = Визначити
tasks-job-lyrics = Відсутні тексти
tasks-start-download-missing = Завантажити те, чого бракує
tasks-lyrics-running = Завантаження текстів { $progress }
tasks-lyrics-none = Шукати більше нічого
tasks-lyrics-partial = Треки без тексту, які треба знайти: { $missing } з { $total }
tasks-lyrics-takes = , пошук займе { $estimate }
tasks-lyrics-no-match = Треків без надійного збігу: { $count }. Їх пошук повториться через { $days } днів
tasks-lyrics-found = Текстів збережено за останній прохід: { $count }
tasks-lyrics-no-provider = Жодного постачальника текстів не ввімкнено. Спершу ввімкніть LRCLIB у розділі «Налаштування > { settings-page-providers }»
tasks-lyrics-provider-down = постачальник текстів не відповідає ({ $error }). Наступний прохід продовжить звідси
tasks-lyrics-save-failed = не вдалося зберегти тексти ({ $error })
pass-lyrics-title = Знайти тексти для треків: { $count }?
pass-lyrics-body = Кожен трек без тексту шукається онлайн за виконавцем, назвою, альбомом і тривалістю, приблизно один на секунду, а музика грає далі. Зберігається лише збіг, у якому rox упевнений, а наявні тексти ніколи не замінюються. Трек без надійного збігу шукається знову не раніше ніж через { $days } днів. Зупинити можна будь-коли, наступний прохід продовжить із того самого місця. { $lands }
pass-lyrics-lands-store = Тексти потрапляють у теку даних rox, а ваші файли лишаються недоторканими.
pass-lyrics-lands-sidecar = Тексти потрапляють у файл поруч із кожним треком.
pass-lyrics-lands-tag = Тексти записуються в теги ваших музичних файлів.
pass-download = Завантажити
metadata-field-linked = Пов’язані записи
metadata-linked-original = { $album } (оригінал)
settings-providers-acoustid-key-kind = Потрібен ключ застосунку, зареєстрований на acoustid.org/new-application. Користувацький API-ключ зі сторінки вашого облікового запису AcoustID — інший ключ, і його буде відхилено
tasks-recordings-key-refused = AcoustID відхилив ключ. Потрібен ключ застосунку з acoustid.org/new-application, а не користувацький API-ключ зі сторінки облікового запису
settings-key-checking = Перевірка ключа
settings-key-accepted = Ключ прийнято
settings-key-failed = Не вдалося перевірити ключ: { $error }
settings-integrations-lastfm-bad-key = Last.fm не знає цього API-ключа або заблокував його
settings-integrations-lastfm-bad-secret = Last.fm знає API-ключ, але спільний секрет до нього не підходить
settings-integrations-subsonic-status-checking = Перевірка сервера...

picker-text = Текст
picker-background = Тло
picker-border = Межа
picker-line = Лінія
picker-shape = Фігура
picker-picture = Зображення
picker-shader = Шейдер
picker-window = Вікно
picker-app-role = { $role } (колір застосунку)
picker-no-role = Немає налаштування кольору
picker-row = { $part }: { $roles }
picker-row-elsewhere = { $part }: { $roles } ({ $panel })
