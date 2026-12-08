import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

/** F-18: el botón Terminal de un repositorio abre ya una sesión, sin pulsar «+». */
test.describe('Terminal integrada', () => {
  test('al desplegar el panel se abre una terminal en el worktree activo', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    const button = page.locator('.toolbar .tool, .tool', { hasText: 'Terminal' }).first();
    await button.click();
    await expect(page.locator('#terminal-panel')).toHaveClass(/open/);
    await expect(page.locator('.terminal-tab')).toHaveCount(1);

    // Plegar y desplegar no duplica la sesión existente.
    await button.click();
    await button.click();
    await expect(page.locator('.terminal-tab')).toHaveCount(1);

    const opened = await page.evaluate(() =>
      (
        (window as unknown as { __ARKA_E2E__: { calls: Array<{ command: string }> } }).__ARKA_E2E__
          .calls
      ).filter((c) => c.command === 'terminal_open').length,
    );
    expect(opened).toBe(1);
  });
});
