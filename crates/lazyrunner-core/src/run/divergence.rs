//! How far the checkout has drifted from the main line: commits behind and ahead of it, and HEAD - read as one
//! number, `1.048596`: behind before the point, then two digits of ahead and four of HEAD.

use std::path::Path;

use crate::run::tools;

/// The main line, in the order it's looked for.
const BASES: [&str; 3] = ["main", "master", "trunk"];
const ORIGIN_HEAD: &str = "refs/remotes/origin/HEAD";
/// The digits after the point: ahead's, then HEAD's.
const AHEAD_MOST: usize = 99;
const HEAD_DIGITS: u32 = 10_000;
const HEAD_HEX: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Divergence {
    /// The main line it's measured from ("origin/main", "main").
    pub base: String,
    pub behind: usize,
    pub ahead: usize,
    /// HEAD's short hash.
    pub head: String,
}

impl Divergence {
    /// The reading: `behind.AAHHHH`.
    pub fn reading(&self) -> String {
        let head = self.head.get(..HEAD_HEX).and_then(|hex| u32::from_str_radix(hex, 16).ok()).unwrap_or_default();
        format!("{}.{:02}{:04}", self.behind, self.ahead.min(AHEAD_MOST), head % HEAD_DIGITS)
    }
}

/// The checkout at `root` against its main line; `None` outside git or with no main line to measure from.
pub fn measure(root: &Path) -> Option<Divergence> {
    let verified = |base: &&&str| tools::git(root, &["rev-parse", "--verify", "--quiet", base]).is_some();
    let local = || BASES.iter().find(verified).map(|base| base.to_string());
    let base = tools::git(root, &["symbolic-ref", "--short", ORIGIN_HEAD]).or_else(local)?;
    let counts = tools::git(root, &["rev-list", "--left-right", "--count", &format!("{base}...HEAD")])?;
    let mut counts = counts.split_whitespace().filter_map(|count| count.parse().ok());
    let (behind, ahead) = (counts.next()?, counts.next()?);
    let head = tools::git(root, &["rev-parse", "--short=7", "HEAD"])?;
    Some(Divergence { base, behind, ahead, head })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reading_is_behind_then_ahead_then_head() {
        let at = |behind, ahead, head: &str| Divergence { base: "main".into(), behind, ahead, head: head.into() };
        assert_eq!(at(1, 4, "2180abc").reading(), "1.048576", "0x2180 = 8576");
        assert_eq!(at(0, 0, "0000000").reading(), "0.000000", "on the main line");
        assert_eq!(at(12, 340, "ffff123").reading(), "12.995535", "ahead past 99 holds at 99; 0xffff = 65535");
    }

    #[test]
    fn a_branch_is_measured_against_main() {
        let temp = crate::testing::TempDir::new("divergence");
        let root = temp.path();
        let git = |args: &[&str]| {
            let mut all = vec!["-c", "user.name=t", "-c", "user.email=t@example.com", "-c", "commit.gpgsign=false"];
            all.extend_from_slice(args);
            tools::git(root, &all)
        };
        if git(&["init", "-q", "-b", "main"]).is_none() {
            return; // no git here
        }
        assert_eq!(measure(root), None, "no commits yet");
        let commit = |message: &str| git(&["commit", "-q", "--allow-empty", "-m", message]).unwrap();
        commit("one");
        git(&["checkout", "-q", "-b", "feature"]).unwrap();
        commit("two");
        commit("three");
        git(&["checkout", "-q", "main"]).unwrap();
        commit("four");
        git(&["checkout", "-q", "feature"]).unwrap();
        let measured = measure(root).unwrap();
        assert_eq!((measured.base.as_str(), measured.behind, measured.ahead), ("main", 1, 2));
        assert!(measured.reading().starts_with("1.02"), "{}", measured.reading());
    }
}
