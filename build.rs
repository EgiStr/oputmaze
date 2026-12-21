// Embeds the app icon in the Windows exe. The .res is committed, so no resource compiler is needed here.
fn main() {
    println!("cargo:rerun-if-changed=assets/brand/oputmaze.res");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins={dir}/assets/brand/oputmaze.res");
    }
}
