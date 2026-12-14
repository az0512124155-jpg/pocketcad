//! Resolve the Android name dialog result without overwriting an existing export.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub(crate) fn choose(dirs: &[PathBuf], suggestion: &str, sdf_folder: bool) -> io::Result<String> {
    let safe_name: String = suggestion
        .trim()
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*') { '_' } else { c })
        .collect();
    let name = Path::new(&safe_name);
    let name = if sdf_folder && has_sdf_extension(name) { name.with_extension("") } else { name.to_path_buf() };
    let mut components = name.components();
    if !matches!((components.next(), components.next()), (Some(Component::Normal(_)), None)) {
        return Err(io::Error::new(ErrorKind::InvalidInput, "missing file name"));
    }

    let mut errors = Vec::new();
    for dir in dirs {
        match free_path(dir, &name, sdf_folder) {
            Ok(path) => return Ok(path),
            Err(error) => errors.push(format!("{}: {error}", dir.display())),
        }
    }
    if errors.is_empty() {
        return Err(io::Error::new(ErrorKind::NotFound, "no Android save folder is available"));
    }
    Err(io::Error::other(errors.join("\n")))
}

fn has_sdf_extension(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("sdf"))
}

fn free_path(dir: &Path, name: &Path, sdf_folder: bool) -> io::Result<String> {
    fs::create_dir_all(dir)?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::new(ErrorKind::NotADirectory, "save folder is not a directory"));
    }
    check_writable(dir)?;

    let stem = if sdf_folder { name.as_os_str() } else { name.file_stem().unwrap_or(name.as_os_str()) };
    for number in 1..=1000 {
        let mut candidate = if number == 1 {
            dir.join(name)
        } else {
            let mut numbered = stem.to_os_string();
            numbered.push(format!(" {number}"));
            if let Some(ext) = name.extension().filter(|_| !sdf_folder) {
                numbered.push(".");
                numbered.push(ext);
            }
            dir.join(numbered)
        };
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // The engine strips one .sdf suffix. If the final name still has one,
                // add it back to the command path so the checked folder is the one it writes.
                if sdf_folder && has_sdf_extension(&candidate) {
                    candidate.as_mut_os_string().push(".sdf");
                }
                return candidate.into_os_string().into_string().map_err(|_| io::Error::new(ErrorKind::InvalidData, "save path is not valid UTF-8"));
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "no free name in the save folder"))
}

/// Test that we can create an entry before giving the engine a destination.
fn check_writable(dir: &Path) -> io::Result<()> {
    static NEXT_PROBE: AtomicU32 = AtomicU32::new(0);
    for _ in 0..100 {
        let sequence = NEXT_PROBE.fetch_add(1, Ordering::Relaxed);
        let probe = dir.join(format!(".pocketcad-save-probe-{}-{sequence}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&probe) {
            Ok(file) => {
                drop(file);
                return fs::remove_file(probe);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "cannot create a save permission check"))
}
