fn main() {
    println!("cargo:rerun-if-changed=app.rc");
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-changed=icons");
    embed_resource::compile("app.rc", embed_resource::NONE).manifest_required().unwrap();
    // mfplay.dll (only the player calls it) is absent on WinPE and on Server Core without Media Foundation: loaded on first use,
    // or the whole exe, with Notepad, Registry Editor and the rest that stand in for Windows' programs, would not start there.
    for dll in ["d2d1", "dwrite", "mfplay"] {
        println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}.dll");
    }
    println!("cargo:rustc-link-arg=delayimp.lib");
}
