fn main() {
    println!("cargo:rerun-if-changed=overlay.rc");
    println!("cargo:rerun-if-changed=../assets/app_icon.ico");
    let version = env!("CARGO_PKG_VERSION");
    let numbers = format!("APP_NUM={},0", version.replace('.', ","));
    let dotted = format!("APP_TEXT={version}");
    embed_resource::compile("overlay.rc", &[numbers, dotted])
        .manifest_required()
        .expect("Windows resource compiler");
}
