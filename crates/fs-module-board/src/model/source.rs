//! Which objects are on a board.
//!
//! Pattern: Value object — the stored form of `Source { kind, filter, by }` of the contract `board.capnp`. The filter has the
//! shape of the `where` condition of the object model (kind, arguments, parts); this crate stores it and never evaluates it.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The objects of one kind on a board, and which of their fields picks the column.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// One kind of object.
    pub kind: String,
    /// Which objects of the kind; none = every one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter: Option<Filter>,
    /// The ONE field of the kind whose value picks the column.
    pub by: String,
}

/// A condition as data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Filter {
    /// The key of the condition.
    pub kind: String,
    /// Arguments of a leaf: field name to value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub args: BTreeMap<String, String>,
    /// The parts of a combinator.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Filter>,
}
