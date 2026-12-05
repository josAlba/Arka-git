//! F-21.8: evolución de un símbolo desde Git (incertidumbre explícita).

use arka_contract::{ConfidenceDto, SymbolEvolutionDto, SymbolEvolutionStepDto};

/// Construye la respuesta a partir de los pasos que aporta el adaptador.
pub fn evolution_dto(
    repo: &str,
    path: &str,
    symbol: &str,
    steps: Vec<SymbolEvolutionStepDto>,
    shallow: bool,
) -> SymbolEvolutionDto {
    let uncertain = shallow
        || steps.is_empty()
        || steps
            .iter()
            .any(|s| s.confidence != ConfidenceDto::Extracted);
    let note = if shallow {
        Some("El clon es superficial: el historial anterior no está disponible.".into())
    } else if steps.is_empty() {
        Some("No se encontraron cambios del símbolo; puede no existir o no tener historial.".into())
    } else if uncertain {
        Some("La correspondencia del símbolo es incierta (renombrado o similitud parcial).".into())
    } else {
        None
    };
    SymbolEvolutionDto {
        repo: repo.into(),
        symbol: symbol.into(),
        path: path.into(),
        steps,
        uncertain,
        shallow,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_21_8_marca_incertidumbre_si_el_clon_es_superficial() {
        let dto = evolution_dto("/r", "src/a.rs", "foo", vec![], true);
        assert!(dto.uncertain && dto.shallow);
        assert!(dto.note.unwrap().contains("superficial"));
    }

    #[test]
    fn f_21_8_sin_pasos_tambien_es_incierto() {
        let dto = evolution_dto("/r", "src/a.rs", "foo", vec![], false);
        assert!(dto.uncertain);
    }
}
