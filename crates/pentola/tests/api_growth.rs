//! API growth acceptance (ADR-0035, ADR-0063), `pentola`'s part: every enum that may
//! grow requires a wildcard arm in a `match` outside the crate.

use pentola::analysis::Connectivity;
use pentola::error::AnalysisError;

fn analysis_error(e: &AnalysisError) -> &'static str {
    match e {
        AnalysisError::Field(..) => "Field",
        AnalysisError::Tree(..) => "Tree",
        AnalysisError::TooLarge => "TooLarge",
        AnalysisError::Unlabelled(..) => "Unlabelled",
        AnalysisError::Unbounded => "Unbounded",
        _ => "later",
    }
}

fn connectivity(e: Connectivity) -> &'static str {
    match e {
        Connectivity::Six => "Six",
        Connectivity::TwentySix => "TwentySix",
        _ => "later",
    }
}

#[test]
fn every_pentola_enum_that_may_grow_is_matched_with_a_wildcard() {
    assert_eq!(analysis_error(&AnalysisError::TooLarge), "TooLarge");
    assert_eq!(connectivity(Connectivity::Six), "Six");
}
