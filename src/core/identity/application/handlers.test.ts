import { Result } from '../../shared/domain/result';
import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import type { IdentityProfileProps } from '../domain/identity-profiles';
import type { GitIdentity, IdentityConfigGateway } from './ports';
import { ApplyProfileHandler, CurrentIdentityHandler, SaveProfileHandler, SaveRuleHandler, type ProfilesSnapshot } from './handlers';

class FakeGitIdentity implements IdentityConfigGateway {
  local: GitIdentity = { userName: null, email: null };
  global: GitIdentity = { userName: 'Ana', email: 'ana@personal.com' };
  remotes: string[] = [];
  written: IdentityProfileProps[] = [];
  async read() {
    return Result.ok({ local: this.local, global: this.global });
  }
  async writeLocal(_r: string, p: IdentityProfileProps) {
    this.written.push(p);
    this.local = { userName: p.userName, email: p.email };
    return Result.void();
  }
  async remoteUrls() {
    return Result.ok(this.remotes);
  }
}

const ids = { n: 0, next() { return `p${++this.n}`; } };
const dto = { id: '', label: 'Trabajo', userName: 'Ana G.', email: 'ana@empresa.com', signByDefault: false, color: 2 };

describe('F-20 Perfiles (aplicación)', () => {
  it('crea, aplica a un repo y detecta el perfil activo', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    const git = new FakeGitIdentity();
    const saved = await new SaveProfileHandler(store, ids).handle(dto);
    expect(saved.ok).toBe(true);
    const id = saved.ok ? saved.value.id : '';

    const before = await new CurrentIdentityHandler(store, git).handle({ repo: '/w/api' });
    expect(before.ok && before.value).toMatchObject({ email: 'ana@personal.com', scope: 'global', profileId: null });

    await new ApplyProfileHandler(store, git).handle({ repo: '/w/api', profileId: id });
    const after = await new CurrentIdentityHandler(store, git).handle({ repo: '/w/api' });
    expect(after.ok && after.value).toMatchObject({ email: 'ana@empresa.com', scope: 'local', profileId: id });
  });

  it('F-20.3 sugiere perfil por regla', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    const saved = await new SaveProfileHandler(store, ids).handle(dto);
    const id = saved.ok ? saved.value.id : '';
    await new SaveRuleHandler(store).handle({ profileId: id, kind: 'path', pattern: '/w/**' });
    const r = await new CurrentIdentityHandler(store, new FakeGitIdentity()).handle({ repo: '/w/api' });
    expect(r.ok && r.value.suggestedProfileId).toBe(id);
  });

  it('rechaza email inválido', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    const r = await new SaveProfileHandler(store, ids).handle({ ...dto, email: 'ana@' });
    expect(!r.ok && r.error.code).toBe('identity.invalid-email');
  });

  it('aplicar un perfil inexistente falla', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    const r = await new ApplyProfileHandler(store, new FakeGitIdentity()).handle({ repo: '/r', profileId: 'nope' });
    expect(!r.ok && r.error.code).toBe('identity.unknown-profile');
  });
});
