import { win32 } from 'node:path';
import { Result } from '../../shared/domain/result';
import type { GitRunner } from '../../shared/infrastructure/git-runner';
import { GitRepositoryInspector } from './git-repository-adapters';

describe('F-01.1 GitRepositoryInspector', () => {
  it('normaliza la raíz que devuelve git (C:/…) al formato del sistema (C:\\…)', async () => {
    const git = { tryExec: async () => 'C:/Users/ana/proyectos/app\n', exec: async () => Result.ok('') } as unknown as GitRunner;
    const inspector = new GitRepositoryInspector(git, undefined, { exists: async () => true, normalize: win32.resolve });
    const r = await inspector.inspect('C:\\Users\\ana\\proyectos\\app');
    expect(r).toEqual(Result.ok({ isRepository: true, root: 'C:\\Users\\ana\\proyectos\\app' }));
  });
});
