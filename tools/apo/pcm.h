#ifndef SRAZER_APO_PCM_H
#define SRAZER_APO_PCM_H
#include <audioapotypes.h>
#include <math.h>
#include <mmreg.h>

typedef struct media_type media_type;
struct uncompressed_format {
    GUID subtype;
    uint32_t channels, container_bytes, valid_bits;
    float rate;
    uint32_t channel_mask;
};
struct media_methods {
    HRESULT (STDMETHODCALLTYPE *query)(media_type *, REFIID, void **);
    ULONG (STDMETHODCALLTYPE *retain)(media_type *);
    ULONG (STDMETHODCALLTYPE *release)(media_type *);
    HRESULT (STDMETHODCALLTYPE *compressed)(media_type *, BOOL *);
    HRESULT (STDMETHODCALLTYPE *equal)(media_type *, media_type *, DWORD *);
    const WAVEFORMATEX *(STDMETHODCALLTYPE *format)(media_type *);
    HRESULT (STDMETHODCALLTYPE *uncompressed)(media_type *, struct uncompressed_format *);
};
struct media_type {
    const struct media_methods *methods;
    WAVEFORMATEXTENSIBLE wave;
};
struct connection_descriptor {
    uint32_t type;
    UINT_PTR buffer;
    uint32_t max_frames;
    media_type *format;
    uint32_t signature;
};
static const GUID iid_media = {0x4e997f73, 0xb71f, 0x4798, {0x87, 0x3b, 0xed, 0x7d, 0xfc, 0xf1, 0x5b, 0x4d}};
static const GUID subtype_float = {3, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};

static HRESULT STDMETHODCALLTYPE media_query(media_type *media, REFIID iid, void **out) {
    if (!out) return E_POINTER;
    *out = NULL;
    if (!IsEqualIID(iid, &IID_IUnknown) && !IsEqualIID(iid, &iid_media)) return E_NOINTERFACE;
    *out = media;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE media_retain(media_type *media) {
    (void)media;
    return 1;
}

static HRESULT STDMETHODCALLTYPE media_compressed(media_type *media, BOOL *out) {
    (void)media;
    if (!out) return E_POINTER;
    *out = FALSE;
    return S_OK;
}

static const WAVEFORMATEX *STDMETHODCALLTYPE media_format(media_type *media) {
    return &media->wave.Format;
}

static HRESULT STDMETHODCALLTYPE media_uncompressed(media_type *media, struct uncompressed_format *out) {
    if (!out) return E_POINTER;
    const WAVEFORMATEXTENSIBLE *wave = &media->wave;
    *out = (struct uncompressed_format){wave->SubFormat, wave->Format.nChannels,
        wave->Format.wBitsPerSample / 8, wave->Samples.wValidBitsPerSample,
        (float)wave->Format.nSamplesPerSec, wave->dwChannelMask};
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE media_equal(media_type *media, media_type *other, DWORD *flags) {
    if (!other || !flags) return E_POINTER;
    struct uncompressed_format expected, candidate;
    HRESULT status = other->methods->uncompressed(other, &candidate);
    if (FAILED(status)) return status;
    media_uncompressed(media, &expected);
    *flags = 0;
    if (IsEqualIID(&expected.subtype, &candidate.subtype)) *flags |= 1;
    if (expected.channels == candidate.channels && expected.container_bytes == candidate.container_bytes
        && expected.valid_bits == candidate.valid_bits && expected.rate == candidate.rate) *flags |= 2;
    if (expected.channel_mask == candidate.channel_mask) *flags |= 4;
    return *flags == 7 ? S_OK : S_FALSE;
}

static const struct media_methods pcm_media_methods = {
    media_query, media_retain, media_retain, media_compressed, media_equal, media_format, media_uncompressed
};

static media_type float_media(WORD channels) {
    media_type media = {.methods = &pcm_media_methods, .wave = {
        .Format = {WAVE_FORMAT_EXTENSIBLE, channels, 48000, 48000 * channels * 4,
            channels * 4, 32, sizeof(WAVEFORMATEXTENSIBLE) - sizeof(WAVEFORMATEX)},
        .Samples = {.wValidBitsPerSample = 32},
        .dwChannelMask = channels == 8 ? 0x63f : 3,
        .SubFormat = subtype_float
    }};
    return media;
}

typedef HRESULT (STDMETHODCALLTYPE *lock_apo)(IUnknown *, UINT32, struct connection_descriptor **,
                                              UINT32, struct connection_descriptor **);
typedef HRESULT (STDMETHODCALLTYPE *unlock_apo)(IUnknown *);
typedef void (STDMETHODCALLTYPE *process_apo)(IUnknown *, UINT32, APO_CONNECTION_PROPERTY **,
                                             UINT32, APO_CONNECTION_PROPERTY **);

typedef HRESULT (STDMETHODCALLTYPE *latency_apo)(IUnknown *, LONGLONG *);

static HRESULT test_pcm(IUnknown *apo, WORD channels) {
    enum { frames = 512, output_channels = 2 };
    static _Alignas(16) float input[frames * 8], output[frames * output_channels];
    memset(input, 0, sizeof input);
    memset(output, 0, sizeof output);

    media_type input_media = float_media(channels);
    media_type output_media = float_media(output_channels);
    enum { external = 1, desc_signature = 0x41434453, buffer_signature = 0x41435053 };
    struct connection_descriptor in_desc = {external, (UINT_PTR)input, frames, &input_media, desc_signature};
    struct connection_descriptor out_desc = {external, (UINT_PTR)output, frames, &output_media, desc_signature};
    struct connection_descriptor *in = &in_desc, *out = &out_desc;

    IUnknown *configuration = NULL, *realtime = NULL;
    HRESULT status = IUnknown_QueryInterface(apo, &iid_config, (void **)&configuration);
    if (SUCCEEDED(status)) status = IUnknown_QueryInterface(apo, &iid_rt, (void **)&realtime);
    if (SUCCEEDED(status)) {
        const lock_apo lock = ((lock_apo *)configuration->lpVtbl)[3];
        const unlock_apo unlock = ((unlock_apo *)configuration->lpVtbl)[4];
        const process_apo process = ((process_apo *)realtime->lpVtbl)[3];
        printf("PCM test: %u -> 2 channels, 48000 Hz, %u frames, float32\n", channels, frames);
        status = lock(configuration, 1, &in, 1, &out);
        step("LockForProcess", status);
        if (SUCCEEDED(status)) {
            const latency_apo latency = ((latency_apo *)apo->lpVtbl)[4];
            LONGLONG delay = 0;
            const HRESULT latency_status = latency(apo, &delay);
            step("GetLatency", latency_status);
            if (SUCCEEDED(latency_status))
                printf("Reported latency: %lld x 100 ns\n", delay);
            for (unsigned channel = 0; channel < channels && SUCCEEDED(status); ++channel) {
                double energy[output_channels] = {0}, tail_energy[output_channels] = {0};
                unsigned different = 0, valid_frames = 0;
                enum { blocks = 16 };
                for (unsigned block = 0; block < blocks; ++block) {
                    memset(input, 0, sizeof input);
                    memset(output, 0, sizeof output);
                    if (block == 0) input[channel] = 0.25f;
                    APO_CONNECTION_PROPERTY in_prop = {
                        (UINT_PTR)input, frames, BUFFER_VALID, buffer_signature
                    };
                    APO_CONNECTION_PROPERTY out_prop = {(UINT_PTR)output, 0, BUFFER_INVALID, buffer_signature};
                    APO_CONNECTION_PROPERTY *in_props = &in_prop, *out_props = &out_prop;
                    process(realtime, 1, &in_props, 1, &out_props);
                    if (out_prop.u32ValidFrameCount > frames) { status = E_UNEXPECTED; break; }
                    if (out_prop.u32BufferFlags != BUFFER_VALID) continue;
                    valid_frames += out_prop.u32ValidFrameCount;
                    const float *rendered = (const float *)out_prop.pBuffer;
                    if (rendered != output && rendered != input) { status = E_UNEXPECTED; break; }
                    for (UINT32 frame = 0; frame < out_prop.u32ValidFrameCount; ++frame) {
                        for (unsigned ear = 0; ear < output_channels; ++ear) {
                            float value = rendered[frame * output_channels + ear];
                            if (!isfinite(value)) status = E_UNEXPECTED;
                            const double sample_energy = (double)value * value;
                            energy[ear] += sample_energy;
                            if (block != 0 || frame != 0) tail_energy[ear] += sample_energy;
                            const float dry = block == 0 && frame == 0 && channel == ear ? 0.25f : 0.0f;
                            if (fabsf(value - dry) > 1e-7f) ++different;
                        }
                    }
                }
                printf("APOProcess channel %u: valid_frames=%u energy(L,R)=(%g,%g) tail=(%g,%g) changes=%u\n",
                    channel, valid_frames, energy[0], energy[1], tail_energy[0], tail_energy[1], different);
            }
            step("UnlockForProcess", unlock(configuration));
        }
    }
    if (realtime) IUnknown_Release(realtime);
    if (configuration) IUnknown_Release(configuration);
    return status;
}
#endif
