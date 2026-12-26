//! Mejoras de código con IA (F-41).

use crate::ReviewTargetDto;
use serde::{Deserialize, Serialize};

/// F-41.1: qué se analiza: un commit o un rango (PR, rama frente a su base o comparación).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImprovementTargetDto {
    Commit { hash: String },
    Range(ReviewTargetDto),
}

/// F-41.3: categoría de un hallazgo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImprovementCategoryDto {
    Simplification,
    Readability,
    Performance,
    Errors,
    Security,
    Tests,
    Architecture,
}

/// F-41.3: severidad de un hallazgo (de más a menos importante).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ImprovementSeverityDto {
    Important,
    Minor,
    Nit,
}

/// F-41.3: el hallazgo se apoya en el diff (`evidence`) o es una inferencia del modelo.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FindingBasisDto {
    Evidence,
    #[default]
    Inference,
}

/// F-41.3: mejora propuesta por la IA (nunca se aplica sola).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementFindingDto {
    pub id: String,
    pub category: ImprovementCategoryDto,
    pub severity: ImprovementSeverityDto,
    pub path: String,
    pub start_line: u32,
    pub end_line: u32,
    pub message: String,
    /// Diff unificado sugerido, ya normalizado (cabeceras `---`/`+++`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suggested_diff: Option<String>,
    pub basis: FindingBasisDto,
}

/// F-41.5: probabilidad estimada de que un bloque lo haya generado una IA (heurística, no prueba).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiLikelihoodDto {
    Low,
    Medium,
    High,
}

/// F-41.5: de dónde sale la estimación.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AiSignalSourceDto {
    /// Trailers o marcas de herramientas en los mensajes de commit.
    Metadata,
    /// Juicio del modelo sobre el estilo del bloque.
    Model,
}

/// F-41.5: estimación por archivo o bloque con las señales que la explican.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AiCodeEstimateDto {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_line: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<u32>,
    pub likelihood: AiLikelihoodDto,
    pub source: AiSignalSourceDto,
    pub signals: Vec<String>,
}

/// F-41.2: lo que se enviaría al proveedor, para confirmarlo antes de gastar tokens.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementsPlanDto {
    /// Archivos que se envían.
    pub files: Vec<String>,
    /// Líneas añadidas o borradas que se envían.
    pub lines: u32,
    /// Caracteres del prompt completo.
    pub chars: u32,
    /// Tokens aproximados de entrada (~4 caracteres por token).
    pub tokens: u64,
    pub provider: String,
    pub model: String,
    /// Archivos que nunca se envían (política de secretos, lockfiles, binarios).
    pub omitted: Vec<String>,
    /// Archivos recortados por el presupuesto (se analiza solo el principio).
    pub truncated: Vec<String>,
    /// Hay memoria del repositorio indexada que se adjunta como contexto.
    pub memory: bool,
}

/// F-41.3/F-41.5: resultado del análisis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImprovementsReportDto {
    pub findings: Vec<ImprovementFindingDto>,
    pub ai_estimates: Vec<AiCodeEstimateDto>,
    pub analyzed: Vec<String>,
    pub omitted: Vec<String>,
    pub truncated: Vec<String>,
    /// Commit head analizado (para convertir hallazgos en borradores de F-33).
    pub head_hash: String,
    pub ai_detection: bool,
    /// La respuesta del modelo llegó cortada o ilegible: pueden faltar hallazgos.
    #[serde(default)]
    pub incomplete: bool,
}

/// F-41.2: estimación de archivos, líneas y tokens sin llamar al modelo.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanImprovements {
    pub repo: String,
    pub target: ImprovementTargetDto,
}
message!(
    PlanImprovements,
    "review.improvements.plan",
    Query,
    ImprovementsPlanDto
);

/// F-41.3: analiza mejoras (y, si se pide, la estimación de código generado por IA).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeImprovements {
    pub repo: String,
    pub target: ImprovementTargetDto,
    #[serde(default)]
    pub detect_ai: bool,
}
message!(
    AnalyzeImprovements,
    "review.improvements.analyze",
    Query,
    ImprovementsReportDto
);

/// F-41.3: progreso de `review.improvements.analyze` por `dispatch_stream`; cada fragmento es este JSON.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ImprovementsProgressDto {
    /// Texto de la respuesta (JSON parcial con los hallazgos).
    Text { text: String },
    /// El modelo razona antes de responder: caracteres de este fragmento de razonamiento.
    Thinking { chars: u32 },
}

/// F-41.4: resultado de `git apply --check` sobre el working tree.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuggestedPatchCheckDto {
    pub ok: bool,
    pub files: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

/// F-41.4: comprueba si el diff sugerido se puede aplicar (no toca nada).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckSuggestedPatch {
    pub repo: String,
    pub patch: String,
}
message!(
    CheckSuggestedPatch,
    "review.patch.check",
    Query,
    SuggestedPatchCheckDto
);

/// F-41.4: aplica el diff sugerido al working tree (sin commit), tras confirmación en la UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApplySuggestedPatch {
    pub repo: String,
    pub patch: String,
}
message!(ApplySuggestedPatch, "review.patch.apply", Command, ());

#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn f_41_mejoras_con_ia_serializan_en_camel_case() {
        let q: AnalyzeImprovements = serde_json::from_str(
            r#"{"repo":"/r","target":{"kind":"range","base":"main","head":"x","pr":7},"detectAi":true}"#,
        )
        .unwrap();
        assert!(q.detect_ai);
        assert_eq!(
            q.target,
            ImprovementTargetDto::Range(ReviewTargetDto {
                base: "main".into(),
                head: "x".into(),
                pr: Some(7),
            })
        );
        let c = serde_json::to_value(ImprovementTargetDto::Commit { hash: "abc".into() }).unwrap();
        assert_eq!(c, serde_json::json!({"kind":"commit","hash":"abc"}));
        let finding = ImprovementFindingDto {
            id: "f1".into(),
            category: ImprovementCategoryDto::Simplification,
            severity: ImprovementSeverityDto::Nit,
            path: "a.rs".into(),
            start_line: 1,
            end_line: 2,
            message: "m".into(),
            suggested_diff: None,
            basis: FindingBasisDto::Evidence,
        };
        let json = serde_json::to_value(&finding).unwrap();
        assert_eq!(json["startLine"], 1);
        assert_eq!(json["category"], "simplification");
        assert_eq!(json["basis"], "evidence");
        assert!(json.get("suggestedDiff").is_none());
        assert!(ImprovementSeverityDto::Important < ImprovementSeverityDto::Nit);
        assert!(AiLikelihoodDto::High > AiLikelihoodDto::Medium);
        assert_eq!(AnalyzeImprovements::KIND, MessageKind::Query);
        assert_eq!(ApplySuggestedPatch::KIND, MessageKind::Command);
        assert_eq!(CheckSuggestedPatch::TYPE, "review.patch.check");
    }
}
