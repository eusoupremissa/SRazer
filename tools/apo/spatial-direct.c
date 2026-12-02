#include <windows.h>
#include <bcrypt.h>
#include <stdint.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>
#include <math.h>
#include <string.h>

struct vector_view { const void *begin, *end, *capacity; };
struct msvc_string { char text[16]; size_t length, capacity; };
enum { speakers = 8, ears = 2, block_frames = 512, blocks = 64 };
struct speaker { const char *label; float gain, azimuth, elevation, distance; };
typedef void *(*make_emitters)(void *, const struct vector_view *, const struct vector_view *, const struct vector_view *);
typedef const void *(*get_room)(uint32_t);
typedef void *(*make_room)(void *, const void *, const float *, const float *);
struct msvc_wstring { WCHAR text[8]; size_t length, capacity; };
typedef void (*destructor)(void *);
typedef void (*set_configuration)(const char *);
typedef void *(*make_spatial)(void *, uint8_t, size_t, const void *, const void *, size_t, bool, const uint8_t *, size_t, const void *, const void *);
typedef void (*spatial_process)(void *, const float *const *, float *const *);
typedef size_t (*query_size)(const void *);
union entry { FARPROC address; make_emitters emit; get_room room; destructor destroy; set_configuration configure;
    make_room custom_room; make_spatial spatial; spatial_process process; query_size size; };

static struct vector_view view(const void *base, size_t bytes) {
    const void *end = (const unsigned char *)base + bytes;
    return (struct vector_view){base, end, end};
}

static void *build_emitters(make_emitters make, void *object, const struct speaker *map, size_t count) {
    struct msvc_string names[speakers] = {0};
    struct vector_view locations[speakers];
    float coordinates[speakers][3];
    float gains[speakers];
    for (size_t i = 0; i < count; ++i) {
        names[i].length = strlen(map[i].label);
        names[i].capacity = 15;
        memcpy(names[i].text, map[i].label, names[i].length + 1);
        gains[i] = map[i].gain;
        coordinates[i][0] = map[i].azimuth;
        coordinates[i][1] = map[i].elevation;
        coordinates[i][2] = map[i].distance;
        locations[i] = view(coordinates[i], sizeof coordinates[i]);
    }
    struct vector_view labels = view(names, count * sizeof names[0]);
    struct vector_view weights = view(gains, count * sizeof gains[0]);
    struct vector_view xyz = view(locations, count * sizeof locations[0]);
    return make(object, &labels, &weights, &xyz);
}

static bool read_game_parameters(const WCHAR *path, struct msvc_wstring *name, float *dimensions, float *reflectivity,
    struct speaker input[speakers]) {
    FILE *file = _wfopen(path, L"rt");
    if (!file) return false;
    float values[9 + speakers * 3];
    bool valid = false;
    char room_name[8];
    if (fscanf(file, "%7s", room_name) != 1) goto cleanup;
    name->length = strlen(room_name);
    name->capacity = 7;
    for (size_t i = 0; i < name->length; ++i) name->text[i] = (WCHAR)room_name[i];
    for (size_t i = 0; i < sizeof values / sizeof values[0]; ++i) {
        if (fscanf(file, "%f", &values[i]) != 1 || !isfinite(values[i])) goto cleanup;
    }
    char trailing;
    if (fscanf(file, " %c", &trailing) == 1) goto cleanup;
    for (size_t i = 0; i < 3; ++i) {
        if (values[i] <= 0 || values[i] > 100) goto cleanup;
        dimensions[i] = values[i];
    }
    for (size_t i = 0; i < 6; ++i) {
        if (values[3 + i] < 0 || values[3 + i] >= 1) goto cleanup;
        reflectivity[i] = values[3 + i];
    }
    for (size_t i = 0; i < speakers; ++i) {
        const float *point = values + 9 + i * 3;
        if (fabsf(point[0]) > 360 || fabsf(point[1]) > 90 || point[2] <= 0 || point[2] > 100) goto cleanup;
        input[i].azimuth = point[0];
        input[i].elevation = point[1];
        input[i].distance = point[2];
    }
    valid = true;
cleanup:
    fclose(file);
    return valid;
}

static bool expected_oem_image(const WCHAR *path) {
    static const unsigned char expected[32] = {
        0xb2, 0x45, 0x35, 0xa4, 0xbe, 0x27, 0x2b, 0x65, 0xd5, 0x23, 0x2a, 0x4b, 0xf5, 0x4c, 0x88, 0xce,
        0x65, 0x8f, 0x92, 0xfd, 0xc3, 0xf8, 0xb7, 0xda, 0x2d, 0x29, 0x1c, 0x7e, 0xb8, 0x6e, 0x56, 0x46
    };
    FILE *file = _wfopen(path, L"rb");
    if (!file) return false;
    BCRYPT_ALG_HANDLE algorithm = NULL;
    BCRYPT_HASH_HANDLE hash = NULL;
    unsigned char chunk[16384], digest[32];
    bool valid = false;
    if (BCryptOpenAlgorithmProvider(&algorithm, BCRYPT_SHA256_ALGORITHM, NULL, 0) >= 0 &&
        BCryptCreateHash(algorithm, &hash, NULL, 0, NULL, 0, 0) >= 0) {
        size_t size;
        while ((size = fread(chunk, 1, sizeof chunk, file)) > 0) {
            if (BCryptHashData(hash, chunk, (ULONG)size, 0) < 0) goto cleanup;
        }
        valid = !ferror(file) && BCryptFinishHash(hash, digest, sizeof digest, 0) >= 0
            && memcmp(digest, expected, sizeof digest) == 0;
    }
cleanup:
    if (hash) BCryptDestroyHash(hash);
    if (algorithm) BCryptCloseAlgorithmProvider(algorithm, 0);
    fclose(file);
    return valid;
}

int wmain(int argc, WCHAR **argv) {
    if (argc != 4 && argc != 5) {
        fputs("Usage: spatial-direct <OEM DLL> <OEM config> <raw float output> [game spatial parameters]\n", stderr);
        return 2;
    }
    if (!expected_oem_image(argv[1])) {
        fputs("Unsupported OEM DLL SHA-256.\n", stderr);
        return 3;
    }
    HMODULE module = LoadLibraryExW(argv[1], NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) {
        printf("LoadLibrary failed: %lu\n", GetLastError());
        return 1;
    }
    // Offsets and object sizes come from the PDB matching the SHA-256-verified OEM file.
    unsigned char *base = (unsigned char *)module;
    const void *engine_defaults = base + 0x549330;
    union entry emitter = {.address = (FARPROC)(base + 0x9d560)};
    union entry emitter_destroy = {.address = (FARPROC)(base + 0x9d7d0)};
    union entry room = {.address = GetProcAddress(module, "?getInstance@Room@thx@@SAPEBU12@W4type@12@@Z")};
    union entry configure = {.address = GetProcAddress(module, "?setConfigurationPath@Spatial@thx@@SAXQEBD@Z")};
    union entry create = {.address = GetProcAddress(module, "??0Spatial@thx@@QEAA@W4ListeningMode@01@_KQEBUEmitterConfiguration@1@21_NQEBE1AEBURoom@1@AEBVEngineSpecific@spatial@1@@Z")};
    union entry process = {.address = GetProcAddress(module, "?process@Spatial@thx@@QEAAXPEBQEBMQEBQEAM@Z")};
    union entry destroy = {.address = GetProcAddress(module, "??1Spatial@thx@@QEAA@XZ")};
    union entry frames = {.address = GetProcAddress(module, "?frameSize@Spatial@thx@@QEBA_KXZ")};
    union entry rate = {.address = GetProcAddress(module, "?samplingRate@Spatial@thx@@QEBA_KXZ")};
    if (!room.address || !configure.address || !create.address || !process.address || !destroy.address
        || !frames.address || !rate.address) return 3;
    char path[1024];
    if (!WideCharToMultiByte(CP_UTF8, 0, argv[2], -1, path, sizeof path, NULL, NULL)) return 3;
    configure.configure(path);
    _Alignas(16) unsigned char input_conf[80] = {0}, output_conf[80] = {0}, spatial[64] = {0};
    struct speaker input[speakers] = {
        {"L",1,30,0,1}, {"R",1,-30,0,1}, {"C",1,0,0,1}, {"Lfe1",1,0,0,1},
        {"Ls",1,140,0,1}, {"Rs",1,-140,0,1}, {"Lss",1,100,0,1}, {"Rss",1,-100,0,1},
    };
    static const struct speaker output[ears] = {{"L",1,30,0,1}, {"R",1,-30,0,1}};
    const void *scene = room.room(0);
    _Alignas(16) unsigned char custom[128] = {0};
    union entry build_room = {.address = GetProcAddress(module, "??0Room@thx@@QEAA@AEBV?$basic_string@_WU?$char_traits@_W@std@@V?$allocator@_W@2@@std@@AEBV?$array@M$02@3@AEBV?$array@M$05@3@@Z")};
    union entry release_room = {.address = GetProcAddress(module, "??1Room@thx@@QEAA@XZ")};
    if (argc == 5) {
        float dimensions[3], reflectivity[6];
        struct msvc_wstring name = {0};
        if (!build_room.address || !release_room.address
            || !read_game_parameters(argv[4], &name, dimensions, reflectivity, input)) {
            fputs("Invalid Headphones5 game spatial parameters.\n", stderr);
            return 3;
        }
        puts("Constructing game room"); fflush(stdout);
        scene = build_room.custom_room(custom, &name, dimensions, reflectivity);
    }
    if (!scene) return 3;
    if (!build_emitters(emitter.emit, input_conf, input, speakers) ||
        !build_emitters(emitter.emit, output_conf, output, ears)) return 3;
    create.spatial(spatial, 11, block_frames, input_conf, output_conf, 48000, false, NULL, 0, scene, engine_defaults);
    size_t block_size = frames.size(spatial), sample_rate = rate.size(spatial);
    if (block_size != block_frames || sample_rate != 48000) return 4;
    FILE *file = _wfopen(argv[3], L"wb");
    if (!file) return 5;
    static _Alignas(16) float samples[speakers][block_frames], output_samples[ears][block_frames];
    const float *in[speakers];
    float *out[ears] = {output_samples[0], output_samples[1]};
    for (unsigned c = 0; c < speakers; ++c) in[c] = samples[c];
    // Render individual responses and one mixed reference through the same engine.
    for (unsigned channel = 0; channel <= speakers; ++channel) {
        double energy[ears] = {0}, total_tail = 0;
        if (channel < speakers)
            samples[channel][0] = 0.25f;
        else {
            samples[0][0] = 0.125f;
            samples[5][17] = -0.125f;
        }
        for (unsigned block = 0; block < blocks; ++block) {
            process.process(spatial, in, out);
            memset(samples, 0, sizeof samples);
            for (size_t i = 0; i < block_size; ++i) {
                float stereo[ears] = {out[0][i], out[1][i]};
                for (unsigned ear = 0; ear < ears; ++ear) {
                    if (!isfinite(stereo[ear])) return 6;
                    energy[ear] += (double)stereo[ear] * stereo[ear];
                    if (block || i) total_tail += (double)stereo[ear] * stereo[ear];
                }
                if (fwrite(stereo, sizeof stereo, 1, file) != 1) return 6;
            }
        }
        printf("Channel %u: left=%g right=%g tail=%g\n", channel, energy[0], energy[1], total_tail);
    }
    if (fclose(file)) return 6;
    destroy.destroy(spatial);
    emitter_destroy.destroy(output_conf);
    emitter_destroy.destroy(input_conf);
    if (argc == 5) release_room.destroy(custom);
    FreeLibrary(module);
    return 0;
}
