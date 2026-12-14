//! `lane.add`, `lane.rename`, `lane.move` and `lane.remove`: one change of the lanes of one board.
//!
//! Pattern: Command + Tell, don't ask — each command tells the board what is wanted and gets yes or the reason (what is missing);
//! the rules stand in the lane object of the model crate (`Board::add_lane` and the others), never here. Written with the
//! revision that was read (as the column commands). The name is one checked text until the text objects exist.

use std::collections::BTreeMap;

use async_trait::async_trait;
use fs_module_board::BoardRepo;
use fs_module_board::model::{Board, LaneName, LaneRef, LaneRefusal, Neighbour};

use crate::args::{Pairs, take, take_neighbour, text_args};
use crate::commands::{AT_BOARD, Asker, BoardCommand, Ran};
use crate::commands_column::edit;
use crate::errors::{Failure, REJECTED, boxed};

/// A refusal of the board as the answer of the command: what is wrong or missing, nothing changed.
#[allow(clippy::unnecessary_box_returns)] // `Failure` is the boxed problem every command of the door returns
fn refused(why: &LaneRefusal) -> Failure {
    boxed(REJECTED, why.to_string(), 422)
}

fn lane_ref(text: &str) -> Result<LaneRef, Failure> {
    LaneRef::parse(text).map_err(|e| refused(&e))
}

fn lane_name(text: &str) -> Result<LaneName, Failure> {
    LaneName::parse(text).map_err(|e| refused(&e))
}

/// `after` or `before` as the neighbour; none given = none; both given is refused.
fn neighbour(got: &mut BTreeMap<String, String>) -> Result<Option<Neighbour>, Failure> {
    let after = take_neighbour(got, "after")
        .map(|t| lane_ref(&t))
        .transpose()?;
    let before = take_neighbour(got, "before")
        .map(|t| lane_ref(&t))
        .transpose()?;
    match (after, before) {
        (Some(a), None) => Ok(Some(Neighbour::After(a))),
        (None, Some(b)) => Ok(Some(Neighbour::Before(b))),
        (None, None) => Ok(None),
        (Some(_), Some(_)) => Err(refused(&LaneRefusal::NeedsNeighbour)),
    }
}

/// `lane.add`: a manual lane `id` with the name `name` on the board `record`, at the end, or `after` / `before` a lane.
pub(crate) struct AddLane;

#[async_trait(?Send)]
impl BoardCommand for AddLane {
    fn id(&self) -> &'static str {
        "lane.add"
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
        let mut got = text_args(args, &["id", "name", "after", "before"])?;
        let id = lane_ref(&take(&mut got, "id")?)?;
        let name = lane_name(&take(&mut got, "name")?)?;
        let at = neighbour(&mut got)?;
        let change = |board: &mut Board| {
            board
                .add_lane(id, name, at.as_ref())
                .map_err(|e| refused(&e))
        };
        edit(asker.underway, repo, record, expect, "lane-added", change).await
    }
}

/// `lane.rename`: the lane `lane` of the board `record` gets the name `name`; its identity and its cards stay.
pub(crate) struct RenameLane;

#[async_trait(?Send)]
impl BoardCommand for RenameLane {
    fn id(&self) -> &'static str {
        "lane.rename"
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
        let mut got = text_args(args, &["lane", "name"])?;
        let lane = lane_ref(&take(&mut got, "lane")?)?;
        let name = lane_name(&take(&mut got, "name")?)?;
        let change = |board: &mut Board| board.rename_lane(&lane, name).map_err(|e| refused(&e));
        edit(asker.underway, repo, record, expect, "lane-renamed", change).await
    }
}

/// `lane.move`: the lane `lane` goes `after` or `before` another lane (never by a number); its identity stays.
pub(crate) struct MoveLane;

#[async_trait(?Send)]
impl BoardCommand for MoveLane {
    fn id(&self) -> &'static str {
        "lane.move"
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
        let mut got = text_args(args, &["lane", "after", "before"])?;
        let lane = lane_ref(&take(&mut got, "lane")?)?;
        let to = neighbour(&mut got)?.ok_or_else(|| refused(&LaneRefusal::NeedsNeighbour))?;
        let change = |board: &mut Board| board.move_lane(&lane, &to).map_err(|e| refused(&e));
        edit(asker.underway, repo, record, expect, "lane-moved", change).await
    }
}

/// `lane.remove`: the lane `lane` goes; the cards it holds move to `target`. A lane with cards and no `target` is refused.
pub(crate) struct RemoveLane;

#[async_trait(?Send)]
impl BoardCommand for RemoveLane {
    fn id(&self) -> &'static str {
        "lane.remove"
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
        let mut got = text_args(args, &["lane", "target"])?;
        let lane = lane_ref(&take(&mut got, "lane")?)?;
        let target = take_neighbour(&mut got, "target")
            .map(|t| lane_ref(&t))
            .transpose()?;
        let change = |board: &mut Board| {
            board
                .remove_lane(&lane, target.as_ref())
                .map_err(|e| refused(&e))
        };
        edit(asker.underway, repo, record, expect, "lane-removed", change).await
    }
}
