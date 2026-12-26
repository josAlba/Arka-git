//! Modo smoke (solo con `ARKA_SMOKE_DIR`): recorre las pantallas clave, verifica el DOM y deja un informe.
//!
//! Para cada paso imprime `ARKA_SMOKE_STEP <nombre>` y espera unos segundos para que el script externo
//! (CI o local) haga una captura de pantalla con las herramientas del sistema.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager, Runtime, State, WebviewWindow};

#[derive(Debug, Clone, Serialize)]
pub struct StepResult {
    pub step: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Default)]
pub struct SmokeReport(pub Mutex<Vec<StepResult>>);

impl SmokeReport {
    /// #337: un pánico al informar no debe hacer creer que el smoke terminó.
    fn results(&self) -> MutexGuard<'_, Vec<StepResult>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// #337: el smoke pasa solo si se informó exactamente cada paso esperado, una vez, y todos bien.
fn smoke_passed(results: &[StepResult], expected: &[&str]) -> bool {
    let reported: BTreeSet<&str> = results.iter().map(|r| r.step.as_str()).collect();
    let expected_set: BTreeSet<&str> = expected.iter().copied().collect();
    results.len() == expected.len() && reported == expected_set && results.iter().all(|r| r.ok)
}

/// La UI informa del resultado de cada comprobación.
#[tauri::command]
pub fn smoke_report(report: State<'_, SmokeReport>, step: String, ok: bool, detail: String) {
    println!(
        "ARKA_SMOKE_RESULT {step} {} {detail}",
        if ok { "ok" } else { "FAIL" }
    );
    report.results().push(StepResult { step, ok, detail });
}

struct Step {
    name: &'static str,
    /// JavaScript de la acción (puede ser vacío).
    action: &'static str,
    /// Selector CSS y número mínimo de elementos esperados.
    expect: (&'static str, usize),
}

const STEPS: &[Step] = &[
    Step {
        name: "00-arrastre-drag-region",
        action: "",
        expect: (".titlebar[data-tauri-drag-region]", 1),
    },
    Step {
        name: "01-proyectos",
        action: "",
        expect: (".home-repo-row", 1),
    },
    Step {
        name: "01b-inicio",
        action: "",
        expect: (
            ".home:has(.home-add):not(:has(.dash-memory)) .dash-continue-item",
            1,
        ),
    },
    Step {
        name: "02-historial",
        action: "arkaClick('.home-repo-row')",
        expect: (".graph-row", 5),
    },
    Step {
        name: "02a-asistente",
        action: "arkaClick('.panels-group .tool'); setTimeout(() => arkaClick('.panels-group .tool'), 3500)",
        expect: (
            ".assistant-panel.open:has(.assistant-history-toggle):has(.assistant-tabs):has(.typing-layer) .assistant-composer .assistant-context-ring",
            1,
        ),
    },
    Step {
        name: "02b-pull-menu",
        action: "arkaClick('.tool-caret'); setTimeout(() => arkaClick('.tool-menu-backdrop'), 3500)",
        expect: (".tool-menu", 1),
    },
    Step {
        name: "03-detalle-commit",
        action: "arkaClick('.graph-row')",
        expect: (".detail", 1),
    },
    Step {
        name: "03b-menu-contexto",
        action: "arkaContext('.graph-row'); setTimeout(() => arkaClick('.ctx-backdrop'), 3500)",
        expect: (".ctx-menu", 1),
    },
    Step {
        name: "04-cambios",
        action: "arkaClick('.viewtab','Cambios'); setTimeout(() => arkaClick('.file-row'), 1200)",
        expect: (".diff .ln", 1),
    },
    Step {
        name: "05-actividad",
        action: "arkaClick('.viewtab','Actividad')",
        expect: (".heat-cell", 300),
    },
    Step {
        name: "05b-apariencia",
        action: "arkaClick('.tab[aria-label=\"Ajustes\"]')",
        expect: (".visual-settings .segmented-option", 6),
    },
    Step {
        name: "06-ajustes-ia",
        action: "arkaClick('.side-item','Inteligencia')",
        expect: (".provider-card", 3),
    },
    Step {
        name: "07-wizard-ia",
        action: "arkaClick('.btn.ai')",
        expect: (".dialog .choice", 3),
    },
];

const HELPERS: &str = r#"
window.arkaClick = (sel, text) => {
  const els = [...document.querySelectorAll(sel)];
  const el = text ? els.find(e => e.textContent.includes(text)) : els[0];
  if (el) el.click();
  return !!el;
};
window.arkaContext = (sel) => {
  const el = document.querySelector(sel);
  if (!el) return false;
  el.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 520, clientY: 300 }));
  return true;
};
window.arkaCheck = (step, sel, min) => {
  // Sondea hasta 15 s: la primera carga (p. ej. tras instalar o firmar) puede tardar más.
  const started = Date.now();
  const t = (q) => ((document.querySelector(q) || {}).innerText || '').replace(/\s+/g, ' ').slice(0, 200);
  const poll = () => {
    const n = document.querySelectorAll(sel).length;
    if (n >= min || Date.now() - started > 15000) {
      const extra = n >= min ? '' : ` | contenido=${t('.content') || t('main')} | avisos=${t('.toasts')}`;
      window.__TAURI__.core.invoke('smoke_report', { step, ok: n >= min, detail: `${sel}=${n}${extra}` });
    } else {
      setTimeout(poll, 250);
    }
  };
  poll();
};
"#;

pub fn spawn<R: Runtime>(app: AppHandle<R>, out_dir: PathBuf) {
    tauri::async_runtime::spawn(async move {
        let Some(win) = app.get_webview_window("main") else {
            eprintln!("smoke: no hay ventana principal");
            app.exit(2);
            return;
        };
        let _ = std::fs::create_dir_all(&out_dir);
        tokio::time::sleep(Duration::from_secs(4)).await;
        run_steps(&win).await;
        tokio::time::sleep(Duration::from_secs(1)).await;
        let results = app.state::<SmokeReport>().results().clone();
        let names: Vec<&str> = STEPS.iter().map(|s| s.name).collect();
        let ok = smoke_passed(&results, &names);
        let json = serde_json::to_string_pretty(&results).unwrap_or_default();
        let _ = std::fs::write(out_dir.join("report.json"), json);
        println!("ARKA_SMOKE_DONE {}", if ok { "ok" } else { "FAIL" });
        // Sin confirmación: un fetch automático en curso dejaría el smoke esperando a nadie.
        crate::background::exit_without_asking(&app, i32::from(!ok));
    });
}

/// Espera (máx. 20 s) a que la UI haya informado `count` comprobaciones.
async fn wait_for_report<R: Runtime>(win: &WebviewWindow<R>, count: usize) {
    for _ in 0..80 {
        let done = win.app_handle().state::<SmokeReport>().results().len() >= count;
        if done {
            return;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
}

async fn run_steps<R: Runtime>(win: &WebviewWindow<R>) {
    let _ = win.eval(HELPERS);
    for (i, step) in STEPS.iter().enumerate() {
        if !step.action.is_empty() {
            let _ = win.eval(step.action);
        }
        tokio::time::sleep(Duration::from_millis(2500)).await;
        let _ = win.eval(format!(
            "arkaCheck('{}', '{}', {})",
            step.name,
            step.expect.0.replace('\'', "\\'"),
            step.expect.1
        ));
        // La comprobación sondea hasta 15 s; la captura se hace cuando ya hay resultado.
        wait_for_report(win, i + 1).await;
        println!("ARKA_SMOKE_STEP {}", step.name);
        // Tiempo para que el script externo haga la captura de pantalla.
        tokio::time::sleep(Duration::from_millis(2500)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(step: &str, ok: bool) -> StepResult {
        StepResult {
            step: step.into(),
            ok,
            detail: String::new(),
        }
    }

    #[test]
    fn pasa_con_todos_los_pasos_esperados_bien() {
        let results = [result("a", true), result("b", true)];
        assert!(smoke_passed(&results, &["a", "b"]));
    }

    #[test]
    fn falla_si_un_paso_se_repite_y_otro_falta() {
        let results = [result("a", true), result("a", true)];
        assert!(!smoke_passed(&results, &["a", "b"]));
    }

    #[test]
    fn falla_con_nombres_inesperados_o_pasos_fallidos() {
        assert!(!smoke_passed(
            &[result("a", true), result("x", true)],
            &["a", "b"]
        ));
        assert!(!smoke_passed(
            &[result("a", true), result("b", false)],
            &["a", "b"]
        ));
    }

    #[test]
    fn un_mutex_envenenado_conserva_los_resultados() {
        let report = std::sync::Arc::new(SmokeReport::default());
        report.results().push(result("a", true));
        let clone = report.clone();
        let _ = std::thread::spawn(move || {
            let _lock = clone.0.lock().unwrap();
            panic!("envenena el mutex");
        })
        .join();

        assert_eq!(report.results().len(), 1);
    }
}
