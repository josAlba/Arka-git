import { randomUUID } from 'node:crypto';
import { homedir } from 'node:os';
import { join } from 'node:path';
import type { CommandMap, QueryMap, AppSettingsDto } from '../shared/contract';
import { InMemoryBus, type BusMiddleware } from '../core/shared/application/bus';
import { systemClock } from '../core/shared/application/clock';
import { Result } from '../core/shared/domain/result';
import { NodeProcessRunner } from '../core/shared/infrastructure/process-runner';
import { GitRunner } from '../core/shared/infrastructure/git-runner';
import { JsonDocumentStore } from '../core/shared/infrastructure/json-document-store';
import * as vc from '../core/version-control/application/handlers';
import { GitBranches, GitHistoryReader, GitRemotes, GitRepoTextSource, GitWorkingTree } from '../core/version-control/infrastructure/git-adapters';
import * as ws from '../core/workspace/application/handlers';
import { GitRepositoryFactory, GitRepositoryInspector } from '../core/workspace/infrastructure/git-repository-adapters';
import type { RecentRepository } from '../core/workspace/domain/recent-repositories';
import { ActivityQueryHandler } from '../core/insights/application/handlers';
import * as id from '../core/identity/application/handlers';
import { GitIdentityConfig } from '../core/identity/infrastructure/git-identity-config';
import * as ai from '../core/assistant/application/handlers';
import { DEFAULT_AI_SETTINGS, type AiSettingsState, type SecretStore } from '../core/assistant/application/ports';
import { OpenAICompatibleProvider } from '../core/assistant/infrastructure/openai-compatible-provider';
import { AnthropicProvider } from '../core/assistant/infrastructure/anthropic-provider';
import { DEFAULT_SETTINGS, GetSettingsHandler, UpdateSettingsHandler } from '../core/settings/application/handlers';

export interface ContainerOptions {
  userDataDir: string;
  appVersion: string;
  secrets: SecretStore;
  log?: BusMiddleware;
}

/** Composition root: único lugar donde se instancian adaptadores (constitución V-D). */
export function createContainer(opts: ContainerOptions) {
  const data = (f: string) => join(opts.userDataDir, f);
  const settingsStore = new JsonDocumentStore<AppSettingsDto>(data('settings.json'), DEFAULT_SETTINGS);
  let gitPath = 'git';
  void settingsStore.load().then((s) => (gitPath = s.gitPath || 'git'));

  const runner = new NodeProcessRunner();
  const git = new GitRunner(runner, () => gitPath);

  const history = new GitHistoryReader(git);
  const workingTree = new GitWorkingTree(git);
  const branches = new GitBranches(git);
  const remotes = new GitRemotes(git);
  const inspector = new GitRepositoryInspector(git);
  const factory = new GitRepositoryFactory(git);
  const identityGit = new GitIdentityConfig(git);
  const textSource = new GitRepoTextSource(git);

  const recents = new JsonDocumentStore<RecentRepository[]>(data('recents.json'), []);
  const profiles = new JsonDocumentStore<id.ProfilesSnapshot>(data('profiles.json'), { profiles: [], rules: [] });
  const aiSettings = new JsonDocumentStore<AiSettingsState>(data('ai.json'), DEFAULT_AI_SETTINGS);
  const registry = new ai.AiProviderRegistry([OpenAICompatibleProvider.openRouter(), new AnthropicProvider(), OpenAICompatibleProvider.openAI()]);
  const ids = { next: () => randomUUID() };
  const middlewares = opts.log ? [opts.log] : [];

  const queries = new InMemoryBus<QueryMap>('query', middlewares)
    .register('system.environment', {
      handle: async () => {
        const [g, gh] = await Promise.all([runner.run(gitPath, ['--version']), runner.run('gh', ['--version'])]);
        return Result.ok({
          gitVersion: g.code === 0 ? g.stdout.trim().replace('git version ', '') : null,
          ghVersion: gh.code === 0 ? (gh.stdout.split('\n')[0] ?? '').replace(/^gh version /, '').trim() : null,
          platform: process.platform,
          appVersion: opts.appVersion,
          homeDir: homedir(),
        });
      },
    })
    .register('workspace.recents', new ws.RecentsQueryHandler(recents))
    .register('workspace.snapshot', new ws.SnapshotQueryHandler(inspector))
    .register('workspace.inspect', new ws.InspectQueryHandler(inspector))
    .register('workspace.validateCloneUrl', new ws.ValidateCloneUrlHandler())
    .register('vc.history', new vc.HistoryQueryHandler(history))
    .register('vc.commit', new vc.CommitDetailQueryHandler(history))
    .register('vc.commitFileDiff', new vc.CommitFileDiffQueryHandler(history))
    .register('vc.status', new vc.StatusQueryHandler(workingTree))
    .register('vc.diff', new vc.DiffQueryHandler(workingTree))
    .register('vc.branches', new vc.BranchesQueryHandler(branches))
    .register('vc.authors', new vc.AuthorsQueryHandler(history))
    .register('vc.validateBranchName', new vc.ValidateBranchNameHandler())
    .register('vc.validateCommitMessage', new vc.ValidateCommitMessageHandler())
    .register('insights.activity', new ActivityQueryHandler(history, systemClock))
    .register('identity.profiles', new id.ListProfilesHandler(profiles))
    .register('identity.current', new id.CurrentIdentityHandler(profiles, identityGit))
    .register('assistant.settings', new ai.AiSettingsQueryHandler(aiSettings, opts.secrets))
    .register('assistant.models', new ai.ListModelsHandler(opts.secrets, registry))
    .register('assistant.generateCommitMessage', new ai.GenerateCommitMessageHandler(aiSettings, opts.secrets, registry, textSource))
    .register('assistant.chat', new ai.ChatHandler(aiSettings, opts.secrets, registry, textSource))
    .register('settings.get', new GetSettingsHandler(settingsStore));

  const updateSettings = new UpdateSettingsHandler(settingsStore);
  const commands = new InMemoryBus<CommandMap>('command', middlewares)
    .register('workspace.open', new ws.OpenRepositoryHandler(inspector, recents, systemClock))
    .register('workspace.init', new ws.InitRepositoryHandler(factory, recents, systemClock))
    .register('workspace.clone', new ws.CloneRepositoryHandler(factory, recents, systemClock))
    .register('workspace.toggleFavorite', new ws.ToggleFavoriteHandler(recents))
    .register('workspace.remove', new ws.RemoveRecentHandler(recents))
    .register('vc.stage', new vc.StageHandler(workingTree, 'stage'))
    .register('vc.unstage', new vc.StageHandler(workingTree, 'unstage'))
    .register('vc.discard', new vc.StageHandler(workingTree, 'discard'))
    .register('vc.commit', new vc.CommitHandler(workingTree))
    .register('vc.checkout', new vc.CheckoutHandler(branches))
    .register('vc.createBranch', new vc.CreateBranchHandler(branches))
    .register('vc.deleteBranch', new vc.DeleteBranchHandler(branches))
    .register('vc.fetch', new vc.FetchHandler(remotes))
    .register('vc.pull', new vc.PullHandler(remotes))
    .register('vc.push', new vc.PushHandler(remotes))
    .register('identity.saveProfile', new id.SaveProfileHandler(profiles, ids))
    .register('identity.deleteProfile', new id.DeleteProfileHandler(profiles))
    .register('identity.saveRule', new id.SaveRuleHandler(profiles))
    .register('identity.deleteRule', new id.DeleteRuleHandler(profiles))
    .register('identity.apply', new id.ApplyProfileHandler(profiles, identityGit))
    .register('assistant.configure', new ai.ConfigureProviderHandler(aiSettings, opts.secrets))
    .register('assistant.updatePreferences', new ai.UpdateAiPreferencesHandler(aiSettings))
    .register('assistant.testConnection', new ai.TestConnectionHandler(aiSettings, opts.secrets, registry))
    .register('settings.update', {
      handle: async (p) => {
        const r = await updateSettings.handle(p);
        if (r.ok && p.gitPath) gitPath = p.gitPath;
        return r;
      },
    });

  return { queries, commands };
}

export type Container = ReturnType<typeof createContainer>;
