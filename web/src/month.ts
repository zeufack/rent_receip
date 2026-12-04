import type { Receipt, Settings, Tenant } from "./api";
import { expectedTotal, periodLabel } from "./format";

export interface TenantMonth {
  tenant: Tenant;
  expected: number;
  receipt: Receipt | undefined;
}

export interface MonthStatus {
  label: string;
  lines: TenantMonth[];
  issued: number;
  missing: TenantMonth[];
  collected: number;
  expected: number;
}

/** Who has (and has not) received a receipt for `month` (`YYYY-MM`). */
export function monthStatus(
  month: string,
  tenants: Tenant[],
  receipts: Receipt[],
  settings: Settings,
): MonthStatus {
  const label = periodLabel(month);
  const ofMonth = receipts.filter((r) => r.period === label);
  const lines = tenants.map((tenant) => ({
    tenant,
    expected: expectedTotal(tenant, settings),
    // Receipts are newest first, so this is the latest one.
    receipt: ofMonth.find((r) => r.tenant_id === tenant.id),
  }));
  const missing = lines.filter((line) => !line.receipt);
  return {
    label,
    lines,
    issued: lines.length - missing.length,
    missing,
    collected: ofMonth.reduce((sum, r) => sum + r.total_cents, 0),
    expected: lines.reduce((sum, line) => sum + line.expected, 0),
  };
}
