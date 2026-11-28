# samp-cef for Android: API notes

## How it works

The Windows client embedded Chromium Embedded Framework. CEF has no Android build, so this port
renders with the system Android WebView (Chromium, updated through Google Play). Everything else
is kept: the network protocol, the SA:MP server plugin and open.mp component, the Pawn API, the
`window.cef` JS API, and the client plugin API.

- A screen browser is a transparent `WebView` above the game. Touches pass through it to the game
  until it is focused.
- An object browser renders off screen (`ImageReader`, with a `Bitmap` software fallback); frames
  are copied into a RenderWare raster that replaces the object's material texture.
- Transport is QUIC on `SA:MP port + 2`, as before. One server serves PC and mobile players.

## Files on the device

The game directory is the one passed to `sampcef_initialize` (usually
`Android/data/<package>/files/`):

```text
cef/
  config.json
  assets/
  plugins/
cef_client.log
```

`cef/config.json`, every field optional:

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

| Field | Meaning |
| --- | --- |
| `log_level` | `off`, `error`, `warn`, `info`, `debug`, `trace`. Logs go to `cef_client.log` and logcat (tag `sampcef`) |
| `ignore_certificate_errors` | accept invalid TLS certificates like the Windows client did. Off by default because Google Play rejects apps that ignore SSL errors unconditionally |
| `pixel_perfect_overlay` | 1 CSS pixel = 1 screen pixel, as on PC. Off by default: pages use regular phone CSS pixels (`width=device-width`) |
| `pixel_perfect_objects` | the same for object browsers; on by default so a `250x30` texture with `scale = 5` is exactly `1250x150` CSS pixels, as on PC |
| `object_capture` | `hardware` or `software`. Software capture is slower but works where hardware WebView capture does not; the client falls back automatically on errors |
| `max_object_fps` | frame rate cap for object browsers; `0` follows the game frame rate, at least 15 |
| `remote_debugging` | always allow WebView debugging through `chrome://inspect` |
| `apk_assets` | look up `assets/cef/assets/...` inside the APK when a file is missing on disk |
| `external_plugins` | load plugins from `cef/plugins/`. Off by default: other apps may write external storage, and plugins run inside the game. Plugins bundled in the APK (`libsampcef_plugin_*.so`) always load |

A page's own `<meta name="viewport">` takes precedence over these settings.

## Tips and limitations

- Prefer one browser for all interfaces and switch them with events. Every `WebView` costs a
  noticeable amount of phone memory.
- A focused browser takes every touch and key. Players cannot leave focus themselves; the page has
  to release it, for example on `Escape`, which Android delivers for the Back button.
- Plugins from `cef/plugins/` load only with `external_plugins: true` and are copied into the
  app's internal storage first, because Android does not allow executing code from external storage.
- Cache, cookies, and `localStorage` live in the app's internal data, not in the game directory;
  Android WebView cannot relocate them.
- Pages get touches instead of a mouse. `click`, `dblclick`, `touchstart`, and `pointerdown` behave
  as in mobile Chrome; there are no hover events.

## Pawn API

Unchanged; use the same `server/cef.inc`.

`cef_create_browser(player_id, browser_id, const url[], hidden, focused)` creates a browser.

`cef_destroy_browser(player_id, browser_id)` deletes it.

`cef_hide_browser(player_id, browser_id, hide)` hides it and mutes it.

`cef_emit_event(player_id, const event_name[], args…)` calls a client event. Argument types:
`string`, `integer`, `float`.

`cef_subscribe(const event_name[], const callback[])` subscribes to client events. Callback:
`Callback(player_id, const arguments[])`; arguments arrive as one space-separated string.

`cef_player_has_plugin(player_id)` tells whether the player runs the CEF client.

`cef_create_ext_browser(player_id, browser_id, const texture[], const url[], scale)` creates an
object browser. `texture` is a part of the material texture name; `scale` multiplies its size, so
`250x30` with `scale = 5` becomes `1250x150`.

`cef_append_to_object(player_id, browser_id, object_id)` puts the browser on an object. It may be
called before the browser exists; the attachment is applied when it appears.

`cef_remove_from_object(player_id, browser_id, object_id)` restores the original texture.

`cef_toggle_dev_tools(player_id, browser_id, enabled)` enables debugging. There are no in-game
DevTools on a phone; the page shows up in `chrome://inspect` on a PC connected over USB.

`cef_set_audio_settings(player_id, browser_id, Float:max_distance, Float:reference_distance)`
sets object audio: full volume up to `reference_distance`, then linear falloff to zero at
`max_distance`. Direction uses HRTF relative to the player position and camera orientation.

`cef_focus_browser(player_id, browser_id, focused)` focuses a browser: it is drawn on top and gets
touches and keys.

`cef_always_listen_keys(player_id, browser_id, listen)` lets the browser receive hardware
keyboard, gamepad, and Back button keys without focus. The game still receives them.

`cef_load_url(player_id, browser_id, const url[])` loads a URL into an existing browser.

URLs accepted by `cef_create_browser`, `cef_create_ext_browser`, and `cef_load_url`:

- regular URLs with a scheme (`http://`, `https://`, `data:`, `about:`) load as is;
- a relative path like `index.html` or `ui/main.html` is resolved from `<game>/cef/assets/`;
- `cef/assets/index.html` is resolved from the game directory;
- an absolute path is accepted only inside `<game>/cef/assets`;
- escaping `cef/assets` through `..` or `file://` is blocked.

Local pages use `sampcef://assets/...`. Inside WebView this is `https://sampcef.assets/...`:
Android does not allow registering a custom secure scheme, and `https` gives the page the same
secure context `sampcef` had on PC. Links to `sampcef://assets/...` inside pages keep working.

### Callbacks

`forward OnCefBrowserCreated(player_id, browser_id, status_code)` — the page finished loading.
`status_code` is the HTTP code (200, 404, …) or 0 when loading failed.

`forward OnCefInitialize(player_id, success)` — the client connected to the CEF server, or the
timeout expired.

## Browser API

`cef.set_focus(focused)` focuses the browser.

`cef.on(event_name, callback)` subscribes to server or plugin events.

`cef.off(event_name, callback)` unsubscribes; pass the same function given to `cef.on`.

`cef.hide(hide)` hides and mutes the browser.

`cef.emit(event_name, args…)` sends an event to the server or plugins. Plugins receive typed
arguments (string, integer, double, boolean, array); the server receives one space-separated
string, as on PC.

`window.cef` exists in every frame, including iframes; server events reach subscribers in each
frame.

Volume: pages read and set `audio.volume` as usual, and the effective volume is multiplied by the
game's sound effects volume. Audio is silenced while the game is paused and while a browser is
hidden.

## Client plugin API

Header: `android/include/sampcef_plugin.h`. Rust wrapper: the `cef-api` crate.

A plugin is a `.so` exporting any of:

```c
void cef_initialize(sampcef_api_t *api);
void cef_samp_mainloop(void);
void cef_dxreset(void);
void cef_connect(void);
void cef_disconnect(void);
void cef_quit(void);
void cef_browser_created(uint32_t browser, int32_t status_code);
```

The first 14 fields of `sampcef_api_t` match the Windows `InternalApi` order
(`cef_create_browser` … `cef_gta_window_active`). They are followed by:

- `api_version`, currently `2`;
- `cef_list_*` functions replacing CEF's `CefListValue`;
- `cef_create_ext_browser`, `cef_append_to_object`, `cef_remove_from_object`, `cef_load_url`,
  `cef_toggle_dev_tools`, `cef_always_listen_keys`, `cef_set_audio_settings`;
- `cef_emit_server_event`, which sends an event to the server (planned but missing on PC).

List ownership:

- a list from `cef_create_list` must be passed to `cef_emit_event` / `cef_emit_server_event` /
  `cef_list_set_list` (they take ownership) or released with `cef_list_destroy`;
- the list given to an `EventCallback` is valid only during the call; item 0 is the event name.
  It may be forwarded to `cef_emit_event` right away; the client copies it;
- a child list from `cef_list_get_list` belongs to its parent: `cef_list_destroy` ignores it, and
  `cef_list_set_list` / `cef_emit_*` copy it;
- the `sampcef_api_t` pointer stays valid until the game exits;
- a string from `cef_list_get_string` lives as long as the list and the item.

An `EventCallback` returns `EXTERNAL_BREAK` to keep the event from the server, or
`EXTERNAL_CONTINUE`.

Plugin callbacks run on the game thread. `cef_ready` returns `true` once the runtime is
initialized (it always returned `false` on PC).

## Game integration API

Header: `android/include/sampcef.h`. Example for a Buy_2.1-style client:
`android/integration/buy21/`.

Call everything from the game (render) thread.

| Function | When |
| --- | --- |
| `sampcef_initialize(game_dir, host)` | once after the game loads |
| `sampcef_process()` | every frame |
| `sampcef_connect(host, port)` | when the SA:MP server address is known; `NULL` disconnects |
| `sampcef_disconnect()` | when SA:MP reconnects |
| `sampcef_set_game_state(menu, sfx, input)` | every frame: pause, volume 0..1, SA:MP input open |
| `sampcef_set_listener(pos, front, up, vel)` | every frame: player position and camera orientation |
| `sampcef_input_blocked()` | whether touches must not reach the game |
| `sampcef_attached_objects`, `sampcef_object_browsers`, `sampcef_browser_texture` | which objects and textures to replace |
| `sampcef_browser_attach_texture` | on the first texture match: raster size including `scale` |
| `sampcef_browser_frame` | copy a new RGBA frame; returns 0 when nothing changed |
| `sampcef_on_gl_reset()` | after the GL context is recreated |
| `sampcef_shutdown()` | when the game exits |

`sampcef_host_t` callbacks: object position by id, input block changes, object browser removal
(free the raster), page load. Do not call `sampcef_process` from inside them.
