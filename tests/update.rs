use flup_core::{
    Digest, Error,
    planner::{Snapshot, TrustState},
    trust::{Policy, Scope},
};
use time::OffsetDateTime;

const FEED: &[u8] = include_bytes!("fixtures/feed.json");
const A: &[u8] = include_bytes!("fixtures/1.0.9.json");
const A_SIG: &[u8] = include_bytes!("fixtures/1.0.9.p7s");
const B: &[u8] = include_bytes!("fixtures/1.0.10.json");
const B_SIG: &[u8] = include_bytes!("fixtures/1.0.10.p7s");

fn policy() -> Policy<'static> {
    Policy {
        scope: Scope {
            publisher: "acme".into(),
            product: "probe".into(),
            channel: "stable".into(),
        },
        manifest_keys: &[include_bytes!("fixtures/manifest.der")],
        feed_keys: &[include_bytes!("fixtures/feed.der")],
    }
}

#[test]
fn signed_update_uses_semver_and_skips_zero_rollout() {
    let policy = policy();
    let a = policy.verify_manifest(A, A_SIG).unwrap();
    let b = policy.verify_manifest(B, B_SIG).unwrap();
    let feed = policy.verify_feed(FEED).unwrap();
    let now = OffsetDateTime::from_unix_timestamp(1798761600).unwrap();
    let saved = feed.checkpoint(TrustState::FirstUse, now).unwrap();
    let local = Snapshot {
        current: &a,
        installation_id: [42; 16],
        quarantined: &Default::default(),
    };
    let plan = feed.plan(saved, now, &local).unwrap().unwrap();
    assert_eq!(plan.target().version.to_string(), "1.0.10");
    assert_eq!(plan.target().manifest, Digest::of(B));
    assert_eq!(plan.target().full.size, 42);
    plan.check_manifest(&b, 19045).unwrap();
    assert!(plan.check_manifest(&b, 19044).is_err());
    assert!(matches!(
        plan.check_manifest(&a, 19045),
        Err(Error::Mismatch)
    ));
    let quarantine = [b.digest()].into();
    assert!(
        feed.plan(
            saved,
            now,
            &Snapshot {
                quarantined: &quarantine,
                ..local
            }
        )
        .unwrap()
        .is_none()
    );
    assert!(
        feed.plan(
            saved,
            now,
            &Snapshot {
                current: &b,
                ..local
            }
        )
        .unwrap()
        .is_none()
    );
}

#[test]
fn signature_is_over_original_bytes_and_bound_to_purpose_and_scope() {
    let mut policy = policy();
    for bad in [&A[..A.len() - 1], B, b""] {
        assert!(matches!(
            policy.verify_manifest(bad, A_SIG),
            Err(Error::Signature)
        ));
    }
    for bad in [&A_SIG[..20], B_SIG, b""] {
        assert!(matches!(
            policy.verify_manifest(A, bad),
            Err(Error::Signature)
        ));
    }
    policy.scope.channel = "beta".into();
    assert!(matches!(
        policy.verify_manifest(A, A_SIG),
        Err(Error::Identity)
    ));
    assert!(matches!(policy.verify_feed(FEED), Err(Error::Identity)));
    std::mem::swap(&mut policy.feed_keys, &mut policy.manifest_keys);
    assert!(matches!(
        policy.verify_manifest(A, A_SIG),
        Err(Error::Signature)
    ));
    assert!(matches!(policy.verify_feed(FEED), Err(Error::Signature)));
}

#[test]
fn feed_checkpoint_rejects_replay_or_ambiguous_state() {
    let feed = policy().verify_feed(FEED).unwrap();
    let now = OffsetDateTime::UNIX_EPOCH;
    let saved = feed.checkpoint(TrustState::FirstUse, now).unwrap();
    assert_eq!(saved.sequence, 52);
    assert_eq!(
        feed.checkpoint(TrustState::Saved(saved), now).unwrap(),
        saved
    );
    let mut old = saved.clone();
    old.sequence -= 1;
    assert_eq!(
        feed.checkpoint(TrustState::Saved(&old), now).unwrap(),
        saved
    );
    old.sequence += 2;
    assert!(matches!(
        feed.checkpoint(TrustState::Saved(&old), now),
        Err(Error::Replay)
    ));
    old.sequence = saved.sequence;
    old.payload = Digest([0; 32]);
    assert!(matches!(
        feed.checkpoint(TrustState::Saved(&old), now),
        Err(Error::Replay)
    ));
    assert!(matches!(
        feed.checkpoint(TrustState::Damaged, now),
        Err(Error::Replay)
    ));
    let expired = OffsetDateTime::from_unix_timestamp(1799539200).unwrap();
    assert!(matches!(
        feed.checkpoint(TrustState::Saved(saved), expired),
        Err(Error::Expired)
    ));
    let a = policy().verify_manifest(A, A_SIG).unwrap();
    let local = Snapshot {
        current: &a,
        installation_id: [0; 16],
        quarantined: &Default::default(),
    };
    assert!(matches!(feed.plan(&old, now, &local), Err(Error::Replay)));
    assert!(matches!(
        feed.plan(saved, expired, &local),
        Err(Error::Expired)
    ));
}

#[test]
fn malformed_envelope_fails_closed() {
    let duplicate = std::str::from_utf8(FEED)
        .unwrap()
        .replacen('{', "{\"cms\":\"\",", 1);
    assert!(matches!(
        policy().verify_feed(duplicate.as_bytes()),
        Err(Error::Json(_))
    ));
    for bad in [
        br#"{"payload":"e30=","payload":"","cms":""}"#.as_slice(),
        br#"{"payload":"!","cms":""}"#,
        br#"{"payload":"e30=","cms":"!"}"#,
        &vec![0; (4 << 20) + 1],
    ] {
        assert!(policy().verify_feed(bad).is_err());
    }
}
