//! SQL put together at run time, from pieces of this source code only.
//!
//! [`sql!`] works like `format!`, but every piece is named after the text
//! and must be a [`Piece`]: a fixed text, a number, or a text [`sql!`] made.
//! So the compiler makes sure that nothing from a request gets into a
//! query. Such values are bound: `$1` and `.bind(value)`.

use std::fmt::{self, Display};

use sqlx::{AssertSqlSafe, SqlSafeStr, SqlStr};

/// What a query may be put together from.
pub trait Piece: Display {}

impl Piece for &'static str {}
impl Piece for Sql {}
impl Piece for i16 {}
impl Piece for i32 {}
impl Piece for i64 {}

/// A text made by [`sql!`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sql(String);

impl Sql {
    /// Used by [`sql!`], which checks the pieces.
    pub fn of_pieces(text: String) -> Self {
        Self(text)
    }

    /// The pieces with a fixed text between them.
    pub fn join(pieces: impl IntoIterator<Item = Self>, between: &'static str) -> Self {
        let pieces: Vec<String> = pieces.into_iter().map(|piece| piece.0).collect();
        Self(pieces.join(between))
    }
}

impl Display for Sql {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl SqlSafeStr for Sql {
    fn into_sql_str(self) -> SqlStr {
        // Its pieces were checked by their types: see `Piece`.
        AssertSqlSafe(self.0).into_sql_str()
    }
}

/// Lets only a [`Piece`] through.
pub fn piece<P: Piece>(piece: &P) -> &P {
    piece
}

/// `sql!("SELECT {COLUMNS} FROM domain WHERE {filter}", COLUMNS, filter)`,
/// or `name = value` for a piece that is no plain name.
///
/// `concat!` stops `format!` from taking a name in the text that is not
/// listed behind it, which would get past the check.
macro_rules! sql {
    ($text:literal $(, $name:ident $(= $value:expr)?)* $(,)?) => {
        $crate::sql::Sql::of_pieces(format!(
            concat!($text),
            $($name = $crate::sql::sql!(@piece $name $($value)?)),*
        ))
    };
    (@piece $name:ident) => { $crate::sql::piece(&$name) };
    (@piece $name:ident $value:expr) => { $crate::sql::piece(&$value) };
}
pub(crate) use sql;

#[cfg(test)]
mod tests {
    use super::*;

    const COLUMNS: &str = "id, name";

    #[test]
    fn puts_fixed_texts_numbers_and_its_own_texts_together() {
        let filter = sql!("active = {on} AND name <> ''", on = 1_i32);
        let text = sql!(
            "SELECT {COLUMNS} FROM t WHERE {filter} AND a = '{{}}' AND {filter}",
            COLUMNS,
            filter
        );
        assert_eq!(
            text.to_string(),
            "SELECT id, name FROM t WHERE active = 1 AND name <> '' AND a = '{}' AND active = 1 AND name <> ''"
        );
        assert_eq!(
            text.clone().into_sql_str().as_str(),
            text.to_string().as_str()
        );
    }

    #[test]
    fn joins_with_a_fixed_text() {
        let set = |column: &'static str| sql!("{column} = EXCLUDED.{column}", column);
        assert_eq!(
            Sql::join(["a", "b"].map(set), ", ").to_string(),
            "a = EXCLUDED.a, b = EXCLUDED.b"
        );
    }
}
