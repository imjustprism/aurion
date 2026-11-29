//! Whether an item in a list is the chosen one, so views never take a bare `bool` for it.

/// Whether an item is the chosen one in its list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Selection {
    /// The chosen item.
    Selected,
    /// Any other item.
    Unselected,
}

impl Selection {
    /// Returns [`Selection::Selected`] when `item` is the `chosen` one.
    pub(crate) fn of<T: PartialEq>(item: &T, chosen: &T) -> Self {
        if item == chosen {
            Self::Selected
        } else {
            Self::Unselected
        }
    }

    /// Returns whether this is the chosen item.
    pub(crate) const fn is_selected(self) -> bool {
        match self {
            Self::Selected => true,
            Self::Unselected => false,
        }
    }
}
