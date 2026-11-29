import { contextBridge, ipcRenderer } from 'electron';
import { IPC, type ArkaApi } from '../shared/contract';

let seq = 0;
const listeners = new Map<string, (msg: { chunk?: string; done?: boolean; result?: unknown }) => void>();
ipcRenderer.on(IPC.streamChunk, (_e, msg: { id: string; chunk?: string; done?: boolean; result?: unknown }) => listeners.get(msg.id)?.(msg));

const api: ArkaApi = {
  query: (type, payload) => ipcRenderer.invoke(IPC.query, { type, payload }),
  command: (type, payload) => ipcRenderer.invoke(IPC.command, { type, payload }),
  stream: (kind, type, payload, onChunk) => {
    const id = `s${++seq}-${Date.now()}`;
    const result = new Promise<never>((resolve) => {
      listeners.set(id, (msg) => {
        if (msg.chunk !== undefined) onChunk(msg.chunk);
        if (msg.done) {
          listeners.delete(id);
          resolve(msg.result as never);
        }
      });
    });
    ipcRenderer.send(IPC.streamStart, { id, kind, type, payload });
    return { result, cancel: () => ipcRenderer.send(IPC.streamCancel, id) };
  },
  dialog: { pickDirectory: (title) => ipcRenderer.invoke(IPC.pickDirectory, title) },
  shell: {
    openExternal: (url) => ipcRenderer.invoke(IPC.openExternal, url),
    showInFolder: (path) => ipcRenderer.invoke(IPC.showInFolder, path),
  },
};

contextBridge.exposeInMainWorld('arka', api);
