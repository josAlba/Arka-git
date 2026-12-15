import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab, showRepositories } from '../helpers/app';
import { fixtures, historyRows } from '../helpers/fixtures';
import { installTauriMock } from '../helpers/tauri-mock';

/**
 * #162: reabre la app con Gravatar activado y sirve los avatares desde el propio
 * navegador (nunca desde la red). El estado de pestañas se limpia para volver a Proyectos.
 */
async function reloadWithGravatar(page: Page, status = 200): Promise<void> {
  await page.route('https://www.gravatar.com/**', (route) =>
    status === 200
      ? route.fulfill({
          status: 200,
          contentType: 'image/svg+xml',
          body: '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16"><rect width="16" height="16" fill="#7aa2f7"/></svg>',
        })
      : route.fulfill({ status, body: '' }),
  );
  await page.evaluate(() => localStorage.clear());
  await installTauriMock(page, {
    fixtures: { settings: { ...fixtures.settings, gravatarEnabled: true } },
  });
  await page.reload();
  await showRepositories(page);
  await openMainRepo(page);
}

test.describe('F-54 E2E · Grafo del repositorio', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
  });

  test('los nodos muestran el avatar de Gravatar sin romper el clic', async ({
    page,
  }) => {
    await reloadWithGravatar(page);

    const avatar = page.locator('.graph-node-avatar').first();
    await expect(avatar).toBeVisible();
    await expect(avatar).toHaveAttribute('aria-hidden', 'true');
    await expect(avatar).toHaveAttribute('alt', '');
    await expect(avatar).toHaveAttribute('loading', 'lazy');
    await expect(avatar).toHaveAttribute('decoding', 'async');
    await expect(avatar).toHaveAttribute('referrerpolicy', 'no-referrer');
    await expect(avatar).toHaveCSS('pointer-events', 'none');
    await expect(avatar).toHaveAttribute('src', /gravatar\.com\/avatar\/.+s=14/);

    // El commit sin subir conserva el borde discontinuo sobre la foto.
    await expect(
      page.locator('.graph-row').first().locator('.graph-node-avatar.unpushed'),
    ).toBeVisible();
    // El commit solo remoto mantiene la opacidad reducida.
    await expect(
      page.locator('.graph-row.remote-only .graph-node-avatar'),
    ).toHaveCSS('opacity', '0.55');

    // El clic sobre el nodo sigue seleccionando la fila.
    await page
      .locator('.graph-row')
      .first()
      .click({ position: { x: 12, y: 15 } });
    await expect(page.locator('.graph-row.selected')).toHaveCount(1);
  });

  test('un 404 de Gravatar deja el círculo del nodo sin imagen rota', async ({
    page,
  }) => {
    await reloadWithGravatar(page, 404);
    await expect(page.locator('.graph-row').first()).toBeVisible();
    await expect(page.locator('.graph-node-avatar')).toHaveCount(0);
  });

  test('sin Gravatar activo los nodos no piden imágenes', async ({ page }) => {
    await expect(page.locator('.graph-row').first()).toBeVisible();
    await expect(page.locator('.graph-node-avatar')).toHaveCount(0);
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

    // #365: visor en el área central (no un modal); el grafo sigue montado debajo.
    const stage = page.getByRole('region', { name: /a11y\.rs/ });
    await expect(stage).toBeVisible();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(stage.locator('.diff')).toBeVisible();
    await expect(stage.locator('.diff')).toContainText('Nueva línea E2E');

    await stage.getByRole('button', { name: 'Historial' }).click();
    await expect(stage).toBeHidden();
    await expect(page.locator('.graph-row').first()).toBeVisible();
  });

  test('pulsar una rama en la barra lateral vuelve al Historial', async ({
    page,
  }) => {
    await openRepoTab(page, /GitHub/);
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

test.describe('#154/#156 · selección desde ramas y panel derecho', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await expect(page.locator('.graph-row').first()).toBeVisible();
  });

  test('clic en una rama local selecciona su tip y abre el detalle', async ({
    page,
  }) => {
    const main = page.locator('.sidebar .side-item', { hasText: 'main' }).first();
    await main.click();
    await expect(page.locator('.graph-row.selected')).toContainText(
      'docs: criterios WCAG 2.1 AA',
    );
    await expect(page.locator('aside.detail')).toBeVisible();
  });

  test('clic en una rama remota selecciona su tip', async ({ page }) => {
    // #281: las ramas de origin cuelgan de su fila de remoto (el nombre sale una vez).
    await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Remoto' }).click();
    const remoteGroup = page.locator('.sidebar .remote-group', {
      has: page.locator('.remote-name', { hasText: /^origin$/ }),
    });
    await remoteGroup.locator('.side-item', { hasText: 'develop' }).first().click();
    await expect(page.locator('.graph-row.selected')).toContainText(
      'fix(ui): foco atrapado en los diálogos',
    );
    await expect(page.locator('aside.detail')).toBeVisible();
  });

  test('al ocultar el panel, un clic en commit lo reabre', async ({ page }) => {
    await page.getByRole('button', { name: 'Ocultar el panel de archivos' }).click();
    await expect(page.locator('#repo-detail-panel')).toBeHidden();
    await page.locator('.graph-row').first().click({ position: { x: 12, y: 15 } });
    await expect(page.locator('#repo-detail-panel')).toBeVisible();
    await expect(page.locator('aside.detail')).toContainText(
      'feat(e2e): arnés de accesibilidad y Playwright',
    );
  });

  test('la X del detalle lo cierra con el asistente abierto y otra fila lo reabre', async ({
    page,
  }) => {
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeVisible();
    const rows = page.locator('.graph-row:not(.wip-row)');
    await rows.first().click({ position: { x: 12, y: 15 } });
    await expect(page.locator('#repo-detail-panel aside.detail')).toBeVisible();

    await page
      .locator('#repo-detail-panel')
      .getByRole('button', { name: 'Cerrar el panel de detalle' })
      .click();
    await expect(page.locator('#repo-detail-panel')).toBeHidden();
    await expect(page.locator('.assistant-panel')).toBeVisible();

    await rows.nth(1).click({ position: { x: 12, y: 15 } });
    await expect(page.locator('#repo-detail-panel')).toBeVisible();
  });

  test('la X del panel de cambios pendientes lo cierra', async ({ page }) => {
    await page.locator('.wip-row').click();
    const panel = page.locator('aside.wip-panel');
    await expect(panel).toBeVisible();
    await panel.getByRole('button', { name: 'Cerrar el panel de detalle' }).click();
    await expect(page.locator('#repo-detail-panel')).toBeHidden();
    await page.locator('.wip-row').click();
    await expect(panel).toBeVisible();
  });

  test('las flechas navegan sin reabrir el panel y Enter lo abre', async ({
    page,
  }) => {
    await page.getByRole('button', { name: 'Ocultar el panel de archivos' }).click();
    const graph = page.locator('.graph-scroll');
    await graph.focus();
    await graph.press('ArrowDown');
    await expect(page.locator('.graph-row.selected')).toHaveCount(1);
    await expect(page.locator('#repo-detail-panel')).toBeHidden();
    await graph.press('Enter');
    await expect(page.locator('#repo-detail-panel')).toBeVisible();
  });
});
