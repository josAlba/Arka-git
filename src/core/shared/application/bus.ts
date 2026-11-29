import { DomainError } from '../domain/domain-error';
import { Result } from '../domain/result';

/** Canal por el que un handler emite resultados parciales (streaming IA, progreso de clonado…). */
export type StreamSink = (chunk: string) => void;

export interface HandlerContext {
  sink?: StreamSink;
  signal?: AbortSignal;
}

export type MessageMap<M> = { [K in keyof M]: { payload: unknown; result: unknown } };

export interface Handler<P, R> {
  handle(payload: P, ctx: HandlerContext): Promise<Result<R>>;
}

export interface BusMiddleware {
  after(type: string, payload: unknown, result: Result<unknown>, durationMs: number): void;
}

export type HandlerFor<M extends MessageMap<M>, K extends keyof M> = Handler<M[K]['payload'], M[K]['result']>;

/** Bus CQRS en memoria. Se instancia uno para commands y otro para queries. */
export class InMemoryBus<M extends MessageMap<M>> {
  private readonly handlers = new Map<string, Handler<unknown, unknown>>();

  constructor(
    readonly kind: 'command' | 'query',
    private readonly middlewares: BusMiddleware[] = [],
  ) {}

  register<K extends keyof M & string>(type: K, handler: HandlerFor<M, K>): this {
    if (this.handlers.has(type)) throw new Error(`Handler duplicado para ${this.kind} ${type}`);
    this.handlers.set(type, handler as Handler<unknown, unknown>);
    return this;
  }

  knows(type: string): boolean {
    return this.handlers.has(type);
  }

  async dispatch<K extends keyof M & string>(
    type: K,
    payload: M[K]['payload'],
    ctx: HandlerContext = {},
  ): Promise<Result<M[K]['result']>> {
    const handler = this.handlers.get(type);
    const started = Date.now();
    let result: Result<unknown>;
    if (!handler) {
      result = Result.error('bus.no-handler', `No hay handler para ${this.kind} "${type}"`);
    } else {
      try {
        result = await handler.handle(payload, ctx);
      } catch (e) {
        result = Result.fail(new DomainError('unexpected', e instanceof Error ? e.message : String(e)));
      }
    }
    for (const m of this.middlewares) m.after(type, payload, result, Date.now() - started);
    return result as Result<M[K]['result']>;
  }
}
