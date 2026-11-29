import { useEffect, useState } from 'react';
import type { AiModelDto, AiProviderKindDto, AiSettingsDto } from '@shared/contract';
import { api } from '../../lib/api';
import { reportError, useApp } from '../../lib/store';
import { Callout, Field, Wizard } from '../../components/ui';

const PREFIX: Record<AiProviderKindDto, string> = { openrouter: 'sk-or-', anthropic: 'sk-ant-', openai: 'sk-' };

/** F-12.1 Configurar IA: Proveedor → Clave → Modelo → Probar. */
export function AiSetupWizard({ onClose }: { onClose: () => void }) {
  const [settings, setSettings] = useState<AiSettingsDto | null>(null);
  const [step, setStep] = useState(0);
  const [kind, setKind] = useState<AiProviderKindDto>('openrouter');
  const [key, setKey] = useState('');
  const [models, setModels] = useState<AiModelDto[]>([]);
  const [model, setModel] = useState('');
  const [search, setSearch] = useState('');
  const [busy, setBusy] = useState(false);
  const [test, setTest] = useState<{ ok: boolean; text: string } | null>(null);

  useEffect(() => {
    api.query('assistant.settings', undefined).then((s) => {
      setSettings(s);
      if (s.activeProvider) setKind(s.activeProvider);
    }, reportError);
  }, []);

  const info = settings?.providers.find((p) => p.kind === kind);
  const keyLooksOk = key.trim().startsWith(PREFIX[kind]) && key.trim().length >= 16;
  const canSkipKey = Boolean(info?.configured) && !key;

  const saveKeyAndLoadModels = async () => {
    setBusy(true);
    try {
      await api.command('assistant.configure', { kind, model: info?.model ?? info?.defaultModel ?? 'default', apiKey: key || undefined, activate: true });
      const list = await api.query('assistant.models', { kind }).catch(() => [] as AiModelDto[]);
      setModels(list);
      setModel(info?.model ?? info?.defaultModel ?? list[0]?.id ?? '');
      setStep(2);
    } catch (e) {
      reportError(e, 'No se pudo guardar la clave');
    } finally {
      setBusy(false);
    }
  };

  const runTest = async () => {
    setBusy(true);
    setTest(null);
    try {
      await api.command('assistant.configure', { kind, model, activate: true });
      const r = await api.command('assistant.testConnection', { kind });
      setTest({ ok: true, text: `Conexión correcta en ${r.latencyMs} ms` });
    } catch (e) {
      setTest({ ok: false, text: e instanceof Error ? e.message : String(e) });
    } finally {
      setBusy(false);
    }
  };

  const filtered = models.filter((m) => !search || `${m.id} ${m.name}`.toLowerCase().includes(search.toLowerCase())).slice(0, 200);

  return (
    <Wizard
      title="Conectar un asistente de IA"
      steps={['Proveedor', 'Clave API', 'Modelo', 'Probar']}
      step={step}
      onClose={onClose}
      onBack={() => setStep(step - 1)}
      busy={busy}
      onNext={() => {
        if (step === 0) setStep(1);
        else if (step === 1) void saveKeyAndLoadModels();
        else if (step === 2) {
          setStep(3);
          void runTest();
        } else {
          useApp.getState().toast({ kind: 'success', title: `IA conectada: ${info?.label}`, message: model });
          onClose();
        }
      }}
      nextDisabled={(step === 1 && !keyLooksOk && !canSkipKey) || (step === 2 && !model.trim()) || (step === 3 && !test?.ok)}
      nextLabel={step === 3 ? 'Terminar' : undefined}
    >
      {step === 0 && (
        <div className="col">
          {settings?.providers.map((p) => (
            <label key={p.kind} className={`choice ${kind === p.kind ? 'selected' : ''}`}>
              <input type="radio" name="provider" checked={kind === p.kind} onChange={() => setKind(p.kind)} />
              <div className="grow">
                <div className="row">
                  <strong>{p.label}</strong>
                  {p.recommended && <span className="badge up">Recomendado</span>}
                  {p.configured && <span className="badge">✓ configurado</span>}
                </div>
                <div className="muted">{p.description}</div>
              </div>
            </label>
          ))}
        </div>
      )}
      {step === 1 && (
        <>
          <Field
            label={`Clave API de ${info?.label}`}
            error={key && !keyLooksOk ? `Las claves de ${info?.label} empiezan por "${PREFIX[kind]}"` : null}
            help={
              <>
                Consíguela en{' '}
                <a href="#" onClick={(e) => (e.preventDefault(), info && api.openExternal(info.keyUrl))}>
                  {info?.keyUrl}
                </a>
                . Se guarda cifrada en el llavero de tu sistema y nunca se muestra.
              </>
            }
          >
            <input className="input mono" type="password" value={key} onChange={(e) => setKey(e.target.value)} placeholder={info?.configured ? '•••••••• (ya guardada, déjalo vacío para mantenerla)' : `${PREFIX[kind]}…`} autoFocus />
          </Field>
          <Callout kind="info" icon="🔒">
            Arka solo envía datos a la IA cuando tú lo pides (por ejemplo, al pulsar «Generar con IA»). Los archivos sensibles como <code>.env</code> o claves privadas se excluyen siempre.
          </Callout>
        </>
      )}
      {step === 2 && (
        <>
          <Field label="Modelo" help={models.length ? `${models.length} modelos disponibles` : 'Escribe el identificador del modelo'}>
            <input className="input mono" value={model} onChange={(e) => setModel(e.target.value)} />
          </Field>
          {models.length > 0 && (
            <>
              <input className="input" placeholder="Buscar modelo… (claude, gpt, gemini, llama)" value={search} onChange={(e) => setSearch(e.target.value)} />
              <div style={{ maxHeight: 240, overflow: 'auto', border: '1px solid var(--border)', borderRadius: 6 }}>
                {filtered.map((m) => (
                  <div key={m.id} className={`file-row ${model === m.id ? 'selected' : ''}`} onClick={() => setModel(m.id)}>
                    <span className="grow ellipsis">{m.name}</span>
                    <span className="muted mono" style={{ fontSize: 11 }}>
                      {m.id}
                    </span>
                  </div>
                ))}
              </div>
            </>
          )}
        </>
      )}
      {step === 3 && (
        <div className="col">
          {busy && (
            <div className="row">
              <span className="spinner" /> Probando conexión con {info?.label}…
            </div>
          )}
          {test && <Callout kind={test.ok ? 'info' : 'danger'} icon={test.ok ? '✅' : '⛔'}>{test.text}</Callout>}
          {test && !test.ok && (
            <button className="btn" onClick={runTest}>
              Reintentar
            </button>
          )}
        </div>
      )}
    </Wizard>
  );
}
