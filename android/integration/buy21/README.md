# Встраивание в клиент на базе Buy_2.1 (GTA:SA 2.10)

Пример подключения `samp-cef-android-port` к мобильному клиенту SA:MP, устроенному как
`Buy_2.1_x32x64`: игра `libGame.so`, мультиплеер `libmultiplayer.so` (C++, CMake, хуки через
`CHook` и ShadowHook), Java-активность на `NvEventQueueActivity`.

Пример — это два файла `cpp/cef/CefIntegration.{h,cpp}` и несколько строк в существующих файлах
клиента. Весь браузерный рантайм лежит в библиотеке `libsampcef.so` и Android-модуле
`android/runtime`, клиент линковать с ними не нужно: `CefIntegration.cpp` загружает библиотеку
через `dlopen`. Если её нет, клиент работает как раньше, только без браузеров.

## 1. Сборка рантайма

```sh
android/scripts/build-core.sh
```

Скрипт собирает `libsampcef.so` для `armeabi-v7a` и `arm64-v8a` и кладёт её в
`android/runtime/src/main/jniLibs/`.

## 2. Gradle

`settings.gradle.kts` клиента:

```kotlin
include(":sampcef")
project(":sampcef").projectDir = file("<путь к форку>/android/runtime")
```

`wn/build.gradle`:

```gradle
dependencies {
    implementation project(':sampcef')
}
```

Модуль сам подтягивает `androidx.webkit` и кладёт в APK `libsampcef.so` и `assets/sampcef/bridge.js`.

## 3. C++

1. Скопировать `cpp/cef/` в `wn/src/main/cpp/multiplayer/cef/`. `CMakeLists.txt` клиента собирает
   исходники по маске, так что новые файлы подхватятся сами.
2. Добавить путь к заголовкам рантайма в `include_directories(...)` файла
   `multiplayer/CMakeLists.txt`:

   ```cmake
   <путь к форку>/android/include
   ```

3. `main.cpp`:

   ```cpp
   #include "cef/CefIntegration.h"

   void DoInitStuff()
   {
       if (!bGameInited)
       {
           ...
           SampCefIntegration::Initialize();
           bGameInited = true;
       }
       ...
   }

   void MainLoop()
   {
       ...
       if (pNetGame) {
           pNetGame->Process();
           ...
       }

       SampCefIntegration::Process();
   }
   ```

4. `game/hooks.cpp`, в начале `AND_TouchEvent_hook` после проверки паузы:

   ```cpp
   if (SampCefIntegration::IsInputBlocked())
       return;
   ```

   Пока браузер в фокусе, касания не доходят до игры, ImGui и виджетов клиента.

`CefIntegration.cpp` сам ставит хук на `CObject::Render` (`_ZN7CObject6RenderEv`) и заменяет
текстуру материала объекта на кадр браузера. Если в клиенте этот хук уже включён, ShadowHook
выстроит цепочку из обоих.

## 4. Java

В `NvEventQueueActivity` (или в активности игры, где создаётся `mAndroidUI`):

```java
import com.sampcef.SampCef;

mAndroidUI = (FrameLayout) findViewById(R.id.ui_layout);
SampCef.attach(this, mAndroidUI);

@Override
public void onResume() {
    super.onResume();
    SampCef.onResume();
}

@Override
public void onPause() {
    SampCef.onPause();
    super.onPause();
}

@Override
protected void onDestroy() {
    SampCef.detach();
    super.onDestroy();
}

@Override
public boolean dispatchKeyEvent(KeyEvent event) {
    if (SampCef.dispatchKeyEvent(event)) {
        return true;
    }

    return super.dispatchKeyEvent(event);
}

@Override
public void onBackPressed() {
    if (SampCef.onBackPressed()) {
        return;
    }

    super.onBackPressed();
}

@Override
protected void onActivityResult(int requestCode, int resultCode, Intent data) {
    if (SampCef.onActivityResult(requestCode, resultCode, data)) {
        return;
    }

    super.onActivityResult(requestCode, resultCode, data);
}
```

`SampCef.attach` можно вызывать раньше, чем загрузится игра: рантайм дождётся
`SampCefIntegration::Initialize()`.

## 5. Файлы на устройстве

Каталог игры (`g_pszStorage`, обычно `Android/data/<пакет>/files/`):

```text
cef/
  config.json
  assets/
  plugins/
cef_client.log
```

- `cef/assets/` — локальные страницы для `sampcef://assets/...` и путей вида `ui/index.html`.
  Если файла нет на диске, он ищется в APK по пути `assets/cef/assets/...`.
- `cef/plugins/*.so` — клиентские плагины, грузятся только при `"external_plugins": true` в
  `cef/config.json`. Перед загрузкой они копируются во внутреннюю папку приложения, потому что
  Android не даёт исполнять код с внешнего хранилища. Плагины, собранные в APK под именем
  `libsampcef_plugin_*.so`, грузятся всегда.

## Что берёт пример из клиента

| Данные | Откуда |
| --- | --- |
| Адрес сервера | `pNetGame->m_szHostOrIp`, `pNetGame->m_iPort`; порт CEF = порт SA:MP + 2 |
| Переподключение | переход `GetGameState()` из `GAMESTATE_CONNECTED` в другое состояние |
| Пауза | `pGame->IsGamePaused()` |
| Громкость | `FrontEndMenuManager.m_PrefsSfxVolume` (смещение `0x32`, 0..64) |
| Ввод SA:MP | видимость клавиатуры и диалога `pUI` |
| Слушатель звука | позиция `FindPlayerPed()`, ориентация `TheCamera.m_mCameraMatrix` |
| Объекты | `CObjectPool::GetAt`, `CObject::m_pEntity`, `m_pRwObject` |
