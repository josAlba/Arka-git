# 03 · Arquitectura

## Vista general

Arka es una aplicación **Electron** con tres procesos lógicos y un núcleo hexagonal (puertos y adaptadores):

```
┌──────────────────────────── Renderer (React, sandbox) ────────────────────────────┐
│  Pantallas · Wizards · Grafo SVG · Heatmap · Stores (zustand)                     │
│  Solo conoce: contrato IPC tipado (src/shared/contract.ts) + DTOs                 │
└──────────────▲──────────────────────────────────────────────┬─────────────────────┘
               │ window.arka.query/command/stream (preload, contextBridge)
┌──────────────┴──────────────────── Main process ────────────▼─────────────────────┐
│  IPC router ──▶ CommandBus / QueryBus ──▶ Handlers (capa de aplicación)           │
│                                              │ usan puertos                       │
│  Composition root (container.ts) ◀── Adaptadores de infraestructura               │
│     GitCli · GhCli · OpenRouter/Anthropic/OpenAI · JsonStore · SafeStorage        │
└────────────────────────────────────────────────────────────────────────────────────┘
```

## Capas (regla de dependencia: hacia dentro)

| Capa | Ubicación | Puede depender de | Contiene |
|------|-----------|-------------------|----------|
| **Dominio** | `src/core/<ctx>/domain` | `src/core/shared/domain` | Agregados, entidades, VOs, servicios de dominio, eventos, puertos de repositorio |
| **Aplicación** | `src/core/<ctx>/application` | dominio, `shared/application` | Commands, Queries, Handlers, puertos (gateways), DTOs |
| **Infraestructura** | `src/core/<ctx>/infrastructure` | aplicación, dominio, Node | Adaptadores: git CLI, gh CLI, HTTP IA, persistencia |
| **Entrega (main)** | `src/main` | todo lo anterior + Electron | Composition root, IPC, ventanas, menús, auto-update |
| **Preload** | `src/preload` | `src/shared` | Puente `contextBridge` mínimo |
| **UI** | `src/renderer` | `src/shared` (contrato y DTOs) | React, estado de vista, componentes |

Las reglas se **imponen con ESLint** (`no-restricted-imports`) y un test de arquitectura (`tests/architecture`).

## Bounded contexts

| Contexto | Responsabilidad | Agregados / modelos clave |
|----------|-----------------|---------------------------|
| `workspace` | Repos conocidos: abrir, init, clonar, recientes, favoritos | `RecentRepositories`, `RepositoryPath`, `CloneUrl`, `InitOptions` |
| `version-control` | Todo lo que ocurre dentro de un repo git | `CommitHash`, `BranchName`, `CommitMessage`, `HistoryFilter`, `GraphLayout`, `WorkingTreeStatus` |
| `insights` | Estadísticas y mapa de actividad | `ActivityCalendar`, `Streaks` |
| `assistant` | IA multi-proveedor | `AiProviderConfig`, `PromptBuilder`, `CommitSuggestion` |
| `forge` | GitHub vía `gh`: PRs, issues, repos remotos | `PullRequestDraft`, `PullRequest`, `Issue` |
| `settings` | Preferencias de la app | `AppSettings` |

Relaciones (context map):
- `insights` es **downstream** de `version-control` (consume `CommitSummary` vía query, *conformist*).
- `assistant` es un **servicio genérico**: recibe texto (diffs, logs) y devuelve sugerencias; no conoce git.
- `forge` es **downstream** de `version-control` para ramas, con **ACL** sobre la salida JSON de `gh`.

## CQRS

```ts
// src/core/shared/application/bus.ts
interface Command<T extends string, P> { type: T; payload: P }
interface CommandHandler<C, R> { handle(cmd: C): Promise<Result<R>> }
interface QueryHandler<Q, R>   { handle(q: Q, sink?: StreamSink): Promise<Result<R>> }
```

- `InMemoryCommandBus` / `InMemoryQueryBus`: registro `type → handler`; error tipado si no hay handler.
- **Middlewares** del bus: logging/auditoría (F-15), medición de tiempos, captura de errores → `Result.fail`.
- El **contrato** `src/shared/contract.ts` declara `CommandMap` y `QueryMap` (`type → {payload, result}`),
  compartido por main y renderer → tipado extremo a extremo sin duplicar tipos.
- Las respuestas IA en streaming usan `QueryHandler` con un `StreamSink` (`onChunk`) que el router IPC conecta a
  eventos `arka:stream:<requestId>`.

### Flujo de un comando
```
UI ─▶ arka.command('vc.commit', {repo, message}) ─▶ ipcMain.handle('arka:command')
   ─▶ CommandBus.dispatch ─▶ CommitHandler ─▶ CommitMessage.create() (dominio valida)
   ─▶ GitWorkingTree.commit() (puerto) ─▶ GitCliAdapter (execFile git commit -F -) ─▶ Result.ok()
UI ◀── Result serializado {ok:true} ─── refresco de queries afectadas (invalidation keys)
```

## Puertos principales

| Puerto | Contexto | Adaptador(es) |
|--------|----------|---------------|
| `GitRunner` | shared infra | `NodeGitRunner` (execFile, timeout, cancelación con AbortSignal) |
| `RepositoryInspector` | workspace | `GitRepositoryInspector` |
| `RepositoryFactory` (init/clone) | workspace | `GitRepositoryFactory` |
| `RecentRepositoriesStore` | workspace | `JsonRecentRepositoriesStore`, `InMemory…` (tests) |
| `CommitHistoryReader` | version-control | `GitLogReader` (+ `GitLogParser`) |
| `WorkingTreeGateway` | version-control | `GitWorkingTree` (+ `PorcelainV2Parser`) |
| `BranchGateway`, `RemoteGateway`, `StashGateway`, `TagGateway`, `IntegrationGateway` | version-control | `Git*` |
| `AiCompletionPort` | assistant | `OpenRouterProvider`, `AnthropicProvider`, `OpenAIProvider` |
| `SecretStore` | assistant | `SafeStorageSecretStore`, `InMemorySecretStore` |
| `ForgeGateway` | forge | `GhCliForge` |
| `SettingsStore` | settings | `JsonSettingsStore` |

## Estructura de carpetas

```
src/
├─ core/
│  ├─ shared/{domain,application,infrastructure}   # Result, errores, VO base, buses, GitRunner
│  ├─ workspace/{domain,application,infrastructure}
│  ├─ version-control/{domain,application,infrastructure}
│  ├─ insights/{domain,application}
│  ├─ assistant/{domain,application,infrastructure}
│  ├─ forge/{domain,application,infrastructure}
│  └─ settings/{domain,application,infrastructure}
├─ shared/contract.ts        # CommandMap / QueryMap / DTOs (único import permitido al renderer)
├─ main/                     # index.ts, container.ts, ipc-router.ts, window.ts
├─ preload/index.ts
└─ renderer/                 # React app
tests/
├─ architecture/             # reglas de dependencia
├─ integration/              # adaptadores contra git real en repos temporales
└─ fixtures/
```
Los tests unitarios viven junto al código (`*.test.ts`).

## Decisiones clave (ver ADRs)
- [ADR-0001](../adr/0001-electron-typescript.md) Electron + TypeScript + React.
- [ADR-0002](../adr/0002-git-cli-como-motor.md) Binario `git` del sistema como motor (no libgit2/isomorphic-git).
- [ADR-0003](../adr/0003-cqrs-in-process-sobre-ipc.md) CQRS en proceso con contrato IPC tipado.
- [ADR-0004](../adr/0004-ia-multi-proveedor.md) IA multi-proveedor con puerto único y OpenRouter como ciudadano de primera.
- [ADR-0005](../adr/0005-gh-cli-para-github.md) `gh` CLI para la integración con GitHub.
- [ADR-0006](../adr/0006-gitflow-y-releases.md) GitFlow ligero y releases por tag.

## Seguridad
- `BrowserWindow`: `contextIsolation`, `sandbox`, `nodeIntegration:false`, CSP estricta, sin `remote`.
- `will-navigate` y `setWindowOpenHandler` bloquean navegación; enlaces externos con `shell.openExternal` y lista blanca `https:`.
- El router IPC valida que `type` exista en el contrato y que el remitente sea la ventana propia.
- Rutas de repositorio normalizadas y verificadas antes de ejecutar git (`cwd` siempre explícito).
- Argumentos de usuario a git van tras `--` cuando son rutas, y se rechazan refs que empiezan por `-`.
