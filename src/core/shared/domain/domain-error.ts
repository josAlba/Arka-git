export interface SerializedError {
  code: string;
  message: string;
  details?: Record<string, unknown>;
}

/** Error de negocio con código estable (p. ej. `branch.invalid-name`). */
export class DomainError {
  constructor(
    readonly code: string,
    readonly message: string,
    readonly details?: Record<string, unknown>,
  ) {}

  toJSON(): SerializedError {
    return this.details
      ? { code: this.code, message: this.message, details: this.details }
      : { code: this.code, message: this.message };
  }
}
