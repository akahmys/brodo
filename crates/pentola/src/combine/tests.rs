use super::*;

/// Two tables, theirs joined, and the groups of the second's.
type Case =
    (&'static [&'static str], &'static [&'static str], &'static [&'static str], &'static [u32]);

/// Two sets' groups joined, as `Solid` promises: the first's as they are, a name both hold
/// one group, group 0 theirs both, and an empty table group 0 alone.
#[test]
fn a_name_both_hold_is_one_group() {
    let table = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let cases: [Case; 4] = [
        (&["", "a", "b"], &["", "c", "a"], &["", "a", "b", "c"], &[0, 3, 1]),
        (&["", "a"], &[], &["", "a"], &[0]),
        (&[], &["", "a", "b"], &["", "a", "b"], &[0, 1, 2]),
        (&[], &[], &[""], &[0]),
    ];
    for (first, second, names, groups) in cases {
        let (got, ids) = joined(&table(first), &table(second)).unwrap();
        assert_eq!((got, ids), (table(names), groups.to_vec()), "{first:?} {second:?}");
    }
}
