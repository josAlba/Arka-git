import { useMemo } from 'react';
import { parseUnifiedDiff } from '../lib/diff';
import { Empty } from './ui';

export function DiffView({ diff, loading }: { diff: string | null; loading?: boolean }) {
  const lines = useMemo(() => parseUnifiedDiff(diff ?? ''), [diff]);
  if (loading) return <Empty icon="⏳" title="Cargando diff…" />;
  if (!diff) return <Empty icon="📄" title="Selecciona un archivo para ver sus cambios" />;
  if (!lines.some((l) => l.kind !== 'meta')) return <Empty icon="🗂" title="Sin cambios de texto (binario o modo)" />;
  return (
    <div className="diff" role="table" aria-label="Diferencias">
      {lines.map((l, i) => (
        <div key={i} className={`ln ${l.kind}`}>
          <span className="no">{l.oldNo ?? ''}</span>
          <span className="no">{l.newNo ?? ''}</span>
          <span>{l.kind === 'add' ? '+ ' : l.kind === 'del' ? '- ' : l.kind === 'ctx' ? '  ' : ''}{l.text}</span>
        </div>
      ))}
    </div>
  );
}
