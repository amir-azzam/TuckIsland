fn main() {
    // Tuck's name at Google, as its console hands it out. Without the file there is no "Sign in with Google".
    println!("cargo:rerun-if-changed=google-client.json");
    if let Ok(json) = std::fs::read_to_string("google-client.json") {
        let get = |name: &str| json.split_once(&format!("\"{name}\":")).and_then(|r| r.1.split('"').nth(1).map(str::to_string)).unwrap_or_else(|| panic!("google-client.json has no {name}"));
        println!("cargo:rustc-env=TUCK_GOOGLE_ID={}", get("client_id"));
        println!("cargo:rustc-env=TUCK_GOOGLE_SECRET={}", get("client_secret"));
    }
    // The small guard program goes inside Tuck. scripts/release.ps1 builds it first.
    println!("cargo:rustc-check-cfg=cfg(has_guard)");
    println!("cargo:rerun-if-changed=dist/tuck-guard.exe");
    println!("cargo:rerun-if-env-changed=TUCK_GUARD");
    // TUCK_GUARD: another one, for a copy to try without touching dist
    if let Ok(guard) = std::fs::canonicalize(std::env::var("TUCK_GUARD").unwrap_or("dist/tuck-guard.exe".into())) { println!("cargo:rustc-cfg=has_guard"); println!("cargo:rustc-env=TUCK_GUARD_EXE={}", guard.display()); }
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=TUCK_EXE");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("assets/tuck.ico").set_manifest_file("assets/tuck.manifest").set("ProductName", "Tuck").set("FileDescription", "Tuck");
    r.compile().expect("the icon and manifest");
}
