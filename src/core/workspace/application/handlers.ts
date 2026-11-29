import { Result } from '../../shared/domain/result';
import type { Handler, HandlerContext } from '../../shared/application/bus';
import type { Clock } from '../../shared/application/clock';
import type { DocumentStore } from '../../shared/application/key-value-store';
import type { CommandMap, QueryMap, RecentRepositoryDto } from '../../../shared/contract';
import { CloneUrl } from '../domain/clone-url';
import { RecentRepositories, type RecentRepository } from '../domain/recent-repositories';
import { BranchName } from '../../version-control/domain/branch-name';
import type { RepositoryFactory, RepositoryInspector } from './ports';

type Q<K extends keyof QueryMap> = Handler<QueryMap[K]['payload'], QueryMap[K]['result']>;
type C<K extends keyof CommandMap> = Handler<CommandMap[K]['payload'], CommandMap[K]['result']>;
export type RecentsStore = DocumentStore<RecentRepository[]>;

const baseName = (p: string) => p.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || p;

/** Registra un repo en recientes (usado por abrir, init y clonar). */
async function remember(store: RecentsStore, clock: Clock, path: string): Promise<RecentRepositoryDto> {
  const recents = RecentRepositories.fromSnapshot(await store.load()).touch(path, baseName(path), clock.now().toISOString());
  await store.save(recents.toSnapshot());
  return recents.list().find((r) => r.path === path)!;
}

export class RecentsQueryHandler implements Q<'workspace.recents'> {
  constructor(private readonly store: RecentsStore) {}
  async handle() {
    return Result.ok(RecentRepositories.fromSnapshot(await this.store.load()).list());
  }
}

export class SnapshotQueryHandler implements Q<'workspace.snapshot'> {
  constructor(private readonly inspector: RepositoryInspector) {}
  handle(p: { path: string }) {
    return this.inspector.snapshot(p.path);
  }
}

export class InspectQueryHandler implements Q<'workspace.inspect'> {
  constructor(private readonly inspector: RepositoryInspector) {}
  handle(p: { path: string }) {
    return this.inspector.inspect(p.path);
  }
}

export class ValidateCloneUrlHandler implements Q<'workspace.validateCloneUrl'> {
  async handle(p: { url: string }) {
    const r = CloneUrl.create(p.url);
    return Result.ok(r.ok ? { valid: true, suggestedName: r.value.suggestedDirectoryName } : { valid: false, error: r.error.message });
  }
}

export class OpenRepositoryHandler implements C<'workspace.open'> {
  constructor(
    private readonly inspector: RepositoryInspector,
    private readonly store: RecentsStore,
    private readonly clock: Clock,
  ) {}
  async handle(p: { path: string }): Promise<Result<RecentRepositoryDto>> {
    const info = await this.inspector.inspect(p.path);
    if (!info.ok) return info;
    if (!info.value.isRepository || !info.value.root) {
      return Result.error('workspace.not-a-repository', 'Esta carpeta no es un repositorio git', { path: p.path });
    }
    return Result.ok(await remember(this.store, this.clock, info.value.root));
  }
}

const VALID_DIR = /^[^\\/:*?"<>|\u0000-\u001f]+$/;

export class InitRepositoryHandler implements C<'workspace.init'> {
  constructor(
    private readonly factory: RepositoryFactory,
    private readonly store: RecentsStore,
    private readonly clock: Clock,
  ) {}
  async handle(p: CommandMap['workspace.init']['payload']): Promise<Result<{ path: string }>> {
    const name = p.name.trim();
    if (!name || !VALID_DIR.test(name) || name === '.' || name === '..') return Result.error('workspace.invalid-name', 'Nombre de carpeta no válido');
    const branch = BranchName.create(p.initialBranch);
    if (!branch.ok) return branch;
    const path = this.factory.joinPath(p.parentDir, name);
    if (await this.factory.pathExists(this.factory.joinPath(path, '.git'))) {
      return Result.error('workspace.already-repository', 'Ya existe un repositorio en esa carpeta');
    }
    const r = await this.factory.init({ ...p, name, initialBranch: branch.value.value, path });
    if (!r.ok) return r;
    await remember(this.store, this.clock, path);
    return Result.ok({ path });
  }
}

export class CloneRepositoryHandler implements C<'workspace.clone'> {
  constructor(
    private readonly factory: RepositoryFactory,
    private readonly store: RecentsStore,
    private readonly clock: Clock,
  ) {}
  async handle(p: CommandMap['workspace.clone']['payload'], ctx: HandlerContext = {}): Promise<Result<{ path: string }>> {
    const url = CloneUrl.create(p.url);
    if (!url.ok) return url;
    const dir = p.directoryName.trim() || url.value.suggestedDirectoryName;
    if (!VALID_DIR.test(dir)) return Result.error('workspace.invalid-name', 'Nombre de carpeta no válido');
    if (p.branch) {
      const b = BranchName.create(p.branch);
      if (!b.ok) return b;
    }
    if (p.depth !== undefined && (!Number.isInteger(p.depth) || p.depth < 1)) return Result.error('clone.invalid-depth', 'La profundidad debe ser un entero positivo');
    const path = this.factory.joinPath(p.parentDir, dir);
    if (await this.factory.pathExists(path)) return Result.error('clone.destination-exists', `Ya existe la carpeta ${dir}. Elige otro nombre.`);
    const r = await this.factory.clone({ ...p, url: url.value.value, directoryName: dir, path }, ctx.sink, ctx.signal);
    if (!r.ok) return r;
    await remember(this.store, this.clock, path);
    return Result.ok({ path });
  }
}

export class ToggleFavoriteHandler implements C<'workspace.toggleFavorite'> {
  constructor(private readonly store: RecentsStore) {}
  async handle(p: { path: string }): Promise<Result<void>> {
    await this.store.save(RecentRepositories.fromSnapshot(await this.store.load()).toggleFavorite(p.path).toSnapshot());
    return Result.void();
  }
}

export class RemoveRecentHandler implements C<'workspace.remove'> {
  constructor(private readonly store: RecentsStore) {}
  async handle(p: { path: string }): Promise<Result<void>> {
    await this.store.save(RecentRepositories.fromSnapshot(await this.store.load()).remove(p.path).toSnapshot());
    return Result.void();
  }
}
