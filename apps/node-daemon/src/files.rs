use serde::Serialize;
use std::{
    fs::{self, File, OpenOptions},
    io::{copy, Read, Write},
    path::{Component, Path, PathBuf},
};
use uuid::Uuid;

const MAX_ENTRIES: usize = 500;
const MAX_TEXT_BYTES: u64 = 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 500;
const MAX_BACKUP_ENTRIES: usize = 100_000;
const MAX_BACKUP_BYTES: u64 = 100 * 1024 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum FileError {
    InvalidPath,
    NotFound,
    NotDirectory,
    NotRegularFile,
    TooManyEntries,
    TooLarge,
    NotUtf8,
    Io,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct FileEntry {
    pub name: String,
    pub kind: &'static str,
    pub size_bytes: u64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct BackupEntry {
    pub id: String,
    pub size_bytes: u64,
    pub created_at_unix: u64,
}

pub struct ServerBackups {
    root: PathBuf,
}

pub fn remove_server_storage(root: &Path, server_id: Uuid) -> Result<(), FileError> {
    let canonical_root = match fs::canonicalize(root) {
        Ok(path) => path,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(FileError::Io),
    };
    let target = canonical_root.join(server_id.to_string());
    let metadata = match fs::symlink_metadata(&target) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err(FileError::Io),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(FileError::InvalidPath);
    }
    let canonical_target = fs::canonicalize(&target).map_err(map_io)?;
    if !canonical_target.starts_with(&canonical_root) {
        return Err(FileError::InvalidPath);
    }
    fs::remove_dir_all(canonical_target).map_err(map_io)
}

impl ServerBackups {
    pub fn new(backup_root: &Path, server_id: Uuid) -> Result<Self, FileError> {
        fs::create_dir_all(backup_root).map_err(map_io)?;
        let canonical_backup_root = fs::canonicalize(backup_root).map_err(map_io)?;
        let root = canonical_backup_root.join(server_id.to_string());
        fs::create_dir_all(&root).map_err(map_io)?;
        let canonical_root = fs::canonicalize(&root).map_err(map_io)?;
        if !canonical_root.starts_with(&canonical_backup_root) || !canonical_root.is_dir() {
            return Err(FileError::InvalidPath);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&canonical_root, fs::Permissions::from_mode(0o700))
                .map_err(map_io)?;
        }
        Ok(Self {
            root: canonical_root,
        })
    }

    pub fn list(&self) -> Result<Vec<BackupEntry>, FileError> {
        let mut backups = Vec::new();
        for entry in fs::read_dir(&self.root).map_err(map_io)? {
            let entry = entry.map_err(map_io)?;
            let kind = entry.file_type().map_err(map_io)?;
            let path = entry.path();
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else {
                continue;
            };
            if !kind.is_file()
                || kind.is_symlink()
                || !valid_backup_id(id)
                || path.extension().map_or(true, |ext| ext != "tar")
            {
                continue;
            }
            let metadata = entry.metadata().map_err(map_io)?;
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok());
            let sort_key = modified.map_or(0, |duration| duration.as_nanos());
            let created_at_unix = modified.map_or(0, |duration| duration.as_secs());
            backups.push((
                sort_key,
                BackupEntry {
                    id: id.to_owned(),
                    size_bytes: metadata.len(),
                    created_at_unix,
                },
            ));
        }
        backups.sort_by(|left, right| {
            right
                .0
                .cmp(&left.0)
                .then_with(|| left.1.id.cmp(&right.1.id))
        });
        Ok(backups.into_iter().map(|(_, backup)| backup).collect())
    }

    pub fn delete(&self, id: &str) -> Result<(), FileError> {
        let path = self.backup_path(id)?;
        let metadata = fs::symlink_metadata(&path).map_err(map_io)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(FileError::NotRegularFile);
        }
        fs::remove_file(path).map_err(map_io).and_then(|()| {
            File::open(&self.root)
                .and_then(|directory| directory.sync_all())
                .map_err(map_io)
        })
    }

    pub fn prune(&self, retain_count: usize, preserve_id: &str) -> Result<usize, FileError> {
        if !(1..=100).contains(&retain_count) {
            return Err(FileError::InvalidPath);
        }
        let backups = self.list()?;
        if !backups.iter().any(|backup| backup.id == preserve_id) {
            return Err(FileError::NotFound);
        }
        let mut removed = 0;
        let mut retained = 1;
        for backup in backups {
            if backup.id == preserve_id {
                continue;
            }
            if retained < retain_count {
                retained += 1;
            } else {
                self.delete(&backup.id)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn create(&self, files: &ServerFiles, id: &str) -> Result<BackupEntry, FileError> {
        let destination = self.backup_path(id)?;
        let temporary = self.root.join(format!(".{id}-{}.tmp", Uuid::new_v4()));
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(map_io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(map_io)?;
        }
        let result = files.write_backup_tar(file);
        let file = match result {
            Ok(file) => file,
            Err(error) => {
                let _ = fs::remove_file(&temporary);
                return Err(error);
            }
        };
        file.sync_all().map_err(map_io)?;
        drop(file);
        fs::hard_link(&temporary, &destination).map_err(|error| {
            let _ = fs::remove_file(&temporary);
            map_io(error)
        })?;
        fs::remove_file(&temporary).map_err(map_io)?;
        File::open(&self.root)
            .map_err(map_io)?
            .sync_all()
            .map_err(map_io)?;
        let metadata = fs::metadata(&destination).map_err(map_io)?;
        let created_at_unix = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |duration| duration.as_secs());
        Ok(BackupEntry {
            id: id.to_owned(),
            size_bytes: metadata.len(),
            created_at_unix,
        })
    }

    pub fn restore(&self, files: &ServerFiles, id: &str) -> Result<(), FileError> {
        let path = self.backup_path(id)?;
        let canonical_source = fs::canonicalize(path).map_err(map_io)?;
        if !canonical_source.starts_with(&self.root) {
            return Err(FileError::InvalidPath);
        }
        let source = File::open(canonical_source).map_err(map_io)?;
        if !source.metadata().map_err(map_io)?.is_file() {
            return Err(FileError::NotRegularFile);
        }
        let mut total = 0_u64;
        let mut count = 0_usize;
        for item in tar::Archive::new(source).entries().map_err(map_io)? {
            count += 1;
            if count > MAX_BACKUP_ENTRIES {
                return Err(FileError::TooManyEntries);
            }
            let item = item.map_err(map_io)?;
            let relative = item.path().map_err(map_io)?.into_owned();
            validate_relative(&relative)?;
            let relative = relative.to_str().ok_or(FileError::InvalidPath)?.to_owned();
            if item.header().entry_type().is_dir() {
                files.create_directories(&relative)?;
                continue;
            }
            if !item.header().entry_type().is_file() {
                return Err(FileError::InvalidPath);
            }
            let expected = item.size();
            total = total.checked_add(expected).ok_or(FileError::TooLarge)?;
            if total > MAX_BACKUP_BYTES {
                return Err(FileError::TooLarge);
            }
            let (parent, name) = files.open_parent(&relative)?;
            let base = descriptor_path(&parent)?;
            let target = base.join(name);
            if let Ok(metadata) = fs::symlink_metadata(&target) {
                if metadata.file_type().is_symlink() || !metadata.is_file() {
                    return Err(FileError::NotRegularFile);
                }
            }
            let temporary = base.join(format!(".elynfaahost-restore-{}.tmp", Uuid::new_v4()));
            let mut output = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)
                .map_err(map_io)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                output
                    .set_permissions(fs::Permissions::from_mode(0o600))
                    .map_err(map_io)?;
            }
            let copied =
                copy(&mut item.take(expected.saturating_add(1)), &mut output).map_err(map_io)?;
            if copied != expected {
                let _ = fs::remove_file(&temporary);
                return Err(FileError::Io);
            }
            output.sync_all().map_err(map_io)?;
            drop(output);
            if let Err(error) = fs::rename(&temporary, &target) {
                let _ = fs::remove_file(&temporary);
                return Err(map_io(error));
            }
            File::open(&base)
                .map_err(map_io)?
                .sync_all()
                .map_err(map_io)?;
        }
        Ok(())
    }

    fn backup_path(&self, id: &str) -> Result<PathBuf, FileError> {
        if !valid_backup_id(id) {
            return Err(FileError::InvalidPath);
        }
        Ok(self.root.join(format!("{id}.tar")))
    }
}

fn valid_backup_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok() && id.len() == 36
}

pub struct ServerFiles {
    root: PathBuf,
}

impl ServerFiles {
    pub fn new(server_root: &Path, server_id: Uuid) -> Result<Self, FileError> {
        let root = server_root.join(server_id.to_string());
        let canonical_root = fs::canonicalize(root).map_err(map_io)?;
        if !canonical_root.is_dir() {
            return Err(FileError::NotDirectory);
        }
        Ok(Self {
            root: canonical_root,
        })
    }

    pub fn list(&self, relative: &str) -> Result<Vec<FileEntry>, FileError> {
        let path = self.safe_relative(relative)?;
        let directory = File::open(&path).map_err(map_io)?;
        if !directory.metadata().map_err(map_io)?.is_dir() {
            return Err(FileError::NotDirectory);
        }
        self.ensure_open_path_is_inside(&directory)?;
        let fd_path = descriptor_path(&directory)?;
        let mut entries = Vec::new();
        for entry in fs::read_dir(fd_path).map_err(map_io)? {
            if entries.len() >= MAX_ENTRIES {
                return Err(FileError::TooManyEntries);
            }
            let entry = entry.map_err(map_io)?;
            let metadata = entry.file_type().map_err(map_io)?;
            let kind = if metadata.is_symlink() {
                "symlink"
            } else if metadata.is_dir() {
                "directory"
            } else if metadata.is_file() {
                "file"
            } else {
                "other"
            };
            let size_bytes = if metadata.is_symlink() {
                0
            } else {
                entry
                    .metadata()
                    .map(|value| value.len())
                    .unwrap_or_default()
            };
            entries.push(FileEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                kind,
                size_bytes,
            });
        }
        entries.sort_by(|left, right| {
            (left.kind != "directory", left.name.to_lowercase())
                .cmp(&(right.kind != "directory", right.name.to_lowercase()))
        });
        Ok(entries)
    }

    pub fn read_text(&self, relative: &str) -> Result<String, FileError> {
        let bytes = self.read_bytes(relative)?;
        String::from_utf8(bytes).map_err(|_| FileError::NotUtf8)
    }

    pub fn read_bytes(&self, relative: &str) -> Result<Vec<u8>, FileError> {
        let path = self.safe_relative(relative)?;
        let file = File::open(path).map_err(map_io)?;
        let metadata = file.metadata().map_err(map_io)?;
        if !metadata.is_file() {
            return Err(FileError::NotRegularFile);
        }
        if metadata.len() > MAX_TEXT_BYTES {
            return Err(FileError::TooLarge);
        }
        self.ensure_open_path_is_inside(&file)?;
        let mut contents = Vec::with_capacity(metadata.len() as usize);
        file.take(MAX_TEXT_BYTES + 1)
            .read_to_end(&mut contents)
            .map_err(map_io)?;
        if contents.len() as u64 > MAX_TEXT_BYTES {
            return Err(FileError::TooLarge);
        }
        Ok(contents)
    }

    pub fn write_text(&self, relative: &str, contents: &str) -> Result<(), FileError> {
        if contents.contains('\0') {
            return Err(FileError::NotUtf8);
        }
        self.write_bytes(relative, contents.as_bytes())
    }

    pub fn write_bytes(&self, relative: &str, contents: &[u8]) -> Result<(), FileError> {
        if contents.len() as u64 > MAX_TEXT_BYTES {
            return Err(FileError::TooLarge);
        }
        let (parent_dir, file_name) = self.open_parent(relative)?;
        let base = descriptor_path(&parent_dir)?;
        let target = base.join(file_name);
        if let Ok(metadata) = fs::symlink_metadata(&target) {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(FileError::NotRegularFile);
            }
        }
        let temporary = base.join(format!(".elynfaahost-write-{}.tmp", Uuid::new_v4()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(map_io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            file.set_permissions(fs::Permissions::from_mode(0o600))
                .map_err(map_io)?;
        }
        if file.write_all(contents).is_err() || file.sync_all().is_err() {
            let _ = fs::remove_file(&temporary);
            return Err(FileError::Io);
        }
        drop(file);
        if let Err(error) = fs::rename(&temporary, &target) {
            let _ = fs::remove_file(&temporary);
            return Err(map_io(error));
        }
        Ok(())
    }

    pub fn create_directory(&self, relative: &str) -> Result<(), FileError> {
        let (parent, name) = self.open_parent(relative)?;
        let target = descriptor_path(&parent)?.join(name);
        fs::create_dir(&target).map_err(map_io)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(target, fs::Permissions::from_mode(0o700)).map_err(map_io)?;
        }
        Ok(())
    }

    pub fn delete(&self, relative: &str) -> Result<(), FileError> {
        let (parent, name) = self.open_parent(relative)?;
        let target = descriptor_path(&parent)?.join(name);
        let metadata = fs::symlink_metadata(&target).map_err(map_io)?;
        if metadata.file_type().is_symlink() || metadata.is_file() {
            fs::remove_file(target).map_err(map_io)
        } else if metadata.is_dir() {
            fs::remove_dir(target).map_err(map_io)
        } else {
            Err(FileError::NotRegularFile)
        }
    }

    pub fn rename_or_move(&self, source: &str, destination: &str) -> Result<(), FileError> {
        let (source_parent, source_name) = self.open_parent(source)?;
        let (destination_parent, destination_name) = self.open_parent(destination)?;
        let source_path = descriptor_path(&source_parent)?.join(source_name);
        let destination_path = descriptor_path(&destination_parent)?.join(destination_name);
        let metadata = fs::symlink_metadata(&source_path).map_err(map_io)?;
        if metadata.file_type().is_symlink() || (!metadata.is_file() && !metadata.is_dir()) {
            return Err(FileError::NotRegularFile);
        }
        if fs::symlink_metadata(&destination_path).is_ok() {
            return Err(FileError::Io);
        }
        fs::rename(source_path, destination_path).map_err(map_io)
    }

    pub fn copy_file(&self, source: &str, destination: &str) -> Result<(), FileError> {
        let bytes = self.read_bytes(source)?;
        self.write_bytes(destination, &bytes)
    }

    pub fn create_archive(&self, source: &str, destination: &str) -> Result<(), FileError> {
        let source_root = self.safe_relative(source)?;
        if !fs::metadata(&source_root).map_err(map_io)?.is_dir() {
            return Err(FileError::NotDirectory);
        }
        let mut builder = tar::Builder::new(Vec::new());
        let mut count = 0;
        let mut total = 0_u64;
        self.append_archive_directory(
            &mut builder,
            &source_root,
            Path::new(""),
            &mut count,
            &mut total,
        )?;
        let bytes = builder.into_inner().map_err(map_io)?;
        if bytes.len() as u64 > MAX_TEXT_BYTES {
            return Err(FileError::TooLarge);
        }
        self.write_bytes(destination, &bytes)
    }

    fn write_backup_tar(&self, file: File) -> Result<File, FileError> {
        let mut builder = tar::Builder::new(file);
        let mut count = 0_usize;
        let mut total = 0_u64;
        self.append_backup_directory(
            &mut builder,
            &self.root,
            Path::new(""),
            &mut count,
            &mut total,
        )?;
        builder.finish().map_err(map_io)?;
        builder.into_inner().map_err(map_io)
    }

    fn append_backup_directory<W: Write>(
        &self,
        builder: &mut tar::Builder<W>,
        source: &Path,
        archive_path: &Path,
        count: &mut usize,
        total: &mut u64,
    ) -> Result<(), FileError> {
        for entry in fs::read_dir(source).map_err(map_io)? {
            let entry = entry.map_err(map_io)?;
            if archive_path.as_os_str().is_empty() && entry.file_name() == ".elyn_backups" {
                continue;
            }
            *count += 1;
            if *count > MAX_BACKUP_ENTRIES {
                return Err(FileError::TooManyEntries);
            }
            let kind = entry.file_type().map_err(map_io)?;
            if kind.is_symlink() || (!kind.is_file() && !kind.is_dir()) {
                return Err(FileError::NotRegularFile);
            }
            let relative = archive_path.join(entry.file_name());
            if kind.is_dir() {
                let mut header = tar::Header::new_gnu();
                header.set_entry_type(tar::EntryType::Directory);
                header.set_size(0);
                header.set_mode(0o700);
                header.set_cksum();
                builder
                    .append_data(&mut header, &relative, std::io::empty())
                    .map_err(map_io)?;
                let directory = File::open(entry.path()).map_err(map_io)?;
                if !directory.metadata().map_err(map_io)?.is_dir() {
                    return Err(FileError::NotDirectory);
                }
                self.ensure_open_path_is_inside(&directory)?;
                self.append_backup_directory(
                    builder,
                    &descriptor_path(&directory)?,
                    &relative,
                    count,
                    total,
                )?;
            } else {
                let canonical = fs::canonicalize(entry.path()).map_err(map_io)?;
                if !canonical.starts_with(&self.root) {
                    return Err(FileError::InvalidPath);
                }
                let mut file = File::open(canonical).map_err(map_io)?;
                self.ensure_open_path_is_inside(&file)?;
                let size = file.metadata().map_err(map_io)?.len();
                *total = total.checked_add(size).ok_or(FileError::TooLarge)?;
                if *total > MAX_BACKUP_BYTES {
                    return Err(FileError::TooLarge);
                }
                let mut header = tar::Header::new_gnu();
                header.set_size(size);
                header.set_mode(0o600);
                header.set_cksum();
                builder
                    .append_data(&mut header, &relative, &mut file)
                    .map_err(map_io)?;
            }
        }
        Ok(())
    }

    fn append_archive_directory(
        &self,
        builder: &mut tar::Builder<Vec<u8>>,
        source: &Path,
        archive_path: &Path,
        count: &mut usize,
        total: &mut u64,
    ) -> Result<(), FileError> {
        for entry in fs::read_dir(source).map_err(map_io)? {
            *count += 1;
            if *count > MAX_ARCHIVE_ENTRIES {
                return Err(FileError::TooManyEntries);
            }
            let entry = entry.map_err(map_io)?;
            if archive_path.as_os_str().is_empty() && entry.file_name() == ".elyn_backups" {
                continue;
            }
            let file_type = entry.file_type().map_err(map_io)?;
            if file_type.is_symlink() || (!file_type.is_file() && !file_type.is_dir()) {
                return Err(FileError::NotRegularFile);
            }
            let relative = archive_path.join(entry.file_name());
            if file_type.is_dir() {
                self.append_archive_directory(builder, &entry.path(), &relative, count, total)?;
            } else {
                let canonical = fs::canonicalize(entry.path()).map_err(map_io)?;
                if !canonical.starts_with(&self.root) {
                    return Err(FileError::InvalidPath);
                }
                let file = File::open(canonical).map_err(map_io)?;
                self.ensure_open_path_is_inside(&file)?;
                let mut bytes = Vec::new();
                file.take(MAX_TEXT_BYTES + 1)
                    .read_to_end(&mut bytes)
                    .map_err(map_io)?;
                if bytes.len() as u64 > MAX_TEXT_BYTES {
                    return Err(FileError::TooLarge);
                }
                *total += bytes.len() as u64;
                if *total > MAX_TEXT_BYTES {
                    return Err(FileError::TooLarge);
                }
                let mut header = tar::Header::new_gnu();
                header.set_size(bytes.len() as u64);
                header.set_mode(0o600);
                header.set_cksum();
                builder
                    .append_data(&mut header, &relative, bytes.as_slice())
                    .map_err(map_io)?;
            }
        }
        if builder.get_ref().len() as u64 > MAX_TEXT_BYTES {
            return Err(FileError::TooLarge);
        }
        Ok(())
    }

    pub fn extract_archive(&self, archive: &str, destination: &str) -> Result<(), FileError> {
        let bytes = self.read_bytes(archive)?;
        let mut total = 0_u64;
        let mut count = 0;
        for item in tar::Archive::new(bytes.as_slice())
            .entries()
            .map_err(map_io)?
        {
            count += 1;
            if count > MAX_ARCHIVE_ENTRIES {
                return Err(FileError::TooManyEntries);
            }
            let item = item.map_err(map_io)?;
            let entry_path = item.path().map_err(map_io)?.into_owned();
            validate_relative(&entry_path)?;
            let relative = Path::new(destination).join(&entry_path);
            let relative = relative.to_str().ok_or(FileError::InvalidPath)?.to_owned();
            if item.header().entry_type().is_dir() {
                self.create_directories(&relative)?;
            } else if item.header().entry_type().is_file() {
                total += item.size();
                if total > MAX_TEXT_BYTES {
                    return Err(FileError::TooLarge);
                }
                let expected_size = item.size();
                let mut contents = Vec::with_capacity(expected_size as usize);
                item.take(MAX_TEXT_BYTES + 1)
                    .read_to_end(&mut contents)
                    .map_err(map_io)?;
                if contents.len() as u64 != expected_size {
                    return Err(FileError::Io);
                }
                self.create_directories(
                    Path::new(&relative)
                        .parent()
                        .and_then(Path::to_str)
                        .unwrap_or(""),
                )?;
                self.write_bytes(&relative, &contents)?;
            } else {
                return Err(FileError::InvalidPath);
            }
        }
        Ok(())
    }

    fn create_directories(&self, relative: &str) -> Result<(), FileError> {
        if relative.is_empty() {
            return Ok(());
        }
        validate_relative(Path::new(relative))?;
        let mut current = PathBuf::new();
        for component in Path::new(relative).components() {
            current.push(component.as_os_str());
            let path = current.to_str().ok_or(FileError::InvalidPath)?;
            match self.create_directory(path) {
                Ok(()) => {}
                Err(FileError::Io)
                    if self
                        .safe_relative(path)
                        .is_ok_and(|existing| existing.is_dir()) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(())
    }

    fn open_parent(&self, relative: &str) -> Result<(File, std::ffi::OsString), FileError> {
        let relative_path = Path::new(relative);
        validate_relative(relative_path)?;
        let name = relative_path
            .file_name()
            .ok_or(FileError::InvalidPath)?
            .to_os_string();
        let parent_relative = relative_path.parent().unwrap_or_else(|| Path::new(""));
        let canonical_parent = fs::canonicalize(self.root.join(parent_relative)).map_err(map_io)?;
        if !canonical_parent.starts_with(&self.root) {
            return Err(FileError::InvalidPath);
        }
        let parent = File::open(canonical_parent).map_err(map_io)?;
        if !parent.metadata().map_err(map_io)?.is_dir() {
            return Err(FileError::NotDirectory);
        }
        self.ensure_open_path_is_inside(&parent)?;
        Ok((parent, name))
    }

    fn safe_relative(&self, relative: &str) -> Result<PathBuf, FileError> {
        let relative_path = Path::new(relative);
        validate_relative(relative_path)?;
        let candidate = self.root.join(relative_path);
        let canonical = fs::canonicalize(candidate).map_err(map_io)?;
        if !canonical.starts_with(&self.root) {
            return Err(FileError::InvalidPath);
        }
        Ok(canonical)
    }

    fn ensure_open_path_is_inside(&self, file: &File) -> Result<(), FileError> {
        let opened_path = fs::canonicalize(descriptor_path(file)?).map_err(map_io)?;
        if !opened_path.starts_with(&self.root) {
            return Err(FileError::InvalidPath);
        }
        Ok(())
    }
}

fn validate_relative(path: &Path) -> Result<(), FileError> {
    if path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(FileError::InvalidPath);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn descriptor_path(file: &File) -> Result<PathBuf, FileError> {
    use std::os::fd::AsRawFd;
    Ok(PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd())))
}

#[cfg(not(target_os = "linux"))]
fn descriptor_path(_file: &File) -> Result<PathBuf, FileError> {
    Err(FileError::Io)
}

fn map_io(error: std::io::Error) -> FileError {
    if error.kind() == std::io::ErrorKind::NotFound {
        FileError::NotFound
    } else {
        FileError::Io
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn server_files(root: &Path) -> (Uuid, ServerFiles) {
        let id = Uuid::new_v4();
        fs::create_dir_all(root.join(id.to_string())).unwrap();
        (id, ServerFiles::new(root, id).unwrap())
    }

    #[test]
    fn lists_directories_and_reads_bounded_text_files() {
        let temp = tempfile::tempdir().unwrap();
        let (id, files) = server_files(temp.path());
        fs::create_dir(temp.path().join(id.to_string()).join("config")).unwrap();
        fs::write(
            temp.path()
                .join(id.to_string())
                .join("config/server.properties"),
            "motd=hello\n",
        )
        .unwrap();
        let entries = files.list("").unwrap();
        assert_eq!(entries[0].name, "config");
        assert_eq!(
            files.read_text("config/server.properties").unwrap(),
            "motd=hello\n"
        );
    }

    #[test]
    fn rejects_parent_absolute_and_symlink_escape_paths() {
        let temp = tempfile::tempdir().unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("secret.txt"), "secret").unwrap();
        let (id, files) = server_files(temp.path());
        symlink(&outside, temp.path().join(id.to_string()).join("external")).unwrap();
        assert_eq!(
            files.read_text("../outside/secret.txt"),
            Err(FileError::InvalidPath)
        );
        assert_eq!(
            files.read_text(outside.join("secret.txt").to_str().unwrap()),
            Err(FileError::InvalidPath)
        );
        assert_eq!(
            files.read_text("external/secret.txt"),
            Err(FileError::InvalidPath)
        );
        assert_eq!(files.list("external"), Err(FileError::InvalidPath));
    }

    #[test]
    fn refuses_binary_and_oversized_files() {
        let temp = tempfile::tempdir().unwrap();
        let (id, files) = server_files(temp.path());
        let root = temp.path().join(id.to_string());
        fs::write(root.join("binary"), [0xff, 0xfe]).unwrap();
        assert_eq!(files.read_text("binary"), Err(FileError::NotUtf8));
        let large = vec![b'x'; MAX_TEXT_BYTES as usize + 1];
        fs::write(root.join("large"), large).unwrap();
        assert_eq!(files.read_text("large"), Err(FileError::TooLarge));
    }

    #[test]
    fn writes_text_atomically_without_following_symlinks() {
        let temp = tempfile::tempdir().unwrap();
        let outside = temp.path().join("outside");
        fs::create_dir(&outside).unwrap();
        let id = Uuid::new_v4();
        let root = temp.path().join(id.to_string());
        fs::create_dir(&root).unwrap();
        fs::write(outside.join("secret.txt"), "safe").unwrap();
        symlink(&outside, root.join("external")).unwrap();
        let files = ServerFiles::new(temp.path(), id).unwrap();
        assert_eq!(files.write_text("new.txt", "contents"), Ok(()));
        assert_eq!(files.read_text("new.txt").unwrap(), "contents");
        assert_eq!(
            files.write_text("external/secret.txt", "leak"),
            Err(FileError::InvalidPath)
        );
        assert_eq!(
            fs::read_to_string(outside.join("secret.txt")).unwrap(),
            "safe"
        );
    }

    #[test]
    fn creates_and_deletes_files_and_directories_without_traversal() {
        let temp = tempfile::tempdir().unwrap();
        let (id, files) = server_files(temp.path());
        files.create_directory("new-dir").unwrap();
        files.write_bytes("new-dir/data.bin", &[0, 255, 1]).unwrap();
        assert_eq!(
            files.read_bytes("new-dir/data.bin").unwrap(),
            vec![0, 255, 1]
        );
        assert_eq!(files.delete("../escape"), Err(FileError::InvalidPath));
        files.delete("new-dir/data.bin").unwrap();
        files.delete("new-dir").unwrap();
        assert!(!temp.path().join(id.to_string()).join("new-dir").exists());
    }

    #[test]
    fn copies_moves_and_renames_entries_inside_server_root() {
        let temp = tempfile::tempdir().unwrap();
        let (id, files) = server_files(temp.path());
        files.write_bytes("source.bin", &[7, 0, 255]).unwrap();
        files.copy_file("source.bin", "copy.bin").unwrap();
        assert_eq!(files.read_bytes("copy.bin").unwrap(), vec![7, 0, 255]);
        files.rename_or_move("copy.bin", "renamed.bin").unwrap();
        files.create_directory("nested").unwrap();
        files
            .rename_or_move("renamed.bin", "nested/moved.bin")
            .unwrap();
        assert_eq!(
            files.read_bytes("nested/moved.bin").unwrap(),
            vec![7, 0, 255]
        );
        assert_eq!(
            files.rename_or_move("nested/moved.bin", "../escape"),
            Err(FileError::InvalidPath)
        );
        assert!(temp.path().join(id.to_string()).join("source.bin").exists());
    }

    #[test]
    fn archives_and_extracts_files_within_server_root() {
        let temp = tempfile::tempdir().unwrap();
        let (id, files) = server_files(temp.path());
        files.create_directory("source").unwrap();
        files.create_directory("source/nested").unwrap();
        files
            .write_bytes("source/nested/data.bin", &[0, 10, 255])
            .unwrap();
        files.create_archive("source", "backup.tar").unwrap();
        files.create_directory("restored").unwrap();
        files.extract_archive("backup.tar", "restored").unwrap();
        assert_eq!(
            files.read_bytes("restored/nested/data.bin").unwrap(),
            vec![0, 10, 255]
        );
        assert!(temp.path().join(id.to_string()).join("backup.tar").exists());
    }

    #[test]
    fn archive_extraction_rejects_traversal_entries() {
        let temp = tempfile::tempdir().unwrap();
        let (id, files) = server_files(temp.path());
        let mut header = tar::Header::new_gnu();
        header.set_path("escape").unwrap();
        header.set_size(4);
        header.set_mode(0o600);
        header.as_mut_bytes()[..9].copy_from_slice(b"../escape");
        header.set_cksum();
        let mut bytes = header.as_bytes().to_vec();
        bytes.extend_from_slice(b"nope");
        bytes.resize(512, 0);
        bytes.resize(1536, 0);
        files.write_bytes("bad.tar", &bytes).unwrap();
        assert_eq!(
            files.extract_archive("bad.tar", ""),
            Err(FileError::InvalidPath)
        );
        assert!(!temp.path().join("escape").exists());
        assert!(temp.path().join(id.to_string()).join("bad.tar").exists());
    }

    #[test]
    fn remove_server_storage_is_scoped_to_the_requested_server() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("servers");
        let target = Uuid::new_v4();
        let other = Uuid::new_v4();
        fs::create_dir_all(root.join(target.to_string())).unwrap();
        fs::create_dir_all(root.join(other.to_string())).unwrap();
        fs::write(root.join(target.to_string()).join("world.dat"), b"target").unwrap();
        fs::write(root.join(other.to_string()).join("world.dat"), b"other").unwrap();

        remove_server_storage(&root, target).unwrap();

        assert!(!root.join(target.to_string()).exists());
        assert!(root.join(other.to_string()).join("world.dat").exists());
    }

    #[cfg(unix)]
    #[test]
    fn remove_server_storage_refuses_symlinked_server_directory() {
        let temporary = tempfile::tempdir().unwrap();
        let root = temporary.path().join("servers");
        let outside = temporary.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        let target = Uuid::new_v4();
        symlink(&outside, root.join(target.to_string())).unwrap();

        assert_eq!(
            remove_server_storage(&root, target),
            Err(FileError::InvalidPath)
        );
        assert!(outside.exists());
    }
}
