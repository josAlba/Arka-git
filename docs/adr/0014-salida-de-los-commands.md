# ADR-0014 · Qué puede devolver un Command

- **Estado**: Aceptado · **Fecha**: 2026-12-17
- **Contexto**: auditoría DDD · CQRS · SOLID (issue #414), constitución IV.
- **Relacionado**: [ADR-0003](0003-cqrs-in-process-sobre-ipc.md) (CQRS en proceso sobre IPC).

## Contexto

La constitución IV dice que los commands devuelven `Result<void | Id>` y nunca un read model. La auditoría encontró
commands que devuelven DTOs. Algunos son read models que la UI podría releer con una query. Otros describen lo que
hizo la operación (conflictos de un merge, el resultado de cada tag en un push, la salida de un hook). Esa información
no se puede recuperar después con una query.

## Decisión

Un Command puede devolver:

1. **Nada** (`()`).
2. **Un identificador** de lo creado o modificado: `String`, `IdDto`, `HashDto`, `PathDto` (ruta del repositorio
   creado o clonado) o `GhCreatedDto` (número y URL del PR o la issue).
3. **El resultado de la operación**, si describe *lo que acaba de pasar* y no se puede releer después:

   | Salida | Commands |
   |---|---|
   | `OperationOutcomeDto` | `StashPop`, `StashApply`, `Merge`, `Rebase`, `CherryPick`, `Revert`, `Reset`, `ContinueOperation`, `AbortOperation`, `SkipOperation`, `RecoverState`, `VcApplyPatch`, `DeleteBranches` (resultado por rama en `branchResults`) |
   | `Vec<TagPushResultDto>` | `PushTags` |
   | `HookRunDto` | `RunHook` |
   | `ArchiveResultDto` | `ArchiveRef` |
   | `PatchExportDto` | `VcExportPatches` |
   | `McpClientConfigDto` | `McpConfigureClient` (qué se escribió, copia de seguridad, instrucciones) |
   | `Option<AppliedRuleDto>` | `AutoApplyIdentity` (qué regla se aplicó) |

Nunca puede devolver un **read model**, es decir, el estado de una entidad que ya expone una query. En ese caso
devuelve el id y la UI relee el estado con la query.

### Migrados en la oleada 3 (#414)

| Command | Antes | Ahora | La UI relee con |
|---|---|---|---|
| `SaveProjectGroup` | `ProjectGroupDto` | id (`String`) | `WorkspaceGroups` |
| `SaveChatPrompt` | `ChatPromptDto` | id (`String`) | `ChatPrompts` |
| `SetGlobalProfile` | `ActiveProfileDto` (eliminado) | `()` | `ListProfiles` |

### Deuda explícita

Estos commands siguen devolviendo un read model. Para migrarlos hay que cambiar más de un consumidor en la UI o añadir
una query. Se harán en su propia issue:

| Command | Devuelve | Plan |
|---|---|---|
| `OpenRepository` | `RecentRepositoryDto` | Devolver `PathDto` y releer `RecentRepositories`. Hay dos pantallas consumidoras (`add_repo`, `projects`). |
| `ImportGlobalIdentity` | `Option<IdentityProfileDto>` | Devolver `Option<IdDto>` y que el arranque (`app.rs`) lea el nombre con `ListProfiles`. |
| `SyncGlobalIdentity` | `SyncGlobalResultDto` | Separar el resultado (`created`/`updated`, id) del perfil, que se relee con `ListProfiles`. |
| `ChatHistorySave` | `ChatConversationDto` | Devolver el id. La UI necesita el título normalizado: lo leería con `ChatHistoryGet` tras cada respuesta. |
| `ConnectForge` | `ForgeAccountDto` | Devolver el id de la cuenta y releer `ForgeAccounts`. |
| `SaveSshConnection` | `SshConnectionDto` | Devolver el id. El callback `on_saved` del wizard recibe el DTO y lo usan varias pantallas. |
| `GenerateSshKey`, `ImportSshKey` | `SshKeyDto` | Devolver la ruta de la clave y releer `SshKeys`. |
| `GhCreateRepository` | `GhRepositoryCreatedDto` | Es casi un identificador (`fullName`, `url`) más `pushed`. Basta con renombrarlo como resultado. |

`crates/arka-contract/tests/cqrs_outputs.rs` hace cumplir esta clasificación. Falla si un command nuevo devuelve
algo que no está en las listas, y también si se migra uno de la deuda sin actualizar el test y este ADR.

## Consecuencias

- La regla es verificable y las excepciones están enumeradas en un único sitio.
- Los commands migrados obligan a la UI a releer. Ya lo hacía en los tres casos (`prompts.reload()`,
  `on_saved` → recarga de grupos, `data.reload()`), así que no hay coste de red apreciable.
- `TestConnection` pasa a ser una Query: no cambia estado, igual que `TestSshConnection`.

## Alternativas consideradas

- **Migrar todos ahora.** Se descarta. Algunos tienen varios consumidores, y en otros la UI necesita datos que hoy
  solo da el command, como el título normalizado del chat. Hacerlo a ciegas habría sido arriesgado en una oleada de
  auditoría.
- **Relajar la constitución a «los commands pueden devolver DTOs».** Se descarta porque perdería la separación entre
  lectura y escritura que motiva el CQRS.
