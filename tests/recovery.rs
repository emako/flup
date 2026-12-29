use flup_core::{
    Digest,
    state::{Decision::*, Pair, Phase, Record, Snapshot, recover},
};
use uuid::Uuid;

const KEY: Digest = Digest([9; 32]);
const A: Pair = Pair {
    tree: Digest([1; 32]),
    engine: Digest([2; 32]),
};
const B: Pair = Pair {
    tree: Digest([3; 32]),
    engine: Digest([4; 32]),
};

fn record(generation: u64, phase: Phase) -> Record {
    Record {
        schema: 1,
        install_key: KEY,
        generation,
        phase,
        tx: Uuid::from_u128(1),
        active: if generation == 1 { A } else { B },
        previous: (generation > 1).then_some(A),
        launch_abi: 1,
        data_schema: 3,
    }
}

fn state<'a>(even: &'a [u8], odd: &'a [u8]) -> Snapshot<'a> {
    Snapshot {
        install_key: KEY,
        slots: [Some(even), Some(odd)],
        existing_install: true,
        removal_receipt: false,
        candidate_stopped: true,
    }
}

#[test]
fn all_torn_trial_and_commit_prefixes_preserve_a() {
    let first = record(1, Phase::Stable).encode().unwrap();
    let trial = record(2, Phase::Trial).encode().unwrap();
    let committed = record(3, Phase::Stable).encode().unwrap();
    for cut in 0..trial.len() {
        assert_eq!(
            recover(&state(&trial[..cut], &first), |_, _| true),
            Launch(A),
            "trial at {cut}"
        );
    }
    for cut in 0..committed.len() {
        let snapshot = state(&trial, &committed[..cut]);
        let Rollback {
            replacement,
            quarantine,
        } = recover(&snapshot, |pair, schema| {
            assert_eq!(pair, A, "never authorize a trial");
            schema == 3
        })
        else {
            panic!("commit at {cut}")
        };
        assert_eq!(quarantine, B);
        assert_eq!(replacement.generation, 3);
        let restored = replacement.encode().unwrap();
        assert_eq!(recover(&state(&trial, &restored), |_, _| true), Launch(A));
    }
    assert_eq!(recover(&state(&trial, &committed), |_, _| true), Launch(B));
}

#[test]
fn bad_tree_or_incompatible_data_must_never_launch() {
    let trial = record(2, Phase::Trial).encode().unwrap();
    let committed = record(3, Phase::Stable).encode().unwrap();
    let mut snapshot = state(&trial, &committed);
    assert_eq!(recover(&snapshot, |_, _| false), Repair);
    assert_eq!(
        recover(&snapshot, |p, schema| p == A && schema == 4),
        Repair
    );
    let Rollback {
        replacement,
        quarantine,
    } = recover(&snapshot, |p, _| p == A)
    else {
        panic!()
    };
    assert_eq!(quarantine, B);
    assert_eq!(replacement.generation, 4);
    assert_eq!(replacement.slot(), 0);
    let restored = replacement.encode().unwrap();
    assert_eq!(
        recover(&state(&restored, &committed), |p, _| p == A),
        Launch(A)
    );
    snapshot.candidate_stopped = false;
    assert_eq!(recover(&snapshot, |p, _| p == A), Busy);
}

#[test]
fn removal_receipt_and_removing_record_prevent_launch() {
    let first = record(1, Phase::Stable).encode().unwrap();
    let removing = record(2, Phase::Removing).encode().unwrap();
    let mut snapshot = state(&removing, &first);
    assert_eq!(recover(&snapshot, |_, _| panic!()), Remove);
    snapshot.slots = [None, Some(&first)];
    snapshot.removal_receipt = true;
    assert_eq!(recover(&snapshot, |_, _| panic!()), Remove);
}

#[test]
fn first_install_has_no_inferred_fallback() {
    let first = record(1, Phase::Trial).encode().unwrap();
    let mut snapshot = state(&[], &first);
    snapshot.existing_install = false;
    assert_eq!(recover(&snapshot, |_, _| panic!()), Repair);
    snapshot.slots = [None, Some(&[])];
    assert_eq!(recover(&snapshot, |_, _| panic!()), Repair);
    snapshot.slots = [None, None];
    assert_eq!(recover(&snapshot, |_, _| panic!()), Fresh);
    snapshot.existing_install = true;
    assert_eq!(recover(&snapshot, |_, _| panic!()), Repair);
}

#[test]
fn intact_conflicts_block_an_older_stable_slot() {
    let first = record(1, Phase::Stable).encode().unwrap();
    let mut trial = record(2, Phase::Trial);
    let mut bytes = trial.encode().unwrap();
    assert_eq!(recover(&state(&first, &bytes), |_, _| panic!()), Repair);
    trial.install_key = Digest([0; 32]);
    assert_eq!(
        recover(&state(&trial.encode().unwrap(), &first), |_, _| panic!()),
        Repair
    );
    let gap = record(4, Phase::Trial).encode().unwrap();
    assert_eq!(recover(&state(&gap, &first), |_, _| panic!()), Repair);
    let raw = String::from_utf8(bytes[44..].to_vec())
        .unwrap()
        .replace("\"launchAbi\":1", "\"launchAbi\":2");
    bytes[44..].copy_from_slice(raw.as_bytes());
    bytes[12..44].copy_from_slice(&Digest::of(raw.as_bytes()).0);
    assert_eq!(recover(&state(&bytes, &first), |_, _| panic!()), Repair);
    bytes[12] ^= 1;
    assert_eq!(recover(&state(&bytes, &first), |_, _| true), Launch(A));
    assert_eq!(recover(&state(&bytes, &[]), |_, _| panic!()), Repair);
}

#[test]
fn commit_must_match_the_trial_and_its_fallback_pair() {
    let trial = record(2, Phase::Trial).encode().unwrap();
    let mut commit = record(3, Phase::Stable);
    commit.tx = Uuid::from_u128(2);
    assert_eq!(
        recover(&state(&trial, &commit.encode().unwrap()), |_, _| panic!()),
        Repair
    );
    commit.tx = Uuid::from_u128(1);
    commit.previous.as_mut().unwrap().engine = B.engine;
    assert_eq!(
        recover(&state(&trial, &commit.encode().unwrap()), |_, _| panic!()),
        Repair
    );
}

#[test]
fn generation_must_not_wrap() {
    let last = record(u64::MAX, Phase::Trial).encode().unwrap();
    assert_eq!(recover(&state(&[], &last), |_, _| true), Repair);
    assert!(record(0, Phase::Stable).encode().is_err());
}
