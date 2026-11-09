//! Builds every Airwindows effect from airwin2rack (the submodule airwin/airwin2rack), with
//! cpp/shim.cpp's C interface to its registry, and writes each effect's documentation, Chris
//! Johnson's post about it (airwin2rack's res/awpdoc), into a table for src/lib.rs.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

fn main() {
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let upstream = root.join("airwin2rack");
    let src = upstream.join("src");
    let effects = src.join("autogen_airwin");
    if !effects.is_dir() {
        panic!(
            "airwin/airwin2rack is empty: it is a git submodule. Run `git submodule update --init` in the \
             CalmSynth checkout."
        );
    }

    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").warnings(false).include(&src).define("_USE_MATH_DEFINES", None);
    // Optimised in every profile: the effects run a sample at a time, and unoptimised they are
    // far slower than the rest of an unoptimised build.
    build.opt_level(2).debug(false);
    let rand = root.join("cpp").join("rand.h");
    if build.get_compiler().is_like_msvc() {
        build.flag(format!("/FI{}", rand.display())).flag("/EHsc").flag("/bigobj");
    } else {
        build.flag("-include").flag(rand.to_str().unwrap());
    }
    build.file(root.join("cpp").join("shim.cpp"));
    build.file(src.join("airwin_consolidated_base.cpp"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(&effects)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "cpp"))
        .collect();
    files.sort();
    // The effects whose hiss counters are static, one pair for the whole process, are built from
    // a copy whose counters are the instance's own (cpp/rand.h); the rest as they are.
    let patched = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("patched");
    std::fs::create_dir_all(&patched).unwrap();
    build.include(&effects);
    for file in &mut files {
        let text = std::fs::read_to_string(&*file).unwrap();
        if text.contains("static int noisesourceL") {
            let text = text
                .replace("static int noisesourceL = 0;", "int &noisesourceL = calmsynth_airwin_noise(0);")
                .replace("static int noisesourceR = 850010;", "int &noisesourceR = calmsynth_airwin_noise(1);");
            assert!(
                !text.contains("static int noisesource"),
                "{} has a static counter not made the instance's",
                file.display()
            );
            let copy = patched.join(file.file_name().unwrap());
            std::fs::write(&copy, text).unwrap();
            *file = copy;
        }
    }
    build.files(&files);
    build.compile("calmsynth_airwin");

    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-changed={}", src.join("ModuleAdd.h").display());
    println!("cargo:rerun-if-changed={}", effects.display());

    write_docs(&upstream.join("res").join("awpdoc"));
}

/// `docs.rs` in OUT_DIR: `DOCS`, each effect's name and its documentation file, included.
fn write_docs(folder: &Path) {
    let mut docs: Vec<(String, PathBuf)> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "txt"))
        .map(|path| (path.file_stem().unwrap().to_string_lossy().into_owned(), path))
        .collect();
    docs.sort();
    let mut out = String::from("/// Each effect's documentation by its name.\npub static DOCS: &[(&str, &str)] = &[\n");
    for (name, path) in &docs {
        writeln!(out, "    ({name:?}, include_str!({:?})),", path.display().to_string()).unwrap();
    }
    out.push_str("];\n");
    let to = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("docs.rs");
    std::fs::write(to, out).unwrap();
    println!("cargo:rerun-if-changed={}", folder.display());
}
