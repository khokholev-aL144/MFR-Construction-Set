//! Replacement is committed only after a complete, flushed file exists beside the target.
use std::{fs::{self, File, OpenOptions}, io::{self, Write}, path::{Path, PathBuf}, sync::atomic::{AtomicU64, Ordering}, time::SystemTime};

static SERIAL: AtomicU64 = AtomicU64::new(0);

struct PendingFile(PathBuf);

impl Drop for PendingFile {
    fn drop(&mut self) { let _ = fs::remove_file(&self.0); }
}

/// The destination changes only after the writer succeeds and the temporary file is flushed.
pub fn atomic_write_with(
    path: &Path,
    modified: Option<SystemTime>,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let name = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "missing file name"))?;
    let (temporary, mut file) = loop {
        let mut tmp = name.to_os_string();
        tmp.push(format!(".mfrtmp.{}.{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed)));
        let tmp = path.with_file_name(tmp);
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(file) => break (PendingFile(tmp), file),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    write(&mut file)?;
    if let Some(time) = modified { file.set_modified(time)?; }
    file.sync_all()?;
    drop(file);
    // Менеджер модов держит в Data Files жёсткую ссылку на свою копию: после rename она указывала бы на старое содержимое.
    if File::open(path).and_then(|f| link_count(&f)).is_ok_and(|n| n > 1) {
        return overwrite_in_place(&temporary.0, path, modified);
    }
    fs::rename(&temporary.0, path)
}

/// Полностью записанный временный файл копируется в существующий файл, сохраняя его жёсткие ссылки и права.
fn overwrite_in_place(source: &Path, path: &Path, modified: Option<SystemTime>) -> io::Result<()> {
    let mut input = File::open(source)?;
    let mut output = OpenOptions::new().write(true).truncate(true).open(path)?;
    io::copy(&mut input, &mut output)?;
    if let Some(time) = modified { output.set_modified(time)?; }
    output.sync_all()
}

#[cfg(windows)]
fn link_count(file: &File) -> io::Result<u32> {
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    extern "system" { fn GetFileInformationByHandle(file: *mut std::ffi::c_void, info: *mut [u32; 13]) -> i32; }
    // BY_HANDLE_FILE_INFORMATION: 13 DWORD, число ссылок — одиннадцатое
    let mut info = [0u32; 13];
    // SAFETY: дескриптор открыт на время вызова, буфер размером со структуру Windows.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0 { return Err(io::Error::last_os_error()); }
    Ok(info[10])
}

#[cfg(unix)]
fn link_count(file: &File) -> io::Result<u32> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink() as u32)
}

#[cfg(not(any(windows, unix)))]
fn link_count(_: &File) -> io::Result<u32> { Ok(1) }

pub fn atomic_write(path: &Path, data: &[u8], modified: Option<SystemTime>) -> io::Result<()> {
    atomic_write_with(path, modified, |file| file.write_all(data))
}

pub fn has_contents(path: &Path, expected: &[u8]) -> io::Result<bool> {
    use std::io::Read;
    let mut file = File::open(path)?;
    if file.metadata()?.len() != expected.len() as u64 { return Ok(false); }
    let mut buffer = [0; 64 * 1024];
    for chunk in expected.chunks(buffer.len()) {
        file.read_exact(&mut buffer[..chunk.len()])?;
        if &buffer[..chunk.len()] != chunk { return Ok(false); }
    }
    Ok(file.read(&mut buffer[..1])? == 0)
}

/// Never overwrite a backup, including when another operation creates it concurrently.
pub fn backup(path: &Path, preferred: &Path) -> io::Result<PathBuf> {
    let mut input = File::open(path)?;
    let mut candidate = preferred.to_path_buf();
    let mut n = 0u64;
    let mut output = loop {
        match OpenOptions::new().write(true).create_new(true).open(&candidate) {
            Ok(f) => break f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                n += 1;
                let mut name = preferred.as_os_str().to_os_string(); name.push(n.to_string());
                candidate = PathBuf::from(name);
            }
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        io::copy(&mut input, &mut output)?;
        output.set_modified(input.metadata()?.modified()?)?;
        output.sync_all()
    })();
    drop(output);
    if let Err(e) = result { let _ = fs::remove_file(&candidate); return Err(e); }
    Ok(candidate)
}
