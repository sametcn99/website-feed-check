# Self-host the feed API

The optional Rust service uses the CLI's discovery engine. It needs outbound DNS and HTTPS, no database or volumes. The [GHCR package](https://github.com/users/sametcn99/packages/container/package/website-feed-check) includes Linux amd64 and arm64. Use a pinned version for repeatable deployments. The tags `0.3.0` and `v0.3.0` point to the same release. `latest` tracks stable releases.

## Quick start

Run in a POSIX shell with Docker, OpenSSL and curl. Generate a key once and store it in your secret manager for reuse. The following commands keep it in the current shell and pass it by environment variable name.

```sh
export WFC_API_KEY=$(openssl rand -hex 32)
docker pull ghcr.io/sametcn99/website-feed-check:0.3.0
docker run -d --name feed-check --restart unless-stopped \
  --read-only --cap-drop ALL -p 127.0.0.1:8080:8080 \
  -e WFC_API_KEY ghcr.io/sametcn99/website-feed-check:0.3.0
curl -fsS http://127.0.0.1:8080/healthz
printf 'Authorization: Bearer %s\n' "$WFC_API_KEY" | \
  curl -fsS -H @- -H 'Content-Type: application/json' \
  -d '{"url":"https://blog.rust-lang.org/","mode":"quick","health":true,"entries":2}' \
  http://127.0.0.1:8080/v1/check
```

Remove this example with `docker rm -f feed-check` before using the same port for Compose.

## API contract

- `GET /healthz` returns `{"status":"ok","version":"0.3.0"}` without credentials. It only checks the local HTTP server. Docker uses `/api healthcheck` for the same probe.
- `POST /v1/check` expects `Authorization: Bearer <key>` and JSON up to 8192 bytes. Unknown fields are rejected.

| Field | Type | Meaning |
| --- | --- | --- |
| url | string, required | Public HTTPS URL or hostname, up to 2048 bytes |
| mode | string | quick, normal (default) or deep |
| health | boolean | Include feed health details, default false |
| strict | boolean | Flag feeds with health warnings as unhealthy, default false |
| entries | integer | Preview 0 through 10 entries per feed, default 0 |

A 200 response contains the [report object](output.schema.json) defined under `$defs.report`. Check `feeds[].status` for `verified`. An empty array is a valid result. Inspect `partial`, `warnings` and `requests` for incomplete checks. Feed titles, links and previews are untrusted input. Escape them before rendering.

Errors use an `error` string such as `{"error":"busy"}` or a discovery detail such as `{"error":{"code":"invalid_url"}}`. Expect 400 for malformed JSON, 401 for missing or incorrect keys, 413 for excessive bodies, 415 for missing JSON media type, 422 for invalid fields or URLs, 403 for a blocked root, 502 for upstream failures, 503 when all slots are busy and 504 on timeout. Back off before retrying a busy server.

## Configuration and exposure

| Environment | Default | Purpose |
| --- | --- | --- |
| WFC_API_KEY | required | 32–256 printable ASCII characters without spaces. Rotate by replacing the secret and recreating the service |
| PORT | 8080 | Listen on 0.0.0.0, including platform-assigned ports |
| WFC_CONCURRENCY | 2 | 1–16 active checks per instance. Each request has its own cache |

The API limits outbound requests to 14 per check or 24 in deep mode. It uses a 5-second per-request timeout and a 45-second response deadline. Work still winding down retains its slot. Cross-site discovery and custom ports are disabled. The checker filters private DNS results and respects robots.txt.

Use HTTPS at your reverse proxy, limit request rates and connections, and set a proxy timeout above 45 seconds. Restrict outbound access to internal networks and cloud metadata at the network layer too. Keep the key on a trusted backend. Avoid logging authorization headers and URLs containing secrets. The container runs as UID 65532 with no shell. No CORS policy is enabled.

## VPS with Docker Compose

Copy [compose.yaml](compose.yaml) to the server, export the key as above or inject it via the deployment's secret store. Run `docker compose up -d` and `docker compose ps`. Point a host reverse proxy at `http://127.0.0.1:8080`. Override WFC_HOST_PORT to change the loopback port. For a containerized proxy, use a shared Docker network with upstream `api:8080` and remove the ports mapping.

To upgrade or roll back, set WFC_VERSION to the desired published version, then run `docker compose pull && docker compose up -d`. Verify the version with /healthz. A running container stays on its current image until recreated.

## Coolify and Dokploy

- **Coolify** — Create a Docker Image resource with image `ghcr.io/sametcn99/website-feed-check` and tag `0.3.0`. Set the exposed container port to 8080 and attach an HTTPS domain.
- **Dokploy** — Create an Application with Docker as its source. Set image `ghcr.io/sametcn99/website-feed-check:0.3.0`. In Domains, route your hostname to container port 8080 and enable HTTPS.

In both cases, set WFC_API_KEY as a runtime secret, leave the entrypoint unchanged, use GET /healthz for HTTP probes and deploy. Route to the container directly through the platform proxy. No host port, storage mount or public registry credentials are required for a public image. To upgrade, change the tag and redeploy.

## Render

Create a Blueprint from this repository using [render.yaml](render.yaml). This builds the Dockerfile from source, generates WFC_API_KEY and uses /healthz. Retrieve the generated secret from the service environment for your client. The server reads Render's PORT automatically. Alternatively, create a Web Service from the existing GHCR image, add the key manually and configure /healthz. Use the service HTTPS URL in place of localhost in the example.

## Offline image transfer or local build

Download the matching `website-feed-check-v0.3.0-docker-amd64.tar.gz` or `website-feed-check-v0.3.0-docker-arm64.tar.gz` and SHA256SUMS from [Releases](https://github.com/sametcn99/website-feed-check/releases). Verify [provenance](RELEASING.md) and the checksum before loading. For amd64 use the following commands.

```sh
grep ' website-feed-check-v0.3.0-docker-amd64.tar.gz$' SHA256SUMS | sha256sum -c -
docker load -i website-feed-check-v0.3.0-docker-amd64.tar.gz
```

Skip the pull in the quick start. Discovery still needs internet access. To build locally run `docker build -t feed-check:local .` and use that image name instead. Test it with `sh tests/api.sh feed-check:local` (requires jq, OpenSSL and curl). For development with the key exported, run `cargo run --locked --features server --bin website-feed-check-api` on a trusted network.
