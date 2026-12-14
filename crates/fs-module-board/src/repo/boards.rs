//! Boards as stored objects.
//!
//! Pattern: Repository — `BoardRepo` is the provider of [`Boards`]. A board is an object of type `Board` in the
//! context of the board module. Writes take one turn at a time. No card is read here: the caller hands the cards in.

use async_trait::async_trait;
use fs_objects::{Envelope, ObjectId, Order, Outcome, Query, Recorded, StoredObject, Write};

use super::handle::BoardRepo;
use crate::error::{Error, Result};
use crate::interface::{BoardEntry, Boards};
use crate::model::{Board, COLUMN_RANK, Card, Column, Layout, PlaceRefusal, Source};
use crate::revision::Revision;

/// AS2 type of a stored board: a `Collection` of references; our terms (`sources`, `columns`, `place`) are in the content,
/// whose media type says that it is a board. Not an `OrderedCollection`: there is no stored list.
const BOARD_TYPE: &str = "Collection";
const CONTENT_TYPE: &str = "application/vnd.freesynergy.board+json";
/// `context` of all objects of this module.
const CONTEXT: &str = "board";
/// Most boards a store holds.
const MAX_BOARDS: usize = 1000;

fn read(object: StoredObject) -> Result<BoardEntry> {
    let board: Board = serde_json::from_value(object.content)
        .map_err(|e| Error::Stored(format!("board {}: {e}", object.envelope.id)))?;
    Ok(BoardEntry {
        id: object.envelope.id,
        envelope: object.envelope,
        board,
    })
}

fn checked(board: &Board) -> Result<()> {
    match board.problem() {
        Some(p) => Err(Error::Rejected(p)),
        None => Ok(()),
    }
}

impl BoardRepo {
    async fn board_object(&self, id: ObjectId) -> Result<Option<StoredObject>> {
        Ok(self
            .objects
            .get(id)
            .await?
            .filter(|o| o.envelope.object_type == BOARD_TYPE))
    }

    /// The stored object `object` with the content of `board` (checked), ready to be written.
    fn board_put(mut object: StoredObject, board: &Board) -> Result<StoredObject> {
        checked(board)?;
        // the placement kind of a board is fixed: a conversion is a command of its own (later), never a side effect of a write
        let was = object.content.get("placement").and_then(|k| k.as_str());
        let was = was.unwrap_or(COLUMN_RANK);
        if was != board.placement {
            let why = PlaceRefusal::KindFixed(was.to_owned(), board.placement.clone());
            return Err(Error::Rejected(format!("{}: {why}", why.code())));
        }
        object.envelope.name.clone_from(&board.name);
        object.content = serde_json::to_value(board)?;
        Ok(object)
    }

    /// Replace the board with `board` while the caller holds the write turn.
    async fn write_board(
        &self,
        id: ObjectId,
        object: StoredObject,
        board: &Board,
    ) -> Result<BoardEntry> {
        let object = Self::board_put(object, board)?;
        self.put_one(object).await?;
        read(self.board_object(id).await?.ok_or(Error::NotFound(id))?)
    }

    /// `board.create` with the board already made: stored as one unit; the id (on a repetition the one of the old unit)
    /// and what the store recorded.
    pub async fn board_add(&self, board: Board) -> Result<(ObjectId, Recorded)> {
        checked(&board)?;
        let _one_at_a_time = self.writes.lock().await;
        let count = self
            .queries
            .count(&Query::new().of_type(BOARD_TYPE).in_context(CONTEXT))
            .await?;
        if count >= MAX_BOARDS {
            return Err(Error::Conflict(format!(
                "a store has at most {MAX_BOARDS} boards"
            )));
        }
        let mut env = Envelope::new(BOARD_TYPE, board.name.clone());
        env.iri = Some(format!("https://{}/boards/{}", self.instance, env.id));
        env.context = Some(CONTEXT.into());
        env.attributed_to = Some(self.by.actor.clone());
        env.to = vec![self.by.actor.clone()];
        let object = StoredObject::new(env, CONTENT_TYPE, serde_json::to_value(&board)?);
        let id = object.envelope.id;
        let done = self.put_one(object).await?;
        // a repetition: the board of the old unit, the fresh one was never written
        Ok((super::unit::written_id(&done, id), done))
    }

    /// Replace the board if it still has `revision`, as one unit; `expect` = the `rev` of the stored object the caller
    /// saw. A clash of `expect` is the answer (`Outcome::Conflict`), not an error.
    pub async fn board_write(
        &self,
        id: ObjectId,
        revision: Revision,
        board: &Board,
        expect: Option<u64>,
    ) -> Result<Outcome> {
        let _one_at_a_time = self.writes.lock().await;
        let object = self.board_object(id).await?.ok_or(Error::NotFound(id))?;
        if read(object.clone())?.revision() != revision {
            return Err(Error::Changed(id));
        }
        let object = Self::board_put(object, board)?;
        self.write_unit(vec![Write::Put { object, expect }]).await
    }
}

#[async_trait]
impl Boards for BoardRepo {
    async fn board_create(
        &self,
        name: &str,
        sources: Vec<Source>,
        columns: Vec<Column>,
    ) -> Result<BoardEntry> {
        let mut board = Board::new(name.trim(), columns);
        board.sources = sources;
        let (id, _) = self.board_add(board).await?;
        read(self.board_object(id).await?.ok_or(Error::NotFound(id))?)
    }

    async fn board_get(&self, id: ObjectId) -> Result<Option<BoardEntry>> {
        self.board_object(id).await?.map(read).transpose()
    }

    async fn boards(&self) -> Result<Vec<BoardEntry>> {
        let q = Query::new()
            .of_type(BOARD_TYPE)
            .in_context(CONTEXT)
            .ordered(Order::PublishedAsc);
        let mut all: Vec<BoardEntry> = self
            .queries
            .query(&q)
            .await?
            .into_iter()
            .map(read)
            .collect::<Result<_>>()?;
        all.sort_by(|a, b| {
            a.board
                .name
                .to_lowercase()
                .cmp(&b.board.name.to_lowercase())
        });
        Ok(all)
    }

    async fn board_edit(
        &self,
        id: ObjectId,
        revision: Revision,
        board: Board,
    ) -> Result<BoardEntry> {
        let _one_at_a_time = self.writes.lock().await;
        let object = self.board_object(id).await?.ok_or(Error::NotFound(id))?;
        if read(object.clone())?.revision() != revision {
            return Err(Error::Changed(id));
        }
        self.write_board(id, object, &board).await
    }

    async fn board_move_card(
        &self,
        id: ObjectId,
        card: &str,
        column: &str,
        index: Option<usize>,
    ) -> Result<BoardEntry> {
        let _one_at_a_time = self.writes.lock().await;
        let object = self.board_object(id).await?.ok_or(Error::NotFound(id))?;
        let mut board = read(object.clone())?.board;
        board
            .move_card(card, column, index)
            .map_err(Error::Rejected)?;
        self.write_board(id, object, &board).await
    }

    async fn board_delete(&self, id: ObjectId) -> Result<()> {
        let _one_at_a_time = self.writes.lock().await;
        self.board_object(id).await?.ok_or(Error::NotFound(id))?;
        match self
            .write_unit(vec![Write::Delete { id, expect: None }])
            .await?
        {
            Outcome::Done(_) => Ok(()),
            other => Err(super::unit::refused(&other)),
        }
    }

    async fn board_layout(&self, id: ObjectId, cards: &[Card]) -> Result<Layout> {
        let board = self.board_get(id).await?.ok_or(Error::NotFound(id))?.board;
        Ok(board.layout(cards))
    }
}
