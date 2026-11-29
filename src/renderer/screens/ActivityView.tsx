import { useState } from 'react';
import { api } from '../lib/api';
import { useApp } from '../lib/store';
import { useAsync } from '../lib/use-async';
import { formatDay } from '../lib/format';
import { Heatmap, HeatLegend } from '../components/Heatmap';
import { Avatar, Empty } from '../components/ui';

/** F-03 Mapa de actividad + clic en un día → filtra el grafo. */
export function ActivityView({ repo }: { repo: string }) {
  const [author, setAuthor] = useState('');
  const tick = useApp((s) => s.repos[repo]!.tick);
  const { data, loading } = useAsync(() => api.query('insights.activity', { repo, author: author || undefined }), [repo, author, tick]);
  const { data: authors } = useAsync(() => api.query('vc.authors', { repo }), [repo]);
  const { setFilter, setView } = useApp();

  const openDay = (day: string) => {
    setFilter(repo, { since: day, until: day, author: author || undefined });
    setView(repo, 'graph');
  };

  if (loading && !data) return <Empty icon="⏳" title="Calculando actividad…" />;
  if (!data) return null;
  return (
    <div className="activity">
      <div className="row">
        <h2 style={{ margin: 0 }} className="grow">
          {data.total} commits en el último año
        </h2>
        <select className="input" style={{ width: 260 }} value={author} onChange={(e) => setAuthor(e.target.value)} aria-label="Filtrar por autor">
          <option value="">Todos los autores</option>
          {authors?.map((a) => (
            <option key={a.email} value={a.email}>
              {a.name} — {a.email}
            </option>
          ))}
        </select>
      </div>
      <div className="stats">
        <div className="stat">
          <div className="v">{data.total}</div>
          <div className="l">commits</div>
        </div>
        <div className="stat">
          <div className="v">🔥 {data.streaks.current}</div>
          <div className="l">días de racha actual</div>
        </div>
        <div className="stat">
          <div className="v">{data.streaks.longest}</div>
          <div className="l">racha más larga</div>
        </div>
        <div className="stat">
          <div className="v">{data.busiestDay?.count ?? 0}</div>
          <div className="l">{data.busiestDay ? `día más activo (${formatDay(data.busiestDay.date)})` : 'día más activo'}</div>
        </div>
      </div>
      <div style={{ overflowX: 'auto', padding: 16, border: '1px solid var(--border)', borderRadius: 12, background: 'var(--bg-1)' }}>
        <Heatmap weeks={data.weeks} onDay={openDay} />
        <div className="row" style={{ justifyContent: 'space-between', marginTop: 8 }}>
          <span className="muted" style={{ fontSize: 12 }}>
            Haz clic en un día para ver sus commits en el historial
          </span>
          <HeatLegend />
        </div>
      </div>
      {data.topAuthors.length > 0 && (
        <>
          <h3>Autores más activos</h3>
          <div className="col">
            {data.topAuthors.map((a) => (
              <div key={a.email} className="row">
                <Avatar name={a.name} email={a.email} size={26} />
                <strong>{a.name}</strong>
                <span className="muted">{a.email}</span>
                <div className="grow bar" style={{ maxWidth: 300 }}>
                  <div style={{ width: `${(a.commits / data.topAuthors[0]!.commits) * 100}%`, background: 'var(--heat-3)' }} />
                </div>
                <span>{a.commits}</span>
              </div>
            ))}
          </div>
        </>
      )}
    </div>
  );
}
