use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use windows::Win32::Foundation::{E_NOTIMPL, S_FALSE, S_OK};
use windows::Win32::System::Com::{CoTaskMemAlloc, CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECS_ENABLED, ECS_HIDDEN, IEnumExplorerCommand, IEnumExplorerCommand_Impl,
    IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, SIGDN_FILESYSPATH,
};
use windows::core::{GUID, HRESULT, PCWSTR, PWSTR, Ref, Result, implement};

/// THzip 命令的 CLSID；必须与稀疏包清单里的 clsid 一致。
pub const CLSID_THZIP_COMMAND: GUID = GUID::from_u128(0x7b3f4a2c_9d8e_4f1a_b6c5_0e2d8a9f4c71);

/// 子命令种类；顺序即菜单顺序。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Open,
    ExtractHere,
    ExtractTo,
    AddToZip,
}

const VERBS: [Verb; 4] = [
    Verb::Open,
    Verb::ExtractHere,
    Verb::ExtractTo,
    Verb::AddToZip,
];

impl Verb {
    fn title(self) -> &'static str {
        let locale = locale();
        match (self, locale) {
            (Self::Open, "en-US") => "Open archive",
            (Self::Open, "ja-JP") => "アーカイブを開く",
            (Self::Open, _) => "打开归档",
            (Self::ExtractHere, "en-US") => "Extract here",
            (Self::ExtractHere, "ja-JP") => "ここに展開",
            (Self::ExtractHere, _) => "解压到当前文件夹",
            (Self::ExtractTo, "en-US") => "Extract to folder",
            (Self::ExtractTo, "ja-JP") => "フォルダに展開",
            (Self::ExtractTo, _) => "解压到单独文件夹",
            (Self::AddToZip, "en-US") => "Add to zip",
            (Self::AddToZip, "ja-JP") => "ZIP に追加",
            (Self::AddToZip, _) => "添加到 zip",
        }
    }

    /// 与主程序命令行保持一致（见 startup.rs）。
    fn flag(self) -> Option<&'static str> {
        match self {
            Self::Open => None,
            Self::ExtractHere => Some("--extract-here"),
            Self::ExtractTo => Some("--extract-to"),
            Self::AddToZip => Some("--add"),
        }
    }

    fn run(self, paths: &[String]) {
        if paths.is_empty() {
            return;
        }
        let mut command = std::process::Command::new(main_exe());
        if let Some(flag) = self.flag() {
            command.arg(flag);
        }
        for path in paths {
            command.arg(path);
        }
        let _ = command.spawn();
    }
}

/// 根命令：资源管理器菜单里显示为「THzip-SpellArchive」，展开是子命令。
#[implement(IExplorerCommand)]
pub struct ExplorerCommand;

/// 子命令：每种 `Verb` 一个对象。
#[implement(IExplorerCommand)]
pub struct SubCommand {
    verb: Verb,
}

/// 子命令枚举器。
#[implement(IEnumExplorerCommand)]
pub struct SubCommands {
    index: Mutex<usize>,
}

impl SubCommands {
    fn new(index: usize) -> Self {
        Self {
            index: Mutex::new(index),
        }
    }
}

/// 把字符串复制到 COM 分配的缓冲区（调用方负责 CoTaskMemFree）。
fn to_pwstr(text: &str) -> PWSTR {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let buffer = CoTaskMemAlloc(wide.len() * size_of::<u16>()) as *mut u16;
        if buffer.is_null() {
            return PWSTR::null();
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), buffer, wide.len());
        PWSTR::from_raw(buffer)
    }
}

/// 选中项的路径列表（跳过取不到文件系统路径的项）。
fn selected_paths(items: Ref<IShellItemArray>) -> Vec<String> {
    let Some(items) = items.as_ref() else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    let Ok(count) = (unsafe { items.GetCount() }) else {
        return paths;
    };
    for index in 0..count {
        let Ok(item) = (unsafe { items.GetItemAt(index) }) else {
            continue;
        };
        let Ok(display) = (unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }) else {
            continue;
        };
        let path = unsafe { display.to_string() }.unwrap_or_default();
        unsafe { CoTaskMemFree(Some(display.0 as *const core::ffi::c_void)) };
        if !path.is_empty() {
            paths.push(path);
        }
    }
    paths
}

/// 与 thzip-app/shell_menu.rs 的 `ARCHIVE_EXTENSIONS` 保持一致。
/// 菜单构建路径不做 IO，这里只按文件名后缀快速判断。
const ARCHIVE_EXTENSIONS: [&str; 12] = [
    ".zip", ".7z", ".rar", ".tar", ".gz", ".tgz", ".bz2", ".tbz2", ".xz", ".txz", ".zst", ".lz4",
];

fn is_archive(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_ascii_lowercase)
        .is_some_and(|name| {
            ARCHIVE_EXTENSIONS
                .iter()
                .any(|extension| name.ends_with(extension))
        })
}

/// 主程序位置：优先 `THZIP_EXE`，否则取本 DLL 同目录的 thzip-spellarchive.exe。
fn main_exe() -> PathBuf {
    if let Ok(path) = std::env::var("THZIP_EXE")
        && !path.is_empty()
    {
        let path = PathBuf::from(path);
        // explorer.exe 的工作目录不是应用目录：相对路径必须先绝对化再 spawn。
        return std::path::absolute(&path).unwrap_or(path);
    }
    if let Some(dll) = dll_path()
        && let Some(dir) = dll.parent()
    {
        return dir.join("thzip-spellarchive.exe");
    }
    PathBuf::from("thzip-spellarchive.exe")
}

/// 本 DLL 的完整路径。
///
/// 扩展跑在 explorer.exe 里，`std::env::current_exe()` 拿到的是资源管理器，
/// 只能通过模块地址反查自己的模块。
fn dll_path() -> Option<PathBuf> {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };

    // 用本函数的地址定位所在模块。
    let address = dll_path as *const () as *const u16;
    let mut module = HMODULE::default();
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(address),
            &mut module,
        )
        .ok()?;
    }
    let mut buffer = [0u16; 1024];
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if len == 0 {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])))
}

/// 界面语言：读主程序同一份 prefs.toml 的 `locale`，读不到按 zh-CN。
/// 每个进程只读一次（Explorer 重启后才会换语言，与旧式菜单一致）。
fn locale() -> &'static str {
    static LOCALE: OnceLock<String> = OnceLock::new();
    LOCALE.get_or_init(|| {
        prefs_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| {
                text.lines().find_map(|line| {
                    let value = line.trim().strip_prefix("locale")?.trim();
                    let value = value.strip_prefix('=')?.trim().trim_matches('"');
                    matches!(value, "zh-CN" | "en-US" | "ja-JP").then(|| value.to_owned())
                })
            })
            .unwrap_or_else(|| "zh-CN".to_owned())
    })
}

fn prefs_path() -> Option<PathBuf> {
    let exe = main_exe();
    let dir = exe.parent()?;
    let portable = dir.join("portable.flag").exists() || dir.join("themes").exists();
    if portable {
        return Some(dir.join("config").join("prefs.toml"));
    }
    std::env::var_os("APPDATA").map(|appdata| {
        PathBuf::from(appdata)
            .join("THzip-SpellArchive")
            .join("prefs.toml")
    })
}

impl IExplorerCommand_Impl for ExplorerCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(to_pwstr("THzip-SpellArchive"))
    }

    fn GetIcon(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(PWSTR::null())
    }

    fn GetToolTip(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(PWSTR::null())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(
        &self,
        psiitemarray: Ref<IShellItemArray>,
        _foktobeslow: windows::core::BOOL,
    ) -> Result<u32> {
        // 根命令只在真有选中项时出现；子命令各自再按类型判断。
        let paths = selected_paths(psiitemarray);
        Ok(if paths.is_empty() {
            ECS_HIDDEN.0 as u32
        } else {
            ECS_ENABLED.0 as u32
        })
    }

    fn Invoke(&self, psiitemarray: Ref<IShellItemArray>, _pbc: Ref<IBindCtx>) -> Result<()> {
        // 根命令被直接激活时按「打开」处理。
        let paths = selected_paths(psiitemarray);
        Verb::Open.run(&paths);
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Ok(SubCommands::new(0).into())
    }
}

impl IExplorerCommand_Impl for SubCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(to_pwstr(self.verb.title()))
    }

    fn GetIcon(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(PWSTR::null())
    }

    fn GetToolTip(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(PWSTR::null())
    }

    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(GUID::zeroed())
    }

    fn GetState(
        &self,
        psiitemarray: Ref<IShellItemArray>,
        _foktobeslow: windows::core::BOOL,
    ) -> Result<u32> {
        let paths = selected_paths(psiitemarray);
        let enabled = match self.verb {
            // 「添加到 zip」对任意文件/目录都成立。
            Verb::AddToZip => !paths.is_empty(),
            // 打开/解压只对归档有意义。
            _ => paths
                .iter()
                .any(|path| is_archive(std::path::Path::new(path))),
        };
        Ok(if enabled {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(&self, psiitemarray: Ref<IShellItemArray>, _pbc: Ref<IBindCtx>) -> Result<()> {
        let paths = selected_paths(psiitemarray);
        self.verb.run(&paths);
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(windows::core::Error::from_hresult(E_NOTIMPL))
    }
}

impl IEnumExplorerCommand_Impl for SubCommands_Impl {
    fn Next(
        &self,
        celt: u32,
        puicommand: *mut Option<IExplorerCommand>,
        pceltfetched: *mut u32,
    ) -> HRESULT {
        // COM 规范：celt > 1 时必须提供 pceltfetched。
        if puicommand.is_null() || (pceltfetched.is_null() && celt > 1) {
            return windows::Win32::Foundation::E_POINTER;
        }
        let mut index = self.index.lock().expect("sub command index poisoned");
        let mut fetched = 0u32;
        while fetched < celt && *index < VERBS.len() {
            let command: IExplorerCommand = SubCommand {
                verb: VERBS[*index],
            }
            .into();
            unsafe { puicommand.add(fetched as usize).write(Some(command)) };
            *index += 1;
            fetched += 1;
        }
        if !pceltfetched.is_null() {
            unsafe { *pceltfetched = fetched };
        }
        if fetched == celt { S_OK } else { S_FALSE }
    }

    fn Skip(&self, celt: u32) -> Result<()> {
        let mut index = self.index.lock().expect("sub command index poisoned");
        *index = (*index + celt as usize).min(VERBS.len());
        Ok(())
    }

    fn Reset(&self) -> Result<()> {
        *self.index.lock().expect("sub command index poisoned") = 0;
        Ok(())
    }

    fn Clone(&self) -> Result<IEnumExplorerCommand> {
        let index = *self.index.lock().expect("sub command index poisoned");
        Ok(SubCommands::new(index).into())
    }
}

#[cfg(test)]
mod tests {
    use super::is_archive;
    use std::path::Path;

    #[test]
    fn archive_suffixes_match_the_app_list() {
        assert!(is_archive(Path::new(r"C:\x\a.zip")));
        assert!(is_archive(Path::new("a.TAR.GZ")));
        assert!(is_archive(Path::new("a.7z")));
        assert!(!is_archive(Path::new("a.txt")));
        assert!(!is_archive(Path::new("no-extension")));
    }
}
