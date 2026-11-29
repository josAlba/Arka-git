/** Mapa de actividad ("cuadraditos"). Trabaja con días ISO (YYYY-MM-DD) ya en la zona horaria del usuario. */
export interface ActivityCell {
  date: string;
  count: number;
  level: 0 | 1 | 2 | 3 | 4;
  inRange: boolean;
}

export interface ActivityCalendar {
  weeks: ActivityCell[][];
  total: number;
  max: number;
  busiestDay: { date: string; count: number } | null;
  streaks: { current: number; longest: number };
}

const DAY_MS = 86_400_000;

export function toDay(d: Date): string {
  return d.toISOString().slice(0, 10);
}

export function addDays(day: string, n: number): string {
  return toDay(new Date(Date.parse(`${day}T00:00:00Z`) + n * DAY_MS));
}

function weekday(day: string): number {
  return new Date(`${day}T00:00:00Z`).getUTCDay();
}

export function buildActivityCalendar(commitDays: string[], opts: { end: string; weeks: number }): ActivityCalendar {
  const start = addDays(opts.end, -weekday(opts.end) - (opts.weeks - 1) * 7);
  const counts = new Map<string, number>();
  for (const d of commitDays) {
    if (d >= start && d <= opts.end) counts.set(d, (counts.get(d) ?? 0) + 1);
  }
  const max = Math.max(0, ...counts.values());
  let busiestDay: ActivityCalendar['busiestDay'] = null;
  for (const [date, count] of counts) {
    if (!busiestDay || count > busiestDay.count || (count === busiestDay.count && date < busiestDay.date)) busiestDay = { date, count };
  }

  const weeks: ActivityCell[][] = [];
  for (let w = 0; w < opts.weeks; w++) {
    const week: ActivityCell[] = [];
    for (let d = 0; d < 7; d++) {
      const date = addDays(start, w * 7 + d);
      const count = counts.get(date) ?? 0;
      week.push({ date, count, level: level(count, max), inRange: date <= opts.end });
    }
    weeks.push(week);
  }

  const total = [...counts.values()].reduce((a, b) => a + b, 0);
  return { weeks, total, max, busiestDay, streaks: computeStreaks([...counts.keys()], opts.end) };
}

function level(count: number, max: number): ActivityCell['level'] {
  if (count === 0 || max === 0) return 0;
  return Math.min(4, Math.max(1, Math.ceil((4 * count) / max))) as ActivityCell['level'];
}

export function computeStreaks(days: string[], today: string): { current: number; longest: number } {
  const set = new Set(days);
  let longest = 0;
  for (const d of set) {
    if (set.has(addDays(d, -1))) continue; // no es inicio de racha
    let len = 1;
    while (set.has(addDays(d, len))) len++;
    longest = Math.max(longest, len);
  }
  let cursor = set.has(today) ? today : set.has(addDays(today, -1)) ? addDays(today, -1) : null;
  let current = 0;
  while (cursor && set.has(cursor)) {
    current++;
    cursor = addDays(cursor, -1);
  }
  return { current, longest };
}
