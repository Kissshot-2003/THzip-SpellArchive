//! 任务栏进度：通过 `ITaskbarList3` 把当前任务进度画到 Windows 任务栏按钮上。
//!
//! `windows-sys` 只提供 `CLSID_TaskbarList` 与 `TBPFLAG` 常量，不声明
//! `ITaskbarList3` 接口，因此这里按官方 vtable 布局手写前缀声明：
//! 字段顺序必须与 `shobjidl.h` 完全一致，我们只读到 `SetProgressState` 为止。
//! 该接口自 Windows 7 起冻结，布局不会变。
//!
//! 任何一步失败（COM 未初始化、CreateInstance 失败）都只是没有任务栏进度，
//! 不影响应用本身：`Taskbar::new` 返回 None，调用方静默跳过。

use std::ffi::c_void;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::UI::Shell::{
    TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED, TBPFLAG, TaskbarList,
};
use windows_sys::core::{GUID, HRESULT};

/// `IID_ITaskbarList3`（shobjidl.h）。
const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);

/// 只声明到 `SetProgressState` 为止的 vtable 前缀。
#[allow(dead_code)] // 前缀之外的方法只用于占住布局，从不调用
#[repr(C)]
struct Vtbl {
    // IUnknown
    query_interface:
        unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    // ITaskbarList
    hr_init: unsafe extern "system" fn(*mut c_void) -> HRESULT,
    add_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    delete_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    activate_tab: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    set_active_alt: unsafe extern "system" fn(*mut c_void, HWND) -> HRESULT,
    // ITaskbarList2
    mark_fullscreen_window: unsafe extern "system" fn(*mut c_void, HWND, i32) -> HRESULT,
    // ITaskbarList3
    set_progress_value: unsafe extern "system" fn(*mut c_void, HWND, u64, u64) -> HRESULT,
    set_progress_state: unsafe extern "system" fn(*mut c_void, HWND, TBPFLAG) -> HRESULT,
}

#[repr(C)]
struct TaskbarList3 {
    vtbl: *const Vtbl,
}

/// 任务栏进度状态，对应 `TBPFLAG` 的常用三态加错误态。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProgressState {
    Normal,
    Paused,
    Indeterminate,
    Error,
    None,
}

impl ProgressState {
    fn flag(self) -> TBPFLAG {
        match self {
            Self::Normal => TBPF_NORMAL,
            Self::Paused => TBPF_PAUSED,
            Self::Indeterminate => TBPF_INDETERMINATE,
            Self::Error => TBPF_ERROR,
            Self::None => TBPF_NOPROGRESS,
        }
    }
}

pub struct Taskbar {
    list: *mut TaskbarList3,
    hwnd: HWND,
    /// 本对象是否负责配对 CoUninitialize（S_OK / S_FALSE 都需要）。
    com_owned: bool,
}

impl Taskbar {
    /// 绑定窗口；失败返回 None（没有进度条，但应用照常运行）。
    pub fn new(hwnd: HWND) -> Option<Self> {
        // winit 通常已初始化 OLE（STA）；重复初始化会返回 S_FALSE，也要配对释放。
        let hr = unsafe {
            CoInitializeEx(std::ptr::null(), 0x2 /* COINIT_APARTMENTTHREADED */)
        };
        let com_owned = hr >= 0;
        if hr < 0 && hr != -2147417850
        /* RPC_E_CHANGED_MODE：已是别的套间，直接用 */
        {
            crate::logging::warn_fields(
                "taskbar",
                "CoInitializeEx failed",
                &[("hr", &format!("{hr:#010X}"))],
            );
            return None;
        }
        let mut raw: *mut c_void = std::ptr::null_mut();
        let create = unsafe {
            CoCreateInstance(
                &TaskbarList,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                &mut raw,
            )
        };
        if create < 0 || raw.is_null() {
            crate::logging::warn_fields(
                "taskbar",
                "CoCreateInstance failed",
                &[("hr", &format!("{create:#010X}"))],
            );
            if com_owned {
                unsafe { CoUninitialize() };
            }
            return None;
        }
        let list = raw as *mut TaskbarList3;
        let vtbl = unsafe { (*list).vtbl };
        let init = unsafe { ((*vtbl).hr_init)(raw) };
        if init < 0 {
            crate::logging::warn_fields(
                "taskbar",
                "ITaskbarList::HrInit failed",
                &[("hr", &format!("{init:#010X}"))],
            );
            unsafe {
                ((*vtbl).release)(raw);
                if com_owned {
                    CoUninitialize();
                }
            }
            return None;
        }
        crate::logging::info_fields(
            "taskbar",
            "progress enabled",
            &[("hwnd", &format!("{hwnd:p}"))],
        );
        Some(Self {
            list,
            hwnd,
            com_owned,
        })
    }

    /// 设置进度与状态；同一状态重复调用由调用方去重。
    pub fn set_progress(&self, state: ProgressState, done: u64, total: u64) {
        unsafe {
            let vtbl = (*self.list).vtbl;
            let state_hr =
                ((*vtbl).set_progress_state)(self.list as *mut c_void, self.hwnd, state.flag());
            let mut value_hr: HRESULT = 0;
            if state == ProgressState::Normal
                || state == ProgressState::Paused
                || state == ProgressState::Indeterminate
            {
                let total = total.max(1);
                value_hr = ((*vtbl).set_progress_value)(
                    self.list as *mut c_void,
                    self.hwnd,
                    done.min(total),
                    total,
                );
            }
            if state_hr < 0 || value_hr < 0 {
                crate::logging::warn_fields(
                    "taskbar",
                    "set progress failed",
                    &[
                        ("state_hr", &format!("{state_hr:#010X}")),
                        ("value_hr", &format!("{value_hr:#010X}")),
                    ],
                );
            }
        }
    }
}

impl Drop for Taskbar {
    fn drop(&mut self) {
        unsafe {
            let vtbl = (*self.list).vtbl;
            ((*vtbl).set_progress_state)(self.list as *mut c_void, self.hwnd, TBPF_NOPROGRESS);
            ((*vtbl).release)(self.list as *mut c_void);
            if self.com_owned {
                CoUninitialize();
            }
        }
    }
}
