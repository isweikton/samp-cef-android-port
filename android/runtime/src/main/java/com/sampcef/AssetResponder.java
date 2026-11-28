package com.sampcef;

import android.content.res.AssetFileDescriptor;
import android.content.res.AssetManager;
import android.webkit.WebResourceRequest;
import android.webkit.WebResourceResponse;

import java.io.ByteArrayInputStream;
import java.io.File;
import java.io.FileInputStream;
import java.io.FilterInputStream;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.HashMap;
import java.util.Locale;
import java.util.Map;

final class AssetResponder {
    private static final String APK_ASSETS_ROOT = "cef/assets/";

    private AssetResponder() {
    }

    static WebResourceResponse respond(WebResourceRequest request, AssetManager assets, boolean apkFallback) {
        String url = request.getUrl().toString();
        String method = request.getMethod() == null ? "GET" : request.getMethod();

        if (!SampCef.nativeIsAssetUrl(url)) {
            return null;
        }

        String encoded = SampCef.nativeResolveAsset(method, url);
        String[] parts = (encoded == null ? "" : encoded).split("\n", -1);

        if (parts.length < 6) {
            return error(500, "Internal Server Error");
        }

        int status = parseInt(parts[0], 500);
        String reason = parts[1];
        String path = parts[2];
        String relative = parts[3];
        String mime = parts[4];
        String charset = parts[5].isEmpty() ? null : parts[5];
        boolean head = "HEAD".equalsIgnoreCase(method);
        String range = header(request, "Range");

        try {
            if (status == 200 && !path.isEmpty()) {
                File file = new File(path);
                return stream(mime, charset, new FileInputStream(file), file.length(), range, head);
            }

            if (status == 404 && apkFallback && assets != null && !relative.isEmpty()) {
                WebResourceResponse packaged = fromApk(assets, relative, mime, charset, range, head);

                if (packaged != null) {
                    return packaged;
                }
            }
        } catch (IOException exception) {
            return error(500, "Internal Server Error");
        }

        return error(status, reason);
    }

    private static WebResourceResponse fromApk(AssetManager assets, String relative, String mime, String charset,
                                               String range, boolean head) throws IOException {
        String path = APK_ASSETS_ROOT + relative;
        long length = -1;

        try {
            AssetFileDescriptor descriptor = assets.openFd(path);
            length = descriptor.getLength();
            descriptor.close();
        } catch (IOException ignored) {
        }

        InputStream input;

        try {
            input = assets.open(path, AssetManager.ACCESS_STREAMING);
        } catch (IOException missing) {
            return null;
        }

        return stream(mime, charset, input, length, range, head);
    }

    private static WebResourceResponse stream(String mime, String charset, InputStream input, long length,
                                              String range, boolean head) throws IOException {
        Map<String, String> headers = new HashMap<>();
        headers.put("Accept-Ranges", "bytes");

        int status = 200;
        String reason = "OK";
        long start = 0;
        long end = length - 1;

        if (range != null && length > 0) {
            long[] parsed = parseRange(range, length);

            if (parsed == null) {
                input.close();
                Map<String, String> invalid = new HashMap<>();
                invalid.put("Content-Range", "bytes */" + length);
                return new WebResourceResponse("text/plain", "utf-8", 416, "Range Not Satisfiable", invalid,
                        new ByteArrayInputStream(new byte[0]));
            }

            start = parsed[0];
            end = parsed[1];
            status = 206;
            reason = "Partial Content";
            headers.put("Content-Range", "bytes " + start + "-" + end + "/" + length);
        }

        if (length >= 0) {
            headers.put("Content-Length", String.valueOf(Math.max(0, end - start + 1)));
        }

        if (head) {
            input.close();
            return new WebResourceResponse(mime, charset, status, reason, headers, new ByteArrayInputStream(new byte[0]));
        }

        skipFully(input, start);

        InputStream body = status == 206 ? new LimitedInputStream(input, end - start + 1) : input;
        return new WebResourceResponse(mime, charset, status, reason, headers, body);
    }

    static WebResourceResponse error(int status, String reason) {
        if (status < 100 || status > 599 || (status >= 300 && status <= 399)) {
            status = 500;
            reason = "Internal Server Error";
        }

        byte[] body = reason.getBytes(StandardCharsets.UTF_8);
        return new WebResourceResponse("text/plain", "utf-8", status, reason.isEmpty() ? "Error" : reason,
                new HashMap<String, String>(), new ByteArrayInputStream(status == 404 || status == 403 ? new byte[0] : body));
    }

    private static String header(WebResourceRequest request, String name) {
        Map<String, String> headers = request.getRequestHeaders();

        if (headers == null) {
            return null;
        }

        for (Map.Entry<String, String> entry : headers.entrySet()) {
            if (entry.getKey() != null && entry.getKey().equalsIgnoreCase(name)) {
                return entry.getValue();
            }
        }

        return null;
    }

    private static long[] parseRange(String value, long length) {
        String text = value.trim().toLowerCase(Locale.ROOT);

        if (!text.startsWith("bytes=") || text.indexOf(',') != -1) {
            return null;
        }

        String spec = text.substring(6).trim();
        int dash = spec.indexOf('-');

        if (dash < 0) {
            return null;
        }

        String first = spec.substring(0, dash).trim();
        String last = spec.substring(dash + 1).trim();

        try {
            long start;
            long end;

            if (first.isEmpty()) {
                long suffix = Long.parseLong(last);

                if (suffix <= 0) {
                    return null;
                }

                start = Math.max(0, length - suffix);
                end = length - 1;
            } else {
                start = Long.parseLong(first);
                end = last.isEmpty() ? length - 1 : Math.min(Long.parseLong(last), length - 1);
            }

            if (start < 0 || start >= length || end < start) {
                return null;
            }

            return new long[]{start, end};
        } catch (NumberFormatException exception) {
            return null;
        }
    }

    private static void skipFully(InputStream input, long count) throws IOException {
        long remaining = count;

        while (remaining > 0) {
            long skipped = input.skip(remaining);

            if (skipped <= 0) {
                if (input.read() < 0) {
                    throw new IOException("unexpected end of stream");
                }

                skipped = 1;
            }

            remaining -= skipped;
        }
    }

    private static int parseInt(String value, int fallback) {
        try {
            return Integer.parseInt(value.trim());
        } catch (NumberFormatException exception) {
            return fallback;
        }
    }

    private static final class LimitedInputStream extends FilterInputStream {
        private long remaining;

        LimitedInputStream(InputStream input, long limit) {
            super(input);
            remaining = limit;
        }

        @Override
        public int read() throws IOException {
            if (remaining <= 0) {
                return -1;
            }

            int value = super.read();

            if (value >= 0) {
                remaining--;
            }

            return value;
        }

        @Override
        public int read(byte[] buffer, int offset, int count) throws IOException {
            if (remaining <= 0) {
                return -1;
            }

            int read = super.read(buffer, offset, (int) Math.min(count, remaining));

            if (read > 0) {
                remaining -= read;
            }

            return read;
        }

        @Override
        public long skip(long count) throws IOException {
            long skipped = super.skip(Math.min(count, remaining));
            remaining -= Math.max(0, skipped);
            return skipped;
        }

        @Override
        public int available() throws IOException {
            return (int) Math.min(super.available(), remaining);
        }
    }
}
