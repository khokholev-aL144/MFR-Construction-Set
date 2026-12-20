use super::assets::{Assets, DataPaths};
use super::i18n::tl;
use super::ui::{App, Kind};
use eframe::egui;
use std::path::{Path, PathBuf};

pub struct PathsDialog {
    paths: DataPaths,
    selected: Option<usize>,
    message: String,
}

fn cfg_value(input: &str) -> String {
    let input = input.trim();
    let Some(quoted) = input.strip_prefix('"') else { return input.to_string() };
    let mut result = String::new();
    let mut chars = quoted.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '&' => {
                if let Some(next) = chars.next() { result.push(next); }
            }
            _ => result.push(c),
        }
    }
    result
}

/// `install` — папка openmw.exe: на Windows ею OpenMW заменяет и ?local?, и ?global?
fn read_cfg(path: &Path, install: Option<&Path>) -> std::io::Result<DataPaths> {
    let text = std::fs::read_to_string(path)?;
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let install = install.unwrap_or(parent).to_path_buf();
    let user = std::env::var_os("USERPROFILE").map(|home| PathBuf::from(home).join("Documents").join("My Games").join("OpenMW"));
    let resolve = |value: &str| -> PathBuf {
        for (token, base) in [("?local?", Some(&install)), ("?global?", Some(&install)), ("?userdata?", user.as_ref()), ("?userconfig?", user.as_ref())] {
            if let (Some(rest), Some(base)) = (value.strip_prefix(token), base) { return base.join(rest.trim_start_matches(['/', '\\'])); }
        }
        parent.join(value)
    };
    let mut result = DataPaths { archives: Some(Vec::new()), ..Default::default() };
    let mut local = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, raw)) = line.split_once('=') else { continue };
        match key.trim() {
            "replace" => for what in cfg_value(raw).split(',') {
                match what.trim() {
                    "data" => result.roots.clear(),
                    "data-local" => local = None,
                    "fallback-archive" => result.archives.as_mut().unwrap().clear(),
                    _ => {}
                }
            },
            "data" | "data-local" => {
                let value = cfg_value(raw);
                if value.is_empty() { continue; }
                let folder = resolve(&value);
                if key.trim() == "data-local" { local = Some(folder); }
                else { result.roots.push(folder); }
            }
            "fallback-archive" => {
                let value = cfg_value(raw);
                if !value.is_empty() { result.archives.as_mut().unwrap().push(value); }
            }
            _ => {}
        }
    }
    if let Some(folder) = local.filter(|path| path.is_dir()) {
        result.output = Some(folder.clone());
        result.roots.push(folder);
    }
    Ok(result)
}

impl App {
    pub(super) fn refresh_resources(&mut self) {
        self.assets = Assets::with_paths(self.assets.game.clone(), self.st.data_paths.clone());
        self.resource_epoch = self.resource_epoch.wrapping_add(1);
        self.tiles = Default::default();
        self.hp_key = None;
        self.hp_mesh = None;
        self.hp_tex.clear();
        self.r3.skels.clear();
        let selected: std::collections::HashSet<_> = self.r3.sel.iter()
            .filter_map(|&i| self.r3.insts.get(i)).map(|r| (r.owner.clone(), r.num)).collect();
        let last = self.r3.sel_last.and_then(|i| self.r3.insts.get(i)).map(|r| (r.owner.clone(), r.num));
        self.r3.reset_scene();
        self.gen += 1;
        if let Some((f, r)) = self.r3.cell {
            self.r3_load_cell(f, r);
            self.r3.sel_last = None;
            for (i, inst) in self.r3.insts.iter().enumerate() {
                let key = (inst.owner.clone(), inst.num);
                if selected.contains(&key) { self.r3.sel.insert(i); }
                if last.as_ref() == Some(&key) { self.r3.sel_last = Some(i); }
            }
        }
        if self.data.is_some() { self.open_data_files(); }
    }

    pub(super) fn plugin_output_dir(&self) -> PathBuf {
        self.st.data_paths.output.clone().unwrap_or_else(|| self.assets.data_dir())
    }

    pub(super) fn open_data_paths(&mut self) {
        let mut paths = self.st.data_paths.clone();
        paths.roots = self.assets.roots();
        self.open_tool(Kind::DataPaths(PathsDialog { paths, selected: None, message: String::new() }), "Data directories", [760., 485.]);
    }

    pub(super) fn data_paths_dialog(&mut self, ui: &mut egui::Ui, dlg: &mut PathsDialog) -> bool {
        use super::widgets::button_sz;
        let mut close = false;
        let install = super::ui::find_game(&self.st.openmw_exe, true).and_then(|exe| exe.parent().map(Path::to_path_buf));
        egui::Frame::NONE.inner_margin(16).show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(12., 9.);
            let content_height = (ui.available_height() - 57.).max(60.);
            egui::ScrollArea::vertical().max_height(content_height).show(ui, |ui| {
                ui.label(tl("Later folders override earlier folders. Plugin load order is set in Data Files."));
                ui.add_space(4.);
                egui::Frame::group(ui.style()).inner_margin(8).fill(ui.visuals().extreme_bg_color).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("data_root_list").max_height(122.).min_scrolled_height(86.)
                        .auto_shrink([false, false]).show(ui, |ui| {
                            for (i, path) in dlg.paths.roots.iter().enumerate() {
                                let label = format!("{}. {}", i + 1, path.display());
                                let row = egui::Button::new(&label).selected(dlg.selected == Some(i)).truncate();
                                if ui.add_sized([ui.available_width(), 22.], row).on_hover_text(&label).clicked() {
                                    dlg.selected = Some(i);
                                }
                            }
                        });
                });
                ui.horizontal_wrapped(|ui| {
                    if button_sz(ui, Some([128., 28.]), true, tl("Add folder…")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() {
                            if !dlg.paths.roots.contains(&path) { dlg.paths.roots.push(path.clone()); }
                            dlg.selected = dlg.paths.roots.iter().position(|p| p == &path);
                        }
                    }
                    if button_sz(ui, Some([165., 28.]), true, tl("Import openmw.cfg…")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().add_filter("OpenMW", &["cfg"]).pick_file() {
                            match read_cfg(&path, install.as_deref()) {
                                Ok(paths) if !paths.roots.is_empty() => { dlg.paths = paths; dlg.selected = None; dlg.message.clear(); }
                                Ok(_) => dlg.message = tl("No data directories were found in this configuration.").into(),
                                Err(error) => dlg.message = error.to_string(),
                            }
                        }
                    }
                    let selected = dlg.selected;
                    if button_sz(ui, Some([34., 28.]), selected.is_some_and(|i| i > 0), "↑").clicked() {
                        if let Some(i) = selected { dlg.paths.roots.swap(i, i - 1); dlg.selected = Some(i - 1); }
                    }
                    if button_sz(ui, Some([34., 28.]), selected.is_some_and(|i| i + 1 < dlg.paths.roots.len()), "↓").clicked() {
                        if let Some(i) = selected { dlg.paths.roots.swap(i, i + 1); dlg.selected = Some(i + 1); }
                    }
                    if button_sz(ui, Some([95., 28.]), selected.is_some() && dlg.paths.roots.len() > 1, tl("Remove")).clicked() {
                        if let Some(i) = selected { dlg.paths.roots.remove(i); dlg.selected = None; }
                    }
                });
                if let Some(archives) = &dlg.paths.archives {
                    ui.add_space(4.);
                    let automatic = ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{} {}", tl("Configured BSA archives:"), archives.len())).on_hover_text(archives.join("\n"));
                        button_sz(ui, Some([180., 28.]), true, tl("Discover BSA automatically")).clicked()
                    }).inner;
                    if automatic { dlg.paths.archives = None; }
                }

                ui.add_space(6.);
                ui.separator();
                ui.heading(tl("New plugin folder"));
                let output = dlg.paths.output.clone().unwrap_or_else(|| self.assets.data_dir());
                ui.label(output.display().to_string());
                ui.horizontal_wrapped(|ui| {
                    if button_sz(ui, Some([128., 28.]), true, tl("Browse...")).clicked() {
                        if let Some(path) = rfd::FileDialog::new().pick_folder() { dlg.paths.output = Some(path); }
                    }
                    if button_sz(ui, Some([128., 28.]), dlg.paths.output.is_some(), tl("Reset")).clicked() {
                        dlg.paths.output = None;
                    }
                });
                if !dlg.message.is_empty() { ui.colored_label(ui.visuals().error_fg_color, &dlg.message); }
            });

            ui.add_space(4.);
            ui.separator();
            ui.horizontal(|ui| {
                if button_sz(ui, Some([128., 28.]), true, tl("Apply")).clicked() {
                    if let Some(path) = dlg.paths.roots.iter().find(|p| !p.is_dir()) {
                        dlg.message = format!("{} {}", tl("Directory not found:"), path.display());
                    } else {
                        let previous = std::mem::replace(&mut self.st.data_paths, dlg.paths.clone());
                        match self.st.save_result() {
                            Ok(()) => {
                                self.refresh_resources();
                                close = true;
                            }
                            Err(e) => { self.st.data_paths = previous; dlg.message = e.to_string(); }
                        }
                    }
                }
                if button_sz(ui, Some([128., 28.]), true, tl("Cancel")).clicked() { close = true; }
            });
        });
        close
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::datawin::DataWin;
    use std::fs;

    #[test]
    fn openmw_tokens_and_replace_are_resolved() {
        let temp = std::env::temp_dir().join(format!("mfrcs-cfg-tokens-{}", std::process::id()));
        let install = temp.join("OpenMW");
        fs::create_dir_all(&install).unwrap();
        fs::write(temp.join("openmw.cfg"), "data=early\nfallback-archive=Old.bsa\nreplace=data,fallback-archive\ndata=\"?local?mods\"\ndata=\"?global?/base\"\n").unwrap();
        let paths = read_cfg(&temp.join("openmw.cfg"), Some(install.as_path())).unwrap();
        assert_eq!(paths.roots, [install.join("mods"), install.join("base")]);
        assert_eq!(paths.archives, Some(vec![]));
        fs::remove_dir_all(temp).unwrap();
    }

    #[test]
    fn refreshing_resources_invalidates_cached_missing_assets() {
        let temp = std::env::temp_dir().join(format!("mfrcs-resource-refresh-{}", std::process::id()));
        let base = temp.join("base");
        let overlay = temp.join("overlay");
        for root in [&base, &overlay] { fs::create_dir_all(root.join("Textures")).unwrap(); }
        let mut app = crate::app::audit_tests::app();
        app.st.data_paths.roots = vec![base.clone(), overlay.clone()];
        app.refresh_resources();
        assert!(app.assets.rgba("Textures", "new.tga").is_none());

        // One opaque red pixel, stored as BGRA.
        let mut tga = [0u8; 22];
        tga[2] = 2;
        tga[12] = 1;
        tga[14] = 1;
        tga[16] = 32;
        tga[17] = 8;
        tga[20..].copy_from_slice(&[255, 255]);
        let path = overlay.join("Textures/new.tga");
        fs::write(&path, tga).unwrap();
        assert!(app.assets.rgba("Textures", "new.tga").is_none());

        app.refresh_resources();
        assert_eq!(app.assets.rgba("Textures", "new.tga").unwrap().rgba, [255, 0, 0, 255]);
        fs::remove_file(path).unwrap();
        for root in [base, overlay] {
            fs::remove_dir(root.join("Textures")).unwrap();
            fs::remove_dir(root).unwrap();
        }
        fs::remove_dir(temp).unwrap();
    }

    #[test]
    fn imported_directories_supply_override_paths_for_plugins_and_assets() {
        let temp = std::env::temp_dir().join(format!("mfrcs-data-paths-{}", std::process::id()));
        let base = temp.join("base & main");
        let later = temp.join("overlay");
        let local = temp.join("local");
        for root in [&base, &later, &local] { fs::create_dir_all(root.join("Sound")).unwrap(); }
        fs::write(temp.join("openmw.cfg"),
            "data=\"base && main\"\ndata=overlay\ndata-local=local\nfallback-archive=Sound.bsa\n").unwrap();
        let paths = read_cfg(&temp.join("openmw.cfg"), None).unwrap();
        assert_eq!(paths.roots, [&base, &later, &local].map(|root| root.clone()));
        assert_eq!(paths.output.as_ref(), Some(&local));
        assert_eq!(paths.archives, Some(vec!["Sound.bsa".into()]));

        let bytes = crate::app::audit_tests::app().files[0].to_bytes();
        fs::write(base.join("Shared.esp"), &bytes).unwrap();
        fs::write(later.join("shared.ESP"), &bytes).unwrap();
        fs::write(base.join("Source.esm"), &bytes).unwrap();
        let plugins = DataWin::scan(&paths.roots, &[], "auto", &[], None);
        assert_eq!(plugins.e.len(), 2);
        let selected = plugins.e.iter().find(|entry| entry.name.eq_ignore_ascii_case("shared.esp")).unwrap();
        assert_eq!(Path::new(&selected.path), later.join("shared.ESP"));

        fn archive(path: &Path, byte: u8) {
            let resource = b"Sound\\voice.wav\0";
            let mut bytes = 256u32.to_le_bytes().to_vec();
            for n in [12 + resource.len() as u32, 1, 1, 0, 0] {
                bytes.extend(n.to_le_bytes());
            }
            bytes.extend(resource);
            bytes.extend([0; 8]);
            bytes.push(byte);
            fs::write(path, bytes).unwrap();
        }

        archive(&base.join("Sound.bsa"), 1);
        archive(&later.join("Sound.bsa"), 2);
        archive(&local.join("Unlisted.bsa"), 3);
        let mut assets = Assets::with_paths(temp.clone(), paths);
        assert_eq!(assets.read("Sound", "VOICE.WAV"), Some(vec![2]));
        fs::write(base.join("Sound/voice.wav"), b"base").unwrap();
        assert_eq!(assets.read("Sound", "voice.wav").as_deref(), Some(&b"base"[..]));
        fs::write(later.join("Sound/voice.wav"), b"overlay").unwrap();
        assert_eq!(assets.read("Sound", "voice.wav").as_deref(), Some(&b"overlay"[..]));
        assert_eq!(assets.relative_file("Sound", &later.join("Sound/voice.wav")).as_deref(), Some("voice.wav"));

        for file in ["openmw.cfg", "base & main/Shared.esp", "base & main/Source.esm", "overlay/shared.ESP",
            "base & main/Sound.bsa", "overlay/Sound.bsa", "local/Unlisted.bsa", "base & main/Sound/voice.wav", "overlay/Sound/voice.wav"] {
            fs::remove_file(temp.join(file)).unwrap();
        }
        for root in [base, later, local] {
            fs::remove_dir(root.join("Sound")).unwrap();
            fs::remove_dir(root).unwrap();
        }
        fs::remove_dir(temp).unwrap();
    }
}
