import { expect, test, type Locator, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

/** Caja visible de un elemento (falla si no está en el layout). */
async function box(locator: Locator) {
  const b = await locator.boundingBox();
  expect(b, 'el elemento debe tener caja').not.toBeNull();
  return b!;
}

/** La pestaña está entera dentro de la zona visible de la barra. */
async function fullyVisibleInBar(page: Page, tab: Locator): Promise<boolean> {
  const list = await box(page.locator('.viewtabs'));
  const r = await box(tab);
  return r.x >= list.x - 1 && r.x + r.width <= list.x + list.width + 1;
}

test.describe('#230 · barra de pestañas con el asistente abierto', () => {
  test.beforeEach(async ({ page }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoProjects(page);
    await openMainRepo(page);
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
  });

  test('ninguna pestaña se parte en dos líneas', async ({ page }) => {
    const tabs = page.locator('.viewtabs [role="tab"]');
    await expect(tabs).toHaveCount(11);
    // El contador de cambios va en una insignia; el nombre accesible no cambia.
    const changes = page.getByRole('tab', { name: /^Cambios/ });
    await expect(changes.locator('.viewtab-badge')).toHaveText('1');
    await expect(changes).toHaveAccessibleName('Cambios (1)');

    const first = await box(tabs.first());
    for (const tab of await tabs.all()) {
      const r = await box(tab);
      // Misma altura y misma línea que la primera: nada se apila.
      expect(Math.abs(r.height - first.height)).toBeLessThanOrEqual(0.5);
      expect(Math.abs(r.y - first.y)).toBeLessThanOrEqual(0.5);
      // La etiqueta ocupa una sola línea.
      const lines = await tab
        .locator('.viewtab-label')
        .evaluate((el) => el.getClientRects().length);
      expect(lines).toBe(1);
    }
  });

  test('todas las pestañas se alcanzan con el ratón', async ({ page }) => {
    const bar = page.locator('.viewtabs-bar');
    // Con el asistente abierto no caben: hay contenido oculto a la derecha.
    await expect(bar).toHaveClass(/overflow-right/);
    await expect(bar).not.toHaveClass(/overflow-left/);

    const last = page.getByRole('tab', { name: 'Revisión' });
    expect(await fullyVisibleInBar(page, last)).toBe(false);
    // El botón del borde derecho desplaza hasta revelar las últimas pestañas.
    const right = page.locator('.viewtabs-scroll.right');
    for (let i = 0; i < 6 && !(await fullyVisibleInBar(page, last)); i++) {
      await right.click();
    }
    await expect.poll(() => fullyVisibleInBar(page, last)).toBe(true);
    await expect(bar).toHaveClass(/overflow-left/);

    // Cada pestaña se puede activar y queda entera a la vista.
    const tabs = page.locator('.viewtabs [role="tab"]');
    for (const tab of await tabs.all()) {
      await tab.click();
      await expect(tab).toHaveAttribute('aria-selected', 'true');
      await expect.poll(() => fullyVisibleInBar(page, tab)).toBe(true);
    }
  });

  test('las flechas recorren las pestañas y la activa siempre se ve', async ({ page }) => {
    const history = page.getByRole('tab', { name: 'Historial' });
    await expect(history).toHaveAttribute('tabindex', '0');
    await history.focus();

    await page.keyboard.press('End');
    const last = page.getByRole('tab', { name: 'Revisión' });
    await expect(last).toHaveAttribute('aria-selected', 'true');
    await expect(last).toBeFocused();
    await expect(last).toHaveAttribute('tabindex', '0');
    await expect(history).toHaveAttribute('tabindex', '-1');
    await expect.poll(() => fullyVisibleInBar(page, last)).toBe(true);

    await page.keyboard.press('ArrowLeft');
    const compare = page.getByRole('tab', { name: 'Comparar' });
    await expect(compare).toBeFocused();
    await expect(compare).toHaveAttribute('aria-selected', 'true');

    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    await expect(history).toBeFocused();
    await expect(history).toHaveAttribute('aria-selected', 'true');
    await expect.poll(() => fullyVisibleInBar(page, history)).toBe(true);
  });
});
