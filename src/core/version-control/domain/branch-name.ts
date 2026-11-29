import { Result } from '../../shared/domain/result';

const FORBIDDEN = /[\s~^:?*[\\\u0000-\u001f\u007f]/;

export class BranchName {
  private constructor(readonly value: string) {}

  static create(raw: string): Result<BranchName> {
    const v = raw.trim();
    const reason = BranchName.violation(v);
    if (reason) return Result.error('branch.invalid-name', `Nombre de rama no válido: ${reason}`, { name: raw });
    return Result.ok(new BranchName(v));
  }

  private static violation(v: string): string | null {
    if (!v) return 'no puede estar vacío';
    if (v === '@') return 'no puede ser "@"';
    if (v.startsWith('-')) return 'no puede empezar por "-"';
    if (v.startsWith('/') || v.endsWith('/')) return 'no puede empezar ni terminar por "/"';
    if (v.endsWith('.') || v.endsWith('.lock')) return 'no puede terminar en "." ni ".lock"';
    if (v.includes('..') || v.includes('@{') || v.includes('//')) return 'no puede contener "..", "@{" ni "//"';
    if (FORBIDDEN.test(v)) return 'contiene espacios o caracteres no permitidos (~ ^ : ? * [ \\)';
    if (v.split('/').some((c) => c.startsWith('.'))) return 'ningún segmento puede empezar por "."';
    return null;
  }
}
