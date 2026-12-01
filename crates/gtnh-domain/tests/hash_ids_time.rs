#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gtnh_domain::ValidationError;
use gtnh_domain::hash::{Sha1, Sha256};
use gtnh_domain::ids::{InstanceId, TxnId};
use gtnh_domain::time::Timestamp;
use proptest::prelude::*;

const SHA256_EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
const SHA1_EMPTY: &str = "da39a3ee5e6b4b0d3255bfef95601890afd80709";

#[test]
fn sha256_parses_hex_case_insensitively_and_displays_lowercase() {
    let lower = Sha256::from_hex(SHA256_EMPTY).unwrap();
    let upper = Sha256::from_hex(&SHA256_EMPTY.to_uppercase()).unwrap();
    assert_eq!(lower, upper);
    assert_eq!(upper.to_string(), SHA256_EMPTY);
}

#[test]
fn sha256_rejects_surrounding_whitespace() {
    // I sidecar `.sha256` hanno la forma "<hash>  <nome file>\n": il parsing del sidecar è in core.
    assert!(Sha256::from_hex(&format!("{SHA256_EMPTY}\n")).is_err());
}

#[test]
fn hashes_reject_wrong_length_and_non_hex() {
    for bad in [
        "",
        "abc",
        &SHA256_EMPTY[1..],
        &format!("{SHA256_EMPTY}00"),
        &SHA256_EMPTY.replace('e', "g"),
    ] {
        assert!(
            matches!(
                Sha256::from_hex(bad),
                Err(ValidationError::Hash {
                    algorithm: "sha256",
                    ..
                })
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        Sha1::from_hex(SHA256_EMPTY),
        Err(ValidationError::Hash {
            algorithm: "sha1",
            ..
        })
    ));
    assert_eq!(Sha1::from_hex(SHA1_EMPTY).unwrap().to_string(), SHA1_EMPTY);
}

#[test]
fn hashes_serialize_as_hex_strings() {
    let h = Sha1::from_hex(SHA1_EMPTY).unwrap();
    assert_eq!(
        serde_json::to_string(&h).unwrap(),
        format!("\"{SHA1_EMPTY}\"")
    );
    assert!(serde_json::from_str::<Sha1>("\"zz\"").is_err());
}

proptest! {
    #[test]
    fn sha256_bytes_hex_roundtrip(bytes in prop::array::uniform32(any::<u8>())) {
        let h = Sha256::from_bytes(bytes);
        prop_assert_eq!(Sha256::from_hex(&h.to_string()).unwrap(), h);
        prop_assert_eq!(h.as_bytes(), &bytes);
    }

    #[test]
    fn sha1_bytes_hex_roundtrip(bytes in prop::array::uniform20(any::<u8>())) {
        let h = Sha1::from_bytes(bytes);
        prop_assert_eq!(Sha1::from_hex(&h.to_string().to_uppercase()).unwrap(), h);
    }
}

#[test]
fn uuid_ids_parse_and_reject_nil() {
    let s = "6f1c2a4e-8b0d-4c3e-9a55-0d2f4e6a7b8c";
    assert_eq!(TxnId::parse(s).unwrap().to_string(), s);
    assert_eq!(InstanceId::parse(s).unwrap().to_string(), s);
    let nil = "00000000-0000-0000-0000-000000000000";
    assert!(matches!(
        TxnId::parse(nil),
        Err(ValidationError::Uuid { .. })
    ));
    assert!(matches!(
        InstanceId::parse("not-a-uuid"),
        Err(ValidationError::Uuid { .. })
    ));
    let json = format!("\"{s}\"");
    let id: TxnId = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&id).unwrap(), json);
    assert!(serde_json::from_str::<InstanceId>(&format!("\"{nil}\"")).is_err());
}

#[test]
fn uuid_ids_from_bytes_reject_nil() {
    assert!(TxnId::from_bytes([0; 16]).is_err());
    assert!(InstanceId::from_bytes([7; 16]).is_ok());
}

#[test]
fn timestamp_orders_and_roundtrips() {
    let a = Timestamp::from_unix_millis(1_764_590_000_000);
    let b = Timestamp::from_unix_millis(1_764_590_000_001);
    assert!(a < b);
    assert_eq!(a.as_unix_millis(), 1_764_590_000_000);
    assert_eq!(serde_json::to_string(&a).unwrap(), "1764590000000");
}
