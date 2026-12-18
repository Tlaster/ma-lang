# 命令行与 JavaScript

[首页](../README.md) · [语言手册](language.md) · [标准库](stdlib.md)

用 `cargo install ma-lang --locked` 安装 `ma`，也可以从 [GitHub Releases](https://github.com/Tlaster/ma-lang/releases/latest) 下载预编译版本。压缩包按平台命名，`SHA256SUMS` 列出每个压缩包的校验值。

本手册的示例文件在仓库里。先在仓库根目录执行 `cargo build --release --locked`，再使用下文的 `./target/release/ma`。已安装的用户也可以直接用 `ma`。

## 常用命令

| 命令 | 用途 |
|---|---|
| `ma check 路径` | 解析、链接、检查类型与效果，分析所有权 |
| `ma check --all 路径` | 检查全部定义和各个文件的顶层语句 |
| `ma check 路径 --no-alloc` | 按原生入口检查堆分配，可配合 `--kind staticlib` 检查库 |
| `ma run 路径 -- 参数` | 编译后通过 Node.js 执行，转发标准流、参数和退出码 |
| `ma run --native 路径 -- 参数` | 编译并运行临时原生程序，转发标准流、参数和退出码 |
| `ma build 路径` | 有入口时生成可执行文件，无入口时生成静态库和头文件 |
| `ma build 路径 --release` | 优化原生程序或库，保留受检运算 |
| `ma build 路径 --debug` | 生成调试信息和码文件行号 |
| `ma build 路径 --kind staticlib` | 仅构建显式导出的接口和依赖。换成 `obj` 可生成目标文件 |
| `ma build 路径 --export-bytes 转换字节序=ma_swap64` | 把同步纯函数导出为 [C 字节转换接口](native.md#转换字节序)，默认生成静态库 |
| `ma build 路径 --kind dylib` | 生成动态库和头文件。可用 `--link` 链接宿主实现，见[动态库示例](native.md#构建动态库) |
| `ma compile 路径 --target c -o app.c` | 输出经过工具链检查的 C11 源码 |
| `ma compile 路径 -o app.mjs` | 输出 ES 模块。省去 `-o` 时写到标准输出 |
| `ma fmt 文件` | 按块缩进，每层两个空格 |
| `ma compact 文件` | 去掉行首缩进 |

`fmt` 和 `compact` 只处理单个文件，结果写到标准输出。两者保留注释、字符串、空行、换行和显式块尾。可用 `ma 命令 --help` 查看选项。

[原生后端](native.md)默认启用。`--abi-header` 读取 C 接口约定，`--header` 写出库头文件。原生 `build`、`compile --target c` 和 `run --native` 可加 `--no-alloc`。构建库或生成库源码时可加 `--with-allocator`，见[分配器约定](native.md#让-c-宿主提供分配器)。`--no-default-features` 构建仅含 JS 后端。[模型生成与评测](agents.md)需启用 `agent-tools`。

`--release` 和 `--debug` 互斥，可用于 `build`、`run --native` 和 `compile --target c`。输出 C 时，选项控制工具链校验，`--debug` 还会写入 `#line`。交给其他项目单独编译时，需在该项目设置相应的 C 编译选项。见[调试与发布](native.md#调试与发布)。

`--export-bytes 函数=符号` 可以重复使用。它在 `check`、`build` 和 `compile --target c` 中选择库模式，忽略命令行入口，不能和 `--entry`、`--kind bin` 或 `--all` 合用。用 `ma check examples/native/byte-swap --export-bytes 转换字节序=ma_swap64` 可以不启动 C 工具链就检查这个导出。

`run` 使用临时文件传递程序，保留标准输入供应用读取。`--` 后即便是以 `-` 开头的参数也会原样传给程序。

```sh
printf '\001\000\000\000\000\000\000\000' | ./target/release/ma run examples/native/stream-sum
printf '\001\000\000\000\000\000\000\000' | ./target/release/ma run --native --release examples/native/stream-sum
```

## 单文件与项目

单文件只加载本文件和按需使用的标准库。目录模式递归收集 `.码` 和 `.ma`，各文件独立解析，顶层函数和类型在项目内共享。重复定义即使未被调用也会报错。

默认构建可用 `ma check --all examples` 检查全部示例。仅含 JS 后端的编译器无法解析 `examples/native` 中的 `出C` 和 `引C` 声明，请指定单个文件或不含这些声明的子目录。

```sh
./target/release/ma check --all examples/入门
./target/release/ma run examples/入门
./target/release/ma compile examples/入门 --entry 主.码 --dump-mir -o target/tutorial.mjs
node target/tutorial.mjs
```

- `check`、`compile`、`run` 和构建可执行文件的 `build` 接受 `--entry`。相对入口路径从项目目录计算。
- 自动选择 `主.码` 或 `main.ma`，都没有时选唯一含顶层语句的文件。候选不唯一时显式指定入口。
- 如果没有顶层语句，编译器会查找无参函数 `立主`。仍无入口时，项目作为库编译。库可检查和导入，直接 `run` 会报错。
- 常规编译只保留入口可达的定义。`check --all` 独立检查每份文件的顶层作用域，并覆盖未引用的函数与类型。它与 `--entry` 互斥。
- `--dump-mir` 将中间表示写到标准错误。可在其中查看类型、异步标记、尾递归与容器更新决策。

## 在 JavaScript 里调用码

将下面的代码存为 `target/square.码`。纯库的顶层函数会作为 ESM 具名导出。

```ma
立平方受数则数幂2
```

```sh
./target/release/ma compile target/square.码 --checked-exports -o target/square.mjs
node --input-type=module -e 'import {平方} from "./target/square.mjs"; console.log(平方(9))'
```

结果是 `81`。默认情况下，导出函数信任 JS 调用方。启用 `--checked-exports` 后，入口会检查参数数量和类型。传入 `"9"` 时，错误路径为 `平方.数`。仍含未确定类型变量的参数需要在函数内通过 `定` 等约束明确类型。码内部调用不重复检查导出入口。

JS 目标在安全整数范围内使用 `number`，超出范围的精确整数使用 `bigint`。传入大整数时写 `9007199254740993n`，或传入十进制文本后由码调用 `化数`。已经舍入的 JS `number` 无法恢复原值。JSON 交换大整数时请用十进制字符串。

## 在码里调用 JavaScript

```ma
立文件名受路
  定文
  求外以"node:path"与"basename"与路
  定文
也
印求文件名以"examples/平方和.码"
```

输出 `平方和.码`。`求外` 的前两个参数必须是模块说明符和导出名称两个非空字符串字面量。其余参数按顺序求值并复制给宿主函数。编译器自动等待同步或异步结果，再按推导类型解码。相对模块按生成的 ESM 文件位置解析，使用 `ma run` 时以工作目录为准。见[本地模块示例](stdlib.md#交给外部模块)。

**只运行可信源码和模块。** `ma run` 启动本机 Node.js。程序及其依赖可以使用该进程的文件和网络权限。`--checked-exports` 负责数据校验，无法限制模块权限。

## 输入、输出与错误

| 写法 | 行为 |
|---|---|
| `印值` | 打印并返回原值 |
| `读路径`、`写路径以内容` | 同步读取或写入 UTF-8 文本 |
| `索地址` | 发起 GET 请求，解析 JSON 并校验结果 |
| `求外以模块与函数` | 调用 ESM 函数，模块和函数名须写成字符串字面量 |

`索` 和 `求外` 使所在函数及调用它的函数成为异步函数。在 JS 中需要等待其 Promise。`筛`、`映`、`组`、`依` 中的逐项表达式要求同步且纯，逐项 I/O 可改用 `遍`。

```ma
型商品
  名乃文
  价格乃可空数
也

立总价受地址
  试
    索地址
    定列商品
    映之价格否则0
    和
  败得错
    印错之路径
    0
  也
也
```

外部数据必须有确定的解码类型。上例第二条记录的 `价格` 若为文本，错误路径是 `$[1].价格`。`错之消息` 包含具体原因。

- 记录只保留已校验的字段。可空字段缺失时得到 `空`，对应 JS 的 `null`。递归记录允许共享有限子树，遇到循环引用会报告路径。
- 列表对应数组。集合接受数组或 Set。字典接受 Map 或键值对数组，文键字典也可从普通对象解码。导出给 JS 时集合为 Set，字典为 Map。
