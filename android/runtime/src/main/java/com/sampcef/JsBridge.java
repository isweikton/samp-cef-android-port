package com.sampcef;

import android.webkit.JavascriptInterface;

final class JsBridge {
    static final int MESSAGE_EMIT = 0;
    static final int MESSAGE_SET_FOCUS = 1;
    static final int MESSAGE_HIDE = 2;

    private final CefBrowser browser;

    JsBridge(CefBrowser browser) {
        this.browser = browser;
    }

    @JavascriptInterface
    public void emit(String json) {
        if (!browser.isDestroyed()) {
            SampCef.nativeOnJsMessage(browser.id, MESSAGE_EMIT, json);
        }
    }

    @JavascriptInterface
    public void setFocus(String json) {
        if (!browser.isDestroyed()) {
            SampCef.nativeOnJsMessage(browser.id, MESSAGE_SET_FOCUS, json);
        }
    }

    @JavascriptInterface
    public void hide(String json) {
        if (!browser.isDestroyed()) {
            SampCef.nativeOnJsMessage(browser.id, MESSAGE_HIDE, json);
        }
    }

    @JavascriptInterface
    public String state() {
        return browser.stateJson();
    }
}
