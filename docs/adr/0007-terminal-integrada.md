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
