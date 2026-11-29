import type { Result } from '../../shared/domain/result';
import type { CloneRepositoryInput, InitRepositoryInput, ProjectSnapshotDto } from '../../../shared/contract';

export interface RepositoryInspector {
  inspect(path: string): Promise<Result<{ isRepository: boolean; root: string | null }>>;
  snapshot(path: string): Promise<Result<ProjectSnapshotDto>>;
}

export interface RepositoryFactory {
  init(input: InitRepositoryInput & { path: string }): Promise<Result<void>>;
  clone(input: CloneRepositoryInput & { path: string }, onProgress?: (line: string) => void, signal?: AbortSignal): Promise<Result<void>>;
  pathExists(path: string): Promise<boolean>;
  joinPath(...parts: string[]): string;
}
