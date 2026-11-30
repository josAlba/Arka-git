import { useEffect, useState } from 'react';
import type { AppSettingsDto, IdentityProfileDto, ProfileRuleDto } from '@shared/contract';
import { api } from '../lib/api';
import { reportError, useApp } from '../lib/store';
import { useAsync } from '../lib/use-async';
import { laneColor } from '../lib/format';
import { Callout, Dialog, Field, Toggle } from '../components/ui';

type Section = 'general' | 'ai' | 'profiles';

function General() {
  const { data, reload } = useAsync(() => api.query('settings.get', undefined), []);
  const { data: env } = useAsync(() => api.query('system.environment', undefined), []);
  const update = async (p: Partial<AppSettingsDto>) => {
    try {
      await api.command('settings.update', p);
      if (p.theme) document.documentElement.dataset.theme = p.theme === 'system' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : p.theme;
      reload();
    } catch (e) {
      reportError(e);
    }
  };
  if (!data) return null;
  return (
    <div className="col" style={{ gap: 18 }}>
      <h2>General</h2>
      <Field label="Tema">
        <select className="select" value={data.theme} onChange={(e) => update({ theme: e.target.value as AppSettingsDto['theme'] })}>
          <option value="dark">Oscuro</option>
          <option value="light">Claro</option>
          <option value="system">Según el sistema</option>
        </select>
      </Field>
      <Field label="Ruta del binario git" help={env?.gitVersion ? `Detectado git ${env.gitVersion}` : 'No se ha encontrado git'} error={env && !env.gitVersion ? 'Instala git o indica su ruta' : null}>
        <input className="input mono" defaultValue={data.gitPath} onBlur={(e) => e.target.value !== data.gitPath && update({ gitPath: e.target.value })} />
      </Field>
      <Field label="Al hacer pull">
        <select className="select" value={data.pullMode} onChange={(e) => update({ pullMode: e.target.value as AppSettingsDto['pullMode'] })}>
          <option value="merge">Merge (por defecto)</option>
          <option value="rebase">Rebase</option>
        </select>
      </Field>
      <Callout>
        GitHub CLI (<code>gh</code>): {env?.ghVersion ? `instalado (${env.ghVersion}) — la integración de PRs e issues llega en la oleada 4` : 'no instalado (opcional)'} · Arka {env?.appVersion}
      </Callout>
    </div>
  );
}

function AiSection() {
  const { data, reload } = useAsync(() => api.query('assistant.settings', undefined), []);
  const { setAiWizard, aiWizardOpen } = useApp();
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useEffect(() => reload(), [aiWizardOpen]);
  if (!data) return null;
  const prefs = async (p: { language?: 'es' | 'en'; conventionalCommits?: boolean }) => {
    await api.command('assistant.updatePreferences', { language: p.language ?? data.language, conventionalCommits: p.conventionalCommits ?? data.conventionalCommits });
    reload();
  };
  return (
    <div className="col" style={{ gap: 18 }}>
      <div className="row">
        <h2 className="grow">Asistente de IA</h2>
        <button className="btn ai" onClick={() => setAiWizard(true)}>
          ✨ Conectar proveedor
        </button>
      </div>
      {data.providers.map((p) => (
        <div key={p.kind} className="provider-card">
          <div className="grow">
            <div className="row">
              <strong>{p.label}</strong>
              {p.recommended && <span className="badge up">Recomendado</span>}
              {data.activeProvider === p.kind && <span className="badge" style={{ color: 'var(--ok)' }}>● Activo</span>}
            </div>
            <div className="muted">{p.configured ? `Modelo: ${p.model ?? p.defaultModel}` : p.description}</div>
          </div>
          <span className="muted">{p.configured ? '🔒 clave guardada' : 'Sin configurar'}</span>
        </div>
      ))}
      <Field label="Idioma de los mensajes generados">
        <select className="select" value={data.language} onChange={(e) => prefs({ language: e.target.value as 'es' | 'en' })}>
          <option value="es">Español</option>
          <option value="en">English</option>
        </select>
      </Field>
      <Toggle checked={data.conventionalCommits} onChange={(v) => prefs({ conventionalCommits: v })} label="Usar Conventional Commits (feat:, fix:, docs:…)" />
    </div>
  );
}

const EMPTY_PROFILE: IdentityProfileDto = { id: '', label: '', userName: '', email: '', signByDefault: false, color: 0 };

function ProfileEditor({ initial, onClose, onSaved }: { initial: IdentityProfileDto; onClose: () => void; onSaved: () => void }) {
  const [p, setP] = useState(initial);
  const [error, setError] = useState<string | null>(null);
  const emailOk = /^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(p.email);
  const save = async () => {
    try {
      await api.command('identity.saveProfile', p);
      onSaved();
      onClose();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };
  return (
    <Dialog
      title={initial.id ? 'Editar perfil' : 'Nuevo perfil de identidad'}
      onClose={onClose}
      footer={
        <>
          <button className="btn ghost" onClick={onClose}>
            Cancelar
          </button>
          <button className="btn primary" disabled={!p.label.trim() || !p.userName.trim() || !emailOk} onClick={save}>
            Guardar
          </button>
        </>
      }
    >
      {error && <Callout kind="danger">{error}</Callout>}
      <Field label="Nombre del perfil" help="Por ejemplo: Trabajo, Personal, Cliente X">
        <input className="input" value={p.label} onChange={(e) => setP({ ...p, label: e.target.value })} autoFocus />
      </Field>
      <Field label="Nombre de autor (user.name)">
        <input className="input" value={p.userName} onChange={(e) => setP({ ...p, userName: e.target.value })} />
      </Field>
      <Field label="Email (user.email)" error={p.email && !emailOk ? 'Introduce un email válido' : null}>
        <input className={`input ${p.email && !emailOk ? 'invalid' : ''}`} value={p.email} onChange={(e) => setP({ ...p, email: e.target.value })} />
      </Field>
      <details>
        <summary className="muted" style={{ cursor: 'pointer' }}>
          Firma de commits (opcional)
        </summary>
        <div className="col" style={{ marginTop: 10 }}>
          <Field label="Clave de firma (user.signingkey)">
            <input className="input mono" value={p.signingKey ?? ''} onChange={(e) => setP({ ...p, signingKey: e.target.value || undefined, signingFormat: p.signingFormat ?? 'ssh' })} />
          </Field>
          <Field label="Formato">
            <select className="select" value={p.signingFormat ?? 'ssh'} onChange={(e) => setP({ ...p, signingFormat: e.target.value as 'gpg' | 'ssh' })}>
              <option value="ssh">SSH</option>
              <option value="gpg">GPG</option>
            </select>
          </Field>
          <Toggle checked={p.signByDefault} onChange={(v) => setP({ ...p, signByDefault: v })} label="Firmar todos los commits" />
        </div>
      </details>
      <Field label="Color">
        <div className="row">
          {Array.from({ length: 8 }, (_, i) => (
            <button key={i} aria-label={`Color ${i + 1}`} onClick={() => setP({ ...p, color: i })} style={{ width: 24, height: 24, borderRadius: '50%', background: laneColor(i), border: p.color === i ? '3px solid var(--fg-0)' : '0', cursor: 'pointer' }} />
          ))}
        </div>
      </Field>
    </Dialog>
  );
}

function Profiles() {
  const { data, reload } = useAsync(() => api.query('identity.profiles', undefined), []);
  const [editing, setEditing] = useState<IdentityProfileDto | null>(null);
  const [rule, setRule] = useState<ProfileRuleDto>({ profileId: '', kind: 'path', pattern: '' });
  const addRule = async () => {
    try {
      await api.command('identity.saveRule', rule);
      setRule({ ...rule, pattern: '' });
      reload();
    } catch (e) {
      reportError(e);
    }
  };
  if (!data) return null;
  return (
    <div className="col" style={{ gap: 18 }}>
      <div className="row">
        <h2 className="grow">Perfiles de identidad</h2>
        <button className="btn primary" onClick={() => setEditing(EMPTY_PROFILE)}>
          + Nuevo perfil
        </button>
      </div>
      <p className="muted" style={{ margin: 0 }}>
        Define quién firma tus commits (nombre y email) y cámbialo por repositorio desde la vista de Cambios.
      </p>
      {data.profiles.length === 0 && <Callout>Aún no tienes perfiles. Crea uno para «Trabajo» y otro para «Personal».</Callout>}
      {data.profiles.map((p) => (
        <div key={p.id} className="provider-card">
          <span style={{ width: 12, height: 12, borderRadius: '50%', background: laneColor(p.color) }} />
          <div className="grow">
            <strong>{p.label}</strong>
            <div className="muted">
              {p.userName} &lt;{p.email}&gt; {p.signingKey ? '· 🔏 firma' : ''}
            </div>
          </div>
          <button className="btn sm" onClick={() => setEditing(p)}>
            Editar
          </button>
          <button
            className="btn ghost sm"
            onClick={async () => {
              await api.command('identity.deleteProfile', { id: p.id });
              reload();
            }}
          >
            🗑
          </button>
        </div>
      ))}
      {data.profiles.length > 0 && (
        <>
          <h3 style={{ marginBottom: 0 }}>Reglas automáticas</h3>
          <p className="muted" style={{ margin: 0 }}>
            Sugieren el perfil correcto según la carpeta o el remoto. Ej.: <code>/Users/tu/work/**</code> o <code>github.com/mi-empresa/*</code>
          </p>
          {data.rules.map((r) => (
            <div key={r.kind + r.pattern} className="row">
              <span className="badge">{r.kind === 'path' ? '📁 carpeta' : '☁️ remoto'}</span>
              <code className="grow">{r.pattern}</code>
              <span>→ {data.profiles.find((p) => p.id === r.profileId)?.label}</span>
              <button
                className="btn ghost sm"
                onClick={async () => {
                  await api.command('identity.deleteRule', { kind: r.kind, pattern: r.pattern });
                  reload();
                }}
              >
                ✕
              </button>
            </div>
          ))}
          <div className="row">
            <select className="select" style={{ width: 130 }} value={rule.kind} onChange={(e) => setRule({ ...rule, kind: e.target.value as 'path' | 'remote' })}>
              <option value="path">Carpeta</option>
              <option value="remote">Remoto</option>
            </select>
            <input className="input" placeholder={rule.kind === 'path' ? '/Users/tu/work/**' : 'github.com/mi-empresa/*'} value={rule.pattern} onChange={(e) => setRule({ ...rule, pattern: e.target.value })} />
            <select className="select" style={{ width: 160 }} value={rule.profileId} onChange={(e) => setRule({ ...rule, profileId: e.target.value })}>
              <option value="">Perfil…</option>
              {data.profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.label}
                </option>
              ))}
            </select>
            <button className="btn" disabled={!rule.pattern || !rule.profileId} onClick={addRule}>
              Añadir
            </button>
          </div>
        </>
      )}
      {editing && <ProfileEditor initial={editing} onClose={() => setEditing(null)} onSaved={reload} />}
    </div>
  );
}

export function Settings() {
  const [section, setSection] = useState<Section>('general');
  const items: [Section, string][] = [
    ['general', '⚙️ General'],
    ['ai', '✨ Inteligencia artificial'],
    ['profiles', '👤 Perfiles de identidad'],
  ];
  return (
    <div className="settings">
      <nav>
        {items.map(([id, label]) => (
          <button key={id} className={`side-item ${section === id ? 'current' : ''}`} onClick={() => setSection(id)}>
            {label}
          </button>
        ))}
      </nav>
      <div className="pane">
        {section === 'general' && <General />}
        {section === 'ai' && <AiSection />}
        {section === 'profiles' && <Profiles />}
      </div>
    </div>
  );
}
