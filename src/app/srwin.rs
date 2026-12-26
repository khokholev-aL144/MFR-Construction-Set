//! Search & Replace как в TES CS (замена объектов в мире) и отдельная форма текстового поиска с заменой
use super::dialogs::Lay;
use super::grid::{grid, GCell};
use super::i18n::{is_ru, tl};
use super::r3edit::{CellKey, EOp, RefSrc};
use super::ui::*;
use super::widgets as w;
use eframe::egui::{self, TextEdit, Ui, Vec2};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::rc::Rc;

/// идущая замена текста: обрабатывается по кадрам, чтобы окно не зависало и показывало ход работы
pub struct ReplJob { pub recs: Vec<usize>, pub pos: usize, pub everywhere: bool, pub subs: usize, pub changed: usize, pub re: regex::Regex, pub to: String, pub literal: bool, pub file: usize, pub grp: u32, pub long: Vec<String> }

pub struct SrWin { pub v: Value, pub ids: Rc<Vec<String>>, pub last_sel: Option<(String, u32)>, /* почему последняя попытка ничего не нашла: пишется в самом окне */ pub err: String }

/// строка предпросмотра замены в листах и контейнерах
pub struct SrRow { pub on: bool, pub kind: &'static str, pub rec_id: String, pub detail: String, pub key: (String, String), pub value: Value, pub n: usize }

/// окно «что будет заменено» для листов и контейнеров: применяется только отмеченное
pub struct SrPrev { pub from: String, pub to: String, pub cur: bool, pub sel: bool, pub placed: Option<usize>, pub placed_on: bool, pub rows: Vec<SrRow>, pub notes: Vec<String> }

impl App {
    /// шаг замены текста: пока идет задача, каждый кадр обрабатывает записи в пределах ~40 мс и показывает мини-форму с прогрессом
    pub fn repl_step(&mut self, ctx: &egui::Context) {
        let Some(mut j) = self.repl_job.take() else { return };
        let t0 = std::time::Instant::now();
        self.defer_rebuild = true;
        // вся замена — одна группа отмены: один Ctrl+Z возвращает все записи
        self.undo_group = j.grp;
        let keys: &[&str] = if j.everywhere { &[] } else { &["name", "text", "script_text", "description"] };
        while j.pos < j.recs.len() && t0.elapsed().as_millis() < 40 {
            let r = j.recs[j.pos];
            j.pos += 1;
            let Ok(mut v) = self.files[j.file].record_json(r) else { continue };
            // имя ячейки — её ID, на него ссылаются двери, скрипты и AI
            let kind = v.get("type").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if kind == "Script" || kind == "Cell" { continue; }
            // ID реплики и её соседей задают цепочку темы, замена в них порвала бы её
            let chain: Vec<(&str, Value)> = if kind == "DialogueInfo" { ["id", "prev_id", "next_id"].iter().filter_map(|k| v.get(*k).map(|x| (*k, x.clone()))).collect() } else { vec![] };
            let n = super::tools::replace_in(&mut v, &j.re, &j.to, j.literal, keys);
            for (k, x) in chain { v[k] = x; }
            let long = kind == "DialogueInfo" && v.get("text").and_then(|x| x.as_str()).is_some_and(|t| t.chars().count() > 512);
            if n > 0 && self.edit_commit(j.file, r, v).is_some() {
                j.changed += 1; j.subs += n;
                if long { j.long.push(self.files[j.file].recs[r].id.clone()); }
            }
        }
        self.undo_group = 0;
        self.defer_rebuild = false;
        let total = j.recs.len();
        if j.pos >= total {
            if self.rebuild_pending { self.rebuild_pending = false; self.rebuild(); }
            self.hits.clear();
            let msg = if is_ru() { format!("Заменено: {} вхождений в {} записях (скрипты и ячейки не трогались, текст скриптов нужно перекомпилировать)", j.subs, j.changed) } else { format!("Replaced: {} occurrences in {} records (scripts and cells were not changed: recompile scripts)", j.subs, j.changed) };
            self.log(msg);
            if !j.long.is_empty() {
                self.log(if is_ru() { format!("Внимание: текст реплик длиннее 512 символов: {}", j.long.join(", ")) } else { format!("Warning: response text longer than 512 characters: {}", j.long.join(", ")) });
            }
            return;
        }
        let ru = is_ru();
        let title = if ru { "Замена" } else { "Replace" };
        super::ui::top_win(ctx, self.st.sep_windows, "repl_progress", title, egui::Window::new(title).id(egui::Id::new("repl_progress")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 400.0, None, None, |ui| {
            ui.set_min_width(380.0);
            let frac = j.pos as f32 / total.max(1) as f32;
            ui.add(egui::ProgressBar::new(frac).show_percentage().desired_width(380.0));
            ui.add_space(4.0);
            ui.label(if ru { format!("Обработано записей: {} из {}", j.pos, total) } else { format!("Records processed: {} of {}", j.pos, total) });
            ui.label(if ru { format!("Сделано замен: {} в {} записях", j.subs, j.changed) } else { format!("Replacements made: {} in {} records", j.subs, j.changed) });
        });
        ctx.request_repaint();
        self.repl_job = Some(j);
    }

    /// ID объектов, которые можно положить в ячейку, по алфавиту
    fn sr_ids(&mut self) -> Rc<Vec<String>> { self.ids(&super::render::PLACEABLE) }

    /// ID для «Заменить на»: следующий по алфавиту объект того же типа (NPC → следующий NPC), у последнего — предыдущий
    pub(super) fn sr_next_id(&mut self, id: &str) -> String {
        let Some(tag) = self.win_placeable(&id.to_lowercase()) else { return String::new() };
        let ids = self.ids(&[&tag]);
        let Some(p) = ids.iter().position(|x| x.eq_ignore_ascii_case(id)) else { return ids.first().cloned().unwrap_or_default() };
        ids.get(p + 1).or_else(|| p.checked_sub(1).and_then(|q| ids.get(q))).cloned().unwrap_or_default()
    }

    pub fn open_sr(&mut self) {
        let ids = self.sr_ids();
        // выбранный в окне рендера объект сразу становится предметом поиска, а замена — следующий ID того же типа
        let (a, b) = match self.sr_selected() {
            Some((_, _, id)) => { let next = self.sr_next_id(&id); (id, next) }
            // без выбранного объекта окно помнит ID прошлой замены, пока они есть в файлах
            None => match self.sr_last.clone().filter(|(a, b)| [a, b].iter().all(|x| self.win_placeable(&x.to_lowercase()).is_some())) {
                Some(p) => p,
                None => (ids.first().cloned().unwrap_or_default(), ids.get(1).cloned().unwrap_or_default()),
            },
        };
        let [placed, cur, sel, lists, conts] = self.sr_options;
        let win = SrWin { v: json!({ "from": a, "to": b, "cur": cur, "sel": sel, "placed": placed, "lists": lists, "conts": conts }), ids, last_sel: None, err: String::new() };
        self.open_tool(Kind::Sr(win), "Search & Replace", [475.0, 450.0]);
    }

    /// выбранный в окне рендера объект плагина: владелец, номер, ID
    fn sr_selected(&self) -> Option<(String, u32, String)> {
        let i = self.r3.sel_last.filter(|i| self.r3.sel.contains(i))?;
        let s = self.r3.insts.get(i)?;
        if s.file == usize::MAX || s.num == 0 { return None; }
        Some((s.owner.clone(), s.num, s.id.clone()))
    }

    pub fn sr_dialog(&mut self, ui: &mut Ui, s: &mut SrWin) -> bool {
        let l = Lay::begin(ui, [475.0, 450.0], 28.0);
        let ru = is_ru();
        // выбрали в окне рендера другой объект: он становится предметом поиска
        match self.sr_selected() {
            Some((ow, n, id)) => {
                if s.last_sel.as_ref() != Some(&(ow.clone(), n)) {
                    s.last_sel = Some((ow, n));
                    if !w::gs(&s.v, "/from").eq_ignore_ascii_case(&id) {
                        let next = self.sr_next_id(&id);
                        w::set(&mut s.v, "/from", json!(id));
                        w::set(&mut s.v, "/to", json!(next));
                    }
                }
            }
            None => s.last_sel = None,
        }
        let before = s.v.clone();
        let loaded = self.r3.cell.is_some();
        let (mut placed, mut lists, mut conts) = (w::gb(&s.v, "/placed"), w::gb(&s.v, "/lists"), w::gb(&s.v, "/conts"));
        l.lab(ui, 20.0, 38.0, tl("Search for"));
        l.idc_req(ui, &mut s.v, "/from", &s.ids, 130.0, 38.0, 320.0);
        l.lab(ui, 20.0, 82.0, tl("Replace with"));
        l.idc_req(ui, &mut s.v, "/to", &s.ids, 130.0, 82.0, 320.0);
        let (mut cur, mut sel) = (w::gb(&s.v, "/cur"), w::gb(&s.v, "/sel"));
        l.at(ui, 20.0, 112.0, 400.0, 28.0, |ui, _| { w::cbox(ui, &mut placed, if ru { "Расставленные объекты" } else { "Placed objects" }); });
        let sub = loaded && placed;
        l.at(ui, 46.0, 140.0, 190.0, 28.0, |ui, _| { ui.add_enabled_ui(sub, |ui| w::cbox(ui, &mut cur, tl("Current Cell Only"))); });
        l.at(ui, 250.0, 140.0, 190.0, 28.0, |ui, _| { ui.add_enabled_ui(sub, |ui| w::cbox(ui, &mut sel, tl("Selection Only"))); });
        l.at(ui, 20.0, 172.0, 400.0, 28.0, |ui, _| { w::cbox(ui, &mut lists, if ru { "Левел-листы (Leveled Item / Creature)" } else { "Leveled lists (Leveled Item / Creature)" }); });
        l.at(ui, 20.0, 200.0, 420.0, 28.0, |ui, _| { w::cbox(ui, &mut conts, if ru { "Контейнеры и инвентари (контейнеры, NPC, существа)" } else { "Containers and inventories (containers, NPCs, creatures)" }); });
        let mut addm = self.sr_add_masters;
        l.at(ui, 20.0, 228.0, 440.0, 28.0, |ui, _| { ui.add_enabled_ui(placed, |ui| w::cbox(ui, &mut addm, if ru { "Подключить к плагину недостающие мастера объектов" } else { "Add missing masters of the objects to the plugin" })); });
        self.sr_add_masters = addm;
        w::set(&mut s.v, "/cur", json!(cur)); w::set(&mut s.v, "/sel", json!(sel));
        w::set(&mut s.v, "/placed", json!(placed)); w::set(&mut s.v, "/lists", json!(lists)); w::set(&mut s.v, "/conts", json!(conts));
        self.sr_options = [placed, cur, sel, lists, conts];
        let scope_unavailable = placed && ((cur || sel) && !loaded || sel && self.r3.sel.is_empty());
        let note = if scope_unavailable {
            tl("Load the cell and select the required objects before replacing.")
        } else if self.active.is_none() {
            if ru { "Активного плагина нет: замена создаст новый плагин со всеми загруженными мастерами (Файл → Данные → «Сделать активным», чтобы писать в свой)." } else { "No active plugin: replacing creates a new plugin with all loaded masters (File → Data → Set as Active to write into yours)." }
        } else if ru { "Замена записывается только в активный плагин. Сами записи объектов (ID) не меняются. Без окна рендера расставленные объекты меняются во всех ячейках. В листах и контейнерах перед заменой показывается список. Скрипты и диалоги не трогаются." } else { "Changes are written to the active plugin only. Object records (IDs) are not changed. With no cell loaded, placed objects are replaced in all cells. Lists and containers are previewed before replacing. Scripts and dialogues are not touched." };
        if s.v != before { s.err.clear(); }
        let text = if s.err.is_empty() { egui::RichText::new(note).weak() } else { egui::RichText::new(s.err.as_str()).color(w::RED) };
        l.at(ui, 20.0, 260.0, 435.0, 114.0, |ui, _| { ui.add(egui::Label::new(text).wrap()); });
        let from = w::gs(&s.v, "/from");
        let to = w::gs(&s.v, "/to");
        self.sr_last = Some((from.clone(), to.clone()));
        let ok_en = !self.files.is_empty() && !from.is_empty() && !to.is_empty() && !from.eq_ignore_ascii_case(&to) && (placed || lists || conts) && !scope_unavailable;
        let mut close = false;
        if l.btn(ui, 110.0, 380.0, 110.0, 40.0, tl("OK"), ok_en) {
            if lists || conts {
                match self.sr_preview(&from, &to, placed, cur, sel, lists, conts) { Ok(p) => { self.open_dlg("Search & Replace", [760.0, 560.0], Kind::SrPrev(p)); self.status.clear(); close = true; } Err(e) => { self.status = e.clone(); s.err = e; } }
            } else {
                match self.sr_run(&from, &to, true, cur, sel, false, vec![], vec![]) { Ok(()) => close = true, Err(e) => { self.status = e.clone(); s.err = e; } }
            }
        }
        if l.btn(ui, 255.0, 380.0, 110.0, 40.0, tl("Cancel"), true) { close = true; }
        close
    }

    /// заменяет объекты `from` на `to` в активном плагине: везде, в загруженной ячейке или только выбранные
    /// второе значение — объекты, которые нельзя заменить: их мастера нет в списке мастеров активного плагина (имя мастера → число)
    fn sr_placed_ops(&mut self, from: &str, to: &str, cur: bool, sel: bool) -> Result<(Vec<EOp>, std::collections::BTreeMap<String, usize>), String> {
        let Some(a) = self.active_or_new() else { return Err((if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" }).into()) };
        let mut cache: HashMap<(usize, usize), Value> = HashMap::new();
        let srcs = self.sr_sources(from, cur, sel)?;
        let mut ops: Vec<EOp> = vec![];
        let mut skipped = std::collections::BTreeMap::new();
        for (src, key) in srcs {
            // r3_commit молча пропустил бы такой объект, а отчёт посчитал бы его заменённым
            if self.mast_for(a, &src.owner).is_none() { *skipped.entry(self.files.get(src.file).map_or_else(|| src.owner.clone(), |f| f.name())).or_insert(0) += 1; continue; }
            let Some(item) = self.r3_item_json(&src, &mut cache) else { continue };
            ops.push(EOp::Item(src, key, item, json!({ "id": to })));
        }
        Ok((ops, skipped))
    }

    /// мастера, которых не хватает активному плагину `a` для найденных объектов и которые можно дописать (с их мастерами)
    fn sr_missing_masters(&self, a: usize, srcs: &[(RefSrc, CellKey)]) -> std::collections::BTreeSet<usize> {
        let declared: std::collections::HashSet<String> = super::render::masters_of(&self.files[a]).into_iter().collect();
        let mut out = std::collections::HashSet::new();
        for (src, _) in srcs {
            if self.mast_for(a, &src.owner).is_some() { continue; }
            let Some(fi) = self.files.iter().position(|f| f.name().eq_ignore_ascii_case(&src.owner)) else { continue };
            let mut found = std::collections::HashSet::new();
            found.insert(fi);
            if self.transfer_master(fi, a, &declared, &mut std::collections::HashSet::new(), &mut found) { out.extend(found); }
        }
        out.into_iter().filter(|&f| f != a && !declared.contains(&self.files[f].name().to_lowercase())).collect()
    }

    /// дописывает активному плагину недостающие мастера найденных объектов (шаг входит в текущую группу отмены)
    fn sr_connect_masters(&mut self, from: &str, cur: bool, sel: bool) -> Vec<String> {
        let Ok(srcs) = self.sr_sources(from, cur, sel) else { return vec![] };
        self.connect_masters_for(&srcs)
    }

    /// то же для готового списка объектов
    pub(super) fn connect_masters_for(&mut self, srcs: &[(RefSrc, CellKey)]) -> Vec<String> {
        let Some(a) = self.active else { return vec![] };
        let need = self.sr_missing_masters(a, srcs);
        if need.is_empty() || super::render::masters_of(&self.files[a]).len() + need.len() > 255 { return vec![]; }
        let list: Vec<(String, u64)> = need.iter().map(|&f| { let fl = &self.files[f]; (fl.name(), std::fs::metadata(&fl.path).map(|m| m.len()).unwrap_or(fl.bytes.len() as u64)) }).collect();
        let snap = self.files[a].snap(0);
        if self.files[a].append_transfer_masters(&list).is_err() { return vec![]; }
        self.undo.push(super::ui::Undo { grp: self.undo_group, file: a, rec: 0, snap });
        let names: Vec<String> = list.into_iter().map(|(n, _)| n).collect();
        vec![if is_ru() { format!("Подключены мастера: {}", names.join(", ")) } else { format!("Masters added: {}", names.join(", ")) }]
    }

    /// расставленные объекты `from`, которые затронет замена: все, в загруженной ячейке или выбранные
    fn sr_sources(&self, from: &str, cur: bool, sel: bool) -> Result<Vec<(RefSrc, CellKey)>, String> {
        let mut srcs: Vec<(RefSrc, CellKey)> = vec![];
        if sel {
            for j in self.r3.sel_refs() {
                let s = &self.r3.insts[j];
                let src = RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec };
                if let Some(k) = self.r3_cell_key_of(&src) { srcs.push((src, k)); }
            }
            if srcs.is_empty() { return Err(if is_ru() { "Ничего не выбрано".into() } else { "Nothing is selected".into() }); }
        } else if cur {
            let (ext, grid) = (self.r3.ext, self.r3.grid);
            let mut seen: Vec<(String, u32)> = vec![];
            for s in self.r3.insts.iter() {
                if s.file == usize::MAX || s.num == 0 || !s.id.eq_ignore_ascii_case(from) { continue; }
                if ext && ((s.pos[0] / 8192.0).floor() as i32, (s.pos[1] / 8192.0).floor() as i32) != grid { continue; }
                if seen.iter().any(|k| k.0 == s.owner && k.1 == s.num) { continue; }
                seen.push((s.owner.clone(), s.num));
                let src = RefSrc { owner: s.owner.clone(), num: s.num, file: s.file, rec: s.rec };
                if let Some(k) = self.r3_cell_key_of(&src) { srcs.push((src, k)); }
            }
        } else {
            // ASCII, как и сравнение в cell_refs: Unicode-нижний регистр не совпал бы с байтами «Меч» в записи
            let lid = from.to_ascii_lowercase();
            let groups = self.cell_groups();
            for (key, recs) in groups {
                let needle = |fi: usize| self.files[fi].enc.encode(&lid).0.to_vec().to_ascii_lowercase();
                if !recs.iter().any(|&(fi, ri)| super::usereport::contains_ci(self.files[fi].raw(ri), &needle(fi))) { continue; }
                for (ow, n, fi, ri) in super::render::cell_refs(&self.files, &recs, from) { srcs.push((RefSrc { owner: ow, num: n, file: fi, rec: ri }, key.clone())); }
            }
        }
        Ok(srcs)
    }

    pub(super) fn sr_skip_notes(skipped: &std::collections::BTreeMap<String, usize>) -> Vec<String> {
        skipped.iter().map(|(m, n)| if is_ru() { format!("Пропущено объектов: {n}, их мастер {m} не подключён к активному плагину") } else { format!("Skipped {n} objects: their master {m} is not a master of the active plugin") }).collect()
    }


    /// тип записи по ID среди всего, что может лежать в листах и инвентарях
    fn sr_tag_of(&self, id: &str) -> Option<&'static str> {
        const T: [&str; 16] = ["ALCH", "APPA", "ARMO", "BOOK", "CLOT", "INGR", "LIGH", "LOCK", "MISC", "PROB", "REPA", "WEAP", "LEVI", "CREA", "LEVC", "NPC_"];
        let lc = id.to_lowercase();
        T.iter().copied().find(|t| self.win.contains_key(&(t.to_string(), lc.clone())))
    }

    /// ищет `from` в левел-листах и/или контейнерах и готовит новые значения записей (ничего не пишет)
    fn sr_collect_lists(&mut self, from: &str, to: &str, lists: bool, conts: bool) -> (Vec<SrRow>, Vec<String>) {
        let ru = is_ru();
        let mut rows: Vec<SrRow> = vec![];
        let mut notes: Vec<String> = vec![];
        let to_tag = self.sr_tag_of(to);
        let to_is_item = to_tag.map_or(false, |t| !matches!(t, "CREA" | "LEVC" | "NPC_"));
        let to_is_crea = matches!(to_tag, Some("CREA") | Some("LEVC"));
        let lid = from.to_ascii_lowercase();
        let lto = to.to_lowercase();
        let mut wins: Vec<((String, String), (usize, usize))> = self.win.iter().filter(|(k, _)| (lists && matches!(k.0.as_str(), "LEVI" | "LEVC")) || (conts && matches!(k.0.as_str(), "CONT" | "NPC_" | "CREA"))).map(|(k, v)| (k.clone(), *v)).collect();
        wins.sort_by(|a, b| (a.0 .0.as_str(), a.0 .1.as_str()).cmp(&(b.0 .0.as_str(), b.0 .1.as_str())));
        let mut blocked: HashMap<&'static str, usize> = HashMap::new();
        for (key, (fi, ri)) in wins {
            let f = &self.files[fi];
            if f.recs[ri].deleted() { continue; }
            let needle = f.enc.encode(&lid).0.to_vec().to_ascii_lowercase();
            if !super::usereport::contains_ci(f.raw(ri), &needle) { continue; }
            let Ok(mut v) = f.record_json(ri) else { continue };
            let tag: &'static str = match key.0.as_str() { "LEVI" => "LEVI", "LEVC" => "LEVC", "CONT" => "CONT", "NPC_" => "NPC_", _ => "CREA" };
            let id = v.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let (n, merged);
            if tag == "LEVI" || tag == "LEVC" {
                let k = if tag == "LEVI" { "items" } else { "creatures" };
                let ok = if tag == "LEVI" { to_is_item } else { to_is_crea };
                let mut c = 0;
                if let Some(a) = v.get_mut(k).and_then(|x| x.as_array_mut()) {
                    for e in a.iter_mut() { if e.get(0).and_then(|x| x.as_str()).map_or(false, |x| x.eq_ignore_ascii_case(from)) { c += 1; if ok { e[0] = json!(to); } } }
                }
                if c == 0 { continue; }
                if !ok { *blocked.entry(tag).or_insert(0) += 1; continue; }
                n = c; merged = 0;
            } else {
                let mut c = 0; let mut m = 0;
                if let Some(a) = v.get_mut("inventory").and_then(|x| x.as_array_mut()) {
                    for e in a.iter_mut() { if e.get(1).and_then(|x| x.as_str()).map_or(false, |x| x.eq_ignore_ascii_case(from)) { c += 1; } }
                    if c > 0 && to_is_item {
                        for e in a.iter_mut() { if e.get(1).and_then(|x| x.as_str()).map_or(false, |x| x.eq_ignore_ascii_case(from)) { e[1] = json!(to); } }
                        // если новый предмет уже лежит там же (или стал дублем), количества складываются в одну строку
                        let mut out: Vec<Value> = vec![];
                        for e in a.drain(..) {
                            let (cnt, eid) = (e.get(0).and_then(|x| x.as_i64()).unwrap_or(0), e.get(1).and_then(|x| x.as_str()).unwrap_or("").to_lowercase());
                            if eid == lto {
                                if let Some(p) = out.iter().position(|o| o.get(1).and_then(|x| x.as_str()).map_or(false, |x| x.to_lowercase() == lto) && o.get(0).and_then(|x| x.as_i64()).map_or(false, |x| (x < 0) == (cnt < 0))) {
                                    // количество в записи — i32: сумма за пределом дала бы ошибку записи
                                    let sum = (out[p][0].as_i64().unwrap_or(0) + cnt).clamp(i32::MIN as i64, i32::MAX as i64);
                                    out[p][0] = json!(sum);
                                    m += 1;
                                    continue;
                                }
                            }
                            out.push(e);
                        }
                        *a = out;
                    }
                }
                if c == 0 { continue; }
                if !to_is_item { *blocked.entry(tag).or_insert(0) += 1; continue; }
                n = c; merged = m;
            }
            let detail = if merged > 0 { if ru { format!("строк: {n}, из них сложено с имеющейся: {merged}") } else { format!("lines: {n}, summed into an existing line: {merged}") } } else if ru { format!("строк: {n}") } else { format!("lines: {n}") };
            rows.push(SrRow { on: true, kind: tag, rec_id: id, detail, key, value: v, n });
        }
        // если замена вообще не предмет и не существо, хватает одной строки об этом
        if to_tag.is_none() { blocked.clear(); }
        for (t, c) in blocked {
            let name = match t { "LEVI" => "Leveled Item", "LEVC" => "Leveled Creature", "CONT" => "Container", "NPC_" => "NPC", _ => "Creature" };
            notes.push(if ru { format!("Не подходит по типу, пропущено: {name} — {c}") } else { format!("Type mismatch, skipped: {name} — {c}") });
        }
        if to_tag.is_none() { notes.push(if ru { format!("«{to}» не предмет и не существо: в листах и контейнерах заменять нечем") } else { format!("\"{to}\" is neither an item nor a creature: nothing to replace with in lists and containers") }); }
        (rows, notes)
    }

    /// список найденного перед заменой в листах и контейнерах
    fn sr_preview(&mut self, from: &str, to: &str, placed: bool, cur: bool, sel: bool, lists: bool, conts: bool) -> Result<SrPrev, String> {
        let (rows, mut notes) = self.sr_collect_lists(from, to, lists, conts);
        let mut none_placed = false;
        let pc = if placed {
            // ошибка поиска в ячейках не мешает листам и контейнерам: она станет строкой в списке
            let (ops, mut skipped) = self.sr_placed_ops(from, to, cur, sel).unwrap_or_else(|e| { notes.push(e); Default::default() });
            let mut extra = 0;
            if self.sr_add_masters {
                if let (Some(a), Ok(srcs)) = (self.active, self.sr_sources(from, cur, sel)) {
                    let need: Vec<String> = self.sr_missing_masters(a, &srcs).into_iter().map(|f| self.files[f].name()).collect();
                    // объекты этих мастеров заменятся: мастер будет подключён перед заменой
                    skipped.retain(|m, n| if need.iter().any(|x| x.eq_ignore_ascii_case(m)) { extra += *n; false } else { true });
                    if !need.is_empty() { notes.push(if is_ru() { format!("Будут подключены мастера: {}", need.join(", ")) } else { format!("Masters to be added: {}", need.join(", ")) }); }
                }
            }
            notes.extend(Self::sr_skip_notes(&skipped));
            let n = ops.len() + extra;
            none_placed = n == 0 && skipped.is_empty();
            // в ячейках предмета нет: замена идёт так же, как без галочки «Расставленные объекты»
            (n > 0).then_some(n)
        } else { None };
        if rows.is_empty() && pc.is_none() {
            // сами причины (не тот тип, нет мастера) важнее общей фразы
            let place = if is_ru() { [(placed, "ячейки"), (lists, "левел-листы"), (conts, "контейнеры и инвентари")] } else { [(placed, "cells"), (lists, "leveled lists"), (conts, "containers and inventories")] };
            let place = place.iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(", ");
            let mut e = if is_ru() { format!("Заменить «{from}» нечего. Проверено: {place}.") } else { format!("Nothing to replace for \"{from}\". Checked: {place}.") };
            for n in &notes { e.push(' '); e.push_str(n); e.push('.'); }
            return Err(e);
        }
        if none_placed { notes.push(if is_ru() { "В ячейках этот объект не стоит, меняются только записи ниже".into() } else { "This object is not placed in any cell in scope: only the records below are changed".into() }); }
        Ok(SrPrev { from: from.to_string(), to: to.to_string(), cur, sel, placed: pc, placed_on: true, rows, notes })
    }

    /// выполняет замену целиком как один шаг отмены и показывает отчёт
    pub fn sr_run(&mut self, from: &str, to: &str, placed: bool, cur: bool, sel: bool, _lists: bool, rows: Vec<&SrRow>, notes: Vec<String>) -> Result<(), String> {
        if self.active_or_new().is_none() { return Err((if super::i18n::is_ru() { "Нет активного файла" } else { "No active file" }).into()); }
        let ru = is_ru();
        let grp = self.new_undo_group();
        self.undo_group = grp;
        let mut np = 0;
        let mut skip_notes = vec![];
        let mut mast_notes = vec![];
        if placed {
            if self.sr_add_masters { mast_notes = self.sr_connect_masters(from, cur, sel); }
            match self.sr_placed_ops(from, to, cur, sel) {
                Ok((ops, skipped)) => { skip_notes = Self::sr_skip_notes(&skipped); np = ops.len(); if np > 0 { self.r3_commit(ops); self.r3.reload = true; } }
                Err(e) => { if rows.is_empty() { self.undo_group = 0; return Err(e); } }
            }
        }
        let mut done = 0;
        let (mut nl, mut nc, mut lines_l, mut lines_c) = (0, 0, 0, 0);
        if !rows.is_empty() {
            self.defer_rebuild = true;
            let a = self.active;
            let mut items: Vec<&SrRow> = rows;
            // записи, уже живущие в активном плагине, правятся на месте и ничего не сдвигают: их первыми
            items.sort_by_key(|r| !self.win.get(&r.key).map_or(false, |&(f, _)| Some(f) == a));
            for r in items {
                let Some(&(wf, wr)) = self.win.get(&r.key) else { continue };
                if self.edit_commit(wf, wr, r.value.clone()).is_some() {
                    done += 1;
                    if matches!(r.kind, "LEVI" | "LEVC") { nl += 1; lines_l += r.n; } else { nc += 1; lines_c += r.n; }
                }
            }
            self.defer_rebuild = false;
            self.rebuild_pending = false;
            self.rebuild();
            self.rows.clear();
            self.gen += 1;
        }
        self.undo_group = 0;
        let mut lines = vec![];
        if placed { lines.push(if ru { format!("Заменено объектов: {np}") } else { format!("Replaced {np} Objects") }); }
        if nl > 0 { lines.push(if ru { format!("Левел-листы: записей {nl}, строк {lines_l}") } else { format!("Leveled lists: {nl} records, {lines_l} lines") }); }
        if nc > 0 { lines.push(if ru { format!("Контейнеры и инвентари: записей {nc}, строк {lines_c}") } else { format!("Containers and inventories: {nc} records, {lines_c} lines") }); }
        for n in notes { lines.push(n); }
        lines.extend(skip_notes.iter().cloned());
        lines.extend(mast_notes);
        if np == 0 && done == 0 { self.undo_group = 0; return Err(if let Some(n) = skip_notes.first() { n.clone() } else if ru { "Объектов для замены не нашлось".into() } else { "No objects to replace".into() }); }
        self.status = if ru { format!("Search & Replace: объектов {np}, записей в листах и контейнерах {done}") } else { format!("Search & Replace: objects {np}, list/container records {done}") };
        self.show_report(if ru { "Search/Replace: готово" } else { "Search/Replace Done" }, lines);
        Ok(())
    }

    /// окно предпросмотра замены в листах и контейнерах
    pub fn sr_prev_dialog(&mut self, ui: &mut Ui, p: &mut SrPrev) -> bool {
        let ru = is_ru();
        let l = Lay::begin(ui, [760.0, 560.0], 28.0);
        l.lab(ui, 20.0, 24.0, &if ru { format!("Заменить «{}» на «{}»", p.from, p.to) } else { format!("Replace \"{}\" with \"{}\"", p.from, p.to) });
        let mut y = 44.0;
        if let Some(n) = p.placed {
            l.at(ui, 20.0, y, 700.0, 26.0, |ui, _| { w::cbox(ui, &mut p.placed_on, &if ru { format!("Расставленные объекты: {n}") } else { format!("Placed objects: {n}") }); });
            y += 28.0;
        }
        for t in &p.notes { l.lab(ui, 24.0, y + 10.0, t); y += 20.0; }
        let tot: usize = p.rows.iter().filter(|r| r.on).count();
        l.lab(ui, 20.0, y + 12.0, &if ru { format!("Левел-листы и контейнеры: отмечено {tot} из {}", p.rows.len()) } else { format!("Lists and containers: {tot} of {} checked", p.rows.len()) });
        if l.btn(ui, 480.0, y, 120.0, 26.0, if ru { "Отметить все" } else { "Check all" }, true) { for r in p.rows.iter_mut() { r.on = true; } }
        if l.btn(ui, 610.0, y, 130.0, 26.0, if ru { "Снять все" } else { "Uncheck all" }, true) { for r in p.rows.iter_mut() { r.on = false; } }
        y += 34.0;
        let rc = l.r(20.0, y, 720.0, 560.0 - y - 70.0);
        let rh = 22.0;
        let n = p.rows.len();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show_rows(ui, rh, n, |ui, range| {
                for i in range {
                    let r = &mut p.rows[i];
                    let kind = match r.kind { "LEVI" => "Leveled Item", "LEVC" => "Leveled Creature", "CONT" => "Container", "NPC_" => "NPC", _ => "Creature" };
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut r.on, "");
                        ui.add_sized([130.0, rh], egui::Label::new(kind));
                        ui.add_sized([250.0, rh], egui::Label::new(r.rec_id.as_str()).truncate());
                        ui.label(&r.detail);
                    });
                }
            });
        });
        let any = p.placed.is_some() && p.placed_on || p.rows.iter().any(|r| r.on);
        let mut close = false;
        if l.btn(ui, 250.0, 500.0, 120.0, 40.0, if ru { "Заменить" } else { "Replace" }, any) {
            let (from, to, cur, sel, placed) = (p.from.clone(), p.to.clone(), p.cur, p.sel, p.placed.is_some() && p.placed_on);
            let rows: Vec<&SrRow> = p.rows.iter().filter(|r| r.on).collect();
            match self.sr_run(&from, &to, placed, cur, sel, true, rows, vec![]) { Ok(()) => close = true, Err(e) => self.status = e }
        }
        if l.btn(ui, 390.0, 500.0, 120.0, 40.0, tl("Cancel"), true) { close = true; }
        close
    }

    /// текстовый поиск по плагинам с заменой слов: вид как у Text Search в TES CS (вкладки Dialogue / Scripts / Objects, etc), плюс замена
    pub fn finder_dialog(&mut self, ui: &mut Ui) -> bool {
        let l = Lay::begin(ui, [900.0, 650.0], 28.0);
        let ru = is_ru();
        let mut run = false;
        l.lab(ui, 20.0, 30.0, if ru { "Текст поиска:" } else { "Search Text:" });
        l.at(ui, 150.0, 16.0, 560.0, 28.0, |ui, rw| { let r = w::sunken(ui, TextEdit::singleline(&mut self.search_text).desired_width(rw).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, ui.spacing().interact_size.y))); if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { run = true; } });
        if l.btn(ui, 730.0, 16.0, 150.0, 28.0, if ru { "Найти" } else { "Find Text" }, !self.search_text.is_empty()) { run = true; }
        l.at(ui, 146.0, 50.0, 200.0, 26.0, |ui, _| { w::cbox(ui, &mut self.search_case, if ru { "С учётом регистра" } else { "Match case" }); });
        l.at(ui, 366.0, 50.0, 190.0, 26.0, |ui, _| { if w::cbox(ui, &mut self.st.re_find, if ru { "Регулярное выражение" } else { "Use regex" }).changed() { self.st.save(); } });
        l.at(ui, 566.0, 50.0, 320.0, 26.0, |ui, _| { w::cbox(ui, &mut self.search_active_only, if ru { "Искать только в активном файле" } else { "Search the active file only" }); });
        // вкладки
        let tab_id = egui::Id::new("finder_tab");
        let mut tab: usize = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0);
        let labels: Vec<String> = vec![tl("Dialogue").to_string(), tl("Scripts").to_string(), if ru { "Объекты и прочее".to_string() } else { "Objects, etc".to_string() }];
        let mut new_tab = None;
        l.at(ui, 20.0, 84.0, 860.0, 26.0, |ui, _| { new_tab = super::mainwin::tab_buttons(ui, &labels, tab); });
        if let Some(t) = new_tab { tab = t; ui.data_mut(|d| d.insert_temp(tab_id, tab)); }
        // раскладка найденного по вкладкам
        let kind_of = |h: &super::tools::Hit| -> usize { match &self.files[h.file].recs[h.rec].tag { b"DIAL" | b"INFO" => 0, b"SCPT" | b"SSCR" => 1, _ => 2 } };
        let shown: Vec<usize> = (0..self.hits.len()).filter(|&i| kind_of(&self.hits[i]) == tab).collect();
        let cnt = if ru { format!("Найдено: {} (всего {}){}", shown.len(), self.hits.len(), if self.hits.len() > 5000 { ", показаны первые 5000" } else { "" }) } else { format!("Found: {} (total {}){}", shown.len(), self.hits.len(), if self.hits.len() > 5000 { ", first 5000 shown" } else { "" }) };
        let rh = l.r(0.0, 0.0, 1.0, 1.0).height();
        let mut open: Option<(usize, usize)> = None;
        let snip = |t: &str| -> String { match t.find("]: ") { Some(p) => t[p + 3..].to_string(), None => t.to_string() } };
        if tab == 0 {
            // темы: у INFO берём предшествующий DIAL того же файла
            let mut topics: Vec<(usize, usize)> = vec![];
            for &i in &shown {
                let h = &self.hits[i];
                let f = &self.files[h.file];
                let mut r = h.rec;
                while r > 0 && &f.recs[r].tag != b"DIAL" { r -= 1; }
                if r > 0 && !topics.contains(&(h.file, r)) { topics.push((h.file, r)); }
            }
            let sel_id = egui::Id::new("finder_topic");
            let mut sel: Option<(usize, usize)> = ui.data(|d| d.get_temp(sel_id));
            if sel.map(|s| !topics.contains(&s)).unwrap_or(true) { sel = topics.first().copied(); }
            l.lab(ui, 20.0, 128.0, if ru { "Темы" } else { "Topics" });
            l.lab(ui, 440.0, 128.0, if ru { "Ответы" } else { "Infos" });
            let rc = l.r(20.0, 142.0, 410.0, 340.0);
            let heads: Vec<String> = vec![if ru { "Тип".into() } else { "Type".to_string() }, if ru { "ID диалога".into() } else { "Dialogue ID".to_string() }];
            let (files, tabs) = (&self.files, super::dialogue::TABS);
            let seln = sel;
            let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
                ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
                grid(ui, egui::Id::new("finder_topics"), Vec2::new(rc.width(), rc.height()), &heads, &[90.0, 300.0], topics.len(), 24.0 * rh, 28.0 * rh, None,
                    &|i| Some(topics[i]) == seln,
                    &mut |i, c| { let (f, r) = topics[i]; if c == 0 {
                        let t = super::tools::subs_of(files[f].raw(r)).into_iter().find(|(t, _)| *t == b"DATA").and_then(|(_, d)| d.first().copied()).unwrap_or(0) as usize;
                        GCell::new(tl(tabs.get(t).copied().unwrap_or("Topic"))) } else { GCell::new(files[f].recs[r].id.clone()) } },
                    &mut |_ui, _i| {})
            }).inner;
            if let Some(i) = out.click.or(out.dbl) { sel = Some(topics[i]); ui.data_mut(|d| d.insert_temp(sel_id, topics[i])); }
            let infos: Vec<usize> = match sel { Some((f, t)) => shown.iter().copied().filter(|&i| {
                let h = &self.hits[i]; if h.file != f { return false; }
                if h.rec == t { return true; }
                let mut r = h.rec; while r > 0 && &self.files[f].recs[r].tag != b"DIAL" { r -= 1; } r == t }).collect(), None => vec![] };
            let rc2 = l.r(440.0, 142.0, 440.0, 340.0);
            let heads2: Vec<String> = vec![if ru { "Текст".into() } else { "Info text".to_string() }];
            let hits = &self.hits;
            let out2 = ui.scope_builder(egui::UiBuilder::new().max_rect(rc2), |ui| {
                ui.painter().rect_filled(rc2, 0.0, ui.visuals().extreme_bg_color);
                grid(ui, egui::Id::new("finder_infos"), Vec2::new(rc2.width(), rc2.height()), &heads2, &[420.0], infos.len(), 24.0 * rh, 28.0 * rh, None,
                    &|_| false,
                    &mut |i, _c| GCell::new(snip(&hits[infos[i]].text)),
                    &mut |_ui, _i| {})
            }).inner;
            if let Some(i) = out2.click.or(out2.dbl) { let h = &self.hits[infos[i]]; open = Some((h.file, h.rec)); }
            if let (Some(i), None) = (out.dbl, open) { let (f, r) = topics[i]; open = Some((f, r)); }
        } else {
            let rc = l.r(20.0, 120.0, 860.0, 362.0);
            let heads: Vec<String> = vec![tl("File").to_string(), if ru { "Найдено".to_string() } else { "Match".to_string() }];
            let (hits, files) = (&self.hits, &self.files);
            let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
                ui.painter().rect_filled(rc, 0.0, ui.visuals().extreme_bg_color);
                grid(ui, egui::Id::new("finder_hits"), Vec2::new(rc.width(), rc.height()), &heads, &[190.0, 660.0], shown.len(), 24.0 * rh, 28.0 * rh, None,
                    &|_| false,
                    &mut |i, c| { let h = &hits[shown[i]]; GCell::new(if c == 0 { files[h.file].name().to_string() } else { h.text.clone() }) },
                    &mut |_ui, _i| {})
            }).inner;
            if let Some(i) = out.dbl { let h = &self.hits[shown[i]]; open = Some((h.file, h.rec)); }
        }
        l.lab(ui, 20.0, 498.0, &cnt);
        // замена (наше расширение)
        l.lab(ui, 20.0, 540.0, if ru { "Заменить на:" } else { "Replace with:" });
        l.at(ui, 150.0, 526.0, 560.0, 28.0, |ui, rw| { w::sunken(ui, TextEdit::singleline(&mut self.repl_text).desired_width(rw).vertical_align(egui::Align::Center).min_size(Vec2::new(0.0, ui.spacing().interact_size.y))); });
        let can = self.active.is_some() && !self.hits.is_empty();
        let (mut r_text, mut r_all) = (false, false);
        if l.btn(ui, 150.0, 562.0, 330.0, 34.0, if ru { "Заменить в именах и текстах" } else { "Replace in names and texts" }, can) { r_text = true; }
        if l.btn(ui, 490.0, 562.0, 390.0, 34.0, if ru { "Заменить везде, включая ID" } else { "Replace everywhere, including IDs" }, can) { r_all = true; }
        let note = if ru { "Заменяется во всём активном плагине, одним шагом отмены. Скрипты и ячейки не трогаются (скрипты нужно перекомпилировать). ID связаны со ссылками из других записей, будь осторожен." } else { "Replacing covers the whole active plugin and is undone in one step. Scripts and cells are not changed (recompile scripts). IDs are referenced by other records, be careful." };
        l.at(ui, 20.0, 606.0, 860.0, 36.0, |ui, _| { ui.add(egui::Label::new(egui::RichText::new(note).weak().small()).wrap()); });
        if let Some((f, r)) = open { self.open_any(f, r); }
        if run { self.run_search(); }
        if r_text { self.run_replace(false); }
        if r_all { self.run_replace(true); }
        false
    }

    /// отладка: MFRCS_SRTEST="from|to|placed|lists|conts" — заменяет, откатывает и пишет итог в srtest.log
    pub fn sr_selftest(&mut self, spec: &str) {
        let p: Vec<&str> = spec.split('|').collect();
        if p.len() < 5 { return; }
        let (from, to, placed, lists, conts) = (p[0].to_string(), p[1].to_string(), p[2] == "1", p[3] == "1", p[4] == "1");
        let mut out = String::new();
        let a = self.active.unwrap();
        let before: Vec<Vec<u8>> = (0..self.files[a].recs.len()).map(|i| self.files[a].raw(i).to_vec()).collect();
        let (u0, n0) = (self.undo.len(), self.files[a].recs.len());
        let (rows, notes) = self.sr_collect_lists(&from, &to, lists, conts);
        out += &format!("строк предпросмотра {} заметок {:?}\n", rows.len(), notes);
        for r in rows.iter().filter(|r| r.rec_id.contains("test_crate_all")).take(4) { out += &format!("  {} {} {} {}\n", r.kind, r.rec_id, r.detail, serde_json::to_string(&r.value).unwrap_or_default().chars().skip(200).take(900).collect::<String>()); }
        let refs: Vec<&SrRow> = rows.iter().collect();
        let count = |app: &Self| (app.counts.get(&from.to_lowercase()).copied().unwrap_or(0), app.counts.get(&to.to_lowercase()).copied().unwrap_or(0));
        let before_count = count(self);
        let r = self.sr_run(&from, &to, placed, p.get(5) == Some(&"cell"), false, lists, refs, notes);
        let immediate_count = count(self);
        self.recount_refs();
        out += &format!("Count: {before_count:?} -> {immediate_count:?}; recount {:?}\n", count(self));
        out += &format!("результат {:?} undo {} -> {} записей {} -> {}\n", r, u0, self.undo.len(), n0, self.files[a].recs.len());
        let grps: std::collections::HashSet<u32> = self.undo[u0..].iter().map(|u| u.grp).collect();
        out += &format!("групп отмены: {:?}\n", grps);
        self.do_undo();
        let after: Vec<Vec<u8>> = (0..self.files[a].recs.len()).map(|i| self.files[a].raw(i).to_vec()).collect();
        let same = (0..before.len().min(after.len())).filter(|&i| before[i] != after[i]).count();
        out += &format!("после Undo: undo {} записей {} различий {}\n", self.undo.len(), self.files[a].recs.len(), same);
        let _ = std::fs::write("srtest.log", out);
    }

    pub fn sr_selfprev(&mut self, spec: &str) {
        let p: Vec<&str> = spec.split('|').collect();
        if p.len() < 5 { return; }
        if let Ok(pv) = self.sr_preview(p[0], p[1], p[2] == "1", false, false, p[3] == "1", p[4] == "1") { self.open_dlg("Search & Replace", [760.0, 560.0], Kind::SrPrev(pv)); }
    }
}


#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn search_and_replace_options_survive_reopening_the_dialog() {
        use eframe::egui;
        let mut app = crate::app::audit_tests::app();
        app.open_sr();
        let Kind::Sr(mut win) = app.pending.pop().unwrap().kind else { panic!("missing search dialog"); };
        win.v["sel"] = json!(true);
        win.v["lists"] = json!(true);
        let ctx = egui::Context::default();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| { app.sr_dialog(ui, &mut win); });
        });
        app.open_sr();
        let Kind::Sr(reopened) = app.pending.pop().unwrap().kind else { panic!("missing reopened search dialog"); };
        assert_eq!(reopened.v["sel"], json!(true));
        assert_eq!(reopened.v["lists"], json!(true));
        assert_eq!(reopened.v["cur"], json!(false));
        assert_eq!(crate::app::audit_tests::app().sr_options, [true, false, false, false, false]);
    }

    /// щит, которого нет ни в одной ячейке, а только в списке и сундуке: галочка «Расставленные объекты» не мешает замене
    #[test]
    fn an_item_absent_from_cells_is_replaced_with_placed_objects_checked() {
        let mut app = crate::app::audit_tests::app();
        for id in ["sr_old", "sr_new"] {
            app.insert_value(*b"MISC", json!({ "type": "MiscItem", "flags": "", "id": id, "name": "", "script": "", "mesh": "", "icon": "", "data": { "weight": 1.0, "value": 1, "flags": "" } })).unwrap();
        }
        app.insert_value(*b"STAT", json!({ "type": "Static", "flags": "", "id": "sr_stat", "mesh": "" })).unwrap();
        app.insert_value(*b"LEVI", json!({ "type": "LeveledItem", "flags": "", "id": "sr_list", "leveled_item_flags": "", "chance_none": 0, "items": [["sr_old", 1]] })).unwrap();
        app.insert_value(*b"CONT", json!({ "type": "Container", "flags": "", "id": "sr_cont", "name": "", "mesh": "", "script": "", "encumbrance": 10.0, "container_flags": "", "inventory": [[1, "sr_old"]] })).unwrap();
        app.rebuild();
        app.undo.clear();
        let start = app.files[0].to_bytes();
        for _ in 0..2 {
            let p = app.sr_preview("sr_old", "sr_new", true, false, false, true, true).unwrap();
            assert_eq!((p.rows.len(), p.placed), (2, None));
            assert_eq!(p.notes.len(), 1, "сказано, что в ячейках его нет");
            app.sr_run("sr_old", "sr_new", p.placed.is_some(), false, false, true, p.rows.iter().collect(), vec![]).unwrap();
            assert!(app.sr_preview("sr_old", "sr_new", true, false, false, true, true).is_err());
            assert_eq!(app.sr_preview("sr_new", "sr_old", true, false, false, true, true).unwrap().rows.len(), 2);
            app.do_undo();
            assert_eq!(app.files[0].to_bytes(), start);
        }
        // причина отказа названа: статик в список и сундук не положить
        let Err(e) = app.sr_preview("sr_old", "sr_stat", true, false, false, true, true) else { panic!("a static cannot go into a list") };
        assert!(e.contains("sr_old") && e.contains("sr_stat"), "{e}");
    }

    #[test]
    fn the_dialog_reopens_with_the_last_ids() {
        let mut app = crate::app::audit_tests::app();
        for id in ["a_st", "b_st", "c_st"] { app.insert_value(*b"STAT", json!({ "type": "Static", "flags": "", "id": id, "mesh": "" })).unwrap(); }
        app.rebuild();
        let mut ids = |last: Option<(&str, &str)>| {
            app.sr_last = last.map(|(a, b)| (a.to_string(), b.to_string()));
            app.open_sr();
            let Kind::Sr(w) = app.pending.pop().unwrap().kind else { panic!("missing search dialog") };
            (w.v["from"].as_str().unwrap().to_string(), w.v["to"].as_str().unwrap().to_string())
        };
        assert_eq!(ids(Some(("c_st", "b_st"))), ("c_st".to_string(), "b_st".to_string()));
        assert_ne!(ids(Some(("c_st", "gone"))).1, "gone", "исчезнувший ID не предлагается");
    }

    #[test]
    fn replacement_defaults_to_the_next_id_of_the_same_type() {
        let mut app = crate::app::audit_tests::app();
        for id in ["c_st", "a_st", "b_st"] {
            app.files[0].insert_new(1, json!({ "type": "Static", "flags": "", "id": id, "mesh": "" })).unwrap();
        }
        app.files[0].insert_new(1, json!({ "type": "Activator", "flags": "", "id": "b_ac", "name": "", "mesh": "", "script": "" })).unwrap();
        app.rebuild();
        // по общему алфавиту за a_st шёл бы активатор b_ac
        assert_eq!(app.sr_next_id("a_st"), "b_st");
        assert_eq!(app.sr_next_id("B_ST"), "c_st");
        // у последнего ID следующего нет: берётся предыдущий
        assert_eq!(app.sr_next_id("c_st"), "b_st");
        assert_eq!(app.sr_next_id("b_ac"), "");
        assert_eq!(app.sr_next_id("missing"), "");
    }
}
