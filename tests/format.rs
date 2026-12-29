use flup_core::{
    Digest, Error,
    format::{Manifest, SetupHeader, valid_id, validate_path},
};
use serde_json::{Value, json};

const RAW: &str = include_str!("fixtures/1.0.9.json");

#[test]
fn ids_and_runtime_paths_obey_windows_rules() {
    for ok in ["a", "a-9", &"x".repeat(63)] {
        assert!(valid_id(ok));
    }
    for bad in [
        "",
        "9app",
        "App",
        "a/b",
        "aux",
        "lpt1",
        "com9",
        &"x".repeat(64),
    ] {
        assert!(!valid_id(bad));
    }
    for ok in ["app/目录/é.dat", "app/console.txt", "engine/Worker.exe"] {
        validate_path(ok).unwrap();
    }
    for bad in [
        "",
        "app",
        "app/",
        "app/.",
        "app/..",
        "app/../run",
        "app//x",
        "app/x.",
        "app/a /b",
        "app/CON.txt",
        "app/lpt¹",
        "app/Com1 .exe",
        "app/X:zone",
        "app/a?b",
        "app/ab\0c",
        "app/\n",
        "app/e\u{301}.dat",
        "app/ab\\cd",
        "C:/app/file",
        "//server/app/x",
        "app/C:/file",
        "state/state.1",
        "engine/worker.exe",
        "Launcher.exe",
        &format!("app/{}", "界".repeat(256)),
    ] {
        assert!(validate_path(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn manifest_requires_unique_fields_and_exact_v1_metadata() {
    Manifest::parse(RAW.as_bytes()).unwrap();
    for bad in [
        RAW.replacen('{', "{\"schema\":1,", 1),
        RAW.replacen("\"title\"", "\"title\":\"x\",\"title\"", 1),
        RAW.replacen("\"size\"", "\"size\":0,\"size\"", 1),
        RAW.replace("x64", "arm64"),
        RAW.replace("1.0.9", "1.0.09"),
        RAW.replace("acme", "aux"),
        RAW.replace("ipc-v1", "ipc-v2"),
        RAW.replace("app/Probe.exe", "app/probe.dll"),
        RAW.replace("engine/Worker.exe", "app/z.exe"),
        RAW.replacen("app/Probe.exe", "app/Missing.exe", 1),
        RAW.replace("\"dataWrite\": 3", "\"dataWrite\": 9"),
        RAW.replacen('{', "{\"requires\":2,", 1),
        format!("\u{feff}{RAW}"),
    ] {
        assert!(Manifest::parse(bad.as_bytes()).is_err(), "{bad}");
    }
    assert!(matches!(
        Manifest::parse(&vec![b' '; (8 << 20) + 1]),
        Err(Error::Limit(_))
    ));
}

fn parse(doc: &Value) -> flup_core::Result<Manifest> {
    Manifest::parse(&serde_json::to_vec(doc).unwrap())
}

#[test]
fn rollback_requires_compatibility_in_both_directions() {
    let mut doc: Value = serde_json::from_str(RAW).unwrap();
    doc["dataRead"] = json!([3]);
    let old = parse(&doc).unwrap();
    doc["dataRead"] = json!([3, 4]);
    doc["dataWrite"] = json!(4);
    let new = parse(&doc).unwrap();
    assert!(new.can_read_writes_of(&old));
    assert!(!old.can_read_writes_of(&new));
}

#[test]
fn file_order_collisions_and_limits() {
    let original: Value = serde_json::from_str(RAW).unwrap();
    let mut doc = original.clone();
    doc["files"].as_array_mut().unwrap().swap(0, 1);
    assert!(matches!(parse(&doc), Err(Error::Invalid("file order"))));
    for path in ["app/Probe.exe", "app/probe.EXE", "app/probe.exe/x"] {
        let mut doc = original.clone();
        doc["files"][1]["path"] = json!(path);
        assert!(parse(&doc).is_err());
    }
    let mut doc = original.clone();
    doc["files"][0]["sha256"] = json!("A".repeat(64));
    assert!(parse(&doc).is_err());
    doc = original;
    doc["files"][0]["size"] = json!(2147483649u64);
    assert!(matches!(parse(&doc), Err(Error::Limit("file size"))));
    doc["files"][0]["size"] = json!(2147483648u64);
    parse(&doc).unwrap();
    for n in 0..3 {
        let mut file = doc["files"][0].clone();
        file["path"] = json!(format!("app/a{n}"));
        doc["files"].as_array_mut().unwrap().insert(n + 1, file);
    }
    assert!(matches!(parse(&doc), Err(Error::Limit("expanded size"))));
}

#[test]
fn setup_header_excludes_pe_and_certificate_table() {
    let mut header = [0; 96];
    header[..16].copy_from_slice(b"FLUPPKG1\x01\0\x60\0\0\0\0\0");
    header[16..24].copy_from_slice(&100u64.to_le_bytes());
    header[24..32].copy_from_slice(&42u64.to_le_bytes());
    header[32..64].fill(1);
    header[64..].fill(2);
    let parsed = SetupHeader::parse(&header, 100, 142).unwrap();
    assert_eq!(parsed.payload, 100..142);
    assert_eq!(parsed.full, Digest([1; 32]));
    assert_eq!(parsed.manifest, Digest([2; 32]));
    for i in 0..16 {
        let mut bad = header;
        bad[i] ^= 1;
        assert!(SetupHeader::parse(&bad, 100, 142).is_err());
    }
    for (start, end) in [(101, 142), (100, 141), (0, 99)] {
        assert!(SetupHeader::parse(&header, start, end).is_err());
    }
    for n in [0, u64::MAX] {
        header[24..32].copy_from_slice(&n.to_le_bytes());
        assert!(SetupHeader::parse(&header, 100, u64::MAX).is_err());
    }
}
