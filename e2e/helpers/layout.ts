import type { Page } from '@playwright/test';

/**
 * #250: detector de defectos de maquetación sin comparar píxeles.
 *
 * Recorre los elementos visibles de `scope` y devuelve los problemas geométricos:
 * - `page-hscroll`: la página entera tiene scroll horizontal;
 * - `spill`: el contenido se sale de su caja (`overflow: visible`) y puede pisar al vecino;
 * - `clipped`: texto recortado (`overflow: hidden`) sin elipsis ni `title`;
 * - `overlap`: dos textos o chips visibles se cruzan en la misma capa;
 * - `zero-width`: un texto que se pinta con 0 px de ancho (p. ej. un nombre que el flex
 *   ha encogido del todo, #270).
 *
 * Es determinista: solo lee cajas y estilos calculados. Los elementos con
 * `data-layout-ignore` (y sus descendientes) se ignoran.
 */
export interface LayoutIssue {
  kind:
    | 'page-hscroll'
    | 'spill'
    | 'clipped'
    | 'overlap'
    | 'zero-width'
    | 'ellipsis-no-title'
    | 'button-wrap';
  where: string;
  detail: string;
}

export interface LayoutOptions {
  /** Añade comprobaciones informativas (elipsis sin `title`, botones partidos). */
  extended?: boolean;
  /** Tolerancia en píxeles. */
  tolerance?: number;
  /**
   * Contenedores que recortan a propósito (documentado en su CSS): ni ellos ni su
   * contenido cuentan como desborde. Los solapes se siguen comprobando.
   */
  allowClip?: string[];
}

export async function findLayoutIssues(
  page: Page,
  scope = 'body',
  options: LayoutOptions = {},
): Promise<LayoutIssue[]> {
  return page.evaluate(
    ({ scope, extended, tol, allowClip }) => {
      type Issue = { kind: string; where: string; detail: string };
      const issues: Issue[] = [];
      const root = document.querySelector(scope);
      if (!root) return issues;

      const IGNORE = 'svg, canvas, .xterm, [data-layout-ignore], script, style, template';
      const label = (el: Element): string => {
        const cls = [...el.classList].slice(0, 3).join('.');
        const text = (el.textContent ?? '').trim().replace(/\s+/g, ' ').slice(0, 40);
        return `${el.tagName.toLowerCase()}${cls ? `.${cls}` : ''}${text ? ` «${text}»` : ''}`;
      };
      const styleOf = new Map<Element, CSSStyleDeclaration>();
      const cs = (el: Element) => {
        let s = styleOf.get(el);
        if (!s) {
          s = getComputedStyle(el);
          styleOf.set(el, s);
        }
        return s;
      };
      const visible = (el: Element): boolean => {
        const r = el.getBoundingClientRect();
        if (r.width < 2 || r.height < 2) return false;
        const s = cs(el);
        if (s.visibility === 'hidden' || s.display === 'none') return false;
        if (s.position === 'absolute' && s.clip !== 'auto' && s.clip !== '') return false;
        for (let a: Element | null = el; a; a = a.parentElement) {
          if (Number(cs(a).opacity) < 0.05) return false;
        }
        return true;
      };
      const hasTooltip = (el: Element): boolean => {
        for (let a: Element | null = el, i = 0; a && i < 4; a = a.parentElement, i++) {
          if (a.getAttribute('title') || a.getAttribute('data-tooltip')) return true;
        }
        return false;
      };
      const ownText = (el: Element) =>
        [...el.childNodes].some((n) => n.nodeType === 3 && (n.textContent ?? '').trim() !== '');

      if (document.documentElement.scrollWidth > window.innerWidth + tol) {
        issues.push({
          kind: 'page-hscroll',
          where: 'html',
          detail: `scrollWidth ${document.documentElement.scrollWidth} > ${window.innerWidth}`,
        });
      }

      const all = [...root.querySelectorAll('*')].filter(
        (el) => !el.closest(IGNORE) && visible(el),
      );

      // #270: textos aplastados a 0 px. `visible` los descarta por tamaño, así que se
      // buscan aparte: el elemento se pinta (tiene alto y ningún ancestro lo oculta) pero
      // su caja no tiene ancho. Solo cuenta el primero que se aplasta, no sus hijos. Los
      // contenedores que recortan a propósito (`allowClip`) se respetan también aquí.
      for (const el of root.querySelectorAll('*')) {
        if (el.closest(IGNORE) || !ownText(el)) continue;
        if (allowClip && el.closest(allowClip)) continue;
        const r = el.getBoundingClientRect();
        if (r.width >= 1 || r.height < 2) continue;
        const s = cs(el);
        if (s.display === 'none' || s.visibility === 'hidden') continue;
        if (s.position === 'absolute' || s.position === 'fixed') continue;
        let hidden = false;
        for (let a: Element | null = el; a; a = a.parentElement) {
          const as = cs(a);
          if (as.display === 'none' || Number(as.opacity) < 0.05) {
            hidden = true;
            break;
          }
        }
        if (hidden) continue;
        const parent = el.parentElement;
        if (parent && parent.getBoundingClientRect().width < 1) continue;
        issues.push({ kind: 'zero-width', where: label(el), detail: 'texto con 0px de ancho' });
      }

      // Desbordes horizontales: nos quedamos con el elemento más profundo.
      const flagged: Array<{ el: Element; kind: string; detail: string }> = [];
      for (const el of all) {
        if (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el instanceof HTMLSelectElement) {
          continue;
        }
        if (allowClip && el.closest(allowClip)) continue;
        const over = el.scrollWidth - el.clientWidth;
        if (el.clientWidth === 0 || over <= tol) continue;
        const s = cs(el);
        if (s.overflowX === 'auto' || s.overflowX === 'scroll') continue;
        if (s.display === 'inline') continue;
        // Solo cuenta el texto que sobresale (los iconos y adornos no).
        const box = el.getBoundingClientRect();
        let textOut = 0;
        const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
        for (let n = walker.nextNode(); n; n = walker.nextNode()) {
          if (!(n.textContent ?? '').trim() || n.parentElement?.closest(IGNORE)) continue;
          // Lo que ya recorta un descendiente (p. ej. una elipsis) no sobresale.
          let clipL = -Infinity;
          let clipR = Infinity;
          for (let a = n.parentElement; a && a !== el; a = a.parentElement) {
            if (cs(a).overflowX === 'visible') continue;
            const c = a.getBoundingClientRect();
            clipL = Math.max(clipL, c.left);
            clipR = Math.min(clipR, c.right);
          }
          const range = document.createRange();
          range.selectNodeContents(n);
          for (const r of range.getClientRects()) {
            if (r.width < 1 || r.height < 1) continue;
            const left = Math.max(r.left, clipL);
            const right = Math.min(r.right, clipR);
            if (right - left < 1) continue;
            textOut = Math.max(textOut, right - box.right, box.left - left);
          }
        }
        if (textOut <= tol) continue;
        if (s.overflowX === 'visible') {
          flagged.push({ el, kind: 'spill', detail: `contenido ${over}px más ancho que su caja` });
        } else if (s.textOverflow !== 'ellipsis' && !hasTooltip(el)) {
          flagged.push({ el, kind: 'clipped', detail: `${over}px recortados sin elipsis ni title` });
        } else if (extended && s.textOverflow === 'ellipsis' && !hasTooltip(el)) {
          flagged.push({ el, kind: 'ellipsis-no-title', detail: `${over}px con elipsis y sin title` });
        }
      }
      for (const f of flagged) {
        const deeper = flagged.some((o) => o !== f && o.kind === f.kind && f.el.contains(o.el));
        // Un `spill` cuyo exceso está contenido por un ancestro que recorta no se ve.
        if (!deeper) issues.push({ kind: f.kind, where: label(f.el), detail: f.detail });
      }

      // Solapes: textos hoja y chips en la misma capa (ancestro fijo/absoluto/sticky).
      const layerOf = (el: Element): Element | null => {
        for (let a: Element | null = el; a; a = a.parentElement) {
          const p = cs(a).position;
          if (p === 'fixed' || p === 'absolute' || p === 'sticky') return a;
        }
        return null;
      };
      const CHIP = /(^|-)(chip|badge|pill|tag|count)($|-)/;
      const boxes: Array<{ el: Element; r: DOMRect; layer: Element | null }> = [];
      for (const el of all) {
        const isChip = [...el.classList].some((c) => CHIP.test(c));
        if (!isChip && !ownText(el)) continue;
        let r = el.getBoundingClientRect();
        if (!isChip) {
          // Caja real del texto, no la del bloque (que puede ocupar toda la fila).
          const range = document.createRange();
          range.selectNodeContents(el);
          const tr = range.getBoundingClientRect();
          if (tr.width >= 2 && tr.height >= 2) r = tr;
        }
        // Lo que recorta un ancestro (o el propio elemento) no se ve: no puede solaparse.
        let left = r.left;
        let right = r.right;
        let top = r.top;
        let bottom = r.bottom;
        for (let a: Element | null = el; a && a !== document.body; a = a.parentElement) {
          const s = cs(a);
          if (s.overflowX === 'visible' && s.overflowY === 'visible') continue;
          const c = a.getBoundingClientRect();
          left = Math.max(left, c.left);
          right = Math.min(right, c.right);
          top = Math.max(top, c.top);
          bottom = Math.min(bottom, c.bottom);
        }
        if (right - left < 2 || bottom - top < 2) continue;
        r = new DOMRect(left, top, right - left, bottom - top);
        boxes.push({ el, r, layer: layerOf(el) });
      }
      const seen = new Set<string>();
      for (let i = 0; i < boxes.length; i++) {
        for (let j = i + 1; j < boxes.length; j++) {
          const a = boxes[i];
          const b = boxes[j];
          if (a.layer !== b.layer) continue;
          if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
          const w = Math.min(a.r.right, b.r.right) - Math.max(a.r.left, b.r.left);
          const h = Math.min(a.r.bottom, b.r.bottom) - Math.max(a.r.top, b.r.top);
          if (w > tol + 4 && h > tol + 4) {
            const key = `${label(a.el)}|${label(b.el)}`;
            if (seen.has(key)) continue;
            seen.add(key);
            issues.push({
              kind: 'overlap',
              where: label(a.el),
              detail: `se cruza ${Math.round(w)}×${Math.round(h)}px con ${label(b.el)}`,
            });
          }
        }
      }

      if (extended) {
        for (const el of all) {
          if (!el.matches('button, .btn, [role="tab"], [role="menuitem"]')) continue;
          const text = (el.textContent ?? '').trim();
          if (!text || text.length > 48) continue;
          // Un mismo texto partido en varias líneas (no bloques apilados a propósito).
          const walker = document.createTreeWalker(el, NodeFilter.SHOW_TEXT);
          for (let n = walker.nextNode(); n; n = walker.nextNode()) {
            if (!(n.textContent ?? '').trim()) continue;
            const range = document.createRange();
            range.selectNodeContents(n);
            const tops = new Set(
              [...range.getClientRects()].filter((r) => r.width > 1).map((r) => Math.round(r.top / 6)),
            );
            if (tops.size > 1) {
              issues.push({ kind: 'button-wrap', where: label(el), detail: `«${(n.textContent ?? '').trim().slice(0, 30)}» en ${tops.size} líneas` });
              break;
            }
          }
        }
      }
      return issues;
    },
    {
      scope,
      extended: options.extended ?? false,
      tol: options.tolerance ?? 1,
      allowClip: (options.allowClip ?? []).join(', '),
    },
  );
}
