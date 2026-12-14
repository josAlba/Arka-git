import { expect, test } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo, openRepoTab, repoPath } from '../helpers/app';
import mergeHistory from '../helpers/merge-history.json' with { type: 'json' };

/**
 * Genera las capturas del README sobre la UI real con el bridge Tauri simulado.
 *
 * No forma parte de la CI normal. Ejecutar con:
 *   SCREENSHOTS=1 npx playwright test tests/screenshots.spec.ts
 */
test.describe('Capturas para el README', () => {
  test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');

  test('genera las capturas de producto', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });

    const shot = async (name: string) => {
      await page.waitForTimeout(350);
      await page.screenshot({
        path: path.resolve(process.cwd(), '../docs/images', `${name}.png`),
        animations: 'disabled',
      });
    };

    await gotoProjects(page);
    await shot('proyectos');

    await openMainRepo(page);
    await expect(page.locator('.graph-row')).not.toHaveCount(0);
    await shot('historial');

    // #281: Actividad vive en el menú «Herramientas».
    await openRepoTab(page, /Actividad/);
    await expect(page.locator('.activity-view, .activity')).toBeVisible();
    await shot('actividad');
    await page.getByRole('tab', { name: /Historial/ }).click();

    await page.locator('.wip-row').click();
    await expect(page.locator('aside.wip-panel')).toBeVisible();
    await shot('historial-wip');

    await page.getByRole('tab', { name: /Cambios/ }).click();
    await expect(page.locator('.changes')).toBeVisible();
    const readme = page.locator('.file-row', { hasText: 'README.md' }).first();
    if (await readme.count()) {
      await readme.click();
    }
    await shot('cambios');

    await openRepoTab(page, /GitHub/);
    await expect(page.locator('.gh-view')).toBeVisible();
    await shot('github');

    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
    await shot('asistente');
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeHidden();

    await openRepoTab(page, /Salud/);
    await expect(page.locator('.health-view, .health')).toBeVisible();
    await shot('salud');

    await page.getByRole('button', { name: 'Ajustes' }).click();
    await expect(page.locator('.settings')).toBeVisible();
    await shot('ajustes');

    await page.keyboard.press('Control+K');
    await expect(
      page.getByRole('dialog', { name: 'Paleta de comandos' }),
    ).toBeVisible();
    await shot('paleta');
  });

  test('genera las capturas del grafo inmersivo (#173)', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    const shot = async (name: string) => {
      await page.waitForTimeout(450);
      await page.screenshot({
        path: path.resolve(process.cwd(), '../docs/images', `${name}.png`),
        animations: 'disabled',
      });
    };
    const history = { rows: mergeHistory, hasMore: false, chips: [] };
    await gotoProjects(page, { fixtures: { history } });
    await openMainRepo(page);
    await page.locator('.graph-row').nth(1).click();
    await shot('historial');

    await page.getByRole('button', { name: 'Expandir grafo' }).click();
    const dialog = page.getByRole('dialog', { name: 'Grafo inmersivo' });
    await expect(dialog.locator('.gf-station').first()).toBeVisible();
    await dialog.locator('.gf-station .gf-node').nth(2).click();
    await expect(dialog.locator('.gf-card.pinned')).toBeVisible();
    await shot('grafo-inmersivo');

    await page.keyboard.press('Escape');
    await dialog.getByRole('button', { name: 'Filtros', exact: true }).click();
    await dialog.getByLabel('Autor o email').fill('luis.masa@e2e.test');
    await dialog.getByRole('button', { name: 'Alejar' }).click();
    await dialog.getByRole('button', { name: 'Alejar' }).click();
    await shot('grafo-inmersivo-filtros');
    await page.keyboard.press('Escape');
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();

    await page.locator('.sidebar .sidebar-close').click();
    await shot('historial-sin-barra-lateral');
    await page.locator('.sidebar-rail-item').first().click();

    // Menú «Columnas» desplegado sobre el historial.
    await page.locator('button[aria-controls="history-columns"]').click();
    await expect(page.locator('#history-columns')).toBeVisible();
    await shot('historial-columnas');
    await page.locator('.ctx-backdrop').click();

    // Asistente acoplado y ensanchado con su asa.
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
    await page.locator('.assistant-splitter').focus();
    for (let i = 0; i < 6; i++) await page.keyboard.press('ArrowLeft');
    await page.locator('.assistant-input').fill('¿Qué cambió en la última release?');
    await shot('asistente-redimensionable');
    await page.keyboard.press('Control+I');

    // Asistente en su propia ventana.
    await page.setViewportSize({ width: 560, height: 820 });
    await page.goto(`/?assistant=${encodeURIComponent(repoPath())}`);
    await expect(page.locator('.detached-assistant .assistant-panel')).toBeVisible();
    await shot('asistente-ventana');
  });
});
