// Fuente del backlog: genera .github/backlog/issues.json (milestones = oleadas del roadmap).
import { writeFileSync } from 'node:fs';

const M = {
  0: { title: 'Oleada 0 · Fundaciones', description: 'SDD, agentes, scaffold, kernel CQRS, CI y pipeline de release (v0.0.x)' },
  1: { title: 'Oleada 1 · MVP (v0.1.0)', description: 'Abrir, ver, commitear y subir. Ver docs/sdd/10-roadmap.md' },
  2: { title: 'Oleada 2 · Worktrees y terminales (v0.2.0)', description: 'Worktrees como pestañas de color, terminales, optimizar, proyectos avanzados' },
  3: { title: 'Oleada 3 · Git completo (v0.3.0)', description: 'Merge/rebase/cherry-pick/reset con wizards, conflictos con IA, stash, tags' },
  4: { title: 'Oleada 4 · GitHub e IA+ (v0.4.0)', description: 'PRs e issues vía gh, chat con IA, prompts, Claude y OpenAI' },
  5: { title: 'Oleada 5 · Pulido (v0.5.0)', description: 'Blame, auditoría, salud del repo, i18n, accesibilidad, E2E' },
  6: { title: 'Oleada 6 · 1.0.0', description: 'Firma, auto-update, rendimiento, documentación' },
};

const i = (wave, title, labels, spec, body, done = false) => ({ wave, title, labels, spec, body, done });
const issues = [
  // Oleada 0
  i(0, 'Especificación SDD, ADRs y constitución', ['type: docs', 'area: architecture', 'priority: P0'], '—', 'docs/sdd/* y docs/adr/*.', true),
  i(0, 'Agentes del proyecto y CLAUDE.md', ['type: chore', 'priority: P0'], '—', '.claude/agents/* con roles: domain-architect, tdd-implementer, git-infrastructure, ui-designer, ai-integration, release-engineer, reviewer, docs-writer.', true),
  i(0, 'Shared kernel: Result, DomainError y buses CQRS en memoria', ['type: feature', 'area: architecture', 'priority: P0'], 'ADR-0003', 'InMemoryBus con middlewares, StreamSink y contexto cancelable.', true),
  i(0, 'Contrato IPC tipado, preload seguro y router con validación de remitente', ['type: feature', 'area: architecture', 'area: security', 'priority: P0'], 'ADR-0003', 'contextIsolation, sandbox, CSP, streaming por IPC.', true),
  i(0, 'Tests de arquitectura (reglas de capas)', ['type: test', 'area: architecture', 'priority: P0'], 'Constitución III/V', 'tests/architecture/layers.test.ts', true),
  i(0, 'CI en Windows, macOS y Linux', ['type: chore', 'area: ci', 'priority: P0'], 'docs/sdd/09', 'lint, typecheck, test:coverage, build.', true),
  i(0, 'Pipeline de release por tag (NSIS, DMG, AppImage/deb/rpm)', ['type: chore', 'area: ci', 'priority: P0', 'os: windows', 'os: macos', 'os: linux'], 'ADR-0006', 'electron-builder + draft release.', true),
  // Oleada 1
  i(1, 'F-01.1 Abrir repositorio local', ['type: feature', 'area: workspace', 'priority: P0'], 'F-01.1', 'Abrir carpeta; si no es repo, ofrecer inicializar.', true),
  i(1, 'F-01.2 Wizard para inicializar repositorio', ['type: feature', 'area: workspace', 'area: ui', 'priority: P0'], 'F-01.2', 'Ubicación → Opciones (rama, .gitignore, licencia, README) → Resumen.', true),
  i(1, 'F-01.4 Wizard para clonar por URL con progreso', ['type: feature', 'area: workspace', 'area: ui', 'priority: P0'], 'F-01.4', 'Validación de URL, destino, progreso cancelable.', true),
  i(1, 'F-01.5 Recientes y favoritos', ['type: feature', 'area: workspace', 'priority: P0'], 'F-01.5', 'Máx. 20, favoritos primero.', true),
  i(1, 'F-19.1 Vista de proyectos con tarjetas de estado', ['type: feature', 'area: workspace', 'area: ui', 'priority: P0'], 'F-19.1', 'Rama, cambios, ↑↓, último commit, mini-heatmap.', true),
  i(1, 'F-02.1 Grafo de commits virtualizado con carriles', ['type: feature', 'area: version-control', 'area: ui', 'priority: P0'], 'F-02.1', 'GraphLayout + SVG virtualizado + paginación.', true),
  i(1, 'F-02.2 Filtros del grafo (mensaje, autor/email, rama, fechas, ruta, merges)', ['type: feature', 'area: version-control', 'priority: P0'], 'F-02.2', 'Chips eliminables.', true),
  i(1, 'F-02.3 Detalle de commit y diff por archivo', ['type: feature', 'area: version-control', 'area: ui', 'priority: P0'], 'F-02.3', '', true),
  i(1, 'F-02.4 Local vs. remoto en el grafo', ['type: feature', 'area: version-control', 'priority: P0'], 'F-02.4', '💻/☁️, sin subir, en remoto.', true),
  i(1, 'F-03 Mapa de actividad (cuadraditos) y rachas', ['type: feature', 'area: insights', 'priority: P0'], 'F-03', 'Clic en un día filtra el grafo.', true),
  i(1, 'F-04 Staging por archivo, descartar y formulario de commit', ['type: feature', 'area: version-control', 'priority: P0'], 'F-04.1/2/4/5', '', true),
  i(1, 'F-05 Ramas: crear, cambiar y borrar con wizard', ['type: feature', 'area: version-control', 'priority: P0'], 'F-05', '', true),
  i(1, 'F-08 Fetch, pull, push y publicar rama', ['type: feature', 'area: version-control', 'priority: P0'], 'F-08', '', true),
  i(1, 'F-12.1 Wizard de configuración de IA (OpenRouter)', ['type: feature', 'area: ai', 'priority: P0'], 'F-12.1', 'Clave cifrada con safeStorage; lista de modelos; prueba de conexión.', true),
  i(1, 'F-12.2 IA genera título y descripción del commit', ['type: feature', 'area: ai', 'priority: P0'], 'F-12.2', 'Streaming, Conventional Commits, idioma configurable.', true),
  i(1, 'F-20.1/2/4 Perfiles de identidad y selector rápido', ['type: feature', 'area: identity', 'priority: P0'], 'F-20', '', true),
  i(1, 'F-14 Ajustes mínimos (tema, ruta de git, pull)', ['type: feature', 'area: ui', 'priority: P0'], 'F-14', '', true),
  i(1, 'Probar instaladores v0.1.0 en Windows, macOS y Linux', ['type: test', 'area: ci', 'priority: P0', 'os: windows', 'os: macos', 'os: linux'], 'NFR', 'Smoke manual de cada instalador del draft release antes de publicarlo.'),
  i(1, 'i18n: extraer textos de la UI a diccionarios es/en', ['type: refactor', 'area: ui', 'priority: P1', 'good first issue'], 'NFR-4', 'El MVP está en español; preparar la capa i18n.'),
  // Oleada 2
  i(2, 'F-16 Worktrees como sub-pestañas: crear, cambiar, eliminar, lock, prune', ['type: feature', 'area: worktrees', 'priority: P0', 'epic'], 'F-16', ''),
  i(2, 'F-16.6 Color estable por worktree', ['type: feature', 'area: worktrees', 'area: ui', 'priority: P0'], 'F-16.6', 'Pestaña, terminales, grafo y barra de estado.'),
  i(2, 'F-16.7 Ubicación de worktrees en otro disco con espacio libre visible', ['type: feature', 'area: worktrees', 'priority: P0'], 'F-16.7', 'Detectar unidades desconectadas.'),
  i(2, 'F-18 Terminales integradas por worktree (xterm.js + node-pty)', ['type: feature', 'area: worktrees', 'priority: P0'], 'F-18', 'ADR-0007. Incluye abrir en terminal del sistema.'),
  i(2, 'F-17.1 Botón "Optimizar repositorio" con tamaño antes/después', ['type: feature', 'area: version-control', 'priority: P0'], 'F-17.1', ''),
  i(2, 'F-19.2–19.7 Grupos, filtros, acciones rápidas, fetch de todos y escanear carpeta', ['type: feature', 'area: workspace', 'priority: P1'], 'F-19', ''),
  i(2, 'F-20.3/5/6 Reglas automáticas de perfil y aviso preventivo', ['type: feature', 'area: identity', 'priority: P1'], 'F-20.3', ''),
  // Oleada 3
  i(3, 'F-06 Merge, rebase interactivo visual, cherry-pick, revert y reset con wizards', ['type: feature', 'area: version-control', 'priority: P0', 'epic'], 'F-06', ''),
  i(3, 'F-07 Resolución de conflictos en 3 paneles + resolver con IA', ['type: feature', 'area: version-control', 'area: ai', 'priority: P0'], 'F-07', 'La IA nunca aplica sin confirmación.'),
  i(3, 'F-04.2/3 Staging y descarte por hunk/líneas', ['type: feature', 'area: version-control', 'priority: P1'], 'F-04.2', ''),
  i(3, 'F-09 Stash y F-10 Tags', ['type: feature', 'area: version-control', 'priority: P1'], 'F-09, F-10', ''),
  i(3, 'F-08 Force push con lease (wizard) y gestión de remotos', ['type: feature', 'area: version-control', 'priority: P1'], 'F-08', ''),
  // Oleada 4
  i(4, 'F-13 GitHub vía gh: estado, PRs abiertas con checks, crear PR, checkout de PR', ['type: feature', 'area: github', 'priority: P0', 'epic'], 'F-13', ''),
  i(4, 'F-13.5 Issues: listar, ver, crear y crear rama desde issue', ['type: feature', 'area: github', 'priority: P1'], 'F-13.5', ''),
  i(4, 'F-01.3 Crear repo en GitHub desde el wizard y clonar desde "Mis repos"', ['type: feature', 'area: github', 'area: workspace', 'priority: P1'], 'F-01.3', ''),
  i(4, 'F-12.7–12.10 Chat con IA, biblioteca de prompts e historial', ['type: feature', 'area: ai', 'priority: P0'], 'F-12.7', 'El caso de uso de chat ya existe en aplicación; falta la UI.'),
  i(4, 'F-12.3/4 Explicar commits y generar PRs con IA', ['type: feature', 'area: ai', 'priority: P1'], 'F-12.3', ''),
  i(4, 'Proveedores Claude (Anthropic) y OpenAI en la UI', ['type: feature', 'area: ai', 'priority: P1'], 'ADR-0004', 'Los adaptadores existen y pasan el contract test.'),
  // Oleada 5
  i(5, 'F-11 Historial de archivo y blame', ['type: feature', 'area: version-control', 'priority: P1'], 'F-11', ''),
  i(5, 'F-15 Panel de auditoría de comandos ejecutados', ['type: feature', 'area: ui', 'priority: P1'], 'F-15', ''),
  i(5, 'F-17.2–17.4 Salud del repo, fsck y mantenimiento programado', ['type: feature', 'area: version-control', 'priority: P2'], 'F-17', ''),
  i(5, 'Paleta de comandos Cmd/Ctrl+K y atajos', ['type: feature', 'area: ui', 'priority: P1'], '05-ux-ui', ''),
  i(5, 'Accesibilidad AA y tests E2E con Playwright', ['type: test', 'area: ui', 'priority: P1'], 'NFR-5', ''),
  // Oleada 6
  i(6, 'Firma y notarización en macOS y firma en Windows', ['type: chore', 'area: ci', 'priority: P0', 'os: macos', 'os: windows'], 'ADR-0006', ''),
  i(6, 'Auto-update con electron-updater', ['type: feature', 'area: ci', 'priority: P0'], 'docs/sdd/09', ''),
  i(6, 'Rendimiento: 50k commits fluidos', ['type: feature', 'area: version-control', 'priority: P1'], 'NFR-2', 'Layout incremental y workers.'),
];

const out = {
  milestones: Object.values(M),
  issues: issues.map((x) => ({
    title: x.title,
    milestone: M[x.wave].title,
    labels: x.labels,
    state: x.done ? 'closed' : 'open',
    body: `**Spec:** ${x.spec}\n\n${x.body}\n\n---\nVer \`docs/sdd/02-especificacion-funcional.md\` y \`docs/sdd/10-roadmap.md\`.${x.done ? '\n\n✅ Implementado en el MVP.' : ''}`,
  })),
};
writeFileSync('.github/backlog/issues.json', JSON.stringify(out, null, 2) + '\n');
console.log(`${out.milestones.length} milestones, ${out.issues.length} issues`);
