import { HistoryFilter } from './history-filter';

describe('F-02.2 HistoryFilter', () => {
  it('vacío por defecto', () => {
    const f = HistoryFilter.create({});
    expect(f.ok && f.value.isEmpty).toBe(true);
  });
  it('rechaza since > until', () => {
    const r = HistoryFilter.create({ since: '2026-05-02', until: '2026-05-01' });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('filter.invalid-range');
  });
  it('rechaza fechas mal formadas', () => {
    expect(HistoryFilter.create({ since: '02/05/2026' }).ok).toBe(false);
  });
  it('genera chips eliminables', () => {
    const r = HistoryFilter.create({ author: 'ana@x.com', text: 'login', branches: ['main'], merges: 'exclude' });
    expect(r.ok && r.value.chips()).toEqual([
      { key: 'text', label: 'Mensaje: login' },
      { key: 'author', label: 'Autor: ana@x.com' },
      { key: 'branches', label: 'Rama: main' },
      { key: 'merges', label: 'Sin merges' },
    ]);
  });
  it('withDay fija since y until a ese día (clic en el heatmap)', () => {
    const r = HistoryFilter.create({ author: 'ana' });
    const d = r.ok && r.value.withDay('2026-03-12');
    expect(d && d.toJSON()).toMatchObject({ author: 'ana', since: '2026-03-12', until: '2026-03-12' });
  });
  it('without quita un criterio', () => {
    const r = HistoryFilter.create({ author: 'ana', text: 'x' });
    expect(r.ok && r.value.without('author').toJSON()).toEqual({ text: 'x', branches: [], merges: 'all' });
  });
  it('ignora strings vacíos', () => {
    const r = HistoryFilter.create({ author: '  ', text: '' });
    expect(r.ok && r.value.isEmpty).toBe(true);
  });
});
