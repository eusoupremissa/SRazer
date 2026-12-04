#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
test -n "$version"
if [[ -n ${GITHUB_REF_NAME:-} && ${GITHUB_REF_TYPE:-} == tag ]]; then
    test "$GITHUB_REF_NAME" = "v$version"
fi

case "$(uname -m)" in
    x86_64) arch=x86_64; deb_arch=amd64 ;;
    aarch64) arch=aarch64; deb_arch=arm64 ;;
    *) echo 'Expected x86_64 or aarch64' >&2; exit 1 ;;
esac

stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
cargo test --locked --release
cargo test --locked --release --manifest-path desktop/Cargo.toml
cargo build --locked --release
cargo build --locked --release --manifest-path desktop/Cargo.toml

id=io.github.eusoupremissa.SRazer
icon="usr/share/icons/hicolor/256x256/apps/$id.png"
payload="$stage/payload"
output="$PWD/dist"
mkdir -p "$output"
install -Dm755 "$CARGO_TARGET_DIR/release/srazer" "$payload/usr/bin/srazer"
install -Dm755 "$CARGO_TARGET_DIR/release/srazer-desktop" "$payload/usr/libexec/srazer/srazer-ui"
strip --strip-unneeded "$payload/usr/bin/srazer" "$payload/usr/libexec/srazer/srazer-ui"
install -Dm644 "packaging/$id.desktop" "$payload/usr/share/applications/$id.desktop"
install -Dm644 "packaging/$id.metainfo.xml" "$payload/usr/share/metainfo/$id.metainfo.xml"
appstreamcli validate --no-net "$payload/usr/share/metainfo/$id.metainfo.xml"
install -Dm644 assets/srazer.png "$payload/$icon"
install -Dm644 70-kraken-spatial.rules "$payload/usr/lib/udev/rules.d/70-kraken-spatial.rules"
install -Dm644 LICENSE "$payload/usr/share/licenses/srazer/LICENSE"
desktop-file-validate "$payload/usr/share/applications/$id.desktop"
for program in "$payload/usr/bin/srazer" "$payload/usr/libexec/srazer/srazer-ui"; do
    dependencies=$(ldd "$program")
    if [[ "$dependencies" == *'not found'* ]]; then
        printf '%s\n' "$dependencies" >&2
        exit 1
    fi
done

rpm_dir="$stage/rpmbuild"
rpmbuild -bb --define "_topdir $rpm_dir" --define "srazer_version $version" \
    --define "payload $payload" --define '__os_install_post %{nil}' packaging/srazer.spec
rpm_file="$rpm_dir/RPMS/$arch/srazer-$version-1.$arch.rpm"
rpm -qlp "$rpm_file" | grep -Fx "/usr/share/applications/$id.desktop"
rpm -qlp "$rpm_file" | grep -Fx "/$icon"
rpm -qlp "$rpm_file" | grep -Fx "/usr/share/metainfo/$id.metainfo.xml"
install -m644 "$rpm_file" "$output/"

mkdir "$payload/DEBIAN"
cat > "$payload/DEBIAN/control" <<CONTROL
Package: srazer
Version: $version
Architecture: $deb_arch
Maintainer: Eduardo <38409257+eusoupremissa@users.noreply.github.com>
Section: sound
Priority: optional
Depends: libc6 (>= 2.39), libgtk-4-1, libglib2.0-0t64, libxkbcommon0, libfontconfig1, libwayland-client0, libvulkan1, pipewire, pipewire-bin, wireplumber, alsa-utils
Description: Experimental Razer headset audio controls
 Stereo, spatial audio and equalizer controls for Razer headsets.
CONTROL
deb_file="$output/srazer_${version}_${deb_arch}.deb"
dpkg-deb --root-owner-group --build "$payload" "$deb_file"
test "$(dpkg-deb -f "$deb_file" Architecture)" = "$deb_arch"
dpkg-deb --fsys-tarfile "$deb_file" | tar -tf - > "$stage/deb-files"
grep -Fx "./$icon" "$stage/deb-files"
rm -r "$payload/DEBIAN"

install -m755 packaging/AppRun "$payload/AppRun"
ln -s "usr/share/applications/$id.desktop" "$payload/$id.desktop"
ln -s "$icon" "$payload/$id.png"
ln -s "$id.png" "$payload/.DirIcon"
appimage="$output/SRazer-$version-$arch.AppImage"
ARCH="$arch" APPIMAGE_EXTRACT_AND_RUN=1 "${APPIMAGETOOL:-appimagetool}" "$payload" "$appimage"
(
    cd "$stage"
    "$appimage" --appimage-extract >/dev/null
    cmp "$payload/.DirIcon" squashfs-root/.DirIcon
    cmp "$payload/usr/bin/srazer" squashfs-root/usr/bin/srazer
    cmp "$payload/usr/share/applications/$id.desktop" "squashfs-root/$id.desktop"
)
