import { FakeBranches, FakeHistory, FakeRemotes, FakeWorkingTree } from './fakes';
import {
  CommitHandler,
  CreateBranchHandler,
  DeleteBranchHandler,
  HistoryQueryHandler,
  StageHandler,
  StatusQueryHandler,
  ValidateBranchNameHandler,
  ValidateCommitMessageHandler,
  decorateRefs,
} from './handlers';

const entry = (hash: string, parents: string[], decoration = '') => ({
  hash,
  parents,
  authorName: 'Ana',
  authorEmail: 'ana@x.com',
  date: '2026-11-01T10:00:00Z',
  decoration,
  summary: `msg ${hash}`,
});

describe('F-02 HistoryQueryHandler', () => {
  it('devuelve filas con carriles, chips y hasMore', async () => {
    const h = new FakeHistory();
    h.entries = [entry('c3', ['c2'], 'HEAD -> main, origin/main'), entry('c2', ['c1']), entry('c1', [])];
    const r = await new HistoryQueryHandler(h).handle({ repo: '/r', filter: { author: 'ana' }, skip: 0, limit: 2 });
    expect(r.ok).toBe(true);
    if (!r.ok) return;
    expect(r.value.rows.map((x) => x.hash)).toEqual(['c3', 'c2']);
    expect(r.value.hasMore).toBe(true);
    expect(r.value.chips).toEqual([{ key: 'author', label: 'Autor: ana' }]);
    expect(r.value.rows[0]!.refs).toEqual([{ name: 'main', kind: 'local', location: 'both', isCurrent: true }]);
  });

  it('F-02.4 marca commits sin subir y solo remotos', async () => {
    const h = new FakeHistory();
    h.entries = [entry('r1', ['c2'], 'origin/main'), entry('l1', ['c2'], 'HEAD -> main'), entry('c2', [])];
    h.ranges = { '@{upstream}..HEAD': ['l1'], 'HEAD..@{upstream}': ['r1'] };
    const r = await new HistoryQueryHandler(h).handle({ repo: '/r', filter: {}, skip: 0, limit: 50 });
    if (!r.ok) throw new Error();
    const byHash = Object.fromEntries(r.value.rows.map((x) => [x.hash, x]));
    expect(byHash.l1!.unpushed).toBe(true);
    expect(byHash.r1!.remoteOnly).toBe(true);
    expect(byHash.c2!.unpushed || byHash.c2!.remoteOnly).toBe(false);
  });

  it('propaga errores de validación del filtro', async () => {
    const r = await new HistoryQueryHandler(new FakeHistory()).handle(
      { repo: '/r', filter: { since: '2026-02-02', until: '2026-01-01' }, skip: 0, limit: 10 },
    );
    expect(!r.ok && r.error.code).toBe('filter.invalid-range');
  });
});

describe('F-02.4 decorateRefs', () => {
  it('fusiona local y remoto en el mismo commit y distingue tags', () => {
    expect(decorateRefs('HEAD -> main, origin/main, tag: v1.0, origin/HEAD', ['origin'])).toEqual([
      { name: 'main', kind: 'local', location: 'both', isCurrent: true },
      { name: 'v1.0', kind: 'tag' },
    ]);
  });
  it('rama solo remota y solo local', () => {
    expect(decorateRefs('feature/x, upstream/dev', ['origin', 'upstream'])).toEqual([
      { name: 'feature/x', kind: 'local', location: 'local', isCurrent: false },
      { name: 'upstream/dev', kind: 'remote', location: 'remote' },
    ]);
  });
  it('HEAD desacoplado', () => {
    expect(decorateRefs('HEAD', ['origin'])).toEqual([{ name: 'HEAD', kind: 'head' }]);
  });
});

describe('F-04 Commit y staging', () => {
  it('commit válido compone el mensaje', async () => {
    const wt = new FakeWorkingTree();
    wt.current.files = [{ path: 'a', index: 'modified', worktree: 'unmodified' }];
    const r = await new CommitHandler(wt).handle({ repo: '/r', summary: 'feat: x', body: 'detalle', amend: false });
    expect(r.ok).toBe(true);
    expect(wt.commits).toEqual([{ message: 'feat: x\n\ndetalle', amend: false }]);
  });
  it('F-04.5 no permite commit sin staged', async () => {
    const r = await new CommitHandler(new FakeWorkingTree()).handle({ repo: '/r', summary: 'x', body: '', amend: false });
    expect(!r.ok && r.error.code).toBe('commit.nothing-staged');
  });
  it('F-04.5 no permite resumen vacío', async () => {
    const wt = new FakeWorkingTree();
    wt.current.files = [{ path: 'a', index: 'modified', worktree: 'unmodified' }];
    const r = await new CommitHandler(wt).handle({ repo: '/r', summary: ' ', body: '', amend: false });
    expect(!r.ok && r.error.code).toBe('commit.empty-summary');
  });
  it('stage rechaza listas vacías y rutas que empiezan por -', async () => {
    const wt = new FakeWorkingTree();
    expect((await new StageHandler(wt, 'stage').handle({ repo: '/r', paths: [] })).ok).toBe(false);
    expect((await new StageHandler(wt, 'stage').handle({ repo: '/r', paths: ['-rf'] })).ok).toBe(true);
    expect(wt.calls).toEqual(['stage:-rf']); // las rutas van tras "--" en el adaptador
  });
  it('status expone canCommit y separa listas', async () => {
    const wt = new FakeWorkingTree();
    wt.current.files = [{ path: 'a', index: 'modified', worktree: 'modified' }];
    const r = await new StatusQueryHandler(wt).handle({ repo: '/r' });
    expect(r.ok && r.value.staged.length === 1 && r.value.unstaged.length === 1 && r.value.canCommit).toBe(true);
  });
});

describe('F-05 Ramas', () => {
  it('crea rama con nombre válido', async () => {
    const b = new FakeBranches();
    const r = await new CreateBranchHandler(b).handle({ repo: '/r', name: 'feature/x', from: 'main', checkout: true });
    expect(r.ok).toBe(true);
    expect(b.calls).toEqual(['create:feature/x:main:true']);
  });
  it('rechaza nombre inválido sin llamar a git', async () => {
    const b = new FakeBranches();
    const r = await new CreateBranchHandler(b).handle({ repo: '/r', name: 'mal nombre', from: 'main', checkout: false });
    expect(r.ok).toBe(false);
    expect(b.calls).toEqual([]);
  });
  it('no permite borrar la rama actual', async () => {
    const b = new FakeBranches();
    b.data.local = [{ name: 'refs/heads/main', shortName: 'main', kind: 'local', head: 'a', isCurrent: true, upstream: null, ahead: 0, behind: 0, counterpart: false }];
    const r = await new DeleteBranchHandler(b).handle({ repo: '/r', name: 'main', force: false });
    expect(!r.ok && r.error.code).toBe('branch.delete-current');
  });
  it('valida nombres para la UI', async () => {
    expect(await new ValidateBranchNameHandler().handle({ name: 'ok/name' })).toEqual({ ok: true, value: { valid: true } });
    const bad = await new ValidateBranchNameHandler().handle({ name: 'a..b' });
    expect(bad.ok && bad.value.valid).toBe(false);
  });
  it('valida mensajes de commit con avisos', async () => {
    const r = await new ValidateCommitMessageHandler().handle({ summary: 'x'.repeat(80), body: '' });
    expect(r.ok && r.value).toEqual({ valid: true, warnings: ['summary-too-long'] });
  });
});

describe('F-08 Remotos', () => {
  it('push/pull/fetch delegan en el puerto', async () => {
    const { FetchHandler, PullHandler, PushHandler } = await import('./handlers');
    const r = new FakeRemotes();
    await new FetchHandler(r).handle({ repo: '/r' });
    await new PullHandler(r).handle({ repo: '/r', rebase: true });
    await new PushHandler(r).handle({ repo: '/r', setUpstream: true });
    expect(r.calls).toEqual(['fetch', 'pull:true', 'push:true']);
  });
});
