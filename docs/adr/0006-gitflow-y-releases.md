# ADR-0006 · GitFlow ligero y releases por tag

- **Estado**: Aceptado · **Fecha**: 2026-11-29

## Decisión
Ramas `main` (producción) y `develop` (integración), ambas protegidas. Releases disparadas por tags `vX.Y.Z` que
construyen en GitHub Actions instaladores para Windows (NSIS), macOS (dmg/zip, x64+arm64) y Linux (AppImage/deb/rpm)
y los publican en un draft release.

## Consecuencias
- (+) Historial claro y releases reproducibles.
- (−) Sin certificados, macOS y Windows mostrarán avisos de editor no verificado (documentado en README).
