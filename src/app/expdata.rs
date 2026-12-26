//! File → Export Data / Import Data в формате TES CS (таблицы в текстовых файлах, разбор в csexport.rs)
use super::i18n::is_ru;
use super::msgwin::{ImpJob, MsgWin};
use super::ui::*;
use mfrcs::core::{key_of, PluginFile};
use mfrcs::csexport::{self, FILES};

/// пункты подменю Import/Export как в TES CS: (название в меню, номер файла в FILES); None — разделитель
pub const MENU_IMPORT: &[Option<(&str, usize)>] = &[
    Some(("BirthSign & Region Text", 26)), Some(("Race & Class Text", 27)), None,
    Some(("Cell Exteriors", 24)), Some(("Cell Interiors", 25)), Some(("Dialogue", 23)), Some(("Factions", 22)), Some(("Game Settings", 21)), Some(("Magic Effects", 20)), Some(("Skills", 19)), None,
    Some(("Activators", 0)), Some(("Alchemy", 1)), Some(("Apparatus", 2)), Some(("Armor", 3)), Some(("Books", 4)), Some(("Clothing", 5)), Some(("Containers", 6)), Some(("Creatures", 7)), Some(("Doors", 8)),
    Some(("Enchanting", 9)), Some(("Ingredients", 10)), Some(("Lights", 11)), Some(("Lockpicks", 12)), Some(("Miscellaneous Items", 13)), Some(("NPCs", 14)), Some(("Probes", 15)), Some(("Repair Items", 16)),
    Some(("Spellmaking", 17)), Some(("Weapons", 18)),
];
/// в экспорте Cell Interiors стоит перед Cell Exteriors
pub const MENU_EXPORT: &[Option<(&str, usize)>] = &[
    Some(("BirthSign & Region Text", 26)), Some(("Race & Class Text", 27)), None,
    Some(("Cell Interiors", 25)), Some(("Cell Exteriors", 24)), Some(("Dialogue", 23)), Some(("Factions", 22)), Some(("Game Settings", 21)), Some(("Magic Effects", 20)), Some(("Skills", 19)), None,
    Some(("Activators", 0)), Some(("Alchemy", 1)), Some(("Apparatus", 2)), Some(("Armor", 3)), Some(("Books", 4)), Some(("Clothing", 5)), Some(("Containers", 6)), Some(("Creatures", 7)), Some(("Doors", 8)),
    Some(("Enchanting", 9)), Some(("Ingredients", 10)), Some(("Lights", 11)), Some(("Lockpicks", 12)), Some(("Miscellaneous Items", 13)), Some(("NPCs", 14)), Some(("Probes", 15)), Some(("Repair Items", 16)),
    Some(("Spellmaking", 17)), Some(("Weapons", 18)),
];

impl App {
    fn exp_files(&self) -> Vec<&PluginFile> { self.files.iter().collect() }

    pub fn export_one(&mut self, k: usize, only_new: bool) {
        let (file, label, _) = FILES[k];
        let fname = if only_new { format!("new {file}") } else { file.to_string() };
        let Some(p) = rfd::FileDialog::new().set_title(format!("Select {label} Export File")).set_directory(super::ui::exe_dir()).set_file_name(fname).add_filter("Text", &["txt"]).save_file() else { return };
        let e = csexport::export_file(&self.exp_files(), self.active, only_new, k);
        self.status = match std::fs::write(&p, &e.bytes) {
            Ok(_) => format!("Export Data: {label} — {} → {}", e.rows, p.display()),
            Err(er) => format!("Export Data: {er}"),
        };
    }

    /// Export All / Export All New: все файлы в папку, у «новых» приставка «new »
    pub fn export_all(&mut self, only_new: bool) {
        let Some(dir) = rfd::FileDialog::new().pick_folder() else { return };
        self.export_all_to(&dir, only_new);
    }

    pub fn export_all_to(&mut self, dir: &std::path::Path, only_new: bool) {
        let (mut files, mut total) = (0, 0);
        for k in 0..FILES.len() {
            let e = csexport::export_file(&self.exp_files(), self.active, only_new, k);
            let name = if only_new { format!("new {}", e.name) } else { e.name.to_string() };
            if std::fs::write(dir.join(name), &e.bytes).is_ok() { files += 1; total += e.rows; }
        }
        self.status = (if super::i18n::is_ru() { format!("Export Data: {files} файлов, {total} строк → {}", dir.display()) } else { format!("Export Data: {files} files, {total} lines → {}", dir.display()) });
    }

    /// Import Data: читаем файл, сверяем с текущими данными и показываем итог до записи
    pub fn import_one(&mut self, k: usize) {
        let (file, label, _) = FILES[k];
        let Some(p) = rfd::FileDialog::new().set_title(format!("Select {label} Import File")).set_file_name(file).add_filter("Text", &["txt"]).pick_file() else { return };
        self.import_path(k, &p);
    }

    pub fn import_path(&mut self, k: usize, p: &std::path::Path) {
        let (_, label, _) = FILES[k];
        let bytes = match std::fs::read(&p) { Ok(b) => b, Err(e) => { self.status = format!("Import Data: {e}"); return } };
        let plan = csexport::plan_import(&self.exp_files(), self.active, k, &bytes);
        let ru = is_ru();
        let mut lines = vec![];
        lines.push(if ru { format!("Файл: {}", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()) } else { format!("File: {}", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()) });
        lines.push(if ru { format!("Строк в файле: {}", plan.lines) } else { format!("Lines in file: {}", plan.lines) });
        lines.push(if ru { format!("Будет изменено записей: {}", plan.changes.len()) } else { format!("Records to change: {}", plan.changes.len()) });
        lines.push(if ru { format!("Без изменений: {}", plan.same) } else { format!("Unchanged: {}", plan.same) });
        if !plan.not_found.is_empty() {
            lines.push(if ru { format!("Не найдено в плагинах (пропущены, новые записи не создаются): {}", plan.not_found.len()) } else { format!("Not found (skipped, no new records are created): {}", plan.not_found.len()) });
            for t in plan.not_found.iter().take(5) { lines.push(format!("    {t}")); }
        }
        if plan.ignored > 0 { lines.push(if ru { format!("Не импортируются (расчётные и служебные ячейки): {}", plan.ignored) } else { format!("Not imported (calculated and service cells): {}", plan.ignored) }); }
        if !plan.errors.is_empty() {
            lines.push(if ru { format!("Ошибок в ячейках: {} (они пропущены)", plan.errors.len()) } else { format!("Cell errors: {} (skipped)", plan.errors.len()) });
            for t in plan.errors.iter().take(5) { lines.push(format!("    {t}")); }
        }
        if self.active.is_none() { lines.push(if ru { "Нет активного плагина: сделай активным нужный файл (Data Files)".into() } else { "No active plugin: set one in Data Files".to_string() }); }
        if plan.changes.is_empty() {
            self.show_report("Import Data", lines);
            return;
        }
        let keys: Vec<(String, String)> = plan.changes.iter().map(|c| key_of(&self.files[c.fi].recs[c.ri])).collect();
        let can = self.active.is_some();
        let m = MsgWin::import(ImpJob { label: label.to_string(), plan, keys }, lines);
        let sz = m.size;
        self.open_dlg("Import Data", sz, Kind::Msg(if can { m } else { MsgWin::info(m.lines) }));
    }

    /// отладка: MFRCS_IMPTEST="k|файл" — применяет импорт, откатывает и пишет итог в imptest.log
    pub fn imp_selftest(&mut self, k: usize, p: &std::path::Path) {
        let bytes = std::fs::read(p).unwrap_or_default();
        let base = csexport::export_file(&self.exp_files(), self.active, false, k).bytes;
        let plan = csexport::plan_import(&self.exp_files(), self.active, k, &bytes);
        let keys: Vec<(String, String)> = plan.changes.iter().map(|c| key_of(&self.files[c.fi].recs[c.ri])).collect();
        let n = plan.changes.len();
        let (u0, nf) = (self.undo.len(), self.files.len());
        self.apply_import(ImpJob { label: "test".into(), plan, keys });
        let grps: std::collections::HashSet<u32> = self.undo[u0..].iter().map(|u| u.grp).collect();
        let e = csexport::export_file(&self.exp_files(), self.active, false, k);
        let mut out = (if super::i18n::is_ru() { format!("файлов {} -> {}, активный {:?}, изменений в плане {n}, записей в undo {}, групп {:?}, выгрузка после импорта совпадает с файлом: {}\n", nf, self.files.len(), self.active, self.undo.len() - u0, grps, e.bytes == bytes) } else { format!("files {} -> {}, active {:?}, changes in plan {n}, undo records {}, groups {:?}, export after import equals the file: {}\n", nf, self.files.len(), self.active, self.undo.len() - u0, grps, e.bytes == bytes) });
        self.do_undo();
        let e2 = csexport::export_file(&self.exp_files(), self.active, false, k);
        out += &format!("после Undo выгрузка равна исходной: {}\n", e2.bytes == base);
        let _ = std::fs::write("imptest.log", out);
    }
}
