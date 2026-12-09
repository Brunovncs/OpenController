//! The rules the public text follows, checked rather than remembered: no em or en dashes in the
//! changelog or the README, the changelog opens with the coming release, and every release says
//! whether settings carry over (its section is the release's notes on GitHub).

use std::path::Path;

fn read(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Released before the rule: 0.1.0 had nothing to carry over, and 0.8.22's notes left it out.
const WITHOUT_STATEMENT: [&str; 2] = ["0.1.0", "0.8.22"];

#[test]
fn no_long_dashes() {
    let mut found = Vec::new();
    for name in ["CHANGELOG.md", "README.md"] {
        for (i, line) in read(name).lines().enumerate() {
            if line.contains(['\u{2014}', '\u{2013}']) {
                found.push(format!("{name}:{}: {line}", i + 1));
            }
        }
    }
    assert!(found.is_empty(), "em or en dashes; use a full stop, a comma or a colon:\n{}", found.join("\n"));
}

fn is_version(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

/// Each `## ` section's heading and its text.
fn sections(changelog: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for line in changelog.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            out.push((h.trim().to_string(), String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out
}

/// Whether the section's last paragraph says the settings carry over ("Settings carry over.",
/// "Settings from 0.3.0 carry over.") or are reset. Sentences after it, such as what an older
/// version does with them, are fine.
fn says_what_happens_to_settings(body: &str) -> bool {
    let last = body.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).last().unwrap_or("");
    let last = last.split_whitespace().collect::<Vec<_>>().join(" ");
    last.split_inclusive(". ").map(str::trim).any(|s| s.starts_with("Settings") && (s.ends_with("carry over.") || s.contains("reset")))
}

#[test]
fn the_changelog_opens_with_the_next_release() {
    let changelog = read("CHANGELOG.md");
    let first = sections(&changelog).into_iter().next().map(|(h, _)| h).unwrap_or_default();
    assert!(first == "Unreleased" || is_version(&first), "the first section is `## {first}`: make it `## Unreleased` or `## X.Y.Z`");
}

#[test]
fn every_release_says_whether_settings_carry_over() {
    let changelog = read("CHANGELOG.md");
    let mut missing = Vec::new();
    for (heading, body) in sections(&changelog) {
        if heading == "Unreleased" {
            continue;
        }
        assert!(is_version(&heading), "`## {heading}` is neither `Unreleased` nor a version");
        if !WITHOUT_STATEMENT.contains(&heading.as_str()) && !says_what_happens_to_settings(&body) {
            missing.push(heading);
        }
    }
    assert!(missing.is_empty(), "end these sections with \"Settings carry over.\" (or say they are reset): {missing:?}");
}

#[test]
fn the_statement_is_recognised() {
    assert!(says_what_happens_to_settings("Fixed a thing.\n\nSettings carry over.\n"));
    assert!(says_what_happens_to_settings("Fixed a thing. Settings\ncarry over.\n\n"));
    assert!(says_what_happens_to_settings("Settings from 0.3.0 carry over."));
    assert!(says_what_happens_to_settings("Settings carry over. If you go back to 0.8.5, it keeps them."));
    assert!(says_what_happens_to_settings("Settings are reset: the format changed."));
    assert!(!says_what_happens_to_settings("Settings carry over.\n\nFixed a thing.\n"), "said before the last paragraph");
    assert!(!says_what_happens_to_settings("Fixed a thing.\n"));
    assert!(is_version("0.9.13") && !is_version("0.9") && !is_version("v0.9.13"));
}
