import { PromptBuilder, parseCommitSuggestion } from './prompt-builder';

const diff = (file: string, lines: number) =>
  `diff --git a/${file} b/${file}\n--- a/${file}\n+++ b/${file}\n@@ -1 +1 @@\n` + Array.from({ length: lines }, (_, i) => `+línea ${i}`).join('\n');

describe('F-12.2 PromptBuilder.commitMessage', () => {
  it('incluye el diff y pide formato estricto', () => {
    const p = PromptBuilder.commitMessage({ diff: diff('a.ts', 3), language: 'es', conventional: true });
    expect(p.system).toMatch(/Conventional Commits/);
    expect(p.system).toMatch(/español/);
    expect(p.messages[0]!.content).toContain('+línea 2');
  });
  it('excluye archivos sensibles y lockfiles indicándolo', () => {
    const p = PromptBuilder.commitMessage({ diff: diff('.env', 2) + '\n' + diff('package-lock.json', 2) + '\n' + diff('src/a.ts', 1), language: 'en', conventional: false });
    const content = p.messages[0]!.content;
    expect(content).not.toContain('a/.env');
    expect(content).toContain('Omitted files: .env, package-lock.json');
    expect(content).toContain('src/a.ts');
  });
  it('nunca trunca en silencio: marca las líneas omitidas', () => {
    const p = PromptBuilder.commitMessage({ diff: diff('big.ts', 5000), language: 'es', conventional: true, maxChars: 2000 });
    expect(p.messages[0]!.content.length).toBeLessThan(4000);
    expect(p.messages[0]!.content).toMatch(/\[… \d+ lines omitted\]/);
  });
});

describe('F-12.2 parseCommitSuggestion', () => {
  it('separa título y descripción', () => {
    expect(parseCommitSuggestion('feat(auth): añade login\n\n- Botón\n- Callback')).toEqual({
      summary: 'feat(auth): añade login',
      body: '- Botón\n- Callback',
    });
  });
  it('limpia vallas de código, comillas y prefijos', () => {
    expect(parseCommitSuggestion('```\n"fix: arregla x"\n```')).toEqual({ summary: 'fix: arregla x', body: '' });
    expect(parseCommitSuggestion('Commit message: fix: y')).toEqual({ summary: 'fix: y', body: '' });
  });
  it('ignora líneas vacías iniciales', () => {
    expect(parseCommitSuggestion('\n\n  chore: z  \n')).toEqual({ summary: 'chore: z', body: '' });
  });
});

describe('PromptBuilder.chat', () => {
  it('antepone el contexto adjunto al último mensaje del usuario', () => {
    const p = PromptBuilder.chat({
      repoName: 'arka',
      messages: [{ role: 'user', content: '¿Qué hace este cambio?' }],
      attachments: [{ label: 'Cambios staged', content: '+x' }],
    });
    expect(p.system).toContain('arka');
    expect(p.messages.at(-1)!.content).toContain('### Cambios staged');
    expect(p.messages.at(-1)!.content).toContain('¿Qué hace este cambio?');
  });
});
