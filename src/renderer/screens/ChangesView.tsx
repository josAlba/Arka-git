import { useEffect, useRef, useState } from 'react';
import type { CurrentIdentityDto, FileChangeDto, IdentityProfileDto, StatusDto } from '@shared/contract';
import { api, ArkaError } from '../lib/api';
import { reportError, useApp } from '../lib/store';
import { CommandPreview, Dialog, Empty, StatusIcon, Toggle } from '../components/ui';
import { DiffView } from '../components/DiffView';

type Sel = { path: string; staged: boolean } | null;

function FileList(p: { title: string; files: FileChangeDto[]; staged: boolean; sel: Sel; onSelect: (s: Sel) => void; onAction: (paths: string[]) => void; actionLabel: string; onDiscard?: (paths: string[]) => void }) {
  return (
    <>
      <div className="list-header">
        <span>
          {p.title} <span className="badge">{p.files.length}</span>
        </span>
        {p.files.length > 0 && (
          <span className="row" style={{ gap: 4 }}>
            {p.onDiscard && (
              <button className="btn ghost sm" title="Descartar todos" onClick={() => p.onDiscard!(p.files.map((f) => f.path))}>
                ↺
              </button>
            )}
            <button className="btn sm" onClick={() => p.onAction(p.files.map((f) => f.path))}>
              {p.actionLabel} todo
            </button>
          </span>
        )}
      </div>
      <div className="list">
        {p.files.length === 0 && <div className="muted" style={{ padding: 10, fontSize: 12 }}>{p.staged ? 'Nada preparado. Pulsa ＋ en un archivo.' : 'No hay cambios sin preparar.'}</div>}
        {p.files.map((f) => {
          const st = p.staged ? f.index : f.worktree;
          const selected = p.sel?.path === f.path && p.sel.staged === p.staged;
          return (
            <div key={f.path} className={`file-row ${selected ? 'selected' : ''}`} onClick={() => p.onSelect({ path: f.path, staged: p.staged })}>
              <StatusIcon status={st} />
              <span className="grow ellipsis mono" style={{ fontSize: 12 }} title={f.path}>
                {f.path}
              </span>
              {p.onDiscard && (
                <button className="btn ghost sm" title="Descartar cambios" onClick={(e) => (e.stopPropagation(), p.onDiscard!([f.path]))}>
                  ↺
                </button>
              )}
              <button className="btn ghost sm" title={p.actionLabel} onClick={(e) => (e.stopPropagation(), p.onAction([f.path]))}>
                {p.staged ? '−' : '＋'}
              </button>
            </div>
          );
        })}
      </div>
    </>
  );
}

function IdentityChip({ repo, onOpenSettings }: { repo: string; onOpenSettings: () => void }) {
  const [current, setCurrent] = useState<CurrentIdentityDto | null>(null);
  const [profiles, setProfiles] = useState<IdentityProfileDto[]>([]);
  const load = () => {
    api.query('identity.current', { repo }).then(setCurrent, () => {});
    api.query('identity.profiles', undefined).then((p) => setProfiles(p.profiles), () => {});
  };
   
  useEffect(load, [repo]);
  const apply = async (profileId: string) => {
    if (profileId === '__manage') return onOpenSettings();
    try {
      await api.command('identity.apply', { repo, profileId });
      useApp.getState().toast({ kind: 'success', title: 'Perfil aplicado a este repositorio' });
      load();
    } catch (e) {
      reportError(e);
    }
  };
  const suggested = profiles.find((p) => p.id === current?.suggestedProfileId);
  const mismatch = suggested && current?.profileId !== suggested.id;
  return (
    <div className="col" style={{ gap: 4 }}>
      <div className="identity-chip">
        <span title="Quién firma el commit">👤</span>
        {current?.email ? (
          <span className="ellipsis">
            {current.userName} &lt;{current.email}&gt; <span className="muted">({current.scope === 'local' ? 'este repo' : 'global'})</span>
          </span>
        ) : (
          <span style={{ color: 'var(--danger)' }}>Sin identidad configurada</span>
        )}
        <select className="input" style={{ width: 'auto', padding: '2px 6px', marginLeft: 'auto' }} value={current?.profileId ?? ''} onChange={(e) => apply(e.target.value)} aria-label="Perfil de identidad">
          <option value="" disabled>
            Cambiar perfil…
          </option>
          {profiles.map((p) => (
            <option key={p.id} value={p.id}>
              {p.label} — {p.email}
            </option>
          ))}
          <option value="__manage">⚙ Gestionar perfiles…</option>
        </select>
      </div>
      {mismatch && (
        <div className="callout warn" style={{ padding: '6px 10px', fontSize: 12 }}>
          ⚠ Vas a commitear como {current?.email}, pero la regla sugiere «{suggested.label}».
          <button className="btn sm" style={{ marginLeft: 8 }} onClick={() => apply(suggested.id)}>
            Usar {suggested.label}
          </button>
        </div>
      )}
    </div>
  );
}

/** F-04 Cambios, staging y commit + F-12.2 IA genera título y descripción + F-20.4 selector de perfil. */
export function ChangesView({ repo, status, onChanged }: { repo: string; status: StatusDto | null; onChanged: () => void }) {
  const [sel, setSel] = useState<Sel>(null);
  const [diff, setDiff] = useState<string | null>(null);
  const [summary, setSummary] = useState('');
  const [body, setBody] = useState('');
  const [amend, setAmend] = useState(false);
  const [busy, setBusy] = useState(false);
  const [ai, setAi] = useState<{ running: boolean; raw: string }>({ running: false, raw: '' });
  const [discard, setDiscard] = useState<string[] | null>(null);
  const cancelAi = useRef<() => void>(() => {});
  const { setAiWizard, setActive } = useApp();

  useEffect(() => {
    if (!sel) return setDiff(null);
    setDiff(null);
    api.query('vc.diff', { repo, path: sel.path, staged: sel.staged }).then(setDiff, () => setDiff(''));
  }, [repo, sel, status]);

  const act = async (type: 'vc.stage' | 'vc.unstage', paths: string[]) => {
    try {
      await api.command(type, { repo, paths });
      onChanged();
    } catch (e) {
      reportError(e);
    }
  };

  const generate = () => {
    setAi({ running: true, raw: '' });
    const s = api.streamQuery('assistant.generateCommitMessage', { repo }, (c) => setAi((a) => ({ ...a, raw: a.raw + c })));
    cancelAi.current = s.cancel;
    s.result.then(
      (r) => {
        setSummary(r.summary);
        setBody(r.body);
        setAi({ running: false, raw: '' });
      },
      (e) => {
        setAi({ running: false, raw: '' });
        if (e instanceof ArkaError && e.code === 'ai.not-configured') setAiWizard(true);
        else if (!(e instanceof ArkaError && e.code === 'ai.cancelled')) reportError(e, 'La IA no pudo generar el mensaje');
      },
    );
  };

  const commit = async () => {
    setBusy(true);
    try {
      const r = await api.command('vc.commit', { repo, summary, body, amend });
      useApp.getState().toast({ kind: 'success', title: amend ? 'Commit corregido' : 'Commit creado', message: `${r.hash.slice(0, 7)} · ${summary}` });
      setSummary('');
      setBody('');
      setAmend(false);
      setSel(null);
      onChanged();
    } catch (e) {
      reportError(e, 'No se pudo hacer commit');
    } finally {
      setBusy(false);
    }
  };

  const confirmDiscard = async () => {
    try {
      await api.command('vc.discard', { repo, paths: discard! });
      useApp.getState().toast({ kind: 'success', title: 'Cambios descartados' });
      setDiscard(null);
      setSel(null);
      onChanged();
    } catch (e) {
      reportError(e, 'No se pudieron descartar');
    }
  };

  if (!status) return <Empty icon="⏳" title="Cargando cambios…" />;
  const staged = status.staged;
  const canCommit = (staged.length > 0 || amend) && summary.trim().length > 0 && status.conflicted.length === 0;
  const over = summary.length > 72;

  return (
    <div className="changes">
      <div className="lists">
        {status.conflicted.length > 0 && (
          <FileList title="⚠ En conflicto" files={status.conflicted} staged={false} sel={sel} onSelect={setSel} onAction={(p) => act('vc.stage', p)} actionLabel="Marcar resuelto" />
        )}
        <FileList title="Sin preparar" files={status.unstaged} staged={false} sel={sel} onSelect={setSel} onAction={(p) => act('vc.stage', p)} actionLabel="Preparar" onDiscard={setDiscard} />
        <FileList title="Preparados (staged)" files={staged} staged sel={sel} onSelect={setSel} onAction={(p) => act('vc.unstage', p)} actionLabel="Quitar" />
        <div className="commit-box">
          <IdentityChip repo={repo} onOpenSettings={() => setActive('settings')} />
          <div className="row">
            <input
              className="input"
              placeholder={ai.running ? 'La IA está escribiendo…' : 'Resumen (obligatorio)'}
              value={summary}
              onChange={(e) => setSummary(e.target.value)}
              aria-label="Resumen del commit"
              onKeyDown={(e) => e.key === 'Enter' && (e.metaKey || e.ctrlKey) && canCommit && commit()}
            />
            <span className={`counter ${over ? 'over' : ''}`} title="Recomendado: 72 caracteres como máximo">
              {summary.length}/72
            </span>
          </div>
          <textarea className="textarea" placeholder="Descripción (opcional): qué cambia y por qué" value={ai.running ? ai.raw : body} onChange={(e) => setBody(e.target.value)} rows={4} aria-label="Descripción del commit" readOnly={ai.running} />
          <div className="row" style={{ flexWrap: 'wrap' }}>
            {ai.running ? (
              <button className="btn" onClick={() => cancelAi.current()}>
                <span className="spinner" /> Detener
              </button>
            ) : (
              <button className="btn ai" onClick={generate} disabled={staged.length === 0} title={staged.length === 0 ? 'Prepara algún archivo primero' : 'Generar título y descripción a partir de los cambios preparados'}>
                ✨ Generar con IA
              </button>
            )}
            <span title="Corregir el último commit (git commit --amend)"><Toggle checked={amend} onChange={setAmend} label="Corregir último" /></span>
            <div className="grow" />
            <button className="btn primary" disabled={!canCommit || busy} onClick={commit} title="Ctrl/Cmd + Enter">
              {busy && <span className="spinner" />} Commit{staged.length ? ` (${staged.length})` : ''}
            </button>
          </div>
          {!canCommit && !busy && (
            <span className="muted" style={{ fontSize: 12 }}>
              {status.conflicted.length ? 'Resuelve los conflictos primero' : staged.length === 0 && !amend ? 'Prepara al menos un archivo' : !summary.trim() ? 'Escribe un resumen' : ''}
            </span>
          )}
        </div>
      </div>
      <div style={{ display: 'flex', flexDirection: 'column', minWidth: 0 }}>
        {sel && (
          <div className="list-header">
            <span className="mono ellipsis">{sel.path}</span>
            <span className="muted">{sel.staged ? 'preparado' : 'sin preparar'}</span>
          </div>
        )}
        <DiffView diff={sel ? diff : null} loading={!!sel && diff === null} />
      </div>
      {discard && (
        <Dialog
          title="¿Descartar cambios?"
          onClose={() => setDiscard(null)}
          footer={
            <>
              <button className="btn ghost" onClick={() => setDiscard(null)}>
                Cancelar
              </button>
              <button className="btn danger solid" onClick={confirmDiscard}>
                Descartar {discard.length} {discard.length === 1 ? 'archivo' : 'archivos'}
              </button>
            </>
          }
        >
          <div className="callout danger">⛔ Los cambios sin commit de estos archivos se perderán y no se pueden recuperar.</div>
          <ul className="summary-list mono" style={{ fontSize: 12 }}>
            {discard.slice(0, 12).map((p) => (
              <li key={p}>{p}</li>
            ))}
            {discard.length > 12 && <li>… y {discard.length - 12} más</li>}
          </ul>
          <CommandPreview>{`git checkout -- <archivos>\ngit clean -f -- <archivos nuevos>`}</CommandPreview>
        </Dialog>
      )}
    </div>
  );
}
