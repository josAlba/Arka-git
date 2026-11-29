import type { FileChange, FileState } from '../domain/working-tree-status';
import type { LogEntry } from '../application/ports';
import type { BranchDto, CommitFileDto } from '../../../shared/contract';

export const LOG_FORMAT = '%H%x1f%P%x1f%an%x1f%ae%x1f%aI%x1f%D%x1f%s%x1e';

export function parseLog(stdout: string): LogEntry[] {
  return stdout
    .split('\x1e')
    .map((r) => r.replace(/^\n/, ''))
    .filter((r) => r.trim())
    .map((record) => {
      const [hash = '', parents = '', authorName = '', authorEmail = '', date = '', decoration = '', summary = ''] = record.split('\x1f');
      return { hash, parents: parents.split(' ').filter(Boolean), authorName, authorEmail, date, decoration, summary };
    });
}

const XY: Record<string, FileState> = {
  '.': 'unmodified',
  M: 'modified',
  T: 'typechange',
  A: 'added',
  D: 'deleted',
  R: 'renamed',
  C: 'copied',
  U: 'conflicted',
};

export interface ParsedStatus {
  head: string | null;
  branch: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  files: FileChange[];
}

/** Parser de `git status --porcelain=v2 -z --branch --untracked-files=all`. */
export function parseStatusV2(stdout: string): ParsedStatus {
  const result: ParsedStatus = { head: null, branch: null, upstream: null, ahead: 0, behind: 0, files: [] };
  const tokens = stdout.split('\0');
  for (let i = 0; i < tokens.length; i++) {
    const t = tokens[i]!;
    if (!t) continue;
    if (t.startsWith('# ')) {
      const [, key, ...rest] = t.split(' ');
      const value = rest.join(' ');
      if (key === 'branch.oid') result.head = value === '(initial)' ? null : value;
      if (key === 'branch.head') result.branch = value === '(detached)' ? null : value;
      if (key === 'branch.upstream') result.upstream = value;
      if (key === 'branch.ab') {
        const m = /\+(\d+) -(\d+)/.exec(value);
        if (m) {
          result.ahead = Number(m[1]);
          result.behind = Number(m[2]);
        }
      }
      continue;
    }
    const kind = t[0];
    if (kind === '?') {
      result.files.push({ path: t.slice(2), index: 'untracked', worktree: 'untracked' });
    } else if (kind === '!') {
      continue;
    } else if (kind === '1') {
      const parts = t.split(' ');
      const xy = parts[1]!;
      result.files.push({ path: parts.slice(8).join(' '), index: XY[xy[0]!]!, worktree: XY[xy[1]!]! });
    } else if (kind === '2') {
      const parts = t.split(' ');
      const xy = parts[1]!;
      const originalPath = tokens[++i];
      result.files.push({ path: parts.slice(9).join(' '), originalPath, index: XY[xy[0]!]!, worktree: XY[xy[1]!]! });
    } else if (kind === 'u') {
      const parts = t.split(' ');
      result.files.push({ path: parts.slice(10).join(' '), index: 'conflicted', worktree: 'conflicted' });
    }
  }
  return result;
}

export const BRANCH_FORMAT = '%(refname)%1f%(objectname)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(HEAD)';

export function parseRefs(stdout: string, remotes: string[]): { local: BranchDto[]; remote: BranchDto[]; tags: { name: string; head: string }[] } {
  const local: BranchDto[] = [];
  const remote: BranchDto[] = [];
  const tags: { name: string; head: string }[] = [];
  for (const line of stdout.split('\n').filter(Boolean)) {
    const [ref = '', head = '', upstream = '', track = '', star = ''] = line.split('\x1f');
    if (ref.startsWith('refs/heads/')) {
      const ahead = Number(/ahead (\d+)/.exec(track)?.[1] ?? 0);
      const behind = Number(/behind (\d+)/.exec(track)?.[1] ?? 0);
      local.push({ name: ref, shortName: ref.slice(11), kind: 'local', head, isCurrent: star === '*', upstream: upstream || null, ahead, behind, counterpart: false });
    } else if (ref.startsWith('refs/remotes/')) {
      const short = ref.slice(13);
      if (short.endsWith('/HEAD')) continue;
      const r = remotes.find((x) => short.startsWith(`${x}/`)) ?? short.split('/')[0]!;
      remote.push({ name: ref, shortName: short, kind: 'remote', remote: r, head, isCurrent: false, upstream: null, ahead: 0, behind: 0, counterpart: false });
    } else if (ref.startsWith('refs/tags/')) {
      tags.push({ name: ref.slice(10), head });
    }
  }
  const upstreams = new Set(local.map((l) => l.upstream).filter(Boolean));
  for (const l of local) l.counterpart = Boolean(l.upstream && remote.some((r) => r.shortName === l.upstream));
  for (const r of remote) r.counterpart = upstreams.has(r.shortName);
  return { local, remote, tags };
}

/** Une `diff-tree --name-status -z` y `--numstat -z`. */
export function parseCommitFiles(nameStatus: string, numstat: string): CommitFileDto[] {
  const files: CommitFileDto[] = [];
  const t = nameStatus.split('\0').filter((x) => x !== '');
  for (let i = 0; i < t.length; i++) {
    const code = t[i]!;
    const letter = code[0] as CommitFileDto['status'];
    if (letter === 'R' || letter === 'C') {
      files.push({ status: letter, originalPath: t[i + 1], path: t[i + 2]!, additions: 0, deletions: 0 });
      i += 2;
    } else {
      files.push({ status: letter, path: t[i + 1]!, additions: 0, deletions: 0 });
      i += 1;
    }
  }
  const n = numstat.split('\0');
  const stats = new Map<string, [number, number]>();
  for (let i = 0; i < n.length; i++) {
    const rec = n[i]!;
    if (!rec.trim()) continue;
    const [a = '0', d = '0', path = ''] = rec.split('\t');
    const add = a === '-' ? 0 : Number(a);
    const del = d === '-' ? 0 : Number(d);
    if (path === '') {
      // renombrado: los dos siguientes tokens son origen y destino
      const dest = n[i + 2] ?? '';
      stats.set(dest, [add, del]);
      i += 2;
    } else stats.set(path.replace(/^\n/, ''), [add, del]);
  }
  for (const f of files) {
    const s = stats.get(f.path);
    if (s) [f.additions, f.deletions] = s;
  }
  return files;
}
