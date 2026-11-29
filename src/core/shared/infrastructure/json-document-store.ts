import { mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import type { DocumentStore } from '../application/key-value-store';

/** Persistencia JSON con escritura atómica (tmp + rename). */
export class JsonDocumentStore<T> implements DocumentStore<T> {
  constructor(
    private readonly file: string,
    private readonly defaults: T,
  ) {}

  async load(): Promise<T> {
    try {
      return JSON.parse(await readFile(this.file, 'utf8')) as T;
    } catch {
      return structuredClone(this.defaults);
    }
  }

  async save(value: T): Promise<void> {
    await mkdir(dirname(this.file), { recursive: true });
    const tmp = `${this.file}.${process.pid}.tmp`;
    await writeFile(tmp, JSON.stringify(value, null, 2), 'utf8');
    await rename(tmp, this.file);
  }
}
