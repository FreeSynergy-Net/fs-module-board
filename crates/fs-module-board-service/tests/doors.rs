//! The doors of the contract `board.capnp` (card B6-S2): every method asks the profile of the seat before the rules and the
//! store. Four senders per door: the owner, another person, a bot, a run under a profile.
//!
//! Pattern: Table-driven test over the real service on its socket, with a fake `Permits` for the store of profiles; a run is
//! served on its own door, as a host would.
#![cfg(unix)]
#![allow(dead_code)] // the shared fixtures hold more than this file uses

mod common;
mod door_support;
mod rights_support;

use door_support::{ALL, DOORS, Door, PROFILE, RULES, call, run, without};
use fs_interfaces::module::Actor;
use rights_support::{page, state, watch};

const CARDS: &str = "cards-in-columns@1.4.0";
/// The words of a profile whose budget is used up.
const BUDGET: &str = "budget";

fn refused_with(result: capnp::Result<()>, words: &str, who: &str) {
    let why = result.expect_err(who).to_string();
    assert!(why.contains(words), "{who}: {why}");
}

#[test]
fn another_person_and_a_bot_pass_no_door() {
    run(&[], async |world| {
        let owner = world.public(Actor::Person, common::owner()).await;
        let before = state(&owner).await;
        let other = world.public(Actor::Person, common::other()).await;
        let bot = world.public(Actor::Bot, common::owner()).await;
        for door in DOORS {
            // a bot without a run has the empty permit: the profile step refuses it, before the rules
            let why = call(&owner, &bot, world.id, door).await;
            refused_with(why, PROFILE, door.name());
            let theirs = call(&owner, &other, world.id, door).await;
            match door {
                // a list with nothing in it
                Door::List => assert!(theirs.is_ok()),
                Door::Create => refused_with(theirs, RULES, door.name()),
                _ => refused_with(theirs, "Not found", door.name()),
            }
        }
        let list = other.contract.list_request().send().promise.await.unwrap();
        assert_eq!(list.get().unwrap().get_boards().unwrap().len(), 0);
        assert_eq!(state(&owner).await, before, "nothing was written");
    });
}

#[test]
fn the_owner_passes_every_door() {
    run(&[], async |world| {
        let owner = world.public(Actor::Person, common::owner()).await;
        for door in DOORS {
            let done = call(&owner, &owner, world.id, door).await;
            assert!(done.is_ok(), "{}: {done:?}", door.name());
        }
    });
}

#[test]
fn a_run_needs_the_key_of_every_door_it_uses() {
    // one profile that lists every key, and for every key one that lists all the others
    let mut profiles = vec![("all".to_owned(), ALL.to_vec())];
    profiles.extend(ALL.iter().map(|key| ((*key).to_owned(), without(key))));
    run(&profiles, async |world| {
        let owner = world.public(Actor::Person, common::owner()).await;
        let before = state(&owner).await;
        for door in DOORS {
            for key in door.keys() {
                let seat = world.run_seat(key).await;
                let why = call(&owner, &seat, world.id, door).await;
                refused_with(why, PROFILE, &format!("{} without {key}", door.name()));
            }
            // with every key the profile lets it through; then the rules of the board decide: a run is a bot
            let seat = world.run_seat("all").await;
            let done = call(&owner, &seat, world.id, door).await;
            match door {
                Door::List | Door::Layout => assert!(done.is_ok(), "{done:?}"),
                _ => refused_with(done, RULES, door.name()),
            }
        }
        // the same at the form door: the profile lets the run through, the rule of the board refuses it
        let seat = world.run_seat("all").await;
        let args = [("board", "work"), ("column", "doing")];
        let why = common::invoke_why(&seat.form, "card.move", "a", &args).await;
        let refused = ("form-source-forbidden".to_owned(), "not-owner".to_owned());
        assert_eq!(why, Err(refused));
        assert_eq!(state(&owner).await, before, "nothing was written");
    });
}

#[test]
fn a_run_of_an_unknown_profile_or_of_another_person_passes_no_door() {
    run(&[("all".to_owned(), ALL.to_vec())], async |world| {
        let owner = world.public(Actor::Person, common::owner()).await;
        let before = state(&owner).await;
        let unknown = world.run_seat("ghost").await;
        let foreign = world.foreign_run_seat("all").await;
        for door in DOORS {
            let why = call(&owner, &unknown, world.id, door).await;
            refused_with(why, PROFILE, door.name());
            let why = call(&owner, &foreign, world.id, door).await;
            refused_with(why, "no known person", door.name());
        }
        assert_eq!(state(&owner).await, before, "nothing was written");
    });
}

#[test]
fn the_budget_of_a_run_is_one_for_the_contract_and_the_form() {
    // the watch key is listed too, so a refused watch is not a missing key
    let mut keys = ALL.to_vec();
    keys.push("change.watch");
    run(&[("two".to_owned(), keys)], async |world| {
        let seat = world.run_seat_of("two", 2).await;
        let cards = page(&seat, CARDS, "work").await.unwrap();
        assert_eq!(cards.len(), 3);
        // the run is a bot: references only, no field of a card
        for (_, paths) in cards {
            assert!(!paths.contains(&"title".to_owned()), "{paths:?}");
        }
        let list = seat.contract.list_request().send().promise.await;
        assert!(list.is_ok(), "the second step");
        let list = seat.contract.list_request().send().promise.await;
        refused_with(list.map(drop), BUDGET, "the third step");
        let cards = page(&seat, CARDS, "work").await;
        refused_with(cards.map(drop), BUDGET, "the page after it");
        // since fs-rpc of 0.6.0 a seat of a run watches nothing at all
        refused_with(watch(&seat, "work").await, "run-seat", "the watch after it");
    });
}
