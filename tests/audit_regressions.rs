//! Data integrity regressions found during the MFRCS audit.
use mfrcs::{core::PluginFile, refsync};

fn sub(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = tag.to_vec();
    b.extend((body.len() as u32).to_le_bytes());
    b.extend(body);
    b
}
fn rec(tag: &[u8; 4], body: &[u8]) -> Vec<u8> {
    let mut b = tag.to_vec();
    b.extend((body.len() as u32).to_le_bytes());
    b.extend([0; 8]);
    b.extend(body);
    b
}
fn plugin(number: u32, x: f32, glob: Option<(u8, f32)>) -> Vec<u8> {
    let mut h = vec![0; 300];
    h[..4].copy_from_slice(&1.3f32.to_le_bytes());
    h[296..].copy_from_slice(&(1u32 + u32::from(glob.is_some())).to_le_bytes());
    let mut b = rec(b"TES3", &sub(b"HEDR", &h));
    if let Some((kind, value)) = glob {
        let mut g = sub(b"NAME", b"MWSE_MAX_REF_INDEX\0");
        g.extend(sub(b"FNAM", &[kind]));
        g.extend(sub(b"FLTV", &value.to_le_bytes()));
        b.extend(rec(b"GLOB", &g));
    }
    let mut c = sub(b"NAME", b"audit_cell\0");
    let mut data = vec![0; 12];
    data[..4].copy_from_slice(&1u32.to_le_bytes());
    c.extend(sub(b"DATA", &data));
    c.extend(sub(b"FRMR", &number.to_le_bytes()));
    c.extend(sub(b"NAME", b"audit_object\0"));
    let mut pos = vec![0; 24];
    pos[..4].copy_from_slice(&x.to_le_bytes());
    c.extend(sub(b"DATA", &pos));
    b.extend(rec(b"CELL", &c));
    b
}

#[test]
fn refsync_matches_a_moved_object_after_renumbering() {
    let p = refsync::plan(&plugin(10, 0.0, None), &plugin(20, 40.0, None))
        .expect("a matching object moved by 40 units is still the same plugin");
    assert_eq!(p.st.moved, 1);
    assert_eq!(p.st.added, 0);
}

#[test]
fn refsync_rejects_a_truncated_record_header() {
    let old = plugin(10, 0.0, None);
    let mut new = old.clone();
    new.extend(b"CELL\x00");
    assert!(refsync::plan(&old, &new).is_err());
}

#[test]
fn refsync_refuses_to_rewrite_a_foreign_global_type() {
    let old = plugin(10, 0.0, Some((b'l', 10.0)));
    let new = plugin(20, 0.0, Some((b'f', 25.5)));
    assert!(refsync::plan(&old, &new).is_err());
}

#[test]
fn refsync_does_not_lower_the_new_versions_reserved_maximum() {
    let p = refsync::plan(
        &plugin(10, 0.0, Some((b'l', 10.0))),
        &plugin(20, 0.0, Some((b'l', 100.0))),
    ).unwrap();
    assert_eq!(p.st.glob, Some((100.0, 100)));
}

#[test]
fn refsync_rejects_numbers_above_the_engine_limit() {
    let old = plugin(0x40_0000, 0.0, None);
    assert!(refsync::plan(&old, &old).is_err());
}

#[test]
fn refsync_rejects_non_finite_positions() {
    let old = plugin(10, f32::NAN, None);
    assert!(refsync::plan(&old, &old).is_err());
}

#[test]
fn short_tes3_header_is_rejected_before_serialization() {
    assert!(PluginFile::from_bytes("short.esp", rec(b"TES3", &[]), None).is_err());
}

#[test]
fn malformed_subrecords_are_rejected_before_typed_decoding() {
    let mut bytes = plugin(10, 0.0, None);
    bytes.extend(rec(b"GLOB", b"NAME\xff\xff\xff\xffx"));
    assert!(PluginFile::from_bytes("bad.esp", bytes, None).is_err());
    let mut bytes = plugin(10, 0.0, None);
    bytes.extend(rec(b"GLOB", b"NA"));
    assert!(PluginFile::from_bytes("bad.esp", bytes, None).is_err());
}

#[test]
fn empty_cells_keep_their_original_nam0_subrecord() {
    for count in [0u32, 7] {
        let mut bytes = plugin(10, 0.0, None)[..324].to_vec();
        let mut body = sub(b"NAME", b"audit_cell\0");
        body.extend(sub(b"DATA", &[0; 12]));
        body.extend(sub(b"NAM0", &count.to_le_bytes()));
        bytes.extend(rec(b"CELL", &body));
        let mut file = PluginFile::from_bytes("empty.esp", bytes.clone(), None).unwrap();
        file.commit(1, file.record_json(1).unwrap()).unwrap();
        assert_eq!(file.to_bytes(), bytes);
    }
}

#[test]
fn deleting_a_new_anchor_does_not_discard_a_surviving_record() {
    let mut f = PluginFile::from_bytes("audit.esp", plugin(10, 0.0, None), None).unwrap();
    let first = f.insert_new(0, serde_json::json!({
        "type": "GlobalVariable", "flags": "", "id": "audit_first",
        "value": {"type": "Long", "data": 1}
    })).unwrap();
    let second = f.insert_new(first, serde_json::json!({
        "type": "GlobalVariable", "flags": "", "id": "audit_second",
        "value": {"type": "Long", "data": 2}
    })).unwrap();
    f.recs[first].hidden = true;
    assert!(f.order().contains(&second));
    assert!(!f.order().contains(&first));
    let out = PluginFile::from_bytes("out.esp", f.to_bytes(), None).unwrap();
    assert!(out.recs.iter().any(|r| r.id == "audit_second"));
}

#[test]
fn header_count_is_updated_at_hedr_instead_of_a_fixed_offset() {
    let mut bytes = plugin(10, 0.0, None);
    let mut header = sub(b"UNKN", &[7; 12]);
    header.extend_from_slice(&bytes[16..324]);
    let mut reordered = rec(b"TES3", &header);
    reordered.extend(bytes.drain(324..));
    let f = PluginFile::from_bytes("reordered.esp", reordered.clone(), None).unwrap();
    assert_eq!(f.to_bytes(), reordered);
}

#[test]
fn deeply_chained_new_records_do_not_overflow_the_stack() {
    let mut f = PluginFile::from_bytes("audit.esp", plugin(10, 0.0, None), None).unwrap();
    let mut anchor = 0;
    for i in 0..10_000 {
        anchor = f.insert_new(anchor, serde_json::json!({
            "type": "GlobalVariable", "flags": "", "id": format!("audit_{i}"),
            "value": {"type": "Long", "data": i}
        })).unwrap();
    }
    assert_eq!(f.order().len(), f.recs.len());
    assert_eq!(PluginFile::from_bytes("out.esp", f.to_bytes(), None).unwrap().recs.len(), f.recs.len());
}

#[test]
fn duplicate_ids_reserve_room_for_the_unique_suffix() {
    let base = "Очень_длинный_ID_объекта_12345678";
    let first = mfrcs::core::unique_copy_id(base, |s| s == base);
    let next = mfrcs::core::unique_copy_id(base, |s| s == base || s == first);
    assert_ne!(first, base);
    assert_ne!(next, first);
    assert!(first.chars().count() <= 31 && next.chars().count() <= 31);
    assert!(next.ends_with("_copy2"));
}

fn patch(original: &[u8], canonical: &[u8], edited: &[u8]) -> Vec<u8> {
    let (ops, order) = mfrjson::delta(original, canonical);
    let mut bin = serde_json::Map::new();
    bin.insert("subs".into(), ops.into());
    if let Some(order) = order { bin.insert("order".into(), order.into()); }
    mfrjson::apply_delta(edited, &bin)
}

#[test]
fn changing_a_string_with_a_missing_nul_does_not_panic() {
    let orig = rec(b"STAT", &sub(b"NAME", b"old"));
    let canon = rec(b"STAT", &sub(b"NAME", b"old\0"));
    assert_eq!(patch(&orig, &canon, &canon), orig);
    let edited = rec(b"STAT", &sub(b"NAME", b"new value\0"));
    assert_eq!(patch(&orig, &canon, &edited), edited);
}

#[test]
fn original_subrecord_order_does_not_discard_new_fields() {
    let mut orig = sub(b"FNAM", b"title\0"); orig.extend(sub(b"NAME", b"old\0"));
    let mut canon = sub(b"NAME", b"old\0"); canon.extend(sub(b"FNAM", b"title\0"));
    let orig = rec(b"STAT", &orig); let canon = rec(b"STAT", &canon);
    assert_eq!(patch(&orig, &canon, &canon), orig);
    let mut edited = canon.clone(); edited.extend(sub(b"MODL", b"audit.nif\0"));
    let len = (edited.len() - 16) as u32; edited[4..8].copy_from_slice(&len.to_le_bytes());
    assert_eq!(patch(&orig, &canon, &edited), edited);
}

#[test]
fn binary_patches_do_not_overwrite_an_edited_value() {
    let orig = rec(b"STAT", &sub(b"DATA", &[1, 2, 3, 4]));
    let canon = rec(b"STAT", &sub(b"DATA", &[0, 2, 3, 4]));
    let edited = rec(b"STAT", &sub(b"DATA", &[9, 2, 3, 4]));
    assert_eq!(patch(&orig, &canon, &canon), orig);
    assert_eq!(patch(&orig, &canon, &edited), edited);
}

#[test]
fn default_reference_count_is_still_removed_when_restoring_original_order() {
    let original = rec(b"CELL", &sub(b"FRMR", &10u32.to_le_bytes()));
    let mut body = sub(b"FRMR", &10u32.to_le_bytes());
    body.extend(sub(b"NAM9", &1u32.to_le_bytes()));
    let canonical = rec(b"CELL", &body);
    assert_eq!(patch(&original, &canonical, &canonical), original);
}

#[test]
fn pathgrid_limits_are_checked_before_a_commit() {
    let mut pg = mfrcs::pgrid::PGrid::new(false, (0, 0), "audit_cell");
    pg.pts = vec![[0; 3]; 257];
    pg.edges = (1..=255).map(|n| (0, n)).collect();
    assert!(pg.validate().is_ok());
    let mut file = PluginFile::from_bytes("audit.esp", plugin(10, 0.0, None), None).unwrap();
    file.insert_new(0, pg.to_json(None)).expect("255 connections fit in u8");
    pg.edges.insert((0, 256));
    assert!(pg.validate().is_err());
    pg.edges.clear(); pg.pts.resize(65_536, [0; 3]);
    assert!(pg.validate().is_err());
}

#[test]
fn failed_replacement_keeps_the_destination_and_backups_are_unique() {
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};
    let dir = std::env::temp_dir().join(format!("mfrcs-audit-{}-{}", std::process::id(), SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&dir).unwrap();
    let target = dir.join("plugin.esp"); fs::write(&target, b"original").unwrap();
    let bak = dir.join("plugin.esp.bak");
    let one = mfrcs::fileio::backup(&target, &bak).unwrap();
    let two = mfrcs::fileio::backup(&target, &bak).unwrap();
    assert_ne!(one, two);
    assert_eq!(fs::read(&one).unwrap(), b"original");
    let blocked = dir.join("blocked"); fs::create_dir(&blocked).unwrap();
    fs::write(blocked.join("keep"), b"keep").unwrap();
    assert!(mfrcs::fileio::atomic_write(&blocked, b"replacement", None).is_err());
    assert_eq!(fs::read(blocked.join("keep")).unwrap(), b"keep");
    let time = fs::metadata(&target).unwrap().modified().unwrap();
    assert_eq!(fs::metadata(&one).unwrap().modified().unwrap(), time);
    assert_eq!(fs::metadata(&two).unwrap().modified().unwrap(), time);
    mfrcs::fileio::atomic_write(&target, b"replacement", Some(time)).unwrap();
    assert_eq!(fs::read(&target).unwrap(), b"replacement");
    assert_eq!(fs::metadata(&target).unwrap().modified().unwrap(), time);
    assert_eq!(fs::read(&one).unwrap(), b"original");
    fs::remove_dir_all(dir).unwrap();
}


#[test]
fn conversion_errors_and_panics_leave_existing_destinations_intact() {
    use std::{fs, io::Write};
    let dir = std::env::temp_dir().join(format!("mfrcs-conversion-failure-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let json = dir.join("input.json");
    let esp = dir.join("output.esp");
    fs::write(&esp, b"existing plugin").unwrap();
    fs::write(&json, b"[] trailing garbage").unwrap();
    let args = vec![String::new(), "to-plugin".into(), json.to_string_lossy().into_owned(),
        esp.to_string_lossy().into_owned(), "--file-date".into(), "not-a-date".into()];
    assert!(std::panic::catch_unwind(|| mfrjson::to_plugin(&args)).is_err());
    assert_eq!(fs::read(&esp).unwrap(), b"existing plugin");
    let src = dir.join("input.esp");
    fs::write(&src, plugin(10, 0., None)).unwrap();
    mfrjson::to_json(&[String::new(), "to-json".into(), src.to_string_lossy().into_owned(), json.to_string_lossy().into_owned()]);
    fs::remove_file(src).unwrap();
    assert!(std::panic::catch_unwind(|| mfrjson::to_plugin(&args)).is_err());
    assert_eq!(fs::read(&esp).unwrap(), b"existing plugin");
    assert!(std::panic::catch_unwind(|| {
        let _ = mfrcs::fileio::atomic_write_with(&esp, None, |w| {
            w.write_all(b"partial")?;
            panic!("writer failed");
        });
    }).is_err());
    assert_eq!(fs::read(&esp).unwrap(), b"existing plugin");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 2);
    fs::remove_file(json).unwrap();
    fs::remove_file(esp).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn ascii_only_plugins_accept_new_cyrillic_object_names() {
    use mfrcs::core::PluginFile;
    let mut hedr = vec![0; 300];
    hedr[..4].copy_from_slice(&1.3f32.to_le_bytes());
    let body = sub(b"HEDR", &hedr);
    let mut bytes = b"TES3".to_vec();
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend(body);
    let mut file = PluginFile::from_bytes("ascii.esp", bytes, None).unwrap();
    let index = file.insert_new(0, serde_json::json!({
        "type": "Activator", "flags": "", "script": "", "id": "furn_workbench", "name": "Верстак", "mesh": "test\\workbench.nif"
    })).unwrap();
    assert_eq!(file.record_json(index).unwrap()["name"], "Верстак");
    let reopened = PluginFile::from_bytes("ascii.esp", file.to_bytes(), None).unwrap();
    assert_eq!(reopened.record_json(1).unwrap()["name"], "Верстак");
}


#[test]
fn json_conversion_uses_current_dates_even_when_replacing_an_old_plugin() {
    use std::{fs, time::{Duration, SystemTime}};
    let dir = std::env::temp_dir().join(format!("mfrcs-json-date-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let src = dir.join("input.esp");
    let json = dir.join("output.json");
    let out = dir.join("output.esp");
    let args = |command: &str, from: &std::path::Path, to: &std::path::Path, options: &[&str]| {
        let mut a = vec![String::new(), command.into(), from.to_string_lossy().into_owned(), to.to_string_lossy().into_owned()];
        a.extend(options.iter().map(|s| s.to_string()));
        a
    };
    fs::write(&src, plugin(10, 0., None)).unwrap();
    mfrjson::to_json(&args("to-json", &src, &json, &["--mtime", "2026-11-18T17:15:00Z"]));
    mfrjson::to_plugin(&args("to-plugin", &json, &out, &["--file-date", "original"]));
    let old = fs::metadata(&out).unwrap();
    assert!(old.modified().unwrap() < SystemTime::now() - Duration::from_secs(60));
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        fs::OpenOptions::new().write(true).open(&out).unwrap()
            .set_times(fs::FileTimes::new().set_created(old.modified().unwrap())).unwrap();
    }
    let started = SystemTime::now();
    mfrjson::to_plugin(&args("to-plugin", &json, &out, &["--file-date", "now"]));
    let meta = fs::metadata(&out).unwrap();
    let near = |time| time >= started - Duration::from_secs(2) && time <= SystemTime::now() + Duration::from_secs(2);
    assert!(near(meta.modified().unwrap()));
    #[cfg(windows)]
    assert!(near(meta.created().unwrap()));
    for file in [src, json, out] { fs::remove_file(file).unwrap(); }
    fs::remove_dir(dir).unwrap();
}
