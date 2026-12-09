# 09 · CI/CD y releases

## Modelo de ramas (GitFlow ligero)
| Rama | Propósito | Protección |
|------|-----------|------------|
| `main` | Código publicado; cada merge = release | PR obligatoria, 1 aprobación, CI verde, historial lineal, sin force push ni borrado |
| `develop` | Integración continua | PR obligatoria, CI verde, sin force push ni borrado |
| `feature/<issue>-<slug>` | Trabajo de una issue | — |
| `fix/<issue>-<slug>` | Corrección | — |
| `release/x.y.z` | Estabilización previa a `main` | — |
| `hotfix/x.y.z` | Urgente desde `main` | — |

Flujo: `feature/*` → PR a `develop` → `release/x.y.z` → PR a `main` → tag `vX.Y.Z` → workflow de release → merge back a `develop`.

## Pipelines (GitHub Actions)
### `ci.yml` (push y PR a `main`/`develop`)
- Matriz `ubuntu-latest`, `macos-latest`, `windows-latest` con Rust estable.
- Pasos: `cargo fmt --check` → `trunk build` (UI WASM) → `cargo clippy -D warnings` (nativo y WASM) → `cargo test`.

### `release.yml` (tag `v*.*.*`)
- `cargo tauri build --target <triple>` en: macOS arm64 y x64 (los dos en un único runner Apple Silicon, x64 en
  cruzado), Windows x64 y arm64, Linux x64 y arm64.
- Renombra los artefactos a `Arka-Git-<versión>-<so>-<arch>.<ext>` y los sube a un **draft release**.
- Firma (#55) y updater (#56) se activan solos cuando existen sus secretos (ADR-0011,
  [guía](../release/firma-y-actualizaciones.md)):
  - macOS: Developer ID + notarización (app y DMG) con `APPLE_*`; sin ellos, firma ad-hoc.
  - Windows: `.pfx` (`WINDOWS_CERTIFICATE*`) o Azure Trusted Signing (`AZURE_*`); sin ellos, sin firmar.
  - Updater: con `TAURI_SIGNING_PRIVATE_KEY` y la clave pública se suben `.app.tar.gz`/`.sig` y el job
    `updater-manifest` publica `latest.json`; sin ellos no hay manifiesto y la app dice «no configurado» (F-33).

### `installer-smoke.yml` (al publicar una release o manual)
- Descarga los instaladores publicados, los instala como un usuario (NSIS silencioso, DMG, `.deb`), arranca la app en
  **modo smoke** (`ARKA_SMOKE_DIR`): recorre 7 pantallas, comprueba el DOM de cada una, captura la pantalla y falla si
  alguna comprobación no se cumple.

### Otros
- Dependabot semanal para `cargo` y GitHub Actions (contra `develop`).
- CodeQL para Rust.

## Versionado
- SemVer + Conventional Commits. La versión vive en `[workspace.package]` del `Cargo.toml` raíz (Tauri la lee de ahí).
- `CHANGELOG.md` siguiendo *Keep a Changelog*.

## Puesta en marcha en GitHub (cuando se decida publicar)
`node scripts/github/bootstrap.mjs` (idempotente; **por defecto simula**, `--apply` ejecuta) hace, en orden:
1. `gh repo create` (público) y push de `main` y `develop`.
2. Sincroniza labels y milestones.
3. Crea las issues de `.github/backlog/issues.json`.
4. Aplica la protección de `main` y `develop` (API `branches/{b}/protection`).
5. Activa *auto-delete head branches*, Discussions y topics.

> `main` exige 1 aprobación; `enforce_admins` está desactivado para que el mantenedor único pueda fusionar sus propias PRs de release. Endurécelo cuando haya más mantenedores.
