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

fn file_issue(input: &str) -> RelPathIssue {
    match FileName::parse(input) {
        Err(ValidationError::FileName { issue, .. }) => issue,
        other => panic!("atteso errore per `{input}`, ottenuto {other:?}"),
    }
}

#[test]
fn rel_path_rejects_all_windows_device_names() {
    for bad in [
        "COM0",
        "com0.txt",
        "COM¹",
        "COM²",
        "COM³",
        "com³.log",
        "LPT¹",
        "LPT²",
        "LPT³",
        "lpt².txt",
        "CONIN$",
        "conin$",
        "CONIN$.txt",
        "CONOUT$",
        "conout$.log",
        "conin$.txt",
        "CON .txt",
        "NUL .jar",
        "nul .jar",
        "COM1 .txt",
    ] {
        assert_eq!(rel_issue(bad), RelPathIssue::ReservedName, "{bad:?}");
    }
}

#[test]
fn rel_path_keeps_rejecting_previously_reserved_names() {
    assert_eq!(rel_issue("CON.txt"), RelPathIssue::ReservedName);
    assert_eq!(rel_issue("con"), RelPathIssue::ReservedName);
    assert_eq!(rel_issue("COM1 "), RelPathIssue::TrailingDotOrSpace);
    assert_eq!(rel_issue("x."), RelPathIssue::TrailingDotOrSpace);
}

#[test]
fn rel_path_accepts_lpt0_which_microsoft_does_not_reserve() {
    assert!(RelPath::parse("LPT0").is_ok());
    assert!(RelPath::parse("lpt0.log").is_ok());
}

#[test]
fn rel_path_rejects_8_3_short_names_with_tilde_digits() {
    for bad in [
        "GTNH-U~1",
        "gtnh-u~1",
        "GT1F2A~1",
        "ABC~12.TXT",
        "a~1.jar",
        "a~1",
        "ABC~12",
        "GTNH-U~1.jar",
    ] {
        assert_eq!(rel_issue(bad), RelPathIssue::ShortName, "{bad:?}");
    }
    assert_eq!(
        rel_issue("GTNH-U~1/txn/x"),
        RelPathIssue::ShortName,
        "il segmento 8.3 è rifiutato anche se non è l'ultimo"
    );
}

#[test]
fn rel_path_accepts_names_that_are_not_8_3_short_names() {
    for ok in [
        "abc~x",
        "a~",
        "~",
        "a~1x",
        "file~1~name.jar",
        "123456789~1",
        "GTNH-UPDATER~1.jar",
        "a~12~",
        "a~1.toolong",
    ] {
        assert!(RelPath::parse(ok).is_ok(), "{ok:?} non è 8.3");
    }
}

#[test]
fn rel_path_segment_length_limit_is_255_bytes() {
    let at_limit = "a".repeat(255);
    let over_limit = "a".repeat(256);
    assert!(RelPath::parse(&at_limit).is_ok());
    assert_eq!(rel_issue(&over_limit), RelPathIssue::TooLong);
}

#[test]
fn rel_path_length_limit_counts_utf8_bytes_not_chars() {
    let accepted = "é".repeat(127);
    let rejected = "é".repeat(128);
    assert_eq!(accepted.len(), 254);
    assert!(RelPath::parse(&accepted).is_ok());
    assert_eq!(rel_issue(&rejected), RelPathIssue::TooLong);
}

#[test]
fn rel_path_total_length_limit_is_4096_bytes() {
    let segment = "a".repeat(240);
    let accepted = vec![segment.clone(); 17].join("/");
    assert_eq!(accepted.len(), 4096);
    assert!(RelPath::parse(&accepted).is_ok());

    let rejected = format!("{accepted}/b");
    assert_eq!(rejected.len(), 4098);
    assert_eq!(rel_issue(&rejected), RelPathIssue::TooLong);

    let one_over = vec![segment.clone(); 16]
        .into_iter()
        .chain(["a".repeat(241)])
        .collect::<Vec<_>>()
        .join("/");
    assert_eq!(one_over.len(), 4097);
    assert_eq!(rel_issue(&one_over), RelPathIssue::TooLong);
}

#[test]
fn file_name_rejects_short_names_and_reserved_tool_dir() {
    assert_eq!(file_issue("GTNH-U~1"), RelPathIssue::ShortName);
    assert_eq!(file_issue(".gtnh-updater"), RelPathIssue::ReservedName);
    assert_eq!(file_issue(".GTNH-Updater"), RelPathIssue::ReservedName);
    assert!(FileName::parse(".gtnh-updater-old").is_ok());
}

#[test]
fn file_name_segment_length_limit_is_255_bytes() {
    assert!(FileName::parse(&"a".repeat(255)).is_ok());
    assert_eq!(file_issue(&"a".repeat(256)), RelPathIssue::TooLong);
}
