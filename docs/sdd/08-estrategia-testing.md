# 08 · Estrategia de testing (TDD)

## Ciclo
1. **Red** — escribe el test a partir del criterio de aceptación (`F-XX.Y`). Ejecuta y comprueba que falla por la razón correcta.
2. **Green** — el mínimo código que lo hace pasar.
3. **Refactor** — limpia con los tests en verde. Commit.

## Pirámide
| Nivel | Qué | Herramienta | Dónde |
|-------|-----|-------------|-------|
| Unitario dominio | VOs, agregados, servicios (GraphLayout, ActivityCalendar…) | Vitest | `src/core/**/domain/*.test.ts` |
| Unitario aplicación | Handlers con puertos *fake* in-memory | Vitest | `src/core/**/application/*.test.ts` |
| Parsers / ACL | Salida real de git/gh capturada en fixtures | Vitest | `src/core/**/infrastructure/*.test.ts` |
| Contract tests | Cada adaptador cumple su puerto | Vitest | `src/core/**/infrastructure/*.contract.ts` |
| Integración | Adaptadores git contra repos reales temporales | Vitest + git | `tests/integration/` |
| Arquitectura | Reglas de dependencia entre capas | Vitest (análisis de imports) | `tests/architecture/` |
| UI | Componentes y wizards | Vitest + Testing Library + jsdom | `src/renderer/**/*.test.tsx` |
| E2E (P1) | Flujos críticos en la app empaquetada | Playwright for Electron | `tests/e2e/` |

## Reglas
- Dominio y aplicación: sin mocks de librerías; se usan **fakes** que implementan los puertos.
- Ningún test unitario lanza procesos ni toca red. Los de integración usan `mkdtemp` y se limpian.
- Nombres: `describe('F-16.2 Crear worktree')` → `it('falla si la rama ya está en otro worktree')`.
- Cobertura mínima (CI falla si baja): dominio+aplicación 90 %, global 80 %.
- Tests deterministas: reloj inyectado (`Clock`), sin `Date.now()` directo en dominio.

## Comandos
```bash
npm test               # unit + integración
npm run test:watch     # modo TDD
npm run test:coverage  # con umbrales
```
