package com.olira45.emulator;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Paint;
import android.graphics.Rect;
import android.view.View;

public final class GameScreenView extends View {
    private Bitmap bitmap;
    private final Paint paint = new Paint();
    private final Rect dst = new Rect();
    private final Object lock = new Object();

    public GameScreenView(Context context) {
        super(context);
        paint.setFilterBitmap(false);
        paint.setAntiAlias(false);
        setFocusable(true);
        setFocusableInTouchMode(true);
    }

    public void updateFrame(int width, int height, int[] pixels) {
        synchronized (lock) {
            if (bitmap == null || bitmap.getWidth() != width || bitmap.getHeight() != height) {
                bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888);
            }
            bitmap.setPixels(pixels, 0, width, 0, 0, width, height);
        }
        postInvalidate();
    }

    @Override
    protected void onDraw(Canvas canvas) {
        canvas.drawColor(0xFF14161A);
        synchronized (lock) {
            if (bitmap == null) return;
            float vw = getWidth(), vh = getHeight();
            float bw = bitmap.getWidth(), bh = bitmap.getHeight();
            float scale = Math.min(vw / bw, vh / bh);
            int dw = Math.round(bw * scale), dh = Math.round(bh * scale);
            int left = Math.round((vw - dw) / 2f), top = Math.round((vh - dh) / 2f);
            dst.set(left, top, left + dw, top + dh);
            canvas.drawBitmap(bitmap, null, dst, paint);
        }
    }
}
