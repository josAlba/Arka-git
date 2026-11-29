import OpenAI from 'openai';
import { Result } from '../../shared/domain/result';
import type { AiModelDto } from '../../../shared/contract';
import type { AiCompletionPort, CompletionRequest } from '../application/ports';
import { mapAiError } from './ai-errors';

export type OpenAIFactory = (opts: { apiKey: string; baseURL?: string; defaultHeaders?: Record<string, string> }) => Pick<OpenAI, 'chat' | 'models'>;

const defaultFactory: OpenAIFactory = (opts) => new OpenAI({ ...opts, maxRetries: 2, timeout: 120_000 });

/** Proveedores con API compatible con OpenAI: OpenRouter (ADR-0004) y OpenAI. */
export class OpenAICompatibleProvider implements AiCompletionPort {
  constructor(
    readonly kind: 'openrouter' | 'openai',
    private readonly options: { baseURL?: string; headers?: Record<string, string>; label: string },
    private readonly factory: OpenAIFactory = defaultFactory,
  ) {}

  static openRouter(factory?: OpenAIFactory): OpenAICompatibleProvider {
    return new OpenAICompatibleProvider(
      'openrouter',
      { baseURL: 'https://openrouter.ai/api/v1', headers: { 'HTTP-Referer': 'https://github.com/josAlba/Arka-git', 'X-Title': 'Arka Git' }, label: 'OpenRouter' },
      factory,
    );
  }

  static openAI(factory?: OpenAIFactory): OpenAICompatibleProvider {
    return new OpenAICompatibleProvider('openai', { label: 'OpenAI' }, factory);
  }

  private client(apiKey: string) {
    return this.factory({ apiKey, baseURL: this.options.baseURL, defaultHeaders: this.options.headers });
  }

  async complete(req: CompletionRequest, apiKey: string, onDelta?: (t: string) => void, signal?: AbortSignal): Promise<Result<string>> {
    try {
      const stream = await this.client(apiKey).chat.completions.create(
        {
          model: req.model,
          stream: true,
          max_completion_tokens: req.maxTokens,
          messages: [{ role: 'system', content: req.system }, ...req.messages.map((m) => ({ role: m.role, content: m.content }))],
        },
        { signal },
      );
      let text = '';
      let finish: string | null = null;
      for await (const chunk of stream) {
        const choice = chunk.choices[0];
        const delta = choice?.delta?.content ?? '';
        if (delta) {
          text += delta;
          onDelta?.(delta);
        }
        if (choice?.finish_reason) finish = choice.finish_reason;
      }
      if (finish === 'content_filter') return Result.error('ai.refused', 'El modelo rechazó la petición (filtro de contenido)');
      if (!text.trim()) return Result.error('ai.empty-response', 'El modelo no devolvió texto');
      return Result.ok(text);
    } catch (e) {
      return Result.fail(mapAiError(e, this.options.label));
    }
  }

  async listModels(apiKey: string): Promise<Result<AiModelDto[]>> {
    try {
      const models: AiModelDto[] = [];
      for await (const m of this.client(apiKey).models.list()) {
        const extra = m as unknown as { name?: string; context_length?: number };
        models.push({ id: m.id, name: extra.name ?? m.id, contextLength: extra.context_length });
      }
      return Result.ok(models.sort((a, b) => a.id.localeCompare(b.id)));
    } catch (e) {
      return Result.fail(mapAiError(e, this.options.label));
    }
  }
}
