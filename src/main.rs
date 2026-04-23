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

/// Windows UI Automation - 获取指定坐标的 UI 元素及其祖先链
///
/// 用于构造自动化 Selector，适合大模型分析 UI 结构。
///
/// 示例:
///   element-picker --x 500 --y 400
///   element-picker --x 500 --y 400 --format json
///   element-picker --x 500 --y 400 --format csv
///   element-picker --cursor --format json
///   element-picker --cursor --delay 3
#[derive(Parser, Debug)]
#[command(
    name = "element-picker",
    version = "0.1.0",
    author,
    about = "获取 Windows 屏幕坐标处的 UI 元素祖先链，输出结构化数据用于构造 Selector",
    long_about = None,
)]
struct Cli {
    /// 屏幕 X 坐标（像素，相对屏幕左上角）
    #[arg(long, short = 'x', conflicts_with = "cursor")]
    x: Option<i32>,

    /// 屏幕 Y 坐标（像素，相对屏幕左上角）
    #[arg(long, short = 'y', conflicts_with = "cursor")]
    y: Option<i32>,

    /// 使用当前鼠标坐标（与 --x/--y 互斥）
    #[arg(long, short = 'c', conflicts_with_all = ["x", "y"])]
    cursor: bool,

    /// 使用鼠标坐标时的延迟秒数（配合 --cursor 使用）
    #[arg(long, short = 'd', default_value = "0")]
    delay: u64,

    /// 输出格式
    #[arg(long, short = 'f', value_enum, default_value = "json")]
    format: OutputFormat,

    /// 只输出目标元素，不包含祖先链
    #[arg(long, short = 't')]
    target_only: bool,

    /// JSON 输出时是否压缩（不格式化）
    #[arg(long)]
    compact: bool,
}

#[derive(ValueEnum, Clone, Debug)]
enum OutputFormat {
    /// JSON 格式（默认，适合大模型/程序解析）
    Json,
    /// CSV 格式（表格查看）
    Csv,
    /// 简洁文本（人类阅读）
    Text,
    /// Selector 建议（直接输出可用的 selector 路径）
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

    // 确定坐标
    let (x, y) = if cli.cursor {
        if cli.delay > 0 {
            eprintln!("等待 {} 秒，请将鼠标移到目标元素...", cli.delay);
            std::thread::sleep(std::time::Duration::from_secs(cli.delay));
        }
        unsafe {
            let mut p = POINT::default();
            GetCursorPos(&mut p)?;
            eprintln!("鼠标位置: ({}, {})", p.x, p.y);
            (p.x, p.y)
        }
    } else {
        match (cli.x, cli.y) {
            (Some(x), Some(y)) => (x, y),
            _ => {
                eprintln!("错误：请指定 --x 和 --y，或使用 --cursor");
                std::process::exit(1);
            }
        }
    };

    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let automation: IUIAutomation =
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;

        let element = automation.ElementFromPoint(POINT { x, y })?;
        let walker = automation.ControlViewWalker()?;

        let mut chain = build_ancestor_chain(&element, &walker)?;

        if cli.target_only {
            let target_depth = chain.len() as i32 - 1;
            chain = chain
                .into_iter()
                .filter(|n| n.depth == target_depth)
                .collect();
        }

        match cli.format {
            OutputFormat::Json => output_json(&chain, cli.compact),
            OutputFormat::Csv => output_csv(&chain),
            OutputFormat::Text => output_text(&chain),
            OutputFormat::Selector => output_selector(&chain),
        }
    }

    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("错误: {:?}", e);
        std::process::exit(1);
    }
}
