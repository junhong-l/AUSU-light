# ASUS Light（Windows 桌面版）

ROG 幻 14 GA403WP 的本机灯光控制工具。Rust + Tauri 2 编写的 Windows 桌面程序：后端用 `hidapi` 直接发送 HID 报告，界面跑在内置 WebView2 里。**单个 EXE，不再需要 Node.js、不启动本地服务、不监听任何端口、不常驻后台。**

控制设备为 `VID 0B05 / PID 19B6`，仅适配 GA403WP，不是通用华硕控制器。

## 下载与安装

| 文件 | 用途 |
| --- | --- |
| `ASUS Light_1.0.0_x64-setup.exe` | NSIS 安装包（当前用户安装，不请求管理员权限） |
| `ASUS Light.exe` | 便携版，复制到任意目录双击即可 |

两个文件的 SHA-256 见同目录 `SHA256SUMS.txt`。

### 前置条件

| 项目 | 要求 |
| --- | --- |
| 系统 | Windows 10/11 x64 |
| 运行时 | Microsoft Edge WebView2 Runtime（Windows 11 自带；Windows 10 缺了就按系统提示装一次） |
| 设备 | GA403WP，设备管理器里没有驱动错误或黄色感叹号 |
| 其他软件 | 建议关闭 Windows「动态光效」与 Armoury Crate / G-Helper 的灯光接管，避免多方争抢 |

程序通过 Windows 已有的 HID 驱动访问设备，不安装新驱动，不使用 Zadig 替换键盘驱动，也不调用 ACPI 接口。

## 使用

启动后直接是控制页面，没有本地服务、没有端口、不需要浏览器。

- 键盘：独立开关、RGB 颜色、常亮/呼吸/色彩循环/闪烁、三级亮度、动画速度、睡眠关灯策略。
- 常用颜色：点击加号添加（选色或输入 HEX 色值），选中色块后点减号删除；保留 1–24 个。列表存在网页本地存储里，增删不写硬件。
- A 面 Slash Lighting：独立开关、白光、常亮及六种预设动画、三级亮度、动画间隔。
- 两区分别点「应用」才写硬件；未应用的界面改动不会下发。
- 成功后把选择保存到 `%APPDATA%\com.junhong.asuslight\settings.json`；再次启动只载入选择，**不会自动应用**。
- 「设备与记录」页显示接口识别结果，以及本次会话最近 20 条操作记录。记录里的「已发送」表示协议操作完成，不等于设备已确认亮起。

关闭窗口即退出程序。常规灯效由设备自己保持，退出后不会熄灭。

## 键盘电源策略

「睡眠时关闭键盘灯」默认开启，点击「应用键盘设置」时随灯效一起写入设备，由设备执行，不需要后台进程。关闭该选项表示允许睡眠时亮灯；关闭键盘总开关则禁用所有电源状态下的键盘灯。

该接口写入整组策略，无法可靠读回原策略：开机、关机和其他 Aura 装饰灯区固定关闭，运行时跟随键盘总开关，睡眠时由该选项控制。旧配置缺少该选项时按默认开启处理，不会丢失已有颜色、亮度等设置。

## 安全与实现

- 只枚举并打开 `usage page 0xFF31` 上的 `usage 0x76`（键盘亮度）和 `usage 0x79`（Aura/Slash）两个供应商接口；不访问键盘输入接口和固件更新接口（`0xFF82`）。
- 所有硬件操作在同一互斥锁内串行执行，同一时刻只打开一个接口，用完立即关闭。
- 键盘：`0x5A` / 63 字节亮度 Feature 报告；`0x5D` / 128 字节 Aura 输出报告；键盘电源策略追加 `5D BD 01 <flags> 00 00 00 FF`，运行亮、睡眠灭为 `08`，两者均允许亮为 `28`，总开关关闭为 `00`。
- A 面：`0x5D` / 128 字节 Feature 报告，先查询并保留其余模式槽位再提交选中模式；收到不认识的响应立即中止，不写后续命令。
- 报告超长、写入字节数不符、设备缺失都会中止并记录错误，不把命令回显当作生效或持久性证明。
- 设置只在本机读写，无网络访问、无遥测。

协议核对来源：[G-Helper AsusHid](https://github.com/seerge/g-helper/blob/main/app/USB/AsusHid.cs)、[Aura](https://github.com/seerge/g-helper/blob/main/app/USB/Aura.cs)、[SlashDevice](https://github.com/seerge/g-helper/blob/main/app/AnimeMatrix/SlashDevice.cs)。

## 开发

```bash
# 单元测试：协议字节、设置校验、串行、持久化；使用 mock HID，不碰硬件
cd src-tauri && cargo test

# 本机调界面（Linux 下没有 HID 实现，只能看 UI）
npm run desktop

# 交叉编译 Windows 单文件 exe + NSIS 安装包
# 依赖：cargo-xwin、clang/lld、makensis
./scripts/build-windows.sh
```

产物：

```text
src-tauri/target/x86_64-pc-windows-msvc/release/asus-light.exe
src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/ASUS Light_1.0.0_x64-setup.exe
```

代码布局：

| 路径 | 说明 |
| --- | --- |
| `src-tauri/src/protocol.rs` | HID 协议、设置校验、串行控制器（含 mock 测试） |
| `src-tauri/src/hid.rs` | `hidapi` 后端，仅 Windows 编译；其他平台是明确报错的桩 |
| `src-tauri/src/lib.rs` | 状态、持久化、`read_state` / `apply` 两个命令 |
| `public/` | 前端，Tauri 构建时内嵌进 exe |

## 旧的 Node 版本

仓库里仍保留原来的 Node 实现（`src/lighting.js`、`src/server.js`、`start.cmd`），方便对照协议。前端在浏览器模式下会自动回退到 `fetch('/api/...')`，所以 `npm ci && npm start` 依然可用；桌面版不需要这些文件。

## 未验证的部分

- 交叉编译只证明能编译、能打包；**HID 真实下发效果、WebView2 渲染、安装与升级流程都还没在 Windows 真机上跑过。**
- 基础亮度、键盘变色、A 面常亮在原 Node 版本上由人工观察确认；其他预设模式仍需逐项实测。
- 重启或断电后电源策略是否保留、S4 休眠行为尚未验证。
- 安装包没有代码签名，首次运行可能出现 SmartScreen 提示。
