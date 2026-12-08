//! What the module declares about its commands: the form door, and the doors of its own contract (`board.capnp`).
//!
//! Pattern: Factory Method over data - both are read from the files the crate embeds (`data/commands.json`, the copy of the
//! installed catalog; `data/doors.json`), never filled by hand. `data/doors.json` names the key only `Boards.editColumns`
//! needs: it is no command of the form door, so the catalog does not offer it.

use fs_interfaces::module::Declaration;
use fs_module::{CommandKind, declaration, read_commands};

const COMMANDS: &str = include_str!("../data/commands.json");
const DOORS: &str = include_str!("../data/doors.json");

fn read(files: &[&str]) -> Declaration {
    // `declaration` reads the key, object, activity and the flags; record or set plays no part in it
    let commands: Vec<_> = files
        .iter()
        .flat_map(|text| {
            read_commands(text, |_| CommandKind::Set).expect("an embedded command file reads")
        })
        .collect();
    declaration(&commands).expect("the embedded command files declare every command completely")
}

/// The commands of the form door.
pub(crate) fn of_the_form_door() -> Declaration {
    read(&[COMMANDS])
}

/// The keys the contract doors may ask: those of the form door and those of `editColumns`.
pub(crate) fn of_the_contract_doors() -> Declaration {
    read(&[COMMANDS, DOORS])
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_embedded_copy_is_the_installed_catalog() {
        assert_eq!(
            super::COMMANDS,
            include_str!("../../../catalog/commands.json")
        );
    }

    #[test]
    fn column_remove_is_a_key_of_the_contract_doors_only() {
        assert!(super::of_the_form_door().get("column.remove").is_none());
        assert!(
            super::of_the_contract_doors()
                .get("column.remove")
                .is_some()
        );
    }
}
