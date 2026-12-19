# 00 · Constitución del proyecto

Principios **no negociables**. Un PR que viole alguno se rechaza aunque funcione.

## I. Spec primero
- Cada comportamiento observable existe antes como criterio de aceptación en `02-especificacion-funcional.md`.
- Los IDs de spec (`F-XX.Y`) se citan en tests (`describe('F-03.2 …')`) e issues.

## II. TDD estricto (Red → Green → Refactor)
- No hay código de producción sin un test que haya fallado antes.
- El dominio y la capa de aplicación tienen **≥ 90 %** de cobertura de líneas; el total del proyecto **≥ 80 %**.
- Los tests del dominio no tocan disco, red, Tauri ni `git`.

## III. Domain-Driven Design
- El dominio es Rust puro (crate `arka-core`): sin E/S (`std::fs`, `std::process`, `std::net`), sin runtimes asíncronos, sin Tauri ni crates de infraestructura. El grafo de crates del workspace lo impone.
- Lenguaje ubicuo definido en [04](04-modelo-de-dominio.md); los nombres del código coinciden con él.
- Bounded contexts aislados: un contexto solo habla con otro mediante su capa de aplicación o eventos.
- Invariantes protegidas en agregados y value objects (constructores privados + factorías que devuelven `Result`).

## IV. CQRS
- **Commands** cambian estado y devuelven `Result<void | Id>`, o el resultado de la operación cuando no se puede
  releer después ([ADR-0014](../adr/0014-salida-de-los-commands.md)); nunca devuelven modelos de lectura.
- **Queries** no tienen efectos secundarios y devuelven *read models* (DTOs planos y serializables).
- Un handler por mensaje. Los buses son la única puerta de entrada desde la UI (vía IPC).

## V. SOLID
- **S**: un handler = un caso de uso. Los componentes de la UI (Leptos) no contienen lógica de negocio.
- **O**: nuevos proveedores de IA o forges se añaden con nuevos adaptadores, sin modificar los existentes.
- **L**: todo adaptador cumple el contrato de su puerto; se verifica con *contract tests* compartidos.
- **I**: puertos pequeños y específicos (`CommitHistoryReader` ≠ `BranchWriter`).
- **D**: la aplicación depende de puertos (traits); la infraestructura (`arka-infra`) los implementa; el *composition root* (`src-tauri/src/container.rs`) los conecta.

## VI. Visual, guiado y seguro
- Toda acción git es accesible desde la UI sin terminal.
- Las acciones destructivas (reset --hard, force push, borrar rama, descartar cambios) usan **wizard paso a paso** con previsualización y confirmación explícita.
- Formularios: una pregunta por bloque, validación inline, mensajes de error que explican cómo arreglarlo.
- Nada se ejecuta en un repositorio sin que el usuario vea antes qué va a pasar.

## VII. Seguridad
- Comandos externos con `tokio::process::Command` y argumentos en array — **nunca** a través de un shell ni interpolando strings.
- Claves de API en el llavero del sistema (crate `keyring`); nunca en texto plano, logs ni en la UI.
- Tauri con CSP estricta y *capabilities* mínimas; la UI solo invoca `dispatch`/`dispatch_stream` con mensajes del contrato tipado.
- Lo que la IA genera es una **sugerencia**; el usuario la revisa antes de aplicarla.

## VIII. Calidad continua
- CI verde obligatoria en `main` y `develop` (lint, typecheck, tests, build en 3 SO).
- Conventional Commits. Versionado SemVer.
- Toda decisión arquitectónica relevante → ADR.
