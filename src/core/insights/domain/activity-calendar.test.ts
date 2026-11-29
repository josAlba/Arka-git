import { buildActivityCalendar, computeStreaks } from './activity-calendar';

describe('F-03 ActivityCalendar', () => {
  const end = '2026-11-29'; // domingo

  it('genera 53 semanas x 7 días terminando en la semana de rangeEnd', () => {
    const cal = buildActivityCalendar([], { end, weeks: 53 });
    expect(cal.weeks).toHaveLength(53);
    expect(cal.weeks.every((w) => w.length === 7)).toBe(true);
    const last = cal.weeks.at(-1)!;
    expect(last[0]!.date).toBe('2026-11-29'); // las columnas empiezan en domingo
    expect(last[1]!.inRange).toBe(false); // días futuros fuera de rango
  });

  it('calcula niveles 0..4 respecto al máximo', () => {
    const days = [
      ...Array(1).fill('2026-11-02'),
      ...Array(4).fill('2026-11-03'),
      ...Array(10).fill('2026-11-04'),
    ];
    const cal = buildActivityCalendar(days, { end, weeks: 5 });
    const byDate = new Map(cal.weeks.flat().map((c) => [c.date, c]));
    expect(byDate.get('2026-11-01')!.level).toBe(0);
    expect(byDate.get('2026-11-02')!.level).toBe(1);
    expect(byDate.get('2026-11-03')!.level).toBe(2);
    expect(byDate.get('2026-11-04')!.level).toBe(4);
    expect(cal.total).toBe(15);
    expect(cal.max).toBe(10);
  });

  it('ignora commits fuera del rango', () => {
    const cal = buildActivityCalendar(['2020-01-01', '2026-11-28'], { end, weeks: 2 });
    expect(cal.total).toBe(1);
  });

  it('calcula racha actual y más larga', () => {
    expect(
      computeStreaks(['2026-11-29', '2026-11-28', '2026-11-27', '2026-11-20', '2026-11-19'], '2026-11-29'),
    ).toEqual({ current: 3, longest: 3 });
    expect(computeStreaks(['2026-11-28'], '2026-11-29')).toEqual({ current: 1, longest: 1 }); // ayer cuenta
    expect(computeStreaks(['2026-11-20', '2026-11-21', '2026-11-22', '2026-11-23'], '2026-11-29')).toEqual({ current: 0, longest: 4 });
    expect(computeStreaks([], '2026-11-29')).toEqual({ current: 0, longest: 0 });
  });

  it('cuenta el día más activo', () => {
    const cal = buildActivityCalendar(['2026-11-03', '2026-11-03', '2026-11-04'], { end, weeks: 5 });
    expect(cal.busiestDay).toEqual({ date: '2026-11-03', count: 2 });
  });
});
