# Windows 离线授权版 2.6.2

2.6.2 将桌面捕获保护扩展到本地 PowerPoint 放映和带 DLL 的 Windows 程序。打包和签发流程沿用 2.6.1。PPT 仍由接收端安装的桌面版 Microsoft PowerPoint 放映。

## 下载与升级

1. 从 [v2.6.2 发布页](https://github.com/shuizhaodemumu/Encrypt-your-digital-assets/releases/tag/v2.6.2) 下载 Windows x64 ZIP，解压后打开 `Packager.exe`。
2. 导入 PPT 或主 EXE。打包应用前，将主 EXE、DLL 和资源整理到独立文件夹，输出位置选在这个文件夹之外。照常生成内容 EXE 并签发设备绑定的 LIC。
3. 已发出的兼容内容包可以更新查看器。下面的命令会生成一个新的 EXE，升级时程序会核对加密载荷的哈希。将新 EXE 发给接收者，旧 EXE 会继续使用原来的查看器。

```powershell
.\Packager.exe --upgrade ".\旧课件.exe" ".\新版课件.exe"
```

## 受保护显示

- **PowerPoint**。授权后，控制进程先在专用 Windows 桌面运行空白放映，确认位置后才打开真实课件。已有只读打开、保存拦截、授权租约和临时文件清理逻辑继续生效。用户在全屏窗口操作放映，方向键翻页，Esc 退出。
- **EXE 和 DLL**。主程序及其依赖在独立桌面启动。显示线程仅选择属于本次 Job Object 的应用窗口，用户可以在普通大小的受保护窗口里点击和使用键盘。关闭此窗口、关闭授权程序或授权到期会结束该程序会话。
- **Windows 显示接口**。程序先设置并读回 `WDA_EXCLUDEFROMCAPTURE`，通过后才显示画面。独立桌面的窗口通过 `PrintWindow` 提供图像，帧在内存中传递。此版本无需向 Office 注册加载项。建议使用 Windows 10 2004 或更新的 Windows 桌面系统。[Microsoft 窗口显示保护说明](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowdisplayaffinity)

## 验证与兼容范围

本机通过正式构建的工作台打包、导出设备请求、签发并导入 LIC，再用 FFmpeg 的 Windows GDI 桌面捕获在前台窗口中央连续取样。对照区域使用已知颜色的背景。每个用例取 24 帧。

| 用例 | 交互及源画面 | 录制结果 |
| --- | --- | --- |
| PowerPoint 双页课件 | 验证第一页灰色，按右方向键后源放映画面变为蓝色，Esc 正常退出 | 24 帧均为窗口背后的背景色 |
| Windows Forms 主 EXE 和单独 DLL | 程序加载配套 DLL，收到了透传的鼠标点击和 A 键 | 24 帧均为窗口背后的背景色 |

Rust 自动测试 30 项通过，3 项需要专门环境的测试按默认配置跳过。另用 2.6.1 生成的 PPT 内容包验证了查看器升级。

桌面录制结果取决于录制接口。OBS 各捕获源、显卡厂商录制工具和外置采集设备未纳入本次测试。此功能保护本机交互桌面上的显示，系统音频、相机拍摄、具备本机控制权限的专门取帧工具仍在保护范围之外。第三方程序需要能在独立桌面运行并提供窗口图像，独占全屏、GPU 专用绘制、跨进程复用已有窗口、IME、复杂快捷键和拖放需使用目标应用验收。
