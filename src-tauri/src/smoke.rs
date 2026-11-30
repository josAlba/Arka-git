//! Modo smoke (solo con `ARKA_SMOKE_DIR`): recorre las pantallas clave, verifica el DOM y deja un informe.
//!
//! Para cada paso imprime `ARKA_SMOKE_STEP <nombre>` y espera unos segundos para que el script externo
//! (CI o local) haga una captura de pantalla con las herramientas del sistema.

use std::path::PathBuf;
use std::sync::Mutex;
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

/// La UI informa del resultado de cada comprobación.
#[tauri::command]
pub fn smoke_report(report: State<'_, SmokeReport>, step: String, ok: bool, detail: String) {
    println!(
        "ARKA_SMOKE_RESULT {step} {} {detail}",
        if ok { "ok" } else { "FAIL" }
    );
    if let Ok(mut r) = report.0.lock() {
        r.push(StepResult { step, ok, detail });
    }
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
        name: "01-proyectos",
        action: "",
        expect: (".card", 1),
    },
    Step {
        name: "02-historial",
        action: "arkaClick('.card')",
        expect: (".graph-row", 5),
    },
    Step {
        name: "03-detalle-commit",
        action: "arkaClick('.graph-row')",
        expect: (".detail", 1),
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
        name: "06-ajustes-ia",
        action: "arkaClick('.tab[aria-label=\"Ajustes\"]'); setTimeout(() => arkaClick('.side-item','Inteligencia'), 600)",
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
window.arkaCheck = (step, sel, min) => {
  const n = document.querySelectorAll(sel).length;
  const extra = n >= min ? '' : ` | url=${location.href} | texto=${(document.body.innerText || '').slice(0, 160).replace(/\s+/g, ' ')}`;
  window.__TAURI__.core.invoke('smoke_report', { step, ok: n >= min, detail: `${sel}=${n}${extra}` });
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
        let results = app
            .state::<SmokeReport>()
            .0
            .lock()
            .map(|r| r.clone())
            .unwrap_or_default();
        let ok = results.len() == STEPS.len() && results.iter().all(|r| r.ok);
        let json = serde_json::to_string_pretty(&results).unwrap_or_default();
        let _ = std::fs::write(out_dir.join("report.json"), json);
        println!("ARKA_SMOKE_DONE {}", if ok { "ok" } else { "FAIL" });
        app.exit(if ok { 0 } else { 1 });
    });
}

async fn run_steps<R: Runtime>(win: &WebviewWindow<R>) {
    let _ = win.eval(HELPERS);
    for step in STEPS {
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
        println!("ARKA_SMOKE_STEP {}", step.name);
        // Tiempo para que el script externo haga la captura de pantalla.
        tokio::time::sleep(Duration::from_millis(2500)).await;
    }
}
