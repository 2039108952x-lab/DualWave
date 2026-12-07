#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

struct DualWaveEngineHandle;

DualWaveEngineHandle* dw_engine_create(const char* device_name_utf8, const char* data_dir_utf8);
void dw_engine_destroy(DualWaveEngineHandle* handle);

int32_t dw_audio_process_hub_output(
    DualWaveEngineHandle* handle,
    float* out_stereo_f32,
    uint32_t frames
);

void dw_audio_push_source_capture(
    DualWaveEngineHandle* handle,
    const float* in_pcm_f32,
    uint32_t frames,
    uint32_t sample_rate,
    uint32_t channels
);

int32_t dw_poll_remote_pause(DualWaveEngineHandle* handle);
char* dw_command_json(DualWaveEngineHandle* handle, const char* cmd_json_utf8);
void dw_free_string(char* ptr);

#ifdef __cplusplus
}
#endif
