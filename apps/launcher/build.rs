//! Gives the Windows program its icon.
fn main() {
    println!("cargo::rerun-if-changed=kestrel.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut about = winresource::WindowsResource::new();
        about
            .set_icon_with_id("kestrel.ico", "1")
            .set("ProductName", "Kestrel")
            .set("FileDescription", "Kestrel");
        about
            .compile()
            .expect("the Windows SDK or MinGW adds the icon");
    }
}
