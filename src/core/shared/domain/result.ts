import { DomainError } from './domain-error';

export type Ok<T> = { readonly ok: true; readonly value: T };
export type Fail<E = DomainError> = { readonly ok: false; readonly error: E };
export type Result<T, E = DomainError> = Ok<T> | Fail<E>;

export const Result = {
  ok<T>(value: T): Ok<T> {
    return { ok: true, value };
  },
  void(): Ok<void> {
    return { ok: true, value: undefined };
  },
  fail<T = never, E = DomainError>(error: E): Result<T, E> {
    return { ok: false, error };
  },
  error<T = never>(code: string, message: string, details?: Record<string, unknown>): Result<T> {
    return { ok: false, error: new DomainError(code, message, details) };
  },
  map<T, U, E>(r: Result<T, E>, fn: (value: T) => U): Result<U, E> {
    return r.ok ? { ok: true, value: fn(r.value) } : r;
  },
  async flatMapAsync<T, U, E>(r: Result<T, E>, fn: (value: T) => Promise<Result<U, E>>): Promise<Result<U, E>> {
    return r.ok ? fn(r.value) : r;
  },
  combine<T, E>(results: Result<T, E>[]): Result<T[], E> {
    const values: T[] = [];
    for (const r of results) {
      if (!r.ok) return r;
      values.push(r.value);
    }
    return { ok: true, value: values };
  },
};
