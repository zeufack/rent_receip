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

const number = new Intl.NumberFormat("fr-FR", { maximumFractionDigits: 0 });

/** `350000` → `350 000` (narrow no-break spaces). */
export const amount = (value: number) => number.format(value);

/** Compact figure for charts: `1,2 M`, `975 k`. */
export function compact(value: number): string {
  if (value >= 1_000_000) return `${(value / 1_000_000).toLocaleString("fr-FR", { maximumFractionDigits: 1 })} M`;
  if (value >= 10_000) return `${Math.round(value / 1000).toLocaleString("fr-FR")} k`;
  return amount(value);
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

/** Monthly amount a tenant is expected to pay, with settings fallbacks. */
export function expectedTotal(tenant: Tenant, settings: Settings): number {
  return (
    (tenant.rent ?? settings.default_rent) +
    (tenant.charges ?? settings.default_charges) +
    (tenant.energy ?? 0)
  );
}

/** `du 5 au 4`, or `mois civil` for tenants starting on the 1st. */
export function periodRange(startDay: number): string {
  return startDay === 1 ? "Mois civil" : `Du ${startDay} au ${startDay - 1}`;
}

export function formatNumber(settings: Pick<Settings, "receipt_prefix">, n: number): string {
  return `${settings.receipt_prefix}-${String(n).padStart(4, "0")}`;
}
