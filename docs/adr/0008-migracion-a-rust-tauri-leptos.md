# ADR-0008 · Migración a Rust: Tauri 2 + Leptos

- **Estado**: Aceptado · **Fecha**: 2026-11-30
- **Sustituye a**: [ADR-0001](0001-electron-typescript.md). Actualiza [ADR-0003](0003-cqrs-in-process-sobre-ipc.md), [ADR-0004](0004-ia-multi-proveedor.md) y [ADR-0007](0007-terminal-integrada.md).

## Contexto
El MVP (0.1.x) se hizo con Electron + TypeScript. El propietario del proyecto decide que **todo** Arka Git esté
escrito en Rust: núcleo, infraestructura e interfaz. Requisitos que se mantienen: aspecto visual actual, DDD + CQRS +
SOLID + TDD, binarios para Windows, macOS y Linux.

## Decisión
- **Shell de escritorio: Tauri 2** (webview del sistema). Instaladores de ~10–20 MB frente a ~110 MB.
- **Interfaz: Leptos 0.8 (CSR) compilado a WebAssembly** con Trunk. Se conserva el sistema de diseño (CSS), el grafo SVG
  y los wizards.
- **Workspace Cargo con las capas como crates**, de modo que el compilador impone la regla de dependencias:

| Crate | Capa | Depende de |
|---|---|---|
| `arka-contract` | Contrato IPC (DTOs + mensajes tipados) | `serde` |
| `arka-core` | Dominio + aplicación (handlers, buses, puertos) | `arka-contract`, crates puros |
| `arka-infra` | Adaptadores: git/gh CLI, IA (HTTP), JSON, llavero | `arka-core`, `tokio`, `reqwest`, `keyring` |
| `arka-ui` | Interfaz Leptos (WASM) | `arka-contract` **solamente** |
| `arka-app` (`src-tauri`) | Composition root + comandos Tauri | todos |

- **CQRS sobre IPC tipado:** cada mensaje es un `struct` que implementa `Message` (con `TYPE` y `Output`). La UI y el
  backend comparten esos tipos; un único comando Tauri `dispatch` enruta por `TYPE`. El streaming (IA, progreso de
  clonado) usa `tauri::ipc::Channel`.
- **IA:** no existe SDK oficial de Anthropic ni de OpenAI para Rust, así que los adaptadores usan **HTTP directo con
  `reqwest`** (Messages API de Anthropic con streaming SSE; Chat Completions compatible para OpenRouter y OpenAI).
- **Claves:** crate `keyring` (Keychain, Credential Manager, Secret Service) en lugar de `safeStorage`.
- **Procesos:** `tokio::process::Command` con argumentos en array (sin shell), como antes.
- **Tests:** `cargo test` (unitarios en `arka-core`, integración con git real en `arka-infra`, tests de arquitectura
  que verifican el grafo de dependencias de los crates).

## Consecuencias
- (+) Un solo lenguaje en todo el producto, con tipado de extremo a extremo y capas impuestas por el compilador.
- (+) Binarios mucho más pequeños y menor consumo de memoria.
- (−) La UI depende del webview de cada sistema (WebKit en macOS/Linux, WebView2 en Windows): hay que probar en los tres
  (ya lo hace el *installer smoke test*).
- (−) Ecosistema de UI en Rust menos maduro que React; se compensa con componentes propios sencillos.
- (−) La terminal integrada (oleada 2) usará `portable-pty` en el backend y xterm.js cargado como recurso estático.

## Alternativas
- **Tauri + React (UI en TypeScript):** menor esfuerzo, pero no cumple «todo en Rust».
- **UI nativa (iced/egui):** sin webview, pero obliga a rehacer el diseño y el resultado visual es más austero.
