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
- Matriz `ubuntu-latest`, `macos-latest`, `windows-latest` · Node 24 LTS.
- Pasos: `npm ci` → `lint` → `typecheck` → `test:coverage` → `build`.
- Sube cobertura como artefacto.

### `release.yml` (tag `v*.*.*`)
- Matriz por SO con `electron-builder --publish always`:
  - **Windows**: NSIS `.exe` (x64, arm64) + portable.
  - **macOS**: `.dmg` y `.zip` (x64 + arm64). Firma y notarización si existen los secretos `CSC_LINK`, `CSC_KEY_PASSWORD`, `APPLE_ID`, `APPLE_APP_SPECIFIC_PASSWORD`, `APPLE_TEAM_ID`; si no, build sin firmar (documentado).
  - **Linux**: `AppImage`, `.deb`, `.rpm`, `.tar.gz`.
- Publica en un **draft release** con notas generadas; el mantenedor lo publica.
- `latest*.yml` para auto-update (`electron-updater`).

### Otros
- `labels.yml` sincroniza labels desde `.github/labels.yml`.
- Dependabot semanal para npm y Actions.
- CodeQL para JavaScript/TypeScript.

## Versionado
- SemVer + Conventional Commits. `npm version <x.y.z>` en `release/*` actualiza `package.json` y crea el tag.
- `CHANGELOG.md` siguiendo *Keep a Changelog*.

## Puesta en marcha en GitHub (cuando se decida publicar)
`node scripts/github/bootstrap.mjs` (idempotente; **por defecto simula**, `--apply` ejecuta) hace, en orden:
1. `gh repo create` (público) y push de `main` y `develop`.
2. Sincroniza labels y milestones.
3. Crea las issues de `.github/backlog/issues.json`.
4. Aplica la protección de `main` y `develop` (API `branches/{b}/protection`).
5. Activa *auto-delete head branches*, Discussions y topics.

> `main` exige 1 aprobación; `enforce_admins` está desactivado para que el mantenedor único pueda fusionar sus propias PRs de release. Endurécelo cuando haya más mantenedores.
