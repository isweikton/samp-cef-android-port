package com.sampcef;

import android.annotation.SuppressLint;
import android.content.Context;
import android.view.MotionEvent;
import android.webkit.WebView;

@SuppressLint("ViewConstructor")
final class CefWebView extends WebView {
    private final CefBrowser browser;

    CefWebView(Context context, CefBrowser browser) {
        super(context);
        this.browser = browser;
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent event) {
        if (!browser.external && !browser.acceptsTouch()) {
            return false;
        }

        return super.dispatchTouchEvent(event);
    }
}
