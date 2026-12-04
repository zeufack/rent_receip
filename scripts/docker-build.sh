#!/usr/bin/env bash
# Build the production image, tagged with the version from Cargo.toml.
#
#   ./scripts/docker-build.sh          # rent-receip:<version> and :latest
#   ./scripts/docker-build.sh --dirty  # allow uncommitted changes
#
# Each release gets its own tag, so you can go back to a previous image with
# RENT_RECEIP_VERSION=<version> docker compose up -d.
set -euo pipefail

cd "$(dirname "$0")/.."

allow_dirty=false
for arg in "$@"; do
  case "$arg" in
    --dirty) allow_dirty=true ;;
    -h | --help)
      sed -n '2,8p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
revision="$(git rev-parse --short HEAD)"

if [[ -n "$(git status --porcelain)" ]]; then
  if [[ "$allow_dirty" == false ]]; then
    echo "error: uncommitted changes would end up in rent-receip:$version." >&2
    echo "Commit them first, or pass --dirty for a test build." >&2
    exit 1
  fi
  revision="$revision-dirty"
fi

if docker image inspect "rent-receip:$version" >/dev/null 2>&1; then
  existing="$(docker image inspect "rent-receip:$version" \
    --format '{{ index .Config.Labels "org.opencontainers.image.revision" }}')"
  if [[ "$existing" != "$revision" ]]; then
    echo "note: rent-receip:$version already exists (revision $existing); it will be replaced." >&2
    echo "      Bump the version in Cargo.toml to keep both." >&2
  fi
fi

echo "Building rent-receip:$version ($revision)"
DOCKER_BUILDKIT=1 docker build \
  --build-arg "VERSION=$version" \
  --build-arg "REVISION=$revision" \
  --tag "rent-receip:$version" \
  --tag "rent-receip:latest" \
  .

echo
docker image ls rent-receip --format 'table {{.Tag}}\t{{.ID}}\t{{.CreatedSince}}\t{{.Size}}'
echo
echo "Start it with: docker compose up -d   (then http://localhost:8080)"
