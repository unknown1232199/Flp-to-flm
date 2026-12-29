#include "velociloops.h"
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdlib>
#include <cstring>
#include <vector>

static void put16(uint8_t* p, uint16_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); }
static void put32(uint8_t* p, uint32_t v) { p[0] = (uint8_t)v; p[1] = (uint8_t)(v >> 8); p[2] = (uint8_t)(v >> 16); p[3] = (uint8_t)(v >> 24); }

extern "C" uint8_t* rx2_to_wav(const uint8_t* input, uint32_t input_size, uint32_t* output_size)
{
    if (output_size) *output_size = 0;
    if (!input || !input_size || !output_size) return nullptr;
    VLError error = VL_OK;
    VLFile file = vl_open_from_memory(input, input_size, &error);
    if (!file) return nullptr;
    VLFileInfo info = {};
    if (vl_get_info(file, &info) != VL_OK || (info.channels != 1 && info.channels != 2) ||
        info.sample_rate < 8000 || info.sample_rate > 192000 || info.total_frames <= 0) {
        vl_close(file); return nullptr;
    }
    const uint64_t data_bytes = (uint64_t)info.total_frames * (uint64_t)info.channels * 2u;
    if (data_bytes > UINT32_MAX - 36u) { vl_close(file); return nullptr; }
    std::vector<int16_t> pcm((size_t)info.total_frames * (size_t)info.channels, 0);
    for (int32_t i = 0; i < info.slice_count; ++i) {
        VLSliceInfo slice = {};
        if (vl_get_slice_info(file, i, &slice) != VL_OK || slice.sample_start < 0 ||
            slice.sample_start >= info.total_frames || slice.sample_length <= 0) continue;
        const int32_t rendered = vl_get_slice_frame_count(file, i);
        if (rendered <= 0) continue;
        std::vector<float> left((size_t)rendered);
        std::vector<float> right(info.channels == 2 ? (size_t)rendered : 0);
        int32_t written = 0;
        if (vl_decode_slice(file, i, left.data(), info.channels == 2 ? right.data() : nullptr, 0, rendered, &written) != VL_OK) continue;
        const int32_t count = std::min({slice.sample_length, written, info.total_frames - slice.sample_start});
        for (int32_t frame = 0; frame < count; ++frame) {
            const size_t dst = (size_t)(slice.sample_start + frame) * (size_t)info.channels;
            pcm[dst] = (int16_t)std::lround(std::clamp(left[(size_t)frame], -1.0f, 1.0f) * 32767.0f);
            if (info.channels == 2) pcm[dst + 1] = (int16_t)std::lround(std::clamp(right[(size_t)frame], -1.0f, 1.0f) * 32767.0f);
        }
    }
    vl_close(file);
    const uint32_t total = (uint32_t)(44u + data_bytes);
    uint8_t* wav = (uint8_t*)std::malloc(total);
    if (!wav) return nullptr;
    std::memset(wav, 0, 44);
    std::memcpy(wav, "RIFF", 4); put32(wav + 4, total - 8);
    std::memcpy(wav + 8, "WAVEfmt ", 8); put32(wav + 16, 16);
    put16(wav + 20, 1); put16(wav + 22, (uint16_t)info.channels);
    put32(wav + 24, (uint32_t)info.sample_rate);
    put32(wav + 28, (uint32_t)info.sample_rate * (uint32_t)info.channels * 2u);
    put16(wav + 32, (uint16_t)(info.channels * 2)); put16(wav + 34, 16);
    std::memcpy(wav + 36, "data", 4); put32(wav + 40, (uint32_t)data_bytes);
    for (size_t i = 0; i < pcm.size(); ++i) put16(wav + 44 + i * 2, (uint16_t)pcm[i]);
    *output_size = total;
    return wav;
}
