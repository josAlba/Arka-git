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

**E/S robusta (#331)**. Ningún comando de terminal bloquea el hilo principal:
- `terminal_write` es `async` y solo **encola** la entrada (cola acotada); la escribe un hilo escritor por sesión.
  Si el programa no lee y la cola se llena, la escritura se rechaza con `terminal.busy` en vez de colgar la app.
- La salida la bombean dos hilos (`arka-infra::terminal::stream`): el lector decodifica UTF-8 de forma
  **incremental** (un carácter partido entre lecturas se arrastra a la siguiente, sin U+FFFD) y el reenviador
  agrupa en **lotes de ~16 ms o 64 KiB**.
- **Control de flujo**: `terminal.js` escribe cada lote con `term.write(data, cb)` y el callback emite
  `arka-term-ack` con los bytes UTF-8 del lote; la UI llama a `terminal_ack`. Con más de 1 MiB sin acusar el
  reenviador espera y la contrapresión llega al programa a través del PTY. Si no llegan acuses en 10 s se reanuda
  (pestaña destruida o acuse perdido) para no congelar la terminal.
- **Cerrar** suelta la cola de entrada, cierra el control de flujo y envía `SIGHUP` al grupo de procesos del shell,
  al del primer plano (`tcgetpgrp`) y a los trabajos en segundo plano de la sesión (`npm run dev &`). No se confía en
  que el shell los avise: `dash` no lo hace. Tras un margen de 500 ms, `SIGKILL` a los grupos que sigan vivos, para que los hilos terminen.
  Cerrar una pestaña no bloquea (el margen lo espera un hilo); al salir de la app se espera, con un margen común a
  todas las terminales. Lo lanzado con `nohup` o `setsid` sobrevive a propósito. En Windows se termina el
  shell y ConPTY cierra a los clientes de la consola.

**CSP y `freezePrototype`**: la CSP actual (`script-src 'self' 'wasm-unsafe-eval'`) es suficiente porque los scripts
son locales y el shim no usa `eval`/`new Function`. En `xterm.min.js` 5.5.0 no hay mutaciones de `Object.prototype`
ni `new Function` (verificado sobre el artefacto vendorizado), por lo que `freezePrototype: true` se mantiene. Si en
una prueba manual apareciera un fallo de xterm por congelación de prototipos, la evidencia (stack + fichero/línea)
debe documentarse aquí antes de plantear el cambio mínimo: desactivar **solo** `app.security.freezePrototype` o
mover la carga de xterm a un iframe aislado; no desactivar la CSP ni `wasm-unsafe-eval`.
