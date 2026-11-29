import { Result } from '../../shared/domain/result';
import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import { DEFAULT_AI_SETTINGS, type AiCompletionPort, type AiSettingsState } from './ports';
import { AiProviderRegistry, ChatHandler, ConfigureProviderHandler, GenerateCommitMessageHandler, ListModelsHandler, UpdateAiPreferencesHandler } from './handlers';

const secrets = () => {
  const m = new Map<string, string>();
  return { get: async (k: string) => m.get(k) ?? null, set: async (k: string, v: string) => void m.set(k, v), delete: async (k: string) => void m.delete(k) };
};
const port = (reply: Awaited<ReturnType<AiCompletionPort['complete']>>): AiCompletionPort => ({ kind: 'openrouter', complete: async () => reply, listModels: async () => Result.ok([]) });
const source = { stagedDiff: async () => Result.ok('diff --git a/a b/a\n+x'), unstagedDiff: async () => Result.ok(''), commitPatch: async () => Result.ok('p'), fileContent: async () => Result.ok('f') };

async function configured(reply: Awaited<ReturnType<AiCompletionPort['complete']>>) {
  const store = new InMemoryDocumentStore<AiSettingsState>(DEFAULT_AI_SETTINGS);
  const s = secrets();
  await new ConfigureProviderHandler(store, s).handle({ kind: 'openrouter', model: 'm', apiKey: 'sk-or-v1-123456789012', activate: true });
  return { store, s, registry: new AiProviderRegistry([port(reply)]) };
}

describe('Asistente: casos límite', () => {
  it('propaga errores del proveedor y respuestas vacías', async () => {
    let c = await configured(Result.error('ai.invalid-key', 'x'));
    let r = await new GenerateCommitMessageHandler(c.store, c.s, c.registry, source).handle({ repo: '/r' });
    expect(!r.ok && r.error.code).toBe('ai.invalid-key');
    c = await configured(Result.ok('   '));
    r = await new GenerateCommitMessageHandler(c.store, c.s, c.registry, source).handle({ repo: '/r' });
    expect(!r.ok && r.error.code).toBe('ai.empty-response');
  });

  it('chat valida mensajes y resuelve todos los tipos de adjunto', async () => {
    const c = await configured(Result.ok('ok'));
    const h = new ChatHandler(c.store, c.s, c.registry, source);
    expect((await h.handle({ messages: [] , attachments: [] })).ok).toBe(false);
    const r = await h.handle({ repo: '/r', messages: [{ role: 'user', content: 'hola' }], attachments: [{ kind: 'staged' }, { kind: 'commit', ref: 'abcdef1' }, { kind: 'file', ref: 'a.ts' }] });
    expect(r).toEqual(Result.ok('ok'));
  });

  it('preferencias, modelo inválido y lista de modelos sin clave', async () => {
    const store = new InMemoryDocumentStore<AiSettingsState>(DEFAULT_AI_SETTINGS);
    await new UpdateAiPreferencesHandler(store).handle({ language: 'en', conventionalCommits: false });
    expect((await store.load()).language).toBe('en');
    expect((await new ConfigureProviderHandler(store, secrets()).handle({ kind: 'openrouter', model: ' ', apiKey: 'k', activate: true })).ok).toBe(false);
    expect((await new ConfigureProviderHandler(store, secrets()).handle({ kind: 'openrouter', model: 'm', apiKey: ' ', activate: true })).ok).toBe(false);
    const models = await new ListModelsHandler(secrets(), new AiProviderRegistry([port(Result.ok(''))])).handle({ kind: 'openrouter' });
    expect(models.ok && models.value[0]!.id).toBe('anthropic/claude-opus-5.5');
    expect((await new ListModelsHandler(secrets(), new AiProviderRegistry([])).handle({ kind: 'openrouter' })).ok).toBe(false);
  });
});
