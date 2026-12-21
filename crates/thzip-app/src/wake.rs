//! 后台唤醒线程：handoff 文件、主题目录签名、托盘事件三件轮询
//! 不再占用 UI 帧率。
//!
//! 旧方案空闲时每 500ms 全帧重绘（egui 是立即模式，每帧重跑整个 `ui()`
//! 闭包），只为养 250ms 的 handoff 轮询与 1s 的主题签名扫描。现在轮询挪到
//! 本线程：任何一件事有变化才 `ctx.request_repaint()`，空闲时窗口真正睡眠。
//! 托盘通道只查 `len()` 不消费，事件仍由 UI 线程的 `Tray::poll` 统一处理。
//!
//! 线程退出：`WakeHub` 随 `ThzipApp` 一起析构时置 stop 标志；线程以
//! 100ms 为步长检查，最多一个步长后退出。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui;
use tray_icon::TrayIconEvent;
use tray_icon::menu::MenuEvent;

use crate::startup::StartupRequest;

const TICK: Duration = Duration::from_millis(100);
const HANDOFF_EVERY: Duration = Duration::from_millis(250);
const THEME_EVERY: Duration = Duration::from_secs(1);
/// handoff 文件超过这个年龄视为陈旧残留，直接清理（与旧轮询一致）。
const HANDOFF_STALE: Duration = Duration::from_secs(15);

/// 被观察的归档及其已知修改时间。
type ArchiveWatch = Option<(PathBuf, Option<std::time::SystemTime>)>;

/// UI 与唤醒线程之间的共享状态。UI 侧只读/取走，线程侧只写入。
pub(crate) struct WakeHub {
    startup: Arc<Mutex<Vec<StartupRequest>>>,
    theme_dirty: Arc<AtomicBool>,
    /// 正在被观察的归档文件及其已知修改时间；None 表示没有打开的归档。
    archive_watch: Arc<Mutex<ArchiveWatch>>,
    archive_changed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl WakeHub {
    /// UI 帧开头调用：取走 handoff 转交的启动请求（可能多条）。
    pub(crate) fn take_startup(&self) -> Vec<StartupRequest> {
        let mut slot = self.startup.lock().expect("wake hub poisoned");
        std::mem::take(&mut *slot)
    }

    /// UI 帧开头调用：主题文件是否有变化；读走即清零。
    pub(crate) fn take_theme_dirty(&self) -> bool {
        self.theme_dirty.swap(false, Ordering::Relaxed)
    }

    /// 主题导入完成等需要立即热重载的路径调用，不等线程的 1s 周期。
    pub(crate) fn mark_theme_dirty(&self) {
        self.theme_dirty.store(true, Ordering::Relaxed);
    }

    /// 打开/切换/关闭归档时同步观察目标；同时清掉尚未消费的变更标志，
    /// 避免自己刚写过的包触发一次多余的重载。
    pub(crate) fn set_archive_watch(&self, path: Option<&Path>) {
        let mtime = path
            .and_then(|path| std::fs::metadata(path).ok())
            .and_then(|meta| meta.modified().ok());
        if let Ok(mut slot) = self.archive_watch.lock() {
            *slot = path.map(|path| (path.to_path_buf(), mtime));
        }
        self.archive_changed.store(false, Ordering::Relaxed);
    }

    /// 归档文件在磁盘上被外部改动过；读走即清零。
    pub(crate) fn take_archive_changed(&self) -> bool {
        self.archive_changed.swap(false, Ordering::Relaxed)
    }
}

impl Drop for WakeHub {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

/// 启动唤醒线程并返回 UI 侧句柄。
pub(crate) fn spawn(ctx: &egui::Context) -> WakeHub {
    let hub = WakeHub {
        startup: Arc::new(Mutex::new(Vec::new())),
        theme_dirty: Arc::new(AtomicBool::new(false)),
        archive_watch: Arc::new(Mutex::new(None)),
        archive_changed: Arc::new(AtomicBool::new(false)),
        stop: Arc::new(AtomicBool::new(false)),
    };
    // 启动时刻的签名作为基线：应用启动后 1 秒内的正常状态不会被当成"变化"。
    let baseline = crate::theme::loader::signature();
    std::thread::Builder::new()
        .name("thzip-wake".to_owned())
        .spawn({
            let ctx = ctx.clone();
            let startup = Arc::clone(&hub.startup);
            let theme_dirty = Arc::clone(&hub.theme_dirty);
            let archive_watch = Arc::clone(&hub.archive_watch);
            let archive_changed = Arc::clone(&hub.archive_changed);
            let stop = Arc::clone(&hub.stop);
            move || {
                run(
                    ctx,
                    startup,
                    theme_dirty,
                    archive_watch,
                    archive_changed,
                    stop,
                    baseline,
                )
            }
        })
        .expect("spawn wake thread");
    hub
}

#[allow(clippy::too_many_arguments)]
fn run(
    ctx: egui::Context,
    startup: Arc<Mutex<Vec<StartupRequest>>>,
    theme_dirty: Arc<AtomicBool>,
    archive_watch: Arc<Mutex<ArchiveWatch>>,
    archive_changed: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    mut signature: Option<(u64, std::time::SystemTime)>,
) {
    let mut next_handoff = Instant::now();
    let mut next_theme = Instant::now() + THEME_EVERY;
    let mut wake = false;

    loop {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let now = Instant::now();

        if now >= next_handoff {
            next_handoff = now + HANDOFF_EVERY;
            if take_handoff(&startup) {
                wake = true;
            }
        }

        if now >= next_theme {
            next_theme = now + THEME_EVERY;
            let current = crate::theme::loader::signature();
            if current != signature {
                signature = current;
                theme_dirty.store(true, Ordering::Relaxed);
                wake = true;
            }
            // 打开的归档文件若被外部修改，1s 内感知并叫醒 UI 自动重载。
            if let Ok(mut slot) = archive_watch.lock()
                && let Some((path, known)) = slot.as_mut()
            {
                let current = std::fs::metadata(&*path)
                    .ok()
                    .and_then(|meta| meta.modified().ok());
                if current.is_some() && current != *known {
                    *known = current;
                    archive_changed.store(true, Ordering::Relaxed);
                    wake = true;
                }
            }
        }

        // 托盘事件只探测不消费；真正取事件的还是 UI 线程的 Tray::poll。
        if tray_events_pending() {
            wake = true;
        }

        if wake {
            wake = false;
            ctx.request_repaint();
        }

        std::thread::sleep(TICK);
    }
}

/// 与旧 UI 线程轮询同一条规则：文件在就取走；超过 15s 的视为陈旧残留清理。
/// 返回是否取到了请求。
fn take_handoff(startup: &Mutex<Vec<StartupRequest>>) -> bool {
    let Some(path) = crate::prefs::handoff_path() else {
        return false;
    };
    let Ok(meta) = std::fs::metadata(&path) else {
        return false;
    };
    let stale = meta
        .modified()
        .ok()
        .and_then(|time| time.elapsed().ok())
        .is_some_and(|age| age > HANDOFF_STALE);
    if stale {
        let _ = std::fs::remove_file(&path);
        return false;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let _ = std::fs::remove_file(&path);
    if text.is_empty() {
        return false;
    }
    let request = StartupRequest::from_handoff(&text);
    let count = request.paths.len();
    if count == 0 {
        return false;
    }
    if let Ok(mut slot) = startup.lock() {
        slot.push(request);
    }
    // 唤醒由调用方负责（返回真即 request_repaint）；
    // 把窗口拉回前台的 ViewportCommand 在 UI 帧的 take_startup 路径里执行。
    true
}

fn tray_events_pending() -> bool {
    !MenuEvent::receiver().is_empty() || !TrayIconEvent::receiver().is_empty()
}
