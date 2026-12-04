// Typed client for the `rent-receip serve` REST API.

export interface Settings {
  lessor_name: string;
  lessor_address: string;
  property_address: string;
  city: string;
  /** Amounts are integer cents: 65050 is 650,50 €. */
  default_rent_cents: number;
  default_charges_cents: number;
  /** ISO code such as `EUR`. */
  currency: string;
  receipt_prefix: string;
  next_receipt_number: number;
}

/** `next_receipt_number` is omitted unless the user changes it on purpose. */
export type SettingsUpdate = Omit<Settings, "next_receipt_number"> & {
  next_receipt_number?: number;
};

export interface TenantData {
  alias: string;
  name: string;
  civility: string;
  address: string;
  /** `null` falls back to the settings. */
  property_address: string | null;
  /** Cents; `null` falls back to the settings. */
  rent_cents: number | null;
  charges_cents: number | null;
  energy_cents: number | null;
  payment_method: string;
  period_start_day: number;
}

export interface Tenant extends TenantData {
  id: number;
}

export interface Receipt {
  id: number;
  tenant_id: number | null;
  created_at: string;
  number: string;
  /** Issue date, `dd/mm/yyyy`. */
  date: string;
  /** Normalized label, e.g. `Novembre 2026`. */
  period: string;
  period_start: string;
  period_end: string;
  lessor_name: string;
  lessor_address: string;
  lessee_name: string;
  lessee_address: string;
  lessee_civility: string;
  property_address: string;
  city: string;
  rent_cents: number;
  charges_cents: number;
  energy_cents: number;
  total_cents: number;
  currency: string;
  payment_method: string;
  payment_date: string;
}

export interface IssueRequest {
  tenant_id?: number;
  /** `YYYY-MM`. */
  period: string;
  number?: string;
  force?: boolean;
  lessee?: string;
  civility?: string;
  lessee_address?: string;
  property?: string;
  rent_cents?: number;
  charges_cents?: number;
  energy_cents?: number;
  period_start?: string;
  period_end?: string;
  date?: string;
  payment_date?: string;
  payment_method?: string;
}

export class ApiError extends Error {
  constructor(
    readonly status: number,
    message: string,
  ) {
    super(message);
  }
}

async function request(path: string, init: RequestInit = {}): Promise<Response> {
  const headers = new Headers(init.headers);
  if (init.body !== undefined) headers.set("Content-Type", "application/json");
  let response: Response;
  try {
    response = await fetch(path, { ...init, headers });
  } catch {
    throw new ApiError(0, "Le serveur ne répond pas. Lancez `rent-receip serve`.");
  }
  if (!response.ok) {
    let message = `Erreur ${response.status}`;
    try {
      const body = (await response.json()) as { error?: string };
      if (body.error) message = body.error;
    } catch {
      // Not JSON (e.g. the dev proxy could not reach the server).
      if (response.status >= 500) message = "Le serveur ne répond pas. Lancez `rent-receip serve`.";
    }
    throw new ApiError(response.status, message);
  }
  return response;
}

async function json<T>(path: string, init?: RequestInit): Promise<T> {
  return (await request(path, init)).json() as Promise<T>;
}

const send = (method: string, body?: unknown): RequestInit => ({
  method,
  body: body === undefined ? undefined : JSON.stringify(body),
});

export const api = {
  /** `null` until the first-run setup is done. */
  async settings(): Promise<Settings | null> {
    try {
      return await json<Settings>("/api/settings");
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) return null;
      throw err;
    }
  },
  saveSettings: (update: SettingsUpdate) => json<Settings>("/api/settings", send("PUT", update)),

  tenants: () => json<Tenant[]>("/api/tenants"),
  createTenant: (data: TenantData) => json<Tenant>("/api/tenants", send("POST", data)),
  updateTenant: (id: number, data: TenantData) =>
    json<Tenant>(`/api/tenants/${id}`, send("PUT", data)),
  deleteTenant: async (id: number) => {
    await request(`/api/tenants/${id}`, { method: "DELETE" });
  },

  receipts: () => json<Receipt[]>("/api/receipts"),
  issue: (body: IssueRequest) => json<Receipt>("/api/receipts", send("POST", body)),
  preview: async (body: IssueRequest, signal?: AbortSignal) =>
    (await request("/api/receipts/preview", { ...send("POST", body), signal })).blob(),
};

export const pdfUrl = (id: number) => `/api/receipts/${id}/pdf`;
