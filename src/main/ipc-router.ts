import { ipcMain, type WebContents, type IpcMainInvokeEvent, type IpcMainEvent } from 'electron';
import { IPC, type CommandMap, type QueryMap } from '../shared/contract';
import type { Result } from '../core/shared/domain/result';
import type { DomainError } from '../core/shared/domain/domain-error';
import type { Container } from './container';

type Envelope = { type: string; payload: unknown };

function serialize(r: Result<unknown>) {
  return r.ok ? { ok: true as const, value: r.value } : { ok: false as const, error: (r.error as DomainError).toJSON?.() ?? r.error };
}

const invalid = (type: unknown) => ({ ok: false as const, error: { code: 'ipc.unknown-message', message: `Mensaje desconocido: ${String(type)}` } });

/** Router IPC: valida remitente y tipo antes de despachar al bus (ADR-0003). */
export function registerIpc(container: Container, isTrusted: (wc: WebContents) => boolean): void {
  const { queries, commands } = container;
  const running = new Map<string, AbortController>();

  const guard = (e: IpcMainInvokeEvent | IpcMainEvent) => isTrusted(e.sender);

  ipcMain.handle(IPC.query, async (e, msg: Envelope) => {
    if (!guard(e)) return invalid('sender');
    if (!msg || typeof msg.type !== 'string' || !queries.knows(msg.type)) return invalid(msg?.type);
    return serialize(await queries.dispatch(msg.type as keyof QueryMap, msg.payload as never));
  });

  ipcMain.handle(IPC.command, async (e, msg: Envelope) => {
    if (!guard(e)) return invalid('sender');
    if (!msg || typeof msg.type !== 'string' || !commands.knows(msg.type)) return invalid(msg?.type);
    return serialize(await commands.dispatch(msg.type as keyof CommandMap, msg.payload as never));
  });

  ipcMain.on(IPC.streamStart, async (e, msg: Envelope & { id: string; kind: 'query' | 'command' }) => {
    if (!guard(e) || typeof msg?.id !== 'string') return;
    const bus = msg.kind === 'command' ? commands : queries;
    const send = (data: object) => {
      if (!e.sender.isDestroyed()) e.sender.send(IPC.streamChunk, { id: msg.id, ...data });
    };
    if (!bus.knows(msg.type)) return send({ done: true, result: invalid(msg.type) });
    const controller = new AbortController();
    running.set(msg.id, controller);
    const result = await (bus as typeof queries).dispatch(msg.type as keyof QueryMap, msg.payload as never, {
      sink: (chunk) => send({ chunk }),
      signal: controller.signal,
    });
    running.delete(msg.id);
    send({ done: true, result: serialize(result) });
  });

  ipcMain.on(IPC.streamCancel, (e, id: string) => {
    if (guard(e)) running.get(id)?.abort();
  });
}
