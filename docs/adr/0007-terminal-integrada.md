# ADR-0007 · Terminal integrada (xterm.js + PTY)

- **Estado**: Aceptado, revisado por [ADR-0008](0008-migracion-a-rust-tauri-leptos.md): el PTY se implementa con `portable-pty` en Rust (oleada 2) · **Fecha**: 2026-11-29

## Contexto
F-18 exige terminales por worktree dentro de la app.

## Decisión
`node-pty` en el proceso main (pseudo-terminal real, compatible con zsh/bash/PowerShell) y `@xterm/xterm` en el
renderer. Los datos viajan por IPC en canales por id de terminal. `electron-builder install-app-deps` recompila el
módulo nativo para la versión de Electron en cada SO.

## Consecuencias
- (+) Terminal real (colores, TUI, autocompletado del shell).
- (−) Módulo nativo: requiere toolchain en CI y recompilación por versión de Electron. Si no carga, la UI degrada a
  "Abrir en terminal del sistema" (F-18.4).

## Nota de implementación (F-18, Rust/Tauri — ADR-0008)
El PTY ya no es `node-pty`: `arka-infra::terminal` usa **`portable-pty 0.9`** y expone `PtySession` (spawn, writer,
resize, kill, reader, `try_wait`). `src-tauri/src/terminal.rs` guarda una sesión por id y reenvía salida/exit por
`Channel`; no pasa por el bus CQRS porque es transporte bidireccional con vida propia, no un caso de uso.

El renderer carga **`@xterm/xterm@5.5.0` + `@xterm/addon-fit@0.10.0`** vendorizados en `crates/arka-ui/assets/`
(MIT, con sus LICENSE). `assets/terminal.js` monta xterm, lee los colores de las CSS vars y emite
`arka-term-data` / `arka-term-resize` como `CustomEvent` que burbujean al contenedor; Rust los escucha y llama a
`terminal_write` / `terminal_resize`.

**CSP y `freezePrototype`**: la CSP actual (`script-src 'self' 'wasm-unsafe-eval'`) es suficiente porque los scripts
son locales y el shim no usa `eval`/`new Function`. En `xterm.min.js` 5.5.0 no hay mutaciones de `Object.prototype`
ni `new Function` (verificado sobre el artefacto vendorizado), por lo que `freezePrototype: true` se mantiene. Si en
una prueba manual apareciera un fallo de xterm por congelación de prototipos, la evidencia (stack + fichero/línea)
debe documentarse aquí antes de plantear el cambio mínimo: desactivar **solo** `app.security.freezePrototype` o
mover la carga de xterm a un iframe aislado; no desactivar la CSP ni `wasm-unsafe-eval`.
