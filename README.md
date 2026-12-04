# SRazer

![SRazer logo](assets/readme/banner.png)

SRazer is an experimental Linux audio panel built in Rust with a native GPUI interface and a C++ hardware layer. It was developed and tested on the **Razer Kraken Ultimate** (USB ID `1532:0527`). Other Razer headsets may be detected. They need hardware validation, especially for the THX button and white LED.

## Download and install

[Download SRazer from GitHub Releases](https://github.com/eusoupremissa/SRazer/releases).

| Format | x86-64 | ARM64 |
| --- | --- | --- |
| Ubuntu and Debian | `amd64.deb` | `arm64.deb` |
| Fedora and compatible RPM distributions | `x86_64.rpm` | `aarch64.rpm` |
| AppImage | `x86_64.AppImage` | `aarch64.AppImage` |

The packages target Ubuntu 24.04 and current compatible distributions. SRazer needs PipeWire, WirePlumber, ALSA utilities, GTK 4 and GLib 2.80 or newer. The AppImage uses these host dependencies. Choose the matching file for your architecture.

- **Ubuntu or Debian:** Run `sudo apt install ./srazer_VERSION_ARCH.deb`.
- **Fedora:** Run `sudo dnf install ./srazer-VERSION-1.ARCH.rpm`.
- **AppImage:** Make the downloaded file executable with `chmod +x`, then open it. If FUSE is unavailable, run it with `--appimage-extract-and-run`. Keep it at a permanent path for the menu shortcut and optional login startup.

The native packages add SRazer to the applications menu and install the Kraken Ultimate HID rule. Reconnect the headset after installation. The AppImage creates its menu shortcut on first launch. For hardware button and LED access with the AppImage, install [the udev rule](70-kraken-spatial.rules) under `/etc/udev/rules.d/` and reconnect the headset.

## Prerelease repository updates

[Enable the signed APT or DNF prerelease repository](https://eusoupremissa.github.io/SRazer/) once to receive future experimental versions through your package manager. Both x86-64 and ARM64 are supported. The setup page contains the public signing key, its fingerprint, installation commands and instructions to disable the channel.

After setup, use `sudo apt update && sudo apt upgrade` or `sudo dnf upgrade --refresh srazer`. GNOME Software can show the application, icon and updates when the distribution has its native PackageKit backend enabled. AppStream catalogs are included in both repositories. AppImages remain portable downloads and are not managed by APT/DNF. This channel contains **prereleases**, not stable releases.

## Audio controls

- **THX 7.1 works on Linux** with a local profile measured from the original Kraken Ultimate THX engine. SRazer processes eight channels at 48 kHz and switches to its virtual output. Stereo switches back to the physical Razer output.
- **Ten-band equalizer** with a draggable curve, independent playback and microphone settings, and presets for games, movies, music and voice. Playback EQ is applied directly to the THX path. Stereo and microphone EQ provide dedicated endpoints.
- **Independent EQ editing** restores the daemon's playback and microphone curves when the window opens. Applying microphone EQ again updates its existing source in place. Kraken Ultimate playback uses the verified Synapse Game, Movie and Music slider presets; these are not applied automatically to other models. The native EQ remains an approximation of the OEM processing, as detailed in [RESEARCH.md](RESEARCH.md).
- **Channel diagnostics** provide direct selection of stereo or THX 7.1 channels. Select a channel, then explicitly play its test tone or adjust its level. These controls do not move virtual speaker positions.
- **Headset controls** for playback, microphone and channels. The Kraken Ultimate button switches between THX and stereo, and the white LED indicates spatial mode.
- **Interface languages:** English, Portuguese, Spanish, Italian, Russian, German, French, Japanese and Polish. The language button at the top switches immediately and remembers your choice. Automatic mode follows the Linux message locale (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`), falling back to English for unsupported languages. Return to Automatic to follow the system again. The preference is stored separately in `$XDG_CONFIG_HOME/srazer/desktop-language` (or `~/.config/srazer/desktop-language`). Audio endpoint names stay unchanged so they match the mixer. This applies to the GPUI interface; the legacy `--classic` GTK panel is unchanged.
- **Desktop integration** with light and dark themes, a tray control where supported, and optional startup at graphical login.

## Screenshots

| Spatial audio | Playback |
| --- | --- |
| ![Spatial audio in the light theme](assets/readme/spatial-light.png) | ![Playback controls](assets/readme/playback.png) |
| **Channels** | **Microphone** |
| ![Channel controls](assets/readme/channels.png) | ![Microphone controls](assets/readme/microphone.png) |
| **Equalizer** | **Devices** |
| ![Ten-band equalizer](assets/readme/equalizer.png) | ![Devices and startup controls](assets/readme/devices.png) |
| **Dark theme** | |
| ![Spatial audio in the dark theme](assets/readme/spatial-dark.png) | |

## THX setup and research

The release needs a locally generated THX profile. The project explored the Synapse 3 offline installer and Synapse 4 package layout, the Kraken 0527 Windows playback and microphone APOs, the VSSrv COM service and its `GetHRTFInfo` call under Wine, and the original engine's binaural processing and game-specific acoustic profiles. USB HID captures and analysis of Razer's device middleware identified the physical button event and white LED command. An isolated PipeWire comparison reproduced the measured OEM output with a relative RMS error of about 0.000002.

The current app ships the fixed measured-profile renderer. The Windows APO settings path and automatic per-game profiles remain research. Read [RESEARCH.md](RESEARCH.md) for the methods, measurements and known gaps. The probe is available in the source tree. Prepare the needed OEM files locally.

To generate the profile, compile the probe with `x86_64-w64-mingw32-gcc -municode tools/apo/spatial-direct.c -lbcrypt -o spatial-direct.exe`. In an isolated Wine session, pass the absolute Windows paths of the verified OEM DLL, the generated Kraken configuration and the raw response file. Then validate and install the response for your user:

```sh
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}/srazer"
mkdir -p "$data_dir"
python3 tools/apo/make-thx-profile.py thx-responses.f32 "$data_dir/thx-0527.wav"
```

## Build from source

Install a recent Rust toolchain, a C++17 compiler, GTK 4 and GLib/GIO 2.80 development files, plus the Wayland, XKB Common, fontconfig and Vulkan development libraries.

```sh
cargo test --locked
cargo build --release --locked
cargo build --release --locked --manifest-path desktop/Cargo.toml
install -D -m 755 desktop/target/release/srazer-desktop target/release/libexec/srazer-ui
./target/release/srazer
```

## Development workflow

The repository has two Rust packages: the backend at the root and the GPUI frontend in `desktop/`. Keep both lockfiles and use `--locked`.

For interface work, run `cargo test --locked --manifest-path desktop/Cargo.toml`. Run the frontend without `--backend` for a preview that cannot control audio. Rebuild both release binaries after backend changes, following the commands above. Local executables, build directories and release packages are excluded by `.gitignore`.

Before committing, inspect `git status --short` and `git diff`, stage only the intended source files, then review `git diff --cached` and `git diff --cached --check`. Commit and push only when ready; the upstream repository is `https://github.com/eusoupremissa/SRazer.git`.

## License

SRazer is licensed under the GNU General Public License, version 3. See [LICENSE](LICENSE).

## Contribute

SRazer needs contributors. Testing on other Razer headsets, Linux distributions and ARM64 systems is especially welcome. When reporting a problem, include the headset model, distribution, architecture and PipeWire version, plus the steps to reproduce it. [Open an issue](https://github.com/eusoupremissa/SRazer/issues).

For RGB lighting and color controls on Linux, we strongly recommend [OpenRazer](https://github.com/openrazer/openrazer).
