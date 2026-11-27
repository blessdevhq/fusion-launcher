//! Handle-bound filesystem guards and non-destructive publication primitives.

use std::fs;
use std::path::{Component, Path};

pub(crate) struct DirectoryProtection {
    #[cfg(windows)]
    _guards: Vec<fs::File>,
}

/// Keeps every ancestor and the directory itself from being renamed or
/// replaced while an output is opened and written below it.
pub(crate) fn lock_plain_directory(path: &Path) -> Result<DirectoryProtection, String> {
    #[cfg(windows)]
    {
        Ok(DirectoryProtection {
            _guards: windows_identity::lock_directory(path)?,
        })
    }
    #[cfg(not(windows))]
    {
        validate_plain_path(path)?;
        if !path.is_dir() {
            return Err("Output parent is not a directory.".into());
        }
        Ok(DirectoryProtection {})
    }
}

/// Retains a single-handle lock on a written partial file before atomic publication.
/// Callers can publish or delete using the exact same file descriptor.
pub(crate) fn open_publication_file(path: &Path) -> Result<fs::File, String> {
    validate_plain_path(path)?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .access_mode(0x80000000 | 0x10000) // GENERIC_READ | DELETE
            .share_mode(1) // Deny writers and source replacement.
            .custom_flags(0x00200000) // OPEN_REPARSE_POINT
            .open(path)
            .map_err(|error| error.to_string())
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        Err("Handle-bound publication is only supported on Windows.".into())
    }
}

/// Publishes the exact retained file descriptor without replacing any existing destination.
pub(crate) fn publish_rename_no_replace(file: &fs::File, destination: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_identity::publish_rename_no_replace(file, destination)
    }
    #[cfg(not(windows))]
    {
        let _ = (file, destination);
        Err("Handle-bound publication is only supported on Windows.".into())
    }
}

/// Deletes the exact retained descriptor, never a second lookup of its path.
pub(crate) fn delete_open_file(file: &fs::File) -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_identity::delete_open_file(file)
    }
    #[cfg(not(windows))]
    {
        let _ = file;
        Err("Handle-bound deletion is only supported on Windows.".into())
    }
}

fn validate_plain_path(path: &Path) -> Result<(), String> {
    if !path.is_absolute()
        || path
            .components()
            .any(|part| matches!(part, Component::ParentDir))
    {
        return Err("Installation path must be absolute and have no traversal.".into());
    }
    for ancestor in path.ancestors() {
        let metadata = fs::symlink_metadata(ancestor).map_err(|error| error.to_string())?;
        if metadata.file_type().is_symlink() || is_reparse_point(&metadata) {
            return Err(format!(
                "Installation path contains a link: {}",
                ancestor.display()
            ));
        }
    }
    Ok(())
}

#[cfg(windows)]
fn is_reparse_point(metadata: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    metadata.file_attributes() & 0x400 != 0
}

#[cfg(not(windows))]
fn is_reparse_point(_: &fs::Metadata) -> bool {
    false
}

#[cfg(windows)]
mod windows_identity {
    use super::*;

    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;

    const BACKUP_SEMANTICS: u32 = 0x02000000;
    const OPEN_REPARSE_POINT: u32 = 0x00200000;
    const FILE_READ_ATTRIBUTES: u32 = 0x80;
    const FILE_READ_DATA_OR_LIST_DIRECTORY: u32 = 0x1;
    const SHARE_READ_WRITE: u32 = 0x1 | 0x2;

    #[repr(C)]
    #[derive(Default)]
    struct FileInformation {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetFileInformationByHandle(
            handle: *mut std::ffi::c_void,
            information: *mut FileInformation,
        ) -> i32;
        fn SetFileInformationByHandle(
            handle: *mut std::ffi::c_void,
            class: i32,
            information: *const std::ffi::c_void,
            size: u32,
        ) -> i32;
    }

    fn open(path: &Path) -> Result<fs::File, String> {
        fs::OpenOptions::new()
            .read(true)
            .access_mode(FILE_READ_ATTRIBUTES | FILE_READ_DATA_OR_LIST_DIRECTORY)
            .share_mode(SHARE_READ_WRITE)
            .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
            .open(path)
            .map_err(|error| format!("Cannot lock {}: {error}", path.display()))
    }

    fn reject_reparse(file: &fs::File) -> Result<(), String> {
        let mut information = FileInformation::default();
        // SAFETY: valid live file handle and correctly laid out writable structure.
        if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) } == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if information.attributes & 0x400 != 0 {
            return Err("Filesystem entry is a reparse point.".into());
        }
        Ok(())
    }

    pub(super) fn publish_rename_no_replace(
        file: &fs::File,
        destination: &Path,
    ) -> Result<(), String> {
        use std::os::windows::ffi::OsStrExt;
        if !file.metadata().map_err(|e| e.to_string())?.is_file() {
            return Err("Publication source is not a regular file.".into());
        }
        reject_reparse(file)?;
        let parent = destination
            .parent()
            .ok_or("Publication destination has no parent.")?;
        let name = destination
            .file_name()
            .ok_or("Publication destination has no filename.")?;
        let _guards = lock_directory(parent)?;
        let destination = parent.canonicalize().map_err(|e| e.to_string())?.join(name);
        let name = destination.as_os_str().encode_wide().collect::<Vec<_>>();
        #[repr(C)]
        struct RenameInformation {
            replace_if_exists: u32,
            root_directory: *mut std::ffi::c_void,
            file_name_length: u32,
            file_name: [u16; 0],
        }
        let offset = std::mem::offset_of!(RenameInformation, file_name);
        let bytes = name
            .len()
            .checked_mul(2)
            .ok_or("Publication path is too long.")?;
        let length = offset
            .checked_add(bytes)
            .and_then(|length| length.checked_add(std::mem::size_of::<u16>()))
            .ok_or("Publication path is too long.")?;
        let size = u32::try_from(length).map_err(|_| "Publication path is too long.")?;
        let mut buffer = vec![0usize; length.div_ceil(std::mem::size_of::<usize>())];
        let information = buffer.as_mut_ptr().cast::<RenameInformation>();
        // SAFETY: aligned allocation covers the header, UTF-16 name and NUL terminator,
        // and remains live through the synchronous kernel call.
        let success = unsafe {
            (*information).replace_if_exists = 0;
            (*information).root_directory = std::ptr::null_mut();
            (*information).file_name_length = bytes as u32;
            std::ptr::copy_nonoverlapping(
                name.as_ptr(),
                buffer.as_mut_ptr().cast::<u8>().add(offset).cast::<u16>(),
                name.len(),
            );
            buffer
                .as_mut_ptr()
                .cast::<u8>()
                .add(offset)
                .cast::<u16>()
                .add(name.len())
                .write(0);
            SetFileInformationByHandle(file.as_raw_handle(), 3, information.cast(), size)
        };
        if success == 0 {
            return Err(format!(
                "Failed to publish without overwriting files: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    pub(super) fn delete_open_file(file: &fs::File) -> Result<(), String> {
        reject_reparse(file)?;
        let delete_file: i32 = 1;
        // SAFETY: the retained descriptor has DELETE access, and class 4 takes
        // FILE_DISPOSITION_INFO containing exactly one Windows BOOL.
        if unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                4,
                std::ptr::from_ref(&delete_file).cast(),
                std::mem::size_of_val(&delete_file) as u32,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        Ok(())
    }

    pub(super) fn lock_directory(path: &Path) -> Result<Vec<fs::File>, String> {
        let mut parents = path.ancestors().collect::<Vec<_>>();
        parents.reverse();
        let mut guards = Vec::new();
        for ancestor in parents {
            let guard = open(ancestor)?;
            reject_reparse(&guard)?;
            if !guard.metadata().map_err(|e| e.to_string())?.is_dir() {
                return Err("Output ancestor is not a directory.".into());
            }
            guards.push(guard);
        }
        Ok(guards)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn publication_never_replaces_existing_file_and_deletes_open_descriptor() {
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let partial = dir.path().join("partial.tmp");
        let existing = dir.path().join("existing.bin");
        let target = dir.path().join("published.bin");
        fs::write(&partial, b"new-bytes").unwrap();
        fs::write(&existing, b"keep-existing").unwrap();

        let file = open_publication_file(&partial).unwrap();
        assert!(publish_rename_no_replace(&file, &existing).is_err());
        assert_eq!(fs::read(&existing).unwrap(), b"keep-existing");
        publish_rename_no_replace(&file, &target).unwrap();
        drop(file);
        assert!(!partial.exists());
        assert_eq!(fs::read(&target).unwrap(), b"new-bytes");

        let to_delete = open_publication_file(&target).unwrap();
        delete_open_file(&to_delete).unwrap();
        drop(to_delete);
        assert!(!target.exists());
    }

    #[cfg(windows)]
    #[test]
    fn directory_lock_rejects_junctions() {
        use std::os::windows::process::CommandExt;
        let dir = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let outside = tempfile::tempdir_in(std::env::current_dir().unwrap()).unwrap();
        let junction = dir.path().join("junction");
        let status = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(&junction)
            .arg(outside.path())
            .creation_flags(0x08000000)
            .output()
            .unwrap();
        assert!(status.status.success());
        assert!(lock_plain_directory(&junction).is_err());
        fs::remove_dir(junction).unwrap();
    }
}
