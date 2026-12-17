#!/bin/sh
set -eu
image=${1:?image required}
if docker run --rm "$image"; then
  echo 'Started without a key' >&2
  exit 1
fi
WFC_API_KEY=$(openssl rand -hex 32)
export WFC_API_KEY
id=$(docker run -d --read-only --cap-drop ALL -e WFC_API_KEY -e PORT=8765 -p 127.0.0.1::8765 "$image")
trap 'docker rm -f "$id" >/dev/null' EXIT
base="http://$(docker port "$id" 8765/tcp)"
curl --retry 5 --retry-connrefused -fsS "$base/healthz" | jq -e '.status=="ok"'
docker exec "$id" /api healthcheck
request() {
  expected=$1
  shift
  actual=$(curl -sS -o /dev/null -w '%{http_code}' "$@" "$base/v1/check")
  test "$actual" = "$expected" || { echo "Expected $expected, got $actual" >&2; exit 1; }
}
request 401 -X POST
request 401 -H 'Authorization: Bearer wrong' -X POST
authorized() {
  printf 'Authorization: Bearer %s\n' "$WFC_API_KEY" | request "$1" -H @- -H 'Content-Type: application/json' --data "$2"
}
authorized 400 '{'
authorized 422 '{"url":"https://127.0.0.1"}'
authorized 422 '{"url":"example.org","include_external":true}'
authorized 422 '{"url":"example.org","entries":11}'
authorized 413 "$(printf '%09000d' 0)"
