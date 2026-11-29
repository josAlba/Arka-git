import { Result } from '../../shared/domain/result';
import type { Handler, HandlerContext } from '../../shared/application/bus';
import type { CommandMap, QueryMap, RefLabelDto, StatusDto, ValidationDto } from '../../../shared/contract';
import { BranchName } from '../domain/branch-name';
import { CommitMessage } from '../domain/commit-message';
import { HistoryFilter } from '../domain/history-filter';
import { layoutGraph } from '../domain/graph-layout';
import { WorkingTreeStatus } from '../domain/working-tree-status';
import type { BranchGateway, CommitHistoryReader, RemoteGateway, WorkingTreeGateway } from './ports';

type Q<K extends keyof QueryMap> = Handler<QueryMap[K]['payload'], QueryMap[K]['result']>;
type C<K extends keyof CommandMap> = Handler<CommandMap[K]['payload'], CommandMap[K]['result']>;

// ─────────────── Queries ───────────────

/** Convierte la decoración %D de git en etiquetas, fusionando local+remoto (F-02.4). */
export function decorateRefs(decoration: string, remotes: string[]): RefLabelDto[] {
  if (!decoration.trim()) return [];
  const parts = decoration.split(',').map((p) => p.trim()).filter(Boolean);
  let current: string | null = null;
  let detached = false;
  const locals: string[] = [];
  const remoteRefs: string[] = [];
  const tags: string[] = [];
  for (const p of parts) {
    if (p.startsWith('HEAD -> ')) {
      current = p.slice(8);
      locals.push(current);
    } else if (p === 'HEAD') detached = true;
    else if (p.startsWith('tag: ')) tags.push(p.slice(5));
    else if (remotes.some((r) => p.startsWith(`${r}/`))) {
      if (!p.endsWith('/HEAD')) remoteRefs.push(p);
    } else locals.push(p);
  }
  const labels: RefLabelDto[] = [];
  if (detached) labels.push({ name: 'HEAD', kind: 'head' });
  const matchedRemotes = new Set<string>();
  for (const l of locals) {
    const twin = remoteRefs.find((r) => r.slice(r.indexOf('/') + 1) === l);
    if (twin) matchedRemotes.add(twin);
    labels.push({ name: l, kind: 'local', location: twin ? 'both' : 'local', isCurrent: l === current });
  }
  for (const r of remoteRefs) if (!matchedRemotes.has(r)) labels.push({ name: r, kind: 'remote', location: 'remote' });
  for (const t of tags) labels.push({ name: t, kind: 'tag' });
  return labels;
}

export class HistoryQueryHandler implements Q<'vc.history'> {
  constructor(private readonly history: CommitHistoryReader) {}

  async handle(p: QueryMap['vc.history']['payload']): Promise<Result<QueryMap['vc.history']['result']>> {
    const filter = HistoryFilter.create(p.filter);
    if (!filter.ok) return filter;
    const wanted = p.skip + p.limit;
    const [log, remotes, unpushed, remoteOnly] = await Promise.all([
      this.history.log(p.repo, filter.value.toJSON(), wanted + 1),
      this.history.remoteNames(p.repo),
      this.history.revList(p.repo, '@{upstream}..HEAD'),
      this.history.revList(p.repo, 'HEAD..@{upstream}'),
    ]);
    if (!log.ok) return log;
    const remoteNames = remotes.ok ? remotes.value : [];
    const unpushedSet = new Set(unpushed.ok ? unpushed.value : []);
    const remoteOnlySet = new Set(remoteOnly.ok ? remoteOnly.value : []);
    const entries = log.value.slice(0, wanted);
    const layout = layoutGraph(entries.map((e) => ({ hash: e.hash, parents: e.parents })));
    const rows = entries.slice(p.skip).map((e, i) => {
      const l = layout[p.skip + i]!;
      return {
        hash: e.hash,
        shortHash: e.hash.slice(0, 7),
        parents: e.parents,
        summary: e.summary,
        authorName: e.authorName,
        authorEmail: e.authorEmail,
        date: e.date,
        refs: decorateRefs(e.decoration, remoteNames),
        lane: l.lane,
        color: l.color,
        edges: l.edges,
        incoming: l.incoming,
        width: l.width,
        unpushed: unpushedSet.has(e.hash),
        remoteOnly: remoteOnlySet.has(e.hash),
      };
    });
    return Result.ok({ rows, hasMore: log.value.length > wanted, chips: filter.value.chips() });
  }
}

export class CommitDetailQueryHandler implements Q<'vc.commit'> {
  constructor(private readonly history: CommitHistoryReader) {}
  handle(p: QueryMap['vc.commit']['payload']) {
    return this.history.commitDetail(p.repo, p.hash);
  }
}

export class CommitFileDiffQueryHandler implements Q<'vc.commitFileDiff'> {
  constructor(private readonly history: CommitHistoryReader) {}
  handle(p: QueryMap['vc.commitFileDiff']['payload']) {
    return this.history.commitFileDiff(p.repo, p.hash, p.path);
  }
}

export class AuthorsQueryHandler implements Q<'vc.authors'> {
  constructor(private readonly history: CommitHistoryReader) {}
  handle(p: QueryMap['vc.authors']['payload']) {
    return this.history.authors(p.repo);
  }
}

export class StatusQueryHandler implements Q<'vc.status'> {
  constructor(private readonly wt: WorkingTreeGateway) {}
  async handle(p: QueryMap['vc.status']['payload']): Promise<Result<StatusDto>> {
    const s = await this.wt.status(p.repo);
    if (!s.ok) return s;
    const status = new WorkingTreeStatus(s.value.files);
    return Result.ok({
      branch: s.value.branch,
      detached: s.value.branch === null,
      head: s.value.head,
      upstream: s.value.upstream,
      ahead: s.value.ahead,
      behind: s.value.behind,
      staged: status.staged,
      unstaged: status.unstaged,
      conflicted: status.conflicted,
      operation: s.value.operation,
      canCommit: status.canCommit(false),
    });
  }
}

export class DiffQueryHandler implements Q<'vc.diff'> {
  constructor(private readonly wt: WorkingTreeGateway) {}
  handle(p: QueryMap['vc.diff']['payload']) {
    return this.wt.diff(p.repo, p.path, p.staged);
  }
}

export class BranchesQueryHandler implements Q<'vc.branches'> {
  constructor(private readonly branches: BranchGateway) {}
  handle(p: QueryMap['vc.branches']['payload']) {
    return this.branches.list(p.repo);
  }
}

export class ValidateBranchNameHandler implements Q<'vc.validateBranchName'> {
  async handle(p: { name: string }): Promise<Result<ValidationDto>> {
    const r = BranchName.create(p.name);
    return Result.ok(r.ok ? { valid: true } : { valid: false, error: r.error.message });
  }
}

export class ValidateCommitMessageHandler implements Q<'vc.validateCommitMessage'> {
  async handle(p: { summary: string; body: string }): Promise<Result<ValidationDto>> {
    const r = CommitMessage.create(p.summary, p.body);
    return Result.ok(r.ok ? { valid: true, warnings: r.value.warnings } : { valid: false, error: r.error.message });
  }
}

// ─────────────── Commands ───────────────

export class StageHandler implements C<'vc.stage'> {
  constructor(
    private readonly wt: WorkingTreeGateway,
    private readonly action: 'stage' | 'unstage' | 'discard',
  ) {}
  async handle(p: { repo: string; paths: string[] }): Promise<Result<void>> {
    if (p.paths.length === 0) return Result.error('vc.no-paths', 'No hay archivos seleccionados');
    return this.wt[this.action](p.repo, p.paths);
  }
}

export class CommitHandler implements C<'vc.commit'> {
  constructor(private readonly wt: WorkingTreeGateway) {}
  async handle(p: CommandMap['vc.commit']['payload']): Promise<Result<{ hash: string }>> {
    const message = CommitMessage.create(p.summary, p.body);
    if (!message.ok) return message;
    const s = await this.wt.status(p.repo);
    if (!s.ok) return s;
    const status = new WorkingTreeStatus(s.value.files);
    if (status.conflicted.length) return Result.error('commit.conflicts', 'Resuelve los conflictos antes de hacer commit');
    if (!status.canCommit(p.amend)) return Result.error('commit.nothing-staged', 'No hay cambios en staged para hacer commit');
    return this.wt.commit(p.repo, message.value.toString(), { amend: p.amend });
  }
}

export class CheckoutHandler implements C<'vc.checkout'> {
  constructor(private readonly branches: BranchGateway) {}
  async handle(p: { repo: string; ref: string }): Promise<Result<void>> {
    if (!p.ref.trim() || p.ref.startsWith('-')) return Result.error('vc.invalid-ref', 'Referencia no válida');
    return this.branches.checkout(p.repo, p.ref.trim());
  }
}

export class CreateBranchHandler implements C<'vc.createBranch'> {
  constructor(private readonly branches: BranchGateway) {}
  async handle(p: CommandMap['vc.createBranch']['payload']): Promise<Result<void>> {
    const name = BranchName.create(p.name);
    if (!name.ok) return name;
    if (!p.from.trim() || p.from.startsWith('-')) return Result.error('vc.invalid-ref', 'Punto de partida no válido');
    return this.branches.create(p.repo, name.value.value, p.from.trim(), p.checkout);
  }
}

export class DeleteBranchHandler implements C<'vc.deleteBranch'> {
  constructor(private readonly branches: BranchGateway) {}
  async handle(p: CommandMap['vc.deleteBranch']['payload']): Promise<Result<void>> {
    const name = BranchName.create(p.name);
    if (!name.ok) return name;
    const list = await this.branches.list(p.repo);
    if (list.ok && list.value.local.some((b) => b.shortName === p.name && b.isCurrent)) {
      return Result.error('branch.delete-current', 'No puedes borrar la rama en la que estás. Cambia a otra primero.');
    }
    return this.branches.delete(p.repo, name.value.value, p.force);
  }
}

const progress = (ctx: HandlerContext = {}) => (ctx.sink ? (line: string) => ctx.sink!(line) : undefined);

export class FetchHandler implements C<'vc.fetch'> {
  constructor(private readonly remotes: RemoteGateway) {}
  handle(p: { repo: string }, ctx: HandlerContext = {}) {
    return this.remotes.fetch(p.repo, progress(ctx));
  }
}

export class PullHandler implements C<'vc.pull'> {
  constructor(private readonly remotes: RemoteGateway) {}
  handle(p: { repo: string; rebase: boolean }, ctx: HandlerContext = {}) {
    return this.remotes.pull(p.repo, p.rebase, progress(ctx));
  }
}

export class PushHandler implements C<'vc.push'> {
  constructor(private readonly remotes: RemoteGateway) {}
  handle(p: { repo: string; setUpstream: boolean }, ctx: HandlerContext = {}) {
    return this.remotes.push(p.repo, p.setUpstream, progress(ctx));
  }
}
