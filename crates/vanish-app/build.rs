fn main() {
    println!("cargo:rerun-if-changed=assets/vanish.ico");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/vanish.ico");
        res.set_language(0x0409);
        res.set("ProductName", "Vanish Browser");
        res.set("FileDescription", "Vanish Browser");
        res.set("CompanyName", "Vanish Browser Project");
        res.set(
            "LegalCopyright",
            "Copyright (c) 2026 Vanish Browser Project. MIT License.",
        );
        res.set("OriginalFilename", "VanishBrowser.exe");
        res.set("InternalName", "VanishBrowser");
        res.set("FileVersion", "0.2.2.0");
        res.set("ProductVersion", "0.2.2");
        if let Err(e) = res.compile() {
            // The resource step is optional for `cargo test` on hosts without rc.exe.
            println!("cargo:warning=winres compile failed: {e}");
        }
    }
}
