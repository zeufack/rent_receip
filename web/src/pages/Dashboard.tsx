import {
  ArrowRightIcon,
  CalendarDotsIcon,
  CaretLeftIcon,
  CaretRightIcon,
  ChartBarIcon,
  CheckCircleIcon,
  CoinsIcon,
  HashIcon,
  PlusIcon,
} from "@phosphor-icons/react";
import type { CSSProperties } from "react";
import { Link, useNavigate, useSearchParams } from "react-router";

import type { Receipt, Settings, Tenant } from "../api";
import { Avatar, Card, CardHead, Empty, Figure, Spinner, tone, useToast } from "../components/ui";
import { useIssue, useReceipts, useTenants } from "../data";
import {
  amount,
  compact,
  currencySymbol,
  money,
  formatNumber,
  initials,
  lastMonths,
  monthKey,
  periodKey,
  periodLabel,
  shiftMonth,
  shortMonth,
} from "../format";
import { monthStatus, type TenantMonth } from "../month";

const TONE_COLOR = ["var(--lavender)", "var(--lime)", "var(--ink)"];

export function Dashboard({ settings }: { settings: Settings }) {
  const [params, setParams] = useSearchParams();
  const month = /^\d{4}-\d{2}$/.test(params.get("mois") ?? "") ? params.get("mois")! : monthKey();
  const setMonth = (key: string) => setParams(key === monthKey() ? {} : { mois: key }, { replace: true });

  const tenants = useTenants();
  const receipts = useReceipts();

  if (tenants.isPending || receipts.isPending) {
    return <div className="skeleton" style={{ height: 560 }} />;
  }
  const allTenants = tenants.data ?? [];
  const allReceipts = receipts.data ?? [];

  const status = monthStatus(month, allTenants, allReceipts, settings);
  const previous = monthStatus(shiftMonth(month, -1), allTenants, allReceipts, settings);
  const firstName = settings.lessor_name.split(/\s+/)[0];

  return (
    <>
      <div className="page-head">
        <div>
          <h1>Bonjour {firstName}</h1>
          <p>
            {status.lines.length === 0
              ? "Commencez par enregistrer vos locataires."
              : status.missing.length === 0
                ? `Tout est en ordre pour ${status.label.toLowerCase()}.`
                : `${status.missing.length} quittance${status.missing.length > 1 ? "s" : ""} à émettre pour ${status.label.toLowerCase()}.`}
          </p>
        </div>
        <div className="actions">
          <div className="month-switch">
            <button className="icon-btn" onClick={() => setMonth(shiftMonth(month, -1))} aria-label="Mois précédent">
              <CaretLeftIcon size={16} />
            </button>
            <span>{status.label}</span>
            <button className="icon-btn" onClick={() => setMonth(shiftMonth(month, 1))} aria-label="Mois suivant">
              <CaretRightIcon size={16} />
            </button>
          </div>
        </div>
      </div>

      {allTenants.length === 0 ? (
        <Card>
          <Empty title="Aucun locataire pour l’instant">
            <p style={{ margin: "0 0 12px" }}>Enregistrez-les une fois, puis émettez chaque quittance en un clic.</p>
            <Link className="btn ink" to="/locataires?nouveau=1">
              <PlusIcon size={16} weight="bold" /> Ajouter un locataire
            </Link>
          </Empty>
        </Card>
      ) : (
        <div className="board">
          <MonthCard month={month} settings={settings} status={status} previousCollected={previous.collected} />

          <Card className="area-issued">
            <CardHead icon={<CheckCircleIcon size={18} />} title="Quittances émises" />
            <div className="split">
              <Figure value={status.issued} unit={`/ ${status.lines.length}`} />
              <div className="side-stat">
                À émettre
                <b className="num">{status.missing.length}</b>
              </div>
            </div>
          </Card>

          <NextNumberCard settings={settings} receipts={allReceipts} />

          <MatrixCard month={month} tenants={allTenants} receipts={allReceipts} />

          <TrendCard month={month} receipts={allReceipts} currency={settings.currency} />

          <RecentCard receipts={allReceipts} />
        </div>
      )}
    </>
  );
}

function MonthCard({
  month,
  settings,
  status,
  previousCollected,
}: {
  month: string;
  settings: Settings;
  status: ReturnType<typeof monthStatus>;
  previousCollected: number;
}) {
  const max = Math.max(1, ...status.lines.map((line) => line.expected));
  const change =
    previousCollected > 0 ? Math.round(((status.collected - previousCollected) / previousCollected) * 100) : null;

  return (
    <Card className="area-month">
      <CardHead icon={<CoinsIcon size={18} />} title="Encaissé ce mois" />
      <div style={{ display: "flex", alignItems: "flex-start", gap: 8 }}>
        <Figure size="lg" value={amount(status.collected, settings.currency)} unit={currencySymbol(settings.currency)} />
        {change !== null && change !== 0 && (
          <span className={`badge ${change < 0 ? "soft" : ""}`}>
            {change > 0 ? "+" : ""}
            {change}%
          </span>
        )}
      </div>
      <p className="muted" style={{ margin: "8px 0 0", fontSize: 12.5 }}>
        sur <span className="num">{money(status.expected, settings.currency)}</span> attendus
      </p>

      <div className="lines">
        {status.lines.map((line) => (
          <TenantLine key={line.tenant.id} line={line} month={month} max={max} currency={settings.currency} />
        ))}
      </div>
    </Card>
  );
}

function TenantLine({
  line,
  month,
  max,
  currency,
}: {
  line: TenantMonth;
  month: string;
  max: number;
  currency: string;
}) {
  const issue = useIssue();
  const toast = useToast();
  const color = TONE_COLOR[tone(line.tenant.id)];
  const width = `${Math.max(6, (line.expected / max) * 100)}%`;

  const issueNow = () =>
    issue.mutate(
      { tenant_id: line.tenant.id, period: month },
      {
        onSuccess: (receipt) =>
          toast(`${receipt.number} émise pour ${line.tenant.name}`, {
            action: { label: "Voir", to: `/quittances?id=${receipt.id}` },
          }),
        onError: (error) => toast(error.message, { tone: "error" }),
      },
    );

  return (
    <div>
      <div className="line-top">
        <Figure
          value={<span style={{ color: line.receipt ? undefined : "var(--faint)" }}>{amount(line.receipt?.total_cents ?? line.expected, currency)}</span>}
          unit={currencySymbol(currency)}
        />
        <span className="who-small">
          {line.receipt ? (
            <>
              {line.tenant.name}
              <span className="dot" style={{ background: color }} />
            </>
          ) : (
            <button className="btn lime sm" onClick={issueNow} disabled={issue.isPending}>
              {issue.isPending ? <Spinner size={14} /> : null}
              Émettre · {line.tenant.name.split(" ")[0]}
            </button>
          )}
        </span>
      </div>
      <div className="meter">
        <span style={{ width, background: line.receipt ? color : "var(--line)" }} />
      </div>
    </div>
  );
}

function NextNumberCard({ settings, receipts }: { settings: Settings; receipts: Receipt[] }) {
  const last = receipts[0];
  return (
    <Card className="area-next">
      <CardHead icon={<HashIcon size={18} />} title="Prochain numéro" />
      <div className="split">
        <Figure size="sm" value={formatNumber(settings, settings.next_receipt_number)} />
        {last && (
          <div className="side-stat">
            Dernière
            <b>{last.number}</b>
          </div>
        )}
      </div>
    </Card>
  );
}

function MatrixCard({ month, tenants, receipts }: { month: string; tenants: Tenant[]; receipts: Receipt[] }) {
  const months = lastMonths(month, 12);
  const labels = months.map(periodLabel);
  const shown = tenants.slice(0, 7);
  const has = new Set(receipts.map((r) => `${r.tenant_id}|${r.period}`));

  return (
    <Card className="area-matrix">
      <CardHead icon={<CalendarDotsIcon size={18} />} title="Régularité">
        <span className="badge lavender">12 mois</span>
      </CardHead>
      <div className="matrix" style={{ "--n": months.length } as CSSProperties}>
        {shown.map((tenant) => (
          <Row key={tenant.id} tenant={tenant} labels={labels} has={has} />
        ))}
        <span />
        {months.map((key) => (
          <span key={key} className="m-month">
            {shortMonth(key)[0]?.toUpperCase()}
          </span>
        ))}
      </div>
      {tenants.length > shown.length && (
        <p className="muted" style={{ fontSize: 12, margin: "12px 0 0" }}>
          + {tenants.length - shown.length} autres locataires
        </p>
      )}
    </Card>
  );
}

function Row({ tenant, labels, has }: { tenant: Tenant; labels: string[]; has: Set<string> }) {
  return (
    <>
      <span className="m-label" title={tenant.name}>
        {initials(tenant.name)}
      </span>
      {labels.map((label, i) => (
        <span
          key={label}
          title={`${tenant.name} — ${label}`}
          className={`m-dot ${has.has(`${tenant.id}|${label}`) ? "on" : ""} ${i === labels.length - 1 ? "now" : ""}`}
        />
      ))}
    </>
  );
}

function TrendCard({ month, receipts, currency }: { month: string; receipts: Receipt[]; currency: string }) {
  const months = lastMonths(month, 12);
  const totals = new Map<string, number>();
  for (const r of receipts) {
    const key = periodKey(r.period);
    if (key) totals.set(key, (totals.get(key) ?? 0) + r.total_cents);
  }
  const values = months.map((key) => totals.get(key) ?? 0);
  const max = Math.max(1, ...values);
  const sum = values.reduce((a, b) => a + b, 0);
  const active = values.filter((v) => v > 0).length;

  return (
    <Card dark className="area-trend">
      <CardHead icon={<ChartBarIcon size={18} />} title="Encaissements sur 12 mois" />
      <div className="legend">
        <div className="key">
          <i />
          <div>
            <Figure size="sm" value={compact(sum)} unit={currencySymbol(currency)} />
            <span>Total encaissé</span>
          </div>
        </div>
        <div className="key">
          <i className="lav" />
          <div>
            <Figure size="sm" value={compact(active ? Math.round(sum / active) : 0)} unit={currencySymbol(currency)} />
            <span>Moyenne par mois actif</span>
          </div>
        </div>
      </div>
      <div className="bars" style={{ "--n": months.length } as CSSProperties}>
        {months.map((key, i) => {
          const value = values[i] ?? 0;
          const on = key === month;
          return (
            <div key={key} className={`bar-col ${on ? "on" : ""}`}>
              <div
                className={`bar ${on ? "on" : ""} ${value === 0 ? "empty" : ""}`}
                style={{ height: `${Math.max(6, (value / max) * 100)}%` }}
                title={`${periodLabel(key)} : ${money(value, currency)}`}
              >
                {on && value > 0 && <span className="tip">{compact(value)}</span>}
              </div>
              <label>{shortMonth(key)}</label>
            </div>
          );
        })}
      </div>
    </Card>
  );
}

function RecentCard({ receipts }: { receipts: Receipt[] }) {
  const navigate = useNavigate();
  const recent = receipts.slice(0, 5);
  return (
    <Card className="area-recent">
      <CardHead icon={<ArrowRightIcon size={18} />} title="Dernières quittances">
        <Link className="btn well sm" to="/quittances">
          Tout voir
        </Link>
      </CardHead>
      {recent.length === 0 ? (
        <Empty title="Aucune quittance émise">Elles apparaîtront ici.</Empty>
      ) : (
        <div className="rows">
          {recent.map((r) => (
            <ReceiptRow key={r.id} receipt={r} onOpen={() => navigate(`/quittances?id=${r.id}`)} />
          ))}
        </div>
      )}
    </Card>
  );
}

export function ReceiptRow({ receipt, onOpen }: { receipt: Receipt; onOpen: () => void }) {
  return (
    <button className="row" onClick={onOpen}>
      <span className="ref">{receipt.number}</span>
      <span className="person">
        <Avatar name={receipt.lessee_name} seed={receipt.tenant_id ?? receipt.lessee_name} />
        <span className="ellipsis">{`${receipt.lessee_civility} ${receipt.lessee_name}`.trim()}</span>
      </span>
      <span className="muted ellipsis">{receipt.period}</span>
      <span className="muted num hide-sm">{receipt.date}</span>
      <span className="amount num">
        {amount(receipt.total_cents, receipt.currency)} <span className="muted">{currencySymbol(receipt.currency)}</span>
      </span>
    </button>
  );
}
