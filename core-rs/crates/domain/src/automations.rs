//! Automatic email series: mails that go out one after another to everyone
//! who joins a group or gets a tag.
//!
//! The steps are one list. Each has a time to wait and says who gets its
//! mail; for the others the series goes on with the next step at once. Two
//! steps in a row for "opened" and "not opened" make a branch.

/// `email_tasks.add_type` of a mail in a series.
pub const SERIES_MAIL: i32 = 2;

pub const MAX_STEPS: usize = 50;

/// One year.
pub const MAX_WAIT_MINUTES: i64 = 366 * 24 * 60;

pub const MAX_NAME: usize = 100;

/// What starts a series for a contact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    Joined,
    Tagged,
}

impl Start {
    pub const NAMES: &[&str] = &["joined", "tagged"];

    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "joined" => Some(Self::Joined),
            "tagged" => Some(Self::Tagged),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Joined => "joined",
            Self::Tagged => "tagged",
        }
    }
}

/// Who gets the mail of a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlyIf {
    Everyone,
    /// They opened (or did not) the mail of an earlier step, having got it.
    Opened(bool),
    Clicked(bool),
    /// They have a tag, or do not.
    Tagged(bool),
}

impl OnlyIf {
    pub const NAMES: &[&str] = &[
        "everyone",
        "opened",
        "not_opened",
        "clicked",
        "not_clicked",
        "tagged",
        "not_tagged",
    ];

    /// Unknown names give nobody a mail they should not get.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "everyone" => Self::Everyone,
            "opened" => Self::Opened(true),
            "not_opened" => Self::Opened(false),
            "clicked" => Self::Clicked(true),
            "not_clicked" => Self::Clicked(false),
            "tagged" => Self::Tagged(true),
            "not_tagged" => Self::Tagged(false),
            _ => return None,
        })
    }

    /// Whether it asks about the mail of an earlier step.
    pub fn about_mail(self) -> bool {
        matches!(self, Self::Opened(_) | Self::Clicked(_))
    }

    pub fn about_tag(self) -> bool {
        matches!(self, Self::Tagged(_))
    }
}

/// Where people go whose last step was taken out of a series: the nearest
/// step before it that stays, `None` for the start. `old` holds the steps in
/// order.
pub fn step_before(old: &[i32], kept: &[i32], removed: i32) -> Option<i32> {
    old.iter()
        .take_while(|id| **id != removed)
        .filter(|id| kept.contains(id))
        .last()
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for name in Start::NAMES {
            assert_eq!(Start::parse(name).map(Start::name), Some(*name));
        }
        for name in OnlyIf::NAMES {
            let only_if = OnlyIf::parse(name).expect("known");
            assert_eq!(
                only_if.about_mail(),
                name.contains("open") || name.contains("click")
            );
            assert_eq!(only_if.about_tag(), name.contains("tag"));
        }
        assert_eq!(OnlyIf::parse("nobody"), None);
    }

    #[test]
    fn people_of_a_removed_step_keep_their_place() {
        assert_eq!(step_before(&[1, 2, 3, 4], &[1, 4], 3), Some(1));
        assert_eq!(step_before(&[1, 2, 3], &[2, 3], 1), None);
    }
}
