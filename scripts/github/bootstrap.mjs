#!/usr/bin/env node
/**
 * Puesta en marcha del repositorio en GitHub (docs/sdd/09). Idempotente.
 *
 *   node scripts/github/bootstrap.mjs            → simulación (no cambia nada)
 *   node scripts/github/bootstrap.mjs --apply    → ejecuta
 *
 * Pasos: crear repo público → push main y develop → labels → milestones → issues → protección de ramas → ajustes.
 * Requiere `gh auth login`. NO lo ejecutes sin revisar antes la simulación.
 */
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const APPLY = process.argv.includes('--apply');
const REPO = process.env.ARKA_REPO ?? 'josAlba/Arka-git';
const DESCRIPTION = 'Cliente git de escritorio muy visual, guiado paso a paso y con IA (OpenRouter, Claude, OpenAI). DDD + CQRS + TDD.';
const REQUIRED_CHECKS = ['ubuntu-latest', 'macos-latest', 'windows-latest'];

const log = (m) => console.log(`${APPLY ? '▶' : '◌ (simulación)'} ${m}`);
function gh(args, input) {
  if (!APPLY) return '';
  const r = spawnSync('gh', args, { encoding: 'utf8', input });
  if (r.status !== 0) throw new Error(`gh ${args.join(' ')}\n${r.stderr}`);
  return r.stdout;
}
const ghOk = (args) => spawnSync('gh', args, { encoding: 'utf8' }).status === 0;
const git = (args) => (APPLY ? execFileSync('git', args, { stdio: 'inherit' }) : undefined);

// 0. Comprobaciones
if (!ghOk(['auth', 'status'])) {
  console.error('gh no está autenticado. Ejecuta: gh auth login');
  process.exit(1);
}
const branch = execFileSync('git', ['branch', '--show-current'], { encoding: 'utf8' }).trim();
if (branch !== 'main') {
  console.error(`Debes estar en la rama main (estás en ${branch || 'ninguna'}).`);
  if (APPLY) process.exit(1);
}
const dirty = execFileSync('git', ['status', '--porcelain'], { encoding: 'utf8' }).trim();
if (dirty) {
  console.error('Hay cambios sin commit. Haz commit antes de publicar.');
  if (APPLY) process.exit(1);
}

// 1. Repo
if (ghOk(['repo', 'view', REPO])) log(`El repo ${REPO} ya existe: se reutiliza`);
else {
  log(`Crear repo público ${REPO} y subir main`);
  gh(['repo', 'create', REPO, '--public', '--source', '.', '--remote', 'origin', '--description', DESCRIPTION, '--push']);
}
log('Subir main y crear/subir develop');
git(['push', '-u', 'origin', 'main']);
if (APPLY && spawnSync('git', ['rev-parse', '--verify', 'develop']).status !== 0) git(['branch', 'develop', 'main']);
git(['push', '-u', 'origin', 'develop']);

// 2. Labels
const labels = readFileSync('.github/labels.yml', 'utf8')
  .split('\n')
  .filter((l) => l.trim().startsWith('- {'))
  .map((l) => ({
    name: /name: '?([^',]+)'?/.exec(l)[1],
    color: /color: '([^']+)'/.exec(l)[1],
    description: /description: '([^']+)'/.exec(l)?.[1] ?? '',
  }));
for (const l of labels) {
  log(`Label ${l.name}`);
  gh(['label', 'create', l.name, '--color', l.color, '--description', l.description, '--force', '--repo', REPO]);
}

// 3. Milestones
const backlog = JSON.parse(readFileSync('.github/backlog/issues.json', 'utf8'));
const existingMilestones = APPLY ? JSON.parse(gh(['api', `repos/${REPO}/milestones?state=all&per_page=100`])).map((m) => m.title) : [];
for (const m of backlog.milestones) {
  if (existingMilestones.includes(m.title)) continue;
  log(`Milestone ${m.title}`);
  gh(['api', `repos/${REPO}/milestones`, '-f', `title=${m.title}`, '-f', `description=${m.description}`]);
}

// 4. Issues
const existingIssues = APPLY ? JSON.parse(gh(['issue', 'list', '--repo', REPO, '--state', 'all', '--limit', '500', '--json', 'title'])).map((x) => x.title) : [];
for (const issue of backlog.issues) {
  if (existingIssues.includes(issue.title)) continue;
  log(`Issue [${issue.state}] ${issue.title}`);
  const url = gh(['issue', 'create', '--repo', REPO, '--title', issue.title, '--body-file', '-', '--milestone', issue.milestone, ...issue.labels.flatMap((l) => ['--label', l])], issue.body).trim();
  if (issue.state === 'closed' && url) gh(['issue', 'close', url, '--reason', 'completed', '--comment', 'Implementado en el MVP (v0.1.0).']);
}

// 5. Protección de ramas
const protection = (reviews) =>
  JSON.stringify({
    required_status_checks: { strict: true, contexts: REQUIRED_CHECKS },
    enforce_admins: false,
    required_pull_request_reviews: { required_approving_review_count: reviews, dismiss_stale_reviews: true },
    restrictions: null,
    required_linear_history: true,
    allow_force_pushes: false,
    allow_deletions: false,
    required_conversation_resolution: true,
  });
log('Proteger main (PR + 1 aprobación + CI en 3 SO + historial lineal)');
gh(['api', '-X', 'PUT', `repos/${REPO}/branches/main/protection`, '--input', '-'], protection(1));
log('Proteger develop (PR + CI en 3 SO)');
gh(['api', '-X', 'PUT', `repos/${REPO}/branches/develop/protection`, '--input', '-'], protection(0));

// 6. Ajustes del repo
log('Activar borrado automático de ramas tras merge, Discussions y topics');
gh(['repo', 'edit', REPO, '--delete-branch-on-merge', '--enable-discussions', '--add-topic', 'git,git-client,electron,typescript,ddd,cqrs,tdd,openrouter,claude,ai']);

console.log(APPLY ? '\n✅ Repositorio listo.' : '\nSimulación terminada. Revisa la lista y ejecuta con --apply para aplicar.');
