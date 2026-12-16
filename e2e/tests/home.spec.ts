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

  test('muestra el espacio global sin consultar memorias de proyectos', async ({ page }) => {
    await expect(page.locator('.home-repo-row')).toHaveCount(fixtures.recents.length);
    await expect(page.locator('.dash-memory')).toHaveCount(0);
    await expect(page.locator('.history-preview circle').first()).toBeVisible();
    const preview = page.locator('.history-preview');
    await expect(preview).toHaveAccessibleName(/Abrir grafo de commits.*develop/);
    const calls = await page.evaluate(() =>
      (window as unknown as { __ARKA_E2E__: { calls: { type: string }[] } }).__ARKA_E2E__.calls.map(c => c.type),
    );
    expect(calls).not.toContain('memory.status');
    await expect(page.locator('.dash-pr').first()).toBeVisible();
    await expect(page.locator('.home-status-row.on')).toBeVisible();
  });

  test('#275 «Continuar» enseña el último repositorio con su estado pendiente', async ({ page }) => {
    await expect(page.locator('.dash-hero')).toHaveCount(0);
    const items = page.locator('.dash-continue .dash-continue-item');
    await expect(items).toHaveCount(1);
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

  test('permite cambiar de vista y buscar en las dos bandejas', async ({ page }) => {
    const nav = page.locator('.home-nav-list');
    await nav.getByText('Repositorios').click();
    await page.locator('.view-toggle').click();
    await expect(page.locator('.project-cards.compact')).toBeVisible();
    for (const section of ['Pull Requests', 'Issues']) {
      await nav.getByText(section).click();
      const rows = page.locator('.home-list-row');
      await expect(rows.first()).toBeVisible();
      const search = page.getByRole('searchbox');
      await search.fill('sin-coincidencias-99887');
      await expect(rows).toHaveCount(0);
      await search.clear();
      await expect(rows.first()).toBeVisible();
    }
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

test('actividad cuadrada y detalles bajo demanda en ambas bandejas', async ({ page }) => {
  await installTauriMock(page);
  await page.goto('/');
  const nav = page.locator('.home-nav-list');
  await nav.getByText('Repositorios').click();
  for (const compact of [false, true]) {
    if (compact) await page.locator('.view-toggle').click();
    const cell = page.locator('.mini-heat span').first();
    await expect(cell).toBeVisible();
    const box = await cell.boundingBox();
    // Cuadrada salvo redondeo subpíxel del layout (en CI difiere en ~0,00003 px).
    expect(box!.width).toBeCloseTo(box!.height, 2);
  }
  for (const section of ['Pull Requests', 'Issues']) {
    await nav.getByText(section).click();
    const row = page.locator('.home-list-row').first();
    await expect(row.locator('.inbox-avatar')).toBeVisible();
    await expect(row.locator('.inbox-body')).toHaveCount(0);
    await row.locator('.home-list-main').click();
    await expect(row.locator('.inbox-body')).toContainText(section === 'Issues' ? 'diccionarios' : 'Árbol de archivos');
    await row.locator('.home-list-main').press('Enter');
    await expect(row.locator('.inbox-body')).toHaveCount(0);
  }
});

test('si falla la foto usa Gravatar sin enviar el correo y finalmente iniciales', async ({ page }) => {
  const requests: string[] = [];
  await page.route(/^https:\/\/(avatars\.githubusercontent\.com|www\.gravatar\.com)\//, async (route) => {
    requests.push(route.request().url());
    await route.fulfill({ status: 404, body: '' });
  });
  const pr = { ...fixtures.ghPullRequests[0], authorEmail: 'ana@example.org' };
  await installTauriMock(page, {
    fixtures: { settings: { ...fixtures.settings, gravatarEnabled: true }, ghPullRequests: [pr] },
  });
  await page.goto('/');
  await page.locator('.home-nav-list').getByText('Pull Requests').click();
  // La cabecera también carga su propio Gravatar al iniciar la app.
  const provider = 'https://avatars.githubusercontent.com/ana-e2e';
  const fallback = 'https://www.gravatar.com/avatar/ee63465620787644e046e9465740f293';
  const authorRequests = () => requests
    .map(url => decodeURIComponent(url.split('?')[0]))
    .filter(url => url === provider || url === fallback);
  await expect.poll(authorRequests).toEqual([provider, fallback]);
  expect(requests.map(decodeURIComponent).join(' ')).not.toContain('ana@example.org');
  await expect(page.locator('.inbox-avatar img')).toHaveCount(0);
  await expect(page.locator('.inbox-avatar')).toHaveText('A');
});
