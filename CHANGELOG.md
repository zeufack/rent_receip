# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Automatic backup of the database before applying schema migrations
  (`backups/pre-migration-…`, last 10 kept), and a notice when it happens.
- `backup` command for a consistent copy, safe while `serve` runs.
- `scripts/install.sh`: builds the interface, runs the tests, backs up and
  installs.
- Migration rules in `src/store/migrations/README.md`.
- Docker image (`Dockerfile`, `compose.yaml`, `scripts/docker-build.sh`):
  distroless, non-root, read-only, versioned tags, data in a host folder.
- `serve --bind` to choose the listening address (default `127.0.0.1`), with
  a warning for non-loopback addresses.

### Changed

- A database upgraded by a newer version is refused with a clear message
  instead of a generic migration error.
- `cargo run` / `cargo test` use `.dev-data/`, keeping development away from
  the installed app's data.
- `show` prints the schema version and the backups folder.

### Fixed

- Piping output into a command that stops reading early (e.g.
  `rent-receip history | head`) no longer panics with "Broken pipe".

## [0.2.0] - 2026-12-04

### Added

- SQLite storage for settings, tenants and issued receipts, with schema
  migrations.
- `tenant add/list/show/edit/remove` commands and `new --tenant <alias>`.
- `new --save-tenant <alias>` to keep the details of an ad-hoc tenant.
- Per-tenant rental period start day (e.g. from the 5th to the 4th).
- `history` and `reprint` commands; each receipt keeps its exact PDF.
- Duplicate protection when issuing a second receipt for the same tenant and
  period (`--force` to override).
- `RENT_RECEIP_HOME` to relocate the data directory.
- `serve` command: a local REST API (axum) for settings, tenants and receipts,
  including PDF download and preview. Listens on 127.0.0.1 only and checks the
  `Host` header.
- React web interface in `web/` (French): dashboard of the month, tenants,
  receipt history with inline PDFs, issuing with a live preview, settings and a
  first-run setup.
- The web interface is embedded in the binary at build time (`build.rs`);
  `serve` hosts it with a strict Content Security Policy. `serve --open` opens
  it in the browser.

### Changed

- Settings move from `config.toml` to the database. Existing config files are
  imported automatically on first run.
- Receipt numbers are allocated in a transaction, so concurrent runs can no
  longer produce duplicate numbers and failed renders do not consume one.
- The database uses WAL mode so the CLI and the server can work concurrently.
- Amounts are in euros by default and support cents (`--rent 650,50`). They
  are stored as integer cents (migration converts existing data) and written
  in words with centimes. CFA francs remain supported, without cents.
- Amount flags accept digit separators, e.g. `--rent "1 250,50"`.

## [0.1.0] - 2026-11-11

### Added

- `init` command storing lessor details, default rent/charges and receipt
  numbering in a TOML config file.
- `new` command generating a rent receipt PDF from an embedded Typst template.
- `show` command printing the config path and current values.
- French amount-to-words conversion and locale-aware currency wording.
- Configurable rental period, issue date, payment date, receipt number and
  optional payment method.
- MIT license, documentation and CI checks.
