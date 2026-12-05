# 04 · Modelo de dominio

## Lenguaje ubicuo

| Término | Significado en Arka | Código |
|---------|--------------------|--------|
| Repositorio | Carpeta con un repo git que Arka conoce | `RepositoryPath`, `RecentRepository` |
| Recientes | Lista ordenada (máx. 20) de repos abiertos | `RecentRepositories` (agregado) |
| Commit | Instantánea identificada por su hash | `CommitSummary`, `CommitHash` |
| Resumen | Primera línea del mensaje de commit | `CommitMessage.summary` |
| Rama | Referencia móvil con nombre válido | `BranchName` |
| Carril | Columna vertical del grafo donde se dibuja una línea de historia | `GraphLane` |
| Filtro de historial | Criterios combinados para acotar commits | `HistoryFilter` |
| Árbol de trabajo | Archivos del disco y su estado respecto al índice | `WorkingTreeStatus`, `FileChange` |
| Staging / índice | Cambios preparados para el próximo commit | `FileChange.staged` |
| Mapa de actividad | Calendario de cuadraditos con commits por día | `ActivityCalendar` |
| Racha | Días consecutivos con al menos un commit | `Streaks` |
| Proveedor IA | Servicio LLM configurado (OpenRouter, Anthropic, OpenAI) | `AiProviderConfig` |
| Sugerencia | Texto generado por IA que el usuario revisa | `CommitSuggestion` |
| Forge | Plataforma remota (GitHub) | `ForgeGateway` |
| Borrador de PR | Datos validados para crear una PR | `PullRequestDraft` |

## Shared kernel
- `Result<T, E = DomainError>` — `ok(value)` / `fail(error)`; sin excepciones para errores de negocio.
- `DomainError` — `code` (string estable, p.ej. `branch.invalid-name`) + `message` + `details`.
- `ValueObject<T>` — igualdad estructural, inmutable.

## workspace

### `RepositoryPath` (VO)
- Absoluta, normalizada, sin `\0`. `name` = último segmento.

### `CloneUrl` (VO)
- Acepta `https://host/owner/repo(.git)`, `ssh://…`, `git@host:owner/repo(.git)`, `file://` y rutas locales absolutas.
- Rechaza vacío, espacios, esquemas desconocidos y strings que empiecen por `-` (inyección de opciones).
- `suggestedDirectoryName` → `repo` (sin `.git`).

### `InitOptions` (VO)
- `initialBranch: BranchName` (por defecto `main`), `gitignoreTemplate?`, `license?`, `withReadme`.

### `RecentRepositories` (agregado)
- Invariantes: sin duplicados por ruta; máx. 20 no favoritos (los favoritos no se expulsan); orden: favoritos primero, luego por `lastOpenedAt` desc.
- Operaciones: `touch(path, name, at)`, `toggleFavorite(path)`, `remove(path)`, `list()`.

### `ProjectGroups` (agregado)
- Grupos con `id` y `name` (no vacío, máx. 40 caracteres, único sin distinguir mayúsculas); asignación
  `repositoryPath → groupId` (0..1, sin duplicados).
- Borrar un grupo deja sus repos sin grupo. Se persiste en `workspace-groups.json`
  (`DocumentStore<ProjectGroups>`), independiente de `recents.json`.
- Operaciones: `add(id, name)`, `rename(id, name)`, `delete(id)`, `assign(path, Option<groupId>)`,
  `groupOf(path)`, `fromSnapshot(...)` (sanea grupos huérfanos y rutas repetidas).

### `ProjectSnapshot` (read model)
- `{ path, name, branch, worktreeCount, dirtyCount, ahead, behind, lastCommit, recentActivity[84], openPullRequests? }`.
- `ProjectFilter`: `text`, `onlyDirty`, `onlyBehind`, `onlyWithPullRequests` → `matches(snapshot)`.

## version-control

### `CommitHash` (VO)
- 4–64 caracteres hexadecimales (SHA-1/SHA-256), en minúsculas. `short` = 7 caracteres.

### `BranchName` (VO) — reglas de `git check-ref-format --branch`
- No vacío; no empieza por `-` ni `/`; no termina en `/`, `.` ni `.lock`; sin `..`, `@{`, `//`, espacios,
  caracteres de control ni `~ ^ : ? * [ \`; no es exactamente `@`; ningún componente empieza por `.`.

### `CommitMessage` (VO)
- `summary` no vacío tras trim. `body` opcional. Avisos (no errores): `summary > 72`, `summary` termina en punto,
  falta línea en blanco. `toString()` → `summary\n\nbody`.
- `conventional`: parsea `tipo(scope)!: descripción` si aplica.

### `HistoryFilter` (VO)
- Campos opcionales: `text`, `author`, `branches[]`, `since`, `until`, `path`, `merges: 'only'|'exclude'|'all'`.
- Invariante: `since ≤ until`. `isEmpty`, `chips()` (para la UI), `withDay(date)` (desde el heatmap).

### `GraphLayout` (servicio de dominio)
Entrada: commits en orden topológico (hijo antes que padre) con `parents[]`.
Salida por fila: `lane` del nodo, `color`, y segmentos `{fromLane, toLane, kind: 'straight'|'merge'|'fork'}`.
Algoritmo (carriles activos):
1. `active[]` contiene el hash esperado en cada carril.
2. Para cada commit: su carril es el primer `active[i] === hash`; si no existe, primer hueco libre (o nuevo).
3. Los demás carriles que también esperaban este hash convergen (merge visual) y se liberan.
4. El primer padre hereda el carril; los padres adicionales ocupan un carril existente si ya se esperan o uno libre.
5. Color estable por carril (paleta de 8).

### `WorkingTreeStatus` / `FileChange`
- `FileChange { path, originalPath?, index: Status, worktree: Status }` con `Status ∈ {unmodified, modified, added, deleted, renamed, copied, untracked, ignored, conflicted}`.
- Derivados: `staged[]`, `unstaged[]`, `conflicted[]`, `isClean`.

### `Worktree` / `WorktreeSet` (agregado de lectura)
- `Worktree { path, head, branch?, isMain, isLocked, lockReason?, isPrunable, isDetached }` (desde `git worktree list --porcelain`).
- `WorktreeSet.canCheckout(branch)` → falla con `worktree.branch-in-use` si la rama está extraída en otro worktree.
- `WorktreeColors` (VO): asigna a cada ruta un índice de paleta 0..7 estable; respeta colores elegidos por el usuario y evita repetir mientras haya colores libres.
- `WorktreeSet.suggestPath(repoPath, branch)` → `<padre>/<repo>.worktrees/<rama-con-/-como-->`.

### `RepositorySize` (VO)
- Desde `git count-objects -v`: `looseObjects`, `looseSizeKiB`, `packs`, `packSizeKiB`, `totalKiB`.
- `savingsComparedTo(before)` → `{ bytes, percent }` para el resultado de "Optimizar".

## identity

### `EmailAddress` (VO) · `IdentityProfile` (entidad)
- `IdentityProfile { id, label, userName, email, signingKey?, signingFormat?: 'gpg'|'ssh', signByDefault, color }`.
- Invariantes: `label` y `userName` no vacíos; `email` válido; `signingFormat` obligatorio si hay `signingKey`.

### `IdentityProfiles` (agregado)
- Perfiles con etiqueta única + `rules[]: { profileId, kind: 'path'|'remote', pattern }`.
- Persistencia `ProfilesSnapshot { profiles[], rules[], importedGlobal }`; `importedGlobal` evita reimportar la identidad global si luego se borran los perfiles.
- `resolveFor({ path, remotes[], home? })` → perfil de la regla más específica (remote > path; patrón más largo gana). Las reglas de ruta admiten `~`, que se expande con `home` fuera del núcleo.
- Borrar un perfil elimina sus reglas.

## insights

### `ActivityCalendar`
- Entrada: fechas de commits + `rangeEnd` + zona horaria. Rango: 53 semanas terminando en la semana de `rangeEnd`, columnas empezando en domingo.
- Celdas `{date, count, level 0..4}`. Niveles por cuartiles del máximo: `0` si 0; `ceil(4·count/max)` acotado a 1..4.
- `Streaks`: actual (termina hoy o ayer) y más larga.
- `topAuthors(n)`.

## assistant

### `AiProviderConfig`
- `kind ∈ {openrouter, anthropic, openai}`, `model` no vacío, `baseUrl?` (solo https), `hasApiKey`.
- La clave no forma parte del modelo: vive en `SecretStore` bajo `ai.<kind>.apiKey`.

### `PromptBuilder`
- `commitMessage(diff, {language, conventional})` — trunca diffs grandes por archivo con marcador `[… N líneas omitidas]` y lo indica en el prompt (nunca trunca en silencio).
- `explainDiff`, `pullRequest(commits, diffStat)`, `resolveConflict(ours, theirs, base)`.

### `CommitSuggestion`
- Limpia vallas de código y comillas, separa resumen/cuerpo → `CommitMessage`.

## forge

### `PullRequestDraft` (VO)
- `base ≠ head`, ambos `BranchName` válidos, `title` no vacío (≤ 256), `body`, `draft`, `reviewers[]`, `labels[]`.

### `PullRequest`, `Issue` (read models)
- `number, title, state, author, headRef, baseRef, url, isDraft, checks: 'pending'|'success'|'failure'|'none', labels[]`.

## Eventos de dominio (v1)
`RepositoryOpened`, `RepositoryCloned`, `RepositoryInitialized`, `CommitCreated`, `BranchCreated`, `BranchDeleted`,
`PullRequestCreated`. Se publican en un `EventBus` en proceso; la UI se suscribe para invalidar queries.
