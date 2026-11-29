import type { Result } from '../../shared/domain/result';
import type { AiModelDto } from '../../../shared/contract';
import type { AiProviderKind } from '../domain/ai-provider';
import type { Prompt } from '../domain/prompt-builder';

export interface CompletionRequest extends Prompt {
  model: string;
}

/** Puerto único para todos los proveedores (ADR-0004). Sin estado: la clave llega en cada llamada. */
export interface AiCompletionPort {
  readonly kind: AiProviderKind;
  complete(req: CompletionRequest, apiKey: string, onDelta?: (text: string) => void, signal?: AbortSignal): Promise<Result<string>>;
  listModels(apiKey: string): Promise<Result<AiModelDto[]>>;
}

export interface SecretStore {
  get(key: string): Promise<string | null>;
  set(key: string, value: string): Promise<void>;
  delete(key: string): Promise<void>;
}

/** Fuente de texto del repo para dar contexto a la IA (adaptada desde version-control en el composition root). */
export interface RepoTextSource {
  stagedDiff(repo: string): Promise<Result<string>>;
  unstagedDiff(repo: string): Promise<Result<string>>;
  commitPatch(repo: string, hash: string): Promise<Result<string>>;
  fileContent(repo: string, path: string): Promise<Result<string>>;
}

export interface AiSettingsState {
  activeProvider: AiProviderKind | null;
  models: Partial<Record<AiProviderKind, string>>;
  language: 'es' | 'en';
  conventionalCommits: boolean;
}

export const DEFAULT_AI_SETTINGS: AiSettingsState = { activeProvider: null, models: {}, language: 'es', conventionalCommits: true };
export const secretKey = (kind: AiProviderKind) => `ai.${kind}.apiKey`;
