import { useEffect, useState } from 'react';
import { api } from '../../lib/api';
import { reportError, useApp } from '../../lib/store';
import { Callout, CommandPreview, Field, Toggle, Wizard } from '../../components/ui';

const TEMPLATES = ['Node', 'Python', 'Java', 'Go', 'Rust', 'PHP', 'DotNet'];
const NAME_OK = /^[^\\/:*?"<>|]+$/;

/** F-01.2 Inicializar repositorio: Ubicación → Opciones → Resumen. */
export function InitWizard({ onClose, initialDir }: { onClose: () => void; initialDir?: string }) {
  const [step, setStep] = useState(0);
  const [parentDir, setParentDir] = useState(initialDir ?? '');
  const [name, setName] = useState('');
  const [branch, setBranch] = useState('main');
  const [branchError, setBranchError] = useState<string | null>(null);
  const [gitignore, setGitignore] = useState<string | null>('Node');
  const [license, setLicense] = useState<'MIT' | 'Apache-2.0' | 'GPL-3.0' | null>('MIT');
  const [readme, setReadme] = useState(true);
  const [busy, setBusy] = useState(false);
  const openRepo = useApp((s) => s.openRepo);

  useEffect(() => {
    api.query('vc.validateBranchName', { name: branch }).then((v) => setBranchError(v.valid ? null : (v.error ?? null)), () => {});
  }, [branch]);

  const nameError = name && !NAME_OK.test(name) ? 'El nombre no puede contener / \\ : * ? " < > |' : null;
  const sep = parentDir.includes('\\') ? '\\' : '/';
  const target = parentDir && name ? `${parentDir.replace(/[\\/]$/, '')}${sep}${name}` : '';
  const valid = [parentDir && name && !nameError, !branchError, true];

  const create = async () => {
    setBusy(true);
    try {
      const r = await api.command('workspace.init', { parentDir, name, initialBranch: branch, gitignoreTemplate: gitignore, license, withReadme: readme });
      useApp.getState().toast({ kind: 'success', title: 'Repositorio creado', message: r.path });
      openRepo(r.path);
      onClose();
    } catch (e) {
      reportError(e, 'No se pudo crear el repositorio');
    } finally {
      setBusy(false);
    }
  };

  return (
    <Wizard
      title="Crear un repositorio nuevo"
      steps={['Ubicación', 'Opciones', 'Resumen']}
      step={step}
      onClose={onClose}
      onBack={() => setStep(step - 1)}
      onNext={() => (step < 2 ? setStep(step + 1) : create())}
      nextDisabled={!valid[step]}
      nextLabel={step === 2 ? 'Crear repositorio' : undefined}
      busy={busy}
    >
      {step === 0 && (
        <>
          <Field label="¿Dónde quieres crearlo?" help="Se creará una carpeta nueva dentro de esta ubicación.">
            <div className="row">
              <input className="input" value={parentDir} onChange={(e) => setParentDir(e.target.value)} placeholder="/Users/tu/proyectos" />
              <button className="btn" onClick={async () => setParentDir((await api.pickDirectory('Carpeta donde crear el repositorio')) ?? parentDir)}>
                Elegir…
              </button>
            </div>
          </Field>
          <Field label="Nombre del proyecto" error={nameError} ok={target ? `Se creará ${target}` : null}>
            <input className={`input ${nameError ? 'invalid' : ''}`} value={name} onChange={(e) => setName(e.target.value)} placeholder="mi-proyecto" autoFocus />
          </Field>
        </>
      )}
      {step === 1 && (
        <>
          <Field label="Rama inicial" error={branchError} help="La mayoría de proyectos usan main.">
            <input className={`input ${branchError ? 'invalid' : ''}`} value={branch} onChange={(e) => setBranch(e.target.value)} />
          </Field>
          <Field label=".gitignore" help="Evita subir archivos generados o secretos.">
            <select className="select" value={gitignore ?? ''} onChange={(e) => setGitignore(e.target.value || null)}>
              <option value="">Ninguno</option>
              {TEMPLATES.map((t) => (
                <option key={t}>{t}</option>
              ))}
            </select>
          </Field>
          <Field label="Licencia">
            <select className="select" value={license ?? ''} onChange={(e) => setLicense((e.target.value || null) as never)}>
              <option value="">Ninguna</option>
              <option>MIT</option>
              <option>Apache-2.0</option>
              <option>GPL-3.0</option>
            </select>
          </Field>
          <Toggle checked={readme} onChange={setReadme} label="Crear README.md" />
        </>
      )}
      {step === 2 && (
        <>
          <Callout kind="info" icon="📦">
            Se va a crear <strong>{target}</strong>
          </Callout>
          <ul className="summary-list">
            <li>Repositorio git con rama <strong>{branch}</strong></li>
            {readme && <li>README.md</li>}
            {gitignore && <li>.gitignore ({gitignore})</li>}
            {license && <li>Licencia {license}</li>}
            {(readme || gitignore || license) && <li>Commit inicial «chore: initial commit»</li>}
          </ul>
          <CommandPreview>{`git init -b ${branch} "${target}"${readme || gitignore || license ? '\ngit add … && git commit -m "chore: initial commit"' : ''}`}</CommandPreview>
        </>
      )}
    </Wizard>
  );
}
