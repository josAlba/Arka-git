import { expect, test } from '@playwright/test';

import { gotoProjects } from '../helpers/app';
import { installTauriMock } from '../helpers/tauri-mock';

async function activeIsInsideDialog(page: import('@playwright/test').Page) {
  return page.evaluate(() => {
    const dialog = document.querySelector('[role="dialog"]');
    return Boolean(dialog && document.activeElement && dialog.contains(document.activeElement));
  });
}

test.describe('F-54 E2E · Teclado y foco', () => {
  test('el enlace de salto es el primer foco y lleva al contenido', async ({
    page,
  }) => {
    // Sin clics previos: el primer Tab desde la carga debe caer en el enlace de salto.
    await installTauriMock(page);
    await page.goto('/');
    await expect(page.locator('.home-dash')).toBeVisible();

    await page.keyboard.press('Tab');
    const skip = page.getByRole('link', { name: 'Saltar al contenido principal' });
    await expect(skip).toBeFocused();

    await page.keyboard.press('Enter');
    await expect(page.locator('#main')).toBeFocused();
  });

  test('el wizard atrapa Tab, cierra con Esc y devuelve el foco', async ({
    page,
  }) => {
    await gotoProjects(page);

    const create = page.getByRole('button', { name: 'Crear', exact: true });
    await create.click();

    const dialog = page.getByRole('dialog', {
      name: 'Crear un repositorio nuevo',
    });
    await expect(dialog).toBeVisible();
    await expect.poll(() => activeIsInsideDialog(page)).toBe(true);

    // Tab y Shift+Tab no escapan del diálogo modal.
    for (let i = 0; i < 8; i += 1) {
      await page.keyboard.press('Tab');
      expect(await activeIsInsideDialog(page)).toBe(true);
    }
    for (let i = 0; i < 8; i += 1) {
      await page.keyboard.press('Shift+Tab');
      expect(await activeIsInsideDialog(page)).toBe(true);
    }

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(create).toBeFocused();
  });

  test('los atajos globales no se disparan al escribir en un campo', async ({
    page,
  }) => {
    await gotoProjects(page);
    const search = page.getByLabel('Buscar repositorio por nombre o ruta');
    await search.focus();
    await search.type('main');

    // Ctrl+K sigue abriendo la paleta incluso dentro de un input (F-53.5).
    await page.keyboard.press('Control+K');
    const palette = page.getByRole('dialog', { name: 'Paleta de comandos' });
    await expect(palette).toBeVisible();
    // El foco pasa a la paleta en el siguiente tick: Escape antes de eso no la cierra.
    await expect(palette.locator('input').first()).toBeFocused();
    await page.keyboard.press('Escape');
    await expect(palette).toBeHidden();
    await expect(search).toBeFocused();

    // Las letras escritas no han lanzado atajos ni cambiado de pantalla.
    await expect(search).toHaveValue('main');
  });

  test('respeta prefers-reduced-motion', async ({ browser }) => {
    const context = await browser.newContext({ reducedMotion: 'reduce' });
    const page = await context.newPage();
    await gotoProjects(page);

    const duration = await page
      .locator('.project-card')
      .first()
      .evaluate((el) => getComputedStyle(el).transitionDuration);
    expect(duration).toBe('0s');
    await context.close();
  });
});
