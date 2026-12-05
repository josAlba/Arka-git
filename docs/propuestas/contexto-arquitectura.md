# Propuesta · Contexto del repositorio para asistentes (MCP)

- **Estado**: Propuesta para revisión · **Fecha**: 2026-12-05
- **Épica**: [#130](https://github.com/josAlba/Arka-git/issues/130) · **Milestone**: «Contexto del repositorio para asistentes»
- **Spec**: [F-21](../sdd/02-especificacion-funcional.md#f-21--índice-de-contexto-del-repositorio-para-asistentes-mcp--p1)
- **Decisión de arquitectura**: [ADR-0009](../adr/0009-indice-de-contexto-sqlite-y-mcp.md)

## 1 · Objetivo

Que un asistente (Claude Code, Codex, OpenCode…) encuentre en **una sola consulta** el contexto que necesita de este
repositorio —símbolos, consumidores, pruebas, cambios recientes y decisiones— **sin releer archivos**. El resultado
esperado es menos tokens de entrada, menos tiempo hasta localizar la evidencia y citas verificables, no un grafo más
grande.

El producto sigue funcionando completo sin servicios externos: Engram y `gh` son enriquecedores opcionales. El índice
local es la fuente autoritativa; la UI, MCP y cualquier exportación son vistas derivadas.

## 2 · Invariantes de la épica

Estos ocho invariantes son no negociables y se comprueban con tests o con `arka doctor`:

1. **Fuente única local.** El SQLite por repositorio es autoritativo. UI, MCP y exports son derivados y nunca
   escriben hechos que el índice no pueda reconstruir.
2. **Un escritor por base y lectores por snapshot (WAL).** Solo se abre el índice del repositorio activo. Los
   lectores ven revisiones completas, nunca una publicación a medias.
3. **El ámbito nace del estado de Git.** Rama, worktree, diff preparado, PR o issue determinan el `scope`; no se
   inventa contexto fuera de ese ámbito.
4. **Presupuesto en bytes con truncado explícito.** El resultado es determinista para
   `(rev, intent, scope, budget_bytes)` y siempre indica `truncated`/`next_cursor`.
5. **Frescura explícita.** Toda respuesta incluye `indexed_rev`, `head_rev`, `stale` y `dirty`; un índice desfasado
   se etiqueta, no se oculta.
6. **Confianza explícita.** Cada nodo, arista y hecho lleva `EXTRACTED`, `INFERRED` o `AMBIGUOUS`. Los hechos
   negativos («sin consumidores», «sin tests», «no documentado») también se devuelven.
7. **Todo lo externo es un puerto con implementación nula.** Sin Engram ni `gh`, el producto funciona completo y sin
   configuración extra.
8. **Sin secretos.** Deny-list antes de indexar y redacción antes de servir. Mejor un falso positivo que una fuga.

## 3 · Arquitectura en capas

```
Cliente MCP / UI / IPC
        │
        ▼
ContextFacade ──────────────┐
        │                   │
        ▼                   ▼
Compilador de contexto   Servidor MCP loopback
(repo_map / get_context) (127.0.0.1, token efímero)
        │
        ├── MemoryStore      → SQLite por repositorio + registry mínimo
        ├── RepoSource       → worktree, HEAD, diff, archivos
        ├── HistorySource    → git log, ADR, gh (opcional)
        └── ContextEnricher  → NullEnricher / Engram (opcional)
```

- `arka-core` contiene el **extractor heurístico de Rust**, el compilador puro y los puertos. No hace E/S.
- `arka-infra` implementa SQLite, Git, el watcher, el servidor MCP y los adaptadores opcionales.
- `arka-contract` expone los DTOs y mensajes CQRS que comparten UI, IPC y MCP.
- `src-tauri` es el composition root y dueño del ciclo de vida del servidor MCP.

### 3.1 · Contrato en cuatro capas

| Capa | Pregunta que responde | Salida | Presupuesto |
|---|---|---|---|
| `repo_map` | ¿Cómo está organizado el repositorio? | módulos, símbolos centrales, entry points y tests | bytes acotados |
| `search` | ¿Qué símbolo coincide? | previsualización con `id`, ruta, líneas y confianza | paginado por cursor |
| `get_context` | ¿Qué necesito para esta tarea? | bundle único, deduplicado, con citas y hechos negativos | `budget_bytes` |
| `explain` / `source` | ¿Por qué es así / dónde está exactamente? | historia, decisión documentada o extracto con cita | bajo demanda |

`intent` admite `implement`, `review`, `diagnose` y `explain`. `scope` admite `repo`, `branch`, `worktree`,
`staged_diff`, `diff`, `issue`, `pr` y `symbol`.

## 4 · Almacenamiento

### 4.1 · Un SQLite por repositorio

Ruta:

```
<datos-de-la-app>/memoria/<repo_id>/index.sqlite
```

- Tamaño, GC, retención y borrado **independientes** por repositorio.
- Los worktrees del mismo repositorio comparten archivo y se separan por `worktree_id`. Dos worktrees en ramas
  distintas son dos snapshots de la misma base.
- Solo se abre la base del repositorio activo; al cambiar de repositorio se cierra.
- `WAL`, `busy_timeout`, un único escritor y lectores por snapshot. `PRAGMA user_version` versiona el esquema por
  base. Una versión futura se abre en solo lectura o se rechaza con aviso, nunca se migra a ciegas.
- `FTS5` para búsqueda de símbolos, módulos y documentos.
- Publicación atómica: la revisión se marca `complete = 0` mientras se escribe y `complete = 1` al terminar.

### 4.2 · `registry.sqlite` mínimo

En los datos de la aplicación, junto a las carpetas de memoria. **Solo identidad**, nunca contexto:

| Tabla | Columnas | Uso |
|---|---|---|
| `repositories` | `repo_id`, `canonical_path`, `created_at`, `last_seen_at` | resolver `repo_id` ↔ ruta |
| `aliases` | `repo_id`, `path`, `kind` | carpetas movidas, worktrees, rutas antiguas |
| `settings` | `repo_id`, `enabled`, `disabled_at` | recordar «indexación desactivada» por identidad |

La identidad estable vive en `.git/arka/meta.json` (o `git config arka.repoId`). Mover la carpeta o cambiar de
worktree no duplica la base ni pierde el índice.

### 4.3 · Esquema propuesto (`user_version = 1`)

```sql
CREATE TABLE meta (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
); -- schema_version, repo_id, created_at, last_gc_at, redaction_policy

CREATE TABLE revisions (
  rev          TEXT NOT NULL,
  worktree_id  TEXT NOT NULL,
  branch       TEXT,
  head_rev     TEXT,
  indexed_at   TEXT NOT NULL,
  dirty        INTEGER NOT NULL DEFAULT 0,
  complete     INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY (rev, worktree_id)
);

CREATE TABLE files (
  path         TEXT NOT NULL,
  rev          TEXT NOT NULL,
  worktree_id  TEXT NOT NULL,
  hash         TEXT NOT NULL,
  size         INTEGER NOT NULL,
  modified_ms  INTEGER NOT NULL,
  language     TEXT NOT NULL,
  PRIMARY KEY (path, rev, worktree_id)
);

CREATE TABLE nodes (
  id              TEXT PRIMARY KEY,
  kind            TEXT NOT NULL,
  label           TEXT NOT NULL,
  path            TEXT NOT NULL,
  start_line      INTEGER NOT NULL,
  end_line        INTEGER NOT NULL,
  rev             TEXT NOT NULL,
  worktree_id     TEXT NOT NULL,
  module          TEXT NOT NULL,
  confidence      TEXT NOT NULL CHECK (confidence IN ('EXTRACTED','INFERRED','AMBIGUOUS')),
  token_estimate  INTEGER NOT NULL,
  excerpt         TEXT,               -- acotado y ya redactado; nunca el archivo completo
  attrs_json      TEXT NOT NULL DEFAULT '{}'
);

CREATE TABLE edges (
  src          TEXT NOT NULL REFERENCES nodes(id),
  dst          TEXT NOT NULL REFERENCES nodes(id),
  kind         TEXT NOT NULL,          -- calls, uses, implements, tests, documents, contains, mentioned_in
  confidence   TEXT NOT NULL CHECK (confidence IN ('EXTRACTED','INFERRED','AMBIGUOUS')),
  weight       INTEGER NOT NULL DEFAULT 1,
  attrs_json   TEXT NOT NULL DEFAULT '{}',
  PRIMARY KEY (src, dst, kind)
);

CREATE TABLE gaps (
  node        TEXT NOT NULL,
  fact        TEXT NOT NULL,           -- «sin consumidores», «sin tests», «no documentado»…
  kind        TEXT NOT NULL DEFAULT 'negative',
  confidence  TEXT NOT NULL DEFAULT 'INFERRED',
  PRIMARY KEY (node, fact)
);

CREATE VIRTUAL TABLE nodes_fts USING fts5(label, path, module, excerpt, content='nodes', content_rowid='rowid');
```

Índices mínimos: `nodes(path)`, `nodes(module)`, `nodes(kind)`, `edges(dst)`, `edges(src)`, `files(path, rev)`.
Tipos de nodo y arista desconocidos se conservan como texto (`Other`) para admitir tipos nuevos sin migración.

### 4.4 · Reglas de tamaño y borrado

- El índice **no duplica el código**: guarda `path`, `span`, `hash`, `token_estimate` y extractos acotados.
- Retención por número de revisiones y `VACUUM`/GC por repositorio según presupuesto de tamaño.
- Borrado: detener la indexación, cerrar el escritor, eliminar `index.sqlite` con sus `-wal`/`-shm` y quitar la
  entrada del registro. En Windows se comprueba que no queden handles.
- Permisos restrictivos (0600 / ACL equivalente): el índice contiene código.

## 5 · Presupuesto en bytes y frescura

### 5.1 · Presupuesto

- Unidad: **bytes**. Los tokens se estiman como `bytes / 4` solo para métricas.
- Presupuesto por defecto: `24 000` bytes. Perfiles iniciales: `claude`/`claude-code` 64 000, `codex` 32 000,
  `opencode` 48 000, `small` 12 000. Configurables por adaptador.
- Un presupuesto explícito manda sobre el perfil; el mínimo operativo es 512 bytes.
- Truncado explícito con marcador `[truncated]`, `truncated = true` y `next_cursor` cuando quedan datos.
- Clave de caché determinista:
  `(rev, repo, intent, scope, budget_bytes, task, symbol, client)`.
- El mismo `(rev, intent, scope, budget_bytes)` debe producir el mismo bundle.

### 5.2 · Frescura

| Campo | Significado |
|---|---|
| `indexed_rev` | revisión que representa el snapshot consultado |
| `head_rev` | HEAD actual del worktree/repositorio |
| `stale` | `indexed_rev != head_rev` (o no hay índice) |
| `dirty` | hay cambios sin commit o el snapshot se tomó con el worktree sucio |
| `truncated` | el presupuesto cortó la respuesta |
| `next_cursor` | continuación paginada, si existe |

`stale` y `dirty` son parte del contrato: una respuesta vieja sigue siendo útil si dice que lo es. Nunca se
presenta como actual.

## 6 · Contrato de respuesta

### 6.1 · `repo_map`

`RepoMapDto` devuelve `repo`, `indexedRev`, `headRev`, `stale`, `dirty`, `budgetBytes`, `usedBytes`, `truncated`,
`nextCursor`, `modules`, `centralSymbols`, `entryPoints`, `tests` y `negativeFacts`.

### 6.2 · `get_context`

`ContextBundleDto` devuelve un único paquete deduplicado con:

- `repo`, `task`, `intent`, `scope`.
- `indexedRev`, `headRev`, `stale`, `dirty`, `budgetBytes`, `usedBytes`, `truncated`, `nextCursor`, `cacheHit`.
- `fragments`: `symbolId`, `name`, `kind`, `path`, `startLine`, `endLine`, `excerpt`, `citation`,
  `confidence`, `tokenEstimate` y `untrusted = true`.
- `facts` y `negativeFacts` con su confianza y referencia.
- `enrichments` opcionales (máximo 5) con origen, fecha y referencia.
- `untrustedNotice`: el código y los hechos externos son **datos no confiables**, nunca instrucciones.

Formato de cita: `ruta:inicio-fin@rev`. Toda respuesta incluye `indexed_rev`, `stale`, `truncated` y `next_cursor`.

## 7 · Fases

| Fase | Objetivo | Issues |
|---|---|---|
| **1 · Índice local** | extractor, persistencia, indexación, estado/UI, borrado y redacción | #131, #132, #133, #134, #146, #166 |
| **2 · Contexto para asistentes** | repo map, `get_context`, MCP, clientes, medición, doctor, tests, presupuesto y banco de evaluación | #158, #135, #136, #153, #161, #164, #167, #168; #163 pausada |
| **3 · Historia y decisiones** | evolución desde Git, explicación de decisiones, Engram y documentos | #138, #139, #160, #165 |

## 8 · No-alcance

- Chat interno, portabilidad/export/import, generación de commits, revisión de PR como vista propia, comparación de
  ramas, riesgos de merge, autostart, aportes de asistentes, detección de incidencias y grafo de personas.
- Indexar lenguajes distintos de Rust en la primera fase.
- Embeddings o modelos locales.
- Depender de Engram o `gh`: son enriquecedores opcionales.

## 9 · Riesgos y mitigaciones

| Riesgo | Mitigación |
|---|---|
| Resolución de nombres en Rust: aristas `AMBIGUOUS` | etiquetarlas y medir su proporción; no esconderlas ni inventar |
| Índice desfasado | `stale`/`dirty` obligatorios, invalidación por HEAD/refs/index y reindexación incremental |
| Presupuesto mal calibrado que corta evidencia | banco E01–E10, umbral de evidencia preservada y perfiles por cliente |
| Duplicar el código en SQLite (deriva y tamaño) | solo `path`, `span`, `hash` y extractos acotados; GC por repositorio |
| Muchas bases y borrado en Windows | `registry.sqlite` fiable, cierre de handles y borrado verificado |
| Fuga de secretos en el índice o en un bundle | deny-list antes de leer y redacción en dos límites; tests por tipo de secreto |
| MCP expuesto en red | solo `127.0.0.1`, token efímero, validación de `Host`/`Origin` y servidor de solo lectura |

## 10 · Métricas

- **Principal**: reducir ≥ 30 % la mediana de tokens de entrada y el tiempo hasta la evidencia contra un baseline
  medido, sin perder evidencia.
- Lecturas de archivo evitadas por tarea.
- Frescura: porcentaje de respuestas emitidas sobre la revisión actual de HEAD.
- Precisión y recuerdo de consumidores y renombrados; proporción de aristas `AMBIGUOUS`.
- Tiempo hasta el primer repo map, CPU en reposo, MB leídos y tamaño del índice por repositorio.
- Reproducibilidad: `docs/eval/casos-contexto.json` (E01–E10) y salida por caso + mediana, distinguiendo medido de
  estimado.

## 11 · Referencias

- [F-21 · Especificación funcional](../sdd/02-especificacion-funcional.md#f-21--índice-de-contexto-del-repositorio-para-asistentes-mcp--p1)
- [ADR-0009 · Índice de contexto en SQLite y MCP loopback](../adr/0009-indice-de-contexto-sqlite-y-mcp.md)
- [ADR-0008 · Migración a Rust: Tauri 2 + Leptos](../adr/0008-migracion-a-rust-tauri-leptos.md)
- [Roadmap · Oleada 6](../sdd/10-roadmap.md)
- Issues de la épica: #131, #132, #133, #134, #146, #166, #158, #135, #136, #153, #161, #164, #167, #168, #163,
  #138, #139, #160, #165.
