//! Compare the conditions of INFO records against the loaded dialogue.
use super::i18n::tl;
use super::ui::{App, Kind};
use eframe::egui;
use mfrcs::core::PluginFile;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

type Location = (usize, usize);
type TopicKey = (String, String);

struct Difference {
    topic: String,
    id: String,
    field: &'static str,
    file: String,
    loaded: String,
    target: Option<Location>,
}

pub struct DialogueComparison {
    path: String,
    checked: usize,
    gen: u64,
    rows: Vec<Difference>,
}

fn infos(file: &PluginFile) -> Vec<(TopicKey, usize)> {
    let mut topic = None;
    let mut out = Vec::new();
    for index in file.order() {
        let rec = &file.recs[index];
        if rec.hidden { continue; }
        match &rec.tag {
            b"DIAL" => topic = Some(rec.id.clone()),
            b"INFO" => if let Some(topic) = &topic { out.push(((topic.clone(), rec.id.to_lowercase()), index)); },
            _ => {}
        }
    }
    out
}

fn show(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => "—".into(),
        Some(Value::String(s)) if s.is_empty() => "—".into(),
        Some(Value::String(s)) => s.clone(),
        Some(value) => value.to_string(),
    }
}

fn display_filter(filter: Option<&Value>) -> String {
    let Some(f) = filter else { return "—".into() };
    let value = f.get("value").and_then(|v| v.get("data").or_else(|| v.get("value"))).or_else(|| f.get("value"));
    let value_type = f.pointer("/value/type");
    format!("#{} · {} · {} · {} {} {} [{}]", show(f.get("index")), show(f.get("filter_type")), show(f.get("function")), show(f.get("id")), show(f.get("comparison")), show(value), show(value_type))
}

fn filters(info: &Value) -> BTreeMap<(u64, usize), &Value> {
    let mut counts = HashMap::new();
    info["filters"].as_array().into_iter().flatten().map(|f| {
        let i = f["index"].as_u64().unwrap_or(u64::MAX);
        let occurrence = counts.entry(i).or_insert(0);
        let key = (i, *occurrence);
        *occurrence += 1;
        (key, f)
    }).collect()
}

fn compare_fields(file: &Value, loaded: &Value, mut difference: impl FnMut(&'static str, String, String)) {
    for (field, path) in [
        ("Disposition / Journal index", "/data/disposition"),
        ("Dialogue type", "/data/dialogue_type"),
        ("Speaker rank", "/data/speaker_rank"), ("Speaker sex", "/data/speaker_sex"),
        ("Player rank", "/data/player_rank"), ("Speaker", "/speaker_id"),
        ("Race", "/speaker_race"), ("Class", "/speaker_class"), ("Faction", "/speaker_faction"),
        ("Cell", "/speaker_cell"), ("PC faction", "/player_faction"),
        ("Sound Filename", "/sound_path"), ("Quest state", "/quest_state"),
    ] {
        let (a, b) = (file.pointer(path), loaded.pointer(path));
        let (before, after) = (show(a), show(b));
        if before != after { difference(field, before, after); }
    }

    let (a, b) = (filters(file), filters(loaded));
    let slots: std::collections::BTreeSet<_> = a.keys().chain(b.keys()).copied().collect();
    for slot in slots {
        let (a, b) = (a.get(&slot).copied(), b.get(&slot).copied());
        if a != b { difference("Function / Variable", display_filter(a), display_filter(b)); }
    }
}

fn compare_files(other: &PluginFile, files: &[PluginFile], gen: u64) -> DialogueComparison {
    let mut winners = HashMap::new();
    let mut aliases: HashMap<String, Vec<String>> = HashMap::new();
    for (f, file) in files.iter().enumerate() {
        for (key, record) in infos(file) { winners.insert(key, (f, record)); }
    }
    for ((topic, id), &(f, r)) in &winners {
        if files[f].recs[r].deleted() { continue; }
        aliases.entry(id.clone()).or_default().push(topic.clone());
    }
    for topics in aliases.values_mut() { topics.sort(); }
    let mut result = DialogueComparison { path: other.path.clone(), checked: 0, gen, rows: Vec::new() };
    for (key, record) in infos(other) {
        if other.recs[record].deleted() { continue; }
        result.checked += 1;
        let target = winners.get(&key).copied().filter(|&(f, r)| !files[f].recs[r].deleted());
        let mut push = |field, file, loaded| result.rows.push(Difference {
            topic: key.0.clone(), id: other.recs[record].id.clone(), field, file, loaded, target,
        });
        let Some((f, r)) = target else {
            let other_topics = aliases.get(&key.1).map(|t| t.join(", ")).unwrap_or_default();
            push("Response missing from this topic", "—".into(), other_topics);
            continue;
        };
        match (other.record_json(record), files[f].record_json(r)) {
            (Ok(a), Ok(b)) => compare_fields(&a, &b, push),
            (a, b) => push("Could not read the response", a.err().unwrap_or_default(), b.err().unwrap_or_default()),
        }
    }
    result
}

impl App {
    pub fn compare_dialogue_conditions(&mut self) {
        let mut picker = rfd::FileDialog::new().set_title(tl("Compare Dialogue Conditions")).add_filter("Morrowind", &["esp", "esm"]);
        let dir = self.plugin_output_dir();
        if dir.is_dir() { picker = picker.set_directory(dir); }
        let Some(path) = std::env::var_os("MFRCS_DLGCMP").map(std::path::PathBuf::from).or_else(|| picker.pick_file()) else { return };
        let enc = (self.st.enc != "auto").then_some(self.st.enc.as_str());
        match PluginFile::open(&path.to_string_lossy(), enc) {
            Ok(other) => {
                let report = compare_files(&other, &self.files, self.gen);
                self.open_dlg("Compare Dialogue Conditions", [1040., 690.], Kind::DialogueComparison(report));
            }
            Err(error) => self.log(error),
        }
    }

    pub(super) fn dialogue_comparison_dialog(&mut self, ui: &mut egui::Ui, report: &DialogueComparison) -> bool {
        let summary = format!("{} {}   ·   {} {}", tl("Responses checked:"), report.checked, tl("Differences:"), report.rows.len());
        let mut close = false;
        let mut open = None;
        egui::Frame::NONE.inner_margin(14).show(ui, |ui| {
            ui.label(&report.path);
            ui.label(&summary);
            if self.gen != report.gen { ui.label(tl("Loaded data changed after the check started.")); }
            ui.add_space(8.);
            egui::ScrollArea::vertical().max_height((ui.available_height() - 50.).max(60.)).show(ui, |ui| {
                for row in &report.rows {
                    let heading = format!("{} · {} · {}", row.topic, row.id, tl(row.field));
                    if ui.selectable_label(false, heading).double_clicked() && self.gen == report.gen { open = row.target; }
                    ui.indent((&row.topic, &row.id, row.field), |ui| {
                        ui.label(format!("{} {}", tl("Selected file:"), row.file));
                        ui.label(format!("{} {}", tl("Loaded data:"), row.loaded));
                    });
                    ui.separator();
                }
            });
            ui.add_space(10.);
            ui.horizontal(|ui| {
                if ui.button(tl("Save report")).clicked() {
                    let mut text = format!("{}\n{}\n\n", report.path, summary);
                    for row in &report.rows {
                        text.push_str(&format!("{} · {} · {}\n{} {}\n{} {}\n\n", row.topic, row.id, tl(row.field), tl("Selected file:"), row.file, tl("Loaded data:"), row.loaded));
                    }
                    if let Some(message) = super::worldcheck::save_text_report("Compare Dialogue Conditions", &text) { self.log(message); }
                }
                close = ui.button(tl("Close")).clicked();
            });
        });
        if let Some((f, r)) = open { self.open_editor(f, r); }
        close
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn comparison_matches_info_only_in_its_exact_topic_and_reports_typed_conditions() {
        let seed = crate::app::audit_tests::app().files[0].to_bytes();
        let build = |path, topics: &[(&str, &str, i32, bool)]| {
            let mut file = PluginFile::from_bytes(path, seed.clone(), Some("windows-1252")).unwrap();
            for &(topic, id, disposition, extra) in topics {
                let dial = file.insert_new(*file.order().last().unwrap(), json!({
                    "type":"Dialogue", "id":topic, "flags":"", "dialogue_type":"Topic"
                })).unwrap();
                let mut value = json!({
                    "type":"DialogueInfo", "flags":"", "id":id, "prev_id":"", "next_id":"",
                    "data":{"dialogue_type":"Topic", "disposition":disposition, "speaker_rank":-1, "speaker_sex":"Any", "player_rank":-1},
                    "speaker_id":"", "speaker_race":"", "speaker_class":"", "speaker_faction":"", "speaker_cell":"",
                    "player_faction":"", "sound_path":"", "text":"", "quest_state":null, "filters":[], "script_text":""
                });
                value["filters"] = json!([{
                    "index":0, "filter_type":"Function", "function":"PcLevel", "comparison":"GreaterEqual",
                    "id":"", "value":{"type":"Integer","data":disposition}
                }]);
                if extra {
                    value["filters"].as_array_mut().unwrap().push(json!({
                        "index":1, "filter_type":"Function", "function":"PcReputation", "comparison":"Less",
                        "id":"", "value":{"type":"Float","data":5.5}
                    }));
                }
                file.insert_new(dial, value).unwrap();
            }
            PluginFile::from_bytes(path, file.to_bytes(), Some("windows-1252")).unwrap()
        };
        let other = build("selected.esp", &[("Topic", "100", 20, false), ("Different case", "101", 5, false)]);
        let first = build("master.esm", &[("Topic", "100", 15, false)]);
        let latest = build("active.esp", &[("Topic", "100", 25, true), ("different case", "101", 5, false)]);
        let result = compare_files(&other, &[first, latest], 4);

        assert_eq!(result.checked, 2);
        assert_eq!(result.rows.len(), 4);
        let disposition = result.rows.iter().find(|r| r.field == "Disposition / Journal index").unwrap();
        assert_eq!((&*disposition.file, &*disposition.loaded), ("20", "25"));
        assert_eq!(disposition.target.unwrap().0, 1);
        assert!(result.rows.iter().any(|r| r.file.contains("20 [Integer]") && r.loaded.contains("25 [Integer]")));
        assert!(result.rows.iter().any(|r| r.file == "—" && r.loaded.contains("5.5 [Float]")));
        assert!(result.rows.iter().any(|r| r.id == "101" && r.loaded == "different case" && r.target.is_none()));
    }
}
