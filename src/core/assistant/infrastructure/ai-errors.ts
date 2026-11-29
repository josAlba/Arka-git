import { DomainError } from '../../shared/domain/domain-error';

/** Traduce errores HTTP de cualquier SDK a mensajes comprensibles (F-12.1 paso 4). */
export function mapAiError(e: unknown, provider: string): DomainError {
  const status = typeof e === 'object' && e && 'status' in e ? Number((e as { status: unknown }).status) : undefined;
  const name = e instanceof Error ? e.name : '';
  if (name.includes('Abort')) return new DomainError('ai.cancelled', 'Generación cancelada');
  if (status === 401 || status === 403) return new DomainError('ai.invalid-key', `${provider}: la clave API no es válida o no tiene permisos`);
  if (status === 402) return new DomainError('ai.no-credits', `${provider}: sin crédito disponible en la cuenta`);
  if (status === 404) return new DomainError('ai.model-not-found', `${provider}: el modelo no existe o no está disponible`);
  if (status === 429) return new DomainError('ai.rate-limited', `${provider}: límite de uso alcanzado, espera un momento`);
  if (status && status >= 500) return new DomainError('ai.provider-down', `${provider} no responde ahora mismo (${status}). Prueba más tarde.`);
  if (name.includes('Connection') || name.includes('Timeout')) return new DomainError('ai.network', `No se puede conectar con ${provider}. Revisa tu conexión.`);
  return new DomainError('ai.failed', `${provider}: ${e instanceof Error ? e.message : String(e)}`);
}
