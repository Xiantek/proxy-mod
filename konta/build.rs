fn main() {
    println!("cargo:rerun-if-changed=data/ikona.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("data/ikona.ico").set("ProductName", "Konta Minecraft").set("FileDescription", "Konta Minecraft");
        r.compile().expect("ikona programu");
    }
}
