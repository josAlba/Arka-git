import Anthropic from '@anthropic-ai/sdk';
import { Result } from '../../shared/domain/result';
import type { AiModelDto } from '../../../shared/contract';
import type { AiCompletionPort, CompletionRequest } from '../application/ports';
import { mapAiError } from './ai-errors';

export type AnthropicFactory = (apiKey: string) => Pick<Anthropic, 'beta' | 'models'>;

const defaultFactory: AnthropicFactory = (apiKey) => new Anthropic({ apiKey, maxRetries: 2 });

/** Modelos que admiten el fallback de servidor ante rechazos (refusal). */
const FALLBACK_MODELS = new Set(['claude-fable-5-2', 'claude-fable-5-1', 'claude-opus-5-5', 'claude-opus-5', 'claude-sonnet-5-5']);

/** Claude vía SDK oficial (ADR-0004). Streaming + thinking adaptativo. */
export class AnthropicProvider implements AiCompletionPort {
  readonly kind = 'anthropic' as const;

  constructor(private readonly factory: AnthropicFactory = defaultFactory) {}

  async complete(req: CompletionRequest, apiKey: string, onDelta?: (t: string) => void, signal?: AbortSignal): Promise<Result<string>> {
    try {
      const useFallback = FALLBACK_MODELS.has(req.model);
      const stream = this.factory(apiKey).beta.messages.stream(
        {
          model: req.model,
          // el thinking adaptativo consume parte de max_tokens: dejamos margen
          max_tokens: Math.max(req.maxTokens * 4, 8000),
          system: req.system,
          messages: req.messages.map((m) => ({ role: m.role, content: m.content })),
          thinking: { type: 'adaptive' },
          output_config: { effort: req.maxTokens <= 1024 ? 'low' : 'medium' },
          ...(useFallback ? { betas: ['server-side-fallback-2026-07-01'], fallbacks: 'default' as const } : {}),
        },
        { signal },
      );
      stream.on('text', (t) => onDelta?.(t));
      const message = await stream.finalMessage();
      if (message.stop_reason === 'refusal') return Result.error('ai.refused', 'Claude ha rechazado esta petición');
      const text = message.content.flatMap((b) => (b.type === 'text' ? [b.text] : [])).join('');
      if (!text.trim()) return Result.error('ai.empty-response', 'Claude no devolvió texto');
      return Result.ok(text);
    } catch (e) {
      return Result.fail(mapAiError(e, 'Anthropic'));
    }
  }

  async listModels(apiKey: string): Promise<Result<AiModelDto[]>> {
    try {
      const models: AiModelDto[] = [];
      for await (const m of this.factory(apiKey).models.list()) {
        models.push({ id: m.id, name: m.display_name ?? m.id, contextLength: (m as { max_input_tokens?: number }).max_input_tokens });
      }
      return Result.ok(models);
    } catch (e) {
      return Result.fail(mapAiError(e, 'Anthropic'));
    }
  }
}
