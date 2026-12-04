# Database migrations

The schema evolves through the numbered SQL files in this folder, listed in
`MIGRATIONS` in `../mod.rs`. When a database is opened, the pending ones run
in order inside a transaction, after an automatic copy of the database to
`backups/pre-migration-vN-to-vM-<date>.db` (the 10 most recent are kept).

## Rules

1. **Never edit a released migration.** Users' databases already ran it; a
   change would never reach them and would make fresh and upgraded databases
   differ. Fix mistakes with a new migration.
2. **Only append.** Name new files `NNN_short_description.sql` with the next
   number, and add them at the end of `MIGRATIONS`.
3. **Keep data.** Prefer `ALTER TABLE … RENAME COLUMN` / `ADD COLUMN`. When a
   table must be rebuilt, copy the rows into the new table in the same
   migration.
4. **Test the conversion.** Add a test in `../mod.rs` that builds a database
   at the previous version with realistic rows, opens it with `Store`, and
   checks the converted values (see `migration_2_converts_whole_units_to_cents`).
5. **Mind the other readers.** The REST API, the web UI types
   (`web/src/api.ts`) and the CLI output may need the same change.

## Downgrades

There are no down migrations. An older binary refuses a database whose schema
is newer than it knows. To go back, reinstall the newer version or restore a
copy from `backups/` (see the README).
