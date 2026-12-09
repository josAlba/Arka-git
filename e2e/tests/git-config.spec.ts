import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { REPO } from '../helpers/fixtures';
import type { TauriMockOptions } from '../helpers/tauri-mock';

type E2ECall = { command: string; type: string; payload: Record<string, unknown> };

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

async function calls(page: Page, type: string): Promise<E2ECall[]> {
  return page.evaluate(
    (t) =>
      (window as unknown as { __ARKA_E2E__: { calls: E2ECall[] } }).__ARKA_E2E__.calls.filter(
        (call) => call.type === t,
      ),
    type,
  );
}

/** Abre el repositorio y Ajustes → Configuración de git. */
async function gotoGitConfig(page: Page, options: TauriMockOptions = {}) {
  await gotoProjects(page, options);
  await openMainRepo(page);
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await page.getByRole('button', { name: 'Configuración de git', exact: true }).click();
  await expect(page.locator('.git-config')).toBeVisible();
}

function entry(page: Page, key: string) {
  return page.locator(`.git-config-entry[data-key="${key}"]`);
}

test.describe('F-39 E2E · Ajustes → Configuración de git', () => {
  test('F-39.1/F-39.7 lista global con origen, redacta secretos y protege credential.helper', async ({ page }) => {
    await gotoGitConfig(page);
    await expect(page.getByRole('tab', { name: /Global/ })).toHaveAttribute('aria-selected', 'true');
    await expect(page.locator('.git-config-entry')).toHaveCount(6);
    await expect(entry(page, 'user.name')).toContainText('Ana Pruebas');
    await expect(entry(page, 'user.name')).toContainText('/home/ana/.gitconfig');
    const token = entry(page, 'github.token');
    await expect(token.locator('.git-config-redacted')).toHaveText('Redactado');
    await expect(token.locator('.git-config-value')).toHaveText('••••••');
    const helper = entry(page, 'credential.helper');
    await expect(helper.locator('.git-config-read-only')).toBeVisible();
    await expect(helper.locator('.git-config-edit-btn')).toHaveCount(0);
    await expect(entry(page, 'pull.rebase').locator('.git-config-overridden')).toBeVisible();
    await expect(page.locator('.git-config-conflicts')).toContainText('pull.rebase');
    await expect(page.locator('.git-config-conflicts')).toContainText('global false · local true');

    await page.locator('.git-config-search').fill('editor');
    await expect(page.locator('.git-config-entry')).toHaveCount(1);
    await expect(entry(page, 'core.editor')).toContainText('code --wait');
  });

  test('F-39.1 la pestaña Local muestra la configuración del repositorio', async ({ page }) => {
    await gotoGitConfig(page);
    const local = page.getByRole('tab', { name: /Local/ });
    await expect(local).toContainText('arka-git');
    await page.getByRole('tab', { name: /Global/ }).focus();
    await page.keyboard.press('ArrowRight');
    await expect(local).toHaveAttribute('aria-selected', 'true');
    await expect(local).toBeFocused();
    await expect(page.locator('.git-config-entry')).toHaveCount(2);
    await expect(entry(page, 'core.autocrlf')).toContainText(`${REPO}/.git/config`);
    expect((await calls(page, 'gitConfig.list')).at(-1)?.payload.repo).toBe(REPO);
  });

  test('F-39.3 un atajo escribe en el ámbito activo y muestra el valor efectivo', async ({ page }) => {
    await gotoGitConfig(page);
    const pull = page.locator('.git-config-shortcut[data-key="pull.rebase"]');
    await expect(pull.locator('.git-config-effective')).toHaveText('Efectivo: true (Local)');
    await page.getByRole('tab', { name: /Local/ }).click();
    await pull.locator('select').selectOption('merges');
    await expect(pull.locator('.git-config-effective')).toHaveText('Efectivo: merges (Local)');
    const sets = await calls(page, 'gitConfig.set');
    expect(sets.at(-1)?.payload).toEqual({ repo: REPO, scope: 'local', key: 'pull.rebase', value: 'merges' });

    // Herramientas detectadas: las no instaladas se marcan.
    const diffTool = page.locator('.git-config-shortcut[data-key="diff.tool"] select');
    await expect(diffTool.locator('option', { hasText: 'bc (no instalada)' })).toHaveCount(1);
  });

  test('F-39.2/F-39.7 editar un valor sensible exige escribir uno nuevo', async ({ page }) => {
    await gotoGitConfig(page);
    const token = entry(page, 'github.token');
    await token.getByRole('button', { name: 'Editar github.token' }).click();
    const input = token.locator('.git-config-edit-input');
    await expect(input).toHaveValue('');
    await expect(input).toHaveAttribute('type', 'password');
    await expect(token.locator('.git-config-edit-save')).toBeDisabled();
    await input.fill('ghp_nuevo_valor');
    await token.locator('.git-config-edit-save').click();
    await expect(token.locator('.git-config-value')).toHaveText('••••••');
    await expect(page.getByText('ghp_nuevo_valor')).toHaveCount(0);
  });

  test('F-39.2 añade una clave validando la sintaxis y la borra con confirmación', async ({ page }) => {
    await gotoGitConfig(page);
    await page.locator('.git-config-add').click();
    const dialog = page.getByRole('dialog', { name: 'Añadir clave de configuración' });
    await dialog.getByLabel('Clave').fill('sinpunto');
    await expect(dialog.getByRole('alert')).toContainText('Clave no válida');
    await expect(dialog.locator('.git-config-add-confirm')).toBeDisabled();
    await dialog.getByLabel('Clave').fill('init.defaultBranch');
    await dialog.getByLabel('Valor').fill('main');
    await dialog.locator('.git-config-add-confirm').click();
    await expect(entry(page, 'init.defaultBranch')).toContainText('main');

    await entry(page, 'init.defaultBranch').getByRole('button', { name: 'Eliminar init.defaultBranch' }).click();
    const wizard = page.getByRole('dialog', { name: 'Eliminar init.defaultBranch' });
    await expect(wizard.locator('.cmd-preview')).toHaveText('git config --global --unset-all init.defaultBranch');
    await expect(entry(page, 'init.defaultBranch')).toHaveCount(1);
    await wizard.getByRole('button', { name: 'Eliminar', exact: true }).click();
    await expect(entry(page, 'init.defaultBranch')).toHaveCount(0);
    const unsets = await calls(page, 'gitConfig.unset');
    expect(unsets.at(-1)?.payload).toEqual({ repo: REPO, scope: 'global', key: 'init.defaultBranch' });
  });

  test('sin violaciones WCAG 2.1 AA serias en ningún tema', async ({ page }) => {
    await page.emulateMedia({ reducedMotion: 'reduce' });
    await gotoGitConfig(page);
    for (const theme of ['dark', 'light']) {
      await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
      const results = await new AxeBuilder({ page }).include('.git-config').withTags(WCAG_AA).analyze();
      const serious = results.violations
        .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
        .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
      expect(serious).toEqual([]);
    }
  });
});

test.describe('F-39.6 E2E · Abrir en herramienta externa', () => {
  async function openChangesFile(page: Page, options: TauriMockOptions = {}) {
    await gotoProjects(page, options);
    await openMainRepo(page);
    await page.getByRole('tab', { name: /^Cambios/ }).click();
    await page.locator('.file-row', { hasText: 'README.md' }).first().click();
  }

  test('lanza git difftool para el archivo del diff', async ({ page }) => {
    await openChangesFile(page);
    await page.getByRole('button', { name: 'Abrir en herramienta externa' }).click();
    await expect(page.getByText('Abierto en la herramienta externa')).toBeVisible();
    const opened = await calls(page, 'gitConfig.openDiffTool');
    expect(opened.at(-1)?.payload).toMatchObject({ repo: REPO, path: 'README.md', staged: false });
  });

  test('muestra un aviso si no hay herramienta configurada', async ({ page }) => {
    await openChangesFile(page, {
      reject: {
        'gitConfig.openDiffTool': {
          code: 'external-tool.not-configured',
          message: 'No hay herramienta externa configurada',
        },
      },
    });
    await page.getByRole('button', { name: 'Abrir en herramienta externa' }).click();
    await expect(page.getByText('Herramienta externa no disponible')).toBeVisible();
    await expect(page.getByText(/Ajustes → Configuración de git/)).toBeVisible();
  });
});
