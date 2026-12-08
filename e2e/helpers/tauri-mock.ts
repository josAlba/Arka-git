import type { Page } from '@playwright/test';

import { fixtures as defaultFixtures } from './fixtures';

type Fixtures = typeof defaultFixtures;

export interface TauriMockOptions {
  fixtures?: Partial<Fixtures>;
  /** Mensajes que deben rechazarse con `{ code, message }`. */
  reject?: Record<string, { code: string; message: string }>;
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
      const unknown: string[] = [];
      let forgeAccounts = [...(data.forgeAccounts as Array<Record<string, unknown>>)];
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
          files: [
            {
              path: 'crates/arka-ui/src/a11y.rs',
              status: 'A',
              additions: 96,
              deletions: 0,
            },
            {
              path: 'e2e/tests/a11y.spec.ts',
              status: 'M',
              additions: 42,
              deletions: 3,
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

      const handle = (type: string, payload: Record<string, unknown>): unknown => {
        switch (type) {
          case 'system.environment':
            return data.environment;
          case 'system.volumes':
            return [];
          case 'settings.get':
            return data.settings;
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
            return { activeProfileId: profileId };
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
            return data.history;
          case 'vc.commit':
            return detailFor(String(payload.hash ?? ''));
          case 'vc.commitFileDiff':
          case 'vc.diff':
            return 'diff --git a/crates/arka-ui/src/a11y.rs b/crates/arka-ui/src/a11y.rs\nindex 1111111..2222222 100644\n--- a/crates/arka-ui/src/a11y.rs\n+++ b/crates/arka-ui/src/a11y.rs\n@@ -1,2 +1,3 @@\n # Arka Git\n+Nueva línea E2E\n';
          case 'vc.fileDiff':
            return fileDiff(String(payload.path ?? 'README.md'));
          case 'vc.status':
            return data.status;
          case 'vc.branches':
            return data.branches;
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
          case 'assistant.prompts':
            return data.chatPrompts;
          case 'assistant.history':
            return data.chatHistory;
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
              lastIndexedAt: null,
              mcpEnabled: true,
              mcpPort: 47615,
              ...(data.memoryStatus as Record<string, unknown>),
            };
          }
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
            return null;
          case 'vc.submodules':
            return data.submodules;
          case 'vc.lfs.status':
            return data.lfsStatus;
          case 'vc.ignore.preview':
            return data.ignorePreview;
          case 'vc.ignore.add':
            return null;
          case 'vc.submodules.update':
          case 'vc.submodules.sync':
          case 'vc.lfs.pull':
            return null;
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
          case 'workspace.clone':
            return { path: `${payload.parentDir}/${payload.directoryName}` };
          case 'shell.notify':
          case 'shell.openExternal':
          case 'shell.showInFolder':
          case 'shell.openAssistantWindow':
          case 'shell.openTerminal':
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
        // F-18: el PTY no existe en el navegador; basta con una sesión simulada.
        if (command === 'terminal_open') {
          return { id: `pty-${calls.length}`, title: `${String(args.cwd ?? '')} · bash` };
        }
        if (command.startsWith('terminal_')) {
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
