//! F-21.25/F-21.34: extremo a extremo con el Engram real, si está instalado (si no, no hace
//! nada). Arranca `engram serve` con un almacén aislado en un directorio temporal y un puerto
//! libre: nunca toca la memoria de Engram del usuario.

use std::process::Command;
use std::time::{Duration, Instant};

use arka_contract::CommitInsightDto;
use arka_core::agent_memory::application::ports::EngramGateway;
use arka_core::memory::application::ports::{ContextEnricher, KnowledgeSink};
use arka_core::memory::domain::external_note::external_note;
use arka_core::memory::domain::redaction::SecretsPolicy;
use arka_infra::binary::locate_program;
use arka_infra::engram::EngramEnricher;
use arka_infra::{EngramHttp, EngramSink};
use serde_json::json;

#[tokio::test]
async fn f_21_34_publica_y_relee_contra_engram_real() {
    let Some(binary) = locate_program("engram") else {
        return;
    };
    let data = tempfile::tempdir().unwrap();
    let repo = tempfile::tempdir().unwrap();
    let path = repo.path().join("arka-e2e-repo");
    std::fs::create_dir(&path).unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(&path)
            .status()
            .unwrap()
            .success()
    );
    let repo_path = path.to_string_lossy().to_string();
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut server = tokio::process::Command::new(&binary)
        .args(["serve", &port.to_string()])
        .env("ENGRAM_DATA_DIR", data.path())
        .env("ENGRAM_PORT", port.to_string())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .unwrap();
    let endpoint = format!("http://127.0.0.1:{port}");
    let http = EngramHttp::new(&endpoint).with_auth(None, true);
    let deadline = Instant::now() + Duration::from_secs(10);
    while http.health().await.is_none() && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let sink = EngramSink::new(http.clone());
    assert!(sink.status().await.is_available(), "Engram no responde");

    let insight = CommitInsightDto {
        sha: "e2e0123456789".into(),
        short_sha: "e2e0123".into(),
        subject: "feat: cola de publicación zanahoria".into(),
        summary: "Añade una cola de publicación hacia Engram zanahoria.".into(),
        intent: "Que los agentes vean el porqué.".into(),
        decisions: vec!["Bandeja en SQLite".into()],
        model: "e2e".into(),
        ..CommitInsightDto::default()
    };
    let mut note = external_note(&insight, &SecretsPolicy::new("/home/e2e")).unwrap();
    sink.publish(&repo_path, &note).await.unwrap();
    // Misma clave: actualiza, no duplica.
    note.content.push_str("\n\nrevisada");
    sink.publish(&repo_path, &note).await.unwrap();

    let project = http.project_for(&repo_path).await.unwrap().unwrap();
    let stored = http.recent(Some(&project), 10).await.unwrap();
    assert_eq!(stored.len(), 1, "{stored:?}");
    assert_eq!(
        stored[0].topic_key.as_deref(),
        Some("arka/commit/e2e0123456789")
    );
    assert_eq!(stored[0].revision_count, 2);
    assert!(stored[0].content.ends_with("revisada"));
    assert!(
        !stored[0].content.contains(&repo_path),
        "sin rutas absolutas"
    );

    // La lectura no devuelve las notas de Arka (ya están en la memoria local)…
    let enricher = EngramEnricher::new(Some(endpoint), None, Duration::from_secs(5));
    let found = enricher.enrich(&repo_path, "zanahoria", 5).await.unwrap();
    assert!(found.is_empty(), "{found:?}");

    // …pero sí lo que guardan otros agentes en el mismo proyecto (F-21.25 con `q`).
    let session = format!("agente-{project}");
    http.post(
        "/sessions",
        &json!({ "id": session, "project": project, "resume": true }),
    )
    .await
    .unwrap();
    http.post(
        "/observations",
        &json!({
            "session_id": session,
            "type": "decision",
            "title": "Parser zanahoria",
            "content": "El parser zanahoria usa Pratt por la precedencia.",
            "project": project,
            "capture_prompt": false,
        }),
    )
    .await
    .unwrap();
    let found = enricher.enrich(&repo_path, "zanahoria", 5).await.unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].text.contains("Pratt"));
    let _ = server.kill().await;
}
