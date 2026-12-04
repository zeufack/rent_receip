import { GearSixIcon, ReceiptIcon, SquaresFourIcon, UsersIcon } from "@phosphor-icons/react";
import { Link, NavLink, Outlet } from "react-router";

import type { Settings } from "../api";
import { useReceipts, useTenants } from "../data";
import { longToday, monthKey } from "../format";
import { monthStatus } from "../month";
import { Avatar } from "./ui";

/** A receipt with a torn edge. `inverted` for use on the lime surface. */
export function Logo({ size = 28, inverted = false }: { size?: number; inverted?: boolean }) {
  const [paper, ink] = inverted ? ["#1b1b1b", "#d6f05e"] : ["#d6f05e", "#1b1b1b"];
  return (
    <svg width={size} height={size} viewBox="0 0 32 32" aria-hidden>
      <path d="M8 5h16v22l-2.7-2-2.6 2-2.7-2-2.7 2-2.6-2L8 27z" fill={paper} />
      <path d="M12 11h8M12 15.5h5" stroke={ink} strokeWidth="2.2" strokeLinecap="round" />
    </svg>
  );
}

export function Layout({ settings }: { settings: Settings }) {
  const tenants = useTenants().data ?? [];
  const receipts = useReceipts().data ?? [];
  const status = monthStatus(monthKey(), tenants, receipts, settings);
  const share = status.lines.length ? (status.issued / status.lines.length) * 100 : 0;

  return (
    <div className="shell">
      <aside className="rail">
        <div className="brand">
          <Logo />
          <span>quittances</span>
        </div>

        <nav className="nav" aria-label="Navigation principale">
          <NavLink to="/" end>
            <SquaresFourIcon size={20} />
            <span>Tableau de bord</span>
            {status.missing.length > 0 && <span className="badge round count">{status.missing.length}</span>}
          </NavLink>
          <NavLink to="/quittances">
            <ReceiptIcon size={20} />
            <span>Quittances</span>
          </NavLink>
          <NavLink to="/locataires">
            <UsersIcon size={20} />
            <span>Locataires</span>
          </NavLink>
          <NavLink to="/reglages">
            <GearSixIcon size={20} />
            <span>Réglages</span>
          </NavLink>
        </nav>

        {status.lines.length > 0 && (
          <div className="rail-card">
            <h3>{status.label}</h3>
            <p>
              {status.missing.length === 0
                ? "Toutes les quittances du mois sont émises."
                : `${status.issued} sur ${status.lines.length} quittances émises.`}
            </p>
            <div className="meter" aria-hidden>
              <span style={{ width: `${share}%` }} />
            </div>
            <Link className="btn ink block" to="/quittances/nouvelle">
              Nouvelle quittance
            </Link>
          </div>
        )}
      </aside>

      <main className="canvas">
        <div className="topbar">
          <div className="who">
            <Avatar name={settings.lessor_name} seed={0} />
            <div>
              <strong>{settings.lessor_name}</strong>
              <span>{settings.city || "Bailleur"}</span>
            </div>
          </div>
          <span className="spacer" />
          <span className="date-note">{longToday()}</span>
        </div>
        <Outlet />
      </main>
    </div>
  );
}
