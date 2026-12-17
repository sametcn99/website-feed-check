#!/bin/sh
# Run in a subshell so sourcing the installer does not change shell options.
(
set -eu
export LC_ALL=C
name=website-feed-check
releases=https://github.com/sametcn99/website-feed-check/releases
bin=${WFC_INSTALL_DIR:-"$HOME/.local/bin"}
source_dir=${WFC_RELEASE_DIR:-}
fail() { printf '%s: %s\n' "$name" "$*" >&2; exit 1; }

# Git Bash / MSYS users can paste the same command as on macOS and Linux.
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    command -v powershell.exe >/dev/null || fail 'Windows PowerShell is required'
    if [ -n "$source_dir" ]; then
      WFC_RELEASE_DIR=$(cygpath -aw "$source_dir")
      export WFC_RELEASE_DIR
    fi
    if [ -n "${WFC_INSTALL_DIR:-}" ]; then
      WFC_INSTALL_DIR=$(cygpath -aw "$WFC_INSTALL_DIR")
      export WFC_INSTALL_DIR
    fi
    exec powershell.exe -NoProfile -NonInteractive -Command '
      $ErrorActionPreference = "Stop"
      if ($env:WFC_RELEASE_DIR) {
        $script = [IO.File]::ReadAllText((Join-Path $env:WFC_RELEASE_DIR "install.ps1"))
      } else {
        $script = Invoke-RestMethod "https://github.com/sametcn99/website-feed-check/releases/latest/download/install.ps1"
      }
      & ([scriptblock]::Create($script))
    ' </dev/null ;;
esac

case "$bin" in /*) ;; *) fail 'WFC_INSTALL_DIR must be an absolute path' ;; esac
case "$(uname -m)" in
  x86_64|amd64) arch=x86_64 ;;
  arm64|aarch64) arch=aarch64 ;;
  *) fail "Unsupported CPU: $(uname -m)" ;;
esac
suffix=.tar.gz
case "${WFC_FORMAT:-binary}:$(uname -s)" in
  binary:*) ;;
  appimage:Linux) suffix=.AppImage ;;
  static:Linux) suffix=.bin ;;
  *) fail 'Use WFC_FORMAT=binary or Linux-only WFC_FORMAT=appimage or static' ;;
esac
case "$(uname -s)" in
  Darwin)
    # Prefer a native binary even if this shell is running under Rosetta.
    if [ "$(sysctl -n hw.optional.arm64 2>/dev/null || :)" = 1 ]; then arch=aarch64; fi
    target=$arch-apple-darwin ;;
  Linux)
    # Old glibc, musl, NixOS and unrecognized libc environments use static builds.
    libc=${WFC_LIBC:-auto}
    case "$libc" in
      auto)
        libc=musl
        detected=$(getconf GNU_LIBC_VERSION 2>/dev/null || :)
        case "$detected" in
          "glibc 2."*)
            minor=${detected#glibc 2.}
            if [ ! -e /etc/NIXOS ] && [ "$minor" -ge 35 ] 2>/dev/null && ! ldd --version 2>&1 | grep -qi musl; then
              libc=gnu
            fi ;;
        esac ;;
      gnu|musl) ;;
      *) fail 'WFC_LIBC must be auto, gnu or musl' ;;
    esac
    if [ "$suffix" = .tar.gz ] && ! command -v tar >/dev/null 2>&1; then suffix=.bin; fi
    if [ "$suffix" = .bin ]; then libc=musl; fi
    target=$arch-unknown-linux-$libc
    if [ "$suffix" = .AppImage ]; then target=$arch; fi ;;
  *) fail 'Use install.ps1 on Windows. Supported Unix systems are Linux and macOS.' ;;
esac

fetch() {
  if [ -n "$source_dir" ]; then
    cp "$source_dir/${1##*/}" "$2" || fail "Missing local asset: ${1##*/}"
  else
    if ! command -v curl >/dev/null 2>&1; then
      wget -q -T 120 -O "$2" "$releases/$1" || fail "Cannot download $1 with wget"
      return
    fi
    curl -q -fsSL --proto '=https' --proto-redir '=https' --retry 2 --connect-timeout 10 --max-time 120 \
      "$releases/$1" -o "$2" || fail "Cannot download $1. Check the GitHub release and network."
  fi
}
digest() {
  if command -v sha256sum >/dev/null 2>&1; then sha256sum < "$1"
  elif command -v shasum >/dev/null 2>&1; then shasum -a 256 < "$1"
  else fail 'Install sha256sum or shasum first'; fi
}
# A stable release outranks a prerelease with the same numeric components.
compare() {
  printf '%s\n' "$1" | grep -Eq '^[0-9]+[.][0-9]+[.][0-9]+(-[0-9A-Za-z.-]+)?([+][0-9A-Za-z.-]+)?$' || return 1
  prior=${1%%+*}
  left=${prior%%-*}
  right=$2
  for component in 1 2 3; do
    a=${left%%.*}
    b=${right%%.*}
    if [ "$a" -lt "$b" ]; then echo upgrade; return; fi
    if [ "$a" -gt "$b" ]; then echo newer; return; fi
    left=${left#*.}
    right=${right#*.}
  done
  case "$prior" in *-*) echo upgrade ;; *) echo current ;; esac
}
configure_path() {
  [ -z "${WFC_INSTALL_DIR:-}" ] && [ "${WFC_NO_PATH:-0}" != 1 ] || return 0
  case ":$PATH:" in *":$bin:"*) return 0 ;; esac
  line='export PATH="$HOME/.local/bin:$PATH"'
  shell=${SHELL:-sh}
  case "${shell##*/}" in
    zsh) profile=${ZDOTDIR:-$HOME}/.zshrc ;;
    bash) profile=$HOME/.bashrc
      if [ "$(uname -s)" = Darwin ]; then
        profile=$HOME/.bash_profile
        for file in "$HOME/.bash_profile" "$HOME/.bash_login" "$HOME/.profile"; do
          if [ -f "$file" ]; then profile=$file; break; fi
        done
      fi ;;
    fish) profile=${XDG_CONFIG_HOME:-$HOME/.config}/fish/conf.d/website-feed-check.fish
      mkdir -p "$(dirname "$profile")"
      line='fish_add_path "$HOME/.local/bin"' ;;
    sh|dash|ksh) profile=$HOME/.profile ;;
    *) printf 'Add %s to PATH to use %s by name.\n' "$bin" "$name"; return 0 ;;
  esac
  if ! grep -Fqx "$line" "$profile" 2>/dev/null; then
    printf '\n# website-feed-check\n%s\n' "$line" >> "$profile"
  fi
  printf 'Restart your shell to load PATH from %s.\n' "$profile"
}

mkdir -p "$bin"
dest=$bin/$name
if [ "$suffix" = .AppImage ]; then dest=$dest.AppImage; fi
lock=$bin/.$name.install.lock
mkdir "$lock" 2>/dev/null || fail "Cannot acquire $lock. Is another installer running?"
stage=
cleanup() {
  if [ -n "$stage" ]; then rm -rf "$stage"; fi
  rmdir "$lock" 2>/dev/null || :
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
stage=$(mktemp -d "$bin/.$name.XXXXXXXX")
fetch latest/download/SHA256SUMS "$stage/sums"
# The version comes from the manifest, so a release change during download
# cannot mix the checksum from one version with the archive from another.
version=
while read -r sum file extra; do
  case "$file" in
    "$name"-v*-"$target$suffix")
      candidate=${file#"$name"-v}
      candidate=${candidate%-"$target$suffix"}
      printf '%s\n' "$candidate" | grep -Eq '^[0-9]+[.][0-9]+[.][0-9]+$' || continue
      [ -z "$version$extra" ] || fail "Ambiguous checksum for $target"
      printf '%s\n' "$sum" | grep -Eq '^[a-f0-9]{64}$' || fail 'Invalid SHA-256'
      version=$candidate
      expected=$sum ;;
  esac
done < "$stage/sums"
[ -n "$version" ] || fail "Missing stable checksum for $target"
asset=$name-v$version-$target$suffix
if [ -L "$dest" ]; then fail "Refusing to replace a symlink: $dest"; fi
installed=$dest
if [ "$suffix" != .AppImage ] && [ ! -e "$dest" ] && [ -z "${WFC_INSTALL_DIR:-}" ]; then
  active=$(command -v "$name" || :)
  case "$active" in /*) installed=$active ;; esac
fi
if [ -e "$installed" ]; then
  [ -f "$installed" ] && [ -x "$installed" ] || fail "Not an executable: $installed"
  current=$(APPIMAGE_EXTRACT_AND_RUN=1 "$installed" --version) || fail "Cannot determine the installed version at $installed"
  case "$current" in "$name "*) old=${current#* } ;; *) fail "Unexpected executable at $installed" ;; esac
  action=$(compare "$old" "$version") || fail 'Unrecognized installed version'
  if [ "$action" != upgrade ]; then
    printf '%s %s installed (%s). No changes needed.\n' "$name" "$old" "$action"
    if [ "$installed" = "$dest" ]; then configure_path; fi
    exit 0
  fi
  printf 'Updating %s from %s to %s\n' "$name" "$old" "$version"
fi
fetch "download/v$version/$asset" "$stage/archive"
hash=$(digest "$stage/archive")
[ "${hash%% *}" = "$expected" ] || fail 'SHA-256 mismatch. Installation cancelled.'
if [ "$suffix" != .tar.gz ]; then
  mv "$stage/archive" "$stage/$name"
else
  tar -xOzf "$stage/archive" "$name" > "$stage/$name" || fail 'Cannot extract executable'
fi
chmod 755 "$stage/$name"
[ "$(APPIMAGE_EXTRACT_AND_RUN=1 "$stage/$name" --version)" = "$name $version" ] || fail 'Downloaded program failed version check'
mv -f "$stage/$name" "$dest"
printf 'Installed %s %s (%s) at %s\n' "$name" "$version" "$target" "$dest"
configure_path
active=$(command -v "${dest##*/}" || :)
if [ -n "$active" ] && [ "$active" != "$dest" ]; then
  printf 'Another copy is on PATH at %s. Use %s or put its directory first.\n' "$active" "$dest" >&2
fi
)
