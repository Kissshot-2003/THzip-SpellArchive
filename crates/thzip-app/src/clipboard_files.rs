//! 把磁盘上的文件放进剪贴板（CF_HDROP），之后可以直接在资源管理器里粘贴。
//!
//! 这是设计文档里「拖出解压」的最简单形态（M4）：不需要 OLE 拖放循环，
//! 但覆盖了绝大多数使用场景。路径必须真实存在于磁盘上，因此调用方先把
//! 选中条目解到临时目录，再调用本模块。

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, POINT};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Ole::CF_HDROP;
use windows_sys::Win32::UI::Shell::DROPFILES;

/// 写入剪贴板；成功返回 true。
///
/// 剪贴板是全局独占资源，别的程序短暂占用时 OpenClipboard 会失败，
/// 因此做几次短重试。
pub fn set_files(paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }

    // DROPFILES 头 + 每条路径 UTF-16 + 双 NUL 结尾。
    let mut wide: Vec<u16> = Vec::new();
    for path in paths {
        // 不能用 to_string_lossy：非法 UTF-16 的文件名会被替换字符改写。
        wide.extend(path.as_os_str().encode_wide());
        wide.push(0);
    }
    wide.push(0);

    let header = size_of::<DROPFILES>();
    let bytes = header + wide.len() * size_of::<u16>();

    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if memory.is_null() {
            return false;
        }
        let buffer = GlobalLock(memory);
        if buffer.is_null() {
            GlobalFree(memory);
            return false;
        }
        let drop = DROPFILES {
            pFiles: header as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: 0,
            fWide: 1, // TRUE：路径是 UTF-16
        };
        std::ptr::write(buffer as *mut DROPFILES, drop);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr(),
            (buffer as *mut u8).add(header) as *mut u16,
            wide.len(),
        );
        GlobalUnlock(memory);

        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(std::ptr::null_mut()) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if !opened {
            GlobalFree(memory);
            return false;
        }
        EmptyClipboard();
        // 成功后剪贴板接管这块内存，不能再 GlobalFree。
        if SetClipboardData(CF_HDROP as u32, memory as HANDLE).is_null() {
            CloseClipboard();
            GlobalFree(memory);
            return false;
        }
        CloseClipboard();
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::DataExchange::{GetClipboardData, IsClipboardFormatAvailable};

    /// 写进剪贴板再按 CF_HDROP 读回来，验证 DROPFILES 布局与路径编码。
    #[test]
    fn roundtrips_paths_through_clipboard() {
        let paths = vec![
            PathBuf::from(r"C:\tmp\a b.txt"),
            PathBuf::from(r"D:\东方\第1话.zip"),
        ];
        if !set_files(&paths) {
            // 剪贴板被其他进程占用时跳过，不制造假失败。
            return;
        }
        unsafe {
            if OpenClipboard(std::ptr::null_mut()) == 0 {
                return;
            }
            assert_ne!(IsClipboardFormatAvailable(CF_HDROP as u32), 0);
            let handle = GetClipboardData(CF_HDROP as u32);
            assert!(!handle.is_null());
            let buffer = GlobalLock(handle);
            assert!(!buffer.is_null());
            let drop = std::ptr::read_unaligned(buffer as *const DROPFILES);
            // packed 结构体的字段不能取引用（assert_eq 会取），先拷贝出来。
            let wide = drop.fWide;
            let offset = drop.pFiles;
            assert_eq!(wide, 1);
            let mut cursor = (buffer as *const u8).add(offset as usize) as *const u16;
            let mut read = Vec::new();
            loop {
                let mut text = Vec::new();
                while *cursor != 0 {
                    text.push(*cursor);
                    cursor = cursor.add(1);
                }
                cursor = cursor.add(1);
                if text.is_empty() {
                    break;
                }
                read.push(PathBuf::from(String::from_utf16_lossy(&text)));
            }
            GlobalUnlock(handle);
            CloseClipboard();
            assert_eq!(read, paths);
        }
    }
}
