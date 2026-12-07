// Low-latency Oboe (AAudio) Hub player + Rust FFI JNI bridge (zero JVM GC on audio callback).
// Licensed under AGPL-3.0-or-later.

#include <jni.h>
#include <android/log.h>
#include <oboe/Oboe.h>
#include <atomic>
#include <memory>
#include <mutex>
#include <string>

#include "dualwave_ffi.h"

#define LOG_TAG "DualWaveJNI"
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)

namespace {

class OboeHubPlayer : public oboe::AudioStreamDataCallback,
                      public oboe::AudioStreamErrorCallback {
public:
    explicit OboeHubPlayer(DualWaveEngineHandle* handle) : handle_(handle) {}

    ~OboeHubPlayer() override {
        stop();
    }

    bool start() {
        std::lock_guard<std::mutex> lock(mutex_);
        if (running_.load()) return true;

        oboe::AudioStreamBuilder builder;
        builder.setDirection(oboe::Direction::Output)
            ->setPerformanceMode(oboe::PerformanceMode::LowLatency)
            ->setSharingMode(oboe::SharingMode::Shared)
            ->setFormat(oboe::AudioFormat::Float)
            ->setChannelCount(oboe::ChannelCount::Stereo)
            ->setSampleRate(48000)
            ->setUsage(oboe::Usage::Media)
            ->setContentType(oboe::ContentType::Music)
            ->setDataCallback(this)
            ->setErrorCallback(this);

        oboe::Result r = builder.openStream(stream_);
        if (r != oboe::Result::OK || !stream_) {
            LOGE("Oboe openStream failed: %s", oboe::convertToText(r));
            return false;
        }
        // Keep buffer tight (2 bursts) for minimal wireless/USB latency
        stream_->setBufferSizeInFrames(stream_->getFramesPerBurst() * 2);
        r = stream_->requestStart();
        if (r != oboe::Result::OK) {
            LOGE("Oboe requestStart failed: %s", oboe::convertToText(r));
            stream_->close();
            stream_.reset();
            return false;
        }
        running_.store(true);
        LOGI("Oboe LowLatency Hub stream started @ %d Hz, burst=%d",
             stream_->getSampleRate(), stream_->getFramesPerBurst());
        return true;
    }

    void stop() {
        std::lock_guard<std::mutex> lock(mutex_);
        running_.store(false);
        if (stream_) {
            stream_->requestStop();
            stream_->close();
            stream_.reset();
        }
    }

    oboe::DataCallbackResult onAudioReady(
        oboe::AudioStream* /*audioStream*/,
        void* audioData,
        int32_t numFrames
    ) override {
        auto* out = static_cast<float*>(audioData);
        if (handle_ && numFrames > 0) {
            dw_audio_process_hub_output(handle_, out, static_cast<uint32_t>(numFrames));
        } else if (numFrames > 0) {
            std::fill_n(out, static_cast<size_t>(numFrames) * 2, 0.0f);
        }
        return oboe::DataCallbackResult::Continue;
    }

    void onErrorAfterClose(oboe::AudioStream* /*stream*/, oboe::Result error) override {
        LOGE("Oboe stream error after close (%s), reopening...", oboe::convertToText(error));
        if (running_.load()) {
            running_.store(false);
            start();
        }
    }

private:
    DualWaveEngineHandle* handle_;
    std::mutex mutex_;
    std::shared_ptr<oboe::AudioStream> stream_;
    std::atomic<bool> running_{false};
};

struct NativeContext {
    DualWaveEngineHandle* engine{nullptr};
    std::unique_ptr<OboeHubPlayer> player;
};

} // namespace

extern "C" {

JNIEXPORT jlong JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativeCreate(
    JNIEnv* env,
    jobject /*thiz*/,
    jstring jName,
    jstring jDataDir
) {
    const char* name = env->GetStringUTFChars(jName, nullptr);
    const char* dir = env->GetStringUTFChars(jDataDir, nullptr);
    DualWaveEngineHandle* engine = dw_engine_create(name, dir);
    env->ReleaseStringUTFChars(jName, name);
    env->ReleaseStringUTFChars(jDataDir, dir);

    if (!engine) {
        LOGE("dw_engine_create returned null");
        return 0;
    }
    auto* ctx = new NativeContext();
    ctx->engine = engine;
    ctx->player = std::make_unique<OboeHubPlayer>(engine);
    return reinterpret_cast<jlong>(ctx);
}

JNIEXPORT void JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativeDestroy(
    JNIEnv* /*env*/,
    jobject /*thiz*/,
    jlong ptr
) {
    auto* ctx = reinterpret_cast<NativeContext*>(ptr);
    if (!ctx) return;
    if (ctx->player) ctx->player->stop();
    if (ctx->engine) dw_engine_destroy(ctx->engine);
    delete ctx;
}

JNIEXPORT jboolean JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativeStartHubOutput(
    JNIEnv* /*env*/,
    jobject /*thiz*/,
    jlong ptr
) {
    auto* ctx = reinterpret_cast<NativeContext*>(ptr);
    if (!ctx || !ctx->player) return JNI_FALSE;
    return ctx->player->start() ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT void JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativeStopHubOutput(
    JNIEnv* /*env*/,
    jobject /*thiz*/,
    jlong ptr
) {
    auto* ctx = reinterpret_cast<NativeContext*>(ptr);
    if (ctx && ctx->player) ctx->player->stop();
}

JNIEXPORT void JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativePushSourceCapture(
    JNIEnv* env,
    jobject /*thiz*/,
    jlong ptr,
    jfloatArray pcmArray,
    jint frames,
    jint sampleRate,
    jint channels
) {
    auto* ctx = reinterpret_cast<NativeContext*>(ptr);
    if (!ctx || !ctx->engine || !pcmArray || frames <= 0 || channels <= 0) return;

    jfloat* elems = env->GetFloatArrayElements(pcmArray, nullptr);
    if (elems) {
        dw_audio_push_source_capture(
            ctx->engine,
            elems,
            static_cast<uint32_t>(frames),
            static_cast<uint32_t>(sampleRate),
            static_cast<uint32_t>(channels)
        );
        env->ReleaseFloatArrayElements(pcmArray, elems, JNI_ABORT);
    }
}

JNIEXPORT jboolean JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativePollRemotePause(
    JNIEnv* /*env*/,
    jobject /*thiz*/,
    jlong ptr
) {
    auto* ctx = reinterpret_cast<NativeContext*>(ptr);
    if (!ctx || !ctx->engine) return JNI_FALSE;
    return dw_poll_remote_pause(ctx->engine) != 0 ? JNI_TRUE : JNI_FALSE;
}

JNIEXPORT jstring JNICALL
Java_io_dualwave_app_nativebridge_NativeBridge_nativeCommandJson(
    JNIEnv* env,
    jobject /*thiz*/,
    jlong ptr,
    jstring jCmdJson
) {
    auto* ctx = reinterpret_cast<NativeContext*>(ptr);
    if (!ctx || !ctx->engine) return env->NewStringUTF("{\"error\":\"engine not initialized\"}");

    const char* cmd = env->GetStringUTFChars(jCmdJson, nullptr);
    char* resp = dw_command_json(ctx->engine, cmd);
    env->ReleaseStringUTFChars(jCmdJson, cmd);

    if (!resp) {
        return env->NewStringUTF("{\"error\":\"null response\"}");
    }
    jstring out = env->NewStringUTF(resp);
    dw_free_string(resp);
    return out;
}

} // extern "C"
