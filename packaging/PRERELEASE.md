Experimental Linux prerelease for x86-64 and ARM64, with DEB, RPM and AppImage packages and the SRazer icon.

- Nine interface languages with Linux locale detection and a saved manual choice.
- Independent playback and microphone equalizers, verified Kraken Ultimate playback presets, and in-place microphone filter updates.
- THX profile validation and direct channel selection.
- Signed APT and DNF prerelease repositories with AppStream metadata for software centers.

[Repository setup and updates](https://eusoupremissa.github.io/SRazer/). Updates require enabling the prerelease repository once. AppImages are portable downloads and are not updated by APT or DNF.

The packages require Ubuntu 24.04 or a compatible current Linux distribution, PipeWire, GTK 4 and GLib 2.80 or newer. The Razer Kraken Ultimate is the only headset tested on hardware; ARM64 packages are compiled and validated on native ARM64 runners, without a physical headset test. THX needs a locally generated profile; proprietary OEM files are not included. See the README and RESEARCH.md for setup and limitations.

RPM packages, repository metadata and SHA256SUMS are signed. The public signing key is available from the repository setup page. Licensed under GPL-3.0-only.
