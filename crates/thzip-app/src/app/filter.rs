use super::*;

impl ThzipApp {
    pub fn filtered_entries(&self) -> Vec<usize> {
        let needle = self.search.trim().to_lowercase();
        // 搜索时在当前文件夹内递归匹配；不搜索时只列当前文件夹的直接子项。
        let recursive = !needle.is_empty();
        let mut rows: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| folder_matches(&entry.display, &self.archive_dir, recursive))
            .filter(|(_, entry)| search_matches(&needle, &entry.display))
            // "只看异常项"要跟搜索结果叠加：先按名字筛，再按结果筛。
            .filter(|(_, entry)| !self.only_anomalies || self.outcomes.is_anomaly(entry.id))
            .map(|(index, _)| index)
            .collect();

        rows.sort_by(|&a, &b| {
            let left = &self.entries[a];
            let right = &self.entries[b];
            let order = match self.sort_key {
                SortKey::Name => natural_cmp(&left.display, &right.display),
                SortKey::Size => left.size.cmp(&right.size),
                SortKey::Packed => left.packed.cmp(&right.packed),
                SortKey::Ratio => left
                    .ratio()
                    .partial_cmp(&right.ratio())
                    .unwrap_or(std::cmp::Ordering::Equal),
                SortKey::Method => left.method.label().cmp(right.method.label()),
                SortKey::Time => left.mtime.cmp(&right.mtime),
            };
            if self.sort_asc {
                order
            } else {
                order.reverse()
            }
            .then_with(|| natural_cmp(&left.display, &right.display))
        });
        rows
    }

    pub fn select_all_filtered(&mut self) {
        for index in self.filtered_entries() {
            self.selected.insert(index);
        }
    }

    /// 把选中条目名复制到剪贴板（多选一行一个），Ctrl+C 与右键菜单共用。
    pub fn copy_selected_names(&mut self, ctx: &egui::Context) {
        let names: Vec<&str> = self
            .selected
            .iter()
            .filter_map(|&index| self.entries.get(index))
            .map(|entry| entry.display.as_ref())
            .collect();
        if names.is_empty() {
            return;
        }
        ctx.copy_text(names.join("\r\n"));
        self.status = self.tr.tf(
            TextKey::CopiedToClipboard,
            &[("count", &names.len().to_string())],
        );
    }
}

/// 行点击携带的修饰键语义，与资源管理器一致。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowClick {
    /// 普通单击：只选中这一行。
    Plain,
    /// Ctrl 单击：切换这一行的选中状态。
    Toggle,
    /// Shift 单击：从锚点到这一行连选。
    Range,
}

/// 在可见行上应用一次点击。
///
/// `rows` 是当前过滤/排序后的可见条目下标；连选必须按**可见顺序**取区间，
/// 不能按条目在归档里的原始下标，否则筛选后会出现“选了一段不相干的行”。
pub(crate) fn select_row(
    selected: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    rows: &[usize],
    index: usize,
    click: RowClick,
) {
    match click {
        RowClick::Plain => {
            selected.clear();
            selected.insert(index);
            *anchor = Some(index);
        }
        RowClick::Toggle => {
            if !selected.remove(&index) {
                selected.insert(index);
            }
            *anchor = Some(index);
        }
        RowClick::Range => {
            let range = (*anchor).and_then(|anchor| {
                let from = rows.iter().position(|&row| row == anchor)?;
                let to = rows.iter().position(|&row| row == index)?;
                Some((from.min(to), from.max(to)))
            });
            let Some((from, to)) = range else {
                // 锚点不在当前视图里（刚切换过筛选）：退化成普通单击。
                selected.clear();
                selected.insert(index);
                *anchor = Some(index);
                return;
            };
            selected.clear();
            selected.extend(rows[from..=to].iter().copied());
        }
    }
}

/// 键盘在列表里的移动方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RowMove {
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
}

/// 一页移动多少行；与常见文件管理器一致，够用且不依赖窗口高度。
const PAGE_ROWS: usize = 10;

impl RowMove {
    fn target(self, current: Option<usize>, len: usize) -> usize {
        debug_assert!(len > 0);
        let last = len - 1;
        match self {
            Self::Home => 0,
            Self::End => last,
            Self::Up => current.map(|pos| pos.saturating_sub(1)).unwrap_or(last),
            Self::Down => current.map(|pos| (pos + 1).min(last)).unwrap_or(0),
            Self::PageUp => current
                .map(|pos| pos.saturating_sub(PAGE_ROWS))
                .unwrap_or(0),
            Self::PageDown => current
                .map(|pos| (pos + PAGE_ROWS).min(last))
                .unwrap_or(last),
        }
    }
}

/// 键盘移动光标并更新选择。返回目标在可见行中的位置，供列表滚动使用。
///
/// `extend` 对应按住 Shift：锚点固定，移动的是选中区间的**活动端**，
/// 所以 Shift+↓ 扩选、Shift+↑ 收缩，与资源管理器的手感一致。
pub(crate) fn move_selection(
    selected: &mut BTreeSet<usize>,
    anchor: &mut Option<usize>,
    rows: &[usize],
    step: RowMove,
    extend: bool,
) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let anchor_pos = (*anchor).and_then(|anchor| rows.iter().position(|&row| row == anchor));

    // 连选时活动端在锚点的另一侧：锚点在上就动下端，反之动上端。
    let target = match (extend, anchor_pos) {
        (true, Some(anchor_pos)) => {
            let positions: Vec<usize> = selected
                .iter()
                .filter_map(|&entry| rows.iter().position(|&visible| visible == entry))
                .collect();
            let active = match (positions.iter().min(), positions.iter().max()) {
                (Some(&min), Some(&max)) if anchor_pos == min => max,
                (Some(&min), Some(&max)) if anchor_pos == max => min,
                _ => anchor_pos,
            };
            let last = rows.len() - 1;
            match step {
                RowMove::Home => 0,
                RowMove::End => last,
                RowMove::Up => active.saturating_sub(1),
                RowMove::Down => (active + 1).min(last),
                RowMove::PageUp => active.saturating_sub(PAGE_ROWS),
                RowMove::PageDown => (active + PAGE_ROWS).min(last),
            }
        }
        _ => step.target(anchor_pos, rows.len()),
    };
    let index = rows[target];

    if let (true, Some(anchor_pos)) = (extend, anchor_pos) {
        selected.clear();
        let (low, high) = if anchor_pos <= target {
            (anchor_pos, target)
        } else {
            (target, anchor_pos)
        };
        selected.extend(rows[low..=high].iter().copied());
        return Some(target);
    }

    selected.clear();
    selected.insert(index);
    *anchor = Some(index);
    Some(target)
}

/// 条目是否属于当前浏览的文件夹。
///
/// `dir` 是不带尾分隔符的归档内路径（空串 = 根）。按路径段比较，兼容归档内
/// 混用 `/` 与 `\` 的条目；不搜索时只算直接子项，搜索时递归整棵子树；
/// 目录自身的条目不会被当成自己的子项。
pub(crate) fn folder_matches(name: &str, dir: &str, recursive: bool) -> bool {
    if dir.is_empty() {
        return true;
    }
    let mut segments = name
        .split(['/', '\\'])
        .filter(|segment| !segment.is_empty());
    for wanted in dir.split(['/', '\\']).filter(|segment| !segment.is_empty()) {
        match segments.next() {
            Some(segment) if segment == wanted => {}
            _ => return false,
        }
    }
    if segments.next().is_none() {
        // 正是目录自身。
        return false;
    }
    recursive || segments.next().is_none()
}

/// 把归档内路径拆成面包屑：(显示名, 截至该级的完整前缀)。
pub(crate) fn breadcrumbs(dir: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut prefix = String::new();
    for part in dir.split(['/', '\\']).filter(|part| !part.is_empty()) {
        if !prefix.is_empty() {
            prefix.push('/');
        }
        prefix.push_str(part);
        out.push((part.to_owned(), prefix.clone()));
    }
    out
}

/// 自然排序：`file2` 排在 `file10` 前；数字段按数值比较。
pub(crate) fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;

    let left: Vec<char> = a.chars().collect();
    let right: Vec<char> = b.chars().collect();
    let (mut i, mut j) = (0usize, 0usize);

    while i < left.len() && j < right.len() {
        if left[i].is_ascii_digit() && right[j].is_ascii_digit() {
            let l_start = i;
            while i < left.len() && left[i].is_ascii_digit() {
                i += 1;
            }
            let r_start = j;
            while j < right.len() && right[j].is_ascii_digit() {
                j += 1;
            }

            let l_num: Vec<char> = left[l_start..i]
                .iter()
                .copied()
                .skip_while(|c| *c == '0')
                .collect();
            let r_num: Vec<char> = right[r_start..j]
                .iter()
                .copied()
                .skip_while(|c| *c == '0')
                .collect();

            let cmp = l_num
                .len()
                .cmp(&r_num.len())
                .then_with(|| l_num.cmp(&r_num));
            if cmp != Ordering::Equal {
                return cmp;
            }
            let zero_cmp = (i - l_start).cmp(&(j - r_start));
            if zero_cmp != Ordering::Equal {
                return zero_cmp;
            }
        } else {
            let lc = left[i].to_ascii_lowercase();
            let rc = right[j].to_ascii_lowercase();
            if lc != rc {
                return lc.cmp(&rc);
            }
            i += 1;
            j += 1;
        }
    }

    left.len().cmp(&right.len()).then_with(|| a.cmp(b))
}

/// 搜索语法：空串全匹配；`re:` 前缀按正则（不区分大小写）；含 `*`/`?` 按通配；否则子串。
pub(crate) fn search_matches(query: &str, text: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let text = text.to_lowercase();
    if let Some(pattern) = query.strip_prefix("re:") {
        return regex::RegexBuilder::new(pattern)
            .case_insensitive(true)
            .build()
            .map(|regex| regex.is_match(&text))
            .unwrap_or_else(|_| text.contains(pattern));
    }
    if query.contains('*') || query.contains('?') {
        wildcard_match(query, &text)
    } else {
        text.contains(query)
    }
}

/// 简单的 `*` / `?` 通配匹配；调用方负责大小写归一化。
pub(crate) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut resume = 0usize;

    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi] == text[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            resume = ti;
            pi += 1;
        } else if let Some(star_pos) = star {
            pi = star_pos + 1;
            resume += 1;
            ti = resume;
        } else {
            return false;
        }
    }

    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}
