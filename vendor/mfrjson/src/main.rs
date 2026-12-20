use mfrjson::*;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() >= 4 && a[1] == "merge" { mfrjson::merge::merge(&a); return; }
    if a.len() >= 4 && a[1] == "to-plugin" { to_plugin(&a); return; }
    if a.len() >= 3 && (a[1] == "-h" || a[1] == "--help") { eprintln!("mfrjson to-json INPUT.esm OUTPUT.json [--encoding auto|LABEL] [--mtime RFC3339]\nmfrjson to-plugin INPUT.json OUTPUT.esp [--encoding auto|LABEL] [--file-type original|esp|esm] [--file-date original|now|RFC3339]\nmfrjson merge OUT.esm|OUT.json IN1 [IN2 IN3...] [--tribunal ORIG --bloodmoon ORIG] [--file-type esm|esp] [--file-date now|original|RFC3339]   (inputs: esm/esp/json, load order, the LAST one wins conflicts)"); return; }
    if a.len() >= 3 && a[1] == "fix-markers" { match fix_markers(&a[2]) { Ok(l) => println!("{l}"), Err(e) => { println!("ОШИБКА: {e}"); std::process::exit(1) } } return; }
    if a.len() >= 3 && a[1] == "inspect" { match inspect(&a[2]) { Ok(l) => l.iter().for_each(|x| println!("{x}")), Err(e) => println!("ОШИБКА: {e}") } return; }
    if a.len() >= 5 && a[1] == "dump" { dump(&a); return; }
    if a.len() < 4 || a[1] != "to-json" {
        eprintln!("mfrjson to-json INPUT.esm OUTPUT.json [--encoding auto|LABEL] [--mtime RFC3339]\nmfrjson to-plugin INPUT.json OUTPUT.esp [--encoding auto|LABEL] [--file-type original|esp|esm] [--file-date original|now|RFC3339]\nmfrjson merge OUT.esm|OUT.json IN1 [IN2 IN3...] [--tribunal ORIG --bloodmoon ORIG] [--file-type esm|esp] [--file-date now|original|RFC3339]   (inputs: esm/esp/json, load order, the LAST one wins conflicts)");
        std::process::exit(2);
    }
    to_json(&a);
}
