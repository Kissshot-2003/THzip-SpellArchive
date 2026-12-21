//! THzip 的 Windows 资源管理器外壳扩展（COM 服务器 DLL）。
//!
//! 设计见 `docs/design/win11-context-menu.md`。M1 提供：
//! `DllGetClassObject` / `DllCanUnloadNow` 与一个可实例化的
//! `IExplorerCommand`（标题 / 状态 / 打开归档）。
//!
//! 这个 DLL 会被加载进 explorer.exe：所有导出函数都必须
//! `catch_unwind`，panic 不能跨 FFI 边界。

mod command;
mod factory;

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_FAIL, E_NOINTERFACE, E_POINTER, S_FALSE, S_OK,
};
use windows::Win32::System::Com::IClassFactory;
use windows::core::{GUID, HRESULT, Interface};

pub use command::CLSID_THZIP_COMMAND;

/// COM 服务器导出：返回类工厂。
///
/// # Safety
/// 由 COM 运行时按 `IClassFactory` 契约调用；指针在调用期间有效。
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut core::ffi::c_void,
) -> HRESULT {
    let result = std::panic::catch_unwind(|| unsafe {
        if rclsid.is_null() || riid.is_null() || ppv.is_null() {
            return E_POINTER;
        }
        *ppv = core::ptr::null_mut();
        if *rclsid != CLSID_THZIP_COMMAND {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        if *riid != IClassFactory::IID {
            return E_NOINTERFACE;
        }
        let factory: IClassFactory = factory::ClassFactory.into();
        *ppv = factory.into_raw();
        S_OK
    });
    result.unwrap_or(E_FAIL)
}

/// COM 服务器导出：当前没有对象计数，DLL 常驻到 explorer 退出。
/// TODO(M3)：加全局对象计数，最后一个对象释放后允许卸载。
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

/// 仅供测试：通过接口方法调用验证 vtable 布局、枚举器与引用计数。
#[cfg(test)]
mod tests {
    use windows::Win32::Foundation::{S_FALSE, S_OK};
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{IEnumExplorerCommand, IExplorerCommand};

    use crate::command::{CLSID_THZIP_COMMAND, ExplorerCommand};

    fn title_of(command: &IExplorerCommand) -> String {
        let title = unsafe { command.GetTitle(None) }.expect("GetTitle should succeed");
        let text = unsafe { title.to_string() }.expect("title should be valid utf-16");
        unsafe { CoTaskMemFree(Some(title.0 as *const core::ffi::c_void)) };
        text
    }

    #[test]
    fn command_object_exposes_title() {
        let command: IExplorerCommand = ExplorerCommand.into();
        assert!(!title_of(&command).is_empty());
        // CLSID 已固定，不能随手改：稀疏包清单里引用的就是它。
        assert_ne!(CLSID_THZIP_COMMAND, windows::core::GUID::zeroed());
        drop(command);
    }

    #[test]
    fn enumerates_four_sub_commands() {
        let command: IExplorerCommand = ExplorerCommand.into();
        let enumerator: IEnumExplorerCommand =
            unsafe { command.EnumSubCommands() }.expect("sub commands");
        let mut items: [Option<IExplorerCommand>; 4] = Default::default();
        let mut fetched = 0u32;
        let hr = unsafe { enumerator.Next(&mut items, Some(&mut fetched as *mut u32)) };
        assert_eq!(hr, S_OK);
        assert_eq!(fetched, 4);
        for item in items.into_iter().flatten() {
            assert!(!title_of(&item).is_empty());
        }
        // 取完后再取返回 S_FALSE。
        let mut none: [Option<IExplorerCommand>; 1] = Default::default();
        let hr = unsafe { enumerator.Next(&mut none, None) };
        assert_eq!(hr, S_FALSE);
        // Reset 之后又能取到第一条。
        unsafe { enumerator.Reset() }.expect("reset");
        let mut first: [Option<IExplorerCommand>; 1] = Default::default();
        let hr = unsafe { enumerator.Next(&mut first, None) };
        assert_eq!(hr, S_OK);
        assert!(first[0].is_some());
    }
}
