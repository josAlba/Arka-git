# ADR-0007 · Terminal integrada con xterm.js + node-pty

- **Estado**: Aceptado (se implementa en la oleada 2; la dependencia se añade entonces) · **Fecha**: 2026-11-29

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
