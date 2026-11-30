import { useEffect, useMemo, useRef, useState } from 'react';
import type { GraphRowDto, RefLabelDto } from '@shared/contract';
import { laneColor, relativeTime } from '../lib/format';
import { Avatar } from './ui';

const ROW = 30;
const LANE = 16;
const PAD = 12;
const OVERSCAN = 12;

const x = (lane: number) => PAD + lane * LANE;

function RefChip({ r, color }: { r: RefLabelDto; color: string }) {
  if (r.kind === 'tag') return <span className="ref tag" title="Etiqueta">🏷 {r.name}</span>;
  if (r.kind === 'head') return <span className="ref" style={{ color: 'var(--fg-1)' }}>HEAD</span>;
  const icon = r.location === 'both' ? '💻☁️' : r.location === 'remote' ? '☁️' : '💻';
  const title = r.location === 'both' ? 'Local y remoto sincronizados' : r.location === 'remote' ? 'Solo en el remoto' : 'Solo local';
  return (
    <span className={`ref ${r.isCurrent ? 'current' : ''}`} style={{ color, borderColor: color }} title={title}>
      {icon} {r.name}
    </span>
  );
}

/** Grafo virtualizado (F-02.1): una capa SVG para el tramo visible + filas HTML. */
export function CommitGraph(props: {
  rows: GraphRowDto[];
  selected: string | null;
  onSelect: (hash: string) => void;
  onEndReached?: () => void;
}) {
  const scroller = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [height, setHeight] = useState(600);

  useEffect(() => {
    const el = scroller.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setHeight(el.clientHeight));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const graphWidth = useMemo(() => PAD * 2 + Math.max(1, ...props.rows.map((r) => r.width)) * LANE, [props.rows]);
  const first = Math.max(0, Math.floor(scrollTop / ROW) - OVERSCAN);
  const last = Math.min(props.rows.length, Math.ceil((scrollTop + height) / ROW) + OVERSCAN);
  const visible = props.rows.slice(first, last);

  const onScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const el = e.currentTarget;
    setScrollTop(el.scrollTop);
    if (el.scrollTop + el.clientHeight > el.scrollHeight - ROW * 20) props.onEndReached?.();
  };

  const onKey = (e: React.KeyboardEvent) => {
    const idx = props.rows.findIndex((r) => r.hash === props.selected);
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      const next = props.rows[Math.min(props.rows.length - 1, Math.max(0, idx + (e.key === 'ArrowDown' ? 1 : -1)))];
      if (next) {
        props.onSelect(next.hash);
        const el = scroller.current!;
        const top = props.rows.indexOf(next) * ROW;
        if (top < el.scrollTop) el.scrollTop = top;
        else if (top + ROW > el.scrollTop + el.clientHeight) el.scrollTop = top + ROW - el.clientHeight;
      }
    }
  };

  return (
    <div className="graph-scroll" ref={scroller} onScroll={onScroll} tabIndex={0} onKeyDown={onKey} role="list" aria-label="Historial de commits">
      <div style={{ height: props.rows.length * ROW, position: 'relative' }}>
        <svg width={graphWidth} height={(last - first + 1) * ROW} style={{ position: 'absolute', top: first * ROW, left: 0, pointerEvents: 'none', zIndex: 1 }} aria-hidden>
          {visible.map((r, i) => {
            const y1 = i * ROW + ROW / 2;
            const y2 = y1 + ROW;
            return r.edges.map((e, k) => {
              const color = laneColor(e.kind === 'merge' ? e.to : e.from);
              const d = e.from === e.to ? `M${x(e.from)} ${y1} L${x(e.to)} ${y2}` : `M${x(e.from)} ${y1} C${x(e.from)} ${y1 + ROW * 0.6}, ${x(e.to)} ${y2 - ROW * 0.6}, ${x(e.to)} ${y2}`;
              return <path key={`${r.hash}-${k}`} d={d} stroke={color} strokeWidth={2} fill="none" opacity={r.remoteOnly ? 0.5 : 1} />;
            });
          })}
          {first > 0 &&
            props.rows[first - 1]!.edges.map((e, k) => {
              const y2 = ROW / 2;
              const y1 = y2 - ROW;
              const d = e.from === e.to ? `M${x(e.from)} ${y1} L${x(e.to)} ${y2}` : `M${x(e.from)} ${y1} C${x(e.from)} ${y1 + ROW * 0.6}, ${x(e.to)} ${y2 - ROW * 0.6}, ${x(e.to)} ${y2}`;
              return <path key={`prev-${k}`} d={d} stroke={laneColor(e.kind === 'merge' ? e.to : e.from)} strokeWidth={2} fill="none" />;
            })}
          {visible.map((r, i) => {
            const cy = i * ROW + ROW / 2;
            const color = laneColor(r.color);
            const isMerge = r.parents.length > 1;
            return r.unpushed ? (
              <circle key={r.hash} cx={x(r.lane)} cy={cy} r={6} fill="var(--bg-0)" stroke={color} strokeWidth={2.5} strokeDasharray="3 2" />
            ) : (
              <circle key={r.hash} cx={x(r.lane)} cy={cy} r={isMerge ? 4 : 6} fill={color} stroke="var(--bg-0)" strokeWidth={2} opacity={r.remoteOnly ? 0.55 : 1} />
            );
          })}
        </svg>
        {visible.map((r, i) => (
          <div
            key={r.hash}
            role="listitem"
            className={`graph-row ${props.selected === r.hash ? 'selected' : ''} ${r.remoteOnly ? 'remote-only' : ''}`}
            style={{ top: (first + i) * ROW, paddingLeft: graphWidth }}
            onClick={() => props.onSelect(r.hash)}
          >
            <span className="summary ellipsis">
              {r.unpushed && <span className="pill-unpushed" title="Commit local que aún no está en el remoto">↑ sin subir</span>}
              {r.remoteOnly && <span className="pill-remote" title="Commit del remoto que aún no tienes en local">↓ en remoto</span>}
              {r.refs.map((ref) => (
                <RefChip key={ref.kind + ref.name} r={ref} color={laneColor(r.color)} />
              ))}
              {r.summary}
            </span>
            <Avatar name={r.authorName} email={r.authorEmail} />
            <span className="meta ellipsis author-name" style={{ width: 120 }}>
              {r.authorName}
            </span>
            <span className="meta" style={{ width: 96, textAlign: 'right' }} title={new Date(r.date).toLocaleString()}>
              {relativeTime(r.date)}
            </span>
            <span className="meta mono hash" style={{ width: 60 }}>
              {r.shortHash}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
