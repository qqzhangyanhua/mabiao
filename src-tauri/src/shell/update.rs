//! 版本号比较，以及向 GitHub Releases 查最新标签。签名清单由发版脚本产出。

use std::time::Duration;

use serde::Serialize;

const LATEST_URL: &str = "https://api.github.com/repos/qqzhangyanhua/mabiao/releases/latest";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub update_available: bool,
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn version_is_newer(latest: &str, current: &str) -> bool {
    cmp_parts(&numeric_parts(latest), &numeric_parts(current)) == std::cmp::Ordering::Greater
}

pub fn check_against(current: &str, latest: &str) -> UpdateCheck {
    let latest = latest.trim().trim_start_matches('v').to_string();
    UpdateCheck {
        update_available: version_is_newer(&latest, current),
        current: current.to_string(),
        latest,
    }
}

pub fn fetch_latest_version() -> Result<String, String> {
    let agent = crate::net::agent_with_timeout(Duration::from_secs(15));
    let response = agent
        .get(LATEST_URL)
        .set("User-Agent", "mabiao")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| error.to_string())?;
    let body: serde_json::Value = response.into_json().map_err(|error| error.to_string())?;
    body.get("tag_name")
        .and_then(|value| value.as_str())
        .map(|tag| tag.trim().trim_start_matches('v').to_string())
        .filter(|tag| !tag.is_empty())
        .ok_or_else(|| "发布信息里没有版本号".to_string())
}

fn numeric_parts(version: &str) -> Vec<u64> {
    let bare = version.trim().trim_start_matches('v');
    let bare = bare.split(['-', '+']).next().unwrap_or(bare);
    bare.split('.')
        .map(|part| {
            part.chars()
                .take_while(|ch| ch.is_ascii_digit())
                .collect::<String>()
        })
        .map(|part| part.parse::<u64>().unwrap_or(0))
        .collect()
}

fn cmp_parts(left: &[u64], right: &[u64]) -> std::cmp::Ordering {
    let len = left.len().max(right.len());
    for index in 0..len {
        let l = left.get(index).copied().unwrap_or(0);
        let r = right.get(index).copied().unwrap_or(0);
        if l != r {
            return l.cmp(&r);
        }
    }
    std::cmp::Ordering::Equal
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newer_patch_and_equal_versions() {
        assert!(version_is_newer("0.1.8", "0.1.7"));
        assert!(version_is_newer("v1.0.0", "0.9.9"));
        assert!(!version_is_newer("0.1.7", "0.1.7"));
        assert!(!version_is_newer("0.1.6", "0.1.7"));
        let view = check_against("0.1.7", "v0.2.0");
        assert!(view.update_available);
        assert_eq!(view.latest, "0.2.0");
    }
}
