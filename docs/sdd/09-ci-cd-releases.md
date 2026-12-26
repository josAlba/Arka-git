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
- En Linux, además, los tests de los scripts (`scripts/release/tests`, `scripts/tests`).

### `release.yml` (tag `v*.*.*` o manual)
Se sube la release completa o no se sube nada:
1. **Versión y borrador**: el tag tiene que coincidir con `Cargo.toml` (si no, el updater rechazaría la firma) y la
   versión no puede estar ya publicada. Crea o reutiliza el **draft release**.
2. **Compilación**, sin permiso de escritura: cada job deja sus archivos como artefactos del workflow.
3. **Smoke** de los instaladores recién compilados (`installer-smoke.yml`) y **CI verde del commit** (`ci.yml` y
   `e2e.yml`; se espera a que terminen).
4. **Subir al borrador**: comprueba que están todos los archivos, genera `latest.json` y lo sube todo de una vez.

- `cargo tauri build --target <triple>` en: macOS arm64 y x64 (los dos en un único runner Apple Silicon, x64 en
  cruzado), Windows x64 y arm64, Linux x64 y arm64.
- Renombra los artefactos a `Arka-Git-<versión>-<so>-<arch>.<ext>`.
- Firma (#55) y updater (#56) se activan solos cuando existen sus secretos (ADR-0011,
  [guía](../release/firma-y-actualizaciones.md)):
  - macOS: Developer ID + notarización (app y DMG) con `APPLE_*`; sin ellos, firma ad-hoc.
  - Windows: `.pfx` (`WINDOWS_CERTIFICATE*`) o Azure Trusted Signing (`AZURE_*`); sin ellos, sin firmar.
  - Updater: con `TAURI_SIGNING_PRIVATE_KEY` y la clave pública se suben `.app.tar.gz`/`.sig` y
    `latest.json`, y la falta de una sola firma es un error; sin ellos no hay manifiesto y la app dice «no configurado» (F-34).

### `installer-smoke.yml` (desde `release.yml`, al publicar una release o manual)
- Toma los instaladores recién compilados (o los publicados), los instala como un usuario (NSIS silencioso, DMG, `.deb`), arranca la app en
  **modo smoke** (`ARKA_SMOKE_DIR`): recorre las pantallas principales, comprueba el DOM de cada una, captura la pantalla y falla si
  alguna comprobación no se cumple.

### Otros
- Dependabot semanal para `cargo` y GitHub Actions (contra `develop`).
- CodeQL para Rust.
- Las acciones se fijan por SHA con la versión en un comentario (lo comprueba `test_workflows.py`).

## Versionado
- SemVer + Conventional Commits. La versión vive en `[workspace.package]` del `Cargo.toml` raíz (Tauri la lee de ahí).
- `CHANGELOG.md` siguiendo *Keep a Changelog*.

## Ajustes de GitHub
La protección de `main` y `develop`, *auto-delete head branches*, Discussions y los topics se configuran a mano en el
repositorio. Las labels se sincronizan desde `.github/labels.yml` (workflow `labels.yml`).

> `main` exige 1 aprobación; `enforce_admins` está desactivado para que el mantenedor único pueda fusionar sus propias PRs de release. Endurécelo cuando haya más mantenedores.
