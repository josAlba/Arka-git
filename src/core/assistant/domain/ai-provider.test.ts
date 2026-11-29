import { AiProviderConfig, AI_PROVIDERS } from './ai-provider';

describe('F-12.1 AiProviderConfig', () => {
  it('OpenRouter es el proveedor recomendado y está disponible', () => {
    expect(AI_PROVIDERS.openrouter.recommended).toBe(true);
    expect(AI_PROVIDERS.openrouter.defaultModel).toBeTruthy();
  });
  it('requiere modelo', () => {
    const r = AiProviderConfig.create({ kind: 'openrouter', model: ' ' });
    expect(r.ok).toBe(false);
    if (!r.ok) expect(r.error.code).toBe('ai.model-required');
  });
  it('rechaza proveedor desconocido', () => {
    expect(AiProviderConfig.create({ kind: 'nope' as never, model: 'x' }).ok).toBe(false);
  });
  it('baseUrl opcional solo https', () => {
    expect(AiProviderConfig.create({ kind: 'openai', model: 'm', baseUrl: 'http://x.com' }).ok).toBe(false);
    expect(AiProviderConfig.create({ kind: 'openai', model: 'm', baseUrl: 'https://x.com/v1' }).ok).toBe(true);
  });
  it('valida formato básico de la clave por proveedor', () => {
    expect(AiProviderConfig.looksLikeApiKey('openrouter', 'sk-or-v1-abc123456789')).toBe(true);
    expect(AiProviderConfig.looksLikeApiKey('anthropic', 'sk-ant-abc123456789')).toBe(true);
    expect(AiProviderConfig.looksLikeApiKey('openai', 'hola')).toBe(false);
  });
});
