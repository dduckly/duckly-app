//! What changed between two versions of a lazy list's lines, so the list is told about
//! only that part and keeps its scroll position everywhere else. Pure.

use std::ops::Range;

/// The lines of `old` to replace, and how many lines of `new` take their place; `None`
/// when nothing changed. Lines both versions start or end with are left alone.
pub fn changed<T: PartialEq>(old: &[T], new: &[T]) -> Option<(Range<usize>, usize)> {
    if old == new {
        return None;
    }
    let prefix = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let room = old.len().min(new.len()).saturating_sub(prefix);
    let suffix = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    let end = old.len().saturating_sub(suffix);
    let count = new.len().saturating_sub(prefix).saturating_sub(suffix);
    Some((prefix..end, count))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_lines_change_nothing() {
        assert_eq!(changed(&[1, 2, 3], &[1, 2, 3]), None);
    }

    #[test]
    fn lines_added_at_the_end_are_inserted_there() {
        assert_eq!(changed(&[1, 2], &[1, 2, 3, 4]), Some((2..2, 2)));
    }

    #[test]
    fn lines_added_in_the_middle_keep_both_ends() {
        assert_eq!(changed(&[1, 2, 9], &[1, 2, 3, 4, 9]), Some((2..2, 2)));
    }

    #[test]
    fn a_replaced_line_is_replaced_alone() {
        assert_eq!(changed(&[1, 2, 3], &[1, 5, 3]), Some((1..2, 1)));
    }

    #[test]
    fn removed_lines_are_removed() {
        assert_eq!(changed(&[1, 2, 3, 4], &[1, 4]), Some((1..3, 0)));
    }

    #[test]
    fn repeated_lines_are_not_counted_twice() {
        assert_eq!(changed(&[1, 1], &[1, 1, 1]), Some((2..2, 1)));
        assert_eq!(changed(&[], &[1]), Some((0..0, 1)));
        assert_eq!(changed(&[1], &[]), Some((0..1, 0)));
    }
}
