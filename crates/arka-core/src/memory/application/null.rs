//! Objetos nulos de los puertos opcionales de la memoria (sin historial ni enriquecimiento).
//! Son implementaciones de producción legítimas (p. ej. el diagnóstico de `src-tauri`), no dobles
//! de prueba: por eso viven fuera de `fakes`, que solo se compila en tests.

use arka_contract::{ContextEnrichmentDto, DecisionEvidenceDto, SymbolEvolutionStepDto};
use async_trait::async_trait;

use super::ports::{ContextEnricher, HistorySource};
use crate::shared::AppResult;

#[derive(Default)]
pub struct NullHistory;

#[async_trait]
impl HistorySource for NullHistory {
    async fn symbol_steps(
        &self,
        _repo: &str,
        _path: &str,
        _symbol: &str,
        _limit: u32,
    ) -> AppResult<Vec<SymbolEvolutionStepDto>> {
        Ok(Vec::new())
    }
    async fn decision_evidence(
        &self,
        _repo: &str,
        _topic: &str,
    ) -> AppResult<Vec<DecisionEvidenceDto>> {
        Ok(Vec::new())
    }
}

#[derive(Default)]
pub struct NullEnricher;

#[async_trait]
impl ContextEnricher for NullEnricher {
    async fn enrich(
        &self,
        _repo: &str,
        _task: &str,
        _limit: usize,
    ) -> AppResult<Vec<ContextEnrichmentDto>> {
        Ok(Vec::new())
    }
}
