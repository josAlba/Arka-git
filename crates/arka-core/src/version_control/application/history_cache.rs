//! Cache de sesiones de historial (F-02.1, fluidez con 50 000 commits).
//!
//! Cada sesión guarda el **prefijo** ya cargado (entradas + layout incremental) de un
//! `(repositorio, filtro)`. Al pedir la página siguiente solo se lee ese tramo a git y se
//! continúa el layout, en vez de recalcular 50 000 filas en cada scroll. Es una caché interna
//! de la query: no cambia el contrato ni el contenido de las respuestas.

use std::collections::{HashMap, HashSet, VecDeque};

use arka_contract::{HistoryFilterDto, WorktreeChipDto};

use crate::version_control::application::ports::LogEntry;
use crate::version_control::domain::GraphLayout;

/// Sesiones simultáneas (p. ej. dos pestañas o dos filtros).
const MAX_SESSIONS: usize = 2;
/// Cota total de commits en memoria; permite dos historiales de 50 000.
const MAX_CACHED_COMMITS: usize = 100_000;

/// Prefijo cargado de un historial concreto.
///
/// `layout` cubre exactamente `entries`; la entrada siguiente (`probe`) no se dibuja, solo
/// sirve para saber si hay más. Así el layout de una página es idéntico al que calculaba el
/// handler anterior sobre el prefijo terminado en esa página (las aristas de la última fila
/// no se adelantan por haber leído la entrada extra de `has_more`).
pub(crate) struct HistorySession {
    pub repo: String,
    pub filter: HistoryFilterDto,
    pub entries: Vec<LogEntry>,
    pub layout: GraphLayout,
    /// Entrada inmediatamente posterior al prefijo, si se conoce.
    pub probe: Option<LogEntry>,
    /// `git log` ya no devolvió más entradas.
    pub exhausted: bool,
    pub remotes: Vec<String>,
    pub unpushed: HashSet<String>,
    pub remote_only: HashSet<String>,
    /// Chips de worktrees por hash (`HEAD` de cada worktree).
    pub chips: HashMap<String, Vec<WorktreeChipDto>>,
    /// Generación del repositorio con la que se creó (#332): si después hubo una recarga,
    /// la sesión es obsoleta y `store` la ignora.
    pub generation: u64,
}

impl HistorySession {
    /// Añade una fila al prefijo y continúa el layout desde la fila anterior.
    pub fn push_entry(&mut self, entry: LogEntry) {
        let input = crate::version_control::domain::GraphCommitInput {
            hash: entry.hash.clone(),
            parents: entry.parents.clone(),
        };
        self.layout.push(&input);
        self.entries.push(entry);
    }

    /// Hay más commits después de la página pedida.
    pub fn has_more(&self, target: u32) -> bool {
        self.entries.len() > target as usize || self.probe.is_some()
    }
}

/// `(repo, filtro)` cuya generación se recuerda individualmente.
const MAX_GENERATIONS: usize = 32;

/// Caché LRU acotada de prefijos de historial.
#[derive(Default)]
pub(crate) struct HistoryCache {
    sessions: VecDeque<HistorySession>,
    /// #332: generación vigente por `(repo, filtro)`; cada recarga (`skip == 0`) abre una
    /// nueva, tomada de un contador global y creciente.
    generations: VecDeque<(String, HistoryFilterDto, u64)>,
    /// Mayor generación olvidada por repositorio al desalojar de `generations`: un filtro
    /// olvidado sigue rechazando páginas obsoletas (de forma conservadora).
    forgotten: HashMap<String, u64>,
    last_generation: u64,
}

impl HistoryCache {
    /// Generación vigente de `(repo, filtro)` (0 si nunca se recargó).
    pub fn generation(&self, repo: &str, filter: &HistoryFilterDto) -> u64 {
        self.generations
            .iter()
            .find(|(r, f, _)| r == repo && f == filter)
            .map(|(_, _, generation)| *generation)
            .unwrap_or_else(|| self.forgotten.get(repo).copied().unwrap_or(0))
    }

    /// Recarga (`skip == 0`): descarta el prefijo cacheado de `(repo, filtro)` y abre una
    /// generación nueva. Las páginas en vuelo de generaciones anteriores de ese mismo
    /// `(repo, filtro)` ya no se guardan; las de otros filtros siguen valiendo.
    pub fn restart(&mut self, repo: &str, filter: &HistoryFilterDto) -> u64 {
        self.take(repo, filter);
        self.last_generation += 1;
        self.generations
            .retain(|(r, f, _)| !(r == repo && f == filter));
        self.generations
            .push_back((repo.to_string(), filter.clone(), self.last_generation));
        while self.generations.len() > MAX_GENERATIONS {
            if let Some((r, _, generation)) = self.generations.pop_front() {
                let floor = self.forgotten.entry(r).or_insert(0);
                *floor = (*floor).max(generation);
            }
        }
        self.last_generation
    }

    /// Saca la sesión de su `(repo, filtro)` para continuarla sin bloquear la caché.
    pub fn take(&mut self, repo: &str, filter: &HistoryFilterDto) -> Option<HistorySession> {
        let index = self
            .sessions
            .iter()
            .position(|s| s.repo == repo && &s.filter == filter)?;
        self.sessions.remove(index)
    }

    /// Vuelve a guardar la sesión y aplica las cotas de memoria.
    /// Una sesión de una generación anterior (respuesta tardía a una recarga) se descarta.
    pub fn store(&mut self, session: HistorySession) {
        if session.generation < self.generation(&session.repo, &session.filter) {
            return;
        }
        self.sessions
            .retain(|s| !(s.repo == session.repo && s.filter == session.filter));
        self.sessions.push_back(session);
        while self.sessions.len() > MAX_SESSIONS {
            self.sessions.pop_front();
        }
        let mut total: usize = self.sessions.iter().map(|s| s.entries.len()).sum();
        // La sesión recién usada es la última: se descartan las más antiguas.
        while total > MAX_CACHED_COMMITS && self.sessions.len() > 1 {
            if let Some(old) = self.sessions.pop_front() {
                total = total.saturating_sub(old.entries.len());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(i: usize) -> LogEntry {
        LogEntry {
            hash: i.to_string(),
            parents: Vec::new(),
            author_name: String::new(),
            author_email: String::new(),
            date: String::new(),
            decoration: String::new(),
            summary: String::new(),
        }
    }

    fn session(repo: &str, filter: HistoryFilterDto, n: usize) -> HistorySession {
        HistorySession {
            repo: repo.into(),
            filter,
            entries: (0..n).map(entry).collect(),
            layout: GraphLayout::new(),
            probe: None,
            exhausted: true,
            remotes: Vec::new(),
            unpushed: HashSet::new(),
            remote_only: HashSet::new(),
            chips: HashMap::new(),
            generation: 0,
        }
    }

    #[test]
    fn f_02_1_una_pagina_vieja_no_repuebla_la_cache_tras_una_recarga() {
        // #332: la página 2 (generación vieja) termina después de la recarga (skip = 0).
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        let first = cache.restart("/a", &default);
        let mut old = session("/a", default.clone(), 1);
        old.generation = first;
        cache.store(old);
        let continued = cache.take("/a", &default).expect("sesión");
        let reload = cache.restart("/a", &default);
        assert!(reload > continued.generation);
        let mut fresh = session("/a", default.clone(), 2);
        fresh.generation = reload;
        cache.store(fresh);
        // La página antigua llega tarde: se ignora.
        let mut stale = continued;
        stale.entries.push(entry(99));
        cache.store(stale);
        let s = cache.take("/a", &default).expect("sesión");
        assert_eq!(s.generation, reload);
        assert_eq!(s.entries.len(), 2);
    }

    #[test]
    fn f_02_1_una_pagina_vieja_que_llega_antes_de_la_recarga_tampoco_se_guarda() {
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        let first = cache.restart("/a", &default);
        let mut old = session("/a", default.clone(), 1);
        old.generation = first;
        cache.store(old);
        let continued = cache.take("/a", &default).expect("sesión");
        cache.restart("/a", &default);
        cache.store(continued);
        assert!(cache.take("/a", &default).is_none());
    }

    #[test]
    fn f_02_1_la_recarga_descarta_el_prefijo_y_la_generacion_es_por_repositorio() {
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        let a = cache.restart("/a", &default);
        let mut s = session("/a", default.clone(), 1);
        s.generation = a;
        cache.store(s);
        assert_eq!(cache.generation("/b", &default), 0);
        assert_eq!(cache.generation("/a", &default), a);
        cache.restart("/a", &default);
        assert!(cache.take("/a", &default).is_none());
    }

    fn by_author(name: &str) -> HistoryFilterDto {
        HistoryFilterDto {
            author: Some(name.into()),
            ..Default::default()
        }
    }

    #[test]
    fn audit_p12_recargar_un_filtro_no_invalida_la_pagina_en_vuelo_de_otro() {
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        let ana = by_author("ana");
        let mut s = session("/a", ana.clone(), 1);
        s.generation = cache.restart("/a", &ana);
        cache.store(s);
        let continued = cache.take("/a", &ana).expect("sesión");
        // Otra pestaña recarga el historial sin filtro del mismo repositorio.
        cache.restart("/a", &default);
        cache.store(continued);
        assert!(
            cache.take("/a", &ana).is_some(),
            "la página de otro filtro sigue siendo válida"
        );
    }

    #[test]
    fn audit_p12_un_filtro_olvidado_sigue_rechazando_paginas_obsoletas() {
        let mut cache = HistoryCache::default();
        let ana = by_author("ana");
        let mut s = session("/a", ana.clone(), 1);
        s.generation = cache.restart("/a", &ana);
        cache.store(s);
        let stale = cache.take("/a", &ana).expect("sesión");
        cache.restart("/a", &ana);
        // Muchos filtros distintos (p. ej. al teclear) desalojan el registro de `ana`.
        for i in 0..100 {
            cache.restart("/a", &by_author(&format!("autor{i}")));
        }
        cache.store(stale);
        assert!(cache.take("/a", &ana).is_none());
    }

    #[test]
    fn f_02_1_la_cache_es_lru_y_separa_repositorio_y_filtro() {
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        let ana = HistoryFilterDto {
            author: Some("ana".into()),
            ..Default::default()
        };
        cache.store(session("/a", default.clone(), 1));
        cache.store(session("/a", ana.clone(), 1));
        cache.store(session("/b", default.clone(), 1));
        // La sesión más antigua se descarta al superar el máximo.
        assert!(cache.take("/a", &default).is_none());
        assert!(cache.take("/a", &ana).is_some());
        assert!(cache.take("/b", &default).is_some());
    }

    #[test]
    fn f_02_1_guardar_la_misma_sesion_no_duplica() {
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        cache.store(session("/a", default.clone(), 1));
        cache.store(session("/a", default.clone(), 3));
        let s = cache.take("/a", &default).expect("sesión");
        assert_eq!(s.entries.len(), 3);
        assert!(cache.take("/a", &default).is_none());
    }

    #[test]
    fn f_02_1_la_cota_de_memoria_descarta_la_sesion_mas_antigua() {
        let mut cache = HistoryCache::default();
        let default = HistoryFilterDto::default();
        cache.store(session("/a", default.clone(), MAX_CACHED_COMMITS / 2 + 1));
        cache.store(session("/b", default.clone(), MAX_CACHED_COMMITS / 2 + 1));
        assert!(cache.take("/a", &default).is_none());
        assert!(cache.take("/b", &default).is_some());
    }
}
