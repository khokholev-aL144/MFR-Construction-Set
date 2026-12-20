//! Гиперссылки в репликах: темы плагинов и файл .top активного плагина, стиль скобок плагина ({...} или @...#),
//! три режима (реплика, тема, весь плагин) и форма отчета с предложениями для .top
use super::datawin::fmt_date;
use super::dialogs::Lay;
use super::grid::{grid, GCell};
use super::ui::*;
use eframe::egui::{self, Ui, Vec2};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// .top бывает только у русской версии игры и всегда в 1251, какой бы ни была кодировка плагина
fn top_encoding() -> &'static encoding_rs::Encoding { encoding_rs::WINDOWS_1251 }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LinkStyle { Braces, At }

/// {...} придуман в обход старого TES CS, который затирал @...# при сохранении; MFRCS @...# не теряет,
/// поэтому в ESP {...} остается, только если плагин уже пишет им чаще; мастер-файл всегда получает @...#,
/// как принято для ESM сборки
fn link_style(braces: usize, at: usize, master: bool) -> LinkStyle { if !master && braces > at { LinkStyle::Braces } else { LinkStyle::At } }

impl LinkStyle {
    fn pair(self) -> (char, char) { match self { LinkStyle::Braces => ('{', '}'), LinkStyle::At => ('@', '#') } }
    pub fn label(self) -> &'static str { match self { LinkStyle::Braces => "{...}", LinkStyle::At => "@...#" } }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum LinkKind { Topic, Top, Case }

/// одна расставленная ссылка
#[derive(Clone, Debug)]
pub struct HlRow { pub topic: String, pub reply: String, pub surface: String, pub target: String, pub kind: LinkKind }

struct HlKey { chars: Vec<char>, lc: Vec<char>, exact: String, target: String, top: bool }

pub struct HlIndex {
    /// реплики, где ссылки не поставлены: результат длиннее лимита (текст, длина с ссылками)
    pub skipped: std::cell::RefCell<Vec<(String, usize)>>,
    /// реплики с подозрительными скобками ссылок (причина, текст): такие места при расстановке пропускаются как готовая ссылка
    pub susp: std::cell::RefCell<Vec<(String, String)>>,
    by_first: HashMap<String, Vec<HlKey>>,
    top_exact: HashMap<String, String>,
    pub style: LinkStyle,
    pub top_path: Option<PathBuf>,
    pub top_count: usize,
    pub topic_count: usize,
}

/// подозрительные скобки готовых ссылок: непарные, вложенные или слишком длинные (парный поиск тогда съест лишний текст)
fn link_suspicion(chars: &[char]) -> Option<String> {
    let ru = super::i18n::is_ru();
    let n = chars.len();
    let mut i = 0;
    while i < n {
        let c = chars[i];
        let close = match c { '{' => '}', '@' => '#', _ => { if c == '}' { return Some(if ru { "«}» без «{»".into() } else { "'}' without '{'".into() }); } i += 1; continue } };
        let Some(j) = chars[i + 1..].iter().position(|&x| x == close) else {
            return Some(if ru { format!("«{c}» без «{close}»") } else { format!("'{c}' without '{close}'") });
        };
        let inner = &chars[i + 1..i + 1 + j];
        if inner.contains(&c) { return Some(if ru { format!("вложенные «{c}»") } else { format!("nested '{c}'") }); }
        if j > 60 { return Some(if ru { format!("слишком длинная ссылка ({j} симв.)") } else { format!("link too long ({j} chars)") }); }
        i += 2 + j;
    }
    None
}

fn lc1(c: char) -> char { c.to_lowercase().next().unwrap_or(c) }
fn word_run(lc: &[char], i: usize) -> String { lc[i..].iter().take_while(|c| c.is_alphanumeric()).collect() }

impl HlIndex {
    fn add(&mut self, surface: &str, target: &str, top: bool) {
        let t = surface.trim();
        let chars: Vec<char> = t.chars().collect();
        if chars.len() < 2 || !chars[0].is_alphanumeric() { return; }
        let lc: Vec<char> = chars.iter().map(|&c| lc1(c)).collect();
        let first = word_run(&lc, 0);
        self.by_first.entry(first).or_default().push(HlKey { chars, lc, exact: t.to_string(), target: target.to_string(), top });
    }

    fn finish(&mut self) { for v in self.by_first.values_mut() { v.sort_by_key(|k| std::cmp::Reverse(k.chars.len())); } }

    /// расставляет ссылки в тексте: уже стоящие ссылки (любого стиля) не трогаются, ищутся целые слова без учета регистра, длинные ключи первыми
    pub fn apply(&self, text: &str) -> (String, Vec<(String, String, LinkKind)>) {
        let chars: Vec<char> = text.chars().collect();
        let lc: Vec<char> = chars.iter().map(|&c| lc1(c)).collect();
        if let Some(why) = link_suspicion(&chars) {
            let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut sp = self.susp.borrow_mut();
            if !sp.iter().any(|(_, t)| *t == flat) { sp.push((why, flat)); }
        }
        let (open, close) = self.style.pair();
        let mut out = String::with_capacity(text.len() + 16);
        let mut found = vec![];
        let n = chars.len();
        let mut i = 0;
        'outer: while i < n {
            let c = chars[i];
            // готовая ссылка: копируем целиком
            for (o, cl) in [('{', '}'), ('@', '#')] {
                if c == o {
                    if let Some(j) = chars[i + 1..].iter().position(|&x| x == cl) {
                        out.extend(&chars[i..i + 2 + j]);
                        i += 2 + j;
                        continue 'outer;
                    }
                }
            }
            if c.is_alphanumeric() && (i == 0 || !chars[i - 1].is_alphanumeric()) {
                let w = word_run(&lc, i);
                if let Some(cands) = self.by_first.get(&w) {
                    let mut best: Option<usize> = None;
                    let mut best_ix: Vec<&HlKey> = vec![];
                    for k in cands {
                        let m = k.chars.len();
                        if i + m > n || (i + m < n && chars[i + m].is_alphanumeric()) { continue; }
                        if lc[i..i + m] != k.lc[..] { continue; }
                        // The tower's name must retain its capital letter in the reply.
                        if k.target.trim() == "Вас" && chars[i..i + m] == ['в', 'а', 'с'] { continue; }
                        match best { None => { best = Some(m); best_ix.push(k); } Some(b) if b == m => best_ix.push(k), _ => break }
                    }
                    if let Some(m) = best {
                        let surface: String = chars[i..i + m].iter().collect();
                        let (kind, target) = if let Some(t) = self.top_exact.get(&surface)
                            .filter(|target| !(surface == "вас" && target.trim() == "Вас")) { (LinkKind::Top, t.clone()) }
                            else if let Some(k) = best_ix.iter().find(|k| !k.top && k.exact == surface) { (LinkKind::Topic, k.target.clone()) }
                            else if let Some(k) = best_ix.iter().find(|k| k.top && k.exact == surface) { (LinkKind::Top, k.target.clone()) }
                            else { (LinkKind::Case, best_ix[0].target.clone()) };
                        out.push(open); out.push_str(&surface); out.push(close);
                        found.push((surface, target, kind));
                        i += m;
                        continue 'outer;
                    }
                }
            }
            out.push(c);
            i += 1;
        }
        // у реплики лимит 512 символов (в кодировке плагина это столько же байт): если ссылки его превысят, реплика остаётся как была
        let (nl, ol) = (out.chars().count(), n);
        if CHECK_LIMIT.load(std::sync::atomic::Ordering::Relaxed) && !found.is_empty() && nl > INFO_LIMIT && nl > ol {
            self.skipped.borrow_mut().push((text.split_whitespace().collect::<Vec<_>>().join(" "), nl));
            return (text.to_string(), vec![]);
        }
        (out, found)
    }
}

/// максимальная длина текста реплики
pub const INFO_LIMIT: usize = 512;
/// включена ли проверка длины (limit512 в ini, по умолчанию выключена)
pub static CHECK_LIMIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// отчет: что расставлено и какие строки для .top предлагается добавить
pub struct HlRep {
    pub mode: &'static str, pub scanned: usize, pub changed: usize, pub style: LinkStyle,
    pub rows: Vec<HlRow>, pub props: Vec<(String, String, bool)>, pub top: Option<PathBuf>, pub top_count: usize, pub note: String,
    pub skipped: Vec<(String, usize)>,
    pub susp: Vec<(String, String)>,
}

/// идущая массовая задача: по записям активного плагина, по кадрам, с мини-формой хода работы
pub struct HlJob { pub grp: u32, pub recs: Vec<(usize, usize, String)>, pub pos: usize, pub idx: HlIndex, pub rows: Vec<HlRow>, pub changed: usize, pub mode: &'static str }

impl App {
    /// индекс ссылок: темы всех плагинов (тип Topic) и строки .top активного плагина; стиль скобок берется у активного плагина
    pub fn hl_index(&self) -> HlIndex {
        let mut ix = HlIndex { skipped: Default::default(), susp: Default::default(), by_first: HashMap::new(), top_exact: HashMap::new(), style: LinkStyle::Braces, top_path: None, top_count: 0, topic_count: 0 };
        let mut seen: HashSet<String> = HashSet::new();
        if let Some(l) = self.by_type.get(b"DIAL") {
            for &(f, r) in l {
                let rec = &self.files[f].recs[r];
                if rec.deleted() || super::dialogue::dial_type(self.files[f].raw(r)) != 0 { continue; }
                if seen.insert(rec.id.clone()) { ix.add(&rec.id, &rec.id, false); }
            }
        }
        ix.topic_count = seen.len();
        if let Some(a) = self.active {
            let f = &self.files[a];
            let p = std::path::Path::new(&f.path).with_extension("top");
            if let Ok(b) = std::fs::read(&p) {
                let s = top_encoding().decode_without_bom_handling(&b).0.to_string();
                for line in s.split('\n') {
                    let line = line.strip_suffix('\r').unwrap_or(line);
                    let Some((surf, tgt)) = line.split_once('\t') else { continue };
                    if surf.trim().is_empty() || tgt.trim().is_empty() { continue; }
                    ix.top_exact.insert(surf.to_string(), tgt.to_string());
                    ix.top_exact.entry(surf.trim().to_string()).or_insert_with(|| tgt.to_string());
                    ix.add(surf, tgt, true);
                    ix.top_count += 1;
                }
            }
            ix.top_path = Some(p);
            // стиль: чего больше в репликах плагина, {...} или @...#
            let (mut br, mut at) = (0usize, 0usize);
            for (i, r) in f.recs.iter().enumerate().skip(1) {
                if &r.tag != b"INFO" || r.hidden { continue; }
                let raw = f.raw(i);
                br += raw.iter().filter(|&&c| c == b'{').count();
                at += raw.iter().filter(|&&c| c == b'@').count();
                if br + at > 4000 { break; }
            }
            let master = std::path::Path::new(&f.path).extension().is_some_and(|e| e.eq_ignore_ascii_case("esm"))
                || super::tools::subs_of(f.raw(0)).iter().any(|(t, d)| *t == b"HEDR" && d.get(4..8).is_some_and(|x| x[0] & 1 != 0));
            ix.style = link_style(br, at, master);
        }
        ix.finish();
        ix
    }

    /// собрать предложения для .top из расставленных ссылок (только отличия по регистру, без повторов)
    fn hl_props(rows: &[HlRow]) -> Vec<(String, String, bool)> {
        let mut seen: HashSet<(String, String)> = HashSet::new();
        let mut v = vec![];
        for r in rows { if r.kind == LinkKind::Case && seen.insert((r.surface.clone(), r.target.clone())) { v.push((r.surface.clone(), r.target.clone(), true)); } }
        v
    }

    pub fn hl_open_report(&mut self, mode: &'static str, scanned: usize, changed: usize, ix: &HlIndex, rows: Vec<HlRow>) {
        let props = Self::hl_props(&rows);
        let rep = HlRep { mode, scanned, changed, style: ix.style, rows, props, top: ix.top_path.clone(), top_count: ix.top_count, note: String::new(), skipped: ix.skipped.borrow().clone(), susp: ix.susp.borrow().clone() };
        self.dlgs.retain(|d| !matches!(d.kind, Kind::HlRep(_)));
        self.pending.retain(|d| !matches!(d.kind, Kind::HlRep(_)));
        self.open_dlg(if super::i18n::is_ru() { "Отчет о гиперссылках" } else { "HyperLinks Report" }, [1000.0, 700.0], Kind::HlRep(rep));
    }

    /// шаг массовой задачи (весь плагин): обрабатывает записи ~40 мс на кадр, показывает прогресс
    pub fn hl_step(&mut self, ctx: &egui::Context) {
        let Some(mut j) = self.hl_job.take() else { return };
        let t0 = std::time::Instant::now();
        self.defer_rebuild = true;
        while j.pos < j.recs.len() && t0.elapsed().as_millis() < 40 {
            let (f, r, topic) = j.recs[j.pos].clone();
            j.pos += 1;
            let Ok(mut v) = self.files[f].record_json(r) else { continue };
            let t = v.get("text").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if t.is_empty() { continue; }
            let (nt, found) = j.idx.apply(&t);
            if found.is_empty() { continue; }
            let nt2 = nt.clone();
            v["text"] = Value::String(nt);
            self.undo_group = j.grp;
            if self.edit_commit(f, r, v).is_some() {
                j.changed += 1;
                let snip: String = nt2.split_whitespace().collect::<Vec<_>>().join(" ");
                for (s, tg, k) in found { j.rows.push(HlRow { topic: topic.clone(), reply: snip.clone(), surface: s, target: tg, kind: k }); }
            }
        }
        self.defer_rebuild = false;
        self.undo_group = 0;
        let total = j.recs.len();
        let ru = super::i18n::is_ru();
        if j.pos >= total {
            if self.rebuild_pending { self.rebuild_pending = false; self.rebuild(); }
            self.dl_each(|a| a.load_topic_again());
            self.log(if ru { format!("Гиперссылки обновлены в репликах: {}", j.changed) } else { format!("HyperLinks updated in replies: {}", j.changed) });
            let (mode, scanned, changed, rows) = (j.mode, total, j.changed, std::mem::take(&mut j.rows));
            self.hl_open_report(mode, scanned, changed, &j.idx, rows);
            ctx.request_repaint();
            return;
        }
        let title = if ru { "Гиперссылки" } else { "HyperLinks" };
        super::ui::top_win(ctx, self.st.sep_windows, "hl_progress", title, egui::Window::new(title).id(egui::Id::new("hl_progress")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]), 440.0, None, None, |ui| {
            ui.set_min_width(420.0);
            ui.add(egui::ProgressBar::new(j.pos as f32 / total.max(1) as f32).show_percentage().desired_width(420.0));
            ui.add_space(4.0);
            ui.label(if ru { format!("Просмотрено реплик: {} из {}", j.pos, total) } else { format!("Replies checked: {} of {}", j.pos, total) });
            ui.label(if ru { format!("Изменено реплик: {}, расставлено ссылок: {}", j.changed, j.rows.len()) } else { format!("Replies changed: {}, links placed: {}", j.changed, j.rows.len()) });
        });
        ctx.request_repaint();
        self.hl_job = Some(j);
    }

    /// реплики активного плагина (кроме дневника и субтитров Voice) с именем темы
    pub fn hl_plugin_recs(&self) -> Vec<(usize, usize, String)> {
        let Some(a) = self.active else { return vec![] };
        let f = &self.files[a];
        let mut out = vec![];
        let mut cur: Option<String> = None;
        for i in f.order() {
            let r = &f.recs[i];
            if i == 0 || r.hidden { continue; }
            if &r.tag == b"DIAL" { cur = if matches!(super::dialogue::dial_type(f.raw(i)), 1 | 4) { None } else { Some(r.id.clone()) }; }
            else if &r.tag == b"INFO" { if let Some(t) = &cur { out.push((a, i, t.clone())); } }
        }
        out
    }

    /// дописывает отмеченные строки в .top активного плагина (1251, CRLF, без повторов)
    pub fn hl_write_top(&mut self, path: &std::path::Path, lines: &[(String, String)]) -> Result<usize, String> {
        if self.active.is_none() { return Err((if super::i18n::is_ru() { "нет активного файла" } else { "no active file" }).into()) }
        let enc = top_encoding();
        let mut data = match std::fs::read(path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e.to_string()),
        };
        let mut have: HashSet<String> = enc.decode_without_bom_handling(&data).0.split('\n').filter_map(|l| l.strip_suffix('\r').unwrap_or(l).split_once('\t').map(|x| x.0.to_string())).collect();
        if !data.is_empty() && !data.ends_with(b"\n") { data.extend_from_slice(b"\r\n"); }
        let mut n = 0;
        for (s, t) in lines {
            if have.contains(s) { continue; }
            let line = format!("{s}\t{t}\r\n");
            let (b, _, bad) = enc.encode(&line);
            if bad { continue; }
            have.insert(s.clone());
            data.extend_from_slice(&b);
            n += 1;
        }
        mfrcs::fileio::atomic_write(path, &data, None).map_err(|e| e.to_string())?;
        Ok(n)
    }

    pub fn hl_dialog(&mut self, ui: &mut Ui, r: &mut HlRep) -> bool {
        let ru = super::i18n::is_ru();
        let l = Lay::begin(ui, [1000.0, 700.0], 26.0);
        let sum = if ru {
            (if super::i18n::is_ru() { format!("Режим: {}. Просмотрено реплик: {}, изменено: {}, расставлено ссылок: {}. Стиль ссылок плагина: {}. Строк в .top: {}.", r.mode, r.scanned, r.changed, r.rows.len(), r.style.label(), r.top_count) } else { format!("Mode: {}. Responses scanned: {}, changed: {}, links placed: {}. Plugin link style: {}. Lines in .top: {}.", r.mode, r.scanned, r.changed, r.rows.len(), r.style.label(), r.top_count) })
        } else {
            format!("Mode: {}. Replies checked: {}, changed: {}, links placed: {}. Plugin link style: {}. Lines in .top: {}.", r.mode, r.scanned, r.changed, r.rows.len(), r.style.label(), r.top_count)
        };
        l.at(ui, 20.0, 10.0, 960.0, 44.0, |ui, _| { ui.add(egui::Label::new(sum.clone()).wrap()); });
        l.lab(ui, 20.0, 68.0, if ru { "Расставленные гиперссылки" } else { "Links placed" });
        let heads: Vec<String> = if ru { ["Тема", "Реплика", "Текст ссылки", "Ведет на тему", "Источник"] } else { ["Topic", "Reply", "Link text", "Leads to topic", "Source"] }.iter().map(|s| s.to_string()).collect();
        let rc = l.r(20.0, 82.0, 960.0, 250.0);
        let rh = l.r(0.0, 0.0, 1.0, 1.0).height();
        ui.data_mut(|d| { d.insert_temp(egui::Id::new("hl_rows").with("hlines"), true); d.insert_temp(egui::Id::new("hl_props").with("hlines"), true); });
        let rows = &r.rows;
        let rw = (rows.iter().map(|x| x.reply.chars().count()).max().unwrap_or(0) as f32 * 6.8 + 20.0).clamp(520.0, 5000.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(rc), |ui| {
            grid(ui, egui::Id::new("hl_rows"), Vec2::new(rc.width(), rc.height()), &heads, &[170.0, rw, 160.0, 160.0, 130.0], rows.len(), 24.0 * rh, 28.0 * rh, None, &|_| false,
                &mut |i, c| {
                    let w = &rows[i];
                    GCell::new(match c {
                        0 => w.topic.clone(), 1 => w.reply.clone(), 2 => w.surface.clone(), 3 => w.target.clone(),
                        _ => match (w.kind, ru) { (LinkKind::Topic, true) => (if super::i18n::is_ru() { "тема" } else { "topic" }).to_string(), (LinkKind::Top, true) => ".top".to_string(), (LinkKind::Case, true) => (if super::i18n::is_ru() { "регистр, нужна строка .top" } else { "case, a .top line is needed" }).to_string(),
                                                 (LinkKind::Topic, false) => "topic".to_string(), (LinkKind::Top, false) => ".top".to_string(), (LinkKind::Case, false) => "case, .top line needed".to_string() },
                    })
                },
                &mut |_ui, _i| {});
        });
        l.bevel(ui, rc, false);
        l.lab(ui, 20.0, 348.0, if ru { "Предложения для .top: слово отличается от темы только регистром (клик по строке - отметить)" } else { "Suggested .top lines: the word differs from the topic only in case (click a line to toggle)" });
        let heads2: Vec<String> = if ru { ["Добавить", "Текст в реплике", "Тема"] } else { ["Add", "Text in reply", "Topic"] }.iter().map(|s| s.to_string()).collect();
        let rc2 = l.r(20.0, 362.0, 960.0, 110.0);
        let props = &r.props;
        let out = ui.scope_builder(egui::UiBuilder::new().max_rect(rc2), |ui| {
            grid(ui, egui::Id::new("hl_props"), Vec2::new(rc2.width(), rc2.height()), &heads2, &[90.0, 420.0, 450.0], props.len(), 24.0 * rh, 28.0 * rh, None, &|_| false,
                &mut |i, c| { let p = &props[i]; GCell::new(match c { 0 => if p.2 { "[x]".to_string() } else { "[ ]".to_string() }, 1 => p.0.clone(), _ => p.1.clone() }) },
                &mut |_ui, _i| {})
        }).inner;
        l.bevel(ui, rc2, false);
        l.lab(ui, 20.0, 488.0, &if ru { format!("Не тронуты (длиннее {INFO_LIMIT} символов): {}. Подозрительные скобки ссылок: {}", r.skipped.len(), r.susp.len()) } else { format!("Left as is (longer than {INFO_LIMIT} chars): {}. Suspicious link brackets: {}", r.skipped.len(), r.susp.len()) });
        let heads3: Vec<String> = if ru { ["Длина с ссылками / причина", "Реплика"] } else { ["Length with links / reason", "Reply"] }.iter().map(|s| s.to_string()).collect();
        let rc3 = l.r(20.0, 502.0, 960.0, 100.0);
        let sk: Vec<(String, String)> = r.skipped.iter().map(|(t, n)| (n.to_string(), t.clone())).chain(r.susp.iter().cloned()).collect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(rc3), |ui| {
            grid(ui, egui::Id::new("hl_skip"), Vec2::new(rc3.width(), rc3.height()), &heads3, &[220.0, 740.0], sk.len(), 24.0 * rh, 28.0 * rh, None, &|_| false,
                &mut |i, c| GCell::new(if c == 0 { sk[i].0.clone() } else { sk[i].1.clone() }),
                &mut |_ui, _i| {});
        });
        l.bevel(ui, rc3, false);
        if let Some(i) = out.click { if let Some(p) = r.props.get_mut(i) { p.2 = !p.2; } }
        let marked = r.props.iter().filter(|p| p.2).count();
        let can = r.top.is_some() && marked > 0 && self.active.is_some();
        if l.btn(ui, 20.0, 616.0, 300.0, 36.0, if ru { "Добавить отмеченные в .top" } else { "Add marked lines to .top" }, can) {
            let lines: Vec<(String, String)> = r.props.iter().filter(|p| p.2).map(|p| (p.0.clone(), p.1.clone())).collect();
            let path = r.top.clone().unwrap();
            r.note = match self.hl_write_top(&path, &lines) {
                Ok(n) => { r.props.retain(|p| !p.2); if ru { format!("Добавлено строк: {n}. Файл: {}", path.display()) } else { format!("Lines added: {n}. File: {}", path.display()) } }
                Err(e) => if ru { format!("Не удалось записать .top: {e}") } else { format!("Could not write .top: {e}") },
            };
        }
        if l.btn(ui, 330.0, 616.0, 120.0, 36.0, if ru { "Все" } else { "All" }, !r.props.is_empty()) { for p in r.props.iter_mut() { p.2 = true; } }
        if l.btn(ui, 460.0, 616.0, 120.0, 36.0, if ru { "Ничего" } else { "None" }, !r.props.is_empty()) { for p in r.props.iter_mut() { p.2 = false; } }
        if l.btn(ui, 600.0, 616.0, 230.0, 36.0, if ru { "Экспорт в TXT" } else { "Export to TXT" }, true) {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let path = exe_dir().join(format!("MFRCS_hyperlinks_{stamp}.txt"));
            let mut s = String::from("\u{feff}");
            s.push_str(&(if super::i18n::is_ru() { format!("MFR Construction Set: отчет о гиперссылках, {}\r\n{}\r\n\r\n", fmt_date(std::time::SystemTime::now()), sum) } else { format!("MFR Construction Set: hyperlink report, {}\r\n{}\r\n\r\n", fmt_date(std::time::SystemTime::now()), sum) }));
            for w in &r.rows {
                let src = match w.kind { LinkKind::Topic => (if super::i18n::is_ru() { "тема" } else { "topic" }), LinkKind::Top => ".top", LinkKind::Case => (if super::i18n::is_ru() { "регистр, нужна строка .top" } else { "case, a .top line is needed" }) };
                s.push_str(&format!("{}\t{}\t{}\t{}\t{}\r\n", w.topic, w.reply.replace(['\r', '\n'], " "), w.surface, w.target, src));
            }
            if !r.susp.is_empty() {
                s.push_str(if super::i18n::is_ru() { "\r\nПодозрительные скобки ссылок (причина\tреплика):\r\n" } else { "\r\nSuspicious link brackets (reason\treply):\r\n" });
                for (why, t) in &r.susp { s.push_str(&format!("{}\t{}\r\n", why, t)); }
            }
            if !r.props.is_empty() {
                s.push_str((if super::i18n::is_ru() { "\r\nПредложения для .top (слово\tтема):\r\n" } else { "\r\nSuggestions for .top (word\ttopic):\r\n" }));
                for p in &r.props { s.push_str(&format!("{}\t{}\r\n", p.0, p.1)); }
            }
            r.note = match std::fs::write(&path, s) { Ok(_) => if ru { format!("Отчет сохранен: {}", path.display()) } else { format!("Report saved: {}", path.display()) }, Err(e) => if ru { format!("Не удалось сохранить отчет: {e}") } else { format!("Could not save the report: {e}") } };
        }
        if l.btn(ui, 850.0, 616.0, 130.0, 36.0, if ru { "Закрыть" } else { "Close" }, true) { return true; }
        l.at(ui, 20.0, 660.0, 960.0, 30.0, |ui, _| { ui.add(egui::Label::new(egui::RichText::new(&r.note).weak().small()).wrap()); });
        false
    }
}

#[cfg(test)]
mod susp_tests {
    use super::link_suspicion;
    #[test]
    fn keeps_the_pronoun_out_of_the_tower_topic() {
        use super::{HlIndex, LinkStyle};
        for style in [LinkStyle::Braces, LinkStyle::At] {
            let mut index = HlIndex {
                style, by_first: Default::default(), top_exact: Default::default(),
                skipped: Default::default(), susp: Default::default(), top_path: None,
                top_count: 1, topic_count: 2,
            };
            index.add("Вас", "Вас", false);
            index.add("вас", "Вас", true);
            index.top_exact.insert("вас".into(), "Вас".into());
            index.add("Вас ждут", "Вас ждут", false);
            index.finish();
            let (open, close) = style.pair();
            let (text, matches) = index.apply("Я жду вас. Башня Вас. Вас ждут. {вас}");
            assert_eq!(text, format!("Я жду вас. Башня {open}Вас{close}. {open}Вас ждут{close}. {{вас}}"));
            assert_eq!(matches.len(), 2);
        }
    }

    #[test]
    fn braces_are_kept_only_when_the_plugin_uses_them_more_often() {
        use super::{link_style, LinkStyle};
        assert_eq!(link_style(0, 0, false), LinkStyle::At);
        assert_eq!(link_style(3, 3, false), LinkStyle::At);
        assert_eq!(link_style(1, 4, false), LinkStyle::At);
        assert_eq!(link_style(4, 1, false), LinkStyle::Braces);
    }

    #[test]
    fn master_files_get_at_links_even_when_braces_prevail() {
        use super::{link_style, LinkStyle};
        assert_eq!(link_style(0, 0, true), LinkStyle::At);
        assert_eq!(link_style(3, 3, true), LinkStyle::At);
        assert_eq!(link_style(4, 1, true), LinkStyle::At);
        assert_eq!(link_style(4000, 0, true), LinkStyle::At);
    }

    fn t(s: &str) -> Option<String> { link_suspicion(&s.chars().collect::<Vec<_>>()) }
    #[test]
    fn brackets() {
        assert!(t("обычный текст {тема} и @другая# ссылка").is_none());
        assert!(t("потерянная { скобка").is_some());
        assert!(t("потерянная @ собака").is_some());
        assert!(t("лишняя } скобка").is_some());
        assert!(t("вложенные {а {б} в}").is_some());
        assert!(t(&format!("{{{}}}", "а".repeat(80))).is_some());
        assert!(t("решётка # одна").is_none());
    }
}
