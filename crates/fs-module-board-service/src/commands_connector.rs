//! `board.connector.add`, `board.connector.edit` and `board.connector.remove`: one change of the connectors of one board.
//!
//! Pattern: Command + Tell, don't ask — the board is told what is wanted and answers yes or the reason (`ConnectorRefusal`); only
//! `board.connector.remove` deletes. The cards at the ends must be cards this asker sees on the board. A connector is one field of the
//! board, whatever the placement kind is; written with the revision that was read.

use async_trait::async_trait;
use fs_module_board::model::{
    Board, Connector, ConnectorChange, ConnectorId, ConnectorRefusal, StyleName,
};
use fs_module_board::{BoardRepo, Boards};

use crate::args::{Pairs, take, take_neighbour, text_args};
use crate::cards::no_fields;
use crate::commands::{AT_BOARD, Asker, BoardCommand, Ran, board_named};
use crate::commands_column::edit;
use crate::core_conv::problem_of;
use crate::errors::{Failure, REJECTED, UNKNOWN_RECORD, boxed, to_problem};
use crate::rules::{CONNECTOR_ADD, CONNECTOR_EDIT, CONNECTOR_REMOVE};

#[allow(clippy::unnecessary_box_returns)] // `Failure` is the boxed problem every command of the door returns
fn refused(why: &ConnectorRefusal) -> Failure {
    boxed(REJECTED, why.to_string(), 422)
}

fn id_of(text: &str) -> Result<ConnectorId, Failure> {
    ConnectorId::parse(text).map_err(|e| refused(&e))
}

fn style_of(text: &str) -> Result<StyleName, Failure> {
    StyleName::parse(text).map_err(|e| refused(&e))
}

/// The cards `ends` must be cards of the board `record` that the asker sees.
async fn on_board(
    repo: &BoardRepo,
    asker: Asker<'_>,
    record: &str,
    ends: &[&str],
) -> Result<(), Failure> {
    let boards = repo.boards().await.map_err(to_problem)?;
    let entry = board_named(&boards, record)?;
    let seen = asker
        .cards
        .seen(asker.who, &entry.board, &no_fields())
        .await;
    let seen = seen.map_err(problem_of)?.ids();
    for end in ends {
        if !seen.contains(*end) {
            let why = format!("no card {end:?} on this board");
            return Err(boxed(UNKNOWN_RECORD, why, 404));
        }
    }
    Ok(())
}

/// `board.connector.add`: a connector `id` from the card `from` to the card `to` on the board `record`, with a `label` and a `style` (a
/// style name; none = the default style).
pub(crate) struct AddConnector;

#[async_trait(?Send)]
impl BoardCommand for AddConnector {
    fn id(&self) -> &'static str {
        CONNECTOR_ADD
    }

    fn offered_at(&self) -> &'static str {
        AT_BOARD
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["id", "from", "to", "label", "style"])?;
        let id = id_of(&take(&mut got, "id")?)?;
        let (from, to) = (take(&mut got, "from")?, take(&mut got, "to")?);
        let label = take_neighbour(&mut got, "label").unwrap_or_default();
        let style = take_neighbour(&mut got, "style")
            .map_or_else(|| Ok(StyleName::standard()), |s| style_of(&s))?;
        let connector = Connector::new(&from, &to, &label, style).map_err(|e| refused(&e))?;
        on_board(repo, asker, record, &[&from, &to]).await?;
        let change =
            |board: &mut Board| board.add_connector(id, connector).map_err(|e| refused(&e));
        edit(
            asker.underway,
            repo,
            record,
            expect,
            "connector-added",
            change,
        )
        .await
    }
}

/// `board.connector.edit`: what is given of `from`, `to`, `label` and `style` changes at the connector `connector`; the rest stays.
pub(crate) struct EditConnector;

#[async_trait(?Send)]
impl BoardCommand for EditConnector {
    fn id(&self) -> &'static str {
        CONNECTOR_EDIT
    }

    fn offered_at(&self) -> &'static str {
        AT_BOARD
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["connector", "from", "to", "label", "style"])?;
        let id = id_of(&take(&mut got, "connector")?)?;
        let change = ConnectorChange {
            from: take_neighbour(&mut got, "from"),
            to: take_neighbour(&mut got, "to"),
            label: got.remove("label"),
            style: take_neighbour(&mut got, "style")
                .map(|s| style_of(&s))
                .transpose()?,
        };
        let ends: Vec<&str> = [change.from.as_deref(), change.to.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        on_board(repo, asker, record, &ends).await?;
        let edit_it =
            |board: &mut Board| board.edit_connector(&id, change).map_err(|e| refused(&e));
        edit(
            asker.underway,
            repo,
            record,
            expect,
            "connector-edited",
            edit_it,
        )
        .await
    }
}

/// `board.connector.remove`: the connector `connector` goes. The only way a connector is deleted.
pub(crate) struct RemoveConnector;

#[async_trait(?Send)]
impl BoardCommand for RemoveConnector {
    fn id(&self) -> &'static str {
        CONNECTOR_REMOVE
    }

    fn offered_at(&self) -> &'static str {
        AT_BOARD
    }

    async fn run(
        &self,
        repo: &BoardRepo,
        asker: Asker<'_>,
        record: &str,
        args: &Pairs,
        expect: Option<u64>,
    ) -> Result<Ran, Failure> {
        let mut got = text_args(args, &["connector"])?;
        let id = id_of(&take(&mut got, "connector")?)?;
        let change = |board: &mut Board| board.remove_connector(&id).map_err(|e| refused(&e));
        edit(
            asker.underway,
            repo,
            record,
            expect,
            "connector-removed",
            change,
        )
        .await
    }
}
