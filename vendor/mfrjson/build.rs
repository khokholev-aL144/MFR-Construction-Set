fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile_for("app.rc", ["MFRJSON"], embed_resource::NONE).manifest_optional().unwrap();
    }
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=MFR.ico");
}
