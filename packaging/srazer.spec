Name: srazer
Version: %{srazer_version}
Release: 1
Summary: Experimental Razer headset audio controls
License: GPL-3.0-only
URL: https://github.com/eusoupremissa/SRazer
Requires: pipewire
Requires: pipewire-utils
Requires: wireplumber
Requires: alsa-utils
Requires: gtk4
Requires: glib2 >= 2.80

%description
SRazer provides stereo, spatial audio and equalizer controls for Razer headsets.

%install
mkdir -p "%{buildroot}"
cp -a "%{payload}/." "%{buildroot}/"

%files
%license /usr/share/licenses/srazer/LICENSE
/usr/bin/srazer
/usr/libexec/srazer/srazer-ui
/usr/lib/udev/rules.d/70-kraken-spatial.rules
/usr/share/applications/io.github.eusoupremissa.SRazer.desktop
/usr/share/icons/hicolor/256x256/apps/io.github.eusoupremissa.SRazer.png

/usr/share/metainfo/io.github.eusoupremissa.SRazer.metainfo.xml
