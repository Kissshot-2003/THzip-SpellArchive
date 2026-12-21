use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use crate::i18n::{Locale, TextKey, Translator};
use crate::startup::{StartupIntent, StartupRequest, add_output, extract_target};
use crate::theme::ThemeStore;
use crate::tray::{Tray, TrayAction};
use eframe::egui;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use thzip_core::SevenZOptions;
use thzip_core::backend::name_codec::NameOverride;
use thzip_core::natural::natural_cmp;
use thzip_core::plan::{DecisionTable, OverwritePolicy};
use thzip_core::secret::SecretString;
use thzip_core::task::{SharedReader, TaskEvent, TaskId, TaskOp, TaskPhase, TaskRunner};
use thzip_core::types::{ArchiveEntry, ArchiveKind, Method};

mod state;
pub use state::*;
mod filter;
mod pack;
mod relocate;
pub(crate) use filter::*;
pub(crate) use pack::*;
#[cfg(test)]
pub(crate) use relocate::*;
#[cfg(test)]
mod tests;

pub struct ThzipApp {
    pub tr: Translator,
    pub themes: ThemeStore,
    pub locale: Locale,
    pub show_settings: bool,
    /// 归档属性窗口是否打开。
    pub show_properties: bool,
    pub show_first_run_hint: bool,
    pub close_to_tray: bool,
    pub remember_password: bool,
    pub reduce_motion: bool,
    pub high_contrast: bool,
    /// 外观：None = 跟随系统，Some(false) = 深色，Some(true) = 浅色。
    pub light_mode: Option<bool>,
    pub only_anomalies: bool,
    /// 归档表扁平视图：所有条目一次列出，不按目录逐层。
    pub flat_view: bool,
    /// 归档表各列可见性（8 列，名称与标记固定可见）。
    pub column_visibility: Vec<bool>,
    /// 启动时恢复上次标签页。
    pub restore_session: bool,
    pub pack_templates: Vec<crate::prefs::PackTemplate>,

    pub dir: PathBuf,
    pub dir_items: Vec<DirItem>,
    /// 文件浏览器的路径编辑框；None 表示只显示当前路径。
    pub dir_edit: Option<String>,
    /// 文件浏览器的过滤词；只影响左侧列表，不写配置。
    pub dir_filter: String,
    /// 最近打开的归档，最新的在前。
    pub recent_archives: Vec<PathBuf>,
    /// 文件浏览器书签（目录绝对路径）。
    pub bookmarks: Vec<String>,
    /// 最近访问过的目录，最新的在前。
    pub history: Vec<String>,
    /// 归档表右侧常驻预览窗格（与弹窗预览共用 `preview` 状态）。
    pub preview_pane: bool,
    /// 已为哪个条目发起过预览加载：目录等不可预览的条目不会每帧重试。
    pub preview_attempt: Option<thzip_core::types::EntryId>,

    pub archive_name: String,
    pub archive_kind: Option<ArchiveKind>,
    pub archive_path: Option<PathBuf>,
    pub reader: Option<SharedReader>,
    pub entries: Vec<ArchiveEntry>,
    /// 文件名编码覆盖；在预检面板切换，只重解码名字不重读包体。
    pub name_override: NameOverride,
    pub comment: Option<String>,
    pub preview: Option<PreviewView>,
    pub search: String,
    /// 归档内当前浏览目录（不带尾分隔符）；空串是根。
    pub archive_dir: String,
    pub focus_search: bool,
    pub selected: std::collections::BTreeSet<usize>,
    pub last_selected: Option<usize>,
    /// 键盘移动后要滚到的可见行位置；由归档表消费一次。
    pub scroll_to_row: Option<usize>,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    /// 最近一次解压/测试的异常条目，与当前标签页同步。
    pub outcomes: EntryOutcomes,
    /// 条目 / 结果代次：任何改动 `entries` 或 `outcomes` 的路径都要调
    /// `invalidate_rows`，否则归档表的行缓存会拿着旧输入继续命中。
    rows_gen: u64,
    /// 归档表行集缓存：`filtered_entries` 的过滤 + 排序结果。
    rows_cache: Option<(RowsKey, Vec<usize>)>,
    /// 用户拖动后的列宽（名称/大小/压缩后/比率/方法/时间/CRC/标记）。
    pub column_widths: Option<Vec<f32>>,
    /// 非活动标签页的快照；`tabs[active_tab]` 是空占位，活动数据在字段里。
    pub tabs: Vec<ArchiveTab>,
    pub active_tab: usize,
    pub particles: Vec<Particle>,
    pub particle_seed: u32,
    pub particle_accum: f32,
    pub commands: CommandPaletteState,
    /// 打开成功后要自动执行的启动动作（解压到当前目录等）。
    startup: Option<StartupRequest>,
    /// 归档重写任务：完成后需要重新打开该路径。
    pending_rewrite: Option<(TaskId, PathBuf)>,
    /// 单条目提取任务：完成后按意图打开内层归档或交给默认程序。
    pending_entry: Option<PendingEntry>,
    /// 最近一次「打开归档」任务及其路径：失败时用它定位密码框，而不是当前标签页。
    pending_open: Option<(TaskId, PathBuf)>,
    /// 启动恢复的待打开队列：尾部先打开，活动页最后打开。
    restore_queue: Vec<PathBuf>,
    /// 本次运行创建的嵌套提取临时目录；退出时清理，异常退出由启动清扫兜底。
    nested_temps: Vec<PathBuf>,
    /// 「复制为文件」任务：完成后把临时目录里的文件放进剪贴板。
    pending_clipboard: Option<(TaskId, PathBuf)>,

    pub runner: TaskRunner,
    pub tasks: Vec<TaskView>,
    pub pending_password: Option<PendingPassword>,
    pub pending_extract: Option<PendingExtract>,
    pub relocate: Option<RelocateDialog>,
    pub show_pack: bool,
    pub pack_state: PackState,

    pub status: String,
    pub limits: thzip_core::Limits,

    settings_dirty: bool,
    last_settings_save: Instant,
    /// 设置页两个注册表开关的读数缓存（安装状态 / 经典菜单），带时间戳。
    shell_state: Option<((bool, bool), Instant)>,
    /// 后台唤醒线程的句柄：handoff / 主题签名 / 托盘事件的探测都在线程里。
    wake: crate::wake::WakeHub,
    /// 任务栏进度（ITaskbarList3）；窗口句柄首帧才拿得到，失败则一直 None。
    taskbar: Option<crate::taskbar::Taskbar>,
    taskbar_tried: bool,
    /// 上一次提交给任务栏的 (状态, 已完成, 总量)，避免每帧重复 COM 调用。
    last_taskbar: Option<(crate::taskbar::ProgressState, u64, u64)>,
    /// 任务完成/失败后请求任务栏闪烁，直到用户回到窗口。
    request_attention: bool,
    /// 上一次写入托盘的忙碌提示（活动任务数），避免每帧改托盘。
    last_tray_busy: Option<usize>,
    window_size: Option<[f32; 2]>,
    window_pos: Option<[f32; 2]>,
    window_maximized: bool,
    /// 当前窗口标题；只在归档切换时发一次 ViewportCommand。
    window_title: String,
    /// 首帧才拿得到显示器信息，用它保证只做一次"窗口是否还在屏幕内"的校验。
    window_checked: bool,
    tray: Option<Tray>,
    quitting: bool,
}

impl ThzipApp {
    pub fn new(cc: &eframe::CreationContext<'_>, startup: Option<StartupRequest>) -> Self {
        install_cjk_fonts(&cc.egui_ctx);

        let prefs = crate::prefs::Prefs::load();
        let mut themes = ThemeStore::load();
        if let Some(theme) = prefs.theme.as_deref() {
            themes.select_by_id(theme);
        }
        // 显示层开关必须在首次 apply 之前生效，否则启动会闪一下默认配色。
        themes.set_high_contrast(prefs.high_contrast);
        themes.set_reduce_motion(prefs.reduce_motion);
        themes.set_light(resolve_light_mode(prefs.light_mode));
        themes.ensure_loaded(&cc.egui_ctx);
        let locale = Locale::from_code(&prefs.locale).unwrap_or(Locale::ZhCn);
        let mut tr = Translator::new();
        tr.locale = locale;
        tr.prefer_standard = prefs.prefer_standard;
        tr.set_theme(themes.current());

        let dir = prefs
            .last_dir
            .as_ref()
            .map(PathBuf::from)
            .filter(|path| path.is_dir())
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| ".".into()));
        let tray = Tray::new(&tr);
        let status_ready = tr.t(TextKey::StatusReady);

        let mut app = Self {
            tr,
            themes,
            locale,
            show_settings: false,
            show_properties: false,
            show_first_run_hint: prefs.show_hint,
            close_to_tray: prefs.close_to_tray,
            remember_password: prefs.remember_password,
            reduce_motion: prefs.reduce_motion,
            high_contrast: prefs.high_contrast,
            light_mode: prefs.light_mode,
            only_anomalies: prefs.only_anomalies,
            flat_view: prefs.flat_view,
            column_visibility: prefs.column_visibility.clone(),
            restore_session: prefs.restore_session,
            pack_templates: prefs.pack_templates.clone(),
            dir,
            dir_items: Vec::new(),
            dir_edit: None,
            dir_filter: String::new(),
            recent_archives: prefs.recent_archives.iter().map(PathBuf::from).collect(),
            bookmarks: prefs.bookmarks.clone(),
            history: prefs.history.clone(),
            preview_pane: prefs.preview_pane,
            preview_attempt: None,
            archive_name: String::new(),
            archive_kind: None,
            archive_path: None,
            reader: None,
            entries: Vec::new(),
            name_override: NameOverride::default(),
            comment: None,
            preview: None,
            search: String::new(),
            archive_dir: String::new(),
            focus_search: false,
            selected: std::collections::BTreeSet::new(),
            last_selected: None,
            scroll_to_row: None,
            sort_key: prefs
                .sort_key
                .as_deref()
                .and_then(SortKey::from_str)
                .unwrap_or(SortKey::Name),
            sort_asc: prefs.sort_asc,
            outcomes: EntryOutcomes::default(),
            rows_gen: 0,
            rows_cache: None,
            column_widths: prefs.column_widths.clone(),
            tabs: vec![ArchiveTab::default()],
            active_tab: 0,
            particles: Vec::new(),
            particle_seed: SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.subsec_nanos() ^ duration.as_secs() as u32)
                .unwrap_or(0x9E37_79B9),
            particle_accum: 0.0,
            commands: CommandPaletteState::default(),
            startup: None,
            pending_rewrite: None,
            pending_entry: None,
            pending_open: None,
            restore_queue: Vec::new(),
            nested_temps: Vec::new(),
            pending_clipboard: None,
            runner: TaskRunner::new(2),
            tasks: Vec::new(),
            pending_password: None,
            pending_extract: None,
            relocate: None,
            show_pack: false,
            pack_state: PackState::default(),
            status: status_ready,
            limits: prefs.limits.to_limits(),
            settings_dirty: false,
            last_settings_save: Instant::now(),
            shell_state: None,
            wake: crate::wake::spawn(&cc.egui_ctx),
            taskbar: None,
            taskbar_tried: false,
            last_taskbar: None,
            request_attention: false,
            last_tray_busy: None,
            window_size: prefs.window_size,
            window_pos: prefs.window_pos,
            window_maximized: prefs.window_maximized,
            window_title: "THzip-SpellArchive".to_owned(),
            window_checked: false,
            tray,
            quitting: false,
        };

        app.themes.apply(&cc.egui_ctx);
        app.refresh_dir();
        // exe 移动或升级后，右键菜单里的旧路径自动修正。
        if let Err(err) = crate::shell_menu::refresh_if_installed(locale) {
            crate::logging::warn_fields(
                "shell_menu",
                "refresh failed",
                &[("error", &err.to_string())],
            );
        }
        // 命令行可能给出空请求（Some 但无路径）：只有真的带了目标才算有启动动作，
        // 否则会吞掉会话恢复。
        let had_startup = startup
            .as_ref()
            .is_some_and(|request| !request.paths.is_empty());
        app.apply_startup(startup);
        // 没有命令行/右键动词指定内容时，恢复上次的标签页（最近激活的最后打开，
        // 保证恢复后回到原来的活动页）。
        if !had_startup && app.restore_session {
            // 串行恢复：pending_open 只有一个槽，同时提交会互相覆盖。
            // 队列尾部先打开（倒序），活动页（首个）最后打开。
            app.restore_queue = prefs
                .session_tabs
                .iter()
                .map(PathBuf::from)
                .filter(|path| path.is_file())
                .collect();
            app.open_next_restore();
        }
        app
    }

    /// 处理命令行 / 右键动词 / 第二实例转交的启动动作。
    fn apply_startup(&mut self, request: Option<StartupRequest>) {
        let Some(request) = request else {
            return;
        };
        if request.paths.is_empty() {
            return;
        }

        if request.intent == StartupIntent::Add {
            let output = add_output(&request.paths[0], request.paths.len());
            self.open_pack_with(request.paths, output);
            return;
        }

        let first = request.paths[0].clone();
        if request.intent != StartupIntent::Open {
            self.startup = Some(StartupRequest {
                intent: request.intent,
                paths: vec![first.clone()],
            });
        }
        if first.is_dir() {
            self.navigate(first);
            return;
        }
        self.open_path(first, None);

        if request.intent == StartupIntent::Open {
            for path in request.paths.iter().skip(1) {
                if path.is_dir() {
                    self.navigate(path.clone());
                } else {
                    self.open_path(path.clone(), None);
                }
            }
        }
    }

    pub fn set_theme(&mut self, index: usize, ctx: &egui::Context) {
        if self.themes.set(index) {
            self.themes.ensure_loaded(ctx);
            self.tr.set_theme(self.themes.current());
            self.themes.apply(ctx);
            self.status = self.tr.tf(
                TextKey::ThemeSwitched,
                &[("name", &self.themes.current().name)],
            );
            self.touch_settings();
        }
    }

    /// 下一个主题；命令面板与工具栏的"切换主题"共用。
    pub fn cycle_theme(&mut self, ctx: &egui::Context) {
        let count = self.themes.names().len();
        if count == 0 {
            return;
        }
        let next = (self.themes.current_index() + 1) % count;
        self.set_theme(next, ctx);
    }

    pub fn set_reduce_motion(&mut self, enabled: bool, ctx: &egui::Context) {
        if self.reduce_motion == enabled {
            return;
        }
        self.reduce_motion = enabled;
        self.themes.set_reduce_motion(enabled);
        self.themes.apply(ctx);
        // 关闭动效时立即清掉已有粒子，否则它们还会按旧速度飘完。
        if enabled {
            self.particles.clear();
        }
        self.touch_settings();
    }

    pub fn set_high_contrast(&mut self, enabled: bool, ctx: &egui::Context) {
        if self.high_contrast == enabled {
            return;
        }
        self.high_contrast = enabled;
        self.themes.set_high_contrast(enabled);
        self.themes.apply(ctx);
        self.touch_settings();
    }

    /// 切换外观（跟随系统 / 深色 / 浅色）并立即重应用样式。
    /// 不做「值相同就跳过」的优化：调用方（设置页）只在确实变化时调用，
    /// 而跟随系统解析后可能相同、偏好本身却变了，仍需落盘。
    pub fn set_light_mode(&mut self, mode: Option<bool>, ctx: &egui::Context) {
        self.light_mode = mode;
        self.themes.set_light(resolve_light_mode(mode));
        self.themes.apply(ctx);
        self.touch_settings();
    }

    pub fn open_command_palette(&mut self) {
        self.commands.open = true;
        self.commands.filter.clear();
        self.commands.highlight = 0;
    }

    /// 语言切换后重建托盘菜单，避免托盘一直显示旧语言。
    pub fn rebuild_tray(&mut self) {
        if let Some(tray) = Tray::new(&self.tr) {
            self.tray = Some(tray);
        }
    }

    /// 同步界面语言：翻译器、状态栏、托盘菜单与已安装的右键菜单。
    pub fn sync_locale(&mut self) {
        if self.locale == self.tr.locale {
            return;
        }
        self.tr.locale = self.locale;
        self.status = self.tr.t(TextKey::StatusReady);
        self.rebuild_tray();
        if crate::shell_menu::is_installed()
            && let Ok(exe) = std::env::current_exe()
        {
            let _ = crate::shell_menu::install(&exe, self.locale);
        }
        self.touch_settings();
    }

    pub fn touch_settings(&mut self) {
        self.settings_dirty = true;
    }

    /// 令归档表行缓存失效。所有改动 `entries` / `outcomes` 的路径都必须调用：
    /// 打开、切标签页、重写完成、编码覆盖、预检结果与解压/测试结果落地。
    /// 忘了调用的症状是「列表还显示旧排序/旧过滤」，且只发生在缓存键
    /// 未覆盖的字段上——新增行集输入时同步改 `RowsKey`。
    pub(crate) fn invalidate_rows(&mut self) {
        self.rows_gen = self.rows_gen.wrapping_add(1);
    }

    /// 设置页两个注册表开关的读数：(右键菜单已安装, 经典菜单已开启)。
    /// 设置页开着时每帧直读注册表纯属浪费；500ms 节流，
    /// 应用开关后由 `invalidate_shell_state` 立即失效。
    pub fn shell_menu_state(&mut self) -> (bool, bool) {
        let fresh = self
            .shell_state
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() < Duration::from_millis(500));
        if !fresh {
            self.shell_state = Some((
                (
                    crate::shell_menu::is_installed(),
                    crate::shell_menu::classic_menu_enabled(),
                ),
                Instant::now(),
            ));
        }
        self.shell_state.expect("shell state just refreshed").0
    }

    /// 设置页改动了注册表开关后调用：下一帧必须读到新状态，
    /// 否则复选框会在缓存窗口内跳回旧值。
    pub fn invalidate_shell_state(&mut self) {
        self.shell_state = None;
    }

    /// 列是否可见；配置缺失时默认全部可见。名称（0）与标记（7）列固定可见。
    pub fn column_visible(&self, index: usize) -> bool {
        match index {
            0 | 7 => true,
            _ => self.column_visibility.get(index).copied().unwrap_or(true),
        }
    }

    /// 只允许切换中间 6 列（大小/压缩后/比率/方法/时间/CRC）。
    pub fn set_column_visible(&mut self, index: usize, visible: bool) {
        if !(1..=6).contains(&index) {
            return;
        }
        if self.column_visibility.len() < 8 {
            self.column_visibility.resize(8, true);
        }
        self.column_visibility[index] = visible;
        self.touch_settings();
    }

    fn stash_active_tab(&mut self) -> ArchiveTab {
        // 活动字段被 take 走后条目视图短暂为空；行缓存必须随之失效。
        self.invalidate_rows();
        ArchiveTab {
            name: std::mem::take(&mut self.archive_name),
            kind: self.archive_kind.take(),
            path: self.archive_path.take(),
            reader: self.reader.take(),
            entries: std::mem::take(&mut self.entries),
            search: std::mem::take(&mut self.search),
            archive_dir: std::mem::take(&mut self.archive_dir),
            selected: std::mem::take(&mut self.selected),
            last_selected: self.last_selected.take(),
            comment: self.comment.take(),
            outcomes: std::mem::take(&mut self.outcomes),
        }
    }

    fn restore_active_tab(&mut self, tab: ArchiveTab) {
        self.invalidate_rows();
        self.archive_name = tab.name;
        self.archive_kind = tab.kind;
        self.archive_path = tab.path;
        self.reader = tab.reader;
        self.entries = tab.entries;
        self.search = tab.search;
        self.archive_dir = tab.archive_dir;
        self.selected = tab.selected;
        self.last_selected = tab.last_selected;
        self.comment = tab.comment;
        self.outcomes = tab.outcomes;
    }

    pub fn tab_count(&self) -> usize {
        self.tabs.len()
    }

    pub fn active_tab_index(&self) -> usize {
        self.active_tab
    }

    pub fn tab_title(&self, index: usize) -> String {
        if index == self.active_tab {
            if self.archive_name.is_empty() {
                self.tr.t(TextKey::NewTab).to_owned()
            } else {
                self.archive_name.clone()
            }
        } else {
            self.tabs
                .get(index)
                .map(|tab| tab.name.clone())
                .filter(|name| !name.is_empty())
                .unwrap_or_else(|| self.tr.t(TextKey::NewTab).to_owned())
        }
    }

    pub fn activate_tab(&mut self, index: usize) {
        if index == self.active_tab || index >= self.tabs.len() {
            return;
        }
        let current = self.stash_active_tab();
        let target = std::mem::take(&mut self.tabs[index]);
        self.tabs[self.active_tab] = current;
        self.active_tab = index;
        self.restore_active_tab(target);
        // 预览窗口没有按标签页归档：切页后它的 EntryId 可能指向新页的别的条目。
        self.preview = None;
        // 归档文件观察目标跟随活动标签页。
        self.wake.set_archive_watch(self.archive_path.as_deref());
        let name = self.tab_title(index);
        self.status = self.tr.tf(TextKey::TabSwitched, &[("name", &name)]);
    }

    pub fn close_tab(&mut self, index: usize) {
        if index >= self.tabs.len() {
            return;
        }
        if self.tabs.len() == 1 {
            self.tabs[0] = ArchiveTab::default();
            self.active_tab = 0;
            self.archive_name.clear();
            self.archive_kind = None;
            self.archive_path = None;
            self.reader = None;
            self.entries.clear();
            self.search.clear();
            self.archive_dir.clear();
            self.selected.clear();
            self.last_selected = None;
            self.comment = None;
            self.preview = None;
            self.outcomes.clear();
            self.invalidate_rows();
            self.wake.set_archive_watch(None);
            self.status = self.tr.t(TextKey::StatusReady).to_owned();
            return;
        }

        if index == self.active_tab {
            let other = if self.active_tab + 1 < self.tabs.len() {
                self.active_tab + 1
            } else {
                self.active_tab - 1
            };
            let target = std::mem::take(&mut self.tabs[other]);
            self.tabs.remove(self.active_tab);
            self.active_tab = if other > self.active_tab {
                other - 1
            } else {
                other
            };
            self.restore_active_tab(target);
        } else {
            self.tabs.remove(index);
            if index < self.active_tab {
                self.active_tab -= 1;
            }
        }
        let remaining = self.tabs.len().to_string();
        self.status = self.tr.tf(TextKey::TabClosed, &[("count", &remaining)]);
        // 活动标签可能换了，观察目标跟着走。
        self.wake.set_archive_watch(self.archive_path.as_deref());
    }

    /// 关闭除 `keep` 之外的标签页，并激活保留的那个。
    pub fn close_other_tabs(&mut self, keep: usize) {
        if keep >= self.tabs.len() {
            return;
        }
        if keep != self.active_tab {
            self.activate_tab(keep);
        }
        while self.tabs.len() > 1 {
            // 活动标签始终保留；从下标 0 开始关，活动下标会随之左移。
            let index = if self.active_tab == 0 { 1 } else { 0 };
            self.close_tab(index);
        }
    }

    /// 关闭全部标签页，回到空白状态。
    pub fn close_all_tabs(&mut self) {
        while self.tabs.len() > 1 {
            self.close_tab(0);
        }
        self.close_tab(0);
    }

    /// 打开归档成功时决定是替换当前标签还是新开一个。
    fn prepare_tab_for_open(&mut self, path: &PathBuf) {
        let same = self.archive_path.as_ref() == Some(path);
        if same || self.archive_name.is_empty() {
            return;
        }
        let current = self.stash_active_tab();
        self.tabs[self.active_tab] = current;
        self.tabs.push(ArchiveTab::default());
        self.active_tab = self.tabs.len() - 1;
    }

    fn show_window(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn hide_window(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
    }

    fn poll_tray(&mut self, ctx: &egui::Context) {
        let Some(tray) = self.tray.as_ref() else {
            return;
        };
        let actions = tray.poll();
        for action in actions {
            match action {
                TrayAction::Show => self.show_window(ctx),
                TrayAction::Hide => self.hide_window(ctx),
                TrayAction::Quit => {
                    self.quitting = true;
                    self.show_window(ctx);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    /// 第二实例把要打开的文件写进 handoff.txt；后台唤醒线程负责探测与取走
    /// （旧方案是 UI 线程每 250ms 轮询）。这里只消费结果并拉回前台。
    fn drain_wake(&mut self, ctx: &egui::Context) {
        for request in self.wake.take_startup() {
            self.show_window(ctx);
            self.apply_startup(Some(request));
        }
        if self.wake.take_theme_dirty() {
            self.reload_theme(ctx);
        }
        self.maybe_reload_archive();
    }

    /// 归档文件被外部改动（另一个程序编辑、同步盘覆盖）时自动重载。
    /// 只在完全空闲时做：任务运行中或预检打开着时重载会把用户的操作目标换掉。
    fn maybe_reload_archive(&mut self) {
        // 忙的时候不消费变更标志：否则任务结束后这次外部修改就被吞掉了。
        if self.pending_rewrite.is_some()
            || self.pending_extract.is_some()
            || self.pending_password.is_some()
            || self.has_active_tasks()
        {
            return;
        }
        if !self.wake.take_archive_changed() {
            return;
        }
        let Some(path) = self.archive_path.clone() else {
            return;
        };
        if self.reader.is_none() || !path.is_file() {
            return;
        }
        self.open_path(path, None);
        self.status = self.tr.t(TextKey::ArchiveReloaded);
    }

    /// 任务栏进度、托盘忙碌提示与任务完成时的注意力请求。
    fn update_shell_progress(&mut self, ctx: &egui::Context, frame: &eframe::Frame) {
        if !self.taskbar_tried {
            self.taskbar_tried = true;
            if let Ok(handle) = frame.window_handle()
                && let RawWindowHandle::Win32(win32) = handle.as_raw()
            {
                self.taskbar =
                    crate::taskbar::Taskbar::new(win32.hwnd.get() as *mut std::ffi::c_void);
            }
        }

        let busy = self.tasks.iter().filter(|task| task.active()).count();
        let (state, done, total) = if busy > 0 {
            let done: u64 = self
                .tasks
                .iter()
                .filter(|task| task.active())
                .map(|task| task.written)
                .sum();
            let total: u64 = self
                .tasks
                .iter()
                .filter(|task| task.active())
                .map(|task| task.total)
                .sum();
            let state = if self
                .tasks
                .iter()
                .any(|task| task.active() && task.phase == TaskPhase::Paused)
            {
                crate::taskbar::ProgressState::Paused
            } else if total == 0 {
                crate::taskbar::ProgressState::Indeterminate
            } else {
                crate::taskbar::ProgressState::Normal
            };
            (state, done, total)
        } else if self.tasks.iter().any(TaskView::failed) {
            (crate::taskbar::ProgressState::Error, 0, 0)
        } else {
            (crate::taskbar::ProgressState::None, 0, 0)
        };
        if self.last_taskbar != Some((state, done, total)) {
            if self.last_taskbar.map(|(last, _, _)| last) != Some(state) {
                crate::logging::info_fields(
                    "taskbar",
                    "state",
                    &[
                        ("state", &format!("{state:?}")),
                        ("done", &done.to_string()),
                        ("total", &total.to_string()),
                    ],
                );
            }
            if let Some(taskbar) = &self.taskbar {
                taskbar.set_progress(state, done, total);
            }
            self.last_taskbar = Some((state, done, total));
        }

        if self.last_tray_busy != Some(busy) {
            self.last_tray_busy = Some(busy);
            if let Some(tray) = &self.tray {
                if busy > 0 {
                    let count = self
                        .tr
                        .tf(TextKey::TaskCount, &[("count", &busy.to_string())]);
                    tray.set_tooltip(&format!("THzip-SpellArchive · {count}"));
                } else {
                    tray.set_tooltip("THzip-SpellArchive");
                }
            }
        }

        if self.request_attention {
            self.request_attention = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
    }

    /// 主题文件签名变化后的重载动作；触发方是后台唤醒线程或主题导入完成。
    fn reload_theme(&mut self, ctx: &egui::Context) {
        crate::logging::debug("theme", "signature changed, reloading");

        let current_id = self.themes.current_id().to_owned();
        let mut themes = ThemeStore::load();
        themes.select_by_id(&current_id);
        themes.ensure_loaded(ctx);
        self.themes = themes;
        self.tr.set_theme(self.themes.current());
        self.themes.apply(ctx);
        self.status = self.tr.t(TextKey::ThemeReloaded);
    }

    fn build_prefs(&self) -> crate::prefs::Prefs {
        crate::prefs::Prefs {
            schema: crate::prefs::CURRENT_SCHEMA,
            theme: Some(self.themes.current_id().to_owned()),
            locale: self.locale.code().to_owned(),
            prefer_standard: self.tr.prefer_standard,
            show_hint: self.show_first_run_hint,
            close_to_tray: self.close_to_tray,
            last_dir: Some(self.dir.display().to_string()),
            sort_key: Some(self.sort_key.as_str().to_owned()),
            sort_asc: self.sort_asc,
            window_size: self.window_size,
            window_pos: self.window_pos,
            window_maximized: self.window_maximized,
            column_widths: self.column_widths.clone(),
            pack_templates: self.pack_templates.clone(),
            limits: crate::prefs::LimitPrefs::from_limits(&self.limits),
            reduce_motion: self.reduce_motion,
            high_contrast: self.high_contrast,
            light_mode: self.light_mode,
            only_anomalies: self.only_anomalies,
            flat_view: self.flat_view,
            column_visibility: self.column_visibility.clone(),
            restore_session: self.restore_session,
            session_tabs: self.session_paths(),
            remember_password: self.remember_password,
            recent_archives: self
                .recent_archives
                .iter()
                .map(|path| path.display().to_string())
                .collect(),
            bookmarks: self.bookmarks.clone(),
            history: self.history.clone(),
            preview_pane: self.preview_pane,
        }
    }

    /// 上次退出时打开的归档（活动标签页在前，去重，跳过内层临时路径）。
    /// 恢复时倒序打开，最后提交的活动页恰好最后打开。
    fn session_paths(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut push = |path: &PathBuf| {
            let text = path.display().to_string();
            if path.is_file() && !is_nested_temp(path) && !out.contains(&text) {
                out.push(text);
            }
        };
        if let Some(path) = &self.archive_path {
            push(path);
        }
        for tab in &self.tabs {
            if let Some(path) = &tab.path {
                push(path);
            }
        }
        out.truncate(20);
        out
    }

    /// 立即落盘。退出路径必须走这里，不能依赖 400ms 防抖。
    fn save_prefs(&mut self) {
        if let Err(err) = self.build_prefs().save() {
            crate::logging::warn_fields("prefs", "save failed", &[("error", &err.to_string())]);
        }
        self.settings_dirty = false;
        self.last_settings_save = Instant::now();
    }

    fn maybe_save_settings(&mut self) {
        if !self.settings_dirty {
            return;
        }
        if self.last_settings_save.elapsed() < Duration::from_millis(400) {
            return;
        }
        self.save_prefs();
    }

    pub fn refresh_dir(&mut self) {
        self.dir_items.clear();
        let Ok(read) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let mut items: Vec<DirItem> = read
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    return None;
                }
                let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
                Some(DirItem { name, is_dir })
            })
            .collect();
        items.sort_by(|a, b| {
            b.is_dir
                .cmp(&a.is_dir)
                .then_with(|| natural_cmp(&a.name, &b.name))
        });
        items.truncate(300);
        self.dir_items = items;
    }

    pub fn up_dir(&mut self) {
        if let Some(parent) = self.dir.parent() {
            self.dir = parent.to_path_buf();
            self.refresh_dir();
            self.record_history();
            self.touch_settings();
        }
    }

    pub fn navigate(&mut self, path: PathBuf) {
        self.dir = path;
        self.refresh_dir();
        self.record_history();
        let dir = self.dir.display().to_string();
        self.status = self.tr.tf(TextKey::DirectoryStatus, &[("path", &dir)]);
        self.touch_settings();
    }

    /// 记录当前目录到历史（去重、最新的在前、上限 20）。
    fn record_history(&mut self) {
        let text = self.dir.display().to_string();
        self.history.retain(|item| item != &text);
        self.history.insert(0, text);
        self.history.truncate(20);
    }

    /// 收藏 / 取消收藏当前目录。
    pub fn toggle_bookmark_current(&mut self) {
        let text = self.dir.display().to_string();
        if let Some(index) = self.bookmarks.iter().position(|item| item == &text) {
            self.bookmarks.remove(index);
        } else {
            self.bookmarks.insert(0, text);
            self.bookmarks.truncate(20);
        }
        self.touch_settings();
    }

    pub fn remove_bookmark(&mut self, index: usize) {
        if index < self.bookmarks.len() {
            self.bookmarks.remove(index);
            self.touch_settings();
        }
    }

    /// 最近打开列表的上限：再多的条目在菜单里也翻不完。
    const RECENT_LIMIT: usize = 10;

    /// 打开成功后把路径放到最近列表最前；重复路径只保留一份。
    pub fn remember_recent(&mut self, path: PathBuf) {
        self.recent_archives.retain(|recent| recent != &path);
        self.recent_archives.insert(0, path);
        self.recent_archives.truncate(Self::RECENT_LIMIT);
        self.touch_settings();
    }

    pub fn clear_recent(&mut self) {
        if self.recent_archives.is_empty() {
            return;
        }
        self.recent_archives.clear();
        self.touch_settings();
    }

    /// 进入归档内文件夹；空串回根目录。
    ///
    /// 切换目录后清空选择：否则选中集里会留着不在当前视图中的条目，
    /// 后续解压/删除会作用到用户看不见的文件上。
    pub fn enter_archive_dir(&mut self, dir: &str) {
        let dir = dir.trim_matches(['/', '\\']);
        if self.archive_dir == dir {
            return;
        }
        self.archive_dir = dir.to_owned();
        self.selected.clear();
        self.last_selected = None;
        self.scroll_to_row = Some(0);
    }

    /// 返回上一级目录。
    pub fn archive_dir_up(&mut self) {
        let parent = self
            .archive_dir
            .rsplit_once(['/', '\\'])
            .map(|(parent, _)| parent)
            .unwrap_or("");
        let parent = parent.to_owned();
        self.enter_archive_dir(&parent);
    }

    /// 面包屑各级：(显示名, 完整前缀)。
    pub fn archive_dir_segments(&self) -> Vec<(String, String)> {
        breadcrumbs(&self.archive_dir)
    }

    /// 工具栏 / 文件列表入口：弹原生文件对话框后启动后台打开任务。
    pub fn open_archive_dialog(&mut self) {
        let start = self
            .archive_path
            .as_ref()
            .and_then(|path| path.parent())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.dir.clone());
        let archives_filter = self.tr.t(TextKey::FilterArchives);
        let all_filter = self.tr.t(TextKey::FilterAll);
        let picked = rfd::FileDialog::new()
            .set_directory(start)
            .add_filter(
                archives_filter,
                &["zip", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst", "lz4"],
            )
            .add_filter(all_filter, &["*"])
            .pick_file();
        if let Some(path) = picked {
            self.open_path(path, None);
        }
    }

    /// 导入 zip 主题包：要求包内是一级目录 + theme.toml（以及 png/）。
    pub fn import_theme_dialog(&mut self) {
        let filter = self.tr.t(TextKey::FilterThemePack);
        let Some(path) = rfd::FileDialog::new()
            .set_directory(&self.dir)
            .add_filter(filter, &["zip"])
            .pick_file()
        else {
            return;
        };
        let Some(themes_root) = crate::theme::loader::themes_root() else {
            self.status = self.tr.t(TextKey::ThemeDirMissing);
            return;
        };

        let name = file_name(&path);
        let handle = self.runner.submit(TaskOp::InstallTheme {
            archive: path,
            target: themes_root,
            limits: self.limits,
        });
        let task_name = self.tr.tf(TextKey::TaskImportTheme, &[("name", &name)]);
        self.push_task(handle, task_name);
        self.status = self.tr.t(TextKey::ImportingTheme);
    }

    /// 把当前主题目录打包成 zip，输出位置由用户选择。
    pub fn export_theme_dialog(&mut self) {
        let Some(themes_root) = crate::theme::loader::themes_root() else {
            self.status = self.tr.t(TextKey::ThemeDirMissing);
            return;
        };
        let id = self.themes.current_id().to_owned();
        let theme_dir = themes_root.join(&id);
        if !theme_dir.is_dir() {
            self.status = self.tr.t(TextKey::ThemeExportUnavailable);
            return;
        }
        let filter = self.tr.t(TextKey::FilterThemePack);
        let Some(output) = rfd::FileDialog::new()
            .set_directory(&self.dir)
            .set_file_name(format!("{id}-theme.zip"))
            .add_filter(filter, &["zip"])
            .save_file()
        else {
            return;
        };
        let name = file_name(&output);
        let handle = self.runner.submit(TaskOp::Pack {
            output,
            inputs: vec![theme_dir],
            kind: ArchiveKind::Zip,
            method: Method::Deflate,
            append: false,
            password: None,
            sevenz: SevenZOptions::default(),
            comment: None,
            volume_size: None,
            limits: self.limits,
        });
        let task_name = self.tr.tf(TextKey::TaskExportTheme, &[("name", &name)]);
        self.push_task(handle, task_name);
        self.status = self.tr.t(TextKey::ExportingTheme);
    }

    /// 双击条目时读取该条目到内存，弹窗预览文本或常见图片。
    pub fn preview_entry(&mut self, index: usize) {
        let Some(reader) = self.reader.clone() else {
            return;
        };
        let Some(entry) = self.entries.get(index).cloned() else {
            return;
        };
        if entry.kind.is_dir() {
            return;
        }
        let id = entry.id;
        self.runner.submit(TaskOp::Preview {
            reader,
            id,
            limits: self.limits,
            max_bytes: 512 * 1024,
        });
        self.preview = Some(PreviewView {
            id,
            name: entry.display.to_string(),
            data: Arc::<[u8]>::from(Vec::new()),
            truncated: false,
            failed: None,
            loading: true,
            text: None,
            image: None,
            texture: None,
        });
    }

    /// 预检面板切换编码：只重解码名字并重算计划，不重新读包体。
    pub fn apply_name_override(&mut self, override_encoding: NameOverride) {
        if self.name_override == override_encoding {
            return;
        }
        self.name_override = override_encoding;
        let Some(reader) = self.reader.clone() else {
            return;
        };
        let Ok(mut guard) = reader.lock() else {
            return;
        };
        guard.apply_name_override(override_encoding);
        let entries = guard.entries().to_vec();
        self.entries = entries.clone();
        self.invalidate_rows();
        // 名字变了，原来的目录前缀可能已不存在，回根目录。
        self.archive_dir.clear();
        if let Some(tab) = self.tabs.get_mut(self.active_tab) {
            tab.entries = entries;
        }
        if let Some(pending) = self.pending_extract.as_mut() {
            let ids: Vec<_> = self.entries.iter().map(|entry| entry.id).collect();
            if let Ok(plan) = guard.plan(&ids, &pending.target, &self.limits) {
                pending.plan = plan;
                pending.risk_acknowledged = false;
            }
        }
    }

    pub fn open_path(&mut self, path: PathBuf, password: Option<SecretString>) {
        let name = file_name(&path);
        self.status = self.tr.tf(TextKey::OpeningFile, &[("name", &name)]);
        let handle = self.runner.submit(TaskOp::Open {
            path: path.clone(),
            password,
        });
        self.pending_open = Some((handle.id, path));
        let task_name = self.tr.tf(TextKey::TaskOpen, &[("name", &name)]);
        self.push_task(handle, task_name);
    }

    /// 启动恢复：上一个打开任务结束后再打开下一个（pending_open 是单槽）。
    fn open_next_restore(&mut self) {
        if self.pending_open.is_some() {
            return;
        }
        if let Some(path) = self.restore_queue.pop() {
            self.open_path(path, None);
        }
    }

    /// 单条目提取用的临时目录。前缀固定，启动清扫只删自己的目录。
    fn nested_temp_dir() -> Option<PathBuf> {
        let stamp = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            ".thzip-spellarchive.nested.{}.{}",
            std::process::id(),
            stamp
        ));
        std::fs::create_dir_all(&path).ok()?;
        Some(path)
    }

    /// 提取单个条目：`OpenArchive` 提取后在应用内打开，`ShellOpen` 交给默认程序。
    pub fn open_entry(&mut self, index: usize, intent: EntryOpenIntent) {
        let Some(reader) = self.reader.clone() else {
            return;
        };
        let Some(entry) = self.entries.get(index) else {
            return;
        };
        let id = entry.id;
        let name = entry.display.to_string();
        let Some(temp) = Self::nested_temp_dir() else {
            self.status = self.tr.t(TextKey::TempDirFailed).to_owned();
            return;
        };
        let handle = self.runner.submit(TaskOp::ExtractEntry {
            reader,
            id,
            target: temp.clone(),
            limits: self.limits,
        });
        let task = handle.id;
        let task_name = self.tr.tf(TextKey::TaskExtractEntry, &[("name", &name)]);
        self.push_task(handle, task_name);
        self.pending_entry = Some(PendingEntry {
            task,
            intent,
            name,
            temp: temp.clone(),
        });
        self.nested_temps.push(temp);
    }

    /// 删除一个本次运行创建的临时目录（失败留给启动清扫）。
    fn discard_nested_temp(&mut self, temp: &PathBuf) {
        let _ = std::fs::remove_dir_all(temp);
        self.nested_temps.retain(|path| path != temp);
    }

    /// 解压前预检：选目标目录、生成计划，交给确认弹窗。
    pub fn begin_extract_dialog(&mut self) {
        let start = self
            .archive_path
            .as_ref()
            .and_then(|path| path.parent())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.dir.clone());
        let Some(target) = rfd::FileDialog::new().set_directory(start).pick_folder() else {
            return;
        };
        self.begin_extract_to(target);
    }

    /// 对当前归档提交后台预检；目标目录由调用方决定（对话框 / 右键动词）。
    pub fn begin_extract_to(&mut self, target: PathBuf) {
        let Some(reader) = self.reader.clone() else {
            self.status = self.tr.t(TextKey::EmptyArchive);
            return;
        };

        let ids: Vec<u32> = if self.selected.is_empty() {
            self.entries.iter().map(|entry| entry.id).collect()
        } else {
            self.selected
                .iter()
                .filter_map(|&index| self.entries.get(index))
                .map(|entry| entry.id)
                .collect()
        };
        let name = self.archive_name.clone();
        let handle = self.runner.submit(TaskOp::Plan {
            reader,
            ids,
            target,
            limits: self.limits,
        });
        let task_name = self.tr.tf(TextKey::TaskPrecheck, &[("name", &name)]);
        self.push_task(handle, task_name);
        self.status = self.tr.t(TextKey::Prechecking);
    }

    /// 把选中条目解到临时目录并放进剪贴板（CF_HDROP），之后可直接粘贴。
    pub fn copy_selected_to_clipboard(&mut self) {
        crate::logging::info_fields(
            "clipboard",
            "copy requested",
            &[("selected", &self.selected.len().to_string())],
        );
        let Some(reader) = self.reader.clone() else {
            self.status = self.tr.t(TextKey::EmptyArchive);
            return;
        };
        if self.selected.is_empty() {
            self.status = self.tr.t(TextKey::SelectBeforeCopy);
            return;
        }
        let Some(temp) = Self::nested_temp_dir() else {
            self.status = self.tr.t(TextKey::TempDirFailed);
            return;
        };
        let ids: Vec<u32> = self
            .selected
            .iter()
            .filter_map(|&index| self.entries.get(index))
            .map(|entry| entry.id)
            .collect();
        // 预检在 UI 线程直接算：只做路径净化与元数据检查，不读包体。
        let plan = match reader.lock() {
            Ok(guard) => guard.plan(&ids, &temp, &self.limits),
            Err(_) => return,
        };
        let plan = match plan {
            Ok(plan) => plan,
            Err(err) => {
                let reason = err.reason();
                self.status = crate::i18n::errors::reason(self.locale, &reason);
                return;
            }
        };
        let decisions = DecisionTable {
            default: OverwritePolicy::Overwrite,
            per_entry: Default::default(),
        };
        let handle = self.runner.submit(TaskOp::Extract {
            reader,
            plan: std::sync::Arc::new(plan),
            decisions,
            limits: self.limits,
        });
        let task = handle.id;
        self.push_task(handle, self.tr.t(TextKey::CopyFiles));
        // 临时目录保留到进程退出：粘贴可能发生在解压完成很久之后。
        self.nested_temps.push(temp.clone());
        self.pending_clipboard = Some((task, temp));
        crate::logging::info_fields(
            "clipboard",
            "copy task started",
            &[("entries", &ids.len().to_string())],
        );
        self.status = self.tr.t(TextKey::CopyingToClipboard);
    }

    /// 删除归档内选中的条目：确认后关闭当前 reader，后台重写并重新打开。
    pub fn delete_selected_entries(&mut self) {
        let Some(path) = self.archive_path.clone() else {
            self.status = self.tr.t(TextKey::EmptyArchive).to_owned();
            return;
        };
        let Some(kind) = self.archive_kind else {
            return;
        };
        if self.selected.is_empty() {
            self.status = self.tr.t(TextKey::SelectBeforeDelete);
            return;
        }
        let count = self.selected.len();
        let title = self.tr.t(TextKey::DeleteTitle);
        let text = self
            .tr
            .tf(TextKey::DeleteConfirm, &[("count", &count.to_string())]);
        let result = rfd::MessageDialog::new()
            .set_title(title)
            .set_description(text)
            .set_level(rfd::MessageLevel::Warning)
            .set_buttons(rfd::MessageButtons::YesNo)
            .show();
        if result != rfd::MessageDialogResult::Yes {
            return;
        }

        let remove: Vec<u32> = self
            .selected
            .iter()
            .filter_map(|&index| self.entries.get(index))
            .map(|entry| entry.id)
            .collect();
        // 释放文件句柄，Windows 才能在任务最后由 ReplaceFileW 原子替换。
        self.reader = None;
        let name = self.archive_name.clone();
        let handle = self.runner.submit(TaskOp::Rewrite {
            path: path.clone(),
            kind,
            remove,
            rename: Vec::new(),
            limits: self.limits,
        });
        self.pending_rewrite = Some((handle.id, path));
        let task_name = self.tr.tf(TextKey::TaskDelete, &[("name", &name)]);
        self.push_task(handle, task_name);
        let count_text = count.to_string();
        self.status = self.tr.tf(TextKey::Rewriting, &[("count", &count_text)]);
    }

    pub fn start_extract(&mut self) {
        let Some(pending) = self.pending_extract.take() else {
            return;
        };
        let reader = pending.reader.clone();
        let decisions = DecisionTable {
            default: pending.policy,
            per_entry: Default::default(),
        };
        let name = self.archive_name.clone();
        let target = pending.target.clone();
        let handle = self.runner.submit(TaskOp::Extract {
            reader,
            plan: Arc::new(pending.plan),
            decisions,
            limits: self.limits,
        });
        let task_name = self.tr.tf(TextKey::TaskExtract, &[("name", &name)]);
        self.push_task(handle, task_name);
        let target_text = target.display().to_string();
        self.status = self
            .tr
            .tf(TextKey::ExtractStarted, &[("path", &target_text)]);
    }

    pub fn start_test(&mut self) {
        let Some(reader) = self.reader.clone() else {
            self.status = self.tr.t(TextKey::EmptyArchive);
            return;
        };
        let name = self.archive_name.clone();
        let handle = self.runner.submit(TaskOp::Test {
            reader,
            limits: self.limits,
        });
        let task_name = self.tr.tf(TextKey::TaskTest, &[("name", &name)]);
        self.push_task(handle, task_name);
        self.status = self.tr.tf(TextKey::TestStarted, &[("name", &name)]);
    }

    fn push_task(&mut self, handle: thzip_core::task::TaskHandle, name: String) {
        self.tasks.push(TaskView {
            id: handle.id,
            name,
            phase: TaskPhase::Pending,
            progress: 0.0,
            speed: String::new(),
            eta: None,
            written: 0,
            total: 0,
            detail: None,
            cancel: handle.cancel,
            last_bytes: 0,
            last_sample: Instant::now(),
        });
    }

    pub fn has_active_tasks(&self) -> bool {
        self.tasks.iter().any(TaskView::active)
    }

    pub fn clear_finished_tasks(&mut self) {
        self.tasks.retain(TaskView::active);
    }

    fn task_mut(&mut self, id: TaskId) -> Option<&mut TaskView> {
        self.tasks.iter_mut().find(|task| task.id == id)
    }

    fn apply_event(&mut self, event: TaskEvent) {
        match event {
            TaskEvent::Opened {
                task,
                path,
                kind,
                entries,
                reader,
            } => {
                self.pending_open.take_if(|(id, _)| *id == task);
                self.prepare_tab_for_open(&path);
                let comment = reader.lock().ok().and_then(|reader| reader.comment());
                self.archive_name = file_name(&path);
                self.archive_kind = Some(kind);
                self.archive_path = Some(path.clone());
                // 观察这个文件的外部改动（自动重载），并清掉旧标志。
                self.wake.set_archive_watch(self.archive_path.as_deref());
                // 内层归档是从临时目录打开的；写进最近列表的话，清理后就变成死链。
                if !is_nested_temp(&path) {
                    self.remember_recent(path.clone());
                }
                self.reader = Some(reader);
                self.entries = entries.to_vec();
                self.comment = comment;
                self.search.clear();
                self.archive_dir.clear();
                self.selected.clear();
                self.last_selected = None;
                self.outcomes.clear();
                self.invalidate_rows();
                let count = self.entries.len();
                let count_text = count.to_string();
                let name = self.archive_name.clone();
                self.status = self.tr.tf(
                    TextKey::ArchiveOpened,
                    &[("name", &name), ("count", &count_text)],
                );
                let detail = self.tr.tf(TextKey::EntryCount, &[("count", &count_text)]);
                if let Some(task) = self.task_mut(task) {
                    task.detail = Some(detail);
                }

                if let Some(request) = self.startup.take() {
                    match request.intent {
                        StartupIntent::ExtractHere => {
                            self.begin_extract_to(extract_target(&path, false));
                        }
                        StartupIntent::ExtractTo => {
                            self.begin_extract_to(extract_target(&path, true));
                        }
                        StartupIntent::Open | StartupIntent::Add => {}
                    }
                }
            }
            TaskEvent::NeedPassword { task, path } => {
                let name = file_name(&path);
                self.status = self.tr.tf(TextKey::PasswordNeededFor, &[("name", &name)]);
                let detail = self.tr.t(TextKey::PasswordNeeded);
                if let Some(task) = self.task_mut(task) {
                    task.phase = TaskPhase::Failed;
                    task.detail = Some(detail);
                }
                self.pending_password = Some(PendingPassword {
                    path,
                    input: String::new(),
                    error: None,
                    prefilled: false,
                    saved: Vec::new(),
                });
            }
            TaskEvent::PhaseChanged { task, phase } => {
                if let Some(view) = self.task_mut(task) {
                    if phase == TaskPhase::Done {
                        view.progress = 1.0;
                    }
                    view.phase = phase;
                }
            }
            TaskEvent::Started {
                task,
                total_bytes,
                total_entries,
            } => {
                let detail = (total_entries > 0).then(|| {
                    self.tr.tf(
                        TextKey::EntryCount,
                        &[("count", &total_entries.to_string())],
                    )
                });
                if let Some(view) = self.task_mut(task) {
                    view.total = total_bytes;
                    view.written = 0;
                    view.phase = TaskPhase::Running;
                    if view.detail.is_none() {
                        view.detail = detail;
                    }
                }
            }
            TaskEvent::Progress { task, written, .. } => {
                if let Some(view) = self.task_mut(task) {
                    view.written = written;
                    view.progress = if view.total == 0 {
                        0.0
                    } else {
                        (written as f64 / view.total as f64).clamp(0.0, 1.0) as f32
                    };
                }
            }
            TaskEvent::Finished { task, report } => {
                let summary = self.tr.tf(
                    TextKey::ExtractSummary,
                    &[
                        ("ok", &report.succeeded.len().to_string()),
                        ("skipped", &report.skipped.len().to_string()),
                        ("failed", &report.failed.len().to_string()),
                        ("crc", &report.crc_mismatch.len().to_string()),
                    ],
                );
                let detail = self.summarize_failures(&summary, &report.failed);
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Done;
                    view.progress = 1.0;
                    view.detail = Some(detail);
                    if report.bytes_written > 0 {
                        view.total = report.bytes_written;
                        view.written = report.bytes_written;
                    }
                }
                // 结果落到当前标签页：CRC 列标红、异常过滤与"只看异常项"都依赖它。
                self.outcomes.failed = report
                    .failed
                    .iter()
                    .map(|(id, _)| *id)
                    .collect::<std::collections::BTreeSet<_>>();
                self.outcomes.skipped = report
                    .skipped
                    .iter()
                    .map(|(id, _)| *id)
                    .collect::<std::collections::BTreeSet<_>>();
                self.outcomes.crc_mismatch = report
                    .crc_mismatch
                    .iter()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>();
                // 异常过滤与 CRC 着色依赖 outcomes。
                self.invalidate_rows();
                self.request_attention = true;
                self.status = self.tr.tf(TextKey::TaskFinished, &[("summary", &summary)]);
                // 「复制为文件」：解压完成后把临时目录里的文件放进剪贴板。
                if let Some((_, temp)) = self.pending_clipboard.take_if(|(id, _)| *id == task) {
                    let files = collect_files(&temp);
                    let count = files.len().to_string();
                    if crate::clipboard_files::set_files(&files) {
                        crate::logging::info_fields("clipboard", "files set", &[("count", &count)]);
                        // 粘贴可能发生在程序退出之后：这个临时目录不随退出删除，
                        // 交给启动清扫（前缀 + 年龄 24h）回收。
                        self.nested_temps.retain(|path| path != &temp);
                        self.status = self
                            .tr
                            .tf(TextKey::CopiedFilesToClipboard, &[("count", &count)]);
                    } else {
                        crate::logging::warn_fields(
                            "clipboard",
                            "set files failed",
                            &[("count", &count)],
                        );
                        self.status = self.tr.t(TextKey::ClipboardFailed);
                    }
                }
            }
            TaskEvent::PackFinished {
                task,
                report,
                append,
            } => {
                let summary = self.tr.tf(
                    TextKey::PackSummary,
                    &[
                        ("entries", &report.entries.to_string()),
                        ("bytes_in", &crate::ui::format_bytes(report.bytes_in)),
                        ("bytes_out", &crate::ui::format_bytes(report.bytes_out)),
                    ],
                );
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Done;
                    view.progress = 1.0;
                    view.detail = Some(summary.clone());
                }
                let label = if append {
                    self.tr.t(TextKey::AppendDone)
                } else {
                    self.tr.t(TextKey::PackDone)
                };
                self.status = self.tr.tf(
                    TextKey::SummaryLine,
                    &[("label", &label), ("summary", &summary)],
                );
                self.request_attention = true;
            }
            TaskEvent::PreviewReady {
                id,
                data,
                truncated,
                failed,
                ..
            } => {
                let Some(preview) = self.preview.as_mut() else {
                    return;
                };
                if preview.id != id {
                    return;
                }
                preview.loading = false;
                preview.truncated = truncated;
                preview.failed = failed;
                preview.data = data;
                let lower = preview.name.to_ascii_lowercase();
                if is_preview_image(&lower) {
                    if let Ok(image) = image::load_from_memory(&preview.data) {
                        let rgba = image.to_rgba8();
                        preview.image = Some((
                            [rgba.width() as usize, rgba.height() as usize],
                            rgba.into_raw(),
                        ));
                    }
                } else {
                    let limit = 64 * 1024;
                    let slice = &preview.data[..preview.data.len().min(limit)];
                    if let Ok(text) = std::str::from_utf8(slice) {
                        if preview.data.len() > limit {
                            preview.truncated = true;
                        }
                        preview.text = Some(text.to_owned());
                    }
                }
            }
            TaskEvent::EntryExtracted { task, path, .. } => {
                let Some(pending) = self.pending_entry.take_if(|pending| pending.task == task)
                else {
                    return;
                };
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Done;
                    view.progress = 1.0;
                }
                match pending.intent {
                    EntryOpenIntent::OpenArchive => self.open_path(path, None),
                    EntryOpenIntent::ShellOpen => {
                        let _ = std::process::Command::new("explorer.exe")
                            .arg(&path)
                            .spawn();
                        self.status = self
                            .tr
                            .tf(TextKey::OpenedExternally, &[("name", &pending.name)]);
                    }
                }
            }
            TaskEvent::Rewritten { task, path, report } => {
                let summary = self.tr.tf(
                    TextKey::RewriteSummary,
                    &[
                        ("entries", &report.entries.to_string()),
                        ("bytes", &report.bytes_out.to_string()),
                    ],
                );
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Done;
                    view.progress = 1.0;
                    view.detail = Some(summary.clone());
                }
                crate::logging::info_fields(
                    "archive",
                    "rewritten",
                    &[
                        ("path", &path.display().to_string()),
                        ("entries", &report.entries.to_string()),
                        ("bytes_out", &report.bytes_out.to_string()),
                    ],
                );
                self.status = summary;
                if self
                    .pending_rewrite
                    .as_ref()
                    .is_some_and(|(id, _)| *id == task)
                {
                    self.pending_rewrite = None;
                    self.open_path(path, None);
                }
            }
            TaskEvent::PlanReady {
                task,
                plan,
                target,
                reader,
            } => {
                let count = plan.items.len();
                let size = crate::ui::format_bytes(plan.total_bytes);
                self.status = self.tr.tf(
                    TextKey::PrecheckSummary,
                    &[("count", &count.to_string()), ("size", &size)],
                );
                let detail = self
                    .tr
                    .tf(TextKey::EntryCount, &[("count", &count.to_string())]);
                if let Some(view) = self.task_mut(task) {
                    view.detail = Some(detail);
                }
                // 预检已经知道哪些条目的名字带双向控制字符，列表据此显示 ⚠。
                for warning in &plan.warnings {
                    if let thzip_core::plan::PlanWarning::SuspiciousDisplayName { id, detail } =
                        warning
                    {
                        self.outcomes.suspicious.insert(*id, detail.clone());
                    }
                }
                self.invalidate_rows();
                self.pending_extract = Some(PendingExtract {
                    plan: (*plan).clone(),
                    target,
                    policy: OverwritePolicy::Skip,
                    reader,
                    risk_acknowledged: false,
                });
            }
            TaskEvent::ThemeInstalled {
                task,
                report,
                source,
            } => {
                let summary = self.tr.tf(
                    TextKey::ThemePackSummary,
                    &[
                        ("ok", &report.succeeded.len().to_string()),
                        ("skipped", &report.skipped.len().to_string()),
                        ("failed", &report.failed.len().to_string()),
                    ],
                );
                let detail = self.summarize_failures(&summary, &report.failed);
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Done;
                    view.progress = 1.0;
                    view.detail = Some(detail);
                }
                crate::logging::info_fields(
                    "theme",
                    "imported",
                    &[
                        ("source", &source.display().to_string()),
                        ("ok", &report.succeeded.len().to_string()),
                        ("skipped", &report.skipped.len().to_string()),
                        ("failed", &report.failed.len().to_string()),
                    ],
                );
                self.status = if report.failed.is_empty() {
                    summary
                } else {
                    self.tr
                        .tf(TextKey::PartialFailure, &[("summary", &summary)])
                };
                // 让主题热重载在下一帧立即生效。
                self.wake.mark_theme_dirty();
                self.request_attention = true;
            }
            TaskEvent::Converted { task, path, report } => {
                let summary = self.tr.tf(
                    TextKey::ConvertSummary,
                    &[
                        ("entries", &report.entries.to_string()),
                        ("bytes", &crate::ui::format_bytes(report.bytes_out)),
                    ],
                );
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Done;
                    view.progress = 1.0;
                    view.detail = Some(summary.clone());
                }
                // 输出归档放进最近列表，方便从菜单打开。
                self.remember_recent(path);
                self.status = summary;
                self.request_attention = true;
            }
            TaskEvent::Failed { task, error } => {
                // 单条目提取失败：临时目录立即回收，不留垃圾。
                if let Some(pending) = self.pending_entry.take_if(|pending| pending.task == task) {
                    self.discard_nested_temp(&pending.temp);
                }
                // 复制为文件失败：同样回收临时目录，别让它留在 nested_temps 里。
                if let Some((_, temp)) = self.pending_clipboard.take_if(|(id, _)| *id == task) {
                    self.discard_nested_temp(&temp);
                }
                let task_text = task.to_string();
                let error_text = error.to_string();
                crate::logging::error_fields(
                    "task",
                    "failed",
                    &[("task", &task_text), ("error", &error_text)],
                );
                let text = crate::i18n::errors::reason(self.locale, &error);
                if let Some(view) = self.task_mut(task) {
                    view.phase = TaskPhase::Failed;
                    view.detail = Some(text.clone());
                }
                // 失败的是最近提交的打开任务时，用它自己的路径。旧实现用当前标签页的
                // archive_path，多标签下会去重试另一个包。
                let failed_path = self
                    .pending_open
                    .take_if(|(id, _)| *id == task)
                    .map(|(_, path)| path);
                // 只有 Open 任务失败才值得重弹密码框；解压内层条目失败时
                // 提示的是外层归档的密码，只会误导用户。
                if error.is_password_related()
                    && let Some(path) = failed_path
                {
                    self.pending_password = Some(PendingPassword {
                        path,
                        input: String::new(),
                        error: Some(text.clone()),
                        prefilled: false,
                        saved: Vec::new(),
                    });
                }
                if let Some(path) = self
                    .pending_rewrite
                    .as_ref()
                    .filter(|(id, _)| *id == task)
                    .map(|(_, path)| path.clone())
                {
                    self.pending_rewrite = None;
                    self.open_path(path, None);
                }
                self.status = self.tr.tf(TextKey::TaskFailed, &[("error", &text)]);
                self.request_attention = true;
            }
        }
    }

    /// 全局快捷键。模态框打开时不响应；文本输入框聚焦时跳过无修饰键快捷键。
    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_settings
            || self.show_pack
            || self.show_properties
            || self.pending_password.is_some()
            || self.pending_extract.is_some()
            || self.relocate.is_some()
            || self.commands.open
        {
            return;
        }
        let typing = ctx.text_edit_focused();
        // 弹出菜单（右键菜单、下拉框）打开时，方向键 / Esc / Enter 属于它。
        let popup_open = ctx.any_popup_open();
        // 有控件持有键盘焦点时把 Enter 让给它（按钮激活、下拉确认等）。
        let enter_is_free = !popup_open && ctx.memory(|memory| memory.focused().is_none());
        let (mut open, mut extract, mut pack, mut test, mut search) =
            (false, false, false, false, false);
        let (mut select_all, mut delete, mut rename, mut refresh) = (false, false, false, false);
        let (mut copy, mut preview, mut copy_files) = (false, false, false);
        let (mut close_tab, mut next_tab, mut prev_tab) = (false, false, false);
        let mut escape = false;
        let mut nav: Option<(RowMove, bool)> = None;
        let mut palette = false;
        let mut toggle_cursor = false;
        ctx.input_mut(|input| {
            open = input.consume_key(egui::Modifiers::COMMAND, egui::Key::O);
            extract = input.consume_key(egui::Modifiers::COMMAND, egui::Key::E);
            pack = input.consume_key(egui::Modifiers::COMMAND, egui::Key::P);
            test = input.consume_key(egui::Modifiers::COMMAND, egui::Key::T);
            search = input.consume_key(egui::Modifiers::COMMAND, egui::Key::F);
            // Ctrl+K 即使焦点在搜索框里也要能打开：它是键盘用户的唯一入口。
            palette = input.consume_key(egui::Modifiers::COMMAND, egui::Key::K);
            if !typing {
                select_all = input.consume_key(egui::Modifiers::COMMAND, egui::Key::A);
                // Ctrl+Shift+C 先于 Ctrl+C 判断：把选中条目解成真实文件进剪贴板。
                copy_files = input.consume_key(
                    egui::Modifiers {
                        shift: true,
                        ..egui::Modifiers::COMMAND
                    },
                    egui::Key::C,
                );
                copy = input.consume_key(egui::Modifiers::COMMAND, egui::Key::C);
                delete = input.consume_key(egui::Modifiers::NONE, egui::Key::Delete);
                rename = input.consume_key(egui::Modifiers::NONE, egui::Key::F2);
                refresh = input.consume_key(egui::Modifiers::NONE, egui::Key::F5);
                // 标签页操作与浏览器 / 主流归档工具一致：Ctrl+W 关闭，Ctrl+Tab 轮换。
                close_tab = input.consume_key(egui::Modifiers::COMMAND, egui::Key::W);
                next_tab = input.consume_key(egui::Modifiers::COMMAND, egui::Key::Tab);
                prev_tab = input.consume_key(
                    egui::Modifiers {
                        shift: true,
                        ..egui::Modifiers::COMMAND
                    },
                    egui::Key::Tab,
                );

                escape = !popup_open && input.consume_key(egui::Modifiers::NONE, egui::Key::Escape);

                // 列表键盘导航：方向键移动光标，Shift 连选，Home/End/PageUp/PageDown 跳转。
                // 只在没有文本框或弹出菜单抢焦点时接管，输入法组合期间也不会误触。
                let extend = input.modifiers.shift;
                if !popup_open {
                    for (key, step) in [
                        (egui::Key::ArrowUp, RowMove::Up),
                        (egui::Key::ArrowDown, RowMove::Down),
                        (egui::Key::Home, RowMove::Home),
                        (egui::Key::End, RowMove::End),
                        (egui::Key::PageUp, RowMove::PageUp),
                        (egui::Key::PageDown, RowMove::PageDown),
                    ] {
                        if input.key_pressed(key) {
                            nav = Some((step, extend));
                        }
                    }
                }
                // 有控件持有键盘焦点时把 Enter 让给它（按钮激活、下拉确认等）。
                if enter_is_free && input.consume_key(egui::Modifiers::NONE, egui::Key::Enter) {
                    preview = true;
                }
                // 空格切换光标行的选中状态（资源管理器习惯）；焦点在控件上时让给控件。
                if enter_is_free && input.consume_key(egui::Modifiers::NONE, egui::Key::Space) {
                    toggle_cursor = true;
                }
            }
        });

        if let Some((step, extend)) = nav {
            let rows = self.filtered_entries();
            self.scroll_to_row = move_selection(
                &mut self.selected,
                &mut self.last_selected,
                &rows,
                step,
                extend,
            );
        }
        if preview
            && let Some(index) = self
                .last_selected
                .or_else(|| self.selected.iter().next().copied())
        {
            // 目录上的 Enter 等于“进入”，归档类条目直接打开内层归档；
            // 其余文件才弹预览。三条路径与双击完全一致。
            let is_dir = self
                .entries
                .get(index)
                .is_some_and(|entry| entry.kind.is_dir());
            if is_dir {
                let dir = self.entries[index]
                    .display
                    .trim_end_matches(['/', '\\'])
                    .to_owned();
                self.enter_archive_dir(&dir);
            } else if self
                .entries
                .get(index)
                .is_some_and(|entry| looks_like_archive(&entry.display))
            {
                self.open_entry(index, EntryOpenIntent::OpenArchive);
            } else {
                self.preview_entry(index);
            }
        }
        if copy {
            self.copy_selected_names(ctx);
        }
        if copy_files {
            self.copy_selected_to_clipboard();
        }
        if toggle_cursor {
            // 空格切换「光标行」：不动锚点、不清其它选择，与资源管理器一致；
            // 没有光标但有选中时退化为切换第一条选中项。
            if let Some(index) = self
                .last_selected
                .or_else(|| self.selected.iter().next().copied())
                && !self.selected.remove(&index)
            {
                self.selected.insert(index);
            }
        }
        if escape {
            // 一次 Esc 只退一层：先清搜索，再清选择。
            if !self.search.is_empty() {
                self.search.clear();
            } else {
                self.selected.clear();
                self.last_selected = None;
            }
        }

        if palette {
            self.open_command_palette();
            return;
        }
        if open {
            self.open_archive_dialog();
            return;
        }
        if extract && self.reader.is_some() {
            self.begin_extract_dialog();
        }
        if pack {
            self.open_pack_dialog();
        }
        if test && self.reader.is_some() {
            self.start_test();
        }
        if search {
            self.focus_search = true;
        }
        if select_all {
            self.select_all_filtered();
        }
        if delete && !self.selected.is_empty() {
            self.delete_selected_entries();
        }
        if rename && self.selected.len() == 1 {
            self.begin_relocate(RelocateMode::Rename);
        }
        if refresh {
            self.refresh_dir();
        }
        if close_tab {
            self.close_tab(self.active_tab);
        } else if next_tab && self.tab_count() > 1 {
            self.activate_tab((self.active_tab + 1) % self.tab_count());
        } else if prev_tab && self.tab_count() > 1 {
            self.activate_tab((self.active_tab + self.tab_count() - 1) % self.tab_count());
        }
    }

    pub fn tick(&mut self) {
        self.open_next_restore();
        while let Some(event) = self.runner.try_recv() {
            self.apply_event(event);
        }

        let now = Instant::now();
        for task in &mut self.tasks {
            if !matches!(task.phase, TaskPhase::Running) {
                task.eta = None;
                continue;
            }
            let elapsed = now.duration_since(task.last_sample).as_secs_f64();
            if elapsed >= 0.5 {
                let delta = task.written.saturating_sub(task.last_bytes) as f64;
                let bps = delta / elapsed;
                task.speed = if bps > 0.0 {
                    format!("{}/s", crate::ui::format_bytes(bps as u64))
                } else {
                    String::new()
                };
                task.eta = (bps > 0.0 && task.total > task.written)
                    .then(|| format_eta((task.total - task.written) as f64 / bps));
                task.last_bytes = task.written;
                task.last_sample = now;
            }
        }
    }
}

/// 把估算秒数写成紧凑的 `~m:ss` / `~h:mm:ss`；不引入语言相关单位。
fn format_eta(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let (hours, minutes, secs) = (total / 3600, (total % 3600) / 60, total % 60);
    if hours > 0 {
        format!("~{hours}:{minutes:02}:{secs:02}")
    } else {
        format!("~{minutes}:{secs:02}")
    }
}

impl eframe::App for ThzipApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // 窗口标题跟随当前标签页，任务栏和 Alt+Tab 里也能分辨。
        let title = if self.archive_name.is_empty() {
            "THzip-SpellArchive".to_owned()
        } else {
            format!("{} - THzip-SpellArchive", self.archive_name)
        };
        if title != self.window_title {
            self.window_title = title.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
        }

        // 记住窗口大小与位置；最大化/最小化时几何值不是用户意图，跳过以免覆盖。
        let (outer, inner, maximized, minimized) = ctx.input(|input| {
            let viewport = input.viewport();
            (
                viewport.outer_rect,
                viewport.inner_rect,
                viewport.maximized.unwrap_or(false),
                viewport.minimized.unwrap_or(false),
            )
        });
        if maximized != self.window_maximized {
            self.window_maximized = maximized;
            self.settings_dirty = true;
        }
        let skip_geometry = maximized || minimized;
        if !skip_geometry {
            if let Some(rect) = inner {
                let size = [rect.width().round(), rect.height().round()];
                if size[0] >= 640.0 && size[1] >= 480.0 {
                    let changed = self.window_size.is_none_or(|old| {
                        (old[0] - size[0]).abs() >= 1.0 || (old[1] - size[1]).abs() >= 1.0
                    });
                    if changed {
                        self.window_size = Some(size);
                        self.settings_dirty = true;
                    }
                }
            }
            if let Some(rect) = outer {
                let pos = [rect.min.x.round(), rect.min.y.round()];
                let changed = self.window_pos.is_none_or(|old| {
                    (old[0] - pos[0]).abs() >= 1.0 || (old[1] - pos[1]).abs() >= 1.0
                });
                if changed {
                    self.window_pos = Some(pos);
                    self.settings_dirty = true;
                }
            }
            // 显示器被拔掉后，保存的坐标可能落在不存在的屏幕上；首帧检查一次并拉回可见区域。
            if !self.window_checked
                && let Some(rect) = outer
            {
                self.window_checked = true;
                let size = [rect.width(), rect.height()];
                let pos = [rect.min.x, rect.min.y];
                if let Some(fixed) = crate::window_place::rescue_position(pos, size) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                        fixed[0], fixed[1],
                    )));
                    self.window_pos = Some(fixed);
                    self.settings_dirty = true;
                }
            }
        }

        self.handle_shortcuts(&ctx);

        if ctx.input(|input| input.viewport().close_requested())
            && self.close_to_tray
            && self.tray.is_some()
            && !self.quitting
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_window(&ctx);
        }

        let dropped: Vec<PathBuf> = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .map(|file| file.path().to_path_buf())
                .collect()
        });
        for path in &dropped {
            if path.is_dir() {
                self.navigate(path.clone());
            }
        }
        let files: Vec<&PathBuf> = dropped.iter().filter(|path| !path.is_dir()).collect();
        for file in &files {
            self.open_path((*file).clone(), None);
        }
        if files.len() > 1 {
            self.status = self
                .tr
                .tf(TextKey::OpeningMany, &[("count", &files.len().to_string())]);
        }

        self.poll_tray(&ctx);
        self.drain_wake(&ctx);
        self.tick();
        self.update_shell_progress(&ctx, frame);

        crate::ui::hint_banner(self, ui);
        crate::ui::top_bar(self, ui);
        crate::ui::tab_bar(self, ui);
        crate::ui::status_bar(self, ui);
        crate::ui::file_browser::show(self, ui);
        crate::ui::task_panel::show(self, ui);
        // 右侧预览窗格必须在 CentralPanel 之前挂上。
        crate::ui::preview_pane::show(self, ui);
        crate::ui::archive_view::show(self, ui);
        crate::ui::dialogs::show(self, &ctx);
        crate::ui::settings::show(self, ui);
        crate::ui::commands::show(self, &ctx);
        crate::ui::drag_overlay(self, &ctx);
        crate::ui::particles::draw(self, &ctx);

        self.maybe_save_settings();

        // 活动任务 / 待写设置 30fps；空闲时长睡——handoff、主题签名、托盘
        // 三件轮询已挪到后台唤醒线程，有变化时它会 request_repaint 叫醒我们。
        // 粒子等帧内主动申请的重绘由 egui 取最小值，不受这里影响。
        let delay = if self.has_active_tasks() || self.settings_dirty {
            Duration::from_millis(33)
        } else {
            // 一小时只是"实际上不再自驱重绘"的意思：任何 OS 输入事件仍会
            // 立刻产生新帧。
            Duration::from_secs(3600)
        };
        ctx.request_repaint_after(delay);
    }

    fn on_exit(&mut self) {
        // 关闭窗口时可能还在 400ms 防抖窗口内，退出必须强制写一次。
        self.save_prefs();
        // 先放掉归档句柄，Windows 才允许删除仍被内层归档占用的临时文件。
        self.reader = None;
        self.pending_extract = None;
        for tab in &mut self.tabs {
            tab.reader = None;
        }
        // 嵌套提取的临时目录退出即清；异常退出留给下次启动的清扫。
        let temps = std::mem::take(&mut self.nested_temps);
        for temp in temps {
            let _ = std::fs::remove_dir_all(temp);
        }
    }
}

fn is_preview_image(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".bmp"]
        .iter()
        .any(|extension| name.ends_with(extension))
}

/// 按扩展名判断条目是否看起来是归档。///
/// 只用于决定右键菜单要不要显示「打开内层归档」；真正的格式判定仍由
/// backend 的 magic bytes 在提取后完成。
pub(crate) fn looks_like_archive(name: &str) -> bool {
    const EXTS: &[&str] = &[
        "zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "tbz", "tbz2", "xz", "txz", "zst", "tzst",
        "lz4", "tlz4", "jar",
    ];
    let lower = name.to_ascii_lowercase();
    let base = lower.rsplit(['/', '\\']).next().unwrap_or(&lower);
    EXTS.iter().any(|ext| {
        base.len() > ext.len()
            && base.ends_with(ext)
            && base.as_bytes()[base.len() - ext.len() - 1] == b'.'
    })
}

/// 是否是「打开内层归档」用的临时路径。
///
/// 内层归档解到 `%TEMP%\.thzip-spellarchive.nested.<pid>.<n>\…`，退出即清理；
/// 这类路径不能进「最近打开」，否则用户下次点开是死链。
pub(crate) fn is_nested_temp(path: &std::path::Path) -> bool {
    const PREFIX: &str = ".thzip-spellarchive.nested.";
    path.ancestors().any(|part| {
        part.file_name()
            .is_some_and(|name| name.to_string_lossy().starts_with(PREFIX))
    })
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// 递归收集目录下的所有文件（剪贴板 CF_HDROP 只接受文件路径）。
fn collect_files(root: &std::path::Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&dir) else {
            continue;
        };
        for item in read.flatten() {
            let path = item.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// 外观偏好 → 实际是否浅色。None 跟随系统（Windows 读 AppsUseLightTheme）。
pub(crate) fn resolve_light_mode(mode: Option<bool>) -> bool {
    mode.unwrap_or_else(system_prefers_light)
}

fn system_prefers_light() -> bool {
    #[cfg(windows)]
    {
        winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER)
            .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
            .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
            .map(|value| value != 0)
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

fn cjk_font_bytes() -> Option<Vec<u8>> {
    for candidate in ["C:/Windows/Fonts/simhei.ttf", "C:/Windows/Fonts/Deng.ttf"] {
        if let Ok(bytes) = std::fs::read(candidate) {
            return Some(bytes);
        }
    }

    // fontdb 只在系统字体缺失时初始化（Windows 正常情况下走不到这里）。
    let mut db = fontdb::Database::new();
    db.load_system_fonts();
    for family in [
        "Microsoft YaHei",
        "Noto Sans CJK SC",
        "Source Han Sans SC",
        "WenQuanYi Micro Hei",
        "Droid Sans Fallback",
    ] {
        let query = fontdb::Query {
            families: &[fontdb::Family::Name(family)],
            ..Default::default()
        };
        if let Some(id) = db.query(&query) {
            let bytes = db.with_face_data(id, |data, _| data.to_vec());
            if let Some(bytes) = bytes {
                return Some(bytes);
            }
        }
    }
    None
}

const EMBEDDED_CJK: &[u8] = include_bytes!("../assets/NotoSansSC-subset.ttf");

pub(crate) fn install_cjk_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    // 先挂内嵌子集，保证没有中文字体的系统也能正常显示；
    // 子集未覆盖的生僻字再回退到系统字体。
    fonts.font_data.insert(
        "cjk-embedded".to_owned(),
        egui::FontData::from_static(EMBEDDED_CJK).into(),
    );
    for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
        fonts
            .families
            .entry(family)
            .or_default()
            .push("cjk-embedded".to_owned());
    }

    // 系统字体兜底：先试 Windows 字体，再用 fontdb 查常见 CJK 字体（Linux 构建兜底）。
    if let Some(bytes) = cjk_font_bytes() {
        fonts.font_data.insert(
            "cjk-system".to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .push("cjk-system".to_owned());
        }
    }

    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, egui::FontId::proportional(18.0));
    });
}
