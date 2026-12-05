import { expect, test } from '@playwright/test';
import path from 'node:path';

import { gotoProjects, openMainRepo } from '../helpers/app';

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

    await page.getByRole('tab', { name: /Actividad/ }).click();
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

    await page.getByRole('tab', { name: /GitHub/ }).click();
    await expect(page.locator('.gh-view')).toBeVisible();
    await shot('github');

    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
    await shot('asistente');
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeHidden();

    await page.getByRole('tab', { name: /Salud/ }).click();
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
});
