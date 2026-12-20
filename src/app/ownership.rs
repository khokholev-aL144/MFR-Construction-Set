//! Personal owners of placed references in the NPC's cell.
use eframe::egui::{self, Color32, Ui};
use serde_json::json;
use std::collections::HashMap;

use super::{
    grid,
    i18n::tl,
    r3edit::{CellKey, EOp, RefSrc},
    render::Focus,
    ui::{App, Kind},
};

pub(super) type Marks = HashMap<String, HashMap<u32, [f32; 3]>>;

const OWNER: [f32; 3] = [0.95, 0.72, 0.19];
const ITEM: [f32; 3] = [0.26, 0.69, 1.];
const CONTAINER: [f32; 3] = [0.23, 0.86, 0.49];
const ACTIVATOR: [f32; 3] = [0.83, 0.47, 1.];

fn color(rgb: [f32; 3]) -> Color32 {
    Color32::from_rgb(
        (rgb[0] * 255.) as u8,
        (rgb[1] * 255.) as u8,
        (rgb[2] * 255.) as u8,
    )
}

fn class(tag: &[u8; 4]) -> Option<[f32; 3]> {
    match tag {
        b"ACTI" => Some(ACTIVATOR),
        b"CONT" => Some(CONTAINER),
        tag if super::dialogs::ITEM_TAGS.contains(&tag) => Some(ITEM),
        _ => None,
    }
}

struct Entry {
    id: String,
    reference: RefSrc,
    tag: [u8; 4],
    color: [f32; 3],
}

pub(super) struct Ownership {
    npc: String,
    owner: (String, u32),
    cell: CellKey,
    entries: Vec<Entry>,
    selected: Option<usize>,
    gen: Option<u64>,
}

impl App {
    pub(super) fn open_ownership(&mut self, src: RefSrc, npc: String) {
        let Some(cell) = self.r3_cell_key_of(&src) else {
            return;
        };
        for d in self.dlgs.iter_mut().chain(self.pending.iter_mut()) {
            if matches!(d.kind, Kind::Ownership(_)) {
                d.open = false;
            }
        }
        self.open_dlg(
            "Ownership",
            [560., 365.],
            Kind::Ownership(Box::new(Ownership {
                npc,
                owner: (src.owner, src.num),
                cell,
                entries: Vec::new(),
                selected: None,
                gen: None,
            })),
        );
    }

    pub(super) fn open_selected_ownership(&mut self) {
        let refs = self.r3.sel_refs();
        let [i] = refs.as_slice() else { return };
        let s = &self.r3.insts[*i];
        if &s.tag == b"NPC_" {
            self.open_ownership(
                RefSrc {
                    owner: s.owner.clone(),
                    num: s.num,
                    file: s.file,
                    rec: s.rec,
                },
                s.id.clone(),
            );
        }
    }

    pub(super) fn open_cell_npc_ownership(&mut self, id: String, owner: String, num: u32) {
        let Some((f, r)) = self.cv_for else { return };
        let Some(cell) = super::r3edit::rec_cell_key(&self.files[f], r) else {
            return;
        };
        let group = self.ownership_cell_records(&cell);
        if let Some((_, _, file, rec)) = super::render::cell_refs(&self.files, &group, &id)
            .into_iter()
            .find(|(o, n, ..)| o == &owner && *n == num)
        {
            self.open_ownership(
                RefSrc {
                    owner,
                    num,
                    file,
                    rec,
                },
                id,
            );
        }
    }

    fn ownership_cell_records(&self, cell: &CellKey) -> Vec<(usize, usize)> {
        self.files
            .iter()
            .enumerate()
            .flat_map(|(f, file)| {
                file.recs.iter().enumerate().filter_map(move |(r, record)| {
                    (!record.hidden
                        && &record.tag == b"CELL"
                        && super::r3edit::rec_cell_key(file, r).as_ref() == Some(cell))
                    .then_some((f, r))
                })
            })
            .collect()
    }

    fn ownership_edit(&mut self, win: &Ownership, refs: Vec<RefSrc>, assign: bool) {
        if self.active.is_none() {
            return;
        }
        let mut cache = HashMap::new();
        let ops = refs.into_iter().filter_map(|src| {
            if self.r3_cell_key_of(&src).as_ref() != Some(&win.cell) { return None; }
            let item = self.r3_item_json(&src, &mut cache)?;
            let owner = if assign { json!(win.npc) } else { serde_json::Value::Null };
            let patch = json!({"owner": owner, "owner_faction": null, "owner_faction_rank": null, "owner_global": null});
            Some(EOp::Item(src, win.cell.clone(), item, patch))
        }).collect();
        self.r3_commit(ops);
    }

    pub(super) fn ownership_ui(&mut self, ui: &mut Ui, window: &mut Ownership) -> bool {
        if window.gen != Some(self.gen) {
            let records = self.ownership_cell_records(&window.cell);
            window.entries = super::render::personal_refs(&self.files, &records, &window.npc)
                .into_iter()
                .filter_map(|(id, reference)| {
                    let tag = [b"CONT", b"ACTI"]
                        .into_iter()
                        .chain(super::dialogs::ITEM_TAGS)
                        .find(|tag| {
                            let key = (
                                String::from_utf8_lossy(&tag[..]).into_owned(),
                                id.to_lowercase(),
                            );
                            self.win
                                .get(&key)
                                .is_some_and(|&(file, rec)| !self.files[file].recs[rec].deleted())
                        })?;
                    Some(Entry {
                        id,
                        reference,
                        tag: *tag,
                        color: class(tag)?,
                    })
                })
                .collect();
            window.entries.sort_by(|a, b| {
                a.id.to_lowercase()
                    .cmp(&b.id.to_lowercase())
                    .then(a.reference.num.cmp(&b.reference.num))
            });
            window.selected = None;
            window.gen = Some(self.gen);
            let mut marks = Marks::new();
            for entry in &window.entries {
                marks
                    .entry(entry.reference.owner.clone())
                    .or_default()
                    .insert(entry.reference.num, entry.color);
            }
            marks
                .entry(window.owner.0.clone())
                .or_default()
                .insert(window.owner.1, OWNER);
            self.r3.ownership = marks;
            ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
        }
        ui.spacing_mut().item_spacing = egui::vec2(10., 6.);
        ui.colored_label(color(OWNER), &window.npc);
        ui.horizontal_wrapped(|ui| {
            ui.colored_label(color(ITEM), tl("Owned items"));
            ui.colored_label(color(CONTAINER), tl("Containers"));
            ui.colored_label(color(ACTIVATOR), tl("Activator"));
        });
        let size = egui::vec2(ui.available_width(), (ui.available_height() - 34.).max(45.));
        let heads = [tl("Object ID").into(), tl("Type").into(), "FRMR".into()];
        let grid = grid::grid(
            ui,
            ui.id().with("owned_references"),
            size,
            &heads,
            &[235., 150., 95.],
            window.entries.len(),
            18.,
            20.,
            None,
            &|i| window.selected == Some(i),
            &mut |i, column| {
                let e = &window.entries[i];
                let text = match column {
                    0 => e.id.clone(),
                    1 => tl(super::ui::type_title(&e.tag)).into(),
                    _ => format!("{} · {}", e.reference.owner, e.reference.num),
                };
                let mut cell = grid::GCell::new(text);
                if column == 1 {
                    cell.color = Some(color(e.color));
                }
                cell
            },
            &mut |_, _| {},
        );
        if let Some(i) = grid.click {
            window.selected = Some(i);
        }
        if let Some(i) = grid.dbl {
            let r = &window.entries[i].reference;
            self.goto_object(&window.cell, Focus::Obj(r.owner.clone(), r.num));
        }
        let targets: Vec<_> = self
            .r3
            .sel_refs()
            .into_iter()
            .filter_map(|i| {
                let s = &self.r3.insts[i];
                if class(&s.tag).is_none() {
                    return None;
                }
                let src = RefSrc {
                    owner: s.owner.clone(),
                    num: s.num,
                    file: s.file,
                    rec: s.rec,
                };
                (self.r3_cell_key_of(&src).as_ref() == Some(&window.cell)).then_some(src)
            })
            .collect();
        let mut close = false;
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    self.active.is_some() && !targets.is_empty(),
                    egui::Button::new(tl("Assign owner to selection")),
                )
                .clicked()
            {
                self.ownership_edit(window, targets, true);
            }
            if ui
                .add_enabled(
                    self.active.is_some() && window.selected.is_some(),
                    egui::Button::new(tl("Clear owner")),
                )
                .clicked()
            {
                if let Some(entry) = window.selected.and_then(|i| window.entries.get(i)) {
                    self.ownership_edit(window, vec![entry.reference.clone()], false);
                }
            }
            close = ui.button(tl("Close")).clicked();
        });
        close
    }
}

#[test]
fn personal_ownership_skips_factions_and_deleted_refs() {
    let mut app = super::audit_tests::app();
    let rec = app.files[0].insert_new(0, json!({
        "type": "Cell", "flags": "", "name": "Owner room",
        "data": { "flags": "IS_INTERIOR", "grid": [0, 0] },
        "references": [
            {"mast_index": 0, "refr_index": 1, "id": "test_item", "temporary": false,
             "translation": [0, 0, 0], "rotation": [0, 0, 0], "owner": "Merchant"},
            {"mast_index": 0, "refr_index": 2, "id": "test_item", "temporary": false,
             "translation": [0, 0, 0], "rotation": [0, 0, 0], "owner_faction": "Merchant"},
            {"mast_index": 0, "refr_index": 3, "id": "test_item", "temporary": false,
             "translation": [0, 0, 0], "rotation": [0, 0, 0], "owner": "Merchant", "deleted": true}
        ]
    })).unwrap();
    let found = super::render::personal_refs(&app.files, &[(0, rec)], "merchant");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1.num, 1);
}

#[test]
#[ignore = "requires local MFR assets"]
fn raven_rock_ownership_supplies_render_batches() {
    use super::r3math::{mul, sub};
    let game = std::path::PathBuf::from(std::env::var_os("MFRCS_AUDIT_GAME").unwrap());
    let master = game.join("Data Files/Morrowind.esm");
    let mut app = super::audit_tests::app();
    app.files = vec![
        mfrcs::core::PluginFile::open(master.to_str().unwrap(), Some("windows-1251")).unwrap(),
    ];
    app.active = None;
    app.assets = super::assets::Assets::new(game);
    app.rebuild();
    let (file, rec) = app
        .cell_list()
        .into_iter()
        .find(|&(f, r)| app.files[f].recs[r].id == "Raven Rock, Bar")
        .unwrap();
    app.r3_load_cell(file, rec);
    while app.r3_pump() {}
    let actor = app
        .r3
        .insts
        .iter()
        .position(|s| &s.tag == b"NPC_" && s.id.eq_ignore_ascii_case("Alcedonia Amnis"))
        .unwrap();
    let position = app.r3.insts[actor].pos;
    app.r3.sel.insert(actor);
    app.open_selected_ownership();
    let mut dlg = app.pending.pop().unwrap();
    let Kind::Ownership(window) = &mut dlg.kind else {
        panic!("expected ownership dialog")
    };
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            app.ownership_ui(ui, window);
        });
    });
    assert!(
        window.entries.len() > 100,
        "Raven Rock should have the innkeeper's references"
    );
    app.r3.cam.pos = sub(position, mul(app.r3.cam.fwd(), 300.));
    app.r3.build_frame(1.5, (900., 600.));
    assert!(!app
        .r3
        .shared
        .lock()
        .unwrap()
        .frame
        .ownership_batches
        .is_empty());
    app.r3.ownership.clear();
    app.r3.build_frame(1.5, (900., 600.));
    assert!(app
        .r3
        .shared
        .lock()
        .unwrap()
        .frame
        .ownership_batches
        .is_empty());
}
