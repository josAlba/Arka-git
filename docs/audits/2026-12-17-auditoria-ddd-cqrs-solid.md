# Auditoría DDD · CQRS · SOLID · bugs · rendimiento (v0.22.0, 2026-12-17)

**Alcance:** `arka-core`, `arka-contract`, `arka-infra`, `src-tauri` y `arka-ui`. Revisión de solo lectura sobre `d55449f`. No se ha modificado código.

**Comprobaciones automáticas:**
- `cargo clippy --workspace --all-targets -D warnings`: limpio.
- `cargo test -p arka-core -p arka-contract`: 1035 tests en verde, más los de arquitectura.

Todos los hallazgos de severidad alta se han verificado leyendo el código. El de pathspec se ha reproducido además con git real.

---

## 1. Prioridad alta

| # | Área | Hallazgo | Dónde | Arreglo |
|---|---|---|---|---|
| A1 | Bug / pérdida de datos | **Las rutas del usuario se pasan como pathspec glob.** `--` no desactiva la magia de pathspec. Descartar un fichero sin seguimiento llamado `*.log` ejecuta `git clean -- '*.log'` y borra también `a.log` y `b.log`. `checkout -- 't*'` revierte `t1` y `t2`. | `arka-infra/src/git/version_control.rs:564-609` (stage, unstage, discard) | Usar `--literal-pathspecs` (o `GIT_LITERAL_PATHSPECS=1` por defecto en `GitRunner`) y desactivarlo solo donde se usa `:(exclude)`. Añadir tests con `*`, `[x]` y `:x`. |
| A2 | Seguridad | **El entrecomillado remoto no es seguro en `fish`.** `shell_quote` usa `'\''`, pero en fish `\'` es un escape dentro de comillas simples. Una ruta remota como `a\';touch pwned;#` ejecuta código. `RemotePath::parse` acepta `\`. | `arka-core/src/ssh/domain/remote_shell.rs:11-23, 49` | Rechazar `\` en `RemotePath` y en `shell_quote` (o pasar los valores en base64). Añadir un test. |
| A3 | Seguridad | **Los tokens de todas las forjas van en el entorno de cada push, fetch o pull.** `credential_env` exporta `ARKA_FORGE_TOKEN_{i}` de todas las cuentas, y los hooks (husky, npm…) los heredan. | `arka-infra/src/git/runner.rs:170-194, 288-292`; `forge.rs:401-404` | Un helper que lea el token de un pipe efímero o, como mínimo, solo el token del host del remoto. Cachear `host_credentials`. |
| A4 | Seguridad | **`PRIVATE-TOKEN` (GitLab) y `x-api-key` (Anthropic) se reenvían en redirecciones a otro host.** reqwest solo elimina `Authorization` y `Cookie`. | `arka-infra/src/forge.rs:23-30, 84`; `ai/anthropic.rs:63` | `redirect::Policy::none()`, o una política que corte al cambiar de host. |
| A5 | Seguridad | **`terminal_open` acepta `shell` desde la webview.** Un XSS (markdown de un PR o de la IA) puede lanzar cualquier binario. | `src-tauri/src/terminal.rs:166-191` | Leer el shell de `AppSettings` en el lado Rust e ignorar el parámetro del IPC. |
| A6 | Bug (WASM) | **Pánicos por señales o `Callback` desmontados tras `.await`.** En leptos 0.8, `get_untracked`, `get_value` y `Callback::run` hacen `panic!` si el owner ya no existe, y la app queda inservible. `app.rs:651` remonta la pantalla al cambiar de pestaña. Hay unas 177 llamadas `.run(` después de un `.await` y solo 5 `try_run`. | p. ej. `arka-ui/src/screens/repo.rs:2035, 2074`; `projects.rs:1313-1326`; `wizards/conflicts.rs:53` | Usar `try_run`, `try_get_value` y `try_with_untracked` después de un `.await`. Añadir un lint o test de grep en CI. Mover el estado de «Traer todos» al `Store`. |
| A7 | Regla 6 | **«Abortar» y «Saltar» del banner de operación se ejecutan con un clic.** `rebase --skip` y `merge --abort` descartan trabajo; el Conflict Wizard sí pide confirmación. | `arka-ui/src/screens/repo.rs:1715-1730, 1783-1797` | Paso de confirmación con un resumen y `CommandPreview`. |
| A8 | Bug / pérdida de datos | **Al recuperar el foco se pierden las resoluciones de conflicto sin guardar y la selección de hunks.** `status_signal` es un `Signal::derive` sin deduplicar. Su efecto hace `conflict_file.set(None)` y `selection.clear()` en cada `refresh_status`. | `arka-ui/src/screens/repo.rs:1933, 2255`; `changes_view.rs:599-653` | Convertir `status` en `Memo` (`PartialEq` en `StatusDto`) y no vaciar el estado mientras el fichero y su fingerprint no cambien. |

## 2. Arquitectura

### CQRS
- **Commands que devuelven read models** (constitución IV). Hay unos 13 casos claros:
  - `OpenRepository`, `SaveProjectGroup`
  - `ImportGlobalIdentity`, `SetGlobalProfile`, `SyncGlobalIdentity`
  - `SaveChatPrompt`, `ChatHistorySave`
  - `ConnectForge`, `SaveSshConnection`, `GhCreateRepository`
  - `McpConfigureClient`, `GenerateSshKey`, `ImportSshKey`

  Están en `arka-contract/src/lib.rs`. `OperationOutcomeDto` (merge, rebase, reset…) y `PushTags` son resultados de la operación y son defendibles. → Devolver `()`/id y releer con una query, o documentar las excepciones en un ADR.
- `TestConnection` es un Command de solo lectura y debería ser Query, como `TestSshConnection`. `ResolveAllConflicts` es una Query con nombre de mutación; propuesta: `SuggestAllConflictResolutions`.
- **Queries que escriben:**
  - La búsqueda de memoria y `load_snapshot` hacen un UPSERT en SQLite y pueden crear `.git/arka/meta.json` (`arka-infra/src/memory/sqlite.rs:146-180, 421-434`).
  - → En lecturas, `repo_identity_with(.., false)`.
- **Un struct para varios mensajes:**
  - `CommitReviewQueue` maneja una query y tres commands (`arka-core/src/memory/application/commit_review.rs:359-410`).
  - `CommitReviewQueries` maneja tres queries (`:309-333`).
  - → Un struct por mensaje.
- `Reset --hard` no lleva un «lease». Entre el preview y la confirmación, HEAD o el destino pueden cambiar (`version_control/application/integration.rs:398-420`). → Añadir `expected_head` y el oid destino, como hace `ForcePush`.

### DDD
- **Ciclo entre bounded contexts `assistant` ↔ `memory`:**
  - `assistant/application/handlers.rs:33-37` importa el dominio de `memory`.
  - `memory/domain/commit_review.rs:16` importa `assistant::domain::Prompt`.
  - → Shared kernel explícito (`Prompt`, `PromptMessage`, `SecretsPolicy`, `estimate_tokens`).
- **Otros dominios importados desde otro contexto:**
  - `review` → `memory::redaction`
  - `github` → `version_control::BranchName`
  - `version_control` ↔ `workspace` (`CloneUrl`)
  - `ssh` → `version_control` y `workspace`
  - → Mover `BranchName` y `CloneUrl` al shared kernel.
- **El dominio depende del contrato:** 47 de 94 ficheros `*/domain/` importan `arka_contract`; p. ej. `HistoryFilter(HistoryFilterDto)`. → Tipos propios en el dominio y mapeo a DTO en la capa de aplicación.
- **Validación de refs y rutas duplicada y divergente:** hay unas 12 copias de `safe_ref`/`safe_path` con reglas distintas (`..`, `\0`, `\n`, `\` en Windows), en `version_control/application/handlers.rs:683, 778`, `compare.rs:15,31`, `bisect.rs:16` y `review/domain/target.rs:16,58`. → VOs `GitRef` y `RepoRelativePath`.
- **Lógica de dominio en adaptadores:**
  - El rebase interactivo es una máquina de estados en infra (`arka-infra/src/git/integration.rs:320-440`).
  - `ensure_clean` en `github/cli.rs:202-216`.
  - La decisión de limpieza en `git/worktrees.rs:36-47`.
  - Mensajes en español en infra, fuera de i18n.
- **Reglas de dominio duplicadas en la UI:**
  - `worktree_cleanup.rs:17-31`
  - `branch_worktree.rs:22-30` (`first_free_color`)
  - `git_config.rs:36-58`
  - `format.rs:647, 714` (ya existe `ValidateBranchName`)
  - → Exponer queries de preview o validación.
- **`tests/architecture.rs` es una lista negra con huecos:**
  - No detecta `std::env`, `std::io`, `std::thread`, `SystemTime`/`Instant` ni crates como `rusqlite`.
  - Ya se cuela `Instant::now()` en `shared/bus.rs:166`.
  - → Lista blanca de dependencias.
- La UI invoca `app_background_info` y `app_quit` fuera del bus (`components/background.rs:41, 61`). La terminal está justificada (ADR-0007), pero la constitución VII no recoge esa excepción.

### SOLID
- **ISP: puertos que mezclan lectura y escritura.**
  - `GitHubGateway`: 16 métodos.
  - `RepositoryMaintenance`: 11.
  - `MemoryStore`: 12.
  - `RepoTextSource`: 12.
  - → Dividir en `*Reader` y `*Writer`, para que las queries reciban solo el puerto de lectura.
- **SRP: ficheros gigantes.**

  | Fichero | Líneas |
  |---|---|
  | `arka-ui/src/i18n.rs` | 15 687 |
  | `arka-contract/src/lib.rs` | 10 135 |
  | `assistant/application/handlers.rs` | 4 269 |
  | `version_control/application/handlers.rs` | 3 451 |
  | `screens/repo.rs` | 2 995 |
  | `screens/github.rs` | 2 919 |

  Además, `MemoryService` es un servicio con más de 25 métodos que mezclan lectura y escritura. → Partir el contrato por contexto con `pub use`, pasar i18n a datos con `include_str!` y separar `MemoryQueries` de `MemoryCommands`.
- **OCP:** la fase del job de memoria es un string con un `match` por fase (`memory/application/handlers.rs:117-125`). → Usar un enum.
- **Higiene:**
  - `pub mod fakes` se compila en producción (`memory/application/mod.rs:2`).
  - Los campos de `Ctx` son `pub` (`shared/bus.rs:19-24`).
  - Se instancian adaptadores fuera de `container.rs` (`terminal.rs:284`, `doctor.rs:163`).
- Las capabilities de Tauri son más amplias que lo que usa la UI: `dialog:allow-open/save`, `opener:allow-open-url` y `allow-reveal-item-in-dir`. Permiten saltarse el bus.

## 3. Bugs (media / baja)

### Media
- **La redacción de `$HOME` no se aplica** en lo que va a la IA desde `assistant` y `review`, porque usan `SecretsPolicy::default()` (`assistant/application/handlers.rs:711, 1186`; `review/application/improvements.rs:102, 130`; `review/domain/improvements.rs:151`).
- **La caché de `get_context` ignora el contenido de los ficheros sucios** y sirve extractos desactualizados (`memory/application/handlers.rs:226-241`).
- **`ResolveAllConflicts` no comprueba la cancelación entre ficheros** (`assistant/application/handlers.rs:1797-1811`).
- **`process::run` puede colgarse** si un nieto hereda stdout: el drenaje no tiene timeout (`arka-infra/src/process.rs:196-214`).
- **MCP:** un puerto y un token nuevos en cada arranque dejan rotos los clientes configurados (`mcp.rs:500-527`, `container.rs:1039`). Además, `write_private` sobre `~/.claude.json` no es atómico (`mcp.rs:1796-1821`).
- **El watcher de memoria:**
  - No filtra `.git/`, `target/` ni `node_modules`, y en Linux puede agotar inotify.
  - No se libera nunca.
  - Marca el repo como vigilado antes de crear el watcher (`memory/indexer.rs:187-226`).
- **El índice de memoria reimplementa gitignore de forma incompleta:** solo usa el `.gitignore` raíz y tiene un glob exponencial. Indexa secretos ignorados en subcarpetas (`memory/source.rs:57-147`). → `git ls-files -z -co --exclude-standard`.
- **Parsers de rutas sin `-z` y con `trim()`:**
  - `version_control.rs:1635`
  - `memory/source.rs:287`
  - `compare.rs:37`
  - `integration.rs:564`
  - `git_history.rs:62`
- **Commits implícitos con `--no-verify`** en el rebase interactivo y en el revert con mensaje (`integration.rs:397, 400, 783`).
- **El rebase interactivo termina con `switch -C` sin CAS** sobre la punta original (`integration.rs:374`).
- **`OpenBlob`:**
  - Abre ejecutables del repo con la aplicación por defecto.
  - Los temporales van a `/tmp/arka-git-blobs` (ruta predecible, posible ataque de symlink) (`shell.rs:164-178`, `blobs.rs:28-33, 159-180`).
- **Borrados con un clic** (regla 6):
  - `ChatHistoryDelete` (`assistant.rs:2092`)
  - `DeleteReviewDraft` (`review.rs:120, 497`)
  - `DeleteRule` (`settings.rs:1659`, que además ignora el error)
  - `MemoryGc` (`memory.rs:876`)

### Baja
- `self.cache.lock().unwrap()` en `version_control/application/handlers.rs:217,302`; el resto del código tolera el envenenamiento del mutex.
- **Errores ignorados:**
  - `commit_review.rs:393,395`
  - `memory/application/handlers.rs:665,683,697`
  - `home.rs:519`
  - `projects.rs:339`
  - `ai_setup.rs:89`
- El token se guarda en el llavero antes de persistir la cuenta, y si `store.modify` falla queda huérfano (`integrations/application/handlers.rs:129-145`).
- `JsonDocumentStore::load` crea un `.corrupt-<ms>` nuevo en cada lectura de un documento dañado (`store.rs:43-60`).
- Carrera en `spawn_trash_cleanup` con un borrado de worktree concurrente (`git/worktrees.rs:93-120`).
- `kill_tree` usa `std::process` bloqueante dentro de async (`process.rs:253-274`).
- `from_utf8_lossy` por trozos de 4 KiB parte caracteres multibyte en el progreso (`process.rs:153`).
- El JSON de la herramienta del agente se construye con `format!` sin escapar `name` (`assistant/application/handlers.rs:1497`).
- El token MCP se acepta también en la query string (`mcp.rs:762`).
- Si el builder de reqwest falla, `unwrap_or_default()` cae a un cliente sin timeouts (`ai/mod.rs:21`, `forge.rs:23`).
- La clave de IA se queda en un `RwSignal` tras guardarla (`ai_setup.rs:29, 77`).
- `blob_viewer.rs:147` hace `callback.forget()` en cada montaje, lo que provoca una fuga.
- i18n: textos fijos y `to_locale_string("es")` (`util.rs:111`).

## 4. Rendimiento

| Hallazgo | Dónde | Propuesta |
|---|---|---|
| `DiffView` sin virtualización: clona el `Vec<DiffLine>` y reconstruye todo el DOM. | `arka-ui/src/components/diff_view.rs:94-118` | Virtualizar, o poner un umbral con «mostrar todo» y memoizar `split_rows`. |
| El Historial desmonta `CommitGraph` en cada `tick`, porque pone `loading=true` en cada recarga. | `graph_view.rs:1013, 1384` | Mostrar el esqueleto solo en la primera carga. |
| `Signal::derive` clona `StatusDto` y `BranchesDto` en cada lectura. | `repo.rs:2255-2256` | Usar `Memo` (también arregla A8). |
| `get_context` carga el snapshot completo antes de mirar la caché, y lee los ficheros uno a uno. | `memory/application/handlers.rs:193-281` | Calcular la clave con `indexed_rev` antes de cargar, y leer con `join_all`. |
| La salida de cada proceso se clona dos veces solo para auditoría, y no hay tope de tamaño. | `runner.rs:315`, `audit.rs:103`, `process.rs:122` | Recortar antes, o usar `max_output`. |
| `cat_file` se salta `GitRunner`: sin timeout, sin cancelación y con todo el blob en memoria. | `blobs.rs:61-91` | Un modo de bytes en `process::run`. |
| Rebase interactivo: un `git show` por paso (N+1 procesos). | `integration.rs:665` | Una sola llamada `git log --no-walk`. |
| `parse_commit_files` es O(n·m). | `parsers.rs:304` | Usar un `HashMap`. |
| `messages.clone()` en cada paso del agente (coste cuadrático). | `assistant/application/handlers.rs:1440` | Usar `&[…]` o `Arc`. |
| `dispatch` tipado hace un ida y vuelta por JSON. | `shared/bus.rs:192`, `background.rs:165` | Downcast tipado. |
| La accept loop del MCP sondea cada 15 ms y crea un hilo por conexión. | `mcp.rs:695-714` | Accept bloqueante y un semáforo de conexiones. |
| E/S síncrona dentro de `async`. | `hooks.rs:194`, `ssh_keys.rs`, `memory/source.rs`, `background.rs:164` (`block_on`) | `tokio::fs` o `spawn_blocking`. |
| La generación de la caché de historial es por repo, no por filtro. | `history_cache.rs:78` | Usar la clave `(repo, filtro)`. |
| `track` en serie por borrador. | `review/application/handlers.rs:175` | Usar `join_all`. |
| Sondeo cada 1 s del timeline de memoria. | `memory.rs:421` | Backoff, o recargar solo cuando cambie el progreso. |
| Key del grafo `(índice, hash)`. | `commit_graph.rs:1135` | Usar la key `hash`. |
| Parser de markdown cuadrático con `*` o `` ` `` sin cerrar. | `markdown.rs:307` | Escaneo lineal. |

## 5. Lo que está bien
- **Sin E/S en el núcleo:** `arka-core` no usa `fs`, `process`, `net`, `env` ni `SystemTime`. Los VOs tienen campos privados y factorías que devuelven `Result`.
- **Bus:** rechaza handlers duplicados, comprueba Command/Query y hay un handler por mensaje. Los 309 `TYPE` son únicos.
- **Procesos externos:** siempre con `tokio::process::Command` y args en array, sin shell. Se usan `--`, `--end-of-options`, `resolve_inside`, timeouts y kill del grupo de procesos.
- **Secretos:** van al llavero (con `spawn_blocking`), las passphrases por askpass y la auditoría se redacta.
- **Composition root:** `container.rs` respeta DIP (`Arc<dyn Port>`) y los decoradores son pura composición.
- **IPC:** `ipc.rs` es genérico y `StreamRegistry` es robusto.
- **Escritura de JSON:** `JsonDocumentStore` es atómico y usa un lock por fichero.
- **Tauri:** la CSP es restrictiva y el updater exige firma.
- **UI:**
  - Depende solo de `arka-contract`.
  - Las carreras async se controlan con números de secuencia.
  - Los listeners y temporizadores se limpian con `on_cleanup`.
  - El grafo principal está virtualizado y el slicing es seguro con UTF-8.
  - La regla 6 se cumple en la gran mayoría de acciones destructivas.

## 6. Orden de ataque sugerido
1. **A1, A7 y A8 (pérdida de datos) y A6 (pánicos).** Son los que más afectan al usuario y se arreglan con poco código.
2. **A2-A5 (seguridad),** junto con el recorte de capabilities de Tauri y `--no-verify`.
3. **ADR sobre los resultados de commands** (`OperationOutcomeDto`), migración de los commands restantes a `()`/id y `TestConnection` como Query.
4. **Shared kernel** (`GitRef`, `RepoRelativePath`, `BranchName`, `CloneUrl`, `Prompt`, `SecretsPolicy`) para romper el ciclo y la validación duplicada.
5. **Rendimiento de la UI** (`Memo` de estado, `DiffView`, remontaje del grafo).
6. **Partición de ficheros gigantes** (contrato por contexto, i18n a datos).
