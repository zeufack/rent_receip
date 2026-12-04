-- Lessor details and defaults. Single row, enforced by the CHECK on id.
CREATE TABLE settings (
    id                  INTEGER PRIMARY KEY CHECK (id = 1),
    lessor_name         TEXT    NOT NULL,
    lessor_address      TEXT    NOT NULL DEFAULT '',
    property_address    TEXT    NOT NULL DEFAULT '',
    city                TEXT    NOT NULL DEFAULT '',
    default_rent        INTEGER NOT NULL CHECK (default_rent >= 0),
    default_charges     INTEGER NOT NULL DEFAULT 0 CHECK (default_charges >= 0),
    currency            TEXT    NOT NULL DEFAULT 'FCFA',
    receipt_prefix      TEXT    NOT NULL DEFAULT 'Q',
    next_receipt_number INTEGER NOT NULL DEFAULT 1 CHECK (next_receipt_number >= 1)
);

-- Saved tenant profiles. NULL amounts / property fall back to the settings.
CREATE TABLE tenants (
    id               INTEGER PRIMARY KEY,
    alias            TEXT    NOT NULL UNIQUE COLLATE NOCASE,
    name             TEXT    NOT NULL,
    civility         TEXT    NOT NULL DEFAULT '',
    address          TEXT    NOT NULL DEFAULT '',
    property_address TEXT,
    rent             INTEGER CHECK (rent >= 0),
    charges          INTEGER CHECK (charges >= 0),
    energy           INTEGER CHECK (energy >= 0),
    payment_method   TEXT    NOT NULL DEFAULT '',
    period_start_day INTEGER NOT NULL DEFAULT 1 CHECK (period_start_day BETWEEN 1 AND 28),
    created_at       TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
    updated_at       TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

-- Issued receipts. Every printed value is copied here and the PDF is kept,
-- so later edits to a tenant or to the template never alter a past receipt.
CREATE TABLE receipts (
    id               INTEGER PRIMARY KEY,
    number           TEXT    NOT NULL UNIQUE,
    tenant_id        INTEGER REFERENCES tenants (id) ON DELETE SET NULL,
    issue_date       TEXT    NOT NULL,
    period           TEXT    NOT NULL,
    period_start     TEXT    NOT NULL,
    period_end       TEXT    NOT NULL,
    lessor_name      TEXT    NOT NULL,
    lessor_address   TEXT    NOT NULL,
    lessee_name      TEXT    NOT NULL,
    lessee_address   TEXT    NOT NULL,
    lessee_civility  TEXT    NOT NULL,
    property_address TEXT    NOT NULL,
    city             TEXT    NOT NULL,
    rent             INTEGER NOT NULL,
    charges          INTEGER NOT NULL,
    energy           INTEGER NOT NULL,
    total            INTEGER NOT NULL,
    currency         TEXT    NOT NULL,
    payment_method   TEXT    NOT NULL,
    payment_date     TEXT    NOT NULL,
    pdf              BLOB    NOT NULL,
    created_at       TEXT    NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
);

CREATE INDEX receipts_by_tenant_period ON receipts (tenant_id, period);
