import { Result } from '../../shared/domain/result';
import type { Handler } from '../../shared/application/bus';
import type { DocumentStore } from '../../shared/application/key-value-store';
import type { AppSettingsDto } from '../../../shared/contract';

export const DEFAULT_SETTINGS: AppSettingsDto = { theme: 'dark', language: 'es', gitPath: 'git', pullMode: 'merge', worktreesBaseDir: null };

export class GetSettingsHandler implements Handler<void, AppSettingsDto> {
  constructor(private readonly store: DocumentStore<AppSettingsDto>) {}
  async handle() {
    return Result.ok({ ...DEFAULT_SETTINGS, ...(await this.store.load()) });
  }
}

export class UpdateSettingsHandler implements Handler<Partial<AppSettingsDto>, void> {
  constructor(private readonly store: DocumentStore<AppSettingsDto>) {}
  async handle(p: Partial<AppSettingsDto>): Promise<Result<void>> {
    if (p.theme && !['dark', 'light', 'system'].includes(p.theme)) return Result.error('settings.invalid-theme', 'Tema no válido');
    if (p.language && !['es', 'en'].includes(p.language)) return Result.error('settings.invalid-language', 'Idioma no válido');
    if (p.pullMode && !['merge', 'rebase'].includes(p.pullMode)) return Result.error('settings.invalid-pull', 'Modo de pull no válido');
    if (p.gitPath !== undefined && !p.gitPath.trim()) return Result.error('settings.invalid-git', 'Indica la ruta de git');
    await this.store.save({ ...DEFAULT_SETTINGS, ...(await this.store.load()), ...p });
    return Result.void();
  }
}
