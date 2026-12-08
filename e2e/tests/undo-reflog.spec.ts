import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, reflog, undoPlan } from '../helpers/fixtures';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }
      ).__ARKA_E2E__.calls.filter((call) => call.type === t),
    type,
  );
}

test.describe('F-25 E2E · Reflog y deshacer', () => {
  test('la vista Reflog lista las entradas y restaura con wizard', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.getByRole('tab', { name: 'Reflog' }).click();
    const rows = page.locator('.reflog-row');
    await expect(rows).toHaveCount(reflog.length);
    await expect(rows.first()).toContainText('HEAD@{0}');
    await expect(rows.first()).toContainText('reset');
    await expect(rows.nth(1)).toContainText('feat(ui): panel de archivos');

    await rows.nth(1).getByRole('button', { name: 'Restaurar a esta entrada' }).click();
    const wizard = page.getByRole('dialog', { name: 'Restaurar a una entrada del reflog' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.cmd-preview').first()).toContainText(
      `git reset --keep ${historyRows[1].hash.slice(0, 7)}`,
    );
    await wizard.getByRole('button', { name: 'Revisar' }).click();
    await expect(wizard).toContainText('reset --keep');
    await wizard.getByRole('button', { name: 'Restaurar', exact: true }).click();
    await expect(wizard).toBeHidden();

    await expect
      .poll(async () => (await calls(page, 'vc.restoreRef')).map((c) => c.payload.target))
      .toEqual([historyRows[1].hash]);
  });

  test('«Deshacer» muestra el resumen, avisa de cambios y confirma', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.locator('.toolbar .undo-tool').click();
    const wizard = page.getByRole('dialog', { name: 'Deshacer la última acción' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.undo-op')).toHaveText('Reset');
    await expect(wizard.locator('.cmd-preview')).toHaveText(undoPlan.command);
    await expect(wizard.locator('.callout.warn')).toContainText('--keep');

    await wizard.getByRole('button', { name: 'Deshacer', exact: true }).click();
    await expect(wizard).toBeHidden();
    await expect
      .poll(async () => (await calls(page, 'vc.undo')).map((c) => c.payload.entryId))
      .toEqual([undoPlan.entry.id]);
  });

  test('si no es seguro, el wizard bloquea la confirmación', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        undoPlan: { ...undoPlan, action: null, command: null, warnings: [], blocked: 'head-moved' },
      },
    });
    await openMainRepo(page);

    await page.locator('.toolbar .undo-tool').click();
    const wizard = page.getByRole('dialog', { name: 'Deshacer la última acción' });
    await expect(wizard.locator('.callout.danger')).toContainText('ha cambiado');
    await expect(wizard.getByRole('button', { name: 'Deshacer', exact: true })).toBeDisabled();
  });

  test('la paleta abre «Deshacer la última acción»', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.keyboard.press('Control+K');
    await page.getByRole('combobox', { name: 'Buscar comandos' }).fill('deshacer');
    await expect(
      page.getByRole('option').filter({ hasText: 'Deshacer la última acción' }),
    ).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Enter');
    await expect(
      page.getByRole('dialog', { name: 'Deshacer la última acción' }),
    ).toBeVisible();
  });
});
