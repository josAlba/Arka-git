import { BranchName } from './branch-name';

describe('F-05 BranchName (git check-ref-format --branch)', () => {
  it.each(['main', 'feature/login', 'fix/123-bug', 'release/1.2.0', 'ñandú', 'a.b'])('acepta "%s"', (n) => {
    expect(BranchName.create(n).ok).toBe(true);
  });
  it.each([
    ['', 'vacío'],
    ['-main', 'empieza por -'],
    ['/main', 'empieza por /'],
    ['main/', 'termina en /'],
    ['main.', 'termina en .'],
    ['main.lock', 'termina en .lock'],
    ['a..b', 'contiene ..'],
    ['a@{b', 'contiene @{'],
    ['a//b', 'contiene //'],
    ['a b', 'espacio'],
    ['a~b', '~'],
    ['a^b', '^'],
    ['a:b', ':'],
    ['a?b', '?'],
    ['a*b', '*'],
    ['a[b', '['],
    ['a\\b', '\\'],
    ['@', 'es @'],
    ['feature/.hidden', 'componente empieza por .'],
    ['a\u0001b', 'control'],
  ])('rechaza "%s" (%s)', (n) => {
    const r = BranchName.create(n);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('branch.invalid-name');
  });
  it('recorta espacios exteriores', () => {
    const r = BranchName.create('  dev  ');
    expect(r.ok && r.value.value).toBe('dev');
  });
});
