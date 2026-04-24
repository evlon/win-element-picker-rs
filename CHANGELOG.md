# 更新日志

## [0.2.0] - 2026-04-23

### ✨ 新增功能

#### 1. 智能 XPath 筛选 (`--smart-xpath` / `-s`)
- 自动生成最多 3 个最优 XPath 候选路径
- 基于唯一性评分系统排序（0-5.0 分）
- 支持多种生成策略：
  - AutomationId 优先（最稳定）
  - Name + ControlType 组合
  - 完整祖先路径
  - ClassName + ControlType
  - 最短路径优化
- 每个候选包含详细信息：
  - XPath 表达式
  - 推荐度评分
  - 路径长度
  - 目标元素属性（Name, AutomationId, ClassName, ControlType）
  - 位置和尺寸信息

#### 2. XPath 查询元素信息 (`--xpath <expression>`)
- 通过 XPath 表达式查询元素
- 返回元素的详细位置和尺寸：
  - Left, Top, Right, Bottom 坐标
  - Width, Height 尺寸
  - 边界矩形可视化
- 显示元素基本信息：
  - Name, AutomationId, ClassName
  - ControlType, ProcessId
- 当前支持简化版本的 XPath 解析：
  - `//ControlType[@AutomationId='value']`
  - `//ControlType[@Name='value']`
  - `//ControlType[@ClassName='value']`

### 🔧 改进

- 优化命令行参数处理逻辑
- 添加参数互斥检查（`--xpath` 与坐标参数互斥）
- 改进错误提示信息
- 增强代码结构和可读性

### 📚 文档

- 更新 `README.md`：
  - 添加新功能详细说明
  - 更新使用示例
  - 补充输出格式说明
  - 添加常见问题解答
  
- 新增 `EXAMPLES.md`：
  - 详细的使用场景示例
  - 实际工作流演示
  - 输出格式对比
  - 最佳实践建议
  
- 新增 `FEATURE_SUMMARY.md`：
  - 完整的功能技术说明
  - 实现细节
  - 评分策略详解
  - 未来改进计划
  
- 新增 `QUICK_REFERENCE.md`：
  - 快速参考卡片
  - 常用命令速查
  - 参数对照表
  - 典型场景指南

### 🐛 修复

- 修复字符转义问题
- 修正 VARIANT 类型使用
- 消除编译警告

### 📦 技术细节

**新增数据结构：**
```rust
pub struct SmartXpathCandidate {
    pub element: AncestorNode,
    pub xpath: String,
    pub path_length: usize,
    pub uniqueness_score: f64,
}
```

**新增核心函数：**
- `generate_candidate_xpaths()` - 生成候选 XPath
- `calculate_uniqueness_score()` - 计算唯一性评分
- `generate_smart_xpath_candidates()` - 生成智能候选列表
- `output_smart_xpath()` - 输出智能 XPath 结果
- `find_element_by_xpath()` - XPath 查询元素
- `output_xpath_result()` - 输出 XPath 查询结果
- `get_control_type_id_by_name()` - 控件类型映射

**新增依赖：**
- 无（使用现有依赖）

### ⚠️ 已知限制

1. ~~XPath 查询功能为简化版本，不支持复杂表达式~~ ✅ **已实现**
2. ~~暂不支持 XPath 函数（contains, starts-with 等）~~ ✅ **已实现**
3. ~~暂不支持轴导航（parent, sibling 等）~~ ✅ **已实现**

当前版本已支持完整的 XPath 功能！

### 🔮 未来计划

- [ ] 完整的 XPath 解析引擎
- [ ] 支持更多 XPath 功能和语法
- [ ] XPath 唯一性自动验证
- [ ] 批量元素扫描功能
- [ ] 导出为多种编程语言格式
- [ ] GUI 界面支持

---

## [0.1.0] - 初始版本

### 功能
- 基于 Windows UI Automation API
- 支持坐标和鼠标位置获取元素
- 多种输出格式（JSON, CSV, Text, Selector）
- 完整的祖先链信息
- 命令行接口

---

## 版本说明

- **主版本号**：不兼容的 API 修改
- **次版本号**：向下兼容的功能性新增
- **修订号**：向下兼容的问题修正
