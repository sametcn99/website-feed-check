#!/bin/sh
# Exercise the actual release archive in an isolated home directory.
set -eu
archive=$1
version=$2
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
export HOME="$tmp/test home" SHELL=/bin/bash WFC_RELEASE_DIR="$tmp/release"
unset WFC_INSTALL_DIR WFC_NO_PATH
PATH=/usr/bin:/bin:/usr/sbin:/sbin
case "$archive" in
  *-linux-musl.tar.gz)
    # The CI host uses glibc. Simulate the musl ldd banner for this static build.
    printf '#!/bin/sh\necho musl\n' > "$tmp/ldd"
    chmod +x "$tmp/ldd"
    PATH=$tmp:$PATH ;;
esac
export PATH
mkdir -p "$WFC_RELEASE_DIR"
asset=${archive##*/}
cp "$archive" "$WFC_RELEASE_DIR/$asset"
checksum() {
  if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi
}
(cd "$WFC_RELEASE_DIR" && checksum "$asset" >SHA256SUMS)
exe="$HOME/.local/bin/website-feed-check"
sh install.sh
test "$("$exe" --version)" = "website-feed-check $version"
mv "$WFC_RELEASE_DIR/$asset" "$tmp/archive"
# A second invocation must not request the package again.
sh install.sh
fake() {
  printf '#!/bin/sh\necho website-feed-check %s\n' "$1" > "$exe"
  chmod +x "$exe"
}
fake 9999.0.0
sh install.sh
test "$("$exe" --version)" = 'website-feed-check 9999.0.0'
fake 0.0.0
printf 'corrupt' > "$WFC_RELEASE_DIR/$asset"
if sh install.sh; then exit 1; fi
test "$("$exe" --version)" = 'website-feed-check 0.0.0'
mv "$tmp/archive" "$WFC_RELEASE_DIR/$asset"
sh install.sh
test "$("$exe" --version)" = "website-feed-check $version"
fake "$version-rc.1"
sh install.sh
test "$("$exe" --version)" = "website-feed-check $version"
test ! -e "$HOME/.local/bin/.website-feed-check.install.lock"

# Verify online request paths without contacting GitHub.
fake 0.0.0
mkdir "$tmp/tools"
cat > "$tmp/tools/curl" <<'MOCK'
#!/bin/sh
while [ "$1" != -o ]; do url=$1; shift; done
case "$url" in
  https://github.com/sametcn99/website-feed-check/releases/latest/download/SHA256SUMS) ;;
  "https://github.com/sametcn99/website-feed-check/releases/download/v$TEST_VERSION/$TEST_ASSET") ;;
  *) exit 1 ;;
esac
cp "$TEST_RELEASE/${url##*/}" "$2"
MOCK
chmod +x "$tmp/tools/curl"
export TEST_RELEASE=$WFC_RELEASE_DIR TEST_VERSION=$version TEST_ASSET=$asset
unset WFC_RELEASE_DIR
PATH="$tmp/tools:$PATH" sh install.sh
test "$("$exe" --version)" = "website-feed-check $version"
profile=$HOME/.bashrc
if [ "$(uname -s)" = Darwin ]; then profile=$HOME/.bash_profile; fi
test "$(grep -c '^# website-feed-check$' "$profile")" = 1
