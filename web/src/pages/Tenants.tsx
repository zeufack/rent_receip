import { PencilSimpleIcon, PlusIcon, ReceiptIcon } from "@phosphor-icons/react";
import { useState, type FormEvent } from "react";
import { Link, useSearchParams } from "react-router";

import type { Settings, Tenant, TenantData } from "../api";
import { Avatar, Card, Drawer, Field, Spinner, useToast } from "../components/ui";
import { useDeleteTenant, useReceipts, useSaveTenant, useTenants } from "../data";
import { amount, centsInput, currencySymbol, displayName, expectedTotal, parseCents, periodRange } from "../format";

export function Tenants({ settings }: { settings: Settings }) {
  const [params, setParams] = useSearchParams();
  const tenants = useTenants();
  const receipts = useReceipts().data ?? [];

  const editing = params.get("modifier");
  const creating = params.get("nouveau") === "1";
  const current = tenants.data?.find((t) => String(t.id) === editing);
  const close = () => setParams({}, { replace: true });

  return (
    <>
      <div className="page-head">
        <div>
          <h1>Locataires</h1>
          <p>
            {tenants.data?.length ?? 0} locataire{(tenants.data?.length ?? 0) > 1 ? "s" : ""} · les montants
            vides reprennent les réglages par défaut
          </p>
        </div>
        <div className="actions">
          <button className="btn ink" onClick={() => setParams({ nouveau: "1" })}>
            <PlusIcon size={16} weight="bold" /> Ajouter
          </button>
        </div>
      </div>

      {tenants.isPending ? (
        <div className="skeleton" style={{ height: 260 }} />
      ) : (
        <div className="tenant-grid">
          {tenants.data?.map((tenant) => {
            const last = receipts.find((r) => r.tenant_id === tenant.id);
            return (
              <Card key={tenant.id} className="tenant-card">
                <header>
                  <Avatar name={tenant.name} seed={tenant.id} size="lg" />
                  <div style={{ minWidth: 0 }}>
                    <h3>{displayName(tenant)}</h3>
                    <p>{tenant.address || "Adresse non renseignée"}</p>
                  </div>
                </header>
                <div className="facts">
                  <div className="fact">
                    <span>Total mensuel</span>
                    <b className="num">
                      {amount(expectedTotal(tenant, settings), settings.currency)}{" "}
                      <span className="muted">{currencySymbol(settings.currency)}</span>
                    </b>
                  </div>
                  <div className="fact">
                    <span>Période</span>
                    <b>{periodRange(tenant.period_start_day)}</b>
                  </div>
                  <div className="fact" style={{ gridColumn: "1 / -1" }}>
                    <span>Dernière quittance</span>
                    <b>{last ? `${last.number} · ${last.period}` : "Aucune"}</b>
                  </div>
                </div>
                <footer>
                  <Link className="btn lime sm" to={`/quittances/nouvelle?locataire=${tenant.id}`}>
                    <ReceiptIcon size={15} /> Émettre
                  </Link>
                  <span className="badge soft mono" title="Identifiant pour la ligne de commande">
                    {tenant.alias}
                  </span>
                  <button
                    className="icon-btn ghost"
                    style={{ marginLeft: "auto" }}
                    onClick={() => setParams({ modifier: String(tenant.id) })}
                    aria-label={`Modifier ${tenant.name}`}
                  >
                    <PencilSimpleIcon size={18} />
                  </button>
                </footer>
              </Card>
            );
          })}
          <button className="add-card" onClick={() => setParams({ nouveau: "1" })}>
            <PlusIcon size={22} />
            Ajouter un locataire
          </button>
        </div>
      )}

      {(creating || current) && <TenantDrawer key={current?.id ?? "new"} tenant={current} settings={settings} onClose={close} />}
    </>
  );
}

type FormState = Record<keyof Omit<TenantData, "period_start_day">, string> & { period_start_day: number };

function toForm(t?: Tenant): FormState {
  return {
    alias: t?.alias ?? "",
    name: t?.name ?? "",
    civility: t?.civility ?? "",
    address: t?.address ?? "",
    property_address: t?.property_address ?? "",
    rent_cents: centsInput(t?.rent_cents),
    charges_cents: centsInput(t?.charges_cents),
    energy_cents: centsInput(t?.energy_cents),
    payment_method: t?.payment_method ?? "",
    period_start_day: t?.period_start_day ?? 1,
  };
}

/** `Marie Dubois` → `marie`. */
const suggestAlias = (name: string) =>
  (name.trim().split(/\s+/)[0] ?? "")
    .normalize("NFD")
    .replace(/[̀-ͯ]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9_-]/g, "");

function TenantDrawer({ tenant, settings, onClose }: { tenant?: Tenant; settings: Settings; onClose: () => void }) {
  const [form, setForm] = useState(() => toForm(tenant));
  const [aliasTouched, setAliasTouched] = useState(Boolean(tenant));
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [invalid, setInvalid] = useState<string | null>(null);
  const save = useSaveTenant();
  const remove = useDeleteTenant();
  const toast = useToast();

  const set = <K extends keyof FormState>(key: K, value: FormState[K]) =>
    setForm((f) => {
      const next = { ...f, [key]: value };
      if (key === "name" && !aliasTouched) next.alias = suggestAlias(String(value));
      return next;
    });

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const amounts = {
      rent_cents: parseCents(form.rent_cents),
      charges_cents: parseCents(form.charges_cents),
      energy_cents: parseCents(form.energy_cents),
    };
    if (Object.values(amounts).some((value) => value === null)) {
      setInvalid("Montant invalide : utilisez par exemple 650 ou 650,50.");
      return;
    }
    setInvalid(null);
    const data: TenantData = {
      ...form,
      property_address: form.property_address.trim() || null,
      // Empty fields (undefined) fall back to the settings.
      rent_cents: amounts.rent_cents ?? null,
      charges_cents: amounts.charges_cents ?? null,
      energy_cents: amounts.energy_cents ?? null,
    };
    save.mutate(
      { id: tenant?.id, data },
      {
        onSuccess: (saved) => {
          toast(tenant ? `${saved.name} mis à jour` : `${saved.name} ajouté`);
          onClose();
        },
      },
    );
  };

  const doDelete = () => {
    if (!tenant) return;
    remove.mutate(tenant.id, {
      onSuccess: () => {
        toast(`${tenant.name} supprimé — ses quittances sont conservées`);
        onClose();
      },
    });
  };

  const amountField = (key: "rent_cents" | "charges_cents" | "energy_cents", label: string, fallback: number) => (
    <Field label={label}>
      <span className="input-affix">
        <input
          className="input num"
          inputMode="decimal"
          value={form[key]}
          placeholder={amount(fallback, settings.currency)}
          onChange={(e) => set(key, e.target.value)}
        />
        <em>{currencySymbol(settings.currency)}</em>
      </span>
    </Field>
  );

  const error = invalid ?? save.error?.message ?? remove.error?.message;

  return (
    <Drawer
      title={tenant ? displayName(tenant) : "Nouveau locataire"}
      onClose={onClose}
      footer={
        <div className="form-actions">
          {tenant && (
            <button
              type="button"
              className="btn danger left"
              onClick={() => (confirmDelete ? doDelete() : setConfirmDelete(true))}
              disabled={remove.isPending}
            >
              {confirmDelete ? "Confirmer la suppression" : "Supprimer"}
            </button>
          )}
          <button type="button" className="btn well" onClick={onClose}>
            Annuler
          </button>
          <button type="submit" form="tenant-form" className="btn ink" disabled={save.isPending}>
            {save.isPending && <Spinner size={14} />}
            Enregistrer
          </button>
        </div>
      }
    >
      <form id="tenant-form" className="form" onSubmit={submit}>
        {error && <div className="notice">{error}</div>}

        <div className="form-section">
          <h4>Identité</h4>
          <div className="fields">
            <Field label="Civilité">
              <select className="input" value={form.civility} onChange={(e) => set("civility", e.target.value)}>
                <option value="">—</option>
                <option>Madame</option>
                <option>Monsieur</option>
              </select>
            </Field>
            <Field label="Nom complet">
              <input className="input" required value={form.name} onChange={(e) => set("name", e.target.value)} />
            </Field>
            <Field label="Adresse du locataire" className="full">
              <input className="input" value={form.address} onChange={(e) => set("address", e.target.value)} />
            </Field>
            <Field label="Identifiant" hint={<>Pour la ligne de commande : <span className="mono">--tenant {form.alias || "…"}</span></>}>
              <input
                className="input mono"
                required
                value={form.alias}
                onChange={(e) => {
                  setAliasTouched(true);
                  set("alias", e.target.value);
                }}
              />
            </Field>
          </div>
        </div>

        <div className="form-section">
          <h4>Location</h4>
          <div className="fields">
            <Field label="Logement" className="full" hint="Vide : logement des réglages">
              <input
                className="input"
                value={form.property_address}
                placeholder={settings.property_address}
                onChange={(e) => set("property_address", e.target.value)}
              />
            </Field>
            {amountField("rent_cents", "Loyer", settings.default_rent_cents)}
            {amountField("charges_cents", "Charges", settings.default_charges_cents)}
            {amountField("energy_cents", "Contribution énergie", 0)}
            <Field label="Début de période" hint={periodRange(form.period_start_day)}>
              <select
                className="input"
                value={form.period_start_day}
                onChange={(e) => set("period_start_day", Number(e.target.value))}
              >
                {Array.from({ length: 28 }, (_, i) => i + 1).map((day) => (
                  <option key={day} value={day}>
                    Le {day}
                    {day === 1 ? "er" : ""} du mois
                  </option>
                ))}
              </select>
            </Field>
            <Field label="Moyen de paiement habituel" className="full">
              <input
                className="input"
                list="payment-methods"
                value={form.payment_method}
                onChange={(e) => set("payment_method", e.target.value)}
              />
              <datalist id="payment-methods">
                <option>Espèces</option>
                <option>Virement</option>
                <option>Chèque</option>
                <option>Mobile Money</option>
              </datalist>
            </Field>
          </div>
        </div>
      </form>
    </Drawer>
  );
}
