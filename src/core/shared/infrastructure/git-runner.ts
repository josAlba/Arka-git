import { DomainError } from '../domain/domain-error';
import { Result } from '../domain/result';
import type { ProcessRunner, RunOptions } from './process-runner';

export interface CommandAudit {
  record(entry: { command: string; args: string[]; cwd?: string; code: number; durationMs: number }): void;
}

/** Traduce errores de git a códigos de dominio estables. */
export function mapGitError(stderr: string, code: number): DomainError {
  const s = stderr.trim();
  const rules: [RegExp, string, string][] = [
    [/not a git repository/i, 'git.not-a-repository', 'Esta carpeta no es un repositorio git'],
    [/Authentication failed|could not read Username|Permission denied \(publickey\)/i, 'git.auth-failed', 'Error de autenticación con el remoto. Revisa tus credenciales o claves SSH.'],
    [/\[rejected\].*\(fetch first\)|non-fast-forward|Updates were rejected/i, 'git.push-rejected', 'El remoto tiene cambios que no tienes. Haz pull antes de subir.'],
    [/has no upstream branch|no upstream configured|There is no tracking information/i, 'git.no-upstream', 'La rama no tiene rama remota asociada. Súbela con "Publicar rama".'],
    [/Your local changes .* would be overwritten/i, 'git.local-changes', 'Tienes cambios locales que se sobrescribirían. Haz commit o stash primero.'],
    [/CONFLICT|Automatic merge failed|fix conflicts/i, 'git.conflict', 'Hay conflictos que resolver.'],
    [/not fully merged/i, 'git.branch-not-merged', 'La rama no está mergeada. Usa "forzar" si estás seguro.'],
    [/already exists/i, 'git.already-exists', 'Ya existe.'],
    [/Could not resolve host|unable to access/i, 'git.network', 'No se puede conectar con el remoto. Revisa tu conexión.'],
    [/ENOENT|command not found|not recognized/i, 'git.not-installed', 'No se encuentra git. Instálalo o indica su ruta en Ajustes.'],
  ];
  for (const [re, c, msg] of rules) if (re.test(s)) return new DomainError(c, msg, { stderr: s });
  return new DomainError('git.failed', s.split('\n').filter(Boolean).pop() ?? `git terminó con código ${code}`, { stderr: s, exitCode: code });
}

export class GitRunner {
  constructor(
    private readonly runner: ProcessRunner,
    private readonly gitPath: () => string = () => 'git',
    private readonly audit?: CommandAudit,
  ) {}

  async exec(cwd: string | undefined, args: string[], opts: Omit<RunOptions, 'cwd'> & { okCodes?: number[] } = {}): Promise<Result<string>> {
    const started = Date.now();
    const fullArgs = ['-c', 'core.quotepath=false', '-c', 'color.ui=false', ...args];
    const out = await this.runner.run(this.gitPath(), fullArgs, {
      ...opts,
      cwd,
      env: { GIT_TERMINAL_PROMPT: '0', LC_ALL: 'C', GIT_OPTIONAL_LOCKS: '0', ...opts.env },
    });
    this.audit?.record({ command: 'git', args, cwd, code: out.code, durationMs: Date.now() - started });
    if (!(opts.okCodes ?? [0]).includes(out.code)) return Result.fail(mapGitError(out.stderr || out.stdout, out.code));
    return Result.ok(out.stdout);
  }

  /** Como exec, pero devuelve null si el comando falla (para consultas opcionales). */
  async tryExec(cwd: string | undefined, args: string[]): Promise<string | null> {
    const r = await this.exec(cwd, args);
    return r.ok ? r.value : null;
  }
}
