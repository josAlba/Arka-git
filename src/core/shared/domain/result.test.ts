import { Result } from './result';
import { DomainError } from './domain-error';

describe('Result', () => {
  it('ok envuelve un valor', () => {
    const r = Result.ok(42);
    expect(r.ok).toBe(true);
    expect(r.ok && r.value).toBe(42);
  });

  it('fail envuelve un DomainError', () => {
    const r = Result.fail(new DomainError('x.y', 'msg'));
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('x.y');
  });

  it('map transforma solo valores correctos', () => {
    expect(Result.map(Result.ok(2), (n) => n * 2)).toEqual(Result.ok(4));
    const failed = Result.fail<number>(new DomainError('e', 'e'));
    expect(Result.map(failed, (n) => n * 2)).toBe(failed);
  });

  it('combine devuelve el primer error', () => {
    const e = new DomainError('first', 'f');
    const r = Result.combine([Result.ok(1), Result.fail(e), Result.fail(new DomainError('second', 's'))]);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error).toBe(e);
  });

  it('combine junta valores si todos son correctos', () => {
    expect(Result.combine([Result.ok(1), Result.ok(2)])).toEqual(Result.ok([1, 2]));
  });

  it('DomainError se serializa a un objeto plano', () => {
    expect(new DomainError('a.b', 'mensaje', { x: 1 }).toJSON()).toEqual({
      code: 'a.b',
      message: 'mensaje',
      details: { x: 1 },
    });
  });
});
