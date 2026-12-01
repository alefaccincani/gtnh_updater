#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::ValidationError;
use gtnh_domain::channel::NightlyChannel;
use gtnh_domain::ids::{FileName, ModId};
use gtnh_domain::instance::Target;
use gtnh_domain::manifest::{ModManifest, diff};
use gtnh_domain::mod_info::{ModMetadata, ModSide, ModSource};
use gtnh_domain::version::NightlyTag;
use std::collections::BTreeSet;

fn meta(id: &str, version: &str, side: ModSide) -> ModMetadata {
    ModMetadata::new(
        ModId::parse(id).unwrap(),
        version,
        side,
        ModSource::GithubMaven,
    )
    .unwrap()
}

fn jar(s: &str) -> FileName {
    FileName::parse(s).unwrap()
}

fn manifest(mods: Vec<ModMetadata>) -> Result<ModManifest, ValidationError> {
    ModManifest::new(
        NightlyChannel::Daily,
        NightlyTag::parse("2.9.0-nightly-2026-05-11").unwrap(),
        None,
        mods,
    )
}

#[test]
fn mod_side_parses_values_seen_in_the_original() {
    assert_eq!(ModSide::parse("BOTH").unwrap(), ModSide::Both);
    assert_eq!(ModSide::parse("client").unwrap(), ModSide::Client);
    assert_eq!(ModSide::parse("Server").unwrap(), ModSide::Server);
    assert_eq!(ModSide::parse("BOTH_JAVA9").unwrap(), ModSide::BothJava9);
    assert!(
        matches!(ModSide::parse("NONE"), Err(ValidationError::ModSide { .. })),
        "mai scartato in silenzio"
    );
}

#[test]
fn mod_side_targets() {
    assert!(ModSide::Both.applies_to(Target::Server));
    assert!(ModSide::BothJava9.applies_to(Target::Client));
    assert!(ModSide::Client.applies_to(Target::Client));
    assert!(!ModSide::Client.applies_to(Target::Server));
    assert!(!ModSide::Server.applies_to(Target::Client));
}

#[test]
fn expected_file_name_follows_maven_layout() {
    assert_eq!(
        meta("GT5-Unofficial", "5.09.51.123", ModSide::Both).expected_file_name(),
        &jar("GT5-Unofficial-5.09.51.123.jar")
    );
}

#[test]
fn metadata_rejects_versions_that_are_empty_or_contain_spaces() {
    for bad in ["", "1.0 "] {
        let r = ModMetadata::new(
            ModId::parse("X").unwrap(),
            bad,
            ModSide::Both,
            ModSource::External,
        );
        assert!(
            matches!(r, Err(ValidationError::ModMetadata { .. })),
            "{bad:?}"
        );
    }
}

#[test]
fn metadata_keeps_the_file_name_error_when_the_version_breaks_the_file_name() {
    for bad in ["1.0/../x", "a:b"] {
        let r = ModMetadata::new(
            ModId::parse("X").unwrap(),
            bad,
            ModSide::Both,
            ModSource::External,
        );
        let expected_input = format!("X-{bad}.jar");
        assert!(
            matches!(
                &r,
                Err(ValidationError::FileName { input, .. }) if *input == expected_input
            ),
            "{bad:?}: {r:?}"
        );
    }
}

#[test]
fn manifest_rejects_duplicate_ids() {
    let r = manifest(vec![
        meta("A", "1", ModSide::Both),
        meta("A", "2", ModSide::Both),
    ]);
    assert!(matches!(r, Err(ValidationError::Manifest { .. })));
}

#[test]
fn manifest_filters_by_side() {
    let m = manifest(vec![
        meta("A", "1", ModSide::Both),
        meta("C", "1", ModSide::Client),
        meta("S", "1", ModSide::Server),
    ])
    .unwrap();
    let server: Vec<&str> = m
        .for_target(Target::Server)
        .map(|x| x.id().as_str())
        .collect();
    assert_eq!(server, ["A", "S"]);
    assert_eq!(m.channel(), NightlyChannel::Daily);
    assert_eq!(m.len(), 3);
}

#[test]
fn diff_classifies_installed_files() {
    let m = manifest(vec![
        meta("A", "2", ModSide::Both),
        meta("B", "1", ModSide::Both),
        meta("C", "1", ModSide::Client),
    ])
    .unwrap();
    let installed: BTreeSet<FileName> = ["A-1.jar", "B-1.jar", "mine.jar", "old-9.jar"]
        .into_iter()
        .map(jar)
        .collect();
    let custom: BTreeSet<FileName> = [jar("mine.jar")].into();
    let d = diff(&m, Target::Server, &installed, &custom);
    let ids: Vec<&str> = d.to_download().iter().map(|x| x.id().as_str()).collect();
    assert_eq!(ids, ["A"]);
    assert_eq!(d.unchanged(), &[jar("B-1.jar")]);
    assert_eq!(d.to_remove(), &[jar("A-1.jar"), jar("old-9.jar")]);
    assert_eq!(d.custom_kept(), &[jar("mine.jar")]);
}

#[test]
fn diff_never_removes_custom_mods_even_if_listed_by_manifest_name() {
    let m = manifest(vec![meta("A", "1", ModSide::Both)]).unwrap();
    let installed: BTreeSet<FileName> = [jar("A-1.jar")].into();
    let custom: BTreeSet<FileName> = [jar("A-1.jar")].into();
    let d = diff(&m, Target::Server, &installed, &custom);
    assert!(d.to_remove().is_empty());
    assert!(d.to_download().is_empty());
}

#[test]
fn manifest_serde_roundtrip_revalidates() {
    let m = manifest(vec![meta("A", "1", ModSide::BothJava9)]).unwrap();
    let json = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<ModManifest>(&json).unwrap(), m);
    assert!(
        serde_json::from_str::<ModManifest>(&json.replace("\"daily\"", "\"release\"")).is_err()
    );
}
