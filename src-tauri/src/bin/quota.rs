//! 一次性读官方额度，输出稳定 JSON，给 agent / 脚本用。
//!
//!   mabiao-quota            # 读缓存，不联网
//!   mabiao-quota --refresh  # 先取一次再输出（受退避约束）
//!
//! 默认只读缓存：额度接口大多限流很紧，脚本轮询理应打我们已经缓存的结果，
//! 而不是每次都去打上游。要新鲜数据才显式 `--refresh`。
//!
//! 读的是应用同一个 sqlite（WAL，只读连接不阻塞正在写的应用）。应用没跑过、
//! 库还不存在时输出空结果而不是报错——脚本不该因为「还没用过」而挂掉。

use mabiao_lib::cli::{quota_compat, CompatExit, Env};

fn main() {
    let env = Env::live();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match quota_compat(&args, &env) {
        CompatExit::Stdout(text) => print!("{text}"),
        CompatExit::Stderr { code, text } => {
            eprintln!("{text}");
            std::process::exit(code);
        }
    }
}
