import { useEffect, useRef, useState } from 'react';
import { api } from '../../lib/api';
import { useApp } from '../../lib/store';
import { CommandPreview, Field, Wizard } from '../../components/ui';

/** F-01.4 Clonar: Origen → Destino → Progreso. */
export function CloneWizard({ onClose, initialDir }: { onClose: () => void; initialDir?: string }) {
  const [step, setStep] = useState(0);
  const [url, setUrl] = useState('');
  const [urlState, setUrlState] = useState<{ valid: boolean; error?: string; suggestedName?: string }>({ valid: false });
  const [parentDir, setParentDir] = useState(initialDir ?? '');
  const [dir, setDir] = useState('');
  const [branch, setBranch] = useState('');
  const [shallow, setShallow] = useState(false);
  const [log, setLog] = useState<string[]>([]);
  const [percent, setPercent] = useState(0);
  const [status, setStatus] = useState<'idle' | 'running' | 'done' | 'error'>('idle');
  const [error, setError] = useState<string | null>(null);
  const cancelRef = useRef<() => void>(() => {});
  const openRepo = useApp((s) => s.openRepo);

  useEffect(() => {
    if (!url) return setUrlState({ valid: false });
    api.query('workspace.validateCloneUrl', { url }).then((v) => {
      setUrlState(v);
      if (v.valid && v.suggestedName && !dir) setDir(v.suggestedName);
    }, () => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [url]);

  const start = () => {
    setStep(2);
    setStatus('running');
    setLog([]);
    const s = api.streamCommand(
      'workspace.clone',
      { url, parentDir, directoryName: dir, branch: branch || undefined, depth: shallow ? 1 : undefined },
      (line) => {
        setLog((l) => [...l.slice(-200), line]);
        const m = /(\d+)%/.exec(line);
        if (m) setPercent(Number(m[1]));
      },
    );
    cancelRef.current = s.cancel;
    s.result.then(
      (r) => {
        setStatus('done');
        setPercent(100);
        useApp.getState().toast({ kind: 'success', title: 'Repositorio clonado', message: r.path });
        openRepo(r.path);
        onClose();
      },
      (e: Error) => {
        setStatus('error');
        setError(e.message);
      },
    );
  };

  const cmd = `git clone${branch ? ` --branch ${branch}` : ''}${shallow ? ' --depth 1' : ''} ${url || '<url>'} "${parentDir}/${dir}"`;

  return (
    <Wizard
      title="Clonar un repositorio"
      steps={['Origen', 'Destino', 'Progreso']}
      step={step}
      onClose={() => {
        if (status === 'running') cancelRef.current();
        onClose();
      }}
      onBack={() => setStep(step - 1)}
      onNext={() => (step === 0 ? setStep(1) : step === 1 ? start() : onClose())}
      nextDisabled={step === 0 ? !urlState.valid : step === 1 ? !parentDir || !dir : status !== 'error'}
      nextLabel={step === 1 ? 'Clonar' : step === 2 ? 'Cerrar' : undefined}
      busy={status === 'running'}
      hideFooter={step === 2 && status === 'running'}
    >
      {step === 0 && (
        <Field label="URL del repositorio" error={url && !urlState.valid ? (urlState.error ?? 'URL no válida') : null} ok={urlState.valid ? 'URL válida' : null} help="HTTPS (https://github.com/usuario/repo.git) o SSH (git@github.com:usuario/repo.git)">
          <input className={`input mono ${url && !urlState.valid ? 'invalid' : ''}`} value={url} onChange={(e) => setUrl(e.target.value.trim())} placeholder="https://github.com/usuario/repo.git" autoFocus />
        </Field>
      )}
      {step === 1 && (
        <>
          <Field label="Carpeta donde guardarlo">
            <div className="row">
              <input className="input" value={parentDir} onChange={(e) => setParentDir(e.target.value)} placeholder="/Users/tu/proyectos" />
              <button className="btn" onClick={async () => setParentDir((await api.pickDirectory('Carpeta destino')) ?? parentDir)}>
                Elegir…
              </button>
            </div>
          </Field>
          <Field label="Nombre de la carpeta">
            <input className="input" value={dir} onChange={(e) => setDir(e.target.value)} />
          </Field>
          <details>
            <summary className="muted" style={{ cursor: 'pointer' }}>
              Opciones avanzadas
            </summary>
            <div className="col" style={{ marginTop: 10 }}>
              <Field label="Rama concreta (opcional)">
                <input className="input" value={branch} onChange={(e) => setBranch(e.target.value)} placeholder="main" />
              </Field>
              <label className="toggle">
                <input type="checkbox" checked={shallow} onChange={(e) => setShallow(e.target.checked)} /> Clonado superficial (solo el último commit, más rápido)
              </label>
            </div>
          </details>
          <CommandPreview>{cmd}</CommandPreview>
        </>
      )}
      {step === 2 && (
        <>
          <div className="bar" aria-label="Progreso">
            <div style={{ width: `${percent}%` }} />
          </div>
          <div className="progress-log">{log.map((l, i) => <div key={i}>{l}</div>)}</div>
          {status === 'running' && (
            <button className="btn danger" onClick={() => cancelRef.current()}>
              Cancelar clonado
            </button>
          )}
          {status === 'error' && <div className="callout danger">⛔ {error}</div>}
        </>
      )}
    </Wizard>
  );
}
