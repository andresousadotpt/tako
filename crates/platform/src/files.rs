use std::ffi::{CString, OsStr, OsString};
use std::fs::{File, FileTimes, Metadata, Permissions};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

use libc::{c_int, mode_t};

#[cfg(target_os = "macos")]
const FOLLOW_NO_LINK: c_int = libc::O_NOFOLLOW_ANY;
#[cfg(not(target_os = "macos"))]
const FOLLOW_NO_LINK: c_int = libc::O_NOFOLLOW;

pub type Mode = mode_t;

const ONLY_YOU: Mode = 0o600;
const NEW_FOLDER: mode_t = 0o777;
const PERMISSION_BITS: u32 = 0o7777;
const LONGEST_LINK: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    ReadAndWrite,
}

pub struct Folder {
    folder: File,
}

#[derive(Debug)]
pub enum Found {
    Nothing,
    File(File),
    Link(PathBuf),
    Other,
}

impl Folder {
    pub fn open(path: &Path) -> io::Result<Folder> {
        let path = c_string(path.as_os_str())?;
        let flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC | FOLLOW_NO_LINK;
        let opened = unsafe { libc::open(path.as_ptr(), flags) };
        Ok(Folder {
            folder: file(opened)?,
        })
    }

    pub fn open_file(&self, name: &OsStr, access: Access) -> io::Result<File> {
        let access = match access {
            Access::Read => libc::O_RDONLY,
            Access::ReadAndWrite => libc::O_RDWR,
        };
        self.open_at(name, access | libc::O_NONBLOCK)
    }

    pub fn create_file(&self, name: &OsStr) -> io::Result<File> {
        self.open_at(name, libc::O_RDWR | libc::O_CREAT | libc::O_EXCL)
    }

    pub fn create_file_with(&self, name: &OsStr, mode: Mode) -> io::Result<File> {
        let flags = libc::O_RDWR | libc::O_CREAT | libc::O_EXCL;
        self.open_with_mode(name, flags, mode)
    }

    pub fn create_link(&self, name: &OsStr, target: &Path) -> io::Result<()> {
        let (name, target) = (c_string(name)?, c_string(target.as_os_str())?);
        done(unsafe { libc::symlinkat(target.as_ptr(), self.folder.as_raw_fd(), name.as_ptr()) })
    }

    pub fn find(&self, name: &OsStr) -> io::Result<Found> {
        match self.open_file(name, Access::Read) {
            Ok(file) if file.metadata()?.is_file() => Ok(Found::File(file)),
            Ok(_) => Ok(Found::Other),
            Err(error) => match error.raw_os_error() {
                Some(libc::ENOENT) => Ok(Found::Nothing),
                Some(libc::ELOOP) => self.read_link(name).map(Found::Link),
                Some(libc::ENXIO | libc::EOPNOTSUPP) => Ok(Found::Other),
                _ => Err(error),
            },
        }
    }

    fn read_link(&self, name: &OsStr) -> io::Result<PathBuf> {
        let name = c_string(name)?;
        let mut target = vec![0_u8; LONGEST_LINK];
        let folder = self.folder.as_raw_fd();
        let read = unsafe {
            libc::readlinkat(
                folder,
                name.as_ptr(),
                target.as_mut_ptr().cast(),
                target.len(),
            )
        };
        let length = usize::try_from(read).map_err(|_| io::Error::last_os_error())?;
        target.truncate(length);
        Ok(PathBuf::from(OsString::from_vec(target)))
    }

    pub fn metadata(&self) -> io::Result<Metadata> {
        self.folder.metadata()
    }

    pub fn open_folder(&self, name: &OsStr) -> io::Result<Folder> {
        Ok(Folder {
            folder: self.open_at(name, libc::O_RDONLY | libc::O_DIRECTORY)?,
        })
    }

    pub fn create_folder(&self, name: &OsStr) -> io::Result<()> {
        self.create_folder_with(name, NEW_FOLDER)
    }

    pub fn create_folder_with(&self, name: &OsStr, mode: Mode) -> io::Result<()> {
        let name = c_string(name)?;
        done(unsafe { libc::mkdirat(self.folder.as_raw_fd(), name.as_ptr(), mode) })
    }

    #[cfg(target_os = "macos")]
    pub fn rename_to_a_free_name(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        let (from, to) = (c_string(from)?, c_string(to)?);
        let folder = self.folder.as_raw_fd();
        let only_if_free = libc::RENAME_EXCL;
        done(unsafe {
            libc::renameatx_np(folder, from.as_ptr(), folder, to.as_ptr(), only_if_free)
        })
    }

    #[cfg(not(target_os = "macos"))]
    pub fn rename_to_a_free_name(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        let (old, new) = (c_string(from)?, c_string(to)?);
        let folder = self.folder.as_raw_fd();
        done(unsafe { libc::linkat(folder, old.as_ptr(), folder, new.as_ptr(), 0) })?;
        self.remove(from)
    }

    #[cfg(target_os = "macos")]
    pub fn move_to_a_free_name(&self, from: &OsStr, into: &Folder, to: &OsStr) -> io::Result<()> {
        let (from, to) = (c_string(from)?, c_string(to)?);
        let (folder, into) = (self.folder.as_raw_fd(), into.folder.as_raw_fd());
        let only_if_free = libc::RENAME_EXCL;
        done(unsafe { libc::renameatx_np(folder, from.as_ptr(), into, to.as_ptr(), only_if_free) })
    }

    #[cfg(target_os = "linux")]
    pub fn move_to_a_free_name(&self, from: &OsStr, into: &Folder, to: &OsStr) -> io::Result<()> {
        let (from, to) = (c_string(from)?, c_string(to)?);
        let (folder, into) = (self.folder.as_raw_fd(), into.folder.as_raw_fd());
        let only_if_free = libc::RENAME_NOREPLACE;
        done(unsafe { libc::renameat2(folder, from.as_ptr(), into, to.as_ptr(), only_if_free) })
    }

    #[cfg(target_os = "macos")]
    pub fn swap(&self, one: &OsStr, other: &OsStr) -> io::Result<()> {
        let (one, other) = (c_string(one)?, c_string(other)?);
        let folder = self.folder.as_raw_fd();
        done(unsafe {
            libc::renameatx_np(
                folder,
                one.as_ptr(),
                folder,
                other.as_ptr(),
                libc::RENAME_SWAP,
            )
        })
    }

    #[cfg(target_os = "linux")]
    pub fn swap(&self, one: &OsStr, other: &OsStr) -> io::Result<()> {
        let (one, other) = (c_string(one)?, c_string(other)?);
        let folder = self.folder.as_raw_fd();
        done(unsafe {
            libc::renameat2(
                folder,
                one.as_ptr(),
                folder,
                other.as_ptr(),
                libc::RENAME_EXCHANGE,
            )
        })
    }

    pub fn rename(&self, from: &OsStr, to: &OsStr) -> io::Result<()> {
        let (from, to) = (c_string(from)?, c_string(to)?);
        let folder = self.folder.as_raw_fd();
        done(unsafe { libc::renameat(folder, from.as_ptr(), folder, to.as_ptr()) })
    }

    pub fn remove(&self, name: &OsStr) -> io::Result<()> {
        self.unlink(name, 0)
    }

    pub fn remove_empty_folder(&self, name: &OsStr) -> io::Result<()> {
        self.unlink(name, libc::AT_REMOVEDIR)
    }

    fn unlink(&self, name: &OsStr, flags: c_int) -> io::Result<()> {
        let name = c_string(name)?;
        done(unsafe { libc::unlinkat(self.folder.as_raw_fd(), name.as_ptr(), flags) })
    }

    pub fn flush(&self) -> io::Result<()> {
        self.folder.sync_all()
    }

    pub fn write_out(&self) -> io::Result<()> {
        write_out(&self.folder)
    }

    pub fn flush_the_disk(&self) -> io::Result<()> {
        self.write_out()?;
        match self.folder.sync_all() {
            Err(error) if knows_no_full_flush(&error) => Ok(()),
            flushed => flushed,
        }
    }

    pub fn copy_permissions_to(&self, copy: &Folder) -> io::Result<()> {
        copy_permissions(&self.folder, &copy.folder)?;
        copy_times(&self.folder, &copy.folder)
    }

    pub fn set_mode(&self, mode: Mode) -> io::Result<()> {
        let mode = Permissions::from_mode(u32::from(mode));
        self.folder.set_permissions(mode)
    }

    fn open_at(&self, name: &OsStr, flags: c_int) -> io::Result<File> {
        self.open_with_mode(name, flags, ONLY_YOU)
    }

    fn open_with_mode(&self, name: &OsStr, flags: c_int, mode: Mode) -> io::Result<File> {
        let name = c_string(name)?;
        let flags = flags | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let folder = self.folder.as_raw_fd();
        file(unsafe { libc::openat(folder, name.as_ptr(), flags, libc::c_uint::from(mode)) })
    }
}

pub fn copy_permissions(from: &File, to: &File) -> io::Result<()> {
    let old = from.metadata()?;
    let new = to.metadata()?;
    if (old.uid(), old.gid()) != (new.uid(), new.gid()) {
        done(unsafe { libc::fchown(to.as_raw_fd(), old.uid(), old.gid()) })?;
    }
    copy_attributes(from, to)?;
    to.set_permissions(Permissions::from_mode(permissions_of(&old)))
}

pub fn copy_times(from: &File, to: &File) -> io::Result<()> {
    let old = from.metadata()?;
    let times = FileTimes::new()
        .set_modified(old.modified()?)
        .set_accessed(old.accessed()?);
    to.set_times(times)
}

pub fn permissions_of(metadata: &Metadata) -> u32 {
    metadata.permissions().mode() & PERMISSION_BITS
}

pub fn write_out(file: &File) -> io::Result<()> {
    done(unsafe { libc::fsync(file.as_raw_fd()) })
}

fn knows_no_full_flush(error: &io::Error) -> bool {
    matches!(
        error.raw_os_error(),
        Some(libc::ENOTSUP | libc::EINVAL | libc::ENOTTY)
    )
}

pub fn is_locked(file: &File) -> bool {
    file.metadata().is_ok_and(|metadata| has_lock(&metadata))
}

#[cfg(target_os = "macos")]
fn has_lock(metadata: &std::fs::Metadata) -> bool {
    use std::os::macos::fs::MetadataExt;
    metadata.st_flags() & (libc::UF_IMMUTABLE | libc::SF_IMMUTABLE) != 0
}

#[cfg(not(target_os = "macos"))]
fn has_lock(_: &std::fs::Metadata) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn copy_attributes(from: &File, to: &File) -> io::Result<()> {
    let copied = done(unsafe {
        libc::fcopyfile(
            from.as_raw_fd(),
            to.as_raw_fd(),
            std::ptr::null_mut(),
            libc::COPYFILE_ACL | libc::COPYFILE_XATTR,
        )
    });
    match copied {
        Err(error) if error.raw_os_error() == Some(libc::ENOTSUP) => Ok(()),
        copied => copied,
    }
}

#[cfg(not(target_os = "macos"))]
fn copy_attributes(_: &File, _: &File) -> io::Result<()> {
    Ok(())
}

pub fn free_space(folder: &Path) -> io::Result<u64> {
    let folder = c_string(folder.as_os_str())?;
    let mut found = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    done(unsafe { libc::statvfs(folder.as_ptr(), found.as_mut_ptr()) })?;
    let found = unsafe { found.assume_init() };
    Ok(u64::from(found.f_bavail) * found.f_frsize)
}

fn c_string(text: &OsStr) -> io::Result<CString> {
    CString::new(text.as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

fn file(opened: c_int) -> io::Result<File> {
    done(opened)?;
    Ok(File::from(unsafe { OwnedFd::from_raw_fd(opened) }))
}

fn done(result: c_int) -> io::Result<()> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;
    use std::os::unix::fs::symlink;
    use std::time::{Duration, SystemTime};

    use super::*;

    fn sample() -> (tempfile::TempDir, std::path::PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().canonicalize().unwrap().join("work");
        fs::create_dir(&folder).unwrap();
        (root, folder)
    }

    #[test]
    fn a_folder_behind_a_link_does_not_open() {
        let (_root, folder) = sample();
        let link = folder.with_file_name("link");
        symlink(&folder, &link).unwrap();
        assert!(Folder::open(&folder).is_ok());
        assert!(Folder::open(&link).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_folder_with_a_link_in_the_middle_of_its_path_does_not_open() {
        let (_root, folder) = sample();
        fs::create_dir(folder.join("lib")).unwrap();
        let link = folder.with_file_name("link");
        symlink(&folder, &link).unwrap();
        assert!(Folder::open(&link.join("lib")).is_err());
    }

    #[test]
    fn a_link_does_not_open_as_a_file() {
        let (_root, folder) = sample();
        fs::write(folder.join("a.txt"), "a").unwrap();
        symlink("a.txt", folder.join("b.txt")).unwrap();
        let folder = Folder::open(&folder).unwrap();
        assert!(folder.open_file(OsStr::new("a.txt"), Access::Read).is_ok());
        assert!(folder.open_file(OsStr::new("b.txt"), Access::Read).is_err());
    }

    #[test]
    fn a_new_file_never_takes_the_place_of_another() {
        let (_root, folder) = sample();
        fs::write(folder.join("a.txt"), "a").unwrap();
        let opened = Folder::open(&folder).unwrap();
        assert!(opened.create_file(OsStr::new("a.txt")).is_err());
        let mut created = opened.create_file(OsStr::new("b.txt")).unwrap();
        created.write_all(b"b").unwrap();
        opened
            .rename(OsStr::new("b.txt"), OsStr::new("a.txt"))
            .unwrap();
        assert_eq!(fs::read_to_string(folder.join("a.txt")).unwrap(), "b");
        opened.remove(OsStr::new("a.txt")).unwrap();
        assert!(!folder.join("a.txt").exists());
    }

    #[test]
    fn a_rename_to_a_free_name_never_replaces_a_file() {
        let (_root, folder) = sample();
        fs::write(folder.join("a.txt"), "a").unwrap();
        fs::write(folder.join("b.txt"), "b").unwrap();
        symlink("gone", folder.join("link")).unwrap();
        let opened = Folder::open(&folder).unwrap();
        for taken in ["b.txt", "link"] {
            let error = opened
                .rename_to_a_free_name(OsStr::new("a.txt"), OsStr::new(taken))
                .unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        }
        assert_eq!(fs::read_to_string(folder.join("b.txt")).unwrap(), "b");
        opened
            .rename_to_a_free_name(OsStr::new("a.txt"), OsStr::new("c.txt"))
            .unwrap();
        assert_eq!(fs::read_to_string(folder.join("c.txt")).unwrap(), "a");
        assert!(!folder.join("a.txt").exists());
    }

    #[test]
    fn a_folder_moves_only_to_a_free_name() {
        let (_root, folder) = sample();
        let name = OsStr::new("lib");
        fs::create_dir_all(folder.join("new/lib")).unwrap();
        fs::write(folder.join("new/lib/a.txt"), "a").unwrap();
        fs::create_dir(folder.join("lib")).unwrap();
        let opened = Folder::open(&folder).unwrap();
        let new = opened.open_folder(OsStr::new("new")).unwrap();
        let error = new.move_to_a_free_name(name, &opened, name).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        fs::remove_dir(folder.join("lib")).unwrap();
        new.move_to_a_free_name(name, &opened, name).unwrap();
        assert_eq!(fs::read_to_string(folder.join("lib/a.txt")).unwrap(), "a");
        assert!(!folder.join("new/lib").exists());
    }

    #[test]
    fn a_new_folder_opens_and_a_link_to_a_folder_does_not() {
        let (_root, folder) = sample();
        let opened = Folder::open(&folder).unwrap();
        opened.create_folder(OsStr::new("lib")).unwrap();
        symlink("lib", folder.join("link")).unwrap();
        assert!(opened.open_folder(OsStr::new("lib")).is_ok());
        assert!(opened.open_folder(OsStr::new("link")).is_err());
    }

    #[test]
    fn finds_what_stands_at_a_name_and_follows_no_link() {
        let (_root, folder) = sample();
        fs::write(folder.join("a.txt"), "a").unwrap();
        fs::create_dir(folder.join("lib")).unwrap();
        let opened = Folder::open(&folder).unwrap();
        opened
            .create_link(OsStr::new("link"), Path::new("../a.txt"))
            .unwrap();
        let find = |name: &str| opened.find(OsStr::new(name)).unwrap();
        assert!(matches!(find("a.txt"), Found::File(_)));
        assert!(matches!(find("lib"), Found::Other));
        assert!(matches!(find("gone"), Found::Nothing));
        assert!(matches!(find("link"), Found::Link(target) if target == Path::new("../a.txt")));
    }

    #[test]
    fn a_swap_changes_two_files_at_once() {
        let (_root, folder) = sample();
        fs::write(folder.join("a.txt"), "a").unwrap();
        fs::write(folder.join("b.txt"), "b").unwrap();
        let opened = Folder::open(&folder).unwrap();
        opened
            .swap(OsStr::new("a.txt"), OsStr::new("b.txt"))
            .unwrap();
        assert_eq!(fs::read_to_string(folder.join("a.txt")).unwrap(), "b");
        assert_eq!(fs::read_to_string(folder.join("b.txt")).unwrap(), "a");
        let error = opened.swap(OsStr::new("a.txt"), OsStr::new("gone"));
        assert_eq!(error.unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn only_an_empty_folder_goes_away() {
        let (_root, folder) = sample();
        fs::create_dir(folder.join("lib")).unwrap();
        fs::write(folder.join("lib/a.txt"), "a").unwrap();
        let opened = Folder::open(&folder).unwrap();
        let lib = OsStr::new("lib");
        assert!(opened.remove_empty_folder(lib).is_err());
        assert!(folder.join("lib/a.txt").exists());
        fs::remove_file(folder.join("lib/a.txt")).unwrap();
        opened.remove_empty_folder(lib).unwrap();
        assert!(!folder.join("lib").exists());
    }

    #[test]
    fn the_copy_of_a_folder_gets_its_mode_and_its_times() {
        let (_root, folder) = sample();
        for name in ["old", "new"] {
            fs::create_dir(folder.join(name)).unwrap();
        }
        let old = Folder::open(&folder.join("old")).unwrap();
        let new = Folder::open(&folder.join("new")).unwrap();
        let long_ago = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
        let times = FileTimes::new().set_modified(long_ago);
        old.folder.set_times(times).unwrap();
        old.set_mode(0o750).unwrap();
        old.copy_permissions_to(&new).unwrap();
        let copied = new.metadata().unwrap();
        assert_eq!(permissions_of(&copied), 0o750);
        assert_eq!(copied.modified().unwrap(), long_ago);
        new.flush_the_disk().unwrap();
    }

    #[test]
    fn the_copy_gets_the_mode() {
        let (_root, folder) = sample();
        fs::write(folder.join("a.sh"), "a").unwrap();
        fs::set_permissions(folder.join("a.sh"), PermissionsExt::from_mode(0o750)).unwrap();
        let opened = Folder::open(&folder).unwrap();
        let from = opened.open_file(OsStr::new("a.sh"), Access::Read).unwrap();
        let to = opened.create_file(OsStr::new("b.sh")).unwrap();
        copy_permissions(&from, &to).unwrap();
        let mode = to.metadata().unwrap().permissions().mode() & PERMISSION_BITS;
        assert_eq!(mode, 0o750);
    }
}
