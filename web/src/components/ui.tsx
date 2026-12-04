import { CircleNotchIcon, XIcon } from "@phosphor-icons/react";
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Link } from "react-router";

import { initials } from "../format";

export function Card({
  className = "",
  children,
  dark = false,
}: {
  className?: string;
  children: ReactNode;
  dark?: boolean;
}) {
  return <section className={`card ${dark ? "dark" : ""} ${className}`}>{children}</section>;
}

export function CardHead({
  icon,
  title,
  children,
}: {
  icon: ReactNode;
  title: ReactNode;
  children?: ReactNode;
}) {
  return (
    <header className="card-head">
      <span className="chip-icon">{icon}</span>
      <span>{title}</span>
      {children && <span className="more">{children}</span>}
    </header>
  );
}

export function Figure({
  value,
  unit,
  size = "",
}: {
  value: ReactNode;
  unit?: ReactNode;
  size?: "" | "sm" | "lg";
}) {
  return (
    <div className={`figure ${size}`}>
      <span>{typeof value === "string" ? value.replace(/\u202f/g, "\u00a0") : value}</span>
      {unit && <small>{unit}</small>}
    </div>
  );
}

/** Stable colour per person, cycling lavender / lime / ink. */
export function tone(seed: number | string): number {
  const n = typeof seed === "number" ? seed : [...seed].reduce((a, c) => a + c.charCodeAt(0), 0);
  return Math.abs(n) % 3;
}

export function Avatar({ name, seed, size = "" }: { name: string; seed: number | string; size?: "" | "lg" }) {
  return (
    <span className={`avatar ${size} tone-${tone(seed)}`} aria-hidden>
      {initials(name)}
    </span>
  );
}

export function Field({
  label,
  hint,
  className = "",
  children,
}: {
  label: string;
  hint?: ReactNode;
  className?: string;
  children: ReactNode;
}) {
  return (
    <label className={`field ${className}`}>
      <span>{label}</span>
      {children}
      {hint && <small>{hint}</small>}
    </label>
  );
}

export function Spinner({ size = 18 }: { size?: number }) {
  return <CircleNotchIcon size={size} className="spin" aria-label="Chargement" />;
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <strong>{title}</strong>
      {children}
    </div>
  );
}

export function Drawer({
  title,
  onClose,
  wide = false,
  children,
  footer,
}: {
  title: ReactNode;
  onClose: () => void;
  wide?: boolean;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const panel = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => event.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    const previous = document.activeElement as HTMLElement | null;
    const field = panel.current?.querySelector<HTMLElement>("input, select, textarea");
    (field ?? panel.current)?.focus();
    return () => {
      window.removeEventListener("keydown", onKey);
      previous?.focus();
    };
  }, [onClose]);

  return (
    <div className="scrim" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div
        ref={panel}
        tabIndex={-1}
        className={`drawer ${wide ? "wide" : ""}`}
        role="dialog"
        aria-modal="true"
        style={{ outline: "none" }}
      >
        <header>
          <h2>{title}</h2>
          <button className="icon-btn" onClick={onClose} aria-label="Fermer">
            <XIcon size={18} />
          </button>
        </header>
        <div className="drawer-body">{children}</div>
        {footer && <footer>{footer}</footer>}
      </div>
    </div>
  );
}

/* --- Toasts -------------------------------------------------------- */

interface Toast {
  id: number;
  message: ReactNode;
  tone: "ok" | "error";
  action?: { label: string; to: string };
}

type Notify = (message: ReactNode, options?: { tone?: Toast["tone"]; action?: Toast["action"] }) => void;

const ToastContext = createContext<Notify>(() => {});

export const useToast = () => useContext(ToastContext);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const next = useRef(0);

  const notify = useCallback<Notify>((message, options = {}) => {
    const id = next.current++;
    setToasts((list) => [...list, { id, message, tone: options.tone ?? "ok", action: options.action }]);
    window.setTimeout(() => setToasts((list) => list.filter((t) => t.id !== id)), 5000);
  }, []);

  return (
    <ToastContext.Provider value={notify}>
      {children}
      <div className="toasts" role="status" aria-live="polite">
        {toasts.map((t) => (
          <div key={t.id} className={`toast ${t.tone === "error" ? "error" : ""}`}>
            <span>{t.message}</span>
            {t.action && (
              <Link className="btn lime sm" to={t.action.to}>
                {t.action.label}
              </Link>
            )}
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  );
}
