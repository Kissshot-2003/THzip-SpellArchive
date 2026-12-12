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

use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, E_NOINTERFACE, S_FALSE, S_OK};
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
            return E_NOINTERFACE;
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
    result.unwrap_or(E_NOINTERFACE)
}

/// COM 服务器导出：M1 常驻内存，不允许卸载。
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

/// 仅供测试：通过 IUnknown 指针拿回命令对象并读标题，
/// 验证 vtable 布局与引用计数。
#[cfg(test)]
mod tests {
    use windows::Win32::UI::Shell::IExplorerCommand;

    use crate::command::{CLSID_THZIP_COMMAND, ExplorerCommand};

    #[test]
    fn command_object_exposes_title() {
        let command: IExplorerCommand = ExplorerCommand.into();
        let title = unsafe { command.GetTitle(None) }.expect("GetTitle should succeed");
        let text = unsafe { title.to_string() }.expect("title should be valid utf-16");
        assert!(!text.is_empty());
        // CLSID 已固定，不能随手改：稀疏包清单里引用的就是它。
        assert_ne!(CLSID_THZIP_COMMAND, windows::core::GUID::zeroed());
        drop(command);
    }
}
