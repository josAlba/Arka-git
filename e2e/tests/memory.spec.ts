import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { settings } from '../helpers/fixtures';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import type { TauriMockOptions } from '../helpers/tauri-mock';

/** F-21.4: pestaña Memoria con el grafo animado de la indexación. */
async function openMemory(page: Page, options: TauriMockOptions = {}) {
  await gotoProjects(page, options);
  await openMainRepo(page);
  await openRepoTab(page, /Memoria/);
  await expect(page.locator('.memory-stage')).toBeVisible();
}


test.describe('Memoria del repositorio', () => {
  test('el grafo ocupa el centro y las acciones la columna derecha', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openMemory(page);

    const stage = page.locator('.memory-stage');
    const aside = page.locator('.memory-aside');
    await expect(aside.getByRole('button', { name: /Reindexar/ })).toBeVisible();
    const stageBox = (await stage.boundingBox())!;
    const asideBox = (await aside.boundingBox())!;
    expect(asideBox.x).toBeGreaterThan(stageBox.x + stageBox.width - 1);
    // La vista ocupa todo el ancho disponible del contenido.
    const viewBox = (await page.locator('.memory-view').boundingBox())!;
    const contentBox = (await page.locator('.content').boundingBox())!;
    expect(viewBox.width).toBeGreaterThan(contentBox.width - 2);

    // Un nodo por módulo del repo map, con su nombre.
    await expect(page.locator('.mg-node.module')).toHaveCount(6);
    await expect(page.locator('.mg-node.module', { hasText: 'arka-core' })).toBeVisible();
    // En reposo el índice está completo y los carriles muestran el total real.
    await expect(page.locator('.mg-now-lane.done')).toBeVisible();
    await expect(page.locator('.mg-lane-count').nth(2)).toHaveText('940 / 940');
  });

  test('la reproducción recorre los carriles y se puede arrastrar', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page);

    const scrub = page.getByRole('slider', { name: /Línea de tiempo/ });
    await scrub.fill('300');
    await expect(page.locator('.mg-lane.current .mg-lane-name')).toContainText('Extraer');
    await expect(page.getByRole('button', { name: /Reproducir indexación/ })).toBeVisible();
    // A mitad de la extracción aún no hay símbolos centrales ni publicación.
    await expect(page.locator('.mg-node.hub.done, .mg-node.hub.active')).toHaveCount(0);
    await expect(page.locator('.mg-node.store.hidden')).toHaveCount(1);

    await scrub.fill('700');
    await expect(page.locator('.mg-lane.current .mg-lane-name')).toContainText('Enlazar');
    await expect(page.locator('.mg-node.hub.done, .mg-node.hub.active')).not.toHaveCount(0);
    await page.getByRole('tab', { name: /Actividad/ }).last().click();
    await expect(page.locator('.mg-event').first()).toBeVisible();

    await page.getByRole('button', { name: /Repetir desde el principio/ }).click();
    await expect(page.getByRole('button', { name: /Pausar reproducción/ })).toBeVisible();
  });

  test('al pulsar un símbolo central se abre su detalle', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openMemory(page);

    await page.locator('.mg-node.hub.clickable').first().click();
    await expect(page.locator('.memory-tab.active')).toContainText('Símbolos');
  });

  test('al pulsar un módulo queda seleccionado y se abre el mapa; también con teclado', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openMemory(page);

    const core = page.locator('.mg-node.module', { hasText: 'arka-core' });
    await core.click();
    await expect(core).toHaveClass(/selected/);
    await expect(page.locator('.memory-tab.active')).toContainText('Mapa');

    // Los símbolos se activan con Intro desde el teclado.
    const symbol = page.locator('.mg-node.symbol.clickable').first();
    await symbol.focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('.memory-tab.active')).toContainText('Símbolos');
    await expect(symbol).toHaveClass(/selected/);
  });

  test('solo dibuja lo indexado: sin arcos inventados y nada fuera del lienzo', async ({ page }) => {
    await page.setViewportSize({ width: 1180, height: 900 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openMemory(page);

    await expect(page.locator('.mg-link.cross')).toHaveCount(0);
    // Cada símbolo dibujado es un símbolo real con detalle (clicable).
    const symbols = page.locator('.mg-node.symbol');
    await expect(symbols).not.toHaveCount(0);
    await expect(page.locator('.mg-node.symbol:not(.clickable)')).toHaveCount(0);
    const svg = (await page.locator('.mg-svg').boundingBox())!;
    for (const node of await page.locator('.mg-node .mg-shape').all()) {
      const box = (await node.boundingBox())!;
      expect(box.x).toBeGreaterThanOrEqual(svg.x - 1);
      expect(box.x + box.width).toBeLessThanOrEqual(svg.x + svg.width + 1);
    }
  });

  test('el grafo se acerca, se mueve y se abre en grande', async ({ page }) => {
    await page.setViewportSize({ width: 1180, height: 900 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openMemory(page);

    const svg = page.locator('.mg-svg');
    const initial = await svg.getAttribute('viewBox');
    await page.getByRole('button', { name: 'Acercar' }).click();
    await expect(page.locator('.mg-zoom-level')).toHaveText('140 %');
    await expect(svg).not.toHaveAttribute('viewBox', initial!);

    // Arrastrar desplaza el encuadre.
    const zoomed = await svg.getAttribute('viewBox');
    const box = (await svg.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(box.x + box.width / 2 + 120, box.y + box.height / 2 + 40, { steps: 6 });
    await page.mouse.up();
    await expect(svg).not.toHaveAttribute('viewBox', zoomed!);

    // Encajar vuelve a mostrarlo todo.
    await page.locator('.mg-zoom-level').click();
    await expect(svg).toHaveAttribute('viewBox', initial!);

    await page.getByRole('button', { name: 'Ver en grande' }).click();
    const stage = page.locator('.memory-stage.expanded');
    await expect(stage).toBeVisible();
    const big = (await stage.boundingBox())!;
    expect(big.width).toBeGreaterThan(1100);
    await page.keyboard.press('Escape');
    await expect(stage).toHaveCount(0);
  });

  test('sin nada indexado no hay grafo sino la acción para indexar', async ({ page }) => {
    await page.setViewportSize({ width: 1180, height: 900 });
    await openMemory(page, {
      fixtures: {
        memoryStatus: {
          files: 0,
          symbols: 0,
          edges: 0,
          tests: 0,
          sizeBytes: 0,
          indexedRev: null,
          lastIndexedAt: null,
          stale: true,
          phase: 'idle',
        },
        memoryRepoMap: null,
      },
    });

    await expect(page.locator('.memory-stage.mg-empty')).toBeVisible();
    await expect(page.locator('.mg-svg')).toHaveCount(0);
    await expect(page.locator('.mg-empty')).toContainText('Todavía no hay nada indexado');
    await expect(page.getByText('Índice completo')).toHaveCount(0);
    await expect(page.locator('.mg-empty').getByRole('button', { name: /Indexar ahora/ })).toBeVisible();
    // #278: un único estado, coherente con «Última indexación», y sin cifras a cero.
    await expect(page.locator('.memory-head .health-pill')).toHaveText('Sin indexar');
    await expect(page.locator('.memory-status')).toContainText('Nunca');
    await expect(page.locator('.memory-figures')).toHaveCount(0);
  });

  test('#278 un único chip de estado: «Desactualizado» manda sobre «Cambios sin indexar»', async ({ page }) => {
    await page.setViewportSize({ width: 1180, height: 900 });
    await openMemory(page, { fixtures: { memoryStatus: { stale: true, dirty: true } } });
    const head = page.locator('.memory-head');
    await expect(head.locator('.health-pill')).toHaveCount(1);
    await expect(head.locator('.health-pill.warn')).toHaveText('Desactualizado');
    const card = page.locator('.memory-status');
    await expect(card.locator('.health-pill')).toHaveCount(0);
    const overflow = await card.evaluate((el) => el.scrollWidth - el.clientWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test('#278 al día: un solo estado y una fecha de última indexación', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page);
    await expect(page.locator('.memory-head .health-pill.ok')).toHaveText('Al día');
    await expect(page.locator('.memory-status')).not.toContainText('Nunca');
    await expect(page.locator('.memory-status')).not.toContainText('En reposo');
    await expect(page.locator('.memory-view').getByText('Sin cambios pendientes')).toHaveCount(0);
  });

  test('en directo sigue al indexador y marca el módulo en el que entra', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page, {
      fixtures: {
        memoryStatus: {
          running: true,
          phase: 'extracting',
          progress: 34,
          message: 'crates/arka-core/src/shared/bus.rs',
        },
      },
    });

    await expect(page.locator('.mg-live')).toBeVisible();
    await expect(page.locator('.mg-now')).toContainText('crates/arka-core/src/shared/bus.rs');
    await expect(page.locator('.mg-node.module.focus')).toContainText('arka-core');
    await expect(page.locator('.mg-lane.current .mg-lane-name')).toContainText('Extraer');
    await expect(page.locator('.memory-progress.live')).toBeVisible();
    // Durante la indexación no se puede reproducir ni arrastrar.
    await expect(page.getByRole('slider', { name: /Línea de tiempo/ })).toBeDisabled();
  });

  /**
   * Capturas y GIF para el PR/README. Ejecutar con:
   *   SCREENSHOTS=1 npx playwright test tests/memory.spec.ts -g capturas
   */
  test('capturas de la pestaña Memoria', async ({ browser }) => {
    test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');
    test.setTimeout(120_000);
    const out = path.resolve(process.cwd(), '../docs/images');
    const size = { width: 1600, height: 1000 };

    for (const theme of ['dark', 'light'] as const) {
      const suffix = theme === 'light' ? '-claro' : '';
      const context = await browser.newContext({ viewport: size });
      const page = await context.newPage();
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await openMemory(page, { fixtures: { settings: { ...settings, theme } } });
      await page.waitForTimeout(400);
      await page.screenshot({ path: `${out}/memoria${suffix}.png` });

      await page.getByRole('slider', { name: /Línea de tiempo/ }).fill('660');
      await page.waitForTimeout(500);
      await page.screenshot({ path: `${out}/memoria-reproduccion${suffix}.png` });
      await context.close();
    }

    // En directo (indexando): el módulo en el que entra el indexador se resalta.
    const live = await browser.newContext({ viewport: size });
    const page = await live.newPage();
    await openMemory(page, {
      fixtures: {
        settings: { ...settings, theme: 'light' },
        memoryStatus: {
          running: true,
          phase: 'extracting',
          progress: 41,
          message: 'crates/arka-infra/src/git/runner.rs',
        },
      },
    });
    await page.waitForTimeout(3000);
    await page.screenshot({ path: `${out}/memoria-en-directo-claro.png` });
    await live.close();

    // Vídeo de la repetición a 2× (se convierte a GIF con ffmpeg fuera del test).
    const video = await browser.newContext({
      viewport: { width: 1440, height: 900 },
      recordVideo: { dir: path.resolve(process.cwd(), 'test-results/memoria-video'), size: { width: 1440, height: 900 } },
    });
    const rec = await video.newPage();
    await openMemory(rec, { fixtures: { settings: { ...settings, theme: 'light' } } });
    await rec.getByRole('button', { name: /Repetir desde el principio/ }).click();
    await rec.waitForTimeout(8_600);
    await video.close();
  });
});
