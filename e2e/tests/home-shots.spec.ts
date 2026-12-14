import { expect, test } from '@playwright/test';
import path from 'node:path';

import { installTauriMock } from '../helpers/tauri-mock';

/** Capturas del dashboard de Inicio. Ejecutar con SCREENSHOTS=1. */
test.describe('Capturas de Inicio', () => {
  test.skip(!process.env.SCREENSHOTS, 'solo se ejecuta con SCREENSHOTS=1');

  test('dashboard, menú, terminal y listas', async ({ page }) => {
    await page.setViewportSize({ width: 1600, height: 1000 });
    const shot = async (name: string) => {
      await page.waitForTimeout(1400);
      await page.screenshot({ path: path.resolve(process.cwd(), '../docs/images', `${name}.png`) });
    };
    await installTauriMock(page);
    await page.goto('/');
    await expect(page.locator('.home-dash')).toBeVisible();
    await shot('inicio');
    await page.locator('.home-repo-row').first().getByRole('button', { name: 'Acciones rápidas' }).click();
    await shot('inicio-menu');
    await page.locator('.dash-menu-backdrop').first().click();
    await page.getByRole('button', { name: 'Terminal', exact: true }).click();
    await shot('inicio-terminal');
    await page.locator('.profile-menu-backdrop').click();
    await page.locator('.home-nav').getByRole('button', { name: /^Pull Requests/ }).click();
    await page.locator('.home-list-main').first().click();
    await expect(page.locator('.inbox-body')).toBeVisible();
    await shot('inicio-prs');
    const nav = page.locator('.home-nav-list');
    await nav.getByText('Issues').click();
    await page.locator('.home-list-main').first().click();
    await expect(page.locator('.inbox-body')).toBeVisible();
    await shot('inicio-issues');
    await nav.getByText('Remotos SSH').click();
    await shot('inicio-ssh');
    await nav.getByText('Repositorios').click();
    await shot('inicio-repositorios');
    await page.locator('.view-toggle').click();
    await shot('inicio-lista');
    await page.emulateMedia({ colorScheme: 'light' });
    await page.evaluate(() => document.documentElement.setAttribute('data-theme', 'light'));
    await page.locator('.home-nav').getByRole('button', { name: /^Inicio/ }).click();
    await shot('inicio-claro');
  });
});
