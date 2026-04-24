# Element Picker

一个强大的命令行工具，使用 Windows UI Automation API 快速获取屏幕坐标处的 UI 元素信息，支持智能 XPath 生成和完整 XPath 1.0 查询。

## ✨ 核心特性

- ⚡ **极速**：直接调用 `ElementFromPoint` API，毫秒级响应
- 🎯 **精确**：基于 Windows UIA，准确识别 UI 元素
- 🧠 **智能 XPath**：PDCA 循环生成最优 XPath，自动验证唯一性
- 🔍 **完整 XPath 1.0**：支持 6 种轴导航、属性条件、XPath 函数
- 📦 **零依赖**：纯 Rust 实现，无外部 XPath 库
- 🔧 **易用**：简洁的命令行接口，支持多种输出格式

## 🚀 快速开始

### 构建

```bash
# Windows
build-cli.bat

# Linux/macOS
chmod +x build-cli.sh
./build-cli.sh
```

### 基本用法

```bash
# 使用坐标获取元素
element-picker --x 500 --y 400

# 使用鼠标位置（延迟 2 秒）
element-picker --cursor --delay 2

# 简写形式
element-picker -c -d 2
```

### 智能 XPath 生成 ⭐

```bash
# 生成最优 XPath 候选（自动验证唯一性）
element-picker --cursor --smart-xpath

# 简写形式
element-picker -c -s
```

**输出示例：**
```
🔄 开始 PDCA 智能 XPath 生成...
  📋 Plan 阶段完成: 5ms, 生成 3 个候选
  🔍 Do 阶段: 开始验证 3 个候选 XPath...
    ✅ 候选 1: //Button[@AutomationId='submit'] (50ms, 找到 1 个元素)
    ⚠️  候选 2: //Button[@Name='提交'] (45ms, 找到 2 个元素)
    ❌ 候选 3: //Button[1] (30ms, 找到 0 个元素)
  ✅ Do 阶段完成: 125ms
  📊 Check 阶段: 计算综合评分...
  🎯 Act 阶段: 过滤和排序...
🎉 PDCA 完成: 总耗时 130ms, 最终 1 个候选
```

### XPath 查询 🔍

```bash
# 通过 AutomationId 查询
element-picker --xpath "//Button[@AutomationId='submitBtn']"

# 使用 contains 函数
element-picker --xpath "//Button[contains(@Name, '提交')]"

# 路径导航
element-picker --xpath "//Window[@Name='MyApp']//Button[@Name='OK']"

# 父元素导航
element-picker --xpath "//Button[@Name='Submit']/parent::Pane"

# 兄弟元素导航
element-picker --xpath "//Button[@Name='Cancel']/following-sibling::Button"
```

**支持的 XPath 特性：**

✅ **6 种轴导航**
- `/` - 子元素 (child)
- `//` - 后代元素 (descendant)
- `/parent::` 或 `/..` - 父元素
- `/ancestor::` - 祖先元素
- `/following-sibling::` - 后续兄弟
- `/preceding-sibling::` - 前置兄弟

✅ **属性条件**
- `@Name='value'` - 名称匹配
- `@AutomationId='value'` - 自动化 ID
- `@ClassName='value'` - 类名
- `@Name!='value'` - 不等于
- `[@Name='A' and @ClassName='B']` - 组合条件

✅ **XPath 函数**
- `contains(@Name, 'text')` - 包含文本
- `starts-with(@Name, 'prefix')` - 前缀匹配
- `ends-with(@Name, 'suffix')` - 后缀匹配

✅ **节点类型**
- `//Button` - 指定控件类型
- `//*` - 任意类型
- 支持所有 Windows UIA 控件类型（Button, Edit, Pane, Window 等 30+ 种）

## 📋 完整命令行参数

```
Options:
  -x, --x <X>              屏幕 X 坐标（像素）
  -y, --y <Y>              屏幕 Y 坐标（像素）
  -c, --cursor             使用当前鼠标坐标（与 --x/--y 互斥）
  -d, --delay <DELAY>      使用鼠标坐标时的延迟秒数 [default: 0]
  -f, --format <FORMAT>    输出格式 [default: json]
                           [possible values: json, csv, text, selector]
  -t, --target-only        只输出目标元素，不包含祖先链
      --compact            JSON 输出时是否压缩（不格式化）
  -s, --smart-xpath        启用智能 XPath 筛选，返回评分最高的候选列表
      --xpath <XPATH>      使用 XPath 查询元素（与 --x/--y/--cursor 互斥）
  -h, --help               打印帮助信息
  -V, --version            打印版本号
```

## 📊 输出格式

### JSON（默认）

```json
[
  {
    "depth": 0,
    "name": "Desktop",
    "class_name": "#32769",
    "control_type_name": "Pane",
    "rect": {
      "left": 0,
      "top": 0,
      "width": 1920,
      "height": 1080
    }
  }
]
```

### CSV

```csv
depth,name,class_name,control_type_name,width,height
0,Desktop,#32769,Pane,1920,1080
```

### Text

```
祖先链（共 3 层）
────────────────────────────────────────
[0] Pane | Desktop | 1920x1080+0,0
  [1] Window | MyApp | 800x600+100,100
    [2] Button | 提交 | 120x40+300,400
```

### Selector

```
# Selector 建议
完整路径: [AutomationId="MainWindow"] > [AutomationId="submitBtn"]

深度   类型     Name      AutomationId    推荐优先级
───────────────────────────────────────────────────
0      Pane     Desktop   -               ★   Type+Index
1      Window   MyApp     MainWindow      ★★★ AutomationId
2      Button   提交      submitBtn       ★★★ AutomationId
```

## 💡 实用示例

### 场景 1：为自动化测试生成选择器

```bash
# 步骤 1: 将鼠标移到目标元素
# 步骤 2: 运行命令（延迟 3 秒）
element-picker -c -d 3 -s

# 步骤 3: 从输出复制推荐的 XPath
# 步骤 4: 在测试脚本中使用
```

### 场景 2：验证元素位置

```bash
# 查询按钮的位置和尺寸
element-picker --xpath "//Button[@AutomationId='submitBtn']"

# 输出：
# 位置和尺寸
#   Left:   300
#   Top:    400
#   Width:  120
#   Height: 40
```

### 场景 3：UI 调试

```bash
# 查找名称包含"搜索"的输入框
element-picker --xpath "//Edit[contains(@Name, '搜索')]"

# 找到按钮的父容器
element-picker --xpath "//Button[@Name='Submit']/parent::Pane"
```

### 场景 4：批量元素采集

```bash
# 获取所有输入框
element-picker --xpath "//Edit" > all_edits.json

# 获取所有按钮
element-picker --xpath "//Button" > all_buttons.json
```

## 🎯 性能优化建议

### 1. 优先使用 AutomationId
```xpath
✅ //Button[@AutomationId='submit']     # 快速、稳定
❌ //Button[contains(@Name, '提交')]    # 较慢、可能不唯一
```

### 2. 限定搜索范围
```xpath
✅ //Pane[@Name='Toolbar']//Button      # 限定区域
❌ //Button                             # 全局搜索，慢
```

### 3. 使用具体类型
```xpath
✅ //Button[@Name='OK']                 # 指定类型
❌ //*[@Name='OK']                      # 扫描所有类型
```

### 4. 避免过深路径
```xpath
✅ //Window[@Name='App']//Button        # 两层
❌ //Window//Pane//Group//Button        # 四层，慢
```

## 🔧 技术细节

### 依赖

- `windows = "0.62"` - Windows API bindings
- `serde` - JSON 序列化
- `serde_json` - JSON 处理
- `clap` - 命令行参数解析

### 智能 XPath 生成策略（PDCA 循环）

**Plan（计划）**：生成多种候选策略
- AutomationId 优先（+3.0 分）
- Name + ControlType（+2.0 分）
- ClassName（+1.0 分）
- 最短路径优化

**Do（执行）**：验证每个候选的唯一性
- 执行 XPath 查询
- 检查是否匹配目标元素
- 统计匹配数量

**Check（检查）**：综合评分
- 唯一性：是否唯一匹配
- 可读性：路径简洁度
- 稳定性：属性稳定性

**Act（优化）**：过滤和排序
- 移除无效候选
- 按评分降序排列
- 返回最佳候选

### XPath 引擎架构

```
XPath 字符串 → XPathParser → ParsedXPath → XPath Engine → IUIAutomationElement
```

**核心组件：**
- `XPathParser` - 递归下降解析器（支持多字节字符）
- `XPathStep` - 步骤表示（轴、节点类型、条件）
- `find_elements_by_absolute_path` - 绝对路径查询（性能优化）
- `find_elements_recursive` - 递归搜索（后代轴）

## ⚠️ 注意事项

1. **坐标系统**：相对于屏幕左上角 (0, 0)
2. **权限要求**：可能需要管理员权限访问某些窗口
3. **参数互斥**：`--xpath` 与 `-x/-y/-c` 不能同时使用
4. **大小写敏感**：XPath 匹配区分大小写
5. **特殊字符**：属性值中的引号需要转义

## 🐛 故障排除

### 问题：找不到元素

- 检查坐标是否在屏幕范围内
- 确认目标窗口是否在最上层
- 尝试使用 `--cursor` 而非固定坐标

### 问题：XPath 返回多个结果

- 添加更多条件缩小范围
- 使用祖先限定：`//Pane[@Name='X']//Button`
- 使用 `--smart-xpath` 生成唯一性高的 XPath

### 问题：编译失败

```bash
# 确保已安装 Rust
rustup install stable

# 清理后重新编译
cargo clean
cargo build
```

## 📈 性能基准

| 操作 | 平均耗时 |
|------|---------|
| 元素捕获 | < 10ms |
| 简单 XPath 查询 | < 50ms |
| 智能 XPath 生成 | 100-300ms |
| 复杂 XPath 查询 | < 200ms |

## 🔮 未来计划

- [ ] XPath 位置谓词 `[1]`, `[last()]`
- [ ] OR 条件支持
- [ ] 更多 XPath 函数
- [ ] 批量元素扫描
- [ ] 导出为多种编程语言格式
- [ ] GUI 界面支持

## 📝 许可证

MIT

---

**提示**：使用 `element-picker --help` 查看完整帮助信息。
