import { useEffect } from 'react';
import { api } from './lib/api';
import { useApp } from './lib/store';
import { useAsync } from './lib/use-async';
import { Toasts } from './components/ui';
import { Projects } from './screens/Projects';
import { RepoScreen } from './screens/Repo';
import { Settings } from './screens/Settings';
import { AiSetupWizard } from './screens/wizards/AiSetupWizard';

export function App() {
  const { openRepos, active, setActive, closeRepo, aiWizardOpen, setAiWizard } = useApp();
  const { data: env } = useAsync(() => api.query('system.environment', undefined), []);

  useEffect(() => {
    if (env) document.documentElement.dataset.platform = env.platform;
    api.query('settings.get', undefined).then((s) => {
      document.documentElement.dataset.theme = s.theme === 'system' ? (matchMedia('(prefers-color-scheme: light)').matches ? 'light' : 'dark') : s.theme;
    }, () => {});
  }, [env]);

  return (
    <div className="app">
      <div className="titlebar" role="tablist" aria-label="Pestañas">
        <button className={`tab ${active === 'projects' ? 'active' : ''}`} onClick={() => setActive('projects')} role="tab" aria-selected={active === 'projects'}>
          🗂 Proyectos
        </button>
        {openRepos.map((p) => (
          <div key={p} className={`tab ${active === p ? 'active' : ''}`} role="tab" aria-selected={active === p} onClick={() => setActive(p)} title={p}>
            <span className="ellipsis">⎇ {p.split(/[\\/]/).pop()}</span>
            <button className="close" aria-label="Cerrar pestaña" onClick={(e) => (e.stopPropagation(), closeRepo(p))}>
              ✕
            </button>
          </div>
        ))}
        <div className="grow" />
        <button className={`tab ${active === 'settings' ? 'active' : ''}`} onClick={() => setActive('settings')} aria-label="Ajustes" style={{ borderLeft: '1px solid var(--border)', borderRight: 0 }}>
          ⚙️
        </button>
      </div>
      <main style={{ minHeight: 0, overflow: 'hidden' }}>
        {active === 'projects' && <Projects />}
        {active === 'settings' && <Settings />}
        {openRepos.includes(active) && <RepoScreen key={active} repo={active} />}
      </main>
      <footer className="statusbar">
        <span>{env?.gitVersion ? `git ${env.gitVersion}` : '⚠ git no encontrado'}</span>
        {env?.ghVersion && <span>gh {env.ghVersion}</span>}
        <span className="grow" />
        <span>Arka Git {env?.appVersion}</span>
      </footer>
      {env && !env.gitVersion && (
        <div className="overlay">
          <div className="dialog">
            <header>
              <h2>Arka necesita git</h2>
            </header>
            <div className="body">
              <p>No se ha encontrado el programa <code>git</code> en tu sistema.</p>
              <button className="btn primary" onClick={() => api.openExternal('https://git-scm.com/downloads')}>
                Descargar git
              </button>
              <button className="btn" onClick={() => setActive('settings')}>
                Indicar la ruta en Ajustes
              </button>
            </div>
          </div>
        </div>
      )}
      {aiWizardOpen && <AiSetupWizard onClose={() => setAiWizard(false)} />}
      <Toasts />
    </div>
  );
}
