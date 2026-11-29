import type { Result } from '../../shared/domain/result';
import type { FileChange } from '../domain/working-tree-status';
import type { HistoryFilterProps } from '../domain/history-filter';
import type { BranchesDto, CommitDetailDto, AuthorDto } from '../../../shared/contract';

export interface LogEntry {
  hash: string;
  parents: string[];
  authorName: string;
  authorEmail: string;
  date: string;
  /** Decoración cruda de git (%D) */
  decoration: string;
  summary: string;
}

export interface RepoStatus {
  branch: string | null;
  head: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  files: FileChange[];
  operation: 'merge' | 'rebase' | 'cherry-pick' | 'revert' | null;
}

export interface CommitHistoryReader {
  log(repo: string, filter: HistoryFilterProps, limit: number): Promise<Result<LogEntry[]>>;
  /** Hashes en `a..b` (vacío si no hay upstream) */
  revList(repo: string, range: string): Promise<Result<string[]>>;
  commitDetail(repo: string, hash: string): Promise<Result<CommitDetailDto>>;
  commitFileDiff(repo: string, hash: string, path: string): Promise<Result<string>>;
  authors(repo: string): Promise<Result<AuthorDto[]>>;
  commitDates(repo: string, opts: { author?: string; since: string }): Promise<Result<{ date: string; authorName: string; authorEmail: string }[]>>;
  remoteNames(repo: string): Promise<Result<string[]>>;
}

export interface WorkingTreeGateway {
  status(repo: string): Promise<Result<RepoStatus>>;
  diff(repo: string, path: string, staged: boolean): Promise<Result<string>>;
  stagedDiff(repo: string): Promise<Result<string>>;
  unstagedDiff(repo: string): Promise<Result<string>>;
  stage(repo: string, paths: string[]): Promise<Result<void>>;
  unstage(repo: string, paths: string[]): Promise<Result<void>>;
  discard(repo: string, paths: string[]): Promise<Result<void>>;
  commit(repo: string, message: string, opts: { amend: boolean }): Promise<Result<{ hash: string }>>;
}

export interface BranchGateway {
  list(repo: string): Promise<Result<BranchesDto>>;
  checkout(repo: string, ref: string): Promise<Result<void>>;
  create(repo: string, name: string, from: string, checkout: boolean): Promise<Result<void>>;
  delete(repo: string, name: string, force: boolean): Promise<Result<void>>;
}

export interface RemoteGateway {
  fetch(repo: string, onProgress?: (line: string) => void): Promise<Result<void>>;
  pull(repo: string, rebase: boolean, onProgress?: (line: string) => void): Promise<Result<void>>;
  push(repo: string, setUpstream: boolean, onProgress?: (line: string) => void): Promise<Result<void>>;
}
