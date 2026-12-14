//! Points and extents as exact decimals.
//!
//! Pattern: Value Object - a coordinate is a `Decimal` (never a float); an extent is checked to be above zero where it is made.
//! Local dev copy of the one shared geometry (`Point`, `Extent` of fs-module-drawing, b03a095): it is deleted when c3 moves them
//! into fs-types, so no third geometry type is made.

// moves to fs-types (c3, post-0.7.0): copy of fs-drawing-module geometry.rs

use std::fmt;

use fs_types::Decimal;

/// Why a coordinate or an extent is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum GeometryProblem {
    /// The text is no exact decimal number.
    #[error("{0:?} is not a number")]
    NotANumber(String),
    /// A width or a height is zero or below.
    #[error("the width and the height must be above zero")]
    ExtentNotPositive,
}

fn number(text: &str) -> Result<Decimal, GeometryProblem> {
    Decimal::parse(text.trim()).map_err(|_| GeometryProblem::NotANumber(text.to_owned()))
}

/// A place on the canvas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Point {
    x: Decimal,
    y: Decimal,
}

impl Point {
    /// A point from two numbers as text (exact, any sign).
    ///
    /// # Errors
    /// [`GeometryProblem::NotANumber`].
    pub fn read(x: &str, y: &str) -> Result<Self, GeometryProblem> {
        Ok(Self {
            x: number(x)?,
            y: number(y)?,
        })
    }

    /// The horizontal place.
    #[must_use]
    pub fn x(&self) -> &Decimal {
        &self.x
    }

    /// The vertical place.
    #[must_use]
    pub fn y(&self) -> &Decimal {
        &self.y
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{},{}", self.x, self.y)
    }
}

/// A width and a height, both above zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extent {
    width: Decimal,
    height: Decimal,
}

impl Extent {
    /// An extent from two numbers as text.
    ///
    /// # Errors
    /// [`GeometryProblem::NotANumber`], or [`GeometryProblem::ExtentNotPositive`] when one is zero or negative.
    pub fn read(width: &str, height: &str) -> Result<Self, GeometryProblem> {
        let (width, height) = (number(width)?, number(height)?);
        if width.is_zero() || width.is_negative() || height.is_zero() || height.is_negative() {
            return Err(GeometryProblem::ExtentNotPositive);
        }
        Ok(Self { width, height })
    }

    /// The width.
    #[must_use]
    pub fn width(&self) -> &Decimal {
        &self.width
    }

    /// The height.
    #[must_use]
    pub fn height(&self) -> &Decimal {
        &self.height
    }
}

impl fmt::Display for Extent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}
