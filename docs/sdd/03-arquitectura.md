# 03 · Arquitectura

## Vista general

Arka es una aplicación **Tauri 2** escrita íntegramente en **Rust** ([ADR-0008](../adr/0008-migracion-a-rust-tauri-leptos.md)),
con un núcleo hexagonal (puertos y adaptadores) y la interfaz en **Leptos** compilada a WebAssembly:

```
┌──────────────────────── UI · arka-ui (Leptos → WASM, webview del sistema) ────────────────────────┐
│  Pantallas · Wizards · Grafo SVG · Heatmap · estado con signals                                   │
│  Solo conoce el contrato tipado (arka-contract)                                                    │
└──────────────▲─────────────────────────────────────────────────────────────┬──────────────────────┘
               │ invoke("dispatch" | "dispatch_stream" + Channel | "cancel_stream")
┌──────────────┴──────────────── App · arka-app (src-tauri) ─────────────────▼──────────────────────┐
│  Router IPC ──▶ Bus CQRS ──▶ Handlers (arka-core::application) ──▶ puertos (traits)                │
│  Composition root (container.rs) ◀── Adaptadores (arka-infra)                                     │
│     git/gh CLI (tokio::process) · OpenRouter/Anthropic/OpenAI (reqwest) · JSON · keyring           │
└────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

## Capas = crates (regla de dependencia impuesta por Cargo)

| Capa | Crate / ruta | Puede depender de | Contiene |
|------|--------------|-------------------|----------|
| **Contrato** | `crates/arka-contract` | `serde` | Mensajes CQRS (`Message` con `TYPE`, `KIND`, `Output`) y DTOs |
| **Dominio** | `crates/arka-core/src/<ctx>/domain` | `shared`, contrato | VOs, agregados, servicios de dominio |
| **Aplicación** | `crates/arka-core/src/<ctx>/application` | dominio, `shared` | Handlers (uno por mensaje), puertos (traits) |
| **Infraestructura** | `crates/arka-infra` | `arka-core`, tokio, reqwest, keyring | Adaptadores de git/gh, IA, JSON, llavero |
| **Entrega** | `src-tauri` (`arka-app`) | todo lo anterior + Tauri | Composition root, comandos IPC, diálogos, modo smoke |
| **UI** | `crates/arka-ui` | **solo** `arka-contract` | Componentes Leptos, estado de vista |

`crates/arka-core/tests/architecture.rs` verifica además que el núcleo no declara dependencias de E/S ni usa
`std::fs`, `std::process` o `std::net`.

## Bounded contexts

| Contexto | Responsabilidad | Agregados / modelos clave |
|----------|-----------------|---------------------------|
| `workspace` | Repos conocidos: abrir, init, clonar, recientes, favoritos, grupos y escaneo de carpetas | `RecentRepositories`, `ProjectGroups`, `RepositoryPath`, `CloneUrl`, `InitOptions` |
| `version-control` | Todo lo que ocurre dentro de un repo git | `CommitHash`, `BranchName`, `CommitMessage`, `HistoryFilter`, `GraphLayout`, `WorkingTreeStatus` |
| `insights` | Estadísticas y mapa de actividad | `ActivityCalendar`, `Streaks` |
| `assistant` | IA multi-proveedor | `AiProviderConfig`, `PromptBuilder`, `CommitSuggestion` |
| `forge` | GitHub vía `gh`: PRs, issues, repos remotos | `PullRequestDraft`, `PullRequest`, `Issue` |
| `settings` | Preferencias de la app | `AppSettings` |
| `ssh` | Conexiones SSH y repositorios en máquinas remotas (F-24, ADR-0010) | `SshConnection`, `SshHost`, `RemotePath`, `SshRepositories` |
| `review` | Revisión de código de PRs y ramas (F-33): «Revisado», borradores, IA y seguimiento de correcciones | `ReviewTarget`, `ReviewBook`, `DraftComment` |

Relaciones (context map):
- `insights` es **downstream** de `version-control` (consume `CommitSummary` vía query, *conformist*).
- `assistant` es un **servicio genérico**: recibe texto (diffs, logs) y devuelve sugerencias; no conoce git.
- `forge` es **downstream** de `version-control` para ramas, con **ACL** sobre la salida JSON de `gh`.
- `review` es **downstream** de `version-control` (reutiliza `RefCompareGateway` de F-30) y usa `assistant` por su
  capa de aplicación (`Completion`); las revisiones de PR van por su propio puerto (`PullRequestReviewGateway`).

## CQRS

```rust
pub trait Message: Serialize + DeserializeOwned + Send + 'static {
    const TYPE: &'static str;          // p. ej. "vc.history"
    const KIND: MessageKind;           // Query | Command
    type Output: Serialize + DeserializeOwned;
}

#[async_trait]
pub trait Handler<M: Message>: Send + Sync {
    async fn handle(&self, msg: M, ctx: &Ctx) -> AppResult<M::Output>;
}
```

- `Bus::register::<M, _>(handler)` (un handler por mensaje; duplicados = pánico en arranque) y
  `dispatch_json(kind, type, payload, ctx)` desde el IPC, que valida que el tipo exista y sea de la clase indicada.
- **Commands** cambian estado y devuelven `()` o un identificador; **queries** devuelven DTOs y no mutan.
- `Ctx` lleva el **streaming** (`ctx.emit(chunk)`, conectado a un `tauri::ipc::Channel`) y la **cancelación**
  cooperativa (`cancel_stream` → `ctx.is_cancelled()`).
- Middlewares del bus para auditoría (F-15) y tiempos.

### Flujo de un comando
```
UI ─▶ invoke("dispatch", {kind:"command", messageType:"vc.commit.create", payload}) ─▶ ipc::dispatch
   ─▶ Bus ─▶ CommitHandler ─▶ CommitMessage::create() (dominio valida)
   ─▶ WorkingTreeGateway::commit() (puerto) ─▶ GitWorkingTree (tokio::process git commit -F -) ─▶ Ok(HashDto)
UI ◀── JSON tipado (o ErrorDto {code, message}) ── refresco de queries afectadas
```

## Puertos principales

| Puerto | Contexto | Adaptador(es) |
|--------|----------|---------------|
| `GitRunner` | infra | `tokio::process`, timeout y cancelación con `Ctx`. Límite por defecto siempre (`GitTimeouts`, #329): red sin hooks 120 s sin salida, local 60 s, largas/hooks/firma 30 min; `GitOptions::timeout` lo sustituye. Cancelar o agotar el tiempo mata el grupo de procesos entero. `index.lock` ocupado → `git.stale-lock` (se limpia con `ClearStaleLock` si no hay git vivo, si no `git.lock-in-use`) |
| `RepositoryInspector` | workspace | `GitRepositoryInspector` |
| `RepositoryFactory` (init/clone) | workspace | `GitRepositoryFactory` |
| `RepositoryScanner` (F-19.6) | workspace | `GitRepositoryScanner` (`tokio::fs`, sin symlinks) |
| `GroupIdGenerator` (F-19.2) | workspace | `UuidIdGenerator` |
| `DocumentStore<T>` | shared | `JsonDocumentStore` (escritura atómica), `InMemoryDocumentStore` (tests) |
| `CommitHistoryReader` | version-control | `GitLogReader` (+ `GitLogParser`) |
| `WorkingTreeGateway` | version-control | `GitWorkingTree` (+ `PorcelainV2Parser`) |
| `BranchGateway`, `RemoteGateway`, `StashGateway`, `TagGateway`, `IntegrationGateway` | version-control | `Git*` |
| `AiCompletionPort` | assistant | `OpenRouterProvider`, `AnthropicProvider`, `OpenAIProvider` |
| `SecretStore` | assistant | `KeyringSecretStore` (llavero del sistema) |
| `ForgeGateway` | forge | `GhCliForge` |
| `SettingsStore` | settings | `JsonSettingsStore` |
| `SshGateway` (F-24) | ssh | `SshCli` (cliente `ssh` del sistema, comando remoto entrecomillado POSIX) |
| `ReviewGitReader`, `PullRequestReviewGateway`, `ReviewStateStore` (F-33) | review | `GitReview`, `GhCli` (`gh api`), `JsonDocumentStore` (`review-state.json`) |

## Estructura de carpetas

```
Cargo.toml                    # workspace
crates/
├─ arka-contract/             # mensajes y DTOs compartidos (UI ↔ backend)
├─ arka-core/                 # dominio + aplicación (sin E/S)
│  ├─ src/shared/             # DomainError, Bus, Ctx, Clock, DocumentStore
│  ├─ src/{workspace,version_control,insights,identity,assistant,settings}/{domain,application}
│  └─ tests/architecture.rs
├─ arka-infra/                # adaptadores (git, IA, almacenamiento, llavero) + tests de integración
└─ arka-ui/                   # Leptos (WASM): index.html, styles.css, src/
src-tauri/                    # arka-app: main.rs, container.rs, ipc.rs, shell.rs, smoke.rs, tauri.conf.json
```
Los tests unitarios viven junto al código (`#[cfg(test)]`); los de integración con git real en `crates/arka-infra/tests/`.

## Decisiones clave (ver ADRs)
- [ADR-0008](../adr/0008-migracion-a-rust-tauri-leptos.md) Rust: Tauri 2 + Leptos (sustituye a ADR-0001).
- [ADR-0002](../adr/0002-git-cli-como-motor.md) Binario `git` del sistema como motor (no libgit2/isomorphic-git).
- [ADR-0003](../adr/0003-cqrs-in-process-sobre-ipc.md) CQRS en proceso con contrato IPC tipado.
- [ADR-0004](../adr/0004-ia-multi-proveedor.md) IA multi-proveedor con puerto único y OpenRouter como ciudadano de primera.
- [ADR-0005](../adr/0005-gh-cli-para-github.md) `gh` CLI para la integración con GitHub.
- [ADR-0006](../adr/0006-gitflow-y-releases.md) GitFlow ligero y releases por tag.

## Seguridad
- Tauri con **CSP estricta**, `freezePrototype` y *capabilities* mínimas (diálogo de carpeta, abrir enlaces, revelar en carpeta).
- El router IPC solo acepta mensajes registrados en el bus y de la clase correcta (query/command).
- Enlaces externos solo `https://`.
- Rutas de repositorio normalizadas; rutas de usuario tras `--`; refs que empiezan por `-` rechazadas; `discard` rechaza rutas fuera del repo.
- Claves de IA solo en el llavero del sistema; la UI únicamente ve `configured: bool`.
