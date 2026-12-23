//! Where a floating plugin surface sits on its output: the nine positions the
//! 3×3 placement picker in Studio edits.

/// A corner, edge or the centre of the output.
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq)]
pub enum Position {
    TopLeft,
    TopCenter,
    TopRight,
    MiddleLeft,
    Center,
    MiddleRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

impl Position {
    pub const ALL: [Position; 9] = [Position::TopLeft, Position::TopCenter, Position::TopRight, Position::MiddleLeft, Position::Center, Position::MiddleRight, Position::BottomLeft, Position::BottomCenter, Position::BottomRight];

    pub fn id(self) -> &'static str {
        match self {
            Position::TopLeft => "top-left",
            Position::TopCenter => "top-center",
            Position::TopRight => "top-right",
            Position::MiddleLeft => "middle-left",
            Position::Center => "center",
            Position::MiddleRight => "middle-right",
            Position::BottomLeft => "bottom-left",
            Position::BottomCenter => "bottom-center",
            Position::BottomRight => "bottom-right",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Whether the stack hugs the left edge (its bubbles read left to right).
    pub fn left(self) -> bool {
        matches!(self, Position::TopLeft | Position::MiddleLeft | Position::BottomLeft)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_position_round_trips() {
        for position in Position::ALL {
            assert_eq!(Position::from_id(position.id()), Some(position));
        }
        assert_eq!(Position::from_id("nowhere"), None);
    }
}
