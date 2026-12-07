use super::*;

#[test]
fn auc_of_a_binary_verdict() {
    // Perfect: every accepted answer is right, every rejected one wrong.
    assert_eq!(auc(&[(true, true), (false, false)]), Some(1.0));
    // No signal: the verdict is the same for right and wrong answers.
    assert_eq!(auc(&[(true, true), (true, false)]), Some(0.5));
    // One class only: undefined.
    assert_eq!(auc(&[(true, true), (false, true)]), None);
    // 2 right (1 accepted), 1 wrong (rejected): (1 + 0.5) / 2.
    assert_eq!(
        auc(&[(true, true), (false, true), (false, false)]),
        Some(0.75)
    );
}
