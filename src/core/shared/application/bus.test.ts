import { InMemoryBus } from './bus';
import { Result } from '../domain/result';

type Map = {
  'math.double': { payload: { n: number }; result: number };
  'math.stream': { payload: { parts: string[] }; result: string };
};

describe('InMemoryBus (CQRS)', () => {
  it('despacha al handler registrado', async () => {
    const bus = new InMemoryBus<Map>('query');
    bus.register('math.double', { handle: async ({ n }) => Result.ok(n * 2) });
    expect(await bus.dispatch('math.double', { n: 4 })).toEqual(Result.ok(8));
  });

  it('falla con bus.no-handler si no hay handler', async () => {
    const bus = new InMemoryBus<Map>('command');
    const r = await bus.dispatch('math.double', { n: 1 });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('bus.no-handler');
  });

  it('impide registrar dos handlers para el mismo mensaje', () => {
    const bus = new InMemoryBus<Map>('query');
    const h = { handle: async () => Result.ok(1) };
    bus.register('math.double', h);
    expect(() => bus.register('math.double', h)).toThrow();
  });

  it('convierte excepciones inesperadas en Result.fail', async () => {
    const bus = new InMemoryBus<Map>('query');
    bus.register('math.double', {
      handle: async () => {
        throw new Error('boom');
      },
    });
    const r = await bus.dispatch('math.double', { n: 1 });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('unexpected');
  });

  it('pasa el sink de streaming al handler', async () => {
    const bus = new InMemoryBus<Map>('query');
    bus.register('math.stream', {
      handle: async ({ parts }, ctx) => {
        parts.forEach((p) => ctx.sink?.(p));
        return Result.ok(parts.join(''));
      },
    });
    const chunks: string[] = [];
    const r = await bus.dispatch('math.stream', { parts: ['a', 'b'] }, { sink: (c) => chunks.push(c) });
    expect(chunks).toEqual(['a', 'b']);
    expect(r).toEqual(Result.ok('ab'));
  });

  it('notifica a los middlewares de cada despacho', async () => {
    const seen: string[] = [];
    const bus = new InMemoryBus<Map>('query', [
      { after: (type, _p, r) => seen.push(`${type}:${r.ok}`) },
    ]);
    bus.register('math.double', { handle: async ({ n }) => Result.ok(n) });
    await bus.dispatch('math.double', { n: 1 });
    expect(seen).toEqual(['math.double:true']);
  });

  it('knows indica si un tipo está registrado', () => {
    const bus = new InMemoryBus<Map>('query');
    bus.register('math.double', { handle: async ({ n }) => Result.ok(n) });
    expect(bus.knows('math.double')).toBe(true);
    expect(bus.knows('nope')).toBe(false);
  });
});
