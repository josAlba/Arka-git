# 05 · UX / UI

## Principios
1. **Ver antes de hacer** — toda acción muestra su efecto previsto (commits que entran, archivos afectados, comando git equivalente).
2. **Un paso, una decisión** — los wizards tienen 2–5 pasos con barra de progreso, "Atrás" siempre disponible y resumen final.
3. **Errores que enseñan** — cada error dice *qué pasó*, *por qué* y *cómo arreglarlo* (con botón si es posible).
4. **Color con significado** — ramas/carriles y worktrees tienen color estable; verde = añadido, rojo = borrado, ámbar = modificado/conflicto.
5. **Teclado primero** — paleta de comandos `Ctrl/Cmd+K` con todas las acciones.

## Mapa de pantallas
```
Proyectos (inicio) ─┬─ Tarjetas / lista, grupos, filtros, escanear
                    └─ Wizards: Abrir · Inicializar · Clonar
Repositorio (pestaña)
 ├─ Barra de worktrees (sub-pestañas de color)              [F-16]
 ├─ Barra lateral: Ramas locales · Remotas · Tags · Stashes · Worktrees · PRs · Issues
 ├─ Centro (vistas): Grafo [F-02] · Cambios [F-04] · Actividad [F-03] · PRs [F-13] · Issues [F-13] · Salud [F-17]
 ├─ Panel derecho: Detalle de commit / formulario de commit / detalle de PR
 └─ Panel inferior: Terminales por worktree [F-18] · Auditoría de comandos [F-15]
Ajustes: General · Git · IA · GitHub · Terminal · Apariencia
```

## Sistema de diseño
- **Tema oscuro** por defecto (claro disponible). Tokens CSS (`--bg-0..3`, `--fg-0..2`, `--accent`, `--ok`, `--warn`, `--danger`).
- **Paleta de carriles/worktrees** (8): `#7aa2f7 #9ece6a #e0af68 #f7768e #bb9af7 #2ac3de #ff9e64 #73daca`.
  F-16.6 expone el índice en `WorktreeDto.color` (0–7) y el helper `worktree_color(index)`; las terminales de
  F-18 deben usar el mismo color de su worktree para pestañas, borde e indicadores.
- **Heatmap** (5 niveles) en verde: `#161b22 #0e4429 #006d32 #26a641 #39d353` (oscuro).
- Tipografía: la del sistema (`system-ui`: SF Pro, Segoe UI, Ubuntu) para sentirse nativa, monoespaciada para hashes/diffs (`JetBrains Mono`, `ui-monospace`).
- Espaciado en múltiplos de 4 px; radio 8 px; sombras sutiles; animaciones ≤ 150 ms y respetando `prefers-reduced-motion`.

## Componentes base
`Button` (primary/secondary/danger/ghost) · `Wizard` + `WizardStep` · `Field` (label, ayuda, error inline) ·
`TextInput` · `Select` · `Toggle` · `Chip` · `Badge` · `Tabs` · `Dialog` · `Toast` · `EmptyState` · `Spinner` ·
`Avatar` · `DiffView` · `CommitGraph` · `ActivityHeatmap` · `ProjectCard` · `TerminalPanel`.

## Patrón Wizard
```
┌ Crear worktree ─────────────────────────────── ① Rama ─ ② Carpeta ─ ③ Resumen ┐
│  ¿En qué rama quieres trabajar?                                               │
│  ( ) Rama existente  [ develop            ▾]                                  │
│  (•) Rama nueva      [ feature/login       ]  desde [ main ▾]                 │
│      ✓ Nombre válido                                                          │
│                                                                               │
│  Comando equivalente:  git worktree add -b feature/login ../app.worktrees/…   │
│                                              [Cancelar]   [Atrás] [Siguiente →]│
└───────────────────────────────────────────────────────────────────────────────┘
```
- Validación en vivo con el mismo VO de dominio (resultado vía query `validate.*`) → una sola fuente de verdad.
- Paso "Resumen" con lista de efectos y el **comando equivalente** (aprendizaje).
- Acciones destructivas: botón rojo + escribir el nombre para confirmar cuando la pérdida no es recuperable.

## Accesibilidad
- Contraste AA; foco visible; todos los controles con `aria-label`; el grafo expone una lista accesible equivalente.
- Navegación: `↑/↓` filas del grafo, `Enter` detalle, `Space` stage/unstage, `Ctrl/Cmd+Enter` commit.

## i18n
- Diccionarios `es` y `en` en `src/renderer/i18n/`; claves por pantalla (`graph.filters.author`).
