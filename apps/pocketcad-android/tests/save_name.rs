//! The path chooser runs on the host too (the app crate itself is Android-only).
#[path = "../src/save_name.rs"]
mod save_name;

use std::fs;
use std::path::{Path, PathBuf};

struct TestDir(PathBuf);

impl TestDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("pocketcad-save-{name}-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn choose(dir: &Path, name: &str, sdf_folder: bool) -> PathBuf {
    save_name::choose(&[dir.to_owned()], name, sdf_folder).unwrap().into()
}

#[test]
fn a_taken_name_gets_the_next_free_number() {
    let dir = TestDir::new("numbered");
    let dir = &dir.0;
    assert_eq!(choose(dir, "Untitled.sc", false), dir.join("Untitled.sc"));
    fs::write(dir.join("Untitled.sc"), "a").unwrap();
    assert_eq!(choose(dir, "Untitled.sc", false), dir.join("Untitled 2.sc"));
    fs::write(dir.join("Untitled 2.sc"), "b").unwrap();
    assert_eq!(choose(dir, "Untitled.sc", false), dir.join("Untitled 3.sc"));
    fs::write(dir.join("README"), "c").unwrap();
    assert_eq!(choose(dir, "README", false), dir.join("README 2"));
    fs::write(dir.join(".hidden"), "d").unwrap();
    assert_eq!(choose(dir, ".hidden", false), dir.join(".hidden 2"));
    assert_eq!(fs::read(dir.join("Untitled.sc")).unwrap(), b"a");
}

#[test]
fn path_suggestions_are_single_components() {
    let dir = TestDir::new("contained");
    let dir = &dir.0;
    for (input, expected) in [("/../../Part.step", "_.._.._Part.step"), (r"C:\designs\Part.sc", "C__designs_Part.sc"), ("a\0b.sc", "a_b.sc")] {
        assert_eq!(choose(dir, input, false), dir.join(expected));
    }
    for input in ["", " ", ".", "..", "...sdf"] {
        assert_eq!(save_name::choose(std::slice::from_ref(dir), input, true).unwrap_err().kind(), std::io::ErrorKind::InvalidInput);
    }
}

#[test]
fn repeated_sdf_exports_use_distinct_final_folders() {
    let dir = TestDir::new("sdf");
    let dir = &dir.0;
    let first = choose(dir, "Rover.v1.SDF", true);
    assert_eq!(first, dir.join("Rover.v1"));
    fs::create_dir_all(first.join("meshes")).unwrap();
    fs::write(first.join("model.sdf"), b"original model").unwrap();
    fs::write(first.join("meshes/body.stl"), b"original mesh").unwrap();

    let second = choose(dir, "Rover.v1", true);
    assert_eq!(second, dir.join("Rover.v1 2"));
    fs::create_dir_all(second.join("meshes")).unwrap();
    fs::write(second.join("model.sdf"), b"new model").unwrap();
    fs::write(second.join("meshes/body.stl"), b"new mesh").unwrap();
    assert_eq!(choose(dir, "Rover.v1.sdf", true), dir.join("Rover.v1 3"));
    assert_eq!(fs::read(first.join("model.sdf")).unwrap(), b"original model");
    assert_eq!(fs::read(first.join("meshes/body.stl")).unwrap(), b"original mesh");

    let double_suffix = choose(dir, "Boat.sdf.sdf", true);
    assert_eq!(double_suffix.with_extension(""), dir.join("Boat.sdf"));
    fs::create_dir(double_suffix.with_extension("")).unwrap();
    assert_eq!(choose(dir, "Boat.sdf.sdf", true), dir.join("Boat.sdf 2"));
}

#[test]
fn unavailable_destinations_fall_back_or_report_both_errors() {
    let dir = TestDir::new("fallback");
    let external = dir.0.join("external");
    let internal = dir.0.join("internal");
    fs::write(&external, b"blocked destination").unwrap();
    let dirs = [external, internal.clone()];
    let selected = save_name::choose(&dirs, "Part.sc", false).unwrap();
    assert_eq!(Path::new(&selected), internal.join("Part.sc"));
    assert_eq!(fs::read_dir(&internal).unwrap().count(), 0);
    fs::remove_dir(&internal).unwrap();
    fs::write(&internal, b"blocked destination").unwrap();
    let error = save_name::choose(&dirs, "Part.sc", false).unwrap_err().to_string();
    assert!(error.contains("external"));
    assert!(error.contains("internal"));
    assert!(save_name::choose(&[], "Part.sc", false).is_err());
}
