//! Puts the icon next to the executable, where the app loads it from.

use std::path::Path;
use std::{env, fs};

fn main() {
    println!("cargo::rerun-if-changed=assets/cdisplay.ico");
    // Cargo builds the executable three folders above the output of this script.
    let output = env::var("OUT_DIR").unwrap();
    let folder = Path::new(&output).ancestors().nth(3).unwrap();
    fs::copy("assets/cdisplay.ico", folder.join("cdisplay.ico")).unwrap();
}
