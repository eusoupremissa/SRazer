# Kraken Ultimate interoperability research

## Original THX Spatial Audio

The official Synapse 3 offline installer contains the device-specific package `THXAPO-USB_KrakenUltimate-0527-kylie-refresh_v3.0.36.0.exe`, Kraken 0527 presets, `PID0527Drv_v0.1.2.0.exe`, and `PID0527MW_v24.0.1.031914.exe`. The embedded packages were unpacked statically. The outer installer has SHA-256 `ccacb8c1d6396b84cacb570f50656e85c472a80643f3606f46eb8acb3ed2b5b4`. [Razer installer](https://cdn.razersynapse.com/17192813385HAl11uKRazer_1319_0Setup_v3.9.0630.062502.exe) · [Offline installer index](https://github.com/TicTac7x/razer-synapse-3-offline-setups)

`THXUSBAPO.inf` version 3.0.36.0, dated November 2023, binds the package to `USB\VID_1532&PID_0527&MI_00` and specifies `THX\usb\1532\0527\thx_spatial.conf.json`. `THXRTAPO.inf` registers the following Audio Processing Objects (APOs).

| Path | Binary | SHA-256 |
| --- | --- | --- |
| Playback | `THXOutAPO-SSE2-v3.dll` | `b24535a4be272b65d5232a4bf54c88ce658f92fdc3f8b7da2d291c7eb86e5646` |
| Capture | `THXMicAPO-SSE2-v3.dll` | `1bc6af05406643ee61333e065cebae6b6c2fc3c3c17ea5098c3e641ea8b02b91` |

The playback DLL exports `DllGetClassObject`. The playback registration includes stream CLSID `{C792E395-BD30-472D-9A2F-2783D7FAF812}` and mode CLSID `{68650828-CA0F-4196-9096-5F50931AF10A}`. The September 2019 INF names older binaries `THXHPAPO0527.dll` and `THXMICAPO0527.dll` and gives the playback and capture CLSIDs `{D074253E-CAAC-4EBA-934B-E86ADE064688}` and `{2BCA9475-562B-4A42-95DF-0A6C2478AEA3}`, respectively. The Windows audio engine hosts APOs as user-mode COM components. A compatibility host still needs to reproduce COM activation, format negotiation, and the initialization needed before `APOProcess` can be exercised with PCM. No Windows binaries were run or distributed. [2019 INF mirror](https://www.runonpc.com/razer-kraken-ultimate-driver-downloads-update/) · [Microsoft APO architecture](https://learn.microsoft.com/windows-hardware/drivers/audio/audio-processing-object-architecture) · [LockForProcess contract](https://learn.microsoft.com/en-us/windows/win32/api/audioenginebaseapo/nf-audioenginebaseapo-iaudioprocessingobjectconfiguration-lockforprocess)

The separate THX Spatial Audio 2.0.1.21 installer yielded configuration and service libraries using `THXServiceApi.dll` and `THXServiceApiLite.dll`. Its inner installer `RZTHXSpatialAudio-Driver.exe` (SHA-256 `76ff0a5b7867c31de15b679ecea5bda82373766b7a77f1dad05f269d665ab514`) installs the virtual `ROOT\RZTHXSpatial` device with eight channels at 48 kHz. It includes `RZTHXSpatial.sys`, helper and service components, and the `RZTHXHPAPO.dll` COM object `{9F114604-4D13-490D-9E94-B0D43804451D}`. No direct PCM entry point was identified in the inspected service libraries. The Synapse App Engine 4.0.896 package contained Electron and HID/USB modules. The initial 45 public Synapse Web scripts used WebHID for discovery and had no literal Kraken or THX references. [Standalone installer](https://manifest-assets.razersynapse.com/1767852671ylY8NWN2THXSpatialAudioSetup-v2.0.1.21.exe) · [Razer package catalog](https://discovery3.razerapi.com/api/v1/endpoints?tag=prod) · [Synapse Web](https://synapse.razer.com/dashboard/)

## Physical THX button and white LED

A passive capture on the connected Kraken Ultimate recorded the HID input report `02 10 00` once per press across six presses. SRazer reads that interface and applies the event to its KEMAR spatial audio toggle. The local HID descriptor declares separate output reports for mute, hook, microphone, and ring indicators (`0x09`, `0x17`, `0x21`, and `0x1A`). Razer documents the dedicated THX button and its status indicator. The Microsoft HID CAB for interface `MI_03` uses the standard Windows HID driver and a coinstaller. [Razer Kraken Ultimate](https://www.razer.com/gaming-headsets/razer-kraken-ultimate) · [Microsoft HID CAB](https://www.catalog.update.microsoft.com/ScopedViewInline.aspx?updateid=685f3a80-5f3d-4361-b25e-5351f3dce5f9)

Static analysis of `RzCtl_0527.dll` (SHA-256 `82d2712966f3fb7c2ffdc022d035719ebd53f834797eaf77267f5d25104573f7`) traced the `SetVirtualSurround` path that logs the result of the LED operation. Slot `0x318` of the `CProtocol_KylieRefresh` vtable resolves to RVA `0x40A30`. The routine zeroes a 37-byte buffer, sets byte zero to report ID `0x50`, and sets byte one to `0x01` for on or `0x00` for off. The call resolves to the Windows API `HidD_SetOutputReport`. The connected device's HID descriptor declares eight payload bytes for output report `0x50`. The Windows buffer size and descriptor payload length describe different layers. The transfer length and transport still need hardware validation.

The five public PCAPs attached to OpenRazer issue 1076 cover volume, RGB on and off, brightness, spectrum, and breathing. The RGB trace contains `SET_REPORT` with `wValue=0x0240`. Inspection with `tshark` found no corresponding `wValue=0x0250` transfer or decoded report `0x50` in any of the five files. The white LED command is supported by static analysis of the device middleware and remains unconfirmed by a public capture or hardware test. No HID output report was sent during the investigation. [OpenRazer capture set](https://github.com/openrazer/openrazer/issues/1076)

## Linux implementation and validation

The connected device identified as `1532:0527` on Fedora with PipeWire 1.4.11 and WirePlumber. Interfaces 0 through 2 use `snd-usb-audio`. Capture uses endpoint `0x81` and playback uses `0x01`. Both expose stereo S16_LE PCM at 8, 16, 24, 32, 44.1, and 48 kHz. Interface 3 uses `usbhid` with input endpoint `0x84`. The 244-byte descriptor separates consumer controls, telephony, and vendor data. OpenRazer recognizes the same model and exposes RGB effects using its own Kraken driver. [OpenRazer driver](https://github.com/openrazer/openrazer/blob/master/driver/razerkraken_driver.c) · [Headset lighting features](https://github.com/openrazer/openrazer/blob/master/daemon/openrazer_daemon/hardware/headsets.py)

SRazer binds a PipeWire virtual sink to the headset's physical stereo output, with fallback disabled. The filter maps eight source positions through sixteen MIT KEMAR HRTF convolutions and mixes them to stereo. A silent graph test on the headset confirmed the virtual input and physical output links. A separate PipeWire instance with a private socket and no ALSA modules loaded the microphone equalizer graph and published a mono source. The control panel was exercised in light and dark themes using simulated audio commands. The GNOME tray registered and reopened the same background instance. The settings switch controls XDG startup at graphical login. Unit tests cover device identity, channel mapping, button reports, equalizer generation, and autostart. The original THX effect and acoustic equivalence remain unverified. The source verification for this release did not change the current volume or audio output. [PipeWire filters](https://docs.pipewire.org/page_module_filter_chain.html) · [MIT KEMAR measurements](https://sound.media.mit.edu/resources/KEMAR.html) · [XDG Autostart](https://specifications.freedesktop.org/autostart/latest/index.html)

## Isolated Wine compatibility test

The OEM playback DLL was extracted again from the hash-matched Synapse package. The C# inspection tool verified the AMD64 PE, the `DllGetClassObject` export, the documented SHA-256, and five static imports (Kernel32, User32, Advapi32, Ole32, and OleAut32). The package also ships separate PDBs for the APO and DSP.

The [C probe](tools/apo/probe.c) uses the class factory directly in a disposable Wine prefix. It does not register a DLL, run the installer, open audio clients, or start a PipeWire graph. The test disabled Wine audio drivers, kept PipeWire and Pulse servers unreachable, and set ALSA to a null sink. Both the stream and mode classes loaded and returned `S_OK` for the factory, instance, configuration interface, and real-time processing interface. Their `Initialize` vtable targets were RVA `0x37c10` and `0x206f0`, respectively.

| Initialization input | Both playback classes |
| --- | --- |
| Base APO header only | `0x80070057` (`E_INVALIDARG`) |
| System Effects 2, empty in-memory property stores and zero-device collection | Called `IMMDeviceCollection::Item(0)` and returned `0x80070490` (`ERROR_NOT_FOUND`) |

With a null collection the stream class dereferenced it, matching the disassembly around RVA `0x3836a`. The probe now supplies an explicit empty collection and reports the failure without a crash. This identifies a concrete prerequisite for both classes. They expect a COM endpoint and its properties from the Windows audio engine even in discovery mode. PCM negotiation, `LockForProcess`, and real-time processing have not yet been reached. [Microsoft APO initialization](https://learn.microsoft.com/en-us/windows/win32/api/audioenginebaseapo/nf-audioenginebaseapo-iaudioprocessingobject-initialize) · [LockForProcess contract](https://learn.microsoft.com/en-us/windows/win32/api/audioenginebaseapo/nf-audioenginebaseapo-iaudioprocessingobjectconfiguration-lockforprocess)

To reproduce with a MinGW C compiler, build the probe with `x86_64-w64-mingw32-gcc -municode tools/apo/probe.c -lole32 -lpropsys -luuid -o probe.exe`. Pass the absolute Windows path to the extracted playback DLL and one of the two playback CLSIDs. Add the `effects2` argument for the collection test. Use a disposable Wine prefix with the audio session isolated as described above.

## White LED transport on Linux

The C++ HID transport reads the verified Kraken button reports and checks the open file descriptor's USB identity before sending output. It parses the actual descriptor for report `0x50`, then uses Linux `HIDIOCSOUTPUT` for the control transfer. The userspace buffer is nine bytes: the report ID plus eight descriptor payload bytes. The tests verify on, off, rejection of the wrong device or report length, and propagation of an I/O error. The LED tracks publication and teardown of the KEMAR graph. The standalone `--led` diagnostic only uses HID and does not change an audio control.

In the initial session, `/dev/hidraw0` was restricted to root with mode `0600` and no session ACL. No live LED command was sent during that round. [Linux hidraw reference](https://github.com/torvalds/linux/blob/master/Documentation/hid/hidraw.rst)

## White LED verified on the headset

After the local user granted a temporary read/write ACL on the Kraken hidraw node (USB 1532:0527, interface 03), the running daemon reported writable HID access. The standalone LED diagnostic sent the on and off reports over the control endpoint. The user visually confirmed both transitions. We restored the lamp to off, its initial state. The test did not press the hardware button, toggle the spatial route, or change the volume or output. This verifies the firmware command independently of spatial routing. A temporary ACL disappears when the headset is reconnected.

## Original APO processes PCM under Wine

A fresh Wine prefix restored the standard Windows MMDeviceEnumerator registration. The earlier class registration failure was reproduced in the incomplete prefix only. The probe now supplies a synthetic IMMDevice with an ID and memory-only property stores. It never opens a playback stream, selects a default endpoint, or reads audio from hardware. Both OEM playback classes initialized in render mode. For the actual sample exchange, the probe uses the SDK connection structures and a minimal IAudioMediaType implementation. Input and output are private buffers with interleaved float32 at 48 kHz. [APO initialization contract](https://learn.microsoft.com/windows/win32/api/audioenginebaseapo/ns-audioenginebaseapo-apoinitsystemeffects2) · [Audio media type](https://learn.microsoft.com/windows/win32/api/audiomediatype/nn-audiomediatype-iaudiomediatype)

The OEM configuration utility in the signed package exported the device configuration for USB 15320527. The JSON identifies itself as `1532-razer-0527-kylie-refresh-generic-V2` and has SHA-256 `cfe3bcb08a65980c10925c7a77c4699a02ee494a995bd5db3be9a5aea68c1096`. In the synthetic endpoint's property store the probe supplies the OEM output type `VSHP`, the generated file path, and the standard enabled-system-effects setting. Property tracing confirmed the mode class read both THX fields, and the Wine file trace confirmed it opened the generated file. The exact per-game presets were extracted separately from the OEM preset MSI for inspection. They include fields such as `spatialEnabled`, `spatialProcessingMode`, and `emitterPositions`. The generic configuration utility output did not activate any of those presets.

| Class | Format | Result |
| --- | --- | --- |
| Host stream effect | Stereo to stereo | Unchanged stereo impulse, zero latency |
| Host stream effect | 7.1 to stereo | Eight single-sample channel responses with matrix gains and zero tail energy |
| Host mode effect | Stereo to stereo | Delayed impulse in the same channel, zero cross-channel energy, reported latency 10.6666 ms |
| Host mode effect | 7.1 to stereo | `LockForProcess` returned `0x887d0003` (format unsupported) |

The final buffer test used 16 blocks of 512 valid frames per channel, each with an isolated impulse at level 0.25 in its first block. Subsequent zero-valued blocks were marked valid so the mode effect could emit delayed data. The stream and mode classes returned valid PCM under their supported formats. The mode class exposed IAudioSystemEffects3 and returned zero controllable effects after loading the OEM configuration, leaving no exposed virtual-surround toggle through that API in this environment. The test therefore establishes execution of the original APO and its basic PCM path. Enabling and verifying the binaural THX preset and integrating the effect with PipeWire remain open.

The OEM PDB contains `CVSOutAPOMFXBase::GetHRTFData` and `thx::THXSignalFlow::setSpatialEnabled`. The DLL and OEM service share the embedded `common_definitions.proto` schema, including `THXMessage`, `Register`, `SetPreset`, `ResetPreset`, and `StateChangeResult`. The DLL also exports `thx::Spatial::process` through its C++ ABI. The OEM service also contains THX parameter and user-state identifiers. These are candidates for tracing how the selected preset reaches the APO. Neither service execution nor the C++ ABI was tested in this work.

Use the probe modes `pcm-stereo` and `pcm-7.1` to repeat the sample test. An optional absolute Windows path to the generated OEM JSON supplies the endpoint properties. Keep the Wine prefix and the audio isolation setup separate from the desktop session. No vendor binary or data file is included in SRazer.

## Physical switch and LED verified without an audio route change

The in-daemon LED diagnostic exchanges the physical button event for a lamp-only transition. The normal spatial toggle is unavailable while the diagnostic is active. Two live button presses produced two input events. The user confirmed that the first press lit the white lamp and the second extinguished it. The physical Kraken stereo node stayed the default sink, its volume reading matched before and after, and the KEMAR graph remained inactive throughout the test. Eight Rust tests passed, including report matching and the diagnostic toggle state.

## Activation path in the OEM playback symbol file

The OEM PDB maps `CVSOutAPOMFXBase::GetControllableSystemEffectsList` to RVA `0x237b0` and `SetAudioSystemEffectState` to RVA `0x237c0`. Disassembly confirms that the first method always returns an empty list and the second always returns `E_NOTIMPL`. This behavior is in the OEM DLL.

For this build, the two direct call sites to `thx::THXSignalFlow::setSpatialEnabled` are RVAs `0x2d7c1` and `0x2f7a5`, both in `CVSOutAPOMFXBase::AsynchronousEventLoop`. The same event loop references the OEM diagnostic message for loading basic processing parameters when `VSSrv` is unavailable. The APO and service both embed the common preset message schema. Together these observations identify the service and asynchronous event stream as the next interface to investigate for binaural activation.

### VSSrv isolated execution

The service's embedded COM registration identifies the THX output interface `IVSSrvTHXOutMFXAPO` (IID `{D005A1D6-70C7-4B81-982B-97183D8B8B80}`) and its local class `{79CCF603-F1D0-48F3-A355-F17CAE0DA827}`. The service DLL dependencies, executable, and registry were kept in a disposable Wine laboratory with no network, no audio device nodes, and no live desktop session bus. Running just the service registration created the class but left the APO in its basic processing mode.

Launching the OEM server with its embedding option published `Global\VSOutAPOParamUpdateEvent`. The APO then connected to the exact OEM class and obtained the interface proxy. The final pending RPC was vtable slot 5, which the OEM type library identifies as `GetHRTFInfo`. It did not return within the probe timeout. Static analysis of `CVSSrvTHXOutMFXAPO::GetHRTFInfo` (service RVA `0xb59e0`) shows it checks the user session, calls `ImpersonateLoggedOnUser`, and attempts to open the user's HRTF file under local application data. The precise cause of the pending RPC is still unconfirmed. No binaural output was produced by this configuration.

## Direct execution of the original THX spatial engine

A separate virtual desktop created with Xvfb and the OEM helper did not change the APO's delayed stereo response. The alternative route calls the original OEM spatial engine directly, avoiding the VSSrv control path. The input DLL SHA-256 is `b24535a4be272b65d5232a4bf54c88ce658f92fdc3f8b7da2d291c7eb86e5646`. The matching PDB establishes the emitter configuration layout (80 bytes), the Spatial object layout (64 bytes), the Headphones5 mode identifier 11, and the exact constructor ABI. The executable uses the original DLL's Spatial constructor and process methods, its Studio room instance, and its default EngineSpecific object. No user-specific HRTF blob was passed. This configuration still produced a stable binaural response.

The eight emitters are FL, FR, FC, LFE, RL, RR, SL, and SR, at the azimuths +30, −30, 0, 0, +140, −140, +100, and −100 degrees. The probe used 48 kHz, a block size of 512, and 32 blocks to measure each emitter separately. Both ears received energy from each emitter. Each response had its last sample above `1e-7` at frame 3981 or earlier. The validation script keeps 4096 samples and verifies that the linear sum of the individual responses reproduces a separate simultaneous two-channel render. Relative RMS error was `5.82e-08`.

The private PipeWire test then activated the SRazer THX graph against a virtual stereo hardware fixture. It played the same synthetic signal and recorded its output from the monitor ports. After aligning only the integer start delay, the relative RMS error versus the original motor output was `2.03e-06`. The private default output and volume were identical before and after the test. No host audio output was exposed to the test. The generated profile is kept locally and is not part of the project's code.

The verified renderer is one fixed binaural profile. The result establishes native Linux playback of the measured OEM filter. It does not measure or cover per-game switching, individual HRTF overrides, or calibration for unrelated headsets. The VSSrv RPC path remains an independent route for research into those functions.

## Game preset spatial validation

The OEM preset archive contains 76 Kraken Ultimate Headphones5 entries with game-specific room, emitter, EQ and upmix data. The probe now accepts room dimensions, wall reflectivity and eight ordered emitter positions. The public C++ room constructor accepts those values together with the preset room name. The original spatial renderer is unchanged.

Apex Legends Competitive and Immersive rendered at 48 kHz in blocks of 512. A single warmed engine instance gave an impulse-based prediction of the independent stereo reference for both variants with relative RMS error of `5.85e-08`. Both profiles required 32768 taps at a `1e-7` tail threshold. The measured center-channel responses differed by relative RMS error of `0.97431`, consistent with the different OEM center emitter distances.

The native PipeWire path reproduced the mixed OEM output for both presets with relative RMS error of `4.2e-06`. The comparison aligned the output by the integer capture delay. Signals flowed through a private virtual stereo target. Neither selection nor removal changed the test session's default route or volume. The native profiles cover the acoustic spatial parameters of the tested entries. Preset EQ and upmix still require a separate reference against the full APO signal flow.

The independent playback equalizer uses two ten-band biquad chains. A left-only impulse with a +12 dB adjustment at 1 kHz matched the theoretical peaking response and produced zero right-channel leakage in the isolated PipeWire capture. The input and output defaults are left to the audio session.

## OEM service and routing follow-up

The fresh Wine prefix reproduced the pending slot 5 RPC. Server-side tracing showed method dispatch into the OEM code and a critical-section wait at service RVA `0x30d960`. Reading the section in the isolated process showed zero initialization and no owning thread before the call. Initializing that section in memory in a disposable process made `GetHRTFInfo` return success with zero timestamp and size. The APO initialized and accepted the test buffer, then passed the stereo impulse through without spatializing it.

The general OEM settings COM interface could be created and initialized. `SetProcessingState` returned `0x8000ffff`. Wine also rejected `IVSSrvTHXSettings` while creating its COM stub because its type library includes `VT_LPSTR` parameters. The trace reported an unsupported type 30 and `0x80004001`. The temporary memory experiment is for diagnosis only. The installed SRazer still uses the measured native profiles.

In the latest routing test, toggling THX on automatically selected the THX virtual sink in a private PipeWire session. Toggling it off restored the previous sink. A manual default change persisted across game profile switching and deactivation. The physical test sink's volume stayed constant throughout. The GPUI lists virtual sinks under both playback and devices and reports the number of actively linked audio streams.

## Isolating the Wine typelib failure

The previous OEM trace identified `VT_LPSTR` (type 30) as the failure while Wine built the stub for `IVSSrvTHXSettings`. Wine 11.0's `get_param_info` and `write_type_tfs` in `dlls/rpcrt4/ndr_typelib.c` handle the BSTR form but have no branch for LPSTR. [Wine 11.0 source](https://github.com/wine-mirror/wine/blob/wine-11.0/dlls/rpcrt4/ndr_typelib.c)

A new synthetic probe builds an IUnknown-derived interface in memory and passes its type metadata directly to Wine's `CreateStubFromTypeInfo`. It uses no OEM payload. With Wine 11.0 Staging in an isolated prefix, the metadata was accepted in all three cases. Stub creation succeeded for `VT_I4` and `VT_BSTR` and returned `0x80004001` for `VT_LPSTR`. Wine logged the unhandled type in both format-generation routines. This reproduces the failure independently of the THX server's session initialization. The OEM settings path is still blocked. The next compatibility experiment is to test native NDR support for the ANSI string argument, including a round trip before retrying the OEM interface.

Build the diagnostic with `x86_64-w64-mingw32-gcc tools/apo/wine-typelib-probe.c -loleaut32 -luuid -o wine-typelib-probe.exe`. Run it in an isolated Wine prefix and compare the three reported HRESULTs. The synthetic probe neither registers a COM class nor sends audio.

## Current application scope

Historical mentions of KEMAR and the Apex Legends profiles above describe earlier research and application versions. The current application exposes Stereo and the measured OEM THX profile. A private PipeWire test used a simulated Razer headset and an Intel S/PDIF sink. Starting THX selected the virtual output. Selecting Stereo returned to the headset even when S/PDIF was previously selected. The common button-toggle entry point followed the same path, and physical volume remained constant.

## Synapse EQ and THX follow-up — 2026-12-03

### Recovered evidence

The official `Razer_1319_0Setup_v3.9.0630.062502.exe` was downloaded again and unpacked statically. Its SHA-256 remains `ccacb8c1d6396b84cacb570f50656e85c472a80643f3606f46eb8acb3ed2b5b4`. The two WiX containers in the bundled THX installer were extracted without running the installer. The driver archive recovered the same `THXOutAPO-SSE2-v3.dll` hash documented above. The playback PDB SHA-256 is `3fe200e0494d1581b32fe40fa6b3b4d9066fd9d8f19422493c01e4af3e30b20b`. Its GUID matches the DLL CodeView record (`5356E570-2591-43AC-A469-6C78DA588ED8`), but the bundled PDB reports age 2 while the DLL records age 1. The symbol table below is therefore a research locator, not a newly verified callable ABI. No new production offset or constructor call is based on it.

LLVM 21.1.8 `llvm-pdbutil dump -publics -section-headers` located the following symbols. Section 1 starts at RVA `0x1000`; the offsets below include that section base. Disassembly was performed with `objdump -d -Mintel` on the hash-verified DLL.

| Symbol | RVA |
| --- | --- |
| `thx::THXSignalFlow::setUserEqGains` | `0xb8a30` |
| `thx::HeadphonesProcessor::setUserEqGains` | `0xcfba0` |
| `thx::FastEqualizer::getFilterForEQTargets` | `0x438ea0` |
| `thx::FastEqualizer::setEqTargets` | `0x43c4a0` |

The distributed `THXRTSCU/thx_spatial.conf.json` contains a HeadphonePath FastEqualizer with 31 third-octave bands, a 31 by 61 fitting matrix, level-dependent quadratic Q coefficients and named target curves. It also contains a `PostSpatialGain` of 6 dB and several DRC configurations. These are available configuration values, not proof that every stage is enabled in a particular Synapse session. The game presets contain a separate 31-value `eqCurve` and explicit upmix settings; the examined Apex Competitive preset disables stereo-to-5.1 upmix.

Consequently, ten independent Q=1.4 peaking filters do **not** establish equivalence to the full OEM equalizer. Likewise, the existing spatial impulse responses reproduce the directly measured Spatial object, not the entire APO signal flow, its compressors, game EQ or gain staging. No OEM fitting matrix, DLL, PDB or preset archive is added to the repository, and the measured THX convolution is not replaced by an unverified reconstruction.

### Verified Kraken Ultimate slider presets

The package's `Defaults/1319/StandardGame.xml`, `StandardMovie.xml` and `StandardMusic.xml` define these ten slider values, ordered 31, 63, 125, 250, 500, 1000, 2000, 4000, 8000 and 16000 Hz. Omitted `Decibel` elements mean zero and agree with the corresponding complete entries in `EqualizerV3.xml`.

| Preset | Slider gains in dB | Source SHA-256 |
| --- | --- | --- |
| Game | 3, 4, 5, 0, 0, 0, 4, 3, 4, 2 | `5b9702b593f481495a10e7e3fd4d44c73d16afe41730689d89077de6a84fd570` |
| Movie | 3, 3, 3, 1, 4, 3, 3, 1, 3, 3 | `fa908aa2d7bda42eb9116f5e879daf8739de3b609c83b5d4287f122992ece189` |
| Music | 4, 4, 4, 0, 0, 1, 2, 3, 4, 0 | `6cd1693e1d2081cbfeb44451922f85744899560d4a53c83f1d15cc76b534546a` |

SRazer now selects these slider values only for verified USB `1532:0527` playback. Other models and microphone EQ retain their previous generic presets. Matching slider values does not imply matching the OEM 31-band transfer function. The GUI keeps independent playback and microphone drafts and restores the daemon's applied curves when first opened. Microphone curve changes update the existing filter controls rather than destroying and recreating the virtual source.

### What “Channels” corresponds to

The [original Kraken Ultimate guide](https://dl.razerzone.com/master-guides/RazerSynapse3/KRAKENULTIMATE-en.pdf), pages 12–13 as printed, shows positional calibration under Mixer, alongside THX controls. `CalibrationV3.xml` in the recovered package describes seven speaker angles and a subwoofer: rear ±150°, side ±90°, front ±30° and center 0°, with per-position adjustment ranges. Its SHA-256 is `281111331aed31d23e851aa62dffeee3820739bfe2f0a73146b30ef0a18aa02d`. The 2024 device ViewModel instead references `THXV3DemoControlDataContext` and `EqualizerWithoutGamePresetsControlVM`; finding a legacy defaults file alone does not prove an exposed calibration control in every current Synapse release.

SRazer's channel volumes and test tone are a diagnostic, not that positional calibration. The new panel provides direct selection of the available two physical stereo channels or eight virtual THX channels, preserves the existing level/test operations, and states that level does not move spatial position. Selecting a tile does not play a tone or change audio. No speculative angle editor or removal of Channels is introduced.

### Compatibility and remaining work

The physical output selection remains based on Razer device identifiers and explicit endpoint identity, not descriptions or model-name guesses. USB IDs now accept numeric, hexadecimal-string and decimal-string forms published by PipeWire. HID commands and white-LED writes remain guarded to the independently verified Kraken Ultimate. The THX-ready indicator now validates the full bounded 48 kHz/16-response profile before enabling the mode, including byte rate, channel layout, finite samples and a response in each ear.

Universal headset support is a project goal, not a result proven by one Kraken. Generic USB software EQ paths remain available for other detected Razer models. Analog headsets cannot identify their brand through a generic sound-card endpoint, Bluetooth identifiers and profiles need dedicated fixtures, and an OEM profile measured for 0527 is not validated calibration for every other headset. A complete OEM EQ reconstruction requires isolated impulse/frequency sweeps against FastEqualizer, reconstruction of its ten-to-31 mapping and fitted biquads, and independent comparison before replacing the current approximation. Game upmix and the service/COM route remain separate open research items.

### Validation of this change

All 16 backend tests and 7 GPUI tests passed in release mode. Synthetic profile cases reject malformed byte rate, layout/subtype, missing ear responses, non-finite samples and truncated or oversized data. Frontend tests cover independent editing buffers, reopening from valid daemon state, preservation of drafts, invalid snapshots and model-scoped presets.

A new PipeWire daemon used its own 0700 runtime directory, private socket and a configuration containing no ALSA, BlueZ or device-enumeration module. Filter graphs were generated from the current Rust functions. Ports were configured explicitly because the laboratory had no session manager. A synthetic 1 kHz mono signal passed through the microphone EQ. Updating the existing virtual source to +6 dB at 1 kHz produced an RMS amplitude ratio of 0.595662, matching the existing EQ/headroom calculation. Both the source serial and all link IDs stayed unchanged. This validates the new live-update transport without recreating the source.

A separate eight-channel synthetic signal passed through the current THX graph in that private daemon. Its stereo capture matched direct FFT convolution with the installed 4096-tap measured profile, after integer alignment only: relative RMS error `2.03553e-06`, offset 2048 frames. This is a comparison with the already measured OEM response, not a fresh run of the full Windows APO. No host audio device was present in either test graph, and no command changed the physical headset, host volume, default output, microphone or LED.

### Synapse 3 versus Synapse 4

The driver examined in this session is THX 3.0.36.0 from the June 2024 Synapse 3 device package. The current [Razer comparison](https://www.razer.com/thx-spatial-audio) distinguishes THX Spatial Audio 7.1 from THX Spatial Audio+ 7.1.4, with availability restricted to selected products. This is a product/capability distinction, not evidence that installing Synapse 4 upgrades every headset's renderer. No device-specific Synapse 4 playback binary was compared with the verified 0527 DLL in this session. A Kraken Ultimate sound comparison still requires the matching driver/configuration from each installation, followed by identical-input measurements with EQ, DRC, game profiles and level settings controlled. UI generation alone cannot establish audio-engine equivalence or improvement.
