# Contribuir a Arka Git

Gracias por tu interés. Arka sigue **Spec-Driven Development** y **TDD**; estas reglas mantienen el proyecto sano.

## Flujo
1. **Busca o abre una issue.** Si es una funcionalidad nueva, debe existir (o proponerse) su spec `F-XX` en
   [`docs/sdd/02-especificacion-funcional.md`](docs/sdd/02-especificacion-funcional.md) con criterios de aceptación.
2. **Rama** desde `develop`: `feature/<issue>-<slug>` o `fix/<issue>-<slug>`.
3. **TDD**: escribe el test que falla (cita el ID: `describe('F-04.5 …')`), hazlo pasar con el mínimo código y refactoriza.
4. **Commits** con [Conventional Commits](https://www.conventionalcommits.org/): `feat(graph): …`, `fix(ai): …`.
5. **PR a `develop`** usando la plantilla. La CI (Windows, macOS y Linux) debe pasar.

## Reglas de arquitectura (se comprueban en CI)
- El **dominio** (`src/core/*/domain`) es TypeScript puro: sin Node, Electron, React ni infraestructura.
- La **aplicación** depende de puertos, nunca de adaptadores. Solo `src/main/container.ts` instancia adaptadores.
- **Commands** devuelven `Result<void|id>`; **queries** devuelven DTOs y no tienen efectos.
- El **renderer** solo importa `@shared/contract`.
- Procesos externos con `execFile`/`spawn` y argumentos en array. Nunca `shell: true`.
- Acciones destructivas en la UI → asistente con resumen y confirmación.

## Comandos útiles
```bash
npm run test:watch   # TDD
npm run lint && npm run typecheck && npm test
npm run dev
```

## Agentes de IA
Si usas Claude Code, el repo incluye agentes en `.claude/agents/` (arquitecto de dominio, implementador TDD,
infraestructura git, UI, IA, releases, revisor y documentación) y un `CLAUDE.md` con las reglas.

## Licencia de las contribuciones
Arka Git se distribuye bajo **GPL-3.0-or-later**. Al enviar una contribución aceptas que se publique bajo esa misma licencia.

## Código de conducta
Al participar aceptas el [Código de conducta](CODE_OF_CONDUCT.md).
