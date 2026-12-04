use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, Row, TransactionBehavior, params};
use serde::Serialize;

use super::Store;
use super::tenants::is_unique_violation;
use crate::error::conflict;
use crate::receipt::Receipt;

/// A receipt as recorded in the database (the PDF is fetched separately).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StoredReceipt {
    pub id: i64,
    /// `None` for ad-hoc receipts or when the tenant was deleted since.
    pub tenant_id: Option<i64>,
    pub created_at: String,
    #[serde(flatten)]
    pub receipt: Receipt,
}

const COLUMNS: &str = "id, tenant_id, created_at, number, issue_date, period, period_start, \
                       period_end, lessor_name, lessor_address, lessee_name, lessee_address, \
                       lessee_civility, property_address, city, rent_cents, charges_cents, \
                       energy_cents, total_cents, currency, payment_method, payment_date";

fn from_row(row: &Row<'_>) -> rusqlite::Result<StoredReceipt> {
    Ok(StoredReceipt {
        id: row.get(0)?,
        tenant_id: row.get(1)?,
        created_at: row.get(2)?,
        receipt: Receipt {
            number: row.get(3)?,
            date: row.get(4)?,
            period: row.get(5)?,
            period_start: row.get(6)?,
            period_end: row.get(7)?,
            lessor_name: row.get(8)?,
            lessor_address: row.get(9)?,
            lessee_name: row.get(10)?,
            lessee_address: row.get(11)?,
            lessee_civility: row.get(12)?,
            property_address: row.get(13)?,
            city: row.get(14)?,
            rent: row.get(15)?,
            charges: row.get(16)?,
            energy: row.get(17)?,
            total: row.get(18)?,
            currency: row.get(19)?,
            payment_method: row.get(20)?,
            payment_date: row.get(21)?,
        },
    })
}

impl Store {
    /// Numbers, renders and records a receipt in a single transaction.
    ///
    /// With `number = None` the next number is taken from the settings and
    /// the counter is advanced. The write lock is held from numbering to
    /// insert, so two concurrent runs can never get the same number, and a
    /// failed render leaves the counter untouched.
    pub fn issue_receipt(
        &mut self,
        mut receipt: Receipt,
        tenant_id: Option<i64>,
        number: Option<&str>,
        render: impl FnOnce(&Receipt) -> Result<Vec<u8>>,
    ) -> Result<StoredReceipt> {
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;

        receipt.number = match number {
            Some(number) => number.to_string(),
            None => {
                let (prefix, next): (String, u64) = tx
                    .query_row(
                        "SELECT receipt_prefix, next_receipt_number FROM settings WHERE id = 1",
                        [],
                        |row| Ok((row.get(0)?, row.get(1)?)),
                    )
                    .optional()?
                    .ok_or_else(|| conflict("no settings found — run `rent-receip init` first"))?;
                tx.execute(
                    "UPDATE settings SET next_receipt_number = ?1 WHERE id = 1",
                    [next + 1],
                )?;
                crate::settings::format_number(&prefix, next)
            }
        };

        let pdf = render(&receipt)?;

        let r = &receipt;
        let inserted = tx.execute(
            "INSERT INTO receipts (number, tenant_id, issue_date, period, period_start, period_end,
                                   lessor_name, lessor_address, lessee_name, lessee_address,
                                   lessee_civility, property_address, city, rent_cents,
                                   charges_cents, energy_cents, total_cents, currency,
                                   payment_method, payment_date, pdf)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                     ?17, ?18, ?19, ?20, ?21)",
            params![
                r.number,
                tenant_id,
                r.date,
                r.period,
                r.period_start,
                r.period_end,
                r.lessor_name,
                r.lessor_address,
                r.lessee_name,
                r.lessee_address,
                r.lessee_civility,
                r.property_address,
                r.city,
                r.rent,
                r.charges,
                r.energy,
                r.total,
                r.currency,
                r.payment_method,
                r.payment_date,
                pdf,
            ],
        );
        match inserted {
            Ok(_) => {}
            Err(err) if is_unique_violation(&err) => {
                return Err(conflict(format!(
                    "receipt number `{}` already exists",
                    receipt.number
                )));
            }
            Err(err) => return Err(err).context("cannot record the receipt"),
        }
        let id = tx.last_insert_rowid();
        let stored = tx.query_row(
            &format!("SELECT {COLUMNS} FROM receipts WHERE id = ?1"),
            [id],
            from_row,
        )?;
        tx.commit().context("cannot record the receipt")?;
        Ok(stored)
    }

    /// Lists receipts, newest first, optionally for one tenant only.
    pub fn receipts(&self, tenant_id: Option<i64>) -> Result<Vec<StoredReceipt>> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT {COLUMNS} FROM receipts
             WHERE ?1 IS NULL OR tenant_id = ?1
             ORDER BY id DESC"
        ))?;
        let receipts = stmt
            .query_map([tenant_id], from_row)?
            .collect::<rusqlite::Result<_>>()
            .context("cannot list receipts")?;
        Ok(receipts)
    }

    pub fn receipt(&self, id: i64) -> Result<Option<StoredReceipt>> {
        self.conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM receipts WHERE id = ?1"),
                [id],
                from_row,
            )
            .optional()
            .context("cannot read receipt")
    }

    pub fn receipt_by_number(&self, number: &str) -> Result<Option<StoredReceipt>> {
        self.conn
            .query_row(
                &format!("SELECT {COLUMNS} FROM receipts WHERE number = ?1"),
                [number],
                from_row,
            )
            .optional()
            .context("cannot read receipt")
    }

    /// Latest receipt already issued to `tenant_id` for this (normalized) period.
    pub fn receipt_for_period(
        &self,
        tenant_id: i64,
        period: &str,
    ) -> Result<Option<StoredReceipt>> {
        self.conn
            .query_row(
                &format!(
                    "SELECT {COLUMNS} FROM receipts WHERE tenant_id = ?1 AND period = ?2
                     ORDER BY id DESC LIMIT 1"
                ),
                params![tenant_id, period],
                from_row,
            )
            .optional()
            .context("cannot read receipt")
    }

    /// The PDF exactly as it was issued.
    pub fn receipt_pdf(&self, id: i64) -> Result<Option<Vec<u8>>> {
        self.conn
            .query_row("SELECT pdf FROM receipts WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()
            .context("cannot read receipt PDF")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::money::Cents;
    use crate::store::tenants::tests::marie;
    use crate::store::tests::sample_settings;
    use anyhow::bail;

    fn draft() -> Receipt {
        Receipt {
            number: String::new(),
            date: "08/11/2026".into(),
            period: "Novembre 2026".into(),
            period_start: "05/11/2026".into(),
            period_end: "04/12/2026".into(),
            lessor_name: "Jean Dupont".into(),
            lessor_address: String::new(),
            lessee_name: "Marie Dubois".into(),
            lessee_address: String::new(),
            lessee_civility: "Madame".into(),
            property_address: "Appartement 3".into(),
            city: "Lyon".into(),
            rent: Cents(62_000),
            charges: Cents(4_530),
            energy: Cents::ZERO,
            total: Cents(66_530),
            currency: "EUR".into(),
            payment_method: String::new(),
            payment_date: "05/11/2026".into(),
        }
    }

    fn fake_pdf(receipt: &Receipt) -> Result<Vec<u8>> {
        Ok(format!("%PDF-{}", receipt.number).into_bytes())
    }

    fn store() -> Store {
        let store = Store::open_in_memory().unwrap();
        store.save_settings(&sample_settings()).unwrap();
        store
    }

    #[test]
    fn numbers_receipts_sequentially_and_stores_the_pdf() {
        let mut store = store();
        let tenant = store.create_tenant(&marie()).unwrap();

        let first = store
            .issue_receipt(draft(), Some(tenant.id), None, fake_pdf)
            .unwrap();
        let second = store.issue_receipt(draft(), None, None, fake_pdf).unwrap();

        assert_eq!(first.receipt.number, "Q-0001");
        assert_eq!(second.receipt.number, "Q-0002");
        assert_eq!(store.settings().unwrap().unwrap().next_receipt_number, 3);
        assert_eq!(
            store.receipt_pdf(first.id).unwrap().unwrap(),
            b"%PDF-Q-0001"
        );
        assert_eq!(first.receipt.rent, Cents(62_000));
    }

    #[test]
    fn explicit_number_does_not_advance_the_counter() {
        let mut store = store();
        let stored = store
            .issue_receipt(draft(), None, Some("MANUAL-1"), fake_pdf)
            .unwrap();
        assert_eq!(stored.receipt.number, "MANUAL-1");
        assert_eq!(store.settings().unwrap().unwrap().next_receipt_number, 1);

        let err = store
            .issue_receipt(draft(), None, Some("MANUAL-1"), fake_pdf)
            .unwrap_err();
        assert!(err.to_string().contains("already exists"), "{err}");
    }

    #[test]
    fn failed_render_rolls_back_the_counter() {
        let mut store = store();
        let result = store.issue_receipt(draft(), None, None, |_| bail!("boom"));
        assert!(result.is_err());
        assert_eq!(store.settings().unwrap().unwrap().next_receipt_number, 1);
        assert!(store.receipts(None).unwrap().is_empty());
    }

    #[test]
    fn requires_settings_for_auto_numbering() {
        let mut store = Store::open_in_memory().unwrap();
        let err = store
            .issue_receipt(draft(), None, None, fake_pdf)
            .unwrap_err();
        assert!(err.to_string().contains("init"), "{err}");
    }

    #[test]
    fn filters_and_finds_receipts() {
        let mut store = store();
        let tenant = store.create_tenant(&marie()).unwrap();
        store
            .issue_receipt(draft(), Some(tenant.id), None, fake_pdf)
            .unwrap();
        store.issue_receipt(draft(), None, None, fake_pdf).unwrap();

        assert_eq!(store.receipts(None).unwrap().len(), 2);
        let mine = store.receipts(Some(tenant.id)).unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].receipt.number, "Q-0001");

        assert!(
            store
                .receipt_for_period(tenant.id, "Novembre 2026")
                .unwrap()
                .is_some()
        );
        assert!(
            store
                .receipt_for_period(tenant.id, "Décembre 2026")
                .unwrap()
                .is_none()
        );
        assert!(store.receipt_by_number("Q-0002").unwrap().is_some());
    }

    #[test]
    fn deleting_a_tenant_keeps_their_receipts() {
        let mut store = store();
        let tenant = store.create_tenant(&marie()).unwrap();
        let stored = store
            .issue_receipt(draft(), Some(tenant.id), None, fake_pdf)
            .unwrap();
        store.delete_tenant(tenant.id).unwrap();

        let kept = store
            .receipt_by_number(&stored.receipt.number)
            .unwrap()
            .unwrap();
        assert_eq!(kept.tenant_id, None);
        assert_eq!(kept.receipt.lessee_name, "Marie Dubois");
    }
}
