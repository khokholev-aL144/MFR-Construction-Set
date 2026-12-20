use serde_json::{json, Value};
use std::{collections::HashMap, fs};

#[test]
fn merge_priorities_are_independent_and_keep_deleted_numbers_reserved() {
    let dir = std::env::temp_dir().join(format!("mfrcs-merge-priorities-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let inputs = ["base", "addon", "other"].map(|name| dir.join(format!("{name}.json")));
    let output = dir.join("merged.json");
    let references = |ids: Vec<Value>| json!({
        "type":"Cell", "name":"Test",
        "data":{"flags":"IS_INTERIOR","grid":[0,0]}, "references":ids
    });
    let placed = |id, refr_index, mast_index| json!({"id":id,"refr_index":refr_index,"mast_index":mast_index});
    let item = |name| json!({"type":"MiscItem","id":"SameItem","name":name});
    let inputs_json = [
        json!([
            {"type":"Header", "masters":[]},
            item("first"),
            references(vec![placed("first_ref", 7, 0)]),
        ]),
        json!([
            {"type":"Header", "masters":[]},
            item("preferred"),
            {"type":"GlobalVariable","id":"MWSE_MAX_REF_INDEX","value":{"type":"Long","data":20}},
            references(vec![placed("main_ref", 7, 0),json!({"id":"deleted_ref","refr_index":25,"mast_index":0,"deleted":true})]),
        ]),
        json!([
            {"type":"Header","masters":[["addon.esp",0]]},
            item("last"),
            references(vec![placed("replacement", 7, 1),placed("new_ref", 25, 0)]),
        ]),
    ];
    for (path, data) in inputs.iter().zip(inputs_json) { fs::write(path, data.to_string()).unwrap(); }
    let run = |flags: &[&str]| {
        let mut args = vec!["mfrjson".into(), "merge".into(), output.to_string_lossy().into_owned()];
        args.extend(inputs.iter().map(|p| p.to_string_lossy().into_owned()));
        args.extend(flags.iter().map(|x| x.to_string()));
        mfrjson::merge::merge(&args);
        serde_json::from_slice::<Vec<Value>>(&fs::read(&output).unwrap()).unwrap()
    };
    let placed_refs = |output: &[Value]| -> HashMap<String, u64> {
        output.iter().filter_map(|o| o["references"].as_array()).flatten().map(|r| (
            r["id"].as_str().unwrap().to_owned(), r["refr_index"].as_u64().unwrap()
        )).collect()
    };
    let default = run(&[]);
    assert!(default.iter().any(|o| o["id"] == "SameItem" && o["name"] == "last"));
    let refs = placed_refs(&default);
    assert_eq!(refs["first_ref"], 7);
    assert!(refs["replacement"] > 25 && refs["new_ref"] > 25);
    let explicit = run(&["--ref-priority","2","--id-priority","1"]);
    assert!(explicit.iter().any(|o| o["id"] == "SameItem" && o["name"] == "first"));
    let refs = placed_refs(&explicit);
    assert_eq!(refs["main_ref"], 7);
    assert!(refs["first_ref"] > 25 && refs["new_ref"] > 25);
    assert!(!refs.contains_key("deleted_ref"));
    assert!(!refs.contains_key("replacement"));
    let max = *refs.values().max().unwrap();
    assert!(explicit.iter().any(|o| o["id"] == "MWSE_MAX_REF_INDEX" && o["value"]["data"] == max));
    for path in inputs.into_iter().chain([output]) { fs::remove_file(path).unwrap(); }
    fs::remove_dir(dir).unwrap();
}


#[test]
fn external_master_reference_deletions_and_moves_survive_merge() {
    let dir = std::env::temp_dir().join(format!("mfrcs-merge-external-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let input = dir.join("source.json");
    let output = dir.join("output.json");
    let records = json!([
        {"type":"Header","masters":[["Morrowind.esm",200]]},
        {"type":"Cell","name":"Original",
         "data":{"flags":"","grid":[3,4]},
         "references":[
            {"id":"deleted_external","refr_index":10,"mast_index":1,"deleted":true},
            {"id":"moved_external","refr_index":11,"mast_index":1,"moved_cell":[7,8]},
         ]}
    ]);
    fs::write(&input, records.to_string()).unwrap();
    mfrjson::merge::merge(&[String::new(), "merge".into(), output.to_string_lossy().into_owned(),
        input.to_string_lossy().into_owned()]);
    let merged: Vec<Value> = serde_json::from_slice(&fs::read(&output).unwrap()).unwrap();
    let references = merged.iter().find_map(|r| r.get("references")).unwrap();
    assert_eq!(references, &records[1]["references"]);
    fs::remove_file(input).unwrap();
    fs::remove_file(output).unwrap();
    fs::remove_dir(dir).unwrap();
}


#[test]
fn deletions_reach_the_merged_output_and_external_masters() {
    let dir = std::env::temp_dir().join(format!("mfrcs-merge-deletions-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let cell = |name: &str, flags: &str| json!({"type":"Cell","flags":flags,"name":name,"data":{"flags":"IS_INTERIOR","grid":[0,0]},"references":[]});
    let info = |id: &str, prev: &str, next: &str, flags: &str| json!({"type":"DialogueInfo","flags":flags,"id":id,"prev_id":prev,"next_id":next,"text":id});
    let topic = |id: &str, flags: &str| json!({"type":"Dialogue","flags":flags,"id":id,"dialogue_type":"Topic"});
    let base = json!([
        {"type":"Header","masters":[]},
        {"type":"MiscItem","flags":"","id":"kept","name":"kept"},
        {"type":"MiscItem","flags":"","id":"gone","name":"gone"},
        topic("greet", ""), info("1", "", "2", ""), info("2", "1", "", ""),
        cell("Gone Cell", ""),
    ]);
    let edit = json!([
        {"type":"Header","masters":[["base.esm",0]]},
        {"type":"MiscItem","flags":"DELETED","id":"gone","name":"gone"},
        topic("greet", ""), info("1", "", "2", "DELETED"),
        cell("Gone Cell", "DELETED"),
    ]);
    let external = json!([
        {"type":"Header","masters":[["Morrowind.esm",0]]},
        {"type":"MiscItem","flags":"DELETED","id":"ext_item","name":""},
        {"type":"MiscItem","flags":"DELETED","id":"kept","name":"kept"},
        topic("ext_topic", "DELETED"),
        topic("ext_greet", ""), info("9", "", "", "DELETED"),
        cell("Ext Cell", "DELETED"),
    ]);
    let write = |name: &str, data: &Value| { let p = dir.join(name); fs::write(&p, data.to_string()).unwrap(); p.to_string_lossy().into_owned() };
    let (base, edit, external) = (write("base.json", &base), write("edit.json", &edit), write("external.json", &external));
    let output = dir.join("merged.json");
    let run = |inputs: &[&String]| {
        let mut args = vec![String::new(), "merge".into(), output.to_string_lossy().into_owned()];
        args.extend(inputs.iter().map(|p| p.to_string()));
        mfrjson::merge::merge(&args);
        serde_json::from_slice::<Vec<Value>>(&fs::read(&output).unwrap()).unwrap()
    };
    let has = |out: &[Value], id: &str| out.iter().any(|o| o["id"] == id || o["name"] == id);
    let dead = |out: &[Value], id: &str| out.iter().any(|o| (o["id"] == id || o["name"] == id) && o["flags"].as_str().unwrap_or("").contains("DELETED"));

    let internal = run(&[&base, &edit]);
    assert!(has(&internal, "kept") && !has(&internal, "gone") && !has(&internal, "Gone Cell"));
    assert!(!has(&internal, "1"));
    let reply = internal.iter().find(|o| o["id"] == "2").unwrap();
    assert_eq!((reply["prev_id"].as_str(), reply["next_id"].as_str()), (Some(""), Some("")));

    let with_external = run(&[&base, &edit, &external]);
    for id in ["ext_item", "kept", "ext_topic", "9", "Ext Cell", "gone", "Gone Cell", "1"] {
        assert!(dead(&with_external, id), "{id} must stay deleted");
    }
    assert!(!with_external.iter().any(|o| o["id"] == "ext_topic" && !o["flags"].as_str().unwrap_or("").contains("DELETED")));
    fs::remove_dir_all(dir).unwrap();
}
