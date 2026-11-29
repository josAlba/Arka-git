# Arka Git — guía para agentes

Cliente git de escritorio muy visual (Electron + React + TypeScript) con DDD, CQRS, SOLID y TDD.

## Fuente de verdad
- **Spec-Driven Development**: `docs/sdd/` manda. Empieza por `docs/sdd/README.md`.
- Toda feature tiene ID `F-XX` en `docs/sdd/02-especificacion-funcional.md`; tests e issues lo citan.
- Decisiones técnicas en `docs/adr/`.

## Comandos
```bash
npm install            # dependencias (recompila node-pty para Electron)
npm run dev            # app en modo desarrollo
npm test               # unit + integración (requiere git)
npm run test:watch     # TDD
npm run lint && npm run typecheck
npm run build          # bundle (out/)
npm run dist           # instaladores del SO actual (release/)
```

## Mapa del código
- `src/core/<contexto>/{domain,application,infrastructure}` — contextos: `workspace`, `version-control`, `insights`, `assistant`, `forge`, `settings`, `terminal`.
- `src/core/shared` — Result, DomainError, buses CQRS, GitRunner.
- `src/shared/contract.ts` — CommandMap/QueryMap/DTOs: **único** import permitido desde el renderer.
- `src/main` — composition root (`container.ts`), router IPC, ventana.
- `src/preload` — `window.arka` (query/command/stream/terminal).
- `src/renderer` — React.

## Reglas
1. TDD: test rojo → verde → refactor. Sin código de producción sin test.
2. El dominio no importa Node/Electron/React ni infraestructura (lo comprueba `tests/architecture`).
3. Commands devuelven `Result<void|id>`; queries devuelven DTOs y no mutan.
4. Procesos externos solo con `execFile` y args en array. Nunca `shell: true`.
5. Claves de IA solo en `SecretStore` (safeStorage). Nunca en logs ni en el renderer.
6. Acciones destructivas en UI = wizard con resumen y confirmación.
7. Conventional Commits. Ramas `feature/<issue>-<slug>` desde `develop`.
8. **No hacer push ni ejecutar `scripts/github/*` sin confirmación explícita del usuario.**

## Agentes del proyecto (`.claude/agents/`)
`domain-architect` · `tdd-implementer` · `git-infrastructure` · `ui-designer` · `ai-integration` · `release-engineer` · `reviewer` · `docs-writer`.
Flujo típico: domain-architect → tdd-implementer / git-infrastructure / ai-integration → ui-designer → reviewer → docs-writer.
