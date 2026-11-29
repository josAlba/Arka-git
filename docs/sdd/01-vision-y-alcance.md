# 01 · Visión y alcance

## Visión
**Arka Git** es un cliente git de escritorio, libre y multiplataforma, que convierte cada operación de git en algo
**visible, guiado y comprensible**. Al estilo de los clientes gráficos modernos, pero con dos señas propias:

1. **Todo paso a paso**: cada acción compleja es un asistente con pasos claros, previsualización y confirmación.
2. **IA integrada y abierta**: conecta OpenRouter (prioritario), Claude u OpenAI para redactar commits, explicar
   diffs, resolver conflictos y describir PRs.

## Problema
- La CLI de git es potente pero opaca: los usuarios no ven el efecto de un `rebase`, `reset` o `cherry-pick` antes de ejecutarlo.
- Los clientes gráficos existentes son de pago, cerrados o abruman con opciones.
- Las integraciones de IA existentes se atan a un único proveedor.

## Usuarios objetivo
| Persona | Necesidad |
|---------|-----------|
| **Aprendiz** (estudiante, junior) | Entender qué hace git, sin miedo a romper nada |
| **Dev diario** | Velocidad: staging por líneas, grafo claro, atajos, PRs sin salir de la app |
| **Mantenedor OSS** | Revisar PRs/issues, ver actividad del repo, releases |

## Objetivos (v1.0)
- O1. Gestionar múltiples repositorios (abrir, clonar, inicializar, recientes, favoritos).
- O1b. Vista de proyectos: tarjetas con estado de cada repo, grupos, filtros, acciones rápidas y escaneo de carpetas.
- O1c. Perfiles de identidad (nombre/email/firma) por repo, con reglas automáticas y cambio rápido.
- O2. Grafo de commits visual con filtros (autor/email, mensaje, rama, fecha, ruta, hash).
- O3. Mapa de actividad estilo "cuadraditos" (contribution calendar) por repo y por autor.
- O4. Cubrir todas las acciones git habituales (ver [02](02-especificacion-funcional.md)): staging, commit, ramas,
      merge, rebase, cherry-pick, revert, reset, stash, tags, remotes, fetch/pull/push, conflictos, blame, historial de archivo.
- O5. Asistentes paso a paso para toda acción destructiva o compleja.
- O6. IA multi-proveedor: OpenRouter (obligatorio), Anthropic Claude, OpenAI. Chat con contexto del repo, biblioteca de prompts y resolución de conflictos asistida.
- O7. Integración GitHub vía `gh`: crear PR, listar/ver PRs abiertas, issues, checks.
- O8. Worktrees gestionados como pestañas (crear, cambiar, eliminar, bloquear, limpiar).
- O8b. Terminales integradas por worktree (pestañas) y apertura en la terminal del sistema.
- O9. Mantenimiento con un clic: optimizar (gc/repack), salud e integridad del repo.
- O10. Releases firmables para Windows, macOS y Linux publicadas en GitHub Releases.

## Fuera de alcance (v1.0)
- Implementación propia del protocolo git (se usa el binario `git` del sistema).
- GitLab/Bitbucket (la arquitectura `ForgeProvider` lo permite en el futuro).
- Edición de código tipo IDE (solo visor de diffs y resolución de conflictos).
- Sincronización en la nube de ajustes.

## Métricas de éxito
- Un usuario nuevo hace su primer commit + push en < 2 minutos sin documentación.
- 0 operaciones destructivas sin confirmación.
- Grafo fluido (60 fps) con 50 000 commits (virtualización).

## Requisitos no funcionales
| ID | Requisito |
|----|-----------|
| NFR-1 | Arranque < 2 s en hardware medio |
| NFR-2 | Grafo de 10 000 commits cargado < 1 s (paginación + virtualización) |
| NFR-3 | Funciona offline salvo IA, fetch/push y `gh` |
| NFR-4 | i18n: español e inglés desde v1.0 |
| NFR-5 | Accesible: navegación por teclado, contraste AA, roles ARIA |
| NFR-6 | Requiere `git ≥ 2.30`; `gh` opcional (se detecta y se guía su instalación/login) |
