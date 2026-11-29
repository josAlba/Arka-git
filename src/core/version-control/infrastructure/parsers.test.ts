import { parseCommitFiles, parseLog, parseRefs, parseStatusV2 } from './parsers';

describe('parseLog', () => {
  it('parsea registros separados por \\x1e', () => {
    const out = `a1\x1fp1 p2\x1fAna\x1fana@x.com\x1f2026-11-01T10:00:00+01:00\x1fHEAD -> main, origin/main\x1fMerge x\x1e\nb2\x1f\x1fLuis\x1fl@y.com\x1f2026-10-01T10:00:00Z\x1f\x1finicial\x1e\n`;
    expect(parseLog(out)).toEqual([
      { hash: 'a1', parents: ['p1', 'p2'], authorName: 'Ana', authorEmail: 'ana@x.com', date: '2026-11-01T10:00:00+01:00', decoration: 'HEAD -> main, origin/main', summary: 'Merge x' },
      { hash: 'b2', parents: [], authorName: 'Luis', authorEmail: 'l@y.com', date: '2026-10-01T10:00:00Z', decoration: '', summary: 'inicial' },
    ]);
  });
});

describe('parseStatusV2', () => {
  it('lee cabeceras, cambios ordinarios, renombrados, conflictos y untracked (con espacios)', () => {
    const out = [
      '# branch.oid abc123',
      '# branch.head main',
      '# branch.upstream origin/main',
      '# branch.ab +2 -1',
      '1 M. N... 100644 100644 100644 h1 h2 src/a b.ts',
      '1 .M N... 100644 100644 100644 h1 h2 c.ts',
      '2 R. N... 100644 100644 100644 h1 h2 R100 nuevo.ts',
      'viejo.ts',
      'u UU N... 100644 100644 100644 100644 h1 h2 h3 conflicto.ts',
      '? nuevo archivo.txt',
      '',
    ].join('\0');
    const s = parseStatusV2(out);
    expect(s).toMatchObject({ head: 'abc123', branch: 'main', upstream: 'origin/main', ahead: 2, behind: 1 });
    expect(s.files).toEqual([
      { path: 'src/a b.ts', index: 'modified', worktree: 'unmodified' },
      { path: 'c.ts', index: 'unmodified', worktree: 'modified' },
      { path: 'nuevo.ts', originalPath: 'viejo.ts', index: 'renamed', worktree: 'unmodified' },
      { path: 'conflicto.ts', index: 'conflicted', worktree: 'conflicted' },
      { path: 'nuevo archivo.txt', index: 'untracked', worktree: 'untracked' },
    ]);
  });
  it('repo recién creado y HEAD desacoplado', () => {
    expect(parseStatusV2('# branch.oid (initial)\0# branch.head main\0')).toMatchObject({ head: null, branch: 'main' });
    expect(parseStatusV2('# branch.oid abc\0# branch.head (detached)\0').branch).toBeNull();
  });
});

describe('parseRefs', () => {
  it('clasifica ramas locales, remotas y tags con ahead/behind', () => {
    const out = [
      'refs/heads/main\x1fa1\x1forigin/main\x1fahead 2, behind 1\x1f*',
      'refs/heads/solo-local\x1fb1\x1f\x1f\x1f ',
      'refs/remotes/origin/HEAD\x1fa1\x1f\x1f\x1f ',
      'refs/remotes/origin/main\x1fa0\x1f\x1f\x1f ',
      'refs/remotes/origin/feature/x\x1fc1\x1f\x1f\x1f ',
      'refs/tags/v1.0\x1fd1\x1f\x1f\x1f ',
    ].join('\n');
    const r = parseRefs(out, ['origin']);
    expect(r.local.map((b) => [b.shortName, b.isCurrent, b.ahead, b.behind, b.counterpart])).toEqual([
      ['main', true, 2, 1, true],
      ['solo-local', false, 0, 0, false],
    ]);
    expect(r.remote.map((b) => [b.shortName, b.remote, b.counterpart])).toEqual([
      ['origin/main', 'origin', true],
      ['origin/feature/x', 'origin', false],
    ]);
    expect(r.tags).toEqual([{ name: 'v1.0', head: 'd1' }]);
  });
});

describe('parseCommitFiles', () => {
  it('combina estado y líneas, incluidos renombrados y binarios', () => {
    const ns = ['M', 'a.ts', 'R090', 'old.ts', 'new.ts', 'A', 'img.png', ''].join('\0');
    const num = ['3\t1\ta.ts', '1\t1\t', 'old.ts', 'new.ts', '-\t-\timg.png', ''].join('\0');
    expect(parseCommitFiles(ns, num)).toEqual([
      { status: 'M', path: 'a.ts', additions: 3, deletions: 1 },
      { status: 'R', originalPath: 'old.ts', path: 'new.ts', additions: 1, deletions: 1 },
      { status: 'A', path: 'img.png', additions: 0, deletions: 0 },
    ]);
  });
});
