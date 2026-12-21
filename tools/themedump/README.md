# themedump

把原版 TURZX UsbMonitor 的主题文件（`config\*.data`，.NET `BinaryFormatter` 序列化的 `usb_hid.ThemeConfig`）
转换成 deskhud 的 `themes/<名字>/theme.json` + `img_N.png`。

## 原理

原版 `.data` 是 .NET BinaryFormatter 流，里面带类型名 `usb_hid.ThemeConfig` 等。
`UsbHidStub.cs` 提供了同名同字段的桩类（编译成 `usb_hid.dll`），所以不需要原版 UsbMonitor.exe 就能反序列化；
`Program.cs` 再把对象写成主题 JSON（图片导出为 PNG）。

## 构建（Windows 自带 .NET Framework 4.x 的 csc 即可，不需要 SDK）

```
build.cmd
```

会生成 `usb_hid.dll` 和 `themedump.exe`。

## 使用

```
themedump.exe <主题.data> <themes 目录>
```

例：

```
themedump.exe "I:\35inchNEW\config\MOSS_天气.data" "I:\35inchNEW\deskhub\themes"
```

- 输出 `themes\<文件名>\theme.json` 和 `img_1.png`...
- 自动把主题名追加到 `themes\index.json`（没有就新建）
- 之后打开托盘 → 设置（或主题编辑器）就能选到该主题

## 说明

- 原版主题里 AIDA64 传感器选项、`tipList`（屏保/提示动画）、`osdWithFontBack` 等字段会被忽略或以空输出
- `graphList`（deskhud 的历史曲线扩展）不在此转换范围内
