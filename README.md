# wps-word-rs · WPS Writer Rust Edition

从本机 **WPS Office 12.1.0.30321（WPS Writer）** 的静态证据与 COM 动态行为出发，用 Rust 重写核心 Word 文档引擎，并补上一个可日常操作的 **Writer 风格桌面 GUI 客户端**。

![Writer GUI 首页](docs/gui_home.png)

![Writer GUI 富对象界面](docs/gui_rich_objects.png)

> 当前阶段（v0.3.0）：核心 DOCX 引擎 + 完整可交互的 Writer 作者工作台 + **高级富对象模型**——图片、结构化图表、OLE 嵌入对象、批注、修订、脚注/尾注正文、水印与多栏分页设置全部进入 Rust 文档模型、OPC 读写链路和 GUI。仍属排版/图形内核范围的项见文末。

## v0.3.0 新增：高级富对象进入模型

![高级富对象在 GUI 中渲染](docs/gui_rich_objects.png)

- 模型：`Inline::{Image, Chart, Ole, FootnoteReference, EndnoteReference, CommentReference, Change}`；`Document::{footnotes, endnotes, comments, media, track_changes}`；`PageSetup::{columns, column_space_twips, column_separator, watermark}`；新增 `MediaAsset / Chart / ChartSeries / OleObject / Note / Comment / TrackedChange / RevisionInfo / Watermark`。
- 真实 OPC 部件：`word/media/*`、`word/charts/chartN.xml`、`word/embeddings/oleObjectN.bin`、`word/footnotes.xml`、`word/endnotes.xml`、`word/comments.xml`、默认页眉中的 VML 文字水印、`w:cols` 节属性，全部带正确的 Content Types 与 relationships。
- GUI：插入图片（本机文件→媒体资产）、图表对话框与实时 SVG（柱/条/折线/饼/散点/面积）、OLE 嵌入、批注锚定与编辑、修订模式（新输入包装为 `w:ins`，读取/显示/写出 `w:ins` 与 `w:del`）、脚注/尾注对话框与单击编号编辑正文、水印设置与实时叠加、分栏对话框与实时多栏画布。
- 实测：Rust 15 项测试全过；GUI 自动化 **57 项 PASS**（原 40 项回归 + 新增 17 项富对象交互）；WPS COM 打开引擎生成与 GUI 保存的两份富对象 DOCX 全部 `status=ok`，并识别出 InlineShapes / Comments / Revisions / Footnotes / Endnotes / TextColumns / Header Shapes。

## 立即启动 GUI

```powershell
cd F:\project\wps2
.\dist\wps-word.exe gui
```

- 默认监听 `http://127.0.0.1:8765/`（被占用时自动尝试后续端口），并用 **Edge 应用窗口** 打开独立桌面窗口（无浏览器标签栏/地址栏）。
- `.\dist\wps-word.exe gui --port 8800 --no-open`：只启动本地服务，供浏览器访问或自动化测试。
- `--no-open` 时可手工在任意现代浏览器访问终端打印的地址；推荐 Edge / Chrome。
- 界面首次打开会自动载入工作区样本 [samples/rust_features.docx](samples/rust_features.docx)；按 `Ctrl+N` 可新建空白文档。
- 保存写入工作区 `saved/` 目录；界面里的“帮助 → 导出”或 `Ctrl+P` 可下载/打印 PDF。

当前发布版：[dist/wps-word.exe](dist/wps-word.exe)，版本 `0.3.0`，2,687,488 字节，SHA-256 `b73b8796cb66dee0b0bbb1e437838e5b1f844713838d840d773a94b0097eeef4`。

## GUI 截图

WPS 参考文档在 Writer GUI 中打开：数字样式 ID 经样式/大纲解析后正确渲染标题与中英文编号，样式库映射为本地化名称。

![WPS 参考文档](docs/gui_wps_reference.png)

## 交付物

| 路径 | 内容 |
| --- | --- |
| [dist/wps-word.exe](dist/wps-word.exe) | Rust 单文件发布版（CLI + GUI 宿主，内嵌前端资源，无运行时依赖） |
| [src/server.rs](src/server.rs) | 纯 std 本地 HTTP 服务、REST API、Edge 应用窗口启动器 |
| [gui/index.html](gui/index.html) / [gui/app.css](gui/app.css) / [gui/app.js](gui/app.js) | 无外部依赖的 Writer 风格前端：结构、设计系统、编辑控制器 |
| [src/](src/) | Rust 文档内核（ZIP/DEFLATE/CRC32、DOCX 读写、模型、编辑、导出、导入） |
| [tests/integration.rs](tests/integration.rs) | Rust 内核自动化测试（12 项） |
| [examples/build_demo.rs](examples/build_demo.rs) | 生成 `rust_features.docx` 综合样本 |
| [re/REPORT.md](re/REPORT.md) | 逆向证据报告：模块哈希、PE/导出、反汇编、字符串、WPS COM 验证、GUI 架构与测试 |
| [re/data/](re/data/) | PE 摘要/导出/字符串 TSV、WPS 验证日志、GUI E2E 日志 |
| [re/tools/](re/tools/) | 复现用 PE 检查、Capstone 反汇编、WPS COM 脚本、Chrome DevTools Protocol GUI 自动化脚本 |
| [samples/rust_features.docx](samples/rust_features.docx) | Rust 引擎综合样本（WPS 已打开并导出 PDF） |
| [samples/gui_formatting_demo.docx](samples/gui_formatting_demo.docx) | **在 GUI 中实际键入并保存**的 DOCX：样式、高亮、斜体、下划线删除线、中文编号、3×2 表格 |
| [samples/gui_linked_demo.docx](samples/gui_linked_demo.docx) | **在 GUI 中实际键入并保存**的 DOCX：粗体/字体/字号/颜色、居中、项目符号、超链接、带表头表格 |
| [samples/rich_features.docx](samples/rich_features.docx) | **Rust 引擎生成的富对象综合样本**：图片、3 个图表、OLE 预览与嵌入字节、批注、修订增删、脚注/尾注正文、水印、双栏；WPS COM 实测识别全部对象 |
| [samples/rich_features.html](samples/rich_features.html) / [rich_features.md](samples/rich_features.md) / [rich_features.txt](samples/rich_features.txt) | 富对象文档的 HTML（内联 base64 图片、SVG 图表、修订/脚注/批注）/Markdown/文本导出 |
| [samples/gui_rich_demo.docx](samples/gui_rich_demo.docx) | **在 GUI 中通过对话框实际录入并保存**的富对象 DOCX：图片、柱形图、OLE、批注、插入修订、脚注/尾注、水印、双栏 |
| [samples/rich_features_wps.pdf](samples/rich_features_wps.pdf) / [samples/gui_rich_demo_wps.pdf](samples/gui_rich_demo_wps.pdf) | WPS 打开两份富对象 DOCX 后成功导出的 PDF（674,040 / 310,107 字节） |
| [samples/assets/landscape.png](samples/assets/landscape.png) / [w-badge.png](samples/assets/w-badge.png) | 测试与 GUI 上传演示用 PNG 资产 |
| [samples/rust_features_wps.pdf](samples/rust_features_wps.pdf) | WPS 打开 Rust 产物后导出的验证 PDF |
| [samples/wps_reference.docx](samples/wps_reference.docx) | WPS COM 写出的参考样本（Rust 读取 + GUI 可打开） |
| [samples/wps_reference_rewritten.docx](samples/wps_reference_rewritten.docx) | WPS 样本经 Rust 读→写后的结果（WPS 再次打开，COM 计数与原版一致） |
| [samples/rust_features.html](samples/rust_features.html) | 独立 HTML 导出效果 |
| [samples/rust_features.json](samples/rust_features.json) | 文档模型完整 JSON，可 `build` 回 DOCX |
| [docs/](docs/) | GUI 截图（含 `gui_rich_objects.png`、`gui_rich_editing.png`） |

## GUI 功能地图

### 窗口与界面

- 钴蓝标题栏：W Writer 标识、快速访问（新建/打开/保存/撤销/重做/打印）、文档名与未保存指示、搜索入口、本地保存状态、头像、关于。
- 7 个功能区选项卡：**开始 / 插入 / 页面布局 / 引用 / 审阅 / 视图 / 帮助**，可折叠功能区。
- 左侧导航窗格：**大纲**（实时标题树，点击跳转）、**页面**（估算页缩略卡）、**统计**（段落/表格/标题/列表/链接/词数/字符/页数实时值）。
- 纸张画布：冷灰蓝工作室背景、横向/纵向标尺与缩进滑块、居中白纸、纸张阴影、页眉/页脚热区（虚线反馈 + 占位提示）。
- 底部状态栏：页数估算、实时字数、语言、视图/专注模式快捷图标、缩放滑块（60%–200%）、缩放百分比。
- 阅读模式、专注模式、全屏、缩放适配页宽、显示/隐藏导航/标尺/网格底纹。
- 纯本地：所有图标为手绘内联 SVG，无 CDN、无 npm、无外网请求、无遥测。

### 开始（Home）

- **剪贴板**：粘贴（读取剪贴板纯文本，安全降级提示）、剪切、复制、格式刷（取样后将格式应用到下一次选择）。
- **字体**：常见中西文字体下拉、中文字号/磅值下拉（初号…八号与 5–72pt）、增大/减小字号、更改大小写、清除格式、加粗/斜体/下划线/删除线、上标/下标、字体颜色主题色板（8×5+自动+自定义取色）、突出显示色板（含无颜色）、更多字体设置对话框（字体/字号/字形/颜色/上标下标）。
- **段落**：项目符号、阿拉伯数字编号、**中文编号/多级（一、二、三……）**、增加/减少缩进、左/中/右/两端对齐、行距下拉（单倍/1.15/1.5/2.0/2.5、段前/段后 +12pt）、段落底纹色板、段落设置对话框（对齐/左右缩进/首行悬挂/段前段后/行距/底纹）、段落下边框参考线（仅界面显示）。
- **样式库**：从当前文档 `styles.xml` 动态生成本地化样式卡（正文、标题、副标题、标题 1/2/3、引用…），解析 `docDefaults → 默认样式 → basedOn 链`，点击应用到所选段落并更新 DOM 与模型；带级标题/标题样式自动进入大纲。
- **编辑**：查找/替换面板（上一个/下一个/替换/全部替换，Ctrl+F/H）、全选。

### 插入（Insert）

- 表格：功能区 **8×8 悬停选择器**单击插入、自定义行列/表头对话框、快速 3×3 与带表头表格；表格工具对话框支持上/下插入行、左/右插入列、删除行/列/整表、切换表头底纹。
- 超链接对话框：显示文字、URL/内部 `#anchor`、屏幕提示；编辑已有链接；Ctrl+Click 打开安全链接；危险 scheme 不生成 href。
- 页眉、页脚（直接编辑或按钮聚焦）、页码文字（静态“第 1 页”）、分页符（下一段 `pageBreakBefore`）、分隔线。
- 符号面板（60+ 货币/数学/箭头/标点/装饰符号）。
- **图片**：选择本机 PNG/JPG/GIF/WebP/BMP/SVG，字节进入 `Document.media`，段落中插入 `Inline::Image` 并即时显示；超宽图片按版心等比缩放。
- **图表**：对话框录入标题、类型（柱形/条形/折线/饼/散点/面积）、分类与多系列数值；即时渲染内联 SVG，模型保存完整 `Chart`，DOCX 写出标准 DrawingML chart 部件；单击已有图表可重新编辑。
- **OLE 对象**：可嵌入本机文件或内置示例包，模型保存 ProgID、ObjectID、ShapeID、原始字节；DOCX 写出 `word/embeddings/oleObjectN.bin` 与 VML/OLEObject；GUI 显示可点击的 OLE 对象徽章。
- 仍待扩展：形状/SmartArt/文本框/艺术字/书签/交叉引用（点击提示未接入，不写入文档）。

### 页面布局（Layout）

- 纸张：A4 / A3 / A5 / B5 / Letter。
- 方向：纵向 / 横向 / 交换方向（同步交换宽高 twips，更新纸上尺寸 CSS 与标尺）。
- 页边距预设：普通 / 窄 / 适中 / 宽；实时改变纸面 padding 与页眉页脚定位。
- **分栏**：1–4 栏、栏间距（pt）、栏间分隔线；实时作用于编辑画布并写入 `w:sectPr/w:cols`。
- **水印**：文字、颜色、不透明度、字号、对角/水平；在纸张上实时叠加并写入默认页眉的 VML `v:shape/v:textpath`，读回时恢复全部参数。
- 仍待扩展：页面颜色（页面背景）。

### 引用 / 审阅 / 视图 / 帮助

- 引用：**根据当前带大纲级别标题生成目录**（静态可编辑条目，含点引导与层级缩进）；**脚注/尾注正文对话框**：正文保存在 `word/footnotes.xml` / `word/endnotes.xml` 的 `Note.blocks`，正文显示真实上标编号，单击编号可再次编辑/多行正文；题注/引文仍待扩展。
- 审阅：拼写检查开关、字数统计、只读保护；**批注**：在所选文本后插入锚定标记 `[批注N]`，作者/缩写/日期/正文存入 `word/comments.xml`，单击标记可编辑；**修订模式**：开启后新键入的文本实时包装为 `<ins class="track-change">` 并序列化为 `Inline::Change{kind:Insertion}`、设置 `w:trackChanges`，读取/渲染/写出 `w:ins` 与 `w:del`（删除修订由 WPS 等源文档读入；GUI 当前自动记录插入修订）。
- 视图：导航窗格、标尺、网格底纹、100%、页宽适配、阅读模式、专注模式、全屏。
- 帮助：导出 DOCX（浏览器下载）/HTML/Markdown/纯文本/模型 JSON、快捷键速查、关于、退出客户端（停止本地 Rust 服务并尝试关窗）。

### 真实编辑与保存链路

- 编辑区是真实 `contenteditable` WYSIWYG：原生输入法/候选、光标、选择、Enter 分段、Shift+Enter 软换行、Tab 在表格单元格间移动、多行纯文本粘贴、拖放禁用防污染、Ctrl+Click 链接。
- 段落格式（对齐、缩进、段前段后、行距、底纹、列表、样式、分页）直接存在于 DOM 并由 CSS 实时呈现；字符格式覆盖以最小 inline CSS 呈现，继承新的段落样式。
- 保存时前端把 DOM 反序列化为 **与 Rust 完全一致的 Document JSON 模型**：逐文本节点按 `getComputedStyle` 还原粗斜体、字体族、字号 half-point、颜色、高亮、上下标、大小写，再解析段落/表格/页眉页脚；富对象从语义 DOM 还原：`<img data-media-id>`→Image、`.doc-chart-inline`→Chart、`.doc-ole-object`→OleObject、脚注/尾注/批注上标→对应引用、`ins/del.track-change`→TrackedChange。因此 **CSS 所见 = Rust 模型所存 = DOCX 所写**。
- `buildModelFromDom` 同步保留 `footnotes/endnotes/comments/media/track_changes`；水印/分栏在 `state.doc.page` 上维护并由页面设置实时应用。加载 WPS/引擎文档后在 DOM 中还原所有富对象，保存时重新写入标准部件。
- Rust `/api/save` 用 `write_docx` 生成标准 OPC 包写入 `saved/`；`/api/open` 用 `read_docx` 解析本机上传；`/api/export` 生成 HTML/MD/TXT/JSON；`/api/build` 下载 DOCX。全程无 Office/COM 依赖。
- 自研历史栈：输入、格式、列表、表格、对话框、方向变更均可撤销/重做（最多 80 步），Ctrl+Z/Y 与工具栏按钮均可用；删除/覆盖前由浏览器确认未保存离开。
- 打印样式：`@media print` 隐藏界面 chrome，仅输出白纸内容、页眉页脚与表格；`Ctrl+P` 可选择 Microsoft Print to PDF 导出 PDF。

### 快捷键

`Ctrl+S` 保存 · `Ctrl+Shift+S` 另存为 · `Ctrl+O` 打开 · `Ctrl+N` 新建 · `Ctrl+Z/Y` 撤销/重做 · `Ctrl+F/H` 查找/替换 · `Ctrl+P` 打印/PDF · `Ctrl+K` 超链接 · `Ctrl+B/I/U` 加粗/斜体/下划线 · `Ctrl+]`/`Ctrl+[` 字号 · `Ctrl+L/E/R/J` 左/中/右/两端对齐 · `Ctrl+Shift+F` 专注模式 · `Ctrl+0` 100% · `Esc` 关闭面板/模式。

## GUI 架构

```
┌────────────────────────────── Edge/Chromium app window ─────────────────────────────┐
│ gui/index.html + app.css + app.js (embedded into wps-word.exe via include_str!)      │
│  DOM(contenteditable) ⇄ controller ⇄ model serializer ⇄ history/nav/find/export      │
└───────────────────────────────────┬──────────────────────────────────────────────────┘
               fetch same-origin    │ http://127.0.0.1:8765
┌───────────────────────────────────▼──────────────────────────────────────────────────┐
│ src/server.rs  (Rust std::net::TcpListener, thread-per-connection, 127.0.0.1 only)    │
│  GET  /              内嵌 SPA        GET  /api/new /api/samples /api/health           │
│  POST /api/open      原始 DOCX→read_docx→Document JSON                                │
│  POST /api/open_sample  安全 basename 读取 samples/*.docx                             │
│  POST /api/save      Document→write_docx→saved/<安全文件名>.docx                      │
│  POST /api/build     Document→DOCX 下载字节流                                          │
│  POST /api/export    Document→HTML / Markdown / TXT / JSON                            │
│  POST /api/shutdown  退出本地服务                                                     │
└───────────────────────────────────┬──────────────────────────────────────────────────┘
                                    ▼
             wps-word-rs 文档内核（model / reader / writer / edit / export / zip / deflate）
```

- GUI 功能验证脚本在 [re/tools/gui_cdp_test.mjs](re/tools/gui_cdp_test.mjs)、[gui_e2e_test.mjs](re/tools/gui_e2e_test.mjs)、[gui_more_test.mjs](re/tools/gui_more_test.mjs)、[gui_rich_test.mjs](re/tools/gui_rich_test.mjs)，通过 Node 24 内置 `fetch`/`WebSocket` 直连 Chrome DevTools Protocol，**没有安装 Playwright/Puppeteer/npm 依赖**。
- 自动化交互检查共 **57 项 PASS**：23 项基础编辑 + 17 项扩展功能 + **17 项高级富对象**；日志保存在 [re/data/gui_e2e.log](re/data/gui_e2e.log)、[re/data/gui_more.log](re/data/gui_more.log)、[re/data/gui_rich.log](re/data/gui_rich.log)。
- 基础/扩展覆盖真实键入、Enter、加粗、字体/字号、字体颜色、高亮、斜体/下划线/删除线、样式库→Heading1、对齐、项目符号、中文编号、超链接、表格选择器/表头/单元格、撤销重做、查找替换、方向切换、模态框、WPS 参考打开、五种导出下载。
- **富对象 GUI 实测（17/17）**：水印对话框→纸面旋转文字→模型参数；分栏 2 栏/24pt/分隔线→`w:cols` 模型 + CSS column-count；脚注/尾注对话框→引用 + 独立正文并可单击编号编辑；选择“批注”文本→添加作者“审稿人”/正文→DOM 锚点 + `comments` 模型；开启修订模式→CDP 键入→`<ins class="track-change">`→`Inline::Change{kind:Insertion}`；图表对话框→SVG + `Chart` 模型→单击编辑标题；OLE 对话框→字节/ProgID 进入模型；动态文件输入上传 `landscape.png`→media 资产 30,743 字节 + 640×360 尺寸→版心缩放 554×311；保存 `gui_rich_test.docx` 后重新用 Rust 打开 `rich_features.docx`，DOM 同时渲染 1 图/3 图表/1 OLE/1 脚注/1 尾注/1 批注/1 插入修订/1 删除修订/水印/双栏，零未捕获异常。
- **WPS COM 富对象识别**（日志 `re/data/wps_rich_com_*.txt`）：引擎生成的 `rich_features.docx` → `inline_shapes=5, comments=1, revisions=2, footnotes=1, endnotes=1, text_columns=2, header_shapes=1, status=ok`；GUI 保存的 `gui_rich_test.docx` → `inline_shapes=3, comments=1, revisions=1, footnotes=1, endnotes=1, text_columns=2, header_shapes=1, status=ok`。两份文件均被 WPS 成功导出为 PDF（`samples/rich_features_wps.pdf` 674 KB、`samples/gui_rich_demo_wps.pdf` 310 KB）。
- GUI 保存的基础 DEMO 仍经 Rust JSON 读回逐 run 校验；`saved/gui_rich_test.docx` 经 Rust CLI 读回显示：图片 1 / 图表 1 / OLE 1 / 脚注 1 / 尾注 1 / 批注 1 / 修订 1 / 分栏 2 / 水印有，与 GUI 模型一致。

## CLI 用法（保留）

```powershell
.\dist\wps-word.exe help
.\dist\wps-word.exe info .\samples\rust_features.docx
.\dist\wps-word.exe new report.docx --title "季度报告" --author "小码酱" --header "内部资料" --footer "第 1 页" --text "第一段正文。"
.\dist\wps-word.exe append report.docx report.docx "追加段落" --style Quote
.\dist\wps-word.exe heading report.docx report.docx 1 "一、章节标题"
.\dist\wps-word.exe list report.docx report.docx chineseCounting 0 "中文编号条目"
.\dist\wps-word.exe table report.docx report.docx "姓名|成绩;张三|95;李四|88" --header
.\dist\wps-word.exe replace report.docx report.docx --find "旧词" --replace "新词"
.\dist\wps-word.exe style report.docx report.docx 0 Title
.\dist\wps-word.exe align report.docx report.docx 1 center
.\dist\wps-word.exe set-header report.docx report.docx "新页眉"
.\dist\wps-word.exe convert report.docx report.html
.\dist\wps-word.exe json report.docx model.json
.\dist\wps-word.exe build model.json rebuilt.docx
```

编辑类命令的 `block_index` 是正文顶层块下标（段落与表格都计入，从 0 开始）。输入输出同路径时先自行备份。

## Rust 核心能力

- **DOCX 读取**：ZIP（STORE + DEFLATE，固定/动态 Huffman、重叠距离拷贝）+ CRC-32；`word/document.xml`、styles、numbering、theme、rels、header/footer、docProps/core。
- **DOCX 写出**：完整 OPC 包（`[Content_Types].xml`、根关系、document、styles、settings、numbering、可选 header/footer、core/app 属性）；写出使用 STORE 条目，WPS 实测接受。
- **文档模型**：页面设置（含分栏/水印）、页眉页脚、段落、混合 run、外部/内部超链接、表格（`gridSpan`、`vMerge`、底纹、垂直对齐、嵌套）、样式、列表、元数据；**高级富对象**：`Image/MediaAsset`、`Chart/ChartSeries/ChartKind`、`OleObject`、`Note`（脚注/尾注正文）、`Comment`、`TrackedChange/RevisionInfo/ChangeKind`、`Watermark`、`PageSetup.columns/...`。
- **富对象 OPC 读写**：读取 DrawingML/VML 图片、DrawingML 图表缓存、VML/OLEObject 嵌入、footnotes/endnotes/comments、`w:ins/w:del/w:delText`、VML 水印、`w:cols`；写出对应独立部件、关系与 Content Types，并在 `read_docx→write_docx→read_docx` 回环中保留语义与二进制。
- **字符格式**：粗斜体、下划线、删除线、中西文字体、字号 half-point、颜色、高亮/底纹、上/下标、大小写；`\n`/`\t`。
- **段落格式**：对齐、左右缩进、首行/悬挂、段前段后、行距与规则、大纲级别、与下段同页、段前分页、孤行控制、底纹、编号。
- **样式继承**：`docDefaults → 默认段落样式 → 段落样式 → 字符样式 → 直接格式`；对应 WPS `KTxPropertyHelper::GetRunPropFromRunStyleAndRunDefault/GetPropFromBaseStyle/HandleToggleProps`。
- **编号**：bullet、decimal、lower/upperLetter、lower/upperRoman，以及 WPS 中文实测 `chineseCounting`（一、二、…、十一、）。
- **导出**：文本、GFM Markdown（富对象占位/`<ins>`/`<del>`/脚注引用）、独立 HTML（内联 base64 图片、SVG 图表、OLE 徽章/预览、修订 `<ins>/<del>`、批注/脚注尾注列表；保留 rowspan/colspan、打印 CSS、HTML 转义、危险 URL scheme 拦截）、JSON 模型。
- **导入**：DOCX、纯文本、Markdown 子集、模型 JSON。

```rust
use wps_word::model::*;
use wps_word::{read_docx, write_docx, to_html};
let mut doc = Document::new();
doc.metadata.title = "示例".into();
doc.push_paragraph("示例", Some("Title"))?;
doc.push_heading("一、章节", 1)?;
doc.push_list_item("第一条", ListKind::ChineseCounting, 0)?;
let bold = RunFormat { bold: true, color: "C00000".into(), ..doc.default_run.clone() };
let mut p = Paragraph::plain("前缀 ", doc.default_run.clone());
p.inlines.push(Inline::Run(Run::new("红色加粗", bold)));
doc.blocks.push(Block::Paragraph(p));
doc.set_header_text("页眉文字");
let bytes = write_docx(&doc)?;
let back = read_docx(&bytes)?;
assert_eq!(back.metadata.title, "示例");
let html = to_html(&back);
```

## 构建与测试

```powershell
cargo build --offline --release     # 离线构建，依赖已放 vendor/
cargo test  --offline               # 15 项 Rust 测试（含富对象回环）
cargo run   --offline --example build_demo
cargo run   --offline --example build_rich_demo   # 重新生成 samples/rich_features.*
```

- 依赖仅 `roxmltree`（XML DOM）、`serde`/`serde_json`（模型序列化）及其离线 vendored 宏/辅助 crate；ZIP/DEFLATE/CRC/模型/读写/导出/HTTP/前端全部自研或内嵌。前端不需要 Node 构建。
- GUI 自动化（可选）：先 `target\debug\wps-word.exe gui --port 8777 --no-open`，再用带 `--remote-debugging-port=9333 --headless=new` 的 Chrome 打开 `http://127.0.0.1:8777/`，依次运行 `node re\tools\gui_e2e_test.mjs`、`node re\tools\gui_more_test.mjs`、`node re\tools\gui_rich_test.mjs`。日志已随仓库提供。
- 发布二进制 SHA-256：`b73b8796cb66dee0b0bbb1e437838e5b1f844713838d840d773a94b0097eeef4`。

## 逆向证据到实现的映射

| WPS 证据（详见 [re/REPORT.md](re/REPORT.md)） | Rust / GUI 实现 |
| --- | --- |
| `wps.exe` `wdGetApplicationObject`；`wpsmain.dll` `xmain`/Qt 命令类 | 原生 WPS 不被修改；COM `KWPS.Application` 用于生成夹具与验证产物；GUI 是独立 Rust 重写 |
| `wpsio.dll` `_TxImport`（RVA `0x847A0`）/`_TxExport`（`0x7F830`） | `read_docx`/`write_docx` 总入口 |
| `KTxDocumentImporter::EnterTable/EnterRow/EnterCell/EnterDocument/Leave*` | `Block::Table → Row → Cell → blocks` 递归模型；GUI 表格 DOM ↔ 模型解析 |
| `KTxParagraph::AddRun`、`KTxRun::AddCommonText/AddTab/AddCr/...` | `Run`、`Paragraph.inlines`、`\n`/`\t`、GUI run 序列化 |
| `KTxStyles::AddParaStyle/AddRunStyle/AddTableStyle`、`KTxPropertyHelper::...`、`KTxToggleHandle::HandleToggleProps` | `StyleSheet::chain` 与 JS `styleChain/resolveRunBase/resolveParaFormat`；样式库 |
| `KTxNumbering::AddLevel`、WPS 实测 `chineseCounting`/`%1、` | `ListKind::ChineseCounting`、numbering.xml、GUI 中文编号与计数器 |
| WordprocessingML MIME、transitional/strict 命名空间、`FileSaveWordDocx` 字符串 | 引擎 XML 词表；GUI 首次打开 WPS 参考文档的成功渲染 |
| `kso.dll` 加密存储导入（`IsEncryptOoxmlStorage` 等） | 仅识别边界：加密/DRM 文档不处理 |
| `wpscore.dll` `KWpsNumberHelper/KSmartTOCHelper/KWpsCheckFontHelper` 等 | 编号/样式/字体/目录语义；完整排版渲染内核未复制 |
| `wpsio.dll` 导出 `KTxDocumentImporter::ImportFootnoteBody/ImportEndnoteBody/AddCommentReference/AddField/AddDocfieldStart-End`，`KTxRun::AddFootnoteReference/AddEndnoteReference/AddMath*` | `Inline::FootnoteReference/EndnoteReference/CommentReference`、`Note.blocks`、`Comment.blocks`、`Inline::Change`；独立 footnotes/endnotes/comments/embeddings/charts/media OPC 部件 |
| WPS COM 识别结果（InlineShapes/Comments/Revisions/Footnotes/Endnotes/TextColumns/Header Shapes） | 富对象 DOCX 真实互操作验证；见 `re/data/wps_rich_com_*.txt` |

## 已知边界（与完整 WPS 的差异）

- **定位**：这是可实际编辑、保存、导出并被 WPS 回读的 Writer 工作台，不是拥有 WPS 全部 20 余年积累子系统的逐像素完整克隆。界面里的待扩展按钮会明确提示，不会假装写入。
- **已进入模型的高级富对象**：行内图片（DrawingML inline picture + VML `imagedata` 读取；原始媒体字节 `MediaAsset`）；结构化图表（Bar/Column/Line/Pie/Scatter/Area，DrawingML chart 部件，GUI SVG 渲染）；OLE 嵌入对象（ProgID/ObjectID/ShapeID/原始字节/可选预览媒体，VML/OLEObject 写回）；批注（作者/缩写/日期/正文块 `Comment.blocks`，正文 `w:commentReference` 标记）；修订（`TrackedChange{info,kind,runs}` ↔ `w:ins`/`w:del` 及 `w:delText`，`w:trackChanges` 设置）；脚注/尾注引用 + 真正正文块（`word/footnotes.xml`、`word/endnotes.xml`）；文字水印（VML `textpath`，颜色/透明度/字号/方向）；分栏（`w:cols` num/space/sep）。
- **富对象剩余边界**：形状/艺术字/SmartArt/文本框/图表外部工作簿数据编辑/图片裁剪与文字环绕/浮动锚点布局/图片水印/多节各自水印与分栏/题注/引文/交叉引用/书签/公式语义/页面颜色尚未建模；修订 GUI 只自动捕获“新键入”的插入修订，删除修订可由读取 WPS 文档并编辑/重写，但 GUI 的 Backspace 尚未自动转化为 `w:del`；批注范围以引用标记锚定，不保存任意跨段的完整范围边界；OLE 为嵌入字节与元数据保留，不在界面内执行/激活 OLE 服务器；目录仍是静态可编辑条目。
- **排版**：GUI 是连续纸张画布与估算页数/页码，不是 WPS 的完整分页排版引擎；复杂表格自动布局、字距、断行/孤行/跨页控制、多节不同页眉页脚未逐像素复刻。HTML/PDF 输出为高保真近似，不保证与原版逐像素一致。
- **格式覆盖**：核心为 OOXML `.docx`；旧 `.doc/.wps/.wpt`、RTF、UOF、Word 2003 XML、OFD 等未重写。读取支持 transitional 命名空间并对 strict URI 做本地名兼容；加密/DRM OOXML 不支持。
- **ZIP/Deflate**：读取不支持 ZIP64/加密条目；写出统一 STORE（无压缩），文件体积较 WPS 的 DEFLATE 输出大但完全符合 OPC，WPS COM 实测可打开。
- **样式保真**：导入时将有效格式物化到 run，写出时同时保留样式引用与定义；复杂条件表格样式、主题色/字体全部变体、编号重启/覆盖、多节继承不完整。GUI 应用样式会保留已有 run 的直接格式覆盖，与 Word 直接格式优先理念一致。
- **统计口径**：引擎/GUI 的词数（CJK 按字、拉丁数字按词）与估算页数是自定启发式，不等于 WPS `Words.Count` 或真实排版页数。
- **PDF**：GUI 的“打印/另存 PDF”使用浏览器打印管线；Rust 后端不直接生成 PDF。`samples/*_wps.pdf` 是本机 WPS 打开验证产物。
- **安全/网络**：服务仅绑定 `127.0.0.1`，无认证的多用户远程服务设计；粘贴仅收纯文本、导出 HTML 转义并拦截 `javascript:` 等危险 scheme、路径仅保存到 `saved/<sanitized basename>`。不要将端口暴露到不可信网络。
- **动态验证**：WPS COM 调用仅驱动本机已安装的 WPS 打开/保存/导出测试夹具，不修改原安装、不绕过授权/DRM、不访问外网。界面中不支持的按钮只提示边界，不调用原 WPS 功能冒充自研实现。
