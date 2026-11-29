# ADR-0005 · GitHub mediante `gh` CLI

- **Estado**: Aceptado · **Fecha**: 2026-11-29

## Decisión
Integración con GitHub (PRs, issues, repos) mediante `gh` con `--json`, envuelto en el adaptador `GhCliForge`
(capa anticorrupción) que traduce a read models de dominio.

## Consecuencias
- (+) Sin OAuth propio ni almacenamiento de tokens; reutiliza `gh auth login` (SSO, 2FA, GHES).
- (+) Puerto `ForgeGateway` permite añadir GitLab (`glab`) más adelante.
- (−) Dependencia opcional: si no está, las vistas de GitHub muestran guía de instalación.
