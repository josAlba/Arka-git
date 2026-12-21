/**
 * F-54: fixtures deterministas para el contrato IPC de Arka Git.
 *
 * No dependen de git, del disco ni de la red. Los nombres de campo siguen el
 * `serde(rename_all = "camelCase")` del crate `arka-contract`.
 */

export const REPO = '/repos/arka-git';
export const REPO_BACKUP = '/repos/arka-git.bak';

export interface RecentRepo {
  path: string;
  name: string;
  lastOpenedAt: string;
  favorite: boolean;
}

const recents: RecentRepo[] = [
  {
    path: REPO,
    name: 'arka-git',
    lastOpenedAt: '2026-12-04T09:30:00Z',
    favorite: true,
  },
  {
    path: '/repos/panaderia',
    name: 'panaderia',
    lastOpenedAt: '2026-12-02T18:10:00Z',
    favorite: false,
  },
  {
    path: '/repos/tienda',
    name: 'tienda-online',
    lastOpenedAt: '2026-11-28T11:05:00Z',
    favorite: false,
  },
  {
    path: '/repos/docs',
    name: 'documentacion',
    lastOpenedAt: '2026-11-20T08:00:00Z',
    favorite: false,
  },
];

function heat(seed: number): number[] {
  return Array.from({ length: 84 }, (_, i) => (i * 7 + seed) % 5);
}

const snapshots: Record<string, unknown> = {
  [REPO]: {
    path: REPO,
    name: 'arka-git',
    exists: true,
    branch: 'develop',
    dirtyCount: 2,
    ahead: 1,
    behind: 0,
    upstream: 'origin/develop',
    lastCommit: {
      summary: 'feat(e2e): arnés de accesibilidad y Playwright',
      date: '2026-12-04T09:30:00Z',
      author: 'Ana Pruebas',
    },
    recentActivity: heat(1),
  },
  '/repos/panaderia': {
    path: '/repos/panaderia',
    name: 'panaderia',
    exists: true,
    branch: 'main',
    dirtyCount: 0,
    ahead: 0,
    behind: 3,
    upstream: 'origin/main',
    lastCommit: {
      summary: 'fix: precio del pan integral',
      date: '2026-12-02T18:10:00Z',
      author: 'Luis Masa',
    },
    recentActivity: heat(2),
  },
  '/repos/tienda': {
    path: '/repos/tienda',
    name: 'tienda-online',
    exists: true,
    branch: 'feature/caja',
    dirtyCount: 1,
    ahead: 2,
    behind: 0,
    upstream: null,
    lastCommit: {
      summary: 'wip: flujo de caja',
      date: '2026-11-28T11:05:00Z',
      author: 'Ana Pruebas',
    },
    recentActivity: heat(3),
  },
  '/repos/docs': {
    path: '/repos/docs',
    name: 'documentacion',
    exists: true,
    branch: 'main',
    dirtyCount: 0,
    ahead: 0,
    behind: 0,
    upstream: 'origin/main',
    lastCommit: {
      summary: 'docs: guía de accesibilidad',
      date: '2026-11-20T08:00:00Z',
      author: 'Elena Docs',
    },
    recentActivity: heat(4),
  },
};

const commitSeeds = [
  {
    hash: 'a1b2c3d4e5f60718293a4b5c6d7e8f9012345678',
    summary: 'feat(e2e): arnés de accesibilidad y Playwright',
    author: 'Ana Pruebas',
    date: '2026-12-04T09:30:00Z',
    refs: [
      { name: 'develop', kind: 'local', location: 'local', isCurrent: true },
      { name: 'origin/develop', kind: 'remote', location: 'remote', isCurrent: false },
    ],
    unpushed: true,
    remoteOnly: false,
  },
  {
    hash: 'b2c3d4e5f60718293a4b5c6d7e8f901234567890',
    summary: 'fix(ui): foco atrapado en los diálogos',
    author: 'Ana Pruebas',
    date: '2026-12-03T16:45:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: false,
  },
  {
    hash: 'c3d4e5f60718293a4b5c6d7e8f90123456789012',
    summary: 'docs: criterios WCAG 2.1 AA',
    author: 'Elena Docs',
    date: '2026-12-02T12:20:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: false,
  },
  {
    hash: 'd4e5f60718293a4b5c6d7e8f9012345678901234',
    summary: 'test: escaneo axe de Proyectos',
    author: 'Luis Masa',
    date: '2026-12-01T09:10:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: false,
  },
  {
    hash: 'e5f60718293a4b5c6d7e8f901234567890123456',
    summary: 'refactor: utilidades de foco compartidas',
    author: 'Ana Pruebas',
    date: '2026-11-30T18:00:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: true,
  },
  {
    hash: 'f60718293a4b5c6d7e8f90123456789012345678',
    summary: 'chore: actualizar dependencias de desarrollo',
    author: 'Luis Masa',
    date: '2026-11-29T10:30:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: false,
  },
  {
    hash: '0718293a4b5c6d7e8f901234567890123456789a',
    summary: 'feat: paleta de comandos con navegación por teclado',
    author: 'Ana Pruebas',
    date: '2026-11-28T15:15:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: false,
  },
  {
    hash: '18293a4b5c6d7e8f901234567890123456789abc',
    summary: 'feat: proyectos con tarjetas y búsqueda',
    author: 'Elena Docs',
    date: '2026-11-27T08:45:00Z',
    refs: [],
    unpushed: false,
    remoteOnly: false,
  },
];

export const historyRows = commitSeeds.map((commit, index) => ({
  hash: commit.hash,
  shortHash: commit.hash.slice(0, 7),
  parents: index === commitSeeds.length - 1 ? [] : [commitSeeds[index + 1].hash],
  summary: commit.summary,
  authorName: commit.author,
  authorEmail: `${commit.author.toLowerCase().replace(/\s+/g, '.')}@e2e.test`,
  date: commit.date,
  refs: commit.refs,
  lane: 0,
  color: 0,
  edges:
    index === commitSeeds.length - 1
      ? []
      : [{ from: 0, to: 0, kind: 'straight' }],
  width: 1,
  worktrees:
    index === 0
      ? [{ path: REPO, branch: 'develop', isMain: true, color: 0 }]
      : [],
  unpushed: commit.unpushed,
  remoteOnly: commit.remoteOnly,
}));

export function commitDetail(hash: string) {
  const row = historyRows.find((item) => item.hash === hash) ?? historyRows[0];
  return {
    hash: row.hash,
    parents: row.parents,
    summary: row.summary,
    body:
      'Cuerpo del commit de ejemplo para los tests E2E.\n\n' +
      'Incluye una línea larga para comprobar el ajuste del panel de detalle.',
    authorName: row.authorName,
    authorEmail: row.authorEmail,
    authorDate: row.date,
    committerName: row.authorName,
    committerDate: row.date,
    files: [
      {
        path: 'crates/arka-ui/src/a11y.rs',
        status: 'A',
        additions: 3000,
        deletions: 0,
      },
      {
        path: 'e2e/tests/a11y.spec.ts',
        status: 'M',
        additions: 296,
        deletions: 361,
      },
    ],
  };
}

function activityWeeks() {
  const start = Date.UTC(2026, 8, 7); // 2026-09-07
  return Array.from({ length: 12 }, (_, week) =>
    Array.from({ length: 7 }, (_, day) => {
      const date = new Date(start + (week * 7 + day) * 86_400_000)
        .toISOString()
        .slice(0, 10);
      const count = (week * 3 + day) % 4;
      return { date, count, level: Math.min(4, count), inRange: true };
    }),
  );
}

export const activity = {
  weeks: activityWeeks(),
  total: 84,
  max: 3,
  busiestDay: { date: '2026-11-27', count: 3 },
  streaks: { current: 4, longest: 11 },
  topAuthors: [
    { name: 'Ana Pruebas', email: 'ana.pruebas@e2e.test', commits: 12 },
    { name: 'Luis Masa', email: 'luis.masa@e2e.test', commits: 5 },
  ],
};

/** F-11 (#372): historial de archivo con un renombrado, commits en 2018/2020/2023 y dos muy próximos. */
export const fileHistory = [
  {
    hash: 'a372000000000000000000000000000000000001',
    shortHash: 'a372000',
    summary: 'refactor: renombra Evaluator',
    authorName: 'Ana Pruebas',
    authorEmail: 'ana.pruebas@e2e.test',
    date: '2023-05-10T10:00:00Z',
    status: 'R',
    path: 'crates/arka-ui/src/a11y.rs',
    previousPath: 'include/swift/AST/OldEvaluator.h',
  },
  {
    hash: 'a372000000000000000000000000000000000002',
    shortHash: 'a372001',
    summary: 'fix: ajusta Evaluator',
    authorName: 'Luis Masa',
    authorEmail: 'luis.masa@e2e.test',
    date: '2023-05-09T10:00:00Z',
    status: 'M',
    path: 'include/swift/AST/OldEvaluator.h',
  },
  {
    hash: 'a372000000000000000000000000000000000003',
    shortHash: 'a372002',
    summary: 'feat: añade parser',
    authorName: 'Elena Docs',
    authorEmail: 'elena.docs@e2e.test',
    date: '2020-12-15T12:00:00Z',
    status: 'M',
    path: 'include/swift/AST/OldEvaluator.h',
  },
  {
    hash: 'a372000000000000000000000000000000000004',
    shortHash: 'a372003',
    summary: 'feat: crea Evaluator',
    authorName: 'Ana Pruebas',
    authorEmail: 'ana.pruebas@e2e.test',
    date: '2018-03-20T09:00:00Z',
    status: 'A',
    path: 'include/swift/AST/OldEvaluator.h',
  },
];

export const status = {
  branch: 'develop',
  detached: false,
  head: historyRows[0].hash,
  upstream: 'origin/develop',
  ahead: 1,
  behind: 0,
  staged: [],
  unstaged: [
    {
      path: 'README.md',
      index: 'unmodified',
      worktree: 'modified',
    },
  ],
  conflicted: [],
  operation: null,
  canCommit: false,
};

export const branchDeletePreview: Record<
  string,
  { merged?: boolean; ahead?: number; isCurrent?: boolean; worktreePaths?: string[] }
> = {};

export const branches = {
  local: [
    {
      name: 'refs/heads/develop',
      shortName: 'develop',
      kind: 'local',
      head: historyRows[0].hash,
      isCurrent: true,
      upstream: 'origin/develop',
      ahead: 1,
      behind: 0,
      counterpart: true,
    },
    {
      name: 'refs/heads/main',
      shortName: 'main',
      kind: 'local',
      head: historyRows[2].hash,
      isCurrent: false,
      upstream: 'origin/main',
      ahead: 0,
      behind: 0,
      counterpart: true,
    },
  ],
  remote: [
    {
      name: 'refs/remotes/origin/develop',
      shortName: 'origin/develop',
      kind: 'remote',
      remote: 'origin',
      head: historyRows[1].hash,
      isCurrent: false,
      upstream: null,
      ahead: 0,
      behind: 0,
      counterpart: true,
    },
    {
      name: 'refs/remotes/origin/main',
      shortName: 'origin/main',
      kind: 'remote',
      remote: 'origin',
      head: historyRows[2].hash,
      isCurrent: false,
      upstream: null,
      ahead: 0,
      behind: 0,
      counterpart: true,
    },
  ],
  tags: [
    {
      name: 'v0.5.0',
      head: historyRows[3].hash,
      annotated: true,
      date: '2026-12-01T10:00:00Z',
      message: 'Oleada de pulido',
      published: true,
    },
  ],
  remotes: [
    {
      name: 'origin',
      fetchUrl: 'git@github.com:arka/arka-git.git',
      pushUrl: 'git@github.com:arka/arka-git.git',
    },
  ],
};

export const repoSize = {
  looseObjects: 128,
  packedObjects: 4200,
  packs: 2,
  looseSizeBytes: 524_288,
  packSizeBytes: 8_388_608,
  prunePackable: 0,
  garbageObjects: 0,
  garbageSizeBytes: 0,
  totalBytes: 8_912_896,
};

export const worktrees = [
  {
    path: REPO,
    head: historyRows[0].hash,
    branch: 'develop',
    isMain: true,
    isLocked: false,
    isPrunable: false,
    isDetached: false,
    dirtyCount: 1,
    isOffline: false,
    color: 0,
    colorPersisted: true,
  },
  {
    path: REPO_BACKUP,
    head: historyRows[1].hash,
    branch: 'feature/backup',
    isMain: false,
    isLocked: false,
    isPrunable: false,
    isDetached: false,
    dirtyCount: 0,
    isOffline: false,
    color: 1,
    colorPersisted: true,
  },
];

export const environment = {
  gitVersion: '2.47.1',
  ghVersion: '2.62.0',
  platform: 'linux',
  appVersion: '0.4.1',
  homeDir: '/home/e2e',
};

export const settings = {
  theme: 'dark',
  syntaxTheme: 'follow',
  language: 'es',
  gitPath: 'git',
  ghPath: 'gh',
  pullMode: 'merge',
  worktreesBaseDir: null,
  terminalShell: null,
  terminalApp: null,
  autoRefreshMinutes: 0,
  gravatarEnabled: false,
};

export const profiles = {
  profiles: [
    {
      id: 'profile-e2e',
      label: 'E2E',
      userName: 'Ana Pruebas',
      email: 'ana.pruebas@e2e.test',
      signingKey: null,
      signingFormat: null,
      signByDefault: false,
      color: 0,
    },
  ],
  rules: [],
  activeProfileId: 'profile-e2e',
  global: {
    userName: 'Ana Pruebas',
    email: 'ana.pruebas@e2e.test',
    signingKey: null,
    signingFormat: null,
    signByDefault: false,
  },
  globalProfileId: 'profile-e2e',
  globalDiffers: false,
};

export const groups = {
  groups: [
    { id: 'group-work', name: 'Trabajo' },
    { id: 'group-side', name: 'Proyectos personales' },
  ],
  assignments: [
    { path: REPO, groupId: 'group-work' },
    { path: '/repos/panaderia', groupId: 'group-side' },
  ],
};

export const aiSettings = {
  activeProvider: null,
  providers: [],
  language: 'es',
  conventionalCommits: true,
};

/** #224/#225: traza de una investigación del agente (`assistant.agent`). */
export const agentSteps = [
  { tool: 'repo_map', detail: 'repo map: 6 módulos', citations: [], confidence: 'EXTRACTED', status: 'ok' },
  {
    tool: 'search',
    detail: 'búsqueda `favicon`: 0 resultados',
    citations: [],
    confidence: 'EXTRACTED',
    status: 'empty',
    target: 'favicon',
  },
  {
    tool: 'read_file',
    detail: 'lectura `README.md`',
    citations: ['README.md'],
    confidence: 'EXTRACTED',
    status: 'ok',
    target: 'README.md',
  },
  {
    tool: 'read_file',
    detail: 'read_file: error',
    citations: [],
    confidence: 'AMBIGUOUS',
    status: 'error',
    target: '.env',
  },
  {
    tool: 'read_file',
    detail: 'lectura `crates/arka-ui/index.html`',
    citations: ['crates/arka-ui/index.html'],
    confidence: 'EXTRACTED',
    status: 'ok',
    target: 'crates/arka-ui/index.html',
  },
];

export const agentRun = {
  answer:
    'El favicon se declara en `crates/arka-ui/index.html`.\n\n## Dónde\n\n- `index.html` enlaza **assets/icon.png**\n- Tauri usa `src-tauri/icons`\n\n```bash\ngit fetch\n```',
  steps: agentSteps,
  indexedRev: 'abc1234',
  stale: false,
  truncated: false,
};

/** Progreso que emite el agente por el canal del stream, en orden. */
export const agentProgress = [
  { phase: 'thinking', index: 0 },
  { phase: 'tool', index: 0, tool: 'repo_map' },
  { phase: 'done', index: 0, step: agentSteps[0] },
  { phase: 'thinking', index: 1 },
  { phase: 'tool', index: 1, tool: 'search', target: 'favicon' },
];

export const ghStatus = {
  installed: true,
  authenticated: true,
  version: '2.62.0',
  user: 'ana-e2e',
  host: 'github.com',
  detail: null,
};

export const ghOwners = ['ana-e2e', 'acme'];

export const ghRepositories = [
  {
    name: 'api',
    nameWithOwner: 'ana-e2e/api',
    owner: 'ana-e2e',
    description: 'API de ejemplo para los tests',
    url: 'https://github.com/ana-e2e/api',
    cloneUrl: 'https://github.com/ana-e2e/api.git',
    isPrivate: true,
    updatedAt: '2026-12-04T09:00:00Z',
    language: 'Rust',
  },
  {
    name: 'web',
    nameWithOwner: 'ana-e2e/web',
    owner: 'ana-e2e',
    description: 'Panel web de ejemplo',
    url: 'https://github.com/ana-e2e/web',
    cloneUrl: 'https://github.com/ana-e2e/web.git',
    isPrivate: false,
    updatedAt: '2026-12-03T09:00:00Z',
    language: 'TypeScript',
  },
  {
    name: 'tools',
    nameWithOwner: 'acme/tools',
    owner: 'acme',
    description: 'Herramientas internas',
    url: 'https://github.com/acme/tools',
    cloneUrl: 'https://github.com/acme/tools.git',
    isPrivate: true,
    updatedAt: '2026-12-02T09:00:00Z',
    language: 'Go',
  },
];

export const ghNotifications = [
  {
    id: '101',
    reason: 'review_requested',
    title: 'Arregla el login',
    itemType: 'PullRequest',
    url: 'https://github.com/ana-e2e/arka-git/pull/42',
    repository: 'ana-e2e/arka-git',
    unread: true,
    updatedAt: '2026-12-05T10:00:00Z',
  },
  {
    id: '102',
    reason: 'mention',
    title: 'Bug en la caja',
    itemType: 'Issue',
    url: 'https://github.com/ana-e2e/arka-git/issues/7',
    repository: 'ana-e2e/arka-git',
    unread: false,
    updatedAt: '2026-12-04T10:00:00Z',
  },
];


export const ghPullRequests = [
  {
    number: 42,
    title: 'feat(ui): panel de archivos y fila WIP',
    author: 'ana-e2e',
    headRef: 'feature/files-panel',
    baseRef: 'develop',
    isDraft: false,
    url: 'https://github.com/ana-e2e/arka-git/pull/42',
    labels: ['ui', 'review'],
    reviewers: ['luis', 'marta'],
    reviewDecision: 'APPROVED',
    updatedAt: '2026-12-05T09:30:00Z',
    checks: { state: 'success', total: 4, passed: 4, failed: 0, pending: 0 },
  },
  {
    number: 41,
    title: 'fix(vc): evita el éxito falso al crear un stash',
    author: 'ana-e2e',
    headRef: 'fix/stash-empty',
    baseRef: 'develop',
    isDraft: true,
    url: 'https://github.com/ana-e2e/arka-git/pull/41',
    labels: ['bug'],
    reviewers: [],
    reviewDecision: null,
    updatedAt: '2026-12-04T18:10:00Z',
    checks: { state: 'pending', total: 3, passed: 2, failed: 0, pending: 1 },
  },
];

export const ghIssues = [
  {
    number: 31,
    title: 'i18n: extraer textos de la UI a diccionarios es/en',
    author: 'ana-e2e',
    url: 'https://github.com/ana-e2e/arka-git/issues/31',
    updatedAt: '2026-12-05T08:00:00Z',
    labels: ['ui', 'good first issue'],
    assignees: ['ana-e2e'],
  },
];

export const repoHealth = {
  size: repoSize,
  remotes: ['origin'],
  staleRemoteBranches: [
    { remote: 'origin', fullName: 'origin/feature/vieja', branch: 'feature/vieja' },
  ],
  orphanWorktrees: [{ path: '/repos/arka-git.worktrees/antiguo', reason: 'gitdir no encontrado' }],
};

/** F-17.2: una muestra diaria de tamaño (vc.repoSizeHistory), del día más antiguo al más reciente. */
export const repoSizeHistory = [
  { day: '2026-12-02', totalBytes: 8_126_464, looseBytes: 262_144, packBytes: 7_864_320 },
  { day: '2026-12-03', totalBytes: 8_257_536, looseBytes: 393_216, packBytes: 7_864_320 },
  { day: '2026-12-04', totalBytes: 8_388_608, looseBytes: 524_288, packBytes: 7_864_320 },
  { day: '2026-12-05', totalBytes: 8_323_072, looseBytes: 196_608, packBytes: 8_126_464 },
  { day: '2026-12-06', totalBytes: 8_650_752, looseBytes: 393_216, packBytes: 8_257_536 },
  { day: '2026-12-07', totalBytes: 8_781_824, looseBytes: 393_216, packBytes: 8_388_608 },
  { day: '2026-12-08', totalBytes: 8_912_896, looseBytes: 524_288, packBytes: 8_388_608 },
];

export const fsck = {
  ok: true,
  dangling: [],
  broken: [],
  warnings: [],
  errors: [],
};

export const maintenance = {
  supported: true,
  enabled: true,
  tasks: [
    { name: 'gc', schedule: 'hourly' },
    { name: 'commit-graph', schedule: 'daily' },
  ],
};

/** F-23: cuentas conectadas en Integraciones (el token nunca llega a la UI). */
export const forgeAccounts = [
  {
    id: 'gitlab:gitlab.com:ana-e2e',
    kind: 'gitlab',
    host: 'gitlab.com',
    login: 'ana-e2e',
    name: 'Ana E2E',
  },
];

export const forgeRepositories = [
  {
    name: 'infra',
    nameWithOwner: 'ana-e2e/infra',
    owner: 'ana-e2e',
    description: 'Terraform y pipelines de la plataforma',
    url: 'https://gitlab.com/ana-e2e/infra',
    cloneUrl: 'https://gitlab.com/ana-e2e/infra.git',
    isPrivate: true,
    updatedAt: '2026-12-03T10:00:00Z',
    language: 'HCL',
  },
  {
    name: 'design-system',
    nameWithOwner: 'acme/design-system',
    owner: 'acme',
    description: 'Componentes compartidos',
    url: 'https://gitlab.com/acme/design-system',
    cloneUrl: 'https://gitlab.com/acme/design-system.git',
    isPrivate: false,
    updatedAt: '2026-11-28T10:00:00Z',
    language: 'TypeScript',
  },
];

/** F-24: conexiones SSH (sin secretos) y repositorios remotos. */
export const sshConnections = [
  {
    id: 'ssh-dev',
    name: 'Dev',
    host: 'dev.example.com',
    user: 'ana',
    auth: { kind: 'agent' },
    label: 'ana@dev.example.com',
  },
];

export const sshRepositories: Array<Record<string, unknown>> = [];

/** F-24.2: carpetas remotas por ruta (la clave vacía y `~` son el $HOME). */
export const sshDirectories: Record<string, unknown> = {
  '/home/ana': {
    path: '/home/ana',
    parent: '/home',
    entries: [
      { name: '.config', path: '/home/ana/.config', isRepository: false, hidden: true },
      { name: 'src', path: '/home/ana/src', isRepository: false, hidden: false },
    ],
  },
  '/home/ana/src': {
    path: '/home/ana/src',
    parent: '/home/ana',
    entries: [
      { name: 'api', path: '/home/ana/src/api', isRepository: true, hidden: false },
      { name: 'notas', path: '/home/ana/src/notas', isRepository: false, hidden: false },
      { name: 'web', path: '/home/ana/src/web', isRepository: true, hidden: false },
    ],
  },
};

/** F-21.24: repo map de ejemplo para la pestaña Memoria. */
const memoryRepoMap = {
  repo: REPO,
  indexedRev: 'abc1234' as string | null,
  headRev: 'abc1234',
  stale: false,
  dirty: false,
  budgetBytes: 0,
  usedBytes: 18_432,
  truncated: false,
  nextCursor: null,
  modules: [
    { name: 'arka-contract', path: 'crates/arka-contract', symbols: 180, entryPoints: 0, tests: 6, centrality: 9 },
    { name: 'arka-core', path: 'crates/arka-core', symbols: 320, entryPoints: 2, tests: 28, centrality: 12 },
    { name: 'arka-infra', path: 'crates/arka-infra', symbols: 210, entryPoints: 1, tests: 18, centrality: 7 },
    { name: 'arka-ui', path: 'crates/arka-ui', symbols: 170, entryPoints: 1, tests: 9, centrality: 5 },
    { name: 'src-tauri', path: 'src-tauri', symbols: 48, entryPoints: 1, tests: 3, centrality: 4 },
    { name: 'docs', path: 'docs', symbols: 12, entryPoints: 0, tests: 0, centrality: 1 },
  ],
  centralSymbols: [
    { id: 's-bus', name: 'Bus', kind: 'struct', path: 'crates/arka-core/src/shared/bus.rs', line: 12, score: 98, tests: 6 },
    { id: 's-ctx', name: 'Ctx', kind: 'struct', path: 'crates/arka-core/src/shared/ctx.rs', line: 8, score: 91, tests: 4 },
    { id: 's-msg', name: 'Message', kind: 'trait', path: 'crates/arka-contract/src/lib.rs', line: 40, score: 88, tests: 3 },
    { id: 's-err', name: 'DomainError', kind: 'enum', path: 'crates/arka-core/src/shared/error.rs', line: 5, score: 80, tests: 5 },
    { id: 's-git', name: 'GitRunner', kind: 'struct', path: 'crates/arka-infra/src/git/runner.rs', line: 20, score: 74, tests: 7 },
    { id: 's-store', name: 'Store', kind: 'struct', path: 'crates/arka-ui/src/store.rs', line: 30, score: 61, tests: 0 },
  ],
  entryPoints: [
    { id: 'e-main', name: 'main', kind: 'fn', path: 'src-tauri/src/main.rs', line: 3, score: 70, tests: 0 },
    { id: 'e-ipc', name: 'dispatch', kind: 'fn', path: 'src-tauri/src/ipc.rs', line: 44, score: 66, tests: 2 },
  ],
  tests: [
    { id: 't-bus', name: 'bus_dispatches_commands', kind: 'fn', path: 'crates/arka-core/src/shared/bus.rs', line: 140, score: 0, tests: 0 },
    { id: 't-git', name: 'status_parses_porcelain', kind: 'fn', path: 'crates/arka-infra/src/git/runner.rs', line: 300, score: 0, tests: 0 },
  ],
  negativeFacts: [],
};

/** F-21.4: mapa de módulos (grupo = crate) con salud y riesgos de la IA (F-21.33). */
const mod = (
  group: string,
  label: string,
  path: string,
  symbols: number,
  tests: number,
  untested: number,
  extra: Partial<Record<string, unknown>> = {},
) => ({
  id: `${group}::${label}`,
  label,
  group,
  path,
  files: Math.max(1, Math.round(symbols / 9)),
  symbols,
  tests,
  untested,
  ambiguous: 0,
  central: [] as string[],
  commits: 0,
  risks: 0,
  lastChange: null as string | null,
  ...extra,
});

export const memoryModuleMap = {
  repo: REPO,
  indexedRev: 'abc1234',
  stale: false,
  omitted: 0,
  modules: [
    mod('arka-core', 'memory/domain', 'crates/arka-core/src/memory/domain', 142, 41, 6, {
      central: ['compile', 'Snapshot', 'SecretsPolicy'], commits: 4, risks: 2, lastChange: '2026-12-09T18:20:00+01:00',
    }),
    mod('arka-core', 'memory/application', 'crates/arka-core/src/memory/application', 96, 22, 9, {
      central: ['MemoryService', 'CommitReviewService'], commits: 3, risks: 1, lastChange: '2026-12-09T18:20:00+01:00',
    }),
    mod('arka-core', 'shared', 'crates/arka-core/src/shared', 38, 14, 1, { central: ['Bus', 'Ctx', 'DomainError'] }),
    mod('arka-core', 'assistant/application', 'crates/arka-core/src/assistant/application', 120, 35, 12, {
      central: ['Completion', 'ChatHandler'], commits: 2, risks: 1, lastChange: '2026-12-02T11:00:00+01:00',
    }),
    mod('arka-core', 'version_control/application', 'crates/arka-core/src/version_control/application', 210, 64, 18, {
      central: ['CommitHandler', 'MergeHandler'], commits: 2,
    }),
    mod('arka-infra', 'memory', 'crates/arka-infra/src/memory', 88, 18, 11, {
      central: ['SqliteMemoryStore', 'MemoryIndexer'], commits: 3, risks: 3, lastChange: '2026-12-09T18:20:00+01:00', ambiguous: 4,
    }),
    mod('arka-infra', 'git', 'crates/arka-infra/src/git', 260, 52, 31, { central: ['GitRunner', 'parse_porcelain'], commits: 1 }),
    mod('arka-infra', 'ai', 'crates/arka-infra/src/ai', 54, 9, 14, { central: ['AnthropicProvider'], risks: 0 }),
    mod('arka-ui', 'screens', 'crates/arka-ui/src/screens', 230, 12, 96, {
      central: ['RepoScreen', 'RepoMemoryView'], commits: 3, risks: 2, lastChange: '2026-12-10T09:05:00+01:00',
    }),
    mod('arka-ui', 'arka-ui', 'crates/arka-ui/src', 140, 30, 40, { central: ['Store', 'invoke'] }),
    mod('arka-contract', 'arka-contract', 'crates/arka-contract/src', 180, 6, 2, { central: ['Message', 'MessageKind'] }),
    mod('src-tauri', 'src-tauri', 'src-tauri/src', 48, 3, 20, { central: ['build_bus', 'dispatch'], commits: 1 }),
  ],
  links: [
    { from: 'arka-core::memory/application', to: 'arka-core::memory/domain', weight: 64 },
    { from: 'arka-core::memory/application', to: 'arka-core::shared', weight: 22 },
    { from: 'arka-core::memory/application', to: 'arka-core::assistant/application', weight: 6 },
    { from: 'arka-core::assistant/application', to: 'arka-core::shared', weight: 30 },
    { from: 'arka-core::version_control/application', to: 'arka-core::shared', weight: 41 },
    { from: 'arka-infra::memory', to: 'arka-core::memory/application', weight: 27 },
    { from: 'arka-infra::memory', to: 'arka-core::memory/domain', weight: 18 },
    { from: 'arka-infra::git', to: 'arka-core::version_control/application', weight: 35 },
    { from: 'arka-infra::ai', to: 'arka-core::assistant/application', weight: 12 },
    { from: 'arka-ui::screens', to: 'arka-contract::arka-contract', weight: 58 },
    { from: 'arka-ui::screens', to: 'arka-ui::arka-ui', weight: 44 },
    { from: 'src-tauri::src-tauri', to: 'arka-infra::memory', weight: 9 },
    { from: 'src-tauri::src-tauri', to: 'arka-infra::git', weight: 14 },
  ],
};

const insight = (
  sha: string,
  subject: string,
  date: string,
  paths: string[],
  summary: string,
  intent: string,
  decisions: string[],
  risks: string[],
  extra: Partial<Record<string, unknown>> = {},
) => ({
  sha,
  shortSha: sha.slice(0, 8),
  subject,
  author: 'Ana García',
  date,
  isMerge: false,
  summary,
  intent,
  decisions,
  risks,
  paths,
  model: 'anthropic/claude-sonnet-5-5',
  reviewedAt: '2026-12-10T09:30:00+01:00',
  truncated: false,
  partial: false,
  ...extra,
});

export const memoryInsights = [
  insight(
    'a1b2c3d4e5f60718',
    'Merge pull request #318 from feature/317-revision-commits',
    '2026-12-09T18:20:00+01:00',
    ['crates/arka-core/src/memory/domain/commit_review.rs', 'crates/arka-core/src/memory/application/commit_review.rs', 'crates/arka-infra/src/memory/reviewer.rs'],
    'Integra la revisión de commits con IA: una cola por repositorio redacta notas con resumen, intención, decisiones y riesgos, y las guarda en el índice SQLite.',
    'Que la memoria pueda explicar el «por qué» de un cambio aunque el mensaje del commit no lo diga.',
    ['Las notas viven en index.sqlite (esquema v3) para borrarse con la memoria', 'Primer padre de la rama principal: un merge cuenta como una unidad'],
    ['El tope diario solo aplica al modo automático; el historial depende de la confirmación', 'Si la IA cambia de idioma a mitad de una tanda, las notas quedan mezcladas'],
    { isMerge: true },
  ),
  insight(
    'b2c3d4e5f6071829',
    'fix(memory): la deny-list se aplica también al diff enviado a la IA',
    '2026-12-08T12:10:00+01:00',
    ['crates/arka-core/src/memory/domain/redaction.rs', 'crates/arka-infra/src/memory/commits.rs'],
    'Quita del diff los archivos de la deny-list antes de redactar y recorta por líneas para no partir un secreto a la mitad.',
    'Evitar que un .env o una clave lleguen al proveedor de IA.',
    ['Filtrar por cabecera «diff --git» en lugar de por contenido'],
    [],
  ),
  insight(
    'c3d4e5f607182930',
    'feat(ui): pantalla de memoria con mapa de módulos',
    '2026-12-10T09:05:00+01:00',
    ['crates/arka-ui/src/screens/memory.rs', 'crates/arka-ui/src/memory_graph.rs'],
    'Sustituye el grafo por carriles por un mapa de módulos agrupado por crate con color según salud.',
    'Que el mapa responda qué partes del código son frágiles.',
    ['Treemap por grupo en lugar de grafo de fuerzas'],
    ['screens no tiene tests de componente: 96 funciones sin test'],
    { truncated: true },
  ),
  insight(
    'd4e5f60718293041',
    'refactor(assistant): Completion expone el modelo que respondió',
    '2026-12-02T11:00:00+01:00',
    ['crates/arka-core/src/assistant/application/handlers.rs', 'crates/arka-infra/src/ai/anthropic.rs'],
    'run_reporting devuelve el modelo real (p. ej. el que elige openrouter/free).',
    'Mostrar en la UI qué modelo generó cada respuesta.',
    [],
    ['Los proveedores que no informan del modelo caen al configurado sin avisar'],
  ),
];

const timelineCommit = (sha: string, subject: string, date: string, files: number, isMerge = false) => ({
  sha,
  shortSha: sha.slice(0, 8),
  subject,
  author: 'Ana García',
  date,
  isMerge,
  files,
  insertions: files * 24,
  deletions: files * 6,
});

export const memoryTimeline = {
  repo: REPO,
  branch: 'main',
  items: [
    { commit: timelineCommit('c3d4e5f607182930', 'feat(ui): pantalla de memoria con mapa de módulos', '2026-12-10T09:05:00+01:00', 2), note: memoryInsights[2], modules: ['arka-ui::screens', 'arka-ui::arka-ui'] },
    { commit: timelineCommit('a1b2c3d4e5f60718', 'Merge pull request #318 from feature/317-revision-commits', '2026-12-09T18:20:00+01:00', 3, true), note: memoryInsights[0], modules: ['arka-core::memory/domain', 'arka-core::memory/application', 'arka-infra::memory'] },
    { commit: timelineCommit('b2c3d4e5f6071829', 'fix(memory): la deny-list se aplica también al diff enviado a la IA', '2026-12-08T12:10:00+01:00', 2), note: memoryInsights[1], modules: ['arka-core::memory/domain', 'arka-infra::memory'] },
    { commit: timelineCommit('e5f6071829304152', 'chore(release): 0.15.0', '2026-12-05T10:00:00+01:00', 4), modules: ['src-tauri::src-tauri'] },
    { commit: timelineCommit('d4e5f60718293041', 'refactor(assistant): Completion expone el modelo que respondió', '2026-12-02T11:00:00+01:00', 2), note: memoryInsights[3], modules: ['arka-core::assistant/application', 'arka-infra::ai'] },
    { commit: timelineCommit('f607182930415263', 'Merge pull request #312 from feature/309-git-diff-merges', '2026-11-28T16:45:00+01:00', 6, true), modules: ['arka-infra::git', 'arka-core::version_control/application'] },
  ],
};

export const memoryCommitReviewStatus = {
  repo: REPO,
  autoEnabled: true,
  enabledAt: '2026-12-01T09:00:00+01:00',
  dailyLimit: 30,
  usedToday: 3,
  aiConfigured: true,
  mainBranch: 'main',
  notes: memoryInsights.length,
  running: false,
  done: 0,
  total: 0,
  message: '4 commits revisados',
};

export const memoryCommitReviewPlan = {
  repo: REPO,
  branch: 'main',
  commits: [memoryTimeline.items[3].commit, memoryTimeline.items[5].commit],
  alreadyReviewed: 4,
  estimatedBytes: 41_200,
  estimatedTokens: 11_700,
  provider: 'Anthropic',
  model: 'claude-sonnet-5-5',
};

/** F-25: reflog de HEAD (más reciente primero). */
export const reflog = [
  {
    selector: 'HEAD@{0}',
    hash: historyRows[0].hash,
    shortHash: historyRows[0].hash.slice(0, 7),
    action: 'reset',
    message: 'moving to HEAD~1',
    date: '2026-12-08T09:30:00+01:00',
  },
  {
    selector: 'HEAD@{1}',
    hash: historyRows[1].hash,
    shortHash: historyRows[1].hash.slice(0, 7),
    action: 'commit',
    message: 'feat(ui): panel de archivos',
    date: '2026-12-08T09:00:00+01:00',
  },
  {
    selector: 'HEAD@{2}',
    hash: historyRows[2].hash,
    shortHash: historyRows[2].hash.slice(0, 7),
    action: 'checkout',
    message: 'moving from main to develop',
    date: '2026-12-07T18:00:00+01:00',
  },
];

/** F-25: plan de «Deshacer» para el reset más reciente. */
export const undoPlan = {
  entry: {
    id: 7,
    operation: 'reset',
    at: '2026-12-08T09:30:00.000Z',
    description: 'HEAD~1',
    branch: 'develop',
    before: historyRows[1].hash,
    after: historyRows[0].hash,
  },
  action: 'reset-keep',
  target: historyRows[1].hash,
  command: `git reset --keep ${historyRows[1].hash.slice(0, 7)}`,
  warnings: ['dirty-tree'],
};

/** F-25.3: diff de HEAD a una entrada del reflog. */
export const refDiff = {
  target: historyRows[1].hash,
  patch:
    'diff --git a/README.md b/README.md\nindex 1111111..2222222 100644\n--- a/README.md\n+++ b/README.md\n@@ -1,2 +1,3 @@\n # Arka Git\n+Línea recuperada del reflog\n',
  truncated: false,
};

/** F-25.4: commits que ya no alcanza ninguna referencia. */
export const lostCommits = [
  {
    hash: 'f00dbabe00000000000000000000000000000001',
    shortHash: 'f00dbab',
    summary: 'wip: experimento perdido',
    authorName: 'Ana García',
    date: '2026-12-08T08:00:00+01:00',
  },
];

/** F-26: submódulos del repositorio principal. */
export const submodules = [
  {
    name: 'vendor/lib',
    path: 'vendor/lib',
    url: 'https://github.com/arka/lib.git',
    expectedCommit: historyRows[1].hash,
    currentCommit: historyRows[1].hash,
    state: 'up-to-date',
    branch: 'main',
    ahead: 0,
    behind: 2,
    depth: 0,
  },
  {
    name: 'docs/theme',
    path: 'docs/theme',
    url: 'git@github.com:arka/theme.git',
    expectedCommit: historyRows[2].hash,
    currentCommit: null,
    state: 'uninitialized',
  },
  {
    name: 'vendor/lib/deps/core',
    path: 'vendor/lib/deps/core',
    url: 'https://github.com/arka/core.git',
    expectedCommit: historyRows[3].hash,
    currentCommit: historyRows[3].hash,
    state: 'up-to-date',
    depth: 1,
  },
];

/** F-26.6: rango que traería «Actualizar al remoto» en vendor/lib. */
export const submoduleRemote = {
  path: 'vendor/lib',
  upstream: 'origin/main',
  from: historyRows[1].hash,
  to: historyRows[0].hash,
  commits: [
    { hash: historyRows[0].hash, shortHash: historyRows[0].hash.slice(0, 7), summary: 'feat: nueva API' },
    { hash: historyRows[2].hash, shortHash: historyRows[2].hash.slice(0, 7), summary: 'fix: arranque' },
  ],
  more: false,
  command: 'git submodule update --remote -- vendor/lib',
};

/** F-26: estado de Git LFS (el repo lo usa pero falta la herramienta). */
export const lfsStatus = {
  usesLfs: true,
  installed: false,
  version: null as string | null,
  patterns: ['*.psd', 'video/**'],
  files: [
    { path: 'assets/logo.psd', oid: '4d7a214614', downloaded: true, size: 12_582_912 },
    { path: 'video/intro.mp4', oid: '9e2f001ab3', downloaded: false, size: 47_185_920 },
  ],
  totalBytes: 59_768_832,
  breakdown: [
    { category: 'media', files: 1, bytes: 47_185_920 },
    { category: 'images', files: 1, bytes: 12_582_912 },
  ],
};

/** F-26.14 (#206): resultado de `git lfs fsck --dry-run` (correcto por defecto). */
export const lfsFsck = {
  ok: true,
  issues: [] as Array<{ scope: string; kind: string; detail: string }>,
  output: 'Git LFS fsck OK',
};

/** F-25.7: caducidad del reflog (valores por defecto de git). */
export const reflogExpiry = {
  reachable: { value: '90.days.ago', days: 90, never: false, isDefault: true },
  unreachable: { value: '30.days.ago', days: 30, never: false, isDefault: true },
};

/** F-25.8: qué cambiaría al recuperar `HEAD@{1}`. */
export const recoverPreview = {
  target: historyRows[1].hash,
  shortTarget: historyRows[1].hash.slice(0, 7),
  head: historyRows[0].hash,
  branch: 'develop',
  sameAsHead: false,
  files: [
    { path: 'README.md', status: 'M', additions: 1, deletions: 0 },
    { path: 'src/panel.rs', status: 'A', additions: 42, deletions: 0 },
  ],
  filesMore: false,
  leaving: [
    {
      hash: historyRows[0].hash,
      shortHash: historyRows[0].hash.slice(0, 7),
      summary: 'feat: commit que saldría de la rama',
      authorName: 'Ana García',
      date: '2026-12-08T09:20:00+01:00',
    },
  ],
  leavingMore: false,
  returning: [] as Array<Record<string, unknown>>,
  returningMore: false,
  dirty: ['src/main.rs'],
  inProgress: false,
  suggestedBackup: 'backup/develop-20261208-0930',
};

/** F-06 (#279): vista previa del reset a `HEAD~1`. */
export const resetPreview = {
  target: historyRows[1].hash,
  shortTarget: historyRows[1].hash.slice(0, 7),
  targetSummary: 'fix: destino del reset',
  head: historyRows[0].hash,
  branch: 'develop',
  sameAsHead: false,
  leaving: [
    {
      hash: historyRows[0].hash,
      shortHash: historyRows[0].hash.slice(0, 7),
      summary: 'feat: commit que saldría de la rama',
      authorName: 'Ana García',
      date: '2026-12-08T09:20:00+01:00',
    },
  ],
  leavingMore: false,
  entering: [] as Array<Record<string, unknown>>,
  enteringMore: false,
  uncommitted: ['src/main.rs'],
  inProgress: false,
};

/** F-26.10: archivos grandes fuera de LFS. */
export const largeFiles = {
  thresholdBytes: 10_485_760,
  files: [
    { path: 'assets/hero.png', size: 15_728_640, tracked: true, pattern: '*.png' },
    { path: 'dist/app.zip', size: 26_214_400, tracked: false, pattern: '*.zip' },
  ],
  more: false,
  suggestions: [
    { pattern: '*.zip', files: 1, bytes: 26_214_400 },
    { pattern: '*.png', files: 1, bytes: 15_728_640 },
  ],
};

/** F-27.3: archivos de reglas que existen (ruta → contenido exacto). */
export const rulesFiles: Record<string, string> = {
  '.gitignore': '# build\n/target/\n\n*.log\n!keep.log\n',
};

/** F-27.3: archivos que casa cada patrón en la vista previa del editor. */
export const rulesMatches: Record<string, string[]> = {
  '/target/': ['target/debug/arka'],
  '*.log': ['logs/app.log', 'logs/old.log'],
};

/** F-27.4: archivos con seguimiento que las reglas ya ignoran. */
export const trackedIgnored = {
  paths: ['logs/old.log', 'target/stale.bin'],
  more: false,
};

/** F-27: vista previa de «Ignorar» (la UI muestra lo que devuelve el backend). */
export const ignorePreview = {
  pattern: '*.log',
  file: '.gitignore',
  alreadyPresent: false,
  tracked: false,
  affected: 'logs/app.log',
};

/** F-29: hooks del repositorio (uno activo con su última salida, uno desactivado, uno sin +x). */
export const hooks = {
  dir: `${REPO}/.git/hooks`,
  managers: ['pre-commit'],
  gitHookRun: true,
  hooks: [
    {
      name: 'pre-commit',
      path: `${REPO}/.git/hooks/pre-commit`,
      active: true,
      executable: true,
      manager: 'pre-commit',
      lastRun: {
        hook: 'pre-commit',
        exitCode: 1,
        stdout: '',
        stderr: 'ruff....................Failed\nsrc/app.py:3: F401 unused import',
        durationMs: 840,
        viaGit: true,
        at: '2026-12-08T10:00:00Z',
      },
    },
    {
      name: 'post-checkout',
      path: `${REPO}/.git/hooks/post-checkout`,
      active: true,
      executable: false,
    },
    {
      name: 'pre-push',
      path: `${REPO}/.git/hooks/pre-push.disabled`,
      active: false,
      executable: true,
    },
  ],
};

/** F-29: resultado de «Ejecutar ahora». */
export const hookRun = {
  hook: 'pre-commit',
  exitCode: 0,
  stdout: 'lint ok',
  stderr: '',
  durationMs: 1500,
  viaGit: true,
  at: '2026-12-08T10:05:00Z',
};

/** F-31: firmas por hash. El primer commit está verificado y el segundo, manipulado. */
const SIGNER = 'Ana Pruebas <ana.pruebas@e2e.test>';
const FINGERPRINT = 'EFA12710B1E067127B8E4C74D0926A17F7AAABDD';
export const signatures: Record<string, Record<string, unknown>> = {
  [historyRows[0].hash]: {
    status: 'good',
    level: 'verified',
    kind: 'gpg',
    signer: SIGNER,
    key: 'D0926A17F7AAABDD',
    fingerprint: FINGERPRINT,
    primaryFingerprint: FINGERPRINT,
    trust: 'ultimate',
    date: '2026-12-08T10:00:00Z',
    explanation: 'Firma verificada: la clave es de confianza y el contenido no ha cambiado.',
  },
  [historyRows[1].hash]: {
    status: 'bad',
    level: 'invalid',
    kind: 'gpg',
    signer: SIGNER,
    key: 'D0926A17F7AAABDD',
    explanation: 'Firma inválida: el contenido no coincide con la firma.',
  },
};

export const unsignedSignature = {
  status: 'unsigned',
  level: 'unsigned',
  explanation: 'Sin firma.',
};

export const tagSignatures = [
  {
    name: 'v0.5.0',
    signature: { ...signatures[historyRows[0].hash] },
  },
];

export const trustedKeys = {
  gnupgHome: '/home/ana/.gnupg',
  gpgAvailable: true,
  gpgKeys: [
    { kind: 'gpg', id: FINGERPRINT, userIds: [SIGNER], validity: 'ultimate' },
  ],
  allowedSignersFile: '/home/ana/.ssh/allowed_signers',
  sshKeys: [
    { kind: 'ssh', id: 'ssh-ed25519 …eyFakeKey123', userIds: ['ana.pruebas@e2e.test'] },
  ],
};

/** F-30: comparación `main...develop` con ramas divergidas. */
export const compareRefs = {
  base: 'main',
  compared: 'develop',
  baseHash: historyRows[2].hash,
  comparedHash: historyRows[0].hash,
  mergeBase: historyRows[3].hash,
  ahead: 2,
  behind: 1,
  state: 'diverged',
  aheadCommits: [
    {
      hash: historyRows[0].hash,
      shortHash: historyRows[0].shortHash,
      summary: historyRows[0].summary,
      authorName: 'Ana Pruebas',
      authorEmail: 'ana.pruebas@e2e.test',
      date: '2026-12-05T09:00:00Z',
      files: ['crates/arka-ui/src/a11y.rs', 'README.md'],
    },
    {
      hash: historyRows[1].hash,
      shortHash: historyRows[1].shortHash,
      summary: historyRows[1].summary,
      authorName: 'Luis Masa',
      authorEmail: 'luis.masa@e2e.test',
      date: '2026-12-04T09:00:00Z',
      files: ['e2e/tests/a11y.spec.ts'],
    },
  ],
  behindCommits: [
    {
      hash: historyRows[2].hash,
      shortHash: historyRows[2].shortHash,
      summary: 'fix: hotfix en main',
      authorName: 'Elena Docs',
      authorEmail: 'elena.docs@e2e.test',
      date: '2026-12-03T09:00:00Z',
      files: ['README.md'],
    },
  ],
  files: [
    { path: 'crates/arka-ui/src/a11y.rs', status: 'A', additions: 96, deletions: 0 },
    { path: 'README.md', status: 'M', additions: 4, deletions: 1 },
    { path: 'e2e/tests/a11y.spec.ts', status: 'M', additions: 42, deletions: 3 },
  ],
  basePaths: ['README.md'],
  truncated: false,
};

/** F-32: claves de `~/.ssh` (nunca hay claves privadas en las fixtures). */
export const sshKeys = {
  directory: '/home/ana/.ssh',
  keys: [
    {
      name: 'id_ed25519',
      publicPath: '/home/ana/.ssh/id_ed25519.pub',
      privatePath: '/home/ana/.ssh/id_ed25519',
      keyType: 'ED25519',
      bits: 256,
      comment: 'ana.pruebas@e2e.test',
      fingerprint: 'SHA256:e2eFakeFingerprintEd25519AAAAAAAAAAAAAAAAAAA',
      loaded: true,
    },
    {
      name: 'servidor_rsa',
      publicPath: '/home/ana/.ssh/servidor_rsa.pub',
      privatePath: '/home/ana/.ssh/servidor_rsa',
      keyType: 'RSA',
      bits: 4096,
      comment: '',
      fingerprint: 'SHA256:e2eFakeFingerprintRsaBBBBBBBBBBBBBBBBBBBBBBBBB',
      loaded: false,
    },
  ],
  agent: { available: true },
  suggestedComment: 'ana.pruebas@e2e.test',
  suggestedName: 'id_ed25519_2',
};

/** F-33: archivos de la revisión (blob en el head). `docs/guia.md` ya se revisó con otro blob. */
export const reviewFiles = [
  { path: 'src/review.rs', status: 'M', additions: 12, deletions: 3, blob: 'a'.repeat(40) },
  { path: 'src/lib.rs', status: 'M', additions: 1, deletions: 0, blob: 'c'.repeat(40) },
  { path: 'docs/guia.md', status: 'A', additions: 20, deletions: 0, blob: 'd'.repeat(40) },
];

/** F-33.5/F-33.7: comentarios publicados en la PR #42 con su seguimiento. */
export const reviewComments = [
  {
    id: '101',
    path: 'src/review.rs',
    line: 1,
    side: 'right',
    body: 'Falta validar la entrada',
    commit: '9'.repeat(40),
    draft: false,
    author: 'luis',
    url: 'https://github.com/ana-e2e/arka-git/pull/42#discussion_r101',
    createdAt: '2026-12-01T10:00:00Z',
    fixStatus: 'possibly-fixed',
  },
  {
    id: '102',
    path: 'src/lib.rs',
    line: 2,
    side: 'right',
    body: '¿Hace falta que sea público?',
    commit: '9'.repeat(40),
    draft: false,
    author: 'marta',
    url: 'https://github.com/ana-e2e/arka-git/pull/42#discussion_r102',
    createdAt: '2026-12-01T11:00:00Z',
    fixStatus: 'pending',
  },
];

/** F-33.6: hallazgos de la IA ya interpretados por el backend. */
export const reviewSuggestions = [
  {
    path: 'src/review.rs',
    line: 2,
    side: 'right',
    severity: 'warning',
    message: 'El resultado no se comprueba',
    suggestion: 'Propaga el error con ?',
  },
  {
    path: 'src/lib.rs',
    line: 1,
    side: 'right',
    severity: 'info',
    message: 'Nombre poco descriptivo',
  },
];

/** F-41.2: lo que se enviaría al proveedor (sin llamar al modelo). */
export const improvementsPlan = {
  files: ['src/review.rs', 'src/lib.rs'],
  lines: 15,
  chars: 9_800,
  tokens: 2_450,
  provider: 'OpenRouter',
  model: 'openrouter/free',
  omitted: ['.env'],
  truncated: [],
  memory: true,
};

/** F-41.3/F-41.5: hallazgos y estimaciones ya interpretados por el backend. */
export const improvementsReport = {
  findings: [
    {
      id: 'f1',
      category: 'errors',
      severity: 'important',
      path: 'src/review.rs',
      startLine: 2,
      endLine: 4,
      message: 'El resultado de guardar no se comprueba',
      suggestedDiff:
        '--- a/src/review.rs\n+++ b/src/review.rs\n@@ -2,1 +2,1 @@\n-    save(x);\n+    save(x)?;\n',
      basis: 'evidence',
    },
    {
      id: 'f2',
      category: 'readability',
      severity: 'minor',
      path: 'src/lib.rs',
      startLine: 1,
      endLine: 1,
      message: 'Nombre poco descriptivo',
      basis: 'inference',
    },
    {
      id: 'f3',
      category: 'tests',
      severity: 'nit',
      path: 'src/review.rs',
      startLine: 30,
      endLine: 30,
      message: 'Falta un test del caso vacío',
      basis: 'inference',
    },
  ],
  aiEstimates: [
    {
      path: 'src/review.rs',
      startLine: 1,
      endLine: 10,
      likelihood: 'medium',
      source: 'model',
      signals: ['Comentarios que repiten el código'],
    },
  ],
  analyzed: ['src/review.rs', 'src/lib.rs'],
  omitted: ['.env'],
  truncated: [],
  headHash: 'c'.repeat(40),
  aiDetection: true,
};

// F-35: bisect guiado (malo = historyRows[0], bueno = historyRows[6]).
const bisectCommit = (row: (typeof historyRows)[number]) => ({
  hash: row.hash,
  shortHash: row.shortHash,
  summary: row.summary,
  authorName: row.authorName,
  date: row.date,
});
export const bisectInactive = {
  active: false,
  good: [],
  pending: [],
  remaining: 0,
  steps: 0,
  possibleFirstBad: [],
  log: [],
  truncated: false,
};
export const bisectActive = {
  active: true,
  originalHead: 'develop',
  current: bisectCommit(historyRows[3]),
  bad: historyRows[0].hash,
  good: [historyRows[6].hash],
  pending: historyRows.slice(1, 6).map(bisectCommit),
  remaining: 5,
  steps: 3,
  possibleFirstBad: [],
  log: [
    { verdict: 'bad', hash: historyRows[0].hash, summary: historyRows[0].summary },
    { verdict: 'good', hash: historyRows[6].hash, summary: historyRows[6].summary },
  ],
  truncated: false,
};
export const bisectDone = {
  ...bisectInactive,
  active: true,
  originalHead: 'develop',
  bad: historyRows[2].hash,
  good: [historyRows[6].hash],
  firstBad: bisectCommit(historyRows[2]),
};
export const bisectCheck = {
  goodHash: historyRows[6].hash,
  badHash: historyRows[0].hash,
  goodIsAncestor: true,
  candidates: 5,
  steps: 3,
};

/** F-38: notas de commit (`refs/notes/commits`). */
export const commitNotes = [
  {
    hash: historyRows[0].hash,
    shortHash: historyRows[0].shortHash,
    summary: historyRows[0].summary,
    authorName: historyRows[0].authorName,
    date: historyRows[0].date,
    note: 'Revisado por QA\nListo para desplegar',
  },
  {
    hash: historyRows[2].hash,
    shortHash: historyRows[2].shortHash,
    summary: historyRows[2].summary,
    authorName: historyRows[2].authorName,
    date: historyRows[2].date,
    note: 'Desplegado en producción el viernes',
  },
];

/** F-36: commits que se exportarían desde el Historial. */
export const patchExportCommits = historyRows.slice(0, 2).map((row) => ({
  hash: row.hash,
  subject: row.summary,
  authorName: row.authorName,
  authorEmail: row.authorEmail,
  date: row.date,
  files: [{ path: 'e2e/tests/a11y.spec.ts', additions: 40, deletions: 2, binary: false }],
}));

/** F-36: vista previa de dos parches de `format-patch` con un conflicto posible. */
export const patchPreview = {
  commits: [
    {
      subject: 'feat: saludo en el README',
      authorName: 'José López',
      authorEmail: 'jose@ejemplo.com',
      date: 'Tue, 1 Dec 2026 10:00:00 +0100',
      files: [{ path: 'README.md', additions: 2, deletions: 1, binary: false }],
    },
    {
      subject: 'fix: logo',
      authorName: 'José López',
      authorEmail: 'jose@ejemplo.com',
      date: 'Tue, 1 Dec 2026 11:00:00 +0100',
      files: [{ path: 'logo.png', additions: 0, deletions: 0, binary: true }],
    },
  ],
  files: [
    { path: 'README.md', additions: 2, deletions: 1, binary: false },
    { path: 'logo.png', additions: 0, deletions: 0, binary: true },
  ],
  isMailbox: true,
  applies: false,
  conflictingFiles: ['README.md'],
  checkMessage: 'error: patch failed: README.md:1\nerror: README.md: patch does not apply',
};

/** F-36: un diff sin cabeceras pegado desde el portapapeles. */
export const patchPlainPreview = {
  commits: [],
  files: [{ path: 'src/main.rs', additions: 1, deletions: 1, binary: false }],
  isMailbox: false,
  applies: true,
  conflictingFiles: [],
};

/** F-37 (#211): PNG reales de 48×32 (rojo) y 64×32 (azul) y un SVG de 32×32 para el visor. */
export const PNG_BEFORE =
  'iVBORw0KGgoAAAANSUhEUgAAADAAAAAgCAIAAADbtmxLAAAAN0lEQVR4nO3OMREAMAgEMASz4rdS6oJnyF0EpF7PKRUfCAkJCaUHQkJCQumBkJCQUHogJCS07AOLGoaX5c1NGAAAAABJRU5ErkJggg==';
export const PNG_AFTER =
  'iVBORw0KGgoAAAANSUhEUgAAAEAAAAAgCAIAAAAt/+nTAAAATUlEQVR4nO3PwQkAIBDAsJvbcVzSr0P4CEKhA6Sz9vm64YIGtKABLWhACxrQgga0oAEtaEALGtCCBrSgAS1oQAsa0IIGtKABLWhACx67av+Y8VObEk4AAAAASUVORK5CYII=';
export const SVG_ICON =
  'PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSIzMiIgaGVpZ2h0PSIzMiI+PGNpcmNsZSBjeD0iMTYiIGN5PSIxNiIgcj0iMTIiIGZpbGw9IiM5ZWNlNmEiLz48L3N2Zz4=';

const pngBlob = (path: string, data: string, width: number, size: number, hash: string) => ({
  path,
  exists: true,
  size,
  mime: 'image/png',
  kind: 'image',
  format: 'PNG',
  width,
  height: 32,
  shortHash: hash,
  data,
  tooLarge: false,
});

/**
 * F-37: lados de `vc.blob` por `<lado>|<ruta>`. `rev^` es el padre (antes) y `rev` la revisión
 * (después) en el detalle de commit; `index` y `workTree`, el antes/después de Cambios.
 */
export const blobs: Record<string, Record<string, unknown>> = {
  'rev^|assets/logo.png': pngBlob('assets/logo.png', PNG_BEFORE, 48, 112, '1a2b3c4'),
  'rev|assets/logo.png': pngBlob('assets/logo.png', PNG_AFTER, 64, 134, '5d6e7f8'),
  'rev|assets/new.svg': {
    path: 'assets/new.svg',
    exists: true,
    size: 116,
    mime: 'image/svg+xml',
    kind: 'image',
    format: 'SVG',
    width: 32,
    height: 32,
    shortHash: '9a8b7c6',
    data: SVG_ICON,
    tooLarge: false,
  },
  'rev|assets/huge.png': {
    path: 'assets/huge.png',
    exists: true,
    size: 52428800,
    mime: 'image/png',
    kind: 'image',
    format: 'PNG',
    shortHash: 'fe12dc3',
    tooLarge: true,
  },
  'rev^|media/video.psd': {
    path: 'media/video.psd',
    exists: true,
    size: 131,
    mime: 'image/vnd.adobe.photoshop',
    kind: 'lfsPointer',
    shortHash: 'aa11bb2',
    lfs: { oid: 'sha256:4d7a214614ab2935c943f9e0ff69d22eadbb8f32b1258daaa5e2ca24d17e2393', size: 1048576 },
  },
  'rev|media/video.psd': {
    path: 'media/video.psd',
    exists: true,
    size: 131,
    mime: 'image/vnd.adobe.photoshop',
    kind: 'lfsPointer',
    shortHash: 'cc33dd4',
    lfs: { oid: 'sha256:9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08', size: 2097152 },
  },
  'index|assets/model.bin': {
    path: 'assets/model.bin',
    exists: true,
    size: 2048,
    mime: 'application/octet-stream',
    kind: 'binary',
    shortHash: '0f1e2d3',
    tooLarge: false,
  },
  'workTree|assets/model.bin': {
    path: 'assets/model.bin',
    exists: true,
    size: 3584,
    mime: 'application/octet-stream',
    kind: 'binary',
    shortHash: '4c5b6a7',
    tooLarge: false,
  },
  'index|assets/logo.png': pngBlob('assets/logo.png', PNG_BEFORE, 48, 112, '1a2b3c4'),
  'workTree|assets/logo.png': pngBlob('assets/logo.png', PNG_AFTER, 64, 134, '5d6e7f8'),
};

/** F-39: configuración de git ya redactada por el backend (ningún secreto en claro). */
const GLOBAL_FILE = '/home/ana/.gitconfig';
const LOCAL_FILE = `${REPO}/.git/config`;
export const gitConfig = {
  global: [
    { key: 'user.name', value: 'Ana Pruebas', origin: GLOBAL_FILE, scope: 'global', sensitive: false, readOnly: false, effective: true },
    { key: 'pull.rebase', value: 'false', origin: GLOBAL_FILE, scope: 'global', sensitive: false, readOnly: false, effective: false },
    { key: 'core.editor', value: 'code --wait', origin: GLOBAL_FILE, scope: 'global', sensitive: false, readOnly: false, effective: true },
    { key: 'github.token', value: '••••••', origin: GLOBAL_FILE, scope: 'global', sensitive: true, readOnly: false, effective: true },
    { key: 'credential.helper', value: '••••••', origin: GLOBAL_FILE, scope: 'global', sensitive: true, readOnly: true, effective: true },
    { key: 'diff.tool', value: 'meld', origin: GLOBAL_FILE, scope: 'global', sensitive: false, readOnly: false, effective: true },
  ],
  local: [
    { key: 'pull.rebase', value: 'true', origin: LOCAL_FILE, scope: 'local', sensitive: false, readOnly: false, effective: true },
    { key: 'core.autocrlf', value: 'input', origin: LOCAL_FILE, scope: 'local', sensitive: false, readOnly: false, effective: true },
  ],
  hasLocal: true,
  effective: [
    { key: 'core.autocrlf', value: 'input', scope: 'local', sensitive: false },
    { key: 'core.editor', value: 'code --wait', scope: 'global', sensitive: false },
    { key: 'core.pager', value: 'less', scope: 'system', sensitive: false },
    { key: 'diff.tool', value: 'meld', scope: 'global', sensitive: false },
    { key: 'pull.rebase', value: 'true', scope: 'local', sensitive: false },
  ],
  conflicts: [{ key: 'pull.rebase', globalValue: 'false', localValue: 'true' }],
};

/** F-39.5: herramientas de `git difftool|mergetool --tool-help`. */
export const externalTools = {
  diffTools: [
    { name: 'meld', description: 'Use Meld (requires a graphical session)', available: true, userDefined: false },
    { name: 'vimdiff', description: 'Use Vim', available: true, userDefined: false },
    { name: 'bc', description: 'Use Beyond Compare (requires a graphical session)', available: false, userDefined: false },
  ],
  mergeTools: [
    { name: 'meld', description: 'Use Meld (requires a graphical session)', available: true, userDefined: false },
    { name: 'kdiff3', description: 'Use KDiff3 (requires a graphical session)', available: false, userDefined: false },
  ],
  diffTool: 'meld',
};

/** F-40: worktree completo por defecto (la barra de estado no muestra modo). */
export const sparseCheckout = {
  mode: 'full',
  sparse: false,
  cone: false,
  paths: [] as string[],
  topLevel: ['apps', 'docs', 'libs'],
} as Record<string, unknown>;

/** F-40: monorepo parcial (blob:none) con sparse en cono. */
export const sparseMonorepo = {
  mode: 'partial-sparse',
  sparse: true,
  cone: true,
  partialFilter: 'blob:none',
  partialRemote: 'origin',
  paths: ['apps/web', 'libs'],
  topLevel: ['apps', 'docs', 'libs'],
} as Record<string, unknown>;

/** F-43: software de terceros (Linux con brew y sin go). */
export const thirdPartyTools = [
  {
    id: 'git',
    name: 'Git',
    purpose: 'Motor de todas las operaciones de control de versiones.',
    required: true,
    installed: true,
    version: '2.47.1',
    path: '/usr/bin/git',
    docsUrl: 'https://git-scm.com/downloads',
    installMethods: [
      { id: 'apt', label: 'APT (Debian/Ubuntu)', command: 'sudo apt install git', automatic: false },
      { id: 'brew', label: 'Homebrew', command: 'brew install git', automatic: true },
    ],
  },
  {
    id: 'gh',
    name: 'GitHub CLI (gh)',
    purpose: 'Pull requests, issues, Actions y repositorios de GitHub.',
    required: false,
    installed: true,
    version: '2.63.2',
    path: '/usr/bin/gh',
    docsUrl: 'https://cli.github.com',
    installMethods: [
      { id: 'brew', label: 'Homebrew', command: 'brew install gh', automatic: true },
    ],
  },
  {
    id: 'engram',
    name: 'Engram',
    purpose:
      'Memoria persistente para agentes de IA: la vista Herramientas → Engram y las herramientas mem_* del MCP de Arka.',
    required: false,
    installed: false,
    docsUrl: 'https://github.com/Gentleman-Programming/engram/blob/main/docs/INSTALLATION.md',
    installMethods: [
      {
        id: 'brew',
        label: 'Homebrew',
        command: 'brew install gentleman-programming/tap/engram',
        automatic: true,
      },
      {
        id: 'go',
        label: 'Go (go install)',
        command: 'go install github.com/Gentleman-Programming/engram/v3/cmd/engram@latest',
        automatic: false,
      },
    ],
  },
];

/** F-44.1: Engram en marcha con observaciones del proyecto `arka-git`. */
export const engramStatus = {
  installed: true,
  running: true,
  version: '3.7.2',
  endpoint: 'http://127.0.0.1:7437',
  project: 'arka-git',
};

export const engramObservations = [
  {
    id: 111,
    kind: 'decision',
    title: 'Instalar herramientas sin shell',
    content:
      '**What**: El instalador de Software de terceros ejecuta `brew`/`go`/`winget` como programa con argumentos en array.\n\n**Why**: La constitución prohíbe pasar por un shell y los métodos con `sudo` nunca se ejecutan desde la app.\n\n**Where**: `crates/arka-infra/src/third_party.rs`; catálogo en `crates/arka-core/src/system/domain/third_party.rs`.\n\n**Learned**: Una app lanzada desde Finder hereda un `PATH` mínimo: hay que anteponer la carpeta del instalador.',
    project: 'arka-git',
    scope: 'project',
    topicKey: 'architecture/third-party-install',
    revisionCount: 2,
    createdAt: '2026-12-15 15:19:00',
  },
  {
    id: 110,
    kind: 'bugfix',
    title: 'Engram omite isError en las respuestas correctas',
    content:
      '**What**: `mem_save` devuelve `content` sin `isError` cuando va bien.\n\n**Why**: El puente MCP no debe tratar la ausencia como error.\n\n**Where**: `EngramMcpBridge::call`.',
    project: 'arka-git',
    scope: 'project',
    revisionCount: 1,
    createdAt: '2026-12-15 12:17:00',
  },
  {
    id: 108,
    kind: 'discovery',
    title: 'engram mcp responde a un lote por stdin',
    content:
      '**What**: `initialize` + `tools/call` en stdin y EOF: Engram responde y termina.\n\n**Learned**: No hace falta mantener un proceso vivo por cliente.',
    project: 'arka-git',
    scope: 'project',
    topicKey: 'discovery/engram-stdio-batch',
    revisionCount: 1,
    createdAt: '2026-12-14 18:02:00',
  },
  {
    id: 104,
    kind: 'pattern',
    title: 'Vistas de Herramientas con ViewHeader',
    content: '**What**: Cabecera común con un único «Recargar» y chip de estado.',
    project: 'arka-git',
    scope: 'project',
    revisionCount: 1,
    createdAt: '2026-12-12 09:41:00',
  },
  {
    id: 99,
    kind: 'session_summary',
    title: 'Session summary: arka-git',
    content: '## Goal\nIntegrar Engram en Arka.\n\n## Accomplished\n- Vista Engram\n- Software de terceros',
    project: 'arka-git',
    scope: 'project',
    revisionCount: 1,
    createdAt: '2026-12-11 20:30:00',
  },
  {
    id: 42,
    kind: 'decision',
    title: 'Releases con GitFlow',
    content: '**What**: Ramas `release/*` desde `develop`.',
    project: 'otro-proyecto',
    scope: 'project',
    revisionCount: 1,
    createdAt: '2026-11-02 10:00:00',
  },
];

export const fixtures = {
  thirdPartyTools,
  engramStatus,
  engramObservations,
  recents,
  snapshots,
  history: {
    rows: historyRows,
    hasMore: false,
    chips: [],
  },
  status,
  branches,
  branchDeletePreview,
  stashes: [],
  tags: branches.tags,
  repoSize,
  worktrees,
  activity,
  environment,
  settings,
  profiles,
  groups,
  aiSettings,
  ghStatus,
  ghOwners,
  ghRepositories,
  forgeAccounts,
  forgeRepositories,
  /** Pausa (ms) entre líneas de progreso simuladas de `workspace.clone`. */
  cloneStepMs: 0,
  /** #400: ms entre fases simuladas de `vc.worktree.remove` (0 = sin pausa). */
  removeWorktreeStepMs: 0,
  /** #400: el borrado se queda en «Borrando archivos…» hasta que el test lo libera. */
  removeWorktreeHold: false,
  /** #367: el rebase generado desde el grafo se para con un conflicto. */
  rebaseConflict: false,
  /** #367: ms entre pasos del rebase simulado (0 = sin pausa). */
  rebaseStepMs: 0,
  ghNotifications,
  ghPullRequests,
  ghIssues,
  repoHealth,
  repoSizeHistory,
  fsck,
  maintenance,
  sshConnections,
  sshRepositories,
  sshDirectories,
  chatPrompts: { prompts: [] },
  chatHistory: [],
  agentRun,
  agentProgress: agentProgress as unknown[],
  /** #224: pausa (ms) entre eventos de progreso del agente. */
  agentStepMs: 0,
  /** #224: deja la investigación en curso (el indicador no desaparece). */
  agentHold: false,
  chatReply: 'Hola, soy **Arka**. ¿En qué te ayudo?',
  /** #392: hallazgos estructurados que devuelve assistant.chat. */
  chatFindings: [] as Array<{
    kind: 'bug' | 'risk' | 'strength' | 'suggestion';
    title: string;
    detail: string;
    file?: string;
    line?: number;
  }>,
  /** F-21: sobrescribe campos de `memory.status` (p. ej. indexación en curso). */
  memoryStatus: {} as Record<string, unknown>,
  memoryRepoMap,
  memoryModuleMap: memoryModuleMap as Record<string, unknown>,
  memoryInsights: memoryInsights as Array<Record<string, unknown>>,
  memoryTimeline: memoryTimeline as Record<string, unknown>,
  memoryCommitReviewStatus: memoryCommitReviewStatus as Record<string, unknown>,
  memoryCommitReviewPlan: memoryCommitReviewPlan as Record<string, unknown>,
  reflog,
  undoPlan: undoPlan as Record<string, unknown>,
  refDiff: refDiff as Record<string, unknown>,
  lostCommits: lostCommits as Array<Record<string, unknown>>,
  submodules: submodules as Array<Record<string, unknown>>,
  submoduleRemote: submoduleRemote as Record<string, unknown>,
  /** F-02.3 (#428): sobrescribe los archivos de `vc.commit` (barra de cambios). */
  commitFiles: null as Array<{
    path: string;
    status: string;
    additions: number;
    deletions: number;
  }> | null,
  /** F-11 (#372): filas de `vc.fileHistory` (el mock pagina con skip/limit). */
  fileHistory,
  /** F-26.7: sobrescribe el parche de `vc.commitFileDiff` (p. ej. un puntero de submódulo). */
  commitFileDiff: null as string | null,
  /** F-26.4: rutas que ya existen (la vista previa de «Añadir» las marca). */
  existingPaths: ['src'] as string[],
  lfsStatus: lfsStatus as Record<string, unknown>,
  lfsFsck: lfsFsck as Record<string, unknown>,
  reflogExpiry: reflogExpiry as Record<string, unknown>,
  recoverPreview: recoverPreview as Record<string, unknown>,
  resetPreview: resetPreview as Record<string, unknown>,
  largeFiles: largeFiles as Record<string, unknown>,
  ignorePreview: ignorePreview as Record<string, unknown>,
  hooks: hooks as Record<string, unknown>,
  hookRun: hookRun as Record<string, unknown>,
  signatures,
  unsignedSignature: unsignedSignature as Record<string, unknown>,
  tagSignatures: tagSignatures as Array<Record<string, unknown>>,
  trustedKeys: trustedKeys as Record<string, unknown>,
  compareRefs: compareRefs as Record<string, unknown>,
  rulesFiles: rulesFiles as Record<string, string>,
  rulesMatches: rulesMatches as Record<string, string[]>,
  trackedIgnored: trackedIgnored as Record<string, unknown>,
  sshKeys: sshKeys as Record<string, unknown>,
  gitConfig: gitConfig as Record<string, unknown>,
  externalTools: externalTools as Record<string, unknown>,
  reviewFiles: reviewFiles as Array<Record<string, unknown>>,
  /** F-33.2: estado «Revisado» inicial (ruta → blob revisado). */
  reviewReviewed: { 'docs/guia.md': 'e'.repeat(40) } as Record<string, string>,
  reviewComments: reviewComments as Array<Record<string, unknown>>,
  reviewSuggestions: reviewSuggestions as Array<Record<string, unknown>>,
  /** F-35: estado inicial del bisect y los que devuelve el mock al empezar y al terminar. */
  bisectState: bisectInactive as Record<string, unknown>,
  bisectActive: bisectActive as Record<string, unknown>,
  bisectDone: bisectDone as Record<string, unknown>,
  bisectCheck: bisectCheck as Record<string, unknown>,
  /** F-38.4: commits con nota (`vc.notes.list`; `vc.notes.show` busca aquí). */
  commitNotes: commitNotes as Array<Record<string, unknown>>,
  patchExportCommits: patchExportCommits as Array<Record<string, unknown>>,
  patchPreview: patchPreview as Record<string, unknown>,
  patchPlainPreview: patchPlainPreview as Record<string, unknown>,
  /** F-37: lados de `vc.blob` (ver `blobs`). */
  blobs,
  /** F-37: rutas que `vc.fileDiff` devuelve como binarias. */
  binaryPaths: [] as string[],
  /** F-40: estado inicial de sparse checkout y archivos con cambios sin commit. */
  sparseCheckout,
  sparseDirty: [] as string[],
  /** F-41: estimación, informe y resultado de `git apply --check` de las mejoras con IA. */
  improvementsPlan: improvementsPlan as Record<string, unknown>,
  improvementsReport: improvementsReport as Record<string, unknown>,
  /** F-41: eventos (`ImprovementsProgressDto`) que emite el análisis: razonamiento y luego JSON parcial. */
  improveChunks: [
    { kind: 'thinking', chars: 900 },
    { kind: 'thinking', chars: 700 },
    ...[
      '{"findings":[{"category":"errors","severity":"important","path":"src/review.rs",',
      '"startLine":12,"message":"El resultado de guardar se ignora"},',
      '{"category":"tests","severity":"minor","path":"src/improve.rs","startLine":40,',
      '"message":"Falta un test del caso vacío"},{"category":"readability","severity":"nit",',
      '"path":"src/ui/panel.rs","startLine":8,"message":"Nombre poco descriptivo"}',
    ].map((text) => ({ kind: 'text', text })),
  ] as Array<Record<string, unknown>>,
  /** F-41: pausa (ms) entre fragmentos del análisis. */
  improveStepMs: 0,
  /** F-41: deja el análisis en curso (para comprobar o capturar el progreso). */
  improveHold: false,
  patchCheck: { ok: true, files: ['src/review.rs'] } as Record<string, unknown>,
  /** F-42: bandeja del sistema disponible y aviso «sin bandeja» pendiente. */
  backgroundInfo: { trayAvailable: true, warnNoTray: false, hidden: false },
};
