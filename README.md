# rent-receip

Generate rent receipts (*quittances de loyer*) as PDF files from the command line.

The receipt is rendered from an embedded Typst template, so there is no LaTeX or
Typst installation to manage: the template and its fonts are compiled into the
binary. The layout follows the French ANIL model for an unfurnished or furnished
primary residence.

## Features

- Interactive first-run setup with persisted defaults
- Saved tenant profiles: one short command per monthly receipt
- Receipt history in a local SQLite database, with the exact PDF kept for reprints
- Duplicate protection: a tenant cannot get two receipts for the same period by accident
- Rental periods that start on any day of the month (e.g. the 5th to the 4th)
- Amounts written out in French words
- A4 PDF output, matching the official quittance layout
- Receipt numbers, issue date, payment date and rental period are configurable
- No external rendering tools required

## Requirements

- Rust 1.92 or newer (edition 2024)
- A font cache is not required; the embedded fonts are used automatically

## Install

From a checkout, build the web interface first (needs Node.js 20+), then the
binary, which embeds it:

```bash
(cd web && npm ci && npm run build)
cargo build --release
./target/release/rent-receip --help
```

For everyday use, install it into `~/.cargo/bin` with the install script. It
builds the interface, runs the tests, backs up your data and installs the
binary:

```bash
./scripts/install.sh
rent-receip serve --open
```

Without the `web/dist` build the binary still works: the CLI and the REST API
are complete, and the web address shows how to add the interface.

> The Cargo package is named `rent_receip` (underscores) while the installed
> binary is `rent-receip` (hyphens).

## Docker

The production image bundles the web interface and the API in one small
container (no shell inside, runs as an unprivileged user). Each build is tagged
with the version from `Cargo.toml`.

```bash
./scripts/docker-build.sh                    # → rent-receip:0.2.0 and :latest
mkdir -p ~/.local/share/rent-receip-docker   # once: where your data lives
docker compose up -d                         # → http://localhost:8080
docker compose stop                          # when you are done
```

Your data is a normal folder on your machine,
`~/.local/share/rent-receip-docker` (change it with `RENT_RECEIP_DATA`), owned
by your user. Deleting or replacing the container never touches it.

**Updating:** pull the code, bump the version, build, restart. The new
container backs up the database before migrating it, into the same folder's
`backups/`.

```bash
git pull
./scripts/docker-build.sh
docker compose up -d          # recreates the container on the new image
```

**Going back** to a previous image, if a new version misbehaves:

```bash
docker image ls rent-receip                  # the versions you have built
RENT_RECEIP_VERSION=0.2.0 docker compose up -d
```

If the newer version already migrated the database, the older one refuses it;
restore the copy from `backups/pre-migration-…` taken during that upgrade (see
[Backups and restore](#backups-and-restore)).

**The CLI** works inside the container too:

```bash
docker compose exec rent-receip rent-receip backup
docker compose exec rent-receip rent-receip history
```

The port is published on `127.0.0.1` only, since the API has no
authentication. Other options: `RENT_RECEIP_PORT` (default 8080) and
`RENT_RECEIP_UID` / `RENT_RECEIP_GID` (default 1000, the usual first user).

## Quick start

Run the setup once. It stores your lessor details and defaults:

```bash
rent-receip init
```

Save your tenants once:

```bash
rent-receip tenant add marie --name "Marie Dubois" --civility Madame \
  --address "8 place Bellecour, 69002 Lyon" --rent 720 --charges 45,30 --start-day 5
rent-receip tenant add paul --name "Paul Martin"
rent-receip tenant list
```

Then each month:

```bash
rent-receip new --tenant marie --period 2026-11
```

This writes `quittance-novembre-2026-marie-dubois.pdf` for the period
05/11/2026 – 04/12/2026 and records it as `Q-0001`. Running the same command
again is refused, so a tenant cannot be billed twice for a period by accident
(`--force` overrides this).

Review and reprint what was issued:

```bash
rent-receip history                 # all receipts, newest first
rent-receip history --tenant marie
rent-receip reprint Q-0001 -o copy.pdf
```

`reprint` writes the stored PDF byte for byte, so it is identical to the original
even if the tenant or the template changed since.

A one-off receipt for someone who is not saved also works, and
`--save-tenant <alias>` keeps their details for next time:

```bash
rent-receip new \
  --period 2026-11 \
  --lessee "Amina Traoré" --civility "Madame" \
  --lessee-address "12 rue des Lilas, 75011 Paris" \
  --rent 620 --charges 80 --energy 0 \
  --period-start 01/11/2026 --period-end 30/11/2026 \
  --date 02/11/2026 --payment-date 02/11/2026 \
  --save-tenant amina --out quittance.pdf
```

## Commands

| Command | Purpose |
| --- | --- |
| `init [--force]` | Set the lessor details and defaults |
| `tenant add/list/show/edit/remove` | Manage saved tenants |
| `new` | Issue a receipt PDF and record it |
| `history [--tenant <alias>]` | List issued receipts |
| `reprint <number> [-o <path>]` | Write an issued receipt's PDF again |
| `show` | Print the database path and settings |
| `serve [--port 8080] [--bind 127.0.0.1] [--open]` | Run the web interface and REST API |

Run any command with `--help` for every flag. Values are resolved in this order:
**command-line flag → tenant profile → settings default**.

Useful `new` flags:

| Flag | Meaning |
| --- | --- |
| `--tenant`, `-t` | Saved tenant alias |
| `--period`, `-p` | Billing period, e.g. `2026-11` or `Novembre 2026` |
| `--lessee`, `--civility`, `--lessee-address` | Tenant details for an unsaved tenant (or to override a profile) |
| `--save-tenant` | Save the `--lessee` details as a tenant |
| `--rent`, `--charges`, `--energy` | Amounts in euros: `650`, `650,50` or `650.50` |
| `--property` | Override the rented property address |
| `--period-start`, `--period-end` | Rental period bounds (`dd/mm/yyyy`) |
| `--date`, `--payment-date` | Issue and payment dates (`dd/mm/yyyy`) |
| `--number` | Explicit receipt number (does not advance the counter) |
| `--payment-method` | Optional payment method shown on the receipt |
| `--force` | Issue even if the tenant already has a receipt for this period |
| `--out`, `-o` | Output PDF path |

`--amount` is accepted as an alias for `--rent`.

## REST API

`rent-receip serve` also exposes a JSON API under `/api` on the same address.

| Method | Path | Purpose |
| --- | --- | --- |
| `GET` | `/api/health` | Liveness and version |
| `GET`, `PUT` | `/api/settings` | Lessor settings (`GET` is 404 until configured) |
| `GET`, `POST` | `/api/tenants` | List / create tenants |
| `GET`, `PUT`, `DELETE` | `/api/tenants/{id}` | Read / replace / delete a tenant |
| `GET`, `POST` | `/api/receipts` | List (`?tenant_id=`) / issue receipts |
| `POST` | `/api/receipts/preview` | Render a PDF without recording it |
| `GET` | `/api/receipts/{id}` | One receipt |
| `GET` | `/api/receipts/{id}/pdf` | The stored PDF |

```bash
curl -X POST localhost:8080/api/receipts \
  -H 'content-type: application/json' \
  -d '{"tenant_id": 1, "period": "2026-12"}'
```

Issue requests accept the same overrides as the CLI (`lessee`, `rent`,
`charges`, `period_start`, `date`, `payment_method`, …), plus `number` and
`force`. On `PUT /api/tenants/{id}`, `null` for `rent`, `charges`, `energy` or
`property_address` falls back to the settings. Errors are returned as
`{"error": "..."}` with status 404, 409 (duplicate, not configured) or 422
(invalid data).

The API has no authentication, so it only listens on the loopback interface
and rejects requests whose `Host` is not `localhost`, `127.0.0.1` or `[::1]`
(protection against DNS rebinding from web pages).

## Web interface

```bash
rent-receip serve --open    # http://127.0.0.1:8080
```

The interface (in French) is embedded in the binary: a dashboard of the month,
tenants, the receipt history with the PDFs, and issuing with a live preview. The
CLI keeps working on the same data while it runs.

The source lives in `web/` (Vite + React + TypeScript). During development, run
the API and the UI dev server side by side:

```bash
cargo run -- serve          # API on 127.0.0.1:8080
cd web && npm install && npm run dev   # UI on http://localhost:5173
```

Vite forwards `/api` to the Rust server. `npm run build` type-checks and writes
the production bundle to `web/dist`, which `build.rs` embeds at the next
`cargo build`. Fonts are bundled, so the interface makes
no request outside your machine.

## Amounts and currency

Amounts are in euros by default and may have cents: `650`, `650,50` and
`650.50` are all accepted. They are stored as whole cents, so totals are exact
and never suffer from floating-point rounding. Receipts print them the French
way, `1 250,50 €`, and in words, *mille deux cent cinquante euros et cinquante
centimes*.

Another currency can be set with `rent-receip init --force` or in the settings
page (an ISO code such as `CHF`). CFA francs (`XOF`, `XAF`, `FCFA`) are written
without cents.

In the REST API, amounts are integers in cents, in fields ending with `_cents`
(`"rent_cents": 65050` is 650,50 €).

## Data storage

Settings, tenants and issued receipts (including their PDFs) are kept in a
single SQLite file. `rent-receip show` prints its path, typically
`~/.local/share/rent-receip/data.db` on Linux. It lives outside the checkout,
so rebuilding or reinstalling never touches it.

Set `RENT_RECEIP_HOME=/some/dir` to keep the database (and look for a legacy
config) in another directory instead.

### Updating

```bash
git pull
./scripts/install.sh
```

Your data carries over. When the new version first opens the database it
applies any pending schema migrations, after saving the previous version to
`backups/pre-migration-vN-to-vM-<date>.db` next to the database (the last 10
are kept). The install script also takes a backup with the old version before
replacing it. An older binary refuses to open a database that a newer one has
already upgraded, rather than misreading it.

### Backups and restore

```bash
rent-receip backup                 # → backups/data-<date>.db (kept forever)
rent-receip backup -o ~/Documents/quittances.db
```

A backup is a complete, consistent copy, safe to take while `serve` runs. Copy
it to another disk or cloud folder now and then. To restore, stop `serve`, then
replace the database with the copy:

```bash
db="$(rent-receip show | head -1)"
mv "$db" "$db.broken" && rm -f "$db-wal" "$db-shm"
cp ~/.local/share/rent-receip/backups/data-2026-12-04_193000.db "$db"
```

**Upgrading from 0.1:** the first run reads your existing
`~/.config/rent-receip/config.toml` into the database, including the receipt
counter. The file is no longer used afterwards; change settings with
`rent-receip init --force`.

## How it works

- `src/settings.rs` defines the lessor settings and file locations.
- `src/store/` is the SQLite layer (settings, tenants, receipts), with schema
  migrations in `src/store/migrations/`.
- `src/api/` is the axum REST API.
- `web/` is the React interface.
- `src/issue.rs` merges settings, a tenant profile and per-run overrides into a
  receipt.
- `src/receipt.rs` holds the data model, French amount-to-words conversion and
  period helpers.
- `src/render/` defines a `Renderer` trait with a Typst implementation.
- `assets/receipt.typ` is the receipt layout, embedded with `include_str!`.

Numbering, rendering and recording happen in one database transaction, so two
runs at the same time never share a number and a failed render does not use one
up.

To customise the document, edit `assets/receipt.typ` and rebuild. Because the
template is embedded, the binary stays self-contained.

## Development

`cargo run` and `cargo test` use a separate database in `.dev-data/` (set in
`.cargo/config.toml`), so development never touches the data of the installed
app. Schema changes follow the rules in
[`src/store/migrations/README.md`](src/store/migrations/README.md).

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
(cd web && npm run typecheck)
```

## Uninstall

```bash
cargo uninstall rent_receip
rm -rf ~/.local/share/rent-receip   # optional: remove tenants, receipts and backups
rm -rf ~/.config/rent-receip        # optional: remove a pre-0.2 config file
```

## License

MIT. See [LICENSE](LICENSE).
