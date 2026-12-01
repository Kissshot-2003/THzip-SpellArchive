//! 时间语义：归档条目的 `mtime` 一律存**真实时刻**，界面按本地时区显示。
//!
//! 各容器的原始语义并不统一：
//!
//! - zip 的 DOS 时间是无时区的**本地墙钟**，需要按本机时区还原成真实时刻；
//! - 7z / tar / rar 记的是 UTC 或 epoch，本身就是真实时刻；
//! - 解压落盘（`safety::file_time::set_mtime`）按真实时刻写，Explorer 里才对得上。
//!
//! 因此读 zip 时用 [`local_to_system_time`] 归一化，写 zip 时用
//! [`to_local_parts`] 反算墙钟，界面显示也用 [`to_local_parts`]，三处口径一致。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// 本地墙钟分量 → 真实时刻（UTC）。
///
/// 用于把 zip 里无时区的 DOS 时间还原成时刻。夏令时重叠时段按系统默认规则处理，
/// 允许有 1 小时不确定性——这与 7-Zip 等工具的行为一致。
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn local_to_system_time(
    year: u16,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Option<SystemTime> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::LocalFileTimeToFileTime;
    use windows_sys::Win32::System::Time::SystemTimeToFileTime;

    let st = SYSTEMTIME {
        wYear: year,
        wMonth: month as u16,
        wDayOfWeek: 0,
        wDay: day as u16,
        wHour: hour as u16,
        wMinute: minute as u16,
        wSecond: second as u16,
        wMilliseconds: 0,
    };
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: 两个指针都指向本栈上的有效结构。
    if unsafe { SystemTimeToFileTime(&st, &mut local) } == 0 {
        return None;
    }
    let mut utc = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: 同上；`LocalFileTimeToFileTime` 只读写传入结构。
    if unsafe { LocalFileTimeToFileTime(&local, &mut utc) } == 0 {
        return None;
    }
    filetime_to_system_time(utc)
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub fn local_to_system_time(
    year: u16,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Option<SystemTime> {
    // SAFETY: tm 先整体清零，再逐字段赋值；mktime 只读取/回写该结构。
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    tm.tm_year = year as i32 - 1900;
    tm.tm_mon = month as i32 - 1;
    tm.tm_mday = day as i32;
    tm.tm_hour = hour as i32;
    tm.tm_min = minute as i32;
    tm.tm_sec = second as i32;
    tm.tm_isdst = -1;
    let secs = unsafe { libc::mktime(&mut tm) };
    if secs == -1 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::from_secs(secs as u64))
}

#[cfg(not(any(windows, unix)))]
pub fn local_to_system_time(
    year: u16,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
) -> Option<SystemTime> {
    // 没有时区信息时按 UTC 处理，至少保证数字不漂移。
    let days = days_from_civil(year as i64, month as i64, day as i64);
    let secs = days * 86_400 + hour as i64 * 3_600 + minute as i64 * 60 + second as i64;
    if secs < 0 {
        return None;
    }
    Some(UNIX_EPOCH + Duration::from_secs(secs as u64))
}

/// 真实时刻 → 本地墙钟分量 `(年, 月, 日, 时, 分, 秒)`。
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn to_local_parts(time: SystemTime) -> Option<(i32, u32, u32, u32, u32, u32)> {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
    use windows_sys::Win32::System::Time::FileTimeToSystemTime;

    let utc = system_time_to_filetime(time)?;
    let mut local = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: 两个指针都指向本栈上的有效结构。
    if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } == 0 {
        return None;
    }
    let mut st = SYSTEMTIME {
        wYear: 0,
        wMonth: 0,
        wDayOfWeek: 0,
        wDay: 0,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: 同上。
    if unsafe { FileTimeToSystemTime(&local, &mut st) } == 0 {
        return None;
    }
    Some((
        st.wYear as i32,
        st.wMonth as u32,
        st.wDay as u32,
        st.wHour as u32,
        st.wMinute as u32,
        st.wSecond as u32,
    ))
}

#[cfg(unix)]
#[allow(unsafe_code)]
pub fn to_local_parts(time: SystemTime) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let secs = time.duration_since(UNIX_EPOCH).ok()?.as_secs() as libc::time_t;
    // SAFETY: tm 清零后交给 localtime_r 填充；time_t 指针有效。
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&secs, &mut tm) }.is_null() {
        return None;
    }
    Some((
        tm.tm_year + 1900,
        (tm.tm_mon + 1) as u32,
        tm.tm_mday as u32,
        tm.tm_hour as u32,
        tm.tm_min as u32,
        tm.tm_sec as u32,
    ))
}

#[cfg(not(any(windows, unix)))]
pub fn to_local_parts(time: SystemTime) -> Option<(i32, u32, u32, u32, u32, u32)> {
    let secs = time.duration_since(UNIX_EPOCH).ok()?.as_secs() as i64;
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    Some((
        year as i32,
        month,
        day,
        (rem / 3_600) as u32,
        ((rem % 3_600) / 60) as u32,
        (rem % 60) as u32,
    ))
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn filetime_to_system_time(ft: windows_sys::Win32::Foundation::FILETIME) -> Option<SystemTime> {
    // FILETIME 起点是 1601-01-01，单位 100ns。
    const EPOCH_DIFF_SECS: u64 = 11_644_473_600;
    let intervals = (u64::from(ft.dwHighDateTime) << 32) | u64::from(ft.dwLowDateTime);
    let secs = intervals / 10_000_000;
    if secs < EPOCH_DIFF_SECS {
        return None;
    }
    let nanos = ((intervals % 10_000_000) * 100) as u32;
    Some(UNIX_EPOCH + Duration::new(secs - EPOCH_DIFF_SECS, nanos))
}

#[cfg(windows)]
fn system_time_to_filetime(time: SystemTime) -> Option<windows_sys::Win32::Foundation::FILETIME> {
    use windows_sys::Win32::Foundation::FILETIME;

    let duration = time.duration_since(UNIX_EPOCH).ok()?;
    let intervals = duration
        .as_secs()
        .checked_add(11_644_473_600)?
        .checked_mul(10_000_000)?
        .checked_add(u64::from(duration.subsec_nanos() / 100))?;
    Some(FILETIME {
        dwLowDateTime: intervals as u32,
        dwHighDateTime: (intervals >> 32) as u32,
    })
}

#[cfg(not(any(windows, unix)))]
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(not(any(windows, unix)))]
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::{local_to_system_time, to_local_parts};

    #[test]
    fn local_wall_clock_round_trips() {
        let parts = (2021u16, 4u32, 5u32, 6u32, 7u32, 8u32);
        let time = local_to_system_time(parts.0, parts.1, parts.2, parts.3, parts.4, parts.5)
            .expect("本地时间应可转换");
        let back = to_local_parts(time).expect("应可格式化");
        assert_eq!(
            back,
            (parts.0 as i32, parts.1, parts.2, parts.3, parts.4, parts.5)
        );
    }

    #[test]
    fn local_and_utc_agree_in_utc_timezone() {
        // 只在 0 时区的机器上成立，用来兜底「实现是否真的走了时区转换」。
        if to_local_parts(std::time::UNIX_EPOCH + std::time::Duration::from_secs(0))
            == Some((1970, 1, 1, 0, 0, 0))
        {
            let time = local_to_system_time(2020, 1, 2, 3, 4, 5).unwrap();
            assert_eq!(
                time.duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
                1_577_934_245
            );
        }
    }
}
