#define COBJMACROS
#include <windows.h>
#include <oleauto.h>
#include <objidl.h>
#include <stdio.h>

typedef HRESULT (WINAPI *CreateStub)(ITypeInfo *, REFIID, IUnknown *, IRpcStubBuffer **);
static const GUID probe_iid = {0xdabf3bc2, 0xf291, 0x446e, {0x9c, 0xaa, 0x2b, 0x6a, 0xba, 0x74, 0xe2, 0x83}};

static ULONG WINAPI keep_alive(IUnknown *self)
{
    (void)self;
    return 1;
}

static HRESULT WINAPI query(IUnknown *self, REFIID iid, void **object)
{
    *object = NULL;
    if (!IsEqualIID(iid, &IID_IUnknown) && !IsEqualIID(iid, &probe_iid))
        return E_NOINTERFACE;
    *object = self;
    return S_OK;
}

static IUnknownVtbl server_vtable = {query, keep_alive, keep_alive};

static HRESULT test_type(VARTYPE variant, ITypeInfo *unknown, CreateStub create_stub,
        HRESULT *stub_result)
{
    ICreateTypeLib2 *lib = NULL;
    ICreateTypeInfo *builder = NULL;
    ITypeInfo *info = NULL;
    IRpcStubBuffer *stub = NULL;
    IUnknown server = {&server_vtable};
    HREFTYPE base;
    ELEMDESC argument = {0};
    FUNCDESC method = {0};
    HRESULT hr = CreateTypeLib2(SYS_WIN64, L"unused-marshal-probe.tlb", &lib);
    if (FAILED(hr)) goto cleanup;
    hr = ICreateTypeLib2_CreateTypeInfo(lib, L"IProbe", TKIND_INTERFACE, &builder);
    if (FAILED(hr)) goto cleanup;
    hr = ICreateTypeInfo_SetGuid(builder, &probe_iid);
    if (FAILED(hr)) goto cleanup;
    hr = ICreateTypeInfo_AddRefTypeInfo(builder, unknown, &base);
    if (FAILED(hr)) goto cleanup;
    hr = ICreateTypeInfo_AddImplType(builder, 0, base);
    if (FAILED(hr)) goto cleanup;
    argument.tdesc.vt = variant;
    argument.paramdesc.wParamFlags = PARAMFLAG_FIN;
    method.memid = 1;
    method.lprgelemdescParam = &argument;
    method.funckind = FUNC_PUREVIRTUAL;
    method.invkind = INVOKE_FUNC;
    method.callconv = CC_STDCALL;
    method.cParams = 1;
    method.oVft = 3 * sizeof(void *);
    method.elemdescFunc.tdesc.vt = VT_HRESULT;
    hr = ICreateTypeInfo_AddFuncDesc(builder, 0, &method);
    if (FAILED(hr)) goto cleanup;
    OLECHAR *names[] = {L"Probe", L"argument"};
    hr = ICreateTypeInfo_SetFuncAndParamNames(builder, 0, names, 2);
    if (FAILED(hr)) goto cleanup;
    hr = ICreateTypeInfo_LayOut(builder);
    if (FAILED(hr)) goto cleanup;
    hr = ICreateTypeInfo_QueryInterface(builder, &IID_ITypeInfo, (void **)&info);
    if (FAILED(hr)) goto cleanup;
    *stub_result = create_stub(info, &probe_iid, &server, &stub);
cleanup:
    if (stub) IRpcStubBuffer_Release(stub);
    if (info) ITypeInfo_Release(info);
    if (builder) ICreateTypeInfo_Release(builder);
    if (lib) ICreateTypeLib2_Release(lib);
    return hr;
}

int main(void)
{
    HMODULE rpc = LoadLibraryW(L"rpcrt4.dll");
    union { FARPROC address; CreateStub create_stub; } entry = {
        .address = rpc ? GetProcAddress(rpc, "CreateStubFromTypeInfo") : NULL,
    };
    CreateStub create_stub = entry.create_stub;
    if (!create_stub) return 2;
    ITypeLib *standard;
    ITypeInfo *unknown;
    if (FAILED(LoadTypeLibEx(L"stdole2.tlb", REGKIND_NONE, &standard))) return 3;
    HRESULT hr = ITypeLib_GetTypeInfoOfGuid(standard, &IID_IUnknown, &unknown);
    ITypeLib_Release(standard);
    if (FAILED(hr)) return 4;
    VARTYPE types[] = {VT_I4, VT_BSTR, VT_LPSTR};
    int result = 0;
    for (unsigned i = 0; i < sizeof types / sizeof types[0]; ++i) {
        HRESULT stub = E_FAIL;
        hr = test_type(types[i], unknown, create_stub, &stub);
        printf("VT=%u metadata=0x%08lx stub=0x%08lx\n", types[i],
                (unsigned long)hr, (unsigned long)stub);
        if (FAILED(hr) || (i < 2 && FAILED(stub))) result = 5;
    }
    ITypeInfo_Release(unknown);
    FreeLibrary(rpc);
    return result;
}
