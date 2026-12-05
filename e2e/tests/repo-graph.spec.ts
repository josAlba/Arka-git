import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows } from '../helpers/fixtures';

test.describe('F-54 E2E · Grafo del repositorio', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
  });

  test('pinta las filas del historial con ramas, autores y hashes', async ({
    page,
  }) => {
    await expect(page.locator('.graph-row')).toHaveCount(historyRows.length);

    const first = page.locator('.graph-row').first();
    await expect(first).toContainText(
      'feat(e2e): arnés de accesibilidad y Playwright',
    );
    await expect(first).toContainText('Ana Pruebas');
    await expect(first).toContainText(historyRows[0].shortHash);
    await expect(first).toContainText('develop');
    await expect(page.locator('.graph-row.remote-only')).toHaveCount(1);
  });

  test('el teclado recorre el grafo y abre el detalle del commit', async ({
    page,
  }) => {
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');

    const selected = page.locator('.graph-row.selected');
    await expect(selected).toHaveCount(1);
    await expect(selected).toContainText(
      'feat(e2e): arnés de accesibilidad y Playwright',
    );

    const detail = page.locator('aside.detail');
    await expect(detail).toBeVisible();
    await expect(detail).toContainText('2 archivos');
    await expect(detail).toContainText('crates/arka-ui/src/a11y.rs');

    await graph.press('End');
    await expect(page.locator('.graph-row.selected')).toContainText(
      'feat: proyectos con tarjetas y búsqueda',
    );
  });

  test('las pestañas de vista cambian con clic y exponen aria-selected', async ({
    page,
  }) => {
    const changes = page.getByRole('tab', { name: /^Cambios/ });
    await expect(changes).toHaveAttribute('aria-selected', 'false');
    await changes.click();
    await expect(changes).toHaveAttribute('aria-selected', 'true');

    const history = page.getByRole('tab', { name: 'Historial' });
    await history.click();
    await expect(history).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.graph-row').first()).toBeVisible();
  });
});
