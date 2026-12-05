# ADR-0009 · Índice de contexto en SQLite por repositorio y MCP loopback

- **Estado**: Aceptado · **Fecha**: 2026-12-05
- **Contexto**: épica [#130](https://github.com/josAlba/Arka-git/issues/130), spec
  [F-21](../sdd/02-especificacion-funcional.md#f-21--índice-de-contexto-del-repositorio-para-asistentes-mcp--p1),
  propuesta [contexto-arquitectura](../propuestas/contexto-arquitectura.md).
- **Relacionado**: [ADR-0002](0002-git-cli-como-motor.md) (Git CLI), [ADR-0003](0003-cqrs-in-process-sobre-ipc.md)
  (CQRS), [ADR-0005](0005-gh-cli-para-github.md) (`gh`), [ADR-0008](0008-migracion-a-rust-tauri-leptos.md)
  (Rust/Tauri/Leptos).

## Contexto

Un asistente que trabaja sobre Arka Git relee archivos completos para responder preguntas que el propio repositorio
ya puede contestar: dónde está un símbolo, quién lo usa, qué test lo cubre, qué cambió y por qué. Eso gasta tokens y
tiempo, y produce respuestas sin citas verificables.

La épica #130 pide un índice local por repositorio y un servidor MCP que exponga un contrato en cuatro capas:
`repo_map` → `search` → `get_context` → `explain`/`source`. Las restricciones de producto son claras:

- Debe funcionar **sin servicios externos** (sin Engram, sin `gh`, sin embeddings).
- Debe ser **determinista** para la misma revisión y presupuesto.
- Debe decir siempre si el índice está **desfasado** y si la respuesta se **truncó**.
- No puede filtrar secretos ni rutas absolutas del usuario.
- Debe caber en el modelo de capas actual: dominio/aplicación puros en `arka-core`; E/S en `arka-infra`.

## Decisión

### 1 · Extractor Rust propio heurístico en `arka-core`, sin tree-sitter ni rust-analyzer en la primera fase

Se implementa un extractor determinista sobre el texto de archivos Rust (`crates/arka-core/src/memory/domain/rust.rs`):

- Detecta módulos, funciones, métodos, structs, enums, traits, type aliases, constantes, estáticos, macros y tests.
- Extrae referencias de llamada/uso, implementaciones y relaciones test → símbolo.
- Usa identificadores estables por `(kind, path, línea, label)` y agrupa por módulo lógico.
- Marca cada hecho como `EXTRACTED`, `INFERRED` o `AMBIGUOUS`; lo dudoso se etiqueta, no se inventa.
- No depende de un AST completo ni del toolchain del usuario.

El objetivo de la primera fase es **validar el ahorro del consumidor**, no construir un compilador de Rust. Si la
precisión de consumidores o renombrados no alcanza, se revisa en el spike #131 y en una decisión posterior.

### 2 · Un SQLite por repositorio, con WAL y `user_version`

- Ruta: `<datos-de-la-app>/memoria/<repo_id>/index.sqlite`. Nunca una base global.
- `WAL`, `busy_timeout`, un único escritor y lectores por snapshot.
- `PRAGMA user_version` versiona el esquema por base. Una versión futura se abre en solo lectura o se rechaza con
  aviso; no se migra a ciegas.
- `FTS5` para búsqueda; publicación atómica de la revisión (`complete = 0` → `1`).
- Los worktrees comparten base y se separan por `worktree_id`.
- `registry.sqlite` en los datos de la aplicación guarda **solo identidad y alias** (`repo_id` ↔ rutas, flag
  `enabled`); nunca contexto.
- Solo se abre la base del repositorio activo. El borrado elimina la base, sus `-wal`/`-shm` y la entrada del
  registro.

### 3 · Compilador de contexto puro en el núcleo

`repo_map` y `get_context` viven en `arka-core` como funciones puras y deterministas (`repo_map.rs`, `context.rs`):

- Reciben un `Snapshot` y extractos ya leídos/redactados; no abren archivos ni bases.
- Aplican presupuesto en **bytes**, orden estable y caché por
  `(rev, intent, scope, budget_bytes, task, symbol, client)`.
- Devuelven un bundle único, deduplicado, con citas `ruta:inicio-fin@rev`, confianza explícita, hechos negativos y
  `untrusted = true`.
- La UI, el IPC y MCP consumen el mismo servicio; no hay dos implementaciones del contrato.

### 4 · MCP loopback dentro del proceso Tauri

- El servidor MCP vive en `arka-infra` y su ciclo de vida lo controla `src-tauri`; no es un proceso aparte ni un
  servicio del sistema.
- Escucha solo en `127.0.0.1`, nunca en `0.0.0.0`.
- Token efímero con rotación y permisos restrictivos (0600 / ACL en Windows); validación de `Host` y `Origin` contra
  DNS rebinding.
- Servidor **de solo lectura**. Al desactivar MCP se cierran las sesiones abiertas, no solo se rechazan las nuevas.
- Recursos `repo://map` y `repo://symbol/{id}` además de las herramientas. Todas las respuestas incluyen
  `indexed_rev`, `stale`, `truncated` y `next_cursor`.

### 5 · Puertos con implementación nula

Los puertos del núcleo son `MemoryStore`, `RepoSource`, `HistorySource`, `ContextEnricher`,
`BackgroundIndexer`, `McpControl` y `ContextFacade`.

- `NullEnricher` es el valor por defecto: sin Engram, el bundle es idéntico y no hay aviso bloqueante.
- Sin `gh` autenticado, `HistorySource` degrada a evidencia local (commits, ADR, código) sin fallar.
- Sin MCP activo, el resto de la app funciona completo.
- Los adaptadores reales (SQLite, Git, Engram, `gh`, MCP) viven en `arka-infra`; el núcleo no los conoce.

### 6 · Redacción en dos límites

- **Antes de indexar**: deny-list de rutas y patrones (`~/.ssh`, `.env*`, `*.pem`, `*.key`, credenciales, `.aws`,
  `.config/gh/hosts.yml`, etc.). Esos archivos no se leen.
- **Antes de servir**: se redactan claves AWS/GitHub/Slack/Stripe, JWTs, claves privadas, emails, IPv4 y rutas
  absolutas de `$HOME`. El marcador es estable (`[redacted]`, `[redacted email]`, `$HOME`…).
- Nunca se registra en logs el contenido original ni el redactado.
- `arka doctor` verifica que la política está activa y que el índice no contiene rutas absolutas de `$HOME`.

## Consecuencias

- (+) El producto funciona sin Engram ni `gh`, y sin embeddings ni modelos locales.
- (+) Un repositorio se puede borrar, mover o desactivar sin afectar a los demás.
- (+) El contrato es determinista y testeable sin E/S; el mismo bundle se puede cachear y comparar.
- (+) MCP queda confinado a loopback y a solo lectura, con revocación por cliente y por repositorio.
- (−) La resolución de nombres del extractor heurístico es aproximada: habrá aristas `AMBIGUOUS` y renombrados que
  requieran Git o revisión manual.
- (−) Varias bases implican un registro fiable, GC y borrado cuidadoso en Windows.
- (−) El presupuesto en bytes exige calibración por cliente; un perfil mal elegido puede cortar evidencia.
- (−) La primera fase solo indexa Rust. Otros lenguajes quedan fuera hasta que el contrato esté validado.

## Alternativas consideradas

- **Graphify**: útil como oráculo para comparar un grafo ya construido, pero es Python, pesado de empaquetar y no
  encaja como dependencia de un binario Tauri. Se usa en el spike #131 como referencia, no en producción.
- **tree-sitter**: mejor análisis sintáctico, pero añade gramáticas, build nativo y dependencias; además no resuelve
  nombres entre crates. Se pospone hasta que el ahorro del contrato esté demostrado.
- **rust-analyzer / `cargo metadata`**: precisión semántica alta, pero requiere toolchain, es lento y su API no es
  estable para embeberla. `cargo metadata` puede usarse como pista de módulos, no como extractor principal.
- **Una base global**: contención de escritura, riesgo de fuga entre repositorios, GC y borrado no independientes.
  Contradice el aislamiento que exige la épica.
- **Embeddings o modelos locales**: coste, tamaño, no determinismo y privacidad. El «por qué» se resuelve con FTS5,
  enlaces explícitos y documentos, no con similitud vectorial.

## Seguimiento

- Spike #131: medir precision/recall, proporción de `AMBIGUOUS`, tiempos y coste de distribución frente a Graphify,
  tree-sitter y rust-analyzer. Este ADR fija la primera fase; el spike puede proponer una sustitución posterior.
- Banco de evaluación #153/#168: E01–E10 en `docs/eval/casos-contexto.json`, umbral ≥ 30 % de ahorro de mediana y
  evidencia preservada.
- Revisar este ADR si el extractor heurístico no alcanza el umbral o si el esquema necesita una migración incompatible.
