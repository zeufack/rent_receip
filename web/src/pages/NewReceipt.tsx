import { CaretDownIcon, CaretLeftIcon, CaretRightIcon, FilePdfIcon, WarningIcon } from "@phosphor-icons/react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { useNavigate, useSearchParams } from "react-router";

import { api, type IssueRequest, type Settings } from "../api";
import { Card, Field, Figure, Spinner, useToast } from "../components/ui";
import { useIssue, useReceipts, useTenants } from "../data";
import {
  amount,
  currencySymbol,
  formatNumber,
  monthKey,
  parseCents,
  periodLabel,
  shiftMonth,
  toFrenchDate,
  todayIso,
} from "../format";

export function NewReceipt({ settings }: { settings: Settings }) {
  const [params] = useSearchParams();
  const navigate = useNavigate();
  const toast = useToast();
  const tenants = useTenants().data ?? [];
  const receipts = useReceipts().data ?? [];
  const issue = useIssue();

  const [tenantId, setTenantId] = useState<string>(params.get("locataire") ?? "");
  const [month, setMonth] = useState(params.get("mois") ?? monthKey());
  const [issueDate, setIssueDate] = useState(todayIso());
  const [paymentDate, setPaymentDate] = useState(todayIso());
  const [paymentMethod, setPaymentMethod] = useState<string | null>(null);
  const [rent, setRent] = useState("");
  const [charges, setCharges] = useState("");
  const [energy, setEnergy] = useState("");
  const [number, setNumber] = useState("");
  const [other, setOther] = useState({ lessee: "", civility: "", address: "" });

  // Default to the first tenant once they are loaded.
  const firstId = tenants[0]?.id;
  useEffect(() => {
    if (tenantId === "" && firstId !== undefined && !params.get("locataire")) setTenantId(String(firstId));
  }, [firstId, tenantId, params]);

  const adHoc = tenantId === "autre";
  const tenant = tenants.find((t) => String(t.id) === tenantId);
  const method = paymentMethod ?? tenant?.payment_method ?? "";

  const parsed = {
    rent: parseCents(rent),
    charges: parseCents(charges),
    energy: parseCents(energy),
  };
  const invalidAmount = Object.values(parsed).some((value) => value === null);

  const request = useMemo<IssueRequest | null>(() => {
    if (!/^\d{4}-\d{2}$/.test(month)) return null;
    if (invalidAmount) return null;
    if (!adHoc && !tenant) return null;
    if (adHoc && !other.lessee.trim()) return null;
    return {
      tenant_id: tenant?.id,
      period: month,
      number: number.trim() || undefined,
      lessee: adHoc ? other.lessee.trim() : undefined,
      civility: adHoc ? other.civility || undefined : undefined,
      lessee_address: adHoc ? other.address || undefined : undefined,
      rent_cents: parsed.rent ?? undefined,
      charges_cents: parsed.charges ?? undefined,
      energy_cents: parsed.energy ?? undefined,
      date: toFrenchDate(issueDate) || undefined,
      payment_date: toFrenchDate(paymentDate) || undefined,
      payment_method: method || undefined,
    };
    // `parsed` is derived from rent/charges/energy, listed below.
  }, [adHoc, tenant, month, number, other, rent, charges, energy, invalidAmount, issueDate, paymentDate, method]);

  const preview = usePreview(request);

  const resolved = {
    rent: parsed.rent ?? tenant?.rent_cents ?? settings.default_rent_cents,
    charges: parsed.charges ?? tenant?.charges_cents ?? settings.default_charges_cents,
    energy: parsed.energy ?? tenant?.energy_cents ?? 0,
  };
  const total = resolved.rent + resolved.charges + resolved.energy;

  const label = periodLabel(month);
  const duplicate = tenant ? receipts.find((r) => r.tenant_id === tenant.id && r.period === label) : undefined;

  const submit = (force: boolean) => (event?: FormEvent) => {
    event?.preventDefault();
    if (!request) return;
    issue.mutate(
      { ...request, force },
      {
        onSuccess: (receipt) => {
          toast(`${receipt.number} émise`);
          navigate(`/quittances?id=${receipt.id}`);
        },
      },
    );
  };

  return (
    <>
      <div className="page-head">
        <div>
          <h1>Nouvelle quittance</h1>
          <p>L’aperçu se met à jour pendant la saisie. Rien n’est enregistré avant l’émission.</p>
        </div>
      </div>

      <div className="issue">
        <Card>
          <form className="form" onSubmit={submit(false)}>
            <div className="form-section">
              <h4>Pour qui</h4>
              <div className="fields">
                <Field label="Locataire" className="full">
                  <select className="input" value={tenantId} onChange={(e) => {
                    setTenantId(e.target.value);
                    setPaymentMethod(null);
                  }}>
                    {tenants.length === 0 && <option value="">Aucun locataire enregistré</option>}
                    {tenants.map((t) => (
                      <option key={t.id} value={t.id}>
                        {`${t.civility} ${t.name}`.trim()}
                      </option>
                    ))}
                    <option value="autre">Autre personne…</option>
                  </select>
                </Field>
                {adHoc && (
                  <>
                    <Field label="Civilité">
                      <select
                        className="input"
                        value={other.civility}
                        onChange={(e) => setOther({ ...other, civility: e.target.value })}
                      >
                        <option value="">—</option>
                        <option>Madame</option>
                        <option>Monsieur</option>
                      </select>
                    </Field>
                    <Field label="Nom complet">
                      <input
                        className="input"
                        required
                        value={other.lessee}
                        onChange={(e) => setOther({ ...other, lessee: e.target.value })}
                      />
                    </Field>
                    <Field label="Adresse" className="full">
                      <input
                        className="input"
                        value={other.address}
                        onChange={(e) => setOther({ ...other, address: e.target.value })}
                      />
                    </Field>
                  </>
                )}
              </div>
            </div>

            <div className="form-section">
              <h4>Quand</h4>
              <div className="fields">
                <div className="field full">
                  <span>Mois</span>
                  <div className="month-switch well">
                    <button type="button" className="icon-btn" onClick={() => setMonth(shiftMonth(month, -1))} aria-label="Mois précédent">
                      <CaretLeftIcon size={16} />
                    </button>
                    <span>{label}</span>
                    <button type="button" className="icon-btn" onClick={() => setMonth(shiftMonth(month, 1))} aria-label="Mois suivant">
                      <CaretRightIcon size={16} />
                    </button>
                  </div>
                  {tenant && tenant.period_start_day !== 1 && (
                    <small>Période du {tenant.period_start_day} au {tenant.period_start_day - 1} du mois suivant</small>
                  )}
                </div>
                <Field label="Émise le">
                  <input className="input" type="date" value={issueDate} onChange={(e) => setIssueDate(e.target.value)} />
                </Field>
                <Field label="Payée le">
                  <input className="input" type="date" value={paymentDate} onChange={(e) => setPaymentDate(e.target.value)} />
                </Field>
                <Field label="Moyen de paiement" className="full">
                  <input
                    className="input"
                    list="payment-methods-issue"
                    value={method}
                    placeholder="Facultatif"
                    onChange={(e) => setPaymentMethod(e.target.value)}
                  />
                  <datalist id="payment-methods-issue">
                    <option>Espèces</option>
                    <option>Virement</option>
                    <option>Chèque</option>
                    <option>Mobile Money</option>
                  </datalist>
                </Field>
              </div>
            </div>

            <details className="more-fields">
              <summary>
                Ajuster pour cette quittance <CaretDownIcon size={14} />
              </summary>
              <div className="fields">
                <AmountField label="Loyer" value={rent} onChange={setRent} fallback={tenant?.rent_cents ?? settings.default_rent_cents} currency={settings.currency} />
                <AmountField label="Charges" value={charges} onChange={setCharges} fallback={tenant?.charges_cents ?? settings.default_charges_cents} currency={settings.currency} />
                <AmountField label="Contribution énergie" value={energy} onChange={setEnergy} fallback={tenant?.energy_cents ?? 0} currency={settings.currency} />
                <Field label="Numéro" hint="Vide : numérotation automatique">
                  <input
                    className="input mono"
                    value={number}
                    placeholder={formatNumber(settings, settings.next_receipt_number)}
                    onChange={(e) => setNumber(e.target.value)}
                  />
                </Field>
              </div>
            </details>

            <div className="total-line">
              <span className="muted">Total {label.toLowerCase()}</span>
              <Figure size="sm" value={amount(total, settings.currency)} unit={currencySymbol(settings.currency)} />
            </div>

            {duplicate && (
              <div className="notice info">
                <WarningIcon size={18} />
                <span className="grow">
                  {duplicate.number} a déjà été émise à {tenant?.name} pour {label.toLowerCase()}.
                </span>
              </div>
            )}
            {invalidAmount && <div className="notice">Montant invalide : utilisez par exemple 650 ou 650,50.</div>}
            {issue.error && !duplicate && <div className="notice">{issue.error.message}</div>}

            <div className="form-actions">
              {duplicate ? (
                <button type="button" className="btn well block" onClick={submit(true)} disabled={!request || issue.isPending}>
                  Émettre une seconde quittance
                </button>
              ) : (
                <button type="submit" className="btn ink block" disabled={!request || issue.isPending}>
                  {issue.isPending && <Spinner size={14} />}
                  Émettre la quittance
                </button>
              )}
            </div>
          </form>
        </Card>

        <div className="paper">
          <div className="paper-bar">
            <FilePdfIcon size={16} />
            <span>Aperçu</span>
            <span className="spacer" />
            {preview.loading && <Spinner size={14} />}
          </div>
          <div className="paper-frame">
            {preview.url ? (
              <iframe src={`${preview.url}#toolbar=0&navpanes=0&view=FitH`} title="Aperçu de la quittance" />
            ) : (
              <div className="state">
                {preview.error ? (
                  <>
                    <WarningIcon size={22} />
                    {preview.error}
                  </>
                ) : preview.loading ? (
                  <Spinner size={22} />
                ) : (
                  "Choisissez un locataire et un mois."
                )}
              </div>
            )}
          </div>
        </div>
      </div>
    </>
  );
}

function AmountField({
  label,
  value,
  onChange,
  fallback,
  currency,
}: {
  label: string;
  value: string;
  onChange: (value: string) => void;
  fallback: number;
  currency: string;
}) {
  return (
    <Field label={label}>
      <span className="input-affix">
        <input
          className="input num"
          inputMode="decimal"
          value={value}
          placeholder={amount(fallback, currency)}
          onChange={(e) => onChange(e.target.value)}
        />
        <em>{currencySymbol(currency)}</em>
      </span>
    </Field>
  );
}

/** Debounced PDF preview of `request`, as an object URL. */
function usePreview(request: IssueRequest | null) {
  const [state, setState] = useState<{ url: string | null; loading: boolean; error: string | null }>({
    url: null,
    loading: false,
    error: null,
  });
  const current = useRef<string | null>(null);
  const key = request ? JSON.stringify(request) : null;

  // Swap the displayed PDF, releasing the previous object URL.
  const show = (url: string | null, error: string | null) => {
    if (current.current) URL.revokeObjectURL(current.current);
    current.current = url;
    setState({ url, loading: false, error });
  };

  useEffect(() => {
    if (!key) {
      setState((s) => ({ ...s, loading: false }));
      return;
    }
    const controller = new AbortController();
    setState((s) => ({ ...s, loading: true }));
    const timer = window.setTimeout(() => {
      api
        .preview(JSON.parse(key) as IssueRequest, controller.signal)
        .then((blob) => show(URL.createObjectURL(blob), null))
        .catch((err: unknown) => {
          if (!controller.signal.aborted) show(null, err instanceof Error ? err.message : String(err));
        });
    }, 450);
    return () => {
      window.clearTimeout(timer);
      controller.abort();
    };
  }, [key]);

  useEffect(
    () => () => {
      if (current.current) URL.revokeObjectURL(current.current);
    },
    [],
  );

  return state;
}
