# Windows 离线版 2.6.1

加密内容查看器在显示之前通过 Rust 调用 Windows 的 SetWindowDisplayAffinity，并核对 WDA_EXCLUDEFROMCAPTURE。如果 Windows 拒绝设置，查看器会报告错误并停止打开。建议使用 Windows 10 2004 或更新版本。

此实现参考 [Fedora X11 展示模块](https://github.com/shuizhaodemumu/Don-t-even-think-about-screen-recording) 的使用目标，在 Windows 采用系统提供的窗口接口。保护作用于程序自身的顶层内容窗口。外部 PowerPoint 放映窗口、单独运行的 EXE、音频回环、采集卡和相机拍摄均在保护范围之外。不同录制工具和视频输出后端的结果可能不同。

本机使用独立进程对真实桌面连续取帧。管理员窗口作为对照，5 帧采样均可见；升级后的加密内容 EXE 窗口 affinity 为 0x11，5 帧采样均只显示窗口背后的测试色块。该测试覆盖内容 EXE 窗口，未单独验证授权后 VLC 视频、OBS 或显卡厂商录制工具。Windows 自动测试 29 项通过，3 项需要额外环境的交互测试跳过。

下载 Windows x64 ZIP，解压后运行 Packager.exe。使用新工作台重新打包，或通过 Packager.exe --upgrade 旧内容.exe 新内容.exe 更新既有兼容内容包。
