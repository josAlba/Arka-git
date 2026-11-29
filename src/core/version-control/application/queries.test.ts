import { Result } from '../../shared/domain/result';
import { FakeBranches, FakeHistory, FakeWorkingTree } from './fakes';
import {
  AuthorsQueryHandler,
  BranchesQueryHandler,
  CheckoutHandler,
  CommitDetailQueryHandler,
  CommitFileDiffQueryHandler,
  CommitHandler,
  DiffQueryHandler,
  HistoryQueryHandler,
  StageHandler,
} from './handlers';

describe('Queries de version-control delegan en sus puertos', () => {
  it('detalle, diff de archivo, autores, diff y ramas', async () => {
    const h = new FakeHistory();
    expect((await new CommitDetailQueryHandler(h).handle({ repo: '/r', hash: 'abc' })).ok).toBe(false);
    expect(await new CommitFileDiffQueryHandler(h).handle({ repo: '/r', hash: 'abc', path: 'a' })).toEqual(Result.ok(''));
    expect(await new AuthorsQueryHandler(h).handle({ repo: '/r' })).toEqual(Result.ok([]));
    expect(await new DiffQueryHandler(new FakeWorkingTree()).handle({ repo: '/r', path: 'a', staged: true })).toEqual(Result.ok(''));
    const b = new FakeBranches();
    expect((await new BranchesQueryHandler(b).handle({ repo: '/r' })).ok).toBe(true);
  });

  it('F-02.1 paginación: devuelve la página pedida con hasMore', async () => {
    const h = new FakeHistory();
    h.entries = Array.from({ length: 5 }, (_, i) => ({ hash: `c${i}`, parents: i < 4 ? [`c${i + 1}`] : [], authorName: 'A', authorEmail: 'a@x.com', date: '2026-01-01T00:00:00Z', decoration: '', summary: `${i}` }));
    const r = await new HistoryQueryHandler(h).handle({ repo: '/r', filter: {}, skip: 2, limit: 2 });
    expect(r.ok && r.value.rows.map((x) => x.hash)).toEqual(['c2', 'c3']);
    expect(r.ok && r.value.hasMore).toBe(true);
  });

  it('propaga errores del log', async () => {
    const h = new FakeHistory();
    h.log = async () => Result.error('git.failed', 'boom');
    const r = await new HistoryQueryHandler(h).handle({ repo: '/r', filter: {}, skip: 0, limit: 2 });
    expect(!r.ok && r.error.code).toBe('git.failed');
  });

  it('checkout rechaza refs vacías o que parecen opciones', async () => {
    const b = new FakeBranches();
    expect((await new CheckoutHandler(b).handle({ repo: '/r', ref: '--force' })).ok).toBe(false);
    expect((await new CheckoutHandler(b).handle({ repo: '/r', ref: ' ' })).ok).toBe(false);
    expect((await new CheckoutHandler(b).handle({ repo: '/r', ref: 'main' })).ok).toBe(true);
    expect(b.calls).toEqual(['checkout:main']);
  });

  it('commit con amend permitido sin staged y bloqueado con conflictos', async () => {
    const wt = new FakeWorkingTree();
    expect((await new CommitHandler(wt).handle({ repo: '/r', summary: 'x', body: '', amend: true })).ok).toBe(true);
    wt.current.files = [{ path: 'c', index: 'conflicted', worktree: 'conflicted' }];
    const r = await new CommitHandler(wt).handle({ repo: '/r', summary: 'x', body: '', amend: false });
    expect(!r.ok && r.error.code).toBe('commit.conflicts');
  });

  it('unstage y discard', async () => {
    const wt = new FakeWorkingTree();
    await new StageHandler(wt, 'unstage').handle({ repo: '/r', paths: ['a'] });
    await new StageHandler(wt, 'discard').handle({ repo: '/r', paths: ['b'] });
    expect(wt.calls).toEqual(['unstage:a', 'discard:b']);
  });
});
