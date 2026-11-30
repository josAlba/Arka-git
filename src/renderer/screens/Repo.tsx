import { useCallback, useEffect, useState } from 'react';
import type { BranchDto, BranchesDto, StatusDto } from '@shared/contract';
import { api } from '../lib/api';
import { reportError, useApp, type RepoView } from '../lib/store';
import { useAsync } from '../lib/use-async';
import { Callout, CommandPreview, Dialog, Field, Toggle, Wizard } from '../components/ui';
import { GraphView } from './GraphView';
import { ChangesView } from './ChangesView';
import { ActivityView } from './ActivityView';

function NewBranchDialog({ repo, from, onClose, onDone }: { repo: string; from: string; onClose: () => void; onDone: () => void }) {
  const [name, setName] = useState('');
  const [checkout, setCheckout] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (!name) return setError(null);
    api.query('vc.validateBranchName', { name }).then((v) => setError(v.valid ? null : (v.error ?? null)), () => {});
  }, [name]);
  const create = async () => {
    setBusy(true);
    try {
      await api.command('vc.createBranch', { repo, name, from, checkout });
      useApp.getState().toast({ kind: 'success', title: `Rama ${name} creada` });
      onDone();
      onClose();
    } catch (e) {
      reportError(e, 'No se pudo crear la rama');
    } finally {
      setBusy(false);
    }
  };
  return (
    <Dialog
      title="Nueva rama"
      onClose={onClose}
      footer={
        <>
          <button className="btn ghost" onClick={onClose}>
            Cancelar
          </button>
          <button className="btn primary" disabled={!name || !!error || busy} onClick={create}>
            Crear rama
          </button>
        </>
      }
    >
      <Field label="Nombre" error={error} help="Ejemplos: feature/login, fix/123-bug">
        <input className={`input ${error ? 'invalid' : ''}`} value={name} onChange={(e) => setName(e.target.value)} autoFocus onKeyDown={(e) => e.key === 'Enter' && !error && name && create()} />
      </Field>
      <div className="muted">
        Desde: <strong className="mono">{from}</strong>
      </div>
      <Toggle checked={checkout} onChange={setCheckout} label="Cambiar a la rama nueva" />
      <CommandPreview>{checkout ? `git switch -c ${name || '<nombre>'} ${from}` : `git branch ${name || '<nombre>'} ${from}`}</CommandPreview>
    </Dialog>
  );
}

function DeleteBranchWizard({ repo, branch, onClose, onDone }: { repo: string; branch: BranchDto; onClose: () => void; onDone: () => void }) {
  const [step, setStep] = useState(0);
  const [force, setForce] = useState(false);
  const [typed, setTyped] = useState('');
  const [busy, setBusy] = useState(false);
  const run = async () => {
    setBusy(true);
    try {
      await api.command('vc.deleteBranch', { repo, name: branch.shortName, force });
      useApp.getState().toast({ kind: 'success', title: `Rama ${branch.shortName} borrada` });
      onDone();
      onClose();
    } catch (e) {
      reportError(e, 'No se pudo borrar la rama');
    } finally {
      setBusy(false);
    }
  };
  return (
    <Wizard
      title={`Borrar la rama ${branch.shortName}`}
      steps={['Revisar', 'Confirmar']}
      step={step}
      onClose={onClose}
      onBack={() => setStep(0)}
      onNext={() => (step === 0 ? setStep(1) : run())}
      nextKind={step === 1 ? 'danger' : 'primary'}
      nextLabel={step === 1 ? 'Borrar rama' : undefined}
      nextDisabled={step === 1 && force && typed !== branch.shortName}
      busy={busy}
    >
      {step === 0 && (
        <>
          <ul className="summary-list">
            <li>
              Rama local <strong>{branch.shortName}</strong> (commit <span className="mono">{branch.head.slice(0, 7)}</span>)
            </li>
            <li>{branch.upstream ? `Sigue a ${branch.upstream} — la rama remota NO se borra` : 'No está publicada en ningún remoto'}</li>
            {branch.ahead > 0 && <li style={{ color: 'var(--warn)' }}>Tiene {branch.ahead} commits sin subir</li>}
          </ul>
          <Toggle checked={force} onChange={setForce} label="Forzar aunque no esté mergeada (se pueden perder commits)" />
        </>
      )}
      {step === 1 && (
        <>
          {force ? (
            <>
              <Callout kind="danger">El borrado forzado puede hacer que pierdas commits que solo existen en esta rama.</Callout>
              <Field label={`Escribe "${branch.shortName}" para confirmar`}>
                <input className="input mono" value={typed} onChange={(e) => setTyped(e.target.value)} autoFocus />
              </Field>
            </>
          ) : (
            <Callout kind="warn">Si la rama no está mergeada, git rechazará el borrado y no se perderá nada.</Callout>
          )}
          <CommandPreview>{`git branch ${force ? '-D' : '-d'} ${branch.shortName}`}</CommandPreview>
        </>
      )}
    </Wizard>
  );
}

function Sidebar({ repo, branches, status, onChanged }: { repo: string; branches: BranchesDto | null; status: StatusDto | null; onChanged: () => void }) {
  const [newFrom, setNewFrom] = useState<string | null>(null);
  const [del, setDel] = useState<BranchDto | null>(null);
  const setFilter = useApp((s) => s.setFilter);
  const setView = useApp((s) => s.setView);

  const checkout = async (ref: string) => {
    try {
      await api.command('vc.checkout', { repo, ref });
      useApp.getState().toast({ kind: 'success', title: `Ahora estás en ${ref}` });
      onChanged();
    } catch (e) {
      reportError(e, `No se pudo cambiar a ${ref}`);
    }
  };
  const showOnly = (name: string) => {
    setFilter(repo, { branches: [name] });
    setView(repo, 'graph');
  };

  const remotesByName = new Map<string, BranchDto[]>();
  for (const b of branches?.remote ?? []) remotesByName.set(b.remote ?? '?', [...(remotesByName.get(b.remote ?? '?') ?? []), b]);

  return (
    <aside className="sidebar" aria-label="Ramas">
      <h4>
        💻 Local
        <button className="btn ghost sm" title="Nueva rama" onClick={() => setNewFrom(status?.branch ?? 'HEAD')}>
          +
        </button>
      </h4>
      {branches?.local.map((b) => (
        <div key={b.name} className={`side-item ${b.isCurrent ? 'current' : ''}`} onDoubleClick={() => !b.isCurrent && checkout(b.shortName)} title="Doble clic para cambiar a esta rama">
          <span>{b.isCurrent ? '●' : '⎇'}</span>
          <span className="grow ellipsis">{b.shortName}</span>
          <span title={b.counterpart ? 'También en el remoto' : 'Solo local'}>{b.counterpart ? '☁️' : ''}</span>
          {b.ahead > 0 && <span className="badge up">↑{b.ahead}</span>}
          {b.behind > 0 && <span className="badge down">↓{b.behind}</span>}
          <span className="actions">
            <button className="btn ghost sm" title="Ver solo esta rama" onClick={() => showOnly(b.shortName)}>
              👁
            </button>
            <button className="btn ghost sm" title="Nueva rama desde aquí" onClick={() => setNewFrom(b.shortName)}>
              +
            </button>
            {!b.isCurrent && (
              <button className="btn ghost sm" title="Borrar rama" onClick={() => setDel(b)}>
                🗑
              </button>
            )}
          </span>
        </div>
      ))}
      {[...remotesByName].map(([remote, list]) => (
        <div key={remote}>
          <h4>☁️ {remote}</h4>
          {list.map((b) => (
            <div key={b.name} className="side-item" onDoubleClick={() => checkout(b.shortName)} title="Doble clic para crear una rama local que la siga">
              <span>⎇</span>
              <span className="grow ellipsis">{b.shortName.slice(remote.length + 1)}</span>
              {b.counterpart ? <span title="Tienes una rama local que la sigue">💻</span> : null}
              <span className="actions">
                <button className="btn ghost sm" title="Ver solo esta rama" onClick={() => showOnly(b.shortName)}>
                  👁
                </button>
              </span>
            </div>
          ))}
        </div>
      ))}
      {!!branches?.tags.length && <h4>🏷 Tags</h4>}
      {branches?.tags.map((t) => (
        <div key={t.name} className="side-item" onClick={() => showOnly(t.name)}>
          <span className="grow ellipsis">{t.name}</span>
        </div>
      ))}
      {newFrom && <NewBranchDialog repo={repo} from={newFrom} onClose={() => setNewFrom(null)} onDone={onChanged} />}
      {del && <DeleteBranchWizard repo={repo} branch={del} onClose={() => setDel(null)} onDone={onChanged} />}
    </aside>
  );
}

export function RepoScreen({ repo }: { repo: string }) {
  const state = useApp((s) => s.repos[repo]!);
  const setView = useApp((s) => s.setView);
  const refresh = useApp((s) => s.refresh);
  const [busy, setBusy] = useState<string | null>(null);
  const reload = useCallback(() => refresh(repo), [refresh, repo]);
  const { data: status } = useAsync(() => api.query('vc.status', { repo }), [repo, state.tick]);
  const { data: branches } = useAsync(() => api.query('vc.branches', { repo }), [repo, state.tick]);

  useEffect(() => {
    const onFocus = () => reload();
    window.addEventListener('focus', onFocus);
    return () => window.removeEventListener('focus', onFocus);
  }, [reload]);

  const remoteOp = async (label: string, run: () => { result: Promise<unknown> }) => {
    setBusy(label);
    try {
      await run().result;
      useApp.getState().toast({ kind: 'success', title: `${label} completado` });
    } catch (e) {
      reportError(e, `${label} ha fallado`);
    } finally {
      setBusy(null);
      reload();
    }
  };

  const hasRemote = (branches?.remotes.length ?? 0) > 0;
  const changes = (status?.staged.length ?? 0) + (status?.unstaged.length ?? 0) + (status?.conflicted.length ?? 0);
  const views: { id: RepoView; label: string }[] = [
    { id: 'graph', label: '🕸 Historial' },
    { id: 'changes', label: `✏️ Cambios${changes ? ` (${changes})` : ''}` },
    { id: 'activity', label: '🟩 Actividad' },
  ];

  return (
    <div className="repo">
      <div className="toolbar">
        <strong style={{ marginRight: 8 }}>{repo.split(/[\\/]/).pop()}</strong>
        <span className="badge" title="Rama actual">
          ⎇ {status?.branch ?? (status?.detached ? 'HEAD desacoplado' : '…')}
        </span>
        {status?.upstream ? (
          <span className="muted" style={{ fontSize: 12 }}>
            ⇄ {status.upstream}
          </span>
        ) : (
          status?.branch && <span className="badge" title="La rama no está publicada">💻 solo local</span>
        )}
        <div className="grow" />
        <button className="tool" disabled={!!busy || !hasRemote} onClick={() => remoteOp('Fetch', () => api.streamCommand('vc.fetch', { repo }, () => {}))} title="Descargar novedades del remoto sin tocar tus ramas">
          <span className="ico">{busy === 'Fetch' ? <span className="spinner" /> : '⟳'}</span>Fetch
        </button>
        <button className="tool" disabled={!!busy || !status?.upstream} onClick={() => remoteOp('Pull', () => api.streamCommand('vc.pull', { repo, rebase: false }, () => {}))} title="Traer e integrar los cambios del remoto">
          <span className="ico">{busy === 'Pull' ? <span className="spinner" /> : '↓'}</span>Pull
          {!!status?.behind && <span className="badge down">{status.behind}</span>}
        </button>
        <button
          className="tool"
          disabled={!!busy || !hasRemote || !status?.branch}
          onClick={() => remoteOp(status?.upstream ? 'Push' : 'Publicar', () => api.streamCommand('vc.push', { repo, setUpstream: !status?.upstream }, () => {}))}
          title={status?.upstream ? 'Subir tus commits' : 'Publicar la rama en el remoto'}
        >
          <span className="ico">{busy === 'Push' || busy === 'Publicar' ? <span className="spinner" /> : '↑'}</span>
          {status?.upstream ? 'Push' : 'Publicar'}
          {!!status?.ahead && <span className="badge up">{status.ahead}</span>}
        </button>
        <span className="sep" />
        <button className="tool" onClick={() => api.showInFolder(repo)} title="Abrir en el explorador de archivos">
          <span className="ico">📁</span>Carpeta
        </button>
      </div>
      <Sidebar repo={repo} branches={branches} status={status} onChanged={reload} />
      <div className="main">
        {status?.operation && (
          <div style={{ padding: 8 }}>
            <Callout kind="warn">
              Hay un <strong>{status.operation}</strong> en curso{status.conflicted.length ? ` con ${status.conflicted.length} archivos en conflicto` : ''}. La resolución visual de conflictos llega en la oleada 3.
            </Callout>
          </div>
        )}
        <div className="viewtabs" role="tablist">
          {views.map((v) => (
            <button key={v.id} role="tab" aria-selected={state.view === v.id} className={`viewtab ${state.view === v.id ? 'active' : ''}`} onClick={() => setView(repo, v.id)}>
              {v.label}
            </button>
          ))}
        </div>
        <div className="content">
          {state.view === 'graph' && <GraphView repo={repo} />}
          {state.view === 'changes' && <ChangesView repo={repo} status={status} onChanged={reload} />}
          {state.view === 'activity' && <ActivityView repo={repo} />}
        </div>
      </div>
    </div>
  );
}
