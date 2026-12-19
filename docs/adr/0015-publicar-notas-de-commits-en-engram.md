# ADR-0015 · Publicar las notas de commits en Engram (opcional)

- **Estado**: Aceptado · **Fecha**: 2026-12-18
- **Contexto**: spec [F-21.34](../sdd/02-especificacion-funcional.md#f-2134-publicar-las-notas-de-commits-en-engram-opcional)
  y [F-21.25](../sdd/02-especificacion-funcional.md#f-2125-conector-opcional-engram-decisiones-en-el-bundle--160).
- **Relacionado**: [ADR-0009](0009-indice-de-contexto-sqlite-y-mcp.md) (índice y enriquecedores opcionales),
  [ADR-0012](0012-revision-de-commits-con-ia-en-la-memoria.md) (notas de commits),
  [ADR-0013](0013-engram-memoria-de-agentes-y-software-de-terceros.md) (Engram como memoria de agentes, F-44: este
  ADR reutiliza su cliente HTTP y su pantalla para instalar e iniciar Engram),
  [ADR-0014](0014-salida-de-los-commands.md) (los Commands nuevos devuelven `()`).
- **Modifica**: la regla «Arka nunca escribe en Engram» de F-21.25 pasa a ser «Arka no escribe en Engram salvo que el
  usuario active F-21.34 en ese repositorio».

## Contexto

La revisión de commits (F-21.33) deja por cada commit una nota con resumen, intención, decisiones y riesgos. Esa nota
solo vive en el `index.sqlite` del repositorio: la ven Arka, su MCP y su chat, pero no los agentes que trabajan con
Engram (Claude Code, OpenCode, Gemini CLI…) fuera de Arka. El usuario quiere que esos descubrimientos también
lleguen a su memoria de Engram.

Restricciones:

- **Engram puede no estar instalado**, estar instalado pero parado, estar en otro puerto o devolver errores. En
  ninguno de esos casos puede cambiar nada de lo que Arka hace hoy: ni errores, ni avisos bloqueantes, ni
  configuración obligatoria.
- `arka-core` no hace E/S (regla 2). Los procesos externos no pasan por un shell (regla 4).
- La nota es una interpretación de la IA (`INFERRED`) y sale de Arka hacia otro almacén: tiene que ser opt-in.
- La API HTTP de Engram puede cambiar entre versiones. Arka no puede depender de su esquema interno (ADR-0009).

## Decisión

1. **Opt-in por repositorio y desactivado por defecto.** Se activa con un interruptor en «Memoria → Commits». El
   interruptor solo se puede activar si Engram está disponible; si no lo está, se ve el motivo.

2. **Detección con el cliente de F-44** (`EngramHttp`, ADR-0013):
   - Endpoint: `ENGRAM_HTTP_URL`, luego `ENGRAM_PORT` en `127.0.0.1` y, si no hay ninguno, `127.0.0.1:7437`. Solo se
     comprueba al abrir la pestaña Commits o al enviar con la publicación activa: Arka no sondea la red sin motivo.
   - Comprobación con `GET /health` (timeout de 800 ms), que exige `service = "engram"`.
   - Hay tres estados: `not-detected` (Engram no responde en el puerto por defecto, o lo que responde no es
     Engram), `unreachable` (hay endpoint configurado por el usuario y no responde) y `available`.
   - Esta función **nunca instala ni arranca** Engram. Si no está, la pestaña Commits lo dice en una línea y remite a
     Herramientas → Engram (F-44.1), que ya sabe instalarlo e iniciarlo.

3. **Puerto nuevo y segregado `KnowledgeSink`** en `memory::application::ports`, separado de `ContextEnricher` (que
   solo lee):

   ```rust
   #[async_trait]
   pub trait KnowledgeSink: Send + Sync {
       /// Estado actual del destino.
       async fn status(&self) -> SinkStatus; // NotDetected | Unreachable { host, reason } | Available { host }
       /// Publica una nota ya preparada por el dominio. Idempotente por `key`.
       async fn publish(&self, repo: &str, note: &ExternalNote) -> AppResult<()>;
   }
   ```

   `NullSink` es la implementación por defecto y devuelve `NotDetected`. `EngramSink` vive en `arka-infra` y
   **reutiliza `EngramHttp`** (endpoint, token, `/health` y `/project/current`). Solo añade las dos escrituras
   (`POST /sessions` y `POST /observations`) mediante `EngramHttp::post`.

   No se amplía `EngramGateway`: es el puerto de la vista de F-44, de solo lectura, y añadirle escritura mezclaría dos
   responsabilidades (ISP, como en #417).

4. **La traducción nota → observación es dominio puro** (`memory::domain::external_note`, con tests):
   - Una observación por commit. `type = "discovery"`, o `"decision"` si la nota tiene decisiones.
   - `title`: `"<short_sha> <asunto>"`, recortado a 120 caracteres.
   - `content`: Markdown breve con el resumen, la intención, las decisiones, los riesgos, las rutas (como mucho 20),
     el modelo, la marca `INFERRED · revisión automática de Arka` y la cita `commit:<sha>`.
   - `topic_key = "arka/commit/<sha>"`: si se vuelve a revisar el mismo commit, Engram actualiza la observación en
     lugar de duplicarla.
   - `project`: siempre explícito. Engram decide el proyecto con varias reglas (`.engram/config.json`, el fichero
     de vinculación en `.git`, el nombre del remoto y la carpeta), así que Arka se lo pide con
     `GET /project/current?cwd=<repo>` para usar **el mismo proyecto que sus agentes**. Solo se hace si Engram está en
     `127.0.0.1`/`localhost`. Sin respuesta, o con un Engram remoto, se usa el nombre de la carpeta normalizado como
     lo hace Engram. La ruta del repositorio nunca va dentro de la observación.
   - `scope = "project"`.
   - El texto se vuelve a pasar por la `SecretsPolicy` de F-21.30 antes de salir, aunque la nota ya se redactó.
   - **Nunca se envían el diff ni la respuesta en bruto de la IA.** Solo los campos de la nota.
   - Las notas vacías (commits sin cambios, `ReviewMode::Skip`) no se publican.

5. **Bandeja de salida (outbox) en el índice del repositorio.** Publicar nunca forma parte de guardar la nota:
   - `review_one` guarda la nota en local como hoy. Si la publicación está activa, además añade una fila a la tabla
     `external_exports(target, sha, status, attempts, next_at, last_error, note_json, updated_at)` (esquema v5 de
     `index.sqlite`). La fila guarda la nota ya traducida y redactada.
   - El `CommitReviewWorker` vacía la bandeja al final de cada tanda (también tras cada indexación, que lanza la
     revisión automática) y con el trabajo `ReviewJob::Publish`, que encolan «Publicar notas existentes» y la consulta
     de estado cuando Engram vuelve a responder.
   - Si Engram no está disponible no se gastan intentos: las notas esperan.
   - Si falla, se reintenta con espera creciente (1 min, 5 min, 30 min, 2 h) y como mucho 5 veces. Después la fila
     queda en `failed`, con un motivo legible, y se puede reintentar a mano.
   - Un fallo de Engram **nunca** marca el commit como fallido ni consume la cuota diaria de IA.
   - Borrar la memoria (F-21.16) borra la bandeja. **No borra nada en Engram**, y la UI lo dice al confirmar el
     borrado.

6. **Sesión de Engram.** `POST /observations` exige un `session_id` que ya exista, así que el adaptador abre una
   sesión por proyecto y día (`POST /sessions` con `id = "arka-<proyecto>-<AAAAMMDD>"` y `resume = true`, que
   también vale para una sesión cerrada) y usa el `id` que devuelve Engram. Se envía `capture_prompt = false` y
   `tool_name = "arka"`.

7. **Sin bucles.** `EngramEnricher` descarta los resultados cuyo `topic_key` empieza por `arka/commit/`. Así el
   bundle no recibe dos veces la misma nota.
8. **La lectura de F-21.25 no cambia de alcance**: `EngramEnricher` sigue usando solo `ENGRAM_HTTP_URL` o
   `ENGRAM_PORT`. Se corrige su búsqueda (ver la verificación) y se añade `cwd` cuando Engram es local.

9. **Contrato CQRS** (`arka-contract`):
   - `memory.engramPublishStatus` (Query) → `EngramPublishStatusDto { state, endpoint_host, reason, publishing,
     pending, published, failed, unpublished, last_error }`. Es distinto del `engram.status` de F-44, que describe la
     instalación. Nunca incluye el token ni la URL completa con credenciales. Si Engram responde y hay notas
     esperando, la consulta también encola su envío.
   - `memory.setEngramPublish { repo, enabled }` (Command).
   - `memory.publishCommitNotes { repo, retry_failed }` (Command): publica las notas que ya existen. Antes muestra
     cuántas son y hay que confirmarlo (regla 6).
   - Un handler por mensaje: `EngramPublishStatusHandler`, `SetEngramPublishHandler` y `PublishCommitNotesHandler`.

10. **Credenciales.** `EngramHttp` lee `ENGRAM_HTTP_TOKEN` del entorno y lo envía como `Authorization: Bearer` en
    todas sus peticiones (también en las de F-44, que antes no lo enviaban). Su `Debug` lo oculta. No aparece en logs,
    en la UI ni en los DTOs.

## Consecuencias

- (+) Los agentes que usan Engram fuera de Arka ven el «por qué» de cada commit con cita y confianza explícitas.
- (+) Sin Engram, Arka funciona exactamente igual que hoy: el sink nulo y la bandeja vacía no hacen nada.
- (+) La publicación es idempotente (`topic_key`) y reanudable (bandeja), así que se puede activar y desactivar sin
  duplicar.
- (−) Arka pasa a depender de una parte de la API de escritura de Engram (`/health`, `/sessions`, `/observations`).
  Se cubre con un test de contrato contra un servidor falso y con la degradación a `unreachable` si cambia.
- (−) Las notas son `INFERRED` y en Engram pueden leerse como hechos. Por eso la marca va en el propio contenido.
- (−) Borrar la memoria de Arka no borra lo publicado en Engram. Se avisa, y se borra desde Engram.

## Verificación de la API de Engram

Comprobado contra el código de Engram (`internal/server`, commit `f575a0b`, diciembre de 2026):

- `GET /health` responde `{"status":"ok","service":"engram",…}`. Arka exige `service = "engram"` para no confundirlo
  con otro programa en el puerto.
- `POST /sessions` exige `id` y `project`. Con `resume = true` reabre una sesión cerrada (sin él responde 409).
- `POST /observations` exige `session_id` (la sesión tiene que existir), `title` y `content`. El `topic_key` actualiza
  la observación existente con el mismo `project`, `scope` y `org`, también por HTTP, y guarda la versión anterior.
- `type` es texto libre. `decision` y `discovery` son tipos conocidos (tienen fecha de revisión por defecto).
- `scope` acepta `project`, `personal` y `global`. Cualquier otro valor se trata como `project`.
- `GET /search` exige `q` (sin él responde 400) y resuelve el proyecto con `project` o `cwd`. **`EngramEnricher`
  enviaba `query=`, así que F-21.25 no traía nada.** Se corrige en este cambio: envía `q` (y `query` para servidores
  compatibles antiguos) y, en local, `cwd`.

## Alternativas consideradas

- **Escribir directamente en el SQLite de Engram**: acopla Arka a su esquema y se salta su deduplicación. Se
  descarta, igual que en F-21.25.
- **Usar la CLI `engram save`** con `tokio::process::Command`: serviría aunque el servidor esté parado, pero obliga a
  encontrar el binario, añade un proceso por nota y no hay forma barata de comprobar el estado. Queda como posible
  mejora si muchos usuarios no tienen `engram serve` en marcha.
- **Usar el puente MCP de F-44 (`engram mcp`, `mem_save`)**: arranca un proceso por llamada y su contrato está
  pensado para agentes. La API HTTP es más barata y permite saber si Engram responde antes de enviar.
- **Ampliar `EngramGateway` con escritura**: ver el punto 3.
- **Publicar también las sugerencias de mensaje de commit**: no se guardan, porque son un borrador antes de que
  exista el commit. Cuando el commit existe, la revisión automática genera la nota y esa es la que se publica.
- **Publicar sin opt-in cuando se detecta Engram**: sacaría notas de un repositorio sin que el usuario lo decida.
