import { Result } from '../../shared/domain/result';
import type { Handler } from '../../shared/application/bus';
import type { DocumentStore } from '../../shared/application/key-value-store';
import type { CommandMap, CurrentIdentityDto, IdentityProfileDto, ProfileRuleDto } from '../../../shared/contract';
import { IdentityProfile, IdentityProfiles, type IdentityProfileProps, type ProfileRule } from '../domain/identity-profiles';
import type { IdentityConfigGateway, IdGenerator } from './ports';

export type ProfilesSnapshot = { profiles: IdentityProfileProps[]; rules: ProfileRule[] };
export type ProfilesStore = DocumentStore<ProfilesSnapshot>;

const load = async (s: ProfilesStore) => IdentityProfiles.fromSnapshot(await s.load());

export class ListProfilesHandler implements Handler<void, { profiles: IdentityProfileDto[]; rules: ProfileRuleDto[] }> {
  constructor(private readonly store: ProfilesStore) {}
  async handle() {
    const p = await load(this.store);
    return Result.ok({ profiles: p.list(), rules: p.rules });
  }
}

export class CurrentIdentityHandler implements Handler<{ repo: string }, CurrentIdentityDto> {
  constructor(
    private readonly store: ProfilesStore,
    private readonly git: IdentityConfigGateway,
  ) {}
  async handle(p: { repo: string }): Promise<Result<CurrentIdentityDto>> {
    const [cfg, remotes, profiles] = await Promise.all([this.git.read(p.repo), this.git.remoteUrls(p.repo), load(this.store)]);
    if (!cfg.ok) return cfg;
    const { local, global } = cfg.value;
    const scope = local.email ? 'local' : global.email ? 'global' : 'none';
    const active = scope === 'local' ? local : global;
    const match = profiles.list().find((x) => x.email.toLowerCase() === active.email?.toLowerCase() && x.userName === active.userName);
    const suggested = profiles.resolveFor({ path: p.repo, remotes: remotes.ok ? remotes.value : [] });
    return Result.ok({
      userName: active.userName,
      email: active.email,
      scope,
      profileId: match?.id ?? null,
      suggestedProfileId: suggested?.id ?? null,
    });
  }
}

export class SaveProfileHandler implements Handler<IdentityProfileDto, { id: string }> {
  constructor(
    private readonly store: ProfilesStore,
    private readonly ids: IdGenerator,
  ) {}
  async handle(p: IdentityProfileDto): Promise<Result<{ id: string }>> {
    const id = p.id || this.ids.next();
    const profile = IdentityProfile.create({ ...p, id });
    if (!profile.ok) return profile;
    const next = (await load(this.store)).save(profile.value);
    if (!next.ok) return next;
    await this.store.save(next.value.toSnapshot());
    return Result.ok({ id });
  }
}

export class DeleteProfileHandler implements Handler<{ id: string }, void> {
  constructor(private readonly store: ProfilesStore) {}
  async handle(p: { id: string }): Promise<Result<void>> {
    await this.store.save((await load(this.store)).remove(p.id).toSnapshot());
    return Result.void();
  }
}

export class SaveRuleHandler implements Handler<ProfileRuleDto, void> {
  constructor(private readonly store: ProfilesStore) {}
  async handle(p: ProfileRuleDto): Promise<Result<void>> {
    const profiles = await load(this.store);
    if (!profiles.get(p.profileId)) return Result.error('identity.unknown-profile', 'El perfil no existe');
    if (!p.pattern.trim()) return Result.error('identity.empty-pattern', 'Escribe un patrón');
    await this.store.save(profiles.addRule({ ...p, pattern: p.pattern.trim() }).toSnapshot());
    return Result.void();
  }
}

export class DeleteRuleHandler implements Handler<CommandMap['identity.deleteRule']['payload'], void> {
  constructor(private readonly store: ProfilesStore) {}
  async handle(p: CommandMap['identity.deleteRule']['payload']): Promise<Result<void>> {
    await this.store.save((await load(this.store)).removeRule(p).toSnapshot());
    return Result.void();
  }
}

export class ApplyProfileHandler implements Handler<{ repo: string; profileId: string }, void> {
  constructor(
    private readonly store: ProfilesStore,
    private readonly git: IdentityConfigGateway,
  ) {}
  async handle(p: { repo: string; profileId: string }): Promise<Result<void>> {
    const profile = (await load(this.store)).get(p.profileId);
    if (!profile) return Result.error('identity.unknown-profile', 'El perfil no existe');
    return this.git.writeLocal(p.repo, profile.props);
  }
}
