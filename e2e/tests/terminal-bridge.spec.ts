import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

import { expect, test } from '@playwright/test';

/**
 * F-18: puente con xterm (`assets/terminal.js`) con un DOM y un xterm mínimos, sin navegador.
 * Al cambiar de pestaña de repositorio el panel se desmonta: el terminal debe conservar su
 * historial, seguir recibiendo (y acusando) salida y volver a colgarse en el panel nuevo.
 */
const BRIDGE = join(
  dirname(fileURLToPath(import.meta.url)),
  '../../crates/arka-ui/assets/terminal.js',
);

class FakeElement {
  children: FakeElement[] = [];
  parentNode: FakeElement | null = null;
  isConnected = true;
  events: Array<{ type: string; detail: any }> = [];
  _arkaTerm?: FakeTerminal;

  appendChild(child: FakeElement) {
    if (child.parentNode) {
      child.parentNode.children = child.parentNode.children.filter((c) => c !== child);
    }
    child.parentNode = this;
    this.children.push(child);
  }
  dispatchEvent(event: { type: string; detail: any }) {
    this.events.push(event);
  }
  getBoundingClientRect() {
    return { width: 100, height: 100 };
  }
}

class FakeTerminal {
  static created = 0;
  static disposed = 0;
  element?: FakeElement;
  buffer = '';
  cols = 80;
  rows = 24;
  options = {};
  type: (data: string) => void = () => {};

  constructor() {
    FakeTerminal.created += 1;
  }
  open(el: FakeElement) {
    this.element = new FakeElement();
    el.appendChild(this.element);
  }
  onData(handler: (data: string) => void) {
    this.type = handler;
  }
  write(data: string, done?: () => void) {
    this.buffer += data;
    done?.();
  }
  focus() {}
  dispose() {
    FakeTerminal.disposed += 1;
  }
}

function loadBridge() {
  FakeTerminal.created = 0;
  FakeTerminal.disposed = 0;
  const state = { acked: 0 };
  const window: Record<string, any> = {
    Terminal: FakeTerminal,
    dispatchEvent: (event: { detail: { bytes: number } }) => {
      state.acked += event.detail.bytes;
    },
  };
  const sandbox = {
    window,
    document: { documentElement: {} },
    getComputedStyle: () => ({ getPropertyValue: () => '' }),
    requestAnimationFrame: (run: () => void) => run(),
    setTimeout: (run: () => void) => run(),
    CustomEvent: class {
      type: string;
      detail: unknown;
      constructor(type: string, init?: { detail?: unknown }) {
        this.type = type;
        this.detail = init?.detail;
      }
    },
  };
  vm.runInNewContext(readFileSync(BRIDGE, 'utf8'), sandbox);
  return { api: window.arkaTerm, state };
}

test('F-18: el terminal conserva su historial al cambiar de repositorio y volver', () => {
  const { api, state } = loadBridge();
  const first = new FakeElement();
  const second = new FakeElement();

  api.create('t1', first);
  api.write('t1', 'antes ', 6);
  api.detach('t1');
  api.write('t1', 'oculto ', 7);
  expect(state.acked, 'sin acuses el backend dejaría de leer el PTY').toBe(13);

  api.create('t1', second);
  api.write('t1', 'después', 8);

  expect(FakeTerminal.created).toBe(1);
  expect(FakeTerminal.disposed).toBe(0);
  expect(first.children).toHaveLength(0);
  expect(second.children).toHaveLength(1);
  expect(second._arkaTerm?.buffer).toBe('antes oculto después');

  // Lo que se teclea sale por el panel nuevo.
  second._arkaTerm?.type('ls');
  expect(first.events.map((e) => e.type)).not.toContain('arka-term-data');
  expect(second.events.at(-1)).toMatchObject({
    type: 'arka-term-data',
    detail: { id: 't1', data: 'ls' },
  });
});

test('F-18: cerrar la terminal sí la destruye', () => {
  const { api } = loadBridge();
  api.create('t1', new FakeElement());
  api.detach('t1');
  api.dispose('t1');
  expect(FakeTerminal.disposed).toBe(1);
  expect(api.isReady('t1')).toBe(false);
});
