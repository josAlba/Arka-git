# ADR-0001 · Electron + TypeScript + React

- **Estado**: Sustituido por [ADR-0008](0008-migracion-a-rust-tauri-leptos.md) · **Fecha**: 2026-11-29

## Contexto
Necesitamos una app de escritorio para Windows, macOS y Linux, muy visual (grafo, heatmap, wizards), con un núcleo
DDD/CQRS testeable con TDD y acceso a procesos del sistema (`git`, `gh`, shells).

## Decisión
Electron (main en Node) + React 19 en el renderer, todo en TypeScript estricto. Bundling con `electron-vite`,
tests con Vitest, empaquetado con `electron-builder`.

## Consecuencias
- (+) Un único lenguaje para dominio, infraestructura y UI; ecosistema maduro (xterm.js, node-pty, SDKs de IA).
- (+) Mismo stack que clientes git gráficos consolidados; empaquetado multiplataforma resuelto.
- (−) Binarios más grandes (~100 MB) y más memoria que Tauri.

## Alternativas
- **Tauri (Rust)**: binarios pequeños, pero duplicaría lenguajes (dominio en Rust o en el webview) y node-pty/SDKs no aplican.
- **Flutter/Qt**: peor ecosistema para terminal integrada y SDKs de IA.
