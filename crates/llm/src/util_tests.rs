use pretty_assertions::assert_eq;

use super::*;

#[test]
fn same_parts_give_the_same_hash() {
    assert_eq!(stable_hash(&["a", "b"]), stable_hash(&["a", "b"]));
}

#[test]
fn moving_a_boundary_changes_the_hash() {
    assert!(stable_hash(&["ab", "c"]) != stable_hash(&["a", "bc"]));
}

#[test]
fn unit_interval_stays_in_zero_to_one() {
    assert!(unit_interval(0) >= 0.0);
    assert!(unit_interval(u64::MAX) < 1.0);
    for i in 0..1000u64 {
        let u = unit_interval(stable_hash(&[&i.to_string()]));
        assert!((0.0..1.0).contains(&u));
    }
}
