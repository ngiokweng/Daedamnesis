//! Keeps embedded assets current when a frontend build changes the set of hashed files.

fn main() {
    println!("cargo:rerun-if-changed=gui/dist");
}
