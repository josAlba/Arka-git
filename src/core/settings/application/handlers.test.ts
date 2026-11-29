import { InMemoryDocumentStore } from '../../shared/application/key-value-store';
import type { AppSettingsDto } from '../../../shared/contract';
import { DEFAULT_SETTINGS, GetSettingsHandler, UpdateSettingsHandler } from './handlers';

describe('F-14 Ajustes', () => {
  it('mezcla valores por defecto y actualiza parcialmente', async () => {
    const store = new InMemoryDocumentStore<AppSettingsDto>({} as AppSettingsDto);
    expect((await new GetSettingsHandler(store).handle()).ok).toBe(true);
    await new UpdateSettingsHandler(store).handle({ theme: 'light' });
    const r = await new GetSettingsHandler(store).handle();
    expect(r.ok && r.value).toEqual({ ...DEFAULT_SETTINGS, theme: 'light' });
  });
  it('valida valores', async () => {
    const store = new InMemoryDocumentStore<AppSettingsDto>(DEFAULT_SETTINGS);
    expect((await new UpdateSettingsHandler(store).handle({ theme: 'neon' as never })).ok).toBe(false);
    expect((await new UpdateSettingsHandler(store).handle({ gitPath: ' ' })).ok).toBe(false);
  });
});
