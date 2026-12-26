#!/bin/bash
# Write the apt and dnf repositories for the Linux packages to a new folder, which a web server
# can offer as it is. A GPG key signs them.
set -euo pipefail
if (($# < 4)); then
    echo "usage: $0 KEY URL FOLDER PACKAGE..." >&2
    echo "KEY is a name or number that gpg --local-user takes, URL the address of FOLDER." >&2
    exit 1
fi
for tool in apt-ftparchive createrepo_c dpkg-deb gpg rpm rpmsign; do
    command -v "$tool" >/dev/null || { echo "Install $tool" >&2; exit 1; }
done
key=$1 url=${2%/} folder=$3
shift 3
sign() { gpg --batch --local-user "$key" "$@"; }

mkdir "$folder"
suite=$folder/apt/dists/stable
mkdir -p "$folder/apt/pool" "$suite"
for package; do
    case $package in
        *.deb)
            processor=$(dpkg-deb --field "$package" Architecture)
            mkdir -p "$suite/main/binary-$processor"
            # apt-ftparchive only looks at files with such names.
            cp "$package" "$folder/apt/pool/$(dpkg-deb --show \
                --showformat '${Package}_${Version}_${Architecture}.deb' "$package")"
            ;;
        *.rpm)
            processor=$folder/rpm/$(rpm --query --queryformat '%{ARCH}' --package "$package")
            mkdir -p "$processor"
            cp "$package" "$processor/"
            rpmsign --define "__gpg $(command -v gpg)" --define "_gpg_name $key" \
                --addsign "$processor/$(basename "$package")" >/dev/null
            ;;
        *) echo "Not a package for apt or dnf: $package" >&2; exit 1 ;;
    esac
done

processors=$(cd "$suite/main" && printf '%s ' binary-*)
for processor in $processors; do
    index=$suite/main/$processor/Packages
    (cd "$folder/apt" && apt-ftparchive --arch "${processor#binary-}" packages pool) > "$index"
    [[ -s "$index" ]] || { echo "No package in $index" >&2; exit 1; }
    gzip -9 --keep --no-name "$index"
done
field=APT::FTPArchive::Release
apt-ftparchive -o $field::Origin=NotepadRR -o $field::Label=NotepadRR -o $field::Suite=stable \
    -o $field::Codename=stable -o $field::Components=main \
    -o "$field::Architectures=${processors//binary-/}" release "$suite" > "$folder/Release"
mv "$folder/Release" "$suite/Release"
sign --clearsign --output "$suite/InRelease" "$suite/Release"
sign --armor --detach-sign --output "$suite/Release.gpg" "$suite/Release"

for processor in "$folder"/rpm/*; do
    createrepo_c --quiet "$processor"
    sign --armor --detach-sign "$processor/repodata/repomd.xml"
done

# One file each to download: the key is part of the first and named in the second.
sign --armor --export-options export-minimal --export "$key" > "$folder/notepadrr.asc"
cat > "$folder/notepadrr.sources" <<SOURCES
Types: deb
URIs: $url/apt
Suites: stable
Components: main
Signed-By:
$(sed -e 's/^$/./' -e 's/^/ /' "$folder/notepadrr.asc")
SOURCES
# autorefresh is for zypper, which otherwise reads the repository only when it is added
# and never sees a new version. dnf does not know the line and skips it.
cat > "$folder/notepadrr.repo" <<REPO
[notepadrr]
name=NotepadRR
baseurl=$url/rpm/\$basearch
gpgkey=$url/notepadrr.asc
gpgcheck=1
repo_gpgcheck=1
autorefresh=1
REPO
echo "$folder"
