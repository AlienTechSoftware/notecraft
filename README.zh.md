<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <b>中文</b> · <a href="README.ru.md">Русский</a> · <a href="README.ja.md">日本語</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.ar.md">العربية</a> · <a href="README.hi.md">हिन्दी</a> · <a href="README.ko.md">한국어</a> · <a href="README.nl.md">Nederlands</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a> · <a href="README.he.md">עברית</a> · <a href="README.ur.md">اردو</a>
</p>


<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-dark.png">
    <img alt="NoteCraft。一个面向本地文件、按你的方式同步的干净重写版 OneNote。" src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <sub>加入我们的社区：<a href="https://discord.gg/KZfCj8SDr">NoteCraft Discord</a>。NoteCraft 是独立的第三方开源项目。它与 ArtCraft、<a href="https://getartcraft.com/">getartcraft.com</a> 或其 <a href="https://discord.com/invite/artcraft">ArtCraft Discord</a> 没有关联，也未获得其认可或赞助。</sub>
</p>

<p align="center">
  <b>一个面向本地文件、按你的方式同步的干净重写版 OneNote。</b>
</p>

<p align="center">
  NoteCraft 是一个开源的、干净重写的 OneNote 笔记本体验。它把笔记本、分区、页面、图片和附件保存为你设备上普通的文件夹和文件。你可以用自己信任的工具选择同步和备份方式，无需 NoteCraft 服务器或账户。
</p>

<p align="center">
  <a href="https://notecraft.cloud/"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/try-notecraft-badge.png" alt="试用 NoteCraft！" height="40"></a>
  <br>
</p>

<p align="center">
  <a href="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml"><img alt="main 分支的 CI 状态" src="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/AlienTechSoftware/notecraft/releases/latest"><img alt="最新版本，从 GitHub 读取" src="https://img.shields.io/github/v/release/AlienTechSoftware/notecraft?style=flat-square&color=3b5bdb&label=latest%20release"></a>
  <a href="docs/coverage.json"><img alt="Windows 上的行覆盖率，来自 docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.windows&label=coverage%20%C2%B7%20windows&color=2f9e44&style=flat-square&cb=2"></a>
  <a href="docs/coverage.json"><img alt="Linux 上的行覆盖率，来自 docs/coverage.json" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.linux&label=coverage%20%C2%B7%20linux&color=2f9e44&style=flat-square&cb=2"></a>
  <img alt="使用 Rust 编写" src="https://img.shields.io/badge/written%20in-Rust-2b47b5?style=flat-square&logo=rust&logoColor=white">
  <img alt="可在 Windows 和 Linux 上运行" src="https://img.shields.io/badge/runs%20on-Windows%20%26%20Linux-3b5bdb?style=flat-square">
  <img alt="采用 MIT 或 Apache-2.0 许可，二选一" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-3b5bdb?style=flat-square">
  <img alt="可通过命令行、控制通道和 MCP 服务器驱动" src="https://img.shields.io/badge/agents-CLI%20%C2%B7%20control%20channel%20%C2%B7%20MCP-3b5bdb?style=flat-square">
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="NoteCraft 窗口顶部有紫色标题栏，包含快速访问工具栏、页面标题和标签名称，功能区打开了「开始」标签。左侧的树状图显示两个笔记本：蓝色的「我的笔记本」下有橙色的「工作」分组，以及青绿色的「想法」分区。选中的页面「格式想法」以标题开头，接着是带勾选框的清单、编号列表、引文、表格和一个公式。它的格式和保存状态显示在状态栏中。" width="100%">
  <br><sub><b>示例笔记本。</b>功能区、彩色的笔记本和分区，以及一个用阅读时使用的字体书写的页面。</sub>
</p>

<p align="center">
  <a href="#功能演示">功能演示</a> ·
  <a href="#为什么选择-notecraft">为什么选择 NoteCraft</a> ·
  <a href="#目前可用的功能">目前可用的功能</a> ·
  <a href="#快速开始">快速开始</a> ·
  <a href="#下载">下载</a> ·
  <a href="#笔记如何存储">笔记如何存储</a> ·
  <a href="docs/how-to">操作指南</a> ·
  <a href="#供代理和脚本使用">供代理和脚本使用</a> ·
  <a href="#架构">架构</a> ·
  <a href="#如何测试">如何测试</a> ·
  <a href="#状态与缺失功能">状态</a> ·
  <a href="#致谢与许可">致谢与许可</a>
</p>

## 功能演示

使用 `cargo build -p notecraft --features voice` 可以启用可选的本地听写功能。
使用你自己的 whisper-cli 和模型，检查转录文本，然后用常规的撤销和自动保存功能插入。
参见[听写设置与限制](docs/how-to/dictate.md)。
该功能默认关闭。硬件、模型以及 Windows 和 macOS 上的语音验收尚未验证。

下面每张图片都是 NoteCraft 本身，由其自己的测试工具在屏幕外绘制（`cargo xtask screenshots`），而不是模拟图。

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/ribbon-home.png" alt="功能区的开始标签，包含剪贴板、基本文本、样式、标签、电子邮件和会议等组；样式框预览标题 1 和标题 2，标签框显示待办和重要" width="100%"><p align="center"><sub><b>开始。</b>Office 风格的功能区：分组、样式和标签库，以及尚未实现的控件会明确说明。</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/tags.png" alt="名为「旅行」的页面，有两个待办框（一个已勾选），以及五行带标签的文字：重要用星标，问题用问号，想法用灯泡，还有电话和地球图标" width="100%"><p align="center"><sub><b>标签。</b>待办、重要、问题、想法等，以纯文本形式写入页面，并以你熟悉的标记显示。</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/equations.png" alt="一页公式：行内的分数和平方根与文字排列在一起，两个独立公式（求根公式和带积分的求和）绘制在有底色的框中" width="100%"><p align="center"><sub><b>公式。</b>原生绘制的 TeX 子集：分数、根式、求和、积分和可缩放的括号。</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/dark-default.png" alt="同一窗口使用默认深色主题：深色背景、浅色文字和紫色强调色" width="100%"><p align="center"><sub><b>14 个主题。</b>浅色和深色，每种有七种强调色，每个颜色都经过测试检查对比度。</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/file-screen.png" alt="文件界面列出两个带彩色封面的笔记本、每个笔记本所在的文件夹、一个「打开文件夹」按钮，以及说明在线笔记本尚未实现的提示" width="100%"><p align="center"><sub><b>文件。</b>你的笔记本以及它们在磁盘上的位置。未实现的功能会明确说明，而不是隐藏。</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/html-page.png" alt="按阅读效果显示的 HTML 页面：标题、粗体和斜体文字、链接、项目符号列表、待办行、表格、引文、行内公式，以及绘制为相连方框的 Mermaid 图。导航中显示嵌套的子页面。" width="100%"><p align="center"><sub><b>两种格式。</b>页面可以是 HTML 或 CommonMark；编辑器和外观相同，文件保留自己的格式。</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/page-source.png" alt="页面源代码视图：左侧是页面的文件列表，包括 index.md 和 assets/koala.png；右侧是整个页面文件的文本，其头部包含 id、标题、顺序和日期，上方是 Markdown 正文" width="100%"><p align="center"><sub><b>页面内部。</b>页面所拥有的文件，以及每个文件的内容：整个页面文件，包括头部和正文，可供阅读和编辑。</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/diagrams.png" alt="一个页面，其中两个 Mermaid 图在原位绘制：按格式统计页面的饼图，以及按月统计页面的柱状和折线图，使用主题颜色" width="100%"><p align="center"><sub><b>图表。</b>页面中的 Mermaid 源代码，在原位绘制；点击即可编辑：流程图、时序图、饼图、柱状图和折线图等。</sub></p></td>
</tr>
</table>

## 为什么选择 NoteCraft

- **你的笔记就是文件。** 笔记本是一个文件夹。页面是 `index.html` 或 `index.md`，其图片放在旁边。
  你可以用任何编辑器打开、用 grep 搜索、放入 git，或者删除这个应用。
- **你可以看到内部。** OneNote 的分区是一个二进制文件，文本编辑器只会显示乱码。NoteCraft 的页面源代码视图
  列出页面拥有的每个文件，并显示每个文件的内容：页面文本及其头部、绘图、图片，让你无需依赖他人的说法就能检查笔记里有什么。
  参见[查看页面内部](docs/how-to/look-inside-a-page.md)。
- **同步由你掌控。** 把笔记本放进 OneDrive、Google Drive、Dropbox、kDrive、Nextcloud、ownCloud、Syncthing 或 iCloud 已经在监视的文件夹里。在 Windows、macOS 和 Linux 上，文件 > 新建 和 文件 > 打开 会为你找到 OneDrive、Google Drive、Dropbox、kDrive、Nextcloud、ownCloud 和 iCloud 文件夹。找不到的文件夹（例如 Syncthing 的，或 Android 上同步应用保存的文件夹）可用「浏览」打开。没有 NoteCraft 服务器，也不需要账户。
- **没有层级限制。** 笔记应用通常把子页面限制在一级或三级，因为它们的文件格式就是这样规定的。这里页面就是文件夹，
  因此页面可以按需无限嵌套。
- **熟悉。** Office 风格的功能区、文件界面、彩色的笔记本和分区、标签、待办框，以及可以直接书写的页面。无需学习新东西。
- **快速且小巧。** 一个 Rust 二进制文件，通过 [egui](https://github.com/emilk/egui) 使用 GPU 渲染。
  没有 Electron，没有浏览器内核，没有数据库。
- **可脚本化。** 每个操作都是带 id 的命令，窗口、命令行、本地回环控制通道和 MCP 服务器共用同一套命令，
  因此助手无需云账户即可使用你的笔记。
- **诚实。** 所有未完成的内容都记录在 [docs/gaps.md](docs/gaps.md) 和 [ROADMAP.md](ROADMAP.md) 中。
  应用在功能未实现的地方会明确显示「尚未实现」。

## 目前可用的功能

| 领域 | 你能获得什么 |
|---|---|
| **结构** | 笔记本、分组、分区和页面都是文件夹；子页面可以任意嵌套；每一层都可以展开和折叠；新建的笔记本会像你预期的那样，自带一个分区和一个页面 |
| **写作** | 直接在页面上以最终外观书写：标题、粗体、斜体、链接、引文和列表。回车在光标处拆分行，Tab 缩进列表项，退格键合并行 |
| **两种格式** | HTML（默认）和 CommonMark + GFM，可按页面、分区、笔记本或全局选择；编辑时文件保持自己的格式 |
| **容器** | 页面是一张由方框组成的纸，而不是单列文字：通过顶部的栏移动方框，通过右边缘调整大小；整体选中可以剪切、复制或删除；每个方框都是页面文本中的一个元素 |
| **页面源代码** | `< >` 按钮打开页面的文件夹：左侧是页面拥有的每个文件，右侧是你选择的文件。页面文件在正文上方显示头部（id、标题、日期），正文可以编辑；绘图的 SVG 以文本形式显示，图片以图片形式显示，页面未使用的文件会被标记 |
| **从右到左** | 阿拉伯语、希伯来语等可以正常绘制，页面、行或文本段都可以设置方向，且该方向保存在文本本身中，随文本一起移动。混合方向的行目前还不会重新排序 |
| **标签** | 待办、重要、问题、记住、定义、高亮、联系人、地址、电话、网站、想法、关键：以纯文本保存在页面中，并以你熟悉的标记显示 |
| **图表** | Mermaid 图表，写在代码围栏中（Markdown）或 `<pre class="mermaid">`（HTML）中，在页面原位绘制：流程图、时序图、类图、状态图、ER 图、甘特图、思维导图、饼图、柱状图和折线图。点击即可编辑源代码。无法绘制的图表会说明原因，并保留为文本 |
| **公式** | 类似 KaTeX 的 TeX 数学公式，用真正的数学字体原生绘制，支持行内和独立显示：分数、根式、求和、积分、矩阵、分段、重音符号，并附带可供选择的样式库 |
| **图片和文件** | 把文件拖到页面上：复制到页面文件夹，或链接到原位置，并会询问你选择哪种方式 |
| **颜色** | 为笔记本、分组和分区提供九种颜色，保存在文件夹中 |
| **主题** | 14 个主题，浅色和深色各七种强调色，对比度由测试保证；可切换日间和夜间模式 |
| **查找** | 跨所有笔记本的所有页面搜索，并显示摘要片段 |
| **功能区** | 开始、插入和查看，另有按需出现的「表格」和「源代码」标签；整个笔记本的文件界面 |
| **安全性** | 通过临时文件和重命名自动保存；文件夹规则检查器；每个命令都用异常参数测试 |
| **代理** | 基于标准输入和输出的 MCP 服务器：可查看目录树、搜索、读取和写入页面、创建笔记本，并运行任意命令；窗口打开时，它还能看到你所看到的内容 |
| **导入** | `notecraft-cli import onenote` 可将 Office 笔记应用在 Windows 上写入的一个 `.one` 分区文件夹，转换为笔记本、分区、页面和子页面，两种页面格式均可，并保留图片、附件、手写内容和绘图。受密码保护的分区暂时无法读取 |

功能逐项与大多数人正在迁移的应用的对比，见 [docs/feature-parity.md](docs/feature-parity.md)；
未完成或未验证的内容，见 [docs/gaps.md](docs/gaps.md)。

## 快速开始

你需要 [Rust](https://rustup.rs)。

```sh
cargo run --release -p notecraft                      # 应用程序，使用 ~/Documents/NoteCraft
cargo run --release -p notecraft -- --notebooks ./my-notebooks
```

使用示例笔记本试用，不会影响你自己的笔记：

```sh
cargo run -p notecraft-cli -- --notebooks ./demo sample
cargo run --release -p notecraft -- --notebooks ./demo --expand-all
```

要从生成的发布文件中试用欢迎演示笔记本，请先把其中一种格式复制到被忽略的 `./my-notebooks` 文件夹中。
复制任务从不写入 `docs/demo/DemoNotebook`：

```sh
cargo xtask demo-copy html
cargo run -p notecraft -- --notebooks ./my-notebooks --expand-all
```

CMGFM 版本使用 `cargo xtask demo-copy cmgfm`。`cargo xtask demo` 会重新生成官方演示，然后用它替换 HTML 工作副本，因此你对该副本所做的编辑会丢失。若要在不重新生成的情况下有意替换副本，请使用 `cargo xtask demo-copy html --replace`；这同样会丢弃该副本中的编辑。

## 笔记如何存储

```text
Notes/                        笔记本文件夹
  my-notebook/                笔记本            _node.toml
    work/                     分组              _node.toml
      projects/               分区              _node.toml
        project-x/            页面              index.html + assets/
          index.html
          assets/diagram.png
          meeting-notes/      子页面            index.md + assets/
    ideas/                    分区              _node.toml (format = "cmgfm")
      format-ideas/
        index.md
```

页面在前置元数据（front matter）或 `<meta>` 标签中保存自己的元数据（标题、id、顺序、创建时间、更新时间），
因此复制、移动或同步之后仍然是一个完整的页面。规则，包括名称长度和冲突副本，详见
[docs/folder-format.md](docs/folder-format.md)。

## 供代理和脚本使用

每个用户可见的操作都是带 id 的命令，每个前端都调用同一套命令：

```sh
notecraft-cli commands                                  # 每个命令及其参数
notecraft-cli run notebook.create name=Work
notecraft-cli run node.create parent=work kind=page title="First page"
notecraft-cli tree
notecraft-cli search "quarterly"
notecraft-cli check work
```

正在运行的窗口可以通过本地回环端口控制，上面的截图就是这样制作的，UI 测试也是这样运行的：

```sh
notecraft --control 0        # 不输出任何内容；端口和密钥在 control-key.local-PORT 中
```

它使用 JSON 行协议：`engine.execute`、`ui.open`、`ui.caret`、`ui.click`、`ui.key`、`ui.text`、
`ui.theme`、`ui.screenshot`、`ui.inspect`。参见 [docs/control-protocol.md](docs/control-protocol.md)，
以及命令列表 [docs/commands.md](docs/commands.md)，后者由测试与代码保持同步。

助手通过 **Model Context Protocol** 在标准输入和输出上使用相同的命令：

```sh
notecraft-cli mcp                  # 笔记本文件夹，不运行任何窗口
notecraft-cli mcp --connect 54321  # 正在运行的窗口，因此它能看到你所看到的内容
```

提供用于目录树、搜索、读取和写入页面、创建笔记本和节点、检查笔记本，以及按 id 运行任意命令的工具；
提供用于目录树、命令和任意页面的资源。删除不是单独的工具。它仅支持标准输入输出：没有网络，没有账户，不上传任何内容。
参见 [docs/mcp.md](docs/mcp.md)。

## 架构

这是一个分层的 Cargo 工作区。`cargo xtask layers` 确保 crate 只依赖较低的层，并且 UI 层以下的任何部分都不了解 egui。

| 层 | Crate | 职责 |
|---|---|---|
| L0 | `notecraft-model` | 节点类型、页面格式、标签、名称规则、id、时间 |
| L1 | `notecraft-formats` | HTML 和 CommonMark：前置元数据、解析为块、将块写回 |
| L1 | `notecraft-math` | 将 TeX 数学公式排版为绘制项（RaTeX，并以自带的小型引擎作为后备） |
| L1 | `notecraft-onenote` | 读取 `.one` 分区文件：修订存储及其对象 |
| L2 | `notecraft-store` | 以文件夹形式保存的笔记本：树、页面、附件、设置、搜索、检查器 |
| L4 | `notecraft-engine` | 会话和命令注册表 |
| L6 | `notecraft-ui-egui` | 窗口：树、功能区、页面及其书写方式、主题 |
| apps | `notecraft`、`notecraft-cli` | 桌面窗口和命令行 |
| tools | `xtask` | `cargo xtask ci` 等 |

更多信息见 [docs/architecture.md](docs/architecture.md)。使用指南位于 [docs/how-to](docs/how-to)：
创建笔记本、编写页面、为行添加标签、添加图片、同步、选择页面格式、个性化设置、通过脚本使用，
以及用导入器迁移你的笔记。

## 如何测试

```sh
cargo xtask ci     # fmt、clippy -D warnings、所有测试、分层、资源、链接、文本风格
```

共 292 项测试。其中比较有意思的：

- **成对的像素测试。** 每个图标都由应用绘制，同时由一个独立的参考实现在同一次运行中绘制，并逐像素比较，
  还有必须失败的负面对照。项目中不提交任何黄金图像，因此无需在其他机器上重新生成。
- **真实窗口，无头运行。** UI 测试在屏幕外打开窗口，点击、输入，并通过控制通道读回页面内容。
- **对比度。** 14 个主题中的每一种文字和强调色都会与其背景进行对比度检查。
- **恶意输入。** 每个命令都用空的、超大的、包含路径穿越和绝对路径的参数运行；Markdown、HTML、TeX 和 `.one`
  读取器都用无效数据运行。任何情况都不能导致崩溃。
- **往返测试。** 块写入器写出的内容，解析器能原样读回，两种页面格式均如此，因此编辑页面不会悄悄改变其内容。
- **通过管道运行的 MCP 服务器。** 一段完整的对话，从 `initialize` 到创建、写入、搜索和检查一个笔记本，
  都通过客户端会使用的同一套标准输入输出循环运行。

[docs/testing.md](docs/testing.md) 说明了这套方法，它沿用了同类 Craft 应用的做法。

## 下载

[最新版本](https://github.com/AlienTechSoftware/notecraft/releases/latest) 列出了下面的各个构建版本，
[所有版本](https://github.com/AlienTechSoftware/notecraft/releases) 则保留了更早的版本及其说明。
文件名中的 `<ver>` 是版本号，`SHA256SUMS.txt` 为每个文件列出了校验和。

| 构建 | 安装程序 | 便携版 |
|---|---|---|
| Windows x64（64 位 Intel 和 AMD） | `notecraft-<ver>-windows-x64.msi` | `notecraft-<ver>-windows-x64-portable.zip` |
| Linux x64（glibc，64 位 Intel 和 AMD） | - | `notecraft-<ver>-linux-x86_64.tar.gz` |
| FreeBSD x86_64（FreeBSD 15.1 或更高版本，64 位 Intel 和 AMD） | - | `notecraft-<ver>-freebsd-x86_64.tar.gz` |
| Android（64 位 ARM，Android 8 或更高版本） | `notecraft-<ver>-android-arm64.apk` | - |

![在 FreeBSD 上测试，NoteCraft 0.0.25](docs/images/freebsd-0.0.25.png)
*在 FreeBSD 上测试，NoteCraft 0.0.25*

Windows x64、Linux x64 和 FreeBSD x86_64 构建均可使用。对于 macOS，请参见[快速开始](#快速开始)从源代码构建。

**这些构建尚未进行代码签名。** Windows SmartScreen 可能会显示「Windows 已保护你的电脑」。
选择「更多信息」，然后选择「仍要运行」。请用 `SHA256SUMS.txt` 检查下载的文件；对于在 GitHub 上构建的版本，
还可以用其构建证明进行验证：
`gh attestation verify <file> --repo AlienTechSoftware/notecraft`。

MSI 会把程序安装到 Program Files 中，需要管理员权限。它的独立设置助手会在首次启动时，把可选的演示笔记本放入
常规笔记本文件夹（默认是「文档」）；应用本身只打开笔记本文件夹。在便携 zip 中，运行 `notecraft-setup.exe`
可以使用相同的设置流程，或者直接运行 `notecraft.exe` 跳过设置。用户笔记本仍是普通文件夹，卸载时会保留。

对于 Linux 的 tar 压缩包，解压后从解压出的软件包中运行 `usr/bin/notecraft`（应用）或 `usr/bin/notecraft-cli`（命令行）。该压缩包不含设置助手。
Debian 软件包和 AppImage 会从其应用程序入口启动该助手。

在 FreeBSD 15.1 或更高版本上，请在 root shell 中把压缩包解压到 `/usr/local`。使用你下载的文件名，例如：

```sh
tar -xzf notecraft-0.0.25-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
```

FreeBSD 14.5 的加载器无法启动此构建，因为它缺少所需的 `setgroups` 符号版本。

Android APK 是新产品，尚未在手机上测试；[android/README.md](android/README.md) 说明了它的工作方式，
[docs/gaps.md](docs/gaps.md) 说明了它目前无法做什么。请允许从浏览器或文件管理器安装，以便安装它。
它的笔记本保存在应用自己的存储中，卸载应用时 Android 会将其删除。在手机上，窗口一次只显示笔记本列表或一个页面。

每个版本都是 alpha 版。每日构建版本在 GitHub 上标记为最新版。[docs/releasing.md](docs/releasing.md)
说明了版本号以及版本的构建方式。

## 日志

桌面应用会在其设置文件旁边写入 `notecraft.log`：Windows 上为 `%APPDATA%\NoteCraft\`。
从开始菜单启动时没有终端，所以报告错误时应附上这个文件。它记录启动信息（版本、文件夹）、窗口的打开和关闭、
图形和窗口库的警告与错误，以及带调用栈的任何崩溃。页面文本是刻意不记录的，但崩溃消息可能引用代码正在处理的内容，
因此分享前请先检查。超过 1 MB 的日志会移动到 `notecraft.log.old`。`notecraft --version` 和
`notecraft-cli --version` 会输出版本号且不写入任何文件。

## 状态与缺失功能

NoteCraft 是 **alpha** 版，版本 0.0.33。它还不是成品：它能运行，也经过了测试，但尚未完成，使用的人还很少，
重要的笔记本应该做好备份。在 0.1 之前，文件夹格式仍可能变化。其他 Craft 应用也是这样描述自己的。目前缺少的内容：

- 仅在 **Windows 和 Linux** 上构建和运行。代码避免依赖操作系统功能，但 macOS 尚未测试。
- **从右到左的文字只完成了一半。** 阿拉伯语和希伯来语可以绘制，页面、行或文本段可以设置方向。
  同时包含两种方向的行仍按同一顺序绘制，且窗口也未镜像。这是实测的结果，而非假设；各阶段记录在路线图中。
- 光标由 egui 管理，因此**不支持跨块选择**。
- **导入**目前只能通过命令行进行，且不读取标签或受密码保护的分区。
- **Mermaid 图表**在页面中绘制，点击即可打开源代码。它们由一个固定版本的年轻渲染器绘制，过大的图表会被拒绝。
- 窗口中的考拉插图由所有者使用已授权的 Windows Copilot 生成（所有者的说明）；它不受下方的许可协议覆盖。参见 [ATTRIBUTION.md](ATTRIBUTION.md)。

**版本。** `main` 上的版本是 0.0.33。每日构建在每个有新工作的日子取下一个补丁版本号，因此请查看
[Releases](https://github.com/AlienTechSoftware/notecraft/releases) 以获取最新构建；其他任何更改都需要所有者批准。
NoteCraft 遵循 Craft 应用的版本规则：`MAJOR.MINOR.PATCH`，仍处于 0.x，标签如 `v0.1.0`，预发布版使用连字符，如 `0.2.0-rc.1`。
次版本发布增加功能，补丁版本发布仅修复错误或重新构建。我们是从 Craft 应用公开的标签和发布指南中得出这一做法的，
而不是来自它们的成文规则。每日构建是普通的 GitHub 版本，并标记为最新。参见 [docs/releasing.md](docs/releasing.md)。

[ROADMAP.md](ROADMAP.md) 给出了工作顺序；[docs/gaps.md](docs/gaps.md) 是完整列表。

## 赞助商

<a href="https://github.com/sponsors/AlienTechSoftware"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/sponsor-button.svg" alt="赞助" height="32"></a>

[![GitHub Sponsors](https://img.shields.io/github/sponsors/AlienTechSoftware)](https://github.com/sponsors/AlienTechSoftware)

NoteCraft 由 AlienTech Software 资助。

<a href="https://alientech.software/"><img src="https://alientech.software/assets/alientech-software-badge.png" alt="AlienTech Software" height="40"></a>

## 提及

NoteCraft 被 [I Did My Own](https://idmo.app/p/notecraft) 列为开源的 OneNote 替代品。

[![I did my own OneNote](https://idmo.app/badge/notecraft)](https://idmo.app/p/notecraft)

## 致谢与许可

有兴趣参与贡献？请先阅读[贡献者指南](CONTRIBUTING.md)，然后查看 [`AGENTS.md`](AGENTS.md) 了解项目技能，
以及 [`README_DEV.md`](README_DEV.md) 了解开发流程。

NoteCraft 是一个干净重写的项目。`.one` 读取器是依据 Microsoft 公开的规范（[MS-ONESTORE] 和 [MS-ONE]）以及使用写入这些文件的应用构建的，
从未参考其代码或资源。与该格式相关的研究笔记见 [docs/research](docs/research)。

窗口中的图标由代码绘制，没有图标文件。字体是 [egui](https://github.com/emilk/egui) 自带的字体。
`assets/` 和 `docs/images/` 中的所有内容在 [ATTRIBUTION.md](ATTRIBUTION.md) 中都有一行说明其来源，
如果缺少某一行，构建检查会失败。

NoteCraft 采用 [MIT](LICENSE-MIT) 或 [Apache-2.0](LICENSE-APACHE) 双重许可，由你选择，与同类 Craft 应用相同。
版权归 2026 AlienTech Software 和 NoteCraft 贡献者所有；必要的声明见 [NOTICE](NOTICE)。
考拉插图不受此许可覆盖：所有者使用已授权的 AI 工具生成了它，参见 [ATTRIBUTION.md](ATTRIBUTION.md)。
