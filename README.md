<div align="center">

<img src="docs/images/logo.png" width="96" alt="Logo de Arka Git" />

# Arka Git

**Un cliente git de escritorio muy visual, guiado paso a paso y con IA.**
Ve tu historial como un mapa, haz commit sin miedo y deja que la IA escriba el mensaje por ti.

[![CI](https://github.com/josAlba/Arka-git/actions/workflows/ci.yml/badge.svg)](https://github.com/josAlba/Arka-git/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/josAlba/Arka-git?include_prereleases)](https://github.com/josAlba/Arka-git/releases)
[![Licencia: GPL v3](https://img.shields.io/badge/licencia-GPL--3.0-blue.svg)](LICENSE)
![Plataformas](https://img.shields.io/badge/plataformas-Windows%20·%20macOS%20·%20Linux-informational)

[Descargar](#-descargar) · [Funcionalidades](#-funcionalidades) · [Roadmap](#-roadmap) · [Arquitectura](#-arquitectura) · [Contribuir](#-contribuir) · [English](#-english)

<img src="docs/images/historial.png" alt="Grafo de commits de Arka Git con ramas locales y remotas" width="900" />

</div>

---

## ✨ Por qué Arka

- **Todo se ve.** Grafo de commits con carriles de color, lo que está en tu equipo (💻) y lo que está subido (☁️), commits sin subir y commits que aún no has bajado.
- **Todo va paso a paso.** Crear, clonar o borrar se hace con asistentes de pocos pasos, con resumen final y el **comando git equivalente** para que aprendas mientras trabajas.
- **Nada destructivo sin avisar.** Descartar cambios o borrar ramas siempre pide confirmación y explica qué se perderá.
- **IA abierta.** Conecta **OpenRouter** (cientos de modelos con una sola clave), **Claude** u **OpenAI**. La IA redacta el título y la descripción del commit; tú decides.
- **Tus identidades, bajo control.** Perfiles de nombre/email/firma por repositorio para no volver a commitear con el email equivocado.

## 📸 Capturas

| Cambios y commit con IA | Mapa de actividad |
|---|---|
| <img src="docs/images/cambios.png" alt="Staging y formulario de commit" /> | <img src="docs/images/actividad.png" alt="Mapa de actividad" /> |

## 📦 Descargar

Descarga el instalador para tu sistema desde **[Releases](https://github.com/josAlba/Arka-git/releases)**:

| Sistema | Archivo |
|---|---|
| **Windows** 10/11 | `Arka-Git-x.y.z-win-setup-x64.exe` (o `…-arm64.exe`) |
| **macOS** 11+ (Apple Silicon e Intel) | `Arka-Git-x.y.z-mac-arm64.dmg` / `…-mac-x64.dmg` |
| **Linux** (x86_64, arm64) | `.AppImage`, `.deb` o `.rpm` |

**Requisito:** tener [git](https://git-scm.com/downloads) 2.30 o superior. [GitHub CLI](https://cli.github.com/) (`gh`) es opcional y se usará para PRs e issues.

> ⚠️ Mientras no haya certificados de firma, macOS y Windows pueden avisar de «desarrollador no identificado».
> En macOS: la primera vez, **Ajustes del Sistema → Privacidad y seguridad → Abrir igualmente**
> (o en Terminal: `xattr -cr "/Applications/Arka Git.app"`). En Windows: **Más información → Ejecutar de todas formas**.

## 🚀 Funcionalidades

Estado según el [roadmap por oleadas](docs/sdd/10-roadmap.md). ✅ disponible · 🚧 en desarrollo · 🗓 planificado

| | Funcionalidad |
|---|---|
| ✅ | **Proyectos**: tarjetas con rama, cambios, ↑↓ respecto al remoto, último commit y mini mapa de actividad; favoritos |
| ✅ | **Abrir, crear (init) y clonar** con asistentes paso a paso y progreso en vivo |
| ✅ | **Grafo de commits** virtualizado, con carriles de color, etiquetas de ramas y tags |
| ✅ | **Filtros**: mensaje, autor/email, rama, rango de fechas, ruta de archivo, con/sin merges |
| ✅ | **Local vs. remoto**: 💻 local · ☁️ remoto · commits *sin subir* y *en remoto sin bajar* |
| ✅ | **Mapa de actividad** estilo «cuadraditos», rachas, autores más activos; clic en un día → filtra el historial |
| ✅ | **Cambios**: preparar/quitar por archivo, descartar con confirmación, diff con números de línea |
| ✅ | **Commit** con contador de 72 caracteres, *amend* y **✨ título + descripción generados por IA** (en streaming) |
| ✅ | **Ramas**: crear, cambiar, borrar (asistente), ver locales y remotas con ahead/behind |
| ✅ | **Fetch / Pull / Push / Publicar rama** |
| ✅ | **IA**: OpenRouter, Claude (Anthropic) y OpenAI; claves cifradas en el llavero del sistema |
| ✅ | **Perfiles de identidad** por repositorio, con reglas por carpeta/remoto y aviso si no coincide |
| 🗓 | **Worktrees como pestañas de color**, en el disco que elijas (p. ej. uno externo) |
| 🗓 | **Terminales integradas** por worktree |
| 🗓 | **Optimizar repo** (gc/repack) mostrando el espacio ahorrado |
| 🗓 | Merge, rebase interactivo visual, cherry-pick, revert, reset, stash y tags con asistentes |
| 🗓 | **Conflictos** en 3 paneles y **resolución asistida por IA** (siempre revisable) |
| 🗓 | **GitHub vía `gh`**: PRs abiertas con checks, crear PR (con IA), issues, crear repos |
| 🗓 | **Chat con la IA** con contexto del repo y biblioteca de prompts |

## 🗺 Roadmap

| Oleada | Versión | Contenido |
|---|---|---|
| 0 · Fundaciones | 0.0.x | SDD, arquitectura, CI y releases ✅ |
| 1 · **MVP** | **0.1.0** | Abrir, ver, commitear y subir ✅ |
| 2 · Worktrees y terminales | 0.2.0 | Worktrees, terminales, optimizar, grupos de proyectos |
| 3 · Git completo | 0.3.0 | Merge/rebase/cherry-pick/reset, conflictos con IA, stash, tags |
| 4 · GitHub e IA+ | 0.4.0 | PRs e issues con `gh`, chat con IA |
| 5 · Pulido | 0.5.0 | Blame, auditoría, i18n, accesibilidad, E2E |
| 6 · 1.0 | 1.0.0 | Firma, auto-update, rendimiento |

Detalle en [`docs/sdd/10-roadmap.md`](docs/sdd/10-roadmap.md) y en los *milestones* del repositorio.

## 🤖 Configurar la IA

1. **Ajustes → Inteligencia artificial → ✨ Conectar proveedor.**
2. Elige **OpenRouter** (recomendado), Anthropic u OpenAI.
3. Pega tu clave API (se guarda cifrada con el llavero del sistema: Keychain, DPAPI o libsecret).
4. Elige el modelo y pulsa **Probar**.

Arka solo envía datos al proveedor cuando tú lo pides. Los archivos sensibles (`.env`, claves privadas) y los *lockfiles* se excluyen siempre del contexto.

## 🏛 Arquitectura

Arka está escrito **íntegramente en Rust** — [Tauri 2](https://tauri.app) + [Leptos](https://leptos.dev) (WebAssembly) — y se desarrolla con **Spec-Driven Development**: la especificación en [`docs/sdd`](docs/sdd/README.md) manda.

- **DDD** — contextos delimitados: `workspace`, `version-control`, `insights`, `identity`, `assistant`, `settings` (y `forge`, `terminal` en camino).
- **CQRS** — la interfaz solo envía mensajes tipados (`arka-contract`) por IPC; un handler por caso de uso.
- **Hexagonal / SOLID** — cada capa es un crate: el dominio (`arka-core`) no hace E/S; git, `gh`, la IA y el disco son adaptadores (`arka-infra`) detrás de traits.
- **TDD** — dominio y aplicación probados con *fakes*; adaptadores git probados contra repositorios reales; *contract tests* para cada proveedor de IA; tests de arquitectura que impiden romper las capas.

```
UI (Leptos/WASM) ──IPC tipado──▶ Tauri: Bus CQRS ──▶ Handlers ──▶ Puertos ──▶ git · gh · OpenRouter/Claude/OpenAI · disco
```

Más en [Arquitectura](docs/sdd/03-arquitectura.md), [Modelo de dominio](docs/sdd/04-modelo-de-dominio.md) y los [ADRs](docs/adr).

## 🛠 Desarrollo

```bash
git clone https://github.com/josAlba/Arka-git.git
cd Arka-git
rustup target add wasm32-unknown-unknown
cargo install --locked trunk tauri-cli@^2
cargo tauri dev      # app en modo desarrollo
cargo test           # tests unitarios, de integración (git real) y de arquitectura
cargo clippy --workspace --all-targets -- -D warnings
cargo tauri build    # instalador para tu sistema operativo
```

Requisitos: Rust estable y git. En Linux, además, las dependencias de WebKitGTK de Tauri (`libwebkit2gtk-4.1-dev`…). Las ramas siguen GitFlow ligero: `feature/*` → `develop` → `main` (ambas protegidas).

## 🤝 Contribuir

¡Las contribuciones son bienvenidas! Lee [CONTRIBUTING.md](CONTRIBUTING.md): cada cambio parte de una spec (`F-XX`), se implementa con TDD y pasa la CI en Windows, macOS y Linux. Las issues con la etiqueta `good first issue` son un buen punto de partida.

## 📄 Licencia

Arka Git es software libre: puedes redistribuirlo y/o modificarlo bajo los términos de la
[Licencia Pública General de GNU versión 3](LICENSE) (o, a tu elección, cualquier versión posterior) publicada por la
Free Software Foundation. Cualquier obra derivada que se distribuya debe publicarse también bajo GPL-3.0.

Copyright © 2026 Arka Git contributors

---

## 🌍 English

**Arka Git** is a free, cross-platform desktop git client focused on making every git action **visual and guided**:
a colourful commit graph that shows what is local vs. pushed, GitHub-style activity heatmaps, step-by-step wizards
for anything risky, identity profiles per repository, and an AI assistant (**OpenRouter**, Claude or OpenAI) that writes
your commit title and description. Built in Rust (Tauri 2 + Leptos) following DDD, CQRS, SOLID and TDD. Licensed under the GNU GPL v3 (or later).
Download it from [Releases](https://github.com/josAlba/Arka-git/releases); the UI is currently in Spanish (English is on the roadmap).
