use clap::{Parser, ValueEnum};
use serde::{Deserialize, Serialize};
use windows::{
    core::Result,
    Win32::{
        Foundation::POINT,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
        },
        UI::{
            Accessibility::{
                CUIAutomation, IUIAutomation, IUIAutomationElement, IUIAutomationTreeWalker,
                UIA_CONTROLTYPE_ID,
            },
            WindowsAndMessaging::GetCursorPos,
        },
    },
};

// ─────────────────────────────────────────────
// CLI 定义
// ─────────────────────────────────────────────

/// Windows UI Automation 元素选择器 - 获取屏幕坐标处的 UI 元素及其祖先链
///
/// ## 主要功能
///
/// element-picker 是一个用于 Windows UI 自动化测试的工具，可以：
/// 1. 获取屏幕上指定位置的 UI 元素及其完整的祖先链结构
/// 2. 输出 JSON/CSV/文本格式的结构化数据，便于大模型分析 UI 结构
/// 3. 智能生成 XPath 表达式，用于自动化脚本中的元素定位
/// 4. 通过 XPath 查询元素的位置、尺寸等属性
///
/// ## 使用模式
///
/// ### 模式 1: 通过坐标获取元素（--x/--y 或 --cursor）
/// 获取屏幕指定位置或鼠标当前位置的 UI 元素信息。
///
///   # 指定坐标
///   element-picker --x 500 --y 400
///
///   # 使用鼠标当前位置（延迟 3 秒方便移动鼠标）
///   element-picker --cursor --delay 3
///
///   # 输出为 CSV 格式
///   element-picker --x 500 --y 400 --format csv
///
///   # 只输出目标元素，不包含祖先链
///   element-picker --x 500 --y 400 --target-only
///
/// ### 模式 2: 智能 XPath 生成（--smart-xpath / -s）
/// 自动生成多个候选 XPath 表达式，按评分排序，包含祖先前缀限定以提高搜索效率。
///
///   element-picker --x 500 --y 400 --smart-xpath
///   element-picker --cursor -s          # 简写形式
///
/// ### 模式 3: XPath 查询（--xpath）
/// 使用 XPath 表达式查询元素的位置和属性。
///
///   # 通过 Name 属性查询
///   element-picker --xpath "//Button[@Name='确定']"
///
///   # 通过 Placeholder 属性查询输入框
///   element-picker --xpath "//Edit[@Placeholder='请输入用户名']"
///
///   # 带祖先窗口限定的查询（更高效）
///   element-picker --xpath "//Window[@Name='微信']//Button[@Name='搜一搜']"
///
/// ## 输出格式说明
///
/// - **json** (默认): 结构化 JSON，适合程序解析和大模型处理
/// - **csv**: 表格格式，适合 Excel 查看
/// - **text**: 人类可读的树形结构
/// - **selector**: 直接输出可用的 selector 路径建议
///
/// ## XPath 支持的属性
///
/// - @Name - 元素显示名称
/// - @AutomationId - 自动化 ID（最稳定）
/// - @ClassName - 窗口类名
/// - @Placeholder / @PlaceholderText - 占位符文本（输入框提示文字）
///
/// ## XPath 支持的操作符
///
/// - = 等于:    //Button[@Name='确定']
/// - != 不等于: //Button[@Name!='取消']
/// - contains() 包含: //Button[contains(@Name, '确')]
/// - starts-with() 开头匹配: //Edit[starts-with(@Placeholder, '请输入')]
///
/// ## 返回值
///
/// - 成功: 输出元素信息到 stdout，退出码 0
/// - 失败: 输出错误信息到 stderr，退出码 1
#[derive(Parser, Debug)]
#[command(
    name = "element-picker",
    version = "0.2.0",
    author,
    about = "Windows UI 元素选择器 - 获取屏幕坐标处的 UI 元素及其祖先链，支持智能 XPath 生成和查询",
    long_about = None,
    after_help = "更多文档请查阅: XPATH_GUIDE.md",
)]
struct Cli {
    /// 屏幕 X 坐标（像素，相对于屏幕左上角）
    ///
    /// 与 --y 一起使用来指定屏幕上的精确位置。
    /// 与 --cursor 互斥。
    #[arg(long, short = 'x', conflicts_with = "cursor")]
    x: Option<i32>,

    /// 屏幕 Y 坐标（像素，相对于屏幕左上角）
    ///
    /// 与 --x 一起使用来指定屏幕上的精确位置。
    /// 与 --cursor 互斥。
    #[arg(long, short = 'y', conflicts_with = "cursor")]
    y: Option<i32>,

    /// 使用当前鼠标光标位置（替代 --x/--y）
    ///
    /// 启用后，工具将获取鼠标当前所在位置的 UI 元素。
    /// 建议配合 --delay 使用，以便有足够时间将鼠标移动到目标位置。
    ///
    /// 示例:
    ///   element-picker --cursor --delay 3    # 等待 3 秒后获取鼠标位置的元素
    #[arg(long, short = 'c', conflicts_with_all = ["x", "y"])]
    cursor: bool,

    /// 使用 --cursor 时的延迟秒数
    ///
    /// 在获取鼠标位置之前等待指定的秒数，方便用户将鼠标移动到目标元素上。
    /// 默认值为 0（不等待）。
    ///
    /// 示例:
    ///   element-picker --cursor --delay 3    # 等待 3 秒
    ///   element-picker -c -d 5               # 等待 5 秒（简写）
    #[arg(long, short = 'd', default_value = "0", value_name = "SECONDS")]
    delay: u64,

    /// 输出格式
    ///
    /// 可选值:
    ///   - json:     结构化 JSON 格式（默认），适合程序解析和大模型处理
    ///   - csv:      CSV 表格格式，可用 Excel 打开
    ///   - text:     人类可读的树形缩进格式
    ///   - selector: 直接输出可用的 selector 路径建议
    ///
    /// 示例:
    ///   element-picker --x 100 --y 200 --format json
    ///   element-picker --x 100 --y 200 -f csv
    #[arg(long, short = 'f', value_enum, default_value = "json", value_name = "FORMAT")]
    format: OutputFormat,

    /// 只输出目标元素，不包含祖先链
    ///
    /// 默认情况下，输出会包含从根元素到目标元素的完整祖先链。
    /// 启用此选项后，只输出最深层的目标元素信息。
    ///
    /// 示例:
    ///   element-picker --x 100 --y 200 --target-only
    ///   element-picker --x 100 --y 200 -t        # 简写
    #[arg(long, short = 't')]
    target_only: bool,

    /// JSON 输出时是否压缩（不使用格式化缩进）
    ///
    /// 默认情况下，JSON 输出会使用漂亮的格式化（带缩进和换行）。
    /// 启用此选项后，输出紧凑的 JSON（单行），适合管道传输或节省空间。
    ///
    /// 示例:
    ///   element-picker --x 100 --y 200 --compact
    #[arg(long)]
    compact: bool,

    /// 启用智能 XPath 生成，返回评分最高的候选 XPath 列表
    ///
    /// 此选项会自动分析目标元素的属性，生成多个候选 XPath 表达式，
    /// 并按唯一性、可读性、稳定性等维度进行评分排序。
    ///
    /// 生成的 XPath 会自动添加祖先窗口前缀（如 //Window[@Name='微信']//...），
    /// 以限定搜索范围，提高后续查找的效率。
    ///
    /// 示例:
    ///   element-picker --x 100 --y 200 --smart-xpath
    ///   element-picker --cursor -s                    # 简写形式
    ///
    /// 输出包含:
    ///   - XPath 表达式
    ///   - 评分（基于唯一性、可读性、稳定性）
    ///   - 验证状态（是否唯一、是否正确）
    ///   - 目标元素的详细信息
    #[arg(long, short = 's')]
    smart_xpath: bool,

    /// 使用 XPath 表达式查询元素的位置和属性
    ///
    /// 通过 XPath 表达式查找 UI 元素，并输出其位置、尺寸等信息。
    /// 与 --x/--y/--cursor 互斥。
    ///
    /// 支持的 XPath 语法:
    ///   - 轴: // (descendant), / (child)
    ///   - 属性: @Name, @AutomationId, @ClassName, @Placeholder, @PlaceholderText
    ///   - 操作符: =, !=, contains(), starts-with(), ends-with()
    ///
    /// 示例:
    ///   # 基本查询
    ///   element-picker --xpath "//Button[@Name='确定']"
    ///
    ///   # 使用 Placeholder 属性
    ///   element-picker --xpath "//Edit[@Placeholder='请输入用户名']"
    ///
    ///   # 带祖先窗口限定（推荐，效率更高）
    ///   element-picker --xpath "//Window[@Name='微信']//Button[@Name='搜一搜']"
    ///
    ///   # 使用 contains 函数
    ///   element-picker --xpath "//Button[contains(@Name, '搜索')]"
    ///
    ///   # 组合条件
    ///   element-picker --xpath "//Edit[@Name='用户名' and @ClassName='TextBox']"
    #[arg(long, value_name = "XPATH_EXPR", conflicts_with_all = ["x", "y", "cursor"])]
    xpath: Option<String>,
}

#[derive(ValueEnum, Clone, Debug)]
enum OutputFormat {
    /// JSON 格式（默认）- 结构化数据，适合程序解析和大模型处理
    #[value(help = "JSON - 结构化数据，适合程序/大模型解析")]
    Json,

    /// CSV 表格格式 - 可用 Excel 或电子表格软件打开
    #[value(help = "CSV - 表格格式，可用 Excel 打开")]
    Csv,

    /// 简洁文本格式 - 人类可读的树形缩进结构
    #[value(help = "文本 - 人类可读的树形结构")]
    Text,

    /// Selector 建议格式 - 直接输出可用的 selector 路径
    #[value(help = "Selector - 直接输出可用的选择器路径")]
    Selector,
}

// ─────────────────────────────────────────────
// 数据结构
// ─────────────────────────────────────────────

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct ElementRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SmartXpathCandidate {
    /// 候选元素的完整祖先链信息
    pub element: AncestorNode,
    /// 生成的最短唯一 XPath 路径
    pub xpath: String,
    /// 路径长度（用于排序）
    pub path_length: usize,
    /// 唯一性评分（基于路径中稳定属性的数量）
    pub uniqueness_score: f64,
    /// 验证信息（PDCA Check 阶段）
    pub verification: Option<VerificationInfo>,
    /// 策略类型
    pub strategy: String,
    /// 人类可读的说明
    pub human_note: String,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct VerificationInfo {
    /// 是否唯一
    pub is_unique: bool,
    /// 是否正确（是否是目标元素）
    pub is_correct: bool,
    /// 找到的元素数量
    pub found_count: usize,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AncestorNode {
    /// 层级深度，0 = 根元素，最大值 = 目标元素
    pub depth: i32,
    /// 元素显示名称
    pub name: String,
    /// 窗口类名
    pub class_name: String,
    /// 自动化 ID（最稳定的 selector 依据）
    pub automation_id: String,
    /// 控件类型 ID
    pub control_type: i32,
    /// 控件类型名称（如 Button / Edit / Window）
    pub control_type_name: String,
    /// UI 框架（Win32 / WPF / WinForms / UIA）
    pub framework_id: String,
    /// 所属进程 ID
    pub process_id: i32,
    /// 是否可用
    pub is_enabled: bool,
    /// 是否在屏幕上可见
    pub is_visible: bool,
    /// 元素位置和尺寸
    pub rect: ElementRect,
    /// 在所有兄弟节点中的索引（从 0 开始）
    pub sibling_index: i32,
    /// 在同类型兄弟节点中的索引（从 0 开始，用于构造 nth selector）
    pub type_sibling_index: i32,
}

// ─────────────────────────────────────────────
// Windows API 逻辑
// ─────────────────────────────────────────────

fn control_type_name(id: UIA_CONTROLTYPE_ID) -> &'static str {
    let id_value = id.0;
    match id_value {
        50000 => "Button",
        50001 => "Calendar",
        50002 => "CheckBox",
        50003 => "ComboBox",
        50004 => "Edit",
        50005 => "Hyperlink",
        50006 => "Image",
        50007 => "ListItem",
        50008 => "List",
        50009 => "Menu",
        50010 => "MenuBar",
        50011 => "MenuItem",
        50012 => "ProgressBar",
        50013 => "RadioButton",
        50014 => "ScrollBar",
        50015 => "Slider",
        50016 => "Spinner",
        50017 => "StatusBar",
        50018 => "Tab",
        50019 => "TabItem",
        50020 => "Text",
        50021 => "ToolBar",
        50022 => "ToolTip",
        50023 => "Tree",
        50024 => "TreeItem",
        50025 => "Custom",
        50026 => "Group",
        50032 => "Window",
        50033 => "Pane",
        50036 => "Table",
        _ => "Unknown",
    }
}

unsafe fn calc_sibling_index(
    element: &IUIAutomationElement,
    walker: &IUIAutomationTreeWalker,
    my_type: UIA_CONTROLTYPE_ID,
) -> (i32, i32) {
    let (mut all_idx, mut type_idx) = (0i32, 0i32);
    let mut prev = element.clone();
    loop {
        match walker.GetPreviousSiblingElement(&prev) {
            Ok(sib) => {
                all_idx += 1;
                if sib.CurrentControlType().unwrap_or(UIA_CONTROLTYPE_ID(0)) == my_type {
                    type_idx += 1;
                }
                prev = sib;
            }
            Err(_) => break,
        }
    }
    (all_idx, type_idx)
}

unsafe fn extract_node(
    element: &IUIAutomationElement,
    walker: &IUIAutomationTreeWalker,
    depth: i32,
) -> Result<AncestorNode> {
    let control_type = element.CurrentControlType().unwrap_or(UIA_CONTROLTYPE_ID(0));
    let raw_rect = element.CurrentBoundingRectangle().unwrap_or_default();
    let (sibling_index, type_sibling_index) = calc_sibling_index(element, walker, control_type);

    Ok(AncestorNode {
        depth,
        name: element.CurrentName().unwrap_or_default().to_string(),
        class_name: element.CurrentClassName().unwrap_or_default().to_string(),
        automation_id: element
            .CurrentAutomationId()
            .unwrap_or_default()
            .to_string(),
        control_type: control_type.0,
        control_type_name: control_type_name(control_type).to_string(),
        framework_id: element.CurrentFrameworkId().unwrap_or_default().to_string(),
        process_id: element.CurrentProcessId().unwrap_or(0),
        is_enabled: element.CurrentIsEnabled().unwrap_or_default().as_bool(),
        is_visible: !element.CurrentIsOffscreen().unwrap_or_default().as_bool(),
        rect: ElementRect {
            left: raw_rect.left,
            top: raw_rect.top,
            right: raw_rect.right,
            bottom: raw_rect.bottom,
            width: raw_rect.right - raw_rect.left,
            height: raw_rect.bottom - raw_rect.top,
        },
        sibling_index,
        type_sibling_index,
    })
}

fn build_ancestor_chain(
    target: &IUIAutomationElement,
    walker: &IUIAutomationTreeWalker,
) -> Result<Vec<AncestorNode>> {
    let mut chain: Vec<AncestorNode> = Vec::new();

    unsafe {
        chain.push(extract_node(target, walker, 0)?);

        let mut current = target.clone();
        loop {
            match walker.GetParentElement(&current) {
                Ok(parent) => {
                    chain.push(extract_node(&parent, walker, chain.len() as i32)?);
                    current = parent;
                }
                Err(_) => break,
            }
        }
    }

    chain.reverse();
    for (i, node) in chain.iter_mut().enumerate() {
        node.depth = i as i32;
    }
    Ok(chain)
}

// ─────────────────────────────────────────────
// 输出格式
// ─────────────────────────────────────────────

fn output_json(chain: &[AncestorNode], compact: bool) {
    let json = if compact {
        serde_json::to_string(chain)
    } else {
        serde_json::to_string_pretty(chain)
    }
    .expect("序列化失败");
    println!("{}", json);
}

fn output_csv(chain: &[AncestorNode]) {
    println!("depth,name,class_name,automation_id,control_type_name,framework_id,process_id,is_enabled,is_visible,left,top,width,height,sibling_index,type_sibling_index");
    for n in chain {
        println!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
            n.depth,
            csv_escape(&n.name),
            csv_escape(&n.class_name),
            csv_escape(&n.automation_id),
            n.control_type_name,
            n.framework_id,
            n.process_id,
            n.is_enabled,
            n.is_visible,
            n.rect.left,
            n.rect.top,
            n.rect.width,
            n.rect.height,
            n.sibling_index,
            n.type_sibling_index,
        );
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn output_text(chain: &[AncestorNode]) {
    println!("祖先链（共 {} 层）\n{}", chain.len(), "─".repeat(60));
    for n in chain {
        let indent = "  ".repeat(n.depth as usize);
        println!(
            "{}[{}] {} | {} | id=\"{}\" | {}x{}+{},{}",
            indent,
            n.depth,
            n.control_type_name,
            if n.name.is_empty() {
                "(无名称)"
            } else {
                &n.name
            },
            n.automation_id,
            n.rect.width,
            n.rect.height,
            n.rect.left,
            n.rect.top,
        );
    }
}

fn output_selector(chain: &[AncestorNode]) {
    println!("# Selector 建议\n");

    // 最优 selector：automation_id
    if let Some(target) = chain.last() {
        println!("## 目标元素");
        println!("  Name       : \"{}\"", target.name);
        println!("  ClassName  : \"{}\"", target.class_name);
        println!("  AutomationId: \"{}\"", target.automation_id);
        println!("  ControlType: {}", target.control_type_name);
        println!();
    }

    println!("## 完整路径 Selector");
    let parts: Vec<String> = chain
        .iter()
        .map(|n| {
            if !n.automation_id.is_empty() {
                format!("[AutomationId=\"{}\"]", n.automation_id)
            } else if !n.name.is_empty() {
                format!("[Name=\"{}\" Type={}]", n.name, n.control_type_name)
            } else {
                format!(
                    "[Type={} nth={}]",
                    n.control_type_name, n.type_sibling_index
                )
            }
        })
        .collect();
    println!("  {}", parts.join(" > "));

    println!("\n## 逐层分析");
    println!(
        "{:<6} {:<15} {:<25} {:<20} {:<5} {}",
        "深度", "类型", "Name", "AutomationId", "nth", "推荐优先级"
    );
    println!("{}", "─".repeat(90));
    for n in chain {
        let priority = if !n.automation_id.is_empty() {
            "★★★ AutomationId"
        } else if !n.name.is_empty() {
            "★★  Name"
        } else {
            "★   Type+Index"
        };
        println!(
            "{:<6} {:<15} {:<25} {:<20} {:<5} {}",
            n.depth,
            n.control_type_name,
            if n.name.len() > 24 {
                &n.name[..24]
            } else {
                &n.name
            },
            if n.automation_id.is_empty() {
                "-"
            } else {
                &n.automation_id
            },
            n.type_sibling_index,
            priority,
        );
    }
}

// ─────────────────────────────────────────────
// main
// ─────────────────────────────────────────────

fn run() -> Result<()> {
    let cli = Cli::parse();

    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;

        // 如果指定了 --xpath 参数，则执行 XPath 查询
        if let Some(xpath_expr) = &cli.xpath {
            match find_element_by_xpath(&automation, xpath_expr)? {
                Some(element) => {
                    output_xpath_result(&element);
                }
                None => {
                    eprintln!("未找到匹配的元素: {}", xpath_expr);
                    std::process::exit(1);
                }
            }
            return Ok(());
        }

        // 确定坐标
        let (x, y) = if cli.cursor {
            if cli.delay > 0 {
                eprintln!("等待 {} 秒，请将鼠标移到目标元素...", cli.delay);
                std::thread::sleep(std::time::Duration::from_secs(cli.delay));
            }
            let mut p = POINT::default();
            GetCursorPos(&mut p)?;
            eprintln!("鼠标位置: ({}, {})", p.x, p.y);
            (p.x, p.y)
        } else {
            match (cli.x, cli.y) {
                (Some(x), Some(y)) => (x, y),
                _ => {
                    eprintln!("错误：请指定 --x 和 --y，或使用 --cursor，或使用 --xpath");
                    std::process::exit(1);
                }
            }
        };

        let element = automation.ElementFromPoint(POINT { x, y })?;
        let walker = automation.ControlViewWalker()?;

        let chain = build_ancestor_chain(&element, &walker)?;

        // 如果启用了智能 XPath，输出候选列表
        if cli.smart_xpath {
            // 使用 PDCA 智能 XPath 生成器
            let candidates = generate_pdca_smart_xpath(
                &automation,
                &element,
                &chain,
                "normal",  // 默认使用 normal 级别
                3,         // 最多返回 3 个候选
                true,      // 允许曲线救国
                true,      // 允许索引
            );
            output_smart_xpath_with_options(&candidates, false);
            return Ok(());
        }

        let mut display_chain = chain;
        if cli.target_only {
            let target_depth = display_chain.len() as i32 - 1;
            display_chain = display_chain
                .into_iter()
                .filter(|n| n.depth == target_depth)
                .collect();
        }

        match cli.format {
            OutputFormat::Json => output_json(&display_chain, cli.compact),
            OutputFormat::Csv => output_csv(&display_chain),
            OutputFormat::Text => output_text(&display_chain),
            OutputFormat::Selector => output_selector(&display_chain),
        }
    }

    Ok(())
}

// ─────────────────────────────────────────────
// 智能 XPath 生成与验证逻辑
// ─────────────────────────────────────────────

/// 为单个元素生成多个候选 XPath 路径，按优先级排序
fn generate_candidate_xpaths(chain: &[AncestorNode]) -> Vec<String> {
    if chain.is_empty() {
        return vec![];
    }

    let target = &chain[chain.len() - 1];
    let mut candidates = Vec::new();

    // 寻找合适的祖先窗口作为 XPath 前缀（Scope Restriction）
    let ancestor_prefix = find_ancestor_prefix(chain);

    // 策略 1: 使用 Name + ControlType（最可读）⭐ 优先
    // 如果有祖先前缀，则添加前缀以提高搜索效率
    if !target.name.is_empty() {
        let base_xpath = format!(
            "//{}[@Name='{}']",
            target.control_type_name, target.name
        );
        candidates.push(base_xpath.clone());
        
        // 如果找到祖先前缀，添加带限定的版本（优先级更高）
        if let Some(prefix) = &ancestor_prefix {
            candidates.push(format!("{}//{}", prefix, base_xpath));
        }
    }

    // 策略 2: 使用 AutomationId（最稳定但可能不可读）
    if !target.automation_id.is_empty() {
        let base_xpath = format!("//*[@AutomationId='{}']", target.automation_id);
        candidates.push(base_xpath.clone());
        
        if let Some(prefix) = &ancestor_prefix {
            candidates.push(format!("{}//{}", prefix, base_xpath));
        }
    }

    // 策略 3: Name + ClassName 组合（可读且稳定）
    if !target.name.is_empty() && !target.class_name.is_empty() {
        let base_xpath = format!(
            "//{}[@Name='{}' and @ClassName='{}']",
            target.control_type_name, target.name, target.class_name
        );
        candidates.push(base_xpath.clone());
        
        if let Some(prefix) = &ancestor_prefix {
            candidates.push(format!("{}//{}", prefix, base_xpath));
        }
    }

    // 策略 4: 简短的祖先路径（包含可读的 Name）
    for i in (0..chain.len()).rev() {
        let ancestor = &chain[i];
        // 只选择有 Name 的祖先节点，确保可读性
        if !ancestor.name.is_empty() && ancestor.name.len() <= 20 {
            let mut short_path = Vec::new();
            
            // 添加祖先节点（优先使用 Name）
            for j in i..chain.len() {
                let node = &chain[j];
                if !node.name.is_empty() && node.name.len() <= 20 {
                    short_path.push(format!("{}[@Name='{}']", node.control_type_name, node.name));
                } else if !node.automation_id.is_empty() {
                    short_path.push(format!("{}[@AutomationId='{}']", node.control_type_name, node.automation_id));
                } else {
                    // 避免使用索引，跳过这个祖先
                    continue;
                }
            }
            
            if short_path.len() >= 2 && short_path.len() <= 4 {
                candidates.push(format!("//{}", short_path.join("/")));
            }
            break;
        }
    }

    // 策略 5: 使用完整祖先路径（带 Name 优先，保证可读性）
    let mut full_path_parts = Vec::new();
    let mut has_unreadable = false;
    
    for node in chain.iter().skip(1) {
        // 跳过根节点（桌面）
        if !node.name.is_empty() && node.name.len() <= 20 {
            full_path_parts.push(format!("{}[@Name='{}']", node.control_type_name, node.name));
        } else if !node.automation_id.is_empty() {
            full_path_parts.push(format!("{}[@AutomationId='{}']", node.control_type_name, node.automation_id));
        } else {
            // 如果必须使用索引，标记为不太可读
            has_unreadable = true;
            full_path_parts.push(format!("{}[{}]", node.control_type_name, node.type_sibling_index + 1));
        }
    }
    
    // 添加目标元素（优先使用 Name）
    if !target.name.is_empty() {
        full_path_parts.push(format!("{}[@Name='{}']", target.control_type_name, target.name));
    } else if !target.automation_id.is_empty() {
        full_path_parts.push(format!("{}[@AutomationId='{}']", target.control_type_name, target.automation_id));
    } else {
        has_unreadable = true;
        full_path_parts.push(format!("{}[{}]", target.control_type_name, target.type_sibling_index + 1));
    }
    
    // 只在路径不太长且大部分可读时才添加
    if !full_path_parts.is_empty() && full_path_parts.len() <= 5 && !has_unreadable {
        candidates.push(format!("//{}", full_path_parts.join("/")));
    }

    // 策略 6: 仅使用 ClassName（备选，可读性一般）
    if !target.class_name.is_empty() && candidates.len() < 5 {
        let base_xpath = format!(
            "//{}[@ClassName='{}']",
            target.control_type_name, target.class_name
        );
        candidates.push(base_xpath.clone());
        
        if let Some(prefix) = &ancestor_prefix {
            candidates.push(format!("{}//{}", prefix, base_xpath));
        }
    }

    // 去重并返回前几个候选
    candidates.dedup();
    candidates.truncate(8);  // 增加候选数量以容纳带前缀的版本
    candidates
}

/// 寻找合适的祖先窗口作为 XPath 前缀（Scope Restriction）
/// 
/// 从目标元素向上遍历祖先链，寻找具有唯一标识（Name 或 AutomationId）的
/// Window 或 Pane 类型节点，将其作为 XPath 前缀以提高搜索效率。
/// 
/// 返回格式如: `//Window[@Name='微信']` 或 `//Pane[@AutomationId='MainWindow']`
fn find_ancestor_prefix(chain: &[AncestorNode]) -> Option<String> {
    if chain.len() < 2 {
        return None;
    }

    // 从倒数第二个节点开始向上遍历（跳过目标元素本身）
    // 寻找第一个具有 Name 或 AutomationId 的 Window/Pane 类型节点
    for i in (0..chain.len() - 1).rev() {
        let ancestor = &chain[i];
        
        // 优先考虑 Window 和 Pane 类型的容器节点
        let is_container = ancestor.control_type_name == "Window" 
            || ancestor.control_type_name == "Pane";
        
        if !is_container {
            continue;
        }
        
        // 检查是否有唯一的标识属性
        if !ancestor.name.is_empty() && ancestor.name.len() <= 30 {
            // 找到有 Name 的窗口/面板，用作前缀
            return Some(format!(
                "//{}[@Name='{}']",
                ancestor.control_type_name, ancestor.name
            ));
        }
        
        if !ancestor.automation_id.is_empty() {
            // 找到有 AutomationId 的窗口/面板，用作前缀
            return Some(format!(
                "//{}[@AutomationId='{}']",
                ancestor.control_type_name, ancestor.automation_id
            ));
        }
    }

    None
}

/// 计算 XPath 的唯一性评分（基于稳定性和可读性）
fn calculate_uniqueness_score(xpath: &str, element: &AncestorNode) -> f64 {
    let mut score = 0.0;
    
    // ========== 稳定性评分 ==========
    if xpath.contains("AutomationId") && !element.automation_id.is_empty() {
        score += 2.5; // AutomationId 最稳定
    }
    if xpath.contains("@Name") && !element.name.is_empty() {
        score += 2.0; // Name 较稳定
    }
    if xpath.contains("@ClassName") && !element.class_name.is_empty() {
        score += 1.0; // ClassName 一般稳定
    }
    if xpath.contains("[") && xpath.contains("]") && !xpath.contains("@Name") && !xpath.contains("@AutomationId") {
        // 使用了纯索引，稳定性较低且不可读
        score -= 0.5;
    }
    
    // ========== 可读性评分（新增）==========
    
    // 1. Name 属性可读性最高
    if xpath.contains("@Name=") && !element.name.is_empty() {
        let name_len = element.name.len();
        if name_len <= 10 {
            score += 2.0; // 短名称，非常易读
        } else if name_len <= 20 {
            score += 1.5; // 中等长度，可读
        } else if name_len <= 30 {
            score += 1.0; // 较长，勉强可读
        } else {
            score += 0.5; // 太长，不易读
        }
    }
    
    // 2. 避免使用索引（不可读）
    if !xpath.contains("[") || xpath.contains("@Name") || xpath.contains("@AutomationId") {
        score += 1.5; // 没有使用纯索引，可读性好
    }
    
    // 3. 路径简洁性
    let path_length = xpath.len();
    if path_length < 40 {
        score += 1.5; // 很短，易于阅读和记忆
    } else if path_length < 60 {
        score += 1.0; // 适中
    } else if path_length < 80 {
        score += 0.5; // 有点长
    } else {
        score -= 0.5; // 太长，不易读
    }
    
    // 4. 组合属性的可读性
    if xpath.contains("and @") {
        // 多条件组合，虽然精确但稍复杂
        score += 0.5;
    }
    
    // 5. 全局搜索（//）比完整路径更易读
    if xpath.starts_with("//") && !xpath.contains('/') {
        score += 1.0; // 简单的全局搜索，非常易读
    } else if xpath.matches('/').count() <= 3 {
        score += 0.5; // 路径层级少，较易读
    }
    
    score
}

/// 生成智能 XPath 候选列表（最多 3 个）
fn generate_smart_xpath_candidates(chain: &[AncestorNode]) -> Vec<SmartXpathCandidate> {
    let target = match chain.last() {
        Some(t) => t,
        None => return vec![],
    };

    let candidate_xpaths = generate_candidate_xpaths(chain);
    
    let mut scored_candidates: Vec<SmartXpathCandidate> = candidate_xpaths
        .into_iter()
        .map(|xpath| {
            let path_length = xpath.len();
            let uniqueness_score = calculate_uniqueness_score(&xpath, target);
            SmartXpathCandidate {
                element: target.clone(),
                xpath,
                path_length,
                uniqueness_score,
                verification: None,  // PDCA 验证前为 None
                strategy: "direct".to_string(),
                human_note: String::new(),
            }
        })
        .collect();

    // 按唯一性评分降序排序，评分相同则按路径长度升序
    scored_candidates.sort_by(|a, b| {
        b.uniqueness_score
            .partial_cmp(&a.uniqueness_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.path_length.cmp(&b.path_length))
    });

    // 返回前 3 个最佳候选
    scored_candidates.truncate(3);
    scored_candidates
}

/// 输出智能 XPath 结果
fn output_smart_xpath(candidates: &[SmartXpathCandidate]) {
    output_smart_xpath_with_options(candidates, false);
}

/// 输出智能 XPath 结果（带选项）
fn output_smart_xpath_with_options(candidates: &[SmartXpathCandidate], verbose: bool) {
    println!("# 智能 XPath 候选（按推荐度排序）\n");
    
    for (i, candidate) in candidates.iter().enumerate() {
        // 显示验证状态
        let verify_status = if let Some(v) = &candidate.verification {
            if v.is_unique && v.is_correct {
                "✅ 已验证唯一"
            } else {
                "⚠️  未通过验证"
            }
        } else {
            "❓ 未验证"
        };
        
        println!("## 候选 {} (评分: {:.1}/20.0) {}", i + 1, candidate.uniqueness_score, verify_status);
        println!("  XPath: {}", candidate.xpath);
        
        if verbose {
            println!("  策略: {}", candidate.strategy);
            if !candidate.human_note.is_empty() {
                println!("  说明: {}", candidate.human_note);
            }
            
            if let Some(v) = &candidate.verification {
                println!("  验证结果: {} 唯一 {} 正确 (找到 {} 个元素)",
                    if v.is_unique { "✓" } else { "✗" },
                    if v.is_correct { "✓" } else { "✗" },
                    v.found_count
                );
            }
        }
        
        println!("  路径长度: {} 字符", candidate.path_length);
        println!("  目标元素信息:");
        println!("    - Name: {}", if candidate.element.name.is_empty() { "(无)" } else { &candidate.element.name });
        println!("    - AutomationId: {}", if candidate.element.automation_id.is_empty() { "(无)" } else { &candidate.element.automation_id });
        println!("    - ClassName: {}", if candidate.element.class_name.is_empty() { "(无)" } else { &candidate.element.class_name });
        println!("    - ControlType: {}", candidate.element.control_type_name);
        println!("    - Position: ({}, {}) Size: {}x{}", 
            candidate.element.rect.left, 
            candidate.element.rect.top,
            candidate.element.rect.width,
            candidate.element.rect.height
        );
        println!();
    }
    
    if candidates.is_empty() {
        println!("未找到合适的 XPath 候选。");
    } else {
        println!("提示: 建议使用第一个候选，它具有最高的评分。\n");
        
        // 提供 CLI 使用提示
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("💡 如何使用这些 XPath:");
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!();
        
        if let Some(first) = candidates.first() {
            println!("1️⃣  验证 XPath 并获取元素详细信息:");
            println!("   element-picker --xpath \"{}\"", first.xpath);
            println!();
            
            println!("2️⃣  获取元素的位置和尺寸:");
            println!("   element-picker --xpath \"{}\"", first.xpath);
            println!("   ↑ 输出将包含 Left, Top, Width, Height 等信息");
            println!();
            
            if candidates.len() > 1 {
                println!("3️⃣  对比其他候选:");
                for (j, candidate) in candidates.iter().skip(1).take(2).enumerate() {
                    println!("   候选 {}: element-picker --xpath \"{}\"", j + 2, candidate.xpath);
                }
                println!();
            }
        }
        
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
        println!("📚 更多用法:");
        println!("  • 查看所有支持的 XPath 功能: element-picker --help");
        println!("  • 查看 XPath 完整指南: 查阅 XPATH_GUIDE.md");
        println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    }
}

// ─────────────────────────────────────────────
// PDCA 智能 XPath 生成器
// ─────────────────────────────────────────────

/// PDCA 配置
struct PdcConfig {
    min_score: f64,
    max_depth: usize,
    allow_index: bool,
    allow_indirect: bool,
}

impl PdcConfig {
    fn from_level(level: &str) -> Self {
        match level {
            "strict" => PdcConfig {
                min_score: 8.0,
                max_depth: 3,
                allow_index: false,
                allow_indirect: true,
            },
            "loose" => PdcConfig {
                min_score: 2.0,
                max_depth: 8,
                allow_index: true,
                allow_indirect: true,
            },
            _ => PdcConfig {  // normal
                min_score: 5.0,
                max_depth: 5,
                allow_index: true,
                allow_indirect: true,
            },
        }
    }
}

/// Plan: 生成多种候选策略
fn pdc_plan_generate_candidates(
    chain: &[AncestorNode],
    automation: &IUIAutomation,
    target_element: &IUIAutomationElement,
    config: &PdcConfig,
) -> Vec<SmartXpathCandidate> {
    let mut candidates = Vec::new();
    
    // 策略 1-6: 基础直接定位策略
    let direct_candidates = generate_candidate_xpaths(chain);
    for xpath in direct_candidates {
        candidates.push(SmartXpathCandidate {
            element: chain.last().unwrap().clone(),
            xpath,
            path_length: 0,
            uniqueness_score: 0.0,
            verification: None,
            strategy: "direct".to_string(),
            human_note: String::new(),
        });
    }
    
    // 策略 7+: 曲线救国策略（如果启用）
    if config.allow_indirect {
        let indirect = generate_indirect_strategies(automation, target_element, chain);
        candidates.extend(indirect);
    }
    
    candidates
}

/// 生成曲线救国策略
fn generate_indirect_strategies(
    automation: &IUIAutomation,
    target: &IUIAutomationElement,
    chain: &[AncestorNode],
) -> Vec<SmartXpathCandidate> {
    let mut strategies = Vec::new();
    let target_node = &chain[chain.len() - 1];
    
    unsafe {
        if let Ok(walker) = automation.RawViewWalker() {
            // 策略 A: preceding-sibling
            if let Ok(prev_sibling) = walker.GetPreviousSiblingElement(target) {
                if let Ok(sib_name) = prev_sibling.CurrentName() {
                    let sib_name_str = sib_name.to_string();
                    if !sib_name_str.is_empty() && sib_name_str.len() <= 20 {
                        if let Ok(sib_type) = prev_sibling.CurrentControlType() {
                            let sib_type_name = control_type_name(sib_type);
                            let xpath = format!(
                                "//{}[@Name='{}']/preceding-sibling::{}[@Name='{}']",
                                sib_type_name, sib_name_str,
                                target_node.control_type_name, target_node.name
                            );
                            strategies.push(SmartXpathCandidate {
                                element: target_node.clone(),
                                xpath,
                                path_length: 0,
                                uniqueness_score: 0.0,
                                verification: None,
                                strategy: "preceding-sibling".to_string(),
                                human_note: format!("通过 '{}' 定位", sib_name_str),
                            });
                        }
                    }
                }
            }
            
            // 策略 B: following-sibling
            if let Ok(next_sibling) = walker.GetNextSiblingElement(target) {
                if let Ok(sib_name) = next_sibling.CurrentName() {
                    let sib_name_str = sib_name.to_string();
                    if !sib_name_str.is_empty() && sib_name_str.len() <= 20 {
                        if let Ok(sib_type) = next_sibling.CurrentControlType() {
                            let sib_type_name = control_type_name(sib_type);
                            let xpath = format!(
                                "//{}[@Name='{}']/following-sibling::{}[@Name='{}']",
                                sib_type_name, sib_name_str,
                                target_node.control_type_name, target_node.name
                            );
                            strategies.push(SmartXpathCandidate {
                                element: target_node.clone(),
                                xpath,
                                path_length: 0,
                                uniqueness_score: 0.0,
                                verification: None,
                                strategy: "following-sibling".to_string(),
                                human_note: format!("通过 '{}' 定位", sib_name_str),
                            });
                        }
                    }
                }
            }
            
            // 策略 C: parent-child
            if let Ok(parent) = walker.GetParentElement(target) {
                if let Ok(parent_name) = parent.CurrentName() {
                    let parent_name_str = parent_name.to_string();
                    if !parent_name_str.is_empty() && parent_name_str.len() <= 25 {
                        if let Ok(parent_type) = parent.CurrentControlType() {
                            let parent_type_name = control_type_name(parent_type);
                            let xpath = format!(
                                "//{}[@Name='{}']/{}[@Name='{}']",
                                parent_type_name, parent_name_str,
                                target_node.control_type_name, target_node.name
                            );
                            strategies.push(SmartXpathCandidate {
                                element: target_node.clone(),
                                xpath,
                                path_length: 0,
                                uniqueness_score: 0.0,
                                verification: None,
                                strategy: "parent-child".to_string(),
                                human_note: format!("在 '{}' 中", parent_name_str),
                            });
                        }
                    }
                }
            }
            
            // 策略 D: ancestor-descendant
            for i in (0..chain.len() - 1).rev() {
                let ancestor = &chain[i];
                if !ancestor.name.is_empty() && ancestor.name.len() <= 20 {
                    let xpath = format!(
                        "//{}[@Name='{}']//{}[@Name='{}']",
                        ancestor.control_type_name,
                        ancestor.name,
                        target_node.control_type_name,
                        target_node.name
                    );
                    strategies.push(SmartXpathCandidate {
                        element: target_node.clone(),
                        xpath,
                        path_length: 0,
                        uniqueness_score: 0.0,
                        verification: None,
                        strategy: "ancestor-descendant".to_string(),
                        human_note: format!("在 '{}' 内", ancestor.name),
                    });
                    break;
                }
            }
        }
    }
    
    strategies
}

// ─────────────────────────────────────────────
// PDCA - Do: 执行验证
// ─────────────────────────────────────────────

/// 检查两个元素是否是同一个
fn is_same_element(elem1: &IUIAutomationElement, elem2: &IUIAutomationElement) -> bool {
    unsafe {
        // 方法 1: 比较 RuntimeId
        if let (Ok(id1), Ok(id2)) = (elem1.GetRuntimeId(), elem2.GetRuntimeId()) {
            if id1 == id2 {
                return true;
            }
        }
        
        // 方法 2: 比较多个属性
        let name_match = elem1.CurrentName().ok() == elem2.CurrentName().ok();
        let auto_id_match = elem1.CurrentAutomationId().ok() == elem2.CurrentAutomationId().ok();
        let class_match = elem1.CurrentClassName().ok() == elem2.CurrentClassName().ok();
        
        if let (Ok(rect1), Ok(rect2)) = (
            elem1.CurrentBoundingRectangle(),
            elem2.CurrentBoundingRectangle()
        ) {
            let rect_match = rect1.left == rect2.left 
                && rect1.top == rect2.top 
                && rect1.right == rect2.right 
                && rect1.bottom == rect2.bottom;
            
            return name_match && auto_id_match && class_match && rect_match;
        }
        
        false
    }
}

/// 验证 XPath 的唯一性和正确性
fn verify_xpath_uniqueness(
    automation: &IUIAutomation,
    xpath: &str,
    target_element: &IUIAutomationElement,
) -> VerificationInfo {
    // 执行 XPath 查询
    let found_elements = match find_elements_by_xpath(automation, xpath) {
        Ok(elements) => elements,
        Err(_) => {
            return VerificationInfo {
                is_unique: false,
                is_correct: false,
                found_count: 0,
            };
        }
    };
    
    let found_count = found_elements.len();
    let is_unique = found_count == 1;
    
    let is_correct = if is_unique && !found_elements.is_empty() {
        is_same_element(&found_elements[0], target_element)
    } else {
        false
    };
    
    VerificationInfo {
        is_unique,
        is_correct,
        found_count,
    }
}

/// Do 阶段：对所有候选执行验证
fn pdc_do_verify(
    automation: &IUIAutomation,
    candidates: &mut Vec<SmartXpathCandidate>,
    target_element: &IUIAutomationElement,
) {
    for candidate in candidates.iter_mut() {
        let verification = verify_xpath_uniqueness(
            automation,
            &candidate.xpath,
            target_element,
        );
        candidate.verification = Some(verification);
    }
}

// ─────────────────────────────────────────────
// PDCA - Check: 综合评分
// ─────────────────────────────────────────────

/// 计算路径可读性评分（考虑路径上所有节点）
fn calculate_path_readability(xpath: &str, chain: &[AncestorNode]) -> f64 {
    // 简单启发式：统计 XPath 中 @Name 的出现次数和长度
    let mut score = 0.0;
    
    // 统计 Name 属性的使用
    let name_count = xpath.matches("@Name=").count();
    let automation_id_count = xpath.matches("@AutomationId=").count();
    let index_count = xpath.matches("[").count() - name_count - automation_id_count;
    
    // Name 属性可读性高
    score += name_count as f64 * 3.0;
    
    // AutomationId 稳定性好但可读性一般
    score += automation_id_count as f64 * 1.5;
    
    // 索引定位可读性差
    score -= index_count.max(0) as f64 * 1.5;
    
    // 路径深度惩罚
    let depth = xpath.matches('/').count();
    if depth <= 2 {
        score += 2.0;  // 浅路径
    } else if depth <= 4 {
        score += 1.0;  // 中等
    } else {
        score -= (depth - 4) as f64 * 0.5;  // 太深
    }
    
    // 检查链中节点的实际名称长度
    for node in chain {
        if !node.name.is_empty() && xpath.contains(&node.name) {
            let name_len = node.name.len();
            if name_len <= 10 {
                score += 1.0;  // 短名称
            } else if name_len > 25 {
                score -= 0.5;  // 长名称
            }
        }
    }
    
    score.max(0.0)
}

/// 计算简洁性评分
fn calculate_brevity_score(xpath: &str) -> f64 {
    let len = xpath.len();
    if len < 30 {
        3.0
    } else if len < 50 {
        2.0
    } else if len < 70 {
        1.0
    } else {
        0.0
    }
}

/// 计算稳定性评分
fn calculate_stability_score(candidate: &SmartXpathCandidate, _chain: &[AncestorNode]) -> f64 {
    let mut score = 0.0;
    let xpath = &candidate.xpath;
    
    // AutomationId 最稳定
    if xpath.contains("@AutomationId") {
        score += 3.0;
    }
    
    // Name 较稳定
    if xpath.contains("@Name") {
        score += 2.0;
    }
    
    // ClassName 一般稳定
    if xpath.contains("@ClassName") {
        score += 1.0;
    }
    
    // 避免索引
    if !xpath.contains('[') || xpath.contains("@Name") || xpath.contains("@AutomationId") {
        score += 1.5;
    }
    
    score
}

/// Check 阶段：计算综合评分
fn pdc_check_score(
    candidates: &mut Vec<SmartXpathCandidate>,
    chain: &[AncestorNode],
    config: &PdcConfig,
) {
    for candidate in candidates.iter_mut() {
        // 只评分通过验证的候选
        if let Some(ref v) = candidate.verification {
            if !v.is_unique || !v.is_correct {
                candidate.uniqueness_score = 0.0;
                continue;
            }
        } else {
            candidate.uniqueness_score = 0.0;
            continue;
        }
        
        // 计算各维度评分
        let readability = calculate_path_readability(&candidate.xpath, chain);
        let brevity = calculate_brevity_score(&candidate.xpath);
        let stability = calculate_stability_score(candidate, chain);
        
        // 基础分：验证通过
        let base_score = 10.0;
        
        // 加权综合评分
        let comprehensive = base_score 
            + readability * 1.5 
            + brevity * 1.0 
            + stability * 1.5;
        
        // 策略奖励
        let strategy_bonus = match candidate.strategy.as_str() {
            "direct" => 0.5,
            "parent-child" => 0.7,
            "preceding-sibling" | "following-sibling" => 0.6,
            "ancestor-descendant" => 0.5,
            _ => 0.3,
        };
        
        candidate.uniqueness_score = comprehensive + strategy_bonus;
        
        // 应用配置过滤
        if candidate.uniqueness_score < config.min_score {
            candidate.uniqueness_score = 0.0;  // 标记为不合格
        }
    }
}

// ─────────────────────────────────────────────
// PDCA - Act: 优化和排序
// ─────────────────────────────────────────────

/// Act 阶段：过滤、排序、返回最佳候选
fn pdc_act_optimize(
    mut candidates: Vec<SmartXpathCandidate>,
    max_candidates: usize,
    config: &PdcConfig,
) -> Vec<SmartXpathCandidate> {
    // 1. 过滤掉不合格的候选
    candidates.retain(|c| {
        c.uniqueness_score > 0.0 
            && c.path_length <= config.max_depth * 20  // 粗略的深度限制
    });
    
    // 2. 如果不允许索引，过滤掉使用索引的
    if !config.allow_index {
        candidates.retain(|c| {
            !c.xpath.contains('[') 
                || c.xpath.contains("@Name") 
                || c.xpath.contains("@AutomationId")
        });
    }
    
    // 3. 按评分降序排序
    candidates.sort_by(|a, b| {
        b.uniqueness_score
            .partial_cmp(&a.uniqueness_score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.path_length.cmp(&b.path_length))
    });
    
    // 4. 返回 Top N
    candidates.truncate(max_candidates);
    candidates
}

/// 完整的 PDCA 智能 XPath 生成流程
fn generate_pdca_smart_xpath(
    automation: &IUIAutomation,
    target_element: &IUIAutomationElement,
    chain: &[AncestorNode],
    pdca_level: &str,
    max_candidates: usize,
    allow_indirect: bool,
    allow_index: bool,
) -> Vec<SmartXpathCandidate> {
    // 创建配置
    let mut config = PdcConfig::from_level(pdca_level);
    if !allow_index {
        config.allow_index = false;
    }
    if !allow_indirect {
        config.allow_indirect = false;
    }
    
    // Plan: 生成候选
    let mut candidates = pdc_plan_generate_candidates(
        chain,
        automation,
        target_element,
        &config,
    );
    
    if candidates.is_empty() {
        return vec![];
    }
    
    // Do: 验证
    pdc_do_verify(automation, &mut candidates, target_element);
    
    // Check: 评分
    pdc_check_score(&mut candidates, chain, &config);
    
    // Act: 优化
    let result = pdc_act_optimize(candidates, max_candidates, &config);
    
    result
}

// ─────────────────────────────────────────────
// 完整的 XPath 引擎实现
// ─────────────────────────────────────────────

// 为解析器定义专用的 Result 类型
type ParseResult<T> = std::result::Result<T, String>;

/// XPath 轴类型
#[derive(Debug, Clone, PartialEq)]
enum XPathAxis {
    Child,          // / 或 /child::
    Descendant,     // // 或 /descendant::
    Parent,         // /parent:: 或 /..
    Ancestor,       // /ancestor::
    FollowingSibling, // /following-sibling::
    PrecedingSibling, // /preceding-sibling::
}

/// XPath 条件操作符
#[derive(Debug, Clone, PartialEq)]
enum XPathOperator {
    Equal,          // =
    NotEqual,       // !=
    Contains,       // contains()
    StartsWith,     // starts-with()
    EndsWith,       // ends-with()
}

/// XPath 条件
#[derive(Debug, Clone)]
struct XPathCondition {
    attribute: String,
    operator: XPathOperator,
    value: String,
}

/// XPath 步骤（路径中的一个节点）
#[derive(Debug, Clone)]
struct XPathStep {
    axis: XPathAxis,
    node_type: Option<String>,  // None 表示 *
    conditions: Vec<XPathCondition>,
    index: Option<i32>,  // [1], [last()], etc.
}

/// 解析后的 XPath
#[derive(Debug, Clone)]
struct ParsedXPath {
    steps: Vec<XPathStep>,
}

/// XPath 解析器
struct XPathParser {
    chars: Vec<char>,
    pos: usize,  // 字符索引，不是字节索引
}

impl XPathParser {
    fn new(xpath: &str) -> Self {
        Self {
            chars: xpath.trim().chars().collect(),
            pos: 0,
        }
    }
    
    /// 获取当前位置的字符
    fn current_char(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    
    /// 检查是否还有字符
    fn has_more(&self) -> bool {
        self.pos < self.chars.len()
    }
    
    /// 向前移动 n 个字符
    fn advance(&mut self, n: usize) {
        self.pos += n;
    }
    
    /// 获取从当前位置开始的字符串（用于错误消息）
    fn remaining_str(&self) -> String {
        self.chars[self.pos..].iter().collect()
    }
    
    /// 检查从当前位置开始是否匹配指定的字符串
    fn starts_with_str(&self, s: &str) -> bool {
        let chars: Vec<char> = s.chars().collect();
        if self.pos + chars.len() > self.chars.len() {
            return false;
        }
        for (i, c) in chars.iter().enumerate() {
            if self.chars[self.pos + i] != *c {
                return false;
            }
        }
        true
    }

    fn parse(&mut self) -> ParseResult<ParsedXPath> {
        let mut steps = Vec::new();
        
        // 处理开头的 //
        if self.chars.len() >= 2 && self.chars[0] == '/' && self.chars[1] == '/' {
            self.pos = 2;
            steps.push(XPathStep {
                axis: XPathAxis::Descendant,
                node_type: None,
                conditions: Vec::new(),
                index: None,
            });
        } else if self.chars.len() >= 1 && self.chars[0] == '/' {
            self.pos = 1;
        }
        
        // 解析每个步骤
        while self.has_more() {
            let step = self.parse_step()?;
            steps.push(step);
            
            // 跳过 /
            if self.has_more() && self.chars[self.pos] == '/' {
                self.advance(1);
                // 检查是否是 //
                if self.has_more() && self.chars[self.pos] == '/' {
                    self.advance(1);
                    steps.push(XPathStep {
                        axis: XPathAxis::Descendant,
                        node_type: None,
                        conditions: Vec::new(),
                        index: None,
                    });
                }
            } else {
                break;
            }
        }
        
        Ok(ParsedXPath { steps })
    }
    
    fn parse_step(&mut self) -> ParseResult<XPathStep> {
        let mut axis = XPathAxis::Child;
        let mut node_type: Option<String> = None;
        let mut conditions = Vec::new();
        let index: Option<i32>;
        index = None;
        
        // 检查轴
        if self.pos + 2 <= self.chars.len() {
            if self.chars[self.pos] == '.' && self.chars[self.pos + 1] == '.' {
                axis = XPathAxis::Parent;
                self.advance(2);
                return Ok(XPathStep {
                    axis,
                    node_type: None,
                    conditions,
                    index,
                });
            }
        }
        
        // 解析节点类型
        let start = self.pos;
        while self.has_more() 
            && self.chars[self.pos] != '['
            && self.chars[self.pos] != '/' {
            self.advance(1);
        }
        
        if self.pos > start {
            let type_str: String = self.chars[start..self.pos].iter().collect();
            if type_str != "*" {
                node_type = Some(type_str);
            }
        }
        
        // 解析条件 [...]
        while self.has_more() && self.chars[self.pos] == '[' {
            self.advance(1); // 跳过 [
            let condition = self.parse_condition()?;
            conditions.push(condition);
            
            // 跳过 ]
            if self.has_more() && self.chars[self.pos] == ']' {
                self.advance(1);
            }
        }
        
        Ok(XPathStep {
            axis,
            node_type,
            conditions,
            index,
        })
    }
    
    fn parse_condition(&mut self) -> ParseResult<XPathCondition> {
        // 跳过空格
        self.skip_whitespace();
        
        // 检查是否是函数调用 contains(), starts-with() 等
        if self.starts_with_str("contains(") {
            return self.parse_function_condition("contains");
        }
        if self.starts_with_str("starts-with(") {
            return self.parse_function_condition("starts-with");
        }
        if self.starts_with_str("ends-with(") {
            return self.parse_function_condition("ends-with");
        }
        
        // 解析 @attribute = 'value' 或 @attribute != 'value'
        if self.has_more() && self.chars[self.pos] == '@' {
            self.advance(1); // 跳过 @
            
            let attr_start = self.pos;
            while self.has_more() 
                && self.chars[self.pos] != '='
                && self.chars[self.pos] != '!' {
                self.advance(1);
            }
            let attribute: String = self.chars[attr_start..self.pos].iter().collect();
            
            self.skip_whitespace();
            
            // 检查操作符
            let operator = if self.pos + 1 < self.chars.len() 
                && self.chars[self.pos] == '!' 
                && self.chars[self.pos + 1] == '=' {
                self.advance(2);
                XPathOperator::NotEqual
            } else if self.has_more() && self.chars[self.pos] == '=' {
                self.advance(1);
                XPathOperator::Equal
            } else {
                return Err("Expected = or !=".to_string());
            };
            
            self.skip_whitespace();
            
            // 解析值
            let value = self.parse_string_value()?;
            
            return Ok(XPathCondition {
                attribute,
                operator,
                value,
            });
        }
        
        Err(format!("无法解析条件: {}", self.remaining_str()))
    }
    
    fn parse_function_condition(&mut self, func_name: &str) -> ParseResult<XPathCondition> {
        // 跳过函数名和 (
        let func_chars: Vec<char> = func_name.chars().collect();
        self.advance(func_chars.len() + 1);
        
        // 解析第一个参数 @attribute
        self.skip_whitespace();
        if self.has_more() && self.chars[self.pos] == '@' {
            self.advance(1);
        }
        
        let attr_start = self.pos;
        while self.has_more() 
            && self.chars[self.pos] != ','
            && self.chars[self.pos] != ')' {
            self.advance(1);
        }
        let attribute: String = self.chars[attr_start..self.pos].iter().collect();
        
        // 跳过 ,
        if self.has_more() && self.chars[self.pos] == ',' {
            self.advance(1);
        }
        
        self.skip_whitespace();
        
        // 解析第二个参数 'value'
        let value = self.parse_string_value()?;
        
        // 跳过 )
        if self.has_more() && self.chars[self.pos] == ')' {
            self.advance(1);
        }
        
        let operator = match func_name {
            "contains" => XPathOperator::Contains,
            "starts-with" => XPathOperator::StartsWith,
            "ends-with" => XPathOperator::EndsWith,
            _ => XPathOperator::Equal,
        };
        
        Ok(XPathCondition {
            attribute,
            operator,
            value,
        })
    }
    
    fn parse_string_value(&mut self) -> ParseResult<String> {
        self.skip_whitespace();
        
        if !self.has_more() {
            return Err("Unexpected end of input".to_string());
        }
        
        let quote = self.chars[self.pos];
        if quote != '\'' && quote != '"' {
            return Err("Expected quoted string".to_string());
        }
        
        self.advance(1); // 跳过开引号
        let start = self.pos;
        
        while self.has_more() && self.chars[self.pos] != quote {
            self.advance(1);
        }
        
        if !self.has_more() {
            return Err("Unterminated string".to_string());
        }
        
        let value: String = self.chars[start..self.pos].iter().collect();
        self.advance(1); // 跳过闭引号
        
        Ok(value)
    }
    
    fn skip_whitespace(&mut self) {
        while self.has_more() 
            && (self.chars[self.pos] == ' ' 
                || self.chars[self.pos] == '\t') {
            self.advance(1);
        }
    }
}

/// 检查元素是否满足条件
fn check_condition(
    element: &IUIAutomationElement,
    condition: &XPathCondition,
) -> Result<bool> {
    unsafe {
        let attr_value = match condition.attribute.as_str() {
            "Name" => element.CurrentName()?.to_string(),
            "AutomationId" => element.CurrentAutomationId()?.to_string(),
            "ClassName" => element.CurrentClassName()?.to_string(),
            // 支持 @Placeholder 和 @PlaceholderText
            // 注意：windows crate 0.62 不直接支持 UIA_PlaceholderTextPropertyId (30162)
            // 这里使用 CurrentHelpText 作为替代方案（在很多 UI 框架中 HelpText 与 PlaceholderText 类似）
            // 如果需要精确的 PlaceholderText 支持，请升级 windows crate 到最新版本
            "Placeholder" | "PlaceholderText" => element.CurrentHelpText()?.to_string(),
            _ => return Ok(false),
        };

        match condition.operator {
            XPathOperator::Equal => Ok(attr_value == condition.value),
            XPathOperator::NotEqual => Ok(attr_value != condition.value),
            XPathOperator::Contains => Ok(attr_value.contains(&condition.value)),
            XPathOperator::StartsWith => Ok(attr_value.starts_with(&condition.value)),
            XPathOperator::EndsWith => Ok(attr_value.ends_with(&condition.value)),
        }
    }
}

/// 检查元素是否满足所有条件
fn check_all_conditions(
    element: &IUIAutomationElement,
    conditions: &[XPathCondition],
) -> Result<bool> {
    for condition in conditions {
        if !check_condition(element, condition)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// 检查元素类型是否匹配
fn check_node_type(
    element: &IUIAutomationElement,
    node_type: &Option<String>,
) -> Result<bool> {
    if let Some(expected_type) = node_type {
        unsafe {
            let actual_type_id = element.CurrentControlType()?.0;
            let expected_type_id = get_control_type_id_by_name(expected_type);
            Ok(actual_type_id == expected_type_id)
        }
    } else {
        Ok(true) // * 匹配所有类型
    }
}

/// 递归查找元素
fn find_elements_recursive(
    automation: &IUIAutomation,
    context: &IUIAutomationElement,
    steps: &[XPathStep],
    current_step_idx: usize,
) -> Result<Vec<IUIAutomationElement>> {
    if current_step_idx >= steps.len() {
        return Ok(vec![context.clone()]);
    }
    
    let step = &steps[current_step_idx];
    let mut results = Vec::new();
    
    unsafe {
        match step.axis {
            XPathAxis::Child => {
                // 查找直接子元素
                let walker = automation.RawViewWalker()?;
                if let Ok(mut child) = walker.GetFirstChildElement(context) {
                    loop {
                        // 使用错误处理而不是传播
                        let type_match = check_node_type(&child, &step.node_type).unwrap_or(false);
                        let cond_match = check_all_conditions(&child, &step.conditions).unwrap_or(false);
                        
                        if type_match && cond_match {
                            if current_step_idx == steps.len() - 1 {
                                results.push(child.clone());
                            } else {
                                // 忽略递归错误，继续遍历
                                if let Ok(sub_results) = find_elements_recursive(
                                    automation, &child, steps, current_step_idx + 1
                                ) {
                                    results.extend(sub_results);
                                }
                            }
                        }
                        
                        match walker.GetNextSiblingElement(&child) {
                            Ok(next) => child = next,
                            Err(_) => break,
                        }
                    }
                }
            }
            
            XPathAxis::Descendant => {
                // 查找所有后代元素（深度优先）
                let walker = automation.RawViewWalker()?;
                
                // 性能优化：限制最大搜索结果数和最大深度
                const MAX_RESULTS: usize = 100;
                const MAX_DEPTH: usize = 50;
                
                fn traverse_descendants(
                    automation: &IUIAutomation,
                    walker: &windows::Win32::UI::Accessibility::IUIAutomationTreeWalker,
                    element: &IUIAutomationElement,
                    step: &XPathStep,
                    steps: &[XPathStep],
                    current_step_idx: usize,
                    results: &mut Vec<IUIAutomationElement>,
                    depth: usize,
                ) -> Result<()> {
                    // 性能优化：如果已经找到足够多的结果，提前退出
                    if results.len() >= MAX_RESULTS {
                        return Ok(());
                    }
                    
                    // 性能优化：限制最大深度，避免过深的递归
                    if depth > MAX_DEPTH {
                        return Ok(());
                    }
                    
                    unsafe {
                        // 检查当前元素 - 使用错误处理而不是传播
                        let type_match = check_node_type(element, &step.node_type).unwrap_or(false);
                        let cond_match = check_all_conditions(element, &step.conditions).unwrap_or(false);
                        
                        if type_match && cond_match {
                            if current_step_idx == steps.len() - 1 {
                                results.push(element.clone());
                                // 性能优化：如果只需要第一个匹配项，可以在此处提前返回
                                if results.len() >= MAX_RESULTS {
                                    return Ok(());
                                }
                            } else {
                                // 递归查找后续步骤 - 忽略错误继续
                                if let Ok(sub_results) = find_elements_recursive_with_limit(
                                    automation, element, steps, current_step_idx + 1, MAX_RESULTS - results.len()
                                ) {
                                    results.extend(sub_results);
                                    if results.len() >= MAX_RESULTS {
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        
                        // 递归遍历子元素 - 使用错误处理
                        if let Ok(mut child) = walker.GetFirstChildElement(element) {
                            loop {
                                // 忽略递归错误，继续遍历
                                let _ = traverse_descendants(
                                    automation, walker, &child, step, steps, 
                                    current_step_idx, results, depth + 1
                                );
                                
                                // 性能优化：检查是否已达到最大结果数
                                if results.len() >= MAX_RESULTS {
                                    break;
                                }
                                
                                match walker.GetNextSiblingElement(&child) {
                                    Ok(next) => child = next,
                                    Err(_) => break,
                                }
                            }
                        }
                    }
                    Ok(())
                }
                
                let mut child = walker.GetFirstChildElement(context)?;
                loop {
                    traverse_descendants(
                        automation, &walker, &child, step, steps,
                        current_step_idx, &mut results, 0
                    )?;
                    
                    // 性能优化：检查是否已达到最大结果数
                    if results.len() >= MAX_RESULTS {
                        break;
                    }
                    
                    match walker.GetNextSiblingElement(&child) {
                        Ok(next) => child = next,
                        Err(_) => break,
                    }
                }
            }
            
            XPathAxis::Parent => {
                // 查找父元素
                let walker = automation.RawViewWalker()?;
                if let Ok(parent) = walker.GetParentElement(context) {
                    if check_node_type(&parent, &step.node_type)? 
                        && check_all_conditions(&parent, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(parent);
                        } else {
                            let sub_results = find_elements_recursive(
                                automation, &parent, steps, current_step_idx + 1
                            )?;
                            results.extend(sub_results);
                        }
                    }
                }
            }
            
            XPathAxis::Ancestor => {
                // 查找所有祖先元素
                let walker = automation.RawViewWalker()?;
                let mut ancestor = walker.GetParentElement(context)?;
                
                loop {
                    if check_node_type(&ancestor, &step.node_type)? 
                        && check_all_conditions(&ancestor, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(ancestor.clone());
                        } else {
                            let sub_results = find_elements_recursive(
                                automation, &ancestor, steps, current_step_idx + 1
                            )?;
                            results.extend(sub_results);
                        }
                    }
                    
                    match walker.GetParentElement(&ancestor) {
                        Ok(parent) => ancestor = parent,
                        Err(_) => break,
                    }
                }
            }
            
            XPathAxis::FollowingSibling => {
                // 查找后续兄弟元素
                let walker = automation.RawViewWalker()?;
                let mut sibling = walker.GetNextSiblingElement(context)?;
                
                loop {
                    if check_node_type(&sibling, &step.node_type)? 
                        && check_all_conditions(&sibling, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(sibling.clone());
                        } else {
                            let sub_results = find_elements_recursive(
                                automation, &sibling, steps, current_step_idx + 1
                            )?;
                            results.extend(sub_results);
                        }
                    }
                    
                    match walker.GetNextSiblingElement(&sibling) {
                        Ok(next) => sibling = next,
                        Err(_) => break,
                    }
                }
            }
            
            XPathAxis::PrecedingSibling => {
                // 查找前置兄弟元素
                let walker = automation.RawViewWalker()?;
                let mut sibling = walker.GetPreviousSiblingElement(context)?;
                
                loop {
                    if check_node_type(&sibling, &step.node_type)? 
                        && check_all_conditions(&sibling, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(sibling.clone());
                        } else {
                            let sub_results = find_elements_recursive(
                                automation, &sibling, steps, current_step_idx + 1
                            )?;
                            results.extend(sub_results);
                        }
                    }
                    
                    match walker.GetPreviousSiblingElement(&sibling) {
                        Ok(prev) => sibling = prev,
                        Err(_) => break,
                    }
                }
            }
        }
    }
    
    Ok(results)
}

/// 递归查找元素（带结果数限制，用于性能优化）
fn find_elements_recursive_with_limit(
    automation: &IUIAutomation,
    context: &IUIAutomationElement,
    steps: &[XPathStep],
    current_step_idx: usize,
    max_results: usize,
) -> Result<Vec<IUIAutomationElement>> {
    if current_step_idx >= steps.len() {
        return Ok(vec![context.clone()]);
    }
    
    let step = &steps[current_step_idx];
    let mut results = Vec::new();
    
    unsafe {
        match step.axis {
            XPathAxis::Child => {
                let walker = automation.RawViewWalker()?;
                if let Ok(mut child) = walker.GetFirstChildElement(context) {
                    loop {
                        let type_match = check_node_type(&child, &step.node_type).unwrap_or(false);
                        let cond_match = check_all_conditions(&child, &step.conditions).unwrap_or(false);
                        
                        if type_match && cond_match {
                            if current_step_idx == steps.len() - 1 {
                                results.push(child.clone());
                                if results.len() >= max_results {
                                    break;
                                }
                            } else {
                                if let Ok(sub_results) = find_elements_recursive_with_limit(
                                    automation, &child, steps, current_step_idx + 1,
                                    max_results - results.len()
                                ) {
                                    results.extend(sub_results);
                                    if results.len() >= max_results {
                                        break;
                                    }
                                }
                            }
                        }
                        
                        match walker.GetNextSiblingElement(&child) {
                            Ok(next) => child = next,
                            Err(_) => break,
                        }
                    }
                }
            }
            
            XPathAxis::Descendant => {
                let walker = automation.RawViewWalker()?;
                const MAX_DEPTH: usize = 50;
                
                fn traverse_with_limit(
                    automation: &IUIAutomation,
                    walker: &windows::Win32::UI::Accessibility::IUIAutomationTreeWalker,
                    element: &IUIAutomationElement,
                    step: &XPathStep,
                    steps: &[XPathStep],
                    current_step_idx: usize,
                    results: &mut Vec<IUIAutomationElement>,
                    max_results: usize,
                    depth: usize,
                ) -> Result<()> {
                    if results.len() >= max_results || depth > MAX_DEPTH {
                        return Ok(());
                    }
                    
                    unsafe {
                        let type_match = check_node_type(element, &step.node_type).unwrap_or(false);
                        let cond_match = check_all_conditions(element, &step.conditions).unwrap_or(false);
                        
                        if type_match && cond_match {
                            if current_step_idx == steps.len() - 1 {
                                results.push(element.clone());
                                if results.len() >= max_results {
                                    return Ok(());
                                }
                            } else {
                                if let Ok(sub_results) = find_elements_recursive_with_limit(
                                    automation, element, steps, current_step_idx + 1,
                                    max_results - results.len()
                                ) {
                                    results.extend(sub_results);
                                    if results.len() >= max_results {
                                        return Ok(());
                                    }
                                }
                            }
                        }
                        
                        if let Ok(mut child) = walker.GetFirstChildElement(element) {
                            loop {
                                let _ = traverse_with_limit(
                                    automation, walker, &child, step, steps,
                                    current_step_idx, results, max_results, depth + 1
                                );
                                
                                if results.len() >= max_results {
                                    break;
                                }
                                
                                match walker.GetNextSiblingElement(&child) {
                                    Ok(next) => child = next,
                                    Err(_) => break,
                                }
                            }
                        }
                    }
                    Ok(())
                }
                
                let mut child = walker.GetFirstChildElement(context)?;
                loop {
                    traverse_with_limit(
                        automation, &walker, &child, step, steps,
                        current_step_idx, &mut results, max_results, 0
                    )?;
                    
                    if results.len() >= max_results {
                        break;
                    }
                    
                    match walker.GetNextSiblingElement(&child) {
                        Ok(next) => child = next,
                        Err(_) => break,
                    }
                }
            }
            
            XPathAxis::Parent => {
                let walker = automation.RawViewWalker()?;
                if let Ok(parent) = walker.GetParentElement(context) {
                    if check_node_type(&parent, &step.node_type)? 
                        && check_all_conditions(&parent, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(parent);
                        } else {
                            let sub_results = find_elements_recursive_with_limit(
                                automation, &parent, steps, current_step_idx + 1, max_results
                            )?;
                            results.extend(sub_results);
                        }
                    }
                }
            }
            
            XPathAxis::Ancestor => {
                let walker = automation.RawViewWalker()?;
                let mut ancestor = walker.GetParentElement(context)?;
                
                loop {
                    if check_node_type(&ancestor, &step.node_type)? 
                        && check_all_conditions(&ancestor, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(ancestor.clone());
                            if results.len() >= max_results {
                                break;
                            }
                        } else {
                            let sub_results = find_elements_recursive_with_limit(
                                automation, &ancestor, steps, current_step_idx + 1,
                                max_results - results.len()
                            )?;
                            results.extend(sub_results);
                            if results.len() >= max_results {
                                break;
                            }
                        }
                    }
                    
                    match walker.GetParentElement(&ancestor) {
                        Ok(parent) => ancestor = parent,
                        Err(_) => break,
                    }
                }
            }
            
            XPathAxis::FollowingSibling => {
                let walker = automation.RawViewWalker()?;
                let mut sibling = walker.GetNextSiblingElement(context)?;
                
                loop {
                    if check_node_type(&sibling, &step.node_type)? 
                        && check_all_conditions(&sibling, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(sibling.clone());
                            if results.len() >= max_results {
                                break;
                            }
                        } else {
                            let sub_results = find_elements_recursive_with_limit(
                                automation, &sibling, steps, current_step_idx + 1,
                                max_results - results.len()
                            )?;
                            results.extend(sub_results);
                            if results.len() >= max_results {
                                break;
                            }
                        }
                    }
                    
                    match walker.GetNextSiblingElement(&sibling) {
                        Ok(next) => sibling = next,
                        Err(_) => break,
                    }
                }
            }
            
            XPathAxis::PrecedingSibling => {
                let walker = automation.RawViewWalker()?;
                let mut sibling = walker.GetPreviousSiblingElement(context)?;
                
                loop {
                    if check_node_type(&sibling, &step.node_type)? 
                        && check_all_conditions(&sibling, &step.conditions)? {
                        
                        if current_step_idx == steps.len() - 1 {
                            results.push(sibling.clone());
                            if results.len() >= max_results {
                                break;
                            }
                        } else {
                            let sub_results = find_elements_recursive_with_limit(
                                automation, &sibling, steps, current_step_idx + 1,
                                max_results - results.len()
                            )?;
                            results.extend(sub_results);
                            if results.len() >= max_results {
                                break;
                            }
                        }
                    }
                    
                    match walker.GetPreviousSiblingElement(&sibling) {
                        Ok(prev) => sibling = prev,
                        Err(_) => break,
                    }
                }
            }
        }
    }
    
    Ok(results)
}

/// 解析并执行 XPath 查询（返回单个元素）
fn find_element_by_xpath(
    automation: &IUIAutomation,
    xpath: &str,
) -> Result<Option<IUIAutomationElement>> {
    let elements = find_elements_by_xpath(automation, xpath)?;
    Ok(elements.into_iter().next())
}

/// 解析并执行 XPath 查询（返回所有匹配元素）
fn find_elements_by_xpath(
    automation: &IUIAutomation,
    xpath: &str,
) -> Result<Vec<IUIAutomationElement>> {
    // 解析 XPath
    let mut parser = XPathParser::new(xpath);
    let parsed = parser.parse().map_err(|e| {
        windows::core::Error::new(
            windows::Win32::Foundation::E_INVALIDARG,
            format!("XPath 解析错误: {}", e)
        )
    })?;
    
    if parsed.steps.is_empty() {
        return Ok(vec![]);
    }
    
    unsafe {
        // 获取根元素
        let root = automation.GetRootElement()?;
        
        // 如果第一步是 descendant 或 child，从根开始搜索
        if parsed.steps[0].axis == XPathAxis::Descendant || parsed.steps[0].axis == XPathAxis::Child {
            // 性能优化：使用带限制的版本，最多返回 100 个结果
            let results = find_elements_recursive_with_limit(
                automation, &root, &parsed.steps, 0, 100
            )?;
            
            return Ok(results);
        }
        
        // 对于其他轴，需要特殊处理
        Ok(vec![])
    }
}

/// 根据控件类型名称获取对应的 ID（预留用于未来扩展）
#[allow(dead_code)]
fn get_control_type_id_by_name(name: &str) -> i32 {
    match name {
        "Button" => 50000,
        "Calendar" => 50001,
        "CheckBox" => 50002,
        "ComboBox" => 50003,
        "Edit" => 50004,
        "Hyperlink" => 50005,
        "Image" => 50006,
        "ListItem" => 50007,
        "List" => 50008,
        "Menu" => 50009,
        "MenuBar" => 50010,
        "MenuItem" => 50011,
        "ProgressBar" => 50012,
        "RadioButton" => 50013,
        "ScrollBar" => 50014,
        "Slider" => 50015,
        "Spinner" => 50016,
        "StatusBar" => 50017,
        "Tab" => 50018,
        "TabItem" => 50019,
        "Text" => 50020,
        "ToolBar" => 50021,
        "ToolTip" => 50022,
        "Tree" => 50023,
        "TreeItem" => 50024,
        "Custom" => 50025,
        "Group" => 50026,
        "Window" => 50032,
        "Pane" => 50033,
        "Table" => 50036,
        _ => 0,
    }
}

/// 输出 XPath 查询结果
fn output_xpath_result(element: &IUIAutomationElement) {
    unsafe {
        let rect = element.CurrentBoundingRectangle().unwrap_or_default();
        let name = element.CurrentName().unwrap_or_default().to_string();
        let automation_id = element.CurrentAutomationId().unwrap_or_default().to_string();
        let class_name = element.CurrentClassName().unwrap_or_default().to_string();
        let control_type = element.CurrentControlType().unwrap_or_default();
        let process_id = element.CurrentProcessId().unwrap_or(0);
        
        println!("# XPath 查询结果\n");
        println!("## 元素信息");
        println!("  Name: {}", if name.is_empty() { "(无)" } else { &name });
        println!("  AutomationId: {}", if automation_id.is_empty() { "(无)" } else { &automation_id });
        println!("  ClassName: {}", if class_name.is_empty() { "(无)" } else { &class_name });
        println!("  ControlType: {} ({})", control_type_name(control_type), control_type.0);
        println!("  ProcessId: {}", process_id);
        println!();
        println!("## 位置和尺寸");
        println!("  Left:   {}", rect.left);
        println!("  Top:    {}", rect.top);
        println!("  Right:  {}", rect.right);
        println!("  Bottom: {}", rect.bottom);
        println!("  Width:  {}", rect.right - rect.left);
        println!("  Height: {}", rect.bottom - rect.top);
        println!();
        println!("## 边界矩形");
        println!("  ({} , {}) → ({} , {})", rect.left, rect.top, rect.right, rect.bottom);
    }
}

fn main() {
    // 设置 Windows 控制台为 UTF-8 编码
    #[cfg(windows)]
    unsafe {
        // 使用 Windows API 设置控制台代码页为 UTF-8 (65001)
        extern "system" {
            fn SetConsoleOutputCP(CodePage: u32) -> i32;
        }
        SetConsoleOutputCP(65001);
    }
    
    if let Err(e) = run() {
        eprintln!("错误: {:?}", e);
        std::process::exit(1);
    }
}
