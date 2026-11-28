package com.sampcef;

import android.annotation.SuppressLint;
import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.PixelFormat;
import android.graphics.PorterDuff;
import android.hardware.HardwareBuffer;
import android.media.Image;
import android.media.ImageReader;
import android.os.Build;
import android.os.Handler;
import android.os.HandlerThread;
import android.os.SystemClock;
import android.view.MotionEvent;
import android.view.Surface;
import android.widget.FrameLayout;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;

@SuppressLint("ViewConstructor")
final class CaptureLayout extends FrameLayout {
    private final int browserId;
    private final HandlerThread readerThread;
    private final Handler readerHandler;
    private final Runnable redraw = this::invalidate;

    private ImageReader reader;
    private Surface surface;
    private Bitmap bitmap;
    private ByteBuffer bitmapBuffer;
    private int width;
    private int height;
    private boolean active;
    private boolean software;
    private boolean redrawPosted;
    private long lastFrameMs;
    private int frameIntervalMs = 16;

    CaptureLayout(Context context, int browserId, boolean software) {
        super(context);
        this.browserId = browserId;
        this.software = software;

        setWillNotDraw(false);
        setClipChildren(false);
        setClipToPadding(false);

        readerThread = new HandlerThread("sampcef-capture-" + browserId);
        readerThread.start();
        readerHandler = new Handler(readerThread.getLooper());
    }

    void setFrameRate(int fps) {
        frameIntervalMs = Math.max(1, 1000 / Math.max(1, fps));
    }

    void configure(int width, int height) {
        if (width <= 0 || height <= 0) {
            return;
        }

        if (width == this.width && height == this.height && (reader != null || bitmap != null)) {
            return;
        }

        releaseTargets();

        this.width = width;
        this.height = height;

        if (!software) {
            try {
                if (Build.VERSION.SDK_INT >= 29) {
                    reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 3,
                            HardwareBuffer.USAGE_GPU_COLOR_OUTPUT | HardwareBuffer.USAGE_CPU_READ_OFTEN);
                } else {
                    reader = ImageReader.newInstance(width, height, PixelFormat.RGBA_8888, 3);
                }

                reader.setOnImageAvailableListener(this::onImageAvailable, readerHandler);
                surface = reader.getSurface();
            } catch (RuntimeException exception) {
                SampCef.log(2, "hardware capture unavailable for browser " + browserId + ": " + exception);
                releaseTargets();
                this.width = width;
                this.height = height;
                software = true;
            }
        }

        if (software) {
            bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            bitmapBuffer = ByteBuffer.allocateDirect(width * height * 4).order(ByteOrder.nativeOrder());
        }

        invalidate();
    }

    void setActive(boolean active) {
        this.active = active;

        if (active) {
            invalidate();
        }
    }

    @Override
    public boolean dispatchTouchEvent(MotionEvent event) {
        return false;
    }

    boolean forwardTouch(MotionEvent event) {
        return super.dispatchTouchEvent(event);
    }

    @Override
    protected void dispatchDraw(Canvas screen) {
        if (!active || width <= 0 || height <= 0) {
            return;
        }

        long now = SystemClock.uptimeMillis();
        long wait = frameIntervalMs - (now - lastFrameMs);

        if (wait > 0) {
            if (!redrawPosted) {
                redrawPosted = true;
                postDelayed(() -> {
                    redrawPosted = false;
                    invalidate();
                }, wait);
            }

            return;
        }

        lastFrameMs = now;

        if (software) {
            drawSoftware();
        } else {
            drawHardware();
        }
    }

    private void drawHardware() {
        Surface target = surface;

        if (target == null || !target.isValid()) {
            return;
        }

        Canvas canvas = null;

        try {
            canvas = target.lockHardwareCanvas();
            canvas.drawColor(0, PorterDuff.Mode.CLEAR);
            super.dispatchDraw(canvas);
        } catch (RuntimeException exception) {
            SampCef.log(2, "hardware capture failed for browser " + browserId + ", using software: " + exception);
            software = true;
            int w = width;
            int h = height;
            width = 0;
            height = 0;
            post(() -> configure(w, h));
        } finally {
            if (canvas != null) {
                try {
                    target.unlockCanvasAndPost(canvas);
                } catch (RuntimeException ignored) {
                }
            }
        }
    }

    private void drawSoftware() {
        if (bitmap == null || bitmapBuffer == null) {
            return;
        }

        Canvas canvas = new Canvas(bitmap);
        canvas.drawColor(0, PorterDuff.Mode.CLEAR);
        super.dispatchDraw(canvas);

        bitmapBuffer.clear();
        bitmap.copyPixelsToBuffer(bitmapBuffer);
        SampCef.nativeOnFrame(browserId, bitmapBuffer, width, height, width * 4, 4);
    }

    private void onImageAvailable(ImageReader source) {
        Image image = null;

        try {
            image = source.acquireLatestImage();

            if (image == null) {
                return;
            }

            Image.Plane plane = image.getPlanes()[0];
            SampCef.nativeOnFrame(browserId, plane.getBuffer(), image.getWidth(), image.getHeight(),
                    plane.getRowStride(), plane.getPixelStride());
        } catch (RuntimeException exception) {
            SampCef.log(2, "cannot read captured frame for browser " + browserId + ": " + exception);
        } finally {
            if (image != null) {
                image.close();
            }
        }
    }

    void scheduleRedraw() {
        removeCallbacks(redraw);
        post(redraw);
    }

    private void releaseTargets() {
        surface = null;

        if (reader != null) {
            ImageReader closing = reader;
            reader = null;
            closing.setOnImageAvailableListener(null, null);
            readerHandler.post(closing::close);
        }

        if (bitmap != null) {
            bitmap.recycle();
            bitmap = null;
        }

        bitmapBuffer = null;
        width = 0;
        height = 0;
    }

    void release() {
        active = false;
        removeCallbacks(redraw);
        releaseTargets();
        readerThread.quitSafely();
    }
}
