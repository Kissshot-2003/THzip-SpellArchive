use std::path::PathBuf;

use windows::Win32::Foundation::E_NOTIMPL;
use windows::Win32::System::Com::{CoTaskMemAlloc, CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECS_ENABLED, IEnumExplorerCommand, IExplorerCommand, IExplorerCommand_Impl,
    IShellItemArray, SIGDN_FILESYSPATH,
};
use windows::core::{GUID, PCWSTR, PWSTR, Ref, Result, implement};

/// THzip 命令的 CLSID；必须与稀疏包清单里的 clsid 一致。
pub const CLSID_THZIP_COMMAND: GUID = GUID::from_u128(0x7b3f4a2c_9d8e_4f1a_b6c5_0e2d8a9f4c71);

/// 资源管理器右键菜单里的 THzip 命令。
#[implement(IExplorerCommand)]
pub struct ExplorerCommand;

impl ExplorerCommand {
    /// 菜单标题。语言无关的固定名，M2 再按界面语言本地化。
    fn title() -> &'static str {
        "THzip-SpellArchive"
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

/// 主程序位置：优先 `THZIP_EXE`，否则取本 DLL 同目录的 thzip-spellarchive.exe。
fn main_exe() -> PathBuf {
    if let Ok(path) = std::env::var("THZIP_EXE")
        && !path.is_empty()
    {
        return PathBuf::from(path);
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

impl IExplorerCommand_Impl for ExplorerCommand_Impl {
    fn GetTitle(&self, _psiitemarray: Ref<IShellItemArray>) -> Result<PWSTR> {
        Ok(to_pwstr(ExplorerCommand::title()))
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
        _psiitemarray: Ref<IShellItemArray>,
        _foktobeslow: windows::core::BOOL,
    ) -> Result<u32> {
        Ok(ECS_ENABLED.0 as u32)
    }

    fn Invoke(&self, psiitemarray: Ref<IShellItemArray>, _pbc: Ref<IBindCtx>) -> Result<()> {
        let Some(items) = psiitemarray.as_ref() else {
            return Ok(());
        };
        let count = unsafe { items.GetCount()? };
        let mut paths: Vec<String> = Vec::new();
        for index in 0..count {
            let item = unsafe { items.GetItemAt(index)? };
            let display = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH)? };
            let path = unsafe { display.to_string() }.unwrap_or_default();
            unsafe { CoTaskMemFree(Some(display.0 as *const core::ffi::c_void)) };
            if !path.is_empty() {
                paths.push(path);
            }
        }
        if paths.is_empty() {
            return Ok(());
        }
        // 与旧式菜单动词一致：把所有选中路径交给主程序，由它决定打开/解压。
        let mut command = std::process::Command::new(main_exe());
        for path in &paths {
            command.arg(path);
        }
        let _ = command.spawn();
        Ok(())
    }

    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(windows::core::Error::from_hresult(E_NOTIMPL))
    }
}
