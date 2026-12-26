//! Exercise GUI save boundaries without opening a native window or touching game files.
use super::{dialogue::Work, ui::App};
use mfrcs::core::PluginFile;

pub(super) fn app() -> App {
    let ctx = eframe::CreationContext::_new_kittest(eframe::egui::Context::default());
    let mut app = App::new(&ctx, vec![]);
    let mut h = vec![0u8; 300]; h[..4].copy_from_slice(&1.3f32.to_le_bytes());
    let mut body = b"HEDR".to_vec(); body.extend(300u32.to_le_bytes()); body.extend(h);
    let mut bytes = b"TES3".to_vec(); bytes.extend((body.len() as u32).to_le_bytes()); bytes.extend([0; 8]); bytes.extend(body);
    let mut file = PluginFile::from_bytes("audit.esp", bytes, Some("windows-1251")).unwrap();
    file.insert_new(0, serde_json::json!({"type":"GlobalVariable", "id":"audit", "flags":"", "value":{"type":"Long","data":1}})).unwrap();
    let file = PluginFile::from_bytes("audit.esp", file.to_bytes(), Some("windows-1251")).unwrap();
    app.files = vec![file]; app.active = Some(0); app.new_plugin = false; app.rebuild();
    app
}

#[test]
fn reverting_restores_record_and_topic_master_values_while_preserving_new_responses() {
    use mfrcs::core::key_of;
    use serde_json::json;

    let mut app = app();
    let build_file = |name, number, topic_flags, text, add_info| {
        let mut file = PluginFile::from_bytes(name, app.files[0].to_bytes(), Some("windows-1251")).unwrap();
        let mut glob = file.record_json(1).unwrap();
        glob["value"]["data"] = json!(number);
        file.commit(1, glob).unwrap();
        let dial = file.insert_new(1, json!({"type":"Dialogue", "flags":topic_flags,
            "id":"A test topic", "dialogue_type":"Topic"})).unwrap();
        let insert = |file: &mut PluginFile, after, id, prev, next, text| {
            file.insert_new(after, json!({
                "type": "DialogueInfo", "flags": "", "id": id, "prev_id": prev, "next_id": next,
                "data": {"dialogue_type":"Topic", "disposition":0, "speaker_rank":-1, "speaker_sex":"Any", "player_rank":-1},
                "speaker_id":"", "speaker_race":"", "speaker_class":"", "speaker_faction":"",
                "speaker_cell":"", "player_faction":"", "sound_path":"", "text":text,
                "quest_state":null, "filters":[], "script_text":""
            })).unwrap()
        };
        let response = insert(&mut file, dial, "100", "", "200", text);
        if add_info { insert(&mut file, response, "200", "100", "", "New response"); }
        PluginFile::from_bytes(name, file.to_bytes(), Some("windows-1251")).unwrap()
    };
    let base = build_file("master.esm", 2, "", "First value", false);
    let middle = build_file("later.esm", 3, "", "Inherited response", false);
    let active = build_file("working.esp", 4, "BLOCKED", "Changed response", true);
    app.files = vec![base, middle, active];
    app.active = Some(2);
    app.st.hl_mod = true;
    app.rebuild();
    app.load_topic(2, 2);

    assert!(app.revert_override(2, 1));
    assert_eq!(app.win[&key_of(&app.files[2].recs[1])], (1, 1));
    app.do_undo();
    assert_eq!(app.win[&key_of(&app.files[2].recs[1])], (2, 1));
    app.do_redo();

    assert!(app.revert_override(2, 2));
    assert_eq!(app.files[2].raw(2), app.files[1].raw(2));
    assert_eq!(app.hl_kind(2, 2), 1); // The active INFO records still belong to this topic.
    assert_eq!(app.dial_children(2, 2), vec![3, 4]);
    assert!(app.revert_override(2, 3));
    assert!(!app.revert_override(2, 4));
    assert_eq!(app.topic_infos, vec![(1, 3), (2, 4)]);
    assert_eq!(app.files[1].record_json(3).unwrap()["text"], "Inherited response");

    let saved = PluginFile::from_bytes("saved.esp", app.files[2].to_bytes(), Some("windows-1251")).unwrap();
    assert_eq!(saved.recs.iter().skip(1).map(|r| r.tag).collect::<Vec<_>>(), vec![*b"DIAL", *b"INFO"]);
    assert_eq!(saved.record_json(2).unwrap()["text"], "New response");
    app.files[2] = saved;
    app.rebuild();
    assert_eq!(app.files[2].raw(1), app.files[1].raw(2));
    assert_eq!(app.hl_kind(2, 1), 1);
    assert_eq!(app.hl_kind(1, 2), 0);
}

#[test]
#[ignore = "requires the MFR masters and Doors of Oblivion plugin"]
fn doors_dialogue_topics_keep_their_green_highlight_on_load() {
    use eframe::egui::{self, epaint::Shape};

    let dir = std::env::var("MFRCS_AUDIT_DATA").unwrap();
    let mut app = app();
    app.files = ["Morrowind.esm", "Tribunal.esm", "Bloodmoon.esm", "EDIT_The Doors of Oblivion 1.4_RUS.esp"]
        .iter().map(|name| {
            let path = std::path::Path::new(&dir).join(name);
            PluginFile::open(path.to_str().unwrap(), Some("windows-1251")).unwrap()
        }).collect();
    app.active = Some(3);
    app.st.hl_mod = true;
    app.rebuild();
    let green = App::hl_color(1, false).unwrap();
    let ctx = egui::Context::default();
    ctx.set_visuals(egui::Visuals::light());
    for only_modified in [false, true] {
        app.dl.only_mod = only_modified;
        for topic in ["вампиры", "выпивка"] {
            app.dl.topic_filter = topic.into();
            let frame = ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| { app.dialogue_ui(ui); });
            });
            let label = format!("{topic} *");
            let pos = frame.shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                _ => None,
            }).expect("the active topic is listed");
            assert!(frame.shapes.iter().any(|shape| matches!(&shape.shape,
                Shape::Rect(rect) if rect.fill == green && rect.rect.contains(pos))),
                "topic {topic} is not green, only modified: {only_modified}");
        }
    }
    assert_eq!(app.files[3].modified_count(), 0);
}

fn verify_ref_reserve_on_save(mut app: App, expected: u64) {
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};
    let cells = |file: &PluginFile| file.recs.iter().enumerate()
        .filter(|(_, r)| r.tag == *b"CELL").map(|(i, _)| file.raw(i).to_vec()).collect::<Vec<_>>();
    let before = cells(&app.files[0]);
    app.rebuild();
    app.recount_max_ref();
    assert_eq!(app.max_ref, expected);
    assert_eq!(app.new_refs, 0);
    let path = std::env::temp_dir().join(format!(
        "mfrcs-ref-reserve-{}-{}.esp", std::process::id(),
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    app.do_save(Some(path.to_string_lossy().into_owned()));
    assert_eq!(mfrjson::max_ref_index(path.to_str().unwrap()), Some(expected));
    let saved = PluginFile::open(path.to_str().unwrap(), Some("windows-1251")).unwrap();
    assert_eq!(cells(&saved), before);
    assert_eq!(saved.recs.iter().filter(|r| r.tag == *b"GLOB" && r.id.eq_ignore_ascii_case("MWSE_MAX_REF_INDEX")).count(), 1);
    fs::remove_file(path).unwrap();
}

#[test]
fn resaving_existing_own_refs_creates_a_reserve_without_renumbering() {
    let mut app = app();
    fn sub(body: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) {
        body.extend(tag);
        body.extend((data.len() as u32).to_le_bytes());
        body.extend(data);
    }
    let mut body = Vec::new();
    sub(&mut body, b"NAME", b"test cell\0");
    sub(&mut body, b"DATA", &[0; 12]);
    for (num, id) in [(37753_u32, &b"crate\0"[..]), (0x01ff_ffff, &b"master crate\0"[..])] {
        sub(&mut body, b"FRMR", &num.to_le_bytes());
        sub(&mut body, b"NAME", id);
        sub(&mut body, b"DATA", &[0; 24]);
    }
    let mut bytes = app.files[0].to_bytes();
    bytes.extend(b"CELL");
    bytes.extend((body.len() as u32).to_le_bytes());
    bytes.extend([0; 8]);
    bytes.extend(body);
    app.files[0] = PluginFile::from_bytes("audit.esp", bytes, Some("windows-1251")).unwrap();
    verify_ref_reserve_on_save(app, 37753);
}

#[test]
#[ignore = "requires the path to the Doors of Oblivion plugin"]
fn resaving_doors_of_oblivion_creates_the_ref_reserve() {
    let path = std::env::var("MFRCS_AUDIT_REF_GLOB").unwrap();
    let mut app = app();
    assert_eq!(mfrjson::max_ref_index(&path), None);
    app.files[0] = PluginFile::open(&path, Some("windows-1251")).unwrap();
    verify_ref_reserve_on_save(app, 37753);
    assert_eq!(mfrjson::max_ref_index(&path), None);
}

#[test]
fn failed_dialogue_commit_preserves_the_work_and_blocks_saving() {
    let mut app = app();
    let mut value = app.files[0].record_json(1).unwrap();
    value["value"]["data"] = "invalid integer".into();
    app.dl.work = Some(Work { f: 0, r: 1, id: "audit".into(), v: value.clone(), dirty: true });
    assert!(!app.dl_flush());
    assert_eq!(app.dl.work.as_ref().unwrap().v, value);
    let before = app.files[0].raw(1).to_vec();
    let invalid_path = std::env::temp_dir().join(format!("mfrcs-no-save-{}.esp", std::process::id()));
    assert!(!invalid_path.exists());
    app.do_save(Some(invalid_path.to_string_lossy().into()));
    assert!(!invalid_path.exists());
    assert_eq!(app.files[0].raw(1), before);
    assert!(app.dl.work.as_ref().unwrap().dirty);
    app.dl.work.as_mut().unwrap().v["value"]["data"] = 2.into();
    assert!(app.dl_flush());
    assert!(app.dl.work.is_none());
    assert_eq!(app.files[0].record_json(1).unwrap()["value"]["data"], 2);
}

#[test]
fn failed_grid_commit_stays_editable_until_explicit_discard() {
    let mut app = app();
    let mut pg = mfrcs::pgrid::PGrid::new(false, (0, 0), "audit_cell");
    pg.pts = vec![[0; 3]; 257]; pg.edges = (1..=256).map(|n| (0, n)).collect();
    app.r3.pg = vec![pg]; app.r3.pg_edit = true;
    let count = app.files[0].recs.len();
    app.pg_commit(vec![(0, 0)]);
    assert_eq!(app.r3.pg_dirty, vec![(0, 0)]);
    assert!(app.r3.pg_error && !app.r3.reload);
    app.pg_stop(true);
    assert!(app.r3.pg_edit);
    assert_eq!(app.files[0].recs.len(), count);
    app.pg_stop(false);
    assert!(!app.r3.pg_edit && app.r3.pg_dirty.is_empty());
}

#[test]
fn failed_land_commit_keeps_the_working_data() {
    let mut app = app();
    app.r3.land_edit = true; app.r3.land_dirty = vec![(1, 2)]; app.r3.land_dh = vec![(1, 2)];
    app.r3.land_over.insert((1, 2), vec![10.0; 65 * 65]);
    app.land_stop(true); // no source LAND record: this cannot be committed
    assert!(app.r3.land_edit && !app.r3.reload);
    assert_eq!(app.r3.land_dirty, vec![(1, 2)]);
    assert!(app.r3.land_over.contains_key(&(1, 2)));
    app.land_stop(false);
    assert!(!app.r3.land_edit && app.r3.land_dirty.is_empty() && app.r3.land_over.is_empty());
}

#[test]
fn winner_lookup_uses_the_same_unicode_case_rules_as_the_record_index() {
    let mut app = app();
    let r = app.files[0].insert_new(0, serde_json::json!({"type":"GlobalVariable", "id":"Большой_ID", "flags":"", "value":{"type":"Long","data":1}})).unwrap();
    app.rebuild();
    assert_eq!(app.find_winner(b"GLOB", "большой_id"), Some((0, r)));
}

#[test]
fn top_writes_deduplicate_the_batch_and_do_not_ignore_read_errors() {
    use std::{fs, time::{SystemTime, UNIX_EPOCH}};
    let dir = std::env::temp_dir().join(format!("mfrcs-top-{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
    fs::create_dir(&dir).unwrap();
    let mut app = app(); let path = dir.join("audit.top");
    let lines = vec![("Балмора".into(), "Balmora".into()); 2];
    assert_eq!(app.hl_write_top(&path, &lines).unwrap(), 1);
    assert_eq!(app.hl_write_top(&path, &lines).unwrap(), 0);
    assert!(app.hl_write_top(&dir, &lines).is_err());
    assert_eq!(encoding_rs::WINDOWS_1251.decode(&fs::read(path).unwrap()).0, "Балмора\tBalmora\r\n");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "requires MFRCS_AUDIT_PLUGIN and an explicit layout report path"]
fn real_forms_headless() {
    use std::collections::BTreeMap;
    let path = std::env::var("MFRCS_AUDIT_PLUGIN").expect("set a read-only fixture path");
    std::env::var("MFRCS_AUTOTEST").expect("set the layout report path");
    let ctx = eframe::egui::Context::default();
    let creation = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = App::new(&creation, vec![]);
    app.st.sep_windows = false;
    app.files = vec![PluginFile::open(&path, Some("windows-1251")).unwrap()];
    app.active = None;
    app.rebuild();
    super::i18n::set_ru(std::env::var("MFRCS_AUDIT_LANG").as_deref() == Ok("ru"));
    app.apply_style(&ctx);
    super::dialogs::LAYOUT_LOG.with(|enabled| enabled.set(true));
    let mut records = BTreeMap::new();
    for (i, record) in app.files[0].recs.iter().enumerate() { records.entry(record.tag).or_insert(i); }
    let mut forms = 0;
    for (tag, record) in records {
        app.dlgs.clear(); app.pending.clear(); app.dl_views.clear();
        app.open_editor(0, record);
        app.do_script_req(&ctx);
        let pending = std::mem::take(&mut app.pending);
        assert!(!pending.is_empty(), "no form for {}", String::from_utf8_lossy(&tag));
        for mut dlg in pending {
            for _ in 0..3 {
                let input = eframe::egui::RawInput {
                    screen_rect: Some(eframe::egui::Rect::from_min_size(eframe::egui::Pos2::ZERO, eframe::egui::vec2(dlg.size[0], dlg.size[1]))),
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    eframe::egui::CentralPanel::default().show(ctx, |ui| app.draw_dlg(ctx, Some(ui), &mut dlg));
                });
            }
            forms += 1;
        }
        println!("rendered {}", String::from_utf8_lossy(&tag));
    }
    assert_eq!(app.files[0].modified_count(), 0, "rendering must not change plugin records");
    println!("Rendered {forms} forms without a native window; plugin remains unchanged");
    super::dialogs::LAYOUT_LOG.with(|enabled| enabled.set(false));
}


#[test]
fn object_window_selects_ranges_and_toggles_filter_results() {
    use eframe::egui::{self, Event, Modifiers, PointerButton};
    let mut app = app();
    app.st.tiles = false;
    for id in ["crate_a", "crate_b", "crate_c", "lantern", "anchor", "Алтарь", "Адаптер", "Балка"] {
        app.files[0].insert_new(0, serde_json::json!({
            "type": "Static", "id": id, "flags": "", "mesh": "test.nif"
        })).unwrap();
    }
    app.rebuild();
    app.cur_tab = app.tabs.iter().position(|tab| tab.tag == *b"STAT").unwrap();
    app.filter = "crate".into();
    let ctx = egui::Context::default();
    let frame = |app: &mut App, events, modifiers| ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 650.0))),
        events, modifiers, ..Default::default()
    }, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.object_window(ui));
    });
    fn position(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        fn find(shape: &egui::Shape, label: &str) -> Option<egui::Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos + text.galley.size() * 0.5),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| find(shape, label)),
                _ => None,
            }
        }
        output.shapes.iter().find_map(|shape| find(&shape.shape, label)).unwrap_or_else(|| panic!("missing {label}"))
    }
    let click = |pos, modifiers| vec![
        Event::PointerMoved(pos),
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers },
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers },
    ];
    frame(&mut app, vec![], Modifiers::NONE);
    let drawn = frame(&mut app, vec![], Modifiers::NONE);
    let a = position(&drawn, "crate_a");
    let b = position(&drawn, "crate_b");
    let c = position(&drawn, "crate_c");
    frame(&mut app, click(a, Modifiers::NONE), Modifiers::NONE);
    frame(&mut app, click(c, Modifiers::SHIFT), Modifiers::SHIFT);
    assert_eq!(app.msel.1.len(), 3);

    let ctrl = Modifiers { ctrl: true, command: true, ..Modifiers::NONE };
    frame(&mut app, click(b, ctrl), ctrl);
    assert_eq!(app.msel.1.len(), 2);
    assert!(app.msel.1.iter().all(|&(f, r)| app.files[f].recs[r].id != "crate_b"));

    frame(&mut app, vec![Event::Key {
        key: egui::Key::A, physical_key: None, pressed: true, repeat: false, modifiers: ctrl,
    }], ctrl);
    assert_eq!(app.msel.1.len(), 3);

    let t = |label| super::i18n::tl(label);
    let choose = position(&drawn, t("Select results"));
    frame(&mut app, click(choose, Modifiers::NONE), Modifiers::NONE);
    assert!(app.obj_bulk);
    assert_eq!(app.msel.1.len(), 3);
    assert!(app.msel.1.iter().all(|&(f, r)| app.files[f].recs[r].id.starts_with("crate_")));

    let drawn = frame(&mut app, vec![], Modifiers::NONE);
    let reset = position(&drawn, t("Clear filter"));
    frame(&mut app, click(reset, Modifiers::NONE), Modifiers::NONE);
    assert!(app.filter.is_empty());
    assert!(app.msel.1.is_empty());
    assert!(app.sel.is_none());
    assert!(!app.obj_bulk);

    let drawn = frame(&mut app, vec![], Modifiers::NONE);
    let row = position(&drawn, "lantern");
    frame(&mut app, click(row, Modifiers::NONE), Modifiers::NONE);
    for (letter, expected) in [("A", "anchor"), ("а", "Адаптер"), ("А", "Алтарь"), ("Б", "Балка")] {
        frame(&mut app, vec![Event::Text(letter.into())], Modifiers::NONE);
        let (f, r) = app.sel.unwrap();
        assert_eq!(app.files[f].recs[r].id, expected);
    }
}


#[test]
fn form_placement_uses_center_or_cascade_for_new_windows() {
    use super::ui::Kind;
    use eframe::egui;
    for centered in [false, true] {
        let mut app = app();
        app.st.sep_windows = false;
        app.st.center_forms = centered;
        app.open_dlg("First", [400.0, 300.0], Kind::Info(vec!["A".into()]));
        app.open_dlg("Second", [400.0, 300.0], Kind::Info(vec!["B".into()]));
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
        for _ in 0..5 {
            let input = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let _ = ctx.run(input, |ctx| app.show_dialogs(ctx));
        }
        let [first, second] = &app.dlgs[..] else { panic!("expected two form windows") };
        let (a, b) = (first.pos.unwrap(), second.pos.unwrap());
        if centered {
            assert!(a.distance(b) <= 2.0, "centers differ: {a:?} vs {b:?}");
            let center = a + first.emb_size.unwrap() * 0.5 + egui::vec2(0.0, 15.0);
            assert!(center.distance(screen.center()) <= 24.0, "{center:?}");
        } else {
            assert!((b - a - egui::vec2(40.0, 40.0)).length() <= 2.0, "{a:?} vs {b:?}");
        }
    }
}


#[test]
fn cell_view_and_dialogue_receive_cyrillic_typeahead() {
    use eframe::egui::{self, Event};
    let mut app = app();
    for name in ["Abaelun Mine", "Addamasartus", "Bal Fell", "Зал", "Руины"] {
        app.files[0].insert_new(0, serde_json::json!({
            "type": "Cell", "flags": "", "name": name,
            "data": { "flags": "IS_INTERIOR", "grid": [0, 0] },
            "references": []
        })).unwrap();
        app.files[0].insert_new(0, serde_json::json!({
            "type": "Dialogue", "flags": "", "id": name, "dialogue_type": "Topic"
        })).unwrap();
    }
    app.rebuild();
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400.0, 900.0));
    let ctx = egui::Context::default();
    for (t, dialogue, typed, expected) in [
        (1.0, false, "A", "Abaelun Mine"), (1.1, false, "ddam", "Addamasartus"),
        (3.0, false, "ру", "Руины"), (3.1, false, "ины", "Руины"),
        (4.0, true, "B", "Bal Fell"), (4.1, true, "з", "Зал"),
    ] {
        let id = if dialogue { egui::Id::new(("dl_topic_list", app.dl_uid)) } else { egui::Id::new("cv_grid1") };
        ctx.data_mut(|d| d.insert_temp(super::grid::active_id(), id.value()));
        let input = egui::RawInput { time: Some(t), screen_rect: Some(screen), events: vec![Event::Text(typed.into())], ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if dialogue { app.dialogue_ui(ui); } else { app.cell_view(ui); }
            });
        });
        let (fi, ri) = if dialogue { app.topic } else { app.cv_sel }.expect("letter selects a row");
        assert_eq!(app.files[fi].recs[ri].id, expected);
    }
    // окно «New Topic»: буквы сразу идут в поле, а не в список тем; Enter создает тему, Esc закрывает окно
    let key = |key| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    let mut frame = |app: &mut super::ui::App, t: f64, events: Vec<Event>| {
        let input = egui::RawInput { time: Some(t), screen_rect: Some(screen), events, ..Default::default() };
        let _ = ctx.run(input, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { app.dialogue_ui(ui); }); });
    };
    let before = app.topic;
    app.dl.new_topic = Some(String::new());
    frame(&mut app, 6.0, vec![]);
    frame(&mut app, 6.1, vec![Event::Text("Ба".into())]);
    frame(&mut app, 6.2, vec![Event::Text("за".into())]);
    assert_eq!(app.dl.new_topic.as_deref(), Some("База"));
    assert_eq!(app.topic, before);
    frame(&mut app, 6.3, vec![key(egui::Key::Escape)]);
    assert!(app.dl.new_topic.is_none());
    assert_eq!(app.topic, before);
    app.dl.new_topic = Some(String::new());
    frame(&mut app, 7.0, vec![]);
    frame(&mut app, 7.1, vec![Event::Text("База".into())]);
    frame(&mut app, 7.2, vec![key(egui::Key::Enter)]);
    let (fi, ri) = app.topic.expect("the new topic is selected");
    assert_eq!(app.files[fi].recs[ri].id, "База");
}

#[test]
#[ignore = "requires the local Morrowind Data Files"]
fn renders_real_iron_bump_and_poses_equipped_npc() {
    let meshes = std::path::PathBuf::from(std::env::var_os("MFRCS_TEST_MESHES").unwrap());
    let data = meshes.parent().unwrap();
    let game = data.parent().unwrap();
    let bytes = std::fs::read(meshes.join(r"MFR\o\contain_rock_iron_1.nif")).unwrap();
    let parts = super::nifview::extract(&bytes, false).unwrap();
    let iron = parts.iter().find(|p| p.env.is_some()).expect("reflected iron mesh");
    let bump = iron.bump.as_ref().expect("bump texture is carried through to rendering");
    assert!(bump.map.texture.to_ascii_lowercase().ends_with("rock_iron_tx_1_bmp.dds"));
    assert_eq!(bump.map.uv.len(), iron.v.len());
    assert_eq!(bump.luma, [1.0, 0.0]);
    let mut app = app();
    app.assets = super::assets::Assets::new(game.into());
    let tex = app.assets.rgba("Textures", &bump.map.texture[9..]).expect("actual DXT1 bump map");
    let dark = tex.rgba.chunks_exact(4).filter(|p| p[2] < 10).count();
    let bright = tex.rgba.chunks_exact(4).filter(|p| p[2] > 60).count();
    assert!(dark > 1000 && bright > 1000);

    let master = data.join("Morrowind.esm");
    app.files = vec![PluginFile::open(master.to_str().unwrap(), Some("windows-1251")).unwrap()];
    app.rebuild();
    let mut scene = std::mem::take(&mut app.r3);
    let a = app.npc_parts(&mut scene, "fargoth", Some(3));
    let b = app.npc_parts(&mut scene, "fargoth", Some(17));
    assert!(a.len() > 3 && b.len() == a.len());
    assert!(a.iter().zip(&b).any(|(a, b)| a.v != b.v));
}


#[test]
#[ignore = "requires local MFR files"]
fn banalz_idle_preserves_the_scale_of_the_assembled_actor() {
    let meshes = std::path::PathBuf::from(std::env::var_os("MFRCS_TEST_MESHES").unwrap());
    let data = meshes.parent().unwrap();
    let mut app = app();
    app.assets = super::assets::Assets::new(data.parent().unwrap().to_owned());
    app.files = ["Morrowind.esm", "Tribunal.esm", "Bloodmoon.esm", "MFR.esm", "EDIT_Morrowind.esp"]
        .into_iter().map(|name| PluginFile::open(data.join(name).to_str().unwrap(), Some("windows-1251")).unwrap()).collect();
    app.rebuild();
    let mut scene = std::mem::take(&mut app.r3);
    let bounds = |parts: &[super::nifview::RawPart]| {
        let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for v in parts.iter().flat_map(|p| &p.v) {
            for i in 0..3 { assert!(v[i].is_finite()); low[i] = low[i].min(v[i]); high[i] = high[i].max(v[i]); }
        }
        (low, high)
    };
    let baseline = app.npc_parts(&mut scene, "Banalz", None);
    assert!(baseline.len() > 2);
    let (lo, hi) = bounds(&baseline);
    let mut moving = false;
    let mut first = None;
    for frame in [0, 10, 20, 30, 60, 90] {
        let parts = app.npc_parts(&mut scene, "Banalz", Some(frame));
        assert_eq!(parts.len(), baseline.len());
        let (a, b) = bounds(&parts);
        assert!(a[2] > lo[2] - 30.0 && b[2] < hi[2] + 30.0, "rest {lo:?}..{hi:?}, idle {a:?}..{b:?}");
        assert!(b[2] - a[2] > (hi[2] - lo[2]) * 0.65, "actor flattened: {a:?}..{b:?}");
        let verts: Vec<_> = parts.into_iter().map(|p| p.v).collect();
        if let Some(first) = &first { moving |= first != &verts; } else { first = Some(verts); }
    }
    assert!(moving, "Banalz's idle should advance");
}

#[test]
fn reopening_menu_tools_raises_existing_forms_and_preserves_input() {
    let mut app = app();
    let ctx = eframe::egui::Context::default();
    let size = [530., 230.];
    app.open_find(&ctx);
    let find_uid = app.pending[0].uid;
    if let super::ui::Kind::Find(query) = &mut app.pending[0].kind {
        *query = "still editing".into();
    }
    app.open_find(&ctx);
    assert_eq!(app.pending.len(), 1);
    assert_eq!(app.raise_req, [find_uid]);
    assert!(matches!(&app.pending[0].kind, super::ui::Kind::Find(query) if query == "still editing"));

    use super::ui::Kind;
    app.open_tool(Kind::Search, "Text Finder", size);
    let search_uid = app.pending[1].uid;
    app.open_tool(Kind::Search, "Text Finder", size);
    assert_eq!(app.pending.len(), 2);
    assert_eq!(app.raise_req, [find_uid, search_uid]);

    app.st.sep_windows = false;
    for dlg in &mut app.pending { dlg.pinned = false; }
    app.raise_req.clear();
    let frame = |app: &mut App| {
        let _ = ctx.run(eframe::egui::RawInput::default(), |ctx| app.show_dialogs(ctx));
    };
    let top = |app: &App| {
        let ids: Vec<_> = app.dlgs.iter().map(|d| {
            let generation: u32 = ctx.data(|data| data.get_temp(eframe::egui::Id::new(("lay_gen", d.uid)))).unwrap_or_default();
            (eframe::egui::Id::new(("emb", d.uid, false, generation)), d.uid)
        }).collect();
        ctx.memory(|memory| memory.layer_ids().filter_map(|layer| {
            ids.iter().find(|(id, _)| *id == layer.id).map(|(_, uid)| *uid)
        }).last())
    };
    for _ in 0..6 { frame(&mut app); }
    assert_eq!(top(&app), Some(search_uid));
    app.open_find(&ctx);
    for _ in 0..4 { frame(&mut app); }
    assert_eq!(top(&app), Some(find_uid));

    app.files.clear();
    app.dlgs.clear();
    app.open_find(&ctx);
    assert!(app.pending.is_empty());
}

#[test]
fn preferences_keeps_nifskope_and_ok_in_first_view() {
    use eframe::egui::{self, epaint::Shape};
    let mut app = app();
    for (w, h) in [(1320.,780.), (1056.,624.), (880.,520.)] {
        let ctx = egui::Context::default();
        let out = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w,h))),
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| { app.prefs_dialog(ui); });
        });
        for label in ["NifSkope", "OK"] {
            assert!(out.shapes.iter().any(|s| {
                fn has(shape: &Shape, label: &str, clip: egui::Rect) -> bool {
                    match shape {
                        Shape::Text(t) => t.galley.text() == label && clip.contains_rect(t.galley.rect.translate(t.pos.to_vec2())),
                        Shape::Vec(v) => v.iter().any(|s| has(s, label, clip)),
                        _ => false,
                    }
                }
                has(&s.shape, label, s.clip_rect)
            }), "{label} is clipped at {w}x{h}");
        }
    }
}

#[test]
fn saves_reject_stale_active_files_and_other_loaded_plugins() {
    use std::fs;
    let mut app = app();
    let dir = std::env::temp_dir().join(format!("mfrcs-stale-save-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("active.esp");
    let other = dir.join("master.esm");
    let original = app.files[0].bytes.to_vec();
    fs::write(&path, &original).unwrap();
    fs::write(&other, &original).unwrap();
    app.files = vec![
        PluginFile::open(path.to_str().unwrap(), Some("windows-1251")).unwrap(),
        PluginFile::open(other.to_str().unwrap(), Some("windows-1251")).unwrap(),
    ];
    app.rebuild();
    let mut value = app.files[0].record_json(1).unwrap();
    value["value"]["data"] = 5.into();
    app.files[0].commit(1, value).unwrap();
    assert!(!app.do_save(Some(other.to_string_lossy().into_owned())));
    assert_eq!(fs::read(&other).unwrap(), original);
    fs::write(&path, b"external replacement").unwrap();
    assert!(!app.do_save(None));
    assert_eq!(fs::read(&path).unwrap(), b"external replacement");
    assert!(app.has_unsaved());
    assert_eq!(app.files[0].record_json(1).unwrap()["value"]["data"], 5);
    fs::remove_file(path).unwrap();
    fs::remove_file(other).unwrap();
    fs::remove_dir(dir).unwrap();
}

#[test]
fn resource_search_tools_open_independently_without_duplicate_windows() {
    use super::ui::Kind;

    for first in [true, false] {
        let mut app = app();
        app.open_resource_search(first);
        app.dlgs.append(&mut app.pending);
        app.open_resource_search(first);
        assert!(app.pending.is_empty());

        app.open_resource_search(!first);
        app.open_resource_search(!first);
        assert_eq!(app.pending.len(), 1);
        assert_ne!(app.dlgs[0].uid, app.pending[0].uid);
        assert!(matches!(&app.dlgs[0].kind, Kind::ResourceSearch(win) if win.missing == first));
        assert!(matches!(&app.pending[0].kind, Kind::ResourceSearch(win) if win.missing != first));
    }
}

#[test]
fn object_window_selects_multi_character_ids_in_both_modes() {
    use eframe::egui;
    for tiles in [false, true] {
        let mut app = app();
        app.st.tiles = tiles;
        app.cur_tab = app.tabs.iter().position(|t| t.tag == *b"STAT").unwrap();
        for id in ["AM_CamonnaKnifeBracer", "AM_Tankard", "adamantium_pauldron_right"] {
            app.files[0].insert_new(0, serde_json::json!({
                "type": "Static", "flags": "", "id": id, "mesh": ""
            })).unwrap();
        }
        app.rebuild();
        let key = egui::Id::new(("obj_grid", app.cur_tab));
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(super::grid::active_id(), key.value()));
        for (time, text, expected) in [(1., "AM_", "AM_CamonnaKnifeBracer"), (1.1, "Tank", "AM_Tankard"), (3., "adaman", "adamantium_pauldron_right")] {
            let input = egui::RawInput {
                time: Some(time), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1000., 700.))),
                events: vec![egui::Event::Text(text.into())], ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.object_window(ui));
            });
            let (file, rec) = app.sel.unwrap();
            assert_eq!(app.files[file].recs[rec].id, expected);
        }
    }
}

#[test]
fn dialogue_landscape_and_layers_draw_pin_in_embedded_windows() {
    use eframe::egui::{self, epaint::Shape};
    use super::ui::Kind;

    for (name, kind) in [("Dialogue", Kind::Dialogue), ("Landscape Edit Settings", Kind::Land), ("Layers", Kind::Layers)] {
        let mut app = app();
        app.st.sep_windows = false;
        app.st.pin_default = true;
        app.open_dlg(name, [700., 600.], kind);
        let ctx = egui::Context::default();
        let mut pin_found = false;
        for _ in 0..4 {
            let out = ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
                ..Default::default()
            }, |ctx| app.show_dialogs(ctx));
            pin_found |= out.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text() == super::i18n::tl("Pin")));
        }
        assert!(pin_found, "missing Pin in {name}");
        assert!(app.dlgs[0].pinned);
    }
}

#[test]
fn modified_greeting_hides_master_responses_without_changing_the_chain() {
    use eframe::egui::{self, epaint::Shape};
    let mut app = app();
    let file = |name, id: &str, prev: &str, next: &str, line: &str| {
        let mut file = PluginFile::from_bytes(name, app.files[0].to_bytes(), Some("windows-1251")).unwrap();
        let dial = file.insert_new(0, serde_json::json!({
            "type": "Dialogue", "flags": "", "id": "Greeting 5", "dialogue_type": "Greeting"
        })).unwrap();
        file.insert_new(dial, serde_json::json!({
            "type": "DialogueInfo", "flags": "", "id": id, "prev_id": prev, "next_id": next,
            "data": { "dialogue_type": "Greeting", "disposition": 0, "speaker_rank": -1, "speaker_sex": "Any", "player_rank": -1 },
            "speaker_id": "", "speaker_race": "", "speaker_class": "", "speaker_faction": "",
            "speaker_cell": "", "player_faction": "", "sound_path": "", "text": line,
            "quest_state": null, "filters": [], "script_text": ""
        })).unwrap();
        (file, dial)
    };
    let (master, _) = file("master.esm", "100", "", "200", "Master greeting");
    let (plugin, dial) = file("plugin.esp", "200", "100", "", "Plugin greeting");
    app.files = vec![master, plugin];
    app.active = Some(1);
    app.rebuild();
    app.dl.tab = 2;
    app.load_topic(1, dial);
    let chain = app.topic_infos.clone();
    assert_eq!(chain.len(), 2);
    let original_bytes: Vec<_> = app.files.iter().map(PluginFile::to_bytes).collect();
    let ctx = egui::Context::default();
    for only_mod in [false, true, false] {
        app.dl.only_mod = only_mod;
        let out = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
            ..Default::default()
        }, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { app.dialogue_ui(ui); }); });
        let shows = |line| out.shapes.iter().any(|shape| matches!(&shape.shape, Shape::Text(text) if text.galley.text().contains(line)));
        assert!(shows("Plugin greeting"));
        assert_eq!(shows("Master greeting"), !only_mod);
        assert_eq!(app.topic_infos, chain);
        assert_eq!(app.files.iter().map(PluginFile::to_bytes).collect::<Vec<_>>(), original_bytes);
    }
}

#[test]
fn collapsed_dialogue_has_no_maximize_response() {
    use eframe::egui;
    use super::ui::Kind;
    let mut app = app();
    app.st.sep_windows = false;
    app.open_dlg("Dialogue", [700., 600.], Kind::Dialogue);
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.);
    let frame = |app: &mut App| {
        let _ = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
            ..Default::default()
        }, |ctx| app.show_dialogs(ctx));
    };
    for _ in 0..5 { frame(&mut app); }
    let uid = app.dlgs[0].uid;
    let gen = ctx.data(|d| d.get_temp::<u32>(egui::Id::new(("lay_gen", uid)))).unwrap_or(0);
    let collapse_id = egui::Id::new(("emb", uid, false, gen)).with("collapsing");
    let maximize_id = egui::Id::new(("maxbtn_i", uid));
    assert!(ctx.read_response(maximize_id).is_some());
    for expanded in [false, true] {
        let mut state = egui::collapsing_header::CollapsingState::load(&ctx, collapse_id).unwrap();
        state.set_open(expanded);
        state.store(&ctx);
        for _ in 0..3 { frame(&mut app); }
        assert_eq!(ctx.read_response(maximize_id).is_some(), expanded);
    }
}

#[test]
fn object_palette_pin_stays_available_after_toggling_visibility() {
    use eframe::egui::{self, epaint::Shape};
    let mut app = app();
    app.st.sep_windows = false;
    app.st.palette = true;
    let ctx = egui::Context::default();
    let draw = |app: &mut App| ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
        ..Default::default()
    }, |ctx| app.object_palette(ctx));
    for visible in [true, false, true] {
        app.st.palette = visible;
        let _ = draw(&mut app);
        let out = draw(&mut app);
        let pin = super::i18n::tl("Pin");
        assert_eq!(out.shapes.iter().any(|s| matches!(&s.shape, Shape::Text(text) if text.galley.text() == pin)), visible);
        assert_eq!(app.st.palette, visible);
    }
}

#[test]
#[ignore = "requires the local MFR master and assets"]
fn cell_status_and_selection_axes_are_drawn_for_a_real_cell() {
    use super::r3math::{mul, sub};
    use eframe::egui::{self, Shape};

    let game = std::path::PathBuf::from(std::env::var("MFRCS_AUDIT_GAME").unwrap());
    let master = game.join("Data Files/Morrowind.esm");
    let mut app = app();
    super::i18n::set_ru(false);
    app.st.sel_style = 1;
    app.files = vec![PluginFile::open(master.to_str().unwrap(), Some("windows-1251")).unwrap()];
    app.active = None;
    app.assets = super::assets::Assets::new(game);
    app.rebuild();
    let (f, r) = app.cell_list().into_iter()
        .find(|&(f, r)| app.files[f].recs[r].id == "Akulakhan's Chamber").unwrap();
    app.r3_load_cell(f, r);
    while app.r3_pump() {}
    let empty_selection = app.r3.cell_stats_text().unwrap();
    assert!(empty_selection.ends_with("Selection: 0 objects, 0 triangles, 0 lights"));
    let models = &app.r3.models;
    let index = app.r3.insts.iter().position(|inst| &inst.tag == b"STAT" && !inst.marker
        && models[inst.model].triangles > 0).unwrap();
    let inst = &app.r3.insts[index];
    let model_triangles = models[inst.model].triangles;
    app.r3.cam.yaw = 0.5;
    app.r3.cam.pitch = -0.3;
    app.r3.cam.pos = sub(inst.pos, mul(app.r3.cam.fwd(), 700.));
    app.r3.sel.insert(index);
    let selected = app.r3.cell_stats_text().unwrap();
    assert!(selected.ends_with(&format!("Selection: 1 objects, {model_triangles} triangles, 0 lights")));
    eprintln!("{selected}");

    let ctx = egui::Context::default();
    let out = ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
        ..Default::default()
    }, |ctx| {
        let bottom = ctx.available_rect().bottom();
        app.status_bar(ctx);
        let height = bottom - ctx.available_rect().bottom();
        assert!((22.0..=30.0).contains(&height), "expected one status row, got {height}");
        egui::CentralPanel::default().show(ctx, |ui| app.render_window(ui));
    });
    for label in ["X", "Y", "Z", selected.as_str()] {
        assert!(out.shapes.iter().any(|shape| matches!(&shape.shape,
            Shape::Text(text) if text.galley.text() == label)), "missing {label}");
    }
}

#[test]
fn palette_set_menu_saves_loads_and_confirms_deletion() {
    use eframe::egui::{self, Event, Modifiers, PointerButton, Shape};
    use super::i18n::tl;

    // свой файл настроек: другие тесты параллельно сохраняют общий MFRCS.ini и могли вернуть удалённый набор
    let ini = std::env::temp_dir().join(format!("mfrcs_palette_sets_{}.ini", std::process::id()));
    let _ = std::fs::remove_file(&ini);
    super::ui::TEST_INI.with(|p| *p.borrow_mut() = Some(ini.clone()));
    let mut app = app();
    app.st.sep_windows = false;
    app.st.palette = true;
    app.st.tiles = true;
    app.st.palette_sets.clear();
    let saved = vec![("audit_wall".to_owned(), *b"STAT")];
    app.palette_items = saved.clone();
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.0);
    let frame = |app: &mut App, events| ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1400., 900.))),
        events, ..Default::default()
    }, |ctx| app.object_palette(ctx));

    let label_pos = |out: &egui::FullOutput, name: &str| out.shapes.iter().find_map(|shape| {
        match &shape.shape {
            Shape::Text(text) if text.galley.text() == name => Some(text.pos + text.galley.size() * 0.5),
            _ => None,
        }
    });
    let click = |app: &mut App, pos| frame(app, vec![
        Event::PointerMoved(pos),
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE },
        Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE },
    ]);
    for _ in 0..4 { frame(&mut app, vec![]); }
    let initial = frame(&mut app, vec![]);
    let sets = label_pos(&initial, tl("Palette sets")).unwrap();
    click(&mut app, sets);
    let mut popup = frame(&mut app, vec![]);
    let field = label_pos(&popup, tl("Set name")).expect("name input");
    click(&mut app, field);
    let name = "Двемерские стены";
    popup = frame(&mut app, vec![Event::Text(name.into())]);
    assert!(label_pos(&popup, name).is_some(), "the popup closed or lost the entered name");
    let save = label_pos(&popup, tl("Save set")).unwrap();
    click(&mut app, save);
    let closed = frame(&mut app, vec![]);
    assert!(label_pos(&closed, tl("Save set")).is_none());
    assert_eq!(app.st.palette_sets[name], saved);

    app.palette_items.clear();
    click(&mut app, sets);
    let popup = frame(&mut app, vec![]);
    let saved_name = label_pos(&popup, name).expect("saved set in the menu");
    click(&mut app, saved_name);
    let closed = frame(&mut app, vec![]);
    assert!(label_pos(&closed, tl("Save set")).is_none());
    assert!(label_pos(&closed, tl("Update set")).is_none());
    assert_eq!(app.palette_items, saved);

    let open_delete = |app: &mut App, attempt: &str| {
        click(app, sets);
        let popup = frame(app, vec![]);
        let pos = label_pos(&popup, name).expect("saved set in the menu");
        frame(app, vec![
            Event::PointerMoved(pos),
            Event::PointerButton { pos, button: PointerButton::Secondary, pressed: true, modifiers: Modifiers::NONE },
            Event::PointerButton { pos, button: PointerButton::Secondary, pressed: false, modifiers: Modifiers::NONE },
        ]);
        let menu = frame(app, vec![]);
        let action = label_pos(&menu, tl("Delete set…")).expect("palette set context menu");
        frame(app, vec![Event::PointerMoved(action)]);
        click(app, action);
        frame(app, vec![]);
        let modal = frame(app, vec![]);
        assert!(label_pos(&modal, tl("Delete this saved palette set?")).is_some(), "confirmation is visible on {attempt}");
        assert!(label_pos(&modal, name).is_some(), "confirmation names the chosen set");
        modal
    };

    let modal = open_delete(&mut app, "first click");
    assert_eq!(app.st.palette_sets[name], saved);
    click(&mut app, label_pos(&modal, tl("Cancel")).expect("cancel deletion"));
    frame(&mut app, vec![]);
    assert_eq!(app.st.palette_sets[name], saved);

    let modal = open_delete(&mut app, "second click");
    click(&mut app, label_pos(&modal, tl("Delete")).expect("confirm deletion"));
    frame(&mut app, vec![]);
    assert!(!app.st.palette_sets.contains_key(name));
    assert_eq!(app.palette_items, saved);
    assert!(!super::ui::Settings::load().palette_sets.contains_key(name));
    let _ = std::fs::remove_file(&ini);
}

#[test]
fn static_tile_size_and_model_filters_share_one_row() {
    use eframe::egui::{self, Shape};

    let mut app = app();
    app.st.tiles = true;
    app.cur_tab = app.tabs.iter().position(|tab| &tab.tag == b"STAT").unwrap();
    let ctx = egui::Context::default();
    let output = ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900., 480.))),
        ..Default::default()
    }, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| app.object_window(ui));
    });
    let label = |names: &[&str]| output.shapes.iter().find_map(|shape| {
        match &shape.shape {
            Shape::Text(text) if names.contains(&text.galley.text()) => Some(text.pos),
            _ => None,
        }
    }).unwrap();
    let size = label(&["Tile size", "Масштаб плиток"]);
    let model_set = label(&["Static set", "Набор моделей"]);
    assert!((size.y - model_set.y).abs() < 1., "{size:?} {model_set:?}");
    assert!(size.x < model_set.x);
}

#[test]
fn object_palette_opens_compact_and_can_shrink_with_records() {
    use eframe::egui::{self, Event, Modifiers, PointerButton};
    for tiles in [false, true] {
        let mut app = app();
        app.st.sep_windows = false;
        app.st.palette = true;
        app.st.tiles = tiles;
        app.st.pin_default = true;
        app.palette_items = (0..40).map(|i| (format!("audit_record_{i}"), *b"STAT")).collect();
        let ctx = egui::Context::default();
        let id = egui::Id::new("object_palette");
        let frame = |app: &mut App, events| {
            let _ = ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1920., 1080.))),
                events, ..Default::default()
            }, |ctx| app.object_palette(ctx));
            ctx.memory(|m| m.area_rect(id).unwrap())
        };
        let mut rect = frame(&mut app, vec![]);
        for _ in 0..5 { rect = frame(&mut app, vec![]); }
        assert!(rect.height() < 450., "palette expanded to {} points", rect.height());
        let start = egui::pos2(rect.center().x, rect.bottom() - 1.);
        let end = start - egui::vec2(0., 110.);
        let button = |pos, pressed| Event::PointerButton {
            pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        };
        frame(&mut app, vec![Event::PointerMoved(start)]);
        frame(&mut app, vec![button(start, true)]);
        frame(&mut app, vec![Event::PointerMoved(end)]);
        frame(&mut app, vec![button(end, false)]);
        let resized = frame(&mut app, vec![]);
        assert!(resized.height() < rect.height() - 70., "tiles={tiles}: {} to {}", rect.height(), resized.height());
    }
}


#[test]
#[ignore = "requires the installed MFR masters and tester plugins"]
fn tester_cell_and_dialogue_regressions() {
    let dir = std::path::PathBuf::from(std::env::var("MFRCS_AUDIT_DATA").unwrap());
    let open = |name| PluginFile::open(dir.join(name).to_str().unwrap(), Some("windows-1251")).unwrap();
    let mut app = app();
    app.files = ["Morrowind.esm", "Tribunal.esm", "Bloodmoon.esm", "EDIT_After the Blight.esp"]
        .into_iter().map(open).collect();
    app.active = Some(3);
    app.rebuild();
    let camp = app.files[3].recs.iter().position(|r| r.tag == *b"CELL" && r.id == "Mamshar-Disamus Camp").unwrap();
    app.cv_only_mod = true;
    app.load_cv_objects((3, camp));
    assert!(app.cv_objs.iter().all(|obj| !obj.id.starts_with("missun hainterari")));
    assert!(app.cv_objs.iter().any(|obj| obj.id.starts_with("samsi ulannanit")));

    let lower = app.find_winner(b"DIAL", "торговец").unwrap();
    let upper = app.find_winner(b"DIAL", "Торговец").unwrap();
    assert_ne!(lower, upper);
    let lower_infos = app.topic_list(lower.0, lower.1);
    let upper_infos = app.topic_list(upper.0, upper.1);
    assert!(!lower_infos.is_empty() && !upper_infos.is_empty());
    assert!(upper_infos.iter().all(|info| !lower_infos.contains(info)));

    let (f, r) = upper_infos.iter().copied().find(|&(f, r)| !app.files[f].recs[r].deleted()).unwrap();
    let query = app.files[f].recs[r].id.clone();
    use eframe::egui::{self, Event, Modifiers, PointerButton};
    let ctx = egui::Context::default();
    let frame = |app: &mut App, events| ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1510., 1050.))),
        events, ..Default::default()
    }, |ctx| { egui::CentralPanel::default().show(ctx, |ui| { app.dialogue_ui(ui); }); });
    let screen = frame(&mut app, vec![]);
    let hint = super::i18n::tl("Filter by response text or INFO ID");
    let pos = screen.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(text) if text.galley.text() == hint => Some(text.pos + egui::vec2(8., 7.)),
        _ => None,
    }).unwrap();
    let click = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    frame(&mut app, vec![Event::PointerMoved(pos), click(true), click(false)]);
    frame(&mut app, vec![Event::Text(query)]);
    assert_eq!(app.topic, Some(upper));
    assert_eq!(app.info_sel.and_then(|i| app.topic_infos.get(i).copied()), Some((f, r)));
    app.dl_rename_topic(upper.0, upper.1, "торговец");
    assert!(app.find_winner(b"DIAL", "Торговец").is_none());
    let merged = app.find_winner(b"DIAL", "торговец").unwrap();
    assert!(app.topic_list(merged.0, merged.1).len() >= lower_infos.len() + upper_infos.len());

    app.files[3] = open("EDIT_The Doors of Oblivion 1.4_RUS.esp");
    app.rebuild();
    app.recount_refs();
    let cell = app.files[3].recs.iter().position(|r| r.tag == *b"CELL" && r.id == "Oblivion, Ashpit: Choking Halls").unwrap();
    app.r3_load_cell(3, cell);
    let ids = ["bs_Act_Terrain_lava_vent", "bs_Act_Terrain_lava_vent_c"];
    let key = |id: &str| id.to_lowercase();
    let count = |app: &App, id: &str| app.counts.get(&key(id)).copied().unwrap_or(0);
    let from = ids.iter().position(|id| app.r3.insts.iter().any(|inst| inst.id.eq_ignore_ascii_case(id))).unwrap();
    let (from, to) = (ids[from], ids[1 - from]);
    let before = (count(&app, from), count(&app, to));
    app.sr_run(from, to, true, true, false, false, vec![], vec![]).unwrap();
    let after = (count(&app, from), count(&app, to));
    assert!(after.0 < before.0);
    assert_eq!(before.0 - after.0, after.1 - before.1);
    app.recount_refs();
    assert_eq!((count(&app, from), count(&app, to)), after);
    app.do_undo();
    assert_eq!((count(&app, from), count(&app, to)), before);
}


#[test]
fn desktop_zoom_keeps_all_panels_inside_the_work_area() {
    use eframe::egui;
    let mut app = app();
    app.st.sep_windows = false;
    app.st.obj_win = true;
    app.st.cell_view = true;
    app.st.render_win = true;
    app.st.remember_windows = false;
    let screen = egui::vec2(1920.0, 1040.0);
    let frame = |app: &mut App, ctx: &egui::Context| {
        let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen / ctx.zoom_factor())), ..Default::default() };
        let _ = ctx.run(input, |ctx| {
            app.status_bar(ctx);
            app.desktop(ctx);
        });
    };
    let ctx = egui::Context::default();
    app.apply_style(&ctx);
    for _ in 0..3 { frame(&mut app, &ctx); }
    let initial = app.win_rects.map(Option::unwrap);
    ctx.set_zoom_factor(1.25);
    for _ in 0..3 { frame(&mut app, &ctx); }
    let adjusted = app.win_rects.map(Option::unwrap);
    let fresh = egui::Context::default();
    fresh.options_mut(|options| options.zoom_factor = 1.25);
    app.apply_style(&fresh);
    for _ in 0..3 { frame(&mut app, &fresh); }
    let restarted = app.win_rects.map(Option::unwrap);
    for layout in [adjusted, restarted] {
        for (i, [x, y, w, h]) in layout.into_iter().enumerate() {
            assert!(x + w <= 1.0 && y + h <= 1.0, "panel {i} is clipped: {:?}", layout[i]);
            assert!((w - initial[i][2]).abs() < 0.02 && (h - initial[i][3]).abs() < 0.02,
                "panel {i} grew or shrank: {:?} -> {:?}", initial[i], layout[i]);
        }
    }
}


#[test]
fn preferences_zoom_buttons_keep_the_open_form_above_the_desktop() {
    use eframe::egui::{self, Shape};
    let mut app = app();
    app.st.sep_windows = false;
    app.st.obj_win = true;
    app.st.render_win = true;
    app.st.cell_view = true;
    app.st.remember_windows = false;
    app.st.center_forms = false;
    app.st.zoom = 1.0;
    let ctx = egui::Context::default();
    app.apply_style(&ctx);
    app.open_dlg("Preferences", [1320.0, 870.0], super::ui::Kind::Prefs);
    let uid = app.pending.last().unwrap().uid;
    let screen = egui::vec2(1920.0, 1040.0);
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 0.1;
        ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, screen / ctx.zoom_factor())),
            time: Some(time), events, ..Default::default()
        }, |ctx| {
            app.desktop(ctx);
            app.show_dialogs(ctx);
        })
    };
    let topmost_button = |out: &egui::FullOutput, label: &str| {
        out.shapes.iter().filter_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.rect.center().to_vec2()),
            _ => None,
        }).min_by(|a, b| a.y.total_cmp(&b.y)).unwrap_or_else(|| panic!("missing button {label}"))
    };
    for _ in 0..5 { frame(&mut app, vec![]); }
    for (label, expected) in [("+", 1.05), ("−", 1.00), ("+", 1.05), ("1.00", 1.00)] {
        let out = frame(&mut app, vec![]);
        let pos = topmost_button(&out, label);
        for pressed in [true, false] {
            frame(&mut app, vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                },
            ]);
        }
        assert_eq!(app.st.zoom, expected, "Zoom button {label}");
        for _ in 0..3 { frame(&mut app, vec![]); }
        assert_eq!(ctx.zoom_factor(), expected);
        let out = frame(&mut app, vec![]);
        let pos = topmost_button(&out, "+");
        let generation = ctx.data(|d| d.get_temp::<u32>(egui::Id::new(("lay_gen", uid)))).unwrap_or(0);
        let preferences = egui::LayerId::new(egui::Order::Middle, egui::Id::new(("emb", uid, false, generation)));
        assert_eq!(ctx.layer_id_at(pos), Some(preferences), "Preferences is covered after {label}");
    }
}

fn render_marker_fixture() -> (App, usize) {
    use serde_json::json;
    let mut app = app();
    app.st.sep_windows = false;
    app.insert_value(*b"ACTI", json!({
        "type":"Activator", "flags":"", "id":"bs_EditorMarker_box_01_50x3a",
        "name":"", "mesh":"MFR\\h\\d_EditorMarker_box.nif", "script":""
    })).unwrap();
    let (f, r) = app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Attribution's Share",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [{
            "id": "bs_EditorMarker_box_01_50x3a", "mast_index": 0, "refr_index": 20,
            "temporary": false, "translation": [-12252.398, 20348.289, 2956.710],
            "rotation": [0.2, 0.4, -0.75], "scale": 2.75,
        }]
    })).unwrap();
    app.r3_load_cell(f, r);
    assert_eq!(app.r3.insts.len(), 1);
    // Mark the placed instance the same way as the model loader does for editor geometry.
    app.r3.insts[0].marker = true;
    (app, r)
}

#[test]
fn paste_in_place_without_a_target_keeps_copied_transform_and_one_undo() {
    use eframe::egui::{self, Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
    let (mut app, record) = render_marker_fixture();
    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut render = |app: &mut App, events| {
        time += 0.1;
        app.r3.kb_active = true;
        let _ = ctx.run(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 650.))),
            modifiers: Modifiers::NONE, events, time: Some(time), ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.render_window(ui));
        });
    };
    let v_key = |pressed| Event::Key {
        key: Key::V, physical_key: Some(Key::V), pressed, repeat: false,
        modifiers: Modifiers { ctrl: true, command: true, shift: true, ..Modifiers::NONE }
    };
    let items = |app: &App| app.files[0].record_json(record).unwrap()["references"].as_array().unwrap().clone();
    render(&mut app, vec![]);
    app.r3.sel = [0].into_iter().collect();
    render(&mut app, vec![Event::Copy]);
    let original = items(&app);
    app.r3.sel.clear();
    render(&mut app, vec![v_key(true), Event::Paste("any clipboard text".into())]);
    render(&mut app, vec![v_key(true), Event::Paste("any clipboard text".into())]);
    render(&mut app, vec![v_key(false)]);
    let pasted = items(&app);
    assert_eq!(pasted.len(), 2);
    assert_ne!(pasted[0]["refr_index"], pasted[1]["refr_index"]);
    for key in ["id", "translation", "rotation", "scale"] {
        assert_eq!(pasted[0][key], pasted[1][key], "{key}");
    }
    app.do_undo();
    assert_eq!(items(&app), original);
    app.do_redo();
    assert_eq!(items(&app), pasted);
}

#[test]
fn reference_data_previews_rotation_at_the_original_marker_position() {
    use super::{r3edit::RefSrc, ui::Kind};
    use serde_json::json;
    let (mut app, record) = render_marker_fixture();
    let s = &app.r3.insts[0];
    let (pos, old_rot, scale) = (s.pos, s.rot, s.sc);
    let cell_before = app.files[0].record_json(record).unwrap();
    app.open_ref_form(
        RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec },
        &s.id.clone(),
    );
    let mut rd = app.pending.iter_mut().find_map(|dlg| match &mut dlg.kind {
        Kind::Rec(form) => form.rd.take(),
        _ => None,
    }).unwrap();
    rd.rv["rx"] = json!(60.0);
    assert!(app.ref_preview(&mut rd));
    let s = &app.r3.insts[0];
    assert_eq!(s.pos, pos);
    assert_eq!(s.sc, scale);
    assert_eq!(s.rot[0], 60.0f32.to_radians());
    assert_eq!(s.rot[1..], old_rot[1..]);
    assert_eq!(app.files[0].record_json(record).unwrap(), cell_before);
    app.ref_revert(&mut rd);
    assert_eq!(app.r3.insts[0].rot, old_rot);
}


#[test]
fn paste_in_place_uses_each_selected_instance_without_recopied_data() {
    use eframe::egui::{self, Event, Key, Modifiers, Pos2, RawInput, Rect, Vec2};
    use serde_json::json;

    let (mut app, record) = render_marker_fixture();
    let mut cell = app.files[0].record_json(record).unwrap();
    let references = cell["references"].as_array_mut().unwrap();
    for (number, position, rotation, scale) in [
        (21, [146.125, -211.5, 37.75], [0.0, 0.25, 1.5], 0.75),
        (22, [-504.5, 346.25, 91.125], [1.5, -0.5, 2.0], 1.5),
    ] {
        let mut target = references[0].clone();
        target["refr_index"] = json!(number);
        target["translation"] = json!(position);
        target["rotation"] = json!(rotation);
        target["scale"] = json!(scale);
        references.push(target);
    }
    app.files[0].commit(record, cell).unwrap();
    app.rebuild();
    app.recount_max_ref();
    app.r3_load_cell(0, record);

    let ctx = egui::Context::default();
    let mut time = 0.0;
    let mut frame = |app: &mut App, events| {
        time += 0.1;
        app.r3.kb_active = true;
        let _ = ctx.run(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900., 650.))),
            modifiers: Modifiers::NONE, events, time: Some(time), ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.render_window(ui));
        });
    };
    let select = |app: &mut App, nums: &[u32]| {
        let indices: Vec<_> = nums.iter().map(|n| app.r3.insts.iter().position(|s| s.num == *n).unwrap()).collect();
        app.r3.sel_last = indices.last().copied();
        app.r3.sel = indices.into_iter().collect();
    };
    let v_key = |pressed| Event::Key {
        key: Key::V, physical_key: Some(Key::V), pressed, repeat: false,
        modifiers: Modifiers { ctrl: true, command: true, shift: true, ..Modifiers::NONE }
    };
    let items = |app: &App| app.files[0].record_json(record).unwrap()["references"].as_array().unwrap().clone();
    let original = items(&app);
    frame(&mut app, vec![]);
    select(&mut app, &[20]);
    frame(&mut app, vec![Event::Copy]);

    select(&mut app, &[21]);
    frame(&mut app, vec![v_key(true), Event::Paste("clipboard".into())]);
    frame(&mut app, vec![v_key(true), Event::Paste("clipboard".into())]);
    frame(&mut app, vec![v_key(false)]);
    let first = items(&app);
    assert_eq!(first.len(), 4);
    for field in ["id", "translation", "rotation", "scale"] {
        assert_eq!(first[3][field], original[1][field], "{field}");
    }

    select(&mut app, &[22]);
    frame(&mut app, vec![v_key(true)]);
    frame(&mut app, vec![v_key(false)]);
    let second = items(&app);
    assert_eq!(second.len(), 5);
    assert_eq!(&second[..4], &first);
    for field in ["id", "translation", "rotation", "scale"] {
        assert_eq!(second[4][field], original[2][field], "{field}");
    }
    assert_ne!(second[3]["refr_index"], second[4]["refr_index"]);

    app.do_undo();
    assert_eq!(items(&app), first);
    app.do_undo();
    assert_eq!(items(&app), original);
    frame(&mut app, vec![]);
    select(&mut app, &[20, 21]);
    frame(&mut app, vec![Event::Copy]);
    select(&mut app, &[22]);
    app.clip_req = Some('p');
    frame(&mut app, vec![]);
    let group = items(&app);
    assert_eq!(group.len(), 5);
    assert_eq!(group[3]["translation"], original[2]["translation"]);
    assert_eq!(group[3]["rotation"], original[1]["rotation"]);
    for i in 0..3 {
        let coordinate = |ref_number: usize, snapshot: &[serde_json::Value]| {
            snapshot[ref_number]["translation"][i].as_f64().unwrap()
        };
        let before = coordinate(0, &original) - coordinate(1, &original);
        let after = coordinate(4, &group) - coordinate(3, &group);
        assert!((before - after).abs() < 0.005);
    }
    app.do_undo();
    assert_eq!(items(&app), original);
}


#[test]
fn sound_report_opens_and_reuses_sounds_with_the_exact_record_selected() {
    use super::{lists::LK, ui::Kind};
    let mut app = app();
    let mut sound = mfrcs::core::template(b"SOUN").unwrap();
    sound["id"] = serde_json::json!("MournDayAmb");
    let target = app.insert_value(*b"SOUN", sound).unwrap();
    let ctx = eframe::egui::Context::default();
    app.show_sound_record(&ctx, target);
    let dialog = app.pending.last_mut().unwrap();
    let Kind::Sel(sounds) = &mut dialog.kind else { panic!("expected Sounds") };
    assert!(sounds.lk == LK::Sound);
    assert_eq!(sounds.sel, Some(target));
    assert!(sounds.reveal);
    assert_eq!(sounds.value["id"], "MournDayAmb");
    sounds.filter = "another sound".into();

    app.show_sound_record(&ctx, target);
    assert_eq!(app.pending.len(), 1);
    let Kind::Sel(sounds) = &app.pending[0].kind else { unreachable!() };
    assert!(sounds.filter.is_empty());
    assert_eq!(sounds.sel, Some(target));
}

#[test]
fn escape_closes_each_world_test_in_native_and_embedded_forms() {
    use super::{ui::Kind, worldcheck::Check};
    use eframe::egui;
    let mut app = app();
    let ctx = egui::Context::default();
    for embedded in [false, true] {
        let raw = || egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape, physical_key: None, pressed: true,
                repeat: false, modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        for mode in Check::ALL {
            app.open_world_check(mode);
            let mut dialog = app.pending.pop().unwrap();
            let _ = ctx.run(raw(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    app.draw_dlg(ctx, embedded.then_some(ui), &mut dialog);
                });
            });
            assert!(!dialog.open, "{}", mode.title());
        }
        for dialogue in [false, true] {
            app.open_tool(Kind::Checks(dialogue), "Audit", [600., 400.]);
            let mut dialog = app.pending.pop().unwrap();
            let _ = ctx.run(raw(), |ctx| app.draw_dlg(ctx, None, &mut dialog));
            assert!(!dialog.open);
        }
    }
}

#[test]
fn data_directories_keeps_section_labels_and_footer_separated() {
    use super::ui::Kind;
    use eframe::egui;
    let mut app = app();
    let roots = [r"C:\Test Data\Base", r"C:\Test Data\Overlay"];
    app.assets.paths.roots = roots.iter().map(std::path::PathBuf::from).collect();
    app.open_data_paths();
    let mut dialog = app.pending.pop().unwrap();
    let Kind::DataPaths(paths) = &mut dialog.kind else { panic!("expected Data directories") };
    for zoom in [1.0, 1.25] {
        let ctx = egui::Context::default();
        app.apply_style(&ctx);
        let size = egui::vec2(760., 485.) / zoom;
        let output = ctx.run(egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.data_paths_dialog(ui, paths));
        });
        let position = |label: &str| {
            fn find(shape: &egui::Shape, clip: egui::Rect, label: &str) -> Option<egui::Rect> {
                match shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        let rect = t.galley.rect.translate(t.pos.to_vec2());
                        clip.contains_rect(rect).then_some(rect)
                    }
                    egui::Shape::Vec(children) => children.iter().find_map(|s| find(s, clip, label)),
                    _ => None,
                }
            }
            output.shapes.iter().find_map(|s| find(&s.shape, s.clip_rect, label))
                .unwrap_or_else(|| panic!("{label:?} is clipped at {zoom}"))
        };
        use super::i18n::tl;
        let row = position(&format!("2. {}", roots[1]));
        let import = position(tl("Import openmw.cfg…"));
        let output_folder = position(tl("New plugin folder"));
        let apply = position(tl("Apply"));
        let cancel = position(tl("Cancel"));
        assert!(row.bottom() < import.top());
        assert!(import.bottom() + 8. < output_folder.top());
        assert!(output_folder.bottom() + 16. < apply.top());
        assert!(apply.right() + 12. < cancel.left());
    }
}

#[test]
fn text_replace_covers_the_whole_active_plugin_and_undoes_in_one_step() {
    use serde_json::json;
    let mut app = app();
    for k in 0..3 {
        app.files[0].insert_new(1, json!({"type":"GlobalVariable", "id":format!("Old_{k}"), "flags":"", "value":{"type":"Long","data":k}})).unwrap();
    }
    app.rebuild();
    app.search_text = "Old_".into();
    app.repl_text = "New_".into();
    let ctx = eframe::egui::Context::default();
    app.run_replace(true);
    while app.repl_job.is_some() { app.repl_step(&ctx); }
    let count = |app: &App, prefix: &str| app.files[0].recs.iter().filter(|r| !r.hidden && r.id.starts_with(prefix)).count();
    assert_eq!(count(&app, "New_"), 3);
    app.do_undo();
    assert_eq!((count(&app, "Old_"), count(&app, "New_")), (3, 0));
}

#[test]
fn hyperlink_style_is_at_in_masters_and_braces_in_plugins_only_when_they_prevail() {
    use super::hlink::LinkStyle;
    use serde_json::json;
    let mut app = app();
    assert_eq!(app.hl_index().style, LinkStyle::At);
    let mut master = PluginFile::from_bytes("audit.esm", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    app.files = vec![master.clone()]; app.active = Some(0); app.rebuild();
    assert_eq!(app.hl_index().style, LinkStyle::At);
    let dial = master.insert_new(1, json!({"type":"Dialogue", "flags":"", "id":"Балмора", "dialogue_type":"Topic"})).unwrap();
    master.insert_new(dial, json!({
        "type": "DialogueInfo", "flags": "", "id": "100", "prev_id": "", "next_id": "",
        "data": {"dialogue_type":"Topic", "disposition":0, "speaker_rank":-1, "speaker_sex":"Any", "player_rank":-1},
        "speaker_id":"", "speaker_race":"", "speaker_class":"", "speaker_faction":"",
        "speaker_cell":"", "player_faction":"", "sound_path":"",
        "text":"{Балмора}, {Вивек}, {Сейда Нин}, {Пелагиад}, {Альд'рун} и {Гнисис}",
        "quest_state":null, "filters":[], "script_text":""
    })).unwrap();
    let bytes = master.to_bytes();
    let master = PluginFile::from_bytes("audit.esm", bytes.clone(), Some("windows-1251")).unwrap();
    app.files = vec![master]; app.active = Some(0); app.rebuild();
    assert_eq!(app.hl_index().style, LinkStyle::At);
    let braces = PluginFile::from_bytes("braces.esp", bytes.clone(), Some("windows-1251")).unwrap();
    app.files = vec![braces]; app.active = Some(0); app.rebuild();
    assert_eq!(app.hl_index().style, LinkStyle::Braces);
    let mut flagged = bytes;
    assert_eq!(&flagged[16..20], b"HEDR");
    flagged[28] |= 1;
    let flagged = PluginFile::from_bytes("flagged.esp", flagged, Some("windows-1251")).unwrap();
    app.files = vec![flagged]; app.active = Some(0); app.rebuild();
    assert_eq!(app.hl_index().style, LinkStyle::At);
}

#[test]
fn undo_of_unsaved_new_references_returns_the_previous_max_ref() {
    use super::r3edit::{CellKey, EOp, RefSrc};
    use serde_json::json;
    let mut app = app();
    let reference = |id: &str, num: u64| json!({
        "id": id, "mast_index": 0, "refr_index": num, "temporary": true,
        "translation": [0., 0., 0.], "rotation": [0., 0., 0.],
    });
    app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Undo Ref Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [reference("furn_de_table_01", 5)]
    })).unwrap();
    app.files[0] = PluginFile::from_bytes("audit.esp", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    app.undo.clear(); app.redo.clear();
    app.rebuild();
    app.recount_max_ref();
    assert_eq!((app.max_ref, app.max_ref_floor), (5, 5));
    let cell = CellKey::Int("undo ref test".into());
    let add = |app: &mut App| {
        let op = EOp::Add { template: reference("misc_com_bottle_01", 0), cell: cell.clone(), pos: [1., 2., 3.], rot: [0.; 3], sc: 1. };
        app.r3_commit(vec![op])
    };
    assert_eq!(add(&mut app), vec![("audit.esp".to_string(), 6)]);
    assert_eq!(add(&mut app), vec![("audit.esp".to_string(), 7)]);
    app.do_undo();
    assert_eq!(app.max_ref, 6);
    app.do_undo();
    assert_eq!(app.max_ref, 5);
    app.do_redo();
    assert_eq!(app.max_ref, 6);
    app.do_undo();
    assert_eq!(add(&mut app), vec![("audit.esp".to_string(), 6)], "the number of an undone unsaved object is free again");
    app.do_undo();
    // the saved object 5 is deleted; its number stays reserved, Undo never goes below the loaded file
    let (f, r) = app.r3_cell_winner(&cell).unwrap();
    app.r3_commit(vec![EOp::Del(RefSrc { owner: "audit.esp".into(), num: 5, file: f, rec: r })]);
    assert_eq!(add(&mut app), vec![("audit.esp".to_string(), 6)]);
    app.do_undo();
    assert_eq!(app.max_ref, 5);
}

#[test]
fn cell_view_copies_cell_contents_for_render_paste() {
    use super::r3edit::{CellKey, EOp};
    use serde_json::json;
    let mut app = app();
    let reference = |id: &str, num: u64, x: f32| json!({
        "id": id, "mast_index": 0, "refr_index": num, "temporary": true,
        "translation": [x, 2., 3.], "rotation": [0., 0., 1.5], "scale": 1.25,
    });
    let mut gone = reference("furn_de_chair_01", 3, 30.);
    gone["deleted"] = json!(true);
    let (f, r) = app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Copy Source",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [reference("furn_de_table_01", 1, 10.), reference("misc_com_bottle_01", 2, 20.), gone]
    })).unwrap();
    app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Copy Target",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]}, "references": []
    })).unwrap();
    app.files[0] = PluginFile::from_bytes("audit.esp", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    app.rebuild();
    app.recount_max_ref();
    let ctx = eframe::egui::Context::default();
    app.copy_cell_contents(&ctx, f, r);
    let clip = &app.r3.clip;
    assert_eq!(clip.len(), 2, "deleted references are not copied");
    assert_eq!((clip[0].pos, clip[0].rot, clip[0].sc), ([10., 2., 3.], [0., 0., 1.5], 1.25));
    assert_eq!(clip[1].template["id"], "misc_com_bottle_01");
    assert_eq!(clip[0].cell, Some(CellKey::Int("copy source".into())));
    let target = CellKey::Int("copy target".into());
    let ops = clip.iter().map(|c| EOp::Add { template: c.template.clone(), cell: target.clone(), pos: c.pos, rot: c.rot, sc: c.sc }).collect();
    let made = app.r3_commit(ops);
    assert_eq!(made.iter().map(|m| m.1).collect::<Vec<_>>(), vec![4, 5]);
    let (tf, tr) = app.r3_cell_winner(&target).unwrap();
    let refs = app.files[tf].record_json(tr).unwrap()["references"].as_array().unwrap().clone();
    assert_eq!(refs.iter().map(|x| x["id"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["furn_de_table_01", "misc_com_bottle_01"]);
}

/// плагин-мастер со скриптом aud_master и стартовым скриптом на него, активный ESP со своим скриптом aud_new
fn scripts_app() -> App {
    let add_script = |app: &mut App, id: &str| {
        let text = format!("Begin {id}\r\nEnd");
        let compiled = app.compile_text(&text).expect("test script compiles");
        let base = serde_json::json!({ "type": "Script", "flags": "", "id": id });
        app.insert_value(*b"SCPT", mfrcs::scriptenv::script_value(&compiled, &text, base)).unwrap()
    };
    let mut app = app();
    add_script(&mut app, "aud_master");
    let mut start = mfrcs::core::template(b"SSCR").unwrap();
    start["id"] = serde_json::json!("1234567890123456789");
    start["script"] = serde_json::json!("aud_master");
    app.insert_value(*b"SSCR", start).unwrap();
    let master = PluginFile::from_bytes("master.esm", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    // активным становится чистый ESP без скриптов
    app.files = vec![master, self::app().files.remove(0)];
    app.active = Some(1);
    app.rebuild();
    add_script(&mut app, "aud_new");
    app
}

fn render_dlg(app: &mut App, ctx: &eframe::egui::Context, dlg: &mut super::ui::Dlg, events: Vec<eframe::egui::Event>) -> eframe::egui::FullOutput {
    use eframe::egui;
    ctx.run(egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(dlg.size[0] + 40.0, dlg.size[1] + 40.0))),
        events, ..Default::default()
    }, |ctx| { egui::CentralPanel::default().show(ctx, |ui| app.draw_dlg(ctx, Some(ui), dlg)); })
}

fn text_pos(out: &eframe::egui::FullOutput, name: &str) -> Option<eframe::egui::Pos2> {
    out.shapes.iter().find_map(|shape| match &shape.shape {
        eframe::egui::Shape::Text(text) if text.galley.text() == name => Some(text.pos + text.galley.size() * 0.5),
        _ => None,
    })
}

#[test]
fn start_script_double_click_opens_that_script_in_script_edit() {
    use eframe::egui::{self, Event, Modifiers, PointerButton};
    let mut app = scripts_app();
    app.st.sep_windows = false;
    let ctx = egui::Context::default();
    ctx.style_mut(|style| style.animation_time = 0.0);
    app.open_starts();
    let mut dlg = app.pending.pop().expect("start scripts window");
    for _ in 0..3 { render_dlg(&mut app, &ctx, &mut dlg, vec![]); }
    let out = render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    let pos = text_pos(&out, "aud_master").expect("start script row");
    let press = |pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
    render_dlg(&mut app, &ctx, &mut dlg, vec![Event::PointerMoved(pos), press(true), press(false), press(true), press(false)]);
    app.do_script_req(&ctx);
    let target = app.find_winner(b"SCPT", "aud_master").unwrap();
    let opened = app.pending.iter().find_map(|d| match &d.kind { super::ui::Kind::Script(s) => Some((s.sel, s.text.clone())), _ => None });
    let (sel, text) = opened.expect("double click opens Script Edit");
    assert_eq!(sel, Some(target));
    assert!(text.starts_with("Begin aud_master"));
}

#[test]
fn script_edit_show_modified_only_lists_active_plugin_scripts() {
    use eframe::egui;
    let mut app = scripts_app();
    app.st.sep_windows = false;
    let ctx = egui::Context::default();
    app.open_scripts();
    let mut dlg = app.pending.pop().expect("script edit window");
    for _ in 0..3 { render_dlg(&mut app, &ctx, &mut dlg, vec![]); }
    let all = render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    assert!(text_pos(&all, "aud_master").is_some() && text_pos(&all, "aud_new").is_some());
    if let super::ui::Kind::Script(s) = &mut dlg.kind { s.only_mod = true; } else { unreachable!() }
    render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    let only = render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    assert!(text_pos(&only, "aud_new").is_some(), "the active plugin script stays listed");
    assert!(text_pos(&only, "aud_master").is_none(), "master scripts are hidden");
}

#[test]
fn deleting_an_object_also_removes_its_placed_copies_and_list_entries_in_one_undo() {
    use serde_json::json;
    let mut app = app();
    let reference = |id: &str, num: u64| json!({
        "id": id, "mast_index": 0, "refr_index": num, "temporary": true,
        "translation": [0., 0., 0.], "rotation": [0., 0., 0.],
    });
    let mut misc = mfrcs::core::template(b"MISC").unwrap();
    misc["id"] = json!("aud_gone");
    app.insert_value(*b"MISC", misc).unwrap();
    let mut lev = mfrcs::core::template(b"LEVI").unwrap();
    lev["id"] = json!("aud_lev");
    lev["items"] = json!([["aud_gone", 1], ["misc_com_bottle_01", 2]]);
    app.insert_value(*b"LEVI", lev).unwrap();
    let mut cont = mfrcs::core::template(b"CONT").unwrap();
    cont["id"] = json!("aud_crate");
    cont["inventory"] = json!([[3, "AUD_GONE"], [1, "misc_com_bottle_01"]]);
    app.insert_value(*b"CONT", cont).unwrap();
    app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Gone Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [reference("aud_gone", 5), reference("furn_de_table_01", 6)]
    })).unwrap();
    app.files[0] = PluginFile::from_bytes("audit.esp", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    app.undo.clear(); app.redo.clear();
    app.rebuild();
    app.recount_max_ref();
    let (refs, lists) = app.dangling_uses("aud_gone");
    assert_eq!((refs.len(), lists.len()), (1, 2));
    let (f, r) = app.find_winner(b"MISC", "aud_gone").unwrap();
    app.delete_rec(f, r);
    assert_eq!(app.remove_dangling_uses("aud_gone"), (1, 2));
    assert_eq!(app.dangling_uses("aud_gone").0.len() + app.dangling_uses("aud_gone").1.len(), 0);
    let json_of = |app: &App, tag: &[u8; 4], id: &str| { let (f, r) = app.find_winner(tag, id).unwrap(); app.files[f].record_json(r).unwrap() };
    assert_eq!(json_of(&app, b"LEVI", "aud_lev")["items"], json!([["misc_com_bottle_01", 2]]));
    assert_eq!(json_of(&app, b"CONT", "aud_crate")["inventory"], json!([[1, "misc_com_bottle_01"]]));
    let cell = json_of(&app, b"CELL", "Gone Test");
    let live: Vec<_> = cell["references"].as_array().unwrap().iter().filter(|x| x.get("deleted").is_none_or(|d| d.is_null() || d == &json!(false))).map(|x| x["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(live, ["furn_de_table_01"]);
    app.do_undo();
    let (f, r) = app.find_winner(b"MISC", "aud_gone").unwrap();
    assert!(!app.files[f].recs[r].deleted(), "one undo returns the record");
    assert_eq!(app.dangling_uses("aud_gone").1.len(), 2, "one undo returns the list entries");
    assert_eq!(app.dangling_uses("aud_gone").0.len(), 1, "one undo returns the placed copy");
}

#[test]
fn dialogue_condition_lists_follow_tes_cs() {
    use serde_json::json;
    let funcs = super::dialogue::funcs_sorted();
    let names: Vec<String> = funcs.iter().map(|f| super::dialogue::pretty_fn(f).to_lowercase()).collect();
    assert!(names.windows(2).all(|w| w[0] <= w[1]), "functions are sorted alphabetically");
    let mut app = scripts_app();
    let text = "Begin aud_loc\r\nshort aud_var\r\nfloat AudTimer\r\nEnd";
    let compiled = app.compile_text(text).expect("test script compiles");
    app.insert_value(*b"SCPT", mfrcs::scriptenv::script_value(&compiled, text, json!({ "type": "Script", "flags": "", "id": "aud_loc" }))).unwrap();
    for (id, kind) in [("aud_topic", "Topic"), ("aud_quest", "Journal")] {
        app.insert_value(*b"DIAL", json!({"type": "Dialogue", "flags": "", "id": id, "dialogue_type": kind})).unwrap();
    }
    for (id, carry) in [("aud_torch", true), ("aud_lamp", false)] {
        let mut l = mfrcs::core::template(b"LIGH").unwrap();
        l["id"] = json!(id);
        l["data"]["flags"] = json!(if carry { "CAN_CARRY" } else { "" });
        app.insert_value(*b"LIGH", l).unwrap();
    }
    let mut c = mfrcs::core::template(b"CREA").unwrap();
    c["id"] = json!("aud_rat");
    app.insert_value(*b"CREA", c).unwrap();
    let mut n = mfrcs::core::template(b"NPC_").unwrap();
    n["id"] = json!("aud_guy");
    app.insert_value(*b"NPC_", n).unwrap();
    app.files[1] = PluginFile::from_bytes("audit.esp", app.files[1].to_bytes(), Some("windows-1251")).unwrap();
    app.rebuild();
    let journal = app.ids_journal();
    assert!(journal.iter().any(|x| x == "aud_quest") && !journal.iter().any(|x| x == "aud_topic"), "Journal lists only journal topics: {journal:?}");
    let items = app.ids_items();
    assert!(items.iter().any(|x| x == "aud_torch") && !items.iter().any(|x| x == "aud_lamp"), "Item skips lights that cannot be carried");
    let locals = app.ids_locals();
    assert!(locals.iter().any(|x| x == "aud_var") && locals.iter().any(|x| x == "AudTimer"), "Local lists script variables: {locals:?}");
    let npcs = app.ids(&[b"NPC_"]);
    assert!(npcs.iter().any(|x| x == "aud_guy") && !npcs.iter().any(|x| x == "aud_rat"), "Not ID lists only NPCs");
}

#[test]
fn hover_preview_hides_while_a_table_context_menu_is_shown() {
    let ctx = eframe::egui::Context::default();
    let frame = |menu: bool| { let mut open = false; let _ = ctx.run(Default::default(), |ctx| { if menu { super::grid::mark_menu_open(ctx); } open = super::grid::menu_open(ctx); }); open };
    assert!(!frame(false), "no menu, preview allowed");
    assert!(frame(true), "menu shown, preview hidden");
    assert!(frame(false), "one frame of grace while the menu closes");
    assert!(!frame(false), "preview comes back after the menu is gone");
}

#[test]
fn unused_records_skip_anything_referenced_by_cells_scripts_or_lua_mods() {
    use serde_json::json;
    let mut app = scripts_app();
    for id in ["aud_unused", "aud_only", "aud_placed", "aud_lua", "aud_kept"] {
        let mut m = mfrcs::core::template(b"MISC").unwrap();
        m["id"] = json!(id);
        app.insert_value(*b"MISC", m).unwrap();
    }
    let add_script = |app: &mut App, id: &str, body: &str| {
        let text = format!("Begin {id}\r\n{body}\r\nEnd");
        let compiled = app.compile_text(&text).expect("test script compiles");
        app.insert_value(*b"SCPT", mfrcs::scriptenv::script_value(&compiled, &text, json!({ "type": "Script", "flags": "", "id": id }))).unwrap();
    };
    add_script(&mut app, "aud_loose", "player->additem \"aud_only\" 1");
    add_script(&mut app, "aud_started", "if ( GetItemCount aud_kept > 0 )\r\nendif");
    let mut start = mfrcs::core::template(b"SSCR").unwrap();
    start["id"] = json!("9876543210");
    start["script"] = json!("aud_started");
    app.insert_value(*b"SSCR", start).unwrap();
    app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Unused Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [{"id": "aud_placed", "mast_index": 0, "refr_index": 9, "temporary": true, "translation": [0., 0., 0.], "rotation": [0., 0., 0.]}]
    })).unwrap();
    app.rebuild();
    let dir = std::env::temp_dir().join(format!("mfrcs-unused-rec-{}", std::process::id()));
    let lua = dir.join("MWSE").join("mods").join("aud");
    std::fs::create_dir_all(&lua).unwrap();
    std::fs::write(lua.join("main.lua"), "local item = tes3.getObject('AUD_LUA')\n").unwrap();
    let ids = |r: &super::unusedrecs::ScanResult| { let mut v: Vec<String> = r.unused.iter().map(|u| u.id.clone()).collect(); v.sort(); v };
    let plain = super::unusedrecs::scan(&app.files, 1, &[], &|_, _| {});
    assert_eq!(ids(&plain), ["aud_loose", "aud_lua", "aud_new", "aud_only", "aud_unused"]);
    let only = plain.unused.iter().find(|u| u.id == "aud_only").unwrap();
    assert_eq!(only.only_in, ["aud_loose"], "a record used only by unused records is unused too");
    let with_lua = super::unusedrecs::scan(&app.files, 1, &[dir.clone()], &|_, _| {});
    assert_eq!(ids(&with_lua), ["aud_loose", "aud_new", "aud_only", "aud_unused"], "lua mods keep their IDs");
    assert_eq!(with_lua.lua_files, 1);
    let removed = app.remove_unused(&with_lua.unused);
    assert_eq!(removed, 4);
    assert!(app.find_winner(b"MISC", "aud_unused").is_none());
    assert!(app.find_winner(b"MISC", "aud_lua").is_some());
    assert!(super::unusedrecs::scan(&app.files, 1, &[dir.clone()], &|_, _| {}).unused.is_empty());
    let _ = std::fs::remove_dir_all(&dir);
    app.do_undo();
    assert!(app.find_winner(b"MISC", "aud_unused").is_some(), "one undo returns all removed records");
    assert!(app.find_winner(b"SCPT", "aud_loose").is_some());
}

#[test]
fn unused_records_window_lists_results_like_the_resource_cleanup_window() {
    let mut app = scripts_app();
    app.st.sep_windows = false;
    let ctx = eframe::egui::Context::default();
    app.open_tool(super::ui::Kind::UnusedRecords(Box::default()), "Find Unused Records…", [960., 710.]);
    let mut dlg = app.pending.pop().expect("unused records window");
    for _ in 0..2 { render_dlg(&mut app, &ctx, &mut dlg, vec![]); }
    let r = super::unusedrecs::scan(&app.files, 1, &[], &|_, _| {});
    if let super::ui::Kind::UnusedRecords(w) = &mut dlg.kind { w.result = Some(r); } else { panic!("wrong window") }
    render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    let out = render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    assert!(text_pos(&out, "aud_new").is_some(), "the unused script is listed");
    assert!(text_pos(&out, "aud_master").is_none(), "master records are not candidates");
}

fn deleted_refs_app() -> App {
    use serde_json::json;
    let mut app = app();
    let mut m = mfrcs::core::template(b"MISC").unwrap();
    m["id"] = json!("aud_box");
    app.insert_value(*b"MISC", m).unwrap();
    let r = |id: &str, num: u32, x: f64| json!({"id": id, "mast_index": 0, "refr_index": num, "temporary": true, "translation": [x, 0., 0.], "rotation": [0., 0., 0.]});
    app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Deleted Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [r("aud_box", 5, 10.), r("aud_box", 6, 20.)]
    })).unwrap();
    let master = PluginFile::from_bytes("master.esm", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    // активный ESP с мастером master.esm
    let mut h = vec![0u8; 300]; h[..4].copy_from_slice(&1.3f32.to_le_bytes());
    let mut body = b"HEDR".to_vec(); body.extend(300u32.to_le_bytes()); body.extend(h);
    body.extend(b"MAST"); body.extend(11u32.to_le_bytes()); body.extend(b"master.esm\0");
    body.extend(b"DATA"); body.extend(8u32.to_le_bytes()); body.extend((master.to_bytes().len() as u64).to_le_bytes());
    let mut bytes = b"TES3".to_vec(); bytes.extend((body.len() as u32).to_le_bytes()); bytes.extend([0; 8]); bytes.extend(body);
    let active = PluginFile::from_bytes("working.esp", bytes, Some("windows-1251")).unwrap();
    app.files = vec![master, active];
    app.active = Some(1);
    app.rebuild();
    let d = |id: &str, num: u32| json!({"id": id, "mast_index": 1, "refr_index": num, "temporary": true, "translation": [0., 0., 0.], "rotation": [0., 0., 0.], "deleted": true});
    app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Deleted Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        // 5 удалён правильно, 7 в мастере нет (мастер пересохранён без правки номеров)
        "references": [d("aud_box", 5), d("aud_box", 7)]
    })).unwrap();
    app.rebuild();
    app
}

#[test]
fn deleted_master_objects_are_listed_flagged_and_restored_with_one_undo() {
    let mut app = deleted_refs_app();
    let rows = app.deleted_master_refs(None);
    assert_eq!(rows.len(), 2, "{:?}", rows.iter().map(|r| (r.num, r.master_id.clone())).collect::<Vec<_>>());
    let ok = rows.iter().find(|r| r.num == 5).expect("deleted master object");
    assert_eq!(ok.owner, "master.esm");
    assert_eq!(ok.master_id.as_deref(), Some("aud_box"));
    assert!(!ok.suspicious());
    let bad = rows.iter().find(|r| r.num == 7).expect("deletion of a missing number");
    assert!(bad.suspicious() && !bad.note().is_empty(), "a number missing in the master is flagged");
    let cell = ok.cell.clone();
    assert_eq!(app.deleted_master_refs(Some(&cell)).len(), 2, "the cell filter keeps this cell");

    let rec = ok.rec;
    assert_eq!(app.restore_deleted(&[(ok.owner.clone(), 5, rec)]), 1);
    let left = app.deleted_master_refs(None);
    assert_eq!(left.iter().map(|r| r.num).collect::<Vec<_>>(), [7], "the restored object is no longer deleted");
    let refs = app.files[1].record_json(rec).unwrap()["references"].as_array().unwrap().len();
    assert_eq!(refs, 1, "a zero-position CS stub is removed from the plugin");
    app.do_undo();
    assert_eq!(app.deleted_master_refs(None).len(), 2, "Ctrl+Z brings the deletion back");

    // Cell View: удалённый объект показан зачёркнутым только с включённым показом
    let cv = (1, rec);
    app.load_cv_objects(cv);
    assert!(!app.cv_objs.iter().any(|o| o.deleted), "hidden by default");
    app.r3.show_deleted = true;
    app.load_cv_objects(cv);
    let ghosts: Vec<_> = app.cv_objs.iter().filter(|o| o.deleted).map(|o| o.id.trim_end_matches(" *").to_string()).collect();
    assert_eq!(ghosts, ["aud_box"], "only the deletion of an existing master object is shown");
}

#[test]
fn deleted_master_objects_report_window_lists_rows() {
    let mut app = deleted_refs_app();
    app.st.sep_windows = false;
    let ctx = eframe::egui::Context::default();
    app.open_deleted_report(None);
    let mut dlg = app.pending.pop().expect("deleted objects window");
    for _ in 0..3 { render_dlg(&mut app, &ctx, &mut dlg, vec![]); }
    let out = render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    assert!(text_pos(&out, "Deleted Test").is_none(), "nothing is scanned until Scan is clicked");
    let pos = text_pos(&out, "Scan").expect("Scan button");
    let press = |pressed| eframe::egui::Event::PointerButton { pos, button: eframe::egui::PointerButton::Primary, pressed, modifiers: eframe::egui::Modifiers::NONE };
    render_dlg(&mut app, &ctx, &mut dlg, vec![eframe::egui::Event::PointerMoved(pos), press(true), press(false)]);
    for _ in 0..2 { render_dlg(&mut app, &ctx, &mut dlg, vec![]); }
    let out = render_dlg(&mut app, &ctx, &mut dlg, vec![]);
    assert!(text_pos(&out, "Refresh List").is_some(), "after scanning the button refreshes");
    assert!(text_pos(&out, "Deleted Test").is_some(), "the cell is listed");
    assert!(text_pos(&out, "master.esm").is_some(), "the master is listed");
}

#[test]
fn reverting_the_last_changed_response_also_drops_an_unchanged_topic_copy() {
    use serde_json::json;
    let app0 = app();
    let empty = app0.files[0].to_bytes();
    let build = |name: &str, text: &str| {
        let mut file = PluginFile::from_bytes(name, empty.clone(), Some("windows-1251")).unwrap();
        let dial = file.insert_new(1, json!({"type":"Dialogue", "flags":"", "id":"Attack", "dialogue_type":"Voice"})).unwrap();
        file.insert_new(dial, json!({
            "type": "DialogueInfo", "flags": "", "id": "100", "prev_id": "", "next_id": "",
            "data": {"dialogue_type":"Voice", "disposition":0, "speaker_rank":-1, "speaker_sex":"Any", "player_rank":-1},
            "speaker_id":"", "speaker_race":"", "speaker_class":"", "speaker_faction":"",
            "speaker_cell":"", "player_faction":"", "sound_path":"", "text":text,
            "quest_state":null, "filters":[], "script_text":""
        })).unwrap();
        PluginFile::from_bytes(name, file.to_bytes(), Some("windows-1251")).unwrap()
    };
    let mut app = app0;
    app.files = vec![build("master.esm", "Сюда!"), build("working.esp", "Сюда! Вор!")];
    app.active = Some(1);
    app.st.hl_mod = true;
    app.rebuild();
    let dial = (1..app.files[1].recs.len()).find(|&i| &app.files[1].recs[i].tag == b"DIAL").unwrap();
    let info = (1..app.files[1].recs.len()).find(|&i| &app.files[1].recs[i].tag == b"INFO").unwrap();
    assert!(app.revert_override(1, info));
    assert!(app.files[1].recs[dial].hidden, "an unchanged topic copy without responses goes too");
    app.do_undo();
    assert!(!app.files[1].recs[dial].hidden && !app.files[1].recs[info].hidden, "one undo brings both back");
    // тема, оставшаяся пустой от прежних откатов, откатывается сама
    app.push_undo(1, info);
    app.files[1].recs[info].hidden = true;
    app.rebuild();
    assert!(app.revert_override(1, dial), "an empty topic copy can be reverted");
    assert!(app.files[1].recs[dial].hidden);
}

#[test]
fn q_menu_select_in_cell_view_selects_that_row_without_moving_the_camera() {
    use serde_json::json;
    let mut app = app();
    for id in ["sel_a", "sel_b"] {
        let mut m = mfrcs::core::template(b"MISC").unwrap();
        m["id"] = json!(id);
        app.insert_value(*b"MISC", m).unwrap();
    }
    let r = |id: &str, n: u32, x: f64| json!({"id": id, "mast_index": 0, "refr_index": n, "temporary": true, "translation": [x, 0., 0.], "rotation": [0., 0., 0.]});
    let (f, rec) = app.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "Select Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [r("sel_a", 20, 0.), r("sel_b", 21, 100.)]
    })).unwrap();
    app.rebuild();
    app.r3_load_cell(f, rec);
    let i = app.r3.insts.iter().position(|s| s.num == 21).expect("sel_b is loaded");
    app.r3.sel = [i].into();
    app.r3.sel_last = Some(i);
    let cam = app.r3.cam.pos;
    assert!(app.select_in_cell_view());
    assert_eq!(app.cv_sel, Some((f, rec)));
    let row = app.cv_osel.expect("a row is selected");
    assert!(matches!(&app.cv_objs[row].key, super::ui::CvKey::Ref(_, 21)), "the row of the selected object");
    assert!(app.cv_goto, "the list scrolls to it");
    assert_eq!(app.r3.cam.pos, cam);
    assert!(app.r3.focus.is_none());
}

#[test]
fn search_replace_adds_the_missing_master_of_found_objects() {
    use serde_json::json;
    // мастер M.esm с объектом в ячейке и активный плагин без мастеров (как Fabricant Guar.ESP без MFR.esm)
    let mut m = app();
    for id in ["sr_a", "sr_b"] { m.files[0].insert_new(1, json!({ "type": "Static", "flags": "", "id": id, "mesh": "" })).unwrap(); }
    m.insert_value(*b"CELL", json!({
        "type": "Cell", "flags": "", "name": "SR Master Test",
        "data": {"flags": "IS_INTERIOR", "grid": [0, 0]},
        "references": [{ "id": "sr_a", "mast_index": 0, "refr_index": 1, "temporary": true, "translation": [0., 0., 0.], "rotation": [0., 0., 0.] }]
    })).unwrap();
    let master = PluginFile::from_bytes("M.esm", m.files[0].to_bytes(), Some("windows-1251")).unwrap();
    let mut app = app();
    let plugin = PluginFile::from_bytes("P.esp", app.files[0].to_bytes(), Some("windows-1251")).unwrap();
    app.files = vec![master, plugin];
    app.active = Some(1);
    app.rebuild();
    app.recount_refs();
    let before = app.files[1].to_bytes();
    app.sr_add_masters = false;
    assert!(app.sr_run("sr_a", "sr_b", true, false, false, false, vec![], vec![]).is_err(), "без мастера объект пропускается");
    assert_eq!(app.files[1].to_bytes(), before);
    app.sr_add_masters = true;
    app.sr_run("sr_a", "sr_b", true, false, false, false, vec![], vec![]).unwrap();
    assert_eq!(super::render::masters_of(&app.files[1]), ["m.esm"]);
    app.recount_refs();
    assert_eq!(app.counts.get("sr_b").copied().unwrap_or(0), 1);
    app.do_undo();
    assert_eq!(app.files[1].to_bytes(), before, "одна отмена убирает и замену, и мастер");
}

fn esm_bytes(recs: &[Vec<u8>]) -> Vec<u8> {
    let mut h = vec![0u8; 300]; h[..4].copy_from_slice(&1.3f32.to_le_bytes());
    let mut body = b"HEDR".to_vec(); body.extend(300u32.to_le_bytes()); body.extend(h);
    let mut bytes = b"TES3".to_vec(); bytes.extend((body.len() as u32).to_le_bytes()); bytes.extend([0; 8]); bytes.extend(body);
    for r in recs { bytes.extend(r); }
    bytes
}

fn raw_rec(tag: &[u8; 4], subs: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut body = vec![];
    for (t, d) in subs { body.extend(*t); body.extend((d.len() as u32).to_le_bytes()); body.extend(d); }
    let mut r = tag.to_vec(); r.extend((body.len() as u32).to_le_bytes()); r.extend([0; 8]); r.extend(body);
    r
}

fn ltex_rec(id: &str, idx: u32, file: &str) -> Vec<u8> {
    let z = |s: &str| { let mut v = s.as_bytes().to_vec(); v.push(0); v };
    raw_rec(b"LTEX", &[(b"NAME", z(id)), (b"INTV", idx.to_le_bytes().to_vec()), (b"DATA", z(file))])
}

/// VTEX ищется в LTEX того же плагина, где лежит LAND: текстура из другого мастера при записи
/// копируется в активный плагин под новым номером, а старые плитки ячейки из мастера перенумеровываются
#[test]
fn land_texture_paint_uses_the_active_plugin_numbering() {
    let mut app = app();
    let mut xy = 1i32.to_le_bytes().to_vec(); xy.extend(2i32.to_le_bytes());
    let vtex: Vec<u8> = (0..256).flat_map(|_| 1u16.to_le_bytes()).collect();
    let land = raw_rec(b"LAND", &[(b"INTV", xy), (b"DATA", 8u32.to_le_bytes().to_vec()), (b"VTEX", vtex)]);
    let m1 = PluginFile::from_bytes("m1.esm", esm_bytes(&[ltex_rec("Dirt", 0, "dirt.dds"), land]), Some("windows-1251")).unwrap();
    let m2 = PluginFile::from_bytes("m2.esm", esm_bytes(&[ltex_rec("Roots", 0, "roots.dds")]), Some("windows-1251")).unwrap();
    let act = app.files.pop().unwrap();
    app.files = vec![m1, m2, act]; app.active = Some(2); app.rebuild();
    let land_ri = app.files[0].recs.iter().position(|r| &r.tag == b"LAND").unwrap();
    app.r3.land_src.insert((1, 2), (0, land_ri));
    app.r3.land_names.insert((0, 0), ("Dirt".into(), "dirt.dds".into()));
    app.r3.land_names.insert((1, 0), ("Roots".into(), "roots.dds".into()));
    app.land_start();
    // одинаковый номер 1 у двух мастеров - разные текстуры
    let roots = app.r3.land_act_val(&app.files, "Roots");
    assert!(roots != 0);
    let files = std::mem::take(&mut app.files);
    app.r3.land_paint_tex(&files, [8192.0 + 64.0, 16384.0 + 64.0, 0.0], roots);
    app.files = files;
    let t = app.r3.land_tex[&(1, 2)];
    let dirt = app.r3.land_act.iter().find(|e| e.1 == "Dirt").unwrap().0;
    assert_ne!(dirt, roots);
    assert_eq!(t[0], roots);
    assert_eq!(t[255], dirt);
    assert_eq!(app.r3.act_id(t[0]).as_deref(), Some("Roots"));
    app.land_stop(true);
    let a = &app.files[2];
    let ltex: Vec<(String, u32)> = a.recs.iter().enumerate().filter(|(_, r)| &r.tag == b"LTEX" && !r.hidden).map(|(ri, r)| (r.id.clone(), a.record_json(ri).unwrap()["index"].as_u64().unwrap() as u32)).collect();
    assert!(ltex.contains(&("Roots".to_string(), roots as u32 - 1)), "{ltex:?}");
    assert!(ltex.contains(&("Dirt".to_string(), dirt as u32 - 1)), "{ltex:?}");
    assert!(a.recs.iter().any(|r| &r.tag == b"LAND"));
}

/// повреждённые плагины (обрезанные, с испорченными байтами) не должны ронять редактор: открытие, разбор записей в JSON
/// и разбор ячеек для окна рендера. Источник — любой esp из переменной MFRCS_FUZZ_ESP
#[test]
#[ignore]
fn damaged_plugins_do_not_panic() {
    let Ok(path) = std::env::var("MFRCS_FUZZ_ESP") else { return };
    let src = std::fs::read(path).unwrap();
    let runs: u64 = std::env::var("MFRCS_FUZZ_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(2000);
    let mut seed = 0x9E37_79B9_7F4A_7C15u64;
    let mut rnd = |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n.max(1) as u64) as usize };
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let mut bad: Vec<String> = vec![];
    let (mut opened, mut slow) = (0, 0.0f32);
    for run in 0..runs {
        let mut b = src.clone();
        for _ in 0..1 + rnd(6) {
            let p = rnd(b.len());
            match rnd(4) { 0 => b[p] = rnd(256) as u8, 1 => { for k in p..(p + 4).min(b.len()) { b[k] = 0xFF; } } 2 => { for k in p..(p + 4).min(b.len()) { b[k] = 0; } } _ => { b.truncate(p.max(8)); } }
        }
        let t = std::time::Instant::now();
        let r = std::panic::catch_unwind(|| {
            let Ok(f) = mfrcs::core::PluginFile::from_bytes("fuzz.esp", b.clone(), Some("windows-1251")) else { return false };
            for i in 0..f.recs.len() {
                let _ = f.record_json(i);
                if f.recs[i].tag == *b"CELL" {
                    let (mut refs, mut ix, mut info) = (vec![], Default::default(), Default::default());
                    let masters = super::render::masters_of(&f);
                    super::render::parse_cell(&f, 0, i, &masters, "fuzz.esp", &mut refs, &mut ix, &mut info);
                }
                let _ = super::render::subs(f.raw(i));
            }
            true
        });
        slow = slow.max(t.elapsed().as_secs_f32());
        match r { Ok(o) => opened += usize::from(o), Err(e) => bad.push(format!("{run}: {:?}", e.downcast_ref::<String>().cloned().or(e.downcast_ref::<&str>().map(|s| s.to_string())))) }
    }
    std::panic::set_hook(hook);
    println!("прогонов {runs}, открылось {opened}, паник {}, самый долгий {slow:.2} с", bad.len());
    for b in bad.iter().take(10) { println!("  {b}"); }
    assert!(bad.is_empty());
}

#[test]
fn new_responses_take_the_type_of_their_topic() {
    use serde_json::json;
    let mut app = app();
    let a = app.active.expect("active plugin");
    let info = |id: &str| json!({
        "type": "DialogueInfo", "flags": "", "id": id, "prev_id": "", "next_id": "",
        "data": {"dialogue_type":"Journal", "disposition":10, "speaker_rank":-1, "speaker_sex":"Any", "player_rank":-1},
        "speaker_id": "", "speaker_race": "", "speaker_class": "", "speaker_faction": "", "speaker_cell": "", "player_faction": "",
        "sound_path": "", "text": "Entry", "filters": [], "script_text": ""
    });
    // первая реплика файлов — из журнала, как в Morrowind.esm: она служит образцом
    let journal = app.files[a].insert_new(0, json!({"type":"Dialogue", "flags":"", "id":"a_journal", "dialogue_type":"Journal"})).unwrap();
    app.files[a].insert_new(journal, info("77")).unwrap();
    app.rebuild();
    let kinds = |app: &super::ui::App| -> Vec<String> { app.topic_infos.iter().map(|&(f, r)| app.files[f].record_json(r).unwrap()["data"]["dialogue_type"].as_str().unwrap().to_string()).collect() };
    for kind in ["Topic", "Greeting", "Journal"] {
        let (f, r) = app.insert_value(*b"DIAL", json!({"type":"Dialogue", "flags":"", "id": format!("new {kind}"), "dialogue_type": kind})).unwrap();
        app.load_topic(f, r);
        app.new_info_in_empty_topic();
        assert_eq!(kinds(&app), [kind]);
        app.info_insert(0, false, 0);
        assert_eq!(kinds(&app), [kind, kind]);
    }
    let kind = super::i18n::tl("Response type differs from its topic");
    let wrong = |app: &mut super::ui::App| super::pluginchecks::plugin_checks(app, Some(a)).iter().filter(|x| x.kind == kind).count();
    assert_eq!(wrong(&mut app), 0);
    let topic = app.files[a].insert_new(0, json!({"type":"Dialogue", "flags":"", "id":"broken", "dialogue_type":"Topic"})).unwrap();
    app.files[a].insert_new(topic, info("78")).unwrap();
    app.rebuild();
    assert_eq!(wrong(&mut app), 1);
}
