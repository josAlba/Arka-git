import { expect, test } from '@playwright/test';

import { fixtures } from '../helpers/fixtures';
import { installTauriMock } from '../helpers/tauri-mock';

test('#275 primer arranque: Inicio ofrece abrir, clonar o escanear', async ({ page }) => {
  await installTauriMock(page, { fixtures: { recents: [] } });
  await page.goto('/');
  const empty = page.locator('.home-first-run .empty');
  await expect(empty).toContainText('Aún no hay repositorios');
  await expect(empty.getByRole('button', { name: 'Abrir' })).toHaveClass(/primary/);
  await expect(empty.getByRole('button', { name: 'Clonar' })).toBeVisible();
  await expect(empty.getByRole('button', { name: 'Escanear carpeta…' })).toBeVisible();
  await expect(page.locator('.home-dash')).toHaveCount(0);
});

test.describe('Inicio · dashboard', () => {
  test.beforeEach(async ({ page }) => {
    await installTauriMock(page);
    await page.goto('/');
    await expect(page.locator('.home-dash')).toBeVisible();
  });

  test('muestra métricas, tabla de repos y paneles laterales', async ({ page }) => {
    await expect(page.locator('.home-repo-row')).toHaveCount(fixtures.recents.length);
    await expect(page.locator('.dash-stat')).toHaveCount(5);
    await expect(page.locator('.dash-stat').first()).toContainText(String(fixtures.recents.length));
    await expect(page.locator('.dash-pr').first()).toBeVisible();
    await expect(page.locator('.home-status-row.on')).toBeVisible();
  });

  test('#275 «Continuar» enseña los últimos repositorios con su estado pendiente', async ({ page }) => {
    await expect(page.locator('.dash-hero')).toHaveCount(0);
    const items = page.locator('.dash-continue .dash-continue-item');
    await expect(items).toHaveCount(Math.min(4, fixtures.recents.length));
    await expect(items.first().locator('.dash-pending').first()).toBeVisible();
    await items.first().click();
    await expect(page.locator('.graph-row')).not.toHaveCount(0);
  });

  test('filtra favoritos y abre un repositorio desde la tabla', async ({ page }) => {
    await page.locator('.dash-chips').getByRole('button', { name: 'Favoritos' }).click();
    await expect(page.locator('.home-repo-row')).toHaveCount(
      fixtures.recents.filter((r) => r.favorite).length,
    );
    await page.locator('.home-repo-row').first().click();
    await expect(page.locator('.graph-row')).not.toHaveCount(0);
  });

  test('el buscador de la barra superior abre la paleta', async ({ page }) => {
    await page.locator('.titlebar-search').click();
    await expect(page.getByRole('dialog', { name: 'Paleta de comandos' })).toBeVisible();
  });

  test('la terminal de la barra superior deja elegir repositorio', async ({ page }) => {
    await page.getByRole('button', { name: 'Terminal', exact: true }).click();
    const pick = page.locator('.terminal-pick-main', { hasText: 'arka-git' });
    await expect(pick).toBeVisible();
    await pick.click();
    await expect(page.locator('.titlebar-tabs .tab-main', { hasText: 'arka-git' })).toHaveAttribute(
      'aria-current',
      'page',
    );
  });
});
