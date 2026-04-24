use clap::{Parser, ValueEnum};
use serde::{Deserialize, Serialize};
use std::time::Instant;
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

/// 单个 XPath 候选的验证性能数据
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct XpathValidationPerformance {
    /// XPath 表达式
    pub xpath: String,
    /// 验证耗时（毫秒）
    pub validation_time_ms: u128,
    /// 是否唯一
    pub is_unique: bool,
    /// 是否正确
    pub is_correct: bool,
    /// 找到的元素数量
    pub found_count: usize,
    /// 评分
    pub score: f64,
    /// 策略类型
    pub strategy: String,
}

/// 祖先链摘要信息（用于诊断）
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct AncestorChainSummary {
    /// 链的长度
    pub length: usize,
    /// 每层的简要信息
    pub layers: Vec<LayerInfo>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct LayerInfo {
    pub depth: i32,
    pub control_type: String,
    pub name: String,
    pub automation_id: String,
    pub has_name: bool,
    pub has_automation_id: bool,
}

/// 完整的 PDCA 性能日志
#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct PdcPerformanceLog {
    /// 总耗时（毫秒）
    pub total_time_ms: u128,
    /// Plan 阶段耗时
    pub plan_time_ms: u128,
    /// Do 阶段耗时（验证）
    pub do_time_ms: u128,
    /// Check 阶段耗时（评分）
    pub check_time_ms: u128,
    /// Act 阶段耗时（优化排序）
    pub act_time_ms: u128,
    /// 生成的候选数量
    pub candidate_count: usize,
    /// 最终通过的候选数量
    pub passed_candidate_count: usize,
    /// 根前缀信息
    pub root_prefix: Option<String>,
    /// 祖先链摘要
    pub ancestor_chain_summary: Option<AncestorChainSummary>,
    /// 每个候选的详细性能数据
    pub candidates: Vec<XpathValidationPerformance>,
    /// 诊断信息
    pub diagnostics: DiagnosticsInfo,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct DiagnosticsInfo {
    /// 是否有可用的窗口前缀
    pub has_window_prefix: bool,
    /// 是否使用了桌面级别的节点作为前缀
    pub used_desktop_prefix: bool,
    /// 目标元素的属性可用性
    pub target_has_name: bool,
    pub target_has_automation_id: bool,
    pub target_has_class_name: bool,
    /// 建议
    pub suggestions: Vec<String>,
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
            // 使用 PDCA 智能 XPath 生成器（临时禁用验证）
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
/// 
/// **性能优化策略（零妥协）**：
/// 1. 使用以 / 开头的绝对路径，避免全局搜索
/// 2. 从根元素开始，逐层指定关键祖先节点
/// 3. 保持目标元素定位准确性
fn generate_candidate_xpaths(chain: &[AncestorNode]) -> Vec<String> {
    if chain.is_empty() {
        return vec![];
    }

    let target = &chain[chain.len() - 1];
    
    // 截断目标名称，避免 XPath 过长
    let target_name_truncated = if target.name.len() > 50 {
        target.name.chars().take(50).collect::<String>()
    } else {
        target.name.clone()
    };
    
    let mut candidates = Vec::new();

    // 构建绝对路径：从第一个非桌面节点开始
    // 策略 1: 简化绝对路径 - 只包含关键祖先节点 + 目标
    let abs_path = build_simplified_absolute_path(chain, &target_name_truncated);
    if let Some(xpath) = abs_path {
        candidates.push(xpath);
    }

    // 策略 2: 完整绝对路径 - 包含所有有标识的祖先节点
    let full_abs_path = build_full_absolute_path(chain, &target_name_truncated);
    if let Some(xpath) = full_abs_path {
        candidates.push(xpath);
    }

    // 策略 3: 使用后代轴的混合路径（当某些层级没有标识时）
    let mixed_path = build_mixed_path(chain, &target_name_truncated);
    if let Some(xpath) = mixed_path {
        candidates.push(xpath);
    }

    // 去重并返回候选（最多 8 个）
    candidates.dedup();
    candidates.truncate(8);
    candidates
}

/// 构建简化的绝对路径：根节点 + 目标
fn build_simplified_absolute_path(chain: &[AncestorNode], target_name: &str) -> Option<String> {
    if chain.len() < 2 {
        return None;
    }
    
    // 找到第一个非桌面的有意义的节点作为起点
    let start_node = find_meaningful_root_node(chain)?;
    let start_idx = chain.iter().position(|n| n.depth == start_node.depth)?;
    
    let target = &chain[chain.len() - 1];
    
    // 构建目标部分
    let target_part = build_node_selector(target, target_name)?;
    
    // 如果起始节点就是目标的直接父节点，使用简单路径
    if start_idx == chain.len() - 2 {
        return Some(format!("/{}{}", build_node_selector_simple(start_node), target_part));
    }
    
    // 否则使用后代轴连接
    Some(format!("/{}//{}", build_node_selector_simple(start_node), target_part))
}

/// 构建完整的绝对路径：包含所有有标识的中间节点
fn build_full_absolute_path(chain: &[AncestorNode], target_name: &str) -> Option<String> {
    if chain.len() < 2 {
        return None;
    }
    
    let start_node = find_meaningful_root_node(chain)?;
    let start_idx = chain.iter().position(|n| n.depth == start_node.depth)?;
    
    let target = &chain[chain.len() - 1];
    let target_part = build_node_selector(target, target_name)?;
    
    let mut path_parts = Vec::new();
    path_parts.push(build_node_selector_simple(start_node));
    
    // 添加所有中间节点（不仅仅是有标识的）
    // 对于没有明确标识的节点，使用类型+索引
    for i in (start_idx + 1)..(chain.len() - 1) {
        let ancestor = &chain[i];
        
        // 跳过 Window 类型且没有标识的节点（避免与根前缀重复）
        if ancestor.control_type_name == "Window" && ancestor.name.is_empty() && ancestor.automation_id.is_empty() {
            continue;
        }
        
        path_parts.push(build_node_selector_simple(ancestor));
    }
    
    path_parts.push(target_part);
    
    let xpath = path_parts.join("/");
    
    // 确保路径不要太长（最多 8 层）
    if path_parts.len() <= 8 {
        Some(xpath)
    } else {
        None
    }
}

/// 构建混合路径：结合绝对路径和后代轴
fn build_mixed_path(chain: &[AncestorNode], target_name: &str) -> Option<String> {
    if chain.len() < 3 {
        return None;
    }
    
    let start_node = find_meaningful_root_node(chain)?;
    let target = &chain[chain.len() - 1];
    let target_part = build_node_selector(target, target_name)?;
    
    // 找到倒数第二个有标识的祖先
    for i in (1..chain.len() - 1).rev() {
        let ancestor = &chain[i];
        if !ancestor.automation_id.is_empty() || (!ancestor.name.is_empty() && ancestor.name.len() <= 25) {
            let ancestor_part = build_node_selector_simple(ancestor);
            return Some(format!("/{}//{}/{}", build_node_selector_simple(start_node), ancestor_part, target_part));
        }
    }
    
    None
}

/// 找到第一个有意义的根节点（排除桌面相关节点）
fn find_meaningful_root_node(chain: &[AncestorNode]) -> Option<&AncestorNode> {
    for node in chain.iter() {
        let name_lower = node.name.to_lowercase();
        
        // 跳过桌面相关节点
        if name_lower.contains("desktop") 
            || name_lower.contains("桌面")
            || name_lower.contains("program manager")
            || node.name == "Desktop Window" {
            continue;
        }
        
        // 接受有 Name 或 AutomationId 的节点，或者是 Window 类型
        if !node.name.is_empty() || !node.automation_id.is_empty() || node.control_type_name == "Window" {
            return Some(node);
        }
    }
    None
}

/// 构建节点选择器（带属性条件）
fn build_node_selector(node: &AncestorNode, truncated_name: &str) -> Option<String> {
    if !node.automation_id.is_empty() {
        Some(format!("{}[@AutomationId='{}']", node.control_type_name, node.automation_id))
    } else if !node.name.is_empty() {
        let name_to_use = if node.name.len() > 60 {
            truncated_name
        } else {
            &node.name
        };
        Some(format!("{}[@Name='{}']", node.control_type_name, name_to_use))
    } else if !node.class_name.is_empty() {
        Some(format!("{}[@ClassName='{}']", node.control_type_name, node.class_name))
    } else {
        None
    }
}

/// 构建简单的节点选择器（用于路径中间部分）
fn build_node_selector_simple(node: &AncestorNode) -> String {
    if !node.automation_id.is_empty() {
        format!("{}[@AutomationId='{}']", node.control_type_name, node.automation_id)
    } else if !node.name.is_empty() {
        let truncated = if node.name.len() > 60 {
            node.name.chars().take(60).collect::<String>()
        } else {
            node.name.clone()
        };
        format!("{}[@Name='{}']", node.control_type_name, truncated)
    } else if !node.class_name.is_empty() {
        format!("{}[@ClassName='{}']", node.control_type_name, node.class_name)
    } else {
        node.control_type_name.clone()
    }
}

/// 构建绝对路径前缀（根节点定位）
/// 
/// 从祖先链中提取顶层窗口信息，构建以 `//Window[@Name='...']` 或 
/// `//Window[@AutomationId='...']` 开头的路径前缀，将搜索范围
/// 从整个桌面限制在特定窗口内，显著提升性能。
/// 
/// 返回格式如: `//Window[@Name='微信']` 或 `//Window[@AutomationId='MainWindow']`
fn build_absolute_root_prefix(chain: &[AncestorNode]) -> Option<String> {
    if chain.is_empty() {
        return None;
    }

    // 策略 1: 查找最顶层的有标识的 Window 节点（排除桌面相关窗口）
    for node in chain.iter() {
        if node.control_type_name == "Window" {
            // 排除桌面相关的窗口
            let name_lower = node.name.to_lowercase();
            if name_lower.contains("program manager") 
                || name_lower.contains("shell") 
                || name_lower == "桌面"
                || name_lower == "desktop" {
                continue;
            }
            
            // 优先使用 AutomationId
            if !node.automation_id.is_empty() {
                return Some(format!(
                    "//{}[@AutomationId='{}']",
                    node.control_type_name, node.automation_id
                ));
            }
            // 使用截断后的 Name（最多 60 字符）
            if !node.name.is_empty() {
                let truncated_name = if node.name.len() > 60 {
                    node.name.chars().take(60).collect::<String>()
                } else {
                    node.name.clone()
                };
                return Some(format!(
                    "//{}[@Name='{}']",
                    node.control_type_name, truncated_name
                ));
            }
        }
    }

    // 策略 2: 查找有明确标识的非桌面 Pane（作为备选）
    for node in chain.iter() {
        if node.control_type_name == "Pane" {
            // 排除桌面相关的 Pane
            let name_lower = node.name.to_lowercase();
            if name_lower.contains("desktop") 
                || name_lower.contains("桌面")
                || name_lower.contains("program manager")
                || node.name == "Desktop Window" {
                continue;
            }
            
            if !node.automation_id.is_empty() {
                return Some(format!(
                    "//{}[@AutomationId='{}']",
                    node.control_type_name, node.automation_id
                ));
            }
            // 使用截断后的 Name（最多 60 字符）
            if !node.name.is_empty() {
                let truncated_name = if node.name.len() > 60 {
                    node.name.chars().take(60).collect::<String>()
                } else {
                    node.name.clone()
                };
                return Some(format!(
                    "//{}[@Name='{}']",
                    node.control_type_name, truncated_name
                ));
            }
        }
    }
    
    // 策略 3: 如果以上都失败，尝试使用任何非桌面的 Window（即使没有标识）
    for node in chain.iter() {
        if node.control_type_name == "Window" {
            let name_lower = node.name.to_lowercase();
            if name_lower.contains("program manager") 
                || name_lower.contains("shell") 
                || name_lower == "桌面"
                || name_lower == "desktop" {
                continue;
            }
            // 使用 ClassName 作为最后手段
            if !node.class_name.is_empty() {
                return Some(format!(
                    "//{}[@ClassName='{}']",
                    node.control_type_name, node.class_name
                ));
            }
        }
    }

    None
}

/// 构建从根窗口到目标元素的完整绝对路径
/// 
/// 遍历祖先链，对于中间层级（第 2~N-1 层）的祖先元素，
/// 如果存在高唯一性且可读性好的属性，显式添加到 XPath 路径中。
/// 优先级：AutomationId > Name > ClassName
/// 
/// 返回格式如: `/Window[@Name='MyApp']/Pane[@AutomationId='mainPane']/Button[@Name='Submit']`
fn build_complete_absolute_path(chain: &[AncestorNode]) -> Option<String> {
    if chain.len() < 2 {
        return None;
    }

    let mut path_parts = Vec::new();
    
    // 第一部分：根窗口（必须）
    let root_node = &chain[0];
    if root_node.control_type_name == "Window" {
        if !root_node.automation_id.is_empty() {
            path_parts.push(format!(
                "/{}[@AutomationId='{}']",
                root_node.control_type_name, root_node.automation_id
            ));
        } else if !root_node.name.is_empty() && root_node.name.len() <= 40 {
            path_parts.push(format!(
                "/{}[@Name='{}']",
                root_node.control_type_name, root_node.name
            ));
        } else {
            // 根窗口没有可用标识，无法构建有效绝对路径
            return None;
        }
    } else {
        // 根节点不是 Window，尝试查找最近的 Window 祖先
        let mut found_window = false;
        for node in chain.iter() {
            if node.control_type_name == "Window" {
                if !node.automation_id.is_empty() {
                    path_parts.push(format!(
                        "/{}[@AutomationId='{}']",
                        node.control_type_name, node.automation_id
                    ));
                } else if !node.name.is_empty() && node.name.len() <= 40 {
                    path_parts.push(format!(
                        "/{}[@Name='{}']",
                        node.control_type_name, node.name
                    ));
                }
                found_window = true;
                break;
            }
        }
        if !found_window {
            return None;
        }
    }
    
    // 中间层级：选择性地添加具有高唯一性的祖先节点
    // 跳过根节点（已处理）和目标节点（最后单独处理）
    for i in 1..chain.len() - 1 {
        let ancestor = &chain[i];
        
        // 只添加具有明确标识的中间节点，避免路径过长
        // 优先选择：有 AutomationId 的节点 > 有短 Name 的节点
        let should_include = if !ancestor.automation_id.is_empty() {
            // 有 AutomationId，稳定性最高，必须包含
            true
        } else if !ancestor.name.is_empty() && ancestor.name.len() <= 20 {
            // 有较短的 Name，可读性好，可以包含
            // 但要控制路径总长度，避免过深
            path_parts.len() < 4  // 最多保留 4 层中间节点
        } else {
            false
        };
        
        if should_include {
            if !ancestor.automation_id.is_empty() {
                path_parts.push(format!(
                    "/{}[@AutomationId='{}']",
                    ancestor.control_type_name, ancestor.automation_id
                ));
            } else if !ancestor.name.is_empty() {
                path_parts.push(format!(
                    "/{}[@Name='{}']",
                    ancestor.control_type_name, ancestor.name
                ));
            }
        }
    }
    
    // 最后一部分：目标元素（使用最稳定的属性）
    let target = &chain[chain.len() - 1];
    if !target.automation_id.is_empty() {
        path_parts.push(format!(
            "/{}[@AutomationId='{}']",
            target.control_type_name, target.automation_id
        ));
    } else if !target.name.is_empty() {
        path_parts.push(format!(
            "/{}[@Name='{}']",
            target.control_type_name, target.name
        ));
    } else if !target.class_name.is_empty() {
        path_parts.push(format!(
            "/{}[@ClassName='{}']",
            target.control_type_name, target.class_name
        ));
    } else {
        // 目标元素没有任何可用属性，无法构建完整路径
        return None;
    }
    
    if path_parts.len() < 2 {
        return None;
    }
    
    Some(path_parts.join(""))
}

/// 计算 XPath 的唯一性评分（基于稳定性、可读性和性能）
fn calculate_uniqueness_score(xpath: &str, element: &AncestorNode) -> f64 {
    let mut score = 0.0;
    
    // ========== 性能优化：窗口限定奖励（最高优先级）==========
    // 所有 XPath 都应该以 //Window 或 //Pane 开头
    if xpath.starts_with("//Window[@") || xpath.starts_with("//Pane[@") {
        score += 5.0;  // 奖励窗口限定
    }
    
    // 检查是否使用了窗口限定
    if xpath.contains("Window[@") {
        score += 3.0;
    } else if xpath.contains("Pane[@") {
        score += 2.0;
    }
    
    // ========== 稳定性评分 ==========
    if xpath.contains("@AutomationId") && !element.automation_id.is_empty() {
        score += 2.5; // AutomationId 最稳定
    }
    if xpath.contains("@Name") && !element.name.is_empty() {
        score += 2.0; // Name 较稳定
    }
    if xpath.contains("@ClassName") && !element.class_name.is_empty() {
        score += 1.0; // ClassName 一般稳定
    }
    
    // 惩罚纯索引定位（不稳定且不可读）
    if xpath.contains("[") && xpath.contains("]") 
        && !xpath.contains("@Name") 
        && !xpath.contains("@AutomationId") {
        score -= 3.0;  // 加大惩罚力度
    }
    
    // ========== 可读性评分 ==========
    
    // 1. Name 属性可读性最高
    if xpath.contains("@Name=") && !element.name.is_empty() {
        let name_len = element.name.len();
        if name_len <= 10 {
            score += 2.0;
        } else if name_len <= 20 {
            score += 1.5;
        } else if name_len <= 30 {
            score += 1.0;
        } else {
            score += 0.5;
        }
    }
    
    // 2. 避免使用索引（不可读）
    if !xpath.contains("[") || xpath.contains("@Name") || xpath.contains("@AutomationId") {
        score += 1.5;
    }
    
    // 3. 路径简洁性（绝对路径可以更长一些）
    let path_length = xpath.len();
    if xpath.starts_with("/") && !xpath.starts_with("//") {
        // 绝对路径允许稍长一些
        if path_length < 60 {
            score += 2.5;
        } else if path_length < 80 {
            score += 2.0;
        } else if path_length < 100 {
            score += 1.5;
        } else {
            score += 1.0;
        }
    } else {
        // 相对路径（// 开头）已经受到 -20 分惩罚，这里不再额外评分
        score -= 2.0;  // 进一步惩罚
    }
    
    // 4. 组合属性的可读性
    if xpath.contains("and @") {
        score += 0.5;
    }
    
    // 5. 避免过深的后代轴（//...//...//）
    let descendant_count = xpath.matches("//").count();
    if descendant_count == 0 {
        score += 2.0;  // 没有使用后代轴，性能最优
    } else if descendant_count == 1 {
        score += 0.5;  // 一个后代轴，可接受（在窗口限定下）
    } else {
        score -= (descendant_count as f64) * 2.0;  // 多个后代轴，严厉惩罚
    }
    
    // 6. 中间层级明确标识奖励
    let explicit_nodes = xpath.matches("/").count();
    if explicit_nodes >= 3 {
        score += 2.0;  // 多层明确路径，定位更精确
    } else if explicit_nodes >= 2 {
        score += 1.0;
    }
    
    // 7. 最终分数不低于 0
    score.max(0.0)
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

/// 生成曲线救国策略（性能优化版：强制使用绝对路径）
fn generate_indirect_strategies(
    automation: &IUIAutomation,
    target: &IUIAutomationElement,
    chain: &[AncestorNode],
) -> Vec<SmartXpathCandidate> {
    let mut strategies = Vec::new();
    let target_node = &chain[chain.len() - 1];
    
    // 获取根窗口前缀
    let root_prefix = build_absolute_root_prefix(chain);
    
    // 如果无法构建根前缀，直接返回空列表
    if root_prefix.is_none() {
        return strategies;
    }
    let prefix = root_prefix.unwrap();
    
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
                                "{}//{}[@Name='{}']/preceding-sibling::{}[@Name='{}']",
                                prefix, sib_type_name, sib_name_str,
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
                                "{}//{}[@Name='{}']/following-sibling::{}[@Name='{}']",
                                prefix, sib_type_name, sib_name_str,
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
                                "{}//{}[@Name='{}']/{}[@Name='{}']",
                                prefix, parent_type_name, parent_name_str,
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
            for i in (1..chain.len() - 1).rev() {  // 从 1 开始，跳过根节点
                let ancestor = &chain[i];
                
                // 跳过 Window 类型（避免与 prefix 重复）
                if ancestor.control_type_name == "Window" {
                    continue;
                }
                
                if !ancestor.name.is_empty() && ancestor.name.len() <= 20 {
                    let xpath = format!(
                        "{}//{}[@Name='{}']//{}[@Name='{}']",
                        prefix, ancestor.control_type_name, ancestor.name,
                        target_node.control_type_name, target_node.name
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

/// 计算性能评分 - 基于 XPath 结构预估性能
/// 
/// 核心原则：
/// 1. Child 轴 (/) 比 Descendant 轴 (//) 快得多
/// 2. 路径越精确（层级越多），搜索范围越小，性能越好
/// 3. 避免在根级别使用 //
fn calculate_performance_score(xpath: &str) -> f64 {
    let mut score = 0.0;
    
    // 检查是否以 / 开头（真正的绝对路径）
    if xpath.starts_with("/") && !xpath.starts_with("//") {
        score += 5.0;  // 绝对路径基础分
    } else {
        score -= 5.0;  // 相对路径或全局搜索惩罚
    }
    
    // 统计 Descendant 轴 (//) 的数量 - 越少越好
    let descendant_count = xpath.matches("//").count();
    if descendant_count == 0 {
        score += 10.0;  // 没有 //，纯绝对路径，性能最优
    } else if descendant_count == 1 {
        // 有一个 //，检查位置
        if xpath.starts_with("//") {
            score -= 15.0;  // 以 // 开头，全局搜索，性能最差
        } else {
            score -= 5.0;   // 中间的 //，局部搜索，可接受
        }
    } else {
        score -= (descendant_count as f64) * 10.0;  // 多个 //，严重惩罚
    }
    
    // 奖励多层级精确路径（用 / 分隔的段数）
    let child_segments = xpath.split('/').filter(|s| !s.is_empty()).count();
    if child_segments >= 4 {
        score += 8.0;  // 4 层以上精确路径，搜索范围很小
    } else if child_segments >= 3 {
        score += 5.0;  // 3 层精确路径
    } else if child_segments >= 2 {
        score += 2.0;  // 2 层
    }
    
    // 如果同时有 AutomationId 和精确路径，性能会更好（匹配更快）
    if xpath.contains("@AutomationId") && !xpath.starts_with("//") {
        score += 3.0;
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
        // 如果启用了验证，检查验证结果
        if let Some(ref v) = candidate.verification {
            if !v.is_unique || !v.is_correct {
                candidate.uniqueness_score = 0.0;
                continue;
            }
        }
        
        // 计算各维度评分
        let readability = calculate_path_readability(&candidate.xpath, chain);
        let brevity = calculate_brevity_score(&candidate.xpath);
        let stability = calculate_stability_score(candidate, chain);
        let performance = calculate_performance_score(&candidate.xpath);
        
        // 基础分：验证通过
        let base_score = 10.0;
        
        // 加权综合评分 - 性能权重最高！
        let comprehensive = base_score 
            + readability * 1.0 
            + brevity * 0.5 
            + stability * 1.0
            + performance * 2.0;  // 性能权重 x2，最重要
        
        // 策略奖励
        let strategy_bonus = match candidate.strategy.as_str() {
            "direct" => 0.5,
            "parent-child" => 0.7,
            "preceding-sibling" | "following-sibling" => 0.6,
            "ancestor-descendant" => 0.5,
            _ => 0.3,
        };
        
        candidate.uniqueness_score = comprehensive + strategy_bonus;
        
        eprintln!("[SCORE] XPath: {}", candidate.xpath.chars().take(50).collect::<String>());
        eprintln!("[SCORE]   readability={:.1}, brevity={:.1}, stability={:.1}, performance={:.1}", 
            readability, brevity, stability, performance);
        eprintln!("[SCORE]   total={:.1}", candidate.uniqueness_score);
        
        // 应用配置过滤：低于最低分的候选标记为不合格
        if candidate.uniqueness_score < config.min_score {
            candidate.uniqueness_score = 0.0;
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

/// 完整的 PDCA 智能 XPath 生成流程（带性能日志）
fn generate_pdca_smart_xpath(
    automation: &IUIAutomation,
    target_element: &IUIAutomationElement,
    chain: &[AncestorNode],
    pdca_level: &str,
    max_candidates: usize,
    allow_indirect: bool,
    allow_index: bool,
) -> Vec<SmartXpathCandidate> {
    let total_start = Instant::now();
    
    // 创建配置
    let mut config = PdcConfig::from_level(pdca_level);
    if !allow_index {
        config.allow_index = false;
    }
    if !allow_indirect {
        config.allow_indirect = false;
    }
    
    eprintln!("🔄 开始 PDCA 智能 XPath 生成...");
    
    // ========== Plan: 生成候选 ==========
    let plan_start = Instant::now();
    let mut candidates = pdc_plan_generate_candidates(
        chain,
        automation,
        target_element,
        &config,
    );
    let plan_time = plan_start.elapsed().as_millis();
    
    eprintln!("  📋 Plan 阶段完成: {}ms, 生成 {} 个候选", plan_time, candidates.len());
    
    if candidates.is_empty() {
        eprintln!("  ⚠️  未生成任何候选 XPath");
        return vec![];
    }
    
    // ========== Do: 验证每个候选 ==========
    let do_start = Instant::now();
    eprintln!("  🔍 Do 阶段: 开始验证 {} 个候选 XPath...", candidates.len());
    
    let mut validation_results = Vec::new();
    for (i, candidate) in candidates.iter_mut().enumerate() {
        let validate_start = Instant::now();
        
        // 执行验证
        let verification = verify_xpath_uniqueness(
            automation,
            &candidate.xpath,
            target_element,
        );
        let validate_time = validate_start.elapsed().as_millis();
        
        candidate.verification = Some(verification.clone());
        
        // 记录验证结果
        validation_results.push(XpathValidationPerformance {
            xpath: candidate.xpath.clone(),
            validation_time_ms: validate_time,
            is_unique: verification.is_unique,
            is_correct: verification.is_correct,
            found_count: verification.found_count,
            score: 0.0,  // 评分在 Check 阶段计算
            strategy: candidate.strategy.clone(),
        });
        
        // 实时输出验证状态
        let status_icon = if verification.is_unique && verification.is_correct {
            "✅"
        } else if verification.found_count == 0 {
            "❌"
        } else {
            "⚠️ "
        };
        eprintln!("    {} 候选 {}: {} ({}ms, 找到 {} 个元素)", 
            status_icon, i + 1, 
            candidate.xpath.chars().take(50).collect::<String>(),
            validate_time,
            verification.found_count
        );
    }
    
    let do_time = do_start.elapsed().as_millis();
    eprintln!("  ✅ Do 阶段完成: {}ms", do_time);
    
    // ========== Check: 评分 ==========
    let check_start = Instant::now();
    eprintln!("  📊 Check 阶段: 计算综合评分...");
    
    pdc_check_score(&mut candidates, chain, &config);
    
    // 更新验证结果中的评分和策略
    for (i, candidate) in candidates.iter().enumerate() {
        if i < validation_results.len() {
            validation_results[i].score = candidate.uniqueness_score;
            validation_results[i].strategy = candidate.strategy.clone();
        }
    }
    
    let check_time = check_start.elapsed().as_millis();
    eprintln!("  ✅ Check 阶段完成: {}ms", check_time);
    
    // ========== Act: 优化和排序 ==========
    let act_start = Instant::now();
    eprintln!("  🎯 Act 阶段: 过滤和排序...");
    
    let initial_candidate_count = candidates.len();  // 保存候选数量
    let result = pdc_act_optimize(candidates, max_candidates, &config);
    
    let act_time = act_start.elapsed().as_millis();
    let total_time = total_start.elapsed().as_millis();
    
    eprintln!("  ✅ Act 阶段完成: {}ms", act_time);
    eprintln!("🎉 PDCA 完成: 总耗时 {}ms, 最终 {} 个候选\n", total_time, result.len());
    
    // ========== 输出 JSON 格式的性能日志 ==========
    let perf_log = PdcPerformanceLog {
        total_time_ms: total_time,
        plan_time_ms: plan_time,
        do_time_ms: do_time,
        check_time_ms: check_time,
        act_time_ms: act_time,
        candidate_count: initial_candidate_count,
        passed_candidate_count: result.len(),
        candidates: validation_results,
        root_prefix: build_absolute_root_prefix(chain),
        ancestor_chain_summary: Some(build_ancestor_chain_summary(chain)),
        diagnostics: build_diagnostics_info(chain),
    };
    
    // 输出性能日志到 stderr（不干扰正常输出）
    let perf_json = serde_json::to_string_pretty(&perf_log).unwrap_or_default();
    eprintln!("\n📈 === PDCA 性能日志 (JSON) ===");
    eprintln!("{}", perf_json);
    eprintln!("=== 性能日志结束 ===\n");
    
    result
}

/// 构建祖先链摘要
fn build_ancestor_chain_summary(chain: &[AncestorNode]) -> AncestorChainSummary {
    let layers = chain.iter().map(|node| LayerInfo {
        depth: node.depth,
        control_type: node.control_type_name.clone(),
        name: node.name.clone(),
        automation_id: node.automation_id.clone(),
        has_name: !node.name.is_empty(),
        has_automation_id: !node.automation_id.is_empty(),
    }).collect();
    
    AncestorChainSummary {
        length: chain.len(),
        layers,
    }
}

/// 构建诊断信息
fn build_diagnostics_info(chain: &[AncestorNode]) -> DiagnosticsInfo {
    let target = chain.last();
    let root_prefix = build_absolute_root_prefix(chain);
    
    let has_window_prefix = root_prefix.as_ref()
        .map(|p| p.starts_with("//Window"))
        .unwrap_or(false);
    
    let used_desktop_prefix = root_prefix.as_ref()
        .map(|p| {
            p.contains("桌面") || p.contains("Desktop") || p.contains("Program Manager")
        })
        .unwrap_or(false);
    
    let mut suggestions = Vec::new();
    
    if !has_window_prefix {
        suggestions.push("未找到应用窗口级别的 Window 节点，XPath 搜索范围可能是全局的，性能会很差".to_string());
    }
    
    if used_desktop_prefix {
        suggestions.push("使用了桌面级别的节点作为前缀，这会导致全局搜索，建议指定具体的应用窗口".to_string());
    }
    
    if let Some(target) = target {
        if target.name.is_empty() && target.automation_id.is_empty() {
            suggestions.push("目标元素既没有 Name 也没有 AutomationId，很难生成稳定的 XPath".to_string());
        } else if target.name.is_empty() {
            suggestions.push("目标元素没有 Name，建议使用 AutomationId 进行定位".to_string());
        }
        
        if target.automation_id.is_empty() {
            suggestions.push("目标元素没有 AutomationId，Name 属性可能会随语言/状态变化".to_string());
        }
    }
    
    if chain.len() > 15 {
        suggestions.push(format!("祖先链很深（{} 层），可能导致 XPath 过长", chain.len()));
    }
    
    DiagnosticsInfo {
        has_window_prefix,
        used_desktop_prefix,
        target_has_name: target.map(|t| !t.name.is_empty()).unwrap_or(false),
        target_has_automation_id: target.map(|t| !t.automation_id.is_empty()).unwrap_or(false),
        target_has_class_name: target.map(|t| !t.class_name.is_empty()).unwrap_or(false),
        suggestions,
    }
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
    
    eprintln!("[DEBUG] Parsing XPath: {}", xpath);
    eprintln!("[DEBUG] Total steps: {}", parsed.steps.len());
    for (i, step) in parsed.steps.iter().enumerate() {
        eprintln!("[DEBUG]   Step {}: axis={:?}, node_type={:?}, conditions={}", 
            i, step.axis, step.node_type, step.conditions.len());
    }
    
    if parsed.steps.is_empty() {
        return Ok(vec![]);
    }
    
    unsafe {
        // 获取根元素
        let root = automation.GetRootElement()?;
        
        // 检查是否是真正的绝对路径（以 / 开头且第一步是 Child 轴）
        // 真正的绝对路径应该像: /Pane[@Name='...']/Group/TabItem
        // 而不是: //Pane[@Name='...']//TabItem （这仍然是全局搜索）
        let is_absolute_path = !xpath.starts_with("//") && xpath.starts_with("/");
        
        if is_absolute_path && parsed.steps[0].axis == XPathAxis::Child {
            // 使用真正的绝对路径查询 - 逐层精确匹配，不递归遍历
            return find_elements_by_absolute_path(automation, &root, &parsed.steps, 0);
        }
        
        // 对于 // 开头的 XPath 或其他情况，使用递归搜索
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

/// 真正的绝对路径查询 - 逐层精确匹配子元素，不递归遍历后代
/// 
/// 这是性能优化的关键：对于 /A/B/C 这样的路径，我们只：
/// 1. 在根元素的直接子元素中查找 A
/// 2. 在 A 的直接子元素中查找 B  
/// 3. 在 B 的直接子元素中查找 C
/// 
/// 而不是遍历根元素的所有后代来找 A
fn find_elements_by_absolute_path(
    automation: &IUIAutomation,
    context: &IUIAutomationElement,
    steps: &[XPathStep],
    current_step_idx: usize,
) -> Result<Vec<IUIAutomationElement>> {
    if current_step_idx >= steps.len() {
        return Ok(vec![context.clone()]);
    }
    
    // 添加最大深度限制以防止无限递归
    const MAX_DEPTH: usize = 50;
    if current_step_idx > MAX_DEPTH {
        eprintln!("[WARN] Maximum depth exceeded at step {}", current_step_idx);
        return Ok(vec![]);
    }
    
    let step = &steps[current_step_idx];
    let mut results = Vec::new();
    
    eprintln!("[PERF] Step {} (TOTAL STEPS={}): axis={:?}, node_type={:?}, conditions={}", 
        current_step_idx, steps.len(), step.axis, step.node_type, step.conditions.len());
    
    // 绝对路径只支持 Child 轴和 Descendant 轴（用于 // 部分）
    unsafe {
        match step.axis {
            XPathAxis::Child => {
                let step_start = std::time::Instant::now();
                // 只在直接子元素中查找，不递归
                let walker = automation.RawViewWalker()?;
                let mut child_count = 0;
                if let Ok(mut child) = walker.GetFirstChildElement(context) {
                    loop {
                        child_count += 1;
                        
                        // 防止单个层级扫描过多元素
                        if child_count > 1000 {
                            eprintln!("[WARN] Too many children scanned at step {}, breaking", current_step_idx);
                            break;
                        }
                        
                        let type_match = check_node_type(&child, &step.node_type).unwrap_or(false);
                        let cond_match = check_all_conditions(&child, &step.conditions).unwrap_or(false);
                        
                        if type_match && cond_match {
                            eprintln!("[PERF]   Found match at child #{}, will recurse to step {}", child_count, current_step_idx + 1);
                            if current_step_idx == steps.len() - 1 {
                                // 最后一步，直接添加结果
                                eprintln!("[PERF]     This is the last step, adding to results");
                                results.push(child.clone());
                            } else {
                                // 继续匹配下一步
                                let sub_results = find_elements_by_absolute_path(
                                    automation, &child, steps, current_step_idx + 1
                                )?;
                                eprintln!("[PERF]     Recursion returned {} results", sub_results.len());
                                results.extend(sub_results);
                            }
                        }
                        
                        match walker.GetNextSiblingElement(&child) {
                            Ok(next) => child = next,
                            Err(_) => break,
                        }
                    }
                }
                let elapsed = step_start.elapsed().as_millis();
                eprintln!("[PERF] Step {} (Child) completed: {}ms, scanned {} children, found {} results", 
                    current_step_idx, elapsed, child_count, results.len());
            }
            
            XPathAxis::Descendant => {
                let step_start = std::time::Instant::now();
                
                // 关键优化：如果当前步骤是空的 Descendant（node_type=None），
                // 应该直接在后代中查找**下一个步骤**的元素，而不是遍历所有元素匹配空步骤
                if step.node_type.is_none() && step.conditions.is_empty() {
                    eprintln!("[PERF] Step {} is empty Descendant, skipping to next step", current_step_idx);
                    
                    // 检查是否有下一个步骤
                    if current_step_idx + 1 >= steps.len() {
                        // 没有后续步骤，返回当前上下文（不应该发生）
                        return Ok(vec![context.clone()]);
                    }
                    
                    // 直接在当前上下文的所有后代中查找下一个步骤
                    let next_step = &steps[current_step_idx + 1];
                    let walker = automation.RawViewWalker()?;
                    let mut visited_count = 0usize;
                    
                    fn find_next_step_in_descendants(
                        automation: &IUIAutomation,
                        walker: &windows::Win32::UI::Accessibility::IUIAutomationTreeWalker,
                        element: &IUIAutomationElement,
                        next_step: &XPathStep,
                        steps: &[XPathStep],
                        next_step_idx: usize,
                        results: &mut Vec<IUIAutomationElement>,
                        depth: usize,
                        visited_count: &mut usize,
                    ) -> Result<()> {
                        if depth > 50 {
                            return Ok(());
                        }
                        
                        *visited_count += 1;
                        
                        if *visited_count % 1000 == 0 {
                            eprintln!("[PERF]     Descendant scan progress: {} elements visited, {} found", 
                                *visited_count, results.len());
                        }
                        
                        unsafe {
                            // 检查当前元素是否匹配下一个步骤
                            let type_match = check_node_type(element, &next_step.node_type).unwrap_or(false);
                            let cond_match = check_all_conditions(element, &next_step.conditions).unwrap_or(false);
                            
                            if type_match && cond_match {
                                if next_step_idx == steps.len() - 1 {
                                    results.push(element.clone());
                                } else {
                                    let sub_results = find_elements_by_absolute_path(
                                        automation, element, steps, next_step_idx + 1
                                    )?;
                                    results.extend(sub_results);
                                }
                            }
                            
                            // 继续递归搜索
                            if let Ok(mut child) = walker.GetFirstChildElement(element) {
                                loop {
                                    let _ = find_next_step_in_descendants(
                                        automation, walker, &child, next_step, steps,
                                        next_step_idx, results, depth + 1, visited_count
                                    );
                                    
                                    match walker.GetNextSiblingElement(&child) {
                                        Ok(next) => child = next,
                                        Err(_) => break,
                                    }
                                }
                            }
                        }
                        Ok(())
                    }
                    
                    if let Ok(mut child) = walker.GetFirstChildElement(context) {
                        loop {
                            let _ = find_next_step_in_descendants(
                                automation, &walker, &child, next_step, steps,
                                current_step_idx + 1, &mut results, 0, &mut visited_count
                            );
                            
                            match walker.GetNextSiblingElement(&child) {
                                Ok(next) => child = next,
                                Err(_) => break,
                            }
                        }
                    }
                    
                    let elapsed = step_start.elapsed().as_millis();
                    eprintln!("[PERF] Step {} (Descendant-skip) completed: {}ms, visited {} elements, found {} results", 
                        current_step_idx, elapsed, visited_count, results.len());
                } else {
                    // 非空的 Descendant 步骤，正常处理（对于绝对路径中的 // 部分，允许递归搜索）
                    // 例如: /Pane[@Name='X']//Button 表示在 Pane X 内递归查找 Button
                    let walker = automation.RawViewWalker()?;
                    let mut visited_count = 0usize;
                    
                    fn find_descendants(
                        automation: &IUIAutomation,
                        walker: &windows::Win32::UI::Accessibility::IUIAutomationTreeWalker,
                        element: &IUIAutomationElement,
                        step: &XPathStep,
                        steps: &[XPathStep],
                        current_step_idx: usize,
                        results: &mut Vec<IUIAutomationElement>,
                        depth: usize,
                        visited_count: &mut usize,
                    ) -> Result<()> {
                        if depth > 50 {
                            return Ok(());
                        }
                        
                        *visited_count += 1;
                        
                        if *visited_count % 1000 == 0 {
                            eprintln!("[PERF]     Descendant scan progress: {} elements visited, {} found", 
                                *visited_count, results.len());
                        }
                        
                        unsafe {
                            let type_match = check_node_type(element, &step.node_type).unwrap_or(false);
                            let cond_match = check_all_conditions(element, &step.conditions).unwrap_or(false);
                            
                            if type_match && cond_match {
                                if current_step_idx == steps.len() - 1 {
                                    results.push(element.clone());
                                } else {
                                    let sub_results = find_elements_by_absolute_path(
                                        automation, element, steps, current_step_idx + 1
                                    )?;
                                    results.extend(sub_results);
                                }
                            }
                            
                            if let Ok(mut child) = walker.GetFirstChildElement(element) {
                                loop {
                                    let _ = find_descendants(
                                        automation, walker, &child, step, steps,
                                        current_step_idx, results, depth + 1, visited_count
                                    );
                                    
                                    match walker.GetNextSiblingElement(&child) {
                                        Ok(next) => child = next,
                                        Err(_) => break,
                                    }
                                }
                            }
                        }
                        Ok(())
                    }
                    
                    if let Ok(mut child) = walker.GetFirstChildElement(context) {
                        loop {
                            let _ = find_descendants(
                                automation, &walker, &child, step, steps,
                                current_step_idx, &mut results, 0, &mut visited_count
                            );
                            
                            match walker.GetNextSiblingElement(&child) {
                                Ok(next) => child = next,
                                Err(_) => break,
                            }
                        }
                    }
                    
                    let elapsed = step_start.elapsed().as_millis();
                    eprintln!("[PERF] Step {} (Descendant) completed: {}ms, visited {} elements, found {} results", 
                        current_step_idx, elapsed, visited_count, results.len());
                }
            }
            
            _ => {
                // 其他轴不支持在绝对路径中使用
                return Ok(vec![]);
            }
        }
    }
    
    Ok(results)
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
