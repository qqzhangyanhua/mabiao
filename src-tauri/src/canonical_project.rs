use std::fs;
use std::path::{Component, Path, PathBuf};

/// SQL expression for the project dimension. Empty `canonical_project` falls back
/// to the raw path so rows written before the column existed still group.
pub(crate) fn sql_expr(alias: &str) -> String {
    let prefix = if alias.is_empty() {
        String::new()
    } else {
        format!("{alias}.")
    };
    format!("COALESCE(NULLIF({prefix}canonical_project, ''), {prefix}project)")
}

/// Main-repo path for a linked git worktree.
///
/// A linked worktree has a `.git` file (`gitdir:`) whose git dir contains
/// `commondir` pointing at a directory named `.git`. The parent of that
/// directory is the main repo. Plain repos, monorepo subdirectories, and
/// submodules stay as given. Missing trees use only the known hosted shapes:
/// Claude `<repo>/.claude/worktrees/<slug>` maps to `<repo>`; a deleted T3
/// tree under `~/.t3/worktrees/<project>/<slug>` stays raw because the path
/// does not contain the main repo.
pub(crate) fn canonical_project(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return trimmed.to_string();
    }
    let resolved = match classify(path) {
        Live::Main(main) => main,
        Live::NotWorktree => return trimmed.to_string(),
        Live::Absent => return hosted_fallback(path).unwrap_or_else(|| trimmed.to_string()),
    };
    let text = resolved.to_string_lossy();
    if text == trimmed {
        trimmed.to_string()
    } else {
        text.into_owned()
    }
}

enum Live {
    Main(PathBuf),
    NotWorktree,
    Absent,
}

fn classify(path: &Path) -> Live {
    let git = path.join(".git");
    let meta = match fs::metadata(&git) {
        Ok(meta) => meta,
        Err(_) => return Live::Absent,
    };
    if !meta.is_file() {
        return Live::NotWorktree;
    }
    match resolve_linked(&git, path) {
        Some(main) => Live::Main(main),
        None => Live::NotWorktree,
    }
}

fn resolve_linked(git_file: &Path, worktree: &Path) -> Option<PathBuf> {
    let git_dir = read_gitdir(git_file, worktree)?;
    let common = read_commondir(&git_dir)?;
    if common.file_name()? != ".git" || !common.is_dir() {
        return None;
    }
    common.parent().map(Path::to_path_buf)
}

fn read_gitdir(git_file: &Path, worktree: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(git_file).ok()?;
    let line = text.lines().next()?.trim();
    let rest = line.strip_prefix("gitdir:")?.trim();
    if rest.is_empty() {
        return None;
    }
    Some(normalize_joined(worktree, Path::new(rest)))
}

fn read_commondir(git_dir: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(git_dir.join("commondir")).ok()?;
    let rest = text.lines().next()?.trim();
    if rest.is_empty() {
        return None;
    }
    Some(normalize_joined(git_dir, Path::new(rest)))
}

fn normalize_joined(base: &Path, relative_or_absolute: &Path) -> PathBuf {
    let joined = if relative_or_absolute.is_absolute() {
        relative_or_absolute.to_path_buf()
    } else {
        base.join(relative_or_absolute)
    };
    let mut out = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn hosted_fallback(path: &Path) -> Option<String> {
    // T3's project folder is a short name, not the main checkout. Do not guess.
    if is_t3_worktree(path) {
        return None;
    }
    claude_prefix(path).map(|prefix| prefix.to_string_lossy().into_owned())
}

fn is_t3_worktree(path: &Path) -> bool {
    let Some(home) = dirs::home_dir() else {
        return false;
    };
    let components: Vec<_> = path.components().collect();
    let home_components: Vec<_> = home.components().collect();
    if components.len() != home_components.len() + 4 {
        return false;
    }
    if components[..home_components.len()] != home_components[..] {
        return false;
    }
    let rest = &components[home_components.len()..];
    rest[0].as_os_str() == ".t3"
        && rest[1].as_os_str() == "worktrees"
        && !rest[2].as_os_str().is_empty()
        && !rest[3].as_os_str().is_empty()
}

fn claude_prefix(path: &Path) -> Option<PathBuf> {
    let components: Vec<_> = path.components().collect();
    if components.len() < 4 {
        return None;
    }
    let end = components.len();
    if components[end - 3].as_os_str() != ".claude"
        || components[end - 2].as_os_str() != "worktrees"
    {
        return None;
    }
    let slug = components[end - 1].as_os_str();
    if slug.is_empty() || slug == "." || slug == ".." {
        return None;
    }
    let prefix: PathBuf = components[..end - 3].iter().collect();
    if prefix.as_os_str().is_empty() || prefix.parent().is_none() {
        None
    } else {
        Some(prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn write_linked(
        root: &Path,
        main_rel: &str,
        worktree_rel: &str,
        gitdir_text: &str,
    ) -> (PathBuf, PathBuf) {
        let main = root.join(main_rel);
        let worktree = root.join(worktree_rel);
        let git_dir = main.join(".git/worktrees/slug");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("commondir"), "../..\n").unwrap();
        fs::create_dir_all(&worktree).unwrap();
        fs::write(worktree.join(".git"), gitdir_text).unwrap();
        (main, worktree)
    }

    #[test]
    fn linked_worktree_resolves_to_main_repo() {
        let root = tempfile::tempdir().unwrap();
        let main = root.path().join("main");
        let git_dir = main.join(".git/worktrees/slug");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("commondir"), "../..\n").unwrap();
        let worktree = root.path().join("wt");
        fs::create_dir_all(&worktree).unwrap();
        let gitdir = git_dir.to_string_lossy();
        fs::write(worktree.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();

        assert_eq!(
            canonical_project(&worktree.to_string_lossy()),
            main.to_string_lossy()
        );
    }

    #[test]
    fn relative_gitdir_resolves_to_main_repo() {
        let root = tempfile::tempdir().unwrap();
        let (main, worktree) = write_linked(
            root.path(),
            "main",
            "wt",
            "gitdir: ../main/.git/worktrees/slug\n",
        );
        assert_eq!(
            canonical_project(&worktree.to_string_lossy()),
            main.to_string_lossy()
        );
    }

    #[test]
    fn plain_git_directory_stays_put() {
        let root = tempfile::tempdir().unwrap();
        let repo = root.path().join("plain");
        fs::create_dir_all(repo.join(".git")).unwrap();
        let raw = repo.to_string_lossy().into_owned();
        assert_eq!(canonical_project(&raw), raw);
    }

    #[test]
    fn monorepo_subdirectory_stays_put() {
        let root = tempfile::tempdir().unwrap();
        let sub = root.path().join("mono/packages/app");
        fs::create_dir_all(&sub).unwrap();
        let raw = sub.to_string_lossy().into_owned();
        assert_eq!(canonical_project(&raw), raw);
    }

    #[test]
    fn submodule_gitdir_without_commondir_stays_put() {
        let root = tempfile::tempdir().unwrap();
        let sub = root.path().join("repo/vendor/lib");
        let modules = root.path().join("repo/.git/modules/lib");
        fs::create_dir_all(&sub).unwrap();
        fs::create_dir_all(&modules).unwrap();
        let gitdir = modules.to_string_lossy();
        fs::write(sub.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
        let raw = sub.to_string_lossy().into_owned();
        assert_eq!(canonical_project(&raw), raw);
    }

    #[test]
    fn commondir_not_named_git_stays_put() {
        let root = tempfile::tempdir().unwrap();
        let sub = root.path().join("repo/vendor/lib");
        let git_dir = root.path().join("repo/.git/modules/lib");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("commondir"), ".\n").unwrap();
        fs::create_dir_all(&sub).unwrap();
        let gitdir = git_dir.to_string_lossy();
        fs::write(sub.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
        let raw = sub.to_string_lossy().into_owned();
        assert_eq!(canonical_project(&raw), raw);
    }

    #[test]
    fn deleted_claude_worktree_uses_repo_prefix() {
        let raw = "/mabiao-no-such-500/app/.claude/worktrees/feature-a";
        assert!(!Path::new(raw).exists());
        assert_eq!(canonical_project(raw), "/mabiao-no-such-500/app");
    }

    #[test]
    fn claude_shaped_path_with_real_git_directory_stays_put() {
        let root = tempfile::tempdir().unwrap();
        let worktree = root.path().join("app/.claude/worktrees/feature-a");
        fs::create_dir_all(worktree.join(".git")).unwrap();
        let raw = worktree.to_string_lossy().into_owned();
        assert_eq!(canonical_project(&raw), raw);
    }

    #[test]
    fn path_inside_a_claude_worktree_stays_put() {
        let raw = "/mabiao-no-such-500/app/.claude/worktrees/feature-a/src";
        assert!(!Path::new(raw).exists());
        assert_eq!(canonical_project(raw), raw);
    }

    #[test]
    fn deleted_t3_worktree_stays_raw() {
        let home = dirs::home_dir().expect("home");
        let raw = home.join(".t3/worktrees/mabiao-unlikely-500/no-such-slug");
        assert!(!raw.exists());
        let text = raw.to_string_lossy().into_owned();
        assert_eq!(canonical_project(&text), text);
    }

    #[test]
    fn unknown_missing_path_stays_raw() {
        let raw = "/mabiao-no-such-500/not-a-worktree";
        assert!(!Path::new(raw).exists());
        assert_eq!(canonical_project(raw), raw);
    }

    #[test]
    fn relative_path_stays_raw_without_touching_the_filesystem() {
        assert_eq!(canonical_project("../repo/app"), "../repo/app");
        assert_eq!(canonical_project("   "), "");
    }

    #[cfg(unix)]
    #[test]
    fn does_not_canonicalize_symlinks() {
        let root = tempfile::tempdir().unwrap();
        let main = root.path().join("main");
        let real_wt = root.path().join("real-wt");
        let git_dir = main.join(".git/worktrees/slug");
        fs::create_dir_all(&git_dir).unwrap();
        fs::write(git_dir.join("commondir"), "../..\n").unwrap();
        fs::create_dir_all(&real_wt).unwrap();
        let gitdir = git_dir.to_string_lossy();
        fs::write(real_wt.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
        let link = root.path().join("link-wt");
        std::os::unix::fs::symlink(&real_wt, &link).unwrap();

        let linked = canonical_project(&link.to_string_lossy());
        assert_eq!(linked, main.to_string_lossy());
        assert_ne!(linked, real_wt.to_string_lossy());
    }
}
