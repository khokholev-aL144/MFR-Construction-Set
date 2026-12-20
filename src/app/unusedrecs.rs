//! Поиск лишних записей: объекты и скрипты, которые добавляет активный плагин, но на которые нигде нет ссылок
//! (ячейки, другие записи, скрипты, реплики и их условия во всех загруженных файлах; по флажку ещё и lua-моды MWSE и OpenMW)
use super::grid::{grid, GCell};
use super::rescleanup::{tr, walk};
use super::ui::*;
use eframe::egui::{self, Ui, Vec2};
use mfrcs::core::PluginFile;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

/// типы записей, которые проверяются: предметы, объекты мира, актёры, списки, заклинания, зачарования и скрипты
pub(super) const TYPES: [&[u8; 4]; 24] = [b"ACTI", b"ALCH", b"APPA", b"ARMO", b"BODY", b"BOOK", b"CLOT", b"CONT", b"CREA", b"DOOR", b"ENCH", b"INGR",
    b"LEVC", b"LEVI", b"LIGH", b"LOCK", b"MISC", b"NPC_", b"PROB", b"REPA", b"SCPT", b"SPEL", b"STAT", b"WEAP"];

#[derive(Clone)]
pub struct Unused { pub rec: usize, pub tag: [u8; 4], pub id: String, pub name: String, pub only_in: Vec<String> }

#[derive(Default, Clone)]
pub struct ScanResult { pub file: String, pub checked: usize, pub unused: Vec<Unused>, pub lua_files: usize, pub issues: Vec<String> }

enum Msg { Progress(usize, f32), Done(ScanResult) }

#[derive(Default)]
pub struct UnusedWin {
    rx: Option<mpsc::Receiver<Msg>>, progress: [f32; 3], pub result: Option<ScanResult>, pub lua: bool,
    tab: usize, sel: HashSet<usize>, anchor: Option<usize>, confirm: bool, notice: String,
}

fn raw_subs(raw: &[u8]) -> Vec<(&[u8], &[u8])> {
    let mut out = vec![];
    let mut q = 16;
    while q + 8 <= raw.len() {
        let l = u32::from_le_bytes(raw[q + 4..q + 8].try_into().unwrap()) as usize;
        let e = (q + 8 + l).min(raw.len());
        out.push((&raw[q..q + 4], &raw[q + 8..e]));
        q += 8 + l;
    }
    out
}

/// части тела типа «кожа» движок подбирает сам по расе, ссылок на них может не быть
fn implicit_body(raw: &[u8]) -> bool {
    raw_subs(raw).iter().any(|(t, d)| *t == b"BYDT" && d.get(3) == Some(&0))
}

/// все строки, которыми запись может назвать другой ID: значения полей (до нуля или управляющего символа),
/// слова и строки в кавычках из текстов скриптов и результатов реплик, имена в условиях реплик
fn tokens(raw: &[u8], mut hit: impl FnMut(&[u8])) {
    for (t, d) in raw_subs(raw) {
        let d = if t == b"SCVR" && d.len() > 5 { &d[5..] } else { d };
        for run in d.split(|&b| b < 0x20) {
            let run = run.trim_ascii();
            if run.is_empty() { continue; }
            hit(run);
            if !run.iter().any(|b| b" \",();=<>![]{}".contains(b) || *b == b'-') { continue; }
            // текст скрипта: строки в кавычках целиком, остальное по словам; «->» разделяет ссылку и функцию
            for (i, part) in run.split(|&b| b == b'"').enumerate() {
                if i % 2 == 1 { let p = part.trim_ascii(); if !p.is_empty() { hit(p); } continue; }
                let mut start = 0;
                let mut k = 0;
                while k <= part.len() {
                    let arrow = k + 1 < part.len() && part[k] == b'-' && part[k + 1] == b'>';
                    let end = k == part.len() || arrow || b" \t,();=<>![]{}".contains(&part[k]);
                    if end {
                        if k > start { hit(&part[start..k]); }
                        start = k + if arrow { 2 } else { 1 };
                        if arrow { k += 1; }
                    }
                    k += 1;
                }
            }
        }
    }
}

/// слова и строки в кавычках из lua и json: ID ищется как строка 'id' / "id" или как ключ таблицы
fn lua_tokens(text: &str, mut hit: impl FnMut(&str)) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let s = i + 1;
            let mut e = s;
            while e < b.len() && b[e] != c && b[e] != b'\n' { if b[e] == b'\\' { e += 1; } e += 1; }
            if let Some(t) = text.get(s..e.min(b.len())) { hit(t); }
            i = e + 1;
            continue;
        }
        if c.is_ascii_alphanumeric() || c == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            hit(&text[s..i]);
            continue;
        }
        i += 1;
    }
}

/// папки с lua-модами в одной папке данных: MWSE (mods, lib, config) и scripts (OpenMW)
fn lua_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if (name == "mwse" || name == "scripts") && entry.path().is_dir() { out.push(entry.path()); }
    }
    out
}

/// поиск: active - индекс активного плагина в files; lua_roots - папки данных для поиска в lua-модах (пусто - не искать)
pub(super) fn scan(files: &[PluginFile], active: usize, lua_roots: &[PathBuf], progress: &dyn Fn(usize, f32)) -> ScanResult {
    let af = &files[active];
    let mut res = ScanResult { file: af.name(), ..Default::default() };
    // ID, которые есть в мастерах и более ранних плагинах: такие записи плагин только меняет
    let mut earlier: HashSet<([u8; 4], String)> = HashSet::new();
    for f in &files[..active] {
        for r in f.recs.iter().skip(1) { if !r.hidden && TYPES.contains(&&r.tag) { earlier.insert((r.tag, r.id.to_lowercase())); } }
    }
    let mut cands: Vec<usize> = vec![];
    for (ri, r) in af.recs.iter().enumerate().skip(1) {
        if r.hidden || r.deleted() || r.id.is_empty() || !TYPES.contains(&&r.tag) { continue; }
        if earlier.contains(&(r.tag, r.id.to_lowercase())) { continue; }
        if &r.tag == b"BODY" && implicit_body(af.raw(ri)) { continue; }
        cands.push(ri);
    }
    res.checked = cands.len();
    progress(0, 1.0);
    let mut by_id: HashMap<String, Vec<usize>> = HashMap::new();
    for (ci, &ri) in cands.iter().enumerate() { by_id.entry(af.recs[ri].id.to_lowercase()).or_default().push(ci); }
    let rec_cand: HashMap<usize, usize> = cands.iter().enumerate().map(|(ci, &ri)| (ri, ci)).collect();
    if cands.is_empty() { progress(1, 1.0); progress(2, 1.0); return res; }
    // длина ключа в символах (не меньше байт в однобайтовой кодировке плагина) и в байтах UTF-8 (не больше)
    let (min_len, max_len) = by_id.keys().fold((usize::MAX, 0), |(a, b), k| (a.min(k.chars().count()), b.max(k.len())));
    let mut outside = vec![false; cands.len()];
    let mut edges: Vec<Vec<usize>> = vec![vec![]; cands.len()];
    let total: usize = files.iter().map(|f| f.recs.len()).sum::<usize>().max(1);
    let mut done = 0usize;
    for (fi, f) in files.iter().enumerate() {
        let mut found: HashSet<usize> = HashSet::new();
        let mut buf = String::new();
        for (ri, r) in f.recs.iter().enumerate().skip(1) {
            done += 1;
            if done % 4096 == 0 { progress(1, done as f32 / total as f32); }
            if r.hidden || r.deleted() || matches!(&r.tag, b"LAND" | b"PGRD" | b"TES3") { continue; }
            found.clear();
            tokens(f.raw(ri), |tok| {
                if tok.len() < min_len || tok.len() > max_len + 8 { return; }
                // ASCII без лишних выделений памяти, остальное через кодировку плагина
                if tok.is_ascii() {
                    buf.clear();
                    buf.extend(tok.iter().map(|b| b.to_ascii_lowercase() as char));
                    if let Some(list) = by_id.get(buf.trim()) { found.extend(list.iter().copied()); }
                } else {
                    let s = f.enc.decode_without_bom_handling(tok).0.trim().to_lowercase();
                    if let Some(list) = by_id.get(&s) { found.extend(list.iter().copied()); }
                }
            });
            if found.is_empty() { continue; }
            let me = if fi == active { rec_cand.get(&ri).copied() } else { None };
            for &c in &found {
                if Some(c) == me { continue; }
                match me { Some(m) => edges[m].push(c), None => outside[c] = true }
            }
        }
    }
    progress(1, 1.0);
    if !lua_roots.is_empty() {
        let mut paths = vec![];
        for root in lua_roots {
            for dir in lua_dirs(root) {
                walk(&dir, |p, _| {
                    let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
                    if ext == "lua" || ext == "json" || ext == "toml" { paths.push(p); }
                }, &mut res.issues);
            }
        }
        res.lua_files = paths.len();
        for (i, p) in paths.iter().enumerate() {
            if i % 32 == 0 { progress(2, i as f32 / paths.len().max(1) as f32); }
            match std::fs::read(p) {
                Ok(bytes) => {
                    let text = match std::str::from_utf8(&bytes) { Ok(t) => t.to_string(), Err(_) => encoding_rs::WINDOWS_1251.decode(&bytes).0.into_owned() };
                    lua_tokens(&text, |t| { if let Some(list) = by_id.get(&t.trim().to_lowercase()) { for &c in list { outside[c] = true; } } });
                }
                Err(e) => res.issues.push(format!("{}: {e}", p.display())),
            }
        }
        progress(2, 1.0);
    }
    // запись нужна, если на неё ссылается что-то вне списка или нужная запись из списка (скрипт нужного предмета и т. п.)
    let mut used = outside.clone();
    let mut queue: Vec<usize> = (0..cands.len()).filter(|&c| used[c]).collect();
    while let Some(c) = queue.pop() {
        for &d in &edges[c] { if !used[d] { used[d] = true; queue.push(d); } }
    }
    let mut referrers: Vec<Vec<usize>> = vec![vec![]; cands.len()];
    for (c, list) in edges.iter().enumerate() { for &d in list { if !referrers[d].contains(&c) { referrers[d].push(c); } } }
    for (c, &ri) in cands.iter().enumerate() {
        if used[c] { continue; }
        let r = &af.recs[ri];
        let only_in = referrers[c].iter().map(|&o| af.recs[cands[o]].id.clone()).collect();
        res.unused.push(Unused { rec: ri, tag: r.tag, id: r.id.clone(), name: r.name.clone(), only_in });
    }
    res.unused.sort_by(|a, b| (a.tag, a.id.to_lowercase()).cmp(&(b.tag, b.id.to_lowercase())));
    res
}

fn save_report(r: &ScanResult, dir: &Path) -> Result<PathBuf, String> {
    let mut body = format!("MFRCS — {}: {}\n{} {} · {} {}\n\n", tr("Лишние записи", "Unused records"), r.file,
        tr("Проверено записей:", "Records checked:"), r.checked, tr("Лишних:", "Unused:"), r.unused.len());
    for u in &r.unused {
        body.push_str(&format!("{}\t{}\t{}", String::from_utf8_lossy(&u.tag), u.id, u.name));
        if !u.only_in.is_empty() { body.push_str(&format!("\t{} {}", tr("только в лишних:", "only in unused:"), u.only_in.join(", "))); }
        body.push('\n');
    }
    if !r.issues.is_empty() { body.push('\n'); for i in &r.issues { body.push_str(i); body.push('\n'); } }
    let p = dir.join("MFRCS_unused_records.txt");
    mfrcs::fileio::atomic_write(&p, body.as_bytes(), None).map_err(|e| e.to_string())?;
    Ok(p)
}

impl UnusedWin {
    fn poll(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.rx else { return };
        loop {
            match rx.try_recv() {
                Ok(Msg::Progress(i, v)) => self.progress[i] = v,
                Ok(Msg::Done(r)) => { self.rx = None; self.result = Some(r); self.sel.clear(); self.anchor = None; return; }
                Err(mpsc::TryRecvError::Empty) => { ctx.request_repaint_after(std::time::Duration::from_millis(60)); return; }
                Err(_) => { self.rx = None; self.notice = tr("Проверка прервана.", "Scan interrupted.").into(); return; }
            }
        }
    }
}

impl App {
    /// убрать записи из активного плагина одним шагом отмены; возвращает число убранных
    pub(super) fn remove_unused(&mut self, list: &[Unused]) -> usize {
        let Some(a) = self.active else { return 0 };
        let ok: Vec<usize> = list.iter().filter(|u| self.files[a].recs.get(u.rec).is_some_and(|r| !r.hidden && r.tag == u.tag && r.id.eq_ignore_ascii_case(&u.id))).map(|u| u.rec).collect();
        if ok.is_empty() { return 0; }
        let grp = self.new_undo_group();
        let prev = std::mem::replace(&mut self.undo_group, grp);
        for &ri in &ok { self.push_undo(a, ri); self.files[a].recs[ri].hidden = true; }
        self.undo_group = prev;
        self.rebuild();
        self.close_rec_dlgs();
        self.dl_refresh_all();
        self.log(if super::i18n::is_ru() { format!("Убрано лишних записей: {} (Ctrl+Z вернёт)", ok.len()) } else { format!("Unused records removed: {} (Ctrl+Z restores)", ok.len()) });
        ok.len()
    }

    pub(super) fn unused_dialog(&mut self, ui: &mut Ui, w: &mut UnusedWin) -> bool {
        w.poll(ui.ctx());
        ui.spacing_mut().item_spacing = egui::vec2(10., 7.);
        ui.spacing_mut().button_padding = egui::vec2(12., 5.);
        egui::Frame::new().inner_margin(12).show(ui, |ui| {
            ui.heading(tr("Поиск лишних записей", "Find Unused Records"));
            ui.label(tr("Ищет объекты, предметы, списки, заклинания и скрипты, которые добавляет активный плагин, но на которые нет ссылок: ни копий в ячейках, ни упоминаний в записях, скриптах, репликах и их условиях во всех загруженных файлах.",
                "Finds objects, items, lists, spells and scripts that the active plugin adds but nothing refers to: no copies in cells and no mentions in records, scripts, responses or their conditions in any loaded file."));
            ui.weak(tr("Запись, на которую ссылаются только другие лишние записи, тоже лишняя. Скрипты могут собирать ID во время игры, поэтому просмотри список перед удалением.",
                "A record referenced only by other unused records is unused too. Scripts can build IDs at runtime, so review the list before removing."));
            let busy = w.rx.is_some();
            let active = self.active;
            match active {
                Some(a) => { ui.label(format!("{} {}", tr("Активный плагин:", "Active plugin:"), self.files[a].name())); }
                None => { ui.colored_label(ui.visuals().error_fg_color, tr("Нет активного плагина.", "No active plugin.")); }
            }
            ui.add_enabled_ui(!busy && !w.confirm, |ui| {
                ui.checkbox(&mut w.lua, tr("Проверять и lua-моды MWSE и OpenMW (папки MWSE и scripts во всех папках данных)", "Also check MWSE and OpenMW lua mods (MWSE and scripts folders in all data folders)"));
            });
            if ui.add_enabled(!busy && !w.confirm && active.is_some(), egui::Button::new(tr("Проверить плагин", "Scan Plugin"))).clicked() {
                if let Some(a) = active {
                    w.notice.clear(); w.result = None; w.tab = 0; w.progress = [0.; 3]; w.sel.clear();
                    let files = self.files.clone();
                    let roots = if w.lua { self.assets.roots() } else { vec![] };
                    let (tx, rx) = mpsc::channel();
                    w.rx = Some(rx);
                    std::thread::spawn(move || {
                        let tx2 = tx.clone();
                        let r = scan(&files, a, &roots, &move |i, v| { let _ = tx2.send(Msg::Progress(i, v)); });
                        let _ = tx.send(Msg::Done(r));
                    });
                    ui.ctx().request_repaint();
                }
            }
            ui.group(|ui| {
                ui.set_width(ui.available_width());
                ui.strong(tr("Этапы проверки", "Scan progress"));
                let width = (ui.available_width() - 245.).clamp(36., 490.);
                egui::Grid::new("unused_rec_progress").spacing([14., 5.]).show(ui, |ui| {
                    for (i, name) in [tr("Записи плагина", "Plugin records"), tr("Ссылки во всех плагинах", "References in all plugins"), tr("Lua-моды", "Lua mods")].into_iter().enumerate() {
                        ui.label(name);
                        ui.add(egui::ProgressBar::new(w.progress[i]).desired_width(width).desired_height(9.).corner_radius(2));
                        ui.label(if i == 2 && !w.lua { tr("выкл.", "off").into() } else if w.progress[i] == 0. { "—".into() } else { format!("{:.0}%", w.progress[i] * 100.) });
                        ui.end_row();
                    }
                });
            });
            if !w.notice.is_empty() { ui.label(&w.notice); }
            if let Some(r) = &w.result {
                ui.label(if super::i18n::is_ru() { format!("Плагин: {} · Проверено записей: {} · Лишних: {} · Lua-файлов: {}", r.file, r.checked, r.unused.len(), r.lua_files) }
                    else { format!("Plugin: {} · Records checked: {} · Unused: {} · Lua files: {}", r.file, r.checked, r.unused.len(), r.lua_files) });
                let (n, m) = (r.unused.len(), r.issues.len());
                ui.horizontal_wrapped(|ui| {
                    ui.selectable_value(&mut w.tab, 0, format!("{} ({n})", tr("Лишние записи", "Unused records")));
                    ui.selectable_value(&mut w.tab, 1, format!("{} ({m})", tr("Замечания", "Scan issues")));
                });
            }
            ui.separator();
            let height = (ui.available_height() - if w.confirm { 120. } else { 52. }).max(70.);
            let mut open: Option<usize> = None;
            let mut remove_rows: Option<Vec<usize>> = None;
            super::widgets::report_panel(ui, |ui| {
                let size = Vec2::new(ui.available_width(), height);
                match &w.result {
                    Some(r) if w.tab == 0 && !r.unused.is_empty() => {
                        let heads = [tr("ID", "ID").to_string(), tr("Тип", "Type").to_string(), tr("Название", "Name").to_string(), tr("Упоминается только в лишних", "Mentioned only by unused").to_string()];
                        let sel = w.sel.clone();
                        let rows = &r.unused;
                        let out = grid(ui, egui::Id::new("unused_records_grid"), size, &heads, &[250., 60., 220., 260.], rows.len(), 17.0, 20.0, None,
                            &|i| sel.contains(&i),
                            &mut |i, c| match c {
                                0 => GCell::new(rows[i].id.clone()),
                                1 => GCell::new(String::from_utf8_lossy(&rows[i].tag).to_string()),
                                2 => GCell::new(rows[i].name.clone()),
                                _ => GCell::new(rows[i].only_in.join(", ")),
                            },
                            &mut |ui, i| {
                                if i >= rows.len() { ui.close_menu(); return; }
                                if ui.button(tr("Открыть", "Open")).clicked() { open = Some(i); ui.close_menu(); }
                                let label = if sel.len() > 1 && sel.contains(&i) { format!("{} ({})", tr("Удалить выбранные записи", "Remove selected records"), sel.len()) } else { tr("Удалить запись", "Remove record").to_string() };
                                if ui.button(label).clicked() {
                                    remove_rows = Some(if sel.contains(&i) { sel.iter().copied().collect() } else { vec![i] });
                                    ui.close_menu();
                                }
                            });
                        if let Some(i) = out.click.or(out.drag) {
                            let m = ui.input(|x| x.modifiers);
                            if m.shift { if let Some(a) = w.anchor { w.sel = (a.min(i)..=a.max(i)).collect(); } }
                            else if m.command { if !w.sel.remove(&i) { w.sel.insert(i); } w.anchor = Some(i); }
                            else { w.sel = [i].into(); w.anchor = Some(i); }
                        }
                        if ui.input(|x| x.pointer.secondary_pressed()) { if let Some(i) = out.hover { if !w.sel.contains(&i) { w.sel = [i].into(); w.anchor = Some(i); } } }
                        if let Some(i) = out.dbl { open = Some(i); }
                        if out.key && ui.input(|x| x.key_pressed(egui::Key::Delete)) && !w.sel.is_empty() { remove_rows = Some(w.sel.iter().copied().collect()); }
                    }
                    Some(r) if w.tab == 1 && !r.issues.is_empty() => {
                        egui::ScrollArea::vertical().id_salt("unused_rec_issues").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                            for s in &r.issues { ui.add(egui::Label::new(s).truncate()).on_hover_text(s); }
                        });
                    }
                    other => {
                        egui::ScrollArea::vertical().id_salt("unused_rec_empty").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                            ui.label(if other.is_some() { tr("Список пуст.", "Nothing to list.") } else { tr("Запусти проверку, чтобы увидеть список.", "Run the scan to see the list.") });
                        });
                    }
                }
            });
            if let (Some(i), Some(r), Some(a)) = (open, &w.result, active) {
                if let Some(u) = r.unused.get(i) { if !self.files[a].recs[u.rec].hidden { self.open_editor(a, u.rec); } }
            }
            fn take(w: &mut UnusedWin, app: &mut App, rows: Vec<usize>) {
                let Some(r) = &mut w.result else { return };
                let list: Vec<Unused> = rows.iter().filter_map(|&i| r.unused.get(i).cloned()).collect();
                let n = app.remove_unused(&list);
                let gone: HashSet<usize> = list.iter().map(|u| u.rec).collect();
                r.unused.retain(|u| !gone.contains(&u.rec));
                for u in &mut r.unused { u.only_in.retain(|id| !list.iter().any(|g| g.id.eq_ignore_ascii_case(id))); }
                w.sel.clear(); w.anchor = None;
                w.notice = if super::i18n::is_ru() { format!("Убрано записей: {n}. Проверь результат и сохрани плагин; Ctrl+Z вернёт.") } else { format!("Records removed: {n}. Check the result and save the plugin; Ctrl+Z restores.") };
            }
            if let Some(rows) = remove_rows { take(w, self, rows); }
            ui.separator();
            let total = w.result.as_ref().map_or(0, |r| r.unused.len());
            if w.confirm {
                ui.strong(format!("{} {total}?", tr("Убрать из активного плагина все найденные записи:", "Remove all found records from the active plugin:")));
                ui.label(tr("Записи убираются в памяти одним шагом: проверь результат и сохрани плагин, Ctrl+Z вернёт всё.", "Records are removed in memory as one step: check the result and save the plugin; Ctrl+Z restores everything."));
            }
            let mut close = false;
            ui.horizontal_wrapped(|ui| {
                if w.confirm {
                    if ui.button(tr("Да, убрать", "Yes, remove")).clicked() { w.confirm = false; take(w, self, (0..total).collect()); }
                    if ui.button(tr("Отмена", "Cancel")).clicked() { w.confirm = false; }
                } else {
                    if ui.add_enabled(!busy && w.result.is_some(), egui::Button::new(tr("Сохранить список TXT", "Save TXT List"))).clicked() {
                        if let Some(r) = &w.result { w.notice = save_report(r, &exe_dir()).map_or_else(|e| e, |p| p.display().to_string()); }
                    }
                    if ui.add_enabled(!busy && !w.sel.is_empty(), egui::Button::new(format!("{} ({})", tr("Удалить выбранные", "Remove Selected"), w.sel.len()))).clicked() {
                        let rows = w.sel.iter().copied().collect();
                        take(w, self, rows);
                    }
                    if ui.add_enabled(!busy && total > 0, egui::Button::new(tr("Удалить лишнее…", "Remove Unused…"))).clicked() { w.confirm = true; }
                    close = ui.add_enabled(!busy, egui::Button::new(tr("Закрыть", "Close"))).clicked();
                }
            });
            close
        }).inner
    }
}
