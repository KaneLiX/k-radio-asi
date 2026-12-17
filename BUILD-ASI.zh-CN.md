# 编译与测试说明（交给 Gemini 或自己操作）

源码目录：`E:\GTA6\own-radio-asi`。这是 https://github.com/Cosatal/Own-Radio v1.0.0 的副本，改动都在 git 分支 `larp-asi` 上，可以用 `git diff main` 查看全部改动。

**全程不要往 `E:\GTA6\Larp` 或游戏文件夹里复制任何东西。** 所有测试都在 `%TEMP%` 的临时文件夹里进行，测完自动删除。是否安装到游戏，由用户自己决定。

## 第 1 步：安装 Rust（二选一）

**A. MSVC 工具链（推荐，和原作者的编译方式相同）**
1. 安装 Visual Studio 2022 Build Tools，勾选「使用 C++ 的桌面开发」，或者至少勾选「MSVC v143 x64/x86 生成工具」和「Windows 11 SDK」。
2. 安装 Rust：从 https://rustup.rs 下载 `rustup-init.exe`，选默认的 `x86_64-pc-windows-msvc`。

**B. GNU 工具链（不装 Visual Studio）**

```powershell
rustup-init.exe -y --default-host x86_64-pc-windows-gnu --profile minimal
```

GNU 工具链自带链接器。如果编译时报 `dlltool` 或链接错误，就改用 A。

装好后打开一个新的 PowerShell，检查 `cargo --version` 能输出版本号。

## 第 2 步：编译、测试、打包

```powershell
cd E:\GTA6\own-radio-asi
powershell -ExecutionPolicy Bypass -File .\build-asi.ps1
```

脚本按顺序做这些事：
1. `cargo test --release --locked`：运行单元测试。包括电台名长度截断、回调里 panic 不会让游戏崩溃、台标贴图重排、文件名解析歌手和歌名、音乐扫描只收 mp3/flac/wav 等文件（含子文件夹）。
2. `cargo build --release --locked`：编译出 `target\release\k_radio.dll`。
3. **加载测试** `examples\load_asi.rs`：把 dll 改名为 `k_radio.asi`，放进 `%TEMP%` 里新建的 `mods` 临时文件夹，然后像 larp 的 mod 加载器一样用 `LoadLibraryW` 加载它。依次检查：
   - `LoadLibraryW` 在 2 秒内返回，不会卡住 larp；
   - 没有任何 `XInput*` 导出函数，说明代理已经去掉；
   - `.asi` 旁边生成了 `k_radio.log` 和 `k_radio.ini`；
   - 日志里有 `[+N ms]` 耗时、`version check`、`settings read`、`waiting for the game's image`；
   - 再加载一份改了名的副本时，第二份会自己关掉（`another copy ... stays off`）；
   - 测试进程不是游戏，所以日志里不能出现 `found at 0x`。
4. 打包到 `dist\`。

**可选：真实音乐测试。** 准备一个文件夹，里面至少有 1 个 `.mp3`、1 个 `.flac`、1 个 `.wav`。然后运行：

```powershell
powershell -ExecutionPolicy Bypass -File .\build-asi.ps1 -Music D:\测试音乐
```

它会：
- 用 Windows 自带的媒体引擎逐个打开这三种格式，确认能读出时长、歌手和歌名；
- 再启动电台用的播放线程，依次执行「准备第一首（暂停）→ 播放 → 下一首 → 上一首 → 暂停」，确认回到第一首。

这一步会以 20% 音量放几秒声音。

**成功的标志：** 最后一行显示 `==== done`，并打印出发布包路径和 `k_radio.asi` 的 SHA256。

## 第 3 步：产物

```
dist\k-radio-asi-1.0.0-asi.3\
    mods\k_radio.asi      ← 插件本体
    mods\k_radio.ini      ← 配置模板
    README-ASI.zh-CN.md     ← 安装、配置、日志说明
    README.md, LICENSE, SHA256SUMS.txt
dist\k-radio-asi-1.0.0-asi.3.zip
dist\k-radio-asi-1.0.0-asi.3-source.zip   ← GPL 要求附带的对应源码
```

## 第 4 步：游戏内测试（用户自己决定何时做）

自动测试覆盖不到真实游戏里的部分：挂钩、轮盘加台、台标、静音原电台、热键。这些只能进游戏验证：
1. 关闭 larp，把 `dist\...\mods\` 里的两个文件复制到 `E:\GTA6\Larp\mods\`。
2. 启动游戏，上车，打开电台轮盘，找到新加的电台并切过去。听到本地音乐，按 PageUp / PageDown 能切歌。
3. 打开 `E:\GTA6\Larp\mods\k_radio.log`，对照 `README-ASI.zh-CN.md` 里的「正常启动的顺序」检查。

---

## 改了什么（相对原版 v1.0.0）

| 文件 | 改动 |
| --- | --- |
| `src/exports.rs`、`own_radio.def`、`build.rs` | **删除**：XInput 代理的 14 个导出跳板，以及 `/DEF` 导出表 |
| `src/lib.rs` | 删掉 `AS_PROXY`、`bind_real()`（加载系统 xinput1_4.dll 并转发）和代理相关的检查。新增：`[+N ms]` 启动阶段耗时日志；larp 版本（`BUILD.txt`）和游戏版本检查日志；发现其他版本的游戏镜像时写日志；等待游戏的超时从 5 分钟改为 10 分钟（因为 .asi 比原先的代理加载得更早），等待代码就绪仍为 5 分钟，两者都改成命名常量；游戏线程上每帧超过 20 ms 写日志；如果 `larp.exe` 旁边还有旧的 `xinput1_4.dll` 就提示 |
| `src/media.rs` | 音乐扫描增加上限（10 万首或 60 秒），记录扫描耗时和第一首准备好的耗时；新增两个测试 |
| `examples/load_asi.rs` | 新增：模拟 larp 加载器的测试程序 |
| `Cargo.toml` / `Cargo.lock` | 版本改为 `1.0.0-asi.3`，库名改为 `k_radio`（K Radio，基于 Own Radio）；旧的 `own_radio.ini` 第一次启动时自动复制为 `k_radio.ini` |
| `release/k_radio.ini` | 注释里的 `xinput1_4.dll` 改成 `k_radio.asi` |

**没有改动的部分：**
- `hook.rs`：挂钩方式不变，写入时挂起其他线程，并确认没有线程正停在被改的指令上；
- `logo.rs`：换台标的 DirectStorage 钩子；
- `logo_png.rs`、`mem.rs`；
- 所有游戏地址、特征字节和 native 函数表。

## 加载时机分析（为什么独立 ASI 不影响挂钩和台标）

- **加载时机：** larp 的 `apps/larp/src/main.rs` 在调用 `run::run`（映射并启动游戏）**之前**，先调用 `mods::load_all`，它用 `LoadLibraryW` 加载 `mods\*.asi` 和 `*.dll`。所以 `.asi` 加载时游戏还没映射，比原先的 xinput 代理只早不晚。
- **不阻塞 larp：** `DllMain` 只做三件事：记录时间、创建防重复的互斥量、开一个线程。larp 的 `LoadLibraryW` 立刻返回，其余工作都在这个线程里。
- **台标：** 台标替换要赶在游戏第一次调用 `DStorageGetFactory` 之前（原作者测得游戏启动后不到 3.7 秒）。工作线程每 250 ms 找一次游戏镜像，一找到就先装台标钩子，然后才做代码检查。因为 .asi 先于游戏就绪，这场赛跑比代理方式更稳。如果真的晚了，日志会写明，只是台标保持原样，电台功能不受影响。
- **游戏代码挂钩：** 要等游戏代码连续 3 秒保持原样之后才写入，写入时挂起其他线程。这些和加载方式无关，跟原版完全一样。
- **静态核对：** 已直接读取本机 larp 缓存的游戏镜像 `E:\GTA6\Larp\cache\images\larp-image-b99f876b74d4a77f.dll`：
  - PE 时间戳 `0x6AF783D4`、SizeOfImage `0x0B06D000`，和 mod 的版本检查一致；
  - 脚本入口、文本函数、电台构造和分配函数的特征字节一致；
  - 两个 `call` 目标一致；
  - 8 个 native 函数入口里都找到了各自的哈希。

  所以在这台机器上，代码检查应该能通过。
