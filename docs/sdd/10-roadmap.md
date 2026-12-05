# 10 · Roadmap por oleadas

Cada oleada es un *milestone* de GitHub y termina en una release. Se empieza por un **MVP** pequeño y usable; las
siguientes oleadas añaden capacidad sin romper lo anterior. El detalle de issues está en
[`.github/backlog/issues.json`](../../.github/backlog/issues.json).

| Oleada | Versión | Objetivo | Specs |
|--------|---------|----------|-------|
| **0 · Fundaciones** | 0.0.x | SDD, agentes, scaffold, shared kernel, contrato IPC, CI y pipeline de release | — |
| **1 · MVP** | 0.1.0 | *Abrir, ver, commitear y subir*: proyectos, abrir/init/clonar, grafo + filtros + local/remoto, heatmap, staging y commit, ramas básicas, fetch/pull/push, IA OpenRouter (título y descripción del commit), perfiles de identidad | F-01.1/2/4/5, F-02, F-03, F-04.1/2/4/5, F-05, F-08, F-12.1/2, F-14, F-19.1, F-20.1/2/4 |
| **2 · Rust y rediseño** | 0.2.0 | Migración completa a Tauri 2 + Leptos e instaladores; rediseño visual e identidad | ADR-0008, F-14, F-20.1/2/4 |
| **3 · Worktrees y Git completo** | 0.3.0 | Worktrees, terminales, optimizar, merge/rebase/conflictos, staging por hunk, stash, tags y remotos | F-04.2/3, F-06–F-10, F-16, F-17.1, F-18 |
| **4 · GitHub e IA+** | 0.4.0 | Proyectos, identidad 2.0, `gh` (PRs/issues/notificaciones/repos) e IA (commit/PR/chat/conflictos) | F-01.3, F-12.3–10, F-13, F-19.2–7, F-20.3/5/6 |
| **5 · Pulido y estabilización** | 0.4.x | Blame, auditoría, salud, paleta, i18n, accesibilidad, E2E y rendimiento 50k | F-11, F-15, F-17.2–4, F-53, NFR-2/4/5 |
| **6 · Contexto del repositorio (v0.5.0)** | 0.5.0 | Índice local en SQLite y MCP: extractor Rust, índice por repositorio, `repo_map`, `get_context`, servidor MCP loopback, decisiones, redacción y banco de evaluación | F-21 (F-21.1–21.32), ADR-0009 |
| **7 · 1.0** | 1.0.0 | Firma/notarización, auto-update firmado y documentación de usuario | NFR-* |

La oleada 6 se corresponde con el milestone de GitHub **«Contexto del repositorio para asistentes»** y con la épica
[#130](https://github.com/josAlba/Arka-git/issues/130). La especificación vive en
[F-21](02-especificacion-funcional.md#f-21--índice-de-contexto-del-repositorio-para-asistentes-mcp--p1) y las
decisiones en [ADR-0009](../adr/0009-indice-de-contexto-sqlite-y-mcp.md).

## Criterio de salida del MVP
Un usuario nuevo abre o clona un repositorio, ve el grafo con lo local y lo subido, hace stage, genera el título y
la descripción del commit con IA (OpenRouter), commitea con el perfil correcto y hace push — sin abrir una terminal —
usando un instalador oficial de Windows, macOS o Linux.
