import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { fixtures, memoryCommitReviewStatus, settings } from '../helpers/fixtures';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import type { TauriMockOptions } from '../helpers/tauri-mock';

/** F-21.4: pestaña Memoria con el mapa de módulos y la historia de la rama principal. */
async function openMemory(page: Page, options: TauriMockOptions = {}) {
  await gotoProjects(page, options);
  await openMainRepo(page);
  await openRepoTab(page, /Memoria/);
  await expect(page.locator('.memory-stage')).toBeVisible();
}

function sentMessages(page: Page, type: string): Promise<Array<{ type: string; payload: unknown }>> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: Array<{ type: string; payload: unknown }> } }
      ).__ARKA_E2E__.calls.filter((call) => call.type === t),
    type,
  );
}

test.describe('Memoria del repositorio', () => {
  test('el mapa ocupa el centro y las acciones la columna derecha', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openMemory(page);

    const stage = page.locator('.memory-stage');
    const aside = page.locator('.memory-aside');
    await expect(aside.getByRole('button', { name: /Reindexar/ })).toBeVisible();
    const stageBox = (await stage.boundingBox())!;
    const asideBox = (await aside.boundingBox())!;
    expect(asideBox.x).toBeGreaterThan(stageBox.x + stageBox.width - 1);
    const viewBox = (await page.locator('.memory-view').boundingBox())!;
    const contentBox = (await page.locator('.content').boundingBox())!;
    expect(viewBox.width).toBeGreaterThan(contentBox.width - 2);

    // Un bloque por módulo del mapa, con su nombre, y sin scroll horizontal de la página.
    await expect(page.locator('.mm-module')).toHaveCount(12);
    await expect(page.locator('.mm-module', { hasText: 'memory/domain' })).toBeVisible();
    const overflow = await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth);
    expect(overflow).toBeLessThanOrEqual(0);
  });

  test('al pulsar un módulo se ve su detalle, sus dependencias y las notas de la IA', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page);

    const module = page.locator('.mm-module', { hasText: 'memory/application' });
    await module.click();
    await expect(module).toHaveClass(/selected/);
    const detail = page.locator('.mm-detail');
    await expect(detail).toContainText('memory/application');
    await expect(detail).toContainText('CommitReviewService');
    // Dependencias del módulo seleccionado resaltadas en el mapa.
    await expect(page.locator('.mm-module.related')).not.toHaveCount(0);
    // Notas de commits que tocan su carpeta (consulta filtrada por ruta).
    await expect(detail).toContainText('Integra la revisión de commits con IA');
    const sent = await sentMessages(page, 'memory.commitNotes');
    expect(sent.some((m) => (m.payload as { path?: string }).path === 'crates/arka-core/src/memory/application')).toBe(true);

    await page.keyboard.press('Escape');
    await expect(page.locator('.mm-module.selected')).toHaveCount(0);
  });

  test('los filtros atenúan los módulos que no cumplen', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page);
    await page.locator('.mm-filter', { hasText: 'Con riesgos' }).click();
    // 5 módulos con riesgos en el fixture: el resto queda atenuado, no oculto.
    await expect(page.locator('.mm-module')).toHaveCount(12);
    await expect(page.locator('.mm-module.dim')).toHaveCount(7);
  });

  test('la historia muestra las notas, las fusiones y revisa un commit sin nota', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page);
    await page.locator('.mm-viewtab', { hasText: 'Historia' }).click();

    await expect(page.locator('.mh-item')).toHaveCount(6);
    await expect(page.locator('.mh-item.merge')).toHaveCount(2);
    const dimmed = page.locator('.mh-item.dim');
    await expect(dimmed).toHaveCount(2);
    await expect(page.locator('.mh-item').first()).toContainText('screens no tiene tests de componente');

    await dimmed.first().getByRole('button', { name: /Revisar con IA/ }).click();
    const sent = await sentMessages(page, 'memory.reviewCommits');
    expect(sent.at(-1)?.payload).toMatchObject({ shas: ['e5f6071829304152'] });

    // Un chip de módulo lleva al mapa con ese módulo seleccionado.
    await page.locator('.mh-item').nth(1).locator('.mm-chip').first().click();
    await expect(page.locator('.mm-module.selected')).toContainText('memory/domain');
  });

  test('la pestaña Commits activa la revisión y el asistente estima el coste antes de confirmar', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    // Anthropic activo, como dice el plan de revisión (el selector de modelo muestra los ajustes reales).
    await openMemory(page, {
      fixtures: {
        aiSettings: {
          activeProvider: 'anthropic',
          providers: [
            {
              kind: 'anthropic',
              label: 'Anthropic',
              recommended: false,
              defaultModel: 'claude-sonnet-5-5',
              keyUrl: 'https://anthropic.example/keys',
              keyPrefix: 'sk-ant-',
              description: 'Anthropic',
              configured: true,
              model: 'claude-sonnet-5-5',
            },
          ],
          language: 'es',
          conventionalCommits: true,
        },
      },
    });
    await page.locator('.memory-aside').getByRole('tab', { name: /Commits/ }).click();
    await expect(page.locator('.memory-aside')).toContainText('3 de 30');
    await expect(page.locator('.memory-aside')).toContainText('main');

    await page.getByRole('button', { name: /Revisar historial de la rama principal/ }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByLabel(/Número de commits/).fill('20');
    await dialog.getByRole('button', { name: /Siguiente|Continuar/ }).click();
    await expect(dialog).toContainText('Ya tenían nota');
    await expect(dialog.locator('.mc-plan-model .model-switch-chip')).toHaveText('Anthropic · claude-sonnet-5-5');
    await dialog.getByRole('button', { name: /Revisar 2 commits/ }).click();
    const sent = await sentMessages(page, 'memory.reviewCommits');
    // Historial completo: sin `shas` (el contrato omite la lista vacía).
    expect(sent.at(-1)?.payload).toMatchObject({ limit: 20 });
    expect((sent.at(-1)?.payload as { shas?: string[] }).shas ?? []).toEqual([]);
  });

  test('sin IA la pestaña Commits lo explica', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openMemory(page, { fixtures: {
        memoryCommitReviewStatus: { ...memoryCommitReviewStatus, aiConfigured: false, autoEnabled: false },
      }, });
    await page.locator('.memory-aside').getByRole('tab', { name: /Commits/ }).click();
    await expect(page.locator('.memory-aside')).toContainText('La IA no está configurada');
    await expect(page.locator('.memory-aside').getByRole('button', { name: /Configurar IA/ })).toBeVisible();
  });

  test('sin índice abre Historia y permite elegir Mapa para indexar', async ({ page }) => {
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
        memoryRepoMap: {
          ...fixtures.memoryRepoMap,
          indexedRev: null,
          usedBytes: 0,
          modules: [],
          centralSymbols: [],
          entryPoints: [],
          tests: [],
          negativeFacts: [],
        },
        memoryModuleMap: { indexedRev: null, stale: true, modules: [], links: [], omitted: 0 },
      },
    });

    await expect(page.locator('#memory-tab-history')).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('#memory-panel-history')).toBeVisible();
    await expect(page.locator('.memory-aside .health-empty')).toBeVisible();
    await page.locator('#memory-tab-map').click();
    await expect(page.locator('.mg-empty')).toBeVisible();
    await expect(page.locator('.mm-module')).toHaveCount(0);
    await expect(page.locator('.mg-empty')).toContainText('Todavía no hay nada indexado');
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
  });

  test('indexando se ve una barra de progreso por fase', async ({ page }) => {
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
    const bar = page.locator('.mm-phasebar');
    await expect(bar).toBeVisible();
    await expect(bar).toContainText('crates/arka-core/src/shared/bus.rs');
    await expect(page.getByRole('progressbar')).toBeVisible();
  });

  /**
   * Capturas para el PR/README. Ejecutar con:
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

      await page.locator('.mm-module', { hasText: 'memory/application' }).click();
      await page.waitForTimeout(300);
      await page.screenshot({ path: `${out}/memoria-modulo${suffix}.png` });

      await page.locator('.mm-viewtab', { hasText: 'Historia' }).click();
      await page.locator('.memory-aside').getByRole('tab', { name: /Commits/ }).click();
      await page.waitForTimeout(400);
      await page.screenshot({ path: `${out}/memoria-historia${suffix}.png` });

      await page
        .locator('.memory-aside')
        .getByRole('button', { name: /Revisar historial de la rama principal/ })
        .click();
      const dialog = page.getByRole('dialog');
      await dialog.getByLabel(/Número de commits/).fill('50');
      await dialog.getByRole('button', { name: /Siguiente|Continuar/ }).click();
      await expect(dialog).toContainText('Ya tenían nota');
      await page.waitForTimeout(300);
      await page.screenshot({ path: `${out}/memoria-revisar${suffix}.png` });
      await context.close();
    }
  });
});
