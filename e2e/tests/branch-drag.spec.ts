import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';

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

const branchRow = (page: Page, name: string) =>
  page.locator(`#repo-sidebar .branch-row[data-branch="${name}"]`);
const branchButton = (page: Page, name: string) =>
  branchRow(page, name).locator('.side-item.branch');

test.describe('#369 E2E · Arrastrar una rama sobre otra', () => {
  test.beforeEach(async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await expect(branchButton(page, 'main')).toBeVisible();
  });

  test('arrastrar la rama actual sobre otra ofrece el rebase y abre el wizard ya rellenado', async ({
    page,
  }) => {
    await expect(branchButton(page, 'develop')).toHaveAttribute('draggable', 'true');
    await branchButton(page, 'develop').dragTo(branchButton(page, 'main'));

    const menu = page.locator('.pair-menu');
    await expect(menu).toBeVisible();
    await expect(menu).toHaveAttribute('aria-label', 'develop → main');
    await expect(menu.locator('.pair-merge')).toHaveText(/Fusionar develop en main/);
    await expect(menu.locator('.pair-compare')).toBeEnabled();
    const rebase = menu.locator('.pair-rebase');
    await expect(rebase).toHaveText(/Hacer rebase de develop sobre main/);
    await expect(rebase).toBeEnabled();
    // Nada se ha ejecutado al soltar.
    expect(await calls(page, 'vc.rebase')).toHaveLength(0);
    expect(await calls(page, 'vc.merge')).toHaveLength(0);

    await rebase.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('combobox', { name: 'Base del rebase' })).toHaveValue('main');
    await expect(dialog).toContainText('git rebase -i main');
  });

  test('el rebase de una rama que no es la actual explica el motivo y el merge abre su wizard', async ({
    page,
  }) => {
    await branchButton(page, 'main').dragTo(branchButton(page, 'develop'));
    const menu = page.locator('.pair-menu');
    await expect(menu.locator('.pair-rebase')).toBeDisabled();
    await expect(menu.locator('.pair-rebase')).toContainText('Cambia a main primero.');

    await menu.locator('.pair-merge').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('combobox', { name: 'Rama de origen' })).toHaveValue('main');
    await expect(dialog.getByRole('combobox', { name: 'Rama de destino' })).toHaveValue('develop');
  });

  test('una remota no es destino de rebase y soltar sobre la misma rama no hace nada', async ({
    page,
  }) => {
    await page.locator('.sidebar .side-section-toggle').filter({ hasText: 'Remoto' }).click();
    await branchButton(page, 'develop').dragTo(branchButton(page, 'origin/main'));
    const menu = page.locator('.pair-menu');
    await expect(menu.locator('.pair-rebase')).toBeDisabled();
    await expect(menu.locator('.pair-rebase')).toContainText('Una rama remota no puede ser el destino');
    await expect(menu.locator('.pair-compare')).toBeEnabled();
    await page.keyboard.press('Escape');
    await expect(menu).toHaveCount(0);

    await branchButton(page, 'develop').dragTo(branchButton(page, 'develop'));
    await expect(page.locator('.pair-menu')).toHaveCount(0);
  });

  test('comparar desde el menú abre la vista Comparar con las dos ramas', async ({ page }) => {
    await branchButton(page, 'develop').dragTo(branchButton(page, 'main'));
    await page.locator('.pair-menu .pair-compare').click();
    await expect(page.locator('.compare-view')).toBeVisible();
    const [compare] = await calls(page, 'vc.compareRefs');
    expect(compare.payload).toMatchObject({ base: 'main', compared: 'develop' });
  });

  test('alternativa con teclado: menú contextual, «Rebase sobre…» y elegir la rama', async ({
    page,
  }) => {
    await branchButton(page, 'develop').focus();
    await page.keyboard.press('Shift+F10');
    const menu = page.locator('.side-branch-menu');
    await expect(menu).toBeVisible();
    await expect(menu.locator('.ctx-item').first()).toBeFocused();

    await menu.getByRole('menuitem', { name: 'Rebase sobre…' }).click();
    const picker = page.getByRole('dialog', { name: 'Rebase de develop sobre…' });
    await expect(picker).toBeVisible();
    const select = picker.locator('.pair-pick-select');
    // Las remotas no son destino de rebase: aparecen deshabilitadas con el motivo.
    await expect(select.locator('option[value="origin/main"]')).toBeDisabled();
    await select.selectOption('main');
    await picker.locator('.pair-pick-confirm').click();

    const wizard = page.getByRole('dialog');
    await expect(wizard.getByRole('combobox', { name: 'Base del rebase' })).toHaveValue('main');
  });

  test('alternativa con teclado: «Fusionar en…» abre el wizard de merge', async ({ page }) => {
    await branchButton(page, 'main').click({ button: 'right' });
    await page.locator('.side-branch-menu').getByRole('menuitem', { name: 'Fusionar en…' }).click();
    const picker = page.getByRole('dialog', { name: 'Fusionar main en…' });
    await picker.locator('.pair-pick-select').selectOption('develop');
    await picker.locator('.pair-pick-confirm').click();
    const wizard = page.getByRole('dialog');
    await expect(wizard.getByRole('combobox', { name: 'Rama de origen' })).toHaveValue('main');
    await expect(wizard.getByRole('combobox', { name: 'Rama de destino' })).toHaveValue('develop');
  });
});
