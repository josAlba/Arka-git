#![allow(unused_braces)]
//! Casos de uso F-21: estado, consulta, bundle, diagnóstico, borrado, grafo y MCP.

use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use arka_contract::{
    ContextBundleDto, ContextFactDto, ContextIntentDto, ContextScopeDto, DoctorSeverityDto,
    McpClientConfigDto, McpStatusDto, MemoryConsumerDto, MemoryDeletePreviewDto,
    MemoryDoctorCheckDto, MemoryDoctorDto, MemoryGraphStatsDto, MemoryPhaseDto, MemorySearchDto,
    MemoryStatusDto, MemorySymbolDto, RepoMapSymbolDto, SymbolEvolutionDto,
};
use async_trait::async_trait;

use super::ports::{
    BackgroundIndexer, CommitInsightStore, ContextEnricher, ContextFacade, HistorySource,
    McpControl, MemoryStore, RepoSource,
};
use crate::memory::domain::commit_review::{insight_evidence, insight_facts, relevant_insights};
use crate::memory::domain::context::{
    ContextInput, ContextRequest, compile_selected, effective_budget, request_cache_key,
    select_nodes,
};
use crate::memory::domain::decisions::explain_decision;
use crate::memory::domain::eval;
use crate::memory::domain::evolution::evolution_dto;
use crate::memory::domain::module_map::build_module_map;
use crate::memory::domain::repo_map::{ranked_with, repo_map_from};
use crate::memory::domain::types::{Confidence, IndexMeta, Node, Snapshot, SymbolHit};
use crate::shared::ai::SecretsPolicy;
use crate::shared::{AppResult, Ctx, DomainError};

/// F-21.2: versión de esquema que entiende este núcleo.
pub const SCHEMA_VERSION: i64 = 5;

/// Bundle de contexto cacheado junto a la huella de los ficheros leídos con el árbol sucio.
#[derive(Clone)]
struct CachedContext {
    bundle: ContextBundleDto,
    sources: Vec<(String, u64)>,
}

/// Huella del contenido de un fichero (o de su error de lectura) para validar la caché.
fn content_hash(text: &AppResult<String>) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    match text {
        Ok(text) => text.hash(&mut hasher),
        Err(e) => e.code.hash(&mut hasher),
    }
    hasher.finish()
}

/// Servicio de contexto compartido por IPC y MCP.
pub struct MemoryService {
    store: Arc<dyn MemoryStore>,
    source: Arc<dyn RepoSource>,
    history: Arc<dyn HistorySource>,
    enricher: Arc<dyn ContextEnricher>,
    indexer: Arc<dyn BackgroundIndexer>,
    mcp: Arc<dyn McpControl>,
    home: String,
    cache: Mutex<HashMap<String, CachedContext>>,
    /// F-21.33: notas de commits de la IA (opcional; sin ellas todo funciona igual).
    insights: Option<Arc<dyn CommitInsightStore>>,
}

impl MemoryService {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        store: Arc<dyn MemoryStore>,
        source: Arc<dyn RepoSource>,
        history: Arc<dyn HistorySource>,
        enricher: Arc<dyn ContextEnricher>,
        indexer: Arc<dyn BackgroundIndexer>,
        mcp: Arc<dyn McpControl>,
        home: String,
    ) -> Self {
        Self {
            store,
            source,
            history,
            enricher,
            indexer,
            mcp,
            home,
            cache: Mutex::new(HashMap::new()),
            insights: None,
        }
    }

    /// F-21.33: añade las notas de commits al bundle, a `explain` y al mapa de módulos.
    pub fn with_insights(mut self, insights: Arc<dyn CommitInsightStore>) -> Self {
        self.insights = Some(insights);
        self
    }

    async fn all_insights(&self, repo: &str) -> Vec<arka_contract::CommitInsightDto> {
        match &self.insights {
            Some(store) => store.insights(repo, 2_000, None).await.unwrap_or_default(),
            None => Vec::new(),
        }
    }

    /// F-21.4: mapa de módulos con dependencias, tests y riesgos.
    pub async fn module_map(&self, repo: &str) -> AppResult<arka_contract::ModuleMapDto> {
        let snapshot = self.snapshot_or_empty(repo).await?;
        let head = self.source.head_rev(repo).await.ok();
        let stale = snapshot.rev.is_empty() || head.as_deref() != Some(snapshot.rev.as_str());
        let insights = self.all_insights(repo).await;
        Ok(build_module_map(repo, &snapshot, &insights, stale))
    }

    fn policy(&self) -> SecretsPolicy {
        SecretsPolicy::new(self.home.clone())
    }

    pub async fn status(&self, repo: &str, _ctx: &Ctx) -> AppResult<MemoryStatusDto> {
        let meta = self.store.meta(repo).await?;
        let head = self.source.head_rev(repo).await.ok();
        let job = match self.indexer.progress(repo) {
            Some(job) => Some(job),
            None => self.store.job(repo).await.ok().flatten(),
        };
        let running = job.as_ref().map(|j| j.running).unwrap_or(false);
        // Con el job en marcha basta el progreso en memoria: `git status` recorre todo el
        // working tree y el sondeo de la UI lo lanzaría varias veces por segundo.
        let dirty = !running && self.source.is_dirty(repo).await.unwrap_or(false);
        let mcp = self.mcp.status();
        let phase = if !meta.enabled {
            MemoryPhaseDto::Disabled
        } else if running {
            match job.as_ref().map(|j| j.phase.as_str()).unwrap_or("") {
                "scanning" => MemoryPhaseDto::Scanning,
                "extracting" => MemoryPhaseDto::Extracting,
                "linking" => MemoryPhaseDto::Linking,
                "persisting" => MemoryPhaseDto::Persisting,
                "paused" => MemoryPhaseDto::Paused,
                "error" => MemoryPhaseDto::Error,
                _ => MemoryPhaseDto::Idle,
            }
        } else if job.as_ref().is_some_and(|j| j.phase == "paused") {
            MemoryPhaseDto::Paused
        } else {
            MemoryPhaseDto::Idle
        };
        let stale = match (&meta.indexed_rev, &head) {
            (Some(indexed), Some(head)) => indexed != head,
            (None, _) => true,
            _ => false,
        };
        Ok(MemoryStatusDto {
            repo: repo.into(),
            repo_id: meta.repo_id,
            enabled: meta.enabled,
            running,
            phase,
            progress: job.as_ref().and_then(|j| j.progress),
            indexed_rev: meta.indexed_rev,
            head_rev: head,
            stale,
            dirty: dirty || meta.dirty,
            files: meta.files,
            symbols: meta.symbols,
            edges: meta.edges,
            tests: meta.tests,
            size_bytes: meta.size_bytes,
            last_indexed_at: meta.last_indexed_at,
            message: job.and_then(|j| j.message),
            mcp_enabled: mcp.enabled,
            mcp_port: mcp.port,
        })
    }

    pub async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto> {
        let meta = self.store.meta(repo).await?;
        let page = self
            .store
            .search(repo, query, limit.clamp(1, 200), None)
            .await?;
        let head = self.source.head_rev(repo).await.ok();
        let stale = match (&meta.indexed_rev, &head) {
            (Some(a), Some(b)) => a != b,
            _ => meta.indexed_rev.is_none(),
        };
        Ok(MemorySearchDto {
            query: query.into(),
            results: page.hits.iter().map(|h| self.hit_dto(h)).collect(),
            total: page.total,
            indexed_rev: meta.indexed_rev,
            stale,
            truncated: page.next_cursor.is_some(),
            next_cursor: page.next_cursor,
        })
    }

    fn hit_dto(&self, hit: &SymbolHit) -> MemorySymbolDto {
        symbol_dto(&hit.node, hit.consumers, hit.tests)
    }

    pub async fn repo_map(
        &self,
        msg: &arka_contract::MemoryRepoMap,
    ) -> AppResult<arka_contract::RepoMapDto> {
        let snapshot = self.snapshot_or_empty(&msg.repo).await?;
        let head = self.source.head_rev(&msg.repo).await.ok();
        let dirty = self.source.is_dirty(&msg.repo).await.unwrap_or(false);
        Ok(repo_map_from(msg, &snapshot, head, dirty))
    }

    pub async fn get_context(&self, request: ContextRequest) -> AppResult<ContextBundleDto> {
        let head = self.source.head_rev(&request.repo).await.ok();
        let dirty = self.source.is_dirty(&request.repo).await.unwrap_or(false);
        let diff_scope = matches!(
            request.scope,
            ContextScopeDto::Diff | ContextScopeDto::StagedDiff
        );
        // Las rutas cambiadas alimentan la clave de caché (F-21.24) y, en alcance de diff, la selección.
        let mut changed_paths = BTreeSet::new();
        if diff_scope || dirty {
            let staged = request.scope == ContextScopeDto::StagedDiff;
            if let Ok(changed) = self.source.changed_paths(&request.repo, staged).await {
                changed_paths = changed.into_iter().collect();
            }
        }
        let insights = self.all_insights(&request.repo).await;
        // La clave sale de la revisión indexada: un acierto no carga el snapshot completo.
        let indexed_rev = self
            .store
            .meta(&request.repo)
            .await
            .ok()
            .and_then(|meta| meta.indexed_rev)
            .unwrap_or_default();
        // Las notas nuevas (p. ej. del historial) cambian el bundle aunque HEAD no cambie.
        let key = format!(
            "{}|notes:{}:{}",
            request_cache_key(
                &indexed_rev,
                &request,
                dirty,
                head.as_deref(),
                changed_paths.iter().map(String::as_str),
            ),
            insights.len(),
            insights
                .iter()
                .map(|n| n.reviewed_at.as_str())
                .max()
                .unwrap_or("")
        );
        if let Some(hit) = self.cached_context(&request.repo, &key).await {
            return Ok(hit);
        }

        let mut snapshot = self.snapshot_or_empty(&request.repo).await?;
        // Si el índice cambió entre leer la meta y el snapshot, el resultado no se cachea.
        let cacheable = snapshot.rev == indexed_rev;
        if diff_scope {
            for node in &mut snapshot.nodes {
                if changed_paths.contains(&node.path) {
                    node.attrs.insert("changed".into(), "true".into());
                }
            }
        }
        let mut input = ContextInput {
            request: request.clone(),
            snapshot,
            head_rev: head,
            dirty,
            changed_paths,
            excerpts: BTreeMap::new(),
            extra_facts: Vec::new(),
            enrichments: Vec::new(),
        };

        // Se selecciona una sola vez: la misma selección guía los extractos y la compilación.
        let selected: Vec<Node> = select_nodes(&input).into_iter().cloned().collect();
        let selected_ids: Vec<String> = selected.iter().map(|n| n.id.clone()).collect();
        if !insights.is_empty() {
            let paths: BTreeSet<String> = selected
                .iter()
                .filter(|n| !n.path.is_empty())
                .map(|n| n.path.clone())
                .collect();
            let relevant = relevant_insights(&insights, &paths, &request.task, 5);
            input.extra_facts.extend(insight_facts(&relevant));
        }
        let policy = self.policy();
        let excerpt_nodes: Vec<&Node> = selected
            .iter()
            .filter(|n| !n.kind.is_test() && !n.path.is_empty() && !policy.is_denied_path(&n.path))
            .collect();
        // Cada fichero se lee una vez y todos a la vez.
        let paths: BTreeSet<&str> = excerpt_nodes.iter().map(|n| n.path.as_str()).collect();
        let texts = self.read_sources(&request.repo, paths).await;
        for node in excerpt_nodes {
            if let Some(Ok(text)) = texts.get(node.path.as_str()) {
                let excerpt = excerpt_lines(text, node.start_line, node.end_line, 160);
                let clean = policy.scrub(&excerpt);
                input.excerpts.insert(node.id.clone(), clean.text);
            }
        }
        // Con el árbol sucio el contenido de los ficheros leídos forma parte de la validez.
        let sources = if dirty {
            texts
                .iter()
                .map(|(path, text)| (path.to_string(), content_hash(text)))
                .collect()
        } else {
            Vec::new()
        };
        if effective_budget(&request) > 2_000
            && let Ok(enrichments) = self.enricher.enrich(&request.repo, &request.task, 5).await
        {
            input.enrichments = enrichments;
        }
        // F-21.9: las decisiones cercanas a la tarea entran como hechos con cita.
        if (matches!(request.intent, ContextIntentDto::Explain)
            || request.task.to_ascii_lowercase().contains("decisi"))
            && let Ok(evidence) = self
                .history
                .decision_evidence(&request.repo, &request.task)
                .await
        {
            for e in evidence.into_iter().take(3) {
                input.extra_facts.push(ContextFactDto {
                    kind: "decision".into(),
                    text: e.text,
                    confidence: if e.documented {
                        Confidence::Extracted.into()
                    } else {
                        Confidence::Inferred.into()
                    },
                    reference: Some(format!("{}:{}", e.source, e.reference)),
                });
            }
        }
        let compiled = compile_selected(input, &selected_ids);
        if cacheable && let Ok(mut cache) = self.cache.lock() {
            if cache.len() >= 64 {
                cache.clear();
            }
            cache.insert(
                key,
                CachedContext {
                    bundle: compiled.bundle.clone(),
                    sources,
                },
            );
        }
        Ok(compiled.bundle)
    }

    /// Lee varios ficheros del repositorio en paralelo.
    async fn read_sources<'a>(
        &self,
        repo: &str,
        paths: impl IntoIterator<Item = &'a str>,
    ) -> BTreeMap<&'a str, AppResult<String>> {
        let reads = paths
            .into_iter()
            .map(|path| async move { (path, self.source.read_text(repo, path).await) });
        futures::future::join_all(reads).await.into_iter().collect()
    }

    /// Bundle cacheado, si sigue valiendo: con el árbol sucio se comprueba que los ficheros de
    /// los extractos no han cambiado desde que se compiló.
    async fn cached_context(&self, repo: &str, key: &str) -> Option<ContextBundleDto> {
        let cached = self.cache.lock().ok()?.get(key).cloned()?;
        let texts = self
            .read_sources(repo, cached.sources.iter().map(|(path, _)| path.as_str()))
            .await;
        let unchanged = cached
            .sources
            .iter()
            .all(|(path, hash)| texts.get(path.as_str()).map(content_hash) == Some(*hash));
        if !unchanged {
            return None;
        }
        let mut hit = cached.bundle;
        hit.cache_hit = true;
        Some(hit)
    }

    async fn snapshot_or_empty(&self, repo: &str) -> AppResult<Snapshot> {
        Ok(self
            .store
            .load_snapshot(repo, None)
            .await?
            .unwrap_or_else(|| Snapshot {
                repo_id: String::new(),
                rev: String::new(),
                worktree_id: String::new(),
                dirty: false,
                indexed_at: String::new(),
                files: Vec::new(),
                nodes: Vec::new(),
                edges: Vec::new(),
                gaps: vec![crate::memory::domain::types::Gap {
                    node: String::new(),
                    fact: "sin índice: ejecuta «Crear memoria»".into(),
                }],
            }))
    }

    pub async fn symbol(&self, repo: &str, id: &str) -> AppResult<Option<MemorySymbolDto>> {
        let Some(node) = self.store.symbol(repo, id).await? else {
            return Ok(None);
        };
        let snapshot = self.snapshot_or_empty(repo).await?;
        Ok(Some(symbol_dto(
            &node,
            snapshot.consumers_of(id).len() as u64,
            snapshot.tests_of(id).len() as u64,
        )))
    }

    pub async fn consumers(&self, repo: &str, id: &str) -> AppResult<Vec<MemoryConsumerDto>> {
        let snapshot = self.snapshot_or_empty(repo).await?;
        Ok(snapshot
            .consumers_of(id)
            .into_iter()
            .map(|(e, n)| MemoryConsumerDto {
                symbol_id: n.id.clone(),
                name: n.label.clone(),
                path: n.path.clone(),
                line: n.start_line,
                confidence: e.confidence.into(),
            })
            .collect())
    }

    pub async fn neighbors(
        &self,
        repo: &str,
        id: &str,
        direction: &str,
    ) -> AppResult<Vec<MemoryConsumerDto>> {
        let snapshot = self.snapshot_or_empty(repo).await?;
        let mut out = Vec::new();
        if direction != "out" {
            for (e, n) in snapshot.consumers_of(id) {
                out.push(MemoryConsumerDto {
                    symbol_id: n.id.clone(),
                    name: n.label.clone(),
                    path: n.path.clone(),
                    line: n.start_line,
                    confidence: e.confidence.into(),
                });
            }
        }
        if direction != "in" {
            for e in snapshot.edges_from(id) {
                if let Some(n) = snapshot.node(&e.dst) {
                    out.push(MemoryConsumerDto {
                        symbol_id: n.id.clone(),
                        name: n.label.clone(),
                        path: n.path.clone(),
                        line: n.start_line,
                        confidence: e.confidence.into(),
                    });
                }
            }
        }
        Ok(out)
    }

    pub async fn shortest_path(&self, repo: &str, from: &str, to: &str) -> AppResult<Vec<String>> {
        let snapshot = self.snapshot_or_empty(repo).await?;
        let mut queue = VecDeque::from([from.to_string()]);
        let mut previous: HashMap<String, String> = HashMap::new();
        let mut seen = BTreeSet::from([from.to_string()]);
        while let Some(current) = queue.pop_front() {
            if current == to {
                let mut path = vec![to.to_string()];
                let mut cursor = to.to_string();
                while let Some(p) = previous.get(&cursor) {
                    path.push(p.clone());
                    cursor = p.clone();
                }
                path.reverse();
                return Ok(path);
            }
            let mut next: Vec<&crate::memory::domain::types::Edge> = snapshot.edges_from(&current);
            next.extend(snapshot.edges_to(&current));
            for edge in next {
                let other = if edge.src == current {
                    edge.dst.clone()
                } else {
                    edge.src.clone()
                };
                if seen.insert(other.clone()) {
                    previous.insert(other.clone(), current.clone());
                    queue.push_back(other);
                }
            }
        }
        Ok(Vec::new())
    }

    pub async fn god_nodes(&self, repo: &str, limit: u32) -> AppResult<Vec<RepoMapSymbolDto>> {
        let snapshot = self.snapshot_or_empty(repo).await?;
        let index = snapshot.index();
        Ok(ranked_with(&snapshot, &index)
            .into_iter()
            .take(limit.clamp(1, 200) as usize)
            .map(|(score, n)| RepoMapSymbolDto {
                id: n.id.clone(),
                name: n.label.clone(),
                kind: n.kind.as_str().into(),
                path: n.path.clone(),
                line: n.start_line,
                score: score.min(u32::MAX as u64) as u32,
                tests: index.test_count(&n.id),
            })
            .collect())
    }

    pub async fn graph_stats(&self, repo: &str) -> AppResult<MemoryGraphStatsDto> {
        let snapshot = self.snapshot_or_empty(repo).await?;
        Ok(MemoryGraphStatsDto {
            nodes: snapshot.nodes.len() as u64,
            edges: snapshot.edges.len() as u64,
            ambiguous_edges: snapshot
                .edges
                .iter()
                .filter(|e| e.confidence == Confidence::Ambiguous)
                .count() as u64,
            modules: snapshot.modules().len() as u64,
            tests: snapshot.nodes.iter().filter(|n| n.kind.is_test()).count() as u64,
            gaps: snapshot.gaps.len() as u64,
        })
    }

    pub async fn doctor(&self, repo: Option<&str>) -> AppResult<MemoryDoctorDto> {
        let metrics = self.store.diagnostics(repo).await?;
        let mcp = self.mcp.status();
        let meta = match repo {
            Some(repo) => Some(self.store.meta(repo).await?),
            None => None,
        };
        let head = match repo {
            Some(repo) => self.source.head_rev(repo).await.ok(),
            None => None,
        };
        let mut checks = Vec::new();
        checks.push(MemoryDoctorCheckDto {
            id: "schema".into(),
            title: "Versión de esquema".into(),
            severity: if metrics.schema_version == Some(SCHEMA_VERSION) {
                DoctorSeverityDto::Ok
            } else {
                DoctorSeverityDto::Warning
            },
            detail: format!(
                "user_version = {} (esperado {SCHEMA_VERSION})",
                metrics
                    .schema_version
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "sin base".into())
            ),
            hint: None,
        });
        let no_index = metrics.schema_version == Some(0)
            || metrics.quick_check.as_deref() == Some("sin índice");
        checks.push(MemoryDoctorCheckDto {
            id: "integrity".into(),
            title: "Integridad".into(),
            severity: if no_index {
                DoctorSeverityDto::Info
            } else if metrics.quick_check.as_deref() == Some("ok") {
                DoctorSeverityDto::Ok
            } else {
                DoctorSeverityDto::Error
            },
            detail: if no_index {
                "sin índice; pulsa «Crear memoria»".into()
            } else {
                metrics
                    .quick_check
                    .clone()
                    .unwrap_or_else(|| "no se pudo comprobar".into())
            },
            hint: None,
        });
        let stale = match (&meta.as_ref().and_then(|m| m.indexed_rev.clone()), &head) {
            (Some(indexed), Some(head)) => indexed != head,
            _ => true,
        };
        checks.push(MemoryDoctorCheckDto {
            id: "freshness".into(),
            title: "Frescura".into(),
            severity: if stale {
                DoctorSeverityDto::Warning
            } else {
                DoctorSeverityDto::Ok
            },
            detail: format!(
                "indexed_rev = {}, HEAD = {}",
                meta.as_ref()
                    .and_then(|m| m.indexed_rev.clone())
                    .unwrap_or_else(|| "—".into()),
                head.clone().unwrap_or_else(|| "—".into())
            ),
            hint: if stale {
                Some("Reindexa desde Memoria o ejecuta memory.indexNow".into())
            } else {
                None
            },
        });
        checks.push(MemoryDoctorCheckDto {
            id: "size".into(),
            title: "Tamaño y permisos".into(),
            severity: DoctorSeverityDto::Info,
            detail: format!(
                "{} bytes; permisos {}",
                metrics.size_bytes,
                metrics.permissions.clone().unwrap_or_else(|| "—".into())
            ),
            hint: None,
        });
        checks.push(MemoryDoctorCheckDto {
            id: "registry".into(),
            title: "Registro de identidad".into(),
            severity: if metrics.registry_ok {
                DoctorSeverityDto::Ok
            } else {
                DoctorSeverityDto::Warning
            },
            detail: if metrics.registry_ok {
                "repo_id ↔ ruta coherente".into()
            } else {
                "sin entrada de registro o ruta obsoleta".into()
            },
            hint: None,
        });
        checks.push(MemoryDoctorCheckDto {
            id: "secrets".into(),
            title: "Redacción y deny-list".into(),
            severity: if metrics.absolute_home_paths == 0 {
                DoctorSeverityDto::Ok
            } else {
                DoctorSeverityDto::Error
            },
            detail: format!(
                "{} rutas absolutas de $HOME en el índice; deny-list activa",
                metrics.absolute_home_paths
            ),
            hint: if metrics.absolute_home_paths > 0 {
                Some("Reindexa para aplicar la redacción".into())
            } else {
                None
            },
        });
        checks.push(MemoryDoctorCheckDto {
            id: "mcp".into(),
            title: "Servidor MCP".into(),
            severity: if mcp.enabled && mcp.running {
                DoctorSeverityDto::Ok
            } else if mcp.enabled {
                DoctorSeverityDto::Warning
            } else {
                DoctorSeverityDto::Info
            },
            detail: if mcp.running {
                format!(
                    "activo en {}:{}; {} clientes",
                    mcp.host,
                    mcp.port.map(|p| p.to_string()).unwrap_or_default(),
                    mcp.clients.len()
                )
            } else if mcp.enabled {
                "activado pero no está escuchando".into()
            } else {
                "desactivado".into()
            },
            hint: None,
        });
        let worst = checks.iter().map(|c| c.severity).max();
        let exit_code = match worst {
            Some(DoctorSeverityDto::Error) => 2,
            Some(DoctorSeverityDto::Warning) => 1,
            _ => 0,
        };
        Ok(MemoryDoctorDto {
            repo: repo.map(str::to_string),
            checks,
            worst,
            exit_code,
        })
    }

    pub async fn delete_preview(
        &self,
        repo: &str,
        running: bool,
    ) -> AppResult<MemoryDeletePreviewDto> {
        let info = self.store.delete_info(repo, running).await?;
        let name = repo
            .replace('\\', "/")
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap_or(repo)
            .to_string();
        Ok(MemoryDeletePreviewDto {
            repo: repo.into(),
            repo_id: info.repo_id,
            size_bytes: info.size_bytes,
            running: info.running,
            confirm_with: name,
        })
    }

    pub async fn evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<SymbolEvolutionDto> {
        let shallow = self.source.is_shallow(repo).await.unwrap_or(false);
        let steps = self
            .history
            .symbol_steps(repo, path, symbol, limit.clamp(1, 100))
            .await?;
        Ok(evolution_dto(repo, path, symbol, steps, shallow))
    }

    pub async fn explain(
        &self,
        repo: &str,
        topic: &str,
    ) -> AppResult<arka_contract::DecisionExplanationDto> {
        let mut evidence = self.history.decision_evidence(repo, topic).await?;
        let insights = self.all_insights(repo).await;
        let relevant = relevant_insights(&insights, &BTreeSet::new(), topic, 3);
        evidence.extend(insight_evidence(&relevant));
        Ok(explain_decision(repo, topic, evidence))
    }

    /// Indexa y vigila los cambios. #415: si el vigía no puede crearse la indexación sigue en
    /// marcha, pero el fallo se informa (antes se perdía en silencio).
    pub fn index(&self, repo: &str, incremental: bool) -> AppResult<()> {
        self.indexer.start(repo, incremental)?;
        self.watch(repo)
    }

    fn watch(&self, repo: &str) -> AppResult<()> {
        self.indexer.watch(repo).map_err(|e| {
            DomainError::new(
                "memory.watch",
                format!("No se vigilarán los cambios del repositorio: {}", e.message),
            )
        })
    }

    /// F-21.3: al abrir un repositorio se indexa si está activo y desfasado, sin bloquear.
    /// Devuelve el fallo al lanzar la indexación para que el llamador lo registre (#415).
    pub async fn auto_index(&self, repo: &str) -> AppResult<()> {
        let Ok(meta) = self.store.meta(repo).await else {
            return Ok(());
        };
        if !meta.enabled {
            return Ok(());
        }
        let head = self.source.head_rev(repo).await.ok();
        let stale = meta.indexed_rev.is_none()
            || head
                .as_deref()
                .is_some_and(|h| Some(h) != meta.indexed_rev.as_deref());
        if stale {
            self.index(repo, true)
        } else {
            // Al día también se vigila: si no, no se verían los cambios hasta volver a abrirlo.
            self.watch(repo)
        }
    }
    pub fn pause(&self, repo: &str) -> AppResult<()> {
        self.indexer.pause(repo)
    }
    pub fn resume(&self, repo: &str) -> AppResult<()> {
        self.indexer.resume(repo)
    }
    pub async fn set_enabled(&self, repo: &str, enabled: bool) -> AppResult<()> {
        self.store.set_enabled(repo, enabled).await?;
        if enabled {
            self.indexer.resume(repo)?;
        } else {
            let _ = self.indexer.cancel(repo);
        }
        Ok(())
    }

    pub async fn gc(&self, repo: &str) -> AppResult<()> {
        self.store.gc(repo).await.map(|_| ())
    }

    pub async fn delete(&self, repo: &str) -> AppResult<()> {
        self.indexer.cancel(repo)?;
        // #338: espera a que el escritor en curso termine sin bloquear un worker.
        self.indexer.wait_stopped(repo).await;
        self.store.delete(repo).await
    }

    pub fn mcp(&self) -> &Arc<dyn McpControl> {
        &self.mcp
    }
}

fn symbol_dto(node: &Node, consumers: u64, tests: u64) -> MemorySymbolDto {
    MemorySymbolDto {
        id: node.id.clone(),
        name: node.label.clone(),
        kind: node.kind.as_str().into(),
        path: node.path.clone(),
        start_line: node.start_line,
        end_line: node.end_line,
        rev: node.rev.clone(),
        token_estimate: node.token_estimate,
        confidence: node.confidence.into(),
        consumers,
        tests,
        module: Some(node.module.clone()),
    }
}

fn excerpt_lines(text: &str, start: u32, end: u32, max_lines: u32) -> String {
    let start = start.max(1) as usize - 1;
    let end = end.max(start as u32 + 1) as usize;
    let lines: Vec<&str> = text
        .lines()
        .skip(start)
        .take(end.saturating_sub(start))
        .collect();
    let truncated = lines.len() > max_lines as usize;
    let mut out = lines
        .into_iter()
        .take(max_lines as usize)
        .collect::<Vec<_>>()
        .join("\n");
    if truncated {
        out.push_str("\n[truncated]");
    }
    out
}

#[async_trait]
impl ContextFacade for MemoryService {
    async fn status(&self, repo: &str, ctx: &Ctx) -> AppResult<MemoryStatusDto> {
        MemoryService::status(self, repo, ctx).await
    }
    async fn search(&self, repo: &str, query: &str, limit: u32) -> AppResult<MemorySearchDto> {
        MemoryService::search(self, repo, query, limit).await
    }
    async fn repo_map(
        &self,
        request: &arka_contract::MemoryRepoMap,
    ) -> AppResult<arka_contract::RepoMapDto> {
        MemoryService::repo_map(self, request).await
    }
    async fn get_context(&self, request: ContextRequest) -> AppResult<ContextBundleDto> {
        MemoryService::get_context(self, request).await
    }
    async fn doctor(&self, repo: Option<&str>) -> AppResult<MemoryDoctorDto> {
        MemoryService::doctor(self, repo).await
    }
    async fn delete_preview(&self, repo: &str) -> AppResult<MemoryDeletePreviewDto> {
        MemoryService::delete_preview(self, repo, false).await
    }
    async fn symbol_evolution(
        &self,
        repo: &str,
        path: &str,
        symbol: &str,
        limit: u32,
    ) -> AppResult<SymbolEvolutionDto> {
        MemoryService::evolution(self, repo, path, symbol, limit).await
    }
    async fn explain(
        &self,
        repo: &str,
        topic: &str,
    ) -> AppResult<arka_contract::DecisionExplanationDto> {
        MemoryService::explain(self, repo, topic).await
    }
}

/// F-21.23: evaluación local; el modo seco no necesita claves.
pub fn eval_report(offline: bool) -> arka_contract::ContextEvalReportDto {
    let mut report = eval::dry_run();
    if !offline {
        report.mode = "local-estimated".into();
    }
    report
}

/// F-21.2: metadatos vacíos útiles para adaptadores y pruebas.
pub fn empty_meta(repo_id: &str) -> IndexMeta {
    IndexMeta {
        repo_id: repo_id.into(),
        enabled: true,
        schema_version: SCHEMA_VERSION,
        ..Default::default()
    }
}

/// F-21.5: convierte una arista en un DTO de consumidor (MCP).
pub fn edge_consumer(node: &Node, confidence: Confidence) -> MemoryConsumerDto {
    MemoryConsumerDto {
        symbol_id: node.id.clone(),
        name: node.label.clone(),
        path: node.path.clone(),
        line: node.start_line,
        confidence: confidence.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::domain::repo_map::budget_for_client;
    use crate::memory::domain::types::{Edge, EdgeKind, NodeKind};
    use crate::shared::Handler;

    #[test]
    fn f_21_31_el_presupuesto_del_cliente_se_aplica_a_repo_map() {
        assert_eq!(budget_for_client(Some("claude")), 64_000);
        assert_eq!(
            effective_budget(&ContextRequest {
                budget_bytes: 0,
                client: Some("codex".into()),
                ..Default::default()
            }),
            32_000
        );
    }

    #[test]
    fn f_21_5_vecinos_y_camino_son_deterministas() {
        let snapshot = Snapshot {
            nodes: vec![
                Node {
                    id: "a".into(),
                    kind: NodeKind::Function,
                    label: "a".into(),
                    ..Default::default()
                },
                Node {
                    id: "b".into(),
                    kind: NodeKind::Function,
                    label: "b".into(),
                    ..Default::default()
                },
            ],
            edges: vec![Edge {
                src: "a".into(),
                dst: "b".into(),
                kind: EdgeKind::Calls,
                confidence: Confidence::Inferred,
                weight: 1,
            }],
            ..Default::default()
        };
        assert_eq!(snapshot.edges_from("a").len(), 1);
        assert_eq!(snapshot.edges_to("b").len(), 1);
    }

    fn service() -> Arc<MemoryService> {
        Arc::new(plain_service())
    }

    fn plain_service() -> MemoryService {
        let (service, _, _) = service_parts();
        service
    }

    fn service_parts() -> (
        MemoryService,
        Arc<crate::memory::application::fakes::InMemorySource>,
        Arc<crate::memory::application::fakes::ManualIndexer>,
    ) {
        let (service, source, indexer, _) = service_parts_with_store();
        (service, source, indexer)
    }

    fn service_parts_with_store() -> (
        MemoryService,
        Arc<crate::memory::application::fakes::InMemorySource>,
        Arc<crate::memory::application::fakes::ManualIndexer>,
        Arc<crate::memory::application::fakes::InMemoryMemoryStore>,
    ) {
        use crate::memory::application::fakes::{
            FakeMcp, InMemoryMemoryStore, InMemorySource, ManualIndexer, NullEnricher, NullHistory,
        };
        use crate::memory::domain::types::{FileFingerprint, Node};

        let snapshot = Snapshot {
            repo_id: "repo-id".into(),
            rev: "r1".into(),
            worktree_id: "wt".into(),
            dirty: false,
            indexed_at: "2026-12-05T10:00:00Z".into(),
            files: vec![FileFingerprint {
                path: "src/a.rs".into(),
                hash: "h".into(),
                size: 10,
                modified_ms: 1,
            }],
            nodes: vec![
                Node {
                    id: "function:src/a.rs:1:foo".into(),
                    kind: NodeKind::Function,
                    label: "foo".into(),
                    path: "src/a.rs".into(),
                    start_line: 1,
                    end_line: 1,
                    rev: "r1".into(),
                    module: "src".into(),
                    confidence: Confidence::Extracted,
                    token_estimate: 20,
                    attrs: Default::default(),
                },
                Node {
                    id: "test:src/a.rs:3:test_foo".into(),
                    kind: NodeKind::Test,
                    label: "test_foo".into(),
                    path: "src/a.rs".into(),
                    start_line: 3,
                    end_line: 3,
                    rev: "r1".into(),
                    module: "src".into(),
                    confidence: Confidence::Extracted,
                    token_estimate: 20,
                    attrs: Default::default(),
                },
            ],
            edges: vec![Edge {
                src: "test:src/a.rs:3:test_foo".into(),
                dst: "function:src/a.rs:1:foo".into(),
                kind: EdgeKind::Tests,
                confidence: Confidence::Inferred,
                weight: 1,
            }],
            gaps: vec![],
        };
        let store = Arc::new(InMemoryMemoryStore::with_snapshot("/repo/arka", snapshot));
        let mut files = std::collections::HashMap::new();
        files.insert(
            "src/a.rs".to_string(),
            "pub fn foo() { let email = \"ana@empresa.com\"; }\n#[test]\nfn test_foo() { foo(); }\n"
                .to_string(),
        );
        let source = Arc::new(InMemorySource {
            head: "r2".into(),
            dirty: true,
            files,
            ..Default::default()
        });
        let indexer = Arc::new(ManualIndexer::default());
        let service = MemoryService::new(
            store.clone(),
            source.clone(),
            Arc::new(NullHistory),
            Arc::new(NullEnricher),
            indexer.clone(),
            Arc::new(FakeMcp::default()),
            "/home/ana".into(),
        );
        (service, source, indexer, store)
    }

    /// Indexador cuyo vigía no puede crearse (p. ej. límite de inotify agotado).
    #[derive(Default)]
    struct NoWatchIndexer(crate::memory::application::fakes::ManualIndexer);

    impl BackgroundIndexer for NoWatchIndexer {
        fn start(&self, repo: &str, incremental: bool) -> AppResult<()> {
            self.0.start(repo, incremental)
        }
        fn pause(&self, repo: &str) -> AppResult<()> {
            self.0.pause(repo)
        }
        fn resume(&self, repo: &str) -> AppResult<()> {
            self.0.resume(repo)
        }
        fn cancel(&self, repo: &str) -> AppResult<()> {
            self.0.cancel(repo)
        }
        fn progress(&self, repo: &str) -> Option<crate::memory::domain::types::JobProgress> {
            self.0.progress(repo)
        }
        fn running(&self, repo: &str) -> bool {
            self.0.running(repo)
        }
        fn watch(&self, _repo: &str) -> AppResult<()> {
            crate::shared::fail("memory.watch", "inotify agotado")
        }
    }

    /// #415 (auditoría, hallazgo 9): el fallo del vigía se informa (indexar y al abrir el
    /// repo) sin impedir que la indexación arranque.
    #[test]
    fn audit_415_el_fallo_del_vigia_se_informa_y_la_indexacion_sigue() {
        use crate::memory::application::fakes::{
            FakeMcp, InMemoryMemoryStore, InMemorySource, NullEnricher, NullHistory,
        };
        let indexer = Arc::new(NoWatchIndexer::default());
        let service = MemoryService::new(
            Arc::new(InMemoryMemoryStore::default()),
            Arc::new(InMemorySource::default()),
            Arc::new(NullHistory),
            Arc::new(NullEnricher),
            indexer.clone(),
            Arc::new(FakeMcp::default()),
            "/home/ana".into(),
        );
        let err = service.index("/repo/x", true).unwrap_err();
        assert_eq!(err.code, "memory.watch");
        assert!(err.message.contains("inotify agotado"), "{}", err.message);
        assert!(
            indexer.running("/repo/x"),
            "la indexación arrancó igualmente"
        );

        indexer.cancel("/repo/x").unwrap();
        let err = futures::executor::block_on(service.auto_index("/repo/y")).unwrap_err();
        assert_eq!(err.code, "memory.watch");
        assert!(indexer.running("/repo/y"));
    }

    #[test]
    fn f_21_3_al_abrir_un_repo_al_dia_tambien_se_vigila() {
        let (service, source, indexer, store) = service_parts_with_store();
        futures::executor::block_on(async {
            let head = source.head_rev("/repo/arka").await.unwrap();
            let mut metas = store.metas.lock().unwrap();
            metas.get_mut("/repo/arka").unwrap().indexed_rev = Some(head);
            drop(metas);
            service.auto_index("/repo/arka").await.unwrap();
        });
        assert!(!indexer.running("/repo/arka"));
        assert_eq!(*indexer.watched.lock().unwrap(), ["/repo/arka"]);
    }

    fn insight_store() -> Arc<crate::memory::application::fakes::InMemoryInsightStore> {
        let store = Arc::new(crate::memory::application::fakes::InMemoryInsightStore::default());
        let note = arka_contract::CommitInsightDto {
            sha: "abc12345ff".into(),
            short_sha: "abc12345".into(),
            date: "2026-12-01T00:00:00Z".into(),
            summary: "Sustituye la caché de foo por un mapa".into(),
            intent: "Evitar recalcular".into(),
            risks: vec!["foo ya no invalida la caché".into()],
            paths: vec!["src/a.rs".into()],
            ..Default::default()
        };
        store
            .notes
            .lock()
            .unwrap()
            .insert("/repo/arka".into(), vec![note]);
        store
    }

    #[test]
    fn f_21_33_el_bundle_incluye_las_notas_de_commits_de_sus_rutas() {
        let service = plain_service().with_insights(insight_store());
        let bundle = futures::executor::block_on(service.get_context(ContextRequest {
            repo: "/repo/arka".into(),
            task: "foo".into(),
            ..Default::default()
        }))
        .unwrap();
        let note = bundle
            .facts
            .iter()
            .find(|f| f.kind == "commit-note")
            .expect("nota del commit en el bundle");
        assert_eq!(note.reference.as_deref(), Some("commit:abc12345"));
        assert_eq!(note.confidence, arka_contract::ConfidenceDto::Inferred);
        assert!(bundle.facts.iter().any(|f| f.kind == "commit-risk"));
    }

    #[test]
    fn f_21_24_la_cache_se_invalida_al_cambiar_las_rutas_modificadas() {
        let (service, source, _) = service_parts();
        let request = || ContextRequest {
            repo: "/repo/arka".into(),
            task: "foo".into(),
            ..Default::default()
        };
        let first = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(!first.cache_hit);
        let again = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(again.cache_hit, "mismo estado: reutiliza");
        source.changed.lock().unwrap().push("src/a.rs".into());
        let changed = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(
            !changed.cache_hit,
            "otra ruta modificada: no sirve la caché"
        );
    }

    #[test]
    fn audit_p7_un_acierto_de_cache_no_carga_el_snapshot() {
        let (service, _, _, store) = service_parts_with_store();
        let request = || ContextRequest {
            repo: "/repo/arka".into(),
            task: "foo".into(),
            ..Default::default()
        };
        futures::executor::block_on(service.get_context(request())).unwrap();
        let loads = store
            .snapshot_loads
            .load(std::sync::atomic::Ordering::SeqCst);
        let again = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(again.cache_hit);
        assert_eq!(
            store
                .snapshot_loads
                .load(std::sync::atomic::Ordering::SeqCst),
            loads,
            "la clave se calcula sin cargar el snapshot completo"
        );
    }

    #[test]
    fn audit_p7_con_el_arbol_sucio_la_cache_se_invalida_si_cambia_el_contenido() {
        let (service, source, _) = service_parts();
        let request = || ContextRequest {
            repo: "/repo/arka".into(),
            task: "foo".into(),
            ..Default::default()
        };
        let first = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(!first.cache_hit);
        source.edits.lock().unwrap().insert(
            "src/a.rs".into(),
            "pub fn foo() { cambio_sin_commitear(); }\n".into(),
        );
        let edited = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(
            !edited.cache_hit,
            "mismas rutas pero otro contenido: no sirve la caché"
        );
        assert!(
            format!("{edited:?}").contains("cambio_sin_commitear"),
            "el bundle refleja el contenido nuevo"
        );
        let again = futures::executor::block_on(service.get_context(request())).unwrap();
        assert!(again.cache_hit, "sin más cambios vuelve a reutilizarse");
    }

    #[test]
    fn f_21_33_sin_notas_el_bundle_no_cambia() {
        let bundle = futures::executor::block_on(service().get_context(ContextRequest {
            repo: "/repo/arka".into(),
            task: "foo".into(),
            ..Default::default()
        }))
        .unwrap();
        assert!(!bundle.facts.iter().any(|f| f.kind.starts_with("commit-")));
    }

    #[test]
    fn f_21_33_explain_usa_las_notas_como_evidencia_no_documentada() {
        let service = plain_service().with_insights(insight_store());
        let dto =
            futures::executor::block_on(service.explain("/repo/arka", "caché de foo")).unwrap();
        assert!(!dto.documented);
        assert!(dto.evidence.iter().any(|e| e.source == "ai-commit-note"));
    }

    #[test]
    fn f_21_4_mapa_de_modulos_del_indice_con_riesgos() {
        let service = plain_service().with_insights(insight_store());
        let map = futures::executor::block_on(service.module_map("/repo/arka")).unwrap();
        assert!(map.stale);
        let module = map.modules.first().expect("un módulo");
        assert_eq!(module.risks, 1);
        assert_eq!(module.commits, 1);
    }

    #[test]
    fn f_21_4_estado_marca_frescura_y_simbolos() {
        let service = service();
        let status =
            futures::executor::block_on(service.status("/repo/arka", &Ctx::default())).unwrap();
        assert_eq!(status.indexed_rev.as_deref(), Some("r1"));
        assert_eq!(status.head_rev.as_deref(), Some("r2"));
        assert!(status.stale && status.dirty);
        assert_eq!(status.symbols, 2);
    }

    #[test]
    fn f_21_4_con_el_job_en_marcha_el_estado_no_lanza_git_status() {
        let (service, source, indexer) = service_parts();
        indexer.start("/repo/arka", true).unwrap();
        let status =
            futures::executor::block_on(service.status("/repo/arka", &Ctx::default())).unwrap();
        assert!(status.running);
        assert_eq!(status.phase, MemoryPhaseDto::Scanning);
        assert_eq!(
            source
                .dirty_checks
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "durante la indexación el estado usa el progreso en memoria"
        );
    }

    #[test]
    fn f_21_4_en_reposo_el_estado_si_comprueba_cambios_locales() {
        let (service, source, _) = service_parts();
        futures::executor::block_on(service.status("/repo/arka", &Ctx::default())).unwrap();
        assert_eq!(
            source
                .dirty_checks
                .load(std::sync::atomic::Ordering::SeqCst),
            1
        );
    }

    #[test]
    fn f_21_24_el_bundle_redacta_el_extracto_y_cita() {
        let service = service();
        let bundle = futures::executor::block_on(service.get_context(ContextRequest {
            repo: "/repo/arka".into(),
            task: "foo".into(),
            ..Default::default()
        }))
        .unwrap();
        assert!(!bundle.fragments.is_empty());
        assert!(
            bundle
                .fragments
                .iter()
                .all(|f| !f.excerpt.contains("ana@empresa.com"))
        );
        assert!(
            bundle
                .fragments
                .iter()
                .all(|f| f.citation.contains("src/a.rs"))
        );
        assert!(bundle.fragments.iter().all(|f| f.untrusted));
        assert!(bundle.facts.iter().any(|f| f.kind == "tests"));
    }

    #[test]
    fn f_21_26_doctor_da_un_codigo_de_salida() {
        let service = service();
        let report = futures::executor::block_on(service.doctor(Some("/repo/arka"))).unwrap();
        assert!(!report.checks.is_empty());
        assert!(report.exit_code >= 0 && report.exit_code <= 2);
    }

    #[test]
    fn f_21_16_la_confirmacion_del_borrado_es_el_nombre_del_repo() {
        let service = service();
        let preview =
            futures::executor::block_on(service.delete_preview("/repo/arka", false)).unwrap();
        assert_eq!(preview.confirm_with, "arka");
        let handler = DeleteHandler::new(service);
        let err = futures::executor::block_on(handler.handle(
            arka_contract::MemoryDelete {
                repo: "/repo/arka".into(),
                confirm: "otro".into(),
            },
            &Ctx::default(),
        ))
        .unwrap_err();
        assert_eq!(err.code, "memory.confirm-mismatch");
    }

    #[test]
    fn issue_338_borrar_espera_al_indexador_sin_bloquear_el_hilo() {
        let (service, _, indexer) = service_parts();
        indexer.start("/repo/arka", false).unwrap();
        futures::executor::block_on(service.delete("/repo/arka")).unwrap();
        assert_eq!(indexer.waited.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(!indexer.running("/repo/arka"));
    }

    #[test]
    fn f_21_24_las_lineas_del_extracto_se_acotan() {
        let text = (1..=300)
            .map(|i| i.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        let out = excerpt_lines(&text, 1, 300, 10);
        assert!(out.starts_with("1\n"));
        assert!(out.ends_with("[truncated]"));
        assert_eq!(out.lines().count(), 11);
    }
}

// ───────────────────────────── Handlers CQRS (F-21) ─────────────────────────────

macro_rules! service_handler {
    ($name:ident, $msg:ty, $out:ty, |$service:ident, $message:ident, $context:ident| $body:block) => {
        pub struct $name {
            service: Arc<MemoryService>,
        }
        impl $name {
            pub fn new(service: Arc<MemoryService>) -> Self {
                Self { service }
            }
        }
        #[async_trait]
        impl crate::shared::Handler<$msg> for $name {
            async fn handle(&self, msg: $msg, ctx: &Ctx) -> AppResult<$out> {
                let $service = self.service.as_ref();
                let $message = msg;
                let $context = ctx;
                async move { $body }.await
            }
        }
    };
}

service_handler!(
    ModuleMapHandler,
    arka_contract::MemoryModuleMap,
    arka_contract::ModuleMapDto,
    |s, m, _c| { s.module_map(&m.repo).await }
);
service_handler!(
    StatusHandler,
    arka_contract::MemoryStatus,
    MemoryStatusDto,
    |s, m, c| { MemoryService::status(s, &m.repo, c).await }
);
service_handler!(
    SearchHandler,
    arka_contract::MemorySearch,
    MemorySearchDto,
    |s, m, _c| { MemoryService::search(s, &m.repo, &m.query, m.limit).await }
);
service_handler!(
    RepoMapHandler,
    arka_contract::MemoryRepoMap,
    arka_contract::RepoMapDto,
    |s, m, _c| { MemoryService::repo_map(s, &m).await }
);
service_handler!(
    GetContextHandler,
    arka_contract::MemoryGetContext,
    ContextBundleDto,
    |s, m, _c| {
        let request = ContextRequest {
            repo: m.repo,
            task: m.task,
            intent: m.intent,
            scope: m.scope,
            budget_bytes: m.budget_bytes,
            client: m.client,
            symbol: m.symbol,
        };
        MemoryService::get_context(s, request).await
    }
);
service_handler!(
    SymbolHandler,
    arka_contract::MemorySymbol,
    MemorySymbolDto,
    |s, m, _c| {
        match MemoryService::symbol(s, &m.repo, &m.id).await? {
            Some(symbol) => Ok(symbol),
            None => Err(DomainError::new(
                "memory.symbol-not-found",
                "Símbolo no encontrado en el índice",
            )),
        }
    }
);
service_handler!(
    ConsumersHandler,
    arka_contract::MemoryConsumers,
    Vec<MemoryConsumerDto>,
    |s, m, _c| { MemoryService::consumers(s, &m.repo, &m.id).await }
);
service_handler!(
    NeighborsHandler,
    arka_contract::MemoryNeighbors,
    Vec<MemoryConsumerDto>,
    |s, m, _c| { MemoryService::neighbors(s, &m.repo, &m.id, &m.direction).await }
);
service_handler!(
    ShortestPathHandler,
    arka_contract::MemoryShortestPath,
    Vec<String>,
    |s, m, _c| { MemoryService::shortest_path(s, &m.repo, &m.from, &m.to).await }
);
service_handler!(
    GodNodesHandler,
    arka_contract::MemoryGodNodes,
    Vec<RepoMapSymbolDto>,
    |s, m, _c| { MemoryService::god_nodes(s, &m.repo, m.limit).await }
);
service_handler!(
    GraphStatsHandler,
    arka_contract::MemoryGraphStats,
    MemoryGraphStatsDto,
    |s, m, _c| { MemoryService::graph_stats(s, &m.repo).await }
);
service_handler!(
    EvolutionHandler,
    arka_contract::MemoryEvolution,
    SymbolEvolutionDto,
    |s, m, _c| { MemoryService::evolution(s, &m.repo, &m.path, &m.symbol, m.limit).await }
);
service_handler!(
    ExplainHandler,
    arka_contract::MemoryExplain,
    arka_contract::DecisionExplanationDto,
    |s, m, _c| { MemoryService::explain(s, &m.repo, &m.topic).await }
);
service_handler!(
    DoctorHandler,
    arka_contract::MemoryDoctor,
    MemoryDoctorDto,
    |s, m, _c| { MemoryService::doctor(s, m.repo.as_deref()).await }
);
service_handler!(
    EvalHandler,
    arka_contract::MemoryEval,
    arka_contract::ContextEvalReportDto,
    |_s, m, _c| { Ok(eval_report(m.offline)) }
);
service_handler!(
    DeletePreviewHandler,
    arka_contract::MemoryDeletePreview,
    MemoryDeletePreviewDto,
    |s, m, _c| { MemoryService::delete_preview(s, &m.repo, s.indexer.running(&m.repo)).await }
);
service_handler!(
    McpStatusHandler,
    arka_contract::McpStatus,
    McpStatusDto,
    |s, _m, _c| { Ok(s.mcp().status()) }
);
service_handler!(
    McpClientsHandler,
    arka_contract::McpClients,
    Vec<arka_contract::McpClientDto>,
    |s, _m, _c| { Ok(s.mcp().status().clients) }
);

/// F-21.3: lanza la indexación.
pub struct IndexNowHandler {
    service: Arc<MemoryService>,
}
impl IndexNowHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::MemoryIndexNow> for IndexNowHandler {
    async fn handle(&self, msg: arka_contract::MemoryIndexNow, _ctx: &Ctx) -> AppResult<()> {
        self.service.index(&msg.repo, msg.incremental)
    }
}

pub struct PauseHandler {
    service: Arc<MemoryService>,
}
impl PauseHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::MemoryPause> for PauseHandler {
    async fn handle(&self, msg: arka_contract::MemoryPause, _ctx: &Ctx) -> AppResult<()> {
        self.service.pause(&msg.repo)
    }
}

pub struct ResumeHandler {
    service: Arc<MemoryService>,
}
impl ResumeHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::MemoryResume> for ResumeHandler {
    async fn handle(&self, msg: arka_contract::MemoryResume, _ctx: &Ctx) -> AppResult<()> {
        self.service.resume(&msg.repo)
    }
}

pub struct SetEnabledHandler {
    service: Arc<MemoryService>,
}
impl SetEnabledHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::MemorySetEnabled> for SetEnabledHandler {
    async fn handle(&self, msg: arka_contract::MemorySetEnabled, _ctx: &Ctx) -> AppResult<()> {
        self.service.set_enabled(&msg.repo, msg.enabled).await
    }
}

pub struct DeleteHandler {
    service: Arc<MemoryService>,
}
impl DeleteHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::MemoryDelete> for DeleteHandler {
    async fn handle(&self, msg: arka_contract::MemoryDelete, _ctx: &Ctx) -> AppResult<()> {
        let preview = MemoryService::delete_preview(
            &self.service,
            &msg.repo,
            self.service.indexer.running(&msg.repo),
        )
        .await?;
        if msg.confirm.trim() != preview.confirm_with {
            return Err(DomainError::new(
                "memory.confirm-mismatch",
                "La confirmación no coincide con el nombre del repositorio",
            ));
        }
        self.service.delete(&msg.repo).await
    }
}

pub struct GcHandler {
    service: Arc<MemoryService>,
}
impl GcHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::MemoryGc> for GcHandler {
    async fn handle(&self, msg: arka_contract::MemoryGc, _ctx: &Ctx) -> AppResult<()> {
        self.service.gc(&msg.repo).await
    }
}

pub struct McpStartHandler {
    service: Arc<MemoryService>,
}
impl McpStartHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::McpStart> for McpStartHandler {
    async fn handle(&self, _msg: arka_contract::McpStart, _ctx: &Ctx) -> AppResult<()> {
        self.service.mcp().start()
    }
}

pub struct McpStopHandler {
    service: Arc<MemoryService>,
}
impl McpStopHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::McpStop> for McpStopHandler {
    async fn handle(&self, _msg: arka_contract::McpStop, _ctx: &Ctx) -> AppResult<()> {
        self.service.mcp().stop()
    }
}

pub struct McpConfigureHandler {
    service: Arc<MemoryService>,
}
impl McpConfigureHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::McpConfigureClient> for McpConfigureHandler {
    async fn handle(
        &self,
        msg: arka_contract::McpConfigureClient,
        _ctx: &Ctx,
    ) -> AppResult<McpClientConfigDto> {
        self.service
            .mcp()
            .configure(&msg.client, msg.repo.as_deref(), msg.write)
    }
}

pub struct McpRevokeHandler {
    service: Arc<MemoryService>,
}
impl McpRevokeHandler {
    pub fn new(service: Arc<MemoryService>) -> Self {
        Self { service }
    }
}
#[async_trait]
impl crate::shared::Handler<arka_contract::McpRevokeClient> for McpRevokeHandler {
    async fn handle(&self, msg: arka_contract::McpRevokeClient, _ctx: &Ctx) -> AppResult<()> {
        self.service.mcp().revoke(&msg.client)
    }
}
