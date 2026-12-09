//! #282 / F-19.1 · F-19.4: lógica pura de la pantalla Repositorios.
//!
//! Decide qué acciones van a la vista en cada tarjeta y cuáles al menú «⋯», cuál es la acción
//! principal de la cabecera según el estado y qué estado vacío se muestra. No toca el DOM.

/// Acciones secundarias del menú «⋯» de la tarjeta (F-19.4). A la vista solo quedan Abrir y
/// Terminal, que se desactivan si la carpeta ya no está en el disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardMenuAction {
    Fetch,
    Pull,
    Explorer,
    Optimize,
    MoveToGroup,
    Remove,
}

impl CardMenuAction {
    /// Va separada y en rojo al final del menú. Quitar de la lista no borra nada del disco.
    pub fn is_danger(self) -> bool {
        matches!(self, Self::Remove)
    }

    /// Necesita la carpeta en el disco (y, en su caso, la red) para hacer algo útil.
    pub fn needs_folder(self) -> bool {
        matches!(
            self,
            Self::Fetch | Self::Pull | Self::Explorer | Self::Optimize
        )
    }

    /// Se ejecuta por red y se bloquea mientras hay otra en curso en la misma tarjeta.
    pub fn is_network(self) -> bool {
        matches!(self, Self::Fetch | Self::Pull)
    }
}

const MENU_ORDER: [CardMenuAction; 6] = [
    CardMenuAction::Fetch,
    CardMenuAction::Pull,
    CardMenuAction::Explorer,
    CardMenuAction::Optimize,
    CardMenuAction::MoveToGroup,
    CardMenuAction::Remove,
];

/// Acciones del menú «⋯». Si la carpeta ya no está en el disco solo quedan las que no la
/// necesitan (mover de grupo y quitar de la lista).
pub fn card_menu_actions(missing: bool) -> Vec<CardMenuAction> {
    MENU_ORDER
        .into_iter()
        .filter(|action| !(missing && action.needs_folder()))
        .collect()
}

/// Botones de la cabecera de Repositorios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderAction {
    Open,
    Clone,
    Create,
    Scan,
    FetchAll,
}

/// Botones de la cabecera según cuántos repositorios hay: sin repositorios no hay nada que
/// traer, así que «Fetch de todos» desaparece.
pub fn header_actions(repo_count: usize) -> Vec<HeaderAction> {
    let mut actions = vec![
        HeaderAction::Open,
        HeaderAction::Clone,
        HeaderAction::Create,
        HeaderAction::Scan,
    ];
    if repo_count > 0 {
        actions.push(HeaderAction::FetchAll);
    }
    actions
}

/// Acción principal (botón primario) de la cabecera: con repositorios, traer los cambios de
/// todos; sin ninguno, abrir el primero.
pub fn header_primary(repo_count: usize) -> HeaderAction {
    if repo_count == 0 {
        HeaderAction::Open
    } else {
        HeaderAction::FetchAll
    }
}

/// Qué estado vacío enseña la lista cuando no hay tarjetas que mostrar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyState {
    /// Aún no hay ningún repositorio: botones para abrir, clonar o escanear.
    NoRepositories,
    /// Hay filtros o un grupo activos que lo ocultan todo: botón para quitarlos.
    Filtered,
    /// Hay repositorios, pero ninguno en esta vista.
    OtherGroup,
}

pub fn empty_state(filtered: bool, any_repositories: bool) -> EmptyState {
    if filtered {
        EmptyState::Filtered
    } else if any_repositories {
        EmptyState::OtherGroup
    } else {
        EmptyState::NoRepositories
    }
}

/// Acciones que ofrece el estado vacío sin repositorios, la primera es la principal.
pub fn empty_actions() -> [HeaderAction; 3] {
    [HeaderAction::Open, HeaderAction::Clone, HeaderAction::Scan]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn i282_the_rest_of_f19_4_goes_to_the_more_menu_with_remove_last() {
        let menu = card_menu_actions(false);
        assert_eq!(
            menu,
            vec![
                CardMenuAction::Fetch,
                CardMenuAction::Pull,
                CardMenuAction::Explorer,
                CardMenuAction::Optimize,
                CardMenuAction::MoveToGroup,
                CardMenuAction::Remove,
            ]
        );
        assert!(menu.last().is_some_and(|a| a.is_danger()));
        assert_eq!(menu.iter().filter(|a| a.is_danger()).count(), 1);
    }

    #[test]
    fn i282_a_missing_folder_only_keeps_actions_that_do_not_touch_it() {
        assert_eq!(
            card_menu_actions(true),
            vec![CardMenuAction::MoveToGroup, CardMenuAction::Remove]
        );
    }

    #[test]
    fn i282_only_fetch_and_pull_are_network_actions() {
        let network: Vec<_> = card_menu_actions(false)
            .into_iter()
            .filter(|a| a.is_network())
            .collect();
        assert_eq!(network, vec![CardMenuAction::Fetch, CardMenuAction::Pull]);
    }

    #[test]
    fn i282_without_repositories_fetch_all_is_neither_primary_nor_shown() {
        assert_eq!(header_primary(0), HeaderAction::Open);
        assert!(!header_actions(0).contains(&HeaderAction::FetchAll));
        assert!(header_actions(0).contains(&HeaderAction::Scan));
    }

    #[test]
    fn i282_with_repositories_fetch_all_is_the_primary_action() {
        assert_eq!(header_primary(1), HeaderAction::FetchAll);
        assert_eq!(header_primary(12), HeaderAction::FetchAll);
        assert_eq!(header_actions(3).last(), Some(&HeaderAction::FetchAll));
    }

    #[test]
    fn i282_the_empty_state_depends_on_filters_and_repositories() {
        assert_eq!(empty_state(false, false), EmptyState::NoRepositories);
        assert_eq!(empty_state(true, true), EmptyState::Filtered);
        assert_eq!(empty_state(true, false), EmptyState::Filtered);
        assert_eq!(empty_state(false, true), EmptyState::OtherGroup);
    }

    #[test]
    fn i282_the_empty_state_offers_open_clone_and_scan() {
        assert_eq!(
            empty_actions(),
            [HeaderAction::Open, HeaderAction::Clone, HeaderAction::Scan]
        );
    }
}
