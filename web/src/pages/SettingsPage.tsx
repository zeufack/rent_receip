import { useState, type FormEvent } from "react";

import type { Settings, SettingsUpdate } from "../api";
import { Card, Field, Spinner, useToast } from "../components/ui";
import { useSaveSettings } from "../data";
import { centsInput, currencySymbol, formatNumber, parseCents } from "../format";

/** Whole number for the counter field. */
const parseInteger = (value: string) => Number(value.replace(/\D/g, "")) || 0;

/** Shared by the settings page and the first-run setup. */
export function SettingsForm({
  settings,
  submitLabel,
  onSaved,
}: {
  settings: Settings | null;
  submitLabel: string;
  onSaved?: (settings: Settings) => void;
}) {
  const [form, setForm] = useState({
    lessor_name: settings?.lessor_name ?? "",
    lessor_address: settings?.lessor_address ?? "",
    property_address: settings?.property_address ?? "",
    city: settings?.city ?? "",
    default_rent: centsInput(settings?.default_rent_cents),
    default_charges: settings ? centsInput(settings.default_charges_cents) : "0",
    currency: settings?.currency ?? "EUR",
    receipt_prefix: settings?.receipt_prefix ?? "Q",
    next_receipt_number: String(settings?.next_receipt_number ?? 1),
  });
  const save = useSaveSettings();
  const set = (key: keyof typeof form) => (e: { target: { value: string } }) =>
    setForm((f) => ({ ...f, [key]: e.target.value }));

  const [invalid, setInvalid] = useState<string | null>(null);
  const nextChanged = settings !== null && parseInteger(form.next_receipt_number) !== settings.next_receipt_number;

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const rent = parseCents(form.default_rent);
    const charges = parseCents(form.default_charges) ?? 0;
    if (rent === null || rent === undefined || charges === null) {
      setInvalid("Montant invalide : utilisez par exemple 650 ou 650,50.");
      return;
    }
    setInvalid(null);
    const { default_rent: _rent, default_charges: _charges, ...rest } = form;
    const update: SettingsUpdate = {
      ...rest,
      default_rent_cents: rent,
      default_charges_cents: charges,
      // Only send the counter when it was changed on purpose (see the API).
      next_receipt_number:
        settings === null || nextChanged ? Math.max(1, parseInteger(form.next_receipt_number)) : undefined,
    };
    save.mutate(update, { onSuccess: onSaved });
  };

  return (
    <form className="form" onSubmit={submit}>
      {(invalid ?? save.error) && <div className="notice">{invalid ?? save.error?.message}</div>}

      <div className="form-section">
        <h4>Bailleur</h4>
        <div className="fields">
          <Field label="Nom complet" className="full">
            <input className="input" required value={form.lessor_name} onChange={set("lessor_name")} />
          </Field>
          <Field label="Adresse" className="full">
            <input className="input" value={form.lessor_address} onChange={set("lessor_address")} />
          </Field>
          <Field label="Ville" hint="« Fait à … » sur la quittance">
            <input className="input" value={form.city} onChange={set("city")} />
          </Field>
          <Field label="Devise">
            <input className="input" required list="currencies" value={form.currency} onChange={set("currency")} />
            <datalist id="currencies">
              <option value="EUR">Euro (€)</option>
              <option value="CHF">Franc suisse</option>
              <option value="XOF">Franc CFA (BCEAO)</option>
              <option value="XAF">Franc CFA (BEAC)</option>
            </datalist>
          </Field>
        </div>
      </div>

      <div className="form-section">
        <h4>Par défaut</h4>
        <div className="fields">
          <Field label="Logement loué" className="full" hint="Repris pour les locataires sans logement propre">
            <input className="input" value={form.property_address} onChange={set("property_address")} />
          </Field>
          <Field label="Loyer mensuel">
            <span className="input-affix">
              <input className="input num" inputMode="decimal" required value={form.default_rent} placeholder="650,00" onChange={set("default_rent")} />
              <em>{currencySymbol(form.currency)}</em>
            </span>
          </Field>
          <Field label="Charges mensuelles">
            <span className="input-affix">
              <input className="input num" inputMode="decimal" value={form.default_charges} onChange={set("default_charges")} />
              <em>{currencySymbol(form.currency)}</em>
            </span>
          </Field>
        </div>
      </div>

      <div className="form-section">
        <h4>Numérotation</h4>
        <div className="fields">
          <Field label="Préfixe">
            <input className="input mono" required value={form.receipt_prefix} onChange={set("receipt_prefix")} />
          </Field>
          <Field
            label="Prochain numéro"
            hint={formatNumber(form, parseInteger(form.next_receipt_number) || 1)}
          >
            <input className="input num" inputMode="numeric" value={form.next_receipt_number} onChange={set("next_receipt_number")} />
          </Field>
        </div>
        {nextChanged && (
          <div className="notice info" style={{ marginTop: 12 }}>
            Un numéro déjà utilisé sera refusé à l’émission. Ne changez ce compteur que pour reprendre une
            numérotation existante.
          </div>
        )}
      </div>

      <div className="form-actions">
        <button type="submit" className="btn ink" disabled={save.isPending}>
          {save.isPending && <Spinner size={14} />}
          {submitLabel}
        </button>
      </div>
    </form>
  );
}

export function SettingsPage({ settings }: { settings: Settings }) {
  const toast = useToast();
  return (
    <>
      <div className="page-head">
        <div>
          <h1>Réglages</h1>
          <p>Ces informations figurent sur chaque quittance. Les quittances déjà émises ne changent pas.</p>
        </div>
      </div>
      <Card className="settings-card">
        <div style={{ maxWidth: 640 }}>
          {/* Re-mount when the server values change (e.g. after issuing). */}
          <SettingsForm
            key={settings.next_receipt_number}
            settings={settings}
            submitLabel="Enregistrer"
            onSaved={() => toast("Réglages enregistrés")}
          />
        </div>
      </Card>
    </>
  );
}
