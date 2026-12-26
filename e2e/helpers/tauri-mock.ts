import type { Page } from '@playwright/test';

import { fixtures as defaultFixtures } from './fixtures';

type Fixtures = typeof defaultFixtures;

export interface TauriMockOptions {
  fixtures?: Partial<Fixtures>;
  /** Mensajes que deben rechazarse con `{ code, message }`. */
  reject?: Record<string, { code: string; message: string; hook?: Record<string, unknown> }>;
}

/**
 * F-54: instala `window.__TAURI__` antes de que arranque el WASM.
 *
 * El backend real nunca se ejecuta: `dispatch`/`dispatch_stream` se resuelven con las
 * fixtures del contrato. Los mensajes desconocidos devuelven `null` y se registran en
 * `window.__ARKA_E2E__.unknown` para depurar.
 */
export async function installTauriMock(
  page: Page,
  options: TauriMockOptions = {},
): Promise<void> {
  const fixtures = { ...defaultFixtures, ...options.fixtures };
  const reject = options.reject ?? {};

  await page.addInitScript(
    ({ data, rejected }) => {
      const calls: Array<{ command: string; type: string; payload: unknown }> = [];
      // #367: historial mutable (el rebase simulado lo reescribe durante la sesión).
      type HistoryRow = Record<string, unknown> & { hash: string; parents: string[]; summary: string };
      let historyState = [...((data.history as { rows: HistoryRow[] }).rows)];
      const unknown: string[] = [];
      const chats = new Map<string, Record<string, any>>();
      const chatHistoryState = JSON.parse(JSON.stringify(data.chatHistory ?? [])) as Array<
        Record<string, any>
      >;
      let nextChat = 0;
      let forgeAccounts = [...(data.forgeAccounts as Array<Record<string, unknown>>)];
      let sshConnections = [...(data.sshConnections as Array<Record<string, unknown>>)];
      let sshRepos = [...(data.sshRepositories as Array<Record<string, unknown>>)];
      // F-32: `~/.ssh` simulado (estado de la sesión: generar o cargar en el agente lo cambia).
      const sshKeyState = JSON.parse(JSON.stringify(data.sshKeys)) as {
        keys: Array<Record<string, unknown>>;
        /** F-32.6: claves protegidas (nombre → passphrase); no forma parte del DTO real. */
        protectedKeys?: Record<string, string>;
      } & Record<string, unknown>;
      // F-39: configuración de git simulada (escribir o borrar la cambia durante la sesión).
      type GitConfigEntry = Record<string, unknown> & { key: string; value: string; scope: string };
      const gitConfigState = JSON.parse(JSON.stringify(data.gitConfig)) as {
        global: GitConfigEntry[];
        local: GitConfigEntry[];
        effective: Array<Record<string, unknown> & { key: string }>;
        conflicts: Array<Record<string, unknown> & { key: string }>;
      } & Record<string, unknown>;
      const toolsState = JSON.parse(JSON.stringify(data.externalTools)) as Record<string, unknown>;
      const sshProtected = sshKeyState.protectedKeys ?? {};
      delete sshKeyState.protectedKeys;
      const sshPublicKey = (k: Record<string, unknown>) =>
        `${k.keyType === 'RSA' ? 'ssh-rsa' : 'ssh-ed25519'} AAAAC3NzaC1lZDI1NTE5AAAAIE2eFake${k.name}${k.comment ? ` ${k.comment}` : ''}`;
      const sshLabel = (c: Record<string, unknown>) =>
        `${c.user ? `${c.user}@` : ''}${c.host}${c.port && c.port !== 22 ? `:${c.port}` : ''}`;
      const sshRepoDto = (r: Record<string, unknown>) => {
        const conn = sshConnections.find((c) => c.id === r.connectionId) ?? {};
        return {
          connectionId: r.connectionId,
          connectionName: conn.name,
          connectionLabel: conn.label,
          path: r.path,
          name: String(r.path).split('/').pop(),
        };
      };
      // F-33: estado local de la revisión (archivos revisados y borradores de la sesión).
      // F-35: bisect simulado (empezar, marcar, saltar, terminar y abortar).
      const clone = (v: unknown) => JSON.parse(JSON.stringify(v)) as Record<string, any>;
      let bisect = clone(data.bisectState);
      let bisectMarks = 0;
      const reviewState = {
        reviewed: { ...(data.reviewReviewed as Record<string, string>) },
        drafts: [] as Array<Record<string, unknown>>,
        seq: 0,
      };
      // F-40: sparse checkout simulado (cobertura cono: raíz, carpetas y archivos de los padres).
      const sparseState = JSON.parse(JSON.stringify(data.sparseCheckout)) as Record<string, unknown>;
      const coneCovers = (dirs: string[] | null, file: string) => {
        if (!dirs || !file.includes('/')) return true;
        const parent = file.slice(0, file.lastIndexOf('/'));
        return dirs.some((d) => file.startsWith(`${d}/`) || d.startsWith(`${parent}/`) || d === parent);
      };
      const sparsePreview = (next: string[] | null) => {
        const current = sparseState.sparse ? (sparseState.paths as string[]) : null;
        const top = sparseState.topLevel as string[];
        const visible = (dirs: string[] | null) =>
          top.filter((t) => !dirs || dirs.some((d) => d.split('/')[0] === t));
        const before = visible(current);
        const after = visible(next);
        return {
          appear: after.filter((t) => !before.includes(t)),
          disappear: before.filter((t) => !after.includes(t)),
          atRisk: (data.sparseDirty as string[]).filter(
            (f) => coneCovers(current, f) && !coneCovers(next, f),
          ),
        };
      };
      const sparseMode = () => {
        const partial = Boolean(sparseState.partialFilter);
        const sparse = Boolean(sparseState.sparse);
        sparseState.mode =
          partial && sparse ? 'partial-sparse' : partial ? 'partial' : sparse ? 'sparse' : 'full';
      };
      const w = window as unknown as Record<string, unknown>;

      const detailFor = (hash: string) => {
        const row =
          (data.history.rows as Array<Record<string, unknown>>).find(
            (item) => item.hash === hash,
          ) ?? data.history.rows[0];
        return {
          hash: row.hash,
          parents: row.parents,
          summary: row.summary,
          body:
            'Cuerpo del commit de ejemplo para los tests E2E.\n\n' +
            'Incluye una línea larga para comprobar el ajuste del panel de detalle.',
          authorName: row.authorName,
          authorEmail: row.authorEmail,
          authorDate: row.date,
          committerName: row.authorName,
          committerDate: row.date,
          files:
            (data.commitFiles as Array<Record<string, unknown>> | null) ?? [
              {
                path: 'crates/arka-ui/src/a11y.rs',
                status: 'A',
                additions: 3000,
                deletions: 0,
              },
              {
                path: 'e2e/tests/a11y.spec.ts',
                status: 'M',
                additions: 296,
                deletions: 361,
              },
            ],
        };
      };

      const fileDiff = (path: string) => ({
        path,
        binary: false,
        fingerprint: 'e2e-fingerprint',
        added: 1,
        removed: 0,
        hunks: [
          {
            index: 0,
            oldStart: 1,
            oldCount: 2,
            newStart: 1,
            newCount: 3,
            section: '',
            lines: [
              { index: 0, kind: 'context', text: '# Arka Git', oldNo: 1, newNo: 1 },
              { index: 1, kind: 'context', text: '', oldNo: 2, newNo: 2 },
              { index: 2, kind: 'add', text: 'Nueva línea E2E', newNo: 3 },
            ],
          },
        ],
      });

      const pullRequestDetail = (number: number) => {
        const pullRequest =
          (data.ghPullRequests as Array<Record<string, unknown>>).find(
            (pr) => pr.number === number,
          ) ?? data.ghPullRequests[0];
        return {
          pullRequest,
          body:
            'Este PR reúne el panel de archivos estilo GitKraken, la fila WIP y las mejoras de accesibilidad.\n\n' +
            '- Árbol de archivos por commit y working tree\n- Stage/discard por archivo\n- Axe sin violaciones serias',
          checks: [
            { name: 'ubuntu-latest', state: 'success', url: null },
            { name: 'macos-latest', state: 'success', url: null },
            { name: 'windows-latest', state: 'success', url: null },
          ],
          commits: [
            { oid: 'a1b2c3d4e5f6', message: 'feat(ui): panel de archivos y WIP', author: 'Ana Pruebas', date: '2026-12-05T09:00:00Z' },
          ],
          mergeable: 'MERGEABLE',
          additions: 138,
          deletions: 3,
          changedFiles: 3,
        };
      };

      // F-05 (#407): resumen y resultado por rama del borrado en lote.
      const branchDeleteEntry = (name: string) => {
        const overrides = (data.branchDeletePreview ?? {}) as Record<
          string,
          { merged?: boolean; ahead?: number; isCurrent?: boolean; worktreePaths?: string[] }
        >;
        const o = overrides[name] ?? {};
        const locals = (data.branches?.local ?? []) as Array<Record<string, unknown>>;
        const b = locals.find((x) => x.shortName === name);
        const worktrees = (data.worktrees ?? []) as Array<Record<string, unknown>>;
        const paths =
          o.worktreePaths ??
          worktrees
            .filter((w) => w.branch === name && !w.isMain)
            .map((w) => String(w.path));
        const exists = Boolean(b);
        const isCurrent = o.isCurrent ?? Boolean(b?.isCurrent);
        const merged = o.merged ?? true;
        const ahead = o.ahead ?? Number(b?.ahead ?? 0);
        const skip = !exists
          ? 'not-found'
          : isCurrent
            ? 'current'
            : paths.length > 0
              ? 'worktree'
              : null;
        return {
          name,
          exists,
          isCurrent,
          merged,
          head: String(b?.head ?? ''),
          ahead,
          upstream: (b?.upstream as string | null | undefined) ?? null,
          worktreePaths: paths,
          skip,
          needsForce: skip === null && !merged,
        };
      };

      const handle = (type: string, payload: Record<string, unknown>): unknown => {
        switch (type) {
          case 'system.environment':
            return data.environment;
          case 'system.volumes':
            return [];
          // F-43: software de terceros.
          case 'system.thirdPartyTools':
            return data.thirdPartyTools;
          case 'system.installThirdPartyTool':
            return null;
          // F-44.1: memoria de agentes en Engram.
          case 'engram.status':
            return data.engramStatus;
          case 'engram.start':
            return null;
          case 'engram.observations': {
            const all = Boolean(payload.allProjects);
            const query = String(payload.query ?? '').trim().toLowerCase();
            const project = (data.engramStatus as { project?: string }).project;
            return (data.engramObservations as Array<Record<string, unknown>>).filter(
              (o) =>
                (all || o.project === project) &&
                (!query ||
                  String(o.title).toLowerCase().includes(query) ||
                  String(o.content).toLowerCase().includes(query)),
            );
          }
          case 'settings.get':
            return data.settings;
          // F-42.8: el registro del SO no existe en el navegador; basta con el ajuste.
          case 'settings.setLaunchAtLogin':
            (data.settings as Record<string, unknown>).launchAtLogin = payload.enabled;
            return null;
          case 'settings.update': {
            const patch = (payload.patch ?? {}) as Record<string, unknown>;
            Object.assign(data.settings, patch);
            return null;
          }
          case 'identity.importGlobal':
            return null;
          case 'identity.profiles':
            return data.profiles;
          case 'identity.current':
            return {
              userName: 'Ana Pruebas',
              email: 'ana.pruebas@e2e.test',
              scope: 'global',
              profileId: 'profile-e2e',
              suggestedProfileId: null,
            };
          case 'identity.autoApply':
            return null;
          case 'identity.apply':
            return null;
          case 'identity.setGlobal': {
            const profileId = String(payload.profileId ?? '');
            data.profiles.activeProfileId = profileId;
            data.profiles.globalProfileId = profileId;
            data.profiles.globalDiffers = false;
            return null;
          }
          case 'identity.syncGlobal': {
            const profile = data.profiles.profiles[0];
            data.profiles.activeProfileId = profile.id;
            data.profiles.globalProfileId = profile.id;
            data.profiles.globalDiffers = false;
            return {
              profile,
              created: false,
              updated: false,
              activeProfileId: profile.id,
            };
          }
          case 'workspace.recents':
            return data.recents;
          case 'workspace.groups':
            return data.groups;
          case 'workspace.snapshot': {
            const path = String(payload.path ?? '');
            return (
              data.snapshots[path] ?? {
                path,
                name: path.split('/').pop() ?? path,
                exists: false,
                branch: null,
                dirtyCount: 0,
                ahead: 0,
                behind: 0,
                upstream: null,
                lastCommit: null,
                recentActivity: Array.from({ length: 84 }, () => 0),
              }
            );
          }
          case 'workspace.inspect':
            return { isRepository: true, root: payload.path };
          case 'workspace.open':
            return {
              path: payload.path,
              name: String(payload.path ?? '').split('/').pop(),
              lastOpenedAt: '2026-12-04T09:30:00Z',
              favorite: false,
            };
          case 'workspace.toggleFavorite':
          case 'workspace.remove':
          case 'workspace.assignGroup':
          case 'workspace.deleteGroup':
          case 'workspace.addRepositories':
            return null;
          case 'vc.history':
            return { ...data.history, rows: historyState };
          case 'vc.rebasePreview': {
            // #367: commits entre la base y HEAD (del más antiguo al más nuevo).
            const base = historyState.findIndex((r) => r.hash === payload.upstream);
            const upTo = base < 0 ? historyState.length : base;
            return {
              upstream: payload.upstream,
              commits: historyState
                .slice(0, upTo)
                .reverse()
                .map((r) => ({
                  hash: r.hash,
                  shortHash: r.shortHash,
                  summary: r.summary,
                  authorName: r.authorName,
                  authorEmail: r.authorEmail,
                  date: r.date,
                  message: `${r.summary}\n`,
                })),
            };
          }
          case 'vc.rebase': {
            if (data.rebaseConflict) {
              return {
                operation: 'rebase',
                inProgress: true,
                conflictedFiles: ['README.md'],
                message: 'Conflicto en 1 archivo(s).',
              };
            }
            // #367: aplica el plan al historial simulado (fixup/squash se funden, drop desaparece).
            const plan = payload.plan as Array<{ hash: string; action: string; message?: string }>;
            const gone = new Set(
              plan.filter((s) => ['fixup', 'squash', 'drop'].includes(s.action)).map((s) => s.hash),
            );
            const reworded = new Map(
              plan.filter((s) => s.action === 'reword').map((s) => [s.hash, s.message ?? '']),
            );
            const kept = historyState
              .filter((r) => !gone.has(r.hash))
              .map((r) =>
                reworded.has(r.hash)
                  ? { ...r, summary: String(reworded.get(r.hash)).split('\n')[0] }
                  : r,
              );
            // La rama actual (y su worktree) sigue apuntando a la nueva punta.
            const head = historyState[0];
            if (kept.length > 0 && head && gone.has(head.hash)) {
              kept[0] = { ...kept[0], refs: head.refs, worktrees: head.worktrees };
            }
            historyState = kept.map((r, i) => ({
              ...r,
              parents: i + 1 < kept.length ? [kept[i + 1].hash] : [],
              edges: i + 1 < kept.length ? r.edges : [],
            }));
            return { inProgress: false, conflictedFiles: [], message: 'Rebase completado.' };
          }
          case 'vc.operation.abort':
            return { inProgress: false, conflictedFiles: [], message: 'Operación abortada.' };
          case 'vc.cherryPick':
            return { inProgress: false, conflictedFiles: [], message: 'Cherry-pick completado.' };
          case 'vc.revert':
            return { inProgress: false, conflictedFiles: [], message: 'Revert completado.' };
          case 'vc.commit.create':
            return { hash: 'c0ffee0000000000000000000000000000000001' };
          case 'vc.commit':
            return detailFor(String(payload.hash ?? ''));
          case 'vc.fileHistory': {
            const all = data.fileHistory as Array<Record<string, unknown>>;
            const skip = Number(payload.skip ?? 0);
            const limit = Number(payload.limit ?? 30);
            const rows = all.slice(skip, skip + limit);
            return { rows, hasMore: skip + limit < all.length };
          }
          case 'vc.commitFileDiff':
          case 'vc.diff':
            if (data.commitFileDiff) return data.commitFileDiff;
            return 'diff --git a/crates/arka-ui/src/a11y.rs b/crates/arka-ui/src/a11y.rs\nindex 1111111..2222222 100644\n--- a/crates/arka-ui/src/a11y.rs\n+++ b/crates/arka-ui/src/a11y.rs\n@@ -1,2 +1,3 @@\n # Arka Git\n+Nueva línea E2E\n';
          case 'vc.fileDiff': {
            const path = String(payload.path ?? 'README.md');
            // F-37: los binarios llegan sin hunks.
            if ((data.binaryPaths as string[]).includes(path)) {
              return { ...fileDiff(path), binary: true, added: 0, hunks: [] };
            }
            return fileDiff(path);
          }
          case 'vc.status':
            return data.status;
          case 'vc.branches':
            return data.branches;
          case 'vc.branchDeletePreview': {
            const names = (payload.names as string[] | undefined) ?? [];
            return { entries: names.map(branchDeleteEntry) };
          }
          case 'vc.deleteBranches': {
            const names = (payload.names as string[] | undefined) ?? [];
            const force = Boolean(payload.force);
            const branchResults = names.map((name) => {
              const e = branchDeleteEntry(name);
              if (e.skip === 'current') {
                return {
                  name,
                  status: 'skipped',
                  code: 'branch.delete-current',
                  message: 'No puedes borrar la rama en la que estás.',
                  worktreePaths: [],
                };
              }
              if (e.skip === 'worktree') {
                return {
                  name,
                  status: 'skipped',
                  code: 'branch.delete-worktree',
                  message: 'La rama está extraída en un worktree.',
                  worktreePaths: e.worktreePaths,
                };
              }
              if (e.skip === 'not-found') {
                return {
                  name,
                  status: 'skipped',
                  code: 'branch.not-found',
                  message: 'La rama ya no existe.',
                  worktreePaths: [],
                };
              }
              if (!e.merged && !force) {
                return {
                  name,
                  status: 'failed',
                  code: 'git.branch-not-merged',
                  message: 'La rama no está fusionada. Usa "forzar" si estás seguro.',
                  worktreePaths: [],
                };
              }
              return { name, status: 'deleted' };
            });
            return {
              operation: null,
              inProgress: false,
              conflictedFiles: [],
              message: '',
              branchResults,
            };
          }
          case 'vc.remotes':
            return data.branches.remotes;
          case 'vc.stashes':
            return data.stashes;
          case 'vc.tags':
            return data.tags;
          case 'vc.repoSize':
            return data.repoSize;
          case 'vc.repoHealth':
            return data.repoHealth;
          case 'vc.repoSizeHistory':
            return data.repoSizeHistory;
          case 'vc.repoSizeSample.record':
            return null;
          case 'vc.fsck':
            return data.fsck;
          case 'vc.maintenanceStatus':
            return data.maintenance;
          case 'vc.worktrees':
            return data.worktrees;
          case 'vc.authors':
            return data.activity.topAuthors;
          case 'insights.activity':
            return data.activity;
          case 'assistant.settings':
            return data.aiSettings;
          case 'assistant.configure': {
            // F-12.1: misma semántica que el handler (la clave nunca vuelve a la UI, solo `configured`)
            const ai = data.aiSettings as { activeProvider: string | null; providers: Array<Record<string, unknown>> };
            const p = ai.providers.find((x) => x.kind === payload.kind);
            if (p) {
              p.model = payload.model;
              if (payload.apiKey) p.configured = true;
            }
            if (payload.activate || ai.activeProvider === null) ai.activeProvider = String(payload.kind);
            return null;
          }
          case 'assistant.removeKey': {
            const ai = data.aiSettings as { activeProvider: string | null; providers: Array<Record<string, unknown>> };
            const p = ai.providers.find((x) => x.kind === payload.kind);
            if (p) p.configured = false;
            if (ai.activeProvider === payload.kind) {
              const next = ai.providers.find((x) => x.configured);
              ai.activeProvider = next ? String(next.kind) : null;
            }
            return null;
          }
          case 'assistant.models':
            return [
              { id: 'openrouter/free', name: 'Free router' },
              { id: 'anthropic/claude-opus-5.5', name: 'Claude Opus 5.5' },
            ];
          case 'assistant.testConnection':
            return { latencyMs: 42 };
          case 'assistant.prompts':
            return data.chatPrompts;
          case 'assistant.history':
            return [...chatHistoryState, ...Array.from(chats.values())].map((c) => ({
              ...c,
              messageCount: (c.messages ?? []).length,
              attachmentCount: (c.attachments ?? []).length,
              archived: Boolean(c.archived),
            }));
          case 'assistant.historyGet': {
            const id = String(payload.id);
            return chats.get(id) ?? chatHistoryState.find((c) => c.id === id) ?? null;
          }
          case 'assistant.historyDelete': {
            const id = String(payload.id);
            chats.delete(id);
            const at = chatHistoryState.findIndex((c) => c.id === id);
            if (at >= 0) chatHistoryState.splice(at, 1);
            return null;
          }
          case 'assistant.historyRename': {
            const id = String(payload.id);
            const target = chats.get(id) ?? chatHistoryState.find((c) => c.id === id);
            if (target) target.title = String(payload.title);
            return null;
          }
          case 'assistant.historyArchive': {
            const id = String(payload.id);
            const target = chats.get(id) ?? chatHistoryState.find((c) => c.id === id);
            if (target) target.archived = Boolean(payload.archived);
            return null;
          }
          case 'assistant.historySave': {
            const id = String(payload.id ?? 'conv-' + ++nextChat);
            const existing =
              chats.get(id) ?? chatHistoryState.find((c) => c.id === id);
            const chat = {
              id,
              repo: payload.repo,
              title: payload.title ?? existing?.title ?? 'Conversación ' + nextChat,
              createdAt: existing?.createdAt ?? '2026-12-09T10:00:00Z',
              updatedAt: '2026-12-09T10:00:00Z',
              messages: payload.messages,
              attachments: payload.attachments ?? [],
              archived: Boolean(existing?.archived),
            };
            const at = chatHistoryState.findIndex((c) => c.id === id);
            if (at >= 0) chatHistoryState[at] = chat;
            else chats.set(id, chat);
            return chat;
          }
          case 'assistant.chatPreview':
            return {
              characters: String(payload.text ?? '').length,
              estimatedTokens: Math.max(1, Math.ceil(String(payload.text ?? '').length / 4)) + 4000,
              attachments: [],
            };
          case 'assistant.agent':
            return data.agentRun;
          case 'assistant.chat':
            return {
              text: data.chatReply,
              model: 'openrouter/free',
              ...(Array.isArray(data.chatFindings) && data.chatFindings.length
                ? { findings: data.chatFindings }
                : {}),
            };
          case 'mcp.status':
            return {
              enabled: true,
              running: true,
              host: '127.0.0.1',
              port: 47615,
              endpoint: 'http://127.0.0.1:47615/mcp',
              clients: [],
              tokenHint: null,
            };
          case 'memory.status': {
            const repo = String(payload.repo ?? '');
            const ready = !repo.endsWith('/docs');
            return {
              repo,
              repoId: repo,
              enabled: true,
              running: false,
              phase: 'idle',
              indexedRev: ready ? 'abc1234' : null,
              headRev: 'abc1234',
              stale: false,
              dirty: false,
              files: 120,
              symbols: 940,
              edges: 2100,
              tests: 64,
              sizeBytes: 1048576,
              // #278: con índice hay fecha; si no, «Nunca» contradecía al chip «Al día».
              lastIndexedAt: ready ? '2026-12-08T09:30:00+01:00' : null,
              mcpEnabled: true,
              mcpPort: 47615,
              ...(data.memoryStatus as Record<string, unknown>),
            };
          }
          case 'memory.moduleMap':
            return { ...(data.memoryModuleMap as Record<string, unknown>), repo: payload.repo };
          case 'memory.commitTimeline':
            return { ...(data.memoryTimeline as Record<string, unknown>), repo: payload.repo };
          case 'memory.commitNotes': {
            const prefix = payload.path ? String(payload.path) : '';
            return (data.memoryInsights as Array<{ paths: string[] }>).filter(
              (n) => !prefix || n.paths.some((p) => p === prefix || p.startsWith(`${prefix}/`)),
            );
          }
          case 'memory.commitReviewStatus':
            return { ...(data.memoryCommitReviewStatus as Record<string, unknown>), repo: payload.repo };
          case 'memory.commitReviewPlan':
            return { ...(data.memoryCommitReviewPlan as Record<string, unknown>), repo: payload.repo };
          case 'memory.setCommitReview':
          case 'memory.reviewCommits':
          case 'memory.cancelCommitReview':
            return null;
          case 'memory.repoMap':
            return { ...(data.memoryRepoMap as Record<string, unknown>), repo: payload.repo };
          case 'gh.status':
            return data.ghStatus;
          case 'gh.owners':
            return data.ghOwners;
          case 'gh.repositories': {
            const owner = payload.owner
              ? String(payload.owner)
              : String(data.ghStatus.user ?? '');
            return (data.ghRepositories as Array<Record<string, unknown>>).filter(
              (repo) => !owner || repo.owner === owner,
            );
          }
          case 'gh.pullRequests':
            // Solo el repositorio principal tiene PRs: el dashboard consulta varios.
            return !payload.repo ||
              payload.repo === (data.recents as Array<{ path: string }>)[0]?.path
              ? data.ghPullRequests
              : [];
          case 'gh.pullRequest':
            return pullRequestDetail(Number(payload.number ?? 42));
          case 'gh.issue':
            return {
              issue: data.ghIssues.find((issue) => issue.number === payload.number),
              body: 'Mover las cadenas de la interfaz a los diccionarios de español e inglés y comprobar ambos idiomas.',
            };
          case 'gh.issues':
            return !payload.repo ||
              payload.repo === (data.recents as Array<{ path: string }>)[0]?.path
              ? data.ghIssues
              : [];
          case 'gh.notifications':
            return data.ghNotifications;
          case 'gh.markNotificationRead':
          case 'gh.markAllNotificationsRead':
            return null;
          case 'audit.entries':
            return [];
          case 'vc.validateRemote':
            return { valid: true, nameError: null, urlError: null };
          case 'vc.remote.add':
            return null;
          case 'vc.validateBranchName':
            return { valid: true, error: null, warnings: [] };
          case 'vc.validateCommitMessage':
            return { valid: true, error: null, warnings: [] };
          case 'vc.reflog':
            return data.reflog;
          case 'vc.undoPreview':
            return data.undoPlan;
          case 'vc.undo':
          case 'vc.restoreRef':
          case 'vc.reflog.expire':
            return null;
          case 'vc.refDiff':
            return { ...data.refDiff, target: payload.target };
          case 'vc.lostCommits':
            return data.lostCommits;
          case 'vc.reflog.expiry':
            return data.reflogExpiry;
          case 'vc.resetPreview':
            return data.resetPreview;
          case 'vc.recoverPreview':
            return { ...data.recoverPreview, target: payload.target };
          case 'vc.recoverState':
            return { inProgress: false, conflictedFiles: [], message: 'HEAD movido' };
          case 'vc.lfs.largeFiles':
            return data.largeFiles;
          case 'vc.lfs.trackPreview': {
            const track = (payload.track ?? []) as string[];
            const untrack = (payload.untrack ?? []) as string[];
            const commands: string[] = [];
            if (payload.install) commands.push('git lfs install --local');
            for (const p of track) commands.push(`git lfs track "${p}"`);
            for (const p of untrack) commands.push(`git lfs untrack "${p}"`);
            return {
              install: Boolean(payload.install),
              track,
              untrack,
              already: [],
              commands,
              lfsInstalled: true,
            };
          }
          case 'vc.lfs.configure':
            return null;
          case 'vc.reset':
            return { inProgress: false, conflictedFiles: [], message: 'HEAD movido' };
          case 'vc.submodules':
            return data.submodules;
          case 'vc.signatures': {
            const sigs = data.signatures as Record<string, unknown>;
            return ((payload.hashes ?? []) as string[]).map((hash) => ({
              hash,
              signature: sigs[hash] ?? data.unsignedSignature,
            }));
          }
          case 'vc.commitSignature':
            return (
              (data.signatures as Record<string, unknown>)[String(payload.hash ?? '')] ??
              data.unsignedSignature
            );
          case 'vc.tagSignatures':
            return data.tagSignatures;
          case 'vc.trustedKeys':
            return data.trustedKeys;
          case 'vc.lfs.status':
            return data.lfsStatus;
          // F-26.13/F-26.14 (#206)
          case 'vc.lfs.fetch':
            return null;
          case 'vc.lfs.fsck':
            return data.lfsFsck;
          case 'vc.ignore.preview': {
            // F-27.2: con el .gitignore de la carpeta, el archivo destino es el de su carpeta.
            if (payload.target === 'folder-gitignore') {
              const path = String(payload.path).replace(/\/$/, '');
              const dir = path.includes('/') ? path.slice(0, path.lastIndexOf('/')) : '';
              return { ...data.ignorePreview, file: dir ? `${dir}/.gitignore` : '.gitignore' };
            }
            return data.ignorePreview;
          }
          case 'vc.compareRefs':
            return {
              ...data.compareRefs,
              base: payload.base ?? data.compareRefs.base,
              compared: payload.compared ?? data.compareRefs.compared,
            };
          case 'vc.bisectState':
            return bisect;
          case 'vc.bisectCheck':
            return {
              ...data.bisectCheck,
              goodIsAncestor: payload.good !== payload.bad && payload.good !== 'HEAD',
            };
          case 'vc.bisectStart':
            bisect = clone(data.bisectActive);
            bisectMarks = 0;
            return null;
          case 'vc.bisectMark': {
            const current = bisect.current as Record<string, unknown>;
            bisect.log.push({ verdict: payload.verdict, hash: current.hash, summary: current.summary });
            const pending = (bisect.pending as Array<Record<string, unknown>>).filter(
              (c) => c.hash !== current.hash,
            );
            if (payload.verdict !== 'skip') bisectMarks += 1;
            if (bisectMarks >= 2) {
              bisect = { ...clone(data.bisectDone), log: bisect.log };
            } else {
              bisect.pending = pending;
              bisect.remaining = pending.length;
              bisect.steps = Math.max(1, bisect.steps - 1);
              bisect.current = pending[Math.floor(pending.length / 2)];
            }
            return null;
          }
          case 'vc.bisectReset':
            bisect = clone(data.bisectState);
            bisect.active = false;
            return null;
          case 'vc.compareFileDiff':
            return `diff --git a/${payload.path} b/${payload.path}\n--- a/${payload.path}\n+++ b/${payload.path}\n@@ -1,1 +1,6 @@\n # Arka Git\n+Línea de la comparación\n+fn save(x: i32) -> i32 {\n+    // guarda el resultado\n+    let mut total = x + 1;\n+    let html = "<img src=x onerror=alert(1)>";\n+    save(total)\n+}\n`;
          // F-36: exportar e importar parches.
          case 'vc.patchExportPreview': {
            const range = payload.range as Record<string, unknown>;
            const commits = data.patchExportCommits as Array<Record<string, unknown>>;
            return range.kind === 'commit' ? commits.slice(0, 1) : commits;
          }
          case 'vc.exportPatches': {
            const range = payload.range as Record<string, unknown>;
            const n = range.kind === 'commit' ? 1 : (data.patchExportCommits as unknown[]).length;
            const files = payload.singleFile
              ? [`${payload.outDir}/${payload.fileName ?? 'feat-e2e-arnes.patch'}`]
              : Array.from({ length: n }, (_, i) => `${payload.outDir}/000${i + 1}-parche.patch`);
            return { files, commits: n };
          }
          case 'shell.pickPatchFiles':
            return ['/home/ana/parches/0001-feat-saludo.patch', '/home/ana/parches/0002-fix-readme.patch'];
          case 'vc.previewPatch': {
            const source = payload.source as Record<string, unknown>;
            if (source.kind === 'text') {
              if (!String(source.content).includes('diff --git')) {
                throw { code: 'patch.not-a-patch', message: 'El texto no contiene ningún diff que aplicar.' };
              }
              return data.patchPlainPreview;
            }
            return data.patchPreview;
          }
          case 'vc.applyPatch': {
            const source = payload.source as Record<string, unknown>;
            if (payload.mode === 'am' && source.kind === 'files') {
              return {
                operation: 'am',
                inProgress: true,
                conflictedFiles: ['README.md'],
                message: 'Conflicto en 1 archivo(s). Resuélvelos y pulsa Continuar, salta el parche o aborta.',
              };
            }
            return {
              inProgress: false,
              conflictedFiles: [],
              message: 'Parche aplicado al árbol de trabajo (1 archivo(s)).',
            };
          }
          case 'review.open': {
            const files = (data.reviewFiles as Array<Record<string, unknown>>).map((f) => {
              const seen = reviewState.reviewed[String(f.path)];
              const state = seen === undefined ? 'pending' : seen === f.blob ? 'reviewed' : 'changed';
              return { ...f, state };
            });
            return {
              target: payload.target,
              baseHash: 'b'.repeat(40),
              headHash: 'f'.repeat(40),
              mergeBase: '1'.repeat(40),
              files,
              reviewed: files.filter((f) => f.state === 'reviewed').length,
              total: files.length,
              drafts: reviewState.drafts,
            };
          }
          case 'review.markFile':
            if (payload.reviewed) {
              reviewState.reviewed[String(payload.path)] = String(payload.blob);
            } else {
              delete reviewState.reviewed[String(payload.path)];
            }
            return null;
          case 'review.saveDraft': {
            const existing = reviewState.drafts.find((d) => d.id === payload.id);
            if (existing) {
              Object.assign(existing, { body: payload.body, line: payload.line, side: payload.side });
              return existing.id;
            }
            reviewState.seq += 1;
            const id = `d${reviewState.seq}`;
            reviewState.drafts.push({
              id,
              path: payload.path,
              line: payload.line,
              side: payload.side ?? 'right',
              body: payload.body,
              commit: payload.commit,
              draft: true,
              createdAt: '2026-12-09T10:00:00Z',
              fixStatus: 'current',
            });
            return id;
          }
          case 'review.deleteDraft':
            reviewState.drafts = reviewState.drafts.filter((d) => d.id !== payload.id);
            return null;
          case 'review.publish':
            reviewState.drafts = [];
            return null;
          case 'review.prComments':
            return data.reviewComments;
          case 'review.ai':
            return {
              suggestions: data.reviewSuggestions,
              omitted: ['.env'],
              truncated: [],
              incomplete: false,
            };
          case 'vc.rules.file': {
            const file = String(payload.file);
            const files = data.rulesFiles as Record<string, string>;
            return file in files
              ? { file, content: files[file], exists: true }
              : { file, content: '', exists: false };
          }
          case 'vc.rules.save':
            (data.rulesFiles as Record<string, string>)[String(payload.file)] = String(
              payload.content,
            );
            return null;
          case 'vc.rules.preview': {
            const matches = data.rulesMatches as Record<string, string[]>;
            return String(payload.content)
              .split('\n')
              .map((line, i) => ({ line: i + 1, text: line.trim() }))
              .filter((l) => l.text && !l.text.startsWith('#'))
              .map((l) => {
                const negated = l.text.startsWith('!');
                const pattern = negated ? l.text.slice(1) : l.text;
                return { line: l.line, pattern, negated, matches: matches[pattern] ?? [], more: false };
              });
          }
          case 'vc.ignore.trackedIgnored':
            return data.trackedIgnored;
          case 'vc.ignore.untrack':
            return null;
          case 'vc.ignore.add':
            return null;
          case 'vc.submodules.addPreview': {
            const path = String(payload.path).trim();
            const url = String(payload.url).trim();
            const branch = (payload.branch as string | null) ?? null;
            return {
              path,
              url,
              branch,
              command: `git submodule add${branch ? ` -b ${branch}` : ''} -- ${url} ${path}`,
              exists: (data.existingPaths as string[]).includes(path),
            };
          }
          case 'vc.submodules.removePreview': {
            const path = String(payload.path);
            const commands = payload.keepFiles
              ? [`git rm --cached -- ${path}`]
              : [`git submodule deinit -f -- ${path}`, `git rm -f -- ${path}`];
            if (payload.keepFiles && !payload.keepGitmodules) {
              commands.push(`git config -f .gitmodules --remove-section submodule.${path}`);
            }
            return { path, name: path, commands };
          }
          case 'vc.submodules.remotePreview':
            return { ...data.submoduleRemote, path: payload.path };
          case 'vc.submodules.add':
          case 'vc.submodules.remove':
          case 'vc.submodules.updateRemote':
          case 'vc.submodules.update':
          case 'vc.submodules.sync':
          case 'vc.lfs.pull':
            return null;
          case 'vc.hooks':
            return data.hooks;
          case 'vc.hooks.content':
            return {
              name: payload.name,
              path: `${(data.hooks as Record<string, unknown>).dir}/${payload.name}`,
              content: `#!/bin/sh\n# hook ${payload.name}\nexit 0\n`,
              truncated: false,
            };
          case 'vc.hooks.run':
            return { ...data.hookRun, hook: payload.name };
          case 'vc.hooks.setEnabled':
          case 'vc.hooks.installSample':
            return null;
          // F-38: archivar y notas de commit.
          case 'vc.archive':
            return {
              path: `${String(payload.directory)}/${String(payload.fileName)}`,
              sizeBytes: 1_572_864,
            };
          case 'vc.notes.list':
            return data.commitNotes;
          case 'vc.notes.show':
            return (
              (data.commitNotes as Array<Record<string, unknown>>).find(
                (n) => n.hash === payload.hash,
              )?.note ?? null
            );
          case 'vc.notes.set':
          case 'vc.notes.remove':
          case 'vc.notes.push':
            return null;
          case 'vc.sparse':
            return { ...sparseState, paths: [...(sparseState.paths as string[])] };
          case 'vc.sparse.preview':
            return sparsePreview((payload.paths as string[] | null) ?? null);
          case 'vc.sparse.add':
            sparseState.paths = [
              ...new Set([...(sparseState.paths as string[]), ...(payload.paths as string[])]),
            ].sort();
            return null;
          case 'vc.sparse.set':
          case 'vc.sparse.setEnabled': {
            const enabled = type === 'vc.sparse.set' || Boolean(payload.enabled);
            const next = enabled ? ((payload.paths as string[]) ?? []) : null;
            if (!payload.confirmed && sparsePreview(next).atRisk.length > 0) {
              throw { code: 'sparse.dirty-paths', message: 'Hay cambios sin commit fuera del nuevo conjunto' };
            }
            sparseState.sparse = enabled;
            sparseState.cone = enabled;
            sparseState.paths = next ?? [];
            sparseMode();
            return null;
          }
          // F-41: mejoras de código con IA.
          case 'review.improvements.plan': {
            // F-41.2: proveedor y modelo activos (cambian con el selector de modelo).
            const ai = data.aiSettings as { activeProvider: string | null; providers: Array<Record<string, unknown>> };
            const active = ai.providers.find((p) => p.kind === ai.activeProvider && p.configured);
            const plan = data.improvementsPlan as Record<string, unknown>;
            return active
              ? { ...plan, provider: active.label, model: active.model ?? active.defaultModel }
              : plan;
          }
          case 'review.improvements.analyze':
            return { ...data.improvementsReport, aiDetection: Boolean(payload.detectAi) };
          case 'review.patch.check':
            return data.patchCheck;
          case 'review.patch.apply':
            return null;
          case 'vc.worktree.deletePreview': {
            const target = data.worktrees.find((w) => w.path === payload.path);
            return {
              path: String(payload.path ?? ''),
              branch: target?.branch ?? null,
              dirtyFiles: [],
              statusUnknown: false,
              branchMerged: false,
              isLocked: false,
            };
          }
          case 'vc.worktree.remove':
          case 'vc.worktree.ensureColors':
          case 'vc.worktree.setColor':
          case 'vc.worktree.setRepoBase':
          case 'vc.stage':
          case 'vc.unstage':
          case 'vc.discard':
          case 'vc.checkout':
          case 'vc.createBranch':
          case 'vc.deleteBranch':
          case 'vc.fetch':
          case 'vc.pull':
          case 'vc.push':
            return null;
          case 'shell.pickDirectory':
            return '/home/ana/proyectos';
          case 'forge.accounts':
            return forgeAccounts;
          case 'forge.connect': {
            const kind = String(payload.kind);
            const host =
              String(payload.host ?? '') ||
              ({ github: 'github.com', gitlab: 'gitlab.com', bitbucket: 'bitbucket.org' } as Record<string, string>)[kind];
            const account = {
              id: `${kind}:${host}:ana-${kind}`,
              kind,
              host,
              login: `ana-${kind}`,
              name: `Ana (${kind})`,
            };
            forgeAccounts = [...forgeAccounts.filter((a) => a.id !== account.id), account];
            return account;
          }
          case 'forge.disconnect':
            forgeAccounts = forgeAccounts.filter((a) => a.id !== payload.id);
            return null;
          case 'forge.repositories': {
            const q = String(payload.query ?? '').toLowerCase();
            return (data.forgeRepositories as Array<Record<string, unknown>>).filter(
              (r) => !q || String(r.nameWithOwner).toLowerCase().includes(q),
            );
          }
          case 'workspace.validateCloneUrl': {
            const url = String(payload.url ?? '');
            const valid = /^(https:\/\/|git@)[^\s]+\/[^\s]+$/.test(url);
            const name = url.split('/').pop()?.replace(/\.git$/, '') ?? null;
            return { valid, error: valid ? null : 'URL no válida', suggestedName: valid ? name : null };
          }
          case 'ssh.connections':
            return sshConnections;
          case 'ssh.saveConnection': {
            const input = payload.connection as Record<string, unknown>;
            const id = (payload.id as string | null) ?? `ssh-${sshConnections.length + 1}`;
            const conn = {
              id,
              name: String(input.name ?? '').trim() || input.host,
              host: input.host,
              port: input.port,
              user: input.user,
              auth: input.auth,
              label: sshLabel(input),
            };
            sshConnections = [...sshConnections.filter((c) => c.id !== id), conn];
            return conn;
          }
          case 'ssh.deleteConnection':
            sshConnections = sshConnections.filter((c) => c.id !== payload.id);
            sshRepos = sshRepos.filter((r) => r.connectionId !== payload.id);
            return null;
          case 'ssh.testConnection': {
            const input = payload.connection as Record<string, unknown>;
            if (input.host === 'offline.example.com') {
              throw { code: 'ssh.unreachable', message: 'No se pudo conectar con el servidor' };
            }
            return { os: 'Linux', gitVersion: 'git version 2.43.0', home: '/home/ana' };
          }
          case 'ssh.listDirectory': {
            const raw = String(payload.path ?? '');
            const key = raw === '' || raw === '~' ? '/home/ana' : raw;
            const dirs = data.sshDirectories as Record<string, unknown>;
            if (!dirs[key]) {
              throw { code: 'ssh.path-not-found', message: 'La carpeta remota no existe o no se puede abrir' };
            }
            return dirs[key];
          }
          case 'ssh.findRepositories':
            return {
              root: payload.root,
              depth: payload.depth,
              repositories: [
                { path: '/home/ana/src/api', name: 'api' },
                { path: '/home/ana/src/web', name: 'web' },
              ],
              truncated: false,
            };
          case 'ssh.repositories':
            return sshRepos.map(sshRepoDto);
          case 'ssh.addRepositories':
            for (const path of payload.paths as string[]) {
              if (!sshRepos.some((r) => r.connectionId === payload.connectionId && r.path === path)) {
                sshRepos.push({ connectionId: payload.connectionId, path });
              }
            }
            return null;
          case 'ssh.removeRepository':
            sshRepos = sshRepos.filter(
              (r) => !(r.connectionId === payload.connectionId && r.path === payload.path),
            );
            return null;
          case 'ssh.clone': {
            const path = `${payload.parentDir}/${payload.directoryName}`;
            sshRepos.push({ connectionId: payload.connectionId, path });
            return { path };
          }
          case 'ssh.repositoryStatus':
            return { branch: 'main', dirtyCount: 2, ahead: 1, behind: 0 };
          case 'sshKeys.list':
            return sshKeyState;
          case 'sshKeys.generate': {
            const name = String(payload.name ?? '').trim();
            if (sshKeyState.keys.some((k) => k.name === name)) {
              throw { code: 'ssh-key.exists', message: `Ya existe una clave con el nombre ${name}; elige otro` };
            }
            const rsa = payload.keyType === 'rsa';
            const key = {
              name,
              publicPath: `/home/ana/.ssh/${name}.pub`,
              privatePath: `/home/ana/.ssh/${name}`,
              keyType: rsa ? 'RSA' : 'ED25519',
              bits: rsa ? 4096 : 256,
              comment: String(payload.comment ?? ''),
              fingerprint: `SHA256:e2eGenerated${name}`,
              loaded: false,
            };
            sshKeyState.keys = [...sshKeyState.keys, key];
            sshKeyState.suggestedName = `${name}_2`;
            return key;
          }
          case 'sshKeys.publicKey': {
            const key = sshKeyState.keys.find((k) => k.name === payload.name);
            if (!key) throw { code: 'ssh-key.not-found', message: 'No existe la clave' };
            return sshPublicKey(key);
          }
          case 'sshKeys.addToAgent': {
            const expected = sshProtected[String(payload.name)];
            if (expected !== undefined && !payload.passphrase) {
              throw { code: 'ssh-key.passphrase-required', message: 'La clave tiene passphrase: escríbela para cargarla en el agente' };
            }
            if (expected !== undefined && payload.passphrase !== expected) {
              throw { code: 'ssh-key.wrong-passphrase', message: 'La passphrase no es correcta para esta clave' };
            }
            sshKeyState.keys = sshKeyState.keys.map((k) =>
              k.name === payload.name ? { ...k, loaded: true } : k,
            );
            return null;
          }
          case 'sshKeys.import': {
            const path = String(payload.path ?? '').trim().replace(/\.pub$/, '');
            const name = String(payload.name ?? '').trim() || path.split(/[\\/]/).pop() || '';
            if (!path.startsWith('/')) {
              throw { code: 'ssh-key.import-path', message: 'Indica la ruta absoluta de la clave privada que quieres importar' };
            }
            if (sshKeyState.keys.some((k) => k.name === name)) {
              throw { code: 'ssh-key.exists', message: `Ya existe una clave con el nombre ${name}; elige otro` };
            }
            const key = {
              name,
              publicPath: `/home/ana/.ssh/${name}.pub`,
              privatePath: `/home/ana/.ssh/${name}`,
              keyType: 'ED25519',
              bits: 256,
              comment: 'importada@e2e.test',
              fingerprint: `SHA256:e2eImported${name}`,
              loaded: false,
            };
            sshKeyState.keys = [...sshKeyState.keys, key];
            return key;
          }
          case 'sshKeys.delete': {
            if (String(payload.confirmation ?? '').trim() !== payload.name) {
              throw { code: 'ssh-key.confirmation-mismatch', message: `Escribe «${payload.name}» para confirmar el borrado` };
            }
            sshKeyState.keys = sshKeyState.keys.filter((k) => k.name !== payload.name);
            return null;
          }
          case 'sshKeys.test': {
            const host = ({ github: 'github.com', gitlab: 'gitlab.com', bitbucket: 'bitbucket.org' } as Record<string, string>)[
              String(payload.forge)
            ];
            if (payload.forge === 'gitlab') {
              return {
                host,
                status: 'denied',
                message: 'git@gitlab.com: Permission denied (publickey).',
              };
            }
            return {
              host,
              status: 'authenticated',
              user: 'ana-e2e',
              message: "Hi ana-e2e! You've successfully authenticated, but GitHub does not provide shell access.",
            };
          }
          case 'sshKeys.uploadToGitHub':
            return null;
          // F-39: configuración de git (los valores sensibles ya llegan redactados).
          case 'gitConfig.list':
            return payload.repo
              ? gitConfigState
              : { ...gitConfigState, local: [], hasLocal: false, conflicts: [] };
          case 'gitConfig.set': {
            const scope = String(payload.scope ?? 'global') as 'global' | 'local';
            const key = String(payload.key);
            const sensitive = /token|password|secret/i.test(key);
            const value = sensitive ? '••••••' : String(payload.value ?? '');
            const list = gitConfigState[scope];
            const existing = list.find((e) => e.key === key);
            if (existing) existing.value = value;
            else
              list.push({
                key,
                value,
                origin: scope === 'global' ? '/home/ana/.gitconfig' : '/home/ana/proyectos/arka-git/.git/config',
                scope,
                sensitive,
                readOnly: false,
                effective: true,
              });
            const eff = gitConfigState.effective.find((e) => e.key === key);
            if (scope === 'local' || !gitConfigState.local.some((e) => e.key === key)) {
              if (eff) Object.assign(eff, { value, scope });
              else gitConfigState.effective.push({ key, value, scope, sensitive });
            }
            if (key === 'diff.tool') toolsState.diffTool = value;
            if (key === 'merge.tool') toolsState.mergeTool = value;
            return null;
          }
          case 'gitConfig.unset': {
            const scope = String(payload.scope ?? 'global') as 'global' | 'local';
            gitConfigState[scope] = gitConfigState[scope].filter((e) => e.key !== payload.key);
            gitConfigState.conflicts = gitConfigState.conflicts.filter((c) => c.key !== payload.key);
            return null;
          }
          case 'gitConfig.externalTools':
            return toolsState;
          case 'gitConfig.openDiffTool':
          case 'gitConfig.openMergeTool':
            return null;
          case 'workspace.clone':
            return { path: `${payload.parentDir}/${payload.directoryName}` };
          case 'shell.notify':
          case 'shell.openExternal':
          case 'shell.showInFolder':
          case 'shell.openAssistantWindow':
          case 'shell.assistantFullscreen':
          case 'shell.openTerminal':
            return null;
          // F-37: un lado del visor de binarios (`rev^` = padre, `rev` = revisión).
          case 'vc.blob': {
            const side = payload.side as { kind: string; rev?: string };
            const rev = String(side.rev ?? '');
            const key =
              side.kind === 'rev' ? (/\^1?$/.test(rev) ? 'rev^' : 'rev') : side.kind;
            const path = String(payload.path ?? '');
            return (
              (data.blobs as Record<string, unknown>)[`${key}|${path}`] ?? {
                path,
                exists: false,
                size: 0,
                mime: 'application/octet-stream',
                kind: 'binary',
              }
            );
          }
          case 'shell.openBlob':
            return null;
          default:
            if (!unknown.includes(type)) unknown.push(type);
            return null;
        }
      };

      const invoke = async (
        command: string,
        args: Record<string, unknown> = {},
      ): Promise<unknown> => {
        const type = String(args.messageType ?? '');
        calls.push({ command, type, payload: args.payload });
        // F-24.5: la terminal remota no pasa por el bus; solo viajan conexión y ruta.
        if (command === 'terminal_open_ssh') {
          calls.push({
            command,
            type: 'terminal_open_ssh',
            payload: { connectionId: args.connectionId, path: args.path },
          });
          return { id: `pty-ssh-${calls.length}`, title: 'ana@dev.example.com · ssh' };
        }
        // F-18: el PTY no existe en el navegador; basta con una sesión simulada.
        if (command === 'terminal_open') {
          return { id: `pty-${calls.length}`, title: `${String(args.cwd ?? '')} · bash` };
        }
        if (command.startsWith('terminal_')) {
          return null;
        }
        // F-42: la bandeja vive en el shell; el mock solo dice si hay y registra «Salir».
        if (command === 'app_background_info') {
          return data.backgroundInfo;
        }
        if (command === 'app_quit') {
          return null;
        }
        // El backend devuelve errores como rechazo del Promise.
        const rejection = rejected[type];
        if (rejection) {
          throw rejection;
        }
        const result = handle(type, (args.payload as Record<string, unknown>) ?? {});
        // `dispatch_stream` ya ha ido entregando fragmentos por el Channel; aquí basta
        // con simular uno para que la UI muestre progreso y luego el resultado final.
        const channel = args.onChunk as { onmessage?: (chunk: unknown) => void } | undefined;
        if (command === 'dispatch_stream' && channel?.onmessage) {
          if (type === 'workspace.clone') {
            const lines = [
              "Cloning into 'repo'...",
              'remote: Enumerating objects: 100% (1200/1200), done.',
              'remote: Compressing objects: 100% (640/640), done.',
              'Receiving objects:  35% (420/1200), 2.10 MiB | 4.20 MiB/s',
              'Receiving objects:  72% (864/1200), 5.40 MiB | 4.60 MiB/s',
            ];
            for (const line of lines) {
              channel.onmessage(line);
              if (data.cloneStepMs) await new Promise((r) => setTimeout(r, data.cloneStepMs));
            }
            if (data.cloneStepMs) await new Promise(() => undefined);
          } else if (type === 'assistant.agent') {
            // #224: el agente emite su progreso como JSON (`AgentProgressDto`).
            for (const step of data.agentProgress as unknown[]) {
              if (data.agentStepMs) await new Promise((r) => setTimeout(r, data.agentStepMs));
              channel.onmessage(JSON.stringify(step));
            }
            if (data.agentHold) await new Promise(() => undefined);
            if (data.agentStepMs) await new Promise((r) => setTimeout(r, data.agentStepMs));
          } else if (type === 'review.improvements.analyze') {
            // F-41: el modelo responde JSON por fragmentos; la UI deduce los pasos de él.
            for (const event of data.improveChunks as unknown[]) {
              if (data.improveStepMs) await new Promise((r) => setTimeout(r, data.improveStepMs));
              channel.onmessage(JSON.stringify(event));
            }
            if (data.improveHold) await new Promise(() => undefined);
          } else if (type === 'vc.worktree.remove') {
            // #400: fases del borrado; con `removeWorktreeHold` se queda borrando archivos.
            for (const phase of ['phase:check', 'phase:status', 'phase:remove']) {
              channel.onmessage(phase);
              if (data.removeWorktreeStepMs) {
                await new Promise((r) => setTimeout(r, data.removeWorktreeStepMs));
              }
            }
            if (data.removeWorktreeHold) {
              // `finishRemoval()` termina bien; `finishRemoval('mensaje')` simula un error de git.
              const error = await new Promise<string | undefined>((resolve) => {
                (w.__ARKA_E2E__ as Record<string, unknown>).finishRemoval = resolve;
              });
              if (error) throw { code: 'git.failed', message: error };
            }
          } else if (type === 'vc.rebase') {
            // #367: el rebase anuncia cada paso aplicado (`rebase-step i/n <hash>`).
            const plan = ((args.payload as Record<string, unknown>).plan ?? []) as Array<{
              hash: string;
              action: string;
            }>;
            for (const [i, step] of plan.entries()) {
              if (step.action === 'drop') continue;
              channel.onmessage(`rebase-step ${i + 1}/${plan.length} ${step.hash}`);
              if (data.rebaseStepMs) await new Promise((r) => setTimeout(r, data.rebaseStepMs));
            }
          } else if (type === 'assistant.chat') {
            for (const word of String(data.chatReply).split(' ')) channel.onmessage(`${word} `);
          } else {
            channel.onmessage('Progreso simulado');
          }
        }
        return result;
      };

      class Channel {
        onmessage: ((chunk: unknown) => void) | null = null;
      }

      w.__TAURI__ = { core: { invoke, Channel } };
      w.__ARKA_E2E__ = { calls, unknown };
    },
    { data: fixtures, rejected: reject },
  );
}
