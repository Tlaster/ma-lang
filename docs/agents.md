# 生成与评测

[首页](../README.md) · [语言手册](language.md) · [命令行](cli.md)

## 给编程 Agent 安装 Skill

[`ma-lang`](../skills/ma-lang/SKILL.md) 帮助 Agent 编写、检查和调试码程序。它包含可运行的例子，使用默认版 `ma` 即可。

以 Codex 为例，在仓库根目录执行以下命令。

```sh
dest="${CODEX_HOME:-$HOME/.codex}/skills"
mkdir -p "$dest"
cp -R skills/ma-lang "$dest/"
```

在新会话里试试下面的请求。

> $ma-lang 用码写一个统计词频的函数，测试空列表和次数相同的情况。

其他支持 `SKILL.md` 的 Agent 也可以使用这份目录。安装 Skill 后，仍需在项目环境中提供 [`ma` 命令](cli.md)。

## 可选的模型工具

用以下命令启用 `prompt`、`grammar` 和 `bench`，即可离线生成语法卡、导出 GBNF 采样文法和测量源码 Token。

```sh
cargo build --release --locked --features agent-tools
```

默认构建和预编译版本不包含分词器。要安装带模型工具的 `ma`，运行 `cargo install ma-lang --locked --features agent-tools`。

## 给模型一份短提示

```sh
./target/release/ma prompt --collections --naming en
```

把命令输出与下列任务一起交给模型。只提供公开的输入输出约定，测试数据另存。

```text
只返回一个完整的码函数，首行为立sum受rows。
rows 是记录列表，每条记录的 price 是数值。
返回全部价格的和。空列表返回 0。保留字段名和原始输入。
```

`ma prompt` 默认输出通用卡。`--core`、`--collections`、`--algorithm` 还可以配合 `--naming zh` 或 `--naming en` 输出指定命名风格的示例。下表统计未指定命名风格时每张卡的正文。

| 命令 | 适用任务 | o200k_base | cl100k_base |
|---|---|---:|---:|
| `ma prompt` | 通用 | 225 | 282 |
| `ma prompt --core` | 函数与表达式 | 154 | 194 |
| `ma prompt --collections` | 列表与记录 | 163 | 206 |
| `ma prompt --algorithm` | 分支、区间与循环 | 178 | 223 |
| `ma prompt --io` | 外部数据与异常 | 137 | 158 |

## 可选的采样约束

如果采样器支持 GBNF，可以把下列命令的输出作为文法参数提供给采样器。

```sh
./target/release/ma grammar '立sum受rows' --naming en \
  --param '列{price:数}' --returns 数 --max-steps 8 > target/sum.gbnf
```

- 函数头只写多行函数的首行，至少带一个参数。`--naming` 控制生成的局部名称。
- 已知类型时按顺序为每个参数写一次 `--param`，再用 `--returns` 指明返回类型。支持数、文、布尔、扁平记录及一层列表。只知道字段名时改用 `--field price`，省去类型选项。
- `--max-steps` 指定每块 1 到 32 条语句。类型文法默认 8 条，普通文法默认不设上限。该选项不限制运行时的循环次数。
- 两种文法都支持 `1至n` 和 `n至1步-1`。类型文法可以生成数值列表或用区间做计数循环。动态步长仍须在运行时检查。

文法覆盖单个纯函数的部分写法。输出可能在中途截断，也可能语法正确而结果错误。先用 `ma check` 检查，再在隔离环境中用测试数据核对输出和输入是否保持不变。示例任务至少应覆盖空列表、多项求和、零及负价格。

## 测量源码 Token

[计数器](../src/bench.rs)用 `tiktoken-rs` 的 `o200k_base` 和 `cl100k_base` 分别编码。换行统一为 LF，去掉末尾的一个换行，保留内部空行和缩进。只统计源码，排除 Markdown 围栏、输入数据、测试驱动和生成的目标代码。

### 复现首页的高频元素示例

安装 Node.js 20+ 和 Python 3 后，在仓库根目录运行下列命令。

```sh
cargo test --locked --features agent-tools --test docs readme_tokens -- --nocapture
```

[测试](../tests/docs.rs)核对[中文首页](../README.md#示例)和[英文首页](../README.en.md#example)的三种实现。码调用标准库的 `频排`，Python 使用 `Counter`，JavaScript 用 `Map` 计数。三者都只统计调用方源码，包含导入语句。

测试用同一组列表验证结果和输入是否保持不变，覆盖空列表、不足三种数、负数和并列情况，再按两套词表核对首页的 Token 数。这道题单独计量。

### 五组固定题目

```sh
./target/release/ma bench
```

[固定题集](../src/bench/cases.rs)包含 API 热榜、递归与循环、分段算薪、文本词频和订单结算。`ma bench` 编译并执行每道码程序的四个版本，分别使用中文名、英文名和两种排版。Python 和 TypeScript 只对固定的参考源码计数。

下表是五组完整源码的合计，包括声明和共用函数。`fmt` 每层缩进两个空格，`compact` 去掉行首缩进。

| 源码 | o200k_base | cl100k_base |
|---|---:|---:|
| 码 · 中文命名 · fmt | 281 | 343 |
| 码 · 中文命名 · compact | 236 | 295 |
| 码 · 英文命名 · fmt | 262 | 299 |
| 码 · 英文命名 · compact | 220 | 255 |
| Python | 365 | 362 |
| TypeScript | 489 | 486 |

不同任务的结果差别很大。用 `o200k_base` 比较中文命名的 `fmt` 版本与 Python，API 热榜一题分别占 71 和 186 个 Token。码用 `定列榜项` 校验数据，Python 参考实现逐项检查字段。递归与循环一组则是码 81 个，Python 54 个。

还要算上模型第一次读语法的开销。英文命名的 `compact` 版本在第一套词表下占 220 个 Token。若额外发送一次通用卡，合计就有 445 个，超过 Python 参考源码的 365 个。卡片能否复用会直接影响结论。

## 测量真实生成成本

用相同任务、模型、采样设置、测试和重试上限对照各语言。分别记录首次通过率、最终通过率和实际 Token。按服务返回的用量累加每一次请求，计入语法卡、失败输出、重发源码和诊断。缓存命中属于输入的子集，避免重复相加。

**每成功一题的消耗**等于全部请求的输入与输出 Token 之和除以最终通过题数。没有成功任务时该指标无定义。`ma bench` 不调用模型，不能据此推断模型通过率。
