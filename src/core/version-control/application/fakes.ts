import { Result } from '../../shared/domain/result';
import type { BranchGateway, CommitHistoryReader, LogEntry, RemoteGateway, RepoStatus, WorkingTreeGateway } from './ports';
import type { BranchesDto } from '../../../shared/contract';

/** Dobles de prueba in-memory que implementan los puertos (constitución II). */
export class FakeHistory implements CommitHistoryReader {
  entries: LogEntry[] = [];
  ranges: Record<string, string[]> = {};
  remotes = ['origin'];
  lastFilter: unknown;
  async log(_repo: string, filter: unknown, limit: number): Promise<Result<LogEntry[]>> {
    this.lastFilter = filter;
    return Result.ok(this.entries.slice(0, limit));
  }
  async revList(_repo: string, range: string) {
    return Result.ok(this.ranges[range] ?? []);
  }
  async commitDetail() {
    return Result.error<never>('not-implemented', '');
  }
  async commitFileDiff() {
    return Result.ok('');
  }
  async authors() {
    return Result.ok([]);
  }
  dates: { date: string; authorName: string; authorEmail: string }[] = [];
  async commitDates() {
    return Result.ok(this.dates);
  }
  async remoteNames() {
    return Result.ok(this.remotes);
  }
}

export class FakeWorkingTree implements WorkingTreeGateway {
  current: RepoStatus = { branch: 'main', head: 'abc', upstream: 'origin/main', ahead: 0, behind: 0, files: [], operation: null };
  staged = '';
  commits: { message: string; amend: boolean }[] = [];
  calls: string[] = [];
  async status() {
    return Result.ok(this.current);
  }
  async diff() {
    return Result.ok('');
  }
  async stagedDiff() {
    return Result.ok(this.staged);
  }
  async unstagedDiff() {
    return Result.ok('');
  }
  async stage(_r: string, paths: string[]) {
    this.calls.push(`stage:${paths.join(',')}`);
    return Result.void();
  }
  async unstage(_r: string, paths: string[]) {
    this.calls.push(`unstage:${paths.join(',')}`);
    return Result.void();
  }
  async discard(_r: string, paths: string[]) {
    this.calls.push(`discard:${paths.join(',')}`);
    return Result.void();
  }
  async commit(_r: string, message: string, opts: { amend: boolean }) {
    this.commits.push({ message, amend: opts.amend });
    return Result.ok({ hash: 'f'.repeat(40) });
  }
}

export class FakeBranches implements BranchGateway {
  calls: string[] = [];
  data: BranchesDto = { local: [], remote: [], tags: [], remotes: [] };
  async list() {
    return Result.ok(this.data);
  }
  async checkout(_r: string, ref: string) {
    this.calls.push(`checkout:${ref}`);
    return Result.void();
  }
  async create(_r: string, name: string, from: string, checkout: boolean) {
    this.calls.push(`create:${name}:${from}:${checkout}`);
    return Result.void();
  }
  async delete(_r: string, name: string, force: boolean) {
    this.calls.push(`delete:${name}:${force}`);
    return Result.void();
  }
}

export class FakeRemotes implements RemoteGateway {
  calls: string[] = [];
  async fetch() {
    this.calls.push('fetch');
    return Result.void();
  }
  async pull(_r: string, rebase: boolean) {
    this.calls.push(`pull:${rebase}`);
    return Result.void();
  }
  async push(_r: string, up: boolean) {
    this.calls.push(`push:${up}`);
    return Result.void();
  }
}
