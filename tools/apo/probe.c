#define COBJMACROS
#include <windows.h>
#include <objbase.h>
#include <mmdeviceapi.h>
#include <propsys.h>
#include <wchar.h>
#include <stdint.h>
#include <stdio.h>

static const GUID iid_factory = {1, 0, 0, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID iid_apo = {0xfd7f2b29, 0x24d0, 0x4b5c, {0xb1, 0x77, 0x59, 0x2c, 0x39, 0xf9, 0xca, 0x10}};
static const GUID iid_config = {0x0e5ed805, 0xaba6, 0x49c3, {0x8f, 0x9a, 0x2b, 0x8c, 0x88, 0x9c, 0x4f, 0xa8}};
static const GUID iid_rt = {0x9e1d6a6d, 0xddbc, 0x4e95, {0xa4, 0xc7, 0xad, 0x64, 0xba, 0x37, 0x84, 0x6c}};

struct init_header {
    uint32_t size;
    GUID clsid;
};
struct init_system_effects2 {
    struct init_header initial;
    IPropertyStore *endpoint_props;
    IPropertyStore *effects_props;
    void *reserved;
    IMMDeviceCollection *devices;
    uint32_t software_device;
    uint32_t software_connector;
    GUID processing_mode;
    BOOL discovery_only;
};

static const GUID iid_collection = {0x0bd7a1be, 0x7a1a, 0x44db, {0x83, 0x97, 0xcc, 0x53, 0x92, 0x38, 0x7b, 0x5e}};
static const GUID iid_store = {0x886d8eeb, 0x8cf2, 0x4446, {0x8d, 0x02, 0xcd, 0xba, 0x1d, 0xbd, 0xcf, 0x99}};
static const GUID mode_default = {0xc18e2f7e, 0x933d, 0x4965, {0xb7, 0xd1, 0x1e, 0xef, 0x22, 0x8d, 0x2a, 0xf3}};
static HRESULT STDMETHODCALLTYPE empty_query(IMMDeviceCollection *collection, REFIID iid, void **out) {
    if (!out) return E_POINTER;
    *out = NULL;
    if (!IsEqualIID(iid, &IID_IUnknown) && !IsEqualIID(iid, &iid_collection))
        return E_NOINTERFACE;
    *out = collection;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE empty_retain(IMMDeviceCollection *collection) {
    (void)collection;
    return 1;
}

static BOOL use_offline_device;
static BOOL discovery_only = TRUE;

static HRESULT STDMETHODCALLTYPE empty_count(IMMDeviceCollection *collection, UINT *count) {
    (void)collection;
    if (!count) return E_POINTER;
    *count = use_offline_device ? 1 : 0;
    return S_OK;
}

static const GUID iid_device = {0xd666063f, 0x1587, 0x4e43, {0x81, 0xf1, 0xb9, 0x48, 0xe8, 0x07, 0x36, 0x3f}};
static void trace_guid(const char *method, REFGUID guid) {
    WCHAR id[39];
    if (StringFromGUID2(guid, id, 39))
        printf("%s %ls\n", method, id);
    fflush(stdout);
}

static HRESULT STDMETHODCALLTYPE device_query(IMMDevice *device, REFIID iid, void **out) {
    if (!out) return E_POINTER;
    *out = NULL;
    trace_guid("IMMDevice::QueryInterface", iid);
    if (!IsEqualIID(iid, &IID_IUnknown) && !IsEqualIID(iid, &iid_device))
        return E_NOINTERFACE;
    *out = device;
    return S_OK;
}

static ULONG STDMETHODCALLTYPE device_retain(IMMDevice *device) {
    (void)device;
    return 1;
}

static HRESULT STDMETHODCALLTYPE device_activate(IMMDevice *device, REFIID iid, DWORD context,
                                                 PROPVARIANT *params, void **out) {
    (void)device;
    (void)context;
    (void)params;
    if (!out) return E_POINTER;
    *out = NULL;
    trace_guid("IMMDevice::Activate", iid);
    return E_NOINTERFACE;
}

static HRESULT STDMETHODCALLTYPE device_properties(IMMDevice *device, DWORD access, IPropertyStore **out) {
    (void)device;
    printf("IMMDevice::OpenPropertyStore(%lu)\n", (unsigned long)access);
    fflush(stdout);
    return PSCreateMemoryPropertyStore(&iid_store, (void **)out);
}

static HRESULT STDMETHODCALLTYPE device_id(IMMDevice *device, LPWSTR *out) {
    (void)device;
    static const WCHAR id[] = L"{0.0.0.00000000}.{D1CCC698-2BAA-4CFD-87C4-75008083C038}";
    if (!out) return E_POINTER;
    *out = CoTaskMemAlloc(sizeof id);
    if (!*out) return E_OUTOFMEMORY;
    memcpy(*out, id, sizeof id);
    puts("IMMDevice::GetId: synthetic endpoint");
    fflush(stdout);
    return S_OK;
}

static HRESULT STDMETHODCALLTYPE device_state(IMMDevice *device, DWORD *state) {
    (void)device;
    if (!state) return E_POINTER;
    *state = DEVICE_STATE_ACTIVE;
    return S_OK;
}

static IMMDeviceVtbl offline_device_methods = {
    device_query, device_retain, device_retain, device_activate,
    device_properties, device_id, device_state
};
static IMMDevice offline_device = {&offline_device_methods};

static HRESULT STDMETHODCALLTYPE empty_item(IMMDeviceCollection *collection, UINT index, IMMDevice **device) {
    (void)collection;
    if (!device) return E_POINTER;
    if (use_offline_device && index == 0) {
        *device = &offline_device;
        puts("IMMDeviceCollection::Item(0): synthetic endpoint");
        fflush(stdout);
        return S_OK;
    }
    *device = NULL;
    printf("IMMDeviceCollection::Item(%u): no offline endpoint\n", index);
    fflush(stdout);
    return HRESULT_FROM_WIN32(ERROR_NOT_FOUND);
}

// The offline collection lives for the entire process and exposes zero audio devices.
static IMMDeviceCollectionVtbl empty_collection_methods = {
    empty_query, empty_retain, empty_retain, empty_count, empty_item
};
static IMMDeviceCollection empty_collection = { &empty_collection_methods };

typedef HRESULT (WINAPI *get_factory)(REFCLSID, REFIID, void **);
typedef HRESULT (STDMETHODCALLTYPE *initialize_apo)(IUnknown *, uint32_t, BYTE *);

static void step(const char *name, HRESULT status) {
    printf("%s: 0x%08lx\n", name, (unsigned long)(DWORD)status);
    fflush(stdout);
}

#include "pcm.h"

struct logged_store {
    IPropertyStore iface;
    IPropertyStore *delegate;
    const char *name;
};
static HRESULT STDMETHODCALLTYPE store_query(IPropertyStore *self, REFIID iid, void **out) {
    if (!out) return E_POINTER;
    *out = NULL;
    if (!IsEqualIID(iid, &IID_IUnknown) && !IsEqualIID(iid, &iid_store)) return E_NOINTERFACE;
    *out = self;
    return S_OK;
}
static ULONG STDMETHODCALLTYPE store_retain(IPropertyStore *self) {(void)self; return 1;}
static HRESULT STDMETHODCALLTYPE store_count(IPropertyStore *self, DWORD *count) {
    return IPropertyStore_GetCount(((struct logged_store *)self)->delegate, count);
}
static HRESULT STDMETHODCALLTYPE store_at(IPropertyStore *self, DWORD index, PROPERTYKEY *key) {
    return IPropertyStore_GetAt(((struct logged_store *)self)->delegate, index, key);
}
static HRESULT STDMETHODCALLTYPE store_get(IPropertyStore *self, REFPROPERTYKEY key, PROPVARIANT *value) {
    struct logged_store *store = (struct logged_store *)self;
    const HRESULT result = IPropertyStore_GetValue(store->delegate, key, value);
    WCHAR fmtid[39];
    StringFromGUID2(&key->fmtid, fmtid, 39);
    printf("props %s %ls,%lu -> 0x%08lx type=%d\n", store->name, fmtid,
        (unsigned long)key->pid, (unsigned long)(DWORD)result, SUCCEEDED(result) ? (int)value->vt : -1);
    fflush(stdout);
    return result;
}
static HRESULT STDMETHODCALLTYPE store_set(IPropertyStore *self, REFPROPERTYKEY key, REFPROPVARIANT value) {
    return IPropertyStore_SetValue(((struct logged_store *)self)->delegate, key, value);
}
static HRESULT STDMETHODCALLTYPE store_commit(IPropertyStore *self) {
    return IPropertyStore_Commit(((struct logged_store *)self)->delegate);
}
static IPropertyStoreVtbl logged_store_methods = {
    store_query, store_retain, store_retain, store_count, store_at, store_get, store_set, store_commit
};

static HRESULT set_oem_endpoint_properties(IPropertyStore *store, const WCHAR *config_path) {
    static const PROPERTYKEY device_type = {{0xd5e8f0ab, 0x4de6, 0x4d91,
        {0xab, 0x21, 0x68, 0x86, 0x8d, 0xda, 0x6a, 0x4a}}, 0};
    static const PROPERTYKEY config_key = {{0xd5e8f0ab, 0x4de6, 0x4d91,
        {0xab, 0x21, 0x68, 0x86, 0x8d, 0xda, 0x6a, 0x4a}}, 1};
    static const PROPERTYKEY disable_sysfx = {{0x1da5d803, 0xd492, 0x4edd,
        {0x8c, 0x23, 0xe0, 0xc0, 0xff, 0xee, 0x7f, 0x0e}}, 5};
    PROPVARIANT value = {.vt = VT_LPWSTR, .pwszVal = L"VSHP"};
    HRESULT result = IPropertyStore_SetValue(store, &device_type, &value);
    if (SUCCEEDED(result)) {
        value.pwszVal = (WCHAR *)config_path;
        result = IPropertyStore_SetValue(store, &config_key, &value);
    }
    if (SUCCEEDED(result)) {
        value = (PROPVARIANT){.vt = VT_UI4, .ulVal = 0};
        result = IPropertyStore_SetValue(store, &disable_sysfx, &value);
    }
    if (SUCCEEDED(result)) result = IPropertyStore_Commit(store);
    step("Populate endpoint properties from OEM INF", result);
    return result;
}

struct system_effect {
    GUID id;
    BOOL can_set_state;
    int state;
};
typedef HRESULT (STDMETHODCALLTYPE *list_effects)(IUnknown *, struct system_effect **, UINT32 *, HANDLE);
typedef HRESULT (STDMETHODCALLTYPE *set_effect)(IUnknown *, GUID, int);

static void examine_spatial_effect(IUnknown *apo, BOOL enable) {
    static const GUID iid_effects3 = {0xc58b31cd, 0xfc6a, 0x4255,
        {0xbc, 0x1f, 0xad, 0x29, 0xbb, 0x0a, 0x4a, 0x17}};
    static const GUID surround = {0x6f64adc6, 0x8211, 0x11e2,
        {0x8c, 0x70, 0x2c, 0x27, 0xd7, 0xf0, 0x01, 0xfa}};
    IUnknown *effects = NULL;
    HRESULT status = IUnknown_QueryInterface(apo, &iid_effects3, (void **)&effects);
    step("QueryInterface(IAudioSystemEffects3)", status);
    if (FAILED(status)) return;
    struct system_effect *available = NULL;
    UINT32 count = 0;
    const list_effects list = ((list_effects *)effects->lpVtbl)[4];
    const set_effect set = ((set_effect *)effects->lpVtbl)[5];
    status = list(effects, &available, &count, NULL);
    step("GetControllableSystemEffectsList", status);
    if (SUCCEEDED(status)) {
        printf("Controllable effects count: %u\n", count);
        for (UINT32 index = 0; index < count; ++index) {
            struct system_effect *effect = &available[index];
            trace_guid("Effect", &effect->id);
            printf("  canSet=%d state=%d\n", (int)effect->can_set_state, effect->state);
            if (enable && effect->can_set_state && IsEqualIID(&effect->id, &surround))
                step("SetAudioSystemEffectState(virtual surround, on)", set(effects, effect->id, 1));
        }
    }
    CoTaskMemFree(available);
    IUnknown_Release(effects);
}

static void query(IUnknown *apo, const GUID *iid, const char *name) {
    IUnknown *interface_pointer = NULL;
    HRESULT status = IUnknown_QueryInterface(apo, iid, (void **)&interface_pointer);
    step(name, status);
    if (interface_pointer) IUnknown_Release(interface_pointer);
}

int wmain(int argc, WCHAR **argv) {
    const BOOL pcm_stereo = argc >= 4 && wcscmp(argv[3], L"pcm-stereo") == 0;
    const BOOL pcm_surround = argc >= 4 && wcscmp(argv[3], L"pcm-7.1") == 0;
    discovery_only = argc < 4 || (!pcm_stereo && !pcm_surround && wcscmp(argv[3], L"render") != 0);
    use_offline_device = argc >= 4 && (!discovery_only || wcscmp(argv[3], L"endpoint") == 0);
    const BOOL effects2 = argc >= 4 && (use_offline_device || wcscmp(argv[3], L"effects2") == 0);
    if (argc > 5 || (argc != 3 && !effects2) || (argc == 5 && !use_offline_device)) {
        fputs("Usage: probe <absolute vendor DLL> <CLSID> [effects2|endpoint|render|pcm-stereo|pcm-7.1] [config path]\n", stderr);
        return 2;
    }
    GUID clsid;
    HRESULT status = CLSIDFromString(argv[2], &clsid);
    if (FAILED(status)) {
        step("CLSIDFromString", status);
        return 2;
    }
    status = CoInitializeEx(NULL, COINIT_MULTITHREADED);
    step("CoInitializeEx", status);
    if (FAILED(status)) return 1;
    HMODULE module = LoadLibraryExW(argv[1], NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!module) {
        step("LoadLibraryExW", HRESULT_FROM_WIN32(GetLastError()));
        CoUninitialize();
        return 1;
    }
    step("LoadLibraryExW", S_OK);
    FARPROC symbol = GetProcAddress(module, "DllGetClassObject");
    IClassFactory *factory = NULL;
    IUnknown *apo = NULL;
    if (symbol) {
        union { FARPROC symbol; get_factory call; } factory_export = { .symbol = symbol };
        status = factory_export.call(&clsid, &iid_factory, (void **)&factory);
        step("DllGetClassObject", status);
    } else {
        status = HRESULT_FROM_WIN32(GetLastError());
        step("GetProcAddress", status);
    }
    if (SUCCEEDED(status) && factory) {
        status = IClassFactory_CreateInstance(factory, NULL, &iid_apo, (void **)&apo);
        step("CreateInstance(IAudioProcessingObject)", status);
    }
    if (SUCCEEDED(status) && apo) {
        query(apo, &iid_config, "QueryInterface(IAudioProcessingObjectConfiguration)");
        query(apo, &iid_rt, "QueryInterface(IAudioProcessingObjectRT)");
        // The first six APO vtable entries are IUnknown and the three methods before Initialize.
        const initialize_apo initialize = ((initialize_apo *)apo->lpVtbl)[6];
        printf("Initialize vtable target RVA: 0x%llx\n", (unsigned long long)((uintptr_t)initialize - (uintptr_t)module));
        fflush(stdout);
        if (effects2) {
            struct init_system_effects2 initial = {
                .initial = {sizeof initial, clsid},
                .devices = &empty_collection,
                .processing_mode = mode_default,
                .discovery_only = discovery_only
            };
            status = PSCreateMemoryPropertyStore(&iid_store, (void **)&initial.endpoint_props);
            if (SUCCEEDED(status))
                status = PSCreateMemoryPropertyStore(&iid_store, (void **)&initial.effects_props);
            step("PSCreateMemoryPropertyStore", status);
            if (SUCCEEDED(status) && argc == 5) {
                status = set_oem_endpoint_properties(initial.endpoint_props, argv[4]);
            }
            if (SUCCEEDED(status)) {
                IPropertyStore *endpoint_store = initial.endpoint_props, *effects_store = initial.effects_props;
                struct logged_store endpoint_log = {{&logged_store_methods}, endpoint_store, "endpoint"};
                struct logged_store effects_log = {{&logged_store_methods}, effects_store, "effects"};
                initial.endpoint_props = &endpoint_log.iface;
                initial.effects_props = &effects_log.iface;
                status = initialize(apo, sizeof initial, (BYTE *)&initial);
                step(use_offline_device ? "Initialize(synthetic endpoint)" : "Initialize(effects2, empty stores and collection)", status);
                if (SUCCEEDED(status) && (pcm_stereo || pcm_surround)) {
                    examine_spatial_effect(apo, argc == 5);
                    status = test_pcm(apo, pcm_stereo ? 2 : 8);
                }
                IUnknown_Release(apo);
                apo = NULL;
                initial.endpoint_props = endpoint_store;
                initial.effects_props = effects_store;
            }
            if (apo) { IUnknown_Release(apo); apo = NULL; }
            if (initial.effects_props) IPropertyStore_Release(initial.effects_props);
            if (initial.endpoint_props) IPropertyStore_Release(initial.endpoint_props);
        } else {
            struct init_header initial = {sizeof initial, clsid};
            status = initialize(apo, sizeof initial, (BYTE *)&initial);
            step("Initialize(base header only)", status);
        }
    }
    if (apo) IUnknown_Release(apo);
    if (factory) IClassFactory_Release(factory);
    FreeLibrary(module);
    CoUninitialize();
    return FAILED(status);
}
