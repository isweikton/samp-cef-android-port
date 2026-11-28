# samp-cef-android-port

Android port of [samp-cef](https://github.com/zottce/samp-cef): HTML, CSS, and JavaScript
interfaces inside the mobile GTA San Andreas (2.10) SA:MP client, driven by a gamemode or by client
plugins.

The Windows client embedded Chromium Embedded Framework. CEF has no Android build, so this port
renders with the system Android WebView (Chromium, updated through Google Play) and keeps
everything around it: the network protocol, the SA:MP server plugin and open.mp component, the
Pawn API, the `window.cef` JavaScript API, and the client plugin API. The same server works for PC
and Android players at once.

## Repository layout

| Path | Contents |
| --- | --- |
| `android/core` | `libsampcef.so`, the client core in Rust: QUIC connection, browser manager, plugins, C API |
| `android/runtime` | Android library module: WebView layer, offscreen capture, JS bridge |
| `android/include` | `sampcef.h` (game integration), `sampcef_plugin.h` (client plugins) |
| `android/integration/buy21` | example integration into a Buy_2.1-style SA:MP mobile client |
| `android/scripts` | `build-core.sh`, `build-core.ps1` |
| `cef-api` | Rust helper for client plugins |
| `messages`, `network`, `proto` | protocol shared by client and server, unchanged |
| `server`, `server-core`, `openmp-component` | SA:MP plugin and open.mp component, unchanged |
| `examples/android-smoke` | manual on-device test |
| `examples/pwd-prompt` | password prompt example |

The Windows client crates (`client`, `renderer`, `loader`, `cef`, `cef-sys`, `d3dx9`,
`cef-interface`) and their scripts were removed.

## Quick start

```sh
cargo install cargo-ndk
export ANDROID_NDK_HOME=/path/to/ndk
android/scripts/build-core.sh
```

Then follow [android/integration/buy21/README.md](android/integration/buy21/README.md): include
the `android/runtime` Gradle module, copy `CefIntegration.{h,cpp}` into the client, call
`SampCefIntegration::Initialize()` and `Process()`, and forward lifecycle and key events from the
activity to `SampCef`.

The server side is the same as before: load the SA:MP plugin or the open.mp component and include
`server/cef.inc`. The client connects to `SA:MP port + 2` over UDP.

## Documentation

- [Russian API notes](docs/main_ru.md)
- [English API notes](docs/main_en.md)
- [Build notes](docs/build.md)
- [Integration example](android/integration/buy21/README.md)
- [Smoke test](examples/android-smoke/README.md)

## Feature support

| Feature | Windows client | Android port | Notes |
| --- | --- | --- | --- |
| Network protocol, server plugin, open.mp component | yes | yes | unchanged; one server for both platforms |
| Connection, handshake, reconnect with backoff | yes | yes | same logic; host names resolve preferring IPv4 like RakNet |
| `cef_create_browser`, `cef_destroy_browser`, `cef_load_url` | yes | yes | |
| `cef_hide_browser`, `cef.hide` (with mute) | yes | yes | |
| `cef_focus_browser`, `cef.set_focus`, focus queue | yes | yes | same queue rules; a focused browser takes every touch |
| `cef_emit_event` → `cef.on` with typed arguments | yes | yes | string, integer, float; NaN and infinities preserved |
| `cef.emit` → server (space-separated string) and plugins (typed) | yes | yes | identical formatting of numbers and booleans |
| `cef.off` | yes | yes | |
| `OnCefInitialize`, `OnCefBrowserCreated` with HTTP status | yes | yes | status 0 on load errors |
| `cef_always_listen_keys` | yes | yes | hardware keyboard, gamepad, Back as `Escape`; synthetic `KeyboardEvent` |
| Local assets `sampcef://assets`, path resolution and traversal protection | yes | yes | served as `https://sampcef.assets`; HTTP Range for media; fallback to APK assets |
| Browser on an object texture (`cef_create_ext_browser`, `cef_append_to_object`, `cef_remove_from_object`) | yes | yes | offscreen WebView → RenderWare raster; hardware capture with software fallback |
| Pending object attachments before the browser exists | yes | yes | |
| Object audio, `cef_set_audio_settings` | yes | yes | WebAudio HRTF panner with the same linear falloff; media elements use volume falloff when their source cannot be routed |
| Overlay audio follows game SFX volume, silent on pause and when hidden | yes | yes | |
| Mouse input | yes | touch | taps, double taps, scroll, multitouch; no hover |
| Keyboard input into pages | yes | yes | on-screen keyboard and hardware keyboards |
| Context menu removed | yes | yes | text selection kept in input fields |
| Autoplay without user gesture | yes | yes | |
| Media codecs | VP9, Opus | VP9, Opus, H.264, AAC | Android codecs are system-provided |
| Microphone and camera (`getUserMedia`) | yes | yes | if the app holds `RECORD_AUDIO` / `CAMERA` |
| File upload (`<input type=file>`) | yes | yes | needs `SampCef.onActivityResult` from the activity |
| `cef_toggle_dev_tools` | window | partial | remote debugging through `chrome://inspect` over USB |
| Ignore invalid TLS certificates | always | optional | `ignore_certificate_errors` in `cef/config.json`, off by default for Google Play |
| PC-like pixel sizing | yes | optional | `pixel_perfect_overlay`, `pixel_perfect_objects` |
| Pause and window focus handling | yes | yes | activity `onPause`/`onResume`, game pause menu |
| Client plugins (`cef_initialize`, `cef_samp_mainloop`, …) | DLL | `.so` | `libsampcef_plugin_*.so` in the APK; `cef/plugins/` with `external_plugins` (staged to internal storage) |
| Plugin API: lists, events, focus, readiness | yes | yes | `cef_list_*` replaces CEF `CefListValue`; foreign or child lists are copied, never double-freed |
| Plugin API: object browsers, URL, DevTools, keys, audio, server events | no | yes | added in API version 2 |
| `cef_ready` | always false | yes | |
| `cef_on_browser_ready` callbacks | not called | yes | called when the page finishes loading |
| `cef_dxreset` | D3D reset | GL reset | via `sampcef_on_gl_reset` |
| Renderer crash recovery | partial | yes | WebView renderer loss recreates the browser with its state |
| Popups (`window.open`) | separate window | same browser | |
| Cache and cookies in the game folder | yes | no | WebView keeps them in app data |
| Logging to `cef_client.log`, `log_level` | yes | yes | also logcat, tag `sampcef` |
| Supported clients | SA:MP 0.3.7 R1/R3, 0.3.DL R1 | GTA:SA 2.10 SA:MP mobile clients | integration example for Buy_2.1-style clients |
| ABIs | x86 | armeabi-v7a, arm64-v8a | arm64 linked with 16 KB pages |

## License

Same as upstream: see [LICENSE](LICENSE).
