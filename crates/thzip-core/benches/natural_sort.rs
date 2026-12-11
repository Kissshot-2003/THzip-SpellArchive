//! 自然排序基准：新实现（零分配）对照旧实现（每次比较 collect 两个 `Vec<char>`）。
//!
//! 旧实现已从产品代码移除；这里保留一份逐字节迁移的副本用于性能对照，
//! 等价性由 `thzip_core::natural` 单元测试里的 proptest 钉住。
//!
//! 背景参见 HANDOVER「每帧全量重算」一节：归档表排序比较器在 GUI
//! 可见期间被高频调用，10k 条目排序一轮约 13 万次比较，
//! 旧实现的分配量在 30fps 下会放大到每秒数百万次临时对象。

use std::cmp::Ordering;

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use thzip_core::natural::natural_cmp;

const NAMES: usize = 10_000;

/// 生成接近真实归档的条目名：目录前缀 + 混大小写 + 数字段。
fn sample_names(count: usize) -> Vec<String> {
    let mut names = Vec::with_capacity(count);
    let stems = ["readme", "封面", "Track", "image", "patch"];
    for index in 0..count {
        let stem = stems[index % stems.len()];
        let folder = index % 37;
        names.push(format!("folder{folder:02}/{stem}_{index:05}.txt"));
    }
    names
}

/// 旧实现（2026-12 前的 app/filter.rs 版本），仅用于基准对照。
fn legacy_natural_cmp(a: &str, b: &str) -> Ordering {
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

            let digits = l_num
                .len()
                .cmp(&r_num.len())
                .then_with(|| l_num.cmp(&r_num));
            if digits != Ordering::Equal {
                return digits;
            }
            let zeros = (i - l_start).cmp(&(j - r_start));
            if zeros != Ordering::Equal {
                return zeros;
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

fn bench_natural_sort(criterion: &mut Criterion) {
    let names = sample_names(NAMES);
    let mut shuffled = names.clone();
    // 打乱顺序，避免「已排好序」这种对比较器最有利的输入。
    let mut seed = 0x9E37_79B9u32;
    for index in (1..shuffled.len()).rev() {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let target = (seed >> 8) as usize % (index + 1);
        shuffled.swap(index, target);
    }

    criterion.bench_function("natural_sort_10k_new", |bencher| {
        bencher.iter(|| {
            let mut rows = black_box(shuffled.clone());
            rows.sort_by(|a, b| natural_cmp(a, b));
            black_box(rows.first());
        });
    });

    criterion.bench_function("natural_sort_10k_legacy_alloc", |bencher| {
        bencher.iter(|| {
            let mut rows = black_box(shuffled.clone());
            rows.sort_by(|a, b| legacy_natural_cmp(a, b));
            black_box(rows.first());
        });
    });

    // 单次比较的延迟（排序放大的是它）。
    let pair = (&names[3], &names[NAMES - 1]);
    criterion.bench_function("natural_cmp_pair_new", |bencher| {
        bencher.iter(|| natural_cmp(black_box(pair.0), black_box(pair.1)))
    });
    criterion.bench_function("natural_cmp_pair_legacy_alloc", |bencher| {
        bencher.iter(|| legacy_natural_cmp(black_box(pair.0), black_box(pair.1)))
    });
}

criterion_group!(benches, bench_natural_sort);
criterion_main!(benches);
