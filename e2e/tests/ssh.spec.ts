import AxeBuilder from '@axe-core/playwright';
import { expect, test, type Page } from '@playwright/test';

import { installTauriMock, type TauriMockOptions } from '../helpers/tauri-mock';

const WCAG_AA = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'];

async function expectNoSeriousViolations(page: Page, scope?: string) {
  const builder = new AxeBuilder({ page }).withTags(WCAG_AA);
  if (scope) builder.include(scope);
  const results = await builder.analyze();
  const serious = results.violations.filter((v) => ['critical', 'serious'].includes(v.impact ?? ''));
  expect(serious.map((v) => ({ id: v.id, nodes: v.nodes.map((n) => n.target) }))).toEqual([]);
}

async function gotoSsh(page: Page, options: TauriMockOptions = {}) {
  await installTauriMock(page, options);
  await page.goto('/');
  await expect(page.locator('.home')).toBeVisible();
  await page.locator('.home-nav-item', { hasText: 'Remotos SSH' }).click();
  await expect(page.locator('.ssh-screen')).toBeVisible();
}

async function calls(page: Page, type: string) {
  return page.evaluate(
    (t) =>
      (
        window as unknown as { __ARKA_E2E__: { calls: Array<{ type: string; payload: unknown }> } }
      ).__ARKA_E2E__.calls.filter((c) => c.type === t),
    type,
  );
}

const withRepo: TauriMockOptions = {
  fixtures: { sshRepositories: [{ connectionId: 'ssh-dev', path: '/home/ana/src/api' }] },
};

test.describe('F-24.1 E2E · Conexiones SSH', () => {
  test('se llega desde «Añadir repositorio» y lista la conexión guardada', async ({ page }) => {
    await installTauriMock(page);
    await page.goto('/');
    await page.locator('.home-add').click();
    await page.locator('.add-repo-option.t-ssh').click();
    await expect(page.locator('.ssh-screen')).toBeVisible();
    await expect(page.locator('.ssh-card')).toHaveCount(1);
    await expect(page.locator('.ssh-card')).toContainText('ana@dev.example.com');
    await expectNoSeriousViolations(page, '.ssh-screen');
  });

  test('crea una conexión por pasos: servidor, clave, prueba y resumen', async ({ page }) => {
    await gotoSsh(page);
    await page.locator('.ssh-new').click();
    const wizard = page.getByRole('dialog', { name: 'Nueva conexión SSH' });
    await expect(wizard).toBeVisible();

    // Paso 1: servidor (un host con «-» inicial no deja continuar).
    const next = wizard.getByRole('button', { name: 'Siguiente →' });
    await wizard.getByLabel('Host').fill('-oProxyCommand=evil');
    await expect(wizard).toContainText('Host no válido');
    await expect(next).toBeDisabled();
    await wizard.getByLabel('Host').fill('build.example.com');
    await wizard.getByLabel('Usuario').fill('ana');
    await wizard.getByLabel('Puerto').fill('2222');
    await expectNoSeriousViolations(page, '.dialog');
    await next.click();

    // Paso 2: autenticación con clave privada.
    await wizard.locator('[data-auth="key"]').click();
    await expect(wizard.getByLabel('Ruta de la clave privada')).toHaveValue('~/.ssh/id_ed25519');
    await expect(wizard).toContainText('Arka no guarda contraseñas');
    await next.click();

    // Paso 3: prueba de conexión.
    await expect(wizard.locator('.ssh-test-ok')).toHaveText('Conexión correcta');
    await expect(wizard).toContainText('git version 2.43.0');
    await expect(wizard).toContainText('/home/ana');
    await next.click();

    // Paso 4: resumen y guardar.
    await expect(wizard.locator('.cmd-preview')).toContainText(
      'ssh -p 2222 -i ~/.ssh/id_ed25519 ana@build.example.com',
    );
    await wizard.getByRole('button', { name: 'Guardar conexión' }).click();
    await expect(wizard).toBeHidden();
    await expect(page.locator('.ssh-card')).toHaveCount(2);
    await expect(page.locator('.ssh-card').nth(1)).toContainText('ana@build.example.com:2222');

    const saved = await calls(page, 'ssh.saveConnection');
    expect(saved).toHaveLength(1);
    expect(saved[0].payload).toEqual({
      id: null,
      connection: {
        name: '',
        host: 'build.example.com',
        port: 2222,
        user: 'ana',
        auth: { kind: 'key', path: '~/.ssh/id_ed25519' },
      },
    });
    expect(JSON.stringify(saved)).not.toMatch(/password|passphrase/i);
  });

  test('una prueba fallida explica el error y permite guardar igualmente', async ({ page }) => {
    await gotoSsh(page);
    await page.locator('.ssh-new').click();
    const wizard = page.getByRole('dialog', { name: 'Nueva conexión SSH' });
    await wizard.getByLabel('Host').fill('offline.example.com');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard).toContainText('No se pudo conectar con el servidor');
    await expect(wizard).toContainText('Revisa el host, el puerto');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();
    await expect(wizard).toContainText('Sin verificar');
  });

  test('borrar una conexión muestra un resumen y pide confirmación', async ({ page }) => {
    await gotoSsh(page, withRepo);
    await page.locator('.ssh-card .ssh-delete').click();
    const dialog = page.getByRole('dialog', { name: 'Borrar conexión' });
    await expect(dialog).toContainText('ana@dev.example.com');
    await expect(dialog).toContainText('1 repositorio');
    await expect(dialog).toContainText('No se borra nada en el servidor');
    expect(await calls(page, 'ssh.deleteConnection')).toHaveLength(0);
    await dialog.locator('.ssh-delete-confirm').click();
    await expect(dialog).toBeHidden();
    await expect(page.locator('.ssh-card')).toHaveCount(0);
    expect(await calls(page, 'ssh.deleteConnection')).toHaveLength(1);
  });
});

test.describe('F-24.2/F-24.3 E2E · Explorador y búsqueda remota', () => {
  test('explora carpetas, elige una y añade los repositorios encontrados', async ({ page }) => {
    await gotoSsh(page);
    await page.locator('.ssh-card .ssh-explore').click();
    const explorer = page.getByRole('dialog', { name: 'Explorar carpetas remotas' });
    await expect(explorer.getByLabel('Ruta remota')).toHaveValue('/home/ana');
    // Las ocultas no se ven salvo que se pidan.
    await expect(explorer.locator('.remote-entry')).toHaveCount(1);
    await explorer.getByText('Mostrar ocultas').click();
    await expect(explorer.locator('.remote-entry')).toHaveCount(2);
    await explorer.locator('.remote-entry', { hasText: 'src' }).click();
    await expect(explorer.getByLabel('Ruta remota')).toHaveValue('/home/ana/src');
    await expect(explorer.locator('.remote-entry', { hasText: 'api' }).locator('.remote-git')).toBeVisible();
    await expectNoSeriousViolations(page, '.dialog');
    await explorer.locator('.remote-pick').click();

    const wizard = page.getByRole('dialog', { name: 'Buscar repositorios remotos' });
    await expect(wizard.getByLabel('Carpeta remota')).toHaveValue('/home/ana/src');
    await wizard.getByRole('button', { name: 'Buscar' }).click();
    await expect(wizard.locator('.scan-row')).toHaveCount(2);
    await wizard.getByRole('button', { name: 'Añadir 2' }).click();
    await expect(wizard).toBeHidden();

    await expect(page.locator('.ssh-screen .remote-repo')).toHaveCount(2);
    await expect(page.locator('.ssh-screen .remote-repo').first()).toContainText('ana@dev.example.com');
    const find = await calls(page, 'ssh.findRepositories');
    expect(find[0].payload).toEqual({ connectionId: 'ssh-dev', root: '/home/ana/src', depth: 3 });

    // También aparecen en Repositorios, marcados con su conexión.
    await page.locator('.home-nav-item', { hasText: 'Repositorios' }).click();
    await expect(page.locator('.remote-section .remote-repo')).toHaveCount(2);
    await expect(page.locator('.remote-section .remote-conn').first()).toContainText('ana@dev.example.com');
  });

  test('una ruta inexistente muestra el error sin cerrar el explorador', async ({ page }) => {
    await gotoSsh(page);
    await page.locator('.ssh-card .ssh-explore').click();
    const explorer = page.getByRole('dialog', { name: 'Explorar carpetas remotas' });
    await explorer.getByLabel('Ruta remota').fill('/no/existe');
    await explorer.getByRole('button', { name: 'Ir', exact: true }).click();
    await expect(explorer).toContainText('La carpeta remota no existe');
  });
});

test.describe('F-24.4 E2E · Clonar en remoto', () => {
  test('clona por pasos en la carpeta elegida y lo añade a los remotos', async ({ page }) => {
    await gotoSsh(page);
    await page.locator('.ssh-card .ssh-clone').click();
    const wizard = page.getByRole('dialog', { name: 'Clonar en una máquina remota' });
    await wizard.getByLabel('URL del repositorio').fill('git@github.com:ana/api.git');
    await wizard.getByRole('button', { name: 'Siguiente →' }).click();

    await wizard.locator('.ssh-browse').click();
    const explorer = page.getByRole('dialog', { name: 'Explorar carpetas remotas' });
    await explorer.locator('.remote-entry', { hasText: 'src' }).click();
    await expect(explorer.getByLabel('Ruta remota')).toHaveValue('/home/ana/src');
    await explorer.locator('.remote-pick').click();

    const again = page.getByRole('dialog', { name: 'Clonar en una máquina remota' });
    await expect(again.getByLabel('Carpeta remota')).toHaveValue('/home/ana/src');
    await expect(again.getByLabel('Nombre de la carpeta')).toHaveValue('api');
    await again.getByRole('button', { name: 'Clonar' }).click();
    await expect(again).toBeHidden();

    const clone = await calls(page, 'ssh.clone');
    expect(clone[0].payload).toMatchObject({
      connectionId: 'ssh-dev',
      url: 'git@github.com:ana/api.git',
      parentDir: '/home/ana/src',
      directoryName: 'api',
    });
    await expect(page.locator('.ssh-screen .remote-repo')).toContainText('/home/ana/src/api');
  });
});

test.describe('F-24.5 E2E · Terminal remota', () => {
  test('abre una pestaña de terminal ssh en el repositorio remoto', async ({ page }) => {
    await gotoSsh(page, withRepo);
    const row = page.locator('.ssh-screen .remote-repo');
    await expect(row).toContainText('api');
    await expect(row.locator('.remote-status')).toContainText('main');
    await expect(row.locator('.remote-status')).toContainText('2 cambios');
    await row.locator('.remote-terminal').click();

    await expect(page.locator('.ssh-terminal .terminal-panel.open')).toBeVisible();
    await expect(page.locator('.ssh-terminal .terminal-tab')).toHaveCount(1);
    await expect(page.locator('.ssh-terminal .terminal-tab')).toContainText('ssh');
    const opened = await calls(page, 'terminal_open_ssh');
    expect(opened).toHaveLength(1);
    expect(opened[0].payload).toEqual({ connectionId: 'ssh-dev', path: '/home/ana/src/api' });
  });
});

test('filtra las conexiones por servidor y permite recuperar la lista', async ({ page }) => {
  await gotoSsh(page);
  const search = page.locator('.ssh-screen input[type=search]');
  await search.fill('dev.example.com');
  await expect(page.locator('.ssh-card')).toHaveCount(1);
  await search.fill('servidor-inexistente');
  await expect(page.locator('.ssh-card')).toHaveCount(0);
  await search.clear();
  await expect(page.locator('.ssh-card')).toHaveCount(1);
});
