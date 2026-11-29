import type { ActivityCellDto } from '@shared/contract';
import { formatDay } from '../lib/format';

const CELL = 12;
const GAP = 3;
const MONTHS = ['ene', 'feb', 'mar', 'abr', 'may', 'jun', 'jul', 'ago', 'sep', 'oct', 'nov', 'dic'];
const DAYS = ['', 'lun', '', 'mié', '', 'vie', ''];

/** Mapa de actividad estilo "cuadraditos" (F-03). */
export function Heatmap({ weeks, onDay }: { weeks: ActivityCellDto[][]; onDay?: (day: string) => void }) {
  const left = 28;
  const top = 18;
  const width = left + weeks.length * (CELL + GAP);
  const height = top + 7 * (CELL + GAP);
  let lastMonth = -1;
  return (
    <svg width={width} height={height} role="img" aria-label="Mapa de actividad de commits">
      {weeks.map((w, x) => {
        const m = new Date(`${w[0]!.date}T12:00:00`).getMonth();
        const label = m !== lastMonth && new Date(`${w[0]!.date}T12:00:00`).getDate() <= 7 ? MONTHS[m] : null;
        if (label) lastMonth = m;
        return label ? (
          <text key={`m${x}`} x={left + x * (CELL + GAP)} y={11} fontSize={10} fill="var(--fg-2)">
            {label}
          </text>
        ) : null;
      })}
      {DAYS.map((d, y) => (
        <text key={`d${y}`} x={0} y={top + y * (CELL + GAP) + 10} fontSize={9} fill="var(--fg-2)">
          {d}
        </text>
      ))}
      {weeks.map((w, x) =>
        w.map((c, y) =>
          c.inRange ? (
            <rect
              key={c.date}
              className="heat-cell"
              x={left + x * (CELL + GAP)}
              y={top + y * (CELL + GAP)}
              width={CELL}
              height={CELL}
              rx={3}
              fill={`var(--heat-${c.level})`}
              onClick={() => c.count > 0 && onDay?.(c.date)}
            >
              <title>{`${c.count} ${c.count === 1 ? 'commit' : 'commits'} el ${formatDay(c.date)}`}</title>
            </rect>
          ) : null,
        ),
      )}
    </svg>
  );
}

export function HeatLegend() {
  return (
    <div className="row muted" style={{ fontSize: 11, gap: 4 }}>
      Menos
      {[0, 1, 2, 3, 4].map((l) => (
        <span key={l} style={{ width: 11, height: 11, borderRadius: 3, background: `var(--heat-${l})`, display: 'inline-block' }} />
      ))}
      Más
    </div>
  );
}

/** Mini mapa de 12 semanas para las tarjetas de proyecto (F-19.1). */
export function MiniHeat({ days }: { days: number[] }) {
  const max = Math.max(1, ...days);
  return (
    <div className="mini-heat" aria-label="Actividad de las últimas 12 semanas">
      {days.map((c, i) => (
        <span key={i} title={`${c} commits`} style={{ background: `var(--heat-${c === 0 ? 0 : Math.min(4, Math.ceil((4 * c) / max))})` }} />
      ))}
    </div>
  );
}
