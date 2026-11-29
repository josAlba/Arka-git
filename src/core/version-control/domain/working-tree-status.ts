export type FileState =
  | 'unmodified'
  | 'modified'
  | 'added'
  | 'deleted'
  | 'renamed'
  | 'copied'
  | 'typechange'
  | 'untracked'
  | 'ignored'
  | 'conflicted';

export interface FileChange {
  path: string;
  originalPath?: string;
  index: FileState;
  worktree: FileState;
}

export class WorkingTreeStatus {
  constructor(readonly files: FileChange[]) {}

  get conflicted(): FileChange[] {
    return this.files.filter((f) => f.index === 'conflicted' || f.worktree === 'conflicted');
  }

  get staged(): FileChange[] {
    return this.files.filter((f) => !this.isConflict(f) && !['unmodified', 'untracked', 'ignored'].includes(f.index));
  }

  get unstaged(): FileChange[] {
    return this.files.filter((f) => !this.isConflict(f) && !['unmodified', 'ignored'].includes(f.worktree));
  }

  get isClean(): boolean {
    return this.files.length === 0;
  }

  canCommit(amend: boolean): boolean {
    if (this.conflicted.length > 0) return false;
    return amend || this.staged.length > 0;
  }

  private isConflict(f: FileChange): boolean {
    return f.index === 'conflicted' || f.worktree === 'conflicted';
  }
}
