use std::path::Path;

use super::regular_source_revision;

/// 压缩边界的识别变了。只改这一家的修订号，不递增 `CONVERSATION_ADAPTER_VERSION`。
fn with_compact_revision(path: &Path) -> Result<String, String> {
    Ok(format!("{}:compact-v1", regular_source_revision(path)?))
}

/// 会话族谱（消息链 UUID）与非人类提示标注是后加的：老索引缺链、缺标注，换修订号让它重读。
pub(super) fn claude_source_revision(path: &Path) -> Result<String, String> {
    Ok(format!("{}:lineage-v1", with_compact_revision(path)?))
}

pub(super) fn codex_source_revision(path: &Path) -> Result<String, String> {
    with_compact_revision(path)
}

#[cfg(test)]
pub(crate) fn source_revision_for(
    source: crate::domain::Source,
    path: &Path,
) -> Result<String, String> {
    (super::conversation_adapter(source)?.revision)(path)
}
