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

  test('el detalle de commit agrupa los archivos en un árbol filtrable', async ({
    page,
  }) => {
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');

    const tree = page.locator('aside.detail [role="tree"]');
    await expect(tree).toBeVisible();
    await expect(page.locator('aside.detail [role="treeitem"]')).not.toHaveCount(0);
    await expect(
      page.locator('aside.detail [role="treeitem"][aria-level="1"]').first(),
    ).toContainText('crates');

    const filter = page.getByRole('searchbox', {
      name: 'Filtrar archivos por ruta',
    });
    await filter.fill('e2e');
    await expect(
      page.locator('aside.detail [role="treeitem"]', {
        hasText: 'a11y.spec.ts',
      }),
    ).toBeVisible();
    await expect(
      page.locator('aside.detail [role="treeitem"]', {
        hasText: 'a11y.rs',
      }),
    ).toHaveCount(0);
  });

  test('la fila WIP abre los cambios pendientes y selecciona el archivo', async ({
    page,
  }) => {
    const wip = page.locator('.wip-row');
    await expect(wip).toContainText('Cambios sin commit');
    await expect(wip).toContainText('1');

    await wip.click();
    const panel = page.locator('aside.wip-panel');
    await expect(panel).toBeVisible();
    await expect(panel).toContainText('Cambios pendientes');
    await expect(panel).toContainText('README.md');

    await panel
      .locator('[role="treeitem"]', { hasText: 'README.md' })
      .click();
    await expect(page.getByRole('tab', { name: /^Cambios/ })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(page.locator('.file-row.selected')).toContainText('README.md');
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
  test('el archivo del commit abre el diff en el centro y se puede cerrar', async ({
    page,
  }) => {
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');
    const file = page
      .locator('aside.detail [role="treeitem"]', { hasText: 'a11y.rs' })
      .first();
    await file.click();

    const dialog = page.getByRole('dialog', { name: /a11y\.rs/ });
    await expect(dialog).toBeVisible();
    await expect(dialog.locator('.diff')).toBeVisible();
    await expect(dialog.locator('.diff')).toContainText('Nueva línea E2E');

    await dialog.getByRole('button', { name: 'Cerrar' }).click();
    await expect(dialog).toBeHidden();
  });

  test('pulsar una rama en la barra lateral vuelve al Historial', async ({
    page,
  }) => {
    await page.getByRole('tab', { name: /GitHub/ }).click();
    await expect(
      page.getByRole('tab', { name: /GitHub/ }),
    ).toHaveAttribute('aria-selected', 'true');

    await page
      .locator('.sidebar .side-item', { hasText: 'develop' })
      .first()
      .click();

    await expect(page.getByRole('tab', { name: 'Historial' })).toHaveAttribute(
      'aria-selected',
      'true',
    );
    await expect(page.locator('.graph-row').first()).toBeVisible();
  });

});
