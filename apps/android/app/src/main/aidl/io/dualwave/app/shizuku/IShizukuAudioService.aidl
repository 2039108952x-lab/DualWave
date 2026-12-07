package io.dualwave.app.shizuku;

interface IShizukuAudioService {
    void destroy() = 16777114;
    boolean startCapture(int sampleRate, int channels) = 1;
    void stopCapture() = 2;
    /** Reads up to one 10ms chunk of interleaved float32 PCM from REMOTE_SUBMIX. */
    float[] readChunk() = 3;
    boolean isRunning() = 4;
}
