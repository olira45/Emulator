package com.olira45.emulator;

import android.app.Activity;
import android.app.UiModeManager;
import android.content.Intent;
import android.content.res.Configuration;
import android.graphics.Color;
import android.os.Bundle;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.widget.Button;
import android.widget.GridLayout;
import android.widget.LinearLayout;
import android.widget.Space;
import android.widget.Toast;
import java.io.ByteArrayOutputStream;
import java.io.InputStream;

public final class MainActivity extends Activity {
    private static final int REQ_ROM = 1;
    private final InputHelper input = new InputHelper();
    private GameScreenView screenView;
    private Button openBtn;
    private volatile boolean running, romLoaded;
    private Thread emuThread;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        root.setBackgroundColor(0xFF14161A);

        LinearLayout bar = new LinearLayout(this);
        bar.setGravity(Gravity.CENTER);
        bar.setPadding(dp(8), dp(8), dp(8), dp(8));
        Button demoBtn = actionBtn("Demo", 0xFF2B6CB0);
        openBtn = actionBtn("Open .gb / .gbc / .nes", 0xFF2F855A);
        demoBtn.setOnClickListener(v -> startRom(buildDemoRom(), "Sprite Demo"));
        openBtn.setOnClickListener(v -> pickRom());
        bar.addView(demoBtn);
        bar.addView(openBtn);
        root.addView(bar);

        screenView = new GameScreenView(this);
        screenView.setOnClickListener(v -> screenView.requestFocus());
        root.addView(screenView, new LinearLayout.LayoutParams(-1, 0, 1f));

        UiModeManager ui = (UiModeManager) getSystemService(UI_MODE_SERVICE);
        if (ui == null || ui.getCurrentModeType() != Configuration.UI_MODE_TYPE_TELEVISION) {
            root.addView(buildTouchPad());
        }
        setContentView(root);
    }

    private LinearLayout buildTouchPad() {
        LinearLayout pad = new LinearLayout(this);
        pad.setGravity(Gravity.CENTER_VERTICAL);
        pad.setBackgroundColor(0xFF1E242B);
        pad.setPadding(dp(10), dp(10), dp(10), dp(10));
        GridLayout dpad = new GridLayout(this);
        dpad.setColumnCount(3);
        dpad.addView(new Space(this)); dpad.addView(padBtn("▲", 2, 0xFF3A3F4B, 42)); dpad.addView(new Space(this));
        dpad.addView(padBtn("◀", 1, 0xFF3A3F4B, 42)); dpad.addView(padBtn("▼", 3, 0xFF3A3F4B, 42)); dpad.addView(padBtn("▶", 0, 0xFF3A3F4B, 42));
        pad.addView(dpad);
        pad.addView(new Space(this), new LinearLayout.LayoutParams(0, 1, 1f));
        pad.addView(padBtn("SEL", 6, 0xFF4A5160, 48));
        pad.addView(padBtn("STR", 7, 0xFF4A5160, 48));
        pad.addView(new Space(this), new LinearLayout.LayoutParams(0, 1, 1f));
        pad.addView(padBtn("B", 5, 0xFF9B2C5E, 52));
        pad.addView(padBtn("A", 4, 0xFF9B2C5E, 52));
        return pad;
    }

    private Button actionBtn(String text, int bg) {
        Button b = new Button(this);
        b.setText(text);
        b.setTextColor(Color.WHITE);
        b.setBackgroundColor(bg);
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, -2);
        lp.setMargins(dp(6), 0, dp(6), 0);
        b.setLayoutParams(lp);
        return b;
    }

    private Button padBtn(String text, int bit, int bg, int sizeDp) {
        Button b = new Button(this);
        b.setText(text);
        b.setTextColor(Color.WHITE);
        b.setBackgroundColor(bg);
        b.setPadding(0, 0, 0, 0);
        GridLayout.LayoutParams lp = new GridLayout.LayoutParams();
        lp.width = dp(sizeDp); lp.height = dp(44);
        lp.setMargins(dp(2), dp(2), dp(2), dp(2));
        b.setLayoutParams(lp);
        b.setOnTouchListener((v, e) -> {
            int a = e.getActionMasked();
            if (a == MotionEvent.ACTION_DOWN || a == MotionEvent.ACTION_POINTER_DOWN) input.setTouchBit(bit, true);
            else if (a == MotionEvent.ACTION_UP || a == MotionEvent.ACTION_CANCEL || a == MotionEvent.ACTION_POINTER_UP) input.setTouchBit(bit, false);
            return true;
        });
        return b;
    }

    private int dp(int v) { return Math.round(v * getResources().getDisplayMetrics().density); }

    private void pickRom() {
        startActivityForResult(new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE).setType("*/*"), REQ_ROM);
    }

    @Override
    protected void onActivityResult(int req, int res, Intent data) {
        if (req == REQ_ROM && res == RESULT_OK && data != null && data.getData() != null) {
            try (InputStream in = getContentResolver().openInputStream(data.getData())) {
                ByteArrayOutputStream out = new ByteArrayOutputStream();
                byte[] buf = new byte[8192];
                for (int n; (n = in.read(buf)) > 0;) out.write(buf, 0, n);
                startRom(out.toByteArray(), "Game");
            } catch (Exception ex) {
                Toast.makeText(this, "Failed to read file", Toast.LENGTH_SHORT).show();
            }
        }
    }

    private void startRom(byte[] bytes, String label) {
        stopLoop();
        if (!NativeBridge.loadRom(bytes)) {
            Toast.makeText(this, "Invalid Game Boy ROM", Toast.LENGTH_SHORT).show();
            return;
        }
        romLoaded = true;
        screenView.requestFocus();
        startLoop();
        Toast.makeText(this, "Playing: " + label, Toast.LENGTH_SHORT).show();
    }

    private void startLoop() {
        if (running) return;
        running = true;
        emuThread = new Thread(() -> {
            int w = NativeBridge.screenWidth(), h = NativeBridge.screenHeight();
            int[] pixels = new int[w * h];
            float[] audio = new float[4096];
            AudioPlayer player = new AudioPlayer();
            long next = System.nanoTime();
            try {
                while (running) {
                    int n = NativeBridge.stepFrame(pixels, audio);
                    screenView.updateFrame(w, h, pixels);
                    player.write(audio, n);
                    next += 16_666_667L;
                    long waitMs = (next - System.nanoTime()) / 1_000_000L;
                    if (waitMs > 1) Thread.sleep(waitMs);
                    else if (waitMs < -50) next = System.nanoTime();
                }
            } catch (InterruptedException ignored) {
            } finally {
                player.release();
            }
        });
        emuThread.start();
    }

    private void stopLoop() {
        running = false;
        if (emuThread != null) {
            try { emuThread.join(300); } catch (InterruptedException ignored) {}
            emuThread = null;
        }
    }

    @Override protected void onResume() { super.onResume(); if (romLoaded) startLoop(); }
    @Override protected void onPause() { super.onPause(); stopLoop(); }

    @Override
    public boolean dispatchKeyEvent(KeyEvent e) {
        if (screenView.hasFocus() && (e.getKeyCode() == KeyEvent.KEYCODE_BACK || e.getKeyCode() == KeyEvent.KEYCODE_BUTTON_L1)) {
            if (e.getAction() == KeyEvent.ACTION_UP) openBtn.requestFocus();
            return true;
        }
        if (screenView.hasFocus() && e.getRepeatCount() == 0 && (e.getAction() == KeyEvent.ACTION_DOWN || e.getAction() == KeyEvent.ACTION_UP)) {
            if (input.onKey(e.getKeyCode(), e.getAction() == KeyEvent.ACTION_DOWN)) return true;
        }
        return super.dispatchKeyEvent(e);
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent e) {
        return (screenView.hasFocus() && input.onMotion(e)) || super.onGenericMotionEvent(e);
    }

    private static byte[] buildDemoRom() {
        byte[] rom = new byte[0x8000];
        rom[0x0134] = 'D'; rom[0x0135] = 'E'; rom[0x0136] = 'M'; rom[0x0137] = 'O';
        rom[0x0101] = (byte) 0xC3; rom[0x0102] = 0x50; rom[0x0103] = 0x01;
        int[] code = {
            0x3E,0xE4,0xE0,0x47,0xE0,0x48,0x3E,0x93,0xE0,0x40,0x21,0x10,0x80,0x06,0x08,0x36,0xFF,0x23,0x36,0x81,
            0x23,0x05,0x20,0xF7,0x21,0x00,0xFE,0x36,0x50,0x23,0x36,0x54,0x23,0x36,0x01,0x23,0x36,0x00,0xF0,0x44,
            0xFE,0x90,0x20,0xFA,0x3E,0x20,0xE0,0x00,0xF0,0x00,0x47,0x21,0x01,0xFE,0xCB,0x40,0x20,0x01,0x34,0xCB,
            0x48,0x20,0x01,0x35,0x2B,0xCB,0x50,0x20,0x01,0x35,0xCB,0x58,0x20,0x01,0x34,0x18,0xD9
        };
        for (int i = 0; i < code.length; i++) rom[0x0150 + i] = (byte) code[i];
        return rom;
    }
}
