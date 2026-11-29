import { WorkingTreeStatus, type FileChange } from './working-tree-status';

const f = (path: string, index: FileChange['index'], worktree: FileChange['worktree']): FileChange => ({ path, index, worktree });

describe('F-04.1 WorkingTreeStatus', () => {
  const status = new WorkingTreeStatus([
    f('a.ts', 'modified', 'unmodified'),
    f('b.ts', 'unmodified', 'modified'),
    f('c.ts', 'added', 'modified'),
    f('d.ts', 'untracked', 'untracked'),
    f('e.ts', 'conflicted', 'conflicted'),
  ]);

  it('separa staged y unstaged (un archivo puede estar en ambos)', () => {
    expect(status.staged.map((x) => x.path)).toEqual(['a.ts', 'c.ts']);
    expect(status.unstaged.map((x) => x.path)).toEqual(['b.ts', 'c.ts', 'd.ts']);
  });
  it('detecta conflictos', () => {
    expect(status.conflicted.map((x) => x.path)).toEqual(['e.ts']);
  });
  it('isClean solo si no hay cambios', () => {
    expect(status.isClean).toBe(false);
    expect(new WorkingTreeStatus([]).isClean).toBe(true);
  });
  it('canCommit exige staged (o amend) y ningún conflicto', () => {
    expect(status.canCommit(false)).toBe(false); // hay conflicto
    expect(new WorkingTreeStatus([f('a', 'modified', 'unmodified')]).canCommit(false)).toBe(true);
    expect(new WorkingTreeStatus([]).canCommit(false)).toBe(false);
    expect(new WorkingTreeStatus([]).canCommit(true)).toBe(true);
  });
});
