import { WarningIcon } from "@phosphor-icons/react";
import { Navigate, Route, Routes } from "react-router";

import { Layout } from "./components/Layout";
import { useSettings } from "./data";
import { Dashboard } from "./pages/Dashboard";
import { NewReceipt } from "./pages/NewReceipt";
import { Receipts } from "./pages/Receipts";
import { SettingsPage } from "./pages/SettingsPage";
import { Setup } from "./pages/Setup";
import { Tenants } from "./pages/Tenants";

export function App() {
  const settings = useSettings();

  if (settings.isPending) return null;

  if (settings.isError) {
    return (
      <div className="setup" style={{ gridTemplateColumns: "1fr" }}>
        <div className="setup-form" style={{ display: "grid", placeItems: "center", textAlign: "center" }}>
          <div>
            <WarningIcon size={32} />
            <h2>Impossible de joindre le serveur</h2>
            <p className="muted">{settings.error.message}</p>
            <button className="btn ink" onClick={() => void settings.refetch()}>
              Réessayer
            </button>
          </div>
        </div>
      </div>
    );
  }

  if (settings.data === null) return <Setup />;

  return (
    <Routes>
      <Route element={<Layout settings={settings.data} />}>
        <Route index element={<Dashboard settings={settings.data} />} />
        <Route path="quittances" element={<Receipts />} />
        <Route path="quittances/nouvelle" element={<NewReceipt settings={settings.data} />} />
        <Route path="locataires" element={<Tenants settings={settings.data} />} />
        <Route path="reglages" element={<SettingsPage settings={settings.data} />} />
        <Route path="*" element={<Navigate to="/" replace />} />
      </Route>
    </Routes>
  );
}
