//! The phase's figures and its plot: what counts as in phase, the plate's words, where a line ends on the ruler and
//! how lines cross.

use super::super::phase_plot::{End, Ruler};
use super::*;

const RULER_CELLS: usize = 63;

fn ruler() -> Ruler {
    Ruler::of(RULER_CELLS).unwrap()
}

#[test]
fn the_same_answers_are_in_phase_out_of_those_both_gave() {
    use Rank::{Differs, Failed, Faster, Refused, Same, Slower, Status, Unsure};
    assert_eq!(in_phase(&[Status, Failed, Differs, Slower, Same, Same, Same]), (4, 6), "the lost one isn't counted");
    assert_eq!(in_phase(&[Same, Faster, Refused]), (2, 2), "nor one that refused who's asking");
    assert_eq!(in_phase(&[Same, Unsure]), (1, 2), "one not compared whole isn't said to be the same");
    assert_eq!(in_phase(&[]), (0, 0));
}

#[test]
fn the_plate_never_says_in_phase_when_something_differs_or_wasnt_compared() {
    use Rank::{Differs, Failed, Faster, Refused, Same, Slower, Status, Unsure};
    let over = |ranks: &[Rank]| Phase::of(ranks, false);
    for worst in [Status, Failed, Differs] {
        assert_eq!(over(&[Same, Slower, worst]), Some(Phase::Out), "{worst:?}");
        assert_eq!(Phase::of(&[Same, worst], true), Some(Phase::Out), "no answer to come changes that");
    }
    assert_eq!(over(&[Same, Slower]), Some(Phase::Drift));
    assert_eq!(over(&[Same, Faster]), Some(Phase::Drift));
    assert_eq!(over(&[Same, Unsure]), Some(Phase::Undecided));
    assert_eq!(over(&[Refused]), Some(Phase::Undecided));
    assert_eq!(over(&[Same, Refused]), Some(Phase::In));
    assert_eq!(over(&[]), None, "stopped before the first");
    assert_eq!(Phase::of(&[Same, Slower], true), Some(Phase::Measuring), "more may come");
}

#[test]
fn a_line_ends_a_step_further_for_each_doubling_and_in_an_arrow_past_eight_times() {
    let ruler = ruler();
    let bend = |ms| match ruler.end(ms) {
        End::Bend(at) => at,
        other => panic!("{ms:?} doesn't bend: {other:?}"),
    };
    let same = bend((20.0, 20.0));
    let step = bend((20.0, 40.0)) - same;
    assert_eq!((same, step), (RULER_CELLS / 2, 10));
    assert_eq!(same - bend((40.0, 20.0)), step, "slower here is to the left");
    assert_eq!(bend((10.0, 80.0)), same + 3 * step, "eight times is still on it");
    assert_eq!(ruler.end((480.0, 12.0)), End::OffLeft);
    assert_eq!(ruler.end((12.0, 480.0)), End::OffRight);
    assert_eq!(bend((0.0, 0.0)), same, "no time at all is no difference");
    assert_eq!(bend((0.1, 0.9)), same, "nor is less than a ms");
}

#[test]
fn a_ruler_too_narrow_to_read_isnt_drawn() {
    assert_eq!(Ruler::of(32), None);
    for cells in [33, 50, 81, 200] {
        let ruler = Ruler::of(cells).unwrap();
        assert!(ruler.cells() <= cells && ruler.cells() % 2 == 1, "{cells}: {}", ruler.cells());
    }
}
