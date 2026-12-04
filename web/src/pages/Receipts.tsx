import { ArrowSquareOutIcon, DownloadSimpleIcon, PlusIcon } from "@phosphor-icons/react";
import { Link, useSearchParams } from "react-router";

import { pdfUrl, type Receipt } from "../api";
import { Card, Drawer, Empty } from "../components/ui";
import { useReceipts, useTenants } from "../data";
import { money } from "../format";
import { ReceiptRow } from "./Dashboard";

export function Receipts() {
  const [params, setParams] = useSearchParams();
  const receipts = useReceipts().data ?? [];
  const tenants = useTenants().data ?? [];

  const filter = params.get("locataire");
  const openId = Number(params.get("id")) || null;
  const open = receipts.find((r) => r.id === openId);

  const update = (changes: Record<string, string | null>) => {
    const next = new URLSearchParams(params);
    for (const [key, value] of Object.entries(changes)) {
      if (value === null) next.delete(key);
      else next.set(key, value);
    }
    setParams(next, { replace: true });
  };

  const shown = filter ? receipts.filter((r) => String(r.tenant_id) === filter) : receipts;
  const total = shown.reduce((sum, r) => sum + r.total_cents, 0);
  const currency = receipts[0]?.currency ?? "";
  const withReceipts = tenants.filter((t) => receipts.some((r) => r.tenant_id === t.id));

  return (
    <>
      <div className="page-head">
        <div>
          <h1>Quittances</h1>
          <p>
            {shown.length} quittance{shown.length > 1 ? "s" : ""}
            {shown.length > 0 && (
              <>
                {" · "}
                <span className="num">{money(total, currency)}</span>
              </>
            )}
          </p>
        </div>
        <div className="actions">
          <Link className="btn ink" to="/quittances/nouvelle">
            <PlusIcon size={16} weight="bold" /> Nouvelle quittance
          </Link>
        </div>
      </div>

      {withReceipts.length > 0 && (
        <div className="pills" style={{ marginBottom: 12 }}>
          <button className={`pill ${filter ? "" : "on"}`} onClick={() => update({ locataire: null })}>
            Toutes
          </button>
          {withReceipts.map((t) => (
            <button
              key={t.id}
              className={`pill ${filter === String(t.id) ? "on" : ""}`}
              onClick={() => update({ locataire: String(t.id) })}
            >
              {t.name}
            </button>
          ))}
        </div>
      )}

      <Card>
        {shown.length === 0 ? (
          <Empty title="Aucune quittance">
            <p style={{ margin: 0 }}>Les quittances émises, depuis l’interface ou la ligne de commande, apparaissent ici.</p>
          </Empty>
        ) : (
          <div className="rows">
            <div className="row row-head" aria-hidden>
              <span>N°</span>
              <span>Locataire</span>
              <span>Période</span>
              <span className="hide-sm">Émise le</span>
              <span style={{ textAlign: "right" }}>Montant</span>
            </div>
            {shown.map((r) => (
              <ReceiptRow key={r.id} receipt={r} onOpen={() => update({ id: String(r.id) })} />
            ))}
          </div>
        )}
      </Card>

      {open && <ReceiptDrawer receipt={open} onClose={() => update({ id: null })} />}
    </>
  );
}

function ReceiptDrawer({ receipt, onClose }: { receipt: Receipt; onClose: () => void }) {
  const url = pdfUrl(receipt.id);
  return (
    <Drawer
      wide
      title={
        <>
          {receipt.number} <span className="muted" style={{ fontWeight: 500 }}>· {receipt.period}</span>
        </>
      }
      onClose={onClose}
      footer={
        <div className="form-actions">
          <span className="left muted" style={{ fontSize: 13 }}>
            {`${receipt.lessee_civility} ${receipt.lessee_name}`.trim()} ·{" "}
            <b className="num" style={{ color: "var(--text)" }}>
              {money(receipt.total_cents, receipt.currency)}
            </b>
          </span>
          <a className="btn well" href={url} target="_blank" rel="noreferrer">
            <ArrowSquareOutIcon size={16} /> Ouvrir
          </a>
          <a className="btn ink" href={url} download>
            <DownloadSimpleIcon size={16} /> Télécharger
          </a>
        </div>
      }
    >
      <div className="facts" style={{ marginBottom: 14 }}>
        <div className="fact">
          <span>Période</span>
          <b className="num">
            {receipt.period_start} → {receipt.period_end}
          </b>
        </div>
        <div className="fact">
          <span>Payé le</span>
          <b className="num">
            {receipt.payment_date}
            {receipt.payment_method && <span className="muted"> · {receipt.payment_method}</span>}
          </b>
        </div>
      </div>
      <div className="paper" style={{ position: "static" }}>
        <div className="paper-frame">
          <iframe src={`${url}#toolbar=0&navpanes=0&view=FitH`} title={`Quittance ${receipt.number}`} />
        </div>
      </div>
    </Drawer>
  );
}
