# 开发指南

先读[入门教程](docs/tutorial.md)和[语言手册](docs/language.md)，再运行示例。编译器用 Rust 编写，支持 JavaScript 和原生后端。

## 先试着写成库函数

1. 能用现有语法表达的通用操作，写在[标准库](src/stdlib/prelude.码)。项目通过 `求名以参数` 调用。函数名不会参与分词，项目定义优先，库函数按需链接。
2. 需要宿主能力或单次遍历的操作，优先用现有 JS 模块。应用专用的逻辑用 `求外`，例如[日期计算模块](examples/历法.mjs)。这里会复制参数，等待结果并校验数据。
3. 需要随编译器提供的 JS 函数，在 [src/stdlib](src/stdlib) 中实现 `$函数名`，在[签名表](src/stdlib.rs)登记模块、返回值的存储方式和参数约束。同步读写、纯计算和异步外部数据各有独立模块。新增库函数无需改变语法。
4. 只有涉及求值顺序、作用域或 `其` 的指代等语言规则时，才考虑扩展语法。用一个完整示例说明现有语法的局限。Token 数只用于比较同样清楚的等价写法。

## 本地检查

使用稳定版 Rust 和 Node.js 20 或更高版本。默认构建包含 JS 和 C11 后端。原生测试需要 Clang、`cc`、`ar` 和 `nm`。在 macOS arm64 和 Linux x86_64、arm64 上运行。Linux 还需系统 C 开发文件、数学库和 UBSan。macOS 调试信息检查使用 `dsymutil` 和 `dwarfdump`。

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo build --release --locked
./target/release/ma check --all examples
./target/release/ma run examples/入门
```

## 文档和示例

- [docs](docs/README.md) 只收录当前可用的语言、工具和库的使用文档。设计草稿和本地测量结果可放在忽略的 `.local/`，构建产物放在 `target/`。
- [examples](examples) 存放示例和配套模块。默认构建可用 `ma check --all examples` 递归检查，顶层函数和类型名不能重复。仅启用 JS 时可运行 `ma check --all examples/入门`。
- [examples/native](examples/native) 存放原生程序和配套 C 客户端。按[原生手册](docs/native.md)逐个构建，每个可执行项目用 `主.码` 的顶层语句作为入口。
- [tests/fixtures](tests/fixtures) 存放只用于测试的程序和 C 客户端，例如并发调用和分配失败测试。
- [benchmarks](benchmarks) 存放跨语言和原生性能基准、测量脚本和运行说明。

修改手册或 [Agent Skill](skills/ma-lang/SKILL.md) 后运行 `cargo test --locked --test docs`。修改高频元素示例时，同步[中文首页](README.md)、[英文首页](README.en.md)和[可运行代码](examples/高频.码)。以下测试会执行三种语言的例子，核对两版首页的 Token 数。这个测试随 `agent-tools` 启用，需要 `python3`。

```sh
cargo test --locked --features agent-tools --test docs readme_tokens -- --nocapture
```

## 编译过程

| 阶段 | 源码 | 主要职责 |
|---|---|---|
| 命令行 | [main.rs](src/main.rs)、[lib.rs](src/lib.rs) | 文件、目录、诊断和 Node.js 执行入口 |
| 解析 | [parser.rs](src/parser.rs)、[expr.rs](src/parser/expr.rs)、[ast.rs](src/ast.rs) | 按局部名称解析，展开复合赋值、字段投影和库函数短写 |
| 链接 | [loader.rs](src/loader.rs) | 合并定义，从入口寻找所需的项目函数和码标准库函数 |
| 类型与效果 | [typecheck.rs](src/typecheck.rs)、[solve.rs](src/typecheck/solve.rs)、[effects.rs](src/typecheck/effects.rs) | 推导类型、可空约束、纯度和异步性 |
| 中间表示 | [mir.rs](src/mir.rs) | 分析最后使用、容器唯一性和直接尾递归 |
| JS 生成 | [codegen_js.rs](src/codegen_js.rs)、[解码器](src/codegen_js/decode.mjs) | 输出 ESM，嵌入用到的 JS 标准库模块，校验外部数据 |
| 原生生成 | [接口](src/native/abi.rs)、[实例化](src/native/ir.rs)、[布局](src/native/layout.rs)、[控制流](src/native/lower.rs)、[C11](src/native/emit.rs) | 从入口和导出推导表示，复用结构化 MIR，生成受检调用与清理路径，嵌入[原生标准库](src/stdlib/native) |

修改用户可见的行为时，用[公开入口](tests)覆盖输出、错误路径和求值次数，再同步文档。要保留同名局部变量、项目函数覆盖、`fmt` 和 `compact` 的往返行为。直接遍历区间保持常量额外空间，和普通区间共用[安全整数检查](src/stdlib/range.mjs)。

容器更新返回新值。只有目标独占且是最后一次读取时才允许原地修改，旧值仍可见时必须复制。用 `ma compile 文件 --dump-mir` 查看决策。外部解码须保留出错字段或下标，不能吞掉异常。

文件所有权由[资源检查](src/mir/resources.rs)验证。修改标准库时同步登记资源访问方式和原生分配行为。涉及循环、异常或尾递归时，检查 `其` 和命名位置的寿命。使用[分块求和](examples/native/stream-sum)验证两端逐块读取和 C 接口，使用[原生测试](tests/native.rs)的分配器逐次注入失败。

[字节序转换](examples/native/byte-swap)同时覆盖输入、输出和字节结果导出。用 `cargo test --locked --test native --test cli --test core -- bytes:: byte_swap_handles byte_accumulator` 检查分块写入、慢速管道、旧值保留、C 缓冲区和并发分配失败。[转换基准](benchmarks)另外记录吞吐量与运行时分配次数。

原生布局使用调用点推导出的实参和结果类型。增加容器表示时保持类型检查器、MIR 和原生表示之间的表达式顺序一致，检查嵌套元素在跨函数返回和跨循环重绑时的寿命。用 `cargo test --test native native_example_output_matches_javascript` 比较通用示例在两端的输出。动态库还要核对最终公开符号，并从独立 C 客户端验证加载和调用。

## 构建配置

[模型工具](docs/agents.md)使用 `agent-tools`。[原生后端](docs/native.md)默认启用 `native`。涉及构建配置、数值语义或不同后端时，额外执行以下命令。

```sh
cargo clippy --locked --all-features --all-targets -- -D warnings
cargo test --locked --all-features
cargo test --locked --no-default-features
```

原生接口用独立的 C 客户端验证，覆盖调用方的输入、返回状态和输出槽。数值宽度留在 ABI 层。系统操作优先放在标准库或外部模块。

## 原生回归与基准

修改[跨语言基准](benchmarks/compare.py)时，先构建发布版编译器，再运行 `python3 benchmarks/compare.py --check`。CI 核对各实现的输出和已发布的表格，不设速度门槛。更新跑分时，在同一台机器上重跑全部实现，同步更新 `benchmarks/reference.json`、中英文首页的运行时间和内存表，详见[测量方法](benchmarks/README.md#跨语言对比)。

`cargo test --locked --test native` 在当前平台编译并运行独立 C 客户端。Linux 测试覆盖 ELF 动态库的实际导出、移动后加载和外部符号解析。调试与发布模式、可重入导出、分配失败、未对齐字节读取和移位越界均通过命令行或生成的 C 接口检查。

[原生基准](benchmarks)单独测运行时间、构建时间、产物体积和峰值驻留内存。保持 `ma bench` 的 Token 评测独立。并发回归可按以下方式对生成的 C 和调用方一起启用 ThreadSanitizer。

```sh
ma=./target/release/ma
$ma compile examples/native/stream-sum --target c --kind staticlib --no-alloc -o target/native/stream-sum.c --header target/native/stream-sum.h
$ma compile tests/fixtures/parallel-calls --target c --with-allocator -o target/native/count.c --header target/native/count.h
clang -std=c11 -O2 -g -fno-fast-math -ffp-contract=off -fsanitize=thread -pthread -Itarget/native tests/fixtures/parallel-calls/client.c target/native/stream-sum.c target/native/count.c -lm -o target/native/parallel-tsan
TSAN_OPTIONS=halt_on_error=1 ./target/native/parallel-tsan
```

## 发布版本

推送到 `main` 或提交 PR 会触发 [CI](https://github.com/Tlaster/ma-lang/actions/workflows/ci.yml)。推送 `v` 开头的版本标签会触发[发布流程](https://github.com/Tlaster/ma-lang/actions/workflows/release.yml)。标签必须与 `Cargo.toml` 中的版本一致，例如 `0.1.0` 对应 `v0.1.0`。

首次发布前，在 GitHub 的 `crates-io` 环境添加名为 `CARGO_REGISTRY_TOKEN` 的 Secret，使用有权发布新包的短期 [crates.io API 令牌](https://crates.io/settings/tokens)。将该环境的部署来源限制为版本标签。首次发布成功后，在 `ma-lang` 的 [Trusted Publishing](https://crates.io/docs/trusted-publishing) 设置中登记仓库 `Tlaster/ma-lang`、工作流 `release.yml` 和环境 `crates-io`，再删除并吊销首次发布令牌。后续发布会自动申请临时凭据。

发布新版本时，同步更新 `Cargo.toml` 和 `Cargo.lock`，提交后在干净的工作区运行 `cargo publish --locked --dry-run`。为这个提交创建带注释的版本标签，再推送分支和标签。首版已创建的本地标签可以直接推送。

```sh
git push origin main
git push origin v0.1.0
```

三个平台的测试都通过后，CI 分别发布 crates.io 包和 GitHub Release。每个压缩包包含 `ma` 与许可证，`SHA256SUMS` 列出校验值。若只有一项发布失败，在 Actions 中只重跑失败的任务。
