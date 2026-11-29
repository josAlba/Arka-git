import { useEffect, type ReactNode } from 'react';
import { useApp } from '../lib/store';
import { hashColor, initials } from '../lib/format';

export function Dialog(props: { title: ReactNode; subtitle?: ReactNode; onClose: () => void; children: ReactNode; footer?: ReactNode; width?: number }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === 'Escape' && props.onClose();
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [props]);
  return (
    <div className="overlay" onMouseDown={(e) => e.target === e.currentTarget && props.onClose()}>
      <div className="dialog" role="dialog" aria-modal="true" style={props.width ? { width: `min(${props.width}px, 92vw)` } : undefined}>
        <header>
          <h2>{props.title}</h2>
          {props.subtitle}
        </header>
        <div className="body">{props.children}</div>
        {props.footer && <footer>{props.footer}</footer>}
      </div>
    </div>
  );
}

export interface WizardProps {
  title: string;
  steps: string[];
  step: number;
  onClose: () => void;
  onBack?: () => void;
  onNext?: () => void;
  nextLabel?: string;
  nextDisabled?: boolean;
  nextKind?: 'primary' | 'danger';
  busy?: boolean;
  children: ReactNode;
  hideFooter?: boolean;
}

/** Patrón Wizard (docs/sdd/05): un paso = una decisión, "Atrás" siempre disponible, resumen final. */
export function Wizard(p: WizardProps) {
  const last = p.step === p.steps.length - 1;
  return (
    <Dialog
      title={p.title}
      onClose={p.busy ? () => {} : p.onClose}
      subtitle={
        <div className="steps" aria-label="Progreso">
          {p.steps.map((s, i) => (
            <div key={s} className={`step ${i === p.step ? 'active' : i < p.step ? 'done' : ''}`}>
              <span className="num">{i < p.step ? '✓' : i + 1}</span>
              {s}
            </div>
          ))}
        </div>
      }
      footer={
        p.hideFooter ? undefined : (
          <>
            <button className="btn ghost" onClick={p.onClose} disabled={p.busy}>
              Cancelar
            </button>
            <div className="grow" />
            {p.step > 0 && (
              <button className="btn" onClick={p.onBack} disabled={p.busy}>
                ← Atrás
              </button>
            )}
            <button className={`btn ${p.nextKind === 'danger' ? 'danger solid' : 'primary'}`} onClick={p.onNext} disabled={p.nextDisabled || p.busy}>
              {p.busy && <span className="spinner" />}
              {p.nextLabel ?? (last ? 'Confirmar' : 'Siguiente →')}
            </button>
          </>
        )
      }
    >
      {p.children}
    </Dialog>
  );
}

export function Field(p: { label: string; help?: ReactNode; error?: string | null; ok?: string | null; children: ReactNode; htmlFor?: string }) {
  return (
    <div className="field">
      <label htmlFor={p.htmlFor}>{p.label}</label>
      {p.children}
      {p.error ? <span className="error">⚠ {p.error}</span> : p.ok ? <span className="ok">✓ {p.ok}</span> : p.help ? <span className="help">{p.help}</span> : null}
    </div>
  );
}

export function CommandPreview({ children }: { children: ReactNode }) {
  return <div className="cmd-preview">{children}</div>;
}

export function Callout({ kind = 'info', icon, children }: { kind?: 'info' | 'warn' | 'danger'; icon?: string; children: ReactNode }) {
  return (
    <div className={`callout ${kind}`}>
      <span>{icon ?? (kind === 'danger' ? '⛔' : kind === 'warn' ? '⚠️' : 'ℹ️')}</span>
      <div>{children}</div>
    </div>
  );
}

export function Avatar({ name, email, size = 20 }: { name: string; email?: string; size?: number }) {
  return (
    <span className="avatar" title={email ? `${name} <${email}>` : name} style={{ background: hashColor(email ?? name), width: size, height: size, fontSize: size * 0.45 }}>
      {initials(name)}
    </span>
  );
}

const ST: Record<string, string> = {
  added: 'A',
  untracked: 'U',
  modified: 'M',
  typechange: 'T',
  deleted: 'D',
  renamed: 'R',
  copied: 'C',
  conflicted: '!',
};
export function StatusIcon({ status }: { status: string }) {
  const label = ST[status] ?? status;
  return (
    <span className={`st ${status}`} title={status}>
      {status === 'untracked' ? '+' : label}
    </span>
  );
}

export function Empty({ icon, title, children }: { icon: string; title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <div className="big">{icon}</div>
      <strong>{title}</strong>
      {children}
    </div>
  );
}

export function Toasts() {
  const { toasts, dismiss } = useApp();
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((t) => (
        <div key={t.id} className={`toast ${t.kind}`} onClick={() => dismiss(t.id)}>
          <strong>{t.title}</strong>
          {t.message && <span className="muted">{t.message}</span>}
        </div>
      ))}
    </div>
  );
}

export function Toggle({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label: ReactNode }) {
  return (
    <label className="toggle">
      <input type="checkbox" checked={checked} onChange={(e) => onChange(e.target.checked)} />
      {label}
    </label>
  );
}
