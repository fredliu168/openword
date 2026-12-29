# WPS Writer（Word 功能）逆向与 Rust 重写报告

分析对象：本机 `C:\Users\luiba\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\WPS Office.lnk` 指向的 WPS Office 安装。
工作区：`F:\project\wps2`。所有结论来自本报告列出的本地证据；原始安装文件未被修改。

## 1. 目标解析与样本身份

快捷方式解析（`WScript.Shell.CreateShortcut`）：

- TargetPath：`F:\Program Files\WPS Office\ksolaunch.exe`
- Arguments：`/prometheus /fromksolaunch /from=startmenu`
- WorkingDirectory：`F:\Program Files\WPS Office\`
- ksolaunch.exe FileVersion：`12,1,0,30321`，ProductName：WPS Office

安装目录并存 `12.1.0.29690` 与 `12.1.0.30321` 两套文件。本次静态分析全部针对较新的 `12.1.0.30321\office6`（下称 office6）。各模块均报告版本 `12,1,0,30321`。`wpsmain.dll` 文件描述为 “WPS Writer”。

| 模块（相对 office6） | 大小（字节） | SHA-256 | 架构/PE 基址/入口 RVA |
| --- | --- | --- | --- |
| wps.exe | 1,328,632 | `8c13d8cc21eb838c12ea0692ebda859457675519910aea3599784ef1a36a53e0` | PE32 i386 / `0x00400000` / `0x000BAADC` |
| wpsmain.dll | 16,732,152 | `c9068bd726757b26a46181396024dc4e4830b4699fc0d2e5afa348da272454cd` | PE32 i386 / `0x10000000` / `0x00851D54` |
| wpscore.dll | 31,461,880 | `3158e8f5f8c19a2f908b740529ece56f10aa6a7e3c3da6689a6aab5ec2509501` | PE32 i386 / `0x10000000` / `0x015BB2B9` |
| wpsapi.dll | 8,270,840 | `c793de204264852534bc9ec933aa8e14123927fedb6c8562b4658e8780e68aeb` | PE32 i386 / `0x10000000` / `0x004C5DCA` |
| wpsio.dll | 3,922,424 | `7598bfb54b367e77fd628290bd1f7981dd1cb48283110a69df615c838584a63e` | PE32 i386 / `0x10000000` / `0x001BD49F` |
| wpshtmlrw.dll | 1,731,064 | `6d68a0e7790f33a8e3dc8bc26974fcb4a13521d9f83b9cf02a5f8cf3f3008365` | PE32 i386 / `0x10000000` / `0x000E8DA2` |
| wpsxmlrw.dll | 1,473,016 | `b2e48bf4df0c46603330075aaaeb85443f762e72baefe322bbd2af621fe256e4` | PE32 i386 / `0x10000000` / `0x000E8FFD` |
| wpstablestyle.dll | 691,192 | `37c1c1ad4ff309c06048d0f13a320f586e433b39eb6b70dd5e8183d7a7041c43` | PE32 i386 / `0x10000000` / `0x00025F54` |

结构观察（`re/data/*.pe.json`，由 `re/tools/pe_inspect.py` 生成）：

- 全部为 32 位 x86 MSVC C++ PE，正常节名（`.text/.rdata/.data/.reloc` 等），`wpsio.dll` `.text` 熵约 6.49，未见外层加壳或虚拟机保护壳特征；大量导出名保留 MSVC 修饰，属于可直接按导出名定位的原生代码。
- `wpsio.dll` 导入 18 个 DLL，包括 `kso.dll`（1556 个符号）、`Qt5CoreKso.dll`、`Qt5GuiKso.dll`、`kbase.dll`、`krt.dll`、`tbb12.dll`、MSVC 运行库与 Win32 API。说明 Writer 的 UI/核心对象以 Qt + kso 核心对象体系组织。
- 本机 REA workbench 的 Ghidra/IDA/Hopper 后端不可用（无 JDK/Ghidra，Hopper 仅 macOS，Kuna 不支持 x86 PE），因此静态证据通过自写 PE 解析器 + Capstone 32 位反汇编 + 导出表/字符串交叉取得，未对原文件打补丁。

## 2. 模块角色与 Writer 主链路

### 2.1 启动与自动化入口

- `wps.exe` 仅导出 3 个函数：`GetHostInterface`、`ksGetHWND`、`wdGetApplicationObject`（RVA `0x00068AA0/0x00070340/0x000703A0`）。这是宿主/COM 自动化入口 `wdGetApplicationObject` 所在。
- `wpsmain.dll` 导出 `xmain`（RVA `0x00290500`）、`wdGetApplicationObject`（`0x00290430`）、`ksGetHWND`，以及 Qt 命令对象 `KxCoverSectionGalleryCommand`（封面页插入/删除、方向切换）、`KxWpsStatusZoomOptionCommand`（缩放）等。这一层是 Writer 的界面/命令层，不是文档格式内核。
- `wpsapi.dll` 仅导出 `KSGetApiGlobalEntry`（RVA `0x0000A750`），为旧 API/自动化桥。
- 动态验证使用系统注册的 COM ProgID `KWPS.Application`（另见 `KWPS.Application.9`、`Word.Application*` 兼容注册）。`New-Object -ComObject KWPS.Application` 返回版本 `12.0`、名称 `Microsoft Word`（WPS 兼容层自报），`Documents.Open/SaveAs2/ExportAsFixedFormat` 均实际驱动本机 WPS Writer。

### 2.2 文档 I/O 过滤器：`wpsio.dll`

`wpsio.dll` 导出 678 项，其中 16 项为非 MSVC 修饰的 C 入口：

| 导出 | 序号 | RVA | 说明 |
| --- | --- | --- | --- |
| `_TxCreateExportRegister` | 664 | `0x0007D300` | 导出过滤器注册 |
| `_TxCreateImportRegister` | 665 | `0x000A0F70` | 导入过滤器注册 |
| `_TxExport` | 667 | `0x0007F830` | 导出总入口 |
| `_TxImport` | 668 | `0x000847A0` | 导入总入口 |
| `_TxCreateClipDrawingImporter/_TxCreateEmbedImporter/_TxCreatePicImporter` | 662/663/666 | `0x000A1760/0x000A2FD0/0x000A3050` | 剪贴板绘图/嵌入/图片子导入器 |
| `filterpluginBuiltinExport/Import/FormatCorrect/Initialize/Terminate` | 673–677 | `0x000A17F0` 起 | 内置过滤器插件协议 |
| `_docr_lib_CreateSource3Ex/CreateSourceEx/Initialize/Terminate` | 669–672 | `0x000A3140` 起 | OCR 库桥（非文档核心） |

其余 662 项为 C++ 导入器类的导出方法，集中在 `KTxDocumentImporter`（225 个导出）、`KTxRun`（69）、`KTxMathContents`（47）、`KTxPropertyHelper`（35）、`KTxParagraph`（20）、`KTxStyles`（14）、`KTxNumbering`（5）、`KTxFonts`（3）等。类名与 `Tx/Dx`（Text Exchange）命名直接暴露了 Writer 导入器的对象模型。

#### 入口函数反汇编证据（线性反汇编，Capstone，模块 `wpsio.dll`）

`_TxImport` RVA `0x000847A0`（文件偏移 `0x00083BA0`，VA `0x100847A0`）：

```asm
100847a0  push ebp
100847a1  mov  ebp, esp
...
100847c5  cmp  dword ptr [ebp + 0xc], 0
100847c9  je   0x100848ac
100847cf  cmp  dword ptr [ebp + 8], 0
100847d3  je   0x100848ac
100847d9  push 0x1778
100847de  call 0x100a58de
100847e3  mov  ebx, eax
...
100847ea  mov  dword ptr [ebx], 0x102cea7c      ; 写入对象/虚表指针
```

`_TxExport` RVA `0x0007F830`（文件偏移 `0x0007EC30`，VA `0x1007F830`）：

```asm
1007f830  push ebp
1007f831  mov  ebp, esp
...
1007f855  push 0x7e98
1007f85a  call 0x100a58de
1007f85f  mov  ebx, eax
1007f864  mov  dword ptr [ebx], 0x102ce940
1007f86a  mov  dword ptr [ebx + 4], 0x102ce964
1007f871  call 0x1007d6e0
```

证据强度说明：以上是线性反汇编直接读出的指令；把 `0x100a58de` 解释为分配函数是依据紧邻的“尺寸入栈→返回指针写入对象并填虚表”模式，未逐指令追入该 callee。可以确认的是：导入/导出分别建立约 0x1778 / 0x7e98 字节的大型状态对象，并各自绑定虚表；与导出类体系一致。

#### 导入器导出方法（RVA / VA，基址 `0x10000000`）

| 类::方法 | RVA | 证据含义 |
| --- | --- | --- |
| `KTxDocumentImporter::EnterDocument` | `0x001412E0` | 进入文档 |
| `KTxDocumentImporter::EnterTable` | `0x00141480` | 进入表格块 |
| `KTxDocumentImporter::EnterRow` | `0x00141430` | 进入表格行 |
| `KTxDocumentImporter::EnterCell` | `0x00141290` | 进入单元格 |
| `KTxDocumentImporter::LeaveTable/LeaveRow/LeaveCell/LeaveDocument` | `0x00143C90/0x00143C40/0x00143B40/0x00143B90` | 离开结构上下文 |
| `KTxDocumentImporter::ImportStyles` | `0x00142BC0` | 导入样式表 |
| `KTxDocumentImporter::ImportParagraph/ImportSection/ImportSetting/ImportThemeFontLang` | `0x00142830/0x001429D0/0x00142B30/0x00142C90` | 导入段落/节/设置/主题字体语言 |
| `KTxDocumentImporter::AddBookmarkStart/AddBookmarkEnd` | `0x0013FFE0/0x0013FF80` | 书签起止事件 |
| `KTxDocumentImporter::AddCommentReference` | `0x001400C0` | 批注引用 |
| `KTxDocumentImporter::AddField` | `0x001402D0` | 域 |
| `KTxDocumentImporter::ImportFootnoteBody/ImportEndnoteBody` | `0x0000A390`（thunk） | 脚注/尾注正文 |
| `KTxDocumentImporter::BeginImport/EndImport` | `0x00140760/0x00140ED0` | 导入生命周期 |
| `KTxParagraph::AddRun` | `0x00157FC0` | 段落加入 run |
| `KTxRun::AddCommonText` | `0x001799D0` | 普通文本事件 |
| `KTxRun::AddTab/AddCr/AddEndLine/AddEndPage/AddSoftHyphen/AddNoBreakHyphen` | `0x0017BFD0/0x00179A30/0x00179EB0/0x00179F40/0x0017BDA0/0x0017B890` | 制表、回车、换行、分页、软/不换行连字符 |
| `KTxRun::AddFieldBegin/AddFieldSep/AddFieldEnd` | `0x0017A1C0/0x0017A2E0/0x0017A250` | 复合域三阶段 |
| `KTxRun::Add*` 其余事件（`AddMath*`、`AddEndnoteReference`、`AddFootnoteReference`、`AddSymbol`、`AddZeroSpace` 等，共 69 个导出） | 见导出文本 | run 事件高度细分；超链接由段落级 XML 事件承载 |
| `KTxStyles::AddParaStyle/AddRunStyle/AddTableStyle` | `0x00148B50/0x00148C20/0x00148D40` | 段落/字符/表格样式注册 |
| `KTxStyles::AttachDefChpx/AttachDefPapx` | `0x00148DE0/0x00148E00` | 默认字符/段落属性绑定 |
| `KTxPropertyHelper::GetPropFromBaseStyle` | `0x00139F40` | `basedOn` 基样式属性继承 |
| `KTxPropertyHelper::GetRunPropFromRunStyleAndRunDefault` | `0x0013A220` | run 样式 + run 默认属性合并 |
| `KTxPropertyHelper::GetRunPropFromParaStyle` | `0x00139FC0` | 段落样式对 run 属性的影响 |
| `KTxPropertyHelper::GetParaPropFromParaDefault` | `0x00139E50` | 段落默认属性 |
| `KTxPropertyHelper::IsListSameAsStyle` | `0x0013A3E0` | 列表与样式关系判定 |
| `KTxToggleHandle::HandleToggleProps` | `0x00138570` | 开关型属性（粗体/斜体等）处理 |
| `KTxNumbering::AddLevel/AddLevelOverride` | `0x00150890/0x00150910` | 编号层级 |
| `KTxFonts::Add` | `0x001561A0` | 字体表 |

这些是 PE 导出名称本身携带的语义证据（导出地址可在 `re/data/exports_wpsio.dll.txt` 复查）。它们直接决定了 Rust 模型应具备：段落/run/表格递归/样式继承/编号/书签/域等概念；也说明 Writer 导入采用“事件流 + 属性合并”而不是把 OOXML 原样透传。

### 2.3 OOXML 字符串证据（`wpsio.dll`）

`re/tools/extract_strings.py` 同时扫描 ASCII 与 UTF-16LE，共提取 `wpsio.dll` 27,266 条字符串。与 Word 格式直接相关的命中（TSV 列：文件偏移、RVA、编码、内容）：

| 文件偏移 | RVA | 编码 | 字符串 |
| --- | --- | --- | --- |
| `0x002D7450` | `0x002D8850` | UTF-16LE | `application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml` |
| `0x002D74F8` | `0x002D88F8` | UTF-16LE | `application/vnd.openxmlformats-officedocument.wordprocessingml.template.main+xml` |
| `0x0031B8C0` | `0x0031CCC0` | UTF-16LE | `http://schemas.openxmlformats.org/wordprocessingml/2006/main`（transitional WML 命名空间） |
| `0x00319FD0` | `0x0031B3D0` | UTF-16LE | `http://purl.oclc.org/ooxml/wordprocessingml/main`（strict WML 命名空间） |
| `0x0031E4A0` | `0x0031F8A0` | UTF-16LE | `...wordprocessingml.header+xml` |
| `0x0031E708` | `0x0031FB08` | UTF-16LE | `...wordprocessingml.footer+xml` |
| `0x0031E538` | `0x0031F938` | UTF-16LE | `...wordprocessingml.footnotes+xml` |
| `0x0031E5D8` | `0x0031F9D8` | UTF-16LE | `...wordprocessingml.comments+xml` |
| `0x0031E670` | `0x0031FA70` | UTF-16LE | `...wordprocessingml.endnotes+xml` |
| `0x002C3C34` | `0x002C5034` | UTF-16LE | `FileSaveWordDocx` |
| `0x002C3C10` | `0x002C5010` | UTF-16LE | `FileSaveWordDotx` |
| `0x0031D4DC` | `0x0031E8DC` | ASCII | `docx` |

旁证：同目录的 `wpshtmlrw.dll` 导出 `filterpluginBuiltinImport/PropImport/FormatCorrect/Initialize/Terminate`（以及 HTML/CSS/VML 解析类 `HtmlParser`、`CSS_CONTENT`、`KVml*`），`wpsxmlrw.dll` 含 `http://schemas.microsoft.com/office/word/2003/wordml` 等命名空间并导出 `filterpluginBuiltinImport/Export`。说明 WPS 对 HTML、Word 2003 XML 等也有独立过滤器，而 DOCX 主线由 `wpsio.dll` 的 `KTx*` 导入器/`_TxImport/_TxExport` 承载。

导入依赖中还能看到 `kso.dll!StgOpenStorageOnStream`、`IsEncryptOoxmlStorage`、`DecryptStorage_OOXML_S`、`DecryptStorage_DOC`、`EncryptStorage_DOC`（见 `re/data/wpsio.dll.pe.json`），显示加密容器/加密 OOXML 的解密逻辑在 `kso.dll` 层执行，而非 `KTxDocumentImporter` 明文路径；本次没有继续逆向该加密层。

### 2.4 排版核心：`wpscore.dll`

`wpscore.dll` 导出 142 项（详细见 `re/data/exports_wpscore.dll.txt`）。与 Word 行为相关的代表性符号（未修饰的 C 导出或 MSVC 修饰名解析）：

- `KSGetCoreGlobalEntry`（RVA `0x0083F390`）：核心全局入口。
- `KWpsNumberHelper`：`GetNumberMatched/GetNumberTemplateIndex/GetNumberTextLen/GetNumberValue/GetLastLevelValue`（编号/列表域求值），构造函数 RVA `0x0001A4A0`，方法如 `GetNumberValue@0x0001B900`、`GetNumberMatched@0x0001A690`。
- `KWpsAutoFormatHelperFuncs::ToDBC`（RVA `0x00014CF0`）：全角/半角自动格式转换；`TxGetAutoNumberText`（`0x00014EC0`）。
- `KSmartTOCHelper`：`ApplySmartTOC/RegisterContentEntry/UpdateContentEntryLevel/GetSmartTOCServ`（`0x004EF790/0x004EF910/0x004EF960/0x004EF820`），目录域内容条目管理。
- `KWpsCheckFontHelper`：`GetUsingFontsIndex`（`0x003E8370`）等字体使用检查。
- `_List_GetListInfo/_List_GetParaListLevel/_List_UpdateSelected`（`0x00622020/0x00622460/0x00625F50`）：段落列表信息。
- `TxConvertImageFormat`、`IsInlineShape`、`TxCreateContentControl` 等：图形/内容控件。

这层极其庞大（约 30 MB 代码/数据），本报告只把它作为行为参照（样式→run、编号、域、字体解析），未逐函数还原排版算法。Rust 重写保留了其中“文档语义”部分，不复制排版内核。

### 2.5 其它模块

- `wpstablestyle.dll` 导出 68 项，名称含大量表格样式/边框辅助（见导出文本），对应“表格样式”子系统。
- `wpsmain.dll` 中封面/缩放等命令类只涉及界面交互，Rust 版未实现对应 GUI 命令对象。

## 3. 动态行为与互操作验证

工具：本机 WPS Writer COM `KWPS.Application`，PowerShell 脚本位于 `re/tools/`。所有测试文档均为本次生成的测试夹具，写在 `samples/`。

### 3.1 WPS 生成参考 DOCX（作为 Rust 读取输入）

脚本 `re/tools/wps_make_reference.ps1`：新建隐藏文档，写入标题样式、混合 run（加粗/斜体/红色下划线）、Heading1/2、居中段落、ApplyBulletDefault 项目符号列表、ApplyNumberDefault 编号列表、书签、2×3 带边框表格、页眉页脚，保存为 WordprocessingML `.docx`（COM `SaveAs2(path, 16)`）。

生成文件 `samples/wps_reference.docx`（14,293 字节，SHA-256 `c8a07a3b1999f84080ff4a8db356067e47bb21b639759e503b4c0a01a88634e4`）。包结构检查（`re/tools/inspect_wps_ref.py`）：

- 19 个 ZIP 条目（含目录条目）；所有 XML 部件 `compress_type=8`（DEFLATE）。
- `word/styles.xml`、`word/document.xml`、`word/numbering.xml`、`word/theme/theme1.xml` 首个压缩字节分别为 `0xBD/0xED/0xED/0xED`，即 `BFINAL=1, BTYPE=10` —— WPS 实际发出的是**动态 Huffman** DEFLATE 块。Rust `deflate.rs` 能完整解出并通过 CRC-32，说明动态树/长度表/距离解码在真实 WPS 输出上可用。
- `word/numbering.xml`：`num 1→abstract 0`（`numFmt=bullet`），`num 2→abstract 3`（bullet），`num 3→abstract 1`（`numFmt=chineseCounting`, `lvlText="%1、"`），`num 4→abstract 2`（chineseCounting）。这是 WPS 中文环境 `ListFormat.ApplyNumberDefault()` 的真实行为，而不是英文 Word 常见的 `decimal`。Rust 读取器因此新增 `ListKind::ChineseCounting` 并以 `一、二、…、十一、` 渲染。
- `word/styles.xml` 中 `w:styleId` 为 `1..9` 的数字 ID（本地化内置样式映射），`Title=6`、Heading1=2、Heading2=3；仅靠 styleId 字符串 `Heading1` 会漏判，Rust 读取器通过 `w:pPr/w:outlineLvl` 与样式链正确识别标题级别。
- `docProps/core.xml` 的 creator 为模板默认 `非鱼`（本脚本设置内建属性的 COM 调用在 WPS 对象模型上抛异常，已从夹具脚本移除，不影响格式验证）。

Rust 读取结果（`dist/wps-word.exe info` 与 `samples/wps_reference.json`）：19 个统计段落（含表格单元格内段落）、1 个表格、4 个列表项、3 个带大纲级别段落；标题、混合 run 格式（`加粗` bold=true、`斜体` italic=true、`红色下划线` underline=true, color=`FF0000`，相邻 run 未被污染）、居中、2×3 表格、页眉页脚全部解析正确。自动化测试 `wps_authored_reference_is_parsed_faithfully` 固化这些断言。

### 3.2 Rust 写出 → WPS 打开（正向互操作）

Rust 通过 `examples/build_demo.rs` 生成 `samples/rust_features.docx`（53,018 字节，SHA-256 `f7207ca960074b94075b82c9990ffd88ce241917f6359a414138a192b9f52dfd`），包含标题/副标题/多级标题、混合 run 格式、外部超链接、内部锚点、中文与英文编号、1.5 倍行距、左右缩进、横向/纵向合并单元格及底纹、页眉页脚。

用 `re/tools/wps_validate_output.ps1` 驱动真实 WPS 只读打开并导出 PDF，结果（`re/data/wps_validation.txt`）：

```
wps.com version=12.0 name=Microsoft Word
paragraphs=39 tables=1 hyperlinks=2 words=273
table1 rows=4 columns=3
table1.sample=模块 | 职责 | 逆向证据 | 跨两列单元格 | 第三列
header=Rust Writer · 功能演示页眉
footer=由 wps-word-rs 生成 · 页脚
p1 style=标题 text=Rust Writer 功能演示
p2 style=副标题 text=基于 WPS Office 12.1.0.30321 逆向证据重写的核心 DOCX 引擎
p3 style=标题 1 text=1. 字符与段落格式
p4 style=正文 text=普通文本，加粗、斜体、红色下划线加粗、黄色底纹、x2 上标、fn main() 等宽字体。
...
pdf=F:\project\wps2\samples\rust_features_wps.pdf bytes=135686
status=ok
```

结论：WPS 不仅无修复提示地打开 Rust 生成的 DOCX，还把 Rust 自定义样式表正确映射为本地化内置样式名（标题/副标题/标题 1），识别出表格 4×3、2 个超链接、页眉页脚，并成功排版导出 135,686 字节 PDF（`samples/rust_features_wps.pdf`，SHA-256 `c0b2d1b8001df7452ced873896a0bdb34d4ab70682aa197224ddfdb0876b117d`）。早先对另一份 CLI `new` 生成文档的验证也显示 `paragraphs=3 tables=0 words=44` 且文本逐字一致。

补充的格式抽查（同一 COM 打开过程，在交互会话中打印）：表格 `Cell(1,1)=模块`、`Cell(2,1)=跨两列单元格`、`Cell(2,2)=第三列`；第 4 段前若干字符的 `Bold/Italic` 属性可读；页眉页脚字符串与 Rust 写入一致。PDF 由 WPS 导出，仅作 WPS 接受度的证据，PDF 生成逻辑不属于 Rust 重写范围。

### 3.3 WPS 参考文档 → Rust 重写 → WPS 再次打开（回环）

`dist/wps-word.exe convert samples\wps_reference.docx samples\wps_reference_rewritten.docx` 把 WPS 生成的文档经 Rust 解析为模型、再写出新 OPC 包（STORE 条目）。用 WPS COM 分别验证原文件与重写文件：

| 指标（WPS COM 自身读数） | 原始 `wps_reference.docx` | Rust 重写 `wps_reference_rewritten.docx` |
| --- | --- | --- |
| Paragraphs.Count | 21 | 21 |
| Tables.Count | 1 | 1 |
| Words.Count | 91 | 91 |
| 第 1 段样式 | 标题 | 标题 |
| 第 3 段样式 | 标题 1 | 标题 1 |
| 表格 | 2×3，内容一致 | 2×3，内容一致 |
| 页眉/页脚 | 存在且一致 | 存在且一致 |
| COM 导出状态 | ok | ok |

日志：`re/data/wps_validation_reference_original.txt` 与 `re/data/wps_validation_reference_rewritten.txt`。这说明 Rust 重写后的 OOXML 足以让 WPS 重建相同的段落/表格/词数计数与内置样式语义。注意：本引擎自己的 `document_stats` 对同一 WPS 样本给出 19 段落/82 词，因为统计口径是自定的（递归计单元格段落、CJK 按字计词），不等同于 WPS COM 的 `Paragraphs.Count`/`Words.Count`。

## 4. 从证据到 Rust 设计

```
DOCX bytes
  │ ZipArchive::read                (src/zip.rs)        中心目录→本地头→STORE/DEFLATE→CRC32
  ▼
raw XML parts ── inflate_raw       (src/deflate.rs)    fixed/dynamic Huffman, 重叠距离拷贝
  │ roxmltree DOM
  ▼
Reader (src/reader.rs)
  ├─ theme1.xml → ThemeFonts       主题 major/minor latin/eastAsia
  ├─ numbering.xml → Numbering     num→abstract→lvl→numFmt（含 chineseCounting）
  ├─ styles.xml → StyleSheet       docDefaults + basedOn 链 + rPr/pPr 部分属性
  ├─ document.xml → blocks         段落/run/超链接/表格/内容控件解包
  ├─ rels + header/footer          关系解析、路径归一化、页眉页脚
  └─ core.xml → Metadata
  ▼
Document (src/model.rs + src/edit.rs)
  blocks: Paragraph{style_id, resolved ParaFormat, inlines[Run|Hyperlink]}
          Table{rows[Cell{blocks, gridSpan, vMerge, shading...}]}
  ▼
输出
  ├─ Writer (src/writer.rs)  document/styles/settings/numbering/header/footer/rels/[Content_Types]/core/app → STORE ZIP
  ├─ export.rs               text / Markdown / HTML（CSS、转义、安全 href、列表编号）
  ├─ import.rs               txt / Markdown 子集
  └─ serde JSON              json / build <model.json>
```

设计对应关系：

1. **事件→树**：WPS `KTxDocumentImporter::Enter*` 是事件式的；Rust 选择等价的递归树。`AddRun/AddCommonText/AddTab/AddCr/AddEndPage` 等映射为 `Paragraph.inlines` 与 run 文本内的 `\n`/`\t`，写出时还原为 `<w:t>/<w:br/>/<w:tab/>`。
2. **样式不是单层格式**：`KTxPropertyHelper` 的多个 `GetRunPropFrom*` 方法证明 run 属性是多来源合并。Rust `RunProps/ParaProps` 用 `Option<T>` 表达“未指定”，`StyleSheet::chain()` 沿 `basedOn` 递归（带环保护），`merge_from/apply_to` 完成 `docDefaults → 默认段落样式 → 段落样式 → 字符样式 → 直接 rPr` 覆盖；段落同理。读取后将结果物化到 `RunFormat/ParaFormat`，所以导出器无需再次理解样式链。
3. **开关属性的隔离**：WPS 有 `KTxToggleHandle::HandleToggleProps`；OOXML 中 `w:b` 等是开关属性。Rust 解析 `val` 缺省/`1`/`true` 为真，`0`/`false` 为假，并在写出直接格式时显式输出 `w:b w:val="0"` 等以覆盖样式继承，保证 WPS 参考样本相邻 run 的粗斜体不串扰。
4. **编号本地化**：`KTxNumbering::AddLevel` + 实测 `chineseCounting` ⇒ `ListRef{level, kind}`；写出时为 7 种编号各生成一个 9 层 `abstractNum` 与对应 `num`（numId 1..7）。
5. **表格模型**：`EnterTable/EnterRow/EnterCell` ⇒ `Table.rows[].cells[].blocks[]`；读取 `tblGrid/gridSpan/vMerge/tcW/shd/vAlign/tblBorders`；写出 `tblPr/tblGrid/tr/tc`，嵌套表格由 `Cell.blocks` 递归写出，单元格末尾保证段落。
6. **OPC 关系**：`document.xml.rels` 既解析超链接（`TargetMode=External`）也解析 header/footer 部件；写出时为超链接建 external 关系，页眉页脚各自建 `.rels`（若其内部有链接）。
7. **纯 Rust 数据路径**：ZIP/DEFLATE/CRC32/模型/编辑/导出/HTML 转义均为自写；第三方仅 XML DOM 解析（roxmltree）与 JSON 序列化（serde/serde_json），均可离线 vendored 构建。

## 5. 验证汇总

- `cargo test --offline`：12 项通过（5 项 lib 单测：CRC32 已知向量、raw DEFLATE fixed/stored/long-fixed、ZIP store 回环；6 项集成测试；1 项文档测试）。
- 集成测试覆盖：模型→写出→读回全部断言（格式/样式/列表/合并单元格/嵌套宽度缺省保持/页眉页脚/元数据）；JSON 模型序列化回环；WPS 参考 DOCX 真实解析；跨 run 替换保留格式与边界；样式应用/插入/删除/对齐；HTML 注入转义、危险 `javascript:` 链接不输出 href、中文编号 一..十二；CJK/拉丁统计。
- WPS COM 互操作：Rust→WPS（打开/COM 查询/导出 PDF）通过；WPS→Rust→WPS 回环计数一致。
- 构建复现：`cargo build --offline --release` 成功；`dist/wps-word.exe` 1,178,624 字节，SHA-256 `f76fb0042b9285e3551ac7272dafff6c3f6bdd49a0f674edc8f7c9a1683f608f`。

## 6. 未完成/未知项（明确边界）

- 未逆向/重写 `wpscore.dll` 的完整排版内核（断行、字距、表格自动布局、分页回填、渲染）；仅实现可序列化的语义格式。因此 HTML 是近似视觉呈现，不保证与原版逐像素一致。
- `wpsmain.dll` 的 Qt 界面、插件、封面/缩放等命令对象未重写；交付形态是库+CLI。
- 旧二进制 `.doc/.wps/.wpt`、RTF、UOF、Word 2003 XML、HTML 导入等由其它过滤器/核心模块处理，本次未逐格式还原；Rust 仅以 DOCX 为主，附带 txt/Markdown 子集与 HTML/Markdown/文本导出。
- 加密/DRM OOXML、数字签名、IRM：只从导入表确认由 `kso.dll` 处理，未追入；Rust 不支持打开加密文档。
- 图片/图表/SmartArt/OLE/文本框/批注/脚注尾注正文/修订/复杂域/内容控件语义：静态导出证据显示 WPS 有 `ImportEmbedTTFFont`、`ImportFootnoteBody`、`AddCommentReference`、`AddDocfieldStart/End`、`ImportMetroBlob`、`AddDmlShape` 等大量子系统；Rust 当前只保留正文/表格/超链接/页眉页脚/列表等核心语义，脚注仅保留引用编号，数学文本回退为普通字符，图形/批注/修订内容不保留。
- 样式重写是“语义近似”：写出时把解析后的有效直接格式与基本样式定义一并写出；复杂条件表格样式、主题色/主题字体全部变体、编号覆盖（lvlOverride/startOverride）、多节 section 的页码/分栏继承未完整实现。WPS 回环验证只针对本报告夹具，不等价于对任意复杂真实文档的无损保证。
- 性能/安全：未做 fuzz；XML 实体由 roxmltree 限制；ZIP 单条目限制 512 MB、不支持 ZIP64/加密条目。对大文档的流式处理未优化（当前整包读入内存）。

## 7. 证据文件索引

- `re/data/*.pe.json`：8 个模块完整 PE 解析（sections、imports、exports、哈希）。
- `re/data/exports_*.txt`：各模块导出表（序号、RVA、符号）。
- `re/data/strings_wpsio.dll.tsv` 等：ASCII/UTF-16LE 字符串及文件偏移/RVA。
- `re/data/wps_validation*.txt`：三次 WPS COM 验证输出。
- `re/tools/pe_inspect.py`、`pe_summary.py`、`exports_summary.py`、`extract_strings.py`、`disasm.py`、`inspect_wps_ref.py`、`wps_make_reference.ps1`、`wps_validate_output.ps1`：全部可复现工具。
- `samples/`：参考夹具、Rust 产物、WPS 验证 PDF 与导出结果。

## 8. GUI 客户端重写（v0.2.0）

### 8.1 设计取舍

原始逆向证据主要覆盖文档 I/O、对象模型与排版语义；没有足够证据对 WPS 的 Qt 界面逐像素复制，也不应把界面资源里成千上万的命令对象逐一重写为不可维护的假实现。因此 GUI 采用“Rust 内核 + 本地 Rust HTTP 宿主 + 内嵌 WPS Writer 风格 SPA + Edge 应用窗口”的交付形态：

- 宿主：`src/server.rs`，只用 `std::net::TcpListener`、线程与 `serde_json`；仅绑定 `127.0.0.1`，无外部 web server 依赖。前端 `index.html/app.css/app.js` 通过 `include_str!` 编入二进制。
- 启动：`wps-word gui [--port N] [--no-open]` 默认 8765（占用自动尝试后续 19 个端口），以 `msedge.exe --app=http://127.0.0.1:PORT/ --window-size=1480,950 --user-data-dir=<temp>` 打开独立桌面窗口；`WPS_WORD_BROWSER` 可覆盖浏览器路径，找不到 Edge 时尝试 Chrome，最后退回默认浏览器。
- API：`/api/new`、`/api/samples`、`/api/open`、`/api/open_sample`、`/api/save`、`/api/build`、`/api/export`、`/api/shutdown`、`/api/health`。保存名做 basename/非法字符/长度清理并固定写 `saved/<name>.docx`；样例名拒绝路径分隔符与 `..`。
- 标题栏、7 个 Ribbon 选项卡、样式库、导航窗格、标尺、状态栏、打印媒体查询、约 150 个控件/图标全部手写，无 npm/CDN/图标字体。

### 8.2 DOM ↔ Rust 模型的重建

GUI 编辑区使用 `contenteditable` 作为所见即所得表面，但保存不是把 HTML 交给 Word，而是精确反序列化为 `Document` JSON：

- 渲染：Rust 模型 → `renderBlocks`。段落输出完整段落 inline CSS（margins/text-indent/line-height/alignment/shading）与样式链求值后的 base run CSS；每个 run 只输出相对 base 的差量（字体、字号、粗斜/上下标、颜色、高亮、删除线等），因此新键入文字会自然继承段落样式，而直接格式覆盖保持可见。
- 还原：`buildModelFromDom` 递归段落/表格/页眉页脚；表格根据 `rowspan` 重新合成 `vMerge=continue` 单元格，支持嵌套；每个文本节点通过 `getComputedStyle` + 祖先链还原为 `RunFormat`（bold/italic/underline/strike/font_ascii/font_east_asia/size_half_points/color/highlight/vert_align/all_caps/small_caps）。段落读取 computed margins/text-indent/text-align/line-height/background 与 data 属性；列表读取 `data-list-kind/level`。这与 Rust 侧 `resolve_run/resolve_para` 的最终格式语义等价。
- 样式应用：`styleChain(styleId)` 解析 `basedOn`，`resolveRunBase/resolveParaFormat` 计算目标样式，直接更新段落 data 属性与 CSS；DOM 回到模型时 style_id + 有效 run/paragraph 格式一并写出。
- 编辑历史：自定义存取 `editor/header/footer.innerHTML` 快照，支持跨格式操作撤销/重做；所有格式按钮最终通过 `execCommand` 或 ZWSP 承接格式 + `normalizeSizeMarkers` 处理任意磅值字号（execCommand 仅支持 1–7 级，故将标记级转换为精确 px）。
- Enter 规范化：拦截段尾 Enter，为下一段解析样式的 `next_style`（标题/题名后回到 Normal），复制同一段落的对齐/缩进/底纹/列表信息但清除直接字符格式；避免 Chrome 在段尾遗留哨兵 `<br>` 造成 DOCX 多出换行或把上一段下划线/删除线带入新段。Shift+Enter 保留软换行 `<br>`；段中 Enter 交还浏览器拆分并在序列化时忽略尾部哨兵 BR。
- 查找：在编辑区文本节点上构造全局偏移表，Range 跨节点精确选择；全部替换在文本节点层执行并广播脏状态/历史/导航/统计。

### 8.3 GUI 实测结果

Rust 内核测试仍为 12 项全过。GUI 使用 **真实 Chrome 159（headless + CDP）** 做端到端交互，两套脚本共 40 项检查全部 PASS：

- `re/tools/gui_cdp_test.mjs`：CDP 连接、Runtime/Log/Page 启用、初始载入摘要与真实点击保存。无 console/runtime error；初始文档 DOM 34 个正文/单元格段落 + 1 表，模型统计 35 段/1 表/4 标题/8 列表项/2 链接/263 词，与 Rust 原始模型一致。
- `re/tools/gui_e2e_test.mjs`（23 PASS，日志 `re/data/gui_e2e.log`）：真实 `Input.insertText` 键入、Enter 分段；选词加粗；字体“微软雅黑”+18pt；打开调色板选 `C00000`；居中；项目符号；超链接对话框；插入 2×3 表头表格并在表头/表体单元格键入；保存 `saved/gui_e2e_test.docx`；撤销/重做；全部替换；横向/纵向切换；字数统计/快捷键/关于模态框；无未捕获异常。
- `re/tools/gui_more_test.mjs`（17 PASS，日志 `re/data/gui_more.log`）：样式库应用 Heading1（style_id=Heading1、outline=0、run bold、32 half-points、DOM 21.33px/700）；`FFFF00` 高亮；斜体、下划线、删除线互不串扰；默认输入颜色回到纯黑 `000000`；中文编号 DOM 标记 `一、`/`二、`、Enter 连续新项、模型 `chinesecounting`；表格选择器 8×8 单击插 2×3；导出 DOCX/HTML/MD/TXT/JSON 五种浏览器下载全部落盘；打开对话框列出样本；打开 WPS 生成样本后标记含 `• • 一、 二、`、1 表、样式库本地化；查找 `逆向概览` 命中 `1 / 1 处`；无未捕获异常。
- 真实保存回读：首次 GUI 保存的 `saved/rust_features.docx` 被 `wps-word.exe info` 读回为 `35 段落, 1 表格, 4 标题, 8 列表项, 2 超链接, 263 词`，重新导出的 Markdown 与原始 `samples/rust_features.md` 逐字一致。后续 GUI 保存的两份编辑文档经 Rust JSON 读回逐 run 验证：`章节标题`、第二段 5 个 run（普通黑色 `000000` / 高亮 `FFFF00` / 斜体 / 下划线+删除线）；列表两项均为 `chinesecounting` 且无尾部换行；表格 2×3。副本见 `samples/gui_linked_demo.docx`、`samples/gui_formatting_demo.docx`。
- WPS 互操作：`samples/gui_formatting_demo.docx`（原 `saved/gui_more_test.docx`）用 WPS COM 只读打开状态 `ok`，识别 paragraphs=13/tables=1（2×3）/words=31，文本逐项可读；`saved/gui_e2e_test.docx` 同样被 WPS 打开为 tables=1 hyperlinks=1 并读出表头/表体文字。说明浏览器编辑→Rust 模型→OOXML→WPS 全链路闭合。
- 截图：`docs/gui_home.png`、`docs/gui_editing.png`、`docs/gui_wps_reference.png`。

### 8.4 GUI 未覆盖项

界面保留但不写文档的入口（点击提示）：图片/截图/形状/图表/SmartArt/文本框/艺术字、书签/交叉引用、题注/尾注/引文、水印/分栏/页面颜色、批注/修订。脚注仅插入上标引用文本；页码为静态文字；目录为静态可编辑条目；段落下边框仅界面提示；页面为连续纸张而非分页排版；PDF 由系统打印管线生成。这些边界与 README 一致，不冒充已重写。

## 9. v0.3.0：高级富对象进入 Rust 文档模型

### 9.1 模型扩展（`src/model.rs`）

| 领域 | Rust 类型与字段 | JSON 内联标签 |
| --- | --- | --- |
| 图片 | `Inline::Image(Image{media_id,name,alt,width_emu,height_emu})` + `Document.media: Vec<MediaAsset{id,filename,content_type,data:Vec<u8>}>` | `type:"image"` |
| 图表 | `Inline::Chart(Chart{id,title,kind:ChartKind,categories,series:Vec<ChartSeries{name,values}>,width_emu,height_emu})`，`ChartKind=Bar/Column/Line/Pie/Scatter/Area` | `type:"chart"` |
| OLE | `Inline::Ole(OleObject{id,name,prog_id,shape_id,data:Vec<u8>,preview_media_id})` | `type:"ole"` |
| 脚注/尾注 | `Inline::FootnoteReference{id}` / `Inline::EndnoteReference{id}`；`Document.footnotes/endnotes: Vec<Note{id,blocks:Vec<Block>}>` | `type:"footnote_reference"` / `"endnote_reference"` |
| 批注 | `Inline::CommentReference{id}`；`Document.comments: Vec<Comment{id,author,initials,date,blocks}>` | `type:"comment_reference"` |
| 修订 | `Inline::Change(TrackedChange{info:RevisionInfo{id,author,date},kind:ChangeKind::Insertion/Deletion,runs:Vec<Run>})`；`Document.track_changes: bool` | `type:"change"` |
| 水印 | `PageSetup.watermark: Option<Watermark{text,color,opacity,font_size_pt,diagonal}>` | `page.watermark` |
| 分栏 | `PageSetup.columns: u16, column_space_twips: u32, column_separator: bool` | `page.columns/...` |

向后兼容：新字段均带 `#[serde(default)]`；旧文档/旧 JSON 缺省为无富对象、1 栏、无水印、`track_changes=false`。`Document.stats`（`edit.rs`）新增 `images/charts/ole_objects/footnotes/endnotes/comments/revisions/columns/has_watermark`，CLI `info` 末尾新增“富对象: …”行。

### 9.2 OPC 读写对照

| 富对象 | 读取依据 | 写出部件/关系 |
| --- | --- | --- |
| 图片 | `w:drawing/wp:inline|anchor` → `a:blip@r:embed` → document rels → `word/media/*`；`wp:extent@cx/cy`；`wp:docPr@name/descr`；兼容 `mc:AlternateContent` 与 VML `w:pict/v:imagedata` | `word/media/<safe filename>` + `rIdMediaN`（`…/relationships/image`）+ DrawingML inline picture；`[Content_Types]` 图片 Default MIME |
| 图表 | `w:drawing` 内 `c:chart@r:id` → document rel → `charts/chartN.xml`；解析 `c:title/c:rich/a:t`、`c:barChart/bar3DChart/lineChart/pieChart/scatterChart/areaChart`、`c:ser/c:tx`、`c:cat|strCache|numCache`、`c:val|yVal` | `word/charts/chartN.xml`（`c:chartSpace`、标题、plotArea、各系列 cached categories/values、轴/图例）+ `rIdChartN`（`…/relationships/chart`）+ Content Types Override `drawingml.chart+xml` |
| OLE | `w:object` → `v:imagedata@r:id` 预览 + `o:OLEObject@ProgID/@ObjectID/@ShapeID/@r:id` → `word/embeddings/*` 字节 | `word/embeddings/oleObjectN.bin` + `rIdOleN`（`…/relationships/oleObject`）+ `w:object/v:shape/v:imagedata/o:OLEObject`；Default `bin` → `application/vnd.openxmlformats-officedocument.oleObject` |
| 脚注/尾注 | 主文档 run 内 `w:footnoteReference@w:id` / `w:endnoteReference@w:id`；`footnotes.xml|endnotes.xml` 中非 separator/continuation 的 `w:footnote|w:endnote@w:id` → 递归 `parse_block_container` 得到完整 `blocks` | 引用 run 带上标 rPr；`word/footnotes.xml|endnotes.xml` 含 `w:type="separator" id=-1` 与 `continuationSeparator id=0`，每个 Note 写完整块；rels `…/footnotes|endnotes`；Content Types Override |
| 批注 | 主文档 run 内 `w:commentReference@w:id`；`comments.xml` 的 `w:comment@w:id/@w:author/@w:initials/@w:date` → blocks | `w:commentRangeStart/w:commentReference/w:commentRangeEnd` 引用 run；`word/comments.xml` 含作者/缩写/日期与完整 blocks；rels `…/comments`；Content Types Override |
| 修订 | 段落内 `w:ins` → Insertion，`w:del` → Deletion；run 文本读取 `w:t`/`w:delText`；读取 `w:revision author/date`；`settings.xml` 的 `<w:trackChanges/>` | `<w:ins w:id w:author w:date>…</w:ins>` 或 `<w:del …>…<w:delText>…</w:delText></w:del>`；settings 写 `<w:trackChanges/>` |
| 水印 | 默认页眉（或任一 header rel）中 `v:shape/v:textpath@string`，解析 fillcolor/opacity/font-size/rotation；纯水印段不进入 header blocks | 默认 `word/header1.xml` 末尾追加 `<w:pict><v:shape ... o:opacity="…"><v:fill .../><v:textpath string="…" style="font-family:宋体;font-size:Npt"/></v:shape></w:pict>`；有水印即使 header 为空也生成 header1.xml/关系/Content Type |
| 分栏 | `sectPr/w:cols@w:num/@w:space/@w:sep` | `sectPr/w:cols w:num … w:space … [w:sep="1"]` |

二进制/媒体在包内以 STORE 写入，`ZipArchive` 读回；`media` 资产在包内按安全化且去重的文件名写入，读取用规范化包路径作为稳定 id。图片/图表/OLE 均可出现在正文段落、表格单元格、页眉页脚、脚注尾注或批注块中，因为 `PartWriter` 对每个部件独立收集关系并生成对应 `.rels`。`RichCollector` 全局分配 chart/ole/drawing id 与媒体目标名，避免多部件编号冲突。`DocumentStats`/`app.xml` 保持正常，CLI `info` 显示富对象计数。

### 9.3 自动化验证

Rust `cargo test --offline`：**15 项全过**（5 lib + 6 integration + 3 `tests/rich_objects.rs` + 1 doc-test）。新增 `tests/rich_objects.rs`：

1. `rich_objects_roundtrip_through_real_opc_parts`：构造含 1 图（真 PNG 30,743B）、2 个预览媒体、柱形图（2 系列×4 分类）、OLE（真实字节）、脚注/尾注正文、批注、插入+删除修订、水印（C0C0C0/0.35/48pt/对角）、双栏/480 twips/分隔线、页眉页脚的文档；校验包内 9 个关键部件的存在/Content Types/关系/图表 XML/水印 VML；读回逐项断言模型值时/尺寸/图表/二进制/正文/作者/修订，二次写出再读回稳定。
2. `all_chart_kinds_and_markdown_html_export`：Bar/Column/Line/Pie/Scatter/Area 六种图表各自写出→读回 kind、系列值、分类，并产出内联 SVG HTML 与 Markdown 图表占位。
3. `rich_exporters_cover_new_inlines`：HTML 含 base64 `<img>`、SVG `<figure class="doc-chart">`、OLE 徽章/预览、`<ins>/<del>`、脚注/批注上标；Markdown 含图片/图表/OLE/脚注/修订标记；文本投影含引用编号与修订文本。

GUI 自动化新增 `re/tools/gui_rich_test.mjs`：**17/17 PASS**（日志 `re/data/gui_rich.log`），原 `gui_e2e_test` 23/23、`gui_more_test` 17/17 回归全部通过，总计 **57 项 PASS**。覆盖：水印/分栏对话框到模型+实时 CSS；脚注/尾注对话框插入引用与正文、点击编号编辑；选择文字添加批注并生成锚点/正文；修订模式键入生成 `<ins>` 与 `Inline::Change`；图表对话框/点击编辑实时 SVG；OLE 对话框嵌入；CDP `DOM.setFileInputFiles` 驱动真实图片上传；保存后经 `rich_features.docx` 打开渲染 1 图/3 图/1 OLE/脚注/尾注/批注/增删修订/水印/双栏。截图见 `docs/gui_rich_editing.png` 与 `docs/gui_rich_objects.png`。

### 9.4 WPS COM 真实互操作证据

`re/tools/wps_probe_rich.ps1` 只读打开产物并查询 WPS 对象模型；日志 `re/data/wps_rich_com_engine_doc.txt`、`wps_rich_com_gui_doc.txt`：

| 产物 | WPS COM 读数 |
| --- | --- |
| `samples/rich_features.docx`（Rust 模型→写出） | paragraphs=16, **inline_shapes=5**, comments=1, revisions=2, footnotes=1, endnotes=1, text_columns=2, header_shapes=1, status=ok；PDF 导出 674,040 字节 |
| `samples/gui_rich_demo.docx`（GUI 录入→DOM→Rust→写出） | paragraphs=4, inline_shapes=3, comments=1, revisions=1, footnotes=1, endnotes=1, text_columns=2, header_shapes=1, status=ok；PDF 导出 310,107 字节 |

`re/data/wps_validation_rich_features.txt`、`wps_validation_gui_rich.txt` 保存 `wps_validate_output.ps1` 输出；PDF 为 `samples/rich_features_wps.pdf`、`samples/gui_rich_demo_wps.pdf`。这证明 WPS 不仅无错误打开，还把我们的富对象识别为真正的 InlineShape（图片/图表/OLE）、批注、修订、脚注尾注、双栏与页眉水印形状，而不是当作未知附件或纯文本。

### 9.5 v0.3.0 剩余边界

- 修订：Rust 读写/渲染 `w:ins` 与 `w:del`（含 `delText`、作者、日期、ID）；GUI 自动记录新键入为插入修订，Backspace/删除尚未自动包装 `w:del`，也尚未实现接受/拒绝修订的界面动作。
- 图片仅行内（inline）布局；浮动锚点、文字环绕、裁剪、旋转、透明色、图片水印、截图/形状/SmartArt/艺术字/文本框尚未建模。
- 图表结构化数据存内嵌缓存（无需外部 xlsx），但编辑图表后不会生成/更新可选嵌入式工作簿；WPS/Word 可显示缓存图形，数据编辑功能取决于应用是否要求 externalData。
- OLE 为字节与元数据保留、VML 预览/徽章显示，不在 Rust/GUI 内激活 OLE 服务器；任意 OLE 服务器生成的原生二进制可由本引擎原样透传，但 GUI 新插入的是通用 Package 二进制。
- 批注保存作者/缩写/日期/正文块与引用位置；任意跨段范围的精确 commentRangeStart/End 边界不保留，仅以正文标记锚定。脚注/尾注正文支持完整 Blocks（由 API/WPS 导入时可含富对象），GUI 对话框录入纯文本段落。
- 水印为文字水印（默认页眉 VML），分栏作用于单一节；多节各自水印/分栏/页眉页脚、页面颜色、题注/引文/交叉引用/自动更新域仍未实现。
- 连续纸张画布与估算页数的排版边界不变；CSS multi-column/图表/水印/GUI 显示为高保真近似，最终打印/分页以 WPS 等完整排版引擎为准。
