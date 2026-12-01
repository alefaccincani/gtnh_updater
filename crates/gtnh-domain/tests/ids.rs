#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::ValidationError;
use gtnh_domain::error::RelPathIssue;
use gtnh_domain::ids::{FileName, ModId, PathCase, ProfileName, RelPath};
use proptest::prelude::*;

fn rel_issue(input: &str) -> RelPathIssue {
    match RelPath::parse(input) {
        Err(ValidationError::RelPath { issue, .. }) => issue,
        other => panic!("atteso errore per `{input}`, ottenuto {other:?}"),
    }
}

#[test]
fn rel_path_accepts_nested_preserve_paths() {
    for p in [
        "config/journeymap",
        "mods",
        "server.properties",
        ".minecraft/saves",
        "mmc-pack.json",
    ] {
        assert_eq!(RelPath::parse(p).unwrap().as_str(), p);
    }
}

#[test]
fn rel_path_rejects_traversal_and_absolute_forms() {
    assert_eq!(rel_issue(""), RelPathIssue::Empty);
    assert_eq!(rel_issue("/etc/passwd"), RelPathIssue::Absolute);
    assert_eq!(rel_issue("../x"), RelPathIssue::DotSegment);
    assert_eq!(rel_issue("a/./b"), RelPathIssue::DotSegment);
    assert_eq!(rel_issue("a//b"), RelPathIssue::EmptySegment);
    assert_eq!(rel_issue("a/"), RelPathIssue::EmptySegment);
    assert_eq!(rel_issue("C:/Windows"), RelPathIssue::InvalidChar);
    assert_eq!(rel_issue("a\\b"), RelPathIssue::InvalidChar);
    assert_eq!(rel_issue("\\\\server\\share"), RelPathIssue::InvalidChar);
    assert_eq!(rel_issue("a\0b"), RelPathIssue::InvalidChar);
}

#[test]
fn rel_path_rejects_names_invalid_on_windows() {
    assert_eq!(rel_issue("con"), RelPathIssue::ReservedName);
    assert_eq!(rel_issue("logs/NUL.txt"), RelPathIssue::ReservedName);
    assert_eq!(rel_issue("lpt9.log"), RelPathIssue::ReservedName);
    assert_eq!(rel_issue("dir./x"), RelPathIssue::TrailingDotOrSpace);
    assert_eq!(rel_issue("x "), RelPathIssue::TrailingDotOrSpace);
    assert_eq!(rel_issue("what?.cfg"), RelPathIssue::InvalidChar);
    assert!(
        RelPath::parse("console.log").is_ok(),
        "CONSOLE non è riservato"
    );
}

#[test]
fn rel_path_join_parent_and_ancestry() {
    let config = RelPath::parse("config").unwrap();
    let nei = RelPath::parse("NEI").unwrap();
    let joined = config.join(&nei);
    assert_eq!(joined.as_str(), "config/NEI");
    assert_eq!(joined.parent(), Some(config.clone()));
    assert_eq!(config.parent(), None);
    assert!(joined.is_same_or_under(&config, PathCase::Sensitive));
    assert!(config.is_same_or_under(&config, PathCase::Sensitive));
    assert!(!config.is_same_or_under(&joined, PathCase::Sensitive));
    let configs = RelPath::parse("configs").unwrap();
    assert!(
        !configs.is_same_or_under(&config, PathCase::Sensitive),
        "prefisso di stringa non è antenato"
    );
    let upper = RelPath::parse("CONFIG/nei").unwrap();
    assert!(!upper.is_same_or_under(&config, PathCase::Sensitive));
    assert!(upper.is_same_or_under(&config, PathCase::Insensitive));
}

#[test]
fn rel_path_reserved_tool_dir_is_case_insensitive() {
    assert!(RelPath::parse(".gtnh-updater").unwrap().is_reserved());
    assert!(RelPath::parse(".GTNH-Updater/txn/x").unwrap().is_reserved());
    assert!(!RelPath::parse("mods/.gtnh-updater").unwrap().is_reserved());
    assert!(!RelPath::parse(".gtnh-updater-old").unwrap().is_reserved());
}

#[test]
fn rel_path_serde_revalidates() {
    let ok: RelPath = serde_json::from_str("\"config/NEI\"").unwrap();
    assert_eq!(serde_json::to_string(&ok).unwrap(), "\"config/NEI\"");
    assert!(serde_json::from_str::<RelPath>("\"../escape\"").is_err());
}

fn segment() -> impl Strategy<Value = String> {
    "[A-Za-z0-9_-]{1,8}(\\.[a-z]{1,3})?"
        .prop_filter("nome riservato", |s| RelPath::parse(s).is_ok())
}

proptest! {
    #[test]
    fn rel_path_valid_paths_roundtrip(segs in prop::collection::vec(segment(), 1..5)) {
        let joined = segs.join("/");
        let p = RelPath::parse(&joined).unwrap();
        prop_assert_eq!(p.as_str(), joined.as_str());
        prop_assert_eq!(p.segments().count(), segs.len());
        let back: RelPath = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        prop_assert_eq!(back, p);
    }

    #[test]
    fn rel_path_never_accepts_dot_dot_segment(prefix in prop::collection::vec(segment(), 0..3),
                                              suffix in prop::collection::vec(segment(), 0..3)) {
        let all: Vec<String> = prefix.into_iter().chain(["..".to_owned()]).chain(suffix).collect();
        prop_assert!(RelPath::parse(&all.join("/")).is_err());
    }

    #[test]
    fn rel_path_parse_never_panics(s in "\\PC{0,40}") {
        let _ = RelPath::parse(&s);
    }
}

#[test]
fn mod_id_rules() {
    for ok in [
        "GT5-Unofficial",
        "NotEnoughItems",
        "lwjgl3ify",
        "Angelica_1",
    ] {
        assert_eq!(ModId::parse(ok).unwrap().as_str(), ok);
    }
    for bad in ["", " ", "a/b", "a\\b", "..", "x\ny", &"m".repeat(129)] {
        assert!(
            matches!(ModId::parse(bad), Err(ValidationError::ModId { .. })),
            "{bad:?}"
        );
    }
    assert!(ModId::parse(&"m".repeat(128)).is_ok());
}

#[test]
fn file_name_is_single_valid_segment() {
    assert_eq!(
        FileName::parse("GT5-Unofficial-5.09.51.jar")
            .unwrap()
            .as_str(),
        "GT5-Unofficial-5.09.51.jar"
    );
    for bad in ["", "mods/a.jar", "..", "nul.jar", "a.jar ", "a:b.jar"] {
        assert!(
            matches!(FileName::parse(bad), Err(ValidationError::FileName { .. })),
            "{bad:?}"
        );
    }
    let rel: RelPath = FileName::parse("a.jar").unwrap().into();
    assert_eq!(rel.as_str(), "a.jar");
}

#[test]
fn profile_name_rules() {
    for ok in ["server", "Client Prism", "gtnh_2-9"] {
        assert_eq!(ProfileName::parse(ok).unwrap().as_str(), ok);
    }
    for bad in ["", " lead", "trail ", "a/b", "a.b", "è", &"p".repeat(65)] {
        assert!(
            matches!(
                ProfileName::parse(bad),
                Err(ValidationError::ProfileName { .. })
            ),
            "{bad:?}"
        );
    }
}
