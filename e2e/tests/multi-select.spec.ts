import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows } from '../helpers/fixtures';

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

const row = (page: Page, index: number) =>
  page.locator(`.graph-scroll .graph-row[data-hash="${historyRows[index].hash}"]`);

test.describe('#367 E2E · Selección múltiple en el grafo', () => {
  test('Shift+clic selecciona un rango y el squash combina los 3 commits', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await row(page, 0).click();
    await row(page, 2).click({ modifiers: ['Shift'] });

    for (const i of [0, 1, 2]) {
      await expect(row(page, i)).toHaveAttribute('aria-selected', 'true');
      await expect(row(page, i)).toHaveClass(/multi-selected/);
    }
    await expect(row(page, 3)).toHaveAttribute('aria-selected', 'false');
    await expect(page.locator('.graph-scroll')).toHaveAttribute('aria-multiselectable', 'true');
    await expect(page.locator('.multi-live')).toHaveText('3 commits seleccionados');
    const panel = page.locator('.multi-panel');
    await expect(panel.locator('.multi-count')).toHaveText('3 commits seleccionados');
    await expect(panel.locator('.multi-list li')).toHaveCount(3);

    await panel.locator('.multi-squash').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.locator('.rewrite-commits li')).toHaveCount(3);
    await expect(dialog).toContainText('Se combinan 3 commits en uno');
    await expect(dialog).toContainText('Rama afectada: develop');
    // Dos de los tres ya están publicados: aviso de force push con lease.
    await expect(dialog.locator('.rewrite-published')).toContainText('forzar la publicación con lease');
    await expect(dialog).toContainText(`git rebase -i ${historyRows[3].hash.slice(0, 7)}`);
    await expect(dialog.locator('.rewrite-reflog')).toHaveText('Podrás deshacerlo desde Reflog.');
    const message = dialog.locator('.rewrite-message');
    await expect(message).toHaveValue(new RegExp(historyRows[2].summary));
    await message.fill('feat: todo en uno');

    await dialog.getByRole('button', { name: 'Squash de 3 commits' }).click();
    await expect(dialog.locator('.rewrite-done')).toBeVisible();
    await expect(dialog.locator('.rewrite-step.done')).toHaveCount(3);

    const [rebase] = await calls(page, 'vc.rebase');
    expect(rebase.payload.upstream).toBe(historyRows[3].hash);
    expect(rebase.payload.plan).toEqual([
      { hash: historyRows[2].hash, action: 'reword', message: 'feat: todo en uno' },
      { hash: historyRows[1].hash, action: 'fixup' },
      { hash: historyRows[0].hash, action: 'fixup' },
    ]);

    await dialog.locator('.rewrite-close').click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    // El grafo muestra 1 commit en lugar de los 3 y queda seleccionado.
    await expect(page.locator('.graph-scroll .graph-row')).toHaveCount(historyRows.length - 2);
    const result = page.locator('.graph-scroll .graph-row', { hasText: 'feat: todo en uno' });
    await expect(result).toHaveCount(1);
    await expect(result).toHaveClass(/selected/);
  });

  test('con commits no contiguos el squash está deshabilitado y explica el motivo', async ({
    page,
  }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await row(page, 0).click();
    await row(page, 2).click({ modifiers: ['ControlOrMeta'] });
    await expect(row(page, 1)).toHaveAttribute('aria-selected', 'false');
    await expect(page.locator('.multi-count')).toHaveText('2 commits seleccionados');

    const squash = page.locator('.multi-panel .multi-squash');
    await expect(squash).toBeDisabled();
    await expect(squash).toContainText('Los commits deben ser contiguos.');
    await expect(squash).toHaveAttribute('aria-describedby', 'multi-why-multi-squash');
    const reason = squash.locator('.multi-why');
    await expect(reason).toBeVisible();
    await expect.poll(() => reason.evaluate((el) => {
      const button = el.closest('button')!.getBoundingClientRect();
      const text = el.getBoundingClientRect();
      return text.bottom <= button.bottom && text.right <= button.right;
    })).toBe(true);
    // Revert del conjunto sí se puede.
    await expect(page.locator('.multi-panel .multi-revert')).toBeEnabled();

    // Clic derecho dentro de la selección: el menú es el del conjunto y no la pierde.
    await row(page, 2).click({ button: 'right' });
    const menu = page.locator('.multi-ctx-menu');
    await expect(menu).toBeVisible();
    await expect(menu.locator('.multi-squash')).toBeDisabled();
    await menu.locator('.multi-revert').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('git revert');
    await expect(dialog).toContainText(historyRows[0].hash.slice(0, 7));
    await expect(dialog).toContainText(historyRows[2].hash.slice(0, 7));
  });

  test('Shift+↑/↓ amplía la selección con el teclado y Esc vuelve a uno', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await row(page, 0).click();
    const list = page.locator('.graph-scroll');
    await list.focus();
    await page.keyboard.press('Shift+ArrowDown');
    await page.keyboard.press('Shift+ArrowDown');
    await expect(page.locator('.multi-live')).toHaveText('3 commits seleccionados');
    await expect(row(page, 2)).toHaveAttribute('aria-selected', 'true');
    await page.keyboard.press('Shift+ArrowUp');
    await expect(page.locator('.multi-live')).toHaveText('2 commits seleccionados');
    await expect(row(page, 2)).toHaveAttribute('aria-selected', 'false');

    await page.keyboard.press('Escape');
    await expect(page.locator('.graph-scroll .graph-row[aria-selected="true"]')).toHaveCount(1);
    await expect(row(page, 1)).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.multi-panel')).toHaveCount(0);
  });

  test('un conflicto en el rebase enlaza con la resolución y deja abortar', async ({ page }) => {
    await gotoProjects(page, { fixtures: { rebaseConflict: true } });
    await openMainRepo(page);

    await row(page, 0).click();
    await row(page, 1).click({ modifiers: ['Shift'] });
    await page.locator('.multi-panel .multi-fixup').click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: 'Fixup de 2 commits' }).click();
    await expect(dialog.locator('.rewrite-conflict')).toBeVisible();
    await expect(dialog.locator('.rewrite-resolve')).toBeVisible();
    await dialog.locator('.rewrite-abort').click();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    expect(await calls(page, 'vc.operation.abort')).toHaveLength(1);
  });
});
