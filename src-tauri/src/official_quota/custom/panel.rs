//! 设置页「自定义提供商」面板的命令契约。
//!
//! 五个动作：列出、回显请求地址、测试连接、保存（标识为空则新建）、删除。
//! 密钥在出口处一律换成掩码——界面永远拿不到明文，截图和投屏就不可能把它带出去。

use serde::{Deserialize, Serialize};

use super::store::{self, CustomQuotaPaths, CustomQuotaProvider};
use super::{CustomQuotaPreset, QuotaRequest};
use crate::domain::OfficialQuotaWindow;

/// 列表里的一条：密钥只给掩码，不明文回显。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomQuotaProviderDto {
    pub id: String,
    pub name: String,
    pub preset: CustomQuotaPreset,
    pub base_url: String,
    pub enabled: bool,
    /// 已配置密钥时是掩码串；没配（多半是恢复备份后）为 null，界面据此给待办提示。
    pub secret_mask: Option<String>,
    /// 火山方舟的 AccessKey ID 掩码；单密钥预设为 null。
    #[serde(default)]
    pub access_key_id_mask: Option<String>,
    /// 可选低余额告警阈值；未配置时为 null。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub low_balance_threshold: Option<f64>,
}

/// 预设类型选项。从枚举生成而不是前端写死，避免两边各列一份、补齐时漏改一处。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomQuotaPresetDto {
    pub value: String,
    pub label: String,
    /// 本版是否已有解析器。为 false 时界面给「暂未支持」提示。
    pub supported: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomQuotaPanelDto {
    pub providers: Vec<CustomQuotaProviderDto>,
    pub presets: Vec<CustomQuotaPresetDto>,
}

/// 保存的结果。带上刚存下的标识，好让界面立刻去取一次这一条的额度——
/// 否则首页那一行要挂着「暂无」直到用户自己点刷新，而「存完就看到那一行」
/// 正是这个功能的全部意义。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedCustomQuotaDto {
    pub saved_id: String,
    pub panel: CustomQuotaPanelDto,
}

/// 保存请求。标识为空 = 新建。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveCustomQuotaProvider {
    #[serde(default)]
    pub id: Option<String>,
    pub name: String,
    pub preset: CustomQuotaPreset,
    pub base_url: String,
    /// 留空 = 沿用现在的开关状态（新建时默认打开）。表单保存走这条，
    /// 改名时不要把列表上关掉的那条悄悄打开；启停由设置页每条上的开关显式传入。
    #[serde(default)]
    pub enabled: Option<bool>,
    /// 留空 = 沿用已存的密钥。编辑名称或地址时不必把密钥重打一遍，
    /// 而界面本来就只有掩码、也重打不出来。
    #[serde(default)]
    pub secret: Option<String>,
    /// 留空 = 沿用已存的 AccessKey ID。只火山方舟用。
    #[serde(default)]
    pub access_key_id: Option<String>,
    /// 可选低余额告警阈值；null 表示关闭低余额告警。
    #[serde(default)]
    pub low_balance_threshold: Option<f64>,
}

/// base URL 输入框下方那行回显：**取数时真正会请求的**那几条地址。
///
/// 地址还不成形时给 `error`、`requests` 空着——边打边回显必然路过「还没打完」
/// 的中间态，那时该给一句提示，而不是把半截地址当成能用的地址念出来。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomQuotaRequestPreviewDto {
    pub requests: Vec<QuotaRequest>,
    pub error: Option<String>,
}

/// 「测试连接」的请求：用表单里**尚未保存**的配置直接打一次。
///
/// 没有 `name` 字段——名称对取数没有任何影响，要求用户先起好名字才能测试
/// 是白挡一道。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestCustomQuotaProvider {
    /// 编辑已存的那条时带上，用来在密钥留空时回落到已存的那把。
    #[serde(default)]
    pub id: Option<String>,
    pub preset: CustomQuotaPreset,
    pub base_url: String,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub access_key_id: Option<String>,
}

/// 测试成功的结果：直接把解析出的额度窗口交回去，界面复用首页那套渲染。
///
/// 只回一句「成功」不足以让用户确认预设类型选对了——读到的数才是。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomQuotaTestDto {
    pub windows: Vec<OfficialQuotaWindow>,
    pub captured_at: String,
}

/// 回显走的就是取数用的 `request_urls`，因此界面上写的和真正请求的不可能漂移。
/// 这是这行回显存在的唯一理由：两份实现哪天只改了一边，回显就开始骗人。
pub fn preview_requests(
    preset: CustomQuotaPreset,
    base_url: &str,
    today: chrono::NaiveDate,
) -> CustomQuotaRequestPreviewDto {
    match super::request_urls(preset, base_url, today) {
        Ok(requests) => CustomQuotaRequestPreviewDto {
            requests,
            error: None,
        },
        Err(error) => CustomQuotaRequestPreviewDto {
            requests: Vec::new(),
            error: Some(error),
        },
    }
}

/// 表单草稿要用哪把密钥。**不写磁盘**：测试连接不是保存，失败了也不该在磁盘上
/// 留下半条记录。
///
/// 填了就用填的。留空只在 **origin 没变** 时回落到已存的那把：编辑名称或同主机
/// 换写法时界面上只有掩码，用户重打不出来。换了 host / origin 则必须重填，
/// 已存密钥不得发往新地址。
pub fn resolve_secret(
    paths: &CustomQuotaPaths,
    request: &TestCustomQuotaProvider,
) -> Result<String, String> {
    if let Some(typed) = typed_secret(&request.secret) {
        return Ok(typed.to_string());
    }
    let stored = request
        .id
        .as_deref()
        .and_then(|id| {
            store::load_credentials(&paths.credentials)
                .secrets
                .remove(id)
        })
        .map(|secret| secret.trim().to_string())
        .filter(|secret| !secret.is_empty())
        // 空密钥不要拿去打网：对方回的 401 会被翻成「密钥无效」，
        // 而事实是这里压根没有密钥，两回事。
        .ok_or_else(|| "请填写密钥".to_string())?;
    let saved_url = request.id.as_deref().and_then(|id| {
        store::load_config(&paths.config)
            .providers
            .into_iter()
            .find(|provider| provider.id == id)
            .map(|provider| provider.base_url)
    });
    match saved_url {
        Some(saved) if super::can_reuse_stored_secret(&saved, &request.base_url) => Ok(stored),
        Some(_) => Err(super::HOST_CHANGED_SECRET.to_string()),
        None => Err("请填写密钥".to_string()),
    }
}

/// 火山方舟第二把钥匙。规则与 `resolve_secret` 相同：填了用填的，留空且 origin 没变才沿用。
pub fn resolve_access_key_id(
    paths: &CustomQuotaPaths,
    request: &TestCustomQuotaProvider,
) -> Result<String, String> {
    if let Some(typed) = typed_secret(&request.access_key_id) {
        return Ok(typed.to_string());
    }
    let stored = request
        .id
        .as_deref()
        .and_then(|id| {
            store::load_credentials(&paths.credentials)
                .access_key_ids
                .remove(id)
        })
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "请填写 AccessKey ID".to_string())?;
    let saved_url = request.id.as_deref().and_then(|id| {
        store::load_config(&paths.config)
            .providers
            .into_iter()
            .find(|provider| provider.id == id)
            .map(|provider| provider.base_url)
    });
    match saved_url {
        Some(saved) if super::can_reuse_stored_secret(&saved, &request.base_url) => Ok(stored),
        Some(_) => Err(super::HOST_CHANGED_SECRET.to_string()),
        None => Err("请填写 AccessKey ID".to_string()),
    }
}

/// 用户这次**打进来的**密钥；留空（或只有空格）表示「沿用已存的那把」。
fn typed_secret(secret: &Option<String>) -> Option<&str> {
    secret
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
}

pub fn presets() -> Vec<CustomQuotaPresetDto> {
    CustomQuotaPreset::ALL
        .into_iter()
        .map(|preset| CustomQuotaPresetDto {
            value: preset.as_str().to_string(),
            label: preset.display_name().to_string(),
            supported: preset.implemented(),
        })
        .collect()
}

pub fn list(paths: &CustomQuotaPaths) -> CustomQuotaPanelDto {
    CustomQuotaPanelDto {
        providers: store::load_providers(paths)
            .into_iter()
            .map(|provider| CustomQuotaProviderDto {
                id: provider.config.id,
                name: provider.config.name,
                preset: provider.config.preset,
                base_url: provider.config.base_url,
                enabled: provider.config.enabled,
                secret_mask: store::mask_secret(provider.secret.as_deref()),
                access_key_id_mask: store::mask_secret(provider.access_key_id.as_deref()),
                low_balance_threshold: provider.config.low_balance_threshold,
            })
            .collect(),
        presets: presets(),
    }
}

/// 保存**不做取数拦截**：断网、中转站临时抽风、或用户在飞机上先把配置填好，
/// 都不该变成「存不进去」。这里只挡填不动的错——名字空着、地址不成形。
///
/// 没实现的预设类型也照存不误，取数时给「暂未支持」的人话错误。
pub fn save(
    paths: &CustomQuotaPaths,
    request: SaveCustomQuotaProvider,
) -> Result<SavedCustomQuotaDto, String> {
    let name = request.name.trim().to_string();
    if name.is_empty() {
        return Err("请填写名称".to_string());
    }
    let base_url = request.base_url.trim().to_string();
    // 归一化只用来校验形状，存的仍是用户打的那串：重新打开表单时
    // 看到的应该是自己填的东西，而不是被应用悄悄改写过的版本。
    super::normalize_base_url(&base_url)?;

    if let Some(threshold) = request.low_balance_threshold {
        if !threshold.is_finite() || threshold < 0.0 {
            return Err("低余额告警阈值不能为负数".to_string());
        }
    }

    let mut config = store::load_config(&paths.config);
    let secret = typed_secret(&request.secret);
    let access_key_id = typed_secret(&request.access_key_id);

    let id = match request
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    {
        Some(id) => {
            let entry = config
                .providers
                .iter_mut()
                .find(|provider| provider.id == id)
                .ok_or_else(|| format!("这条自定义提供商已经不在了：{id}"))?;
            if secret.is_none() && !super::can_reuse_stored_secret(&entry.base_url, &base_url) {
                return Err(super::HOST_CHANGED_SECRET.to_string());
            }
            // 标识不动——额度缓存、退避状态、告警去重记录全部跟着它走，
            // 改名不该让首页那行短暂变空、也不该重复告警。
            entry.name = name;
            entry.preset = request.preset;
            entry.base_url = base_url;
            entry.enabled = request.enabled.unwrap_or(entry.enabled);
            entry.low_balance_threshold = request.low_balance_threshold;
            id.to_string()
        }
        None => {
            if secret.is_none() {
                return Err("请填写密钥".to_string());
            }
            if request.preset.needs_access_key_id() && access_key_id.is_none() {
                return Err("请填写 AccessKey ID".to_string());
            }
            let taken: Vec<String> = config
                .providers
                .iter()
                .map(|provider| provider.id.clone())
                .collect();
            let id = store::new_provider_id(&taken);
            config.providers.push(CustomQuotaProvider {
                id: id.clone(),
                name,
                preset: request.preset,
                base_url,
                enabled: request.enabled.unwrap_or(true),
                low_balance_threshold: request.low_balance_threshold,
            });
            id
        }
    };

    // 配置先落盘、密钥后落盘。反过来的话，配置写失败会在磁盘上留下一把
    // 没有任何配置引用得到的密钥；这个顺序下最坏也只是「配置在、密钥没存上」，
    // 界面会提示重新填一次，是个能自己走出来的状态。
    store::save_config(&paths.config, &config)?;
    let mut credentials = store::load_credentials(&paths.credentials);
    let mut creds_changed = false;
    if let Some(secret) = secret {
        credentials.secrets.insert(id.clone(), secret.to_string());
        creds_changed = true;
    }
    if let Some(access_key_id) = access_key_id {
        credentials
            .access_key_ids
            .insert(id.clone(), access_key_id.to_string());
        creds_changed = true;
    } else if !request.preset.needs_access_key_id()
        && credentials.access_key_ids.remove(&id).is_some()
    {
        creds_changed = true;
    }
    if creds_changed {
        store::save_credentials(&paths.credentials, &credentials)?;
    }
    Ok(SavedCustomQuotaDto {
        saved_id: id,
        panel: list(paths),
    })
}

/// 删除配置与密钥。sqlite 里那条额度缓存留着不管：`load_dto` 只认配置里列出的
/// 标识，删掉之后没有任何地方会再读它。它只在标识被重新摇到时才会重见天日，
/// 而 `new_provider_id` 只避开「当前配置里还在的」标识——概率是二十四位里撞一次，
/// 代价是新条目短暂显示上一条的余额，直到第一次取数覆盖它。
pub fn delete(paths: &CustomQuotaPaths, id: &str) -> Result<CustomQuotaPanelDto, String> {
    let mut config = store::load_config(&paths.config);
    let before = config.providers.len();
    config.providers.retain(|provider| provider.id != id);
    if config.providers.len() == before {
        return Err(format!("这条自定义提供商已经不在了：{id}"));
    }
    store::save_config(&paths.config, &config)?;

    let mut credentials = store::load_credentials(&paths.credentials);
    let removed_secret = credentials.secrets.remove(id).is_some();
    let removed_ak = credentials.access_key_ids.remove(id).is_some();
    if removed_secret || removed_ak {
        store::save_credentials(&paths.credentials, &credentials)?;
    }
    Ok(list(paths))
}
