import { Result } from '../../shared/domain/result';

export class CommitHash {
  private constructor(readonly value: string) {}

  static create(raw: string): Result<CommitHash> {
    const v = raw.trim().toLowerCase();
    if (!/^[0-9a-f]{4,64}$/.test(v)) return Result.error('commit.invalid-hash', `"${raw}" no es un hash de commit válido`);
    return Result.ok(new CommitHash(v));
  }

  get short(): string {
    return this.value.slice(0, 7);
  }

  equals(other: CommitHash): boolean {
    return this.value === other.value;
  }
}
