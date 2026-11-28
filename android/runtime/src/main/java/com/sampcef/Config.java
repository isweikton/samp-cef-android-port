package com.sampcef;

import org.json.JSONObject;

final class Config {
    boolean ignoreCertificateErrors = false;
    boolean pixelPerfectOverlay = false;
    boolean pixelPerfectObjects = true;
    boolean softwareCapture = false;
    boolean remoteDebugging = false;
    int maxObjectFps = 0;
    boolean apkAssets = true;

    static Config parse(String json) {
        Config config = new Config();

        if (json == null) {
            return config;
        }

        try {
            JSONObject object = new JSONObject(json);
            config.ignoreCertificateErrors = object.optBoolean("ignore_certificate_errors", config.ignoreCertificateErrors);
            config.pixelPerfectOverlay = object.optBoolean("pixel_perfect_overlay", config.pixelPerfectOverlay);
            config.pixelPerfectObjects = object.optBoolean("pixel_perfect_objects", config.pixelPerfectObjects);
            config.softwareCapture = "software".equalsIgnoreCase(object.optString("object_capture", "hardware"));
            config.remoteDebugging = object.optBoolean("remote_debugging", config.remoteDebugging);
            config.maxObjectFps = Math.max(0, object.optInt("max_object_fps", config.maxObjectFps));
            config.apkAssets = object.optBoolean("apk_assets", config.apkAssets);
        } catch (Exception ignored) {
        }

        return config;
    }
}
