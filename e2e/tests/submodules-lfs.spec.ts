import { expect, test, type Page } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { REPO, lfsStatus, status, submodules } from '../helpers/fixtures';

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

test.describe('F-26 E2E · Submódulos y Git LFS', () => {
  test('lista los submódulos con su estado y lanza update, sync y abrir', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.getByRole('tab', { name: 'Submódulos' }).click();
    const rows = page.locator('.submodule-row');
    await expect(rows).toHaveCount(submodules.length);
    await expect(rows.first()).toContainText('vendor/lib');
    await expect(rows.first()).toContainText('https://github.com/arka/lib.git');
    await expect(rows.first().locator('.submodule-state')).toHaveText('Al día');
    await expect(rows.nth(1).locator('.submodule-state')).toHaveText('Sin inicializar');
    // Un submódulo sin inicializar no se puede abrir como repositorio.
    await expect(
      rows.nth(1).getByRole('button', { name: 'Abrir el submódulo como repositorio' }),
    ).toBeDisabled();

    await page.locator('.submodules-update').click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.update')).map((c) => c.payload.path ?? null))
      .toEqual([null]);

    await rows.nth(1).getByRole('button', { name: 'Sincronizar la URL desde .gitmodules' }).click();
    await expect
      .poll(async () => (await calls(page, 'vc.submodules.sync')).map((c) => c.payload.path))
      .toEqual(['docs/theme']);

    await rows.first().getByRole('button', { name: 'Abrir el submódulo como repositorio' }).click();
    await expect(page.locator('.titlebar-tabs')).toContainText('lib');
  });

  test('avisa si falta git-lfs y muestra los punteros', async ({ page }) => {
    await gotoProjects(page);
    await openMainRepo(page);

    await page.getByRole('tab', { name: 'Submódulos' }).click();
    await expect(page.locator('.submodules-view .callout.warn')).toContainText('Falta git-lfs');
    await expect(page.locator('.lfs-pattern')).toHaveText(lfsStatus.patterns);
    await expect(page.locator('.lfs-file')).toHaveCount(lfsStatus.files.length);
    await expect(page.locator('.lfs-file.pointer')).toContainText('video/intro.mp4');
    // Sin la herramienta no se ofrece descargar.
    await expect(page.locator('.lfs-pull')).toBeDisabled();
  });

  test('con git-lfs instalado, «Descargar archivos» lanza git lfs pull', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: { lfsStatus: { ...lfsStatus, installed: true, version: 'git-lfs/3.6.1' } },
    });
    await openMainRepo(page);

    await page.getByRole('tab', { name: 'Submódulos' }).click();
    await expect(page.locator('.submodules-view .callout.warn')).toHaveCount(0);
    await page.locator('.lfs-pull').click();
    await expect
      .poll(async () => (await calls(page, 'vc.lfs.pull')).map((c) => c.payload.repo))
      .toEqual([REPO]);
  });

  test('en Cambios, un submódulo modificado se muestra como submódulo', async ({ page }) => {
    await gotoProjects(page, {
      fixtures: {
        status: {
          ...status,
          unstaged: [
            ...status.unstaged,
            { path: 'vendor/lib', index: 'unmodified', worktree: 'modified' },
          ],
          submodules: [
            { path: 'vendor/lib', commitChanged: false, modified: true, untracked: false },
          ],
        },
      },
    });
    await openMainRepo(page);

    await page.getByRole('tab', { name: /^Cambios/ }).click();
    const row = page.locator('.file-row.submodule');
    await expect(row).toHaveCount(1);
    await expect(row).toContainText('vendor/lib');
    await expect(row.locator('.submodule-badge')).toHaveText('submódulo');
    await expect(row.locator('.submodule-badge')).toHaveAttribute(
      'title',
      'El submódulo tiene cambios sin guardar',
    );
    await expect(page.locator('.file-row', { hasText: 'README.md' })).not.toHaveClass(/submodule/);
  });
});
