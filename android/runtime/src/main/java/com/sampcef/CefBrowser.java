package com.sampcef;

import android.Manifest;
import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.pm.PackageManager;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.net.Uri;
import android.net.http.SslError;
import android.os.Build;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.inputmethod.InputMethodManager;
import android.webkit.ConsoleMessage;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.SslErrorHandler;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceError;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;

import androidx.webkit.WebViewCompat;
import androidx.webkit.WebViewFeature;

import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.Collections;
import java.util.List;
import java.util.Locale;

final class CefBrowser {
    final int id;
    final boolean external;

    private final Activity activity;
    private final ViewGroup root;
    private final Config config;
    private final String script;
    private final CefWebView webView;
    private final CaptureLayout capture;
    private final boolean documentStartScript;
    private final JSONObject state = new JSONObject();

    private volatile boolean destroyed;
    private boolean hidden;
    private boolean muted;
    private boolean listenKeys;
    private boolean focused;
    private boolean devTools;
    private int width = 1;
    private int height = 1;
    private int pendingStatus = 200;
    private String currentUrl = "about:blank";

    CefBrowser(Activity activity, ViewGroup root, int id, boolean external, Config config, String script) {
        this.activity = activity;
        this.root = root;
        this.id = id;
        this.external = external;
        this.config = config;
        this.script = script;

        webView = new CefWebView(activity, this);
        configureWebView();

        documentStartScript = installDocumentStartScript();

        synchronized (state) {
            putState("external", external);
            putState("pixelPerfect", external ? config.pixelPerfectObjects : config.pixelPerfectOverlay);
            putState("viewportWidth", external ? width : Math.max(root.getWidth(),
                    activity.getWindow().getDecorView().getWidth()));
            putState("gain", SampCef.masterGain());
            putState("paused", SampCef.masterPaused());
            putState("muted", false);
        }

        if (external) {
            capture = new CaptureLayout(activity, id, config.softwareCapture);
            capture.setFrameRate(SampCef.objectFrameRate());
            capture.addView(webView, new FrameLayout.LayoutParams(width, height));
            root.addView(capture, 0, new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        } else {
            capture = null;
            root.addView(webView, new FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        }

        setFocused(false);
    }

    @SuppressLint({"SetJavaScriptEnabled", "AddJavascriptInterface"})
    private void configureWebView() {
        WebSettings settings = webView.getSettings();
        settings.setJavaScriptEnabled(true);
        settings.setDomStorageEnabled(true);
        settings.setDatabaseEnabled(true);
        settings.setMediaPlaybackRequiresUserGesture(false);
        settings.setAllowFileAccess(false);
        settings.setAllowContentAccess(false);
        settings.setMixedContentMode(WebSettings.MIXED_CONTENT_COMPATIBILITY_MODE);
        settings.setUseWideViewPort(true);
        settings.setLoadWithOverviewMode(true);
        settings.setSupportZoom(false);
        settings.setBuiltInZoomControls(false);
        settings.setDisplayZoomControls(false);
        settings.setTextZoom(100);
        settings.setLayoutAlgorithm(WebSettings.LayoutAlgorithm.NORMAL);
        settings.setSupportMultipleWindows(false);
        settings.setJavaScriptCanOpenWindowsAutomatically(false);
        settings.setLoadsImagesAutomatically(true);

        webView.setBackgroundColor(Color.TRANSPARENT);
        webView.setVerticalScrollBarEnabled(false);
        webView.setHorizontalScrollBarEnabled(false);
        webView.setOverScrollMode(View.OVER_SCROLL_NEVER);
        webView.setHapticFeedbackEnabled(false);
        webView.setOnLongClickListener(view -> {
            WebView.HitTestResult result = webView.getHitTestResult();
            return result == null || result.getType() != WebView.HitTestResult.EDIT_TEXT_TYPE;
        });

        webView.addJavascriptInterface(new JsBridge(this), "__sampcefNative");
        webView.setWebViewClient(new Client());
        webView.setWebChromeClient(new Chrome());
    }

    private boolean installDocumentStartScript() {
        if (!WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT)) {
            return false;
        }

        try {
            WebViewCompat.addDocumentStartJavaScript(webView, script, Collections.singleton("*"));
            return true;
        } catch (RuntimeException exception) {
            SampCef.log(2, "document start script unavailable: " + exception);
            return false;
        }
    }

    private void putState(String key, Object value) {
        try {
            state.put(key, value);
        } catch (JSONException ignored) {
        }
    }

    String stateJson() {
        synchronized (state) {
            return state.toString();
        }
    }

    boolean isDestroyed() {
        return destroyed;
    }

    boolean isHidden() {
        return hidden;
    }

    boolean listensKeys() {
        return listenKeys;
    }

    void load(String url) {
        if (destroyed) {
            return;
        }

        currentUrl = url == null || url.isEmpty() ? "about:blank" : url;
        webView.loadUrl(currentUrl);
    }

    String currentUrl() {
        return currentUrl;
    }

    void setHidden(boolean hidden) {
        if (destroyed) {
            return;
        }

        this.hidden = hidden;
        webView.setVisibility(hidden ? View.INVISIBLE : View.VISIBLE);

        if (capture != null) {
            capture.setActive(!hidden && width > 1 && height > 1);
        }

        if (hidden && focused) {
            hideKeyboard();
        }
    }

    void setMuted(boolean muted) {
        this.muted = muted;
        pushState("muted", muted);
    }

    boolean isMuted() {
        return muted;
    }

    void setListenKeys(boolean listen) {
        listenKeys = listen;
    }

    void setDevTools(boolean enabled) {
        devTools = enabled;
    }

    boolean devToolsEnabled() {
        return devTools;
    }

    void setFocused(boolean focused) {
        if (destroyed) {
            return;
        }

        this.focused = focused;
        webView.setFocusable(focused);
        webView.setFocusableInTouchMode(focused);

        if (focused) {
            if (!external) {
                webView.bringToFront();
            }

            webView.requestFocus(View.FOCUS_DOWN);
        } else {
            if (webView.hasFocus()) {
                hideKeyboard();
            }

            webView.clearFocus();
        }
    }

    boolean isFocused() {
        return focused;
    }

    boolean acceptsTouch() {
        return focused && !hidden && !external && !SampCef.isInputCorrupted();
    }

    private void hideKeyboard() {
        InputMethodManager manager = (InputMethodManager) activity.getSystemService(Activity.INPUT_METHOD_SERVICE);

        if (manager != null) {
            manager.hideSoftInputFromWindow(webView.getWindowToken(), 0);
        }
    }

    void resize(int width, int height) {
        if (destroyed || !external || width <= 0 || height <= 0) {
            return;
        }

        this.width = width;
        this.height = height;

        ViewGroup.LayoutParams params = webView.getLayoutParams();
        params.width = width;
        params.height = height;
        webView.setLayoutParams(params);

        capture.configure(width, height);
        capture.setActive(!hidden);
        pushState("viewportWidth", width);
    }

    int captureWidth() {
        return width;
    }

    int captureHeight() {
        return height;
    }

    void onRootResized(int rootWidth) {
        if (!external && rootWidth > 0) {
            pushState("viewportWidth", rootWidth);
        }
    }

    void setFrameRate(int fps) {
        if (capture != null) {
            capture.setFrameRate(fps);
        }
    }

    void pushState(String key, Object value) {
        try {
            JSONObject partial = new JSONObject();
            partial.put(key, value);
            pushState(partial);
        } catch (JSONException ignored) {
        }
    }

    void pushState(JSONObject partial) {
        synchronized (state) {
            java.util.Iterator<String> keys = partial.keys();

            while (keys.hasNext()) {
                String key = keys.next();
                putState(key, partial.opt(key));
            }
        }

        evaluate("window.__sampcefState&&window.__sampcefState(" + partial + ")");
    }

    void pushMasterAudio(float gain, boolean paused) {
        try {
            JSONObject partial = new JSONObject();
            partial.put("gain", (double) gain);
            partial.put("paused", paused);
            pushState(partial);
        } catch (JSONException ignored) {
        }
    }

    void setSpatial(String json) {
        try {
            pushState("spatial", new JSONObject(json));
        } catch (JSONException exception) {
            SampCef.log(2, "invalid spatial audio payload: " + exception);
        }
    }

    void emit(String name, String argumentsJson) {
        evaluate("window.__sampcefDispatch&&window.__sampcefDispatch(" + JSONObject.quote(name) + ","
                + JSONObject.quote(argumentsJson) + ")");
    }

    private void evaluate(String code) {
        if (!destroyed) {
            webView.evaluateJavascript(code, null);
        }
    }

    void dispatchKey(KeyEvent event) {
        if (destroyed) {
            return;
        }

        if (event.getKeyCode() == KeyEvent.KEYCODE_BACK) {
            dispatchSyntheticKey(event);
            return;
        }

        webView.dispatchKeyEvent(event);
    }

    void dispatchSyntheticKey(KeyEvent event) {
        if (destroyed) {
            return;
        }

        KeyMap.Key key = KeyMap.map(event);

        if (key == null) {
            return;
        }

        List<String> types = new ArrayList<>();

        if (event.getAction() == KeyEvent.ACTION_DOWN) {
            types.add("keydown");

            if (KeyMap.isPrintable(key) && !event.isCtrlPressed() && !event.isAltPressed()) {
                types.add("keypress");
            }
        } else if (event.getAction() == KeyEvent.ACTION_UP) {
            types.add("keyup");
        }

        for (String type : types) {
            String payload = KeyMap.payload(event, key, type);

            if (payload != null) {
                evaluate("window.__sampcefKey&&window.__sampcefKey(" + payload + ")");
            }
        }
    }

    boolean dispatchExternalTouch(MotionEvent event) {
        if (destroyed || capture == null || hidden) {
            return true;
        }

        capture.forwardTouch(event);
        return true;
    }

    void onPause() {
        if (!destroyed) {
            webView.onPause();
        }
    }

    void onResume() {
        if (!destroyed) {
            webView.onResume();
        }
    }

    void destroy() {
        if (destroyed) {
            return;
        }

        destroyed = true;

        if (focused) {
            hideKeyboard();
        }

        webView.stopLoading();
        webView.setWebChromeClient(null);
        webView.setWebViewClient(new WebViewClient());
        webView.removeJavascriptInterface("__sampcefNative");

        if (capture != null) {
            capture.release();
            capture.removeView(webView);
            root.removeView(capture);
        } else {
            root.removeView(webView);
        }

        webView.destroy();
    }

    private static boolean isAllowedScheme(String scheme) {
        if (scheme == null) {
            return true;
        }

        switch (scheme.toLowerCase(Locale.ROOT)) {
            case "http":
            case "https":
            case "data":
            case "about":
            case "blob":
            case "javascript":
                return true;
            default:
                return false;
        }
    }

    private final class Client extends WebViewClient {
        @Override
        public void onPageStarted(WebView view, String url, Bitmap favicon) {
            if (destroyed) {
                return;
            }

            pendingStatus = url != null && url.startsWith("about:") ? 0 : 200;
            currentUrl = url == null ? currentUrl : url;

            if (!documentStartScript) {
                view.evaluateJavascript(script, null);
            }

            SampCef.nativeOnPageStarted(id);
        }

        @Override
        public void onPageFinished(WebView view, String url) {
            if (destroyed) {
                return;
            }

            if (!documentStartScript) {
                view.evaluateJavascript(script, null);
            }

            SampCef.nativeOnPageFinished(id, pendingStatus);
        }

        @Override
        public void onReceivedHttpError(WebView view, WebResourceRequest request, WebResourceResponse response) {
            if (request.isForMainFrame()) {
                pendingStatus = response.getStatusCode();
            }
        }

        @Override
        public void onReceivedError(WebView view, WebResourceRequest request, WebResourceError error) {
            if (request.isForMainFrame()) {
                pendingStatus = 0;
                SampCef.log(2, "browser " + id + " failed to load " + request.getUrl() + ": " + error.getDescription());
            }
        }

        @Override
        public void onReceivedSslError(WebView view, SslErrorHandler handler, SslError error) {
            if (config.ignoreCertificateErrors) {
                handler.proceed();
            } else {
                handler.cancel();
            }
        }

        @Override
        public WebResourceResponse shouldInterceptRequest(WebView view, WebResourceRequest request) {
            return AssetResponder.respond(request, activity.getAssets(), config.apkAssets);
        }

        @Override
        public boolean shouldOverrideUrlLoading(WebView view, WebResourceRequest request) {
            Uri uri = request.getUrl();
            String scheme = uri.getScheme();
            String url = uri.toString();

            if ("sampcef".equalsIgnoreCase(scheme) || "file".equalsIgnoreCase(scheme)) {
                String resolved = SampCef.nativeResolveUrl(url);

                if (resolved != null && !resolved.equals(url)) {
                    view.loadUrl(resolved);
                }

                return true;
            }

            return !isAllowedScheme(scheme);
        }

        @Override
        public boolean onRenderProcessGone(WebView view, RenderProcessGoneDetail detail) {
            SampCef.log(1, "renderer of browser " + id + " is gone, recreating");
            SampCef.recreateBrowser(CefBrowser.this);
            return true;
        }
    }

    private final class Chrome extends WebChromeClient {
        @Override
        public void onPermissionRequest(PermissionRequest request) {
            List<String> granted = new ArrayList<>();

            for (String resource : request.getResources()) {
                if (PermissionRequest.RESOURCE_AUDIO_CAPTURE.equals(resource)
                        && hasPermission(Manifest.permission.RECORD_AUDIO)) {
                    granted.add(resource);
                } else if (PermissionRequest.RESOURCE_VIDEO_CAPTURE.equals(resource)
                        && hasPermission(Manifest.permission.CAMERA)) {
                    granted.add(resource);
                } else if (PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID.equals(resource)) {
                    granted.add(resource);
                }
            }

            if (granted.isEmpty()) {
                request.deny();
            } else {
                request.grant(granted.toArray(new String[0]));
            }
        }

        private boolean hasPermission(String permission) {
            return Build.VERSION.SDK_INT < 23
                    || activity.checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
        }

        @Override
        public boolean onConsoleMessage(ConsoleMessage message) {
            int level;

            switch (message.messageLevel()) {
                case ERROR:
                    level = 1;
                    break;
                case WARNING:
                    level = 2;
                    break;
                default:
                    level = 4;
                    break;
            }

            SampCef.log(level, "browser " + id + " console: " + message.message() + " (" + message.sourceId()
                    + ":" + message.lineNumber() + ")");
            return true;
        }

        @Override
        public Bitmap getDefaultVideoPoster() {
            return Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888);
        }

        @Override
        public boolean onShowFileChooser(WebView view, ValueCallback<Uri[]> callback, FileChooserParams params) {
            return SampCef.showFileChooser(callback, params);
        }

        @Override
        public void onShowCustomView(View view, CustomViewCallback callback) {
            callback.onCustomViewHidden();
        }
    }
}
