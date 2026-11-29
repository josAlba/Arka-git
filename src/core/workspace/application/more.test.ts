import { Result } from '../../shared/domain/result';
import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import { fixedClock } from '../../shared/application/clock';
import type { RecentRepository } from '../domain/recent-repositories';
import { InspectQueryHandler, RemoveRecentHandler, SnapshotQueryHandler, ToggleFavoriteHandler, CloneRepositoryHandler, InitRepositoryHandler, ValidateCloneUrlHandler } from './handlers';

const snap = { path: '/a', name: 'a', exists: true, branch: 'main', dirtyCount: 0, ahead: 0, behind: 0, upstream: null, lastCommit: null, recentActivity: [] };
const inspector = { inspect: async () => Result.ok({ isRepository: true, root: '/a' }), snapshot: async () => Result.ok(snap) };

describe('Workspace: queries y gestión de recientes', () => {
  it('inspect y snapshot delegan', async () => {
    expect(await new InspectQueryHandler(inspector).handle({ path: '/a' })).toEqual(Result.ok({ isRepository: true, root: '/a' }));
    expect(await new SnapshotQueryHandler(inspector).handle({ path: '/a' })).toEqual(Result.ok(snap));
  });

  it('favorito y quitar de recientes', async () => {
    const store = new InMemoryDocumentStore<RecentRepository[]>([{ path: '/a', name: 'a', lastOpenedAt: '2026-01-01', favorite: false }]);
    await new ToggleFavoriteHandler(store).handle({ path: '/a' });
    expect((await store.load())[0]!.favorite).toBe(true);
    await new RemoveRecentHandler(store).handle({ path: '/a' });
    expect(await store.load()).toEqual([]);
  });

  it('URL inválida devuelve valid:false con mensaje', async () => {
    const r = await new ValidateCloneUrlHandler().handle({ url: 'nope' });
    expect(r.ok && r.value.valid).toBe(false);
    expect(r.ok && r.value.error).toBeTruthy();
  });

  const factory = (opts: { exists?: boolean; fail?: boolean } = {}) => ({
    init: async () => (opts.fail ? Result.error<void>('git.failed', 'x') : Result.void()),
    clone: async () => (opts.fail ? Result.error<void>('git.auth-failed', 'x') : Result.void()),
    pathExists: async () => Boolean(opts.exists),
    joinPath: (...p: string[]) => p.join('/'),
  });
  const store = () => new InMemoryDocumentStore<RecentRepository[]>([]);
  const clock = fixedClock('2026-11-29T00:00:00Z');

  it('init: repositorio ya existente y error de git', async () => {
    const base = { parentDir: '/p', name: 'x', initialBranch: 'main', gitignoreTemplate: null, license: null, withReadme: false } as const;
    const exists = await new InitRepositoryHandler(factory({ exists: true }), store(), clock).handle(base);
    expect(!exists.ok && exists.error.code).toBe('workspace.already-repository');
    const fail = await new InitRepositoryHandler(factory({ fail: true }), store(), clock).handle(base);
    expect(!fail.ok && fail.error.code).toBe('git.failed');
  });

  it('clone: rama inválida, profundidad inválida, carpeta inválida y error de git', async () => {
    const h = new CloneRepositoryHandler(factory(), store(), clock);
    const url = 'https://github.com/a/b.git';
    expect((await h.handle({ url, parentDir: '/p', directoryName: 'b', branch: 'mal rama' })).ok).toBe(false);
    const depth = await h.handle({ url, parentDir: '/p', directoryName: 'b', depth: 0 });
    expect(!depth.ok && depth.error.code).toBe('clone.invalid-depth');
    expect((await h.handle({ url, parentDir: '/p', directoryName: 'a/b' })).ok).toBe(false);
    const fail = await new CloneRepositoryHandler(factory({ fail: true }), store(), clock).handle({ url, parentDir: '/p', directoryName: 'b' });
    expect(!fail.ok && fail.error.code).toBe('git.auth-failed');
  });
});
