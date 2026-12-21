use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_NOINTERFACE, E_POINTER};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::UI::Shell::IExplorerCommand;
use windows::core::{BOOL, GUID, IUnknown, Interface, Ref, Result, implement};

use crate::command::ExplorerCommand;

/// 只产出 `ExplorerCommand` 的类工厂。
#[implement(IClassFactory)]
pub struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        punkouter: Ref<IUnknown>,
        riid: *const GUID,
        ppvobject: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if riid.is_null() || ppvobject.is_null() {
            return Err(windows::core::Error::from_hresult(E_POINTER));
        }
        unsafe { *ppvobject = core::ptr::null_mut() };
        if !punkouter.is_null() {
            return Err(windows::core::Error::from_hresult(CLASS_E_NOAGGREGATION));
        }
        if unsafe { *riid } != IExplorerCommand::IID && unsafe { *riid } != IUnknown::IID {
            return Err(windows::core::Error::from_hresult(E_NOINTERFACE));
        }
        let command: IExplorerCommand = ExplorerCommand.into();
        // 调用方也可能要 IUnknown（COM 聚合/引用计数路径），必须按请求的 IID 返回。
        if unsafe { *riid } == IUnknown::IID {
            let unknown: IUnknown = command.cast()?;
            unsafe { *ppvobject = unknown.into_raw() };
        } else {
            unsafe { *ppvobject = command.into_raw() };
        }
        Ok(())
    }

    fn LockServer(&self, _flock: BOOL) -> Result<()> {
        Ok(())
    }
}
