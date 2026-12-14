use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

pub const MAX_FILE_BYTES: u64 = 200 * 1024 * 1024;

pub fn file_error(error: impl std::fmt::Display) -> String {
    let detail = error.to_string();
    if detail.starts_with("FILE_") {
        detail
    } else {
        format!("FILE_IO:{detail}")
    }
}

#[derive(Serialize, Deserialize, Debug, PartialEq)]
pub struct Recovery {
    pub text: String,
    pub path: Option<String>,
}

pub fn bounded_read(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "FILE_NOT_REGULAR",
        ));
    }
    if file.metadata()?.len() > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "FILE_TOO_LARGE"));
    }
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "FILE_TOO_LARGE"));
    }
    Ok(bytes)
}

/// Write and sync in the destination directory before an atomic replacement.
/// The destination is never deleted as a preparatory step.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write_using(path, |file| file.write_all(bytes))
}

/// Publish an already verified CIF under a new name. Never pass the leaf
/// through canonical_destination: following an existing symlink is forbidden.
pub fn atomic_write_new_cif(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if bytes.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "FILE_EMPTY_CIF",
        ));
    }
    atomic_write_new_cif_using(path, |file| file.write_all(bytes))
}

fn new_cif_target(path: &Path) -> io::Result<PathBuf> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidInput, "FILE_INVALID_CIF_PATH");
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(invalid)?;
    // Reject Win32 aliases, alternate data streams and device names, even
    // with an additional extension. A trailing separator or /. is not a leaf.
    let device = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let port = device
        .strip_prefix("COM")
        .or_else(|| device.strip_prefix("LPT"));
    if !path.is_absolute()
        || !path
            .as_os_str()
            .as_encoded_bytes()
            .ends_with(name.as_bytes())
        || path
            .extension()
            .is_none_or(|e| !e.eq_ignore_ascii_case("cif"))
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        || name
            .chars()
            .any(|c| c.is_control() || r#"<>:"/\|?*"#.contains(c))
        || matches!(
            device.as_str(),
            "AUX" | "CON" | "CONIN$" | "CONOUT$" | "NUL" | "PRN"
        )
        || port.is_some_and(|s| {
            matches!(
                s,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    {
        return Err(invalid());
    }
    #[cfg(windows)]
    if let Some(std::path::Component::Prefix(p)) = path.components().next() {
        use std::path::Prefix;
        if matches!(p.kind(), Prefix::DeviceNS(_) | Prefix::Verbatim(_)) {
            return Err(invalid());
        }
    }
    let parent = path.parent().ok_or_else(invalid)?;
    if !parent.is_dir() {
        return Err(invalid());
    }
    Ok(parent.canonicalize()?.join(name))
}

fn atomic_write_new_cif_using(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let path = new_cif_target(path)?;
    let parent = path.parent().expect("absolute path with file name");
    let conflict = || io::Error::new(io::ErrorKind::AlreadyExists, "FILE_ALREADY_EXISTS");
    // Early diagnostics only. A competing writer can still appear after this.
    match fs::symlink_metadata(&path) {
        Ok(_) => return Err(conflict()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut builder = tempfile::Builder::new();
    builder.prefix(".apio-cif-").rand_bytes(16);
    #[cfg(windows)]
    let mut stage = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_DELETE_ON_CLOSE;

        // Lock the staging name against writes/renames until publication.
        // The kernel removes only this name when the handle closes; do not
        // then let a second path-based cleanup delete a reused filename.
        builder.disable_cleanup(true).make_in(parent, |tmp| {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .share_mode(0)
                .custom_flags(FILE_FLAG_DELETE_ON_CLOSE)
                .open(tmp)
        })?
    };
    #[cfg(not(windows))]
    let mut stage = builder.tempfile_in(parent)?;
    write(stage.as_file_mut())?;
    stage.as_file_mut().flush()?;
    stage.as_file().sync_all()?;
    // The link creation itself is the atomic create-if-absent operation.
    // No copy, ordinary rename, or replacement fallback on unsupported FS.
    fs::hard_link(stage.path(), &path).map_err(|e| {
        if e.kind() == io::ErrorKind::AlreadyExists {
            conflict()
        } else {
            e
        }
    })
}

fn atomic_write_using(
    path: &Path,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::Builder::new()
        .prefix(".apio-save-")
        .tempfile_in(parent)?;
    if let Ok(metadata) = fs::metadata(path) {
        temporary
            .as_file()
            .set_permissions(metadata.permissions())?;
    }
    write(temporary.as_file_mut())?;
    temporary.as_file_mut().flush()?;
    temporary.as_file().sync_all()?;
    let temporary_path = temporary.into_temp_path();
    replace(&temporary_path, path)?;
    #[cfg(unix)]
    {
        // Some filesystems do not support directory syncing. The file itself was synced.
        let _ = File::open(parent).and_then(|dir| dir.sync_all());
    }
    Ok(())
}

#[cfg(windows)]
fn replace(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    // Both paths are on the same filesystem; COPY_ALLOWED is deliberately absent.
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn replace(source: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(source, destination)
}

pub fn project_path(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("aph"))
}

/// Canonicalize both an existing file and a new filename inside an existing directory.
pub fn canonical_destination(path: &Path) -> io::Result<PathBuf> {
    if path.exists() {
        return path.canonicalize();
    }
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "FILE_NAME_REQUIRED"))?;
    Ok(parent.canonicalize()?.join(name))
}

pub fn validate_project_text(text: &str) -> Result<(), String> {
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err("FILE_TOO_LARGE".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("PROJECT_INVALID_JSON:{e}"))?;
    if value.get("format").and_then(|v| v.as_str()) != Some("APIO_GRAPH_PROJECT") {
        return Err("PROJECT_INVALID_FORMAT".into());
    }
    Ok(())
}

pub fn recovery_file(directory: &Path) -> PathBuf {
    directory.join("recovery.json")
}

pub fn write_recovery_at(directory: &Path, recovery: &Recovery) -> Result<(), String> {
    validate_project_text(&recovery.text)?;
    fs::create_dir_all(directory).map_err(file_error)?;
    let bytes = serde_json::to_vec(recovery).map_err(|e| format!("RECOVERY_INVALID:{e}"))?;
    atomic_write(&recovery_file(directory), &bytes).map_err(file_error)
}

pub fn read_recovery_at(directory: &Path) -> Result<Option<Recovery>, String> {
    let path = recovery_file(directory);
    if !path.exists() {
        return Ok(None);
    }
    // JSON escaping can expand a valid project string up to six times.
    let bytes = bounded_read(&path, MAX_FILE_BYTES * 6 + 64 * 1024).map_err(file_error)?;
    let recovery: Recovery =
        serde_json::from_slice(&bytes).map_err(|e| format!("RECOVERY_INVALID:{e}"))?;
    validate_project_text(&recovery.text)?;
    Ok(Some(recovery))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exists_error(error: io::Error) {
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(file_error(error), "FILE_ALREADY_EXISTS");
    }

    #[test]
    fn new_cif_never_replaces_an_existing_file_or_hard_link() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("original.cif");
        let alias = dir.path().join("copy.CIF");
        fs::write(&original, b"original").unwrap();
        fs::hard_link(&original, &alias).unwrap();
        for path in [&original, &alias] {
            exists_error(atomic_write_new_cif(path, b"other").unwrap_err());
            assert_eq!(fs::read(path).unwrap(), b"original");
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn new_cif_target_created_while_staging_wins_without_clobber() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("raced.cif");
        let error = atomic_write_new_cif_using(&path, |stage| {
            stage.write_all(b"generated")?;
            fs::write(&path, b"concurrent creator")
        })
        .unwrap_err();
        exists_error(error);
        assert_eq!(fs::read(path).unwrap(), b"concurrent creator");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn new_cif_only_one_writer_publishes_all_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Модель.CiF");
        let start = std::sync::Barrier::new(4);
        let write = |v| {
            start.wait();
            (v, atomic_write_new_cif(&path, &vec![v; 65536]))
        };
        let winners: Vec<_> = std::thread::scope(|s| {
            let writers: Vec<_> = (1..=4).map(|v| s.spawn(move || write(v))).collect();
            writers
                .into_iter()
                .filter_map(|thread| {
                    let (v, result) = thread.join().unwrap();
                    match result {
                        Ok(()) => Some(v),
                        Err(error) => {
                            exists_error(error);
                            None
                        }
                    }
                })
                .collect()
        });
        assert_eq!(winners.len(), 1);
        assert_eq!(fs::read(path).unwrap(), vec![winners[0]; 65536]);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn new_cif_never_exposes_partial_output_and_cleans_failed_staging() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("assembled.cif");
        let error = atomic_write_new_cif_using(&path, |stage| {
            stage.write_all(b"partial")?;
            assert!(!path.try_exists()?);
            assert_eq!(fs::read_dir(dir.path())?.count(), 1);
            Err(io::ErrorKind::StorageFull.into())
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        atomic_write_new_cif_using(&path, |stage| {
            stage.write_all(b"data_test\r\n")?;
            assert!(!path.try_exists()?);
            stage.write_all(b"_cell_length_a 8\r\n")
        })
        .unwrap();
        assert_eq!(
            fs::read(path).unwrap(),
            b"data_test\r\n_cell_length_a 8\r\n"
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn new_cif_requires_a_real_new_cif_leaf_in_an_existing_directory() {
        let dir = tempfile::tempdir().unwrap();
        let child = dir.path().join("folder.cif");
        fs::create_dir(&child).unwrap();
        exists_error(atomic_write_new_cif(&child, b"x").unwrap_err());
        let target = dir.path().join("model.cif");
        assert!(atomic_write_new_cif(&target, b"").is_err());
        assert!(atomic_write_new_cif(Path::new("relative.cif"), b"x").is_err());
        for name in [
            "wrong.aph",
            "empty",
            ".cif",
            "part.cif.",
            "part.cif ",
            "base.cif:alt.cif",
            "absent/model.cif",
            "model.cif/",
            "model.cif/.",
            "NUL.cif",
            "con .old.cif",
            "cOm1.cif",
            "LPT².cif",
            "PRN.backup.cif",
        ] {
            let e = atomic_write_new_cif(&dir.path().join(name), b"x").unwrap_err();
            assert_eq!(file_error(e), "FILE_INVALID_CIF_PATH", "{name}");
        }
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(windows)]
    #[test]
    fn new_cif_refuses_case_alias_and_locks_staging_against_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.cif");
        atomic_write_new_cif_using(&path, |stage| {
            stage.write_all(b"original")?;
            let temp = fs::read_dir(dir.path())?.next().unwrap()?.path();
            assert!(fs::rename(&temp, dir.path().join("swapped")).is_err());
            assert!(fs::write(&temp, b"changed").is_err());
            Ok(())
        })
        .unwrap();
        let alias = dir.path().join("TEST.CIF");
        if alias.try_exists().unwrap() {
            exists_error(atomic_write_new_cif(&alias, b"replacement").unwrap_err());
        }
        assert_eq!(fs::read(&path).unwrap(), b"original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn new_cif_rejects_symbolic_links_even_if_dangling() {
        #[cfg(unix)]
        use std::os::unix::fs::symlink;
        #[cfg(windows)]
        use std::os::windows::fs::symlink_file as symlink;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("link.cif");
        let source = dir.path().join("source.cif");
        let result = symlink(&source, &path);
        #[cfg(windows)]
        if result
            .as_ref()
            .is_err_and(|e| e.raw_os_error() == Some(1314))
        {
            eprintln!("Windows symlink fixture unavailable (ERROR_PRIVILEGE_NOT_HELD)");
            return;
        }
        result.unwrap();
        exists_error(atomic_write_new_cif(&path, b"new").unwrap_err());
        assert!(!source.try_exists().unwrap());
        fs::write(&source, b"original").unwrap();
        exists_error(atomic_write_new_cif(&path, b"new").unwrap_err());
        assert!(fs::symlink_metadata(path).unwrap().is_symlink());
        assert_eq!(fs::read(source).unwrap(), b"original");
    }

    #[test]
    fn replacement_and_creation_are_complete() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.aph");
        atomic_write(&path, b"original").unwrap();
        atomic_write(&path, b"replacement").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"replacement");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn failed_write_leaves_original_and_removes_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.aph");
        fs::write(&path, b"readable original").unwrap();
        let error = atomic_write_using(&path, |file| {
            file.write_all(b"incomplete replacement")?;
            Err(io::Error::new(
                io::ErrorKind::StorageFull,
                "simulated disk full",
            ))
        });
        assert!(error.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"readable original");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn replacement_failure_does_not_delete_destination() {
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("directory.aph");
        fs::create_dir(&destination).unwrap();
        fs::write(destination.join("keep"), b"original").unwrap();
        assert!(atomic_write(&destination, b"replacement").is_err());
        assert_eq!(fs::read(destination.join("keep")).unwrap(), b"original");
    }

    #[cfg(windows)]
    #[test]
    fn locked_project_survives_a_failed_windows_replacement() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("project.aph");
        let original = include_bytes!("../../examples/example.aph");
        fs::write(&path, original).unwrap();
        let lock = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        assert!(atomic_write(&path, b"replacement").is_err());
        drop(lock);
        assert_eq!(fs::read(&path).unwrap(), original);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn recovery_round_trip_keeps_complete_project_and_original_path() {
        let dir = tempfile::tempdir().unwrap();
        let recovery = Recovery {
            text: include_str!("../../examples/example.aph").to_string(),
            path: Some("C:/experiments/Опыт.aph".into()),
        };
        write_recovery_at(dir.path(), &recovery).unwrap();
        assert_eq!(read_recovery_at(dir.path()).unwrap(), Some(recovery));
    }

    #[test]
    fn read_is_bounded_and_rejects_directories() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.csv");
        fs::write(&path, b"123456").unwrap();
        assert!(bounded_read(&path, 5).is_err());
        assert!(bounded_read(dir.path(), 10).is_err());
        assert_eq!(bounded_read(&path, 6).unwrap(), b"123456");
    }
}
