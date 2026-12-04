#!/usr/bin/env bash
# Build, test and install rent-receip for everyday use.
#
#   ./scripts/install.sh               # full: web build, tests, backup, install
#   ./scripts/install.sh --skip-tests  # same without the test suite
#
# Your data is not touched by the install itself. It lives in the default
# data directory (see `rent-receip show`), outside this checkout. The next
# time the new version opens it, pending migrations run after an automatic
# backup to `backups/`.
set -euo pipefail

cd "$(dirname "$0")/.."

skip_tests=false
for arg in "$@"; do
  case "$arg" in
    --skip-tests) skip_tests=true ;;
    -h | --help)
      sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

# The installed binary must use the real data location, never the dev one.
unset RENT_RECEIP_HOME

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }

for tool in cargo npm git; do
  command -v "$tool" >/dev/null || { echo "missing required tool: $tool" >&2; exit 1; }
done

if [[ -n "$(git status --porcelain)" ]]; then
  echo "warning: the checkout has uncommitted changes; they will be installed too." >&2
fi
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
revision="$(git rev-parse --short HEAD)"

step "Building the web interface"
(cd web && npm ci --no-audit --no-fund && npm run build)

if [[ "$skip_tests" == false ]]; then
  step "Running the tests"
  cargo test --all-targets --quiet
fi

# Belt and braces: copy the current data with the version still installed,
# before replacing it. Migrations make their own backup as well.
if command -v rent-receip >/dev/null; then
  step "Backing up your data with the installed version"
  if rent-receip backup 2>/dev/null; then
    :
  else
    echo "(the installed version has no backup command; the new version backs up before migrating)"
  fi
fi

step "Installing rent-receip $version ($revision)"
cargo install --path . --locked --force --quiet

step "Done"
rent-receip --version
echo "Data: $(rent-receip show | head -1)"
echo "Start it with: rent-receip serve --open"
