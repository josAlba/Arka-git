//! F-21: prueba de extremo a extremo del índice real, el compilador de contexto y MCP.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use arka_contract::{ContextIntentDto, ContextScopeDto};
use arka_core::memory::application::fakes::FakeMcp;
use arka_core::memory::application::handlers::MemoryService;
use arka_core::memory::application::ports::{BackgroundIndexer, MemoryStore, RepoSource};
use arka_core::memory::domain::context::ContextRequest;
use arka_infra::engram::EngramEnricher;
use arka_infra::git::GitRunner;
use arka_infra::git_history::GitHistorySource;
use arka_infra::mcp::McpServer;
use arka_infra::memory::{MemoryIndexer, MemoryRepoSource, SqliteMemoryStore};
use serde_json::Value;
use tempfile::tempdir;

fn git(repo: &std::path::Path, args: &[&str]) {
    let status = Command::new("git")
        .current_dir(repo)
        .args([
            "-c",
            "user.name=Arka E2E",
            "-c",
            "user.email=e2e@arka.invalid",
        ])
        .args(args)
        .status()
        .expect("git disponible");
    assert!(status.success(), "git {args:?}");
}

fn rpc(port: u16, token: &str, method: &str, params: Value) -> Value {
    let body = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": method,
        "params": params
    })
    .to_string();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("conectar MCP");
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut raw = String::new();
    stream.read_to_string(&mut raw).unwrap();
    let body = raw.split("\r\n\r\n").nth(1).expect("cuerpo HTTP");
    serde_json::from_str(body).expect("JSON-RPC")
}

#[tokio::test]
async fn f_21_e2e_indice_contexto_mcp_y_doctor() {
    let repo = tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    std::fs::create_dir_all(repo.path().join("src")).unwrap();
    std::fs::create_dir_all(repo.path().join("docs/adr")).unwrap();
    std::fs::write(
        repo.path().join("src/lib.rs"),
        r#"
pub struct Config { pub name: String }

pub fn parse_config(raw: &str) -> Config {
    Config { name: raw.to_string() }
}

pub fn load() -> Config { parse_config("demo") }

#[test]
fn parse_config_works() {
    let c = parse_config("x");
    assert_eq!(c.name, "x");
}
"#,
    )
    .unwrap();
    std::fs::write(
        repo.path().join("docs/adr/0009-memoria.md"),
        "# Índice de memoria\n## Decisión\nUn SQLite por repositorio.\n",
    )
    .unwrap();
    std::fs::write(
        repo.path().join("src/secret.rs"),
        "pub const TOKEN: &str = \"ghp_abcdefghijklmnopqrstuvwxyz0123456789\";\n",
    )
    .unwrap();
    std::fs::write(repo.path().join(".env"), "API_KEY=super-secreto\n").unwrap();
    git(repo.path(), &["add", "."]);
    git(repo.path(), &["commit", "-qm", "contexto inicial"]);

    let data = tempdir().unwrap();
    let repo_path = repo.path().to_string_lossy().to_string();
    let store: Arc<dyn MemoryStore> =
        Arc::new(SqliteMemoryStore::new(data.path(), "/home/e2e").unwrap());
    let source: Arc<dyn RepoSource> =
        Arc::new(MemoryRepoSource::new(GitRunner::new(), "/home/e2e"));
    let indexer = Arc::new(MemoryIndexer::new(
        store.clone(),
        source.clone(),
        "/home/e2e",
    ));
    let service = Arc::new(MemoryService::new(
        store.clone(),
        source,
        Arc::new(GitHistorySource::new(GitRunner::new())),
        Arc::new(EngramEnricher::disabled()),
        indexer.clone(),
        Arc::new(FakeMcp::default()),
        "/home/e2e".into(),
    ));

    indexer.start(&repo_path, true).unwrap();
    for _ in 0..300 {
        if !indexer.running(&repo_path) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }

    let snapshot = store
        .load_snapshot(&repo_path, None)
        .await
        .unwrap()
        .expect("instantánea publicada");
    assert!(snapshot.nodes.iter().any(|n| n.label == "parse_config"));
    assert!(
        snapshot
            .nodes
            .iter()
            .any(|n| n.label == "Índice de memoria")
    );
    // M30: ni el archivo .env ni los tokens indexados aparecen en el snapshot.
    let dump = format!("{snapshot:?}");
    assert!(!dump.contains("super-secreto"));
    assert!(!dump.contains("ghp_abcdefghijklmnopqrstuvwxyz0123456789"));

    let bundle = service
        .get_context(ContextRequest {
            repo: repo_path.clone(),
            task: "arregla parse_config".into(),
            intent: ContextIntentDto::Diagnose,
            scope: ContextScopeDto::Repo,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(bundle.fragments.iter().any(|f| f.name == "parse_config"));
    assert!(bundle.fragments.iter().all(|f| f.untrusted));
    assert!(
        bundle
            .fragments
            .iter()
            .any(|f| f.citation.contains("src/lib.rs"))
    );
    assert!(
        bundle
            .facts
            .iter()
            .any(|f| f.kind == "tests" && f.text.contains("parse_config_works"))
    );

    let doctor = service.doctor(Some(&repo_path)).await.unwrap();
    assert_eq!(doctor.exit_code, 0, "{doctor:?}");

    let history = service
        .evolution(&repo_path, "src/lib.rs", "parse_config", 10)
        .await
        .unwrap();
    assert!(!history.steps.is_empty());
    assert!(history.steps[0].summary.contains("contexto inicial"));

    let decisions = service.explain(&repo_path, "memoria").await.unwrap();
    assert!(decisions.documented);
    assert!(decisions.evidence.iter().any(|e| e.source == "adr"));

    let mcp = McpServer::new(service.clone(), data.path().to_path_buf());
    arka_core::memory::application::McpControl::start(&mcp).unwrap();
    let status = arka_core::memory::application::McpControl::status(&mcp);
    let port = status.port.expect("puerto MCP");
    let session: Value = serde_json::from_str(
        &std::fs::read_to_string(data.path().join("mcp-session.json")).unwrap(),
    )
    .unwrap();
    let token = session["token"].as_str().unwrap();

    let tools = rpc(port, token, "tools/list", serde_json::json!({}));
    let names = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect::<Vec<_>>();
    for expected in [
        "repo_map",
        "search",
        "get_context",
        "shortest_path",
        "doctor",
    ]
    .iter()
    {
        if *expected == "doctor" {
            continue; // doctor es CLI/IPC, no herramienta MCP
        }
        assert!(names.contains(expected), "falta {expected}: {names:?}");
    }

    let context = rpc(
        port,
        token,
        "tools/call",
        serde_json::json!({
            "name": "get_context",
            "arguments": {
                "repo": repo_path,
                "task": "arregla parse_config",
                "intent": "diagnose"
            }
        }),
    );
    let text = context["result"]["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("parse_config"));
    assert!(text.contains("src/lib.rs"));
    arka_core::memory::application::McpControl::stop(&mcp).unwrap();
}
