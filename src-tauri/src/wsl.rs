//! Windows 下只读发现正在运行的 WSL 发行版用户家目录，作为额外扫描根。
//!
//! 查询失败、超时或未安装 WSL 时不扫描，也不唤醒已停机发行版。非 Windows 平台恒为空。

use std::path::PathBuf;

#[cfg(any(windows, test))]
use std::fs;
#[cfg(any(windows, test))]
use std::path::Path;
#[cfg(any(windows, test))]
use std::sync::mpsc;
#[cfg(any(windows, test))]
use std::thread;
#[cfg(any(windows, test))]
use std::time::{Duration, Instant};

#[cfg(windows)]
const RUNNING_CACHE_TTL: Duration = Duration::from_secs(30);
#[cfg(windows)]
const RUNNING_QUERY_TIMEOUT: Duration = Duration::from_secs(1);

#[cfg(test)]
use std::cell::RefCell;

#[cfg(windows)]
const SHARE_TIMEOUT: Duration = Duration::from_millis(400);

#[cfg(test)]
thread_local! {
    static TEST_EXTRA_HOMES: RefCell<Option<Vec<PathBuf>>> = const { RefCell::new(None) };
    static READ_DIR_PATHS: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

/// 本机 Windows 家目录之外，还要当作「家」扫一遍的路径（WSL 发行版用户目录）。
pub(crate) fn extra_scan_homes() -> Vec<PathBuf> {
    #[cfg(test)]
    {
        if let Some(homes) = TEST_EXTRA_HOMES.with(|slot| slot.borrow().clone()) {
            return homes;
        }
    }
    #[cfg(windows)]
    {
        return discover_wsl_homes();
    }
    #[cfg(not(windows))]
    Vec::new()
}

#[cfg(any(windows, test))]
pub(crate) fn unc_share_candidates() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        vec![PathBuf::from(r"\\wsl.localhost"), PathBuf::from(r"\\wsl$")]
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// 成功和失败都缓存到 `ttl`。测试传入 `now`，不必真的睡 30 秒。
#[cfg(any(windows, test))]
pub(crate) fn cached_running_distros(
    cache: &mut Option<(Instant, Result<Vec<String>, ()>)>,
    now: Instant,
    ttl: Duration,
    query: impl FnOnce() -> Result<Vec<String>, ()>,
) -> Result<Vec<String>, ()> {
    if let Some((at, value)) = cache.as_ref() {
        if now.saturating_duration_since(*at) < ttl {
            return value.clone();
        }
    }
    let value = query();
    *cache = Some((now, value.clone()));
    value
}

/// 只列运行中发行版的 `/home/<user>`，不列共享根本身。
#[cfg(any(windows, test))]
pub(crate) fn homes_for_running_distros(
    share_roots: &[PathBuf],
    distros: &[String],
    timeout: Option<Duration>,
) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    for share in share_roots {
        for name in distros {
            if !distro_name_ok(name) {
                continue;
            }
            for user in read_dirs(&share.join(name).join("home"), timeout) {
                let user_name = user
                    .file_name()
                    .and_then(|item| item.to_str())
                    .unwrap_or("");
                if user_name.is_empty() || user_name.starts_with('.') {
                    continue;
                }
                if !homes.contains(&user) {
                    homes.push(user);
                }
            }
        }
    }
    homes
}

/// 查询失败或没有正在运行的发行版时不读任何目录。
#[cfg(any(windows, test))]
pub(crate) fn homes_when_running_known(
    share_roots: &[PathBuf],
    running: Result<Vec<String>, ()>,
    timeout: Option<Duration>,
) -> Vec<PathBuf> {
    match running {
        Ok(names) if !names.is_empty() => homes_for_running_distros(share_roots, &names, timeout),
        _ => Vec::new(),
    }
}

#[cfg(any(windows, test))]
fn distro_name_ok(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains('/') && !name.contains('\\')
}

#[cfg(any(windows, test))]
pub(crate) fn decode_wsl_list(bytes: &[u8]) -> Result<Vec<String>, String> {
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        decode_utf16le(&bytes[2..])
    } else if bytes.contains(&0) {
        decode_utf16le(bytes)
    } else {
        String::from_utf8(bytes.to_vec()).map_err(|error| error.to_string())?
    };
    Ok(text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect())
}

#[cfg(any(windows, test))]
fn decode_utf16le(bytes: &[u8]) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index + 1 < bytes.len() {
        units.push(u16::from_le_bytes([bytes[index], bytes[index + 1]]));
        index += 2;
    }
    String::from_utf16_lossy(&units)
}

#[cfg(windows)]
fn query_wsl_running() -> Result<Vec<String>, String> {
    let mut command = std::process::Command::new("wsl.exe");
    command.args(["-l", "-q", "--running"]);
    let output = command_output_with_timeout(command, RUNNING_QUERY_TIMEOUT)?;
    if !output.status.success() {
        return Err(format!("wsl.exe 退出码 {}", output.status));
    }
    decode_wsl_list(&output.stdout)
}

#[cfg(any(windows, test))]
pub(crate) fn command_output_with_timeout(
    mut command: std::process::Command,
    timeout: Duration,
) -> Result<std::process::Output, String> {
    use std::io::Read;
    use std::process::Stdio;

    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().map_err(|error| error.to_string())?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let reader = thread::spawn(move || {
        let mut out = Vec::new();
        let mut err = Vec::new();
        if let Some(mut pipe) = stdout {
            let _ = pipe.read_to_end(&mut out);
        }
        if let Some(mut pipe) = stderr {
            let _ = pipe.read_to_end(&mut err);
        }
        (out, err)
    });
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let (stdout, stderr) = reader.join().map_err(|_| "读取命令输出失败".to_string())?;
                return Ok(std::process::Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return Err("命令超时".to_string());
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => return Err(error.to_string()),
        }
    }
}

/// 从已经列出来的 WSL 共享根（`\\wsl.localhost` / 测试夹具）收集各发行版 `/home/<user>`。
#[cfg(any(windows, test))]
pub(crate) fn homes_from_share_roots(share_roots: &[PathBuf]) -> Vec<PathBuf> {
    homes_from_share_roots_timed(share_roots, None)
}

#[cfg(any(windows, test))]
pub(crate) fn homes_from_share_roots_timed(
    share_roots: &[PathBuf],
    timeout: Option<Duration>,
) -> Vec<PathBuf> {
    let mut homes = Vec::new();
    for share in share_roots {
        for distro in read_dirs(share, timeout) {
            for user in read_dirs(&distro.join("home"), timeout) {
                let name = user
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if name.is_empty() || name.starts_with('.') {
                    continue;
                }
                if !homes.contains(&user) {
                    homes.push(user);
                }
            }
        }
    }
    homes
}

#[cfg(windows)]
fn discover_wsl_homes() -> Vec<PathBuf> {
    use std::sync::Mutex;

    static CACHE: Mutex<Option<(Instant, Result<Vec<String>, ()>)>> = Mutex::new(None);
    let mut guard = match CACHE.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let running = cached_running_distros(&mut guard, Instant::now(), RUNNING_CACHE_TTL, || {
        query_wsl_running().map_err(|_| ())
    });
    drop(guard);
    homes_when_running_known(&unc_share_candidates(), running, Some(SHARE_TIMEOUT))
}

#[cfg(any(windows, test))]
fn read_dirs(path: &Path, timeout: Option<Duration>) -> Vec<PathBuf> {
    #[cfg(test)]
    READ_DIR_PATHS.with(|slot| slot.borrow_mut().push(path.to_path_buf()));
    match timeout {
        Some(limit) => read_dirs_timeout(path, limit),
        None => collect_dir_entries(path),
    }
}

#[cfg(any(windows, test))]
fn collect_dir_entries(path: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .map(|entry| entry.path())
        .collect()
}

#[cfg(any(windows, test))]
fn read_dirs_timeout(path: &Path, timeout: Duration) -> Vec<PathBuf> {
    let path = path.to_path_buf();
    let (tx, rx) = mpsc::channel();
    if thread::Builder::new()
        .name("wsl-home-scan".into())
        .spawn(move || {
            let _ = tx.send(collect_dir_entries(&path));
        })
        .is_err()
    {
        return Vec::new();
    }
    rx.recv_timeout(timeout).unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn take_read_dir_paths() -> Vec<PathBuf> {
    READ_DIR_PATHS.with(|slot| std::mem::take(&mut *slot.borrow_mut()))
}

#[cfg(test)]
pub(crate) fn with_extra_scan_homes<T>(homes: Vec<PathBuf>, f: impl FnOnce() -> T) -> T {
    TEST_EXTRA_HOMES.with(|slot| *slot.borrow_mut() = Some(homes));
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    TEST_EXTRA_HOMES.with(|slot| *slot.borrow_mut() = None);
    match result {
        Ok(value) => value,
        Err(payload) => std::panic::resume_unwind(payload),
    }
}
