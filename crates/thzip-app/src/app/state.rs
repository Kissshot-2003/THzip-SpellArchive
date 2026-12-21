use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use eframe::egui;
use thzip_core::plan::{ExtractPlan, OverwritePolicy};
use thzip_core::secret::SecretString;
use thzip_core::task::{CancelToken, SharedReader, TaskId, TaskPhase};
use thzip_core::types::{ArchiveEntry, ArchiveKind, EntryId, Method};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Size,
    Packed,
    Ratio,
    Method,
    Time,
}

impl SortKey {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Name => "name",
            Self::Size => "size",
            Self::Packed => "packed",
            Self::Ratio => "ratio",
            Self::Method => "method",
            Self::Time => "time",
        }
    }

    pub fn from_str(value: &str) -> Option<Self> {
        match value {
            "name" => Some(Self::Name),
            "size" => Some(Self::Size),
            "packed" => Some(Self::Packed),
            "ratio" => Some(Self::Ratio),
            "method" => Some(Self::Method),
            "time" => Some(Self::Time),
            _ => None,
        }
    }
}

/// `filtered_entries` 的缓存键：覆盖全部会影响行集的输入。
/// `entries_gen` 在任何改动 `entries` / `outcomes` 的路径上由
/// `ThzipApp::invalidate_rows` 递增，见该方法注释。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RowsKey {
    pub entries_gen: u64,
    pub search: String,
    pub archive_dir: String,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    pub only_anomalies: bool,
    pub flat_view: bool,
}

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: egui::Pos2,
    pub vy: f32,
    pub sway: f32,
    pub phase: f32,
    pub size: f32,
    pub life: f32,
    pub max_life: f32,
}

#[derive(Default)]
pub struct ArchiveTab {
    pub name: String,
    pub kind: Option<ArchiveKind>,
    pub path: Option<PathBuf>,
    pub reader: Option<SharedReader>,
    pub entries: Vec<ArchiveEntry>,
    pub search: String,
    /// 归档内当前浏览目录（不带尾分隔符）；空串是根。
    pub archive_dir: String,
    pub selected: std::collections::BTreeSet<usize>,
    pub last_selected: Option<usize>,
    pub comment: Option<String>,
    pub outcomes: EntryOutcomes,
}

/// 最近一次解压/测试的结果分布，供列表着色与"只看异常项"使用。
/// 与标签页绑定，避免 A 包的错误标记跑到 B 包的条目上。
#[derive(Default, Clone)]
pub struct EntryOutcomes {
    pub failed: BTreeSet<EntryId>,
    pub skipped: BTreeSet<EntryId>,
    pub crc_mismatch: BTreeSet<EntryId>,
    /// 预检判定为可疑文件名的条目及其原因（双向控制字符等）。
    pub suspicious: BTreeMap<EntryId, String>,
}

impl EntryOutcomes {
    pub fn is_anomaly(&self, id: EntryId) -> bool {
        self.failed.contains(&id) || self.skipped.contains(&id) || self.crc_mismatch.contains(&id)
    }

    /// 打开新归档时整体失效；旧结果对新条目没有意义。
    pub fn clear(&mut self) {
        self.failed.clear();
        self.skipped.clear();
        self.crc_mismatch.clear();
        self.suspicious.clear();
    }
}

pub struct DirItem {
    pub name: String,
    pub is_dir: bool,
}

pub struct PreviewView {
    pub id: EntryId,
    pub name: String,
    pub data: Arc<[u8]>,
    pub truncated: bool,
    pub failed: Option<thzip_core::error::FailReason>,
    pub loading: bool,
    pub text: Option<String>,
    pub image: Option<([usize; 2], Vec<u8>)>,
    pub texture: Option<egui::TextureHandle>,
}

pub struct TaskView {
    pub id: TaskId,
    pub name: String,
    pub phase: TaskPhase,
    pub progress: f32,
    pub speed: String,
    /// 预计剩余时间（`~m:ss`）；总大小未知或速度为 0 时为空。
    pub eta: Option<String>,
    pub written: u64,
    pub total: u64,
    pub detail: Option<String>,
    pub cancel: CancelToken,
    pub(crate) last_bytes: u64,
    pub(crate) last_sample: Instant,
}

impl TaskView {
    pub fn failed(&self) -> bool {
        matches!(self.phase, TaskPhase::Failed)
    }

    pub fn active(&self) -> bool {
        matches!(
            self.phase,
            TaskPhase::Pending
                | TaskPhase::Planning
                | TaskPhase::AwaitingDecision
                | TaskPhase::Running
        )
    }
}

pub struct PendingPassword {
    pub path: PathBuf,
    pub input: String,
    pub error: Option<String>,
    /// 是否已经尝试过用 DPAPI 保存的密码预填；避免用户清空后被反复填回。
    pub prefilled: bool,
    /// 已保存密码的快照（最新在前），只在弹出时解密一次。
    pub saved: Vec<SecretString>,
}

pub struct PendingExtract {
    pub plan: ExtractPlan,
    pub target: PathBuf,
    pub policy: OverwritePolicy,
    /// 预检对应的归档；即使用户切换了标签页也不能换错。
    pub reader: SharedReader,
    /// 出现炸弹/空间不足/FAT32 超大文件时，用户必须显式勾选后才能开始。
    pub risk_acknowledged: bool,
}

/// 命令面板状态：是否打开、过滤词与键盘高亮项（匹配列表下标）。
/// 命令清单由 UI 每帧生成；过滤词变化时高亮归零。
#[derive(Default)]
pub struct CommandPaletteState {
    pub open: bool,
    pub filter: String,
    pub highlight: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ZipPackMethod {
    #[default]
    Deflate,
    Bzip2,
    Zstd,
}

impl ZipPackMethod {
    pub fn key(self) -> &'static str {
        match self {
            Self::Deflate => "deflate",
            Self::Bzip2 => "bzip2",
            Self::Zstd => "zstd",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "bzip2" => Self::Bzip2,
            "zstd" => Self::Zstd,
            _ => Self::Deflate,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Deflate => "Deflate",
            Self::Bzip2 => "BZip2",
            Self::Zstd => "ZSTD",
        }
    }

    pub fn method(self) -> Method {
        match self {
            Self::Deflate => Method::Deflate,
            Self::Bzip2 => Method::Bzip2,
            Self::Zstd => Method::Zstd,
        }
    }
}

pub struct PackState {
    pub sources: Vec<PathBuf>,
    pub output: String,
    pub store: bool,
    pub zip_method: ZipPackMethod,
    pub sevenz_level: u32,
    pub sevenz_dict_mib: u32,
    pub volume_mib: u32,
    pub append: bool,
    pub encrypt: bool,
    pub password: String,
    pub comment: String,
    pub template_name: String,
    pub template_index: Option<usize>,
    pub error: Option<String>,
    pub confirm_overwrite: bool,
}

impl Default for PackState {
    fn default() -> Self {
        Self {
            sources: Vec::new(),
            output: String::new(),
            store: false,
            zip_method: ZipPackMethod::default(),
            sevenz_level: thzip_core::writer::SevenZOptions::default().level,
            sevenz_dict_mib: 0,
            volume_mib: 0,
            append: false,
            encrypt: false,
            password: String::new(),
            comment: String::new(),
            template_name: String::new(),
            template_index: None,
            error: None,
            confirm_overwrite: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelocateMode {
    Rename,
    Move,
    BatchRename,
    RegexRename,
}

/// 单条目提取后的去向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryOpenIntent {
    /// 作为归档在应用内打开。
    OpenArchive,
    /// 交给系统默认程序。
    ShellOpen,
}

/// 正在等待「提取单条目」任务完成的后续动作。
pub struct PendingEntry {
    pub task: TaskId,
    pub intent: EntryOpenIntent,
    pub name: String,
    /// 提取用的临时目录；失败时立即删掉。
    pub temp: PathBuf,
}

pub struct RelocateDialog {
    pub mode: RelocateMode,
    pub input: String,
    pub regex_pattern: String,
    pub regex_replacement: String,
    pub regex_case_insensitive: bool,
    pub error: Option<String>,
}

/// 批量改名的输入：模板文本或正则替换。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RelocateInput {
    Text(String),
    Regex {
        pattern: String,
        replacement: String,
        case_insensitive: bool,
    },
}

impl RelocateInput {
    pub(crate) fn text(&self) -> &str {
        match self {
            RelocateInput::Text(text) => text,
            RelocateInput::Regex { .. } => "",
        }
    }
}

#[derive(Debug)]
pub(crate) enum RelocateError {
    NoSelection,
    OneOnly,
    Invalid,
    InvalidRegex(String),
    Duplicate(String),
    Nested,
    NoChange,
}
