use super::stations::is_over;

#[test]
fn two_in_three_is_not_over_two_in_three() {
    assert!(!is_over(0, 0));
    assert!(!is_over(2, 3));
    assert!(is_over(67, 100));
}
