import { CommitMessage } from './commit-message';

describe('F-04.4/F-04.5 CommitMessage', () => {
  it('rechaza resumen vacío', () => {
    const r = CommitMessage.create('   ', 'cuerpo');
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('commit.empty-summary');
  });
  it('compone resumen y cuerpo separados por línea en blanco', () => {
    const r = CommitMessage.create(' feat: login ', ' detalle \n');
    expect(r.ok && r.value.toString()).toBe('feat: login\n\ndetalle');
  });
  it('sin cuerpo solo devuelve el resumen', () => {
    const r = CommitMessage.create('fix: x', '');
    expect(r.ok && r.value.toString()).toBe('fix: x');
  });
  it('avisa si el resumen supera 72 caracteres o termina en punto', () => {
    const r = CommitMessage.create('a'.repeat(73) + '.', '');
    expect(r.ok && r.value.warnings).toEqual(['summary-too-long', 'summary-ends-with-period']);
  });
  it('rechaza resumen multilínea', () => {
    expect(CommitMessage.create('a\nb', '').ok).toBe(false);
  });
  it('parsea Conventional Commits', () => {
    const r = CommitMessage.create('feat(auth)!: añade login', '');
    expect(r.ok && r.value.conventional).toEqual({ type: 'feat', scope: 'auth', breaking: true, description: 'añade login' });
    const plain = CommitMessage.create('Arregla cosas', '');
    expect(plain.ok && plain.value.conventional).toBeNull();
  });
  it('parse separa un mensaje completo', () => {
    const m = CommitMessage.parse('fix: a\n\nlinea 1\nlinea 2');
    expect(m.ok && m.value.summary).toBe('fix: a');
    expect(m.ok && m.value.body).toBe('linea 1\nlinea 2');
  });
});
