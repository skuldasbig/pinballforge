fn main() {
    println!("cargo:rerun-if-changed=../../icon.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        let mut res = winres::WindowsResource::new();
        res.set_icon("../../icon.ico");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Icon nicht eingebettet: {e}");
        }
    }
}
