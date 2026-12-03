//! 图形界面启动参数。子命令不走这里，避免单实例把只读 CLI 吞掉。

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuiOpen {
    Main,
    Today,
    Conversation,
}

pub fn parse_gui_open(args: &[String]) -> Result<Option<GuiOpen>, String> {
    if args.is_empty() {
        return Ok(None);
    }
    if args.first().map(String::as_str) != Some("--open") {
        return Err(format!("未知参数：{}", args[0]));
    }
    let Some(target) = args.get(1) else {
        return Err("参数 --open 缺少取值".into());
    };
    if args.len() > 2 {
        return Err(format!("多余参数：{}", args[2]));
    }
    let open = match target.as_str() {
        "main" => GuiOpen::Main,
        "today" => GuiOpen::Today,
        "conversation" => GuiOpen::Conversation,
        other => return Err(format!("未知打开目标：{other}")),
    };
    Ok(Some(open))
}

/// 单实例插件转发的参数可能带可执行文件路径。认不出来就当普通唤醒，不报错。
pub fn forwarded_open(args: &[String]) -> Option<GuiOpen> {
    let args = strip_executable(args);
    parse_gui_open(args).ok().flatten()
}

fn strip_executable(args: &[String]) -> &[String] {
    match args.first() {
        Some(first) if !first.starts_with('-') => &args[1..],
        _ => args,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_args_launch_the_gui_without_a_page() {
        assert_eq!(parse_gui_open(&[]).unwrap(), None);
    }

    #[test]
    fn open_targets_are_fixed() {
        let today = vec!["--open".into(), "today".into()];
        assert_eq!(parse_gui_open(&today).unwrap(), Some(GuiOpen::Today));
        let missing = vec!["--open".into()];
        assert!(parse_gui_open(&missing).unwrap_err().contains("--open"));
        let extra = vec!["--open".into(), "main".into(), "nope".into()];
        assert!(parse_gui_open(&extra).unwrap_err().contains("多余参数"));
        let unknown = vec!["--open".into(), "nope".into()];
        assert!(parse_gui_open(&unknown)
            .unwrap_err()
            .contains("未知打开目标"));
    }

    #[test]
    fn forwarded_args_drop_the_executable_and_ignore_junk() {
        let args = vec![
            "/usr/bin/mabiao".into(),
            "--open".into(),
            "conversation".into(),
        ];
        assert_eq!(forwarded_open(&args), Some(GuiOpen::Conversation));
        assert_eq!(forwarded_open(&["/usr/bin/mabiao".into()]), None);
        assert_eq!(
            forwarded_open(&["/usr/bin/mabiao".into(), "stats".into()]),
            None
        );
    }
}
