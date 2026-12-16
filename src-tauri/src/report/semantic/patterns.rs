//! 中文软件工程短语、中文停用词/虚字、双语 AI 口头禅与编程语言识别模式表。

/// 中文软件工程常见 2–4 字高频词表（优先保留并抑制碎片切分）。
pub(crate) const CJK_TECH_PHRASES: &[&str] = &[
    "单元测试",
    "集成测试",
    "代码审查",
    "边界条件",
    "环境变量",
    "工作时间线",
    "性能排查",
    "内存泄漏",
    "缓存命中",
    "数据迁移",
    "权限校验",
    "隐私打码",
    "分层抽样",
    "对话记录",
    "工作纪要",
    "官方额度",
    "消耗记录",
    "卡片墙",
    "故事流",
    "浓缩长图",
    "生物钟",
    "热力图",
    "口头禅",
    "高频词",
    "单测",
    "测试",
    "重构",
    "排查",
    "排障",
    "报错",
    "接口",
    "组件",
    "样式",
    "性能",
    "缓存",
    "并发",
    "异步",
    "数据库",
    "迁移",
    "部署",
    "打包",
    "构建",
    "发布",
    "权限",
    "脱敏",
    "备份",
    "恢复",
    "索引",
    "搜索",
    "分页",
    "排序",
    "过滤",
    "配置",
    "日志",
    "监控",
    "告警",
    "弹窗",
    "侧栏",
    "路由",
    "状态",
    "上下文",
    "提示词",
    "工作流",
    "流水线",
    "依赖",
    "版本",
    "分支",
    "合并",
    "冲突",
    "回滚",
    "回退",
    "优化",
    "修复",
    "兼容",
    "适配",
    "解析",
    "渲染",
    "导出",
    "截图",
    "画布",
    "动画",
    "布局",
    "双语",
    "国际化",
    "快捷键",
    "剪贴板",
    "托盘",
    "启动",
    "内存",
    "泄漏",
    "死锁",
    "超时",
    "重试",
    "限流",
    "鉴权",
    "加密",
    "签名",
    "代理",
    "网关",
    "容器",
    "镜像",
    "集群",
    "队列",
    "消息",
    "事件",
    "回调",
    "钩子",
    "插件",
    "脚本",
    "命令行",
    "终端",
    "目录",
    "路径",
    "正则",
    "编译",
    "类型",
    "泛型",
    "宏",
    "模块",
    "边界",
    "架构",
    "设计",
    "方案",
    "需求",
    "规格",
    "文档",
    "注释",
    "基准",
    "覆盖率",
    "回归",
    "冒烟",
    "海报",
    "皮肤",
    "隐私",
    "打码",
    "抽样",
    "聚类",
    "词频",
    "语义",
    "模型",
    "推理",
    "额度",
    "计价",
    "账单",
    "会话",
    "摘要",
    "主题",
    "图表",
    "表单",
    "加载",
    "空态",
    "异常",
    "崩溃",
    "延迟",
    "吞吐",
    "网络",
    "请求",
    "响应",
    "协议",
    "序列化",
    "校验",
    "断言",
    "夹具",
    "沙箱",
    "隔离",
    "白名单",
    "安全",
    "审计",
    "密钥",
    "令牌",
    "凭证",
    "登录",
    "账号",
    "团队",
    "项目",
    "仓库",
    "提交",
    "推送",
    "聚合",
    "分位数",
    "趋势",
    "占比",
    "排行",
    "画像",
    "人格",
    "增量",
    "全量",
    "幂等",
    "原子",
    "事务",
    "死循环",
    "倒排",
    "分词",
    "去重",
    "压缩",
    "快照",
    "历史",
    "看板",
    "指标",
];

pub(crate) fn is_cjk_stopword(phrase: &str) -> bool {
    CJK_STOPWORDS.contains(&phrase)
}

const CJK_STOPWORDS: &[&str] = &[
    "一个",
    "一下",
    "一些",
    "一样",
    "一直",
    "一起",
    "已经",
    "以后",
    "以前",
    "以及",
    "因为",
    "因此",
    "应该",
    "可以",
    "可能",
    "不是",
    "没有",
    "不要",
    "不能",
    "不会",
    "不用",
    "需要",
    "现在",
    "目前",
    "如果",
    "但是",
    "所以",
    "然后",
    "或者",
    "并且",
    "而且",
    "不过",
    "虽然",
    "还是",
    "就是",
    "只是",
    "也是",
    "都是",
    "这个",
    "那个",
    "这些",
    "那些",
    "这里",
    "那里",
    "这样",
    "那样",
    "怎么",
    "什么",
    "为什么",
    "怎么回事",
    "哪里",
    "多少",
    "时候",
    "地方",
    "东西",
    "情况",
    "问题",
    "方面",
    "部分",
    "内容",
    "结果",
    "原因",
    "方法",
    "方式",
    "通过",
    "使用",
    "进行",
    "处理",
    "实现",
    "支持",
    "看看",
    "帮我",
    "请问",
    "麻烦",
    "直接",
    "觉得",
    "感觉",
    "好像",
    "大概",
    "是不是",
    "能不能",
    "有没有",
    "一下吧",
    "看一下",
    "帮我看",
    "看下",
    "改一下",
    "写一个",
    "加一个",
    "做一个",
    "里面",
    "上面",
    "下面",
    "前面",
    "后面",
    "之间",
    "之后",
    "之前",
    "同时",
    "另外",
    "其他",
    "其它",
    "所有",
    "全部",
    "自己",
    "我们",
    "你们",
    "他们",
    "今天",
    "昨天",
    "明天",
    "刚刚",
    "刚才",
    "先看",
    "再看",
];

pub(crate) fn is_cjk_edge_stopchar(ch: char) -> bool {
    matches!(
        ch,
        '的' | '了'
            | '着'
            | '过'
            | '吗'
            | '呢'
            | '吧'
            | '啊'
            | '呀'
            | '哈'
            | '哦'
            | '嗯'
            | '是'
            | '在'
            | '把'
            | '被'
            | '给'
            | '让'
            | '和'
            | '与'
            | '或'
            | '也'
            | '都'
            | '就'
            | '还'
            | '再'
            | '又'
            | '很'
            | '太'
            | '最'
            | '更'
            | '不'
            | '没'
            | '我'
            | '你'
            | '他'
            | '她'
            | '它'
            | '这'
            | '那'
            | '个'
            | '些'
            | '里'
            | '中'
            | '上'
            | '下'
            | '一'
            | '要'
            | '会'
            | '能'
            | '想'
            | '看'
            | '帮'
            | '请'
            | '先'
            | '才'
            | '只'
            | '但'
            | '而'
            | '并'
            | '且'
            | '所'
            | '以'
            | '因'
            | '为'
            | '如'
            | '果'
            | '虽'
            | '然'
            | '之'
            | '其'
            | '该'
            | '此'
            | '每'
            | '各'
            | '某'
            | '谁'
            | '啥'
            | '咋'
            | '嘛'
            | '啦'
            | '呗'
    )
}

pub(crate) struct CatchphraseSpec {
    pub(crate) id: &'static str,
    pub(crate) display: &'static str,
    pub(crate) needles: &'static [&'static str],
}

/// 中英双语 AI 口头禅模式表。
pub(crate) const CATCHPHRASE_SPECS: &[CatchphraseSpec] = &[
    CatchphraseSpec {
        id: "zh_help_look",
        display: "帮我看看",
        needles: &["帮我看看", "帮我看下", "帮我看一下"],
    },
    CatchphraseSpec {
        id: "zh_help_check",
        display: "帮我检查",
        needles: &["帮我检查", "帮忙检查", "检查一下"],
    },
    CatchphraseSpec {
        id: "zh_dont_edit_yet",
        display: "先别改",
        needles: &["先别改", "先不要改", "先别动代码", "先不要动手"],
    },
    CatchphraseSpec {
        id: "zh_plan_first",
        display: "先给方案",
        needles: &["先给方案", "先出方案", "先给个方案", "先说说思路"],
    },
    CatchphraseSpec {
        id: "zh_run_tests",
        display: "跑一下测试",
        needles: &["跑一下测试", "跑下测试", "运行测试", "跑一遍测试"],
    },
    CatchphraseSpec {
        id: "zh_add_tests",
        display: "补一下单测",
        needles: &["补一下单测", "补单测", "补一下测试", "加上单测"],
    },
    CatchphraseSpec {
        id: "zh_minimal_change",
        display: "最小改动",
        needles: &["最小改动", "尽量少改", "最小范围"],
    },
    CatchphraseSpec {
        id: "zh_step_by_step",
        display: "一步一步来",
        needles: &["一步一步", "分步骤", "逐个来"],
    },
    CatchphraseSpec {
        id: "zh_refactor",
        display: "重构一下",
        needles: &["重构一下", "重构下", "整理一下代码"],
    },
    CatchphraseSpec {
        id: "zh_optimize",
        display: "优化一下",
        needles: &["优化一下", "优化下"],
    },
    CatchphraseSpec {
        id: "zh_debug",
        display: "排查一下",
        needles: &["排查一下", "排查下", "查一下原因"],
    },
    CatchphraseSpec {
        id: "zh_why",
        display: "为什么会",
        needles: &["为什么会", "为啥会", "怎么回事"],
    },
    CatchphraseSpec {
        id: "zh_by_the_way",
        display: "顺便",
        needles: &["顺便帮我", "顺便把", "顺便也", "顺便看看"],
    },
    CatchphraseSpec {
        id: "zh_dont_forget",
        display: "别忘了",
        needles: &["别忘了", "不要忘了", "记得把", "注意兼容"],
    },
    CatchphraseSpec {
        id: "zh_simpler_way",
        display: "有没有更简单的",
        needles: &["有没有更简单", "更简单的做法", "更简洁的写法"],
    },
    CatchphraseSpec {
        id: "zh_direct_edit",
        display: "直接改吧",
        needles: &["直接改吧", "直接修改", "直接动手", "按这个方案"],
    },
    CatchphraseSpec {
        id: "zh_confirm_again",
        display: "确认一下",
        needles: &["确认一下", "确认下", "再确认一下", "核对一下"],
    },
    CatchphraseSpec {
        id: "zh_look_first",
        display: "先看看",
        needles: &["先看看", "先看下", "先看一下"],
    },
    CatchphraseSpec {
        id: "zh_keep_unchanged",
        display: "不要动",
        needles: &["不要动", "别动", "保持不变", "先不动"],
    },
    CatchphraseSpec {
        id: "en_plan_first",
        display: "plan first",
        needles: &[
            "plan first",
            "start with a plan",
            "don't edit yet",
            "do not edit yet",
        ],
    },
    CatchphraseSpec {
        id: "en_make_sure",
        display: "make sure",
        needles: &["make sure"],
    },
    CatchphraseSpec {
        id: "en_step_by_step",
        display: "step by step",
        needles: &["step by step"],
    },
    CatchphraseSpec {
        id: "en_double_check",
        display: "double check",
        needles: &["double check", "double-check"],
    },
    CatchphraseSpec {
        id: "en_can_you",
        display: "can you",
        needles: &["can you ", "could you "],
    },
    CatchphraseSpec {
        id: "en_lets",
        display: "let's",
        needles: &["let's ", "lets "],
    },
    CatchphraseSpec {
        id: "en_why_does",
        display: "why does",
        needles: &["why does ", "why is "],
    },
    CatchphraseSpec {
        id: "en_clean_up",
        display: "clean up",
        needles: &["clean up", "cleanup"],
    },
    CatchphraseSpec {
        id: "en_minimal_change",
        display: "minimal change",
        needles: &["minimal change", "keep it minimal", "keep it simple"],
    },
    CatchphraseSpec {
        id: "en_run_tests",
        display: "run tests",
        needles: &["run tests", "run the tests", "add tests"],
    },
    CatchphraseSpec {
        id: "en_dont_break",
        display: "don't break",
        needles: &["don't break", "do not break"],
    },
];

pub(crate) struct LanguageSpec {
    pub(crate) name: &'static str,
    pub(crate) tokens: &'static [&'static str],
    pub(crate) extensions: &'static [&'static str],
}

/// 编程语言提及识别表。
pub(crate) const LANGUAGE_SPECS: &[LanguageSpec] = &[
    LanguageSpec {
        name: "Rust",
        tokens: &["rust", "cargo", "clippy", "rustc", "rusqlite"],
        extensions: &[".rs"],
    },
    LanguageSpec {
        name: "TypeScript",
        tokens: &["typescript", "tsx", "vitest", "tsc"],
        extensions: &[".ts", ".tsx"],
    },
    LanguageSpec {
        name: "JavaScript",
        tokens: &["javascript", "nodejs", "node.js", "jsx"],
        extensions: &[".js", ".jsx", ".mjs", ".cjs"],
    },
    LanguageSpec {
        name: "Python",
        tokens: &["python", "pytest", "fastapi", "django", "flask", "pytorch"],
        extensions: &[".py"],
    },
    LanguageSpec {
        name: "Go",
        tokens: &["golang"],
        extensions: &[".go"],
    },
    LanguageSpec {
        name: "SQL",
        tokens: &["sql", "sqlite", "postgres", "postgresql", "mysql", "sqlx"],
        extensions: &[".sql"],
    },
    LanguageSpec {
        name: "CSS",
        tokens: &["css", "scss", "tailwind"],
        extensions: &[".css", ".scss"],
    },
    LanguageSpec {
        name: "HTML",
        tokens: &["html"],
        extensions: &[".html"],
    },
    LanguageSpec {
        name: "Swift",
        tokens: &["swift", "swiftui"],
        extensions: &[".swift"],
    },
    LanguageSpec {
        name: "Kotlin",
        tokens: &["kotlin"],
        extensions: &[".kt", ".kts"],
    },
    LanguageSpec {
        name: "Java",
        tokens: &["java", "spring", "junit"],
        extensions: &[".java"],
    },
    LanguageSpec {
        name: "C++",
        tokens: &["c++", "cpp"],
        extensions: &[".cpp", ".hpp", ".cc"],
    },
    LanguageSpec {
        name: "C#",
        tokens: &["c#", "csharp", "dotnet"],
        extensions: &[".cs"],
    },
    LanguageSpec {
        name: "Shell",
        tokens: &["bash", "zsh", "shell"],
        extensions: &[".sh", ".zsh"],
    },
    LanguageSpec {
        name: "Ruby",
        tokens: &["ruby", "rails"],
        extensions: &[".rb"],
    },
    LanguageSpec {
        name: "PHP",
        tokens: &["php", "laravel"],
        extensions: &[".php"],
    },
    LanguageSpec {
        name: "Dart",
        tokens: &["dart", "flutter"],
        extensions: &[".dart"],
    },
    LanguageSpec {
        name: "Zig",
        tokens: &["zig"],
        extensions: &[".zig"],
    },
    LanguageSpec {
        name: "Lua",
        tokens: &["lua"],
        extensions: &[".lua"],
    },
];
