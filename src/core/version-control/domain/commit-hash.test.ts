import { CommitHash } from './commit-hash';

describe('CommitHash', () => {
  it('acepta SHA-1 y lo normaliza a minúsculas', () => {
    const r = CommitHash.create('ABCDEF1234567890ABCDEF1234567890ABCDEF12');
    expect(r.ok && r.value.value).toBe('abcdef1234567890abcdef1234567890abcdef12');
    expect(r.ok && r.value.short).toBe('abcdef1');
  });
  it.each(['', 'xyz', '12', '-abc1234', 'abc 1234'])('rechaza "%s"', (raw) => {
    const r = CommitHash.create(raw);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('commit.invalid-hash');
  });
  it('igualdad estructural', () => {
    const a = CommitHash.create('abc1234');
    const b = CommitHash.create('ABC1234');
    expect(a.ok && b.ok && a.value.equals(b.value)).toBe(true);
  });
});
