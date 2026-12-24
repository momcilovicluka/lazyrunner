//! How bad a CVSS v3 vector is (`CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:N/A:N`): RustSec's advisories say their
//! severity as one, and `cargo audit` words it by the specification's own formula - so does this. A v4 vector's score
//! comes from a long table, not a formula: that one stays unknown.

use super::audit::Severity;

const VERSIONS: [&str; 2] = ["CVSS:3.0", "CVSS:3.1"];
const IMPACT: [(&str, f64); 3] = [("H", 0.56), ("L", 0.22), ("N", 0.0)];
const VECTOR: [(&str, f64); 4] = [("N", 0.85), ("A", 0.62), ("L", 0.55), ("P", 0.2)];
const COMPLEXITY: [(&str, f64); 2] = [("L", 0.77), ("H", 0.44)];
const PRIVILEGES: [(&str, f64); 3] = [("N", 0.85), ("L", 0.62), ("H", 0.27)];
/// What the privileges needed weigh when the attack reaches past the vulnerable part (`S:C`).
const PRIVILEGES_CHANGED: [(&str, f64); 3] = [("N", 0.85), ("L", 0.68), ("H", 0.5)];
const INTERACTION: [(&str, f64); 2] = [("N", 0.85), ("R", 0.62)];

/// The specification's word for the vector's base score; none for one it can't read.
pub fn severity(vector: &str) -> Option<Severity> {
    base_score(vector).map(rated)
}

/// The specification's word for a base score.
pub fn rated(score: f64) -> Severity {
    match score {
        _ if score >= 9.0 => Severity::Critical,
        _ if score >= 7.0 => Severity::High,
        _ if score >= 4.0 => Severity::Moderate,
        _ if score > 0.0 => Severity::Low,
        _ => Severity::Info,
    }
}

/// The base score, 0 to 10, by the specification's section 7.1.
fn base_score(vector: &str) -> Option<f64> {
    let (version, metrics) = vector.split_once('/')?;
    if !VERSIONS.contains(&version) {
        return None;
    }
    let said =
        |name: &str| metrics.split('/').find_map(|metric| metric.split_once(':').filter(|(key, _)| *key == name));
    let weight = |name: &str, weights: &[(&str, f64)]| {
        let (_, value) = said(name)?;
        weights.iter().find(|(known, _)| *known == value).map(|(_, weight)| *weight)
    };
    let changed = match said("S")?.1 {
        "C" => true,
        "U" => false,
        _ => return None,
    };
    let left = (1.0 - weight("C", &IMPACT)?) * (1.0 - weight("I", &IMPACT)?) * (1.0 - weight("A", &IMPACT)?);
    let hit = 1.0 - left;
    let impact = if changed { 7.52 * (hit - 0.029) - 3.25 * (hit - 0.02).powi(15) } else { 6.42 * hit };
    let privileges = weight("PR", if changed { &PRIVILEGES_CHANGED } else { &PRIVILEGES })?;
    let ease = 8.22 * weight("AV", &VECTOR)? * weight("AC", &COMPLEXITY)? * privileges * weight("UI", &INTERACTION)?;
    if impact <= 0.0 {
        return Some(0.0);
    }
    let spread = if changed { 1.08 } else { 1.0 };
    Some(round_up((spread * (impact + ease)).min(10.0)))
}

/// Up to one decimal, as the specification's appendix A does it (so that 4.02 is 4.1 and 4.00000001 is 4.0).
fn round_up(score: f64) -> f64 {
    let whole = (score * 100_000.0).round() as i64;
    if whole % 10_000 == 0 { whole as f64 / 100_000.0 } else { ((whole / 10_000) + 1) as f64 / 10.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vectors_score_is_what_the_specifications_examples_say() {
        // FIRST's CVSS v3.1 examples: CVE-2013-1937, CVE-2013-0375, CVE-2014-3566, CVE-2012-1516, CVE-2014-0160.
        for (vector, score, severity) in [
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:R/S:C/C:L/I:L/A:N", 6.1, Severity::Moderate),
            ("CVSS:3.1/AV:N/AC:L/PR:L/UI:N/S:C/C:L/I:L/A:N", 6.4, Severity::Moderate),
            ("CVSS:3.1/AV:N/AC:H/PR:N/UI:R/S:U/C:L/I:N/A:N", 3.1, Severity::Low),
            ("CVSS:3.1/AV:N/AC:L/PR:L/UI:N/S:C/C:H/I:H/A:H", 9.9, Severity::Critical),
            ("CVSS:3.1/AV:N/AC:L/PR:N/UI:N/S:U/C:H/I:N/A:N", 7.5, Severity::High),
            ("CVSS:3.0/AV:N/AC:L/PR:N/UI:N/S:U/C:N/I:N/A:N", 0.0, Severity::Info),
        ] {
            assert_eq!(base_score(vector), Some(score), "{vector}");
            assert_eq!(super::severity(vector), Some(severity), "{vector}");
        }
    }

    #[test]
    fn a_vector_it_cant_read_says_nothing() {
        for vector in [
            "",
            "high",
            "CVSS:4.0/AV:N/AC:L/AT:N/PR:N/UI:N/VC:H/VI:H/VA:H/SC:N/SI:N/SA:N",
            "CVSS:3.1/AV:N/AC:L",
            "CVSS:3.1/AV:X/AC:L/PR:N/UI:N/S:U/C:H/I:N/A:N",
        ] {
            assert_eq!(severity(vector), None, "{vector}");
        }
    }
}
