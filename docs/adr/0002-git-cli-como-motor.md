# ADR-0002 · El binario `git` del sistema como motor

- **Estado**: Aceptado · **Fecha**: 2026-11-29

## Decisión
Todas las operaciones git se ejecutan con el binario `git` (≥ 2.30) mediante `execFile` con argumentos en array,
formatos de salida estables (`--porcelain=v2 -z`, `--format` con separadores `\x1f`/`\x1e`) y parsers testeados con fixtures.

## Consecuencias
- (+) Cobertura del 100 % de funciones git (worktrees, maintenance, rebase, hooks, credenciales del sistema, LFS).
- (+) Respeta la configuración del usuario (`~/.gitconfig`, credential helpers, firma GPG/SSH).
- (−) Requiere git instalado: se detecta al arrancar y se guía su instalación.
- (−) Parseo de texto: mitigado con formatos porcelain y tests de integración contra git real en CI (3 SO).

## Alternativas
- **isomorphic-git**: sin worktrees, sin rebase completo, rendimiento pobre en repos grandes.
- **nodegit/libgit2**: binario nativo frágil entre versiones de Electron; funcionalidad incompleta (worktrees, maintenance).
