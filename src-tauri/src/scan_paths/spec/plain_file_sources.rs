use super::{DefaultRoot, DefaultRoots, DisplayRule, DynamicExpansion, Source, SourcePathSpec};

pub(super) const CLINE_IDE: SourcePathSpec = SourcePathSpec {
    source: Source::ClineIde,
    path_env: "CLINE_IDE_TASKS_DIR",
    defaults: DefaultRoots::VsCodeExtensionTasks {
        extension_id: "saoudrizwan.claude-dev",
    },
    leaves: &[],
    dynamic: DynamicExpansion::None,
    display: DisplayRule::SameAsUsage,
};

pub(super) const CONTINUE_DEV: SourcePathSpec = SourcePathSpec {
    source: Source::ContinueDev,
    path_env: "CONTINUE_GLOBAL_DIR",
    defaults: DefaultRoots::Static(&[DefaultRoot::simple(".continue")]),
    leaves: &["sessions", "dev_data"],
    dynamic: DynamicExpansion::None,
    display: DisplayRule::SameAsUsage,
};

pub(super) const COPILOT_CHAT: SourcePathSpec = SourcePathSpec {
    source: Source::CopilotChat,
    path_env: "COPILOT_CHAT_USER_DIR",
    defaults: DefaultRoots::Static(&[
        DefaultRoot::simple(".config/Code/User"),
        DefaultRoot::simple(".config/Code - Insiders/User"),
        DefaultRoot::simple("Library/Application Support/Code/User"),
        DefaultRoot::simple("Library/Application Support/Code - Insiders/User"),
        DefaultRoot::simple("AppData/Roaming/Code/User"),
        DefaultRoot::simple("AppData/Roaming/Code - Insiders/User"),
        DefaultRoot::simple(".vscode-server/data/User"),
        DefaultRoot::simple(".vscode-insiders-server/data/User"),
    ]),
    leaves: &["workspaceStorage", "globalStorage/emptyWindowChatSessions"],
    dynamic: DynamicExpansion::None,
    display: DisplayRule::SameAsUsage,
};

pub(super) const KIRO: SourcePathSpec = SourcePathSpec {
    source: Source::Kiro,
    path_env: "KIRO_SESSIONS_DIR",
    defaults: DefaultRoots::Static(&[
        DefaultRoot::simple(".kiro/sessions"),
        DefaultRoot::simple(".config/Kiro/User/globalStorage/kiro.kiroagent/workspace-sessions"),
        DefaultRoot::simple(
            "Library/Application Support/Kiro/User/globalStorage/kiro.kiroagent/workspace-sessions",
        ),
        DefaultRoot::simple(
            "AppData/Roaming/Kiro/User/globalStorage/kiro.kiroagent/workspace-sessions",
        ),
        DefaultRoot::simple(
            ".kiro-server/data/User/globalStorage/kiro.kiroagent/workspace-sessions",
        ),
    ]),
    leaves: &[],
    dynamic: DynamicExpansion::None,
    display: DisplayRule::SameAsUsage,
};
