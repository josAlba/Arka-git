import { Result } from '../../shared/domain/result';

const SCP = /^[\w.-]+@([\w.-]+):(.+)$/;

export class CloneUrl {
  private constructor(
    readonly value: string,
    readonly host: string | null,
    private readonly path: string,
  ) {}

  static create(raw: string): Result<CloneUrl> {
    const v = raw.trim();
    const invalid = () => Result.error<CloneUrl>('clone.invalid-url', 'Introduce una URL https://… o git@…:… válida');
    if (!v || v.startsWith('-') || /\s/.test(v)) return invalid();

    const scp = SCP.exec(v);
    if (scp && !v.includes('://')) return Result.ok(new CloneUrl(v, scp[1]!, scp[2]!));

    if (v.startsWith('/')) return Result.ok(new CloneUrl(v, null, v));

    let url: URL;
    try {
      url = new URL(v);
    } catch {
      return invalid();
    }
    if (!['https:', 'http:', 'ssh:', 'git:', 'file:'].includes(url.protocol)) return invalid();
    if (url.protocol !== 'file:' && !url.hostname) return invalid();
    const path = url.pathname.replace(/^\/+/, '');
    if (!path) return invalid();
    return Result.ok(new CloneUrl(v, url.hostname || null, path));
  }

  get suggestedDirectoryName(): string {
    const last = this.path.replace(/\/+$/, '').split('/').pop() ?? 'repo';
    return last.replace(/\.git$/, '') || 'repo';
  }
}
