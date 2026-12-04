import type { Settings, Tenant } from "./api";

// Must match `normalize_period` in src/receipt.rs, since receipts store the
// label and the dashboard compares labels.
const MONTHS = [
  "Janvier",
  "Février",
  "Mars",
  "Avril",
  "Mai",
  "Juin",
  "Juillet",
  "Août",
  "Septembre",
  "Octobre",
  "Novembre",
  "Décembre",
];

const SHORT_MONTHS = ["janv", "févr", "mars", "avr", "mai", "juin", "juil", "août", "sept", "oct", "nov", "déc"];

/** `YYYY-MM` for a date (local time). */
export function monthKey(date = new Date()): string {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}`;
}

export function parseMonth(key: string): { year: number; month: number } {
  const [year, month] = key.split("-").map(Number);
  return { year: year ?? 1970, month: month ?? 1 };
}

export function shiftMonth(key: string, delta: number): string {
  const { year, month } = parseMonth(key);
  return monthKey(new Date(year, month - 1 + delta, 1));
}

/** `2026-11` → `Novembre 2026`. */
export function periodLabel(key: string): string {
  const { year, month } = parseMonth(key);
  return `${MONTHS[month - 1]} ${year}`;
}

export function shortMonth(key: string): string {
  return SHORT_MONTHS[parseMonth(key).month - 1] ?? "";
}

/** `Novembre 2026` → `2026-11`, or `null` for free-text periods. */
export function periodKey(label: string): string | null {
  const match = /^(\p{L}+) (\d{4})$/u.exec(label.trim());
  if (!match) return null;
  const index = MONTHS.findIndex((m) => m.toLowerCase() === match[1]!.toLowerCase());
  return index < 0 ? null : `${match[2]}-${String(index + 1).padStart(2, "0")}`;
}

/** The `count` month keys ending at `last`, oldest first. */
export function lastMonths(last: string, count: number): string[] {
  return Array.from({ length: count }, (_, i) => shiftMonth(last, i - count + 1));
}

/* --- Money: integer cents, mirroring src/money.rs -------------------- */

/** CFA francs have no subunit in use; everything else shows cents. */
export function hasSubunit(currency: string): boolean {
  return !["FCFA", "XAF", "XOF", "CFA"].includes(currency.trim().toUpperCase());
}

/** `EUR` → `€`; unknown codes are shown as is. */
export function currencySymbol(currency: string): string {
  const code = currency.trim().toUpperCase();
  if (["EUR", "EURO", "EUROS", "€"].includes(code)) return "€";
  if (code === "USD" || code === "$") return "$";
  if (code === "GBP" || code === "£") return "£";
  return currency.trim();
}

const grouped = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 0 });

/** `65050` → `650,50` (or `650` for currencies without cents). */
export function amount(cents: number, currency: string): string {
  const units = grouped.format(Math.floor(cents / 100));
  return hasSubunit(currency) ? `${units},${String(cents % 100).padStart(2, "0")}` : units;
}

/** `65050` → `650,50 €`. */
export const money = (cents: number, currency: string) => `${amount(cents, currency)} ${currencySymbol(currency)}`;

/** Compact figure for charts: `8,2 k`, `1,2 M` (from cents). */
export function compact(cents: number): string {
  const units = cents / 100;
  if (units >= 1_000_000) return `${(units / 1_000_000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} M`;
  if (units >= 10_000) return `${(units / 1000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} k`;
  return grouped.format(Math.round(units));
}

/**
 * Parses `650`, `650,5`, `650.50` or `1 250,00` into cents.
 * `undefined` for an empty field, `null` when invalid.
 */
export function parseCents(raw: string): number | null | undefined {
  const clean = raw.replace(/[\s_\u00a0\u202f]/g, "");
  if (clean === "") return undefined;
  const match = /^(\d+)(?:[.,](\d{0,2}))?$/.exec(clean);
  if (!match) return null;
  const cents = Number(match[1]) * 100 + Number((match[2] ?? "").padEnd(2, "0"));
  return Number.isSafeInteger(cents) ? cents : null;
}

/** Cents → editable text, e.g. `650,50`, without grouping spaces. */
export function centsInput(cents: number | null | undefined): string {
  if (cents === null || cents === undefined) return "";
  return `${Math.floor(cents / 100)},${String(cents % 100).padStart(2, "0")}`;
}

/** `<input type="date">` value → `dd/mm/yyyy`. */
export function toFrenchDate(iso: string): string {
  const [y, m, d] = iso.split("-");
  return y && m && d ? `${d}/${m}/${y}` : "";
}

export function todayIso(): string {
  const now = new Date();
  return `${monthKey(now)}-${String(now.getDate()).padStart(2, "0")}`;
}

export function longToday(): string {
  return new Date().toLocaleDateString("fr-FR", { weekday: "long", day: "numeric", month: "long" });
}

export function initials(name: string): string {
  const parts = name.trim().split(/\s+/).filter(Boolean);
  const first = parts[0]?.[0] ?? "";
  const last = parts.length > 1 ? (parts[parts.length - 1]?.[0] ?? "") : "";
  return (first + last).toUpperCase() || "?";
}

export function displayName(t: { civility: string; name: string }): string {
  return `${t.civility} ${t.name}`.trim();
}

/** Monthly cents a tenant is expected to pay, with settings fallbacks. */
export function expectedTotal(tenant: Tenant, settings: Settings): number {
  return (
    (tenant.rent_cents ?? settings.default_rent_cents) +
    (tenant.charges_cents ?? settings.default_charges_cents) +
    (tenant.energy_cents ?? 0)
  );
}

/** `du 5 au 4`, or `mois civil` for tenants starting on the 1st. */
export function periodRange(startDay: number): string {
  return startDay === 1 ? "Mois civil" : `Du ${startDay} au ${startDay - 1}`;
}

export function formatNumber(settings: Pick<Settings, "receipt_prefix">, n: number): string {
  return `${settings.receipt_prefix}-${String(n).padStart(4, "0")}`;
}
