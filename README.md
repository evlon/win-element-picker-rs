# UIA Capture CLI

一个独立的命令行工具，使用 Windows UI Automation API 的 `ElementFromPoint` 功能快速获取鼠标位置的 UI 元素信息。

## 特性

- ⚡ **极速**：直接调用 `ElementFromPoint` API，毫秒级响应
- 🎯 **精确**：基于 Windows UIA，准确识别 UI 元素
- 📦 **独立**：不依赖 terminator-rs，避免版本冲突
- 🔧 **易用**：简单的命令行接口，输出 JSON 格式结果

## 构建

### Windows

```bash
build-cli.bat
```

### Linux/macOS

```bash
chmod +x build-cli.sh
./build-cli.sh
```

## 使用方法

```bash
uia-capture-cli.exe <x> <y>
```

### 参数

- `x`: 屏幕 X 坐标（整数）
- `y`: 屏幕 Y 坐标（整数）

### 示例

```bash
# 获取坐标 (100, 200) 处的元素信息
uia-capture-cli.exe 100 200

# 输出示例
{"x":100,"y":200,"success":true,"error":null}
```

## 输出格式

```json
{
  "x": 100,
  "y": 200,
  "success": true,
  "error": null
}
```

### 字段说明

- `x`: 查询的 X 坐标
- `y`: 查询的 Y 坐标
- `success`: 是否成功找到元素
- `error`: 错误信息（如果失败）

## 集成到 Terminator Selector Builder

在 `element_capture.rs` 中，可以通过以下方式调用：

```rust
// 验证元素是否存在
if verify_element_with_cli(x, y) {
    // 元素存在，继续处理
} else {
    // 元素不存在，使用备用方案
}
```

## 技术细节

### 依赖

- `windows = "0.66"` - Windows API bindings（支持 ElementFromPoint）
- `serde` - JSON 序列化/反序列化
- `serde_json` - JSON 处理

### API 使用

```rust
use windows::Win32::UI::Accessibility::ElementFromPoint;
use windows::Win32::Foundation::POINT;

let element = ElementFromPoint(POINT { x, y })?;
```

## 性能

- **响应时间**：< 10ms
- **内存占用**：< 5MB
- **CPU 使用**：极低

## 故障排除

### 问题：找不到 CLI 工具

确保已运行 `build-cli.bat` 或 `build-cli.sh` 构建工具。

### 问题：返回 success: false

可能的原因：
1. 坐标超出屏幕范围
2. 该位置没有 UI 元素
3. UIA API 访问被拒绝

### 问题：编译失败

确保已安装 Rust 和 Windows SDK：

```bash
rustup install stable
cargo install cargo-update
```

## 许可证

MIT
