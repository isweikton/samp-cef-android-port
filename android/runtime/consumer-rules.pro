-keep class com.sampcef.** { *; }
-keepclassmembers class com.sampcef.JsBridge {
    @android.webkit.JavascriptInterface <methods>;
}
