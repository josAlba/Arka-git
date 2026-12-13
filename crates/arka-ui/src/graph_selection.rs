//! #367 (F-02/F-06): selección múltiple de commits en el grafo y qué acciones admite.
//!
//! Lógica pura, sin DOM: el componente del grafo traduce clics y teclas a [`MultiEvent`] y la
//! vista aplica el evento sobre [`MultiSelection`]. La validación decide si la selección se
//! puede combinar (squash/fixup), descartar (drop), cherry-pick o revertir y, si no, por qué.
//! El plan de rebase resultante reutiliza el rebase interactivo existente (`vc.rebase`).

use std::collections::HashMap;

use arka_contract::{GraphRowDto, RebaseActionDto, RebaseCommitDto, RebasePlanStepDto, RefKind};

/// Cómo afecta un clic a la selección según las teclas modificadoras.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickMode {
    /// Clic normal: un único commit.
    Replace,
    /// `Ctrl/Cmd+clic`: suma o quita un commit suelto.
    Toggle,
    /// `Shift+clic`: rango desde el ancla hasta el commit pulsado.
    Range,
}

impl ClickMode {
    /// `Shift` manda sobre `Ctrl/Cmd` (como en los clientes de escritorio).
    pub fn from_modifiers(shift: bool, ctrl: bool, meta: bool) -> Self {
        if shift {
            Self::Range
        } else if ctrl || meta {
            Self::Toggle
        } else {
            Self::Replace
        }
    }
}

/// Lo que el grafo pide a la vista.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MultiEvent {
    Click(String, ClickMode),
    /// `Shift+↑/↓`: amplía (o reduce) el rango moviendo el foco.
    Extend {
        down: bool,
    },
    /// `Esc`: vuelve a un único commit (el que tiene el foco).
    Clear,
}

/// Selección del grafo: ancla del rango, foco (el commit activo) y commits elegidos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MultiSelection {
    anchor: Option<String>,
    focus: Option<String>,
    hashes: Vec<String>,
}

impl MultiSelection {
    pub fn single(hash: impl Into<String>) -> Self {
        let hash = hash.into();
        Self {
            anchor: Some(hash.clone()),
            focus: Some(hash.clone()),
            hashes: vec![hash],
        }
    }

    pub fn hashes(&self) -> &[String] {
        &self.hashes
    }

    pub fn focus(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    /// Hay selección múltiple (dos o más commits).
    pub fn is_multi(&self) -> bool {
        self.hashes.len() > 1
    }

    pub fn contains(&self, hash: &str) -> bool {
        self.hashes.iter().any(|h| h == hash)
    }

    /// Adopta una selección hecha desde fuera (barra lateral, paleta…) salvo que el commit ya
    /// forme parte de la selección múltiple.
    pub fn sync(&mut self, current: Option<&str>) {
        match current {
            None => *self = Self::default(),
            Some(hash) if !self.contains(hash) => *self = Self::single(hash),
            Some(_) => {}
        }
    }

    /// Aplica un evento del grafo. Devuelve el commit que debe quedar activo (foco).
    pub fn apply(&mut self, rows: &[GraphRowDto], event: &MultiEvent) -> Option<String> {
        match event {
            MultiEvent::Click(hash, ClickMode::Replace) => *self = Self::single(hash.clone()),
            MultiEvent::Click(hash, ClickMode::Toggle) => {
                if !self.contains(hash) {
                    self.hashes.push(hash.clone());
                    self.anchor = Some(hash.clone());
                    self.focus = Some(hash.clone());
                } else if self.hashes.len() > 1 {
                    self.hashes.retain(|h| h != hash);
                    let last = self.hashes.last().cloned();
                    self.anchor.clone_from(&last);
                    self.focus = last;
                }
            }
            MultiEvent::Click(hash, ClickMode::Range) => {
                let anchor = self.anchor.clone().unwrap_or_else(|| hash.clone());
                self.select_range(rows, &anchor, hash);
            }
            MultiEvent::Extend { down } => {
                let index = |h: &str| rows.iter().position(|r| r.hash == h);
                let Some(current) = self.focus.as_deref().and_then(index) else {
                    if let Some(first) = rows.first() {
                        *self = Self::single(first.hash.clone());
                    }
                    return self.focus.clone();
                };
                let next = if *down {
                    (current + 1).min(rows.len() - 1)
                } else {
                    current.saturating_sub(1)
                };
                let anchor = self
                    .anchor
                    .clone()
                    .unwrap_or_else(|| rows[current].hash.clone());
                self.select_range(rows, &anchor, &rows[next].hash);
            }
            MultiEvent::Clear => match self.focus.clone() {
                Some(focus) => *self = Self::single(focus),
                None => *self = Self::default(),
            },
        }
        self.focus.clone()
    }

    /// Rango `[ancla, hasta]` en el orden del grafo; el ancla se conserva y el foco pasa a `to`.
    fn select_range(&mut self, rows: &[GraphRowDto], anchor: &str, to: &str) {
        let index = |h: &str| rows.iter().position(|r| r.hash == h);
        let (Some(a), Some(b)) = (index(anchor), index(to)) else {
            *self = Self::single(to);
            return;
        };
        let (lo, hi) = (a.min(b), a.max(b));
        self.hashes = rows[lo..=hi].iter().map(|r| r.hash.clone()).collect();
        self.anchor = Some(anchor.to_string());
        self.focus = Some(to.to_string());
    }

    /// Commits elegidos en el orden del grafo (del más nuevo al más antiguo).
    pub fn ordered(&self, rows: &[GraphRowDto]) -> Vec<String> {
        rows.iter()
            .filter(|r| self.contains(&r.hash))
            .map(|r| r.hash.clone())
            .collect()
    }
}

/// Acción de reescritura sobre la selección (rebase interactivo generado).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rewrite {
    Squash,
    Fixup,
    Drop,
}

/// Motivo por el que una acción no admite la selección.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    /// Squash y fixup necesitan al menos dos commits.
    TooFew,
    /// HEAD no está en una rama (detached) o no está cargado.
    NoBranch,
    /// Algún commit no pertenece a la rama actual.
    NotOnBranch,
    /// Los commits no son contiguos.
    NotContiguous,
    /// Hay un merge en la selección o entre ella y HEAD.
    HasMerge,
    /// La selección incluye el commit raíz (no hay base sobre la que reescribir).
    IncludesRoot,
    /// Se descartarían todos los commits reescritos: mejor un reset.
    DropsEverything,
    /// Cherry-pick de commits que ya están en la rama actual.
    AlreadyOnBranch,
    /// El historial cambió desde que se hizo la selección.
    Changed,
}

/// Tramo de la rama actual que se reescribe: base del rebase y commits elegidos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RewriteRange {
    /// Rama actual.
    pub branch: String,
    /// Padre del commit más antiguo: punto de partida del rebase.
    pub base: String,
    /// Commits elegidos, del más antiguo al más nuevo.
    pub selected: Vec<String>,
    /// Commits más nuevos que la selección que se vuelven a aplicar encima.
    pub after: usize,
    /// Commits reescritos que ya están publicados (habrá que forzar con lease).
    pub published: usize,
}

/// Valida la selección para squash/fixup/drop y calcula el tramo a reescribir.
pub fn rewrite_range(
    rows: &[GraphRowDto],
    selected: &[String],
    action: Rewrite,
) -> Result<RewriteRange, Blocker> {
    let selected = dedup(selected);
    if selected.is_empty() || (action != Rewrite::Drop && selected.len() < 2) {
        return Err(Blocker::TooFew);
    }
    let (branch, chain) = branch_chain(rows).ok_or(Blocker::NoBranch)?;
    let mut positions = Vec::with_capacity(selected.len());
    for hash in &selected {
        let pos = chain
            .iter()
            .position(|&i| rows[i].hash == *hash)
            .ok_or(Blocker::NotOnBranch)?;
        positions.push(pos);
    }
    let lo = positions.iter().copied().min().unwrap_or(0);
    let hi = positions.iter().copied().max().unwrap_or(0);
    if hi - lo + 1 != positions.len() {
        return Err(Blocker::NotContiguous);
    }
    if chain[..=hi].iter().any(|&i| rows[i].parents.len() > 1) {
        return Err(Blocker::HasMerge);
    }
    let base = rows[chain[hi]]
        .parents
        .first()
        .cloned()
        .ok_or(Blocker::IncludesRoot)?;
    if action == Rewrite::Drop && lo == 0 {
        return Err(Blocker::DropsEverything);
    }
    Ok(RewriteRange {
        branch,
        base,
        selected: chain[lo..=hi]
            .iter()
            .rev()
            .map(|&i| rows[i].hash.clone())
            .collect(),
        after: lo,
        published: chain[..=hi].iter().filter(|&&i| !rows[i].unpushed).count(),
    })
}

/// Cherry-pick del conjunto: sin merges y sin commits que ya estén en la rama actual.
/// Devuelve los hashes en orden de aplicación (del más antiguo al más nuevo).
pub fn cherry_pick_order(
    rows: &[GraphRowDto],
    selected: &[String],
) -> Result<Vec<String>, Blocker> {
    let picked = selected_rows(rows, selected)?;
    if let Some((_, chain)) = branch_chain(rows)
        && picked
            .iter()
            .any(|r| chain.iter().any(|&i| rows[i].hash == r.hash))
    {
        return Err(Blocker::AlreadyOnBranch);
    }
    Ok(picked.iter().rev().map(|r| r.hash.clone()).collect())
}

/// Revert del conjunto: sin merges. Orden de aplicación: del más nuevo al más antiguo.
pub fn revert_order(rows: &[GraphRowDto], selected: &[String]) -> Result<Vec<String>, Blocker> {
    Ok(selected_rows(rows, selected)?
        .iter()
        .map(|r| r.hash.clone())
        .collect())
}

/// Mensaje combinado por defecto del squash: los mensajes completos, del más antiguo al más
/// nuevo, separados por una línea en blanco (como `git rebase -i`).
pub fn combined_message(commits: &[RebaseCommitDto], range: &RewriteRange) -> String {
    range
        .selected
        .iter()
        .filter_map(|hash| commits.iter().find(|c| c.hash == *hash))
        .map(|c| c.message.trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Plan del rebase interactivo a partir de la previsualización `base..HEAD` (del más antiguo
/// al más nuevo). Squash = el más antiguo con el mensaje combinado (reword) y el resto fixup.
pub fn rewrite_plan(
    commits: &[RebaseCommitDto],
    range: &RewriteRange,
    action: Rewrite,
    message: &str,
) -> Result<Vec<RebasePlanStepDto>, Blocker> {
    let n = range.selected.len();
    if commits.len() != n + range.after
        || commits
            .iter()
            .zip(&range.selected)
            .any(|(c, h)| c.hash != *h)
    {
        return Err(Blocker::Changed);
    }
    let message = message.trim();
    Ok(commits
        .iter()
        .enumerate()
        .map(|(i, c)| {
            let (action, message) = match (i < n, action, i == 0) {
                (false, _, _) => (RebaseActionDto::Pick, None),
                (true, Rewrite::Drop, _) => (RebaseActionDto::Drop, None),
                (true, Rewrite::Squash, true) => (
                    RebaseActionDto::Reword,
                    (!message.is_empty()).then(|| message.to_string()),
                ),
                (true, Rewrite::Fixup, true) => (RebaseActionDto::Pick, None),
                (true, _, false) => (RebaseActionDto::Fixup, None),
            };
            RebasePlanStepDto {
                hash: c.hash.clone(),
                action,
                message,
            }
        })
        .collect())
}

/// Comando equivalente que se muestra en el resumen.
pub fn equivalent_command(range: &RewriteRange) -> String {
    format!(
        "git rebase -i {}",
        range.base.chars().take(7).collect::<String>()
    )
}

/// Commit `n` de la rama actual contando desde HEAD (0 = HEAD): tras el squash, el commit
/// resultante queda `after` posiciones por debajo de HEAD.
pub fn nth_on_branch(rows: &[GraphRowDto], n: usize) -> Option<String> {
    let (_, chain) = branch_chain(rows)?;
    chain.get(n).map(|&i| rows[i].hash.clone())
}

/// Acción del menú de la selección múltiple.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MultiAction {
    Rewrite(Rewrite),
    CherryPick,
    Revert,
}

/// Acciones del menú y panel de la selección, en orden, con el motivo si no se admite.
pub fn availability(
    rows: &[GraphRowDto],
    selected: &[String],
) -> Vec<(MultiAction, Option<Blocker>)> {
    let rewrite = |action| rewrite_range(rows, selected, action).err();
    vec![
        (
            MultiAction::Rewrite(Rewrite::Squash),
            rewrite(Rewrite::Squash),
        ),
        (
            MultiAction::Rewrite(Rewrite::Fixup),
            rewrite(Rewrite::Fixup),
        ),
        (MultiAction::Rewrite(Rewrite::Drop), rewrite(Rewrite::Drop)),
        (
            MultiAction::CherryPick,
            cherry_pick_order(rows, selected).err(),
        ),
        (MultiAction::Revert, revert_order(rows, selected).err()),
    ]
}

/// Paso anunciado por el progreso del rebase: `rebase-step i/n <hash>` (i desde 1).
pub fn parse_step(line: &str) -> Option<(usize, usize, String)> {
    let rest = line.trim().strip_prefix("rebase-step ")?;
    let (count, hash) = rest.split_once(' ')?;
    let (i, n) = count.split_once('/')?;
    let (i, n) = (i.parse::<usize>().ok()?, n.parse::<usize>().ok()?);
    (i >= 1 && !hash.is_empty()).then(|| (i, n, hash.trim().to_string()))
}

/// Estado de un paso del rebase en el wizard de progreso.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending,
    Running,
    Done,
    Conflict,
    Failed,
}

/// Cómo va (o acabó) la ejecución del rebase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunEnd {
    Running,
    Done,
    Conflict,
    Failed,
}

/// Estado de cada uno de los `total` pasos sabiendo el último anunciado (`current`, desde 1).
pub fn step_states(total: usize, current: Option<usize>, end: RunEnd) -> Vec<StepState> {
    (0..total)
        .map(|j| {
            if end == RunEnd::Done {
                return StepState::Done;
            }
            let Some(c) = current else {
                return StepState::Pending;
            };
            match (j + 1).cmp(&c) {
                std::cmp::Ordering::Less => StepState::Done,
                std::cmp::Ordering::Greater => StepState::Pending,
                std::cmp::Ordering::Equal => match end {
                    RunEnd::Conflict => StepState::Conflict,
                    RunEnd::Failed => StepState::Failed,
                    _ => StepState::Running,
                },
            }
        })
        .collect()
}

fn dedup(selected: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(selected.len());
    for hash in selected {
        if !out.contains(hash) {
            out.push(hash.clone());
        }
    }
    out
}

/// Filas elegidas en el orden del grafo; ninguna puede ser un merge.
fn selected_rows<'a>(
    rows: &'a [GraphRowDto],
    selected: &[String],
) -> Result<Vec<&'a GraphRowDto>, Blocker> {
    let picked: Vec<&GraphRowDto> = rows.iter().filter(|r| selected.contains(&r.hash)).collect();
    if picked.is_empty() {
        return Err(Blocker::TooFew);
    }
    if picked.iter().any(|r| r.parents.len() > 1) {
        return Err(Blocker::HasMerge);
    }
    Ok(picked)
}

/// Rama actual y su cadena de primeros padres desde HEAD (índices de `rows`), hasta donde
/// esté cargada.
fn branch_chain(rows: &[GraphRowDto]) -> Option<(String, Vec<usize>)> {
    let (head, branch) = rows.iter().enumerate().find_map(|(i, r)| {
        r.refs
            .iter()
            .find(|rf| rf.kind == RefKind::Local && rf.is_current)
            .map(|rf| (i, rf.name.clone()))
    })?;
    let index: HashMap<&str, usize> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| (r.hash.as_str(), i))
        .collect();
    let mut chain = vec![head];
    let mut current = head;
    while let Some(&next) = rows[current]
        .parents
        .first()
        .and_then(|p| index.get(p.as_str()))
    {
        if chain.len() >= rows.len() {
            break;
        }
        chain.push(next);
        current = next;
    }
    Some((branch, chain))
}

#[cfg(test)]
mod tests {
    use super::*;
    use arka_contract::RefLabelDto;

    fn row(hash: &str, parents: &[&str]) -> GraphRowDto {
        GraphRowDto {
            hash: hash.into(),
            short_hash: hash.chars().take(7).collect(),
            parents: parents.iter().map(|p| (*p).to_string()).collect(),
            summary: format!("commit {hash}"),
            author_name: "Ana Pruebas".into(),
            author_email: "ana@x.com".into(),
            date: "2026-01-01T00:00:00Z".into(),
            refs: Vec::new(),
            lane: 0,
            color: 0,
            edges: Vec::new(),
            width: 1,
            worktrees: Vec::new(),
            unpushed: true,
            remote_only: false,
        }
    }

    fn current(mut r: GraphRowDto, branch: &str) -> GraphRowDto {
        r.refs.push(RefLabelDto {
            name: branch.into(),
            kind: RefKind::Local,
            location: None,
            is_current: true,
        });
        r
    }

    /// e (HEAD de feature) → d → c → b → a (raíz). `x` es de otra rama y sale de b.
    fn linear() -> Vec<GraphRowDto> {
        vec![
            current(row("e", &["d"]), "feature"),
            row("x", &["b"]),
            row("d", &["c"]),
            row("c", &["b"]),
            row("b", &["a"]),
            row("a", &[]),
        ]
    }

    fn sel(hashes: &[&str]) -> Vec<String> {
        hashes.iter().map(|h| (*h).to_string()).collect()
    }

    fn commit(hash: &str, message: &str) -> RebaseCommitDto {
        RebaseCommitDto {
            hash: hash.into(),
            short_hash: hash.into(),
            summary: message.lines().next().unwrap_or_default().into(),
            author_name: "Ana".into(),
            author_email: "ana@x.com".into(),
            date: "2026-01-01T00:00:00Z".into(),
            message: message.into(),
        }
    }

    #[test]
    fn i367_modificadores_shift_manda_sobre_ctrl_y_cmd() {
        assert_eq!(
            ClickMode::from_modifiers(false, false, false),
            ClickMode::Replace
        );
        assert_eq!(
            ClickMode::from_modifiers(false, true, false),
            ClickMode::Toggle
        );
        assert_eq!(
            ClickMode::from_modifiers(false, false, true),
            ClickMode::Toggle
        );
        assert_eq!(
            ClickMode::from_modifiers(true, true, false),
            ClickMode::Range
        );
    }

    #[test]
    fn i367_shift_clic_selecciona_el_rango_desde_el_ancla() {
        let rows = linear();
        let mut s = MultiSelection::single("e");
        let focus = s.apply(&rows, &MultiEvent::Click("c".into(), ClickMode::Range));
        assert_eq!(focus.as_deref(), Some("c"));
        assert_eq!(s.ordered(&rows), sel(&["e", "x", "d", "c"]));
        assert!(s.is_multi());
        // Un segundo Shift+clic recalcula el rango desde la misma ancla.
        s.apply(&rows, &MultiEvent::Click("d".into(), ClickMode::Range));
        assert_eq!(s.ordered(&rows), sel(&["e", "x", "d"]));
    }

    #[test]
    fn i367_ctrl_clic_suma_y_quita_commits_sueltos() {
        let rows = linear();
        let mut s = MultiSelection::single("e");
        s.apply(&rows, &MultiEvent::Click("c".into(), ClickMode::Toggle));
        assert_eq!(s.ordered(&rows), sel(&["e", "c"]));
        assert!(s.contains("c"));
        let focus = s.apply(&rows, &MultiEvent::Click("e".into(), ClickMode::Toggle));
        assert_eq!(s.ordered(&rows), sel(&["c"]));
        assert_eq!(
            focus.as_deref(),
            Some("c"),
            "el foco pasa a un commit que sigue elegido"
        );
        assert!(!s.is_multi());
    }

    #[test]
    fn i367_ctrl_clic_sobre_el_ultimo_no_deja_la_seleccion_vacia() {
        let rows = linear();
        let mut s = MultiSelection::single("e");
        let focus = s.apply(&rows, &MultiEvent::Click("e".into(), ClickMode::Toggle));
        assert_eq!(focus.as_deref(), Some("e"));
        assert_eq!(s.hashes(), sel(&["e"]));
    }

    #[test]
    fn i367_clic_normal_vuelve_a_un_unico_commit() {
        let rows = linear();
        let mut s = MultiSelection::single("e");
        s.apply(&rows, &MultiEvent::Click("c".into(), ClickMode::Range));
        s.apply(&rows, &MultiEvent::Click("b".into(), ClickMode::Replace));
        assert_eq!(s.hashes(), sel(&["b"]));
        assert_eq!(s.focus(), Some("b"));
    }

    #[test]
    fn i367_shift_flechas_amplian_y_reducen_desde_el_ancla() {
        let rows = linear();
        let mut s = MultiSelection::single("d");
        assert_eq!(
            s.apply(&rows, &MultiEvent::Extend { down: true })
                .as_deref(),
            Some("c")
        );
        s.apply(&rows, &MultiEvent::Extend { down: true });
        assert_eq!(s.ordered(&rows), sel(&["d", "c", "b"]));
        s.apply(&rows, &MultiEvent::Extend { down: false });
        assert_eq!(s.ordered(&rows), sel(&["d", "c"]));
        // Por encima del ancla el rango crece hacia arriba.
        s.apply(&rows, &MultiEvent::Extend { down: false });
        s.apply(&rows, &MultiEvent::Extend { down: false });
        assert_eq!(s.ordered(&rows), sel(&["x", "d"]));
        // En el borde no se sale de la lista.
        s.apply(&rows, &MultiEvent::Extend { down: false });
        s.apply(&rows, &MultiEvent::Extend { down: false });
        assert_eq!(s.focus(), Some("e"));
    }

    #[test]
    fn i367_escape_vuelve_al_commit_con_foco() {
        let rows = linear();
        let mut s = MultiSelection::single("e");
        s.apply(&rows, &MultiEvent::Click("c".into(), ClickMode::Range));
        let focus = s.apply(&rows, &MultiEvent::Clear);
        assert_eq!(focus.as_deref(), Some("c"));
        assert_eq!(s.hashes(), sel(&["c"]));
        assert!(!s.is_multi());
    }

    #[test]
    fn i367_sin_seleccion_previa_el_rango_empieza_en_el_commit_pulsado() {
        let rows = linear();
        let mut s = MultiSelection::default();
        s.apply(&rows, &MultiEvent::Click("c".into(), ClickMode::Range));
        assert_eq!(s.hashes(), sel(&["c"]));
        s.apply(&rows, &MultiEvent::Extend { down: true });
        assert_eq!(s.ordered(&rows), sel(&["c", "b"]));
    }

    #[test]
    fn i367_sync_adopta_la_seleccion_externa_salvo_si_ya_esta_elegida() {
        let rows = linear();
        let mut s = MultiSelection::single("e");
        s.apply(&rows, &MultiEvent::Click("c".into(), ClickMode::Range));
        s.sync(Some("d"));
        assert_eq!(s.len(), 4, "d ya forma parte de la selección");
        s.sync(Some("a"));
        assert_eq!(s.hashes(), sel(&["a"]));
        s.sync(None);
        assert!(s.is_empty());
    }

    #[test]
    fn i367_squash_de_tres_commits_contiguos_de_la_rama_actual() {
        let rows = linear();
        let range = rewrite_range(&rows, &sel(&["e", "d", "c"]), Rewrite::Squash).unwrap();
        assert_eq!(range.branch, "feature");
        assert_eq!(range.base, "b");
        assert_eq!(range.selected, sel(&["c", "d", "e"]));
        assert_eq!(range.after, 0);
        assert_eq!(range.published, 0);
        // El orden de la selección no importa.
        let same = rewrite_range(&rows, &sel(&["c", "e", "d"]), Rewrite::Squash).unwrap();
        assert_eq!(same, range);
    }

    #[test]
    fn i367_squash_en_medio_de_la_rama_reaplica_los_de_encima() {
        let rows = linear();
        let range = rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Fixup).unwrap();
        assert_eq!(range.base, "b");
        assert_eq!(range.selected, sel(&["c", "d"]));
        assert_eq!(range.after, 1);
    }

    #[test]
    fn i367_squash_no_contiguo_explica_el_motivo() {
        let rows = linear();
        assert_eq!(
            rewrite_range(&rows, &sel(&["e", "c"]), Rewrite::Squash),
            Err(Blocker::NotContiguous)
        );
    }

    #[test]
    fn i367_squash_necesita_dos_commits_pero_drop_admite_uno() {
        let rows = linear();
        assert_eq!(
            rewrite_range(&rows, &sel(&["d"]), Rewrite::Squash),
            Err(Blocker::TooFew)
        );
        assert!(rewrite_range(&rows, &sel(&["d"]), Rewrite::Drop).is_ok());
    }

    #[test]
    fn i367_squash_fuera_de_la_rama_actual_o_sin_rama() {
        let rows = linear();
        assert_eq!(
            rewrite_range(&rows, &sel(&["x", "d"]), Rewrite::Squash),
            Err(Blocker::NotOnBranch)
        );
        let mut detached = linear();
        detached[0].refs.clear();
        assert_eq!(
            rewrite_range(&detached, &sel(&["e", "d"]), Rewrite::Squash),
            Err(Blocker::NoBranch)
        );
    }

    #[test]
    fn i367_squash_con_la_raiz_no_tiene_base() {
        let rows = linear();
        assert_eq!(
            rewrite_range(&rows, &sel(&["b", "a"]), Rewrite::Squash),
            Err(Blocker::IncludesRoot)
        );
    }

    #[test]
    fn i367_squash_con_merges_en_la_seleccion_o_encima() {
        // m (merge de d y x) → d → c → b → a
        let rows = vec![
            current(row("m", &["d", "x"]), "main"),
            row("x", &["b"]),
            row("d", &["c"]),
            row("c", &["b"]),
            row("b", &["a"]),
            row("a", &[]),
        ];
        assert_eq!(
            rewrite_range(&rows, &sel(&["m", "d"]), Rewrite::Squash),
            Err(Blocker::HasMerge)
        );
        assert_eq!(
            rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Squash),
            Err(Blocker::HasMerge),
            "el rebase volvería a aplicar el merge de encima"
        );
    }

    #[test]
    fn i367_avisa_si_algun_commit_reescrito_ya_esta_publicado() {
        let mut rows = linear();
        for r in &mut rows[2..] {
            r.unpushed = false;
        }
        let range = rewrite_range(&rows, &sel(&["e", "d"]), Rewrite::Squash).unwrap();
        assert_eq!(range.published, 1);
    }

    #[test]
    fn i367_drop_de_todo_lo_reescrito_pide_un_reset() {
        let rows = linear();
        assert_eq!(
            rewrite_range(&rows, &sel(&["e", "d"]), Rewrite::Drop),
            Err(Blocker::DropsEverything)
        );
        assert!(rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Drop).is_ok());
    }

    #[test]
    fn i367_cherry_pick_y_revert_del_conjunto() {
        let rows = linear();
        assert_eq!(
            cherry_pick_order(&rows, &sel(&["e", "x"])),
            Err(Blocker::AlreadyOnBranch)
        );
        assert_eq!(cherry_pick_order(&rows, &sel(&["x"])), Ok(sel(&["x"])));
        assert_eq!(revert_order(&rows, &sel(&["c", "e"])), Ok(sel(&["e", "c"])));
        let merge = vec![
            current(row("m", &["a", "b"]), "main"),
            row("b", &[]),
            row("a", &[]),
        ];
        assert_eq!(
            revert_order(&merge, &sel(&["m", "a"])),
            Err(Blocker::HasMerge)
        );
    }

    #[test]
    fn i367_mensaje_combinado_del_mas_antiguo_al_mas_nuevo() {
        let rows = linear();
        let range = rewrite_range(&rows, &sel(&["e", "d", "c"]), Rewrite::Squash).unwrap();
        let commits = [
            commit("c", "C\n\ncuerpo de c\n"),
            commit("d", "D\n"),
            commit("e", "E"),
        ];
        assert_eq!(
            combined_message(&commits, &range),
            "C\n\ncuerpo de c\n\nD\n\nE"
        );
    }

    #[test]
    fn i367_plan_de_squash_reword_del_primero_y_fixup_del_resto() {
        let rows = linear();
        let range = rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Squash).unwrap();
        let commits = [commit("c", "C"), commit("d", "D"), commit("e", "E")];
        let plan = rewrite_plan(&commits, &range, Rewrite::Squash, "C y D").unwrap();
        let actions: Vec<_> = plan.iter().map(|s| (s.hash.as_str(), s.action)).collect();
        assert_eq!(
            actions,
            [
                ("c", RebaseActionDto::Reword),
                ("d", RebaseActionDto::Fixup),
                ("e", RebaseActionDto::Pick),
            ]
        );
        assert_eq!(plan[0].message.as_deref(), Some("C y D"));
        assert!(plan[1].message.is_none());
    }

    #[test]
    fn i367_plan_de_fixup_y_drop() {
        let rows = linear();
        let range = rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Fixup).unwrap();
        let commits = [commit("c", "C"), commit("d", "D"), commit("e", "E")];
        let fixup = rewrite_plan(&commits, &range, Rewrite::Fixup, "").unwrap();
        assert_eq!(
            fixup.iter().map(|s| s.action).collect::<Vec<_>>(),
            [
                RebaseActionDto::Pick,
                RebaseActionDto::Fixup,
                RebaseActionDto::Pick
            ]
        );
        let drop = rewrite_plan(&commits, &range, Rewrite::Drop, "").unwrap();
        assert_eq!(
            drop.iter().map(|s| s.action).collect::<Vec<_>>(),
            [
                RebaseActionDto::Drop,
                RebaseActionDto::Drop,
                RebaseActionDto::Pick
            ]
        );
    }

    #[test]
    fn i367_plan_rechaza_un_historial_que_cambio() {
        let rows = linear();
        let range = rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Squash).unwrap();
        // Falta d en la previsualización: alguien reescribió la rama mientras tanto.
        let commits = [commit("c", "C"), commit("e", "E")];
        assert_eq!(
            rewrite_plan(&commits, &range, Rewrite::Squash, "m"),
            Err(Blocker::Changed)
        );
        // Un commit extra que no estaba en el grafo también invalida el plan.
        let extra = [
            commit("c", "C"),
            commit("d", "D"),
            commit("e", "E"),
            commit("f", "F"),
        ];
        assert_eq!(
            rewrite_plan(&extra, &range, Rewrite::Squash, "m"),
            Err(Blocker::Changed)
        );
    }

    #[test]
    fn i367_comando_equivalente_y_commit_resultante() {
        let mut rows = linear();
        rows[4].hash = "b0123456789".into();
        rows[3].parents = vec!["b0123456789".into()];
        let range = rewrite_range(&rows, &sel(&["d", "c"]), Rewrite::Squash).unwrap();
        assert_eq!(equivalent_command(&range), "git rebase -i b012345");
        assert_eq!(nth_on_branch(&rows, 0).as_deref(), Some("e"));
        assert_eq!(nth_on_branch(&rows, 2).as_deref(), Some("c"));
        assert_eq!(nth_on_branch(&rows, 9), None);
    }

    #[test]
    fn i367_disponibilidad_de_cada_accion_con_su_motivo() {
        let rows = linear();
        let ok = availability(&rows, &sel(&["d", "c"]));
        assert_eq!(
            ok,
            vec![
                (MultiAction::Rewrite(Rewrite::Squash), None),
                (MultiAction::Rewrite(Rewrite::Fixup), None),
                (MultiAction::Rewrite(Rewrite::Drop), None),
                (MultiAction::CherryPick, Some(Blocker::AlreadyOnBranch)),
                (MultiAction::Revert, None),
            ]
        );
        // No contiguos: squash/fixup/drop deshabilitados con el motivo; revert sí se puede.
        let gap = availability(&rows, &sel(&["e", "c"]));
        assert_eq!(
            gap[0],
            (
                MultiAction::Rewrite(Rewrite::Squash),
                Some(Blocker::NotContiguous)
            )
        );
        assert_eq!(
            gap[2],
            (
                MultiAction::Rewrite(Rewrite::Drop),
                Some(Blocker::NotContiguous)
            )
        );
        assert_eq!(gap[4], (MultiAction::Revert, None));
        // Un commit de otra rama: cherry-pick sí.
        let other = availability(&rows, &sel(&["x"]));
        assert_eq!(other[3], (MultiAction::CherryPick, None));
        assert_eq!(
            other[0],
            (MultiAction::Rewrite(Rewrite::Squash), Some(Blocker::TooFew))
        );
    }

    #[test]
    fn i367_lee_los_pasos_del_progreso_del_rebase() {
        assert_eq!(
            parse_step("rebase-step 2/5 abc123"),
            Some((2, 5, "abc123".to_string()))
        );
        assert_eq!(parse_step("[detached HEAD 1234567] A"), None);
        assert_eq!(parse_step("rebase-step x/5 abc"), None);
        assert_eq!(parse_step("rebase-step 0/5 abc"), None);
    }

    #[test]
    fn i367_estado_de_cada_paso_del_rebase() {
        use StepState::*;
        assert_eq!(
            step_states(3, None, RunEnd::Running),
            [Pending, Pending, Pending]
        );
        assert_eq!(
            step_states(3, Some(2), RunEnd::Running),
            [Done, Running, Pending]
        );
        assert_eq!(
            step_states(3, Some(2), RunEnd::Conflict),
            [Done, Conflict, Pending]
        );
        assert_eq!(
            step_states(3, Some(1), RunEnd::Failed),
            [Failed, Pending, Pending]
        );
        assert_eq!(step_states(3, Some(1), RunEnd::Done), [Done, Done, Done]);
        assert_eq!(step_states(2, Some(9), RunEnd::Running), [Done, Done]);
    }
}
