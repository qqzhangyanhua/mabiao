use std::collections::BTreeMap;

const TAKES_VALUE: &[&str] = &[
    "from", "to", "provider", "source", "session", "query", "format", "limit",
];

pub(crate) struct Args {
    pub rest: Vec<String>,
    pub opts: BTreeMap<String, Vec<String>>,
}

pub(crate) fn parse(raw: &[String]) -> Result<Args, String> {
    let mut rest = Vec::new();
    let mut opts: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut index = 0;
    while index < raw.len() {
        let arg = &raw[index];
        if arg == "--" {
            rest.extend(raw[index + 1..].iter().cloned());
            break;
        }
        if arg == "-h" || arg == "--help" {
            opts.entry("help".to_string()).or_default();
            index += 1;
            continue;
        }
        if let Some(name) = arg.strip_prefix("--") {
            let (name, inline) = split_flag(name);
            if name.is_empty() {
                return Err(format!("未知参数：{arg}"));
            }
            if TAKES_VALUE.contains(&name) {
                let value = match inline {
                    Some(value) => value,
                    None => {
                        let next = raw.get(index + 1);
                        if next.is_none_or(|value| value.starts_with('-')) {
                            return Err(format!("参数 --{name} 缺少取值"));
                        }
                        index += 1;
                        next.unwrap().clone()
                    }
                };
                opts.entry(name.to_string()).or_default().push(value);
            } else if inline.is_some() {
                return Err(format!("未知参数：{arg}"));
            } else {
                opts.entry(name.to_string()).or_default();
            }
            index += 1;
            continue;
        }
        if arg.starts_with('-') {
            return Err(format!("未知参数：{arg}"));
        }
        rest.push(arg.clone());
        index += 1;
    }
    Ok(Args { rest, opts })
}

fn split_flag(name: &str) -> (&str, Option<String>) {
    match name.split_once('=') {
        Some((name, value)) => (name, Some(value.to_string())),
        None => (name, None),
    }
}

pub(crate) fn reject_unknown(args: &Args, allowed: &[&str]) -> Result<(), String> {
    if let Some(name) = args
        .opts
        .keys()
        .find(|name| !allowed.contains(&name.as_str()))
    {
        return Err(format!("未知参数：--{name}"));
    }
    Ok(())
}

pub(crate) fn reject_rest(args: &Args) -> Result<(), String> {
    if let Some(extra) = args.rest.first() {
        return Err(format!("多余参数：{extra}"));
    }
    Ok(())
}

pub(crate) fn has(args: &Args, name: &str) -> bool {
    args.opts.contains_key(name)
}

pub(crate) fn many<'a>(args: &'a Args, name: &str) -> &'a [String] {
    args.opts.get(name).map(Vec::as_slice).unwrap_or(&[])
}

pub(crate) fn one<'a>(args: &'a Args, name: &str) -> Result<Option<&'a str>, String> {
    match many(args, name) {
        [] => Ok(None),
        [value] => Ok(Some(value)),
        _ => Err(format!("参数 --{name} 只能写一次")),
    }
}

pub(crate) fn limit(args: &Args, default: u32, max: u32) -> Result<u32, String> {
    let Some(raw) = one(args, "limit")? else {
        return Ok(default);
    };
    let parsed: u32 = raw
        .parse()
        .map_err(|_| format!("--limit 不是正整数：{raw}"))?;
    if parsed == 0 || parsed > max {
        return Err(format!("--limit 需在 1 到 {max} 之间"));
    }
    Ok(parsed)
}
