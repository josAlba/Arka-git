// Empaqueta para el SO actual. ARKA_RELEASE_DIR permite sacar los instaladores a otro disco (p. ej. uno externo).
import { spawnSync } from 'node:child_process';

const args = ['electron-builder', ...process.argv.slice(2), '--publish', 'never'];
if (process.env.ARKA_RELEASE_DIR) args.push(`-c.directories.output=${process.env.ARKA_RELEASE_DIR}/\${version}`);
const r = spawnSync('npx', args, { stdio: 'inherit', shell: process.platform === 'win32' });
process.exit(r.status ?? 1);
