@echo off
echo ========================================
echo Element Picker - 智能 XPath 功能演示
echo ========================================
echo.

echo 1. 使用智能 XPath 筛选（需要鼠标指向目标元素）
echo    命令: element-picker --cursor --delay 2 --smart-xpath
echo.
echo 请在 2 秒内将鼠标移到目标元素上...
timeout /t 3 >nul
.\target\release\element-picker.exe --cursor --delay 2 --smart-xpath

echo.
echo ========================================
echo.
echo 2. 使用 XPath 查询元素信息（示例）
echo    命令: element-picker --xpath "//Button[@AutomationId='test']"
echo.
.\target\release\element-picker.exe --xpath "//Button[@AutomationId='test']"

echo.
echo ========================================
echo 演示完成！
echo ========================================
