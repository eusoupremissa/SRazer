#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^version = "\([^"]*\)"$/\1/p' Cargo.toml)
key=91D9BA4B0BC741CE33B3778032A0CCAA66ADA47A
origin=srazer-prerelease
base=https://eusoupremissa.github.io/SRazer
: "${GNUPGHOME:?Set an isolated signing key directory}"
test "$(find dist -maxdepth 1 -type f \( -name '*.rpm' -o -name '*.deb' -o -name '*.AppImage' \) | wc -l)" -eq 6
test "$(gpg --show-keys --with-colons packaging/repository-key.asc | awk -F: '$1 == "fpr" {print $10; exit}')" = "$key"
gpg --batch --list-secret-keys "$key" >/dev/null
stage=$(mktemp -d)
trap 'rm -rf -- "$stage"' EXIT
mkdir -p public/apt/pool/main public/apt/dists/prerelease/main/dep11 public/icons
install -m644 packaging/repository-key.asc public/repository-key.asc
install -m644 packaging/updates.html public/index.html
install -m644 assets/srazer.png public/icons/srazer.png

# Publish the same component for APT/DEP-11 and DNF/AppStream.
python3 - <<'PY'
import xml.etree.ElementTree as ET
from pathlib import Path
component=ET.parse('packaging/io.github.eusoupremissa.SRazer.metainfo.xml').getroot()
ET.SubElement(component,'pkgname').text='srazer'
for size in (64,128):
 ET.SubElement(component,'icon',{'type':'cached','width':str(size),'height':str(size)}).text='srazer.png'
root=ET.Element('components',{'version':'0.16','origin':'srazer-prerelease'})
root.append(component)
ET.ElementTree(root).write('public/catalog.xml',encoding='utf-8',xml_declaration=True)
PY
appstreamcli validate --no-net public/catalog.xml
appstreamcli convert --format=yaml public/catalog.xml "$stage/Components.yml"
gzip -n -c public/catalog.xml > "$stage/appstream.xml.gz"
for size in 64 128; do
    mkdir -p "$stage/icons/${size}x${size}"
    convert assets/srazer.png -resize "${size}x${size}" "$stage/icons/${size}x${size}/srazer.png"
    tar -cf "public/apt/dists/prerelease/main/dep11/icons-${size}x${size}.tar" -C "$stage/icons/${size}x${size}" srazer.png
    gzip -n -c "public/apt/dists/prerelease/main/dep11/icons-${size}x${size}.tar" > "public/apt/dists/prerelease/main/dep11/icons-${size}x${size}.tar.gz"
done
tar -czf "$stage/appstream-icons.tar.gz" -C "$stage/icons" 64x64 128x128
rpm --dbpath "$stage/rpmdb" --initdb
rpm --dbpath "$stage/rpmdb" --import packaging/repository-key.asc
for arch in x86_64 aarch64; do
    case "$arch" in x86_64) deb_arch=amd64 ;; aarch64) deb_arch=arm64 ;; esac
    rpm_file="dist/srazer-$version-1.$arch.rpm"
    deb_file="dist/srazer_${version}_${deb_arch}.deb"
    test -s "dist/SRazer-$version-$arch.AppImage"
    test "$(rpm -qp --qf '%{VERSION} %{ARCH}' "$rpm_file")" = "$version $arch"
    test "$(dpkg-deb -f "$deb_file" Version)" = "$version"
    test "$(dpkg-deb -f "$deb_file" Architecture)" = "$deb_arch"
    rpmsign --define "_gpg_name $key" --define "_gpg_path $GNUPGHOME" \
        --define '__gpg /usr/bin/gpg' --addsign "$rpm_file"
    rpmkeys --dbpath "$stage/rpmdb" --checksig "$rpm_file"
    mkdir -p "public/rpm/prerelease/$arch" "public/apt/pool/main/$deb_arch" \
        "public/apt/dists/prerelease/main/binary-$deb_arch"
    install -m644 "$rpm_file" "public/rpm/prerelease/$arch/"
    install -m644 "$deb_file" "public/apt/pool/main/$deb_arch/"
    createrepo_c "public/rpm/prerelease/$arch"
    modifyrepo_c --mdtype=appstream "$stage/appstream.xml.gz" "public/rpm/prerelease/$arch/repodata"
    modifyrepo_c --mdtype=appstream-icons "$stage/appstream-icons.tar.gz" "public/rpm/prerelease/$arch/repodata"
    gpg --batch --yes --local-user "$key" --armor --detach-sign "public/rpm/prerelease/$arch/repodata/repomd.xml"
    gpg --verify "public/rpm/prerelease/$arch/repodata/repomd.xml.asc" "public/rpm/prerelease/$arch/repodata/repomd.xml"
    (cd public/apt; apt-ftparchive packages "pool/main/$deb_arch" > "dists/prerelease/main/binary-$deb_arch/Packages")
    gzip -n -c "public/apt/dists/prerelease/main/binary-$deb_arch/Packages" > "public/apt/dists/prerelease/main/binary-$deb_arch/Packages.gz"
    install -m644 "$stage/Components.yml" "public/apt/dists/prerelease/main/dep11/Components-$deb_arch.yml"
    gzip -n -c "$stage/Components.yml" > "public/apt/dists/prerelease/main/dep11/Components-$deb_arch.yml.gz"
done
# Hash-addressed indexes prevent mixing package lists across repository refreshes.
while IFS= read -r file; do
    hash=$(sha256sum "$file" | cut -d' ' -f1)
    mkdir -p "$(dirname "$file")/by-hash/SHA256"
    cp "$file" "$(dirname "$file")/by-hash/SHA256/$hash"
done < <(find public/apt/dists/prerelease/main -type d -name by-hash -prune -o -type f -print)
(cd public/apt; apt-ftparchive \
    -o APT::FTPArchive::Release::Origin="$origin" \
    -o APT::FTPArchive::Release::Label='SRazer prerelease' \
    -o APT::FTPArchive::Release::Suite=prerelease \
    -o APT::FTPArchive::Release::Codename=prerelease \
    -o APT::FTPArchive::Release::Architectures='amd64 arm64' \
    -o APT::FTPArchive::Release::Components=main \
    -o APT::FTPArchive::Release::Acquire-By-Hash=yes \
    -o 'APT::FTPArchive::Release::Patterns::=main/dep11/*' \
    release dists/prerelease > "$stage/Release")
install -m644 "$stage/Release" public/apt/dists/prerelease/Release
for index in Components-amd64.yml Components-arm64.yml icons-64x64.tar icons-128x128.tar; do
    grep -F "main/dep11/$index" public/apt/dists/prerelease/Release
done
gpg --batch --yes --local-user "$key" --clearsign -o public/apt/dists/prerelease/InRelease public/apt/dists/prerelease/Release
gpg --batch --yes --local-user "$key" --armor --detach-sign -o public/apt/dists/prerelease/Release.gpg public/apt/dists/prerelease/Release
gpg --verify public/apt/dists/prerelease/InRelease
cat > public/srazer-prerelease.sources <<SOURCES
Types: deb
URIs: $base/apt
Suites: prerelease
Components: main
Architectures: amd64 arm64
Signed-By: /etc/apt/keyrings/srazer.asc
SOURCES
cat > public/srazer-prerelease.repo <<'REPO'
[srazer-prerelease]
name=SRazer experimental prereleases
baseurl=https://eusoupremissa.github.io/SRazer/rpm/prerelease/$basearch
enabled=1
gpgcheck=1
repo_gpgcheck=1
gpgkey=https://eusoupremissa.github.io/SRazer/repository-key.asc
REPO
(cd dist; sha256sum *.AppImage *.deb *.rpm > SHA256SUMS)
gpg --batch --yes --local-user "$key" --armor --detach-sign dist/SHA256SUMS
gpg --verify dist/SHA256SUMS.asc dist/SHA256SUMS
