package com.sampcef;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.app.AlertDialog;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.net.Uri;
import android.os.Handler;
import android.os.Looper;
import android.util.Log;
import android.util.SparseArray;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.ViewGroup;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebView;
import android.widget.FrameLayout;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.util.HashSet;
import java.util.Set;

public final class SampCef {
    private static final String TAG = "sampcef";
    private static final int FILE_CHOOSER_REQUEST = 0x5CEF;

    static {
        System.loadLibrary("sampcef");
    }

    private static final Handler ui = new Handler(Looper.getMainLooper());
    private static final SparseArray<CefBrowser> browsers = new SparseArray<>();
    private static final Set<Integer> gameKeysDown = new HashSet<>();

    private static Activity activity;
    private static RootLayout root;
    private static Config config = new Config();
    private static String script;
    private static ValueCallback<Uri[]> fileCallback;

    private static volatile long focusedId = -1;
    private static volatile boolean inputCorrupted;
    private static volatile boolean gameInputActive;
    private static volatile float masterGain = 1.0f;
    private static volatile boolean masterPaused;
    private static volatile int frameRate = 60;

    private SampCef() {
    }

    public static void attach(Activity activity, ViewGroup container) {
        runOnUi(() -> attachOnUi(activity, container));
    }

    private static void attachOnUi(Activity target, ViewGroup container) {
        if (activity == target && root != null && root.getParent() == container) {
            return;
        }

        if (activity != null) {
            detachOnUi();
        }

        activity = target;
        script = loadScript(target);
        root = new RootLayout(target);
        root.addOnLayoutChangeListener((view, left, top, right, bottom, oldLeft, oldTop, oldRight, oldBottom) -> {
            int width = right - left;

            if (width != oldRight - oldLeft) {
                for (int index = 0; index < browsers.size(); index++) {
                    browsers.valueAt(index).onRootResized(width);
                }
            }
        });

        container.addView(root, new FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));

        File external = target.getExternalFilesDir(null);
        String gameDir = external == null ? null : external.getAbsolutePath();
        String internalDir = target.getFilesDir().getAbsolutePath();
        String nativeDir = target.getApplicationInfo().nativeLibraryDir;

        if (!nativeAttach(gameDir, internalDir, nativeDir)) {
            Log.e(TAG, "native runtime refused to attach");
        }
    }

    public static void detach() {
        runOnUi(SampCef::detachOnUi);
    }

    private static void detachOnUi() {
        nativeDetach();

        for (int index = 0; index < browsers.size(); index++) {
            browsers.valueAt(index).destroy();
        }

        browsers.clear();
        gameKeysDown.clear();
        focusedId = -1;

        if (root != null && root.getParent() instanceof ViewGroup) {
            ((ViewGroup) root.getParent()).removeView(root);
        }

        if (fileCallback != null) {
            fileCallback.onReceiveValue(null);
            fileCallback = null;
        }

        root = null;
        activity = null;
    }

    public static void onResume() {
        runOnUi(() -> {
            for (int index = 0; index < browsers.size(); index++) {
                browsers.valueAt(index).onResume();
            }

            nativeSetWindowActive(true);
        });
    }

    public static void onPause() {
        runOnUi(() -> {
            nativeSetWindowActive(false);
            gameKeysDown.clear();

            for (int index = 0; index < browsers.size(); index++) {
                browsers.valueAt(index).onPause();
            }
        });
    }

    public static boolean isInputBlocked() {
        return focusedId >= 0;
    }

    public static boolean onBackPressed() {
        return isInputBlocked() && !inputCorrupted;
    }

    public static boolean dispatchKeyEvent(KeyEvent event) {
        int action = event.getAction();

        if (activity == null || isSystemKey(event.getKeyCode())
                || (action != KeyEvent.ACTION_DOWN && action != KeyEvent.ACTION_UP)) {
            return false;
        }

        if (inputCorrupted) {
            return false;
        }

        int code = event.getKeyCode();
        CefBrowser focused = focusedBrowser();

        if (focusedId >= 0) {
            if (action == KeyEvent.ACTION_UP && gameKeysDown.remove(code)) {
                return false;
            }

            if (focused != null && !gameInputActive) {
                focused.dispatchKey(event);
            }

            return true;
        }

        if (action == KeyEvent.ACTION_DOWN) {
            gameKeysDown.add(code);
        } else if (action == KeyEvent.ACTION_UP) {
            gameKeysDown.remove(code);
        }

        if (!gameInputActive) {
            for (int index = 0; index < browsers.size(); index++) {
                CefBrowser browser = browsers.valueAt(index);

                if (browser.listensKeys()) {
                    browser.dispatchSyntheticKey(event);
                }
            }
        }

        return false;
    }

    public static boolean onActivityResult(int requestCode, int resultCode, Intent data) {
        if (requestCode != FILE_CHOOSER_REQUEST) {
            return false;
        }

        ValueCallback<Uri[]> callback = fileCallback;
        fileCallback = null;

        if (callback != null) {
            callback.onReceiveValue(WebChromeClient.FileChooserParams.parseResult(resultCode, data));
        }

        return true;
    }

    private static boolean isSystemKey(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_VOLUME_UP:
            case KeyEvent.KEYCODE_VOLUME_DOWN:
            case KeyEvent.KEYCODE_VOLUME_MUTE:
            case KeyEvent.KEYCODE_MUTE:
            case KeyEvent.KEYCODE_POWER:
            case KeyEvent.KEYCODE_HOME:
            case KeyEvent.KEYCODE_APP_SWITCH:
            case KeyEvent.KEYCODE_CAMERA:
            case KeyEvent.KEYCODE_MENU:
            case KeyEvent.KEYCODE_MEDIA_PLAY:
            case KeyEvent.KEYCODE_MEDIA_PAUSE:
            case KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE:
            case KeyEvent.KEYCODE_MEDIA_NEXT:
            case KeyEvent.KEYCODE_MEDIA_PREVIOUS:
            case KeyEvent.KEYCODE_MEDIA_STOP:
            case KeyEvent.KEYCODE_HEADSETHOOK:
                return true;
            default:
                return false;
        }
    }

    static boolean isInputCorrupted() {
        return inputCorrupted;
    }

    static float masterGain() {
        return masterGain;
    }

    static boolean masterPaused() {
        return masterPaused;
    }

    static int objectFrameRate() {
        int fps = Math.max(15, frameRate);
        return config.maxObjectFps > 0 ? Math.min(fps, config.maxObjectFps) : fps;
    }

    static CefBrowser focusedBrowser() {
        long id = focusedId;
        return id >= 0 ? browsers.get((int) id) : null;
    }

    static void log(int level, String message) {
        try {
            nativeLog(level, message);
        } catch (UnsatisfiedLinkError error) {
            Log.println(level <= 1 ? Log.ERROR : level == 2 ? Log.WARN : Log.DEBUG, TAG, message);
        }
    }

    private static void runOnUi(Runnable runnable) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            runnable.run();
        } else {
            ui.post(runnable);
        }
    }

    private static String loadScript(Context context) {
        try (InputStream input = context.getAssets().open("sampcef/bridge.js")) {
            ByteArrayOutputStream output = new ByteArrayOutputStream();
            byte[] buffer = new byte[8192];
            int read;

            while ((read = input.read(buffer)) > 0) {
                output.write(buffer, 0, read);
            }

            return new String(output.toByteArray(), StandardCharsets.UTF_8);
        } catch (IOException exception) {
            Log.e(TAG, "cannot load bridge script", exception);
            return "";
        }
    }

    static boolean showFileChooser(ValueCallback<Uri[]> callback, WebChromeClient.FileChooserParams params) {
        if (activity == null) {
            return false;
        }

        if (fileCallback != null) {
            fileCallback.onReceiveValue(null);
        }

        fileCallback = callback;

        try {
            activity.startActivityForResult(params.createIntent(), FILE_CHOOSER_REQUEST);
            return true;
        } catch (ActivityNotFoundException exception) {
            fileCallback = null;
            return false;
        }
    }

    static void recreateBrowser(CefBrowser old) {
        runOnUi(() -> {
            if (root == null || browsers.get(old.id) != old) {
                return;
            }

            boolean hidden = old.isHidden();
            boolean muted = old.isMuted();
            boolean listen = old.listensKeys();
            boolean devTools = old.devToolsEnabled();
            int width = old.captureWidth();
            int height = old.captureHeight();
            String url = old.currentUrl();

            old.destroy();

            CefBrowser browser = new CefBrowser(activity, root, old.id, old.external, config, script);
            browsers.put(old.id, browser);
            browser.setHidden(hidden);
            browser.setMuted(muted);
            browser.setListenKeys(listen);
            browser.setDevTools(devTools);

            if (old.external && width > 1 && height > 1) {
                browser.resize(width, height);
            }

            browser.setFocused(focusedId == old.id && !inputCorrupted);
            browser.load(url);
        });
    }

    private static void updateDebugging() {
        boolean enabled = config.remoteDebugging;

        for (int index = 0; index < browsers.size() && !enabled; index++) {
            enabled = browsers.valueAt(index).devToolsEnabled();
        }

        WebView.setWebContentsDebuggingEnabled(enabled);
    }

    static void configure(String json) {
        runOnUi(() -> {
            config = Config.parse(json);
            updateDebugging();
        });
    }

    static void createBrowser(int id, String url, boolean hidden, boolean external) {
        runOnUi(() -> {
            if (activity == null || root == null) {
                return;
            }

            CefBrowser existing = browsers.get(id);

            if (existing != null) {
                existing.destroy();
                browsers.remove(id);
            }

            CefBrowser browser = new CefBrowser(activity, root, id, external, config, script);
            browsers.put(id, browser);
            browser.setHidden(hidden);
            browser.setFocused(focusedId == id && !inputCorrupted);
            browser.load(url);
        });
    }

    static void destroyBrowser(int id) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browsers.remove(id);
                browser.destroy();
                updateDebugging();
            }
        });
    }

    static void setHidden(int id, boolean hidden) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.setHidden(hidden);
            }
        });
    }

    static void setMuted(int id, boolean muted) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.setMuted(muted);
            }
        });
    }

    static void setFocusState(long focused, boolean corrupted) {
        focusedId = focused;
        inputCorrupted = corrupted;

        runOnUi(() -> {
            for (int index = 0; index < browsers.size(); index++) {
                CefBrowser browser = browsers.valueAt(index);
                browser.setFocused(browser.id == focusedId && !inputCorrupted);
            }

            if (focusedId < 0) {
                gameKeysDown.clear();
            }
        });
    }

    static void setListenKeys(int id, boolean listen) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.setListenKeys(listen);
            }
        });
    }

    static void emitEventAll(String name, String argumentsJson) {
        runOnUi(() -> {
            for (int index = 0; index < browsers.size(); index++) {
                browsers.valueAt(index).emit(name, argumentsJson);
            }
        });
    }

    static void loadUrl(int id, String url) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.load(url);
            }
        });
    }

    static void setDevTools(int id, boolean enabled) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.setDevTools(enabled);
                updateDebugging();
            }
        });
    }

    static void resizeBrowser(int id, int width, int height) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.resize(width, height);
            }
        });
    }

    static void setSpatialAudio(int id, String json) {
        runOnUi(() -> {
            CefBrowser browser = browsers.get(id);

            if (browser != null) {
                browser.setSpatial(json);
            }
        });
    }

    static void setMasterAudio(float gain, boolean paused) {
        masterGain = gain;
        masterPaused = paused;

        runOnUi(() -> {
            for (int index = 0; index < browsers.size(); index++) {
                browsers.valueAt(index).pushMasterAudio(masterGain, masterPaused);
            }
        });
    }

    static void setFrameRate(int fps) {
        frameRate = fps;

        runOnUi(() -> {
            int objectFps = objectFrameRate();

            for (int index = 0; index < browsers.size(); index++) {
                browsers.valueAt(index).setFrameRate(objectFps);
            }
        });
    }

    static void setGameInputActive(boolean active) {
        gameInputActive = active;
    }

    static void showError(String title, String message) {
        runOnUi(() -> {
            if (activity == null || activity.isFinishing()) {
                return;
            }

            new AlertDialog.Builder(activity)
                    .setTitle(title)
                    .setMessage(message)
                    .setPositiveButton(android.R.string.ok, null)
                    .show();
        });
    }

    @SuppressLint("ViewConstructor")
    private static final class RootLayout extends FrameLayout {
        RootLayout(Context context) {
            super(context);
            setClipChildren(false);
            setMotionEventSplittingEnabled(false);
        }

        @Override
        public boolean dispatchTouchEvent(MotionEvent event) {
            if (focusedId < 0 || inputCorrupted) {
                return super.dispatchTouchEvent(event);
            }

            CefBrowser focused = focusedBrowser();

            if (focused != null && focused.external) {
                return focused.dispatchExternalTouch(event);
            }

            super.dispatchTouchEvent(event);
            return true;
        }
    }

    static native boolean nativeAttach(String gameDir, String internalDir, String nativeLibDir);

    static native void nativeDetach();

    static native void nativeOnPageStarted(int id);

    static native void nativeOnPageFinished(int id, int statusCode);

    static native void nativeOnJsMessage(int id, int kind, String json);

    static native void nativeOnFrame(int id, ByteBuffer buffer, int width, int height, int rowStride, int pixelStride);

    static native String nativeResolveUrl(String url);

    static native boolean nativeIsAssetUrl(String url);

    static native String nativeResolveAsset(String method, String url);

    static native void nativeSetWindowActive(boolean active);

    static native void nativeLog(int level, String message);
}
