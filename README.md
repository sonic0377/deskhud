# deskhud

图灵智显（TURZX）3.5 寸 USB 副屏（320×480，USB CDC 115200 8N1）控制程序的 Rust 重写版：
原生 Win32 界面、HWiNFO SDK 传感器、主题编辑器、天气、托盘。

## 功能

- 渲染原版主题（`themes/<名字>/theme.json` + 图片）：分组背景/文字项、进度条、弧形条、OSD 图片；GDI+ 逐字符绘制（Center/Center），与 WinForms 原版对齐；`'x'` 作空占位实现右对齐
- 传感器：CPU 温度/功耗/频率/风扇（HWiNFO SDK `msvcr120d.dll`）、GPU 温度/热点/显存温度/频率/占用/功耗（HWiNFO SDK 优先 → HWiNFO 共享内存 → NVIDIA NVML → AMD ADL）、内存、磁盘、网速、音量、时间日期
- 历史曲线：theme.json 的 `graphList` 可画最近 N 个采样的折线图（借鉴 turing-smart-screen-python 的 LINE_GRAPH）
- 模拟屏：`deskhud.exe sim` 打开一个窗口实时渲染主题，无需连接硬件
- 天气：Open-Meteo（免 key），格式仿原版 ` 晴  北风3级  25℃`
- 串口自动检测（VID `1A86` / PID `5722`），掉线自动重连
- 托盘图标：设置… / 主题编辑器… / 退出
- 设置窗口：主题、亮度、镜像、旋转、天气城市、开机自启（计划任务）、端口
- 主题编辑器：左侧列表 + 实时预览，鼠标拖动改位置；可改文本/坐标/字号/颜色/间隔/位宽/字体/启用；添加数据项（含 GpuPower / GpuFreq / userDefine1..21）；新建主题、设置背景图、删除主题
- 系统关机/重启时向副屏发送息屏序列（亮度 255 → 103 → 108 SCREEN_OFF）

## 构建

需要 Rust（stable-msvc）与 VS Build Tools；运行时为 Windows 管理员权限（HWiNFO SDK 需要）。

```
cargo build --release
```

部署布局（`dist/`）：

```
deskhud.exe       主程序
config.json          配置
msvcr120d.dll        HWiNFO SDK（需自行放置，未随仓库分发）
fonts/*.ttf          可选字体（缺失时使用内嵌回退字体）
themes/              主题（由原版 .data 转换，未随仓库分发）
```

常用子命令：`deskhud.exe run`（默认）、`sensors`、`gpu`、`weather`、`fonts`、`raw 108`、`editor`。

## 文档

- `NOTES.md`：协议逆向、主题格式、HWiNFO SDK 探测、GDI+ 渲染等全部技术笔记

## 说明

- 主题文件格式与原版 `UsbMonitor.exe`（.NET WinForms）的 `.data` 兼容（经 JSON 转换），协议（6 字节帧头：4 个 10-bit 字段 + 命令字节）由逆向得到
- 本项目仅供个人使用；原版程序及 HWiNFO SDK 的版权归各自所有者

## 导入原版主题

deskhud 的渲染模型与原版 UsbMonitor 主题（分组/文本项/进度条/弧形条/背景图/OSD 图）一致，
但原版 `config\*.data`（.NET BinaryFormatter）不能直接读，需要先用 `tools/themedump` 转成 `theme.json`：

```
tools\themedump\build.cmd
tools\themedump\themedump.exe <原版主题.data> <themes 目录>
```

也可以在主题编辑器底部点「导入原版主题(.data)…」直接选文件导入（需要把编译好的 `themedump.exe` + `usb_hid.dll` 放在 exe 同目录或 `tools/themedump/` 下）。

详见 [tools/themedump/README.md](tools/themedump/README.md)。

## 许可

MIT License，见 [LICENSE](LICENSE)。
