import { spawn } from 'node:child_process';

export interface ProcessOutput {
  code: number;
  stdout: string;
  stderr: string;
}

export interface RunOptions {
  cwd?: string;
  input?: string;
  env?: Record<string, string>;
  signal?: AbortSignal;
  timeoutMs?: number;
  /** Recibe cada línea de stderr (git escribe ahí el progreso) */
  onStderrLine?: (line: string) => void;
}

export interface ProcessRunner {
  run(command: string, args: string[], opts?: RunOptions): Promise<ProcessOutput>;
}

/** Ejecuta procesos SIN shell y con argumentos en array (constitución VII). */
export class NodeProcessRunner implements ProcessRunner {
  run(command: string, args: string[], opts: RunOptions = {}): Promise<ProcessOutput> {
    return new Promise((resolve) => {
      let child;
      try {
        child = spawn(command, args, {
          cwd: opts.cwd,
          env: { ...process.env, ...opts.env },
          shell: false,
          windowsHide: true,
          signal: opts.signal,
        });
      } catch (e) {
        resolve({ code: -1, stdout: '', stderr: e instanceof Error ? e.message : String(e) });
        return;
      }
      const out: Buffer[] = [];
      const err: Buffer[] = [];
      let pending = '';
      const timer = opts.timeoutMs ? setTimeout(() => child.kill('SIGTERM'), opts.timeoutMs) : null;
      child.stdout.on('data', (d: Buffer) => out.push(d));
      child.stderr.on('data', (d: Buffer) => {
        err.push(d);
        if (opts.onStderrLine) {
          pending += d.toString('utf8');
          const parts = pending.split(/[\r\n]+/);
          pending = parts.pop() ?? '';
          for (const p of parts) if (p.trim()) opts.onStderrLine(p);
        }
      });
      child.on('error', (e) => {
        if (timer) clearTimeout(timer);
        resolve({ code: -1, stdout: Buffer.concat(out).toString('utf8'), stderr: e.message });
      });
      child.on('close', (code) => {
        if (timer) clearTimeout(timer);
        if (pending.trim()) opts.onStderrLine?.(pending);
        resolve({ code: code ?? -1, stdout: Buffer.concat(out).toString('utf8'), stderr: Buffer.concat(err).toString('utf8') });
      });
      if (opts.input !== undefined) child.stdin.end(opts.input);
      else child.stdin.end();
    });
  }
}
