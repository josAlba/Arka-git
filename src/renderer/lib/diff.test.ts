import { parseUnifiedDiff } from './diff';

describe('parseUnifiedDiff', () => {
  it('numera líneas añadidas, borradas y de contexto', () => {
    const d = ['diff --git a/x b/x', '--- a/x', '+++ b/x', '@@ -10,3 +10,3 @@ fn', ' a', '-b', '+c', ' d', ''].join('\n');
    expect(parseUnifiedDiff(d)).toEqual([
      { kind: 'meta', text: 'diff --git a/x b/x' },
      { kind: 'meta', text: '--- a/x' },
      { kind: 'meta', text: '+++ b/x' },
      { kind: 'hunk', text: '@@ -10,3 +10,3 @@ fn' },
      { kind: 'ctx', text: 'a', oldNo: 10, newNo: 10 },
      { kind: 'del', text: 'b', oldNo: 11 },
      { kind: 'add', text: 'c', newNo: 11 },
      { kind: 'ctx', text: 'd', oldNo: 12, newNo: 12 },
    ]);
  });
  it('diff vacío', () => expect(parseUnifiedDiff('')).toEqual([]));
});
