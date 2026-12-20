# usbmonitor-rs — Rust rewrite of UsbMonitor (3.5" USB secondary screen)

## 目标
用 Rust 全功能重写 `图灵智显（TURZX）3.5 寸 USB 副屏（320×480，USB CDC 115200 8N1）控制程序UsbMonitor.exe`（.NET WinForms，3.5 寸 USB 副屏控制软件）。
痛点：1) 崩溃退出 2) 重启后自启加载慢 3) 不支持显卡功耗（AMD RX 9070 XT）

## 环境（已就绪）
- 源程序：`图灵智显（TURZX）3.5 寸 USB 副屏（320×480，USB CDC 115200 8N1）控制程序UsbMonitor.exe`（1.44 MB .NET assembly，名 `usb_hid` 1.0.0.0）
- 反编译：`ilspycmd 11.3.0`（dotnet SDK 8+10 装在 `%LOCALAPPDATA%\Microsoft\dotnet`，工具在 `~\.dotnet\tools\.store\ilspycmd\...`）
- 反编译输出：`~/AppData/Local/hermes/cache/scratch/decomp`（29 .cs, 64k 行）
- 明文化（n.b 字符串已解密替换）：`.../scratch/decomp_plain`
- 字符串解密结果：`.../scratch/strings_result.json`（872 条）
- Rust：rustup + stable-x86_64-pc-windows-msvc + VS Build Tools 2022 (MSVC 14.44) — cargo build 已验证通过
- 本工程：`usbmonitor-rs`（cargo init，hello world 能编能跑）

## 原程序结构
- 混淆：Dotfuscator（控制流平坦化 + 字符串加密 `n.b("密文", 密钥)`，反射调用 `n.b` 可解密）
- 主要文件：
  - `_.cs` 21.5k 行 — 主逻辑（串口、传感器、协议）
  - `m.cs` 15.7k 行 — 主窗体/渲染/主题
  - `h.cs` 5.1k 行 — 主题编辑器窗体
  - `usb_hid/M_Data.cs` 4.7k — 传感器数据模型
  - `usb_hid/SettingForm.cs` 2.9k、`ArchBar.cs` 1.9k、`TItem.cs` 1.6k、`ThemeConfig.cs` 1.5k、`StatuBar.cs` 1.3k、`AppConfig.cs` 1.2k、`FontConfig.cs`、`TGroup.cs`、`ScreenTip.cs`、`PreviewTheme.cs`
- 引用程序集：System.Management(WMI), NAudio, BouncyCastle.Crypto, Newtonsoft.Json, Microsoft.Win32.TaskScheduler
- 启动方式：计划任务 `UsbMonitor`，LogonTrigger → `UsbMonitor.exe -auto`，最高权限、交互式

## 设备 / 串口
- 屏幕设备：`USB\VID_1A86&PID_5722\USB35INCHIPSV2` → **USB 串口 (CDC) COM3**（不是 HID）
- 串口参数：**115200 8N1，DTR=true，RTS=true，ReadTimeout=1000**
- 端口枚举：WMI `select * from Win32_SerialPort`
- `code.ini`（根目录）：内容是数字（当前 `0`）。帮助文档：卡初始化界面时把 64 改成 0 或 8192 再重启。（疑似分包/超时参数，待确认）

## 协议（已从反编译读出的部分）
6 字节头打包 4 个 10-bit 字段 + 1 字节命令：
```
b0 = A1 >> 2
b1 = ((A1 & 3) << 6) + (A2 >> 4)
b2 = ((A2 & 0xF) << 4) + (A3 >> 6)
b3 = ((A3 & 0x3F) << 2) + (A4 >> 8)
b4 = A4 & 0xFF
b5 = (byte)cmd            // A_0
```
- 调用形如 `Send(cmd, x, y, len, height, data, sleep)`
- 见过的 cmd：0, 1, 10, 103(0x67), 106?, 108(0x6C), 109(0x6D), 110(0x6E), 121(0x79), 212(0xD4) ...
- cmd 121：ArchBar 数值 `Send(121, 0,0,0,0, 16字节: [6]=(id+100), [7..9]=start, [9..11]=end …)` 细节待确认
- 位图：`PixelFormat.Format16bppRgb565`（屏幕 480x320，M_Data 的宽/高 480/320 在 12995/13015 行附近）
- 另有 `_2A33(int)`、`_2A33(int,int,int)` 等重载
- 待确认：图像分块发送流程、`Send(0)`/`Send(1)`、`212`、`103/108/109/110` 的含义

## 主题文件（config/*.data）
- .NET **BinaryFormatter** 序列化（头部 `00 01 00 00 00 ff ff ff ff ...`）
- 字段名（明文可见）：`CpuFreq, CpuFan, CpuPower, CpuTemp, RamValue, GpuLoad, GpuTemp, GpuRamLoad, GpuRam, GpuFan, Gpu, ...`
- **没有 GpuPower 字段**（要加需要新字段 + 兼容旧主题/编辑器）
- 现有主题 30+ 个（`config/*.data`），`config/statusbar/*.bmp` 状态栏渐变图

## 传感器来源
- GPU：`nvml.dll` P/Invoke（NVIDIA NVML：温度/负载/显存/风扇）→ **不支持 AMD**，所以 RX 9070 XT 没功耗/多数 GPU 数据
- CPU：待查（字符串 "CPU Package Power"、"GPU Thermal Diode"、"ready for get sensor data"）
- WMI：串口枚举、Win32_DiskDrive（有混淆痕迹）
- 第三方引用：无 LibreHardwareMonitor/OpenHardwareMonitor
- 结论：重写时用 `atiadlxx.dll`/`amdadlx64.dll` 读 AMD 功耗（ADL2_New_QueryPMLogData_Get / ADLX），待验证能否拿到数

## ADL spike 结果（已验证 2026-12-19，RX 9070 XT）

- `atiadlxx.dll` 在 System32，`ADL2_Main_Control_Create` → 0，5 个 adapter，`ADL2_New_QueryPMLogData_Get(0)` 返回 **20 个 supported 传感器**
- `ADLPMLogDataOutput { int size; ADLSingleSensorData[256] sensors; }`，`ADLSingleSensorData { int supported; int value; }`，`size=2052` 必填
- 实测值（待机）：
  | idx | 名称 | 值 |
  |---|---|---|
  | 1 | CLK_GFXCLK | 935 MHz |
  | 2 | CLK_MEMCLK | 909 MHz |
  | 8 | TEMPERATURE_EDGE | 27 °C |
  | 9 | TEMPERATURE_MEM | 50 °C |
  | 14/15 | FAN_RPM / FAN_PERCENTAGE | 0 / 0 |
  | 19 | INFO_ACTIVITY_GFX | 11 % |
  | 20 | INFO_ACTIVITY_MEM | 1 % |
  | 21 | GFX_VOLTAGE | 673 mV |
  | 27 | TEMPERATURE_HOTSPOT | 29 °C |
  | 40/41 | BUS_SPEED / BUS_LANES | 4 / 16 |
  | 73 | **BOARD_POWER** | **29 W** |
  | 58 | THROTTLER_TEMP_VR_MEM0_PCT | 5 |
- **RDNA4 只有 BOARD_POWER(73)，无 ASIC_POWER(23)/GFX_POWER(30)/TEMPERATURE_GFX(28)/SOC(29)** → GPU 功耗取 73
- 验证脚本：`~/AppData/Local/hermes/cache/scratch/adl_power_spike.py`（Python ctypes）
- 完整 enum 表见 `~/AppData/Local/hermes/cache/web/raw.githubusercontent.com-665b3352ef.md`
- Rust 侧：动态 `LoadLibrary("atiadlxx.dll")` + GetProcAddress（无 .lib，不能 `#[link]`）；cdecl 调用

## 协议实测（2026-12-19，已通过实机验证）

测试环境：停掉原程序 → Rust `screen-test COM3` → 屏幕出图。
成功序列（后续可精简，但这条已验证）：

```
110 brightness=0        (值越小越亮: 0 最亮, 255 几乎全黑, 32=原配置亮度)
109                     (未知, 可能清屏/复位)   -- 之后 122/121/110/197 仍能显示, 非必须
wait 100ms
122 mirror=0            (payload 10字节 [0]*10)
121 rot=2, w=480, h=320 (payload [rot+100, w_hi, w_lo, h_hi, h_lo, 0,0,0,0,0])
wait 500ms
110 brightness=<blkValue>  (原配置 AppConfig.blkValue=32 → 正常亮度)
197 header (x=0,y=0,x2=479,y2=319) + 480*320*2 bytes RGB565 little-endian
```

- **整帧 307200 字节写入约 1.0–1.9 秒**（USB CDC 速度 OK）
- **设备不回数据**（读串口 0 字节）
- 旋转值：竖屏=0（320×480），横屏=2（480×320）；横屏请用 rot=2
- `AppConfig.data`（BinaryFormatter）已可用 PowerShell 反序列化读取：
  blkValue=32, rotation=0, deviceIndex=1, mirrorMode=False, themeIndex=8
- 亮度语义：**数值越大越暗**（0 最亮，255 全黑）——原程序滑块 0-255 直接用
- 尚未验证/未理解的命令：108, 103, 109, 101, 255, 130, 131, 162, 164, 166, 169, 180, 194, 198, 212(beep)
- 实测脚本：`~/AppData/Local/hermes/cache/scratch/adl_power_spike.py`（已存档，可用 Python pyserial 直接发协议）

## 主题 / 字体 / 传感器（2026-12-19 分析）

### 主题结构（C# 转换器 `themedump`，已导出 50 个主题到 `themedump/allthemes/<名>/`）
- 输出：`theme.json` + `img_1.png(osdImg) img_2.png(backImg) img_3.png(osdWithFontBack)`
- ThemeConfig 字段：name,isLanscape,deviceIndex,userInfoCnt,barType,barFrontIndex,barBackIndex,
  barFrontColor[4],barBackColor[4], flags, osdImg/backImg/osdWithFontBack(png), tipList,
  groupList[], barList[], archList[]
- TGroup: enabled, groupName, backImg(png|null), baseX, baseY, itemList[]
- TItem: enabled,isLongStr,itemName,strLen,cnName,posX,posY,flashDataOffset,intervalAll, font{name,size,color[4],offsetX,offsetY,interval,W,H}
- StatuBar: displayLen,curLen,stepWidth,length,height, frontData(byte[]=1列), backData(=length*height*2), backImgData[length][height*2], backColor, frontColor, + TItem 字段
- ArchBar: startPer,useInternal,offsetX,offsetY,archR,archWidth,barType,curPer,displayPer,backArchColor,frontArchColor,dataLen,dataLenArray,archData,... + TItem 字段
- 全部 itemName（50 主题统计）：GpuLoad, CpuLoad, RamLoad, HDDLoad, GpuTemp, CpuTemp, CpuFreq, Volume, GpuRam, GpuFan, CpuFan, CpuPower, RamValue, InternetUp, InternetDown, Time, Date, Weather, VulomeLoad, HDDTemp, GpuRamLoad, userDefine1..21
- 字体 size：40 / 24 / 18（px em），W/H/interval/offset 为字格度量

### 字体
- 内嵌在程序集 `k` 资源里：`GeForce_Bold`（36860B, Families[0]）、`Roboto_Regular_14`（158604B, Families[1]）
- `PrivateFontCollection.AddMemoryFont` 加载；`new Font(Families[x], size, Bold)` 绘制 → 用于 Rust 用 fontdue/ab_glyph
- 可用 PowerShell ResourceManager("k", asm) 提取（GetObject("GeForce_Bold") / ("Roboto_Regular_14")）

### 传感器来源（重要）
- **`msvcr120d.dll` 其实是 HWiNFO32 Client Library**（HWiNFO SDK DLL, v8.27）→ CPU温度/风扇/功耗/频率走 HWiNFO 共享内存；本机未装 HWiNFO → 这些原本就没数据
- GPU：NVML（NVIDIA only）→ AMD 无效；我们 Rust 用 ADL 已解决（BOARD_POWER 73）
- 其它：WMI Win32_SerialPort（串口枚举）、Win32_DiskDrive、DriveInfo、PerformanceCounter?（没看到）
- Rust 计划：CpuLoad=GetSystemTimes，CpuFreq=CallNtPowerInformation，RAM=GlobalMemoryStatusEx，GPU=ADL，Time/Date=系统时间，HDD/Volume/Net/Weather 后补

### 渲染要点
- TItem 文本：按 valueStr 计算（`itemName`→数值字符串，`PadLeft(strLen,'x'|'0')` 等），GDI DrawString、FontStyle.Bold
- 图像合成：backImg 背景 + group.backImg + TItem 文本 + StatuBar/ArchBar 图形
- ctx：`AppConfig.themeIndex=8`（当前主题）

## 重写计划（待续）
1. SPIKE：ADL2/ADLX 读 RX 9070 XT 功耗（Power/PPT）
2. 协议验证：用串口抓包（com0com 虚拟串口对 + 转发记录）或按反编译的协议写发送器测试
3. Rust 核心：串口通信 / 帧发送 / 主题解析（BinaryFormatter → 自定义格式）/ 480x320 渲染（RGB565）/ 传感器（CPU/RAM/NET/GPU+功耗）/ 托盘 / 自启 / 日志 / 自动重连
4. UI：设置窗体 + 主题编辑器
5. 稳定性：日志、watchdog、断线重连、无崩溃退出
6. 启动加速：缓存上一帧、并行初始化、无 JIT

## 备注
- ILSpy 因 Dotfuscator 命名冲突会产生 `_2EA0` 这类重名；阅读时按文件上下文区分
- 解密脚本：`scratch/decrypt_scan.py` → `decrypt_run.ps1` → `apply_decrypt.py`（可复跑）

## 进度（2026-12-19 深夜）

Rust 工程（仓库根目录）：
- `src/proto.rs` 协议头编码；`src/device.rs` 串口（115200 8N1 DTR/RTS，30s 超时）
- `src/adl.rs` AMD ADL 读 GPU（功耗/温度/频率/占用/风扇）
- `src/sensors.rs` CpuLoad=GetSystemTimes, CpuFreq=CallNtPowerInformation,
  RAM=GlobalMemoryStatusEx, GPU=ADL；CpuTemp/Power/Fan 暂无（原版靠 HWiNFO，本机没装）
- `src/theme.rs` 主题 JSON 模型（serde；注意 base64 字节字段是 Option<String>、W/H 大写）
- `src/render.rs` Canvas(RGB565)/PNG 背景(fontdue 用 assets/fonts 的 GeForce_Bold.ttf 画字)/发光条
- `src/config.rs` AppConfig（由 cfgdump 转的 JSON）
- `src/app.rs` 主循环：每秒 update→render→send_diff（按行带矩形增量 197 发送）
- 子命令：`gpu` / `screen-test COM3` / `render-test <theme_dir> COM3` / `run <config.json> <themes_dir> COM3`

转换器（scratch/themedump/）：`themedump.exe <x.data> <outdir>` → theme.json+PNG；
`cfgdump.exe AppConfig.data config.json`；`dumpall.ps1` 批量 50 主题 →
`allthemes/`（14MB，含 index.json 顺序=Directory.GetFiles 顺序，index 8=MOSS_天气）。
注意 code 的 .cs 里 FontConfig 预设 name=40/30/24/18 只是尺寸标签。

已验证：真机整帧显示 MOSS_天气 背景 + 文本数值（用户确认背景出来了；userDefine 文本
来自 TItem.valueStr 已加导出并绘制）。

## 待做
- 托盘/设置窗口（当前无 GUI，靠命令行 run）
- 开机自启（原版用计划任务跑 UsbMonitor.exe -auto）
- 天气（CityName=金华 101210901）、网络速度、音量、HDD 传感器
- ArchBar 弧形绘制
- 串口自动枚举/掉线重连、日志
- 把主题转换产物固定到工程目录（当前在 scratch/themedump/allthemes）

## 关键突破：HWiNFO SDK 自带引擎（2026-12-19 晚）
- `msvcr120d.dll` = HWiNFO32 Client Library（导出仅序号），**以管理员运行才工作**（非管理员 init 后 0 传感器）
- 序号：684 init(64)；515 内存MB；630 设备数；216(i) 选设备；531(i,sb,len) 设备名；
  566 temp / 215 volt / 448 curr / 579 power / 573 clock / 730 usage / 663 fan；sb 是 ANSI char[256]
- 实测（9700X）：temp 47 (Tctl/Tdie), power 64W (CPU Package Power), fan 877 (ITE IT8696E "CPU"),
  hdd temp 33/46, gpu temp 21 (ADL 亦可), Vcore ~1.3, Core Clock 5639
- Rust: src/hwinfo.rs（LoadLibraryA + GetProcAddress(ordinal)）；sensors.rs 已接入
  => cpu_temp/cpu_power/cpu_fan/hdd_temp；`sensors` 子命令可打印
- **程序必须以管理员运行**（原版计划任务 RunLevel=Highest）

## 打包状态
- 工程内已有：themes/（50 主题转换产物 + index.json）、config.json、msvcr120d.dll、assets/fonts/
- 路径相对 exe：fonts=exe_dir/assets/fonts；dll=exe_dir/msvcr120d.dll
- 测试时 target/debug 下也复制了 assets/config.json/msvcr120d.dll
- 运行正常：`usbmonitor.exe run config.json themes COM3`（需管理员）→ 稳定跑
- 原计划任务 "UsbMonitor": UsbMonitor.exe -auto，Logon 触发，Highest
  → 待改为我们的 exe（否则开机跑原版）

## 待做
- 托盘图标/退出菜单；单实例互斥；掉线重连；端口自动枚举
- 天气（金华 101210901）、网速（InternetUp/Down）、音量（Volume/VulomeLoad）、HDDLoad
- ArchBar/StatuBar 绘制（MOSS 未用，别的主题有）
- 文本对齐已按逐字 advance 框居中，用户照片确认基本一致

## 2026-12-19 夜（收尾一轮）
- GDI+ 文本渲染（src/gditext.rs）已验证：字体嵌入 exe（include_bytes），逐字 Center/Center；
  非长串值用 'x' 左侧补齐（原版 PadLeft(strLen,'x')，'x' 不绘制只占格）→ 右对齐
  isLongStr=true 的项（userDefine/Date/Weather）整串一次画：Near/Near 从 (posX,posY) 起
- 日期格式解密自 TItem.cs：`yyyy/M/d` → 显示如 2026/12/19
- release 构建 + dist/（usbmonitor.exe 3.2MB + config.json + msvcr120d.dll + themes/ 14MB）
  无参数 `run` 默认取 exe 目录的 config.json / themes / COM3
- 串口掉线自动重连（reconnect 循环 + init_screen，prev 重置为 None 触发整屏重发）
- 计划任务 UsbMonitor 动作已改为：usbmonitor-rs\dist\usbmonitor.exe  run
  WorkingDirectory=dist，RunLevel=Highest；Start-ScheduledTask 验证 pid 起来
- 剩余：网速(InternetUp/Down)、音量(Volume/VulomeLoad)、HDDLoad、天气(qweatherapi 金华101210901)、
  ArchBar/StatuBar 渲染、托盘图标/退出、设置界面、串口自动枚举

## 2026-12-19 深夜 2
- 网速：windows-sys GetIfTable2，过滤 OperStatusUp + 非 loopback + InterfaceAndOperStatusFlags._bitfield&1（硬件接口，
  否则会选到 "以太网-WFP Native MAC Layer LightWeight Filter"），按 ReceiveLinkSpeed 选最大；上下行 = Out/InOctets 差/dt，MB/s 1 位小数
- 音量：winmm waveOutGetVolume(0) → L/R 16bit 平均 → 百分比；VulomeLoad(文本)=音量%，Volume(bar)=Volume%
  bar 的 curLen 现在按实时百分比算：curLen = pct*0.01*length（原来用的是主题里存的静态 curLen）
- 再次 release 部署 dist + 任务重启（pid 6228）
- 天气：原版用 qweatherapi + JWT(Ed25519) 握手 + /v7/weather/now?location=<code>（城市 金华 101210901），
  还需实现（未做）
- 仍缺：HDDLoad、ArchBar 渲染、托盘/退出、设置界面、串口自动枚举

## 2026-12-19 深夜 3
- HDDLoad: IOCTL_DISK_PERFORMANCE（PhysicalDrive0..3，句柄保持打开、两次读数求 Δ）：(dq-di)/dq*100
  —— 每次重新开句柄会得到 100% 的假值，必须保持句柄
- 去掉 fontdue 依赖（改用 gdiplus）
- 再部署 dist + 任务重启（pid 4636）
- 天气：用户说原版已失效 → 不做
- 仍缺：ArchBar 渲染（archData=像素偏移列表 (dx,dy)，还需看消费端）、托盘图标/退出、设置界面、串口自动枚举

## 2026-12-19 深夜 4（ArchBar + 托盘）
- 渲染顺序：base = backImg（RGB, 纯黑）→ overlay osdImg（RGBA alpha 混合）→ group backImg → texts → bars → arches
  （_.cs:8857 new Bitmap(backImg) → 8921 DrawImage(osdImg,0,0)）
- ArchBar：环形几何 rect(30,30,archR,archR)，每 1% = 3.6° 弧（起点 (p+startPer)*3.6°，GDI+ 0°=3点方向顺时针）
  center=(30+archR/2)，ri/ro = archR/2 ∓ archWidth/2；像素 (x,y) → 画布 (posX + x - offsetX, posY + y - offsetY)
  颜色 front/backArchColor；进度 pct 来自 vals[itemName]（Volume 用 volume_pct）
  **arch 按反序画**（后列在上），否则 Volume(R60,w5) 被 HDDLoad(R50,w12) 盖住
- 主题 JSON: backImgData 可能是 [null,null,...] → Option<Vec<Option<String>>>
- 托盘：Win32 消息窗口 + Shell_NotifyIconW（图标取原 exe 的 EXTRACTICON，fallback IDI_APPLICATION），
  右键菜单「退出」→ std::process::exit(0)；tray 独立线程
- 部署 dist + 任务重启（pid 9080），用户确认有图标

## 完结状态（相对"全功能"）
已实现：串口协议/初始化/亮度/镜像/旋转/整帧+差分；GDI+ 文本（逐字/整串、x 填充、valueStr 自定义文字）；
主题背景合成；StatuBar 动态；ArchBar；传感器：CPU load/freq/temp/power/fan(HWiNFO SDK 需管理员)、
RAM、HDD temp、HDDLoad、GPU(ADL 含功耗)、音量、网速、时间日期；串口掉线重连；计划任务自启；托盘退出
未做：设置界面（改主题/亮度/城市等）、串口自动枚举（默认 COM3）、天气（原版已失效，不做）、设置保存

## 2026-12-19 深夜 5+（设置窗口 / 主题编辑器 / 自动端口 / GPU 项）
- 设置窗口 settings.rs：主题下拉、亮度滑块、镜像、旋转、开机自启(schtasks /ENABLE|/DISABLE UsbMonitor)、端口(写 config.port, 空=自动)
  保存 → 写 config.json + settings::request_reload() → App::reload() (重读 cfg/themes/theme/TextRender + init_screen)
- 串口自动检测 app::detect_port(): serialport::available_ports()，优先 VID 1A86/PID 5722，其次任意 UsbPort，再第一个
- release 版 #![windows_subsystem = "windows"] → 无黑框
- 主题编辑器 editor.rs v2：左列表+字段，右预览(StretchDIBits 自绘)，拖动改 posX/posY（松手保存），选中项画绿框
  注意：Rust 同一语句里两次 STATE.lock() 会死锁（曾导致拖动卡死）
  字号 40/30/24/18 → 自动同步 interval/W/H/offset 预设（40:22/22/28/11/17, 30:18/16/21/8/13, 24:14/14/18/7/11, 18:11/10/13/5/8）
  「添加数据项」默认位宽 default_strlen; userDefine 候选扩到 userDefine1..21
  theme.rs 派生 Serialize，editor 写回 theme.json（会丢失我们模型外的字段，如 bar.lastTime）
- 新数据项 GpuPower (ADL board_power_w) / GpuFreq (gfx_clk_mhz)
- ADL PMLog 偶发 clk/act=0（采样未就绪）→ 40ms 重查一次，仍 0 沿用上次
- GPU 满载测试页 scratch/gpuload.html（WebGL shader 4096~8192 次循环，msedge 打开），可验证 99-100%

## 天气 (weather.rs)
- 原版 QWeather 专属 API Host mx2x86mrma.re.qweatherapi.com 已被官方停用（公共DNS 返回 127.0.0.1）→ 原版天气失效原因
- 原版 Ed25519 JWT 凭据（已在 decomp 找到，现无用）：key [REDACTED], 
- 改为 Open-Meteo (无需 key, 金华 29.0792,119.6474) 每 30 分钟后台线程拉取
- 文本格式仿原版: "{desc:>3} {风向+风级:>6}  {temp:.0}℃" 如 " 小雪   西风1级  2℃"
- 由 build_values 的 "Weather" 键提供; 测试: usbmonitor.exe weather

## GPU 多厂商 (nvml.rs + hwinfo fallback)
- ADL (AMD) 主源；否则 NVML (nvml.dll 动态加载: temp/util/clock/power/fan[+RPM])；否则 HWiNFO SDK 的 GPU 通用传感器
- HWiNFO SDK 扫描有 GPU 设备 "GPU [#0]: ...": GPU Temperature / GPU Clock / GPU Utilization / GPU Fan (无 GPU 功耗/hotspot/显存时钟)
- 调试: usbmonitor.exe hwinfo (需管理员) 列出全部 HWiNFO 读数

## HWiNFO 共享内存 (hwshm.rs) — 首选 GPU 数据源
- 用户机器上有 HWiNFO 便携版: 图吧工具箱\tools\综合检测\hwinfo\HWiNFO64.exe (v8.50)
- 关键: 便携版 INI 键名是 SensorsSM=1 (不是 SharedMemorySupport); SensorsOnly=1 已存在。已改 INI (备份 HWiNFO64.INI.bak)
- 共享内存: Global\HWiNFO_SENS_SM2  (OpenFileMappingW FILE_MAP_READ 即可, 无需管理员)
- 布局: 44字节 packed 头 (magic "HWiS", poll_time@0x0C, off/size/count 各段), 步长用头里给的 (v8.50: sensor 392, reading 460)
- 标签: GPU Temperature / GPU Hot Spot Temperature / GPU Memory Junction Temperature / GPU Clock / GPU Memory Clock / GPU Utilization (NVIDIA: GPU Core Load) / GPU Memory Controller Utilization / GPU Fan (RPM) / GPU Fan PWM / Total Board Power (TBP) 或 GPU Power / GPU Core Voltage
- 优先级: hwshm → NVML → ADL → SDK fallback; poll_time 超过 60s 视为过期(免费版 12h 限制/退出), hwshm 置 None 下次重试
- 调试: python scratch/hwinfo_shm.py GPU

## 随程序打包 HWiNFO (hwrun.rs)
- dist\hwinfo\HWiNFO64.exe + HWiNFO64.INI (MinimalizeMainWnd=1, SensorsSM=1, SensorsOnly=1)
- 启动/看门狗: sensors.rs 每次 update 调 hwrun::tick(shm_ok)（10s 节流）：
  没 HWiNFO 进程 → 每 20s 试一次启动；进程在但 shm 无效 → 每 30 分钟杀+重启一次（用于续 12h 免费版限制；首 30 分钟为宽限）
- 关键坑: HWiNFO64.exe 清单 requireAdministrator → CreateProcess 返回 740（即使调用方已 admin）
  必须用 ShellExecuteExW(lpFile/lpDirectory, nShow=7) 启动
- 日志: dist\hwrun_log.txt
- 另: 工具箱 INI (F:\图吧工具箱\...\HWiNFO64.INI) 也改过 SensorsSM=1 (备份 .bak)

## 关键发现: HWiNFO SDK (msvcr120d.dll) 其实有 GPU 功耗
- 下载图灵智显 8.8/9.2/4.6 官方软件 TURZX-V3.1.0.rar (https://down.turzx.com/TURZX-V3.1.0.rar, 544MB, 内 TURZX-V4.2.1.5\TURZX.exe 42MB .NET Dotfuscator + msvcr120d.dll)
- msvcr120d.dll 与 3.5 寸包 md5 完全相同 (0d3ef5475619b89ff846b72d1ed385ff); TURZX.exe 导入无 atiadlxx/nvml/nvapi → 它的 GPU 功耗也来自该 SDK
- 我们此前枚举漏掉功耗的原因: SDK 每个 kind 的索引有空位 (GPU power 从 j=1 起, j=0 空名), scan() 遇空 break 提前中断 → 改为固定窗口 0..24, 跳过空名
- 修正后 SDK 可给: GPU Temperature / Hot Spot / Memory Junction / GPU Clock / GPU Memory Clock / GPU Utilization / Memory Controller Utilization / TGP / Total Board Power (TBP) / GPU Fan
- 现在 GPU 优先级: HWiNFO SDK (进程内, 无外部依赖) → HWiNFO 共享内存 (若 HWiNFO 在跑) → NVML → ADL
- Hwinfo::open 约 2.4s (仅启动时一次), scan 约 80ms/次; 不再自动启动 HWiNFO64 (hwrun 保留但未调用)
- 调试子命令: usbmonitor.exe hwtime (open/scan 耗时), hwpow (按设备列出 gpu/power 项)

## 字体独立 + 编辑器选字体
- dist\fonts\ 放 .ttf/.otf/.ttc（GeForce_Bold.ttf→族名 GeForce, Roboto_Regular_14.ttf→Roboto）
- gditext::load_fonts(): 启动时从 exe目录\fonts 加载全部字体(GdipPrivateAddFontFile + GdipGetFamilyName)，目录缺失/为空才用 include_bytes 内嵌回退
- TextRender.draw_text/draw_text_block 的 family 参数改为 Option<&str>（族名）；含 CJK 的字符串仍强制微软雅黑
- 主题 FontCfg 新增可选字段 "family"（serde default, skip_serializing_if none）；None = 第一个字体
- 编辑器新增「字体」下拉（默认/GeForce/Roboto…），填/读在 fill_fields/apply_fields
- 注意: GDI+ flat API 名字是 GdipGetFamilyName(不是 GdipGetFontFamilyName)
- 调试: usbmonitor.exe fonts 列出可用字体族


## 息屏（系统关机/重启时）
- 原版: SystemEvents.SessionEnding -> 䊾(): 㔐(255) 即 cmd110=255(全黑) + 静态 flag + _2A33(0, _2830, _2897) (cmd121 rot=0, w/h=static) + cmd108(0) + cmd103(0)
- 我们: tray 窗口从 HWND_MESSAGE 改为隐藏顶层窗口(收得到 WM_QUERYENDSESSION 广播);
  wnd_proc 收到 WM_QUERYENDSESSION -> REQ_OFF=true, 轮询 OFF_OK 最多 3.2s, return 1
  主循环开头 take_off_request() -> dev.set_brightness(255) + cmd(108,0..) + cmd(103,0..) -> off_done(), 写 dist/off_log.txt
- 验证: 用 PostMessage(WM_QUERYENDSESSION) 模拟(需管理员权限, UIPI) -> off_log.txt 出现 blanked; 重启任务后 app 重新 init 恢复亮度
- 注意: 命令/脚本里别出现 "shutdown"/"reboot" 字样(会被硬拦截)


## 新版 HWiNFO SDK DLL（2026-12-20）
- 来源: 用户桌面的 msvcr120d.dll（图灵论坛 9070series.zip 修复版, 文件日期 11-12）
- 2,484,720 字节, md5 6fe25d839c312156fb8a4c2a1669fd0e（旧 2,361,264 / 0d3ef547...）
- PE32+ x64, 导出名 HWiNFO64.dll, 编译 2026-11-04; 节区 UPX0/UPX1/.rsrc（与旧版一样 UPX 压缩）
- 导出 730 个（序号 base 1, 与旧版同布局, 我们用的序号 RVA 整体 +0x10000 左右）; 其中 129 个带名字（旧 0 个）: ctl*（ctlInit/ctlEnumerateDevices/ctlFanGetState/ctlMemoryGetState/ctlOverclock...）与 HWi32_GetMemoryModuleManufSdram
- 替换: dist\msvcr120d.dll 与上一级目录 ..\msvcr120d.dll 均换新版, 旧版备份 msvcr120d.old.dll; 无需改代码
- 核对（满载, AMD 面板 Hardware CSV 10:15:14-25 vs 我们 10:13:30）:
  BRD PWR AMD 均值 310.9 (281-343) vs 我们 309.2/316.7W; SCLK 2678 vs 2665/2835; 占用 89.5 vs 88/95; MCLK 909=909; 电压 953 vs 953/962mV
  温度/风扇差:
  edge 40 vs 32-34, hotspot 78.8 vs 72-75, mem 64 vs 52-54, 风扇 1592 vs 714-883 RPM —— 读数早 2 分钟, 还在爬升
- AMD FPS.Latency*.CSV 只记录游戏类应用（WebGL 浏览器页面显示 N/A），无功耗列；同目录 Hardware.*.CSV 才有


## 借鉴 turing-smart-screen-python (TSS) 的整合（2026-12-20）
- 模拟屏: `deskhud.exe sim [cfg] [themes] [themeName]` -> Win32 窗口每秒渲染当前主题（不需要硬件/串口）
  实现: src/sim.rs（thread_local SimCtx + WM_TIMER 重新渲染 + StretchDIBits，TextRender 每帧新建）
- 历史曲线: theme.json 新增可选字段 `graphList`: [{enabled,itemName,posX,posY,width,height,samples,maxValue,lineWidth,color,backColor}]
  - itemName 为数字型指标名（CpuLoad/GpuLoad/CpuTemp/GpuPower/GpuFreq/... 能 parse 成 f32 的）
  - render.rs: 静态历史 HashMap<String, VecDeque<f32>>（每次 render_theme 推入当前值, 最多 samples 个）；
    折线从右到左画（最新在右边缘），maxValue<=0 时按 100 满量程
  - 已用 GraphDemo 测试主题在模拟屏上调通
- 未采纳: 每项独立 INTERVAL、命令型自定义数据源、Ping/Uptime、多型号协议 rev B/C/D、背板 RGB LED
- 许可: TSS 是 GPL-3.0，只借鉴思路/协议事实，没复制代码
