//! 九家内置额度提供方的操作表。
//!
//! 调用方按提供方取一行。零配置取数保留 Claude 的 statusline 回落和 Codex 的
//! app-server 回落。给定 token 的取数只用这枚 token。自定义提供商不在这张表上。

use std::path::Path;

use chrono::{DateTime, Utc};

use super::accounts::{self, AccountSecret};
use super::fetch::{ProviderFetch, QuotaSnapshot};
use super::identity::QuotaIdentity;
use super::{
    antigravity, claude_usage, codex_usage, copilot, cursor, detect, devin, droid, fetch, grok,
    identity, opencode, QuotaEnv,
};
use crate::domain::OfficialQuotaProvider;

pub struct BuiltinOps {
    pub provider: OfficialQuotaProvider,
    pub detect: fn(&QuotaEnv) -> bool,
    pub identity: fn(&Path, DateTime<Utc>) -> Result<QuotaIdentity, String>,
    pub capture: fn(&Path, DateTime<Utc>) -> Result<AccountSecret, String>,
    pub fetch_default: fn(&QuotaEnv) -> ProviderFetch,
    pub fetch_with_token: fn(&QuotaEnv, &str, Option<&str>) -> Result<QuotaSnapshot, String>,
}

static TABLE: [BuiltinOps; 9] = [
    BuiltinOps {
        provider: OfficialQuotaProvider::Claude,
        detect: detect::claude,
        identity: identity::claude,
        capture: accounts::capture::claude,
        fetch_default: fetch::fetch_claude_in,
        fetch_with_token: token_claude,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Codex,
        detect: detect::codex,
        identity: identity::codex,
        capture: accounts::capture::codex,
        fetch_default: fetch::fetch_codex_in,
        fetch_with_token: token_codex,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Cursor,
        detect: detect::cursor,
        identity: identity::cursor,
        capture: accounts::capture::cursor,
        fetch_default: cursor::fetch_usage_summary_in,
        fetch_with_token: token_cursor,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Grok,
        detect: detect::grok,
        identity: identity::grok_identity,
        capture: accounts::capture::grok_secret,
        fetch_default: grok::fetch_rate_limits_in,
        fetch_with_token: token_grok,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Droid,
        detect: detect::droid,
        identity: identity::droid_identity,
        capture: accounts::capture::droid_secret,
        fetch_default: droid::fetch_rate_limits_in,
        fetch_with_token: token_droid,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Antigravity,
        detect: detect::antigravity,
        identity: identity::antigravity_identity,
        capture: accounts::capture::antigravity_secret,
        fetch_default: antigravity::fetch_rate_limits_in,
        fetch_with_token: token_antigravity,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::OpenCode,
        detect: detect::opencode,
        identity: identity::opencode_identity,
        capture: accounts::capture::opencode_secret,
        fetch_default: fetch_opencode,
        fetch_with_token: token_opencode,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Copilot,
        detect: detect::copilot,
        identity: identity::copilot_identity,
        capture: accounts::capture::copilot_secret,
        fetch_default: copilot::fetch_usage_in,
        fetch_with_token: token_copilot,
    },
    BuiltinOps {
        provider: OfficialQuotaProvider::Devin,
        detect: detect::devin,
        identity: identity::devin_identity,
        capture: accounts::capture::devin_secret,
        fetch_default: devin::fetch_usage_in,
        fetch_with_token: token_devin,
    },
];

pub fn builtin(provider: OfficialQuotaProvider) -> &'static BuiltinOps {
    TABLE
        .iter()
        .find(|row| row.provider == provider)
        .expect("内置额度提供方都在操作表里")
}

fn fetch_opencode(env: &QuotaEnv) -> ProviderFetch {
    opencode::fetch_usage_in(env).map(QuotaSnapshot::from)
}

fn token_claude(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    claude_usage::fetch_with_access_token_in(env, token).map(QuotaSnapshot::from)
}

fn token_codex(
    env: &QuotaEnv,
    token: &str,
    account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    let auth = codex_usage::CodexAuth {
        access_token: token.to_string(),
        account_id: account_id.map(str::to_string),
    };
    codex_usage::fetch_with_access_token_in(env, &auth)
}

fn token_cursor(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    cursor::fetch_with_session_token_in(env, token)
}

fn token_grok(
    env: &QuotaEnv,
    token: &str,
    account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    grok::fetch_with_access_token_in(env, token, account_id)
}

fn token_droid(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    droid::fetch_with_access_token_in(env, token)
}

fn token_antigravity(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    antigravity::fetch_with_access_token_in(env, token)
}

fn token_opencode(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    opencode::fetch_with_access_token_in(env, token).map(QuotaSnapshot::from)
}

fn token_copilot(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    copilot::fetch_with_access_token_in(env, token)
}

fn token_devin(
    env: &QuotaEnv,
    token: &str,
    _account_id: Option<&str>,
) -> Result<QuotaSnapshot, String> {
    devin::fetch_with_access_token_in(env, token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_builtin_provider_has_one_row() {
        assert_eq!(TABLE.len(), OfficialQuotaProvider::ALL.len());
        for provider in OfficialQuotaProvider::ALL {
            assert_eq!(builtin(provider).provider, provider);
        }
    }
}
