//! Which of two versions is the newer one, for what the audit's tools print: Python's `2.0rc1` and `1.0.post1`, Go's
//! `v1.9.3` and `v0.0.0-20210101…`, Cargo's `1.0.0-beta.2`.

/// A version as it compares: its numbers (without the zeros at their end), then a pre-release before the release and a
/// post-release after it, then what's left.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Order {
    numbers: Vec<u64>,
    stage: Stage,
    rest: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Stage {
    Before,
    Release,
    After,
}

const POST: &str = "post";

pub fn order(version: &str) -> Order {
    let version = version.trim().trim_start_matches(['v', 'V']);
    let end = version.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(version.len());
    let (numbers, rest) = version.split_at(end);
    let mut numbers: Vec<u64> =
        numbers.split('.').filter(|part| !part.is_empty()).map(|part| part.parse().unwrap_or(u64::MAX)).collect();
    while numbers.last() == Some(&0) {
        numbers.pop();
    }
    let stage = match rest {
        _ if rest.is_empty() || rest.starts_with('+') => Stage::Release,
        _ if rest.trim_start_matches(['.', '-', '_']).to_ascii_lowercase().starts_with(POST) => Stage::After,
        _ => Stage::Before,
    };
    Order { numbers, stage, rest: rest.to_string() }
}

/// Whether `version` is newer than `than`.
pub fn above(version: &str, than: &str) -> bool {
    order(version) > order(than)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_their_numbers_with_pre_releases_before_and_post_releases_after() {
        for (newer, older) in [
            ("2.10.0", "2.9.9"),
            ("v1.9.3", "v1.6.5"),
            ("1.0", "1.0rc1"),
            ("1.0.0", "1.0.0-beta.2"),
            ("1.0.post1", "1.0"),
            ("1.0.1", "1.0.post1"),
            ("v0.0.0-20220101000000-aaaaaaaaaaaa", "v0.0.0-20210101000000-bbbbbbbbbbbb"),
            ("v0.3.7", "v0.0.0-20210101000000-bbbbbbbbbbbb"),
        ] {
            assert!(above(newer, older) && !above(older, newer), "{newer} > {older}");
        }
        assert!(!above("1.0.0", "1.0") && !above("1.0", "1.0.0"), "the same version");
    }
}
