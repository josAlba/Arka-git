# 10 · Roadmap por oleadas

Cada oleada es un *milestone* de GitHub y termina en una release. Se empieza por un **MVP** pequeño y usable; las
siguientes oleadas añaden capacidad sin romper lo anterior. El detalle de issues está en
[`.github/backlog/issues.json`](../../.github/backlog/issues.json).

| Oleada | Versión | Objetivo | Specs |
|--------|---------|----------|-------|
| **0 · Fundaciones** | 0.0.x | SDD, agentes, scaffold, shared kernel, contrato IPC, CI y pipeline de release | — |
| **1 · MVP** | 0.1.0 | *Abrir, ver, commitear y subir*: proyectos, abrir/init/clonar, grafo + filtros + local/remoto, heatmap, staging y commit, ramas básicas, fetch/pull/push, IA OpenRouter (título y descripción del commit), perfiles de identidad | F-01.1/2/4/5, F-02, F-03, F-04.1/2/4/5, F-05, F-08, F-12.1/2, F-14, F-19.1, F-20.1/2/4 |
| **2 · Worktrees y terminales** | 0.2.0 | Worktrees como pestañas de color, terminales por worktree, optimizar repo, grupos y escaneo de proyectos, reglas automáticas de perfil | F-16, F-17.1, F-18, F-19.2–7, F-20.3/5/6, F-01.6 |
| **3 · Git completo** | 0.3.0 | Merge/rebase/cherry-pick/revert/reset con wizards, conflictos con IA, staging por hunk, stash, tags, remotos | F-04.2/3, F-06, F-07, F-08, F-09, F-10 |
| **4 · GitHub e IA+** | 0.4.0 | `gh`: PRs, issues, crear/clonar repos de GitHub; chat con IA y prompts; Claude y OpenAI | F-01.3, F-12.3–10, F-13 |
| **5 · Pulido** | 0.5.0 | Blame/historial, auditoría de comandos, salud del repo, paleta de comandos y atajos, i18n, accesibilidad, E2E | F-11, F-15, F-17.2–4, F-53 |
| **6 · 1.0** | 1.0.0 | Firma/notarización, auto-update, rendimiento con 50k commits, documentación de usuario | NFR-* |

## Criterio de salida del MVP
Un usuario nuevo abre o clona un repositorio, ve el grafo con lo local y lo subido, hace stage, genera el título y
la descripción del commit con IA (OpenRouter), commitea con el perfil correcto y hace push — sin abrir una terminal —
usando un instalador oficial de Windows, macOS o Linux.
