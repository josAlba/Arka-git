import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];
const PASSPHRASE = 'frase-super-secreta';

async function expectNoSeriousViolations(page: Page, scope?: string) {
  const builder = new AxeBuilder({ page }).withTags(WCAG_AA);
  if (scope) builder.include(scope);
  const results = await builder.analyze();
  const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
  expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
}

async function gotoSshKeys(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.getByRole('button', { name: 'Ajustes' }).click();
  await page.getByRole('button', { name: 'Claves SSH', exact: true }).click();
  await expect(page.locator('.ssh-keys')).toBeVisible();
}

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

test.describe('F-32 E2E · Ajustes → Claves SSH', () => {
  test('F-32.1 lista las claves con tipo, huella, comentario y estado del agente', async ({ page }) => {
    await gotoSshKeys(page);
    await expect(page.locator('.ssh-key-card')).toHaveCount(2);
    const ed = card(page, 'id_ed25519');
    await expect(ed).toContainText('ED25519 · 256');
    await expect(ed).toContainText('ana.pruebas@e2e.test');
    await expect(ed).toContainText('SHA256:e2eFakeFingerprintEd25519');
    await expect(ed.locator('.ssh-key-loaded')).toHaveText('En el agente');
    await expect(ed.locator('.ssh-key-agent-add')).toHaveCount(0);
    const rsa = card(page, 'servidor_rsa');
    await expect(rsa).toContainText('RSA · 4096');
    await expect(rsa).toContainText('Sin comentario');
    await expect(rsa.locator('.ssh-key-loaded')).toHaveCount(0);
    await expect(page.locator('.ssh-keys-agent')).toContainText('Activo · 1 cargadas');
    await expectNoSeriousViolations(page, '.ssh-keys');
  });

  test('F-32.2 genera una clave con passphrase sin mostrarla ni conservarla', async ({ page }) => {
    await gotoSshKeys(page);
    await page.locator('.ssh-keys-generate').click();
    const wizard = page.getByRole('dialog', { name: 'Generar clave SSH' });
    await expect(wizard).toBeVisible();
    // Paso 1: Ed25519 por defecto y nombre libre sugerido.
    await expect(wizard.getByRole('radio', { name: /^Ed25519/ })).toHaveAttribute('aria-checked', 'true');
    await expect(wizard.getByLabel('Nombre de archivo')).toHaveValue('id_ed25519_2');
    await expectNoSeriousViolations(page, '.dialog');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    // Paso 2: comentario = email de git; la passphrase se confirma.
    await expect(wizard.getByLabel('Comentario')).toHaveValue('ana.pruebas@e2e.test');
    await wizard.locator('.ssh-key-passphrase').fill(PASSPHRASE);
    await expect(wizard.locator('.ssh-key-passphrase')).toHaveAttribute('type', 'password');
    await wizard.locator('.ssh-key-passphrase-confirm').fill('otra-cosa');
    await expect(wizard).toContainText('Las passphrases no coinciden');
    await expect(wizard.getByRole('button', { name: 'Siguiente →' })).toBeDisabled();
    await wizard.locator('.ssh-key-passphrase-confirm').fill(PASSPHRASE);
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    // Paso 3: resumen con el comando, sin la passphrase.
    await expect(wizard.locator('.summary')).toContainText('~/.ssh/id_ed25519_2');
    await expect(wizard.locator('.cmd-preview')).toContainText('ssh-keygen -t ed25519');
    // F-32.5: con passphrase no hay `-N`; OpenSSH la pide por SSH_ASKPASS.
    await expect(wizard.locator('.cmd-preview')).toContainText('SSH_ASKPASS=arka-git ssh-keygen');
    await expect(wizard.locator('.cmd-preview')).not.toContainText('-N');
    await expect(page.locator('body')).not.toContainText(PASSPHRASE);
    await wizard.getByRole('button', { name: 'Generar', exact: true }).click();

    await expect(wizard.locator('.ssh-keygen-done')).toHaveText('Clave generada');
    await expect(wizard.locator('.ssh-public-key')).toContainText('ssh-ed25519 ');
    await expect(wizard).toContainText('SHA256:e2eGeneratedid_ed25519_2');
    const sent = await calls(page, 'sshKeys.generate');
    expect(sent[0].payload).toMatchObject({
      keyType: 'ed25519',
      name: 'id_ed25519_2',
      comment: 'ana.pruebas@e2e.test',
      passphrase: PASSPHRASE,
    });
    await wizard.getByRole('button', { name: 'Cerrar' }).click();
    await expect(wizard).toHaveCount(0);
    await expect(page.locator('.ssh-key-card')).toHaveCount(3);
    // La passphrase no queda en ningún campo de la interfaz.
    const values = await page.locator('input').evaluateAll((inputs) =>
      inputs.map((i) => (i as HTMLInputElement).value),
    );
    expect(values).not.toContain(PASSPHRASE);
  });

  test('F-32.2 no sobrescribe una clave existente', async ({ page }) => {
    await gotoSshKeys(page);
    await page.locator('.ssh-keys-generate').click();
    const wizard = page.getByRole('dialog', { name: 'Generar clave SSH' });
    await wizard.getByLabel('Nombre de archivo').fill('id_ed25519');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Generar', exact: true }).click();
    await expect(wizard).toContainText('Ya existe una clave con el nombre id_ed25519');
    await expect(page.locator('.ssh-key-card')).toHaveCount(2);
  });

  test('F-32.3 copia la pública y añade una clave al agente', async ({ page }) => {
    await gotoSshKeys(page);
    await card(page, 'id_ed25519').locator('.ssh-key-copy').click();
    await expect(page.locator('.toast')).toContainText('Clave pública copiada');
    expect((await calls(page, 'sshKeys.publicKey'))[0].payload).toEqual({ name: 'id_ed25519' });

    await card(page, 'servidor_rsa').locator('.ssh-key-agent-add').click();
    await expect(card(page, 'servidor_rsa').locator('.ssh-key-loaded')).toBeVisible();
    expect((await calls(page, 'sshKeys.addToAgent'))[0].payload).toEqual({ name: 'servidor_rsa' });
  });

  test('F-32.3 prueba la conexión y distingue éxito de clave rechazada', async ({ page }) => {
    await gotoSshKeys(page);
    await card(page, 'id_ed25519').locator('.ssh-key-test').click();
    const dialog = page.getByRole('dialog', { name: 'Probar conexión SSH' });
    await expect(dialog.locator('.cmd-preview')).toContainText('git@github.com');
    await expect(dialog.locator('.cmd-preview')).toContainText('IdentitiesOnly=yes');
    await dialog.locator('.ssh-key-test-run').click();
    await expect(dialog.locator('.ssh-test-result.ok')).toContainText('Autenticado como ana-e2e');
    await expectNoSeriousViolations(page, '.dialog');

    await dialog.getByRole('radio', { name: 'GitLab' }).click();
    await expect(dialog.locator('.cmd-preview')).toContainText('git@gitlab.com');
    await dialog.locator('.ssh-key-test-run').click();
    await expect(dialog.locator('.ssh-test-result.denied')).toContainText('La forja rechazó la clave');
    const sent = await calls(page, 'sshKeys.test');
    expect(sent.map((c) => c.payload)).toEqual([
      { forge: 'github', name: 'id_ed25519' },
      { forge: 'gitlab', name: 'id_ed25519' },
    ]);
  });

  test('F-32.3 sube la clave a GitHub tras resumen y confirmación', async ({ page }) => {
    await gotoSshKeys(page);
    await card(page, 'id_ed25519').locator('.ssh-key-upload').click();
    const dialog = page.getByRole('dialog', { name: 'Subir clave a GitHub' });
    await expect(dialog).toContainText('ana-e2e · github.com');
    await expect(dialog).toContainText('SHA256:e2eFakeFingerprintEd25519');
    await expect(dialog.locator('.ssh-upload-title')).toHaveValue('Arka Git · ana.pruebas@e2e.test');
    await dialog.locator('.ssh-upload-title').fill('Portátil de Ana');
    await expect(dialog.locator('.cmd-preview')).toContainText('gh ssh-key add ~/.ssh/id_ed25519.pub');
    expect(await calls(page, 'sshKeys.uploadToGitHub')).toHaveLength(0);
    await dialog.locator('.ssh-key-upload-confirm').click();
    await expect(dialog).toHaveCount(0);
    await expect(page.locator('.toast')).toContainText('Clave subida a GitHub');
    expect((await calls(page, 'sshKeys.uploadToGitHub'))[0].payload).toEqual({
      name: 'id_ed25519',
      title: 'Portátil de Ana',
    });
  });

  test('F-32.3 sin gh autenticado no se ofrece subir a GitHub', async ({ page }) => {
    await gotoSshKeys(page, {
      fixtures: {
        ghStatus: {
          installed: true,
          authenticated: false,
          version: '2.62.0',
          user: null,
          host: null,
          detail: 'Ejecuta gh auth login',
        } as never,
      },
    });
    await expect(page.locator('.ssh-key-card')).toHaveCount(2);
    await expect(page.locator('.ssh-key-upload')).toHaveCount(0);
  });
});
