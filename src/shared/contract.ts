/**
 * Contrato IPC entre renderer y main (ADR-0003).
 * Es el ÚNICO módulo que el renderer puede importar del resto del sistema.
 * Solo tipos y datos planos serializables.
 */

// ───────────────────────────── Comunes ─────────────────────────────
export interface SerializedError {
  code: string;
  message: string;
  details?: Record<string, unknown>;
}
export type IpcResult<T> = { ok: true; value: T } | { ok: false; error: SerializedError };

export interface ValidationDto {
  valid: boolean;
  error?: string;
  warnings?: string[];
}

// ───────────────────────────── Workspace ─────────────────────────────
export interface RecentRepositoryDto {
  path: string;
  name: string;
  lastOpenedAt: string;
  favorite: boolean;
}

export interface ProjectSnapshotDto {
  path: string;
  name: string;
  exists: boolean;
  branch: string | null;
  dirtyCount: number;
  ahead: number;
  behind: number;
  upstream: string | null;
  lastCommit: { summary: string; date: string; author: string } | null;
  recentActivity: number[]; // 84 días, del más antiguo al más reciente
}

export interface InitRepositoryInput {
  parentDir: string;
  name: string;
  initialBranch: string;
  gitignoreTemplate: string | null;
  license: 'MIT' | 'Apache-2.0' | 'GPL-3.0' | null;
  withReadme: boolean;
  authorName?: string;
}

export interface CloneRepositoryInput {
  url: string;
  parentDir: string;
  directoryName: string;
  branch?: string;
  depth?: number;
}

// ───────────────────────────── Version control ─────────────────────────────
export interface HistoryFilterDto {
  text?: string;
  author?: string;
  branches?: string[];
  since?: string;
  until?: string;
  path?: string;
  hash?: string;
  merges?: 'all' | 'only' | 'exclude';
}

export interface RefLabelDto {
  name: string; // p. ej. "main" o "origin/main"
  kind: 'local' | 'remote' | 'tag' | 'head';
  /** Para ramas: existe en local y en remoto apuntando a este commit */
  location?: 'local' | 'remote' | 'both';
  isCurrent?: boolean;
}

export interface GraphEdgeDto {
  from: number;
  to: number;
  kind: 'straight' | 'merge' | 'fork';
}

export interface GraphRowDto {
  hash: string;
  shortHash: string;
  parents: string[];
  summary: string;
  authorName: string;
  authorEmail: string;
  date: string; // ISO
  refs: RefLabelDto[];
  lane: number;
  color: number;
  edges: GraphEdgeDto[];
  incoming: number[];
  width: number;
  /** Commit local aún no subido al upstream de la rama actual */
  unpushed: boolean;
  /** Commit del remoto aún no integrado en local */
  remoteOnly: boolean;
}

export interface GraphPageDto {
  rows: GraphRowDto[];
  hasMore: boolean;
  chips: { key: keyof HistoryFilterDto; label: string }[];
}

export interface CommitFileDto {
  path: string;
  originalPath?: string;
  status: 'A' | 'M' | 'D' | 'R' | 'C' | 'T' | 'U';
  additions: number;
  deletions: number;
}

export interface CommitDetailDto {
  hash: string;
  parents: string[];
  summary: string;
  body: string;
  authorName: string;
  authorEmail: string;
  authorDate: string;
  committerName: string;
  committerDate: string;
  files: CommitFileDto[];
}

export type FileStateDto =
  | 'unmodified'
  | 'modified'
  | 'added'
  | 'deleted'
  | 'renamed'
  | 'copied'
  | 'typechange'
  | 'untracked'
  | 'ignored'
  | 'conflicted';

export interface FileChangeDto {
  path: string;
  originalPath?: string;
  index: FileStateDto;
  worktree: FileStateDto;
}

export interface StatusDto {
  branch: string | null;
  detached: boolean;
  head: string | null;
  upstream: string | null;
  ahead: number;
  behind: number;
  staged: FileChangeDto[];
  unstaged: FileChangeDto[];
  conflicted: FileChangeDto[];
  operation: 'merge' | 'rebase' | 'cherry-pick' | 'revert' | null;
  canCommit: boolean;
}

export interface BranchDto {
  name: string;
  shortName: string;
  kind: 'local' | 'remote';
  remote?: string;
  head: string;
  isCurrent: boolean;
  upstream: string | null;
  ahead: number;
  behind: number;
  /** Para locales: tiene rama remota equivalente. Para remotas: tiene rama local que la sigue. */
  counterpart: boolean;
}

export interface BranchesDto {
  local: BranchDto[];
  remote: BranchDto[];
  tags: { name: string; head: string }[];
  remotes: { name: string; url: string }[];
}

export interface AuthorDto {
  name: string;
  email: string;
  commits: number;
}

// ───────────────────────────── Insights ─────────────────────────────
export interface ActivityCellDto {
  date: string;
  count: number;
  level: 0 | 1 | 2 | 3 | 4;
  inRange: boolean;
}

export interface ActivityDto {
  weeks: ActivityCellDto[][];
  total: number;
  max: number;
  busiestDay: { date: string; count: number } | null;
  streaks: { current: number; longest: number };
  topAuthors: AuthorDto[];
}

// ───────────────────────────── Identity ─────────────────────────────
export interface IdentityProfileDto {
  id: string;
  label: string;
  userName: string;
  email: string;
  signingKey?: string;
  signingFormat?: 'gpg' | 'ssh';
  signByDefault: boolean;
  color: number;
}

export interface ProfileRuleDto {
  profileId: string;
  kind: 'path' | 'remote';
  pattern: string;
}

export interface CurrentIdentityDto {
  userName: string | null;
  email: string | null;
  scope: 'local' | 'global' | 'none';
  profileId: string | null;
  suggestedProfileId: string | null;
}

// ───────────────────────────── Assistant ─────────────────────────────
export type AiProviderKindDto = 'openrouter' | 'anthropic' | 'openai';

export interface AiProviderInfoDto {
  kind: AiProviderKindDto;
  label: string;
  recommended: boolean;
  defaultModel: string;
  keyUrl: string;
  description: string;
  configured: boolean;
  model: string | null;
}

export interface AiSettingsDto {
  activeProvider: AiProviderKindDto | null;
  providers: AiProviderInfoDto[];
  language: 'es' | 'en';
  conventionalCommits: boolean;
}

export interface AiModelDto {
  id: string;
  name: string;
  contextLength?: number;
}

export interface CommitSuggestionDto {
  summary: string;
  body: string;
}

export interface ChatMessageDto {
  role: 'user' | 'assistant';
  content: string;
}

export type ChatAttachmentKind = 'staged' | 'unstaged' | 'commit' | 'file';
export interface ChatAttachmentDto {
  kind: ChatAttachmentKind;
  ref?: string;
}

// ───────────────────────────── Settings ─────────────────────────────
export interface AppSettingsDto {
  theme: 'dark' | 'light' | 'system';
  language: 'es' | 'en';
  gitPath: string;
  pullMode: 'merge' | 'rebase';
  worktreesBaseDir: string | null;
}

export interface EnvironmentDto {
  gitVersion: string | null;
  ghVersion: string | null;
  platform: string;
  appVersion: string;
  homeDir: string;
}

// ───────────────────────────── Mapas CQRS ─────────────────────────────
type Repo = { repo: string };

export interface QueryMap {
  'system.environment': { payload: void; result: EnvironmentDto };
  'workspace.recents': { payload: void; result: RecentRepositoryDto[] };
  'workspace.snapshot': { payload: { path: string }; result: ProjectSnapshotDto };
  'workspace.inspect': { payload: { path: string }; result: { isRepository: boolean; root: string | null } };
  'workspace.validateCloneUrl': { payload: { url: string }; result: ValidationDto & { suggestedName?: string } };
  'vc.history': { payload: Repo & { filter: HistoryFilterDto; skip: number; limit: number }; result: GraphPageDto };
  'vc.commit': { payload: Repo & { hash: string }; result: CommitDetailDto };
  'vc.commitFileDiff': { payload: Repo & { hash: string; path: string }; result: string };
  'vc.status': { payload: Repo; result: StatusDto };
  'vc.diff': { payload: Repo & { path: string; staged: boolean }; result: string };
  'vc.branches': { payload: Repo; result: BranchesDto };
  'vc.authors': { payload: Repo; result: AuthorDto[] };
  'vc.validateBranchName': { payload: { name: string }; result: ValidationDto };
  'vc.validateCommitMessage': { payload: { summary: string; body: string }; result: ValidationDto };
  'insights.activity': { payload: Repo & { author?: string; end?: string }; result: ActivityDto };
  'identity.profiles': { payload: void; result: { profiles: IdentityProfileDto[]; rules: ProfileRuleDto[] } };
  'identity.current': { payload: Repo; result: CurrentIdentityDto };
  'assistant.settings': { payload: void; result: AiSettingsDto };
  'assistant.models': { payload: { kind: AiProviderKindDto }; result: AiModelDto[] };
  'assistant.generateCommitMessage': { payload: Repo; result: CommitSuggestionDto };
  'assistant.chat': { payload: Partial<Repo> & { messages: ChatMessageDto[]; attachments: ChatAttachmentDto[] }; result: string };
  'settings.get': { payload: void; result: AppSettingsDto };
}

export interface CommandMap {
  'workspace.open': { payload: { path: string }; result: RecentRepositoryDto };
  'workspace.init': { payload: InitRepositoryInput; result: { path: string } };
  'workspace.clone': { payload: CloneRepositoryInput; result: { path: string } };
  'workspace.toggleFavorite': { payload: { path: string }; result: void };
  'workspace.remove': { payload: { path: string }; result: void };
  'vc.stage': { payload: Repo & { paths: string[] }; result: void };
  'vc.unstage': { payload: Repo & { paths: string[] }; result: void };
  'vc.discard': { payload: Repo & { paths: string[] }; result: void };
  'vc.commit': { payload: Repo & { summary: string; body: string; amend: boolean }; result: { hash: string } };
  'vc.checkout': { payload: Repo & { ref: string }; result: void };
  'vc.createBranch': { payload: Repo & { name: string; from: string; checkout: boolean }; result: void };
  'vc.deleteBranch': { payload: Repo & { name: string; force: boolean }; result: void };
  'vc.fetch': { payload: Repo; result: void };
  'vc.pull': { payload: Repo & { rebase: boolean }; result: void };
  'vc.push': { payload: Repo & { setUpstream: boolean }; result: void };
  'identity.saveProfile': { payload: IdentityProfileDto; result: { id: string } };
  'identity.deleteProfile': { payload: { id: string }; result: void };
  'identity.saveRule': { payload: ProfileRuleDto; result: void };
  'identity.deleteRule': { payload: Omit<ProfileRuleDto, 'profileId'>; result: void };
  'identity.apply': { payload: Repo & { profileId: string }; result: void };
  'assistant.configure': {
    payload: { kind: AiProviderKindDto; model: string; apiKey?: string; activate: boolean };
    result: void;
  };
  'assistant.updatePreferences': { payload: { language: 'es' | 'en'; conventionalCommits: boolean }; result: void };
  'assistant.testConnection': { payload: { kind: AiProviderKindDto }; result: { latencyMs: number } };
  'settings.update': { payload: Partial<AppSettingsDto>; result: void };
}

export type QueryType = keyof QueryMap;
export type CommandType = keyof CommandMap;

/** API que el preload expone en `window.arka`. */
export interface ArkaApi {
  query<K extends QueryType>(type: K, payload: QueryMap[K]['payload']): Promise<IpcResult<QueryMap[K]['result']>>;
  command<K extends CommandType>(type: K, payload: CommandMap[K]['payload']): Promise<IpcResult<CommandMap[K]['result']>>;
  /** Ejecuta una query o command en streaming; `onChunk` recibe fragmentos (texto IA, progreso). */
  stream(
    kind: 'query' | 'command',
    type: QueryType | CommandType,
    payload: unknown,
    onChunk: (chunk: string) => void,
  ): { result: Promise<IpcResult<unknown>>; cancel: () => void };
  dialog: {
    pickDirectory(title?: string): Promise<string | null>;
  };
  shell: {
    openExternal(url: string): Promise<void>;
    showInFolder(path: string): Promise<void>;
  };
}

export const IPC = {
  query: 'arka:query',
  command: 'arka:command',
  streamStart: 'arka:stream:start',
  streamChunk: 'arka:stream:chunk',
  streamCancel: 'arka:stream:cancel',
  pickDirectory: 'arka:dialog:pickDirectory',
  openExternal: 'arka:shell:openExternal',
  showInFolder: 'arka:shell:showInFolder',
} as const;
