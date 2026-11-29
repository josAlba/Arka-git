import { Result } from '../../shared/domain/result';

export type AiProviderKind = 'openrouter' | 'anthropic' | 'openai';

export interface AiProviderInfo {
  kind: AiProviderKind;
  label: string;
  recommended: boolean;
  defaultModel: string;
  keyUrl: string;
  keyPrefix: string;
  description: string;
}

export const AI_PROVIDERS: Record<AiProviderKind, AiProviderInfo> = {
  openrouter: {
    kind: 'openrouter',
    label: 'OpenRouter',
    recommended: true,
    defaultModel: 'anthropic/claude-opus-5.5',
    keyUrl: 'https://openrouter.ai/keys',
    keyPrefix: 'sk-or-',
    description: 'Una sola clave para cientos de modelos (Claude, GPT, Gemini, Llama…).',
  },
  anthropic: {
    kind: 'anthropic',
    label: 'Anthropic (Claude)',
    recommended: false,
    defaultModel: 'claude-opus-5-5',
    keyUrl: 'https://console.anthropic.com/settings/keys',
    keyPrefix: 'sk-ant-',
    description: 'Modelos Claude directamente desde Anthropic.',
  },
  openai: {
    kind: 'openai',
    label: 'OpenAI (GPT)',
    recommended: false,
    defaultModel: 'gpt-5',
    keyUrl: 'https://platform.openai.com/api-keys',
    keyPrefix: 'sk-',
    description: 'Modelos GPT de OpenAI.',
  },
};

export interface AiProviderConfigProps {
  kind: AiProviderKind;
  model: string;
  baseUrl?: string;
}

export class AiProviderConfig {
  private constructor(readonly props: Readonly<AiProviderConfigProps>) {}

  static create(p: AiProviderConfigProps): Result<AiProviderConfig> {
    if (!(p.kind in AI_PROVIDERS)) return Result.error('ai.unknown-provider', `Proveedor desconocido: ${p.kind}`);
    if (!p.model?.trim()) return Result.error('ai.model-required', 'Elige un modelo');
    if (p.baseUrl && !/^https:\/\/[^\s]+$/.test(p.baseUrl)) return Result.error('ai.invalid-base-url', 'La URL base debe empezar por https://');
    return Result.ok(new AiProviderConfig({ kind: p.kind, model: p.model.trim(), baseUrl: p.baseUrl || undefined }));
  }

  static looksLikeApiKey(kind: AiProviderKind, key: string): boolean {
    const k = key.trim();
    return k.length >= 16 && !/\s/.test(k) && k.startsWith(AI_PROVIDERS[kind].keyPrefix);
  }
}
