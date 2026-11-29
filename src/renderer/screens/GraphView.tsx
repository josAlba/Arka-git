import { useCallback, useEffect, useRef, useState } from 'react';
import type { CommitDetailDto, GraphRowDto, HistoryFilterDto } from '@shared/contract';
import { api } from '../lib/api';
import { reportError, useApp } from '../lib/store';
import { useAsync } from '../lib/use-async';
import { formatDate } from '../lib/format';
import { CommitGraph } from '../components/CommitGraph';
import { DiffView } from '../components/DiffView';
import { Avatar, Empty, StatusIcon } from '../components/ui';

const PAGE = 400;

/** Barra de filtros (F-02.2): los campos se aplican con Enter o al salir. */
function FilterBar({ repo, filter, chips }: { repo: string; filter: HistoryFilterDto; chips: { key: keyof HistoryFilterDto; label: string }[] }) {
  const setFilter = useApp((s) => s.setFilter);
  const [draft, setDraft] = useState(filter);
  const { data: authors } = useAsync(() => api.query('vc.authors', { repo }), [repo]);
  const { data: branches } = useAsync(() => api.query('vc.branches', { repo }), [repo]);
  useEffect(() => setDraft(filter), [filter]);
  const apply = (next: HistoryFilterDto = draft) => setFilter(repo, next);
  const input = (key: keyof HistoryFilterDto, placeholder: string, width = 150, type = 'text') => (
    <input
      className="input"
      style={{ width }}
      type={type}
      placeholder={placeholder}
      value={(draft[key] as string) ?? ''}
      onChange={(e) => setDraft({ ...draft, [key]: e.target.value })}
      onKeyDown={(e) => e.key === 'Enter' && apply()}
      onBlur={() => apply()}
      aria-label={placeholder}
    />
  );
  const remove = (key: keyof HistoryFilterDto) => {
    const next = { ...filter };
    delete next[key];
    apply(next);
  };
  return (
    <div className="filterbar">
      <span className="muted">🔎</span>
      {input('text', 'Mensaje…', 160)}
      <input
        className="input"
        style={{ width: 190 }}
        list={`authors-${repo}`}
        placeholder="Autor o email…"
        value={draft.author ?? ''}
        onChange={(e) => setDraft({ ...draft, author: e.target.value })}
        onKeyDown={(e) => e.key === 'Enter' && apply()}
        onBlur={() => apply()}
        aria-label="Autor o email"
      />
      <datalist id={`authors-${repo}`}>
        {authors?.map((a) => (
          <option key={a.email} value={a.email}>
            {a.name} ({a.commits})
          </option>
        ))}
      </datalist>
      <select className="input" style={{ width: 150 }} value={draft.branches?.[0] ?? ''} onChange={(e) => apply({ ...draft, branches: e.target.value ? [e.target.value] : [] })} aria-label="Rama">
        <option value="">Todas las ramas</option>
        {branches?.local.map((b) => (
          <option key={b.name} value={b.shortName}>
            💻 {b.shortName}
          </option>
        ))}
        {branches?.remote.map((b) => (
          <option key={b.name} value={b.shortName}>
            ☁️ {b.shortName}
          </option>
        ))}
      </select>
      {input('since', 'Desde', 130, 'date')}
      {input('until', 'Hasta', 130, 'date')}
      {input('path', 'Ruta de archivo…', 150)}
      <select className="input" style={{ width: 120 }} value={draft.merges ?? 'all'} onChange={(e) => apply({ ...draft, merges: e.target.value as HistoryFilterDto['merges'] })} aria-label="Merges">
        <option value="all">Con merges</option>
        <option value="exclude">Sin merges</option>
        <option value="only">Solo merges</option>
      </select>
      {chips.length > 0 && (
        <div className="row" style={{ flexBasis: '100%', flexWrap: 'wrap' }}>
          {chips.map((c) => (
            <span key={c.key} className="chip">
              {c.label}
              <button aria-label={`Quitar filtro ${c.label}`} onClick={() => remove(c.key)}>
                ✕
              </button>
            </span>
          ))}
          <button className="btn ghost sm" onClick={() => apply({})}>
            Limpiar filtros
          </button>
        </div>
      )}
    </div>
  );
}

function CommitDetail({ repo, hash }: { repo: string; hash: string }) {
  const [detail, setDetail] = useState<CommitDetailDto | null>(null);
  const [file, setFile] = useState<string | null>(null);
  const [diff, setDiff] = useState<string | null>(null);
  const selectCommit = useApp((s) => s.selectCommit);
  useEffect(() => {
    setDetail(null);
    setFile(null);
    setDiff(null);
    api.query('vc.commit', { repo, hash }).then(setDetail, reportError);
  }, [repo, hash]);
  useEffect(() => {
    if (!file) return;
    api.query('vc.commitFileDiff', { repo, hash, path: file }).then(setDiff, reportError);
  }, [repo, hash, file]);
  if (!detail) return <aside className="detail"><Empty icon="⏳" title="Cargando…" /></aside>;
  const adds = detail.files.reduce((a, f) => a + f.additions, 0);
  const dels = detail.files.reduce((a, f) => a + f.deletions, 0);
  return (
    <aside className="detail" aria-label="Detalle del commit">
      <section>
        <div style={{ fontSize: 15, fontWeight: 600, marginBottom: 6 }}>{detail.summary}</div>
        {detail.body && <pre style={{ whiteSpace: 'pre-wrap', margin: '0 0 8px', fontFamily: 'inherit', color: 'var(--fg-1)' }}>{detail.body}</pre>}
        <div className="row">
          <Avatar name={detail.authorName} email={detail.authorEmail} size={28} />
          <div className="col" style={{ gap: 0 }}>
            <strong>{detail.authorName}</strong>
            <span className="muted" style={{ fontSize: 12 }}>
              {detail.authorEmail} · {formatDate(detail.authorDate)}
            </span>
          </div>
        </div>
        <div className="row" style={{ marginTop: 10, flexWrap: 'wrap' }}>
          <button className="btn sm mono" title="Copiar hash" onClick={() => navigator.clipboard.writeText(detail.hash)}>
            {detail.hash.slice(0, 10)} ⧉
          </button>
          {detail.parents.map((p) => (
            <button key={p} className="btn ghost sm mono" title="Ir al commit padre" onClick={() => selectCommit(repo, p)}>
              ↳ {p.slice(0, 7)}
            </button>
          ))}
        </div>
      </section>
      <section>
        <div className="row" style={{ marginBottom: 6 }}>
          <strong className="grow">{detail.files.length} archivos</strong>
          <span style={{ color: 'var(--ok)' }}>+{adds}</span>
          <span style={{ color: 'var(--danger)' }}>−{dels}</span>
        </div>
        {detail.files.map((f) => (
          <div key={f.path} className={`file-row ${file === f.path ? 'selected' : ''}`} onClick={() => setFile(f.path)}>
            <StatusIcon status={f.status} />
            <span className="grow ellipsis mono" style={{ fontSize: 12 }} title={f.originalPath ? `${f.originalPath} → ${f.path}` : f.path}>
              {f.path}
            </span>
            <span style={{ color: 'var(--ok)', fontSize: 11 }}>+{f.additions}</span>
            <span style={{ color: 'var(--danger)', fontSize: 11 }}>−{f.deletions}</span>
          </div>
        ))}
      </section>
      {file && <DiffView diff={diff} loading={diff === null} />}
    </aside>
  );
}

export function GraphView({ repo }: { repo: string }) {
  const state = useApp((s) => s.repos[repo]!);
  const selectCommit = useApp((s) => s.selectCommit);
  const [rows, setRows] = useState<GraphRowDto[]>([]);
  const [chips, setChips] = useState<{ key: keyof HistoryFilterDto; label: string }[]>([]);
  const [hasMore, setHasMore] = useState(false);
  const [loading, setLoading] = useState(true);
  const loadingMore = useRef(false);

  const load = useCallback(
    async (skip: number) => {
      try {
        const page = await api.query('vc.history', { repo, filter: state.filter, skip: 0, limit: skip + PAGE });
        setRows(page.rows);
        setChips(page.chips);
        setHasMore(page.hasMore);
      } catch (e) {
        reportError(e, 'No se pudo cargar el historial');
      } finally {
        setLoading(false);
        loadingMore.current = false;
      }
    },
    [repo, state.filter],
  );

  useEffect(() => {
    setLoading(true);
    void load(0);
  }, [load, state.tick]);

  return (
    <div className="row" style={{ flex: 1, minWidth: 0, alignItems: 'stretch', gap: 0 }}>
      <div className="graph-wrap">
        <FilterBar repo={repo} filter={state.filter} chips={chips} />
        <div className="row muted" style={{ padding: '4px 12px', fontSize: 11, gap: 14 }}>
          <span>💻 local</span>
          <span>☁️ remoto</span>
          <span>💻☁️ sincronizado</span>
          <span style={{ color: 'var(--accent)' }}>◌ sin subir</span>
          <span style={{ color: 'var(--warn)' }}>↓ en remoto, sin bajar</span>
          <span className="grow" />
          <span>{rows.length} commits{hasMore ? '+' : ''}</span>
        </div>
        {loading ? (
          <Empty icon="⏳" title="Cargando historial…" />
        ) : rows.length === 0 ? (
          <Empty icon="🌱" title={chips.length ? 'Ningún commit coincide con los filtros' : 'Este repositorio aún no tiene commits'} />
        ) : (
          <CommitGraph
            rows={rows}
            selected={state.selectedCommit}
            onSelect={(h) => selectCommit(repo, h)}
            onEndReached={() => {
              if (hasMore && !loadingMore.current) {
                loadingMore.current = true;
                void load(rows.length);
              }
            }}
          />
        )}
      </div>
      {state.selectedCommit && <CommitDetail repo={repo} hash={state.selectedCommit} />}
    </div>
  );
}
