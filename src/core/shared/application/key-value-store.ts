/** Puerto de persistencia simple de documentos JSON (recientes, perfiles, ajustes…). */
export interface DocumentStore<T> {
  load(): Promise<T>;
  save(value: T): Promise<void>;
}

export class InMemoryDocumentStore<T> implements DocumentStore<T> {
  constructor(private value: T) {}
  async load(): Promise<T> {
    return structuredClone(this.value);
  }
  async save(value: T): Promise<void> {
    this.value = structuredClone(value);
  }
}
