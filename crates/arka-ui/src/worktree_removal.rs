//! Progreso visible al eliminar un worktree (F-16.3). Lógica pura: se prueba en nativo.
//!
//! `git worktree remove` borra la carpeta archivo a archivo; con `vendor/` o `node_modules/`
//! puede tardar minutos y, sin más pista que un spinner, parece colgado.

use arka_contract::remove_worktree_phase as phase;

/// Texto de una fase del borrado. La clave va en un campo `label_key` para que la comprobación
/// de claves i18n (`i18n::tests`) la detecte aunque no se pase como literal a la función `t`.
struct PhaseLabel {
    chunk: &'static str,
    label_key: &'static str,
}

/// Fase previa al comando: la UI cierra los terminales abiertos en el worktree.
const TERMINALS: PhaseLabel = PhaseLabel {
    chunk: "",
    label_key: "worktrees.phase_terminals",
};

/// Fase en la que git borra los archivos (la que puede tardar).
const REMOVE: PhaseLabel = PhaseLabel {
    chunk: phase::REMOVE,
    label_key: "worktrees.phase_remove",
};

/// Fases que emite el backend.
const BACKEND_PHASES: [PhaseLabel; 5] = [
    PhaseLabel {
        chunk: phase::CHECK,
        label_key: "worktrees.phase_check",
    },
    PhaseLabel {
        chunk: phase::STATUS,
        label_key: "worktrees.phase_status",
    },
    PhaseLabel {
        chunk: phase::MERGED,
        label_key: "worktrees.phase_merged",
    },
    REMOVE,
    PhaseLabel {
        chunk: phase::BRANCH,
        label_key: "worktrees.phase_branch",
    },
];

/// Clave i18n de la fase previa al comando (cierre de terminales).
pub const DELETE_PHASE_TERMINALS: &str = TERMINALS.label_key;
/// Clave i18n de la fase en la que git borra los archivos.
pub const DELETE_PHASE_REMOVE_KEY: &str = REMOVE.label_key;
/// A partir de cuántos segundos borrando se explica por qué tarda.
const SLOW_AFTER_SECS: u32 = 15;

/// Clave i18n de una fase emitida por el backend; `None` si no es una fase conocida.
pub fn delete_phase_key(chunk: &str) -> Option<&'static str> {
    BACKEND_PHASES
        .iter()
        .find(|p| p.chunk == chunk)
        .map(|p| p.label_key)
}

/// Tiempo transcurrido legible: `42 s`, `1 min 05 s`.
pub fn elapsed_label(secs: u32) -> String {
    if secs < 60 {
        format!("{secs} s")
    } else {
        format!("{} min {:02} s", secs / 60, secs % 60)
    }
}

/// Muestra la explicación de «tarda porque hay muchos archivos» solo cuando procede.
pub fn show_slow_hint(phase: Option<&str>, secs: u32) -> bool {
    phase == Some(DELETE_PHASE_REMOVE_KEY) && secs >= SLOW_AFTER_SECS
}

// ───────── #400: borrados en segundo plano ─────────

/// Estado «completado» del chip.
const DONE: PhaseLabel = PhaseLabel {
    chunk: "",
    label_key: "worktrees.removal_done",
};
/// Estado de error del chip.
const FAILED: PhaseLabel = PhaseLabel {
    chunk: "",
    label_key: "worktrees.removal_failed",
};
const DONE_KEY: &str = DONE.label_key;
const FAILED_KEY: &str = FAILED.label_key;
/// Cuánto se queda el chip en «completado» antes de desaparecer.
pub const DONE_LINGER_MS: u64 = 4_000;

/// Cómo va un borrado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemovalOutcome {
    Running,
    Done,
    /// Mensaje de git.
    Failed(String),
}

/// Un borrado de worktree en curso o recién terminado.
#[derive(Debug, Clone, PartialEq)]
pub struct Removal {
    pub id: u64,
    pub repo: String,
    pub path: String,
    /// Nombre corto (rama o ruta relativa) para el footer.
    pub name: String,
    /// Clave i18n de la fase actual.
    pub phase: &'static str,
    pub started_ms: f64,
    pub finished_ms: Option<f64>,
    pub outcome: RemovalOutcome,
    /// El wizard se cerró: el borrado se sigue desde el footer.
    pub background: bool,
}

impl Removal {
    pub fn is_running(&self) -> bool {
        self.outcome == RemovalOutcome::Running
    }

    /// Segundos transcurridos; el cronómetro se para al terminar.
    pub fn elapsed_secs(&self, now_ms: f64) -> u32 {
        let end = self.finished_ms.unwrap_or(now_ms);
        ((end - self.started_ms).max(0.0) / 1000.0) as u32
    }

    /// Clave i18n del texto del chip: la fase mientras corre; «completado» o «error» al final.
    pub fn status_key(&self) -> &'static str {
        match self.outcome {
            RemovalOutcome::Running => self.phase,
            RemovalOutcome::Done => DONE_KEY,
            RemovalOutcome::Failed(_) => FAILED_KEY,
        }
    }

    /// Clase CSS del estado del chip (degradado de acento, éxito o peligro).
    pub fn state_class(&self) -> &'static str {
        match self.outcome {
            RemovalOutcome::Running => "running",
            RemovalOutcome::Done => "done",
            RemovalOutcome::Failed(_) => "failed",
        }
    }

    pub fn error(&self) -> Option<&str> {
        match &self.outcome {
            RemovalOutcome::Failed(msg) => Some(msg),
            _ => None,
        }
    }
}

/// Registro de los borrados de worktree: lo comparten el wizard y el footer, así que fase y
/// cronómetro coinciden. Admite varios en paralelo (de worktrees distintos).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Removals {
    items: Vec<Removal>,
    seq: u64,
}

impl Removals {
    /// Empieza un borrado (fase «cerrando terminales»); `None` si esa carpeta ya se está borrando.
    pub fn start(&mut self, repo: &str, path: &str, name: &str, now_ms: f64) -> Option<u64> {
        if self.is_removing(path) {
            return None;
        }
        self.seq += 1;
        self.items.push(Removal {
            id: self.seq,
            repo: repo.to_string(),
            path: path.to_string(),
            name: name.to_string(),
            phase: DELETE_PHASE_TERMINALS,
            started_ms: now_ms,
            finished_ms: None,
            outcome: RemovalOutcome::Running,
            background: false,
        });
        Some(self.seq)
    }

    pub fn get(&self, id: u64) -> Option<&Removal> {
        self.items.iter().find(|r| r.id == id)
    }

    fn get_mut(&mut self, id: u64) -> Option<&mut Removal> {
        self.items.iter_mut().find(|r| r.id == id)
    }

    /// Hay un borrado en curso de esa carpeta.
    pub fn is_removing(&self, path: &str) -> bool {
        self.items.iter().any(|r| r.path == path && r.is_running())
    }

    /// Aplica un fragmento del stream; ignora lo que no es una fase conocida.
    pub fn set_phase(&mut self, id: u64, chunk: &str) {
        if let (Some(key), Some(r)) = (delete_phase_key(chunk), self.get_mut(id))
            && r.is_running()
        {
            r.phase = key;
        }
    }

    pub fn finish(&mut self, id: u64, result: Result<(), String>, now_ms: f64) {
        if let Some(r) = self.get_mut(id)
            && r.is_running()
        {
            r.finished_ms = Some(now_ms);
            r.outcome = match result {
                Ok(()) => RemovalOutcome::Done,
                Err(msg) => RemovalOutcome::Failed(msg),
            };
        }
    }

    /// «En segundo plano» (o el wizard desaparece): si sigue en curso pasa al footer; si ya
    /// terminó, se olvida (el wizard ya avisó).
    pub fn detach(&mut self, id: u64) {
        match self.get_mut(id) {
            Some(r) if r.is_running() => r.background = true,
            Some(_) => self.dismiss(id),
            None => {}
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        self.items.retain(|r| r.id != id);
    }

    /// Los que se muestran en el footer, en orden de inicio.
    pub fn in_background(&self) -> Vec<Removal> {
        self.items
            .iter()
            .filter(|r| r.background)
            .cloned()
            .collect()
    }

    pub fn any_running(&self) -> bool {
        self.items.iter().any(Removal::is_running)
    }
}

/// Cronómetro del footer: `mm:ss` (`h:mm:ss` a partir de una hora).
pub fn clock_label(secs: u32) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Nombre corto del worktree: la rama o, sin ella, la ruta relativa a la carpeta padre del repo.
pub fn short_name(repo: &str, path: &str, branch: Option<&str>) -> String {
    if let Some(branch) = branch.filter(|b| !b.is_empty()) {
        return branch.to_string();
    }
    let trim = |s: &str| s.trim_end_matches(['/', '\\']).to_string();
    let path = trim(path);
    let parent = trim(repo)
        .rsplit_once(['/', '\\'])
        .map(|(p, _)| p.to_string());
    parent
        .and_then(|p| {
            path.strip_prefix(&p)
                .map(|r| r.trim_start_matches(['/', '\\']).to_string())
        })
        .filter(|r| !r.is_empty())
        .unwrap_or(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running() -> (Removals, u64) {
        let mut r = Removals::default();
        let id = r
            .start("/src/app", "/src/app-feat", "feat", 1_000.0)
            .unwrap();
        (r, id)
    }

    #[test]
    fn issue_400_un_borrado_empieza_cerrando_terminales_y_avanza_por_fases() {
        let (mut r, id) = running();
        assert_eq!(r.get(id).unwrap().status_key(), DELETE_PHASE_TERMINALS);
        r.set_phase(id, phase::REMOVE);
        assert_eq!(r.get(id).unwrap().status_key(), DELETE_PHASE_REMOVE_KEY);
        r.set_phase(id, "ruido de git");
        assert_eq!(r.get(id).unwrap().phase, DELETE_PHASE_REMOVE_KEY);
        assert_eq!(r.get(id).unwrap().state_class(), "running");
    }

    #[test]
    fn issue_400_no_se_borra_dos_veces_la_misma_carpeta_a_la_vez() {
        let (mut r, id) = running();
        assert!(r.is_removing("/src/app-feat"));
        assert_eq!(r.start("/src/app", "/src/app-feat", "feat", 2_000.0), None);
        let other = r.start("/src/app", "/src/app-fix", "fix", 2_000.0);
        assert!(
            other.is_some_and(|o| o != id),
            "otro worktree sí va en paralelo"
        );
        r.finish(id, Ok(()), 3_000.0);
        assert!(!r.is_removing("/src/app-feat"));
    }

    #[test]
    fn issue_400_en_segundo_plano_pasa_al_footer_y_sigue_en_curso() {
        let (mut r, id) = running();
        assert!(
            r.in_background().is_empty(),
            "con el wizard abierto no hay chip"
        );
        r.detach(id);
        let chips = r.in_background();
        assert_eq!(chips.len(), 1);
        assert!(chips[0].is_running());
        assert!(r.any_running());
    }

    #[test]
    fn issue_400_al_cerrar_el_wizard_tras_terminar_el_borrado_se_olvida() {
        let (mut r, id) = running();
        r.finish(id, Ok(()), 5_000.0);
        r.detach(id);
        assert_eq!(r.get(id), None);
    }

    #[test]
    fn issue_400_el_cronometro_es_el_mismo_para_wizard_y_footer_y_se_para_al_terminar() {
        let (mut r, id) = running();
        assert_eq!(r.get(id).unwrap().elapsed_secs(66_500.0), 65);
        r.finish(id, Ok(()), 11_000.0);
        let done = r.get(id).unwrap();
        assert_eq!(done.elapsed_secs(99_000.0), 10);
        assert_eq!(done.status_key(), "worktrees.removal_done");
        assert_eq!(done.state_class(), "done");
        assert_eq!(done.error(), None);
    }

    #[test]
    fn issue_400_un_error_de_git_queda_en_el_chip_con_su_mensaje() {
        let (mut r, id) = running();
        r.detach(id);
        r.finish(id, Err("fatal: Permission denied".into()), 4_000.0);
        let failed = &r.in_background()[0];
        assert_eq!(failed.state_class(), "failed");
        assert_eq!(failed.status_key(), "worktrees.removal_failed");
        assert_eq!(failed.error(), Some("fatal: Permission denied"));
        r.finish(id, Ok(()), 5_000.0);
        assert_eq!(
            r.get(id).unwrap().state_class(),
            "failed",
            "un final no se reescribe"
        );
        r.dismiss(id);
        assert!(r.in_background().is_empty());
    }

    #[test]
    fn issue_400_cronometro_del_footer_en_mm_ss() {
        assert_eq!(clock_label(0), "00:00");
        assert_eq!(clock_label(65), "01:05");
        assert_eq!(clock_label(3599), "59:59");
        assert_eq!(clock_label(3661), "1:01:01");
    }

    #[test]
    fn issue_400_nombre_corto_rama_o_ruta_relativa() {
        assert_eq!(
            short_name("/src/app", "/src/app-feat", Some("feat/x")),
            "feat/x"
        );
        assert_eq!(
            short_name("/src/app", "/src/wt/app-feat/", None),
            "wt/app-feat"
        );
        assert_eq!(short_name("C:\\src\\app", "C:\\src\\wt", None), "wt");
        assert_eq!(short_name("/a/app", "/b/wt", Some("")), "/b/wt");
    }

    #[test]
    fn issue_400_los_estados_del_chip_tienen_texto_traducido() {
        for key in [
            DONE_KEY,
            FAILED_KEY,
            "worktrees.removal_background",
            "worktrees.removal_chip",
            "worktrees.removal_detail",
        ] {
            assert!(crate::i18n::entry(key).is_some(), "clave ausente: {key}");
        }
    }

    #[test]
    fn f_16_3_cada_fase_del_borrado_tiene_un_texto_traducido() {
        for p in [
            phase::CHECK,
            phase::STATUS,
            phase::MERGED,
            phase::REMOVE,
            phase::BRANCH,
        ] {
            let key = delete_phase_key(p).unwrap_or_else(|| panic!("fase sin texto: {p}"));
            assert!(crate::i18n::entry(key).is_some(), "clave ausente: {key}");
        }
        assert!(crate::i18n::entry(DELETE_PHASE_TERMINALS).is_some());
        assert!(crate::i18n::entry("worktrees.phase_slow").is_some());
        assert_eq!(delete_phase_key("Receiving objects: 10%"), None);
    }

    #[test]
    fn f_16_3_el_tiempo_transcurrido_se_lee_de_un_vistazo() {
        assert_eq!(elapsed_label(0), "0 s");
        assert_eq!(elapsed_label(42), "42 s");
        assert_eq!(elapsed_label(65), "1 min 05 s");
        assert_eq!(elapsed_label(600), "10 min 00 s");
    }

    #[test]
    fn f_16_3_explica_la_espera_solo_al_borrar_archivos_y_tras_un_rato() {
        assert!(!show_slow_hint(Some(DELETE_PHASE_REMOVE_KEY), 5));
        assert!(show_slow_hint(Some(DELETE_PHASE_REMOVE_KEY), 15));
        assert!(!show_slow_hint(Some(DELETE_PHASE_TERMINALS), 60));
        assert!(!show_slow_hint(None, 60));
    }
}
