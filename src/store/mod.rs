//! SQLite persistence for settings, tenants and issued receipts.
//!
//! All SQL lives in this module so the CLI and the (upcoming) REST API share
//! one implementation. Schema changes are applied as ordered migrations when
//! the database is opened.

mod receipts;
mod tenants;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension, params};
use rusqlite_migration::{M, Migrations};

use crate::error::conflict;
use crate::settings::Settings;

pub use receipts::StoredReceipt;
pub use tenants::{Tenant, TenantData};

const MIGRATIONS: &[M<'static>] = &[M::up(include_str!("migrations/001_initial.sql"))];

/// Handle to the application database.
pub struct Store {
    conn: Connection,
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
        Self::init(conn)
    }

    /// Opens a throwaway database, used by tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "foreign_keys", "ON")?;
        // Wait instead of failing immediately if another process (e.g. the
        // CLI while the server runs) holds the write lock.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        Migrations::from_slice(MIGRATIONS)
            .to_latest(&mut conn)
            .context("cannot migrate the database schema")?;
        Ok(Self { conn })
    }

    pub fn settings(&self) -> Result<Option<Settings>> {
        self.conn
            .query_row(
                "SELECT lessor_name, lessor_address, property_address, city,
                        default_rent, default_charges, currency, receipt_prefix,
                        next_receipt_number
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
                                       default_rent, default_charges, currency, receipt_prefix,
                                       next_receipt_number)
                 VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET
                    lessor_name = excluded.lessor_name,
                    lessor_address = excluded.lessor_address,
                    property_address = excluded.property_address,
                    city = excluded.city,
                    default_rent = excluded.default_rent,
                    default_charges = excluded.default_charges,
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

    pub(crate) fn sample_settings() -> Settings {
        Settings {
            lessor_name: "Jean Dupont".into(),
            lessor_address: "12 rue des Palmiers".into(),
            property_address: "Appartement 3".into(),
            city: "Douala".into(),
            default_rent: 350_000,
            default_charges: 25_000,
            currency: "FCFA".into(),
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
