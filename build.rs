fn main() {
    #[cfg(target_os = "windows")]
    {
        for file in ["muxkat.rc", "muxkat.ico", "muxkat-tray.ico"] {
            println!("cargo:rerun-if-changed=assets/{file}");
        }
        embed_resource::compile("assets/muxkat.rc", embed_resource::NONE)
            .manifest_required()
            .expect("Failed to embed Muxkat icons");
    }
}
