import { layoutGraph, type GraphCommitInput } from './graph-layout';

const c = (hash: string, ...parents: string[]): GraphCommitInput => ({ hash, parents });

describe('F-02.1 GraphLayout (carriles)', () => {
  it('historia lineal en un único carril', () => {
    const rows = layoutGraph([c('c', 'b'), c('b', 'a'), c('a')]);
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 0]);
    expect(rows[0]!.edges).toEqual([{ from: 0, to: 0, kind: 'straight' }]);
    expect(rows[2]!.edges).toEqual([]);
  });

  it('una rama y su merge usan dos carriles', () => {
    //  m (merge de f en main)
    //  |\
    //  b f
    //  |/
    //  a
    const rows = layoutGraph([c('m', 'b', 'f'), c('b', 'a'), c('f', 'a'), c('a')]);
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 1, 0]);
    expect(rows[0]!.edges).toEqual(
      expect.arrayContaining([
        { from: 0, to: 0, kind: 'straight' },
        { from: 0, to: 1, kind: 'merge' },
      ]),
    );
    // f converge en a (carril 0)
    expect(rows[2]!.edges).toContainEqual({ from: 1, to: 0, kind: 'fork' });
    expect(rows[3]!.lanesBefore).toBe(2); // ambos carriles esperan a 'a'
  });

  it('la línea principal sigue en el carril 0 tras integrar una rama', () => {
    // p → M(merge de fix + t) → t → l → fix → base
    const rows = layoutGraph([c('p', 'M'), c('M', 'fix', 't'), c('t', 'l'), c('l', 'base'), c('fix', 'base'), c('base')]);
    expect(rows.map((r) => r.lane)).toEqual([0, 0, 1, 1, 0, 0]);
    expect(rows[4]!.edges).toContainEqual({ from: 1, to: 0, kind: 'fork' });
  });

  it('dos cabezas independientes ocupan carriles distintos', () => {
    const rows = layoutGraph([c('x', 'a'), c('y', 'a'), c('a')]);
    expect(rows[0]!.lane).toBe(0);
    expect(rows[1]!.lane).toBe(1);
    expect(rows[2]!.lane).toBe(0);
  });

  it('el color depende del carril y es estable (paleta de 8)', () => {
    const rows = layoutGraph([c('m', 'b', 'f'), c('b', 'a'), c('f', 'a'), c('a')]);
    expect(rows[0]!.color).toBe(0);
    expect(rows[2]!.color).toBe(1);
  });

  it('padres fuera de la página mantienen el carril abierto', () => {
    const rows = layoutGraph([c('b', 'a')]);
    expect(rows[0]!.edges).toEqual([{ from: 0, to: 0, kind: 'straight' }]);
  });

  it('carriles pasantes se dibujan como rectas', () => {
    // x y z: x->a, y->a ; la fila de y tiene el carril 0 pasando
    const rows = layoutGraph([c('x', 'a'), c('y', 'a'), c('a')]);
    expect(rows[1]!.edges).toContainEqual({ from: 0, to: 0, kind: 'straight' });
  });
});
