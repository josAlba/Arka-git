import { expect, test, type Page } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { repoHealth, repoSize, repoSizeHistory, settings } from '../helpers/fixtures';
import type { TauriMockOptions } from '../helpers/tauri-mock';

/** F-17.2: pestaña Salud del repositorio como dashboard. */
async function openHealth(page: Page, options: TauriMockOptions = {}) {
  await gotoProjects(page, options);
  await openMainRepo(page);
  await page.getByRole('tab', { name: /Salud/ }).click();
  await expect(page.locator('.health-view')).toBeVisible();
  await expect(page.locator('.health-ring')).toBeVisible();
}

async function callsOf(page: Page, type: string): Promise<number> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: Array<{ type: string }> } }
      ).__ARKA_E2E__.calls.filter((c) => c.type === t).length,
    type,
  );
}

/** Repositorio sano parecido a la maqueta: pocos objetos sueltos y nada que podar. */
const healthy: TauriMockOptions = {
  fixtures: {
    repoHealth: {
      ...repoHealth,
      size: {
        ...repoSize,
        looseObjects: 17,
        looseSizeBytes: 1_782_579,
        packedObjects: 268,
        packs: 1,
        packSizeBytes: 4_823_449,
        totalBytes: 6_606_028,
      },
      staleRemoteBranches: [],
      orphanWorktrees: [],
    },
  },
};

test.describe('Salud del repositorio', () => {
  test('ocupa todo el ancho y muestra el anillo y las secciones', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openHealth(page);

    const view = (await page.locator('.health-view').boundingBox())!;
    const content = (await page.locator('.content').boundingBox())!;
    expect(view.width).toBeGreaterThan(content.width - 2);

    // Fixtures: 128 sueltos (−6), 1 rama obsoleta (−3) y 1 worktree huérfano (−5) → 86 %.
    await expect(page.locator('.health-ring-label strong')).toHaveText('86 %');
    await expect(page.locator('.health-head .health-pill.warn')).toHaveText(/Requiere atención/);
    await expect(page.locator('.health-check')).toHaveCount(4);
    await expect(page.locator('.health-check-icon.ok')).toHaveCount(0);

    for (const name of [
      'Recomendaciones',
      'Almacén de objetos',
      'Evolución del repositorio',
      'Ramas remotas obsoletas',
      'Worktrees huérfanos',
      'Integridad del repositorio',
      'Mantenimiento programado',
    ]) {
      await expect(page.getByRole('region', { name })).toBeVisible();
    }
    // Primera recomendación: la rama remota obsoleta, con su acción.
    await expect(page.locator('.health-reco-text')).toContainText('1 rama(s) remota(s) obsoleta(s)');
    // Barra apilada y leyenda con datos reales.
    await expect(page.locator('.health-bar-seg')).toHaveCount(2);
    await expect(page.locator('.health-legend')).toContainText('128');
    await expect(page.locator('.health-legend')).toContainText('4200');
    // Gráfica con un punto por día del histórico.
    await expect(page.locator('.health-chart-line')).toBeVisible();
    await expect(page.locator('.health-chart-dot')).toHaveCount(repoSizeHistory.length);
    // Mantenimiento programado con su frecuencia más alta.
    await expect(page.locator('.health-maint-stats')).toContainText('Cada hora');
    await expect(page.getByRole('button', { name: 'Ejecutar ahora' })).toBeVisible();
  });

  test('Actualizar vuelve a leer la salud y Optimizar abre el wizard', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await openHealth(page, healthy);
    await expect(page.locator('.health-head .health-pill.ok')).toHaveText(/Repositorio sano/);
    await expect(page.locator('.health-reco-text')).toContainText('Hay 17 objeto(s) suelto(s)');

    const before = await callsOf(page, 'vc.repoHealth');
    await page.getByRole('button', { name: 'Volver a analizar la salud del repositorio' }).click();
    await expect.poll(() => callsOf(page, 'vc.repoHealth')).toBeGreaterThan(before);
    // Cada análisis guarda la muestra del día para la gráfica de evolución.
    expect(await callsOf(page, 'vc.repoSizeSample.record')).toBeGreaterThan(1);

    await page.getByRole('button', { name: 'Optimizar repositorio' }).click();
    await expect(page.getByRole('dialog', { name: 'Optimizar repositorio' })).toBeVisible();
  });

  test('las tarjetas se despliegan y verificar integridad marca el check', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await openHealth(page);

    const remotes = page.getByRole('region', { name: 'Ramas remotas obsoletas' });
    await remotes.getByRole('button', { name: 'Ver detalle' }).click();
    await expect(remotes.getByText('origin/feature/vieja')).toBeVisible();
    await expect(remotes.getByRole('button', { name: /Podar/ })).toBeVisible();

    const integrity = page.getByRole('region', { name: 'Integridad del repositorio' });
    await expect(integrity.locator('.health-mini-figure')).toHaveText('Sin verificar');
    await integrity.getByRole('button', { name: /Verificar la integridad/ }).click();
    await expect(integrity.locator('.health-mini-figure')).toHaveText('Verificada');
    await expect(page.locator('.health-check').first().locator('.health-check-icon.ok')).toBeVisible();
  });

  test('sin dos días de histórico muestra un estado vacío', async ({ page }) => {
    await page.setViewportSize({ width: 1400, height: 900 });
    await openHealth(page, { fixtures: { repoSizeHistory: repoSizeHistory.slice(-1) } });
    const empty = page.locator('.health-trend-empty');
    await expect(empty).toBeVisible();
    await expect(empty).toContainText('Aún no hay suficiente histórico');
    await expect(page.locator('.health-chart')).toHaveCount(0);
  });

  /**
   * Capturas de la documentación (no forman parte de la CI normal):
   *   SCREENSHOTS=1 npx playwright test tests/health.spec.ts -g capturas
   */
  test('capturas de la pestaña Salud', async ({ browser }) => {
    test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');
    test.setTimeout(120_000);
    const out = path.resolve(process.cwd(), '../docs/images');
    for (const theme of ['dark', 'light'] as const) {
      const suffix = theme === 'light' ? '-claro' : '';
      const context = await browser.newContext({ viewport: { width: 1600, height: 1000 } });
      const page = await context.newPage();
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await openHealth(page, {
        fixtures: { ...healthy.fixtures, settings: { ...settings, theme } },
      });
      await expect(page.locator('.health-chart-line')).toBeVisible();
      await page.waitForTimeout(400);
      await page.screenshot({ path: `${out}/salud${suffix}.png` });
      await context.close();
    }
  });
});
