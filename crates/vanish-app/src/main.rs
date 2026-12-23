//! Console stub. The browser runs from the bundled bootstrap executable.

fn main() {
    eprintln!(
        "Vanish Browser must run from its bundle (VanishBrowser.exe next to libcef.dll).\nBuild the bundle with scripts/build.ps1."
    );
    std::process::exit(2);
}
