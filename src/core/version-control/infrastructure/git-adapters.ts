import { access, readFile } from 'node:fs/promises';
import { join, resolve, sep } from 'node:path';
import { Result } from '../../shared/domain/result';
import type { GitRunner } from '../../shared/infrastructure/git-runner';
import type { HistoryFilterProps } from '../domain/history-filter';
import type { AuthorDto, BranchesDto, CommitDetailDto } from '../../../shared/contract';
import type { BranchGateway, CommitHistoryReader, LogEntry, RemoteGateway, RepoStatus, WorkingTreeGateway } from '../application/ports';
import { BRANCH_FORMAT, LOG_FORMAT, parseCommitFiles, parseLog, parseRefs, parseStatusV2 } from './parsers';

const exists = (p: string) => access(p).then(() => true, () => false);

/** Rechaza refs/hashes que puedan interpretarse como opciones. */
function safeRef(ref: string): Result<string> {
  return !ref || ref.startsWith('-') || /\s/.test(ref) ? Result.error('vc.invalid-ref', `Referencia no válida: ${ref}`) : Result.ok(ref);
}

export class GitHistoryReader implements CommitHistoryReader {
  constructor(private readonly git: GitRunner) {}

  async log(repo: string, f: HistoryFilterProps, limit: number): Promise<Result<LogEntry[]>> {
    const args = ['log', '--topo-order', `--format=${LOG_FORMAT}`, `--max-count=${limit}`, '--decorate=full', '--decorate-refs-exclude=refs/stash'];
    // --decorate=full + format %D da nombres cortos en git moderno; forzamos short para %D:
    args.splice(args.indexOf('--decorate=full'), 1, '--decorate=short');
    if (f.text) args.push(`--grep=${f.text}`, '--regexp-ignore-case');
    if (f.author) args.push(`--author=${f.author}`, '--regexp-ignore-case');
    if (f.since) args.push(`--since=${f.since}T00:00:00`);
    if (f.until) args.push(`--until=${f.until}T23:59:59`);
    if (f.merges === 'only') args.push('--merges');
    if (f.merges === 'exclude') args.push('--no-merges');
    if (f.hash) {
      const h = safeRef(f.hash);
      if (!h.ok) return h;
      args.push(h.value, '-n', '1');
    } else if (f.branches?.length) {
      for (const b of f.branches) {
        const r = safeRef(b);
        if (!r.ok) return r;
        args.push(r.value);
      }
    } else {
      args.push('--branches', '--remotes', '--tags', 'HEAD');
    }
    args.push('--');
    if (f.path) args.push(f.path);
    const out = await this.git.exec(repo, args);
    if (!out.ok) {
      // repositorio sin commits: historial vacío
      if (/does not have any commits|bad default revision|bad revision 'HEAD'|unknown revision/i.test(String(out.error.details?.stderr ?? ''))) return Result.ok([]);
      return out;
    }
    return Result.ok(parseLog(out.value));
  }

  async revList(repo: string, range: string): Promise<Result<string[]>> {
    const out = await this.git.tryExec(repo, ['rev-list', range, '--']);
    return Result.ok(out ? out.split('\n').filter(Boolean) : []);
  }

  async commitDetail(repo: string, hash: string): Promise<Result<CommitDetailDto>> {
    const h = safeRef(hash);
    if (!h.ok) return h;
    const meta = await this.git.exec(repo, ['show', '-s', '--format=%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%cn%x1f%cI%x1f%s%x1f%b', h.value, '--']);
    if (!meta.ok) return meta;
    const [full = '', parents = '', an = '', ae = '', ad = '', cn = '', cd = '', s = '', b = ''] = meta.value.split('\x1f');
    // en merges, cambios respecto al primer padre (lo que la rama integró)
    const base = ['diff-tree', '--no-commit-id', '-r', '-M', '--root', '-z', '--diff-merges=first-parent'];
    const [ns, num] = await Promise.all([
      this.git.exec(repo, [...base, '--name-status', h.value]),
      this.git.exec(repo, [...base, '--numstat', h.value]),
    ]);
    if (!ns.ok) return ns;
    if (!num.ok) return num;
    return Result.ok({
      hash: full,
      parents: parents.split(' ').filter(Boolean),
      summary: s,
      body: b.trim(),
      authorName: an,
      authorEmail: ae,
      authorDate: ad,
      committerName: cn,
      committerDate: cd,
      files: parseCommitFiles(ns.value, num.value),
    });
  }

  async commitFileDiff(repo: string, hash: string, path: string): Promise<Result<string>> {
    const h = safeRef(hash);
    if (!h.ok) return h;
    return this.git.exec(repo, ['show', '--format=', '-M', '--root', '--diff-merges=first-parent', h.value, '--', path]);
  }

  async authors(repo: string): Promise<Result<AuthorDto[]>> {
    const out = await this.git.tryExec(repo, ['log', '--all', '--format=%an%x1f%ae']);
    const map = new Map<string, AuthorDto>();
    for (const line of (out ?? '').split('\n').filter(Boolean)) {
      const [name = '', email = ''] = line.split('\x1f');
      const k = email.toLowerCase();
      const a = map.get(k) ?? { name, email, commits: 0 };
      a.commits++;
      map.set(k, a);
    }
    return Result.ok([...map.values()].sort((a, b) => b.commits - a.commits));
  }

  async commitDates(repo: string, opts: { author?: string; since: string }) {
    const args = ['log', '--all', `--since=${opts.since}T00:00:00`, '--format=%ad%x1f%an%x1f%ae', '--date=format-local:%Y-%m-%d'];
    if (opts.author) args.push(`--author=${opts.author}`, '--regexp-ignore-case');
    const out = await this.git.tryExec(repo, args);
    return Result.ok(
      (out ?? '')
        .split('\n')
        .filter(Boolean)
        .map((l) => {
          const [date = '', authorName = '', authorEmail = ''] = l.split('\x1f');
          return { date, authorName, authorEmail };
        }),
    );
  }

  async remoteNames(repo: string): Promise<Result<string[]>> {
    const out = await this.git.tryExec(repo, ['remote']);
    return Result.ok((out ?? '').split('\n').filter(Boolean));
  }
}

export class GitWorkingTree implements WorkingTreeGateway {
  constructor(private readonly git: GitRunner) {}

  async status(repo: string): Promise<Result<RepoStatus>> {
    const out = await this.git.exec(repo, ['status', '--porcelain=v2', '-z', '--branch', '--untracked-files=all']);
    if (!out.ok) return out;
    const parsed = parseStatusV2(out.value);
    return Result.ok({ ...parsed, operation: await this.operation(repo) });
  }

  private async operation(repo: string): Promise<RepoStatus['operation']> {
    const gitDir = (await this.git.tryExec(repo, ['rev-parse', '--absolute-git-dir']))?.trim();
    if (!gitDir) return null;
    if ((await exists(join(gitDir, 'rebase-merge'))) || (await exists(join(gitDir, 'rebase-apply')))) return 'rebase';
    if (await exists(join(gitDir, 'MERGE_HEAD'))) return 'merge';
    if (await exists(join(gitDir, 'CHERRY_PICK_HEAD'))) return 'cherry-pick';
    if (await exists(join(gitDir, 'REVERT_HEAD'))) return 'revert';
    return null;
  }

  async diff(repo: string, path: string, staged: boolean): Promise<Result<string>> {
    const args = ['diff', '-M', ...(staged ? ['--cached'] : []), '--', path];
    const out = await this.git.exec(repo, args);
    if (!out.ok || out.value || staged) return out;
    // archivo nuevo sin seguimiento: diff contra /dev/null (git sale con 1 cuando hay diferencias)
    return this.git.exec(repo, ['diff', '--no-index', '--', '/dev/null', path], { okCodes: [0, 1] });
  }

  stagedDiff(repo: string) {
    return this.git.exec(repo, ['diff', '--cached', '-M']);
  }

  unstagedDiff(repo: string) {
    return this.git.exec(repo, ['diff', '-M']);
  }

  async stage(repo: string, paths: string[]) {
    return Result.map(await this.git.exec(repo, ['add', '-A', '--', ...paths]), () => undefined);
  }

  async unstage(repo: string, paths: string[]) {
    const head = await this.git.tryExec(repo, ['rev-parse', '--verify', 'HEAD']);
    const args = head ? ['reset', '-q', 'HEAD', '--', ...paths] : ['rm', '--cached', '-r', '-q', '--', ...paths];
    return Result.map(await this.git.exec(repo, args), () => undefined);
  }

  async discard(repo: string, paths: string[]) {
    const root = resolve(repo);
    for (const p of paths) {
      if (!resolve(root, p).startsWith(root + sep)) return Result.error<void>('vc.path-outside-repo', `Ruta fuera del repositorio: ${p}`);
    }
    const listed = await this.git.exec(repo, ['ls-files', '-z', '--', ...paths]);
    if (!listed.ok) return listed;
    const tracked = new Set(listed.value.split('\0').filter(Boolean));
    const trackedPaths = paths.filter((p) => tracked.has(p) || [...tracked].some((t) => t.startsWith(p.replace(/\/?$/, '/'))));
    const untrackedPaths = paths.filter((p) => !trackedPaths.includes(p));
    if (trackedPaths.length) {
      const r = await this.git.exec(repo, ['checkout', '--', ...trackedPaths]);
      if (!r.ok) return r;
    }
    if (untrackedPaths.length) {
      const r = await this.git.exec(repo, ['clean', '-f', '-d', '-q', '--', ...untrackedPaths]);
      if (!r.ok) return r;
    }
    return Result.void();
  }

  async commit(repo: string, message: string, opts: { amend: boolean }) {
    const out = await this.git.exec(repo, ['commit', '-F', '-', ...(opts.amend ? ['--amend'] : [])], { input: message });
    if (!out.ok) return out;
    const hash = (await this.git.tryExec(repo, ['rev-parse', 'HEAD']))?.trim() ?? '';
    return Result.ok({ hash });
  }
}

export class GitBranches implements BranchGateway {
  constructor(private readonly git: GitRunner) {}

  async list(repo: string): Promise<Result<BranchesDto>> {
    const remotesOut = await this.git.tryExec(repo, ['remote', '-v']);
    const remotes = new Map<string, string>();
    for (const l of (remotesOut ?? '').split('\n').filter(Boolean)) {
      const [name = '', url = ''] = l.split(/\s+/);
      remotes.set(name, url);
    }
    const out = await this.git.exec(repo, ['for-each-ref', `--format=${BRANCH_FORMAT}`, 'refs/heads', 'refs/remotes', 'refs/tags']);
    if (!out.ok) return out;
    const refs = parseRefs(out.value, [...remotes.keys()]);
    return Result.ok({ ...refs, remotes: [...remotes].map(([name, url]) => ({ name, url })) });
  }

  async checkout(repo: string, ref: string) {
    const r = safeRef(ref);
    if (!r.ok) return r;
    // si es una rama remota sin local, crea la local que la sigue
    const isRemote = await this.git.tryExec(repo, ['show-ref', '--verify', `refs/remotes/${ref}`]);
    const isLocal = await this.git.tryExec(repo, ['show-ref', '--verify', `refs/heads/${ref}`]);
    const args = isRemote && !isLocal ? ['switch', '--track', ref] : isLocal ? ['switch', ref] : ['switch', '--detach', ref];
    return Result.map(await this.git.exec(repo, args), () => undefined);
  }

  async create(repo: string, name: string, from: string, checkout: boolean) {
    const f = safeRef(from);
    if (!f.ok) return f;
    const args = checkout ? ['switch', '-c', name, f.value] : ['branch', name, f.value];
    return Result.map(await this.git.exec(repo, args), () => undefined);
  }

  async delete(repo: string, name: string, force: boolean) {
    return Result.map(await this.git.exec(repo, ['branch', force ? '-D' : '-d', name]), () => undefined);
  }
}

export class GitRemotes implements RemoteGateway {
  constructor(private readonly git: GitRunner) {}

  async fetch(repo: string, onProgress?: (l: string) => void) {
    return Result.map(await this.git.exec(repo, ['fetch', '--all', '--prune', '--progress'], { onStderrLine: onProgress }), () => undefined);
  }

  async pull(repo: string, rebase: boolean, onProgress?: (l: string) => void) {
    return Result.map(await this.git.exec(repo, ['pull', rebase ? '--rebase' : '--no-rebase', '--progress'], { onStderrLine: onProgress }), () => undefined);
  }

  async push(repo: string, setUpstream: boolean, onProgress?: (l: string) => void) {
    const args = ['push', '--progress'];
    if (setUpstream) {
      const branch = (await this.git.tryExec(repo, ['branch', '--show-current']))?.trim();
      const remote = ((await this.git.tryExec(repo, ['remote'])) ?? '').split('\n').filter(Boolean);
      const target = remote.includes('origin') ? 'origin' : remote[0];
      if (!branch || !target) return Result.error<void>('git.no-remote', 'No hay remoto configurado para publicar la rama');
      args.push('--set-upstream', target, branch);
    }
    return Result.map(await this.git.exec(repo, args, { onStderrLine: onProgress }), () => undefined);
  }
}

/** Adaptador para el contexto assistant: texto del repo para dar contexto a la IA. */
export class GitRepoTextSource {
  constructor(private readonly git: GitRunner) {}
  stagedDiff(repo: string) {
    return this.git.exec(repo, ['diff', '--cached', '-M']);
  }
  unstagedDiff(repo: string) {
    return this.git.exec(repo, ['diff', '-M']);
  }
  async commitPatch(repo: string, hash: string) {
    const h = safeRef(hash);
    if (!h.ok) return h;
    return this.git.exec(repo, ['show', '-M', '--stat', '--patch', h.value, '--']);
  }
  async fileContent(repo: string, path: string): Promise<Result<string>> {
    const root = resolve(repo);
    const full = resolve(root, path);
    if (!full.startsWith(root + sep)) return Result.error('vc.path-outside-repo', 'Ruta fuera del repositorio');
    try {
      return Result.ok((await readFile(full, 'utf8')).slice(0, 100_000));
    } catch {
      return Result.error('vc.file-not-found', `No se puede leer ${path}`);
    }
  }
}
