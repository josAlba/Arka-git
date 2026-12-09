import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { sshKeys } from '../helpers/fixtures';
import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

// F-32.6–F-32.9 (#235): cargar claves protegidas, importar, borrar y páginas de claves de la forja.

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
const SECRET = 'frase-del-servidor';

async function gotoSshKeys(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await page.getByRole('button', { name: 'Claves SSH', exact: true }).click();
  await expect(page.locator('.ssh-keys')).toBeVisible();
}

const withProtectedRsa: TauriMockOptions = {
  fixtures: { sshKeys: { ...sshKeys, protectedKeys: { servidor_rsa: SECRET } } as never },
};

async function calls(page: Page, type: string) {
  return page.evaluate(
    (t) =>
      (window as unknown as { __ARKA_E2E__: { calls: Array<{ type: string; payload: unknown }> } }).__ARKA_E2E__.calls.filter(
        (c) => c.type === t,
      ),
    type,
  );
}

function card(page: Page, name: string) {
  return page.locator(`.ssh-key-card[data-key="${name}"]`);
}

/** axe en el ámbito dado con los dos temas, sin transiciones. */
async function axeBothThemes(page: Page, scope: string) {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  for (const theme of ['dark', 'light']) {
    await page.evaluate((t) => document.documentElement.setAttribute('data-theme', t), theme);
    const results = await new AxeBuilder({ page }).withTags(WCAG_AA).include(scope).analyze();
    const serious = results.violations
      .filter((v) => ['critical', 'serious'].includes(v.impact ?? ''))
      .map((v) => ({ theme, id: v.id, nodes: v.nodes.map((n) => n.target.join(' ')) }));
    expect(serious).toEqual([]);
  }
}

test.describe('F-32 E2E · Claves SSH: passphrase, importar, borrar y forja', () => {
  test('F-32.6 pide la passphrase de una clave protegida y no la conserva', async ({ page }) => {
    await gotoSshKeys(page, withProtectedRsa);
    await card(page, 'servidor_rsa').locator('.ssh-key-agent-add').click();
    const dialog = page.getByRole('dialog', { name: 'Cargar clave protegida' });
    await expect(dialog).toBeVisible();
    await expect(dialog).toContainText('servidor_rsa');
    const field = dialog.locator('.ssh-unlock-passphrase');
    await expect(field).toHaveAttribute('type', 'password');
    await expect(dialog.locator('.ssh-unlock-confirm')).toBeDisabled();
    await axeBothThemes(page, '.dialog');

    // Passphrase errónea: aviso legible y el campo se vacía.
    await field.fill('otra-cosa');
    await dialog.locator('.ssh-unlock-confirm').click();
    await expect(dialog).toContainText('La passphrase no es correcta');
    await expect(field).toHaveValue('');

    // Correcta (con Intro): se carga y el diálogo se cierra.
    await field.fill(SECRET);
    await field.press('Enter');
    await expect(dialog).toHaveCount(0);
    await expect(card(page, 'servidor_rsa').locator('.ssh-key-loaded')).toBeVisible();
    const sent = (await calls(page, 'sshKeys.addToAgent')).map((c) => c.payload);
    expect(sent).toEqual([
      { name: 'servidor_rsa' },
      { name: 'servidor_rsa', passphrase: 'otra-cosa' },
      { name: 'servidor_rsa', passphrase: SECRET },
    ]);
    const values = await page.locator('input').evaluateAll((inputs) =>
      inputs.map((i) => (i as HTMLInputElement).value),
    );
    expect(values).not.toContain(SECRET);
  });

  test('F-32.7 importa una clave por ruta tras revisar el resumen', async ({ page }) => {
    await gotoSshKeys(page);
    await page.locator('.ssh-keys-import').click();
    const wizard = page.getByRole('dialog', { name: 'Importar clave SSH' });
    await expect(wizard).toBeVisible();
    await expect(wizard.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();
    await wizard.getByLabel('Ruta de la clave privada').fill('/home/ana/Descargas/trabajo.pub');
    await expect(wizard.getByLabel('Nombre de archivo')).toHaveValue('trabajo');
    await axeBothThemes(page, '.dialog');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    await expect(wizard.locator('.summary')).toContainText('/home/ana/Descargas/trabajo');
    await expect(wizard.locator('.summary')).toContainText('~/.ssh/trabajo (0600)');
    expect(await calls(page, 'sshKeys.import')).toHaveLength(0);
    await wizard.getByRole('button', { name: 'Importar', exact: true }).click();
    await expect(wizard).toHaveCount(0);
    await expect(page.locator('.toast')).toContainText('Clave importada');
    await expect(card(page, 'trabajo')).toContainText('SHA256:e2eImportedtrabajo');
    expect((await calls(page, 'sshKeys.import'))[0].payload).toEqual({
      path: '/home/ana/Descargas/trabajo.pub',
      name: 'trabajo',
    });
  });

  test('F-32.7 importar no sobrescribe una clave existente', async ({ page }) => {
    await gotoSshKeys(page);
    await page.locator('.ssh-keys-import').click();
    const wizard = page.getByRole('dialog', { name: 'Importar clave SSH' });
    await wizard.getByLabel('Ruta de la clave privada').fill('/tmp/otra/id_ed25519');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Importar', exact: true }).click();
    await expect(wizard).toContainText('Ya existe una clave con el nombre id_ed25519');
    await expect(page.locator('.ssh-key-card')).toHaveCount(2);
  });

  test('F-32.8 borra una clave solo tras escribir su nombre', async ({ page }) => {
    await gotoSshKeys(page);
    await card(page, 'servidor_rsa').locator('.ssh-key-delete').click();
    const wizard = page.getByRole('dialog', { name: 'Borrar la clave servidor_rsa' });
    await expect(wizard).toBeVisible();
    await expect(wizard.locator('.ssh-delete-summary')).toContainText('/home/ana/.ssh/servidor_rsa.pub');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    const confirm = wizard.getByRole('button', { name: 'Borrar clave' });
    await expect(confirm).toBeDisabled();
    await wizard.locator('.ssh-delete-confirm').fill('servidor');
    await expect(confirm).toBeDisabled();
    await axeBothThemes(page, '.dialog');
    await wizard.locator('.ssh-delete-confirm').fill('servidor_rsa');
    await expect(confirm).toBeEnabled();
    expect(await calls(page, 'sshKeys.delete')).toHaveLength(0);
    await confirm.click();
    await expect(wizard).toHaveCount(0);
    await expect(page.locator('.toast')).toContainText('Clave borrada');
    await expect(page.locator('.ssh-key-card')).toHaveCount(1);
    expect((await calls(page, 'sshKeys.delete'))[0].payload).toEqual({
      name: 'servidor_rsa',
      confirmation: 'servidor_rsa',
    });
  });

  test('F-32.9 abre la página de claves SSH de cada forja', async ({ page }) => {
    await gotoSshKeys(page);
    const group = page.getByRole('group', { name: 'Claves en tu forja:' });
    await group.getByRole('button', { name: 'Abrir la página de claves SSH de GitHub' }).click();
    await group.getByRole('button', { name: 'Abrir la página de claves SSH de GitLab' }).click();
    await group.getByRole('button', { name: 'Abrir la página de claves SSH de Bitbucket' }).click();
    await expect
      .poll(async () => (await calls(page, 'shell.openExternal')).map((c) => c.payload))
      .toEqual([
        { url: 'https://github.com/settings/keys' },
        { url: 'https://gitlab.com/-/user_settings/ssh_keys' },
        { url: 'https://bitbucket.org/account/settings/ssh-keys/' },
      ]);
    // Solo la fila nueva: el estado del agente y la insignia «En el agente» tienen un contraste
    // previo insuficiente en tema claro (fuera del alcance de #235).
    await axeBothThemes(page, '.ssh-keys-forges');
  });
});
