//! F-38.2–F-38.5: ver, editar, eliminar, listar y publicar notas de commit. Un handler por mensaje.

use std::sync::Arc;

use arka_contract::{
    CommitNoteDto, PushNotes, RemoveCommitNote, SetCommitNote, VcCommitNote, VcNotes,
};
use async_trait::async_trait;

use super::ports::{NotesGateway, progress_of};
use crate::shared::{AppResult, Ctx, Handler};
use crate::version_control::domain::{
    CommitHash, NOTES_LIST_LIMIT, RemoteName, parse_note_show, parse_notes_list, parse_notes_log,
    validate_note_text,
};

/// F-38.2: nota del commit (`None` si no tiene).
pub struct CommitNoteQueryHandler {
    notes: Arc<dyn NotesGateway>,
}

impl CommitNoteQueryHandler {
    pub fn new(notes: Arc<dyn NotesGateway>) -> Self {
        Self { notes }
    }
}

#[async_trait]
impl Handler<VcCommitNote> for CommitNoteQueryHandler {
    async fn handle(&self, q: VcCommitNote, _ctx: &Ctx) -> AppResult<Option<String>> {
        let hash = CommitHash::new(&q.hash)?;
        Ok(parse_note_show(
            &self.notes.show(&q.repo, hash.value()).await?,
        ))
    }
}

/// F-38.3: añade o reemplaza la nota (no crea commits en la rama).
pub struct SetCommitNoteHandler {
    notes: Arc<dyn NotesGateway>,
}

impl SetCommitNoteHandler {
    pub fn new(notes: Arc<dyn NotesGateway>) -> Self {
        Self { notes }
    }
}

#[async_trait]
impl Handler<SetCommitNote> for SetCommitNoteHandler {
    async fn handle(&self, cmd: SetCommitNote, _ctx: &Ctx) -> AppResult<()> {
        let hash = CommitHash::new(&cmd.hash)?;
        let text = validate_note_text(&cmd.text)?;
        self.notes.set(&cmd.repo, hash.value(), &text).await
    }
}

/// F-38.3: elimina la nota del commit (si no tiene, no hace nada).
pub struct RemoveCommitNoteHandler {
    notes: Arc<dyn NotesGateway>,
}

impl RemoveCommitNoteHandler {
    pub fn new(notes: Arc<dyn NotesGateway>) -> Self {
        Self { notes }
    }
}

#[async_trait]
impl Handler<RemoveCommitNote> for RemoveCommitNoteHandler {
    async fn handle(&self, cmd: RemoveCommitNote, _ctx: &Ctx) -> AppResult<()> {
        let hash = CommitHash::new(&cmd.hash)?;
        self.notes.remove(&cmd.repo, hash.value()).await
    }
}

/// F-38.4: commits con nota, del más reciente al más antiguo.
pub struct NotesQueryHandler {
    notes: Arc<dyn NotesGateway>,
}

impl NotesQueryHandler {
    pub fn new(notes: Arc<dyn NotesGateway>) -> Self {
        Self { notes }
    }
}

#[async_trait]
impl Handler<VcNotes> for NotesQueryHandler {
    async fn handle(&self, q: VcNotes, _ctx: &Ctx) -> AppResult<Vec<CommitNoteDto>> {
        let mut hashes = parse_notes_list(&self.notes.list(&q.repo).await?);
        if hashes.is_empty() {
            return Ok(Vec::new());
        }
        hashes.truncate(NOTES_LIST_LIMIT);
        Ok(parse_notes_log(&self.notes.log(&q.repo, &hashes).await?))
    }
}

/// F-38.5: publica las notas en un remoto (separado del push normal).
pub struct PushNotesHandler {
    notes: Arc<dyn NotesGateway>,
}

impl PushNotesHandler {
    pub fn new(notes: Arc<dyn NotesGateway>) -> Self {
        Self { notes }
    }
}

#[async_trait]
impl Handler<PushNotes> for PushNotesHandler {
    async fn handle(&self, cmd: PushNotes, ctx: &Ctx) -> AppResult<()> {
        let remote = RemoteName::new(&cmd.remote)?;
        self.notes
            .push(&cmd.repo, remote.value(), progress_of(ctx))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::testing::run;
    use crate::version_control::application::fakes::FakeNotes;

    fn h(c: char) -> String {
        c.to_string().repeat(40)
    }

    #[test]
    fn f_38_2_un_commit_sin_nota_devuelve_none() {
        let git = Arc::new(FakeNotes::default());
        let q = VcCommitNote {
            repo: "/r".into(),
            hash: h('a'),
        };
        assert_eq!(run(&CommitNoteQueryHandler::new(git), q).unwrap(), None);
    }

    #[test]
    fn f_38_3_guardar_y_eliminar_una_nota() {
        let git = Arc::new(FakeNotes::default());
        run(
            &SetCommitNoteHandler::new(git.clone()),
            SetCommitNote {
                repo: "/r".into(),
                hash: h('A'),
                text: "Revisado por QA  \n\n".into(),
            },
        )
        .unwrap();
        assert_eq!(git.note(&h('a')).as_deref(), Some("Revisado por QA\n"));
        let shown = run(
            &CommitNoteQueryHandler::new(git.clone()),
            VcCommitNote {
                repo: "/r".into(),
                hash: h('a'),
            },
        )
        .unwrap();
        assert_eq!(shown.as_deref(), Some("Revisado por QA"));
        run(
            &RemoveCommitNoteHandler::new(git.clone()),
            RemoveCommitNote {
                repo: "/r".into(),
                hash: h('a'),
            },
        )
        .unwrap();
        assert_eq!(git.note(&h('a')), None);
    }

    #[test]
    fn f_38_3_rechaza_notas_vacias_y_hashes_invalidos() {
        let git = Arc::new(FakeNotes::default());
        let e = run(
            &SetCommitNoteHandler::new(git.clone()),
            SetCommitNote {
                repo: "/r".into(),
                hash: h('a'),
                text: "   ".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "notes.empty");
        let e = run(
            &RemoveCommitNoteHandler::new(git.clone()),
            RemoveCommitNote {
                repo: "/r".into(),
                hash: "--force".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "commit.invalid-hash");
        assert!(git.calls().is_empty());
    }

    #[test]
    fn f_38_4_lista_vacia_sin_consultar_el_log() {
        let git = Arc::new(FakeNotes::default());
        let out = run(
            &NotesQueryHandler::new(git.clone()),
            VcNotes { repo: "/r".into() },
        )
        .unwrap();
        assert!(out.is_empty());
        assert!(git.calls().is_empty());
    }

    #[test]
    fn f_38_4_lista_los_commits_con_nota() {
        let git = Arc::new(FakeNotes {
            log_out: format!(
                "{}\u{1f}aaaaaaa\u{1f}feat: x\u{1f}Ana\u{1f}2026-01-01T00:00:00+00:00\u{1f}ok\n\u{1e}",
                h('a')
            ),
            ..Default::default()
        });
        git.notes.lock().unwrap().insert(h('a'), "ok\n".into());
        let out = run(
            &NotesQueryHandler::new(git.clone()),
            VcNotes { repo: "/r".into() },
        )
        .unwrap();
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].note, "ok");
        assert_eq!(git.calls(), vec!["log:1"]);
    }

    #[test]
    fn f_38_5_publicar_notas_valida_el_remoto() {
        let git = Arc::new(FakeNotes::default());
        let e = run(
            &PushNotesHandler::new(git.clone()),
            PushNotes {
                repo: "/r".into(),
                remote: "--mirror".into(),
            },
        )
        .unwrap_err();
        assert_eq!(e.code, "remote.invalid-name");
        run(
            &PushNotesHandler::new(git.clone()),
            PushNotes {
                repo: "/r".into(),
                remote: "origin".into(),
            },
        )
        .unwrap();
        assert_eq!(git.calls(), vec!["push:origin"]);
    }
}
