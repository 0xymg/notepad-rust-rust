#!/bin/bash
# Build the Debian and RPM packages and the AppImage for Linux, or a diagnostic copy of the editor.
set -euo pipefail
cd "$(dirname "$0")/.."
id=me.ymg.notepadrr
name=$(cat PRODUCT_NAME)
version=$(awk -F '"' '/^version = "/ {print $2; exit}' gpui/Cargo.toml)
# All systems share the build number of the Mac bundle.
build=$(sed -n 's|^<key>CFBundleVersion</key><string>\([0-9]*\)</string>$|\1|p' scripts/package-gpui.sh)
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-rc\.[1-9][0-9]*)?$ && $build =~ ^[1-9][0-9]*$ ]] || {
    echo "Unexpected version $version or build $build" >&2
    exit 1
}
# Build for this computer unless NRR_ARCH names a processor.
host=$(uname -m)
[[ $host == aarch64 ]] && host=arm64
arch=${NRR_ARCH:-$host}
# The runtime is the program at the start of an AppImage.
case $arch in
    arm64)
        triple=aarch64-unknown-linux-gnu debian=arm64 runtime=runtime-aarch64
        checksum=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444
        ;;
    x86_64)
        triple=x86_64-unknown-linux-gnu debian=amd64 runtime=runtime-x86_64
        checksum=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
        ;;
    *) echo "NRR_ARCH must be arm64 or x86_64, got $arch" >&2; exit 1 ;;
esac
tools=${triple/-unknown/}
if [[ $arch == "$host" ]]; then
    target=()
    binary=gpui/target/release/rspad-gpui
    strip=strip
else
    # Needs the C compiler and the libraries of that processor.
    target=(--target "$triple")
    binary=gpui/target/$triple/release/rspad-gpui
    strip=$tools-strip
    linker=CARGO_TARGET_$(tr a-z- A-Z_ <<< "$triple")_LINKER
    export "$linker=$tools-gcc" PKG_CONFIG_ALLOW_CROSS=1 PKG_CONFIG_LIBDIR=/usr/lib/$tools/pkgconfig
fi
export NRR_BUILD=$build

if [[ "${1:-}" == --diagnostics ]]; then
    directory=$(mktemp -d "$PWD/target/test-gpui-XXXXXX")
    scripts/gpui.sh build --locked "${target[@]}" --features diagnostics
    install -D "$binary" "$directory/notepadrr/usr/bin/notepadrr"
    echo "$directory/notepadrr/usr/bin/notepadrr"
    exit
fi
# Left over in a shell, it would put the diagnostics code into a release, see gpui/build.rs.
unset NRR_DIAGNOSTICS

for tool in curl dpkg-deb dpkg-shlibdeps mksquashfs patchelf rpmbuild rsvg-convert desktop-file-validate; do
    command -v "$tool" >/dev/null || { echo "Install $tool" >&2; exit 1; }
done
scripts/gpui.sh build --locked "${target[@]}"
if [[ $arch == "$host" ]]; then
    reported=$("$binary" --cli --version)
    if [[ "$reported" != "$name $version" ]]; then
        echo "Expected $name $version but the CLI reported $reported" >&2
        exit 1
    fi
fi

# Debian and RPM sort 1.0.0~rc.2 before 1.0.0.
release=${version/-rc./~rc.}
mkdir -p target dist
stage=$(mktemp -d "$PWD/target/linux-XXXXXX")
trap 'rm -rf "$stage"' EXIT
umask 022
tree=$stage/tree
usr=$tree/usr
install -D "$binary" "$usr/bin/notepadrr"
"$strip" "$usr/bin/notepadrr"
ln -s notepadrr "$usr/bin/nrr"
install -D -m 644 "linux/$id.desktop" "$usr/share/applications/$id.desktop"
desktop-file-validate "$usr/share/applications/$id.desktop"
mkdir -p "$usr/share/metainfo"
sed -e "s/@VERSION@/$release/" -e "s/@DATE@/$(date -u +%F)/" \
    "linux/$id.metainfo.xml" > "$usr/share/metainfo/$id.metainfo.xml"
icons=$usr/share/icons/hicolor
install -D -m 644 assets/svg/AppIcon.svg "$icons/scalable/apps/$id.svg"
for size in 16 24 32 48 64 128 256 512; do
    mkdir -p "$icons/${size}x$size/apps"
    rsvg-convert -w "$size" -h "$size" assets/svg/AppIcon.svg -o "$icons/${size}x$size/apps/$id.png"
done
install -D -m 644 LICENSE "$usr/share/doc/notepadrr/copyright"

summary='text editor with the tabs, menus and tools of Notepad++'
description='NotepadRR is a graphical editor for text files and source code. It has syntax
highlighting for more than 170 languages, find and replace across folders,
split views, macros and sessions, and it remembers unsaved text.'
mkdir "$tree/DEBIAN" "$stage/debian"
touch "$stage/debian/control"
depends=$(cd "$stage" && DEB_HOST_ARCH=$debian dpkg-shlibdeps -O --ignore-missing-info -e"$usr/bin/notepadrr" 2>/dev/null |
    sed -n 's/^shlibs:Depends=//p')
cat > "$tree/DEBIAN/control" <<CONTROL
Package: notepadrr
Version: $release-$build
Architecture: $debian
Maintainer: NotepadRR <0xymg@users.noreply.github.com>
Installed-Size: $(du -sk "$usr" | cut -f1)
Depends: $depends, fonts-dejavu-core | fonts-noto-mono | fonts-liberation
Recommends: libvulkan1, mesa-vulkan-drivers, xdg-desktop-portal, xdg-utils, curl | wget
Suggests: cups-client
Section: editors
Priority: optional
Homepage: https://github.com/0xymg/notepadrr
Description: $summary
$(sed 's/^/ /' <<< "$description")
CONTROL
output=dist/$name-$version-$build-linux-$arch
dpkg-deb --root-owner-group -Zxz --build "$tree" "$stage/package.deb"

# The package for Fedora and openSUSE, whose names for other packages differ. rpmbuild finds the
# libraries itself. The steps that are switched off would change files that are ready.
cat > "$stage/package.spec" <<SPEC
Name: notepadrr
Version: $release
Release: $build
Summary: ${summary^}
License: MIT
URL: https://github.com/0xymg/notepadrr
Requires: hicolor-icon-theme
Requires: (dejavu-sans-mono-fonts or google-noto-sans-mono-vf-fonts or liberation-mono-fonts or dejavu-fonts or google-noto-sans-mono-fonts or liberation-fonts)
Recommends: (vulkan-loader or libvulkan1)
Recommends: (mesa-vulkan-drivers or libvulkan_lvp)
Recommends: xdg-desktop-portal
Recommends: xdg-utils
Suggests: cups-client
%description
$description
%install
mkdir -p %{buildroot}
cp -a "$usr" %{buildroot}/usr
%files
/usr/bin/*
/usr/share/applications/*
/usr/share/icons/hicolor/*/apps/*
/usr/share/metainfo/*
%dir /usr/share/doc/notepadrr
%license /usr/share/doc/notepadrr/copyright
SPEC
rpmbuild -bb --quiet --target "${triple%%-*}-linux" --define "_topdir $stage/rpm" \
    --define '_build_id_links none' --define 'debug_package %{nil}' --define '__os_install_post %{nil}' \
    --define '_binary_payload w19.zstdio' "$stage/package.spec"
mv "$stage/rpm/RPMS/"*/*.rpm "$stage/package.rpm"

# Desktops without X11 may lack the libraries that read its keyboard. The two for keyboards
# belong together.
rm -r "$tree/DEBIAN"
mkdir "$usr/lib"
for library in libxkbcommon.so.0 libxkbcommon-x11.so.0 libxcb-xkb.so.1; do
    install -m 644 "/usr/lib/$tools/$library" "$usr/lib/$library"
done
for package in libxkbcommon0 libxkbcommon-x11-0 libxcb-xkb1; do
    install -D -m 644 "/usr/share/doc/$package/copyright" "$usr/share/doc/$package/copyright"
done
patchelf --set-rpath '$ORIGIN/../lib' "$usr/bin/notepadrr"
ln -s usr/bin/notepadrr "$tree/AppRun"
ln -s "usr/share/applications/$id.desktop" "$tree/$id.desktop"
ln -s "usr/share/icons/hicolor/256x256/apps/$id.png" "$tree/$id.png"
ln -s "$id.png" "$tree/.DirIcon"
mksquashfs "$tree" "$stage/files" -root-owned -noappend -no-progress -comp zstd -Xcompression-level 19 >/dev/null
curl -fsSL --retry 3 -o "$stage/runtime" \
    "https://github.com/AppImage/type2-runtime/releases/download/20251108/$runtime"
echo "$checksum  $stage/runtime" | sha256sum --check --quiet
cat "$stage/runtime" "$stage/files" > "$stage/package.AppImage"
chmod 755 "$stage/package.AppImage"

for kind in deb rpm AppImage; do
    mv "$stage/package.$kind" "$output.$kind"
    (cd dist && sha256sum "$(basename "$output").$kind" > "$(basename "$output").$kind.sha256")
    echo "$output.$kind"
done
