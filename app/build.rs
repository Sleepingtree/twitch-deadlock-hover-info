//! Puts the heroes' pictures for the settings window (../data/heroes, which git doesn't have) and the
//! exe's icon into the app.

use std::fmt::Write;
use std::path::Path;

fn main() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../data/heroes");
    println!("cargo::rerun-if-changed={}", folder.display());
    println!("cargo::rerun-if-changed=icon.ico");
    let mut list = String::from("&[\n");
    let files = std::fs::read_dir(&folder).into_iter().flatten().flatten().map(|file| file.path());
    let mut heroes: Vec<_> = files.filter_map(|path| Some((path.file_stem()?.to_str()?.parse::<u32>().ok()?, path))).collect();
    heroes.sort();
    if heroes.is_empty() {
        println!("cargo::warning=no hero pictures: `bun run fetch:icons` in extension/ gets them");
    }
    for (id, path) in heroes {
        writeln!(list, "    ({id}, include_bytes!({:?})),", path.display().to_string()).unwrap();
    }
    list.push(']');
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("heroes.rs"), list).unwrap();

    let mut exe = winresource::WindowsResource::new();
    exe.set_icon("icon.ico").set("ProductName", "Deadlock Tooltips").set("FileDescription", "Deadlock Tooltips");
    exe.compile().unwrap();
}
