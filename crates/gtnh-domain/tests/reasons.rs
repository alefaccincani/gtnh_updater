#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Ogni motivo d'errore è tipizzato: i test verificano la variante, non il testo.

use gtnh_domain::ValidationError;
use gtnh_domain::channel::{Channel, NightlyChannel};
use gtnh_domain::error::{
    ErrorRecordReason, HashReason, InstanceReason, ManifestReason, ModIdReason, ModMetadataReason,
    NightlyTagReason, ProfileNameReason, ProfileReason, ReleaseLabelReason, RootIdentityReason,
    UuidReason, VersionReason,
};
use gtnh_domain::hash::Sha256;
use gtnh_domain::ids::{FileName, InstanceId, ModId, ProfileName, RelPath};
use gtnh_domain::instance::Instance;
use gtnh_domain::instance::{ClientInstall, Launcher, PackFlavor, ServerHost, ServerInstall};
use gtnh_domain::manifest::ModManifest;
use gtnh_domain::mod_info::{ModMetadata, ModSide, ModSource};
use gtnh_domain::profile::Profile;
use gtnh_domain::time::Timestamp;
use gtnh_domain::txn::{RootIdentity, TxnErrorRecord, TxnState};
use gtnh_domain::version::{GtnhVersion, NightlyTag, ReleaseEntry, ReleaseLabel};
use std::path::PathBuf;

const NIL_UUID: &str = "00000000-0000-0000-0000-000000000000";

fn abs(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

fn rel(s: &str) -> RelPath {
    RelPath::parse(s).unwrap()
}

#[test]
fn mod_id_reasons_are_typed() {
    assert!(matches!(
        ModId::parse("  "),
        Err(ValidationError::ModId {
            reason: ModIdReason::Empty,
            ..
        })
    ));
    assert!(matches!(
        ModId::parse("a/b"),
        Err(ValidationError::ModId {
            reason: ModIdReason::PathSeparatorOrControl,
            ..
        })
    ));
    assert!(matches!(
        ModId::parse(".."),
        Err(ValidationError::ModId {
            reason: ModIdReason::SpecialSegment,
            ..
        })
    ));
    assert!(matches!(
        ModId::parse(&"a".repeat(129)),
        Err(ValidationError::ModId {
            reason: ModIdReason::TooLong,
            ..
        })
    ));
}

#[test]
fn profile_name_reasons_are_typed() {
    assert!(matches!(
        ProfileName::parse(""),
        Err(ValidationError::ProfileName {
            reason: ProfileNameReason::LengthOutOfRange,
            ..
        })
    ));
    assert!(matches!(
        ProfileName::parse(" x"),
        Err(ValidationError::ProfileName {
            reason: ProfileNameReason::EdgeSpace,
            ..
        })
    ));
    assert!(matches!(
        ProfileName::parse("a/b"),
        Err(ValidationError::ProfileName {
            reason: ProfileNameReason::DisallowedChars,
            ..
        })
    ));
}

#[test]
fn hash_reasons_are_typed() {
    assert!(matches!(
        Sha256::from_hex("ab"),
        Err(ValidationError::Hash {
            reason: HashReason::WrongLength,
            ..
        })
    ));
    assert!(matches!(
        Sha256::from_hex(&"z".repeat(64)),
        Err(ValidationError::Hash {
            reason: HashReason::NotHex,
            ..
        })
    ));
}

#[test]
fn uuid_reasons_are_typed() {
    assert!(matches!(
        InstanceId::parse("nope"),
        Err(ValidationError::Uuid {
            reason: UuidReason::UnrecognizedFormat,
            ..
        })
    ));
    assert!(matches!(
        InstanceId::parse(NIL_UUID),
        Err(ValidationError::Uuid {
            reason: UuidReason::Nil,
            ..
        })
    ));
}

#[test]
fn version_reasons_are_typed() {
    assert!(matches!(
        GtnhVersion::parse("1.2"),
        Err(ValidationError::Version {
            reason: VersionReason::NotThreeNumbers,
            ..
        })
    ));
    assert!(matches!(
        GtnhVersion::parse("2.9.0-xyz"),
        Err(ValidationError::Version {
            reason: VersionReason::UnknownSuffix,
            ..
        })
    ));
}

#[test]
fn release_label_reasons_are_typed() {
    assert!(matches!(
        ReleaseLabel::parse("daily"),
        Err(ValidationError::ReleaseLabel {
            reason: ReleaseLabelReason::UnknownLabel,
            ..
        })
    ));
    let rc = GtnhVersion::parse("2.9.0-rc-1").unwrap();
    assert!(matches!(
        ReleaseEntry::new(rc, ReleaseLabel::Stable),
        Err(ValidationError::ReleaseLabel {
            reason: ReleaseLabelReason::StableOnPrerelease,
            ..
        })
    ));
    let mismatch = serde_json::from_str::<ReleaseEntry>(r#"{"version":"2.9.0","kind":"rc"}"#)
        .expect_err("tipo incoerente deve fallire");
    assert!(
        mismatch
            .to_string()
            .contains(&ReleaseLabelReason::KindMismatch.to_string()),
        "{mismatch}"
    );
}

#[test]
fn nightly_tag_reasons_are_typed() {
    assert!(matches!(
        NightlyTag::parse("2.9.0"),
        Err(ValidationError::NightlyTag {
            reason: NightlyTagReason::MissingMarker,
            ..
        })
    ));
}

#[test]
fn instance_reasons_are_typed() {
    assert!(matches!(
        ServerInstall::new(
            PathBuf::from("relative/srv"),
            ServerHost::Amp,
            PackFlavor::Java8
        ),
        Err(ValidationError::Instance {
            reason: InstanceReason::RootNotAbsolute,
        })
    ));
    assert!(matches!(
        ClientInstall::new(
            abs("GTNH"),
            Some(rel("a/b")),
            Launcher::Prism,
            PackFlavor::Java17Plus
        ),
        Err(ValidationError::Instance {
            reason: InstanceReason::GameDirNotSingleSegment,
        })
    ));
}

#[test]
fn profile_reasons_are_typed() {
    let server = Instance::Server(
        ServerInstall::new(abs("srv"), ServerHost::Generic, PackFlavor::Java8).unwrap(),
    );
    let jar = FileName::parse("mymod-1.0.jar").unwrap();
    let profile = Profile::new(
        ProfileName::parse("server").unwrap(),
        server,
        Channel::Release,
    )
    .declare_custom(jar.clone())
    .unwrap();
    let err = profile
        .declare_override(jar)
        .expect_err("custom e override sullo stesso file devono fallire");
    assert!(matches!(
        err,
        ValidationError::Profile {
            reason: ProfileReason::CustomAndOverride,
        }
    ));
}

#[test]
fn mod_metadata_reasons_are_typed() {
    let err = ModMetadata::new(
        ModId::parse("somemod").unwrap(),
        "1.0 beta",
        ModSide::Both,
        ModSource::GithubMaven,
    )
    .expect_err("versione con spazi deve fallire");
    assert!(matches!(
        err,
        ValidationError::ModMetadata {
            reason: ModMetadataReason::VersionEmptyOrSpaces,
        }
    ));
}

#[test]
fn manifest_reasons_are_typed() {
    let meta = || {
        ModMetadata::new(
            ModId::parse("somemod").unwrap(),
            "1.0",
            ModSide::Both,
            ModSource::GithubMaven,
        )
        .unwrap()
    };
    let err = ModManifest::new(
        NightlyChannel::Daily,
        NightlyTag::parse("2.9.0-nightly-2026-05-11").unwrap(),
        None,
        vec![meta(), meta()],
    )
    .expect_err("id di mod duplicati devono fallire");
    assert!(matches!(
        err,
        ValidationError::Manifest {
            reason: ManifestReason::DuplicateModId,
        }
    ));
}

#[test]
fn error_record_reasons_are_typed() {
    let err = TxnErrorRecord::new(
        Timestamp::from_unix_millis(0),
        TxnState::Created,
        None,
        None,
        "  ".to_owned(),
        "dettaglio".to_owned(),
        None,
    )
    .expect_err("tipo vuoto deve fallire");
    assert!(matches!(
        err,
        ValidationError::ErrorRecord {
            reason: ErrorRecordReason::EmptyKind,
        }
    ));
}

#[test]
fn root_identity_reasons_are_typed() {
    let id = InstanceId::parse("0f8fad5b-d9cb-469f-a165-70867728950e").unwrap();
    assert!(matches!(
        RootIdentity::new(PathBuf::from("relative"), id),
        Err(ValidationError::RootIdentity {
            reason: RootIdentityReason::CanonicalPathNotAbsolute,
        })
    ));
}

#[test]
fn reason_display_is_the_italian_text() {
    assert_eq!(
        ProfileReason::CustomAndOverride.to_string(),
        "una mod non può essere sia custom sia override"
    );
    assert_eq!(
        InstanceReason::RootNotAbsolute.to_string(),
        "la radice dell'istanza deve essere un percorso assoluto"
    );
    assert_eq!(
        ManifestReason::DuplicateModId.to_string(),
        "id di mod duplicato"
    );
}
