import type { CommandMap, CommandType, IpcResult, QueryMap, QueryType, SerializedError } from '@shared/contract';

export class ArkaError extends Error {
  constructor(readonly error: SerializedError) {
    super(error.message);
  }
  get code() {
    return this.error.code;
  }
}

const unwrap = <T>(r: IpcResult<T>): T => {
  if (r.ok) return r.value;
  throw new ArkaError(r.error);
};

export const api = {
  query: async <K extends QueryType>(type: K, payload: QueryMap[K]['payload']) => unwrap(await window.arka.query(type, payload)),
  command: async <K extends CommandType>(type: K, payload: CommandMap[K]['payload']) => unwrap(await window.arka.command(type, payload)),
  streamQuery<K extends QueryType>(type: K, payload: QueryMap[K]['payload'], onChunk: (c: string) => void) {
    const s = window.arka.stream('query', type, payload, onChunk);
    return { result: s.result.then((r) => unwrap(r as IpcResult<QueryMap[K]['result']>)), cancel: s.cancel };
  },
  streamCommand<K extends CommandType>(type: K, payload: CommandMap[K]['payload'], onChunk: (c: string) => void) {
    const s = window.arka.stream('command', type, payload, onChunk);
    return { result: s.result.then((r) => unwrap(r as IpcResult<CommandMap[K]['result']>)), cancel: s.cancel };
  },
  pickDirectory: (title?: string) => window.arka.dialog.pickDirectory(title),
  openExternal: (url: string) => window.arka.shell.openExternal(url),
  showInFolder: (path: string) => window.arka.shell.showInFolder(path),
};
