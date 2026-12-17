//! Bisect guiado (F-35).

use serde::{Deserialize, Serialize};

/// F-35: veredicto de un commit en el bisect (`git bisect good|bad|skip`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BisectVerdictDto {
    Good,
    Bad,
    Skip,
}

/// F-35: commit mostrado en el bisect (candidato, rango pendiente o culpable).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectCommitDto {
    pub hash: String,
    pub short_hash: String,
    pub summary: String,
    pub author_name: String,
    /// ISO 8601.
    pub date: String,
}

/// F-35: una decisión del registro (`git bisect log`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectLogEntryDto {
    pub verdict: BisectVerdictDto,
    pub hash: String,
    pub summary: String,
}

/// F-35: estado del bisect del repositorio (lo guarda git en `.git/BISECT_*`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectStateDto {
    /// Hay un bisect en curso (aunque ya haya encontrado el culpable).
    pub active: bool,
    /// Rama o commit al que vuelve «Terminar/Abortar» (`.git/BISECT_START`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_head: Option<String>,
    /// Commit que toca probar ahora (HEAD), si el bisect no ha terminado.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<BisectCommitDto>,
    /// Commit malo más reciente conocido.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bad: Option<String>,
    /// Commits marcados como buenos.
    #[serde(default)]
    pub good: Vec<String>,
    /// Rango pendiente: candidatos aún sin decidir (sin el malo ni los saltados), del más nuevo al más antiguo.
    #[serde(default)]
    pub pending: Vec<BisectCommitDto>,
    /// Número de candidatos pendientes (aunque `pending` se recorte).
    pub remaining: u32,
    /// Estimación de pasos que quedan, incluido el actual.
    pub steps: u32,
    /// Primer commit malo, cuando el bisect termina.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_bad: Option<BisectCommitDto>,
    /// Solo quedan commits saltados: el culpable es uno de estos.
    #[serde(default)]
    pub possible_first_bad: Vec<String>,
    /// Decisiones tomadas, en orden.
    #[serde(default)]
    pub log: Vec<BisectLogEntryDto>,
    /// `pending` se recortó al límite.
    #[serde(default)]
    pub truncated: bool,
}

/// F-35: validación del wizard antes de empezar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BisectCheckDto {
    pub good_hash: String,
    pub bad_hash: String,
    /// El bueno es ancestro del malo (requisito para empezar).
    pub good_is_ancestor: bool,
    /// Commits a revisar entre el bueno (excluido) y el malo (excluido).
    pub candidates: u32,
    /// Estimación de pasos para encontrar el culpable.
    pub steps: u32,
}

/// F-35: estado del bisect en curso (no muta).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBisectState {
    pub repo: String,
}
message!(VcBisectState, "vc.bisectState", Query, BisectStateDto);

/// F-35: valida el par bueno/malo del wizard.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VcBisectCheck {
    pub repo: String,
    pub good: String,
    pub bad: String,
}
message!(VcBisectCheck, "vc.bisectCheck", Query, BisectCheckDto);

/// F-35: `git bisect start <bad> <good>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartBisect {
    pub repo: String,
    pub good: String,
    pub bad: String,
}
message!(StartBisect, "vc.bisectStart", Command, ());

/// F-35: marca el candidato actual (`git bisect good|bad|skip`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MarkBisect {
    pub repo: String,
    pub verdict: BisectVerdictDto,
}
message!(MarkBisect, "vc.bisectMark", Command, ());

/// F-35: termina o aborta el bisect y vuelve al HEAD previo (`git bisect reset`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResetBisect {
    pub repo: String,
}
message!(ResetBisect, "vc.bisectReset", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_35_bisect_serializa_en_camel_case() {
        assert_eq!(VcBisectState::TYPE, "vc.bisectState");
        assert_eq!(StartBisect::TYPE, "vc.bisectStart");
        let mark: MarkBisect = serde_json::from_str(r#"{"repo":"/r","verdict":"skip"}"#).unwrap();
        assert_eq!(mark.verdict, BisectVerdictDto::Skip);
        let state = BisectStateDto {
            active: true,
            original_head: Some("main".into()),
            remaining: 3,
            steps: 2,
            possible_first_bad: vec!["h".into()],
            ..Default::default()
        };
        let json = serde_json::to_value(&state).unwrap();
        assert_eq!(json["originalHead"], "main");
        assert_eq!(json["possibleFirstBad"][0], "h");
        assert!(json.get("firstBad").is_none());
        let check = BisectCheckDto {
            good_hash: "g".into(),
            bad_hash: "b".into(),
            good_is_ancestor: true,
            candidates: 5,
            steps: 3,
        };
        assert_eq!(
            serde_json::to_value(&check).unwrap()["goodIsAncestor"],
            true
        );
    }
}
