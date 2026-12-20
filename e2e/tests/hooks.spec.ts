import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo, openRepoTab } from '../helpers/app';
import { REPO, hooks, status } from '../helpers/fixtures';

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

const stagedStatus = {
  ...status,
  staged: [{ path: 'src/app.py', index: 'modified', worktree: 'unmodified' }],
  canCommit: true,
};

const commitMsgHook = {
  name: 'commit-msg',
  path: `${REPO}/.git/hooks/commit-msg`,
  active: true,
  executable: true,
  manager: 'arka',
};

const hookFailure = {
  code: 'git.hook-failed',
  message: 'El hook «pre-commit» ha fallado con código 1. Revisa su salida.',
  hook: {
    hook: 'pre-commit',
    exitCode: 1,
    stdout: '',
    stderr: Array.from({ length: 20 }, (_, i) => `línea ${i + 1}`).join('\n'),
    durationMs: 1200,
  },
};

async function openHooks(page: Page) {
  await openRepoTab(page, 'Hooks');
  await expect(page.locator('.hook-row')).toHaveCount(hooks.hooks.length);
}

test.describe('F-29 E2E · Hooks de git', () => {
  test('sin hooks muestra un ejemplo y una sola acción de instalación', async ({ page }) => {
    await gotoProjects(page, { fixtures: { hooks: { ...hooks, hooks: [], managers: [] } } });
    await openMainRepo(page);
    await openRepoTab(page, 'Hooks');
    await expect(page.locator('.hooks-empty .hooks-example')).toContainText('feat(ui)');
    await expect(page.locator('.hooks-install')).toHaveCount(1);
    await expect(page.locator('.hooks-empty .hooks-install')).toBeEnabled();
  });

  test('lista los hooks con estado, gestor, permisos y última salida', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openHooks(page);

    await expect(page.locator('.hooks-dir')).toHaveText(hooks.dir);
    const rows = page.locator('.hook-row');
    await expect(rows.first()).toContainText('pre-commit');
    await expect(rows.first().locator('.hook-state.on')).toHaveText('Activo');
    await expect(rows.first().locator('.hook-manager')).toHaveText('pre-commit');
    await expect(rows.nth(1).locator('.hook-state.warn')).toHaveText('No ejecutable');
    // Un hook sin permiso de ejecución o desactivado no se puede «Ejecutar ahora».
    await expect(rows.nth(1).locator('.hook-run')).toBeDisabled();
    await expect(rows.nth(2)).toHaveClass(/inactive/);
    await expect(rows.nth(2).locator('.hook-run')).toBeDisabled();

    // Última salida conocida.
    await rows.first().locator('.hook-last').click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toContainText('Última salida de pre-commit');
    await expect(dialog.locator('.hook-code.failed')).toHaveText('Código de salida 1');
    await expect(dialog.locator('.hook-output-text')).toContainText('F401 unused import');
    await dialog.press('Escape');

    // Contenido en solo lectura.
    await rows.first().locator('.hook-view').click();
    await expect(page.getByRole('dialog')).toContainText('Contenido de pre-commit');
    await expect(page.locator('.hook-content')).toContainText('# hook pre-commit');
    await expect(page.locator('.hook-content-path')).toHaveText(`${hooks.dir}/pre-commit`);
  });

  test('desactivar y reactivar piden confirmación y renombran de forma reversible', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openHooks(page);

    const rows = page.locator('.hook-row');
    await rows.first().locator('.hook-toggle').click();
    const wizard = page.getByRole('dialog');
    await expect(wizard).toContainText('Desactivar pre-commit');
    await expect(wizard.locator('.cmd-preview')).toContainText(
      'pre-commit → pre-commit.disabled',
    );
    // Nada ocurre hasta confirmar.
    expect(await calls(page, 'vc.hooks.setEnabled')).toEqual([]);
    await wizard.getByRole('button', { name: 'Desactivar' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.hooks.setEnabled')).map((c) => c.payload))
      .toEqual([{ repo: REPO, name: 'pre-commit', enabled: false }]);

    await rows.nth(2).locator('.hook-toggle').click();
    await page.getByRole('dialog').getByRole('button', { name: 'Activar' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.hooks.setEnabled')).map((c) => c.payload.enabled))
      .toEqual([false, true]);
  });

  test('«Ejecutar ahora» muestra salida, código y duración sin lanzar el commit', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { hooks: { ...hooks, hooks: [...hooks.hooks, commitMsgHook] } },
    });
    await openMainRepo(page);
    await openRepoTab(page, 'Hooks');

    const row = page.locator('.hook-row', { hasText: 'commit-msg' });
    await row.locator('.hook-run').click();
    const wizard = page.getByRole('dialog');
    await expect(wizard).toContainText('git hook run commit-msg -- <mensaje>');
    await wizard.locator('.hook-message').fill('feat: probar el hook');
    await wizard.getByRole('button', { name: 'Ejecutar ahora' }).click();
    await expect(wizard.locator('.hook-code.ok')).toHaveText('Código de salida 0');
    await expect(wizard.locator('.hook-duration')).toContainText('1.5 s');
    await expect(wizard.locator('.hook-output-text')).toContainText('lint ok');
    expect((await calls(page, 'vc.hooks.run')).map((c) => c.payload)).toEqual([
      { repo: REPO, name: 'commit-msg', message: 'feat: probar el hook' },
    ]);
    expect(await calls(page, 'vc.commit.create')).toEqual([]);
  });

  test('instalar el hook de ejemplo pide confirmación y no se ofrece si ya hay commit-msg', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);
    await openHooks(page);

    await page.locator('.hooks-install').click();
    const wizard = page.getByRole('dialog');
    await expect(wizard).toContainText(`${hooks.dir}/commit-msg`);
    await expect(wizard).toContainText('no se toca');
    await wizard.getByRole('button', { name: 'Instalar hook de ejemplo' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.hooks.installSample')).map((c) => c.payload))
      .toEqual([{ repo: REPO }]);
  });

  test('con commit-msg ya presente, la instalación está deshabilitada', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { hooks: { ...hooks, hooks: [...hooks.hooks, commitMsgHook] } },
    });
    await openMainRepo(page);
    await openRepoTab(page, 'Hooks');
    await expect(page.locator('.hooks-install')).toBeDisabled();
  });

  test('un pre-commit que falla muestra su salida y ofrece «Reintentar» sin saltarlo', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { status: stagedStatus },
      reject: { 'vc.commit.create': hookFailure },
    });
    await openMainRepo(page);
    await page.getByRole('tab', { name: /^Cambios/ }).click();

    // Aviso en el formulario: el pre-commit se ejecutará al hacer commit.
    await expect(page.locator('.commit-hooks-notice')).toContainText('pre-commit');

    await page.locator('.commit-box .commit-card-summary').first().fill('feat: algo');
    await page.locator('.commit-box button.btn.primary').click();

    const panel = page.getByRole('dialog');
    await expect(panel).toContainText('El hook pre-commit ha fallado');
    await expect(panel.locator('.hook-code.failed')).toHaveText('Código de salida 1');
    // Resumen con las últimas líneas y «Ver salida completa».
    await expect(panel.locator('.hook-output-text')).toContainText('línea 20');
    await expect(panel.locator('.hook-output-text')).not.toContainText('línea 8');
    await panel.getByRole('button', { name: 'Ver salida completa' }).click();
    await expect(panel.locator('.hook-output-text.full')).toContainText('línea 8');

    await panel.locator('.hook-retry').click();
    await expect.poll(async () => (await calls(page, 'vc.commit.create')).length).toBe(2);
    // Nunca se salta: el reintento es el mismo commit, sin opciones extra.
    const payloads = (await calls(page, 'vc.commit.create')).map((c) => c.payload);
    expect(payloads[1]).toEqual(payloads[0]);
  });

  test('#277 · el panel WIP del Historial usa el mismo formulario de commit que Cambios', async ({ page }) => {
    await gotoProjects(page, { fixtures: { status: stagedStatus } });
    await openMainRepo(page);
    await page.locator('.wip-row').click();
    const form = page.locator('aside.wip-panel .commit-form');
    await expect(form).toBeVisible();

    await expect(form.locator('.commit-hooks-notice')).toContainText('pre-commit');
    await expect(form.locator('.counter')).toHaveText('0/72');
    await expect(form.getByRole('button', { name: 'Generar con IA' })).toBeEnabled();
    const submit = form.locator('button.btn.primary');
    await expect(submit).toBeDisabled();
    await expect(submit).toContainText('Commit (1)');
    await expect(form.locator('.commit-form-hint')).toHaveText('Escribe un resumen');

    await form.locator('.commit-card-summary').first().fill('feat: algo');
    await expect(form.locator('.counter')).toHaveText('10/72');
    await expect(submit).toBeEnabled();
    await expect(form.locator('.commit-form-hint')).toBeEmpty();
  });

  test('un pre-push que falla abre el panel del hook con «Reintentar»', async ({ page }) => {
    await gotoProjects(page, {
      reject: {
        'vc.push': {
          ...hookFailure,
          message: 'El hook «pre-push» ha fallado con código 2.',
          hook: { ...hookFailure.hook, hook: 'pre-push', exitCode: 2, stderr: 'tests rotos' },
        },
      },
    });
    await openMainRepo(page);
    await page.locator('button.tool', { hasText: 'Publicar' }).first().click();
    const panel = page.getByRole('dialog');
    await expect(panel).toContainText('El hook pre-push ha fallado');
    await expect(panel.locator('.hook-output-text')).toContainText('tests rotos');
    await panel.locator('.hook-retry').click();
    await expect.poll(async () => (await calls(page, 'vc.push')).length).toBe(2);
  });
});
