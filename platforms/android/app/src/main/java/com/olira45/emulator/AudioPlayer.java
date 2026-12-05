package com.olira45.emulator;

import android.media.AudioAttributes;
import android.media.AudioFormat;
import android.media.AudioTrack;

public final class AudioPlayer {
    private final AudioTrack track;

    public AudioPlayer() {
        int minBuf = AudioTrack.getMinBufferSize(44100, AudioFormat.CHANNEL_OUT_STEREO, AudioFormat.ENCODING_PCM_FLOAT);
        track = new AudioTrack.Builder()
            .setAudioAttributes(new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_GAME)
                .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                .build())
            .setAudioFormat(new AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_FLOAT)
                .setSampleRate(44100)
                .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO)
                .build())
            .setBufferSizeInBytes(Math.max(minBuf, 4096 * 4))
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build();
        track.play();
    }

    public void write(float[] samples, int count) {
        if (count > 0) track.write(samples, 0, count, AudioTrack.WRITE_NON_BLOCKING);
    }

    public void release() {
        track.stop();
        track.release();
    }
}
