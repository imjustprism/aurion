//! The rules every name of a theme or a profile keeps, so it fits a select and cannot pass for
//! another.
//!
//! A name is trimmed, 1 to [`MAX_NAME_CHARS`] characters, and only plain ASCII letters,
//! digits, spaces and punctuation: no lookalike letters, no invisible or combining marks.

/// The most characters a name may have, so it fits a select.
pub(crate) const MAX_NAME_CHARS: usize = 32;

/// Why a name was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum NameError {
    /// The name is empty once spaces around it are trimmed.
    #[error("the name is empty")]
    Empty,
    /// The name has more than [`MAX_NAME_CHARS`] characters.
    #[error("the name is longer than {MAX_NAME_CHARS} characters")]
    Long,
    /// The name holds a character other than an ASCII letter, digit, space or punctuation.
    #[error("the name holds the character {}", .0.escape_unicode())]
    Character(char),
}

/// Returns `name` trimmed when it keeps the rules.
///
/// # Errors
///
/// [`NameError::Empty`], [`NameError::Long`] or [`NameError::Character`].
pub(crate) fn checked(name: &str) -> Result<&str, NameError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(NameError::Empty);
    }
    if name.chars().nth(MAX_NAME_CHARS).is_some() {
        return Err(NameError::Long);
    }
    let fit = |c: char| c.is_ascii_alphanumeric() || c == ' ' || c.is_ascii_punctuation();
    name.chars()
        .find(|c| !fit(*c))
        .map_or(Ok(name), |c| Err(NameError::Character(c)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Checks names: trimmed, and refused when empty, too long, or holding a newline, an
    /// invisible zero-width space, a Cyrillic lookalike or a combining mark.
    ///
    /// # Panics
    ///
    /// When the check fails.
    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(checked("  Dusk "), Ok("Dusk"));
        assert_eq!(checked("Late, night (2)"), Ok("Late, night (2)"));
        assert_eq!(checked("   "), Err(NameError::Empty));
        assert_eq!(checked(&"a".repeat(33)), Err(NameError::Long));
        assert_eq!(checked(&"a".repeat(32)).map(str::len), Ok(32));
        assert_eq!(checked("Two\nlines"), Err(NameError::Character('\n')));
        assert_eq!(
            checked("Zero\u{200B}width"),
            Err(NameError::Character('\u{200B}'))
        );
        assert_eq!(
            checked("D\u{0430}rk"),
            Err(NameError::Character('\u{0430}'))
        );
        assert_eq!(
            checked("Da\u{0301}rk"),
            Err(NameError::Character('\u{0301}'))
        );
    }
}
