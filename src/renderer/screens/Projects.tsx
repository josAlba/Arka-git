import { useEffect, useState } from 'react';
import type { ProjectSnapshotDto, RecentRepositoryDto } from '@shared/contract';
import { api, ArkaError } from '../lib/api';
import { reportError, useApp } from '../lib/store';
import { useAsync } from '../lib/use-async';
import { relativeTime } from '../lib/format';
import { MiniHeat } from '../components/Heatmap';
import { Empty } from '../components/ui';
import { InitWizard } from './wizards/InitWizard';
import { CloneWizard } from './wizards/CloneWizard';

function ProjectCard({ repo, onChanged }: { repo: RecentRepositoryDto; onChanged: () => void }) {
  const [snap, setSnap] = useState<ProjectSnapshotDto | null>(null);
  const openRepo = useApp((s) => s.openRepo);
  useEffect(() => {
    api.query('workspace.snapshot', { path: repo.path }).then(setSnap, () => {});
  }, [repo.path]);

  const missing = snap && !snap.exists;
  return (
    <div className="card" onClick={() => !missing && openRepo(repo.path)} role="button" tabIndex={0} onKeyDown={(e) => e.key === 'Enter' && openRepo(repo.path)}>
      <div className="row">
        <h3 className="grow ellipsis">{repo.name}</h3>
        <button
          className="btn ghost sm"
          title={repo.favorite ? 'Quitar de favoritos' : 'Marcar como favorito'}
          onClick={async (e) => {
            e.stopPropagation();
            await api.command('workspace.toggleFavorite', { path: repo.path });
            onChanged();
          }}
        >
          {repo.favorite ? '★' : '☆'}
        </button>
        <button
          className="btn ghost sm"
          title="Quitar de la lista (no borra nada del disco)"
          onClick={async (e) => {
            e.stopPropagation();
            await api.command('workspace.remove', { path: repo.path });
            onChanged();
          }}
        >
          ✕
        </button>
      </div>
      <div className="path ellipsis mono" title={repo.path}>
        {repo.path}
      </div>
      {missing ? (
        <div className="callout warn">📁 No encontrado en el disco</div>
      ) : (
        <>
          <div className="row" style={{ flexWrap: 'wrap' }}>
            <span className="badge">⎇ {snap?.branch ?? '…'}</span>
            {snap && snap.dirtyCount > 0 && <span className="badge down">● {snap.dirtyCount} cambios</span>}
            {snap && snap.ahead > 0 && <span className="badge up" title="Commits sin subir">↑{snap.ahead}</span>}
            {snap && snap.behind > 0 && <span className="badge down" title="Commits por bajar">↓{snap.behind}</span>}
            {snap && !snap.upstream && snap.branch && <span className="badge" title="La rama no está publicada">💻 solo local</span>}
          </div>
          <div className="muted ellipsis" style={{ fontSize: 12 }}>
            {snap?.lastCommit ? `${snap.lastCommit.summary} · ${relativeTime(snap.lastCommit.date)}` : 'Sin commits todavía'}
          </div>
          {snap && <MiniHeat days={snap.recentActivity} />}
        </>
      )}
    </div>
  );
}

/** F-19.1 Vista de proyectos + F-01 abrir/crear/clonar. */
export function Projects() {
  const { data: recents, reload } = useAsync(() => api.query('workspace.recents', undefined), []);
  const [wizard, setWizard] = useState<'init' | 'clone' | null>(null);
  const [initDir, setInitDir] = useState<string | undefined>();
  const [filter, setFilter] = useState('');
  const openRepo = useApp((s) => s.openRepo);

  const open = async () => {
    const dir = await api.pickDirectory('Abrir repositorio');
    if (!dir) return;
    try {
      const r = await api.command('workspace.open', { path: dir });
      openRepo(r.path);
    } catch (e) {
      if (e instanceof ArkaError && e.code === 'workspace.not-a-repository') {
        useApp.getState().toast({ kind: 'info', title: 'Esa carpeta no es un repositorio git', message: 'Te ayudo a inicializarla.' });
        const sep = dir.includes('\\') ? '\\' : '/';
        setInitDir(dir.split(sep).slice(0, -1).join(sep));
        setWizard('init');
      } else reportError(e, 'No se pudo abrir');
    }
  };

  const list = (recents ?? []).filter((r) => !filter || `${r.name} ${r.path}`.toLowerCase().includes(filter.toLowerCase()));

  return (
    <div className="projects">
      <h1>Proyectos</h1>
      <div className="hero-actions">
        <button className="hero-action" onClick={open}>
          <span className="icon">📂</span>
          <span>
            <strong>Abrir repositorio</strong>
            <div className="muted">Una carpeta que ya usa git</div>
          </span>
        </button>
        <button className="hero-action" onClick={() => setWizard('clone')}>
          <span className="icon">⬇️</span>
          <span>
            <strong>Clonar</strong>
            <div className="muted">Desde GitHub, GitLab o cualquier URL</div>
          </span>
        </button>
        <button
          className="hero-action"
          onClick={() => {
            setInitDir(undefined);
            setWizard('init');
          }}
        >
          <span className="icon">✨</span>
          <span>
            <strong>Crear nuevo</strong>
            <div className="muted">Inicializa un repositorio paso a paso</div>
          </span>
        </button>
      </div>
      <div className="row" style={{ marginBottom: 12 }}>
        <h3 style={{ margin: 0 }} className="grow">
          Recientes
        </h3>
        <input className="input" style={{ width: 260 }} placeholder="Buscar proyecto…" value={filter} onChange={(e) => setFilter(e.target.value)} />
      </div>
      {list.length === 0 ? (
        <Empty icon="🗂" title={recents?.length ? 'Ningún proyecto coincide' : 'Aún no hay proyectos'}>
          <span>Abre, clona o crea un repositorio para empezar.</span>
        </Empty>
      ) : (
        <div className="cards">
          {list.map((r) => (
            <ProjectCard key={r.path} repo={r} onChanged={reload} />
          ))}
        </div>
      )}
      {wizard === 'init' && (
        <InitWizard
          initialDir={initDir}
          onClose={() => {
            setWizard(null);
            reload();
          }}
        />
      )}
      {wizard === 'clone' && (
        <CloneWizard
          onClose={() => {
            setWizard(null);
            reload();
          }}
        />
      )}
    </div>
  );
}
