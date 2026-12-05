package com.olira45.emulator;

import android.view.InputDevice;
import android.view.KeyEvent;
import android.view.MotionEvent;

public final class InputHelper {
    private int touchMask;
    private int keyMask;
    private int axisMask;

    private void sync() {
        NativeBridge.setButtons(touchMask | keyMask | axisMask);
    }

    public void setTouchBit(int bit, boolean pressed) {
        if (pressed) touchMask |= (1 << bit);
        else touchMask &= ~(1 << bit);
        sync();
    }

    public boolean onKey(int keyCode, boolean pressed) {
        int bit = mapKey(keyCode);
        if (bit < 0) return false;
        if (pressed) keyMask |= (1 << bit);
        else keyMask &= ~(1 << bit);
        sync();
        return true;
    }

    public boolean onMotion(MotionEvent e) {
        if ((e.getSource() & InputDevice.SOURCE_JOYSTICK) == 0) return false;
        float x = e.getAxisValue(MotionEvent.AXIS_HAT_X);
        float y = e.getAxisValue(MotionEvent.AXIS_HAT_Y);
        if (Math.abs(x) < 0.2f) x = e.getAxisValue(MotionEvent.AXIS_X);
        if (Math.abs(y) < 0.2f) y = e.getAxisValue(MotionEvent.AXIS_Y);

        int m = 0;
        if (x > 0.5f) m |= 1 << 0;
        if (x < -0.5f) m |= 1 << 1;
        if (y < -0.5f) m |= 1 << 2;
        if (y > 0.5f) m |= 1 << 3;
        axisMask = m;
        sync();
        return true;
    }

    private static int mapKey(int code) {
        switch (code) {
            case KeyEvent.KEYCODE_DPAD_RIGHT: return 0;
            case KeyEvent.KEYCODE_DPAD_LEFT: return 1;
            case KeyEvent.KEYCODE_DPAD_UP: return 2;
            case KeyEvent.KEYCODE_DPAD_DOWN: return 3;
            case KeyEvent.KEYCODE_BUTTON_A:
            case KeyEvent.KEYCODE_X:
            case KeyEvent.KEYCODE_DPAD_CENTER: return 4;
            case KeyEvent.KEYCODE_BUTTON_B:
            case KeyEvent.KEYCODE_BUTTON_X:
            case KeyEvent.KEYCODE_Z: return 5;
            case KeyEvent.KEYCODE_BUTTON_SELECT:
            case KeyEvent.KEYCODE_SHIFT_LEFT:
            case KeyEvent.KEYCODE_SHIFT_RIGHT: return 6;
            case KeyEvent.KEYCODE_BUTTON_START:
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_SPACE: return 7;
            default: return -1;
        }
    }
}
