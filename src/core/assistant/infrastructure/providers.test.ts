import { OpenAICompatibleProvider, type OpenAIFactory } from './openai-compatible-provider';
import { AnthropicProvider, type AnthropicFactory } from './anthropic-provider';
import type { AiCompletionPort } from '../application/ports';

const req = { model: 'm', system: 'sys', messages: [{ role: 'user' as const, content: 'hola' }], maxTokens: 100 };

/** Contract test compartido (constitución V-L): todo proveedor cumple el puerto. */
function aiCompletionContract(name: string, make: (mode: 'ok' | 'auth' | 'empty') => AiCompletionPort) {
  describe(`Contrato AiCompletionPort · ${name}`, () => {
    it('devuelve el texto completo y emite deltas', async () => {
      const deltas: string[] = [];
      const r = await make('ok').complete(req, 'key', (d) => deltas.push(d));
      expect(r).toEqual({ ok: true, value: 'Hola mundo' });
      expect(deltas.join('')).toBe('Hola mundo');
    });
    it('traduce 401 a ai.invalid-key', async () => {
      const r = await make('auth').complete(req, 'key');
      expect(!r.ok && r.error.code).toBe('ai.invalid-key');
    });
    it('respuesta vacía → ai.empty-response', async () => {
      const r = await make('empty').complete(req, 'key');
      expect(!r.ok && r.error.code).toBe('ai.empty-response');
    });
    it('lista modelos', async () => {
      const r = await make('ok').listModels('key');
      expect(r.ok && r.value.map((m) => m.id)).toEqual(['a/model']);
    });
  });
}

const authError = Object.assign(new Error('unauthorized'), { status: 401 });

async function* iter<T>(items: T[]) {
  for (const i of items) yield i;
}

const openAIFactory =
  (mode: 'ok' | 'auth' | 'empty', seen?: unknown[]): OpenAIFactory =>
  (opts) => {
    seen?.push(opts);
    return {
      chat: {
        completions: {
          create: async () => {
            if (mode === 'auth') throw authError;
            const parts = mode === 'ok' ? ['Hola', ' mundo'] : [];
            return iter([...parts.map((p) => ({ choices: [{ delta: { content: p }, finish_reason: null }] })), { choices: [{ delta: {}, finish_reason: 'stop' }] }]);
          },
        },
      },
      models: { list: () => iter([{ id: 'a/model', name: 'A' }]) },
    } as never;
  };

aiCompletionContract('OpenRouter', (mode) => OpenAICompatibleProvider.openRouter(openAIFactory(mode)));
aiCompletionContract('OpenAI', (mode) => OpenAICompatibleProvider.openAI(openAIFactory(mode)));

const anthropicFactory =
  (mode: 'ok' | 'auth' | 'empty', seen?: unknown[]): AnthropicFactory =>
  () =>
    ({
      beta: {
        messages: {
          stream: (params: unknown) => {
            seen?.push(params);
            const listeners: ((t: string) => void)[] = [];
            return {
              on: (_e: string, l: (t: string) => void) => listeners.push(l),
              finalMessage: async () => {
                if (mode === 'auth') throw authError;
                const parts = mode === 'ok' ? ['Hola', ' mundo'] : [];
                parts.forEach((p) => listeners.forEach((l) => l(p)));
                return { stop_reason: 'end_turn', content: parts.length ? [{ type: 'text', text: parts.join('') }] : [] };
              },
            };
          },
        },
      },
      models: { list: () => iter([{ id: 'a/model', display_name: 'A' }]) },
    }) as never;

aiCompletionContract('Anthropic', (mode) => new AnthropicProvider(anthropicFactory(mode)));

describe('Detalles por proveedor', () => {
  it('OpenRouter usa su baseURL y cabeceras de atribución', async () => {
    const seen: unknown[] = [];
    await OpenAICompatibleProvider.openRouter(openAIFactory('ok', seen)).complete(req, 'k');
    expect(seen[0]).toMatchObject({ apiKey: 'k', baseURL: 'https://openrouter.ai/api/v1', defaultHeaders: { 'X-Title': 'Arka Git' } });
  });
  it('Anthropic usa thinking adaptativo y fallback de servidor en modelos compatibles', async () => {
    const seen: unknown[] = [];
    await new AnthropicProvider(anthropicFactory('ok', seen)).complete({ ...req, model: 'claude-opus-5-5' }, 'k');
    expect(seen[0]).toMatchObject({ model: 'claude-opus-5-5', thinking: { type: 'adaptive' }, fallbacks: 'default', betas: ['server-side-fallback-2026-07-01'] });
  });
  it('Anthropic maneja refusal sin devolver contenido', async () => {
    const factory: AnthropicFactory = () =>
      ({ beta: { messages: { stream: () => ({ on: () => {}, finalMessage: async () => ({ stop_reason: 'refusal', content: [] }) }) } } }) as never;
    const r = await new AnthropicProvider(factory).complete(req, 'k');
    expect(!r.ok && r.error.code).toBe('ai.refused');
  });
});
