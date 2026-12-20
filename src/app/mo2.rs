//! Mod Organizer 2. Редактор, запущенный через MO2, видит папки модов через виртуальную файловую систему (usvfs).
//! Она собирается при запуске и может не замечать файлы, добавленные в моды позже. Поэтому, если usvfs загружена,
//! берём папки включённых модов текущего профиля прямо с диска: по ним «Обновить ресурсы» находит новые файлы.
use std::path::{Path, PathBuf};

/// папки модов профиля MO2 (от низшего приоритета к высшему, overwrite последней) и имя профиля
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Mo2 {
    pub(super) profile: String,
    pub(super) roots: Vec<PathBuf>,
}

#[cfg(windows)]
fn usvfs_dir() -> Option<PathBuf> {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut std::ffi::c_void;
        fn GetModuleFileNameW(module: *mut std::ffi::c_void, buf: *mut u16, size: u32) -> u32;
    }
    for name in ["usvfs_x64.dll", "usvfs_x86.dll"] {
        let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
        // SAFETY: строка оканчивается нулём, буфер передаётся со своим размером
        let module = unsafe { GetModuleHandleW(wide.as_ptr()) };
        if module.is_null() { continue; }
        let mut buf = vec![0u16; 32768];
        let n = unsafe { GetModuleFileNameW(module, buf.as_mut_ptr(), buf.len() as u32) } as usize;
        if n == 0 || n >= buf.len() { continue; }
        let path = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
        if let Some(dir) = path.parent() { return Some(dir.to_path_buf()); }
    }
    None
}

#[cfg(not(windows))]
fn usvfs_dir() -> Option<PathBuf> { None }

/// MO2 текущего процесса, если редактор запущен через него
pub(super) fn detect(game: &Path) -> Option<Mo2> {
    let dir = usvfs_dir()?;
    let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let ini = instance_ini(&dir, local.as_deref(), game)?;
    read_instance(&ini)
}

/// ModOrganizer.ini: у переносной установки рядом с MO2, иначе экземпляр в %LOCALAPPDATA%\ModOrganizer,
/// у которого путь игры совпадает с нашим
fn instance_ini(mo2: &Path, local: Option<&Path>, game: &Path) -> Option<PathBuf> {
    let portable = mo2.join("ModOrganizer.ini");
    if mo2.join("portable.txt").is_file() && portable.is_file() { return Some(portable); }
    let same = |ini: &Path| std::fs::read(ini).ok().and_then(|b| {
        let text = String::from_utf8_lossy(&b).into_owned();
        ini_value(&text, "General", "gamePath")
    }).is_some_and(|p| norm(&p) == norm(&game.to_string_lossy()));
    if let Some(local) = local {
        let mut found: Vec<PathBuf> = std::fs::read_dir(local.join("ModOrganizer")).into_iter().flatten().flatten()
            .map(|e| e.path().join("ModOrganizer.ini")).filter(|p| p.is_file()).collect();
        found.sort();
        if let Some(ini) = found.into_iter().find(|p| same(p)) { return Some(ini); }
    }
    portable.is_file().then_some(portable)
}

fn norm(p: &str) -> String { p.replace('/', "\\").trim_end_matches('\\').to_lowercase() }

/// значение ключа ini MO2 (Qt): @ByteArray(...) снимается, \\ в путях становится \
fn ini_value(text: &str, section: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') { inside = line.trim_matches(['[', ']']).eq_ignore_ascii_case(section); continue; }
        if !inside { continue; }
        let Some((k, v)) = line.split_once('=') else { continue };
        if !k.trim().eq_ignore_ascii_case(key) { continue; }
        let mut v = v.trim();
        if let Some(inner) = v.strip_prefix("@ByteArray(").and_then(|s| s.strip_suffix(')')) { v = inner; }
        let v = v.trim_matches('"').replace("\\\\", "\\");
        return (!v.is_empty()).then_some(v);
    }
    None
}

pub(super) fn read_instance(ini: &Path) -> Option<Mo2> {
    let text = String::from_utf8_lossy(&std::fs::read(ini).ok()?).into_owned();
    let inst = ini.parent()?.to_path_buf();
    let base = ini_value(&text, "Settings", "base_directory").map(PathBuf::from).unwrap_or_else(|| inst.clone());
    let dir = |key: &str, def: &str| -> PathBuf {
        match ini_value(&text, "Settings", key) {
            Some(v) => {
                let v = v.replace("%BASE_DIR%", &base.to_string_lossy());
                let p = PathBuf::from(v.replace('/', "\\"));
                if p.is_absolute() { p } else { base.join(p) }
            }
            None => base.join(def),
        }
    };
    let profile = ini_value(&text, "General", "selected_profile").unwrap_or_else(|| "Default".into());
    let mods = dir("mod_directory", "mods");
    let modlist = dir("profiles_directory", "profiles").join(&profile).join("modlist.txt");
    let list = String::from_utf8_lossy(&std::fs::read(modlist).ok()?).into_owned();
    Some(Mo2 { roots: enabled_mods(&list, &mods, &dir("overwrite_directory", "overwrite")), profile })
}

/// modlist.txt: сверху — высший приоритет; «+» включён. Возвращаем от низшего к высшему, overwrite последней
fn enabled_mods(list: &str, mods: &Path, overwrite: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = list.lines().rev()
        .filter_map(|l| l.trim().strip_prefix('+'))
        .filter(|name| !name.is_empty() && !name.ends_with("_separator"))
        .map(|name| mods.join(name)).collect();
    roots.push(overwrite.to_path_buf());
    roots
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mo2_portable_instance_lists_enabled_mods_by_priority() {
        let dir = std::env::temp_dir().join(format!("mfrcs_mo2_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("profiles").join("LS")).unwrap();
        std::fs::write(dir.join("portable.txt"), b"").unwrap();
        std::fs::write(dir.join("ModOrganizer.ini"),
            b"[General]\r\ngamePath=@ByteArray(D:\\\\Games\\\\M[FR]\\\\game)\r\nselected_profile=@ByteArray(LS)\r\n\r\n[Settings]\r\nlanguage=ru\r\n").unwrap();
        std::fs::write(dir.join("profiles").join("LS").join("modlist.txt"),
            b"# This file was automatically generated by Mod Organizer.\r\n+Different pretty things\r\n-Off mod\r\n+Lights_separator\r\n*DLC\r\n+Base textures\r\n").unwrap();
        let ini = instance_ini(&dir, None, Path::new("D:\\Games\\M[FR]\\game")).unwrap();
        let mo2 = read_instance(&ini).unwrap();
        assert_eq!(mo2.profile, "LS");
        let names: Vec<String> = mo2.roots.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names, ["Base textures", "Different pretty things", "overwrite"]);
        assert!(mo2.roots[0].starts_with(dir.join("mods")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// файл, выбранный по настоящему пути в папке мода, узнаётся по хвосту после Sound; новый файл мода
    /// находится через папки MO2
    #[test]
    fn mod_folder_files_resolve_through_data_files_and_mo2_roots() {
        use super::super::assets::Assets;
        let dir = std::env::temp_dir().join(format!("mfrcs_mo2v_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let game = dir.join("game");
        let data = game.join("Data Files").join("Sound").join("ls");
        let modd = dir.join("mods").join("Pretty").join("Sound").join("LS");
        std::fs::create_dir_all(&data).unwrap();
        std::fs::create_dir_all(&modd).unwrap();
        std::fs::write(modd.join("fire.wav"), b"RIFFfire").unwrap();
        std::fs::copy(modd.join("fire.wav"), data.join("fire.wav")).unwrap();
        let t = std::fs::metadata(modd.join("fire.wav")).unwrap().modified().unwrap();
        std::fs::File::options().write(true).open(data.join("fire.wav")).unwrap().set_modified(t).unwrap();
        let mut assets = Assets::new(game.clone());
        assert_eq!(assets.relative_file("Sound", &modd.join("fire.wav")).as_deref(), Some("LS\\fire.wav"));
        assert_eq!(assets.relative_file("Sound", &data.join("fire.wav")).as_deref(), Some("ls\\fire.wav"));
        std::fs::write(modd.join("new.wav"), b"RIFFnew").unwrap();
        assert!(!assets.exists("Sound", "LS\\new.wav"));
        assets.mo2 = Some(Mo2 { profile: "LS".into(), roots: vec![dir.join("mods").join("Pretty")] });
        assert_eq!(assets.read("Sound", "ls\\new.wav").as_deref(), Some(&b"RIFFnew"[..]));
        assert_eq!(assets.resolve("Sound", &modd.join("new.wav").to_string_lossy()).as_deref(), Ok("LS\\new.wav"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn mo2_ini_values_strip_qt_wrappers() {
        let text = "[General]\ngamePath=@ByteArray(C:\\\\Games\\\\Morrowind)\n[Settings]\nmod_directory=%BASE_DIR%/mods\n";
        assert_eq!(ini_value(text, "General", "gamePath").as_deref(), Some("C:\\Games\\Morrowind"));
        assert_eq!(ini_value(text, "Settings", "mod_directory").as_deref(), Some("%BASE_DIR%/mods"));
        assert_eq!(ini_value(text, "Settings", "gamePath"), None);
    }
}
