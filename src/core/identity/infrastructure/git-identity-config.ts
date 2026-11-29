import { Result } from '../../shared/domain/result';
import type { GitRunner } from '../../shared/infrastructure/git-runner';
import type { IdentityProfileProps } from '../domain/identity-profiles';
import type { GitIdentity, IdentityConfigGateway } from '../application/ports';

export class GitIdentityConfig implements IdentityConfigGateway {
  constructor(private readonly git: GitRunner) {}

  private async get(repo: string, scope: '--local' | '--global', key: string): Promise<string | null> {
    const v = await this.git.tryExec(repo, ['config', scope, '--get', key]);
    return v?.trim() || null;
  }

  async read(repo: string): Promise<Result<{ local: GitIdentity; global: GitIdentity }>> {
    const [ln, le, gn, ge] = await Promise.all([
      this.get(repo, '--local', 'user.name'),
      this.get(repo, '--local', 'user.email'),
      this.get(repo, '--global', 'user.name'),
      this.get(repo, '--global', 'user.email'),
    ]);
    return Result.ok({ local: { userName: ln, email: le }, global: { userName: gn, email: ge } });
  }

  async writeLocal(repo: string, p: IdentityProfileProps): Promise<Result<void>> {
    const sets: [string, string][] = [
      ['user.name', p.userName],
      ['user.email', p.email],
    ];
    if (p.signingKey) {
      sets.push(['user.signingkey', p.signingKey], ['gpg.format', p.signingFormat === 'ssh' ? 'ssh' : 'openpgp']);
    }
    sets.push(['commit.gpgsign', p.signByDefault && p.signingKey ? 'true' : 'false']);
    for (const [k, v] of sets) {
      const r = await this.git.exec(repo, ['config', '--local', k, v]);
      if (!r.ok) return r;
    }
    if (!p.signingKey) await this.git.tryExec(repo, ['config', '--local', '--unset', 'user.signingkey']);
    return Result.void();
  }

  async remoteUrls(repo: string): Promise<Result<string[]>> {
    const out = await this.git.tryExec(repo, ['remote', '-v']);
    return Result.ok([...new Set((out ?? '').split('\n').map((l) => l.split(/\s+/)[1]).filter((x): x is string => Boolean(x)))]);
  }
}
