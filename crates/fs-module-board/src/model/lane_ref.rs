//! The two checked words of a lane: its identity and its name.
//!
//! Pattern: Value object (parse, don't validate) — a text becomes a [`LaneRef`] or a [`LaneName`] ONCE, at the edge (an
//! argument, a stored board); everything inside holds the checked type. Text objects (all languages inside) are not built
//! yet: until they are, the name is one checked text.

use serde::{Deserialize, Serialize};

use super::LaneRefusal;

/// The longest identity of a lane, in bytes.
const REF_MAX: usize = 128;
/// The longest name of a lane, in bytes.
const NAME_MAX: usize = 200;

/// The identity of a lane on its board. Stays the same when the lane is renamed or moved.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LaneRef(String);

impl LaneRef {
    /// The identity written in `text`: 1 to 128 bytes, no space or control character inside, nothing around it.
    ///
    /// # Errors
    /// The text is not an identity.
    pub fn parse(text: &str) -> Result<Self, LaneRefusal> {
        let ok = !text.is_empty()
            && text.len() <= REF_MAX
            && !text.chars().any(|c| c.is_control() || c.is_whitespace());
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(LaneRefusal::BadRef(text.to_owned()))
        }
    }

    /// The identity of the lane a stored axis (`Board::lanes`) makes for the value `id`: derived, so never refused.
    pub(super) fn projected(axis: &str, id: &str) -> Self {
        Self(format!("{axis}:{id}"))
    }

    /// The text of the identity.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for LaneRef {
    type Error = LaneRefusal;

    fn try_from(text: String) -> Result<Self, LaneRefusal> {
        Self::parse(&text)
    }
}

impl From<LaneRef> for String {
    fn from(value: LaneRef) -> Self {
        value.0
    }
}

impl std::fmt::Display for LaneRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// The name of a lane as shown.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LaneName(String);

impl LaneName {
    /// The name written in `text`: trimmed, 1 to 200 bytes, no control character.
    ///
    /// # Errors
    /// The text is not a name.
    pub fn parse(text: &str) -> Result<Self, LaneRefusal> {
        let name = text.trim();
        let ok = !name.is_empty() && name.len() <= NAME_MAX && !name.chars().any(char::is_control);
        if ok {
            Ok(Self(name.to_owned()))
        } else {
            Err(LaneRefusal::BadName(text.to_owned()))
        }
    }

    /// The name of a lane that stands for a stored value: the value itself, as before.
    pub(super) fn shown(value: &str) -> Self {
        Self(value.to_owned())
    }

    /// The text of the name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for LaneName {
    type Error = LaneRefusal;

    fn try_from(text: String) -> Result<Self, LaneRefusal> {
        Self::parse(&text)
    }
}

impl From<LaneName> for String {
    fn from(value: LaneName) -> Self {
        value.0
    }
}
