//! SQLite persistence for settings, tenants and issued receipts.
//!
//! All SQL lives in this module so the CLI and the REST API share one
//! implementation. Schema changes are applied as ordered migrations when the
//! database is opened, after an automatic backup of the previous version.
//! See `migrations/README.md` for the rules.

pub mod backup;
mod receipts;
mod tenants;

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use rusqlite_migration::{M, Migrations, SchemaVersion};

use crate::error::conflict;
use crate::settings::Settings;

pub use backup::Upgrade;
pub use receipts::StoredReceipt;
pub use tenants::{Tenant, TenantData};

const MIGRATIONS: &[M<'static>] = &[
    M::up(include_str!("migrations/001_initial.sql")),
    M::up(include_str!("migrations/002_amounts_in_cents.sql")),
];

/// Schema version this build creates and understands.
pub const SCHEMA_VERSION: usize = MIGRATIONS.len();

/// Handle to the application database.
pub struct Store {
    conn: Connection,
    upgrade: Option<Upgrade>,
}

impl Store {
    /// Opens (creating if needed) the database file and applies migrations.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .with_context(|| format!("cannot create {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("cannot open database at {}", path.display()))?;
        // WAL lets the CLI read while the server writes, and vice versa.
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        Self::init(conn, Some(path))
    }

    /// Opens a throwaway database, used by tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?, None)
    }

    /// Applies pending migrations. For a file database that already has
    /// data, the previous version is first copied to `backups/`.
    fn init(conn: Connection, path: Option<&Path>) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // Wait instead of failing immediately if another process (e.g. the
        // CLI while the server runs) holds the write lock.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;

        let migrations = Migrations::from_slice(MIGRATIONS);
        let current = migrations
            .current_version(&conn)
            .context("cannot read the database schema version")?;
        let from = match current {
            SchemaVersion::NoneSet => 0,
            SchemaVersion::Inside(version) => version.get(),
            SchemaVersion::Outside(version) => {
                let hint = path
                    .map(|p| {
                        format!(
                            ", or restore a backup from {}",
                            backup::backup_dir(p).display()
                        )
                    })
                    .unwrap_or_default();
                return Err(conflict(format!(
                    "this database uses schema v{version}, created by a newer rent-receip; \
                     this version ({}) only knows up to v{SCHEMA_VERSION}. \
                     Install the newer version{hint}",
                    env!("CARGO_PKG_VERSION"),
                )));
            }
        };

        let mut store = Self {
            conn,
            upgrade: None,
        };
        // A brand-new database (v0) has nothing to protect.
        if let Some(path) = path
            && from > 0
            && from < SCHEMA_VERSION
        {
            let copy = backup::automatic_backup_path(path, from, SCHEMA_VERSION);
            store
                .backup_to(&copy)
                .context("refusing to migrate without a backup")?;
            backup::prune_automatic(&backup::backup_dir(path))?;
            store.upgrade = Some(Upgrade {
                from,
                to: SCHEMA_VERSION,
                backup: copy,
            });
        }

        migrations
            .to_latest(&mut store.conn)
            .context("cannot migrate the database schema")?;
        Ok(store)
    }

    /// Set when opening this database applied migrations.
    pub fn upgrade(&self) -> Option<&Upgrade> {
        self.upgrade.as_ref()
    }

    /// Where the database file is, `None` in memory.
    pub fn path(&self) -> Option<PathBuf> {
        self.conn
            .path()
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
    }

    pub fn settings(&self) -> Result<Option<Settings>> {
        self.conn
            .query_row(
                "SELECT lessor_name, lessor_address, property_address, city,
                        default_rent_cents, default_charges_cents, currency,
                        receipt_prefix, next_receipt_number
                 FROM settings WHERE id = 1",
                [],
                |row| {
                    Ok(Settings {
                        lessor_name: row.get(0)?,
                        lessor_address: row.get(1)?,
                        property_address: row.get(2)?,
                        city: row.get(3)?,
                        default_rent: row.get(4)?,
                        default_charges: row.get(5)?,
                        currency: row.get(6)?,
                        receipt_prefix: row.get(7)?,
                        next_receipt_number: row.get(8)?,
                    })
                },
            )
            .optional()
            .context("cannot read settings")
    }

    /// The number the next auto-numbered receipt will get, without using it.
    pub fn next_receipt_number(&self) -> Result<String> {
        let settings = self
            .settings()?
            .ok_or_else(|| conflict("no settings found — run `rent-receip init` first"))?;
        Ok(settings.format_number(settings.next_receipt_number))
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<()> {
        settings.validate()?;
        self.conn
            .execute(
                "INSERT INTO settings (id, lessor_name, lessor_address, property_address, city,
                                       default_rent_cents, default_charges_cents, currency,
                                       receipt_prefix, next_receipt_number)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET
                    lessor_name = excluded.lessor_name,
                    lessor_address = excluded.lessor_address,
                    property_address = excluded.property_address,
                    city = excluded.city,
                    default_rent_cents = excluded.default_rent_cents,
                    default_charges_cents = excluded.default_charges_cents,
                    currency = excluded.currency,
                    receipt_prefix = excluded.receipt_prefix,
                    next_receipt_number = excluded.next_receipt_number",
                params![
                    settings.lessor_name,
                    settings.lessor_address,
                    settings.property_address,
                    settings.city,
                    settings.default_rent,
                    settings.default_charges,
                    settings.currency,
                    settings.receipt_prefix,
                    settings.next_receipt_number,
                ],
            )
            .context("cannot save settings")?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Cents;

    pub(crate) fn sample_settings() -> Settings {
        Settings {
            lessor_name: "Jean Dupont".into(),
            lessor_address: "12 rue des Palmiers".into(),
            property_address: "Appartement 3".into(),
            city: "Lyon".into(),
            default_rent: Cents(65_000),
            default_charges: Cents(4_530),
            currency: "EUR".into(),
            receipt_prefix: "Q".into(),
            next_receipt_number: 1,
        }
    }

    #[test]
    fn migrations_are_valid() {
        Migrations::from_slice(MIGRATIONS).validate().unwrap();
    }

    #[test]
    fn settings_round_trip_and_update() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.settings().unwrap().is_none());

        let mut settings = sample_settings();
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap(), Some(settings.clone()));

        settings.city = "Yaoundé".into();
        store.save_settings(&settings).unwrap();
        assert_eq!(store.settings().unwrap().unwrap().city, "Yaoundé");
    }

    #[test]
    fn migration_2_converts_whole_units_to_cents() {
        let mut conn = Connection::open_in_memory().unwrap();
        Migrations::from_slice(&MIGRATIONS[..1])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute_batch(
            "INSERT INTO settings (id, lessor_name, default_rent, default_charges)
                 VALUES (1, 'Jean Dupont', 650, 45);
             INSERT INTO tenants (alias, name, rent) VALUES ('marie', 'Marie Dubois', 620);
             INSERT INTO receipts (number, tenant_id, issue_date, period, period_start,
                                   period_end, lessor_name, lessor_address, lessee_name,
                                   lessee_address, lessee_civility, property_address, city,
                                   rent, charges, energy, total, currency, payment_method,
                                   payment_date, pdf)
                 VALUES ('Q-0001', 1, '', 'Novembre 2026', '', '', '', '', 'Marie Dubois',
                         '', '', '', '', 620, 45, 0, 665, 'EUR', '', '', x'00');",
        )
        .unwrap();

        let store = Store::init(conn, None).unwrap();
        let settings = store.settings().unwrap().unwrap();
        assert_eq!(settings.default_rent, Cents(65_000));
        assert_eq!(settings.default_charges, Cents(4_500));
        let tenant = store.tenant_by_alias("marie").unwrap().unwrap();
        assert_eq!(tenant.data.rent, Some(Cents(62_000)));
        assert_eq!(tenant.data.charges, None, "NULL stays NULL");
        let receipt = store.receipt_by_number("Q-0001").unwrap().unwrap();
        assert_eq!(receipt.receipt.total, Cents(66_500));
    }

    /// A file database at schema v1 holding one settings row.
    fn v1_file(dir: &Path) -> PathBuf {
        let path = dir.join("data.db");
        let mut conn = Connection::open(&path).unwrap();
        Migrations::from_slice(&MIGRATIONS[..1])
            .to_latest(&mut conn)
            .unwrap();
        conn.execute(
            "INSERT INTO settings (id, lessor_name, default_rent) VALUES (1, 'Jean Dupont', 650)",
            [],
        )
        .unwrap();
        path
    }

    #[test]
    fn upgrading_backs_up_the_previous_version_first() {
        let dir = tempfile::tempdir().unwrap();
        let path = v1_file(dir.path());

        let store = Store::open(&path).unwrap();
        let upgrade = store.upgrade().expect("migrations ran").clone();
        assert_eq!((upgrade.from, upgrade.to), (1, SCHEMA_VERSION));
        assert!(upgrade.backup.starts_with(dir.path().join("backups")));
        assert_eq!(
            store.settings().unwrap().unwrap().default_rent,
            Cents(65_000)
        );

        // The copy is the untouched v1 database.
        let copy = Connection::open(&upgrade.backup).unwrap();
        let version: i64 = copy
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(version, 1);
        let rent: i64 = copy
            .query_row("SELECT default_rent FROM settings", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rent, 650);

        // Reopening an up-to-date database does nothing.
        drop(store);
        assert!(Store::open(&path).unwrap().upgrade().is_none());
    }

    #[test]
    fn new_databases_are_not_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("data.db")).unwrap();
        assert!(store.upgrade().is_none());
        assert!(!dir.path().join("backups").exists());
    }

    #[test]
    fn refuses_a_database_from_a_newer_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data.db");
        Store::open(&path).unwrap();
        Connection::open(&path)
            .unwrap()
            .pragma_update(None, "user_version", 99)
            .unwrap();

        let err = Store::open(&path).err().expect("must refuse");
        let message = format!("{err:#}");
        assert!(message.contains("schema v99"), "{message}");
        assert!(message.contains("newer rent-receip"), "{message}");
        assert!(message.contains("backups"), "{message}");
    }

    #[test]
    fn manual_backups_refuse_to_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(&dir.path().join("data.db")).unwrap();
        store.save_settings(&sample_settings()).unwrap();

        let dest = dir.path().join("copies/one.db");
        store.backup_to(&dest).unwrap();
        let copy = Store::open(&dest).unwrap();
        assert_eq!(copy.settings().unwrap(), Some(sample_settings()));
        assert!(store.backup_to(&dest).is_err());
    }

    #[test]
    fn keeps_only_the_latest_automatic_backups() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..backup::KEEP_AUTOMATIC + 3 {
            let name = format!("pre-migration-v1-to-v2-{i:02}.db");
            fs::write(dir.path().join(name), b"x").unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        fs::write(dir.path().join("data-manual.db"), b"x").unwrap();

        backup::prune_automatic(dir.path()).unwrap();
        let mut left: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left.len(), backup::KEEP_AUTOMATIC + 1);
        assert!(left.contains(&"data-manual.db".to_string()), "manual kept");
        assert!(
            !left.contains(&"pre-migration-v1-to-v2-00.db".to_string()),
            "oldest gone"
        );
    }

    #[test]
    fn reopening_a_file_keeps_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested/data.db");
        Store::open(&path)
            .unwrap()
            .save_settings(&sample_settings())
            .unwrap();
        assert!(Store::open(&path).unwrap().settings().unwrap().is_some());
    }
}
