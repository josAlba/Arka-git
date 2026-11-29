import { app, type BrowserWindow } from 'electron';
import { writeFile } from 'node:fs/promises';
import { join } from 'node:path';

/**
 * Modo smoke (solo con ARKA_SMOKE_DIR): recorre pantallas clave y guarda capturas PNG.
 * Lo usa la verificación local y la CI para detectar pantallas rotas.
 */
export async function runSmoke(win: BrowserWindow, outDir: string): Promise<void> {
  const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));
  const shot = async (name: string) => {
    const img = await win.webContents.capturePage();
    await writeFile(join(outDir, `${name}.png`), img.toPNG());
  };
  const js = (code: string) => win.webContents.executeJavaScript(code, true).catch((e) => console.error('smoke', e));
  const click = (selector: string, text?: string) =>
    js(`(() => { const els=[...document.querySelectorAll(${JSON.stringify(selector)})]; const el = ${text ? `els.find(e=>e.textContent.includes(${JSON.stringify(text)}))` : 'els[0]'}; el && el.click(); return !!el; })()`);

  await wait(2500);
  await shot('01-proyectos');
  await click('.card');
  await wait(2500);
  await shot('02-historial');
  await click('.graph-row');
  await wait(1500);
  await shot('03-detalle-commit');
  await click('.viewtab', 'Cambios');
  await wait(1500);
  await click('.file-row');
  await wait(1000);
  await shot('04-cambios');
  await click('.viewtab', 'Actividad');
  await wait(1500);
  await shot('05-actividad');
  await click('.tab[aria-label="Ajustes"]');
  await wait(800);
  await click('.side-item', 'Inteligencia');
  await wait(800);
  await shot('06-ajustes-ia');
  await click('.btn.ai');
  await wait(800);
  await shot('07-wizard-ia');
  app.quit();
}
