use super::top_bar::counter;

#[test]
fn the_counter_reads_bar_beat_and_step_from_one() {
    assert_eq!(
        (counter(0.0, 4), counter(3.99, 4), counter(4.0, 4), counter(65.5, 4)),
        ("1.1.1".into(), "1.4.4".into(), "2.1.1".into(), "17.2.3".into())
    );
    // bars of three: beat 4 is the second bar's first
    assert_eq!((counter(2.5, 3), counter(3.0, 3), counter(65.5, 3)), ("1.3.3".into(), "2.1.1".into(), "22.3.3".into()));
}
