import { safeStorage } from 'electron';
import type { SecretStore } from '../core/assistant/application/ports';
import { JsonDocumentStore } from '../core/shared/infrastructure/json-document-store';

/** Claves cifradas con el llavero del SO (Keychain / DPAPI / libsecret) — constitución VII. */
export class SafeStorageSecretStore implements SecretStore {
  private readonly store: JsonDocumentStore<Record<string, string>>;

  constructor(file: string) {
    this.store = new JsonDocumentStore(file, {});
  }

  async get(key: string): Promise<string | null> {
    const enc = (await this.store.load())[key];
    if (!enc) return null;
    try {
      return safeStorage.decryptString(Buffer.from(enc, 'base64'));
    } catch {
      return null;
    }
  }

  async set(key: string, value: string): Promise<void> {
    if (!safeStorage.isEncryptionAvailable()) throw new Error('El cifrado del sistema no está disponible; no se puede guardar la clave de forma segura.');
    const all = await this.store.load();
    all[key] = safeStorage.encryptString(value).toString('base64');
    await this.store.save(all);
  }

  async delete(key: string): Promise<void> {
    const all = await this.store.load();
    delete all[key];
    await this.store.save(all);
  }
}
