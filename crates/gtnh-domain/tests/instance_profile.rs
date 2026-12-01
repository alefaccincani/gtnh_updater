#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::ValidationError;
use gtnh_domain::channel::Channel;
use gtnh_domain::ids::{FileName, ProfileName, RelPath};
use gtnh_domain::instance::{
    ClientInstall, Instance, Launcher, PackFlavor, ServerHost, ServerInstall, Target,
};
use gtnh_domain::profile::Profile;
use gtnh_domain::version::{GtnhVersion, InstalledVersion, ReleaseEntry, ReleaseLabel};
use std::path::PathBuf;

fn abs(name: &str) -> PathBuf {
    std::env::temp_dir().join(name)
}

fn rel(s: &str) -> RelPath {
    RelPath::parse(s).unwrap()
}

fn prism() -> Instance {
    Instance::Client(
        ClientInstall::new(
            abs("GTNH"),
            Some(rel(".minecraft")),
            Launcher::Prism,
            PackFlavor::Java17Plus,
        )
        .unwrap(),
    )
}

fn server() -> Instance {
    Instance::Server(
        ServerInstall::new(abs("srv"), ServerHost::Generic, PackFlavor::Java8).unwrap(),
    )
}

#[test]
fn instances_require_absolute_roots() {
    assert!(matches!(
        ServerInstall::new(
            PathBuf::from("relative/srv"),
            ServerHost::Amp,
            PackFlavor::Java8
        ),
        Err(ValidationError::Instance { .. })
    ));
    assert!(matches!(
        ClientInstall::new(
            PathBuf::from("rel"),
            None,
            Launcher::AtLauncher,
            PackFlavor::Java8
        ),
        Err(ValidationError::Instance { .. })
    ));
}

#[test]
fn client_game_dir_is_a_single_non_reserved_segment() {
    assert!(
        ClientInstall::new(
            abs("x"),
            Some(rel("a/b")),
            Launcher::Prism,
            PackFlavor::Java8
        )
        .is_err()
    );
    assert!(
        ClientInstall::new(
            abs("x"),
            Some(rel(".gtnh-updater")),
            Launcher::Prism,
            PackFlavor::Java8
        )
        .is_err()
    );
    assert!(ClientInstall::new(abs("x"), None, Launcher::AtLauncher, PackFlavor::Java8).is_ok());
}

#[test]
fn txn_root_and_content_root() {
    let client = prism();
    assert_eq!(client.txn_root(), abs("GTNH").as_path());
    assert_eq!(client.content_root_rel(), Some(&rel(".minecraft")));
    assert_eq!(client.target(), Target::Client);
    let srv = server();
    assert_eq!(srv.txn_root(), abs("srv").as_path());
    assert_eq!(srv.content_root_rel(), None);
    assert_eq!(srv.target(), Target::Server);
}

#[test]
fn preserve_sets_match_the_original_lists() {
    let srv: Vec<String> = server()
        .preserve_set()
        .unwrap()
        .iter()
        .map(|p| p.to_string())
        .collect();
    assert_eq!(srv.len(), 10);
    assert!(srv.contains(&"config/JourneyMapServer".to_owned()));
    assert!(srv.contains(&"server.properties".to_owned()));

    let client: Vec<String> = prism()
        .preserve_set()
        .unwrap()
        .iter()
        .map(|p| p.to_string())
        .collect();
    assert_eq!(client.len(), 20);
    assert!(
        client.contains(&".minecraft/saves".to_owned()),
        "relativi alla radice della transazione"
    );
    assert!(client.contains(&".minecraft/config/NEI".to_owned()));
    assert!(client.iter().all(|p| p.starts_with(".minecraft/")));

    let atl = Instance::Client(
        ClientInstall::new(abs("atl"), None, Launcher::AtLauncher, PackFlavor::Java8).unwrap(),
    );
    assert!(
        atl.preserve_set()
            .unwrap()
            .iter()
            .any(|p| p.as_str() == "saves")
    );
}

#[test]
fn every_preserve_constant_is_a_valid_relative_path() {
    // Una voce non valida in CLIENT_PRESERVE o SERVER_PRESERVE fa fallire questo test in CI.
    assert_eq!(server().preserve_set().unwrap().len(), 10);
    assert_eq!(prism().preserve_set().unwrap().len(), 20);
}

#[test]
fn instance_serde_revalidates() {
    let json = serde_json::to_string(&prism()).unwrap();
    assert_eq!(serde_json::from_str::<Instance>(&json).unwrap(), prism());
    let tampered = json.replace("\".minecraft\"", "\"a/b\"");
    assert!(serde_json::from_str::<Instance>(&tampered).is_err());
}

fn jar(s: &str) -> FileName {
    FileName::parse(s).unwrap()
}

fn profile() -> Profile {
    Profile::new(
        ProfileName::parse("server").unwrap(),
        server(),
        Channel::Release,
    )
}

#[test]
fn profile_custom_and_override_mods_are_disjoint() {
    let p = profile().declare_custom(jar("mymod-1.0.jar")).unwrap();
    assert!(p.custom_mods().contains(&jar("mymod-1.0.jar")));
    assert!(matches!(
        p.clone().declare_override(jar("mymod-1.0.jar")),
        Err(ValidationError::Profile { .. })
    ));
    let p = p.declare_override(jar("angelica-1.0.0.jar")).unwrap();
    assert!(matches!(
        p.declare_custom(jar("angelica-1.0.0.jar")),
        Err(ValidationError::Profile { .. })
    ));
}

#[test]
fn profile_updates_return_new_values() {
    let original = profile();
    let installed = InstalledVersion::Release(
        ReleaseEntry::new(GtnhVersion::parse("2.9.2").unwrap(), ReleaseLabel::Stable).unwrap(),
    );
    let updated = original
        .clone()
        .with_channel(Channel::Daily)
        .with_installed(installed.clone());
    assert_eq!(original.channel(), Channel::Release);
    assert_eq!(original.installed(), None);
    assert_eq!(updated.channel(), Channel::Daily);
    assert_eq!(updated.installed(), Some(&installed));
    assert_eq!(updated.name().as_str(), "server");
}

#[test]
fn profile_serde_rejects_overlapping_mod_sets() {
    let p = profile().declare_custom(jar("a.jar")).unwrap();
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Profile>(&json).unwrap(), p);
    let tampered = json.replace("\"override_mods\":[]", "\"override_mods\":[\"a.jar\"]");
    assert_ne!(tampered, json);
    assert!(serde_json::from_str::<Profile>(&tampered).is_err());
}
