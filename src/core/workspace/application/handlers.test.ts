import { Result } from '../../shared/domain/result';
import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import { fixedClock } from '../../shared/application/clock';
import type { RecentRepository } from '../domain/recent-repositories';
import type { RepositoryFactory, RepositoryInspector } from './ports';
import { CloneRepositoryHandler, InitRepositoryHandler, OpenRepositoryHandler, RecentsQueryHandler, ValidateCloneUrlHandler } from './handlers';

const clock = fixedClock('2026-11-29T10:00:00Z');

class FakeInspector implements RepositoryInspector {
  repos = new Set<string>();
  async inspect(path: string) {
    return Result.ok(this.repos.has(path) ? { isRepository: true, root: path } : { isRepository: false, root: null });
  }
  async snapshot() {
    return Result.error<never>('x', 'x');
  }
}

class FakeFactory implements RepositoryFactory {
  existing = new Set<string>();
  calls: string[] = [];
  async init(i: { path: string; initialBranch: string }) {
    this.calls.push(`init:${i.path}:${i.initialBranch}`);
    return Result.void();
  }
  async clone(i: { path: string; url: string }, onProgress?: (l: string) => void) {
    onProgress?.('Receiving objects: 100%');
    this.calls.push(`clone:${i.url}->${i.path}`);
    return Result.void();
  }
  async pathExists(p: string) {
    return this.existing.has(p);
  }
  joinPath(...parts: string[]) {
    return parts.join('/');
  }
}

describe('F-01 Workspace', () => {
  it('F-01.1 abrir un repo lo añade a recientes', async () => {
    const inspector = new FakeInspector();
    inspector.repos.add('/r/app');
    const store = new InMemoryDocumentStore<RecentRepository[]>([]);
    const r = await new OpenRepositoryHandler(inspector, store, clock).handle({ path: '/r/app' });
    expect(r.ok && r.value).toEqual({ path: '/r/app', name: 'app', lastOpenedAt: '2026-11-29T10:00:00.000Z', favorite: false });
    const recents = await new RecentsQueryHandler(store).handle();
    expect(recents.ok && recents.value).toHaveLength(1);
  });

  it('F-01.1 abrir una carpeta que no es repo devuelve error con código', async () => {
    const r = await new OpenRepositoryHandler(new FakeInspector(), new InMemoryDocumentStore<RecentRepository[]>([]), clock).handle({ path: '/x' });
    expect(!r.ok && r.error.code).toBe('workspace.not-a-repository');
  });

  it('F-01.2 init valida nombre y rama y registra en recientes', async () => {
    const f = new FakeFactory();
    const store = new InMemoryDocumentStore<RecentRepository[]>([]);
    const h = new InitRepositoryHandler(f, store, clock);
    const base = { parentDir: '/p', gitignoreTemplate: null, license: null, withReadme: true } as const;
    expect((await h.handle({ ...base, name: 'a/b', initialBranch: 'main' })).ok).toBe(false);
    expect((await h.handle({ ...base, name: 'app', initialBranch: 'mal rama' })).ok).toBe(false);
    const ok = await h.handle({ ...base, name: 'app', initialBranch: 'main' });
    expect(ok.ok && ok.value.path).toBe('/p/app');
    expect(f.calls).toEqual(['init:/p/app:main']);
    expect((await store.load())[0]!.path).toBe('/p/app');
  });

  it('F-01.4 clonar valida URL, evita sobrescribir y emite progreso', async () => {
    const f = new FakeFactory();
    f.existing.add('/p/taken');
    const h = new CloneRepositoryHandler(f, new InMemoryDocumentStore<RecentRepository[]>([]), clock);
    expect((await h.handle({ url: 'nope', parentDir: '/p', directoryName: 'x' })).ok).toBe(false);
    const taken = await h.handle({ url: 'https://github.com/a/taken.git', parentDir: '/p', directoryName: 'taken' });
    expect(!taken.ok && taken.error.code).toBe('clone.destination-exists');
    const chunks: string[] = [];
    const ok = await h.handle({ url: 'https://github.com/a/app.git', parentDir: '/p', directoryName: '' }, { sink: (c) => chunks.push(c) });
    expect(ok.ok && ok.value.path).toBe('/p/app');
    expect(chunks).toEqual(['Receiving objects: 100%']);
  });

  it('valida URLs para el wizard', async () => {
    const r = await new ValidateCloneUrlHandler().handle({ url: 'git@github.com:a/b.git' });
    expect(r.ok && r.value).toEqual({ valid: true, suggestedName: 'b' });
  });
});
