import { expect, test, type Locator } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

/** Caja visible de un elemento (falla si no está en el layout). */
async function box(locator: Locator) {
  const b = await locator.boundingBox();
  expect(b, 'el elemento debe tener caja').not.toBeNull();
  return b!;
}

test.describe('#231 · botón dividido de la barra de acciones', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
  });

  test('acción y chevron comparten altura y borde superior', async ({ page }) => {
    const splits = page.locator('.toolbar .split-tool');
    // Actualizar, Stash (#281) e Integrar.
    await expect(splits).toHaveCount(3);
    for (const split of await splits.all()) {
      const main = await box(split.locator('> .tool'));
      const caret = await box(split.locator('> .tool-caret'));
      expect(Math.abs(main.y - caret.y)).toBeLessThanOrEqual(0.5);
      expect(Math.abs(main.height - caret.height)).toBeLessThanOrEqual(0.5);
      // Pegados: forman un único control.
      expect(Math.abs(main.x + main.width - caret.x)).toBeLessThanOrEqual(0.5);
    }
  });

  test('el chevron anuncia el menú, gira al abrirlo y Escape lo cierra', async ({ page }) => {
    const caret = page.getByRole('button', { name: 'Acciones de integración' });
    await expect(caret).toHaveAttribute('aria-haspopup', 'menu');
    await expect(caret).toHaveAttribute('aria-expanded', 'false');

    await caret.click();
    await expect(caret).toHaveAttribute('aria-expanded', 'true');
    const menu = page.locator('#integrate-menu');
    await expect(menu).toBeVisible();
    // Merge, rebase, reset y «Aplicar parche…» (F-36).
    await expect(menu.getByRole('menuitem')).toHaveCount(4);
    const transform = await caret
      .locator('.caret-icon')
      .evaluate((el) => getComputedStyle(el).transform);
    expect(transform).not.toBe('none');

    await page.keyboard.press('Escape');
    await expect(menu).toBeHidden();
    await expect(caret).toHaveAttribute('aria-expanded', 'false');
    await expect(caret).toBeFocused();
  });
});
