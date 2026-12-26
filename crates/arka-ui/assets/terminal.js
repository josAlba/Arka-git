/*
 * Puente entre Arka (Rust/WASM) y xterm.js (F-18).
 *
 * - Monta un terminal por contenedor con FitAddon y ResizeObserver.
 * - La entrada del usuario (onData) y los cambios de tamaño se emiten como CustomEvent en el
 *   propio contenedor: `arka-term-data` y `arka-term-resize` (burbujean hasta el panel de Rust).
 *   No hay closures globales ni callbacks de Rust dentro de JS.
 * - Lee los colores del tema de las CSS vars para que la terminal siga a `data-theme`.
 * - Al desmontarse el panel (cambio de pestaña) el terminal no se destruye: `detach` lo suelta y el
 *   siguiente `create` lo vuelve a colgar con su historial. Solo `dispose` lo destruye.
 * - Guarda en búfer los datos que lleguen antes de que el contenedor esté montado.
 * - Control de flujo (#331): cada lote se escribe con `term.write(data, cb)` y, cuando xterm lo ha
 *   procesado, se emite `arka-term-ack` en `window` con los bytes UTF-8 del lote para que Rust
 *   siga leyendo el PTY. Los lotes descartados se acusan en el acto.
 *
 * Compatible con la CSP de Tauri (script-src 'self'): este fichero se carga desde `dist/` y no usa
 * `eval` ni `new Function`.
 */
(function () {
  'use strict';

  var api = window.arkaTerm || (window.arkaTerm = {});
  var terms = new Map();
  var buffers = new Map();

  function css(name, fallback) {
    try {
      var value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
      return value || fallback;
    } catch (_) {
      return fallback;
    }
  }

  function theme() {
    var bg = css('--bg-0', '#0b0e14');
    var fg = css('--fg-0', '#e6edf3');
    var accent = css('--accent', '#7aa2f7');
    var accent2 = css('--accent-2', '#bb9af7');
    var ok = css('--ok', '#3fb950');
    var warn = css('--warn', '#e0af68');
    var danger = css('--danger', '#f7768e');
    var cyan = css('--lane-5', '#2ac3de');
    var fg2 = css('--fg-2', '#7c8ba3');
    return {
      background: bg,
      foreground: fg,
      cursor: accent,
      cursorAccent: bg,
      selectionBackground: css('--bg-3', '#1e2532'),
      black: css('--bg-1', '#10141c'),
      red: danger,
      green: ok,
      yellow: warn,
      blue: accent,
      magenta: accent2,
      cyan: cyan,
      white: fg,
      brightBlack: fg2,
      brightRed: danger,
      brightGreen: ok,
      brightYellow: warn,
      brightBlue: accent,
      brightMagenta: accent2,
      brightCyan: cyan,
      brightWhite: fg
    };
  }

  function fitAddon() {
    var addon = window.FitAddon;
    if (!addon) return null;
    return addon.FitAddon || addon;
  }

  function ack(id, bytes) {
    if (!bytes) return;
    window.dispatchEvent(
      new CustomEvent('arka-term-ack', { detail: { id: id, bytes: bytes } })
    );
  }

  function writeAcked(term, id, chunk) {
    term.write(chunk.data, function () {
      ack(id, chunk.bytes);
    });
  }

  function emitResize(id, el, term) {
    el.dispatchEvent(
      new CustomEvent('arka-term-resize', {
        bubbles: true,
        detail: { id: id, cols: term.cols, rows: term.rows }
      })
    );
  }

  /* Cuelga en `el` un terminal ya creado (con su historial) y sigue su tamaño. */
  function attach(entry, el) {
    if (entry.observer) entry.observer.disconnect();
    delete entry.el._arkaTerm;
    delete entry.el._arkaFit;
    entry.el = el;
    el._arkaTerm = entry.term;
    el._arkaFit = entry.resizeNow;
    if (entry.term.element && entry.term.element.parentNode !== el) {
      el.appendChild(entry.term.element);
    }
    if (entry.observer) entry.observer.observe(el);
    setTimeout(entry.resizeNow, 0);
  }

  api.create = function (id, el) {
    if (!el) return false;
    if (terms.has(id)) {
      if (terms.get(id).el !== el) attach(terms.get(id), el);
      return true;
    }

    var TerminalCtor = window.Terminal;
    if (!TerminalCtor) {
      el.textContent = 'xterm.js no está disponible';
      return false;
    }

    var term = new TerminalCtor({
      theme: theme(),
      fontFamily: css('--mono', "'JetBrains Mono', ui-monospace, monospace"),
      fontSize: 12,
      lineHeight: 1.15,
      cursorBlink: true,
      scrollback: 5000,
      allowProposedApi: true,
      convertEol: false
    });
    var FitCtor = fitAddon();
    var fit = FitCtor ? new FitCtor() : null;
    if (fit) term.loadAddon(fit);

    term.open(el);
    // `entry.el` cambia si el panel se desmonta y se vuelve a montar.
    var entry = { term: term, fit: fit, el: el, observer: null, resizeNow: resizeNow };

    function resizeNow() {
      var el = entry.el;
      if (!el.isConnected) return;
      var rect = el.getBoundingClientRect();
      if (rect.width < 4 || rect.height < 4) return;
      if (fit) {
        try {
          fit.fit();
        } catch (_) {
          /* contenedor oculto o sin medidas */
        }
      }
      emitResize(id, el, term);
    }

    var scheduled = false;
    function schedule() {
      if (scheduled) return;
      scheduled = true;
      requestAnimationFrame(function () {
        scheduled = false;
        resizeNow();
      });
    }

    term.onData(function (data) {
      entry.el.dispatchEvent(
        new CustomEvent('arka-term-data', {
          bubbles: true,
          detail: { id: id, data: data }
        })
      );
    });

    if (typeof ResizeObserver === 'function') {
      entry.observer = new ResizeObserver(schedule);
      entry.observer.observe(el);
    }

    el._arkaTerm = term;
    el._arkaFit = resizeNow;
    terms.set(id, entry);

    var pending = buffers.get(id) || [];
    buffers.delete(id);
    for (var i = 0; i < pending.length; i++) writeAcked(term, id, pending[i]);

    setTimeout(function () {
      resizeNow();
      term.focus();
    }, 0);
    return true;
  };

  /* `bytes`: longitud UTF-8 del lote, la unidad que cuenta Rust en el control de flujo. */
  api.write = function (id, data, bytes) {
    var chunk = { data: data, bytes: bytes || 0 };
    var entry = terms.get(id);
    if (entry) {
      writeAcked(entry.term, id, chunk);
      return;
    }
    var pending = buffers.get(id) || [];
    if (pending.length < 400) {
      pending.push(chunk);
    } else {
      ack(id, chunk.bytes);
    }
    buffers.set(id, pending);
  };

  api.fit = function (id) {
    var entry = terms.get(id);
    if (!entry) return;
    if (typeof entry.el._arkaFit === 'function') {
      entry.el._arkaFit();
    } else {
      emitResize(id, entry.el, entry.term);
    }
  };

  api.focus = function (id) {
    var entry = terms.get(id);
    if (entry) entry.term.focus();
  };

  /* El panel se desmonta pero la sesión sigue: el terminal conserva su historial y su salida. */
  api.detach = function (id) {
    var entry = terms.get(id);
    if (entry && entry.observer) entry.observer.disconnect();
  };

  api.dispose = function (id) {
    var entry = terms.get(id);
    if (entry) {
      if (entry.observer) entry.observer.disconnect();
      try {
        entry.term.dispose();
      } catch (_) {
        /* ya estaba destruido */
      }
      terms.delete(id);
      delete entry.el._arkaTerm;
      delete entry.el._arkaFit;
    }
    var pending = buffers.get(id) || [];
    for (var i = 0; i < pending.length; i++) ack(id, pending[i].bytes);
    buffers.delete(id);
  };

  api.refreshTheme = function () {
    var t = theme();
    terms.forEach(function (entry) {
      try {
        entry.term.options.theme = t;
      } catch (_) {
        /* versión de xterm sin options mutables */
      }
    });
  };

  api.isReady = function (id) {
    return terms.has(id);
  };
})();
