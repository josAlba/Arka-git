import { Result } from '../../shared/domain/result';
import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import { DeleteProfileHandler, DeleteRuleHandler, ListProfilesHandler, SaveProfileHandler, SaveRuleHandler, CurrentIdentityHandler, type ProfilesSnapshot } from './handlers';

const ids = { next: () => 'p1' };
const base = { id: '', label: 'Trabajo', userName: 'Ana', email: 'ana@x.com', signByDefault: false, color: 0 };

describe('F-20 gestión de perfiles y reglas', () => {
  it('lista, borra reglas y perfiles', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    await new SaveProfileHandler(store, ids).handle(base);
    expect((await new SaveRuleHandler(store).handle({ profileId: 'nope', kind: 'path', pattern: '/x' })).ok).toBe(false);
    expect((await new SaveRuleHandler(store).handle({ profileId: 'p1', kind: 'path', pattern: '  ' })).ok).toBe(false);
    await new SaveRuleHandler(store).handle({ profileId: 'p1', kind: 'path', pattern: '/w/**' });
    let list = await new ListProfilesHandler(store).handle();
    expect(list.ok && list.value.rules).toHaveLength(1);
    await new DeleteRuleHandler(store).handle({ kind: 'path', pattern: '/w/**' });
    list = await new ListProfilesHandler(store).handle();
    expect(list.ok && list.value.rules).toHaveLength(0);
    await new DeleteProfileHandler(store).handle({ id: 'p1' });
    list = await new ListProfilesHandler(store).handle();
    expect(list.ok && list.value.profiles).toHaveLength(0);
  });

  it('etiquetas duplicadas se rechazan', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    let n = 0;
    const seq = { next: () => `p${++n}` };
    await new SaveProfileHandler(store, seq).handle(base);
    const r = await new SaveProfileHandler(store, seq).handle({ ...base, email: 'otro@x.com' });
    expect(!r.ok && r.error.code).toBe('identity.duplicate-label');
  });

  it('identidad sin configurar y errores de git', async () => {
    const store = new InMemoryDocumentStore<ProfilesSnapshot>({ profiles: [], rules: [] });
    const none = { read: async () => Result.ok({ local: { userName: null, email: null }, global: { userName: null, email: null } }), writeLocal: async () => Result.void(), remoteUrls: async () => Result.ok([]) };
    const r = await new CurrentIdentityHandler(store, none).handle({ repo: '/r' });
    expect(r.ok && r.value.scope).toBe('none');
    const broken = { ...none, read: async () => Result.error<never>('git.failed', 'x') };
    expect((await new CurrentIdentityHandler(store, broken).handle({ repo: '/r' })).ok).toBe(false);
  });
});
