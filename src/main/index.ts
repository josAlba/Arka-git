import { app, BrowserWindow, dialog, ipcMain, shell, Menu } from 'electron';
import { join } from 'node:path';
import { IPC } from '../shared/contract';
import { createContainer } from './container';
import { registerIpc } from './ipc-router';
import { SafeStorageSecretStore } from './safe-storage-secret-store';
import { runSmoke } from './smoke';

if (process.env.ARKA_USER_DATA) app.setPath('userData', process.env.ARKA_USER_DATA);

let mainWindow: BrowserWindow | null = null;
const isDev = !app.isPackaged && process.env.ELECTRON_RENDERER_URL;

function createWindow(): BrowserWindow {
  const win = new BrowserWindow({
    width: 1440,
    height: 900,
    minWidth: 1024,
    minHeight: 640,
    show: false,
    title: 'Arka Git',
    backgroundColor: '#0d1117',
    titleBarStyle: process.platform === 'darwin' ? 'hiddenInset' : 'default',
    webPreferences: {
      preload: join(__dirname, '../preload/index.cjs'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      webSecurity: true,
      spellcheck: false,
    },
  });
  win.once('ready-to-show', () => win.show());
  // Bloquea navegación y ventanas nuevas; los enlaces https se abren en el navegador del sistema.
  win.webContents.on('will-navigate', (e, url) => {
    if (url !== win.webContents.getURL()) e.preventDefault();
  });
  win.webContents.setWindowOpenHandler(({ url }) => {
    if (url.startsWith('https://')) void shell.openExternal(url);
    return { action: 'deny' };
  });
  if (isDev) void win.loadURL(process.env.ELECTRON_RENDERER_URL!);
  else void win.loadFile(join(__dirname, '../renderer/index.html'));
  return win;
}

app.whenReady().then(() => {
  app.setName('Arka Git');
  const container = createContainer({
    userDataDir: app.getPath('userData'),
    appVersion: app.getVersion(),
    secrets: new SafeStorageSecretStore(join(app.getPath('userData'), 'secrets.json')),
  });
  registerIpc(container, (wc) => mainWindow !== null && wc.id === mainWindow.webContents.id);

  ipcMain.handle(IPC.pickDirectory, async (_e, title?: string) => {
    const r = await dialog.showOpenDialog(mainWindow!, { title: title ?? 'Elige una carpeta', properties: ['openDirectory', 'createDirectory'] });
    return r.canceled ? null : (r.filePaths[0] ?? null);
  });
  ipcMain.handle(IPC.openExternal, async (_e, url: string) => {
    if (typeof url === 'string' && url.startsWith('https://')) await shell.openExternal(url);
  });
  ipcMain.handle(IPC.showInFolder, async (_e, path: string) => {
    if (typeof path === 'string') shell.showItemInFolder(path);
  });

  if (process.platform === 'darwin') Menu.setApplicationMenu(Menu.buildFromTemplate([{ role: 'appMenu' }, { role: 'editMenu' }, { role: 'viewMenu' }, { role: 'windowMenu' }]));
  mainWindow = createWindow();
  mainWindow.on('closed', () => (mainWindow = null));
  if (process.env.ARKA_SMOKE_DIR) mainWindow.once('ready-to-show', () => void runSmoke(mainWindow!, process.env.ARKA_SMOKE_DIR!));

  app.on('activate', () => {
    if (BrowserWindow.getAllWindows().length === 0) mainWindow = createWindow();
  });
});

app.on('window-all-closed', () => {
  if (process.platform !== 'darwin') app.quit();
});
