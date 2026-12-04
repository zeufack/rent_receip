import { Logo } from "../components/Layout";
import { SettingsForm } from "./SettingsPage";

export function Setup() {
  return (
    <div className="setup">
      <div className="setup-intro">
        <div className="brand" style={{ color: "var(--ink)", padding: 0 }}>
          <Logo inverted />
          <span>quittances</span>
        </div>
        <div>
          <h1>Vos quittances, en un clic.</h1>
          <p>
            Renseignez une fois vos informations de bailleur. Elles figureront sur chaque quittance, et vous
            pourrez les modifier à tout moment.
          </p>
        </div>
      </div>
      <div className="setup-form">
        <h2 style={{ margin: "0 0 4px", fontSize: 26, letterSpacing: "-0.03em" }}>Bienvenue</h2>
        <p className="muted" style={{ margin: "0 0 24px" }}>
          Tout reste sur cet ordinateur.
        </p>
        <SettingsForm settings={null} submitLabel="Commencer" />
      </div>
    </div>
  );
}
