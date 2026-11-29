import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join, relative } from 'node:path';

/** Reglas de dependencia (docs/sdd/03): el dominio es puro, la aplicación no ve infraestructura, el renderer solo ve @shared. */
const root = join(__dirname, '../../src');

function files(dir: string): string[] {
  return readdirSync(dir).flatMap((f) => {
    const p = join(dir, f);
    return statSync(p).isDirectory() ? files(p) : /\.(ts|tsx)$/.test(f) && !/\.test\./.test(f) ? [p.replace(/\\/g, '/')] : [];
  });
}

const imports = (file: string) => [...readFileSync(file, 'utf8').matchAll(/from\s+['"]([^'"]+)['"]/g)].map((m) => m[1]!);
const all = files(root);
if (all.length < 20) throw new Error('No se encontraron fuentes: revisa la ruta del test de arquitectura');
const rel = (f: string) => relative(root, f).replace(/\\/g, '/');

describe('Arquitectura (constitución III y V)', () => {
  it('el dominio no importa Node, Electron, React, aplicación ni infraestructura', () => {
    const offenders = all
      .filter((f) => /\/domain\//.test(f))
      .flatMap((f) => imports(f).filter((i) => /^node:|^electron$|^react|\/application\/|\/infrastructure\//.test(i)).map((i) => `${rel(f)} → ${i}`));
    expect(offenders).toEqual([]);
  });

  it('la aplicación no importa infraestructura ni frameworks', () => {
    const offenders = all
      .filter((f) => /\/application\//.test(f) && !/fakes\.ts$/.test(f))
      .flatMap((f) => imports(f).filter((i) => /\/infrastructure\/|^electron$|^react|^node:/.test(i)).map((i) => `${rel(f)} → ${i}`));
    expect(offenders).toEqual([]);
  });

  it('el renderer solo importa @shared (contrato) y su propio código', () => {
    const offenders = all
      .filter((f) => rel(f).startsWith('renderer/'))
      .flatMap((f) => imports(f).filter((i) => /core\/|\/main\/|^electron$|^node:|^@core/.test(i)).map((i) => `${rel(f)} → ${i}`));
    expect(offenders).toEqual([]);
  });

  it('solo el composition root instancia adaptadores de infraestructura', () => {
    const offenders = all
      .filter((f) => !rel(f).startsWith('main/') && !/\/infrastructure\//.test(f))
      .flatMap((f) => imports(f).filter((i) => /\/infrastructure\//.test(i)).map((i) => `${rel(f)} → ${i}`));
    expect(offenders).toEqual([]);
  });

  it('nadie usa shell: true al lanzar procesos', () => {
    const offenders = all.filter((f) => /shell:\s*true/.test(readFileSync(f, 'utf8'))).map(rel);
    expect(offenders).toEqual([]);
  });
});
