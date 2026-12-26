fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("app.rc", ["MFRCS"], embed_resource::NONE).manifest_optional().unwrap();
    }
    // длинные тексты и запасные шрифты лежат в EXE сжатыми (src/app/packed.rs)
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    for f in ["USER_GUIDE_ru.md", "USER_GUIDE_en.md", "CHANGELOG.md", "CHANGELOG_en.md",
        "assets/fonts/Hack-Regular.ttf", "assets/fonts/NotoEmoji-Regular.ttf", "assets/fonts/Ubuntu-Light.ttf", "assets/fonts/emoji-icon-font.ttf"] {
        println!("cargo:rerun-if-changed={f}");
        let name = std::path::Path::new(f).file_name().unwrap().to_str().unwrap();
        let mut z = flate2::write::GzEncoder::new(std::fs::File::create(out.join(format!("{name}.gz"))).unwrap(), flate2::Compression::best());
        std::io::Write::write_all(&mut z, &std::fs::read(f).unwrap()).unwrap();
        z.finish().unwrap();
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=MFR.ico");
}
