//! Builds the page into the program when it has been built (`web/dist`, by `npm run build` in `web/`): the server then
//! serves it without `--web`. Without it the program still builds, and says where the page is missing.

fn main() {
    let dist = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/dist");
    println!("cargo::rustc-check-cfg=cfg(maacpfs_web)");
    println!("cargo::rerun-if-changed={}", dist.display());
    if dist.join("index.html").is_file() && dist.join("selector.html").is_file() {
        let dist = dist.canonicalize().expect("the page's build folder");
        println!("cargo::rustc-cfg=maacpfs_web");
        println!("cargo::rustc-env=MAACPFS_WEB_DIST={}", dist.display());
    }
}
