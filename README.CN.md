> 本仓库 —— [lings03/ds5dongle-config-web](https://github.com/lings03/ds5dongle-config-web)，固件分支
> [lings03/DS5Dongle](https://github.com/lings03/DS5Dongle) 的配套客户端 —— 是一个分支（fork）。
> 原项目由 awalol 开发：[awalol/DS5Dongle](https://github.com/awalol/DS5Dongle)（固件）和
> [awalol/ds5dongle-config-web](https://github.com/awalol/ds5dongle-config-web)（配置网页）。

[English](./README.md)

## 特色功能

本分支把配置网页做成了 Windows 桌面客户端，并补上了网页做不到的事：

- **自动连接** —— 不用每次授权设备；手柄一开机，客户端就能找到适配器。
- **常驻托盘** —— 可开机自启，显示手柄电量；连接、断开、电量不足、充满时在屏幕角落弹出提示，不会抢走游戏的焦点。
- **游戏配置** —— 只在指定游戏运行期间把手柄呈现为另一种型号（DualSense ↔ DualSense Edge）；指定的游戏或
  应用处于前台时，使用另一套按键映射或快捷键。需要配合 [lings03/DS5Dongle](https://github.com/lings03/DS5Dongle)
  的固件。
- **重新设计的界面** —— 修改先暂存、统一保存；需要重新连接 USB 才生效的设置会明确标出；提供中文、英文、法文、
  俄文，支持浅色和深色。

| | |
| :---: | :---: |
| **概览** —— 电量、信号、电脑看到的型号 | **游戏配置** —— 按游戏设置型号和映射 |
| ![概览](docs/screenshots/zh/overview.png) | ![游戏配置](docs/screenshots/zh/profiles.png) |
| **按键映射** —— 重新映射任意按键 | **快捷键** —— 把手柄按键变成键盘键和多媒体键 |
| ![按键映射](docs/screenshots/zh/buttons.png) | ![快捷键](docs/screenshots/zh/shortcuts.png) |
| **适配器** —— 全部固件设置 | **设置** —— 启动、托盘和通知 |
| ![适配器](docs/screenshots/zh/dongle.png) | ![设置](docs/screenshots/zh/settings.png) |

**下载**：从 [latest release](../../releases/latest) 获取安装包。每次推送都由 GitHub Actions 自动构建，并替换这
唯一的一个 release。版本号的格式是 `<上游版本号>-lings.<N>`：前半部分是本分支所基于的上游版本，`N` 是本分支
领先上游的提交数。例如 `0.8.1-lings.40` 表示上游 `0.8.1` 加上我们的 40 个提交。

构建方法、开发用的模拟手柄和代码结构见 [docs/desktop-client.md](docs/desktop-client.md)（英文）。同一套界面
仍然可以在 Chrome / Edge 里通过 WebHID 运行（`bun run dev`），只是没有托盘、通知和游戏配置。

---

# DS5Dongle-Config-Web

## 致谢

- [daidr/dualsense-tester](https://github.com/daidr/dualsense-tester)

All code were written by GPT-5.5 xhigh

> 上面这一行是原作者对原配置网页的说明。本分支的桌面客户端、重新设计的界面和游戏配置是另行编写的。

DS5Dongle v0.8.1 的网页配置


## 开发

```sh
bun install --frozen-lockfile
bun run dev
bun test
bun run build
```

## 键盘按住映射

快捷键编辑器支持**按住跟随**和**组合键跟随**（原网页英文版中叫 **Hold to press** 和
**Hold chord to press**）。这两种模式跟随按键的物理状态，而不是发出一次定时的按键脉冲。它们只支持键盘按键和
修饰键；从手柄录入时，在单键和双键触发之间切换会保留按住模式。

需要先启用键盘接口（或唤醒功能）并重新连接 USB。固件必须包含 `ENABLE_WAKE_HID` 并支持
`SHORTCUT_FLAG_HOLD`（报文 `0xFB` 中的 `0x02`）。较旧的固件会禁用按住类型的槽位；回读校验会报告这种不一致。
已有的单击/双击快捷键和 63 字节的布局保持不变。手柄本身的按键输出仍然有效，除非在“按键映射”页面里把对应的
按键禁用。

测试覆盖协议往返、无效组合、手势/录入的状态转换、编辑器以及四种语言。实机验证仍需另行进行。

## 保持修饰键 / Keep modifiers held

在快捷键编辑器里选择**组合键跟随**（English: **Hold chord**），然后打开**保持修饰键**
（English: **Keep modifiers held**）。关闭它会恢复标准的双键按住行为。

1. 指定 **A：保持修饰键**和 **B：控制普通键**，例如 L1 和 R1。
2. 至少选择一个修饰键和一个普通键，例如 Alt + Tab。
3. 保存到设备。两个按键不分先后同时按住即可激活该映射。保持按住 A，反复点按 B；松开 A 结束。

单独按任一按键都不会触发该映射。B 跟随按下/松开的状态，包括按住普通键不放。A 和 B 的角色由各自的选择框决定。
从手柄录入时，先按 A 再按 B，然后再一起松开。只录入一个按键会保留原有配置。

该模式使用现有 7 字节快捷键槽位中的标志 `0x04`，需要更新后的固件。它不能与双击、其他按住标志、多媒体输出，
或者只有修饰键/只有普通键的输出组合使用。回读校验会在保存到 Flash 之前检测出不支持的固件。其他显式配置的
按住映射保持独立，手柄原本的按键输出仍然有效。

运行 `bun test` 可以进行协议、录入、回读校验和四种语言（英文、中文、法文、俄文）的检查。用 `bun run dev`
进行交互式调试，用 `bun run build` 进行生产构建。
