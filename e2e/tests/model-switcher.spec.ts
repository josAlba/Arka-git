import { expect, test } from '@playwright/test';

import { gotoProjects, openMainRepo } from '../helpers/app';
import { historyRows, status } from '../helpers/fixtures';

/** F-12: OpenRouter activo, para que haya un modelo que mostrar y cambiar. */
function aiReady() {
  return {
    activeProvider: 'openrouter',
    providers: [
      {
        kind: 'openrouter',
        label: 'OpenRouter',
        recommended: true,
        defaultModel: 'openrouter/free',
        keyUrl: 'https://openrouter.example/keys',
        keyPrefix: 'sk-or-',
        description: 'OpenRouter',
        configured: true,
        model: 'openrouter/free',
      },
    ],
    language: 'es',
    conventionalCommits: true,
  };
}

const stagedStatus = {
  ...status,
  staged: [{ path: 'src/app.py', index: 'modified', worktree: 'unmodified' }],
  canCommit: true,
};

test.describe('F-12 · selector de modelo junto a cada acción de IA', () => {
  test('el asistente y el formulario de commit muestran el modelo y se sincronizan', async ({ page }) => {
    await gotoProjects(page, { fixtures: { aiSettings: aiReady(), status: stagedStatus } });
    await openMainRepo(page);

    // #392: el detalle del commit ya no tiene chip; «Explicar» abre el asistente, que lo lleva
    // junto al botón de enviar.
    await page.locator(`#graph-row-${historyRows[0].hash}`).click();
    await expect(page.locator('.commit-ai-trigger')).toBeVisible();
    await page.keyboard.press('Control+I');
    const chip = page.locator('.assistant-composer .model-switch.compact .model-switch-chip');
    await expect(chip).toHaveText('openrouter/free');
    await expect(chip).toHaveAttribute('title', /OpenRouter · openrouter\/free/);

    await chip.click();
    await page
      .getByRole('dialog', { name: 'Cambiar modelo de IA' })
      .getByRole('option', { name: /Claude Opus 5\.5/ })
      .getByRole('button')
      .click();
    await expect(chip).toHaveText('anthropic/claude-opus-5.5');

    // El formulario de commit (panel WIP) ya ve el modelo nuevo. Se cierra el asistente para
    // dejar sitio al panel.
    await page.keyboard.press('Control+I');
    await expect(page.locator('.assistant-panel')).toBeHidden();
    await page.locator('.wip-row').click();
    const form = page.locator('aside.wip-panel .commit-form');
    await expect(form.locator('.model-switch-chip')).toHaveText('anthropic/claude-opus-5.5');
  });

  test('sin IA configurada los chips compactos no aparecen', async ({ page }) => {
    await gotoProjects(page, { fixtures: { status: stagedStatus } });
    await openMainRepo(page);
    await page.locator('.wip-row').click();
    const form = page.locator('aside.wip-panel .commit-form');
    await expect(form.getByRole('button', { name: 'Generar con IA' })).toBeVisible();
    await expect(form.locator('.model-switch-chip')).toBeHidden();
  });
});
