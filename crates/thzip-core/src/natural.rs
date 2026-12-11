//! 自然排序：`file2` 排在 `file10` 之前，数字段按数值比较。
//!
//! 归档表与文件浏览器共用。比较器在 GUI 里每个可见帧都会被排序调用，
//! 因此实现刻意做到**零堆分配**——旧版每次比较 collect 两个 `Vec<char>`，
//! 10k 条目排序一轮就是几十万次临时分配（对照实现见 benches/natural_sort.rs
//! 与本文件测试里的 `legacy_natural_cmp` 等价性验证）。

use std::cmp::Ordering;

/// 自然序比较。
///
/// 规则：
/// 1. 双方当前字符都是 ASCII 数字时进入数字段比较：先比去前导零后的
///    （有效位数，字典序）；数值相等时前导零少者在前（`7` < `007`）；
/// 2. 其余字符按 `to_ascii_lowercase` 逐字符比较；
/// 3. 一方先耗尽则短者在前；
/// 4. 不区分大小写完全相等时，按原始字节序收尾，保证是全序。
///
/// 等价性：`tests` 模块里保留旧实现并用 proptest 随机串验证两侧全序一致。
pub fn natural_cmp(mut a: &str, mut b: &str) -> Ordering {
    let (orig_a, orig_b) = (a, b);
    loop {
        match (a.chars().next(), b.chars().next()) {
            // 双方同时耗尽：走到这里之前每一步都是「相等才继续」，
            // 消费进度始终一致，字符数必然相同；剩下的只可能是大小写差异，
            // 按原始字节收尾。
            (None, None) => return orig_a.cmp(orig_b),
            // 一方先耗尽：短者在前。相等路径保证两侧消费进度一致，
            // 因此剩余长度之比等价于总长度之比（见上）。
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(ca), Some(cb)) => {
                if ca.is_ascii_digit() && cb.is_ascii_digit() {
                    let run_a = digit_prefix_len(a);
                    let run_b = digit_prefix_len(b);
                    let digits_a = &a[..run_a];
                    let digits_b = &b[..run_b];
                    let stripped_a = digits_a.trim_start_matches('0');
                    let stripped_b = digits_b.trim_start_matches('0');
                    // 有效位数多的数值大；位数相同按字典序（数字串的
                    // 字节序与数值序一致）。
                    let value = stripped_a
                        .len()
                        .cmp(&stripped_b.len())
                        .then_with(|| stripped_a.cmp(stripped_b));
                    if value != Ordering::Equal {
                        return value;
                    }
                    // 数值相等时前导零少者在前。
                    let zeros = digits_a.len().cmp(&digits_b.len());
                    if zeros != Ordering::Equal {
                        return zeros;
                    }
                    a = &a[run_a..];
                    b = &b[run_b..];
                } else {
                    let lower_a = ca.to_ascii_lowercase();
                    let lower_b = cb.to_ascii_lowercase();
                    if lower_a != lower_b {
                        return lower_a.cmp(&lower_b);
                    }
                    a = &a[ca.len_utf8()..];
                    b = &b[cb.len_utf8()..];
                }
            }
        }
    }
}

/// ASCII 数字前缀的字节长度。UTF-8 中多字节字符的首字节不会落进 ASCII
/// 区间，因此按字节计数与按字符计数一致。
fn digit_prefix_len(text: &str) -> usize {
    text.bytes()
        .take_while(|byte| byte.is_ascii_digit())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::cmp::Ordering;

    fn cmp(a: &str, b: &str) -> Ordering {
        natural_cmp(a, b)
    }

    #[test]
    fn natural_order_basic() {
        assert_eq!(cmp("file2", "file10"), Ordering::Less);
        assert_eq!(cmp("A2", "a10"), Ordering::Less);
        assert_eq!(cmp("文件2", "文件10"), Ordering::Less);
        assert_eq!(cmp("a1", "a1"), Ordering::Equal);
        assert_eq!(cmp("第2话", "第10话"), Ordering::Less);
    }

    #[test]
    fn numeric_value_beats_prefix_zeros() {
        // 数值相等时前导零少者在前。
        assert_eq!(cmp("7", "007"), Ordering::Less);
        assert_eq!(cmp("007", "7"), Ordering::Greater);
        assert_eq!(cmp("a01", "a1"), Ordering::Greater);
        assert_eq!(cmp("a1", "a01"), Ordering::Less);
        assert_eq!(cmp("a01", "a01"), Ordering::Equal);
    }

    #[test]
    fn numeric_runs_compare_by_value() {
        assert_eq!(cmp("a10b", "a9b"), Ordering::Greater);
        assert_eq!(cmp("a10b2", "a10b10"), Ordering::Less);
        assert_eq!(cmp("1x", "2"), Ordering::Less);
        assert_eq!(cmp("10", "9x"), Ordering::Greater);
        assert_eq!(cmp("IMG_0012.png", "img_3.PNG"), Ordering::Greater);
    }

    #[test]
    fn case_and_length_tiebreaks() {
        // 不区分大小写相等时按原始字节收尾：'a'(0x61) > 'A'(0x41)。
        assert_eq!(cmp("abc", "ABC"), Ordering::Greater);
        assert_eq!(cmp("ABC", "abc"), Ordering::Less);
        // 短者在前。
        assert_eq!(cmp("", "x"), Ordering::Less);
        assert_eq!(cmp("x", ""), Ordering::Greater);
        assert_eq!(cmp("", ""), Ordering::Equal);
        assert_eq!(cmp("a1", "a1b"), Ordering::Less);
        // 数字段只有双方都是数字才进入；数字 vs 字母按字符比。
        assert_eq!(cmp("1", "a"), Ordering::Less);
        assert_eq!(cmp("a", "1"), Ordering::Greater);
    }

    /// 旧实现（2026-12 前的 app/filter.rs 版本），逐字节迁移。
    /// 新实现必须与它在任意输入上给出一致的序，proptest 钉住这一点。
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

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(512))]

        #[test]
        fn matches_legacy_on_random_names(
            a in name_strategy(),
            b in name_strategy(),
        ) {
            prop_assert_eq!(natural_cmp(&a, &b), legacy_natural_cmp(&a, &b));
        }

        #[test]
        fn is_total_order_on_random_names(
            a in name_strategy(),
            b in name_strategy(),
            c in name_strategy(),
        ) {
            use std::cmp::Ordering::*;
            // 反对称性与传递性钉住全序。
            prop_assert_eq!(
                natural_cmp(&a, &b).reverse(),
                natural_cmp(&b, &a)
            );
            if natural_cmp(&a, &b) == Equal && natural_cmp(&b, &c) == Equal {
                prop_assert_eq!(natural_cmp(&a, &c), Equal);
            } else if natural_cmp(&a, &b) != Greater && natural_cmp(&b, &c) != Greater {
                prop_assert_ne!(natural_cmp(&a, &c), Greater);
            }
        }
    }

    /// 生成「像文件名」的随机串：字母 / 数字段 / 少量 CJK 与符号。
    fn name_strategy() -> impl proptest::strategy::Strategy<Value = String> {
        use proptest::prelude::*;
        prop::collection::vec(
            prop_oneof![
                4 => "[a-zA-Z]",               // 大小写字母
                3 => "[0-9]{1,4}",             // 数字段（覆盖前导零）
                1 => "[._\\- ]",               // 常见分隔符
                2 => "[文件话第]",             // CJK 混排
                1 => "[Äöüñ]",                 // 非 ASCII 拉丁
            ],
            0..8,
        )
        .prop_map(|parts| parts.concat())
    }
}
