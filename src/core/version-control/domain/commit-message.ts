import { Result } from '../../shared/domain/result';

export type CommitMessageWarning = 'summary-too-long' | 'summary-ends-with-period';

export interface ConventionalHeader {
  type: string;
  scope: string | null;
  breaking: boolean;
  description: string;
}

const CONVENTIONAL = /^(\w+)(?:\(([^)]+)\))?(!)?: (.+)$/;

export class CommitMessage {
  private constructor(
    readonly summary: string,
    readonly body: string,
  ) {}

  static create(summary: string, body: string): Result<CommitMessage> {
    const s = summary.trim();
    if (!s) return Result.error('commit.empty-summary', 'Escribe un resumen para el commit');
    if (s.includes('\n')) return Result.error('commit.multiline-summary', 'El resumen debe ser una sola línea');
    return Result.ok(new CommitMessage(s, body.trim()));
  }

  static parse(full: string): Result<CommitMessage> {
    const [first = '', ...rest] = full.replace(/\r\n/g, '\n').split('\n');
    return CommitMessage.create(first, rest.join('\n'));
  }

  get warnings(): CommitMessageWarning[] {
    const w: CommitMessageWarning[] = [];
    if (this.summary.length > 72) w.push('summary-too-long');
    if (this.summary.endsWith('.')) w.push('summary-ends-with-period');
    return w;
  }

  get conventional(): ConventionalHeader | null {
    const m = CONVENTIONAL.exec(this.summary);
    if (!m) return null;
    return { type: m[1]!, scope: m[2] ?? null, breaking: m[3] === '!', description: m[4]! };
  }

  toString(): string {
    return this.body ? `${this.summary}\n\n${this.body}` : this.summary;
  }
}
