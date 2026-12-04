-- Amounts move from whole currency units to cents, so euro amounts such as
-- 45,30 € are exact. Existing values are multiplied by 100.

ALTER TABLE settings RENAME COLUMN default_rent TO default_rent_cents;
ALTER TABLE settings RENAME COLUMN default_charges TO default_charges_cents;
UPDATE settings SET default_rent_cents = default_rent_cents * 100,
                    default_charges_cents = default_charges_cents * 100;

ALTER TABLE tenants RENAME COLUMN rent TO rent_cents;
ALTER TABLE tenants RENAME COLUMN charges TO charges_cents;
ALTER TABLE tenants RENAME COLUMN energy TO energy_cents;
UPDATE tenants SET rent_cents = rent_cents * 100,
                   charges_cents = charges_cents * 100,
                   energy_cents = energy_cents * 100;

ALTER TABLE receipts RENAME COLUMN rent TO rent_cents;
ALTER TABLE receipts RENAME COLUMN charges TO charges_cents;
ALTER TABLE receipts RENAME COLUMN energy TO energy_cents;
ALTER TABLE receipts RENAME COLUMN total TO total_cents;
UPDATE receipts SET rent_cents = rent_cents * 100,
                    charges_cents = charges_cents * 100,
                    energy_cents = energy_cents * 100,
                    total_cents = total_cents * 100;
