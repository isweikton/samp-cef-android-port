# samp-cef для Android: API

## Устройство

На ПК браузер давал Chromium Embedded Framework. Для Android CEF не выпускается, поэтому порт
работает на системном Android WebView (тот же Chromium, обновляется через Google Play). Всё
остальное сохранено: сетевой протокол, серверный плагин и компонент open.mp, Pawn API, JS API
`window.cef`, API клиентских плагинов.

- Браузер на экране — прозрачный `WebView` поверх игры. Пока браузер не в фокусе, касания проходят
  сквозь него в игру.
- Браузер на текстуре объекта рисуется во внеэкранный буфер (`ImageReader`, программный запасной
  путь через `Bitmap`), кадры копируются в растр RenderWare и подставляются в материал объекта.
- Сеть — QUIC на порту `порт SA:MP + 2`, как в оригинале. Сервер одновременно обслуживает игроков
  с ПК и с телефонов.

## Файлы на устройстве

Каталог игры — тот, что клиент передаёт в `sampcef_initialize` (обычно
`Android/data/<пакет>/files/`):

```text
cef/
  config.json
  assets/
  plugins/
cef_client.log
```

`cef/config.json` (все поля необязательные):

```json
{
  "log_level": "info",
  "ignore_certificate_errors": false,
  "pixel_perfect_overlay": false,
  "pixel_perfect_objects": true,
  "object_capture": "hardware",
  "max_object_fps": 0,
  "remote_debugging": false,
  "apk_assets": true,
  "external_plugins": false
}
```

| Поле | Значение |
| --- | --- |
| `log_level` | `off`, `error`, `warn`, `info`, `debug`, `trace`. Журнал пишется в `cef_client.log` и в logcat с тегом `sampcef` |
| `ignore_certificate_errors` | принимать недействительные TLS-сертификаты, как делал ПК-клиент. По умолчанию выключено: Google Play отклоняет приложения, которые безусловно игнорируют ошибки SSL |
| `pixel_perfect_overlay` | 1 CSS-пиксель = 1 пиксель экрана, как на ПК. По умолчанию выключено: страница работает в обычных CSS-пикселях телефона (`width=device-width`) |
| `pixel_perfect_objects` | то же для браузеров на объектах; включено, чтобы текстура `250x30` при `scale = 5` давала страницу ровно `1250x150` CSS-пикселей, как на ПК |
| `object_capture` | `hardware` или `software`. Программный режим медленнее, но работает на устройствах, где аппаратный захват WebView не поддерживается; клиент переключается на него сам при ошибке |
| `max_object_fps` | ограничение частоты кадров браузеров на объектах; `0` — частота игры, не меньше 15 |
| `remote_debugging` | всегда включать отладку WebView через `chrome://inspect` |
| `apk_assets` | искать файл в APK (`assets/cef/assets/...`), если его нет на диске |
| `external_plugins` | грузить плагины из `cef/plugins/`. По умолчанию выключено: внешнее хранилище могут писать другие приложения, а плагин исполняется внутри игры. Плагины в APK (`libsampcef_plugin_*.so`) грузятся всегда |

Если страница сама задаёт `<meta name="viewport">`, её значение важнее настроек выше.

## Советы и ограничения

- Лучше держать один браузер со всеми интерфейсами и переключать их событиями. Каждый `WebView`
  заметно расходует память телефона.
- Сфокусированный браузер забирает все касания и клавиши. Игрок сам не может выйти из фокуса, это
  делает страница: например, по `Escape`, который на Android приходит при нажатии «Назад».
- Плагины из `cef/plugins/` загружаются только при `external_plugins: true` и перед загрузкой
  копируются во внутреннюю папку приложения: Android запрещает исполнять код с внешнего хранилища.
- Кеш, cookie и `localStorage` хранятся во внутренних данных приложения, а не в каталоге игры:
  Android WebView не позволяет перенести их.
- На ПК страница видела мышь, на телефоне — касания. `click`, `dblclick`, `touchstart`,
  `pointerdown` работают как в мобильном Chrome; событий наведения нет.

## Pawn API

Не изменился, используется тот же `server/cef.inc`.

`cef_create_browser(player_id, browser_id, const url[], hidden, focused)`

Создаёт браузер для игрока.

`cef_destroy_browser(player_id, browser_id)`

Удаляет браузер.

`cef_hide_browser(player_id, browser_id, hide)`

Скрывает браузер и выключает его звук.

`cef_emit_event(player_id, const event_name[], args…)`

Вызывает событие у клиента. Типы аргументов: `string`, `integer`, `float`.

`cef_subscribe(const event_name[], const callback[])`

Подписка на событие от клиента. Сигнатура колбэка: `Callback(player_id, const arguments[])`,
аргументы приходят одной строкой через пробел.

`cef_player_has_plugin(player_id)`

Есть ли у игрока клиент CEF.

`cef_create_ext_browser(player_id, browser_id, const texture[], const url[], scale)`

Создаёт браузер для текстуры объекта. `texture` — часть имени текстуры материала, `scale` —
множитель размера: текстура `250x30` при `scale = 5` даёт страницу `1250x150`.

`cef_append_to_object(player_id, browser_id, object_id)`

Ставит браузер на объект вместо текстуры. Можно вызывать до создания браузера: привязка
применится, когда он появится.

`cef_remove_from_object(player_id, browser_id, object_id)`

Возвращает объекту исходную текстуру.

`cef_toggle_dev_tools(player_id, browser_id, enabled)`

Включает отладку. Инструментов разработчика внутри игры нет: страница становится видна в
`chrome://inspect` на ПК, подключённом к телефону по USB.

`cef_set_audio_settings(player_id, browser_id, Float:max_distance, Float:reference_distance)`

Звук браузера на объекте: до `reference_distance` громкость полная, дальше линейно падает до нуля
на `max_distance`. Направление звука считается по HRTF от положения игрока и поворота камеры.

`cef_focus_browser(player_id, browser_id, focused)`

Фокус браузера: он выводится поверх остальных и получает касания и клавиши.

`cef_always_listen_keys(player_id, browser_id, listen)`

Браузер получает клавиши аппаратной клавиатуры, геймпада и кнопку «Назад» даже без фокуса.
Игра их тоже получает.

`cef_load_url(player_id, browser_id, const url[])`

Загружает адрес в существующий браузер.

Адреса в `cef_create_browser`, `cef_create_ext_browser` и `cef_load_url`:

- обычные URL со схемой (`http://`, `https://`, `data:`, `about:`) открываются как есть;
- относительный путь `index.html` или `ui/main.html` ищется в `<каталог игры>/cef/assets/`;
- путь `cef/assets/index.html` считается от каталога игры;
- абсолютный путь принимается, только если он внутри `<каталог игры>/cef/assets`;
- выход за пределы `cef/assets` через `..` или `file://` блокируется.

Локальные страницы открываются по адресу `sampcef://assets/...`. В WebView это
`https://sampcef.assets/...`: Android не даёт зарегистрировать собственную безопасную схему, а
`https` даёт странице тот же безопасный контекст, что был у `sampcef` на ПК. Ссылки на
`sampcef://assets/...` внутри страниц тоже работают.

### События

`forward OnCefBrowserCreated(player_id, browser_id, status_code)`

Браузер создан и страница загружена. `status_code` — HTTP-код (200, 404 и т. д.) или 0 при ошибке
загрузки.

`forward OnCefInitialize(player_id, success)`

Клиент подключился к CEF-серверу или истёк тайм-аут.

## Browser API

`cef.set_focus(focused)`

Фокус на браузере: он поверх остальных и получает касания и клавиши.

`cef.on(event_name, callback)`

Подписка на событие от сервера или плагинов.

`cef.off(event_name, callback)`

Отписка. Нужно передать ту же функцию, что была в `cef.on`.

`cef.hide(hide)`

Скрывает браузер и выключает его звук.

`cef.emit(event_name, args…)`

Вызывает событие на сервере или в плагинах. Плагины получают аргументы с типами (строка, целое,
дробное, логическое, массив); сервер — одной строкой через пробел, как на ПК.

`window.cef` есть во всех фреймах страницы, включая `iframe`; события сервера доходят до
подписчиков в каждом фрейме.

Громкость: страница видит и задаёт свою громкость `audio.volume` как обычно, а реально она
умножается на громкость звуков игры. На паузе и в скрытом браузере звук выключается.

## API клиентских плагинов

Заголовок: `android/include/sampcef_plugin.h`, обёртка для Rust: крейт `cef-api`.

Плагин — `.so` с любыми из функций:

```c
void cef_initialize(sampcef_api_t *api);
void cef_samp_mainloop(void);
void cef_dxreset(void);
void cef_connect(void);
void cef_disconnect(void);
void cef_quit(void);
void cef_browser_created(uint32_t browser, int32_t status_code);
```

Первые 14 полей `sampcef_api_t` совпадают по порядку с `InternalApi` ПК-клиента
(`cef_create_browser` … `cef_gta_window_active`). Дальше идёт то, чего на ПК не было:

- `api_version` — сейчас `2`;
- функции работы со списками `cef_list_*` вместо `CefListValue` из CEF;
- `cef_create_ext_browser`, `cef_append_to_object`, `cef_remove_from_object`, `cef_load_url`,
  `cef_toggle_dev_tools`, `cef_always_listen_keys`, `cef_set_audio_settings`;
- `cef_emit_server_event` — отправить событие на сервер (на ПК было в планах).

Правила владения списками:

- `cef_create_list` создаёт список, его нужно либо передать в `cef_emit_event` /
  `cef_emit_server_event` / `cef_list_set_list` (они забирают список), либо освободить через
  `cef_list_destroy`;
- список в `EventCallback` действителен только во время вызова; первый элемент — имя события.
  Его можно сразу передать в `cef_emit_event` — клиент сделает копию;
- вложенный список из `cef_list_get_list` принадлежит родителю: `cef_list_destroy` его не
  освобождает, а `cef_list_set_list` и `cef_emit_*` копируют;
- указатель на `sampcef_api_t` действителен до выхода из игры;
- строка из `cef_list_get_string` живёт, пока жив список и элемент не перезаписан.

`EventCallback` возвращает `EXTERNAL_BREAK`, чтобы не отправлять событие на сервер, или
`EXTERNAL_CONTINUE`.

Колбэки плагинов вызываются в потоке игры. `cef_ready` возвращает `true` после инициализации
рантайма (на ПК всегда возвращал `false`).

## API вшития в клиент

Заголовок: `android/include/sampcef.h`. Пример для клиента на базе Buy_2.1 —
`android/integration/buy21/`.

Все функции вызываются из потока игры (того, где идёт отрисовка).

| Функция | Когда вызывать |
| --- | --- |
| `sampcef_initialize(game_dir, host)` | один раз после загрузки игры |
| `sampcef_process()` | каждый кадр |
| `sampcef_connect(host, port)` | когда известен адрес SA:MP-сервера; `NULL` — отключиться |
| `sampcef_disconnect()` | при переподключении SA:MP |
| `sampcef_set_game_state(menu, sfx, input)` | каждый кадр: пауза, громкость 0..1, открыт ли ввод SA:MP |
| `sampcef_set_listener(pos, front, up, vel)` | каждый кадр: позиция игрока и ориентация камеры для звука |
| `sampcef_input_blocked()` | нужно ли не пускать касания в игру |
| `sampcef_attached_objects`, `sampcef_object_browsers`, `sampcef_browser_texture` | какие объекты и какие текстуры подменять |
| `sampcef_browser_attach_texture` | при первом совпадении текстуры: размер растра с учётом `scale` |
| `sampcef_browser_frame` | скопировать новый кадр (RGBA); возвращает 0, если кадр не менялся |
| `sampcef_on_gl_reset()` | после пересоздания контекста GL |
| `sampcef_shutdown()` | при выходе из игры |

Колбэки `sampcef_host_t`: позиция объекта по id, изменение блокировки ввода, удаление браузера
на объекте (освободить растр), загрузка страницы. Внутри колбэков нельзя вызывать
`sampcef_process`.
