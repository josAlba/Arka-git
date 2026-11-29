# Arka Git — Software Design Document (SDD)

> Spec-Driven Development: **la especificación manda**. Ninguna línea de código de producción se escribe sin una
> especificación aprobada y un test que falle primero (TDD).

Este directorio es la fuente de verdad del producto. Se lee en orden:

| # | Documento | Contenido |
|---|-----------|-----------|
| 00 | [Constitución](00-constitucion.md) | Principios no negociables: DDD, CQRS, SOLID, TDD, UX visual |
| 01 | [Visión y alcance](01-vision-y-alcance.md) | Problema, usuarios, objetivos, fuera de alcance |
| 02 | [Especificación funcional](02-especificacion-funcional.md) | Features, historias de usuario y criterios de aceptación (Gherkin) |
| 03 | [Arquitectura](03-arquitectura.md) | Capas, bounded contexts, buses CQRS, puertos y adaptadores, IPC |
| 04 | [Modelo de dominio](04-modelo-de-dominio.md) | Agregados, entidades, value objects, eventos y lenguaje ubicuo |
| 05 | [UX / UI](05-ux-ui.md) | Sistema de diseño, pantallas, wizards paso a paso, accesibilidad |
| 06 | [Integración IA](06-integracion-ia.md) | OpenRouter, Claude y OpenAI: proveedores, prompts, seguridad de claves |
| 07 | [Integración GitHub (`gh`)](07-integracion-github.md) | PRs, issues y checks mediante GitHub CLI |
| 08 | [Estrategia de testing](08-estrategia-testing.md) | TDD, pirámide de tests, cobertura, dobles de prueba |
| 09 | [CI/CD y releases](09-ci-cd-releases.md) | GitFlow, ramas protegidas, pipelines, empaquetado Win/macOS/Linux |
| 10 | [Roadmap](10-roadmap.md) | Hitos, épicas y su correspondencia con issues |
| — | [ADRs](../adr/) | Decisiones de arquitectura registradas |

## Flujo SDD

```
Idea ─▶ Spec (02) ─▶ Diseño (03/04/05) ─▶ ADR si hay decisión ─▶ Issue ─▶ Test rojo ─▶ Verde ─▶ Refactor ─▶ PR ─▶ develop
```

1. Toda feature nueva entra como sección en `02-especificacion-funcional.md` con ID (`F-XX`) y criterios de aceptación.
2. Si implica una decisión técnica relevante se crea un ADR en `docs/adr/`.
3. Se crea el issue (ver `.github/backlog/issues.json`) referenciando el ID de la spec.
4. La implementación sigue TDD estricto (ver [08](08-estrategia-testing.md)).
5. El PR enlaza spec + issue y debe pasar CI.
