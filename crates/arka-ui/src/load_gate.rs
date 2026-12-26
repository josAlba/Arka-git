//! Respuestas asíncronas ligadas a su clave (repositorio, worktree, archivo…).
//!
//! Cada petición nueva invalida las anteriores y, si cambia la clave, el dato que se mostraba deja
//! de valer: pertenece a otro sitio y no se puede enseñar ni usar para actuar. Repetir la petición
//! con la misma clave (un refresco) lo conserva para que la vista no parpadee.

/// Permiso que recibe cada petición al empezar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket {
    /// Identificador con el que la respuesta demuestra que sigue siendo la última.
    pub id: u64,
    /// La clave cambió: hay que vaciar el dato anterior antes de esperar la respuesta.
    pub clear: bool,
}

/// Última petición lanzada y clave del dato que se muestra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadGate<K> {
    key: Option<K>,
    last: u64,
}

impl<K> Default for LoadGate<K> {
    fn default() -> Self {
        Self { key: None, last: 0 }
    }
}

impl<K: PartialEq> LoadGate<K> {
    /// Empieza una petición para `key` e invalida las que siguieran en curso.
    pub fn begin(&mut self, key: K) -> Ticket {
        let clear = self.key.as_ref().is_some_and(|known| *known != key);
        self.key = Some(key);
        self.last += 1;
        Ticket {
            id: self.last,
            clear,
        }
    }

    /// Invalida lo que haya en curso sin pedir nada (p. ej. al quitar la selección).
    pub fn cancel(&mut self) {
        self.key = None;
        self.last += 1;
    }

    /// ¿La respuesta de la petición `id` sigue siendo la que se espera?
    pub fn accepts(&self, id: u64) -> bool {
        self.last == id
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f_16_cambiar_de_worktree_vacia_el_dato_del_anterior() {
        let mut gate = LoadGate::default();
        assert!(!gate.begin("/repo/a").clear, "la primera carga no vacía");
        assert!(gate.begin("/repo/b").clear);
    }

    #[test]
    fn f_16_refrescar_el_mismo_repositorio_conserva_el_dato() {
        let mut gate = LoadGate::default();
        gate.begin("/repo/a");
        assert!(!gate.begin("/repo/a").clear);
        assert!(!gate.begin("/repo/a").clear);
    }

    #[test]
    fn f_07_la_respuesta_tardia_de_otro_archivo_se_descarta() {
        let mut gate = LoadGate::default();
        let a = gate.begin("a.rs");
        let b = gate.begin("b.rs");
        assert!(!gate.accepts(a.id));
        assert!(gate.accepts(b.id));
    }

    #[test]
    fn f_07_volver_al_primer_archivo_no_resucita_su_peticion_vieja() {
        let mut gate = LoadGate::default();
        let first = gate.begin("a.rs");
        gate.begin("b.rs");
        let again = gate.begin("a.rs");
        assert!(again.clear);
        assert!(!gate.accepts(first.id));
        assert!(gate.accepts(again.id));
    }

    #[test]
    fn f_07_quitar_la_seleccion_descarta_lo_que_estaba_en_curso() {
        let mut gate = LoadGate::default();
        let a = gate.begin("a.rs");
        gate.cancel();
        assert!(!gate.accepts(a.id));
        assert!(!gate.begin("a.rs").clear, "ya no hay nada que vaciar");
    }
}
