<div align="center">

<img src="docs/images/logo.png" width="92" alt="Arka Git" />

# Arka Git

**Cliente git de escritorio visual, guiado y con IA.**
Grafo de commits, worktrees, terminales, GitHub y asistente IA en una sola app. Escrito en Rust.

[![CI](https://github.com/josAlba/Arka-git/actions/workflows/ci.yml/badge.svg)](https://github.com/josAlba/Arka-git/actions/workflows/ci.yml)
[![E2E + axe](https://github.com/josAlba/Arka-git/actions/workflows/e2e.yml/badge.svg)](https://github.com/josAlba/Arka-git/actions/workflows/e2e.yml)
[![Release](https://img.shields.io/github/v/release/josAlba/Arka-git?include_prereleases)](https://github.com/josAlba/Arka-git/releases)
[![GPL v3](https://img.shields.io/badge/license-GPL--3.0-blue.svg)](LICENSE)
![Windows · macOS · Linux](https://img.shields.io/badge/platform-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-informational)

[Descargar](https://github.com/josAlba/Arka-git/releases) ·
[Capturas](#capturas) ·
[Funcionalidades](#funcionalidades) ·
[Rendimiento](#rendimiento) ·
[Arquitectura](#arquitectura) ·
[Desarrollo](#desarrollo) ·
[English](#english)

<img src="docs/images/inicio.png" alt="Inicio de Arka Git con el grafo del último repositorio, actividad, PRs y tareas sugeridas" width="100%" />

</div>

## Qué es Arka Git

Arka Git es un cliente git de escritorio pensado para **ver antes de actuar**. Cada operación delicada
se explica con un asistente, un resumen de efectos y el comando git equivalente. La IA propone; tú
decides. Y todo ocurre en una interfaz nativa, rápida y bilingüe (español/inglés).

- **Continúa donde lo dejaste**. Abre el grafo del último repositorio, consulta la rama de cada favorito
  y revisa cambios pendientes, actividad y pull requests desde Inicio.
- **Historial que se entiende**: carriles de color, columna «Rama / Tag», commits sin subir, worktrees y un
  **grafo inmersivo** estilo metro a pantalla completa (`G`).
- **Tu espacio, a tu medida**: barra de ramas, detalle del commit y asistente redimensionables y plegables;
  el asistente también se abre en una **ventana aparte**.
- **Git completo, sin memorizar comandos**: staging por hunk/línea, merge, rebase interactivo, cherry-pick,
  revert, reset, stash, tags, force push con lease y conflictos en tres paneles.
- **Worktrees y terminales**: varias ramas abiertas a la vez, cada una con su color y sus terminales.
- **GitHub dentro de la app**: PRs con checks, crear/checkout, issues, notificaciones y repositorios vía `gh`.
- **IA integrada**: OpenRouter, Claude y OpenAI para mensajes de commit, explicar cambios, generar PRs,
  chat con contexto del repo y proponer resoluciones de conflicto (siempre revisables).
- **Identidad a prueba de errores**: perfiles, reglas por carpeta/remoto, perfil global y aviso antes de commitear.
- **Mantenimiento y diagnóstico**: optimizar el repo, salud, `fsck`, poda y auditoría de comandos.
- **Accesible y verificada**: WCAG 2.1 AA, navegación por teclado, paleta `Ctrl/Cmd+K` y E2E con Playwright + axe.

## Capturas

| Inicio en tema claro | Acciones rápidas por repositorio |
|---|---|
| <img src="docs/images/inicio-claro.png" alt="Dashboard de inicio en tema claro" /> | <img src="docs/images/inicio-menu.png" alt="Menú de acciones de un repositorio: fetch, pull, terminales y explorador" /> |

| Pull Requests de todos tus repos | Terminal desde la barra superior |
|---|---|
| <img src="docs/images/inicio-prs.png" alt="Lista agregada de pull requests con estado de checks" /> | <img src="docs/images/inicio-terminal.png" alt="Selector de repositorio para abrir la terminal integrada o la del sistema" /> |

| Repositorios en cuadrícula | Repositorios en lista |
|---|---|
| <img src="docs/images/inicio-repositorios.png" alt="Repositorios en cuadrícula" /> | <img src="docs/images/inicio-lista.png" alt="Vista compacta de repositorios" /> |

| Issues | Remotos SSH |
|---|---|
| <img src="docs/images/inicio-issues.png" alt="Buscador de issues" /> | <img src="docs/images/inicio-ssh.png" alt="Conexiones y repositorios remotos" /> |

| Integraciones: GitHub, GitLab y Bitbucket | Conectar una cuenta con token (en el llavero) |
|---|---|
| <img src="docs/images/integraciones.png" alt="Ajustes, Integraciones: estado de gh, tarjetas de GitHub, GitLab y Bitbucket y cuentas conectadas" /> | <img src="docs/images/integraciones-conectar.png" alt="Diálogo para conectar GitLab con servidor propio y token de acceso" /> |

| Clonar: elige la cuenta | Clonar: busca el repositorio |
|---|---|
| <img src="docs/images/clonar-cuenta.png" alt="Wizard de clonado, paso Cuenta: gh, cuentas conectadas o URL manual" /> | <img src="docs/images/clonar-buscar.png" alt="Wizard de clonado, paso Repositorio: búsqueda en GitLab con resultados" /> |

| Clonar: destino | Clonar: progreso por fases |
|---|---|
| <img src="docs/images/clonar-destino.png" alt="Wizard de clonado, paso Destino con carpeta, nombre y comando equivalente" /> | <img src="docs/images/clonar-progreso.png" alt="Wizard de clonado, barra de progreso con fase actual y salida de git" /> |

| Historial | Cambios y commit |
|---|---|
| <img src="docs/images/historial.png" alt="Historial de Arka Git con grafo, worktrees y panel de archivos" /> | <img src="docs/images/cambios.png" alt="Cambios, diff y formulario de commit con identidad activa" /> |

| Grafo inmersivo | Filtros en el grafo inmersivo |
|---|---|
| <img src="docs/images/grafo-inmersivo.png" alt="Grafo inmersivo estilo metro con la tarjeta de un commit fijada" /> | <img src="docs/images/grafo-inmersivo-filtros.png" alt="Grafo inmersivo con filtros que atenúan los commits que no coinciden" /> |

| GitHub: PRs y checks | Asistente IA redimensionable |
|---|---|
| <img src="docs/images/github.png" alt="PRs, checks, revisores y detalle en Arka Git" /> | <img src="docs/images/asistente-redimensionable.png" alt="Asistente IA acoplado y ensanchado con su asa junto al historial" /> |

| Asistente en ventana aparte | Columnas del historial |
|---|---|
| <img src="docs/images/asistente-ventana.png" alt="Asistente IA en su propia ventana" width="60%" /> | <img src="docs/images/historial-columnas.png" alt="Menú Columnas del historial desplegado" /> |

| Salud del repositorio | Paleta de comandos |
|---|---|
| <img src="docs/images/salud.png" alt="Panel de salud: almacén, ramas remotas, worktrees y mantenimiento" /> | <img src="docs/images/paleta.png" alt="Paleta de comandos con búsqueda difusa y atajos" /> |

Más: [actividad](docs/images/actividad.png) · [historial con cambios pendientes](docs/images/historial-wip.png) ·
[historial sin barra lateral](docs/images/historial-sin-barra-lateral.png) · [asistente](docs/images/asistente.png) ·
[ajustes](docs/images/ajustes.png) · [repositorios en tarjetas](docs/images/proyectos.png).

## Funcionalidades

### Proyectos e historial

| | |
|---|---|
| **Inicio** | Grafo del último repositorio, favoritos con su rama, filtros de cambios e inactividad, actividad reciente y tareas sugeridas. Alterna entre lista y cuadrícula en Repositorios y busca en Pull Requests, Issues y Remotos SSH. |
| **Repositorios** | Tarjetas con rama, cambios, ahead/behind, último commit y mini-mapa de actividad; grupos, favoritos, búsqueda, filtros y acciones rápidas. |
| **Escaneo** | Encuentra repos git en una carpeta con profundidad configurable y añádelos en bloque. |
| **Grafo** | Virtualizado, con carriles, columna «Rama / Tag», worktrees, commits sin subir y commits solo remotos; columnas configurables. |
| **Grafo inmersivo** | Pantalla completa estilo metro o topológico: zoom, paneo con inercia, minimapa, tarjeta del commit, filtros que atenúan y teclado completo (`G`). |
| **Paneles** | Barra de ramas, detalle del commit y asistente se redimensionan con ratón o teclado y se pliegan; se recuerda el ancho. |
| **Filtros** | Mensaje, autor/email, rama, fechas, ruta, merges y hash; panel plegable con resumen de filtros activos. |
| **Actividad** | Heatmap de 12 semanas, rachas, día más activo y autores; clic en un día filtra el historial. |
| **Blame e historial de archivo** | `git blame` agrupado por commit y `git log --follow` con renombrados. |
| **Panel de archivos** | Árbol por commit (vs padre 1/2) y fila WIP con staging/discard por archivo. |

### Cambios, commits y ramas

| | |
|---|---|
| **Staging** | Por archivo, hunk o línea; unstage y discard con confirmación y detección de cambios concurrentes. |
| **Commit** | Contador de 72 caracteres, amend y **título/descripción generados con IA** en streaming. |
| **Ramas** | Crear, cambiar, renombrar y borrar con wizard; locales y remotas con ahead/behind. |
| **Integración** | Merge (`ff-only`, `no-ff`, `squash`), rebase interactivo visual, cherry-pick, revert y reset con diagramas. |
| **Conflictos** | Editor de tres paneles (nuestro/base/suyo/resultado), navegación por bloques y resolución con IA revisable. |
| **Stash y tags** | Stash completo (crear, listar, diff, apply, pop, drop) y tags ligeros/anotados con push y borrado remoto. |
| **Remotos** | Añadir, editar, borrar y force push con `--force-with-lease` solo tras confirmación explícita. |

### Worktrees y terminales

| | |
|---|---|
| **Worktrees** | Sub-pestañas por rama, color estable editable, lock/unlock, prune y validaciones de rama/carpeta. |
| **Ubicación** | Carpeta base global o por repo, unidades con espacio libre, aviso de poco espacio y detección de unidad desconectada. |
| **Terminales** | Panel inferior (`Ctrl/Cmd+J`) con PTY real, pestañas por worktree, shell configurable y “abrir en terminal del sistema”. La E/S no bloquea la app, la salida va por lotes con control de flujo y cerrar mata todo el grupo de procesos. |

### GitHub, IA y mantenimiento

| | |
|---|---|
| **GitHub vía `gh`** | Estado/auth, PRs con checks y revisores, crear PR, checkout, issues (detalle, crear y rama desde issue), notificaciones y “Mis repos”. |
| **Repositorios** | Crear un repo en GitHub vacío o publicando una carpeta local; clonar desde la lista. |
| **Integraciones** | Cuentas de GitHub (también Enterprise), GitLab (también autogestionado) y Bitbucket con token en el llavero; git las usa al clonar, traer y subir por HTTPS sin escribir credenciales. |
| **Clonar por pasos** | Cuenta (gh, cuenta conectada o URL) → búsqueda de repositorios propios y públicos → destino → progreso por fases con cancelación. |
| **IA** | OpenRouter, Claude y OpenAI; claves en el llavero del sistema. Commit, explicar, PR, chat con adjuntos, prompts guardados e historial. Los diffs pasan por una deny-list y se redactan (también claves PEM) antes de salir hacia el proveedor. |
| **Memoria** | Índice local por repositorio (SQLite) de símbolos, relaciones, tests y notas de commits que alimenta el chat, `get_context` y el servidor MCP. Indexación incremental por archivo en segundo plano, pausable y con vigía de cambios. |
| **Chat** | Contexto por chips (staged, unstaged, commit, rama, archivo, PR, conflictos), preview de tokens y acciones seguras (wizard, nunca ejecución directa). Acoplado y redimensionable, o en una ventana aparte por repositorio. |
| **Salud** | Tamaño/objetos, ramas obsoletas, worktrees huérfanos, poda, `git maintenance`, `git fsck` interpretado y «Limpiar bloqueo» de un `index.lock` huérfano. |
| **Optimizar** | `git gc --prune=now` con tamaño antes/después y ahorro; modo `--aggressive` opcional. |
| **Auditoría** | Comandos git/gh con args, duración, salida y redacción de secretos. |

### Experiencia

- **Paleta de comandos** `Ctrl/Cmd+K`, atajos centralizados y ayuda de teclado.
- **Bilingüe** español/inglés, cambio instantáneo desde Ajustes.
- **Accesibilidad** WCAG 2.1 AA: foco visible, semántica ARIA, modales con foco atrapado y `prefers-reduced-motion`.
- **Tema** oscuro/claro/sistema y sistema de diseño propio inspirado en GitKraken.
- **Rendimiento** paginación incremental del grafo, medida sobre git, Rust y Linux (ver [Rendimiento](#rendimiento)).
- **Robustez** todo git tiene límite de tiempo (local 60 s, red 120 s sin salida, operaciones largas 30 min) y
  cancelar mata el grupo de procesos completo.

## Descargar

Descarga el instalador desde **[Releases](https://github.com/josAlba/Arka-git/releases/latest)**.

| Sistema | Instalador |
|---|---|
| **Windows 10/11** | `Arka-Git-x.y.z-win-setup-x64.exe` o `…-arm64.exe` |
| **macOS 11+** | `Arka-Git-x.y.z-mac-arm64.dmg` (Apple Silicon) o `…-mac-x64.dmg` (Intel) |
| **Linux** | `.AppImage`, `.deb` o `.rpm` para x86_64 y arm64 |

**Requisitos:** git 2.30 o superior. `gh` es opcional y solo se usa para las funciones de GitHub.

> **Firma pendiente.** Mientras no haya certificados de firma/notarización, macOS y Windows pueden avisar
> de desarrollador no identificado. En macOS: **Ajustes del Sistema → Privacidad y seguridad → Abrir igualmente**
> (o `xattr -cr "/Applications/Arka Git.app"`). En Windows: **Más información → Ejecutar de todas formas**.
> El auto-update firmado (Ajustes → General → «Buscar actualizaciones») ya está en la app, pero solo funcionará
> cuando las releases se publiquen con sus claves; hasta entonces indica «Actualizaciones no configuradas». Ver
> [docs/release/firma-y-actualizaciones.md](docs/release/firma-y-actualizaciones.md).

## Primeros pasos

1. Abre Arka Git y elige **Abrir**, **Clonar** o **Crear**.
2. Revisa el grafo y usa la barra de worktrees si quieres trabajar en otra rama en paralelo.
3. En **Cambios**, prepara archivos, hunks o líneas; escribe el mensaje o pulsa **Generar con IA**.
4. Conecta `gh` desde **Ajustes → GitHub** para PRs, issues, checks y notificaciones.
5. Configura tu identidad en **Ajustes → Perfiles** y crea reglas por carpeta o remoto.

## Rendimiento

Medido con [`arka-bench`](crates/arka-bench) sobre tres repositorios reales. Cada operación pasa por **el mismo
camino que la app** (handlers de `arka-core` + adaptadores de `arka-infra`, perfil release) y se compara con
**los mismos comandos de `git`** lanzados a mano en secuencia: la diferencia es lo que añade Arka (parseo, layout
del grafo, DTOs). Mediana de 5 ejecuciones tras 1 de calentamiento (memoria: 3).

| Operación | git/git | rust-lang/rust | torvalds/linux |
|---|---:|---:|---:|
| Abrir repo (inspección + tarjeta) | 38 ms · git 47 ms | 121 ms · git 216 ms | 362 ms · git 487 ms |
| Historial: 1.ª página (100 commits + grafo) | 98 ms · git 102 ms | 340 ms · git 345 ms | 1,7 s · git 1,7 s |
| Ídem, clon sin commit-graph | 683 ms · git 688 ms | 2,7 s · git 2,7 s | 12,3 s · git 12,3 s |
| Historial: scroll a 2 000 commits (20 páginas) | 1,9 s · git 1,9 s | 6,8 s · git 6,8 s | 33,9 s · git 33,8 s |
| Status (árbol completo, limpio) | 11 ms · git 10 ms | 110 ms · git 112 ms | 149 ms · git 143 ms |
| Detalle del commit más grande de los últimos 2 000 | 60 ms (338 arch.) · git 62 ms | 373 ms (9 418 arch.) · git 383 ms | 28 ms (25 arch.) · git 41 ms |
| Ramas + tags | 30 ms · git 29 ms | 10 ms · git 9 ms | 33 ms · git 31 ms |
| Memoria: indexación completa | 54 ms (23 arch.) | 34,6 s (40 492 arch., 389 k símbolos) | 1,0 s (575 arch.) |
| Memoria: incremental (1 archivo editado) | 43 ms | 6,5 s | 483 ms |

Repos: git/git (86 643 commits, 4 879 archivos), rust-lang/rust (357 090 commits, 65 339 archivos) y
torvalds/linux (1 510 470 commits, 97 402 archivos), con commit-graph. Equipo: Intel Core i7-8750H (6 núcleos /
12 hilos), 15 GiB, NVMe, Ubuntu 26.04 (Linux 7.0), git 2.53.0, rustc 1.100.1, Arka 0.17.0. Tabla completa (p95,
filas de referencia) y JSON en [`docs/benchmarks/`](docs/benchmarks).

**Qué dicen los números**

- **Arka no añade coste apreciable sobre git**: entre 0,97× y 1,09× en historial, status, diff, ramas y tags (lo
  que queda es parseo y DTOs, 1–6 ms). Abrir repo y el detalle de commit son *más rápidos* que la línea base porque
  Arka lanza sus comandos de git en paralelo.
- **El coste del grafo es `git log --topo-order` desde todas las refs.** Con tags antiguos git recorre casi toda la
  historia: en Linux la primera página tarda 1,7 s, frente a 19 ms partiendo solo de `HEAD`. Sin commit-graph
  (clon recién hecho) sube a 12,3 s; Salud → `git maintenance`/Optimizar lo genera.
- **El scroll repite ese coste en cada página** (`--skip`), así que 2 000 commits cuestan ~20 primeras páginas,
  mientras que `git log` de una vez tarda 118 ms / 362 ms / 1,7 s. Es la siguiente mejora candidata.
- **Memoria**: antes de esta medición la indexación completa de rust-lang/rust no terminaba en más de 12 min (una
  búsqueda lineal por referencia en `resolve_refs`); ahora tarda 35 s. El incremental solo reparsea lo cambiado,
  pero aún re-resuelve y publica la instantánea entera (6,5 s en Rust).

No se comparan otros clientes (GitKraken, lazygit, gitui, tig…): son interactivos y no exponen un modo
cronometrable equivalente, y no había ninguno instalado en la máquina de medición. Si `hyperfine` está instalado,
`scripts/bench.sh` mide también con él la línea base de git.

**Reproducir**

```bash
scripts/bench.sh                     # clona en ../.bench-repos (≈6 GB), mide y borra los clones
KEEP_REPOS=1 BENCH_REPOS="git" scripts/bench.sh -- --iterations 10   # solo git/git, 10 repeticiones
cargo run --release -p arka-bench -- --help                         # sobre cualquier repo local
```

El script clona git/git completo y rust/linux con `--filter=blob:none`, escribe el commit-graph y deja el entorno,
la tabla Markdown y el JSON en `docs/benchmarks/`. Conviene cerrar otras aplicaciones: las cifras son de reloj.

## Arquitectura

Arka Git está escrito **íntegramente en Rust**: [Tauri 2](https://tauri.app) para el escritorio y
[Leptos](https://leptos.dev) (WebAssembly) para la interfaz. El desarrollo sigue **Spec-Driven Development**:
la especificación en [`docs/sdd`](docs/sdd/README.md) manda y cada feature tiene ID `F-XX`.

| Crate | Responsabilidad |
|---|---|
| `arka-contract` | DTOs y mensajes CQRS tipados. Único crate que usa la UI. |
| `arka-core` | Dominio y aplicación por contexto (`workspace`, `version_control`, `github`, `assistant`, `identity`, `settings`, `insights`, `audit`, `system`, `memory`). Sin E/S. |
| `arka-infra` | Adaptadores: git/gh CLI, IA HTTP, JSON, llavero, PTY, disco y memoria (SQLite). |
| `arka-ui` | Interfaz Leptos/WASM y sistema de diseño. |
| `arka-bench` | Benchmarks sobre repositorios reales (ver [Rendimiento](#rendimiento)). |
| `src-tauri` | Composition root, IPC, diálogos y comandos nativos. |

- **DDD + CQRS**: un handler por mensaje, queries sin efectos y commands con resultado mínimo.
- **Hexagonal/SOLID**: los puertos viven en el núcleo; git, `gh`, IA y disco son adaptadores.
- **TDD**: fakes en dominio/aplicación, repos git reales en integración, contract tests de IA y tests de arquitectura.
- **E2E**: Playwright con bridge Tauri simulado y auditoría axe en CI.

## Desarrollo

```bash
git clone https://github.com/josAlba/Arka-git.git
cd Arka-git
rustup target add wasm32-unknown-unknown
cargo install --locked trunk tauri-cli@^2

cargo tauri dev                  # app en desarrollo
cargo test --workspace           # unitarios, integración git real y arquitectura
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p arka-ui --target wasm32-unknown-unknown -- -D warnings
cargo tauri build                # instalador del SO actual
```

E2E (requiere Node 22+):

```bash
cd e2e
npm ci
npx playwright test
```

Las capturas de este README salen de la UI real con el bridge simulado, en Chromium headless (no hace falta
display ni `cargo tauri build`; funciona igual en Linux, macOS o Windows):

```bash
(cd crates/arka-ui && trunk build)   # la primera compilación del WASM supera el timeout de Playwright
cd e2e && SCREENSHOTS=1 npx playwright test tests/screenshots.spec.ts tests/home-shots.spec.ts \
  tests/integrations.spec.ts tests/ai-improvements.spec.ts tests/memory.spec.ts tests/health.spec.ts
```

El modo smoke (`scripts/smoke.sh`, `ARKA_SMOKE_SHOTS`) recorre la app empaquetada y captura la pantalla en CI;
sirve para verificar el binario, no para el README.

En Linux hacen falta las dependencias de WebKitGTK de Tauri (`libwebkit2gtk-4.1-dev`, etc.).
Flujo GitFlow ligero: `feature/*` → `develop` → `main`, con CI obligatoria en Windows, macOS y Linux.

## Roadmap

| Versión | Estado | Contenido |
|---|---|---|
| 0.1 | Publicada | MVP: abrir/clonar/init, grafo, cambios, commit, ramas, fetch/pull/push, IA de commit. |
| 0.2 | Publicada | Migración completa a Rust (Tauri 2 + Leptos) e instaladores. |
| 0.3 | Publicada | Rediseño visual, identidad, acciones de repo y base de GitHub. |
| **0.4** | **Actual** | Worktrees, terminales, Git completo, conflictos con IA, GitHub (PRs/issues/notificaciones), chat IA, stash/tags, blame, salud, auditoría, paleta, i18n, accesibilidad y E2E. |
| 1.0 | Pendiente | Firma y notarización (#55), auto-update firmado (#56) y documentación de usuario. |

Detalle y criterios en [`docs/sdd/10-roadmap.md`](docs/sdd/10-roadmap.md).

## Contribuir

Las contribuciones son bienvenidas. Lee [CONTRIBUTING.md](CONTRIBUTING.md): cada cambio parte de una spec
(`F-XX`), se implementa con TDD, pasa la CI en los tres sistemas y mantiene la accesibilidad y el modo smoke.
Las issues con `good first issue` son un buen punto de partida.

## Licencia

Arka Git es software libre bajo la [GNU GPL v3](LICENSE) (o cualquier versión posterior).
Las obras derivadas que se distribuyan deben publicarse también bajo GPL-3.0.

Copyright © 2026 Arka Git contributors

---

<a id="english"></a>

## English

**Arka Git** is a free, cross-platform desktop git client built entirely in Rust (Tauri 2 + Leptos/WASM).
It makes git visual and guided: an animated home dashboard (recent commits, favourite repositories, activity, PRs/issues
across your projects and suggested tasks), a colourful commit graph with an immersive metro-style full-screen view,
resizable and collapsible panels, worktrees as coloured tabs, integrated terminals,
per-hunk/line staging, visual interactive rebase, three-panel conflict resolution, full `gh` integration
(PRs with checks, issues, notifications and repositories), GitHub/GitLab/Bitbucket account integrations
(tokens kept in the system keychain) with a step-by-step clone wizard that searches your repositories, and an AI assistant (OpenRouter, Claude or OpenAI)
for commit messages, explanations, PR drafts, repository-aware chat (docked or in its own window) and conflict
proposals — always reviewed by you.

It follows DDD, CQRS, SOLID and TDD, ships Windows/macOS/Linux installers, is bilingual (Spanish/English),
meets WCAG 2.1 AA, and is tested with real git repositories, contract tests and Playwright E2E + axe.

Download from [Releases](https://github.com/josAlba/Arka-git/releases). Licensed under GPL-3.0-or-later.
Signing/notarization and signed auto-update are wired into the release pipeline and switch on once the maintainer
adds the signing secrets ([guide, in Spanish](docs/release/firma-y-actualizaciones.md)).
