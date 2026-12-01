use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Instant, SystemTime};

use crate::error::{ArchiveError, FailReason, path_text};
use crate::safety::atomic_fs::AtomicFile;
use crate::secret::SecretString;
use crate::task::CancelToken;
use crate::types::Method;
use crate::writer::{ArchiveWriter, FinishReport, normalize_entry_name};

const WRITE_BUF: usize = 64 * 1024;

/// zip 创建后端：写同目录临时文件，`finish()` 成功后才原子替换目标。
pub struct ZipArchiveWriter {
    inner: Option<zip::ZipWriter<AtomicFile>>,
    default_method: Method,
    password: Option<SecretString>,
    names: HashSet<String>,
    entries: u32,
    bytes_in: u64,
    started: Instant,
}

impl ZipArchiveWriter {
    pub fn create(path: &Path, method: Method) -> Result<Self, ArchiveError> {
        Self::create_with(path, method, None)
    }

    pub fn create_with(
        path: &Path,
        method: Method,
        password: Option<SecretString>,
    ) -> Result<Self, ArchiveError> {
        let zip_method = map_method(method)?;
        let atomic = AtomicFile::create(path)?;
        let mut inner = zip::ZipWriter::new(atomic);
        inner.set_flush_on_finish_file(true);
        Ok(Self {
            inner: Some(inner),
            default_method: zip_method_to_method(zip_method),
            password,
            names: HashSet::new(),
            entries: 0,
            bytes_in: 0,
            started: Instant::now(),
        })
    }

    /// 追加模式：先复制现有 zip 到临时文件，再在其后追加条目。
    pub fn append(path: &Path, method: Method, cancel: &CancelToken) -> Result<Self, ArchiveError> {
        Self::append_with(path, method, None, cancel)
    }

    pub fn append_with(
        path: &Path,
        method: Method,
        password: Option<SecretString>,
        cancel: &CancelToken,
    ) -> Result<Self, ArchiveError> {
        let zip_method = map_method(method)?;

        // 先读出已有名字，避免追加同名条目（大小写不敏感）。
        let mut names = HashSet::new();
        {
            let file = File::open(path)?;
            let mut archive = zip::ZipArchive::new(file).map_err(map_zip_error)?;
            for index in 0..archive.len() {
                if let Ok(entry) = archive.by_index_raw(index) {
                    if entry.encrypted() {
                        return Err(ArchiveError::Unsupported(FailReason::EncryptedRewrite));
                    }
                    // zip 9 的 `name()` 对非 UTF-8 名字返回 Err；这里只是去重，退回 lossy 即可。
                    let name = entry
                        .name()
                        .map(|name| name.to_lowercase())
                        .unwrap_or_else(|_| {
                            String::from_utf8_lossy(entry.name_raw()).to_lowercase()
                        });
                    names.insert(name);
                }
            }
        }

        // 手工复制以便在复制大包时响应取消。
        let mut source = File::open(path)?;
        let mut atomic = AtomicFile::create(path)?;
        let mut buffer = vec![0u8; WRITE_BUF];
        loop {
            if cancel.is_cancelled() {
                return Err(ArchiveError::Cancelled);
            }
            let read = source.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            atomic.file_mut().write_all(&buffer[..read])?;
        }
        // 复制完成后必须回到起点：zip 追加要从头解析中央目录，
        // 句柄位置停在文件尾会直接读成「空归档」。
        atomic.rewind()?;
        let mut inner = zip::ZipWriter::new_append(atomic).map_err(map_zip_error)?;
        inner.set_flush_on_finish_file(true);
        Ok(Self {
            inner: Some(inner),
            default_method: zip_method_to_method(zip_method),
            password,
            names,
            entries: 0,
            bytes_in: 0,
            started: Instant::now(),
        })
    }

    fn writer(&mut self) -> Result<&mut zip::ZipWriter<AtomicFile>, ArchiveError> {
        self.inner.as_mut().ok_or_else(|| {
            ArchiveError::Other(FailReason::WriterClosed {
                format: "zip".to_owned(),
            })
        })
    }

    fn reserve_name(&mut self, name: &str) -> Result<(), ArchiveError> {
        let key = name.to_lowercase();
        if !self.names.insert(key) {
            return Err(ArchiveError::Other(FailReason::DuplicateArchiveName {
                name: name.to_owned(),
            }));
        }
        Ok(())
    }

    fn abort_on<T>(&mut self, result: Result<T, ArchiveError>) -> Result<T, ArchiveError> {
        if result.is_err() {
            // 丢弃 ZipWriter → 丢弃 AtomicFile → 临时文件被删除，原目标不变。
            self.inner = None;
        }
        result
    }
}

impl ArchiveWriter for ZipArchiveWriter {
    fn add(
        &mut self,
        src: &Path,
        name_in_archive: &str,
        method: Option<Method>,
        cancel: &CancelToken,
        progress: &dyn Fn(u64),
    ) -> Result<(), ArchiveError> {
        let result = (|| -> Result<(), ArchiveError> {
            let name = normalize_entry_name(name_in_archive)?;
            let meta = std::fs::symlink_metadata(src).map_err(|err| {
                ArchiveError::Other(FailReason::ReadFailed {
                    path: path_text(src),
                    detail: err.to_string(),
                })
            })?;
            if meta.file_type().is_symlink() {
                return Err(ArchiveError::Unsupported(FailReason::SymlinkNotAllowed {
                    path: path_text(src),
                }));
            }
            if !meta.is_file() {
                return Err(ArchiveError::Other(FailReason::NotRegularFile {
                    path: path_text(src),
                }));
            }

            self.reserve_name(&name)?;

            let method = method.unwrap_or(self.default_method);
            let zip_method = map_method(method)?;
            let password = self.password.clone();
            let mut options = zip::write::SimpleFileOptions::default()
                .compression_method(zip_method)
                .unix_permissions(0o644)
                .large_file(meta.len() >= u32::MAX as u64);
            if let Ok(modified) = meta.modified()
                && let Some(dt) = system_time_to_dos(modified)
            {
                options = options.last_modified_time(dt);
            }

            if let Some(password) = password.as_ref() {
                options = options.with_aes_encryption(zip::AesMode::Aes256, password.expose());
            }

            let mut file = File::open(src)?;
            self.writer()?
                .start_file(name, options)
                .map_err(map_zip_error)?;

            let mut buf = vec![0u8; WRITE_BUF];
            let mut written = 0u64;
            loop {
                if cancel.is_cancelled() {
                    return Err(ArchiveError::Cancelled);
                }
                let read = file.read(&mut buf)?;
                if read == 0 {
                    break;
                }
                self.writer()?.write_all(&buf[..read])?;
                written = written.saturating_add(read as u64);
                self.bytes_in = self.bytes_in.saturating_add(read as u64);
                progress(written);
            }

            self.entries = self.entries.saturating_add(1);
            Ok(())
        })();

        self.abort_on(result)
    }

    fn add_dir(&mut self, _src: &Path, name_in_archive: &str) -> Result<(), ArchiveError> {
        let result = (|| -> Result<(), ArchiveError> {
            let name = normalize_entry_name(name_in_archive)?;
            self.reserve_name(&name)?;
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored)
                .unix_permissions(0o755);
            self.writer()?
                .add_directory(name, options)
                .map_err(map_zip_error)?;
            self.entries = self.entries.saturating_add(1);
            Ok(())
        })();
        self.abort_on(result)
    }

    fn set_comment(&mut self, text: &str) -> Result<(), ArchiveError> {
        // zip 9 起注释长度有硬上限（32 KiB），超了会返回错误，不能再当无返回值的 setter 用。
        self.writer()?.set_comment(text).map_err(map_zip_error)
    }

    fn finish(mut self: Box<Self>) -> Result<FinishReport, ArchiveError> {
        let inner = self.inner.take().ok_or_else(|| {
            ArchiveError::Other(FailReason::WriterClosed {
                format: "zip".to_owned(),
            })
        })?;
        let mut atomic = inner.finish().map_err(map_zip_error)?;
        let bytes_out = atomic.file_mut().metadata()?.len();
        atomic.commit()?;

        Ok(FinishReport {
            entries: self.entries,
            bytes_in: self.bytes_in,
            bytes_out,
            elapsed: self.started.elapsed(),
        })
    }
}

fn map_method(method: Method) -> Result<zip::CompressionMethod, ArchiveError> {
    match method {
        Method::Store => Ok(zip::CompressionMethod::Stored),
        Method::Deflate => Ok(zip::CompressionMethod::Deflated),
        Method::Bzip2 => Ok(zip::CompressionMethod::Bzip2),
        Method::Zstd => Ok(zip::CompressionMethod::Zstd),
        other => Err(ArchiveError::Unsupported(FailReason::UnsupportedMethod {
            format: "zip".to_owned(),
            method: other.label().to_owned(),
        })),
    }
}

fn zip_method_to_method(method: zip::CompressionMethod) -> Method {
    match method {
        zip::CompressionMethod::Stored => Method::Store,
        zip::CompressionMethod::Bzip2 => Method::Bzip2,
        zip::CompressionMethod::Zstd => Method::Zstd,
        _ => Method::Deflate,
    }
}

fn map_zip_error(err: zip::result::ZipError) -> ArchiveError {
    match err {
        zip::result::ZipError::Io(err) => ArchiveError::Io(err),
        other => ArchiveError::Other(FailReason::Raw(format!("zip write failed: {other}"))),
    }
}

/// 文件修改时间 → DOS 时间（zip 语义是本地墙钟）。失败时保留默认时间。
fn system_time_to_dos(time: SystemTime) -> Option<zip::DateTime> {
    let (year, month, day, hour, minute, second) = crate::time::to_local_parts(time)?;
    if !(1980..=2107).contains(&year) {
        return None;
    }
    zip::DateTime::from_date_and_time(
        year as u16,
        month as u8,
        day as u8,
        hour as u8,
        minute as u8,
        second as u8,
    )
    .ok()
}
