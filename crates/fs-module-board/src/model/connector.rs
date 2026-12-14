//! The connector of a board: an arrow from one card to another, with a label and a style by name.
//!
//! Pattern: Value object (parse, don't validate) — a connector is ONE field of the board (`Board::connectors`, its id to the
//! connector), so two people who change different connectors merge connector by connector, whatever the placement kind is. It
//! names two cards by their ids and never copies them. The style is a NAME of the style layer ([`StyleName`]), never a colour or a
//! raw string; how the arrow runs (anchors, route) is the drawing of the canvas, not the board's. A connector whose card is gone
//! is not deleted: it reads as dangling (`Board::connectors_seen`); only `board.connector.remove` deletes.

use std::fmt;

use serde::{Deserialize, Serialize};

/// The longest identity of a connector, in bytes.
const ID_MAX: usize = 128;
/// The longest label, in bytes.
const LABEL_MAX: usize = 200;
/// The longest style name, in bytes.
const STYLE_MAX: usize = 64;
/// The style a connector gets when none is named (a default as data of the style layer, not a colour).
pub const DEFAULT_STYLE: &str = "connector.default";

/// Why a command on connectors says no. Each text names what is wrong; nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConnectorRefusal {
    /// The text is no connector identity.
    #[error("{0:?} is no connector id (1 to 128 characters, no space or control character)")]
    BadId(String),
    /// The text is no style name.
    #[error(
        "{0:?} is no style name (a name like `connector.dashed`, letters, digits, dots and dashes; no colour)"
    )]
    BadStyle(String),
    /// The text is no label.
    #[error("{0:?} is no label (at most 200 characters, no control character)")]
    BadLabel(String),
    /// A card id is empty.
    #[error("a connector needs two cards")]
    NoCard,
    /// A connector with this identity exists.
    #[error("the connector \"{0}\" exists already")]
    Taken(ConnectorId),
    /// No connector with this identity.
    #[error("no connector \"{0}\"")]
    Unknown(ConnectorId),
}

/// The identity of a connector on its board.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ConnectorId(String);

impl ConnectorId {
    /// The identity written in `text`: 1 to 128 bytes, no space or control character inside.
    ///
    /// # Errors
    /// The text is not an identity.
    pub fn parse(text: &str) -> Result<Self, ConnectorRefusal> {
        let ok = !text.is_empty()
            && text.len() <= ID_MAX
            && !text.chars().any(|c| c.is_control() || c.is_whitespace());
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(ConnectorRefusal::BadId(text.to_owned()))
        }
    }

    /// The text of the identity.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for ConnectorId {
    type Error = ConnectorRefusal;

    fn try_from(text: String) -> Result<Self, ConnectorRefusal> {
        Self::parse(&text)
    }
}

impl From<ConnectorId> for String {
    fn from(value: ConnectorId) -> Self {
        value.0
    }
}

impl fmt::Display for ConnectorId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The name of a style of the style layer (never a colour, never a drawing).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct StyleName(String);

impl StyleName {
    /// The style named in `text`: lower case letters, digits, dots and dashes, starting with a letter, at most 64 bytes.
    ///
    /// # Errors
    /// The text is not a style name.
    pub fn parse(text: &str) -> Result<Self, ConnectorRefusal> {
        let ok = text.len() <= STYLE_MAX
            && text.chars().next().is_some_and(|c| c.is_ascii_lowercase())
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-');
        if ok {
            Ok(Self(text.to_owned()))
        } else {
            Err(ConnectorRefusal::BadStyle(text.to_owned()))
        }
    }

    /// The default style name.
    pub fn standard() -> Self {
        Self(DEFAULT_STYLE.to_owned())
    }

    /// The text of the name.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for StyleName {
    type Error = ConnectorRefusal;

    fn try_from(text: String) -> Result<Self, ConnectorRefusal> {
        Self::parse(&text)
    }
}

impl From<StyleName> for String {
    fn from(value: StyleName) -> Self {
        value.0
    }
}

/// An arrow between two cards.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connector {
    /// The card the arrow starts at.
    pub from: String,
    /// The card the arrow ends at.
    pub to: String,
    /// What the arrow says; may be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The style of the arrow, by name.
    pub style: StyleName,
}

impl Connector {
    /// A connector between two cards.
    ///
    /// # Errors
    /// A card id is empty, or the label is too long or has a control character.
    pub fn new(
        from: &str,
        to: &str,
        label: &str,
        style: StyleName,
    ) -> Result<Self, ConnectorRefusal> {
        if from.is_empty() || to.is_empty() {
            return Err(ConnectorRefusal::NoCard);
        }
        let label = label.trim();
        if label.len() > LABEL_MAX || label.chars().any(char::is_control) {
            return Err(ConnectorRefusal::BadLabel(label.to_owned()));
        }
        Ok(Self {
            from: from.to_owned(),
            to: to.to_owned(),
            label: label.to_owned(),
            style,
        })
    }
}

/// One end of a connector as an asker reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// A card the asker sees.
    Card(String),
    /// A card on the board that the asker may not see: no id is given.
    Hidden,
    /// A card that is no longer on the board, and the asker knew it (it saw the card before): the connector dangles.
    Gone(String),
    /// A card that is no longer on the board (or that the asker has no way to place), and the asker has no proof it ever saw
    /// it: the connector dangles, and no id is given, because the id of a card the asker never saw is not the asker's to know.
    Vanished,
}

impl End {
    /// The id of the card, if the asker may know it.
    pub fn id(&self) -> Option<&str> {
        match self {
            Self::Card(id) | Self::Gone(id) => Some(id),
            Self::Hidden | Self::Vanished => None,
        }
    }

    /// Whether the card is no longer on the board.
    pub fn is_gone(&self) -> bool {
        matches!(self, Self::Gone(_) | Self::Vanished)
    }
}

/// A connector as one asker reads it: derived at read time, never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectorView {
    /// The identity.
    pub id: ConnectorId,
    /// The start.
    pub from: End,
    /// The end.
    pub to: End,
    /// What the arrow says.
    pub label: String,
    /// The style by name.
    pub style: StyleName,
}

impl ConnectorView {
    /// Whether an end is no longer on the board.
    pub fn dangling(&self) -> bool {
        self.from.is_gone() || self.to.is_gone()
    }
}
