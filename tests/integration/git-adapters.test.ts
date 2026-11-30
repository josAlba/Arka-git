import { mkdtemp, rm, writeFile, realpath } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { NodeProcessRunner } from '../../src/core/shared/infrastructure/process-runner';
import { GitRunner } from '../../src/core/shared/infrastructure/git-runner';
import { GitBranches, GitHistoryReader, GitRemotes, GitWorkingTree } from '../../src/core/version-control/infrastructure/git-adapters';
import { GitRepositoryFactory, GitRepositoryInspector } from '../../src/core/workspace/infrastructure/git-repository-adapters';
import { GitIdentityConfig } from '../../src/core/identity/infrastructure/git-identity-config';
import { HistoryQueryHandler, CommitHandler } from '../../src/core/version-control/application/handlers';

const git = new GitRunner(new NodeProcessRunner());
const env = { GIT_AUTHOR_NAME: 'Test', GIT_AUTHOR_EMAIL: 't@x.com', GIT_COMMITTER_NAME: 'Test', GIT_COMMITTER_EMAIL: 't@x.com' };
let dir: string;

async function sh(cwd: string, ...args: string[]) {
  const r = await git.exec(cwd, args, { env });
  if (!r.ok) throw new Error(`${args.join(' ')}: ${r.error.message}`);
  return r.value;
}

beforeEach(async () => {
  dir = await realpath(await mkdtemp(join(tmpdir(), 'arka-it-')));
});
afterEach(async () => {
  await rm(dir, { recursive: true, force: true });
});

describe('Integración git (F-01, F-02, F-04, F-05, F-08, F-20)', () => {
  it('init con README/.gitignore/licencia crea commit inicial', async () => {
    const factory = new GitRepositoryFactory(git);
    const path = join(dir, 'nuevo');
    process.env.GIT_AUTHOR_NAME = 'Test';
    process.env.GIT_AUTHOR_EMAIL = 't@x.com';
    process.env.GIT_COMMITTER_NAME = 'Test';
    process.env.GIT_COMMITTER_EMAIL = 't@x.com';
    const r = await factory.init({ parentDir: dir, name: 'nuevo', path, initialBranch: 'main', gitignoreTemplate: 'Node', license: 'MIT', withReadme: true, authorName: 'Test' });
    expect(r.ok).toBe(true);
    const log = await new GitHistoryReader(git).log(path, {}, 10);
    expect(log.ok && log.value.map((e) => e.summary)).toEqual(['chore: initial commit']);
    const inspect = await new GitRepositoryInspector(git).inspect(path);
    expect(inspect.ok && inspect.value).toEqual({ isRepository: true, root: path });
  });

  it('staging, commit, historial con local vs remoto y ramas', async () => {
    const remote = join(dir, 'remote.git');
    const repo = join(dir, 'repo');
    await sh(dir, 'init', '--bare', '-b', 'main', remote);
    await sh(dir, 'clone', remote, repo);
    await sh(repo, 'config', 'user.name', 'Test');
    await sh(repo, 'config', 'user.email', 't@x.com');

    const wt = new GitWorkingTree(git);
    await writeFile(join(repo, 'a b.txt'), 'hola\n');
    let st = await wt.status(repo);
    expect(st.ok && st.value.files).toEqual([{ path: 'a b.txt', index: 'untracked', worktree: 'untracked' }]);

    await wt.stage(repo, ['a b.txt']);
    const c1 = await new CommitHandler(wt).handle({ repo, summary: 'feat: primero', body: 'cuerpo', amend: false });
    expect(c1.ok).toBe(true);
    const remotes = new GitRemotes(git);
    expect((await remotes.push(repo, true)).ok).toBe(true);

    await writeFile(join(repo, 'a b.txt'), 'adiós\n');
    await wt.stage(repo, ['a b.txt']);
    await new CommitHandler(wt).handle({ repo, summary: 'fix: segundo', body: '', amend: false });

    st = await wt.status(repo);
    expect(st.ok && st.value).toMatchObject({ branch: 'main', upstream: 'origin/main', ahead: 1, behind: 0, files: [] });

    const page = await new HistoryQueryHandler(new GitHistoryReader(git)).handle({ repo, filter: {}, skip: 0, limit: 50 });
    expect(page.ok).toBe(true);
    if (!page.ok) return;
    expect(page.value.rows.map((r) => [r.summary, r.unpushed])).toEqual([
      ['fix: segundo', true],
      ['feat: primero', false],
    ]);
    expect(page.value.rows[0]!.refs).toContainEqual({ name: 'main', kind: 'local', location: 'local', isCurrent: true });
    expect(page.value.rows[1]!.refs).toContainEqual({ name: 'origin/main', kind: 'remote', location: 'remote' });

    const filtered = await new HistoryQueryHandler(new GitHistoryReader(git)).handle({ repo, filter: { text: 'SEGUNDO' }, skip: 0, limit: 50 });
    expect(filtered.ok && filtered.value.rows.map((r) => r.summary)).toEqual(['fix: segundo']);

    const detail = await new GitHistoryReader(git).commitDetail(repo, 'HEAD');
    expect(detail.ok && detail.value.files).toEqual([{ status: 'M', path: 'a b.txt', additions: 1, deletions: 1 }]);

    const branches = new GitBranches(git);
    expect((await branches.create(repo, 'feature/x', 'main', true)).ok).toBe(true);
    const list = await branches.list(repo);
    expect(list.ok && list.value.local.find((b) => b.isCurrent)?.shortName).toBe('feature/x');
    expect(list.ok && list.value.local.find((b) => b.shortName === 'main')).toMatchObject({ ahead: 1, behind: 0, counterpart: true });
    expect((await branches.checkout(repo, 'main')).ok).toBe(true);
    expect((await branches.delete(repo, 'feature/x', false)).ok).toBe(true);
  });

  it('commit rechazado por nada en staged no ejecuta git commit', async () => {
    await sh(dir, 'init', '-b', 'main');
    const r = await new CommitHandler(new GitWorkingTree(git)).handle({ repo: dir, summary: 'x', body: '', amend: false });
    expect(!r.ok && r.error.code).toBe('commit.nothing-staged');
  });

  it('historial vacío en un repo sin commits', async () => {
    await sh(dir, 'init', '-b', 'main');
    const log = await new GitHistoryReader(git).log(dir, {}, 10);
    expect(log.ok && log.value).toEqual([]);
  });

  it('descartar cambios y unstage', async () => {
    await sh(dir, 'init', '-b', 'main');
    await writeFile(join(dir, 'f.txt'), '1\n');
    await sh(dir, 'add', 'f.txt');
    await sh(dir, 'commit', '-m', 'init');
    await writeFile(join(dir, 'f.txt'), '2\n');
    await writeFile(join(dir, 'nuevo.txt'), 'x\n');
    const wt = new GitWorkingTree(git);
    await wt.stage(dir, ['f.txt']);
    await wt.unstage(dir, ['f.txt']);
    let st = await wt.status(dir);
    expect(st.ok && st.value.files.find((f) => f.path === 'f.txt')).toMatchObject({ index: 'unmodified', worktree: 'modified' });
    expect((await wt.discard(dir, ['f.txt', 'nuevo.txt'])).ok).toBe(true);
    st = await wt.status(dir);
    expect(st.ok && st.value.files).toEqual([]);
    expect((await wt.discard(dir, ['../fuera'])).ok).toBe(false);
  });

  it('F-04.1 el diff de un archivo nuevo sin seguimiento muestra su contenido', async () => {
    await sh(dir, 'init', '-b', 'main');
    await writeFile(join(dir, 'nuevo.txt'), 'hola\nmundo\n');
    const d = await new GitWorkingTree(git).diff(dir, 'nuevo.txt', false);
    expect(d.ok).toBe(true);
    expect(d.ok && d.value).toContain('+hola');
    expect(d.ok && d.value).toContain('+mundo');
  });

  it('F-02.3 el detalle de un merge muestra los cambios respecto al primer padre', async () => {
    await sh(dir, 'init', '-b', 'main');
    await writeFile(join(dir, 'a.txt'), '1\n');
    await sh(dir, 'add', 'a.txt');
    await sh(dir, 'commit', '-m', 'base');
    await sh(dir, 'switch', '-c', 'feature');
    await writeFile(join(dir, 'login.ts'), 'x\ny\n');
    await sh(dir, 'add', 'login.ts');
    await sh(dir, 'commit', '-m', 'login');
    await sh(dir, 'switch', 'main');
    await sh(dir, 'merge', '--no-ff', 'feature', '-m', 'merge');
    const reader = new GitHistoryReader(git);
    const detail = await reader.commitDetail(dir, 'HEAD');
    expect(detail.ok && detail.value.files).toEqual([{ status: 'A', path: 'login.ts', additions: 2, deletions: 0 }]);
    const diff = await reader.commitFileDiff(dir, 'HEAD', 'login.ts');
    expect(diff.ok && diff.value).toContain('+y');
  });

  it('F-20 aplicar perfil escribe la identidad local', async () => {
    await sh(dir, 'init', '-b', 'main');
    const id = new GitIdentityConfig(git);
    const r = await id.writeLocal(dir, { id: '1', label: 'Trabajo', userName: 'Ana', email: 'ana@empresa.com', signByDefault: false, color: 0 });
    expect(r.ok).toBe(true);
    const read = await id.read(dir);
    expect(read.ok && read.value.local).toEqual({ userName: 'Ana', email: 'ana@empresa.com' });
  });

  it('snapshot de proyecto', async () => {
    await sh(dir, 'init', '-b', 'main');
    await writeFile(join(dir, 'f.txt'), '1\n');
    await sh(dir, 'add', 'f.txt');
    await sh(dir, 'commit', '-m', 'init');
    await writeFile(join(dir, 'g.txt'), '1\n');
    const s = await new GitRepositoryInspector(git).snapshot(dir);
    expect(s.ok && s.value).toMatchObject({ exists: true, branch: 'main', dirtyCount: 1, lastCommit: { summary: 'init' } });
    expect(s.ok && s.value.recentActivity.at(-1)).toBe(1);
  });
});
