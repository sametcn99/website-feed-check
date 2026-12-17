#!/bin/sh
# Bundle the native static executable directly without downloading a build SDK.
set -eu
binary=$1
output=$2
arch=$(uname -m)
app=io.github.sametcn99.WebsiteFeedCheck
tmp=$(mktemp -d)
trap 'rm -r "$tmp"' EXIT
mkdir -p "$tmp/app/files/bin" "$tmp/app/export"
install -Dm755 "$binary" "$tmp/app/files/bin/website-feed-check"
install -Dm644 LICENSE "$tmp/app/files/share/licenses/$app/LICENSE"
cat > "$tmp/app/metadata" <<META
[Application]
name=$app
runtime=org.freedesktop.Platform/$arch/25.08
sdk=org.freedesktop.Sdk/$arch/25.08
command=website-feed-check

[Context]
shared=network;
META
flatpak build-export "$tmp/repo" "$tmp/app" stable
flatpak build-bundle --runtime-repo=https://flathub.org/repo/flathub.flatpakrepo "$tmp/repo" "$output" "$app" stable
ostree --repo="$tmp/check" init --mode=archive
flatpak build-import-bundle "$tmp/check" "$output"
ostree --repo="$tmp/check" cat "app/$app/$arch/stable" /files/bin/website-feed-check > "$tmp/check-bin"
cmp "$binary" "$tmp/check-bin"
if flatpak info org.freedesktop.Platform//25.08 >/dev/null 2>&1; then
  flatpak build --runtime "$tmp/app" /app/bin/website-feed-check --version
fi
