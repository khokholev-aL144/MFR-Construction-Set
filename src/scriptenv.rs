//! окружение компилятора скриптов: глобальные переменные, id объектов и переменные их скриптов из загруженных плагинов
use crate::core::PluginFile;
use crate::mwscript::{self, Env};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::HashMap;

fn gs(v: &Value, p: &str) -> String { v.pointer(p).and_then(|x| x.as_str()).unwrap_or("").to_string() }

pub fn b64_encode(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut o = String::with_capacity(b.len() / 3 * 4 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        o.push(T[(n >> 18) as usize & 63] as char);
        o.push(T[(n >> 12) as usize & 63] as char);
        o.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        o.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    o
}

/// что компилятору нужно знать о загруженных плагинах: глобальные переменные, регистр id объектов, переменные скриптов
pub struct ScriptEnv<'a> {
    pub files: &'a [PluginFile],
    pub win: &'a HashMap<(String, String), (usize, usize)>,
    pub svars: RefCell<HashMap<String, HashMap<String, (char, u16)>>>,
}
const OBJ_TAGS: [&str; 17] = ["ACTI", "ALCH", "APPA", "ARMO", "BOOK", "CLOT", "CONT", "CREA", "DOOR", "INGR", "LIGH", "LOCK", "MISC", "NPC_", "PROB", "REPA", "WEAP"];
impl<'a> ScriptEnv<'a> {
    fn find(&self, obj: &str) -> Option<(usize, usize)> {
        let k = obj.to_lowercase();
        OBJ_TAGS.iter().find_map(|t| self.win.get(&(t.to_string(), k.clone())).copied())
    }
}
impl<'a> Env for ScriptEnv<'a> {
    fn global(&self, n: &str) -> Option<String> {
        let &(f, r) = self.win.get(&("GLOB".to_string(), n.to_lowercase()))?;
        Some(self.files[f].recs[r].id.trim_end_matches('\0').to_string())
    }
    fn canon(&self, o: &str) -> Option<String> {
        // как TES CS: имяГлобальногоСкрипта.переменная, если объекта с таким ID нет
        let (f, r) = self.find(o).or_else(|| self.win.get(&("SCPT".to_string(), o.to_lowercase())).copied())?;
        Some(self.files[f].recs[r].id.clone())
    }
    fn journal(&self, n: &str) -> Option<String> {
        let &(f, r) = self.win.get(&("DIAL".to_string(), n.to_string()))?;
        let v = self.files[f].record_json(r).ok()?;
        let t = v.pointer("/dialogue_type").map(|x| x.to_string().to_lowercase()).unwrap_or_default();
        if !t.contains("journal") && t != "4" { return None; }
        Some(self.files[f].recs[r].id.clone())
    }
    fn is_unknown(&self, n: &str) -> bool { let k = n.to_lowercase(); !self.win.keys().any(|(_, id)| *id == k) }
    fn is_script(&self, o: &str) -> bool { self.find(o).is_none() && self.win.contains_key(&("SCPT".to_string(), o.to_lowercase())) }
    fn remote(&self, o: &str, var: &str) -> Option<(char, u16)> {
        let sc = match self.find(o) {
            Some((f, r)) => gs(&self.files[f].record_json(r).ok()?, "/script").to_lowercase(),
            None => { let k = o.to_lowercase(); self.win.get(&("SCPT".to_string(), k.clone()))?; k }
        };
        if sc.is_empty() { return None; }
        if !self.svars.borrow().contains_key(&sc) {
            let &(sf, sr) = self.win.get(&("SCPT".to_string(), sc.clone()))?;
            let text = gs(&self.files[sf].record_json(sr).ok()?, "/text");
            self.svars.borrow_mut().insert(sc.clone(), mwscript::declared_vars(&text));
        }
        self.svars.borrow().get(&sc)?.get(&var.to_lowercase()).copied()
    }
}

/// записать результат компиляции в json записи Script (формат mfrjson: base64 с 4-байтной длиной впереди)
pub fn script_value(c: &mwscript::Compiled, text: &str, mut v: Value) -> Value {
    let b64 = |b: &[u8]| { let mut x = (b.len() as u32).to_le_bytes().to_vec(); x.extend(b); b64_encode(&x) };
    v["header"] = serde_json::json!({ "num_shorts": c.shorts, "num_longs": c.longs, "num_floats": c.floats, "bytecode_length": c.code.len(), "variables_length": c.vars.len() });
    v["variables"] = Value::String(b64(&c.vars));
    v["bytecode"] = Value::String(b64(&c.code));
    v["text"] = Value::String(text.replace("\r\n", "\n").replace('\n', "\r\n"));
    v
}
