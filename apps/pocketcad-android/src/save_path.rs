use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

/// Save As has no picker on Android. Keep suggestions in the app folder and
/// choose a new name when a file or export directory already exists.
pub(crate) fn choose(dir: &Path, suggestion: &str) -> io::Result<String> {
    let name = suggestion.trim().replace(['/', '\\', '\0', ':'], "_");
    let name = Path::new(&name);
    let Some(stem) = name.file_stem().and_then(|stem| stem.to_str()) else {
        return Err(io::Error::new(ErrorKind::InvalidInput, "missing file name"));
    };
    let extension = name.extension().and_then(|extension| extension.to_str());
    fs::create_dir_all(dir)?;
    if !fs::symlink_metadata(dir)?.is_dir() {
        return Err(io::Error::new(ErrorKind::NotADirectory, "save folder is not a directory"));
    }

    for number in 0..1000 {
        let candidate = if number == 0 {
            dir.join(name)
        } else if let Some(extension) = extension {
            dir.join(format!("{stem} ({number}).{extension}"))
        } else {
            dir.join(format!("{stem} ({number})"))
        };
        match fs::symlink_metadata(&candidate) {
            Ok(_) => continue,
            Err(error) if error.kind() == ErrorKind::NotFound => {
                return candidate.into_os_string().into_string().map_err(|_| io::Error::new(ErrorKind::InvalidData, "save path is not valid UTF-8"));
            }
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(ErrorKind::AlreadyExists, "no free name in the save folder"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offered_paths_stay_in_the_save_folder_and_keep_existing_files() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("pocketcad-save-path-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let existing = dir.join("Part.step");
        fs::write(&existing, b"original")?;
        let existing_folder = dir.join("Assembly");
        fs::create_dir(&existing_folder)?;

        assert_eq!(Path::new(&choose(&dir, "Part.step")?), dir.join("Part (1).step"));
        assert_eq!(Path::new(&choose(&dir, "Assembly")?), dir.join("Assembly (1)"));
        assert_eq!(Path::new(&choose(&dir, "/../../Part.step")?), dir.join("_.._.._Part.step"));
        assert_eq!(Path::new(&choose(&dir, r"C:\designs\Part.sc")?), dir.join("C__designs_Part.sc"));
        assert!(matches!(choose(&dir, ".."), Err(error) if error.kind() == ErrorKind::InvalidInput));
        assert_eq!(fs::read(&existing)?, b"original");

        fs::remove_dir(&existing_folder)?;
        fs::remove_file(&existing)?;
        fs::remove_dir(&dir)
    }
}
