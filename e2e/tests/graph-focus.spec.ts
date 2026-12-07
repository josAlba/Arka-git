import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import mergeHistory from '../helpers/merge-history.json' with { type: 'json' };

/**
 * F-02.5 (#173): grafo inmersivo estilo metro sobre un historial real con ramas y merges.
 */
const history = { rows: mergeHistory, hasMore: false, chips: [] };

async function openFocus(page: Page) {
  await gotoProjects(page, { fixtures: { history } });
  await openMainRepo(page);
  await page.getByRole('button', { name: 'Expandir grafo' }).click();
  const dialog = page.getByRole('dialog', { name: 'Grafo inmersivo' });
  await expect(dialog).toBeVisible();
  await expect(dialog.locator('.gf-station').first()).toBeVisible();
  return dialog;
}

test.describe('F-02.5 · Grafo inmersivo', () => {
  test('abre solo con el grafo y devuelve el foco al cerrar', async ({ page }) => {
    const dialog = await openFocus(page);
    await expect(dialog.locator('.gf-viewport')).toBeFocused();
    // Sin columnas de texto dentro del modal.
    await expect(dialog.locator('.graph-columns-header')).toHaveCount(0);
    await expect(dialog.locator('.gf-track').first()).toBeAttached();
    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(page.getByRole('button', { name: 'Expandir grafo' })).toBeFocused();
  });

  test('G abre el modal desde el Historial', async ({ page }) => {
    await gotoProjects(page, { fixtures: { history } });
    await openMainRepo(page);
    await page.locator('.graph-scroll').focus();
    await page.keyboard.press('g');
    await expect(page.getByRole('dialog', { name: 'Grafo inmersivo' })).toBeVisible();
  });

  test('zoom con límites, ajuste y pantalla completa', async ({ page }) => {
    const dialog = await openFocus(page);
    const zoom = dialog.locator('.gf-zoom-value');
    for (let i = 0; i < 20; i += 1) {
      await dialog.getByRole('button', { name: 'Acercar' }).click();
    }
    await expect(zoom).toHaveText('400%');
    await page.keyboard.press('0');
    await expect(zoom).not.toHaveText('400%');
    await dialog.getByRole('button', { name: 'Pantalla completa' }).click();
    await expect(dialog).toHaveClass(/is-fullscreen/);
    await expect(
      dialog.getByRole('button', { name: 'Salir de pantalla completa' }),
    ).toBeVisible();
  });

  test('filtrar atenúa sin ocultar y Ocultar deja solo coincidencias', async ({ page }) => {
    const dialog = await openFocus(page);
    await dialog.getByRole('button', { name: 'Filtros', exact: true }).click();
    await dialog.getByLabel('Autor o email').fill('luis.masa@e2e.test');
    await expect(dialog.locator('.gf-station.is-match').first()).toBeVisible();
    await expect(dialog.locator('.gf-station.is-dim').first()).toBeAttached();
    await expect(dialog.locator('.gf-chips .gf-count')).toContainText('coincidencias');
    await dialog.getByRole('radio', { name: 'Ocultar' }).click();
    await expect(dialog.locator('.gf-station.is-dim')).toHaveCount(0);
    await dialog.getByRole('button', { name: 'Limpiar filtros' }).click();
    await expect(dialog.locator('.gf-station.is-match')).toHaveCount(0);
  });

  test('clic fija la tarjeta y Esc la suelta sin cerrar', async ({ page }) => {
    const dialog = await openFocus(page);
    await dialog.locator('.gf-station .gf-node').first().click();
    const card = dialog.locator('.gf-card.pinned');
    await expect(card).toBeVisible();
    await expect(card.getByRole('button', { name: 'Abrir detalle' })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(card).toBeHidden();
    await expect(dialog).toBeVisible();
  });

  test('teclado: flechas recorren estaciones e Intro fija', async ({ page }) => {
    const dialog = await openFocus(page);
    await dialog.locator('.gf-viewport').focus();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await expect(dialog.locator('.gf-station.is-focused')).toHaveCount(1);
    await page.keyboard.press('Enter');
    await expect(dialog.locator('.gf-card.pinned')).toBeVisible();
  });

  test('sin violaciones críticas ni serias de axe', async ({ page }) => {
    await openFocus(page);
    const results = await new AxeBuilder({ page })
      .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
      .analyze();
    const serious = results.violations.filter((v) =>
      ['critical', 'serious'].includes(v.impact ?? ''),
    );
    expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }))).toEqual([]);
  });
});

test.describe('#173 · Paneles redimensionables', () => {
  test('la barra lateral y el detalle se ocultan y se redimensionan', async ({ page }) => {
    await gotoProjects(page, { fixtures: { history } });
    await openMainRepo(page);
    const sidebar = page.locator('#repo-sidebar');
    const before = (await sidebar.boundingBox())!.width;
    const handle = page.getByRole('separator', { name: /Ancho de la barra lateral/ });
    const box = (await handle.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + 200);
    await page.mouse.down();
    await page.mouse.move(box.x + 80, box.y + 200, { steps: 4 });
    await page.mouse.up();
    expect((await sidebar.boundingBox())!.width).toBeGreaterThan(before + 40);
    const toolbar = page.locator('.toolbar');
    await toolbar.getByRole('button', { name: 'Ocultar barra lateral' }).click();
    await expect(sidebar).toBeHidden();
    await toolbar.getByRole('button', { name: 'Mostrar barra lateral' }).click();
    await expect(sidebar).toBeVisible();
  });
});
