import { Result } from '../../shared/domain/result';
import type { Handler, HandlerContext } from '../../shared/application/bus';
import type { DocumentStore } from '../../shared/application/key-value-store';
import type { AiModelDto, AiSettingsDto, ChatAttachmentDto, CommandMap, CommitSuggestionDto, QueryMap } from '../../../shared/contract';
import { AI_PROVIDERS, AiProviderConfig, type AiProviderKind } from '../domain/ai-provider';
import { PromptBuilder, parseCommitSuggestion, type Prompt } from '../domain/prompt-builder';
import { secretKey, type AiCompletionPort, type AiSettingsState, type RepoTextSource, type SecretStore } from './ports';

export type AiSettingsStore = DocumentStore<AiSettingsState>;

export class AiProviderRegistry {
  private readonly byKind: Map<AiProviderKind, AiCompletionPort>;
  constructor(providers: AiCompletionPort[]) {
    this.byKind = new Map(providers.map((p) => [p.kind, p]));
  }
  get(kind: AiProviderKind): AiCompletionPort | undefined {
    return this.byKind.get(kind);
  }
}

/** Resuelve proveedor activo + modelo + clave, o un error que la UI usa para abrir el wizard (F-12.1). */
async function activeProvider(store: AiSettingsStore, secrets: SecretStore, registry: AiProviderRegistry, kind?: AiProviderKind) {
  const settings = await store.load();
  const k = kind ?? settings.activeProvider;
  if (!k) return Result.error<never>('ai.not-configured', 'Configura un proveedor de IA para usar esta función');
  const port = registry.get(k);
  const key = await secrets.get(secretKey(k));
  if (!port || !key) return Result.error<never>('ai.not-configured', `Falta la clave API de ${AI_PROVIDERS[k].label}`);
  return Result.ok({ port, key, model: settings.models[k] ?? AI_PROVIDERS[k].defaultModel, settings });
}

async function run(
  ctx: { store: AiSettingsStore; secrets: SecretStore; registry: AiProviderRegistry },
  prompt: Prompt,
  hctx: HandlerContext,
): Promise<Result<string>> {
  const active = await activeProvider(ctx.store, ctx.secrets, ctx.registry);
  if (!active.ok) return active;
  return active.value.port.complete({ ...prompt, model: active.value.model }, active.value.key, hctx.sink, hctx.signal);
}

export class AiSettingsQueryHandler implements Handler<void, AiSettingsDto> {
  constructor(
    private readonly store: AiSettingsStore,
    private readonly secrets: SecretStore,
  ) {}
  async handle(): Promise<Result<AiSettingsDto>> {
    const s = await this.store.load();
    const providers = await Promise.all(
      Object.values(AI_PROVIDERS).map(async (info) => ({
        kind: info.kind,
        label: info.label,
        recommended: info.recommended,
        defaultModel: info.defaultModel,
        keyUrl: info.keyUrl,
        description: info.description,
        configured: Boolean(await this.secrets.get(secretKey(info.kind))),
        model: s.models[info.kind] ?? null,
      })),
    );
    return Result.ok({ activeProvider: s.activeProvider, providers, language: s.language, conventionalCommits: s.conventionalCommits });
  }
}

export class ConfigureProviderHandler implements Handler<CommandMap['assistant.configure']['payload'], void> {
  constructor(
    private readonly store: AiSettingsStore,
    private readonly secrets: SecretStore,
  ) {}
  async handle(p: CommandMap['assistant.configure']['payload']): Promise<Result<void>> {
    const cfg = AiProviderConfig.create({ kind: p.kind, model: p.model });
    if (!cfg.ok) return cfg;
    if (p.apiKey !== undefined) {
      if (!p.apiKey.trim()) return Result.error('ai.key-required', 'Introduce la clave API');
      await this.secrets.set(secretKey(p.kind), p.apiKey.trim());
    } else if (!(await this.secrets.get(secretKey(p.kind)))) {
      return Result.error('ai.key-required', 'Introduce la clave API');
    }
    const s = await this.store.load();
    await this.store.save({
      ...s,
      models: { ...s.models, [p.kind]: cfg.value.props.model },
      activeProvider: p.activate ? p.kind : (s.activeProvider ?? p.kind),
    });
    return Result.void();
  }
}

export class UpdateAiPreferencesHandler implements Handler<CommandMap['assistant.updatePreferences']['payload'], void> {
  constructor(private readonly store: AiSettingsStore) {}
  async handle(p: CommandMap['assistant.updatePreferences']['payload']): Promise<Result<void>> {
    await this.store.save({ ...(await this.store.load()), language: p.language, conventionalCommits: p.conventionalCommits });
    return Result.void();
  }
}

export class TestConnectionHandler implements Handler<{ kind: AiProviderKind }, { latencyMs: number }> {
  constructor(
    private readonly store: AiSettingsStore,
    private readonly secrets: SecretStore,
    private readonly registry: AiProviderRegistry,
    private readonly now: () => number = () => Date.now(),
  ) {}
  async handle(p: { kind: AiProviderKind }): Promise<Result<{ latencyMs: number }>> {
    const active = await activeProvider(this.store, this.secrets, this.registry, p.kind);
    if (!active.ok) return active;
    const start = this.now();
    const r = await active.value.port.complete(
      { system: 'Reply with the single word: pong', messages: [{ role: 'user', content: 'ping' }], maxTokens: 16, model: active.value.model },
      active.value.key,
    );
    return r.ok ? Result.ok({ latencyMs: this.now() - start }) : r;
  }
}

export class ListModelsHandler implements Handler<{ kind: AiProviderKind }, AiModelDto[]> {
  constructor(
    private readonly secrets: SecretStore,
    private readonly registry: AiProviderRegistry,
  ) {}
  async handle(p: { kind: AiProviderKind }): Promise<Result<AiModelDto[]>> {
    const port = this.registry.get(p.kind);
    const key = await this.secrets.get(secretKey(p.kind));
    if (!port) return Result.error('ai.unknown-provider', 'Proveedor no disponible');
    if (!key) return Result.ok([{ id: AI_PROVIDERS[p.kind].defaultModel, name: AI_PROVIDERS[p.kind].defaultModel }]);
    return port.listModels(key);
  }
}

export class GenerateCommitMessageHandler implements Handler<QueryMap['assistant.generateCommitMessage']['payload'], CommitSuggestionDto> {
  constructor(
    private readonly store: AiSettingsStore,
    private readonly secrets: SecretStore,
    private readonly registry: AiProviderRegistry,
    private readonly source: RepoTextSource,
  ) {}
  async handle(p: { repo: string }, ctx: HandlerContext = {}): Promise<Result<CommitSuggestionDto>> {
    const diff = await this.source.stagedDiff(p.repo);
    if (!diff.ok) return diff;
    if (!diff.value.trim()) return Result.error('ai.nothing-staged', 'Añade cambios a staged para generar el mensaje');
    const settings = await this.store.load();
    const prompt = PromptBuilder.commitMessage({ diff: diff.value, language: settings.language, conventional: settings.conventionalCommits });
    const text = await run({ store: this.store, secrets: this.secrets, registry: this.registry }, prompt, ctx);
    if (!text.ok) return text;
    const suggestion = parseCommitSuggestion(text.value);
    if (!suggestion.summary) return Result.error('ai.empty-response', 'La IA no devolvió un mensaje. Prueba de nuevo u otro modelo.');
    return Result.ok(suggestion);
  }
}

export class ChatHandler implements Handler<QueryMap['assistant.chat']['payload'], string> {
  constructor(
    private readonly store: AiSettingsStore,
    private readonly secrets: SecretStore,
    private readonly registry: AiProviderRegistry,
    private readonly source: RepoTextSource,
  ) {}
  async handle(p: QueryMap['assistant.chat']['payload'], ctx: HandlerContext = {}): Promise<Result<string>> {
    if (!p.messages.length || p.messages.at(-1)!.role !== 'user') return Result.error('ai.invalid-chat', 'Escribe un mensaje');
    const attachments: { label: string; content: string }[] = [];
    if (p.repo) {
      for (const a of p.attachments) {
        const r = await this.resolve(p.repo, a);
        if (!r.ok) return r;
        attachments.push(r.value);
      }
    }
    const repoName = p.repo?.split(/[\\/]/).pop();
    return run({ store: this.store, secrets: this.secrets, registry: this.registry }, PromptBuilder.chat({ repoName, messages: p.messages, attachments }), ctx);
  }

  private async resolve(repo: string, a: ChatAttachmentDto): Promise<Result<{ label: string; content: string }>> {
    switch (a.kind) {
      case 'staged':
        return Result.map(await this.source.stagedDiff(repo), (content) => ({ label: 'Cambios en staged', content }));
      case 'unstaged':
        return Result.map(await this.source.unstagedDiff(repo), (content) => ({ label: 'Cambios sin preparar', content }));
      case 'commit':
        return Result.map(await this.source.commitPatch(repo, a.ref ?? 'HEAD'), (content) => ({ label: `Commit ${a.ref?.slice(0, 7)}`, content }));
      case 'file':
        return Result.map(await this.source.fileContent(repo, a.ref ?? ''), (content) => ({ label: `Archivo ${a.ref}`, content }));
    }
  }
}
