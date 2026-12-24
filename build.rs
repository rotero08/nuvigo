use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=agent/build/agent.jar");
    println!("cargo:rerun-if-changed=assets/brand/icon.ico");
    if !Path::new("agent/build/agent.jar").exists() {
        panic!("agent/build/agent.jar is missing. Run agent/build.sh first (needs a JDK 24 or newer).");
    }
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let mut about = winresource::WindowsResource::new();
        about.set_icon("assets/brand/icon.ico").set("ProductName", "Nuvigo").set("FileDescription", "Nuvigo");
        about.compile().expect("the icon could not be put into the program");
    }
}
