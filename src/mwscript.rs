//! MWScript compiler: produces the same SCDT/SCVR bytes as the original TES CS.
//! No GUI dependencies; the output was checked byte-for-byte against the scripts of the original masters.

use crate::mwscript_data::{AG, EFFECTS, NAMES, NUMF, OPS, SIG};
use std::collections::HashMap;
use std::sync::OnceLock;

type R<T> = Result<T, String>;

/// What the compiler needs to know about the loaded plugins.
pub trait Env {
    /// Canonical id of a global variable (None = no such global).
    fn global(&self, name: &str) -> Option<String>;
    /// Type char (s/l/f) and 1-based index of a variable of the script attached to object `obj`.
    fn remote(&self, obj: &str, var: &str) -> Option<(char, u16)>;
    /// Canonical spelling of an object id.
    fn canon(&self, obj: &str) -> Option<String>;
    /// true, если `obj` не объект, а глобальный скрипт (обращение к его переменной кодируется как 'm')
    fn is_script(&self, _obj: &str) -> bool { false }
    /// каноническое имя квеста журнала (DIAL) с таким ID
    fn journal(&self, _name: &str) -> Option<String> { None }
    /// true, если такого ID нет ни среди записей, ни среди переменных (для 'V' как у оригинального CS)
    fn is_unknown(&self, _name: &str) -> bool { false }
}

#[derive(Debug, Clone)]
pub struct CompileError {
    pub line: usize, // 1-based, 0 = no line
    pub msg: String,
}

#[derive(Debug, Clone, Default)]
pub struct Compiled {
    pub code: Vec<u8>,
    pub vars: Vec<u8>,
    pub shorts: u32,
    pub longs: u32,
    pub floats: u32,
    pub warnings: Vec<(usize, String)>,
}

thread_local! {
    // кодировка плагина, в который пойдёт скрипт; без него — 1251, как у русского TES CS
    static ENCODING: std::cell::Cell<&'static encoding_rs::Encoding> = std::cell::Cell::new(encoding_rs::WINDOWS_1251);
}

pub fn enc(s: &str) -> Vec<u8> {
    let encoding = ENCODING.with(|e| e.get());
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii() {
            out.push(c as u8);
        } else {
            let mut b = [0u8; 4];
            let (r, _, err) = encoding.encode(c.encode_utf8(&mut b));
            if err { out.push(b'?') } else { out.extend_from_slice(&r) }
        }
    }
    out
}

fn s8(t: &str) -> R<Vec<u8>> {
    let b = enc(t);
    if b.len() > 255 {
        return Err("string too long".into());
    }
    let pad = false;
    let mut o = vec![(b.len() + pad as usize) as u8];
    o.extend(b);
    if pad { o.push(0); }
    Ok(o)
}

/// ID записи в выражении, у ref-> и удаленной переменной: как TES CS, ID короче 4 байт пишется с завершающим нулем
/// ("aoz"->ForceGreeting, GetPCCell "Vos", GetDistance "aoz": 04 aoz\0). Строковые аргументы команд (PositionCell "Vos") - без нуля.
fn s8id(t: &str) -> R<Vec<u8>> {
    let mut o = s8(t)?;
    if o.len() < 5 && o.last() != Some(&0) { o[0] += 1; o.push(0); }
    Ok(o)
}

fn unq(t: &str) -> String {
    let t = t.trim();
    if t.len() >= 2 && t.starts_with('"') && t.ends_with('"') {
        t[1..t.len() - 1].to_string()
    } else {
        t.to_string()
    }
}

fn isnum(t: &str) -> bool {
    let b: Vec<char> = t.chars().collect();
    let mut i = 0;
    if i < b.len() && (b[i] == '-' || b[i] == '+') {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i > d0 {
        if i < b.len() && b[i] == '.' {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        }
    } else if i < b.len() && b[i] == '.' {
        i += 1;
        let d1 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == d1 {
            return false;
        }
    } else {
        return false;
    }
    if i < b.len() && (b[i] == 'e' || b[i] == 'E') {
        i += 1;
        if i < b.len() && (b[i] == '-' || b[i] == '+') {
            i += 1;
        }
        let d2 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == d2 {
            return false;
        }
    }
    i == b.len()
}

fn pf(t: &str) -> R<f64> {
    t.trim().parse::<f64>().map_err(|_| format!("number expected: {}", t))
}
fn pi(t: &str) -> R<i64> {
    Ok(pf(t)?.trunc() as i64)
}
fn f32b(t: &str) -> R<[u8; 4]> {
    let t = t.trim();
    if !isnum(t) {
        return Err(format!("number expected: {}", t));
    }
    Ok((pf(t)? as f32).to_le_bytes())
}

fn is_w(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn strip_comment(l: &str) -> String {
    let mut inq = false;
    let mut out = String::new();
    for c in l.chars() {
        if c == '"' {
            inq = !inq;
        }
        if c == ';' && !inq {
            break;
        }
        out.push(c);
    }
    out
}

fn tokenize_args(s: &str) -> Vec<String> {
    let c: Vec<char> = s.chars().collect();
    let n = c.len();
    let mut out = Vec::new();
    let mut i = 0;
    while i < n {
        let ch = c[i];
        if ch == ' ' || ch == '\t' || ch == ',' {
            i += 1;
            continue;
        }
        if ch == '"' {
            let j = (i + 1..n).find(|&k| c[k] == '"').unwrap_or(n);
            // "объект".переменная - один аргумент
            let mut e = (j + 1).min(n);
            if e < n && c[e] == '.' { while e < n && !(c[e] == ' ' || c[e] == '\t' || c[e] == ',') { e += 1; } }
            out.push(c[i..e].iter().collect());
            i = e.max(j + 1);
            continue;
        }
        if ch == '(' {
            let mut d = 0;
            let mut j = i;
            while j < n {
                if c[j] == '(' {
                    d += 1
                } else if c[j] == ')' {
                    d -= 1;
                    if d == 0 {
                        break;
                    }
                }
                j += 1;
            }
            out.push(c[i..(j + 1).min(n)].iter().collect());
            i = j + 1;
            continue;
        }
        let mut j = i;
        while j < n && !matches!(c[j], ' ' | '\t' | ',' | '"') {
            j += 1;
        }
        out.push(c[i..j].iter().collect());
        i = j;
    }
    out
}

// ---------------- tables ----------------
fn ops() -> &'static HashMap<&'static str, u16> {
    static M: OnceLock<HashMap<&'static str, u16>> = OnceLock::new();
    M.get_or_init(|| OPS.iter().cloned().collect())
}
fn names() -> &'static HashMap<u16, &'static str> {
    static M: OnceLock<HashMap<u16, &'static str>> = OnceLock::new();
    M.get_or_init(|| NAMES.iter().cloned().collect())
}
fn sigs() -> &'static HashMap<&'static str, &'static str> {
    static M: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    M.get_or_init(|| SIG.iter().cloned().collect())
}

/// слово - имя функции скриптов, а не ключевое слово языка
pub fn is_function(name: &str) -> bool {
    let n = name.to_lowercase();
    ops().contains_key(n.as_str())
        && !matches!(n.as_str(), "begin" | "end" | "short" | "long" | "float" | "set" | "to" | "if" | "else" | "elseif" | "endif" | "while" | "endwhile" | "return" | "->")
}

/// в аргументе `i` функции `name` (в нижнем регистре) стоит имя, а не число
pub fn text_arg(name: &str, i: usize) -> bool {
    if expr_tag(name).is_some() {
        return i == 0;
    }
    if matches!(name, "aifollow" | "aiescort") {
        return i == 0;
    }
    match prof(name) {
        Some(p) => matches!(p.get(i), Some(P::S | P::SO | P::T | P::A)),
        None => sigs().get(name).and_then(|s| s.replace('/', "").chars().nth(i)).is_some_and(|c| matches!(c, 'c' | 'S')),
    }
}

/// Tag/kind of an expression-form function with a typed argument.
fn expr_tag(name: &str) -> Option<&'static str> {
    Some(match name {
        "getdistance" | "getdetected" | "getlineofsight" | "gettarget" => "r",
        "getdeadcount" | "getitemcount" | "getspell" | "getspelleffects" | "hasitemequipped" | "hassoulgem" | "hitonme" => "o",
        "getjournalindex" => "d",
        "getpccell" => "c",
        "getpcrank" | "pcexpelled" => "t",
        "getsoundplaying" => "b",
        "getrace" => "a",
        "scriptrunning" => "m",
        "getpos" | "getangle" | "getstartingangle" | "getstartingpos" => "AX",
        "random" => "SH",
        "geteffect" => "EF",
        "getarmortype" => "SH1",
        "getsquareroot" => "V",
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum P {
    S,
    SO,
    I,
    I4,
    F,
    B,
    FZ,
    IZ,
    A,
    T,
    J,
    Aiw,
    Aif,
    Ait,
    Pg,
    Lg,
}

fn prof(ln: &str) -> Option<Vec<P>> {
    use P::*;
    Some(match ln {
        "removesoulgem" => vec![S],
        "fadeto" => vec![I4, F],
        "playbink" => vec![S, B],
        "modpcfacrep" => vec![F, SO],
        "pcraiserank" | "pcjoinfaction" | "pclowerrank" | "pcclearexpelled" | "pcexpell" => vec![SO],
        "modregion" => {
            let mut v = vec![S];
            v.extend(std::iter::repeat(B).take(10));
            v
        }
        "placeatme" | "placeatpc" => vec![S, IZ, FZ, IZ],
        "additem" | "removeitem" | "drop" => vec![S, IZ],
        "removefromlevitem" | "addtolevitem" | "removefromlevcreature" | "addtolevcreature" => vec![S, S, F],
        "position" => vec![F, F, F, FZ],
        "positioncell" => vec![F, F, F, F, S],
        "aiwander" => vec![Aiw],
        "aifollow" | "aiescort" => vec![Aif],
        "aitravel" => vec![Ait],
        "playgroup" => vec![Pg],
        "loopgroup" => vec![Lg],
        "journal" => vec![S, I, J],
        "say" => vec![S, T],
        "rotate" | "rotateworld" | "move" | "moveworld" | "setangle" | "setpos" => vec![A, F],
        _ => return None,
    })
}

// ---------------- lexer ----------------
#[derive(Clone, PartialEq, Debug)]
enum T {
    Q(String, Option<String>),
    Num(String),
    Id(String),
    Arrow,
    Op(String),
}
type Tok = (T, bool);

fn is_op(t: &T, o: &str) -> bool {
    matches!(t, T::Op(x) if x == o)
}

fn scan(s: &str) -> R<Vec<Tok>> {
    let c: Vec<char> = s.trim_end().chars().collect();
    let n = c.len();
    let mut pos = 0;
    let mut out = Vec::new();
    while pos < n {
        let st = pos;
        while pos < n && c[pos].is_whitespace() {
            pos += 1;
        }
        let sp = pos > st;
        if pos >= n {
            return Err(format!("Syntax error near: {}", c[st..].iter().take(10).collect::<String>()));
        }
        let ch = c[pos];
        let t;
        if ch == '"' {
            let j = (pos + 1..n).find(|&k| c[k] == '"');
            let Some(j) = j else {
                return Err(format!("Syntax error near: {}", c[pos..].iter().take(10).collect::<String>()));
            };
            let q: String = c[pos..=j].iter().collect();
            pos = j + 1;
            let mut dot = None;
            if pos + 1 < n && c[pos] == '.' && (c[pos + 1].is_ascii_alphabetic() || c[pos + 1] == '_') {
                let mut k = pos + 1;
                while k < n && is_w(c[k]) {
                    k += 1;
                }
                dot = Some(c[pos..k].iter().collect());
                pos = k;
            }
            t = T::Q(q, dot);
        } else if ch.is_ascii_digit() || (ch == '.' && pos + 1 < n && c[pos + 1].is_ascii_digit()) {
            let mut k = pos;
            if ch == '.' {
                k += 1;
                while k < n && c[k].is_ascii_digit() {
                    k += 1;
                }
            } else {
                while k < n && c[k].is_ascii_digit() {
                    k += 1;
                }
                if k < n && c[k] == '.' {
                    k += 1;
                    while k < n && c[k].is_ascii_digit() {
                        k += 1;
                    }
                }
            }
            if k < n && (c[k] == 'e' || c[k] == 'E') {
                let mut m = k + 1;
                if m < n && (c[m] == '-' || c[m] == '+') {
                    m += 1;
                }
                let d = m;
                while m < n && c[m].is_ascii_digit() {
                    m += 1;
                }
                if m > d {
                    k = m;
                }
            }
            t = T::Num(c[pos..k].iter().collect());
            pos = k;
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let mut k = pos;
            while k < n && is_w(c[k]) {
                k += 1;
            }
            if k + 1 < n && c[k] == '.' && (c[k + 1].is_ascii_alphabetic() || c[k + 1] == '_') {
                k += 1;
                while k < n && is_w(c[k]) {
                    k += 1;
                }
            }
            // как TES CS: ID с дефисом без кавычек (nix-hound_comp_pet3->...) - одно имя, если за ним идет ->
            {
                let mut e = k;
                while e + 1 < n && c[e] == '-' && is_w(c[e + 1]) {
                    e += 1;
                    while e < n && is_w(c[e]) {
                        e += 1;
                    }
                }
                if e > k {
                    let mut m = e;
                    while m < n && (c[m] == ' ' || c[m] == '\t') {
                        m += 1;
                    }
                    if m + 1 < n && c[m] == '-' && c[m + 1] == '>' {
                        k = e;
                    }
                }
            }
            t = T::Id(c[pos..k].iter().collect());
            pos = k;
        } else if ch == '-' && pos + 1 < n && c[pos + 1] == '>' {
            t = T::Arrow;
            pos += 2;
        } else {
            let two: String = c[pos..(pos + 2).min(n)].iter().collect();
            if matches!(two.as_str(), "==" | "!=" | "<=" | ">=") {
                t = T::Op(two);
                pos += 2;
            } else if "<>=+-*/(),".contains(ch) {
                t = T::Op(ch.to_string());
                pos += 1;
            } else {
                return Err(format!("Syntax error near: {}", c[pos..].iter().take(10).collect::<String>()));
            }
        }
        out.push((t, sp));
    }
    Ok(out)
}

fn extract_ref(toks: Vec<Tok>) -> R<(Option<String>, Vec<Tok>)> {
    if let Some(i) = toks.iter().position(|(t, _)| *t == T::Arrow) {
        if i == 0 {
            return Err("Syntax error near: ->".into());
        }
        let r = match &toks[i - 1].0 {
            T::Q(q, _) => Some(unq(q)),
            T::Id(s) => Some(s.clone()),
            _ => None,
        };
        let mut v = toks[..i - 1].to_vec();
        v.extend_from_slice(&toks[i + 1..]);
        return Ok((r, v));
    }
    Ok((None, toks))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum K {
    Num,
    Var,
    Fn,
    Op,
}

enum Out {
    T(Vec<u8>, K),
    C(Vec<u8>, bool, bool),
}

fn prec(o: &str) -> Option<u8> {
    match o {
        "+" | "-" => Some(1),
        "*" | "/" => Some(2),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum IK {
    End,
    Return,
    EndIf,
    EndWhile,
    If,
    ElseIf,
    While,
    Else,
    Set,
    Call,
}
struct Item {
    kind: IK,
    b: Vec<u8>,
    so: usize,
    line: usize,
}

pub struct Comp<'a> {
    env: &'a dyn Env,
    vars: HashMap<String, (char, u16)>,
    order: [Vec<String>; 3],
    lines: Vec<String>,
    warn: std::cell::RefCell<Vec<(usize, String)>>,
    cur: usize,
}

const CMP: [&str; 7] = ["==", "!=", "<=", ">=", "<", ">", "="];

fn decl_kw(l: &str) -> Option<(usize, String)> {
    let low = l.to_lowercase();
    let w: String = low.chars().take_while(|c| !c.is_whitespace()).collect();
    let idx = match w.as_str() {
        "short" => 0,
        "long" => 1,
        "float" => 2,
        _ => return None,
    };
    let rest: String = l.chars().skip(w.chars().count()).collect();
    if !rest.starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    // как TES CS: имя обрывается на ` (MockChangeScript: short fir`stdream объявляет fir)
    let name: String = rest.trim_start().chars().take_while(|c| !c.is_whitespace() && *c != '`').collect();
    if name.is_empty() {
        return None;
    }
    Some((idx, name))
}

fn starts_kw(low: &str, kws: &[&str]) -> bool {
    kws.iter().any(|k| {
        low.starts_with(k) && low[k.len()..].chars().next().map_or(true, |c| !is_w(c))
    })
}

fn word_at_start(s: &str) -> String {
    s.chars().take_while(|&c| is_w(c)).collect()
}

/// Variables declared by a script text (type char, 1-based index within its type).
pub fn declared_vars(text: &str) -> HashMap<String, (char, u16)> {
    struct N;
    impl Env for N {
        fn global(&self, _: &str) -> Option<String> { None }
        fn remote(&self, _: &str, _: &str) -> Option<(char, u16)> { None }
        fn canon(&self, _: &str) -> Option<String> { None }
    }
    let c = Comp::new(text, &N);
    let mut c = c;
    c.declare();
    c.vars
}

impl<'a> Comp<'a> {
    pub fn new(text: &str, env: &'a dyn Env) -> Self {
        Comp {
            env,
            vars: HashMap::new(),
            order: [vec![], vec![], vec![]],
            lines: text.replace('\r', "").split('\n').map(|l| strip_comment(l).trim().to_string()).collect(),
            warn: Default::default(),
            cur: 0,
        }
    }
    fn declare(&mut self) {
        for l in self.lines.clone() {
            if let Some((t, n)) = decl_kw(&l) {
                if self.vars.contains_key(&n.to_lowercase()) {
                    continue;
                }
                self.order[t].push(n.clone());
                self.vars.insert(n.to_lowercase(), (['s', 'l', 'f'][t], self.order[t].len() as u16));
            }
        }
    }
    fn varref(&self, name: &str) -> Option<Vec<u8>> {
        self.vars.get(&name.to_lowercase()).map(|&(t, i)| {
            let mut v = vec![t as u8];
            v.extend(i.to_le_bytes());
            v
        })
    }
    fn glob(&self, name: &str) -> R<Vec<u8>> {
        let Some(mut n) = self.env.global(name) else {
            return Err(format!("Unknown identifier: {}", name));
        };
        if n.to_lowercase() == "day" {
            n = "Day\0".into();
        }
        let mut v = vec![b'G'];
        v.extend(s8id(&n)?);
        Ok(v)
    }
    fn canon(&self, r: &str) -> String {
        self.env.canon(r).filter(|s| !s.is_empty()).unwrap_or_else(|| r.to_string())
    }
    fn remote(&self, r: &str, var: &str) -> R<Vec<u8>> {
        let Some((tag, idx)) = self.env.remote(r, var) else {
            return Err(format!("remote variable not found: {}.{}", r, var));
        };
        let mut v = vec![if self.env.is_script(r) { b'm' } else { b'r' }];
        v.extend(s8id(&self.canon(r))?);
        v.push(tag as u8);
        v.extend(idx.to_le_bytes());
        Ok(v)
    }
    fn skip_commas(toks: &[Tok], mut j: usize) -> (usize, bool) {
        let mut sep = false;
        while j < toks.len() && is_op(&toks[j].0, ",") {
            sep = true;
            j += 1;
        }
        (j, sep)
    }
    fn fn_arg(&self, toks: &[Tok], i: usize, kind: &str) -> R<(Vec<u8>, usize)> {
        let (j, sep) = Self::skip_commas(toks, i);
        match kind {
            "AX" => {
                if j >= toks.len() {
                    return Err("axis expected".into());
                }
                match &toks[j].0 {
                    T::Id(s) if matches!(s.to_lowercase().as_str(), "x" | "y" | "z") => Ok((s.to_uppercase().into_bytes(), j + 1)),
                    _ => Err("axis expected".into()),
                }
            }
            "SH" | "SH1" => {
                if j >= toks.len() {
                    return Err("number expected".into());
                }
                let T::Num(txt) = &toks[j].0 else { return Err("number expected".into()) };
                let mut v = (pi(txt)? as i16).to_le_bytes().to_vec();
                let tail: String = txt.chars().skip(1).collect();
                v.extend(enc(&tail));
                Ok((v, j + 1))
            }
            "EF" => {
                if j >= toks.len() {
                    return Err("effect expected".into());
                }
                let nm = match &toks[j].0 {
                    T::Id(s) => s.to_lowercase(),
                    T::Q(s, _) => s.to_lowercase(),
                    T::Num(s) => s.to_lowercase(),
                    _ => String::new(),
                };
                match EFFECTS.iter().position(|e| *e == nm) {
                    Some(p) => Ok((vec![p as u8], j + 1)),
                    None => Err(format!("unknown effect {}", nm)),
                }
            }
            _ => {
                if j >= toks.len() {
                    return Err("missing argument".into());
                }
                let name = match &toks[j].0 {
                    T::Q(q, _) => unq(q),
                    T::Id(s) | T::Num(s) => s.clone(),
                    _ => return Err("bad argument".into()),
                };
                let mut v = if sep { b", ".to_vec() } else { b" ".to_vec() };
                v.extend(kind.bytes());
                v.extend(s8id(&name)?);
                Ok((v, j + 1))
            }
        }
    }
    fn atom(&self, toks: &[Tok], i: usize) -> R<(Vec<u8>, usize, K)> {
        match &toks[i].0 {
            T::Num(n) => Ok((enc(n), i + 1, K::Num)),
            T::Q(q, d) => match d {
                Some(d) => Ok((self.remote(&unq(q), &d[1..])?, i + 1, K::Var)),
                // глобальная переменная в кавычках (al_bookObl_DaedraAdd: if ( "al_DagothUrDead" >= 50 )) - как в CS
                None => match self.env.global(&unq(q)) {
                    Some(_) => Ok((self.glob(&unq(q))?, i + 1, K::Var)),
                    None => Err("unexpected string".into()),
                },
            },
            T::Id(name) => {
                if let Some((a, b)) = name.split_once('.') {
                    return Ok((self.remote(a, b)?, i + 1, K::Var));
                }
                if let Some(v) = self.varref(name) {
                    return Ok((v, i + 1, K::Var));
                }
                let ln = name.to_lowercase();
                if let Some(&op) = ops().get(ln.as_str()) {
                    if !matches!(ln.as_str(), "set" | "if" | "else" | "elseif" | "endif" | "while" | "endwhile" | "begin" | "end" | "short" | "long" | "float" | "return") {
                        let kind = names().get(&op).and_then(|n| expr_tag(&n.to_lowercase()));
                        let mut b = vec![b'X'];
                        b.extend(op.to_le_bytes());
                        if kind == Some("V") {
                            let (j, sep) = Self::skip_commas(toks, i + 1);
                            if j >= toks.len() {
                                return Err("missing argument".into());
                            }
                            let (ab, j2, k) = self.atom(toks, j)?;
                            b.extend(if sep { b", ".to_vec() } else { b" ".to_vec() });
                            b.extend(ab);
                            return Ok((b, j2, k));
                        }
                        if let Some(kind) = kind {
                            let (a, j) = self.fn_arg(toks, i + 1, kind)?;
                            b.extend(&a);
                            let k = if (kind == "SH" || kind == "SH1") && a.len() > 2 { K::Num } else { K::Fn };
                            return Ok((b, j, k));
                        }
                        return Ok((b, i + 1, K::Fn));
                    }
                }
                match self.glob(name) {
                    Ok(g) => Ok((g, i + 1, K::Var)),
                    Err(e) => {
                        // как оригинальный CS: ID квеста журнала без GetJournalIndex пишется как 'd' + имя (wereDreamScript2: if ( BM_BearHunt1 == 0 ))
                        if let Some(j) = self.env.journal(name) {
                            self.warn.borrow_mut().push((self.cur, format!("journal ID used as a value without GetJournalIndex: {}", name)));
                            let mut b = vec![b'd'];
                            b.extend(s8id(&j)?);
                            return Ok((b, i + 1, K::Var));
                        }
                        // необъявленная переменная: оригинальный CS пишет 'V' 01 00 (MockChangeScript: firstdream), в игре это не работает
                        if self.env.is_unknown(name) {
                            self.warn.borrow_mut().push((self.cur, format!("undeclared variable is compiled by the original CS as an invalid reference: {}", name)));
                            return Ok((vec![b'V', 1, 0], i + 1, K::Var));
                        }
                        Err(e)
                    }
                }
            }
            _ => Err("operand expected".into()),
        }
    }
    fn strip_parens(toks: &[Tok]) -> &[Tok] {
        let mut toks = toks;
        while toks.len() >= 2 && is_op(&toks[0].0, "(") && is_op(&toks[toks.len() - 1].0, ")") {
            let mut d = 0;
            let mut ok = true;
            for (k, (t, _)) in toks.iter().enumerate() {
                if is_op(t, "(") {
                    d += 1;
                } else if is_op(t, ")") {
                    d -= 1;
                    if d == 0 && k < toks.len() - 1 {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok {
                break;
            }
            toks = &toks[1..toks.len() - 1];
        }
        toks
    }
    /// RPN builder shared by set (cmp=false) and if/while (cmp=true).
    fn build(&self, toks: &[Tok], cmp: bool) -> R<Vec<Out>> {
        let mut out: Vec<Out> = vec![];
        let mut ops: Vec<String> = vec![];
        #[derive(PartialEq, Clone, Copy)]
        enum Pv {
            Start,
            Lp,
            Op,
            Operand,
        }
        let mut prev = Pv::Start;
        let mut i = 0;
        fn popto(ops: &mut Vec<String>, out: &mut Vec<Out>, p: u8) {
            while let Some(top) = ops.last() {
                if top == "(" || prec(top).unwrap() < p {
                    break;
                }
                out.push(Out::T(ops.pop().unwrap().into_bytes(), K::Op));
            }
        }
        while i < toks.len() {
            let (t, sp) = (&toks[i].0, toks[i].1);
            if is_op(t, "(") {
                ops.push("(".into());
                prev = Pv::Lp;
                i += 1;
                continue;
            }
            if is_op(t, ")") {
                while ops.last().map_or(false, |o| o != "(") {
                    out.push(Out::T(ops.pop().unwrap().into_bytes(), K::Op));
                }
                if ops.is_empty() {
                    return Err("unbalanced )".into());
                }
                ops.pop();
                prev = Pv::Operand;
                i += 1;
                continue;
            }
            if let T::Op(o) = t {
                // "> = 9" с пробелом: оригинальный CS переписывает выражение как есть (al_npc_day_night)
                if cmp && o == "=" && prev == Pv::Op {
                    if let Some(Out::C(b, _, ws2)) = out.last_mut() {
                        if !b.ends_with(b"=") || b.len() == 1 {
                            b.extend(b" =");
                            *ws2 = toks.get(i + 1).map_or(false, |x| x.1);
                            i += 1;
                            continue;
                        }
                    }
                }
                if cmp && CMP.contains(&o.as_str()) && prev == Pv::Operand {
                    let nx = toks.get(i + 1);
                    let mut ws2 = nx.map_or(false, |x| x.1);
                    if let Some((T::Num(n), _)) = nx {
                        if n.starts_with('.') {
                            ws2 = false;
                        }
                    }
                    if let Some((T::Op(m), _)) = nx {
                        if m == "-" {
                            ws2 = true;
                        }
                    }
                    out.push(Out::C(o.clone().into_bytes(), sp, ws2));
                    prev = Pv::Op;
                    i += 1;
                    continue;
                }
                if let Some(p) = prec(o) {
                    if matches!(prev, Pv::Start | Pv::Lp | Pv::Op) {
                        if o == "-" {
                            let nt = toks.get(i + 1).map(|x| &x.0);
                            let after_cmp = matches!(out.last(), Some(Out::C(..)));
                            let neg_ok = if cmp { prev == Pv::Op && (after_cmp || true) } else { prev == Pv::Op };
                            let _ = after_cmp;
                            if neg_ok {
                                if let Some(T::Num(n)) = nt {
                                    let mut b = b"-".to_vec();
                                    b.extend(enc(n));
                                    out.push(Out::T(b, K::Num));
                                    i += 2;
                                    prev = Pv::Operand;
                                    continue;
                                }
                            }
                            out.push(Out::T(b"-1".to_vec(), K::Num));
                            ops.push("*".into());
                            prev = Pv::Op;
                            i += 1;
                            continue;
                        }
                        return Err("unexpected operator".into());
                    }
                    popto(&mut ops, &mut out, p);
                    ops.push(o.clone());
                    prev = Pv::Op;
                    i += 1;
                    continue;
                }
                if o == "," {
                    i += 1;
                    continue;
                }
            }
            if prev == Pv::Operand {
                return Err("operator expected".into());
            }
            let (b, j, k) = self.atom(toks, i)?;
            out.push(Out::T(b, k));
            prev = Pv::Operand;
            i = j;
        }
        while let Some(o) = ops.pop() {
            if o == "(" {
                return Err("unbalanced (".into());
            }
            out.push(Out::T(o.into_bytes(), K::Op));
        }
        Ok(out)
    }
    fn cond(&self, s: &str) -> R<(Option<String>, Vec<u8>)> {
        let toks = scan(s)?;
        let (r, toks) = extract_ref(toks)?;
        let toks = Self::strip_parens(&toks);
        let out = self.build(toks, true)?;
        let mut res: Vec<u8> = vec![];
        let mut pc2 = false;
        for it in &out {
            match it {
                Out::T(b, _) => {
                    if !pc2 {
                        res.push(b' ');
                    }
                    res.extend(b);
                    pc2 = false;
                }
                Out::C(b, sp, ws2) => {
                    if *sp {
                        res.push(b' ');
                    }
                    res.extend(b);
                    pc2 = !*ws2;
                }
            }
        }
        if let Some(Out::T(_, k)) = out.last() {
            if !matches!(k, K::Num | K::Op) {
                res.push(0);
            }
        }
        Ok((r, res))
    }
    fn rpn(&self, s: &str) -> R<(Option<String>, Vec<u8>)> {
        let toks = scan(s)?;
        let (r, toks) = extract_ref(toks)?;
        let out = self.build(&toks, false)?;
        let mut res = vec![];
        for it in &out {
            if let Out::T(b, _) = it {
                res.push(b' ');
                res.extend(b);
            }
        }
        if let Some(Out::T(_, k)) = out.last() {
            if !matches!(k, K::Num | K::Op) {
                res.push(0);
            }
        }
        Ok((r, res))
    }
    fn prefix(&self, r: &str) -> R<Vec<u8>> {
        let mut v = vec![0x0c, 0x01];
        v.extend(s8id(&self.canon(r))?);
        Ok(v)
    }
    fn call(&mut self, name: &str, args: &str) -> R<Vec<u8>> {
        let ln = name.to_lowercase();
        let Some(&op) = ops().get(ln.as_str()) else {
            return Err(format!("Unknown function: {}", name));
        };
        let toks = tokenize_args(args);
        let mut b = op.to_le_bytes().to_vec();
        b.extend(self.args(&ln, &toks)?);
        Ok(b)
    }
    fn numslot(&mut self, tok: &str, f32k: bool) -> R<Vec<u8>> {
        let t = tok.trim();
        if isnum(t) {
            return if f32k { Ok((pf(t)? as f32).to_le_bytes().to_vec()) } else { Ok((pi(t)? as i16).to_le_bytes().to_vec()) };
        }
        if let Some(neg) = t.strip_prefix('-') {
            if self.varref(neg).is_some() {
                self.warn.borrow_mut().push((self.cur, format!("negative variable in a numeric argument is compiled as 0 by the original CS: {}", tok)));
                return Ok(vec![0u8; if f32k { 4 } else { 2 }]);
            }
        }
        if let Some(mut v) = self.varref(t) {
            if f32k {
                v.push(0);
            }
            return Ok(v);
        }
        // "объект".переменная в числовом аргументе: оригинальный CS отбрасывает объект и берёт локальную переменную
        // с тем же именем из этого скрипта (так скомпилирован Arena_Partner_R_Script: SetStrength "arena varnand".str -> s 7)
        let rem = if t.starts_with('"') { t[1..].find('"').and_then(|e| t[e + 2..].strip_prefix('.')).map(|v| v.to_string()) } else { t.rsplit_once('.').filter(|(a, b)| !a.is_empty() && !b.is_empty() && !isnum(t)).map(|(_, b)| b.to_string()) };
        if let Some(var) = rem {
            if let Some(mut v) = self.varref(var.trim()) {
                self.warn.borrow_mut().push((self.cur, format!("remote variable in a numeric argument is compiled by the original CS as the local variable {} of this script: {}", var.trim(), tok)));
                if f32k {
                    v.push(0);
                }
                return Ok(v);
            }
        }
        // строка в кавычках в числовом аргументе: оригинальный CS пишет 0 (так скомпилирован stone_door: PositionCell "aaanrtest" ...)
        if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
            self.warn.borrow_mut().push((self.cur, format!("string in a numeric argument is compiled as 0 by the original CS: {}", tok)));
            return Ok(vec![0u8; if f32k { 4 } else { 2 }]);
        }
        Err(format!("numeric argument expected: {}", tok))
    }
    fn args(&mut self, ln: &str, toks: &[String]) -> R<Vec<u8>> {
        let pr: Vec<P> = if let Some(p) = prof(ln) {
            p
        } else if NUMF.contains(&ln) {
            vec![P::F]
        } else if let Some(sg) = sigs().get(ln) {
            let mut v = vec![];
            for c in sg.replace('/', "").chars() {
                match c {
                    'c' | 'S' => v.push(P::S),
                    'l' => v.push(P::I),
                    'f' => v.push(P::F),
                    _ => {}
                }
            }
            v
        } else {
            vec![]
        };
        let mut out = vec![];
        for (k, p) in pr.iter().enumerate() {
            match p {
                P::J => {
                    out.extend([0xff, 0xff]);
                    continue;
                }
                P::SO => {
                    out.extend(if k < toks.len() { s8(&unq(&toks[k]))? } else { vec![0] });
                    continue;
                }
                P::B => {
                    out.push(if k < toks.len() { (pi(&toks[k])? & 255) as u8 } else { 0 });
                    continue;
                }
                P::FZ | P::IZ => {
                    let tk = toks.get(k).map(|s| s.as_str()).unwrap_or("0");
                    let f = *p == P::FZ;
                    if isnum(tk.trim()) {
                        if f {
                            out.extend((pf(tk)? as f32).to_le_bytes())
                        } else {
                            out.extend((pi(tk)? as i16).to_le_bytes())
                        }
                    } else {
                        self.warn.borrow_mut().push((self.cur, format!("variable in a numeric argument is compiled as 0 by the original CS: {}", tk)));
                        out.extend(if f { vec![0u8; 4] } else { vec![0u8; 2] });
                    }
                    continue;
                }
                P::Aiw => {
                    out.extend(self.aiwander(toks)?);
                    return Ok(out);
                }
                P::Aif => {
                    out.extend(self.aifollow(toks)?);
                    return Ok(out);
                }
                P::Ait => {
                    out.extend(self.aitravel(toks)?);
                    return Ok(out);
                }
                P::Pg => {
                    out.extend(self.playgroup(toks, false)?);
                    return Ok(out);
                }
                P::Lg => {
                    out.extend(self.playgroup(toks, true)?);
                    return Ok(out);
                }
                _ => {}
            }
            let Some(tok) = toks.get(k) else {
                return Err(format!("Missing argument for {}", ln));
            };
            match p {
                // ID в аргументе команды: как TES CS, короче 4 байт с нулем (PlaceAtMe "Rat", StartCombat "Ken"); кроме ячейки PositionCell
                P::S => out.extend(if ln == "positioncell" { s8(&unq(tok))? } else { s8id(&unq(tok))? }),
                P::I => out.extend(self.numslot(tok, false)?),
                P::I4 => out.extend((pi(tok)? as i32).to_le_bytes()),
                P::F => out.extend(self.numslot(tok, true)?),
                P::A => out.extend(unq(tok).to_uppercase().into_bytes()),
                P::T => {
                    let bb = enc(&unq(tok));
                    out.extend((bb.len() as u16).to_le_bytes());
                    out.extend(bb);
                }
                _ => {}
            }
        }
        Ok(out)
    }
    fn aiwander(&self, t: &[String]) -> R<Vec<u8>> {
        if t.len() < 3 {
            return Err("Missing argument for AiWander".into());
        }
        let mut out = vec![];
        for x in &t[..3] {
            out.extend(f32b(x)?);
        }
        let idle = &t[3.min(t.len())..12.min(t.len())];
        if idle.is_empty() {
            out.extend([0, 0, 0]);
            return Ok(out);
        }
        out.extend(((idle.len() - 1) as u16).to_le_bytes());
        for v in &idle[1..] {
            out.extend(((pi(v)? & 0xffff) as u16).to_le_bytes());
        }
        out.push(idle[0].chars().count() as u8);
        Ok(out)
    }
    fn aifollow(&self, t: &[String]) -> R<Vec<u8>> {
        if t.len() < 5 {
            return Err("Missing argument".into());
        }
        let mut out = s8(&unq(&t[0]))?;
        out.extend(((pi(&t[1])? & 0xffff) as u16).to_le_bytes());
        for x in &t[2..5] {
            out.extend(f32b(x)?);
        }
        out.push(if t.len() > 5 { t[5].chars().count() as u8 } else { 0 });
        Ok(out)
    }
    fn aitravel(&self, t: &[String]) -> R<Vec<u8>> {
        if t.len() < 3 {
            return Err("Missing argument for AiTravel".into());
        }
        let mut out = vec![];
        for x in &t[..3] {
            out.extend(f32b(x)?);
        }
        out.push(if t.len() > 3 { t[3].chars().count() as u8 } else { 0 });
        Ok(out)
    }
    fn playgroup(&self, t: &[String], lp: bool) -> R<Vec<u8>> {
        if t.is_empty() {
            return Err("Missing argument".into());
        }
        let nm = unq(&t[0]).to_lowercase();
        let Some(ix) = AG.iter().position(|a| *a == nm) else {
            return Err(format!("Unknown animation group: {}", t[0]));
        };
        let mut out = (ix as u16).to_le_bytes().to_vec();
        let g = |k: usize| -> R<u8> { Ok(if t.len() > k { (pi(&t[k])? & 255) as u8 } else { 0 }) };
        if lp {
            out.push(g(1)?);
            out.push(g(2)?);
        } else {
            out.push(g(1)?);
        }
        Ok(out)
    }
    fn messagebox(&self, rest: &str) -> R<Vec<u8>> {
        let toks = tokenize_args(rest);
        if toks.is_empty() {
            return Err("MessageBox needs text".into());
        }
        let raw = unq(&toks[0]);
        let text = enc(&raw);
        // number of format specifiers
        let c: Vec<char> = raw.chars().collect();
        let (mut nf, mut i) = (0usize, 0usize);
        while i < c.len() {
            if c[i] == '%' {
                let mut j = i + 1;
                while j < c.len() && "-+ #0".contains(c[j]) {
                    j += 1;
                }
                while j < c.len() && c[j].is_ascii_digit() {
                    j += 1;
                }
                if j + 1 < c.len() && c[j] == '.' && c[j + 1].is_ascii_digit() {
                    j += 1;
                    while j < c.len() && c[j].is_ascii_digit() {
                        j += 1;
                    }
                }
                if j < c.len() && "fgdsxXeEGi".contains(c[j]) {
                    nf += 1;
                    i = j + 1;
                    continue;
                }
            }
            i += 1;
        }
        let mut k = 1;
        let mut args = vec![];
        for _ in 0..nf {
            if k >= toks.len() {
                return Err("MessageBox: not enough arguments for format".into());
            }
            let tk = &toks[k];
            k += 1;
            match self.varref(tk) {
                Some(v) => args.extend(v),
                None => args.extend(self.glob(tk)?),
            }
        }
        let btn = &toks[k..];
        let mut out = vec![0x00, 0x10];
        out.extend((text.len() as u16).to_le_bytes());
        out.extend(text);
        out.push(nf as u8);
        out.extend(args);
        out.push(btn.len() as u8);
        for b in btn {
            let bb = enc(&unq(b));
            // длина кнопки с завершающим нулём хранится в одном байте
            if bb.len() > 254 {
                return Err("string too long".into());
            }
            out.push((bb.len() + 1) as u8);
            out.extend(bb);
            out.push(0);
        }
        Ok(out)
    }
    fn target(&self, t: &str) -> R<Vec<u8>> {
        if let Some(v) = self.varref(t) {
            return Ok(v);
        }
        // "ref".var  or  ref.var
        let (r, v) = if t.starts_with('"') {
            match t[1..].find('"') {
                Some(e) if t[e + 2..].starts_with('.') => (Some(t[1..e + 1].to_string()), t[e + 3..].to_string()),
                _ => (None, String::new()),
            }
        } else {
            match t.split_once('.') {
                Some((a, b)) if !a.is_empty() && !a.contains(char::is_whitespace) && !a.contains('"') => (Some(a.to_string()), b.to_string()),
                _ => (None, String::new()),
            }
        };
        if let Some(r) = r {
            if !v.is_empty() && v.chars().all(is_w) {
                return self.remote(&r, &v);
            }
        }
        match self.glob(t) {
            Ok(g) => Ok(g),
            Err(e) => {
                if t.chars().all(is_w) && self.env.is_unknown(t) {
                    self.warn.borrow_mut().push((self.cur, format!("undeclared variable is compiled by the original CS as an invalid reference: {}", t)));
                    return Ok(vec![b'V', 1, 0]);
                }
                Err(e)
            }
        }
    }
    fn stmt(&mut self, l: &str, low: &str) -> R<Item> {
        let mut w = word_at_start(low);
        let mut rest: String = l.chars().skip(w.chars().count()).collect::<String>().trim().to_string();
        let it = |kind: IK, b: Vec<u8>, so: usize| Item { kind, b, so, line: 0 };
        match w.as_str() {
            "end" => return Ok(it(IK::End, vec![1, 1], 0)),
            "return" => return Ok(it(IK::Return, vec![0x24, 1], 0)),
            "endif" => return Ok(it(IK::EndIf, vec![9, 1], 0)),
            "endwhile" => return Ok(it(IK::EndWhile, vec![0x0b, 1], 0)),
            "else" => return Ok(it(IK::Else, vec![7, 1, 0], 2)),
            "if" | "elseif" | "while" => {
                let (r, e) = self.cond(&rest)?;
                if e.len() > 255 {
                    return Err("expression too long".into());
                }
                let (op, kind): (u16, IK) = match w.as_str() {
                    "if" => (0x106, IK::If),
                    "elseif" => (0x108, IK::ElseIf),
                    _ => (0x10a, IK::While),
                };
                let mut b = match &r {
                    Some(r) => self.prefix(r)?,
                    None => vec![],
                };
                let so = b.len() + 2;
                b.extend(op.to_le_bytes());
                b.push(0);
                b.push(e.len() as u8);
                b.extend(e);
                return Ok(it(kind, b, so));
            }
            "set" => {
                // find  <ws>to<ws>
                let rc: Vec<char> = rest.chars().collect();
                let mut found = None;
                for i in 0..rc.len() {
                    if !rc[i].is_whitespace() {
                        continue;
                    }
                    let mut j = i;
                    while j < rc.len() && rc[j].is_whitespace() {
                        j += 1;
                    }
                    if j + 2 < rc.len() + 0 && rc[j].to_ascii_lowercase() == 't' && rc[j + 1].to_ascii_lowercase() == 'o' && rc[j + 2].is_whitespace() {
                        let mut m = j + 2;
                        while m < rc.len() && rc[m].is_whitespace() {
                            m += 1;
                        }
                        found = Some((i, m));
                        break;
                    }
                }
                let Some((i, m)) = found else { return Err("Syntax error: set".into()) };
                let tgt: String = rc[..i].iter().collect::<String>().trim().to_string();
                let expr: String = rc[m..].iter().collect();
                let (r, e) = self.rpn(&expr)?;
                let tb = self.target(&tgt)?;
                if e.len() > 255 {
                    return Err("expression too long".into());
                }
                let mut b = match &r {
                    Some(r) => self.prefix(r)?,
                    None => vec![],
                };
                b.extend([5, 1]);
                b.extend(tb);
                b.push(e.len() as u8);
                b.extend(e);
                return Ok(it(IK::Set, b, 0));
            }
            _ => {}
        }
        // [ref ->] Function args
        let mut line = l.to_string();
        let mut refn: Option<String> = None;
        {
            let c: Vec<char> = l.chars().collect();
            let mut j = 0;
            let mut ok = false;
            let mut name = String::new();
            if !c.is_empty() && c[0] == '"' {
                if let Some(e) = (1..c.len()).find(|&k| c[k] == '"') {
                    name = c[..=e].iter().collect();
                    j = e + 1;
                    ok = true;
                }
            } else {
                while j < c.len() && !c[j].is_whitespace() && c[j] != '"' && !(c[j] == '-' && j + 1 < c.len() && c[j + 1] == '>') {
                    j += 1;
                }
                if j > 0 {
                    name = c[..j].iter().collect();
                    ok = true;
                }
            }
            if ok {
                let mut m = j;
                while m < c.len() && c[m].is_whitespace() {
                    m += 1;
                }
                if m + 1 < c.len() && c[m] == '-' && c[m + 1] == '>' {
                    m += 2;
                    while m < c.len() && c[m].is_whitespace() {
                        m += 1;
                    }
                    refn = Some(unq(&name));
                    line = c[m..].iter().collect();
                }
            }
        }
        if refn.is_some() {
            w = word_at_start(&line.to_lowercase());
            if w.is_empty() {
                return Err("Syntax error".into());
            }
            rest = line.chars().skip(w.chars().count()).collect();
        }
        let body = if w == "messagebox" { self.messagebox(&rest)? } else { self.call(&w, &rest)? };
        let mut b = match &refn {
            Some(r) => self.prefix(r)?,
            None => vec![],
        };
        b.extend(body);
        Ok(it(IK::Call, b, 0))
    }
    pub fn compile(mut self) -> Result<Compiled, CompileError> {
        self.declare();
        let mut items: Vec<Item> = vec![];
        let mut started = false;
        let lines = self.lines.clone();
        for (no, l) in lines.iter().enumerate() {
            if l.is_empty() {
                continue;
            }
            let low = l.to_lowercase();
            if !started && starts_kw(&low, &["begin", "scn", "scriptname"]) {
                started = true;
                continue;
            }
            if starts_kw(&low, &["short", "long", "float"]) {
                continue;
            }
            self.cur = no + 1;
            let mut it = self.stmt(l, &low).map_err(|msg| CompileError { line: no + 1, msg })?;
            it.line = no;
            let end = it.kind == IK::End;
            items.push(it);
            if end {
                break;
            }
        }
        let mut st: Vec<usize> = vec![];
        for i in 0..items.len() {
            let k = items[i].kind;
            if matches!(k, IK::Else | IK::ElseIf | IK::EndIf | IK::EndWhile) {
                let Some(j) = st.pop() else {
                    // лишний EndIf/EndWhile оригинальный CS просто записывает как есть (al_dwrv_crank_broken), в игре он ничего не делает
                    if matches!(k, IK::EndIf | IK::EndWhile) {
                        self.warn.borrow_mut().push((items[i].line + 1, "extra EndIf/EndWhile without If/While is written as is by the original CS".into()));
                        continue;
                    }
                    return Err(CompileError { line: items[i].line + 1, msg: "unmatched Else/ElseIf/EndIf/EndWhile".into() });
                };
                let so = items[j].so;
                // переход хранится в одном байте; оригинальный CS, судя по формату, обрезает так же, поэтому байт-код прежний
                if i - j - 1 > 255 {
                    self.warn.borrow_mut().push((items[j].line + 1, format!("If/While block has {} statements: the jump is stored in one byte and will point to the wrong place", i - j - 1)));
                }
                items[j].b[so] = ((i - j - 1) & 255) as u8;
            }
            if matches!(k, IK::If | IK::While | IK::Else | IK::ElseIf) {
                st.push(i);
            }
        }
        if let Some(&j) = st.last() {
            return Err(CompileError { line: items[j].line + 1, msg: "missing EndIf/EndWhile".into() });
        }
        let mut code = vec![];
        for it in &items {
            code.extend(&it.b);
        }
        let mut vars = vec![];
        for t in 0..3 {
            for n in &self.order[t] {
                vars.extend(enc(n));
                vars.push(0);
            }
        }
        Ok(Compiled {
            code,
            vars,
            shorts: self.order[0].len() as u32,
            longs: self.order[1].len() as u32,
            floats: self.order[2].len() as u32,
            warnings: self.warn.into_inner(),
        })
    }
}

pub fn compile(text: &str, env: &dyn Env) -> Result<Compiled, CompileError> {
    Comp::new(text, env).compile()
}

/// Строки и имена кодируются кодировкой плагина, в который запишется скрипт.
pub fn compile_with(text: &str, env: &dyn Env, encoding: &'static encoding_rs::Encoding) -> Result<Compiled, CompileError> {
    struct Restore(&'static encoding_rs::Encoding);
    impl Drop for Restore {
        fn drop(&mut self) { ENCODING.with(|e| e.set(self.0)); }
    }
    let _restore = Restore(ENCODING.with(|e| e.replace(encoding)));
    Comp::new(text, env).compile()
}
