use std::path::Path;

use super::regular_source_revision;

/// 压缩边界的识别变了。只改这一家的修订号，不递增 `CONVERSATION_ADAPTER_VERSION`。
fn with_compact_revision(path: &Path) -> Result<String, String> {
    Ok(format!("{}:compact-v1", regular_source_revision(path)?))
}

pub(super) fn claude_source_revision(path: &Path) -> Result<String, String> {
    with_compact_revision(path)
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
