#!/bin/sh
# Download pinned upstream releases into an isolated build directory.
set -eu
dir=${1:?usage: tools.sh DIRECTORY}
mkdir -p "$dir"
cd "$dir"
case "$(uname -m)" in
  x86_64)
    cpu=x86_64
    nfpm_sha=494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15
    runtime_sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d ;;
  aarch64|arm64)
    cpu=arm64
    nfpm_sha=c8fbda66464c76d0dff238ac6edbca5d818c14b333a10611f7dd9a492b7cefde
    runtime_sha=00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444 ;;
  *) echo 'Unsupported release host' >&2; exit 1 ;;
esac
fetch() {
  curl -fsSL --proto '=https' --proto-redir '=https' --max-time 120 --retry 2 "$1" -o "$2"
  echo "$3  $2" | sha256sum -c -
}
fetch "https://github.com/goreleaser/nfpm/releases/download/v2.49.2/nfpm_2.49.2_Linux_$cpu.tar.gz" nfpm.tar.gz "$nfpm_sha"
tar xzf nfpm.tar.gz nfpm
case "$cpu" in arm64) cpu=aarch64 ;; esac
fetch "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-$cpu" runtime "$runtime_sha"
