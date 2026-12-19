//! ADR-0014 (auditoría #414): un Command devuelve `()`, un identificador o el resultado de la
//! operación, nunca un read model. Este test enumera los commands del contrato y obliga a que
//! cualquier salida nueva que no sea trivial se clasifique en el ADR (y en estas listas).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Salidas que identifican lo creado o no devuelven nada.
const IDENTIFIERS: [&str; 7] = [
    "()",
    "String",
    "Option<String>",
    "IdDto",
    "HashDto",
    "PathDto",
    "GhCreatedDto",
];

/// Resultados de la operación aceptados por el ADR-0014 (no se pueden releer con una query).
const OPERATION_RESULTS: [(&str, &str); 7] = [
    ("OperationOutcomeDto", "*"),
    ("Vec<TagPushResultDto>", "PushTags"),
    ("HookRunDto", "RunHook"),
    ("ArchiveResultDto", "ArchiveRef"),
    ("PatchExportDto", "VcExportPatches"),
    ("McpClientConfigDto", "McpConfigureClient"),
    ("Option<AppliedRuleDto>", "AutoApplyIdentity"),
];

/// Deuda explícita del ADR-0014: commands que aún devuelven un read model.
const KNOWN_DEBT: [(&str, &str); 9] = [
    ("OpenRepository", "RecentRepositoryDto"),
    ("ImportGlobalIdentity", "Option<IdentityProfileDto>"),
    ("SyncGlobalIdentity", "SyncGlobalResultDto"),
    ("ChatHistorySave", "ChatConversationDto"),
    ("ConnectForge", "ForgeAccountDto"),
    ("SaveSshConnection", "SshConnectionDto"),
    ("GenerateSshKey", "SshKeyDto"),
    ("ImportSshKey", "SshKeyDto"),
    ("GhCreateRepository", "GhRepositoryCreatedDto"),
];

/// `nombre -> (clase, salida)` de cada `message!(...)` del contrato.
fn messages(source: &str) -> BTreeMap<String, (String, String)> {
    let mut out = BTreeMap::new();
    let mut rest = source;
    while let Some(start) = rest.find("message!(") {
        let after = &rest[start + "message!(".len()..];
        let Some(end) = after.find(");") else { break };
        let body: String = after[..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let parts: Vec<&str> = body.splitn(4, ',').map(str::trim).collect();
        if let [name, _ty, kind, output] = parts[..] {
            out.insert(
                name.to_string(),
                (
                    kind.to_string(),
                    output.trim_end_matches(',').trim().to_string(),
                ),
            );
        }
        rest = &after[end..];
    }
    out
}

/// Concatena todos los `.rs` bajo `src/` (el contrato está partido en un módulo por contexto).
fn contract_source() -> String {
    let mut files = Vec::new();
    collect_rust_files(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    files.sort();
    files
        .iter()
        .map(|f| std::fs::read_to_string(f).expect("fuente del contrato legible"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn collect_rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("directorio del contrato legible") {
        let path = entry.expect("entrada legible").path();
        if path.is_dir() {
            collect_rust_files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

#[test]
fn adr_0014_ningun_command_nuevo_devuelve_un_read_model() {
    let all = messages(&contract_source());
    assert!(all.len() > 200, "se esperaban los mensajes del contrato");
    let unclassified: Vec<String> = all
        .iter()
        .filter(|(_, (kind, _))| kind == "Command")
        .filter(|(name, (_, output))| {
            !IDENTIFIERS.contains(&output.as_str())
                && !OPERATION_RESULTS
                    .iter()
                    .any(|(o, n)| o == output && (*n == "*" || n == name))
                && !KNOWN_DEBT.iter().any(|(n, o)| n == name && o == output)
        })
        .map(|(name, (_, output))| format!("{name} -> {output}"))
        .collect();
    assert!(
        unclassified.is_empty(),
        "commands que devuelven un read model (ver ADR-0014): {unclassified:?}"
    );
}

#[test]
fn adr_0014_la_deuda_listada_sigue_existiendo() {
    // Al migrar un command, sácalo de KNOWN_DEBT y del ADR.
    let all = messages(&contract_source());
    for (name, output) in KNOWN_DEBT {
        assert_eq!(
            all.get(name).map(|(_, o)| o.as_str()),
            Some(output),
            "{name} ya no devuelve {output}: actualiza KNOWN_DEBT y el ADR-0014"
        );
    }
}

#[test]
fn el_contrato_se_lee_de_todos_sus_modulos() {
    // #417: lib.rs es solo un índice; los mensajes viven en los módulos por contexto.
    let all = messages(&contract_source());
    for name in ["GetSettings", "VcStatus", "VcBlob", "Chat", "MemoryStatus"] {
        assert!(all.contains_key(name), "falta {name}");
    }
}

#[test]
fn el_parser_lee_mensajes_de_una_y_varias_lineas() {
    let src = "message!(A, \"a.x\", Command, ());\nmessage!(\n    B,\n    \"b.y\",\n    Query,\n    Vec<X>\n);\n";
    let m = messages(src);
    assert_eq!(m["A"], ("Command".to_string(), "()".to_string()));
    assert_eq!(m["B"], ("Query".to_string(), "Vec<X>".to_string()));
}
