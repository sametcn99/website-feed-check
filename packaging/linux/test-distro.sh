#!/bin/sh
# Install only inside a disposable test container. No network or host package changes.
set -eu
image=${1:?container image}
kind=${2:?package type}
dir=$(cd "${3:-target/linux}" && pwd)
version=$(cargo metadata --format-version 1 --no-deps --locked | jq -er '.packages[0].version')
cpu=$(uname -m)
docker run --rm --network none --cpus=1 --memory=384m --pids-limit 96 \
  -v "$dir:/packages:ro" -e "VERSION=$version" -e "KIND=$kind" -e "CPU=$cpu" \
  --entrypoint /bin/sh "$image" -ec '
    cd /tmp
    file=/packages/website-feed-check-v$VERSION-$CPU.$KIND
    case "$KIND" in
      deb) dpkg -i "$file" ;;
      rpm) rpm --import "$file.asc" && rpm -K "$file" && rpm -i "$file" ;;
      apk) apk add --no-network --allow-untrusted "$file" ;;
      pkg.tar.zst) pacman -U --noconfirm "$file" ;;
      *) exit 2 ;;
    esac
    test "$(website-feed-check --version)" = "website-feed-check $VERSION"
    website-feed-check --help >/dev/null
  '
