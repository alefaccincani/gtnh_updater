#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::ValidationError;
use gtnh_domain::channel::{Channel, NightlyChannel, ReleaseKind};
use gtnh_domain::version::{GtnhVersion, InstalledVersion, NightlyTag, ReleaseEntry, ReleaseLabel};

const HISTORY: &str = include_str!("data/version_history.tsv");

fn history() -> Vec<(&'static str, &'static str)> {
    HISTORY
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| l.split_once('\t').unwrap())
        .collect()
}

fn v(s: &str) -> GtnhVersion {
    GtnhVersion::parse(s).unwrap()
}

#[test]
fn every_real_release_parses_and_keeps_its_raw_form() {
    let entries = history();
    assert_eq!(entries.len(), 42);
    for (raw, _) in entries {
        assert_eq!(v(raw).to_string(), raw);
    }
}

#[test]
fn real_release_page_is_strictly_descending() {
    let versions: Vec<GtnhVersion> = history().into_iter().map(|(raw, _)| v(raw)).collect();
    for pair in versions.windows(2) {
        assert!(
            pair[0] > pair[1],
            "{} dovrebbe essere > {}",
            pair[0],
            pair[1]
        );
    }
}

#[test]
fn ordering_cases_where_semver_is_wrong() {
    assert!(v("2.8.0-beta-4") < v("2.8.0-rc-1"));
    assert!(
        v("2.9.0-beta-3") < v("2.9.0-RC-1"),
        "semver dà false (R < b in ASCII)"
    );
    assert!(v("2.5.0-beta-1") < v("2.5.0-RC1"), "semver dà false");
    assert!(
        v("2.9.0-beta-9") < v("2.9.0-beta-10"),
        "semver confronta beta-10 lessicalmente"
    );
    assert!(v("2.9.0-RC-2") < v("2.9.0"));
    assert!(v("2.9.0") < v("2.10.0"));
}

#[test]
fn equality_ignores_spelling_of_the_suffix() {
    assert_eq!(v("2.8.0-rc-2"), v("2.8.0-RC-2"));
    assert_eq!(v("2.5.0-RC1"), v("2.5.0-rc-1"));
    assert_ne!(v("2.5.0-rc"), v("2.5.0-rc-1"));
    assert!(v("2.5.0-rc") < v("2.5.0-rc-1"));
}

#[test]
fn rejects_non_versions() {
    for bad in [
        "April fools 2025",
        "",
        "2.9",
        "2.9.0.1",
        "v2.9.0",
        "2.9.0-alpha-1",
        "2.9.0_beta_1",
        "2.9.0-beta-",
        "2.9.0-",
        "2.x.0",
        "2.9.0-nightly-2026-05-11",
    ] {
        assert!(
            matches!(
                GtnhVersion::parse(bad),
                Err(ValidationError::Version { .. })
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn release_kind_comes_from_label_and_suffix() {
    let kinds: Vec<ReleaseKind> = history()
        .into_iter()
        .map(|(raw, label)| {
            ReleaseEntry::new(v(raw), ReleaseLabel::parse(label).unwrap())
                .unwrap()
                .kind()
        })
        .collect();
    assert_eq!(
        kinds.iter().filter(|k| **k == ReleaseKind::Stable).count(),
        18
    );
    assert_eq!(kinds.iter().filter(|k| **k == ReleaseKind::Rc).count(), 8);
    assert_eq!(
        kinds.iter().filter(|k| **k == ReleaseKind::Beta).count(),
        16
    );
    let beta_without_suffix = ReleaseEntry::new(v("2.4.1"), ReleaseLabel::Beta).unwrap();
    assert_eq!(beta_without_suffix.kind(), ReleaseKind::Beta);
}

#[test]
fn release_entry_rejects_stable_label_with_prerelease_suffix() {
    assert!(matches!(
        ReleaseEntry::new(v("2.9.0-RC-1"), ReleaseLabel::Stable),
        Err(ValidationError::ReleaseLabel { .. })
    ));
    assert!(matches!(
        ReleaseLabel::parse("Alpha"),
        Err(ValidationError::ReleaseLabel { .. })
    ));
}

#[test]
fn release_entry_serde_revalidates() {
    let e = ReleaseEntry::new(v("2.4.1"), ReleaseLabel::Beta).unwrap();
    let json = serde_json::to_string(&e).unwrap();
    assert_eq!(json, r#"{"version":"2.4.1","kind":"beta"}"#);
    assert_eq!(serde_json::from_str::<ReleaseEntry>(&json).unwrap(), e);
    assert!(
        serde_json::from_str::<ReleaseEntry>(r#"{"version":"2.9.0-RC-1","kind":"stable"}"#)
            .is_err()
    );
    assert!(serde_json::from_str::<ReleaseEntry>(r#"{"version":"2.9.0","kind":"rc"}"#).is_err());
}

#[test]
fn nightly_tag_parses_verified_format() {
    let t = NightlyTag::parse("2.9.0-nightly-2026-05-11").unwrap();
    assert_eq!(t.base(), &v("2.9.0"));
    assert_eq!(t.date(), (2026, 5, 11));
    assert_eq!(t.to_string(), "2.9.0-nightly-2026-05-11");
    assert!(t < NightlyTag::parse("2.9.0-nightly-2026-05-12").unwrap());
    for bad in [
        "2.9.0",
        "2.9.0-nightly-2026-13-01",
        "2.9.0-nightly-2026-05-32",
        "2.9.0-nightly-26-05-11",
        "GTNH-2026-05-11+123",
        "2.9.0-nightly-2026-5-11",
    ] {
        assert!(
            matches!(
                NightlyTag::parse(bad),
                Err(ValidationError::NightlyTag { .. })
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn channels_map_legacy_strings_losslessly() {
    assert_eq!(
        serde_json::to_string(&Channel::Release).unwrap(),
        "\"release\""
    );
    assert_eq!(serde_json::to_string(&ReleaseKind::Rc).unwrap(), "\"rc\"");
    assert_eq!(Channel::from(NightlyChannel::Daily), Channel::Daily);
    assert_eq!(
        NightlyChannel::try_from(Channel::Experimental).unwrap(),
        NightlyChannel::Experimental
    );
    assert!(matches!(
        NightlyChannel::try_from(Channel::Release),
        Err(ValidationError::NotNightly)
    ));
}

#[test]
fn installed_version_reports_its_channel() {
    let r = InstalledVersion::Release(ReleaseEntry::new(v("2.9.2"), ReleaseLabel::Stable).unwrap());
    assert_eq!(r.channel(), Channel::Release);
    let n = InstalledVersion::Nightly {
        channel: NightlyChannel::Daily,
        tag: NightlyTag::parse("2.9.0-nightly-2026-05-11").unwrap(),
    };
    assert_eq!(n.channel(), Channel::Daily);
    let json = serde_json::to_string(&n).unwrap();
    assert_eq!(serde_json::from_str::<InstalledVersion>(&json).unwrap(), n);
}

mod props {
    use super::*;
    use proptest::prelude::*;

    fn version_string() -> impl Strategy<Value = String> {
        (
            0u32..30,
            0u32..30,
            0u32..30,
            prop::option::of((
                prop::bool::ANY,
                prop::bool::ANY,
                prop::option::of(0u32..20),
                prop::bool::ANY,
            )),
        )
            .prop_map(|(a, b, c, pre)| match pre {
                None => format!("{a}.{b}.{c}"),
                Some((rc, upper, n, dash)) => {
                    let kind = match (rc, upper) {
                        (true, true) => "RC",
                        (true, false) => "rc",
                        (false, true) => "BETA",
                        (false, false) => "beta",
                    };
                    let num = n
                        .map(|n| format!("{}{n}", if dash { "-" } else { "" }))
                        .unwrap_or_default();
                    format!("{a}.{b}.{c}-{kind}{num}")
                }
            })
    }

    proptest! {
        #[test]
        fn parse_display_roundtrip(s in version_string()) {
            let parsed = GtnhVersion::parse(&s).unwrap();
            prop_assert_eq!(parsed.to_string(), s.clone());
            prop_assert_eq!(GtnhVersion::parse(&parsed.to_string()).unwrap(), parsed);
        }

        #[test]
        fn ordering_is_consistent_with_equality(a in version_string(), b in version_string()) {
            let (x, y) = (GtnhVersion::parse(&a).unwrap(), GtnhVersion::parse(&b).unwrap());
            prop_assert_eq!(x == y, x.cmp(&y) == std::cmp::Ordering::Equal);
            prop_assert_eq!(x.cmp(&y), y.cmp(&x).reverse());
        }

        /// Transitività: dopo l'ordinamento ogni coppia (i < j) rispetta `s[i] <= s[j]`.
        /// Un ordine non transitivo produce una sequenza ordinata che viola almeno una coppia.
        /// Intervalli piccoli per avere molte versioni vicine o uguali.
        #[test]
        fn ordering_is_transitive(
            raw in prop::collection::vec(
                (0u32..3, 0u32..3, 0u32..3, prop::option::of((prop::bool::ANY, 0u32..3))),
                3..8,
            )
        ) {
            let mut versions: Vec<GtnhVersion> = raw
                .iter()
                .map(|(a, b, c, pre)| {
                    let s = match pre {
                        None => format!("{a}.{b}.{c}"),
                        Some((true, n)) => format!("{a}.{b}.{c}-RC-{n}"),
                        Some((false, n)) => format!("{a}.{b}.{c}-beta-{n}"),
                    };
                    GtnhVersion::parse(&s).unwrap()
                })
                .collect();
            versions.sort();
            for i in 0..versions.len() {
                for j in i + 1..versions.len() {
                    prop_assert!(versions[i] <= versions[j], "{} > {}", versions[i], versions[j]);
                }
            }
        }

        #[test]
        fn prerelease_is_below_its_release(a in 0u32..30, b in 0u32..30, c in 0u32..30, n in 0u32..50) {
            let release = GtnhVersion::parse(&format!("{a}.{b}.{c}")).unwrap();
            let beta = GtnhVersion::parse(&format!("{a}.{b}.{c}-beta-{n}")).unwrap();
            let rc = GtnhVersion::parse(&format!("{a}.{b}.{c}-RC-{n}")).unwrap();
            prop_assert!(beta < rc && rc < release);
        }
    }
}
