use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=agent/build/agent.jar");
    if !Path::new("agent/build/agent.jar").exists() {
        panic!("agent/build/agent.jar is missing. Run agent/build.sh first (needs a JDK 24 or newer).");
    }
}
