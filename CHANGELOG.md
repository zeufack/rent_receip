# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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

### Changed

- Settings move from `config.toml` to the database. Existing config files are
  imported automatically on first run.
- Receipt numbers are allocated in a transaction, so concurrent runs can no
  longer produce duplicate numbers and failed renders do not consume one.
- Amount flags accept digit separators, e.g. `--rent "350 000"`.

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
