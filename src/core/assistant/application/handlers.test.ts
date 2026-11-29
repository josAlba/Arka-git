import { Result } from '../../shared/domain/result';
import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import type { AiCompletionPort, CompletionRequest, RepoTextSource, SecretStore } from './ports';
import { DEFAULT_AI_SETTINGS, type AiSettingsState } from './ports';
import {
  AiProviderRegistry,
  AiSettingsQueryHandler,
  ChatHandler,
  ConfigureProviderHandler,
  GenerateCommitMessageHandler,
  ListModelsHandler,
  TestConnectionHandler,
} from './handlers';

class MemorySecrets implements SecretStore {
  data = new Map<string, string>();
  async get(k: string) {
    return this.data.get(k) ?? null;
  }
  async set(k: string, v: string) {
    this.data.set(k, v);
  }
  async delete(k: string) {
    this.data.delete(k);
  }
}

class FakeAi implements AiCompletionPort {
  readonly kind = 'openrouter' as const;
  requests: { req: CompletionRequest; key: string }[] = [];
  reply = 'feat(ui): añade botón\n\n- Detalle';
  async complete(req: CompletionRequest, key: string, onDelta?: (t: string) => void) {
    this.requests.push({ req, key });
    for (const part of this.reply.split(' ')) onDelta?.(part + ' ');
    return Result.ok(this.reply);
  }
  async listModels() {
    return Result.ok([{ id: 'm1', name: 'Modelo 1' }]);
  }
}

class FakeSource implements RepoTextSource {
  staged = 'diff --git a/a.ts b/a.ts\n+x';
  async stagedDiff() {
    return Result.ok(this.staged);
  }
  async unstagedDiff() {
    return Result.ok('diff --git a/b.ts b/b.ts\n+y');
  }
  async commitPatch() {
    return Result.ok('patch');
  }
  async fileContent() {
    return Result.ok('contenido');
  }
}

const setup = () => {
  const store = new InMemoryDocumentStore<AiSettingsState>(DEFAULT_AI_SETTINGS);
  const secrets = new MemorySecrets();
  const ai = new FakeAi();
  const registry = new AiProviderRegistry([ai]);
  return { store, secrets, ai, registry, source: new FakeSource() };
};

describe('F-12 Asistente IA (aplicación)', () => {
  it('F-12.1 configurar guarda la clave en SecretStore y activa el proveedor', async () => {
    const { store, secrets } = setup();
    const r = await new ConfigureProviderHandler(store, secrets).handle({ kind: 'openrouter', model: 'anthropic/claude-opus-5.5', apiKey: 'sk-or-v1-xxxxxxxxxxxx', activate: true });
    expect(r.ok).toBe(true);
    expect(await secrets.get('ai.openrouter.apiKey')).toBe('sk-or-v1-xxxxxxxxxxxx');
    const s = await new AiSettingsQueryHandler(store, secrets).handle();
    expect(s.ok && s.value.activeProvider).toBe('openrouter');
    expect(s.ok && s.value.providers.find((p) => p.kind === 'openrouter')!.configured).toBe(true);
    expect(JSON.stringify(s)).not.toContain('sk-or-v1'); // la clave nunca sale hacia la UI
  });

  it('F-12.1 exige clave la primera vez', async () => {
    const { store, secrets } = setup();
    const r = await new ConfigureProviderHandler(store, secrets).handle({ kind: 'openrouter', model: 'm', activate: true });
    expect(!r.ok && r.error.code).toBe('ai.key-required');
  });

  it('F-12.2 sin proveedor configurado devuelve ai.not-configured', async () => {
    const { store, secrets, registry, source } = setup();
    const r = await new GenerateCommitMessageHandler(store, secrets, registry, source).handle({ repo: '/r' });
    expect(!r.ok && r.error.code).toBe('ai.not-configured');
  });

  it('F-12.2 genera título y descripción en streaming con el modelo configurado', async () => {
    const { store, secrets, registry, source, ai } = setup();
    await new ConfigureProviderHandler(store, secrets).handle({ kind: 'openrouter', model: 'x/model', apiKey: 'sk-or-v1-xxxxxxxxxxxx', activate: true });
    const chunks: string[] = [];
    const r = await new GenerateCommitMessageHandler(store, secrets, registry, source).handle({ repo: '/r' }, { sink: (c) => chunks.push(c) });
    expect(r.ok && r.value).toEqual({ summary: 'feat(ui): añade botón', body: '- Detalle' });
    expect(chunks.join('')).toContain('añade');
    expect(ai.requests[0]!.req.model).toBe('x/model');
    expect(ai.requests[0]!.req.system).toMatch(/español/);
  });

  it('F-12.2 sin cambios en staged no llama a la IA', async () => {
    const { store, secrets, registry, source, ai } = setup();
    await new ConfigureProviderHandler(store, secrets).handle({ kind: 'openrouter', model: 'm', apiKey: 'sk-or-v1-xxxxxxxxxxxx', activate: true });
    source.staged = '';
    const r = await new GenerateCommitMessageHandler(store, secrets, registry, source).handle({ repo: '/r' });
    expect(!r.ok && r.error.code).toBe('ai.nothing-staged');
    expect(ai.requests).toHaveLength(0);
  });

  it('F-12.7 chat adjunta contexto del repo', async () => {
    const { store, secrets, registry, source, ai } = setup();
    await new ConfigureProviderHandler(store, secrets).handle({ kind: 'openrouter', model: 'm', apiKey: 'sk-or-v1-xxxxxxxxxxxx', activate: true });
    const r = await new ChatHandler(store, secrets, registry, source).handle(
      { repo: '/r/arka', messages: [{ role: 'user', content: 'Explica' }], attachments: [{ kind: 'unstaged' }] },
      {},
    );
    expect(r.ok).toBe(true);
    expect(ai.requests[0]!.req.messages[0]!.content).toContain('Cambios sin preparar');
    expect(ai.requests[0]!.req.system).toContain('arka');
  });

  it('listar modelos y probar conexión', async () => {
    const { store, secrets, registry } = setup();
    await new ConfigureProviderHandler(store, secrets).handle({ kind: 'openrouter', model: 'm', apiKey: 'sk-or-v1-xxxxxxxxxxxx', activate: true });
    expect(await new ListModelsHandler(secrets, registry).handle({ kind: 'openrouter' })).toEqual(Result.ok([{ id: 'm1', name: 'Modelo 1' }]));
    let t = 0;
    const r = await new TestConnectionHandler(store, secrets, registry, () => (t += 120)).handle({ kind: 'openrouter' });
    expect(r).toEqual(Result.ok({ latencyMs: 120 }));
  });
});
