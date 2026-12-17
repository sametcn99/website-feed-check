#!/bin/sh
# Build on a native x86_64 or ARM64 Linux host, from the repository root.
set -eu
export LC_ALL=C GOMAXPROCS=1 ZSTD_NBTHREADS=1
name=website-feed-check
base=$PWD
tools=$(cd "${1:?usage: build.sh TOOL_DIR [OUTPUT_DIR]}" && pwd)
out=${2:-target/linux}
mkdir -p "$out"
out=$(cd "$out" && pwd)
files=$base/packaging/linux
cpu=$(uname -m)
case "$cpu" in
  x86_64) ARCH=amd64 ;;
  aarch64) ARCH=arm64 ;;
  *) echo "Unsupported host: $cpu" >&2; exit 1 ;;
esac
bin=$base/target/$cpu-unknown-linux-musl/release/$name
VERSION=$(cargo metadata --format-version 1 --no-deps --locked | jq -er '.packages[0].version')
export ARCH VERSION
test "$("$bin" --version)" = "$name $VERSION"
readelf -l "$bin" > "$out/.headers"
if grep -q INTERP "$out/.headers"; then echo "Expected a static musl executable" >&2; exit 1; fi
rm "$out/.headers"
prefix=$out/$name-v$VERSION-$cpu
install -m755 "$bin" "$prefix-unknown-linux-musl.bin"
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
cd "$tmp"
install -Dm755 "$bin" "root/usr/bin/$name"
install -Dm644 "$base/LICENSE" "root/usr/share/licenses/$name/LICENSE"
install -Dm644 "$base/README.md" "root/usr/share/doc/$name/README.md"
completion() {
  mkdir -p "root/usr/share/$2"
  "$bin" --completions "$1" > "root/usr/share/$2/$3"
}
completion bash bash-completion/completions "$name"
completion zsh zsh/site-functions "_$name"
completion fish fish/vendor_completions.d "$name.fish"
for kind in deb rpm apk archlinux; do
  case "$kind" in
    archlinux) ext=pkg.tar.zst ;;
    *) ext=$kind ;;
  esac
  "$tools/nfpm" package --config "$files/nfpm.yaml" --packager "$kind" --target "$prefix.$ext"
done

# Slackware packages use a plain xz-compressed root tree and an install/slack-desc.
mkdir root/install
{
  echo "$name: $name (RSS, Atom and JSON Feed discovery)"
  echo "$name: Local command-line feed discovery and validation."
  echo "$name: https://github.com/sametcn99/website-feed-check"
  for i in 1 2 3 4 5 6 7 8; do echo "$name:"; done
} > root/install/slack-desc
XZ_OPT='-T1 -3' tar --owner=0 --group=0 -cJf "$out/$name-$VERSION-$cpu-1.txz" -C root usr install

# AppRun is the static executable itself, so it needs no wrapper or desktop shell.
mkdir AppDir
cp -R root/usr AppDir/
cp "$files/$name.desktop" "$files/$name.svg" AppDir/
ln -s "usr/bin/$name" AppDir/AppRun
ln -s "$name.svg" AppDir/.DirIcon
squash() {
  mksquashfs "$1" "$2" -all-root -noappend -no-progress -processors 1 -comp "$3" -quiet
}
squash AppDir payload zstd
cat "$tools/runtime" payload > "$prefix.AppImage"
chmod 755 "$prefix.AppImage"
test "$("$prefix.AppImage" --appimage-extract-and-run --version)" = "$name $VERSION"
mkdir -p snap/meta
cp -R root/usr snap/
cat > snap/meta/snap.yaml <<SNAP
name: $name
version: '$VERSION'
base: bare
architectures: [$ARCH]
summary: Discover and check website feeds
description: Local RSS, Atom and JSON Feed discovery and health checks
license: Unlicense
grade: stable
confinement: strict
apps:
  $name:
    command: usr/bin/$name
    plugs: [network, home]
SNAP
squash snap "$prefix.snap" xz
unsquashfs -no-progress -processors 1 -d unpacked "$prefix.snap" >/dev/null
test "$(unpacked/usr/bin/$name --version)" = "$name $VERSION"

cd "$base"
sh "$files/flatpak.sh" "$bin" "$prefix.flatpak"
