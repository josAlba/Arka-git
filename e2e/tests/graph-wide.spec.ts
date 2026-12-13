import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo, showRepositories } from '../helpers/app';
import { fixtures, historyRows } from '../helpers/fixtures';
import { installTauriMock } from '../helpers/tauri-mock';

const LANES = 30;

/** #381: historial con muchas ramas abiertas; el segundo commit vive en el último carril. */
const wideRows = historyRows.map((row, i) => ({
  ...row,
  lane: i === 1 ? LANES - 1 : 0,
  width: LANES,
  edges: Array.from({ length: LANES }, (_, lane) => ({ from: lane, to: lane, kind: 'straight' })),
}));

test.describe('#381 E2E · Grafo con muchas ramas', () => {
  test('la columna se recorta, se desplaza y sigue a la selección', async ({ page }) => {
    await gotoProjects(page);
    await page.evaluate(() => localStorage.clear());
    await installTauriMock(page, {
      fixtures: { history: { ...fixtures.history, rows: wideRows } },
    });
    await page.reload();
    await showRepositories(page);
    await openMainRepo(page);

    const summary = page.locator('.graph-row .summary').first();
    await expect(summary).toBeInViewport();
    const svg = page.locator('.graph-scroll svg[aria-hidden="true"]').first();
    expect(Number(await svg.getAttribute('width'))).toBeLessThanOrEqual(200);

    const slider = page.locator('.graph-pan');
    await expect(slider).toBeVisible();
    await expect(slider).toHaveValue('0');

    // La selección en el último carril arrastra la columna.
    await page.locator('.graph-row').nth(1).click();
    await expect.poll(async () => Number(await slider.inputValue())).toBeGreaterThan(200);
    await page.screenshot({ path: test.info().outputPath('grafo-ancho.png') });

    // Volver al principio con teclado sobre el deslizador.
    await slider.focus();
    await page.keyboard.press('Home');
    await expect(slider).toHaveValue('0');

    // Shift + rueda sobre la columna del grafo.
    const box = (await svg.boundingBox())!;
    await page.mouse.move(box.x + box.width / 2, box.y + 100);
    await page.keyboard.down('Shift');
    await page.mouse.wheel(0, 120);
    await page.keyboard.up('Shift');
    await expect.poll(async () => Number(await slider.inputValue())).toBeGreaterThan(0);
  });
});
