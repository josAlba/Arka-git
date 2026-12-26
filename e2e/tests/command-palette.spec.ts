import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

test.describe('F-54 E2E · Paleta de comandos', () => {
  test('Ctrl+K abre, filtra, navega y ejecuta una vista', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.keyboard.press('Control+K');
    const palette = page.getByRole('dialog', { name: 'Paleta de comandos' });
    await expect(palette).toBeVisible();

    const search = page.getByRole('combobox', { name: 'Buscar comandos' });
    await expect(search).toBeFocused();

    const list = palette.locator('.cmdk-list');
    expect(await list.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    await expect(search).toHaveCSS('outline-style', 'none');

    await search.fill('actividad');
    const option = page
      .getByRole('option')
      .filter({ hasText: 'Ir a Actividad' });
    await expect(option).toBeVisible();
    await expect(option).toHaveAttribute('aria-selected', 'true');

    await page.keyboard.press('Enter');
    await expect(palette).toBeHidden();
    await expect(
      page.getByRole('tab', { name: 'Actividad' }),
    ).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.heatmap, .activity')).not.toHaveCount(0);
  });

  test('Esc cierra la paleta y devuelve el foco al elemento anterior', async ({
    page,
  }) => {
    await gotoProjects(page);

    const fetchAll = page.getByRole('button', { name: 'Traer todos' });
    await fetchAll.focus();
    await page.keyboard.press('Control+K');
    await expect(page.getByRole('dialog', { name: 'Paleta de comandos' })).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(page.getByRole('dialog', { name: 'Paleta de comandos' })).toBeHidden();
    await expect(fetchAll).toBeFocused();
  });

  test('Esc cierra la paleta aunque el foco aún no haya llegado a ella', async ({ page }) => {
    await gotoProjects(page);
    await page.keyboard.press('Control+K');
    const palette = page.getByRole('dialog', { name: 'Paleta de comandos' });
    await expect(palette.getByRole('combobox')).toBeFocused();
    // Deja el foco fuera, como en el instante entre abrirla y enfocar la búsqueda.
    await page.evaluate(() => (document.activeElement as HTMLElement).blur());

    await page.keyboard.press('Escape');
    await expect(palette).toBeHidden();
  });

  test('la paleta muestra el estado vacío y no escapa el tabulador', async ({
    page,
  }) => {
    await gotoProjects(page);
    await page.keyboard.press('Control+K');
    const search = page.getByRole('combobox', { name: 'Buscar comandos' });
    await search.fill('zzzz-no-existe');

    await expect(page.getByText('Sin resultados')).toBeVisible();
    await expect(page.getByRole('option')).toHaveCount(0);

    await page.keyboard.press('Tab');
    await expect(search).toBeFocused();
  });
});
