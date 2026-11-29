import { access, mkdir, writeFile } from 'node:fs/promises';
import { join, resolve } from 'node:path';
import { Result } from '../../shared/domain/result';
import type { GitRunner } from '../../shared/infrastructure/git-runner';
import type { CloneRepositoryInput, InitRepositoryInput, ProjectSnapshotDto } from '../../../shared/contract';
import type { RepositoryFactory, RepositoryInspector } from '../application/ports';
import { parseStatusV2 } from '../../version-control/infrastructure/parsers';
import { GITIGNORE_TEMPLATES, licenseText } from './templates';

const exists = (p: string) => access(p).then(() => true, () => false);
const DAY = 86_400_000;

export interface PathOps {
  exists(path: string): Promise<boolean>;
  /** git devuelve rutas con "/" también en Windows: se normalizan al formato del sistema. */
  normalize(path: string): string;
}

const nodePathOps: PathOps = { exists, normalize: (p) => resolve(p) };

export class GitRepositoryInspector implements RepositoryInspector {
  constructor(
    private readonly git: GitRunner,
    private readonly now: () => Date = () => new Date(),
    private readonly paths: PathOps = nodePathOps,
  ) {}

  async inspect(path: string) {
    if (!(await this.paths.exists(path))) return Result.ok({ isRepository: false, root: null });
    const out = await this.git.tryExec(path, ['rev-parse', '--show-toplevel']);
    return Result.ok(out ? { isRepository: true, root: this.paths.normalize(out.trim()) } : { isRepository: false, root: null });
  }

  async snapshot(path: string): Promise<Result<ProjectSnapshotDto>> {
    const name = path.split(/[\\/]/).filter(Boolean).pop() ?? path;
    const empty: ProjectSnapshotDto = { path, name, exists: false, branch: null, dirtyCount: 0, ahead: 0, behind: 0, upstream: null, lastCommit: null, recentActivity: Array(84).fill(0) };
    if (!(await exists(path))) return Result.ok(empty);
    const [status, last, dates] = await Promise.all([
      this.git.tryExec(path, ['status', '--porcelain=v2', '-z', '--branch', '--untracked-files=normal']),
      this.git.tryExec(path, ['log', '-1', '--format=%s%x1f%aI%x1f%an']),
      this.git.tryExec(path, ['log', '--all', '--since=84.days', '--format=%ad', '--date=format-local:%Y-%m-%d']),
    ]);
    if (status === null) return Result.ok(empty);
    const s = parseStatusV2(status);
    const activity = Array(84).fill(0) as number[];
    const today = Date.parse(this.now().toISOString().slice(0, 10));
    for (const d of (dates ?? '').split('\n').filter(Boolean)) {
      const idx = 83 - Math.round((today - Date.parse(d)) / DAY);
      if (idx >= 0 && idx < 84) activity[idx]!++;
    }
    const [summary = '', date = '', author = ''] = (last ?? '').trim().split('\x1f');
    return Result.ok({
      path,
      name,
      exists: true,
      branch: s.branch,
      dirtyCount: s.files.length,
      ahead: s.ahead,
      behind: s.behind,
      upstream: s.upstream,
      lastCommit: last ? { summary, date, author } : null,
      recentActivity: activity,
    });
  }
}

export class GitRepositoryFactory implements RepositoryFactory {
  constructor(private readonly git: GitRunner) {}

  pathExists(p: string) {
    return exists(p);
  }

  joinPath(...parts: string[]) {
    return join(...parts);
  }

  async init(input: InitRepositoryInput & { path: string }): Promise<Result<void>> {
    await mkdir(input.path, { recursive: true });
    const init = await this.git.exec(input.path, ['init', '-b', input.initialBranch]);
    if (!init.ok) return init;
    const files: string[] = [];
    if (input.withReadme) {
      await writeFile(join(input.path, 'README.md'), `# ${input.name}\n`, 'utf8');
      files.push('README.md');
    }
    if (input.gitignoreTemplate && GITIGNORE_TEMPLATES[input.gitignoreTemplate]) {
      await writeFile(join(input.path, '.gitignore'), GITIGNORE_TEMPLATES[input.gitignoreTemplate]!, 'utf8');
      files.push('.gitignore');
    }
    if (input.license) {
      await writeFile(join(input.path, 'LICENSE'), licenseText(input.license, input.authorName ?? '', new Date().getFullYear()), 'utf8');
      files.push('LICENSE');
    }
    if (files.length) {
      const add = await this.git.exec(input.path, ['add', '--', ...files]);
      if (!add.ok) return add;
      const commit = await this.git.exec(input.path, ['commit', '-m', 'chore: initial commit']);
      if (!commit.ok) return commit;
    }
    return Result.void();
  }

  async clone(input: CloneRepositoryInput & { path: string }, onProgress?: (line: string) => void, signal?: AbortSignal): Promise<Result<void>> {
    const args = ['clone', '--progress'];
    if (input.branch) args.push('--branch', input.branch);
    if (input.depth) args.push('--depth', String(input.depth));
    args.push('--', input.url, input.path);
    return Result.map(await this.git.exec(undefined, args, { onStderrLine: onProgress, signal }), () => undefined);
  }
}
