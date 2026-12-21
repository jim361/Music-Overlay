fn main() {
    println!("cargo:rerun-if-changed=overlay.rc");
    println!("cargo:rerun-if-changed=../assets/app_icon.ico");
    embed_resource::compile("overlay.rc", embed_resource::NONE)
        .manifest_required()
        .expect("Windows resource compiler");
}
