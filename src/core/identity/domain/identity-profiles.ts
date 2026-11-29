import { Result } from '../../shared/domain/result';

export class EmailAddress {
  private constructor(readonly value: string) {}
  static create(raw: string): Result<EmailAddress> {
    const v = raw.trim();
    if (!/^[^\s@]+@[^\s@]+\.[^\s@]{2,}$/.test(v)) return Result.error('identity.invalid-email', 'Introduce un email válido');
    return Result.ok(new EmailAddress(v));
  }
}

export interface IdentityProfileProps {
  id: string;
  label: string;
  userName: string;
  email: string;
  signingKey?: string;
  signingFormat?: 'gpg' | 'ssh';
  signByDefault: boolean;
  color: number;
}

export class IdentityProfile {
  private constructor(readonly props: Readonly<IdentityProfileProps>) {}

  static create(p: IdentityProfileProps): Result<IdentityProfile> {
    if (!p.label.trim()) return Result.error('identity.empty-label', 'Pon un nombre al perfil');
    if (!p.userName.trim()) return Result.error('identity.empty-name', 'El nombre de autor no puede estar vacío');
    const email = EmailAddress.create(p.email);
    if (!email.ok) return email;
    if (p.signingKey?.trim() && !p.signingFormat) {
      return Result.error('identity.signing-format-required', 'Indica si la clave de firma es GPG o SSH');
    }
    return Result.ok(
      new IdentityProfile({
        ...p,
        label: p.label.trim(),
        userName: p.userName.trim(),
        email: email.value.value,
        signingKey: p.signingKey?.trim() || undefined,
        signingFormat: p.signingKey?.trim() ? p.signingFormat : undefined,
      }),
    );
  }

  get id() {
    return this.props.id;
  }
  get email() {
    return this.props.email;
  }
}

export interface ProfileRule {
  profileId: string;
  kind: 'path' | 'remote';
  pattern: string;
}

export class IdentityProfiles {
  private constructor(
    private readonly profiles: IdentityProfile[],
    readonly rules: ProfileRule[],
  ) {}

  static empty(): IdentityProfiles {
    return new IdentityProfiles([], []);
  }

  static fromSnapshot(s: { profiles: IdentityProfileProps[]; rules: ProfileRule[] }): IdentityProfiles {
    const profiles = s.profiles.flatMap((p) => {
      const r = IdentityProfile.create(p);
      return r.ok ? [r.value] : [];
    });
    return new IdentityProfiles(profiles, s.rules.filter((r) => profiles.some((p) => p.id === r.profileId)));
  }

  toSnapshot(): { profiles: IdentityProfileProps[]; rules: ProfileRule[] } {
    return { profiles: this.profiles.map((p) => ({ ...p.props })), rules: [...this.rules] };
  }

  list(): IdentityProfileProps[] {
    return this.profiles.map((p) => ({ ...p.props }));
  }

  get(id: string): IdentityProfile | undefined {
    return this.profiles.find((p) => p.id === id);
  }

  save(profile: IdentityProfile): Result<IdentityProfiles> {
    const clash = this.profiles.find((p) => p.id !== profile.id && p.props.label.toLowerCase() === profile.props.label.toLowerCase());
    if (clash) return Result.error('identity.duplicate-label', `Ya existe un perfil llamado "${clash.props.label}"`);
    const exists = this.profiles.some((p) => p.id === profile.id);
    const next = exists ? this.profiles.map((p) => (p.id === profile.id ? profile : p)) : [...this.profiles, profile];
    return Result.ok(new IdentityProfiles(next, this.rules));
  }

  remove(id: string): IdentityProfiles {
    return new IdentityProfiles(this.profiles.filter((p) => p.id !== id), this.rules.filter((r) => r.profileId !== id));
  }

  addRule(rule: ProfileRule): IdentityProfiles {
    return new IdentityProfiles(this.profiles, [...this.rules.filter((r) => !(r.kind === rule.kind && r.pattern === rule.pattern)), rule]);
  }

  removeRule(rule: Pick<ProfileRule, 'kind' | 'pattern'>): IdentityProfiles {
    return new IdentityProfiles(this.profiles, this.rules.filter((r) => !(r.kind === rule.kind && r.pattern === rule.pattern)));
  }

  /** Perfil aplicable: reglas de remoto antes que de ruta; dentro de cada tipo, el patrón más largo gana. */
  resolveFor(target: { path: string; remotes: string[] }): IdentityProfileProps | null {
    const remotes = target.remotes.map(normalizeRemote);
    const candidates = this.rules
      .filter((r) => (r.kind === 'path' ? globMatch(r.pattern, target.path) : remotes.some((rm) => globMatch(r.pattern, rm))))
      .sort((a, b) => (a.kind === b.kind ? b.pattern.length - a.pattern.length : a.kind === 'remote' ? -1 : 1));
    const winner = candidates[0];
    return winner ? (this.get(winner.profileId)?.props ?? null) : null;
  }
}

/** `git@github.com:ana/lib.git` / `https://github.com/ana/lib` → `github.com/ana/lib` */
export function normalizeRemote(url: string): string {
  return url
    .trim()
    .replace(/^[\w+]+:\/\//, '')
    .replace(/^[^@/]+@/, '')
    .replace(/^([^/:]+):(?!\d)/, '$1/')
    .replace(/\.git$/, '')
    .replace(/\/+$/, '');
}

export function globMatch(pattern: string, value: string): boolean {
  const re = pattern
    .replace(/[.+^${}()|[\]\\]/g, '\\$&')
    .replace(/\*\*/g, '\u0000')
    .replace(/\*/g, '[^/]*')
    .replace(/\u0000/g, '.*');
  return new RegExp(`^${re}$`).test(value) || new RegExp(`^${re}$`).test(value + '/');
}
