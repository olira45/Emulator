package com.olira45.emulator;

public final class NativeBridge {
    static {
        System.loadLibrary("emulator_android");
    }

    public static native int screenWidth();
    public static native int screenHeight();
    public static native boolean loadRom(byte[] rom);
    public static native void setButtons(int mask);
    public static native int stepFrame(int[] pixelsOut, float[] audioOut);
}
