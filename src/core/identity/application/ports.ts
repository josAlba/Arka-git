import type { Result } from '../../shared/domain/result';
import type { IdentityProfileProps } from '../domain/identity-profiles';

export interface GitIdentity {
  userName: string | null;
  email: string | null;
}

export interface IdentityConfigGateway {
  read(repo: string): Promise<Result<{ local: GitIdentity; global: GitIdentity }>>;
  writeLocal(repo: string, profile: IdentityProfileProps): Promise<Result<void>>;
  remoteUrls(repo: string): Promise<Result<string[]>>;
}

export interface IdGenerator {
  next(): string;
}
