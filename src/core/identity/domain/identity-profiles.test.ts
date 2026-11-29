import { EmailAddress, IdentityProfile, IdentityProfiles } from './identity-profiles';

const profile = (id: string, email: string) => {
  const r = IdentityProfile.create({ id, label: id, userName: 'Ana', email, signByDefault: false, color: 0 });
  if (!r.ok) throw new Error(r.error.message);
  return r.value;
};

describe('F-20 Perfiles de identidad', () => {
  it.each(['ana@x.com', 'a.b+c@sub.dominio.es'])('EmailAddress acepta %s', (e) => expect(EmailAddress.create(e).ok).toBe(true));
  it.each(['', 'ana@', '@x.com', 'ana x@y.com', 'ana@x'])('EmailAddress rechaza "%s"', (e) => {
    const r = EmailAddress.create(e);
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('identity.invalid-email');
  });

  it('IdentityProfile exige etiqueta y nombre', () => {
    const r = IdentityProfile.create({ id: '1', label: ' ', userName: 'A', email: 'a@b.co', signByDefault: false, color: 0 });
    expect(r.ok).toBe(false);
  });

  it('IdentityProfile exige formato si hay clave de firma', () => {
    const r = IdentityProfile.create({ id: '1', label: 'L', userName: 'A', email: 'a@b.co', signingKey: 'ABC', signByDefault: true, color: 0 });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('identity.signing-format-required');
  });

  it('las etiquetas son únicas', () => {
    const set = IdentityProfiles.empty().save(profile('Trabajo', 'a@empresa.com'));
    const dup = IdentityProfile.create({ id: 'otro', label: 'trabajo', userName: 'B', email: 'b@c.co', signByDefault: false, color: 1 });
    const r = set.ok && dup.ok ? set.value.save(dup.value) : null;
    expect(r && r.ok).toBe(false);
  });

  it('save actualiza un perfil existente por id', () => {
    const a = IdentityProfiles.empty().save(profile('p1', 'a@x.com'));
    const b = a.ok ? a.value.save(profile('p1', 'nuevo@x.com')) : a;
    expect(b.ok && b.value.list()[0]!.email).toBe('nuevo@x.com');
  });

  describe('F-20.3 resolveFor (reglas)', () => {
    const build = () => {
      let s = IdentityProfiles.empty();
      for (const p of [profile('work', 'a@empresa.com'), profile('oss', 'a@personal.com'), profile('client', 'a@cliente.com')]) {
        const r = s.save(p);
        if (r.ok) s = r.value;
      }
      return s
        .addRule({ profileId: 'work', kind: 'path', pattern: '/Users/ana/work/**' })
        .addRule({ profileId: 'client', kind: 'path', pattern: '/Users/ana/work/cliente/**' })
        .addRule({ profileId: 'oss', kind: 'remote', pattern: 'github.com/ana/*' });
    };

    it('gana el patrón de ruta más específico', () => {
      expect(build().resolveFor({ path: '/Users/ana/work/cliente/api', remotes: [] })?.id).toBe('client');
      expect(build().resolveFor({ path: '/Users/ana/work/web', remotes: [] })?.id).toBe('work');
    });
    it('las reglas de remoto tienen prioridad sobre las de ruta', () => {
      expect(build().resolveFor({ path: '/Users/ana/work/web', remotes: ['git@github.com:ana/lib.git'] })?.id).toBe('oss');
    });
    it('devuelve null si nada coincide', () => {
      expect(build().resolveFor({ path: '/tmp/x', remotes: [] })).toBeNull();
    });
    it('borrar un perfil elimina sus reglas', () => {
      const s = build().remove('work');
      expect(s.rules.some((r) => r.profileId === 'work')).toBe(false);
    });
  });
});
