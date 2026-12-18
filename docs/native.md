# 原生程序与 C 接口

[首页](../README.md) · [命令行](cli.md) · [标准库](stdlib.md) · [原生集成测试](../tests/native.rs)

[示例函数 `读整数`](../examples/native/read-u64/读整数.码)把输入的前八个字节解码为一个小端无符号整数。同一份代码可以编译成命令行工具，也可以生成供 C 调用的静态库或动态库。

```ma
出C 读整数(借 字节片) -> 数 为 "ma_read64_le"

立读整数受输入
  若输入之长小于8则崩2
  0乃值
  遍7至0步-1得位
    值乘256加输入第位乃值
  也
  值
也
```

## 构建命令行程序

默认构建包含 `native`。以下命令在仓库根目录执行，适用于 macOS arm64 与 Linux 的 x86_64 和 arm64 环境。需要稳定版 Rust、Clang、系统 C 开发文件、`ar` 和 `nm`。原生程序运行时无需 Node.js 或码编译器。只需要 JS 时可用 `cargo build --release --locked --no-default-features`。

```sh
cargo build --release --locked
ma=./target/release/ma
$ma build examples/native/read-u64 --kind bin
printf '\001\000\000\000\000\000\040\000' > target/native/input.bin
./target/native/read-u64 target/native/input.bin
$ma run --native examples/native/read-u64 < target/native/input.bin
$ma run --native examples/native/read-u64 -- target/native/input.bin
```

三次都应打印 `9007199254740993`。[入口](../examples/native/read-u64/主.码)不带参数时从标准输入读取，给出路径时最多读八个字节。只有七个字节时，程序向标准错误写入「短输入」，退出码为 1。`--` 后的参数原样传给程序，`求参数以0` 取得首个用户参数。

## 调试与发布

默认构建侧重缩短编译时间。`--release` 给 C 工具链传入 `-O2`。它和 `cargo build --release` 分别控制生成的原生产物和码编译器本身。各模式都保留整数溢出检查、边界检查、错误清理以及浮点选项。

```sh
ma=./target/release/ma
$ma build examples/native/stream-sum --release --dump-mir -o target/native/stream-sum-fast
$ma build examples/native/stream-sum --debug -o target/native/stream-sum-debug
$ma compile examples/native/stream-sum --target c --debug -o target/native/stream-sum.c
```

`--debug` 启用 `-O0 -g`，生成的 C 用 `#line` 把每条计算映射回原文件。调试器内的临时变量和函数使用生成的 C 名称。Linux 将调试信息保留在产物内。macOS 链接可执行程序和动态库时会用 `dsymutil` 在同一目录生成同名附加 `.dwarf` 的文件。调试静态库时保留带调试信息的归档或目标文件。

```sh
lldb target/native/stream-sum-debug
```

在 macOS 的 LLDB 中先输入 `target symbols add target/native/stream-sum-debug.dwarf`，再用 `breakpoint set --file 块合计.码 --line 9` 在求和循环内设断点。路径和行号可以在上面生成的 `stream-sum.c` 中查看。

## 在 C 中调用静态库

```sh
$ma build examples/native/read-u64 --kind staticlib
cc -std=c11 -Itarget/native examples/native/read-u64/client.c target/native/libread-u64.a -o target/native/read-u64-client
./target/native/read-u64-client
```

[客户端](../examples/native/read-u64/client.c)成功时静默退出 0。生成的 `read-u64.h` 中只有一个公开函数。

```c
int32_t ma_read64_le(const uint8_t *, size_t, uint64_t *);
```

- `借 字节片` 在 C 边界展开成只读指针和字节数。调用方保证这段内存在调用期间有效，长度为零时数据指针可为空。码按字节读取，允许起点未对齐。函数内可用 `之长`、`第` 和 `遍`。不能把借来的指针作为返回值。
- 输出指针必须指向可写、对齐的结果槽。返回 0 时结果有效。检查失败时返回非零状态，保持原值。`读整数` 和接口包装函数均无需分配内存。
- 空输出指针或非零长度配空数据指针返回 1，短输入或下标越界返回 2，整数溢出和有损数值转换返回 5。`崩"消息"` 使用 6，`崩2` 等正整数可以指定状态。宿主返回的非零状态原样传播，调用方应事先约定含义。

## 数值类型推导

源码只有 `数`。`9007199254740992加1` 精确得到 `9007199254740993`，`1除2` 得到 `0.5`。整数范围为 −2⁶³ 到 2⁶⁴−1。整数的加、减、乘、余和非负整次幂都检查溢出。除法使用双精度浮点。大整数参与浮点运算时先检查能否无损转换，比较时可以直接比较不同表示。直接遍历区间仍遵守[安全整数限制](advanced.md#整数区间)。

编译器按参数和返回位置为函数生成具体实现。编译器检查后续重绑、循环、分支和错误处理。可以证明范围的局部整数使用 `uint64_t` 或 `int64_t`。只要表示可能改变，就保留通用数值槽。`--dump-mir` 中的 `local 总 U64`、`local 位 U64` 表示求和循环使用无符号整数，`Num` 表示可变表示。`--dump-mir` 能查看同一个函数的不同实现。C 调用方看到的签名始终固定。

### 已有头文件规定了整数宽度

保留原来的 `数` 声明。把下面两段分别保存为 `递增.码` 和 `contract.h`，放在同一目录。

```ma
出C 递增(数) -> 数 为 "ma_increment"
立递增受值则加1
```

```c
#include <stdint.h>
int32_t ma_increment(uint64_t value, uint64_t *out);
```

```sh
$ma build 递增.码 --abi-header contract.h -o libincrement.a --header increment.h
```

`--abi-header` **读取**外部约定，`--header` **写出**可交付的接口。Clang 检查原型和符号，输入与输出请使用不同路径。传入约定时，需声明本次构建的所有导出符号。

| 场景 | C 约定 |
|---|---|
| 未给约定，参数全是 `数` | 延续 `double f(double)`。无参数写 `double f(void)`。运行失败时返回 `NaN` |
| 未给约定，含 `借 字节片` | 每片展开为 `const uint8_t *, size_t`，其余数值入参为 `double`，最后追加 `uint64_t *`，返回 `int32_t` 状态 |
| 显式约定 | 数值槽支持直接拼写的 `int32_t`、`uint32_t`、`int64_t`、`uint64_t`、`double`。可失败函数返回 `int32_t`，最后一个参数为数值输出指针 |
| 直接返回 | 导出可直接返回 `double`。精确整数导出使用状态和输出指针。导入也支持直接返回定宽整数 |

参数数量和顺序按码声明匹配。写回窄整数前检查范围。浮点结果不能直接写入整数槽。编译器能确定的部分错误在生成 C 前报告，动态值在调用时检查。复杂结构体、可变参数、宏和静态内联函数请通过普通 C 函数包装。

### 在码中调用 C 函数

```ma
引C 校正(数) -> 数 为 "host_calibrate" 自 "calibration.h"
出C 测温(数) -> 数 为 "ma_temperature"
立测温受温则求校正以温
```

`引C` 必须指向头文件中声明的同名外部函数。`--include DIR` 可重复使用。用 `--abi-header` 指定非默认原型，提供的头文件也可以包含供应方头文件。静态库由最终客户端负责链接宿主实现。原生命令行程序可重复传入 `--link 文件` 链接目标文件或静态库。参见[测温示例](../examples/native/temperature)。

```sh
$ma build examples/native/temperature --include examples/native/temperature/include
cc -std=c11 -Iexamples/native/temperature/include -Itarget/native examples/native/temperature/client.c target/native/libtemperature.a -o target/native/temperature-client
./target/native/temperature-client
```

## 分块读取并求和

[函数 `块合计`](../examples/native/stream-sum/块合计.码)可以直接处理 C 提供的整块数据。[命令行入口](../examples/native/stream-sum/主.码)每次读取 65536 字节，正好容纳 8192 个整数。`读块` 读满一块或到达文件末尾后返回。程序累加各块的总和。空输入返回 0，末尾不足八字节时报错。

```sh
ma=./target/release/ma
$ma build examples/native/stream-sum
printf '\001\000\000\000\000\000\000\000\002\000\000\000\000\000\000\000' | ./target/native/stream-sum
$ma build examples/native/stream-sum --kind staticlib --no-alloc -o target/native/stream-sum.a
cc -std=c11 -Itarget/native examples/native/stream-sum/client.c target/native/stream-sum.a -lm -o target/native/stream-sum-client
./target/native/stream-sum-client
```

## 转换字节序

[函数 `转换字节序`](../examples/native/byte-swap/转换字节序.码)每次读取八个字节，按小端解析整数，再按大端写入新列表。码函数只接收和返回数值列表。命令行每次处理 64 KiB，空输入产生空输出。最后一块缺字节时退出 1，已经交付的整块仍保留。可以指定一个输入文件，也可以从管道读。输出重定向请使用与输入不同的文件。

```sh
ma=./target/release/ma
$ma build examples/native/byte-swap --release
printf '\001\000\000\000\000\000\040\000' | ./target/native/byte-swap | od -An -tu1
$ma build examples/native/byte-swap --release --kind staticlib --export-bytes 转换字节序=ma_swap64 -o target/native/byte-swap.a
cc -std=c11 -Itarget/native examples/native/byte-swap/client.c target/native/byte-swap.a -lm -o target/native/byte-swap-client
./target/native/byte-swap-client
```

输入整数为 `9007199254740993`，输出 `0 32 0 0 0 0 0 1`。[C 客户端](../examples/native/byte-swap/client.c)同时检查短输入和容量不足。生成的 `byte-swap.h` 提供以下接口。

```c
int32_t ma_swap64(const uint8_t *src, size_t len,
                  uint8_t *dst, size_t capacity, size_t *needed);
```

- 输入和输出由 C 持有。调用期间三块内存须有效且互不重叠，输入只读，`needed` 须可写且对齐。长度或容量为零时，对应的数据指针可为空。
- 返回 0 时，`*needed` 是实际写入的字节数，缓冲区剩余部分不变。容量不足返回 `MA_BUFFER_TOO_SMALL`（−1），仅更新 `*needed`。其他错误保留原缓冲区和原长度。非法指针与长度组合返回 1，越界字节返回 5，内存不足返回 7。
- 传入 `dst = NULL`、`capacity = 0` 可查询长度，空结果直接成功。每次进入接口最多计算一次，再检查整份结果。查询后另一次调用会重新计算。`ma_swap64` 的输出和输入等长，可以直接按输入长度分配缓冲区。
- `--export-bytes` 将具名同步纯函数按一个数值列表输入、一个数值列表输出检查。可与其他函数的 `出C` 声明共存。文件、控制台、异步调用和 `引C` 留给外层。已有 `--abi-header` 约定须包含上述固定原型。换用 `--kind dylib` 可生成动态库。
- `--with-allocator` 生成同样的分配器入口。输出缓冲区属于调用方，函数内部仍可能因追加、打包普通列表而分配。原样转交借入字节的函数可通过 `--no-alloc`，`转换字节序` 需要扩容。

### 检查分配

`ma check 项目 --no-alloc` 从选定的原生入口检查可达的操作。`--kind staticlib` 从显式导出开始。`build`、`compile --target c` 和 `run --native` 也接受这个检查。调用可能扩容、读写文件、构造文本，或经过需要动态格式化的错误路径时，检查会报告源码位置。外部 C 函数的原型无法证明内部不会分配，检查也会拒绝这类调用。

检查范围是码程序及其原生运行时显式申请的堆内存。它不保证栈深度或系统库内部的分配行为。`印数` 用栈上缓冲区格式化，`化文数` 需要保留结果，可能分配。输入输出、错误路径和堆分配是不同的约束。

### 让 C 宿主提供分配器

例如把下列代码保存为 `存.码`。用 `ma build 存.码 --kind staticlib --with-allocator -o store.a` 构建。也可用 `ma compile 存.码 --target c --with-allocator --header store.h -o store.c` 生成源码。

```ma
出C 存(借 字节片) -> 数 为 "store_bytes"
立存受输入
  求空册乃册
  遍输入得字
    求添字节以册与字乃册
  也
  册之长
也
```

原有 `store_bytes` 使用系统分配器。`--with-allocator` 为每个返回状态码的导出函数额外生成一个带 `_with_allocator` 后缀的入口。头文件中给出 `ma_allocator` 和两个原型。

```c
typedef struct ma_allocator {
    void *context;
    void *(*allocate)(void *context, size_t size, size_t alignment);
    void (*release)(void *context, void *ptr, size_t size, size_t alignment);
} ma_allocator;

int32_t store_bytes(const uint8_t *, size_t, uint64_t *);
int32_t store_bytes_with_allocator(const ma_allocator *, const uint8_t *, size_t, uint64_t *);
```

- 分配器和上下文须在同步调用期间有效。分配回调按所给大小、对齐返回独占的可写内存，失败返回 `NULL`。释放回调收到同一个指针、大小和对齐。回调不得跨越码的调用栈跳转。
- 传入空分配器或缺少回调返回 1。分配失败返回 7。只有完整成功后才写输出。退出接口前，每个已取得的块都恰好释放一次。可用[集成测试](../tests/native.rs)中的计数分配器模拟任意一次分配失败。
- 此选项需要至少一个受检库导出，不能与 `--no-alloc` 一起使用。原有 `--abi-header` 继续规定基础函数的接口。分配器不接管 C 调用方借出的输入和输出槽。

## 构建动态库

`--kind dylib` 生成动态库和 C 头文件。这里继续使用[函数 `块合计`](../examples/native/stream-sum/块合计.码)和同一份 [C 客户端](../examples/native/stream-sum/client.c)。先看 macOS 的用法。

```sh
ma=./target/release/ma
$ma build examples/native/stream-sum --kind dylib --no-alloc -o target/native/shared/stream-sum.dylib
cc -std=c11 -Itarget/native/shared examples/native/stream-sum/client.c target/native/shared/stream-sum.dylib -Wl,-rpath,@loader_path -o target/native/shared/stream-sum-client
./target/native/shared/stream-sum-client
nm -gU target/native/shared/stream-sum.dylib
```

客户端验证空输入、非对齐输入、大整数、短输入和溢出。成功时退出 0。公开符号清单中应只有 `_ma_sum64_le`。动态库使用 `@rpath`，上面的客户端从自身所在目录加载它，可以把整个目录一起搬走。

在 Linux 上，动态库带有 SONAME，运行时用 `$ORIGIN` 从客户端所在目录查找库。以下命令保留单引号，避免 shell 提前展开。符号清单仅有 `ma_sum64_le`，链接宿主提供的目标文件时请用 `-fPIC` 编译它。

```sh
ma=./target/release/ma
$ma build examples/native/stream-sum --release --kind dylib --no-alloc -o target/native/shared/stream-sum.so
cc -std=c11 -Itarget/native/shared examples/native/stream-sum/client.c target/native/shared/stream-sum.so -Wl,-rpath,'$ORIGIN' -o target/native/shared/stream-sum-client
./target/native/shared/stream-sum-client
nm -D -g --defined-only target/native/shared/stream-sum.so
```

- 动态库从 `出C` 或 `--export-bytes` 开始构建。默认文件名为 macOS 的 `lib项目名.dylib` 或 Linux 的 `lib项目名.so`，配套头文件为 `项目名.h`。指定 `-o` 后可用 `--header` 另选头文件路径。
- 有 `引C` 时，用 `--link` 指定实现所在的目标文件或库。链接时需要解析这些符号。编译器限制最终导出名单，防止把宿主的辅助函数一同公开。
- `--with-allocator` 额外公开受检函数的分配器入口。它和 `--no-alloc` 分开使用。内部列表、记录和哈希表的布局都留在库内，现有 C 原型保持不变。

## 并发调用与重入

同一个库的同步导出可由多个线程调用，也可在宿主回调中再次调用。每次进入时都建立独立的错误状态和分配记录。宿主可以共享只读输入，调用期间必须保持它有效且不发生写入。为每次进行中的调用提供独立输出槽。线程调度、原子操作以及共享状态的同步都归宿主管理。共享分配器、`引C` 的实现及其依赖也需支持相应的并发或重入方式。

[并发测试客户端](../tests/fixtures/parallel-calls/client.c)用八个线程同时调用[示例函数 `块合计`](../examples/native/stream-sum/块合计.码)和[测试函数 `清点`](../tests/fixtures/parallel-calls/清点.码)。它在分配器里再次调用 `清点`，同时模拟短输入和分配失败。每次检查返回值、输出槽和未归还的分配数。

```sh
ma=./target/release/ma
$ma build examples/native/stream-sum --release --kind staticlib --no-alloc -o target/native/stream-sum.a
$ma build tests/fixtures/parallel-calls --release --kind staticlib --with-allocator -o target/native/count.a
cc -std=c11 -O2 -pthread -Itarget/native tests/fixtures/parallel-calls/client.c target/native/stream-sum.a target/native/count.a -lm -o target/native/parallel
./target/native/parallel
```

## 用原生后端运行示例

```sh
./target/release/ma run --native examples/高频.码
./target/release/ma run --native examples/追加.码
./target/release/ma run --native examples/平方和.码
./target/release/ma run --native examples/查重.码
./target/release/ma run --native examples/入门
./target/release/ma run --native examples/算法
```

[追加](../examples/追加.码)展示列表更新后原值不变，[查重](../examples/查重.码)按首次出现的顺序返回重复项，[高频元素](../examples/高频.码)按出现次数取前三项。去掉 `--native` 可以在 Node.js 中运行相同的代码。

- 普通列表按元素类型存储。整数、负数和浮点值仍共用 `数`。读取的字节片可以借用紧凑存储。用 `推` 追加 256 时自动得到普通数值列表，写回字节文件或传给 C 的字节片参数时再校验每一项。
- `遍1至上限得项` 直接迭代区间。`1至上限乃表` 构造完整列表。`筛`、`映`、`依`、`组` 按步骤执行，先完成前一步再开始下一步。每项的排序键或分组键只计算一次。
- 字典与集合按插入顺序枚举。覆盖原键保留位置，删除后重新插入排到末尾。缺键返回 `空`，用 `求含` 可以分辨键是否存在。
- 字段读取按类型确定，`之长` 在记录上取同名字段。可空字段可以缺省。递归记录通过列表、字典或可空字段终止，见[递归示例](advanced.md)。离开作用域时保留仍可从返回值、外层变量和错误访问的数据。
- 构造列表、使用流水线、更新集合或构造需间接存储的递归记录可能分配内存。`--no-alloc` 会保守拒绝这类路径。只包含内联字段的普通记录可以通过检查。
- 文本以 UTF-8 读写，损坏的输入序列解码为替换字符。`拆""` 按 Unicode 码点拆分，文本排序按 UTF-16 码元顺序。常见打开失败会保留路径和操作，未映射的系统错误显示原始错误号。

## 构建选项与范围

- `ma build 路径` 在有顶层语句或 `立主` 时生成可执行文件，无入口时生成静态库。多个入口用 `--entry` 选择。`--kind staticlib`、`--kind dylib`、`--kind obj` 和 `--export-bytes` 选择库模式，忽略命令行入口，不接受 `--entry`。只有显式导出的函数具有公开链接。
- 产物默认写入当前目录的 `target/native/`。`-o FILE` 指定主产物后，库头文件默认同名换为 `.h`。可执行文件不生成头文件。
- `ma compile 路径 --target c` 生成 C11 源码，可用 `--kind bin` 或 `--kind staticlib`。默认写到标准输出，指定 `--header` 才写出库头文件。`--dump-mir` 输出到标准错误。生成源码也会调用工具链校验，独立编译请沿用包含路径和浮点选项 `-fno-fast-math -ffp-contract=off`，按平台需要链接数学库。
- 编译器优先使用 `--cc`，其次是 `CC`，Linux 默认用 `clang`，其他平台默认用 `cc`，归档器按 `--ar`、`AR`、`ar` 选择。`check` 和 `check --all` 无需 C 工具链。JS 编译拒绝可达的 C 导入，纯码函数附带的 `出C` 不改变 ESM 导出规则。
- 原生支持标量运算、分支、短路、循环、直接尾递归、异常、集合、记录和流水线。CLI 提供参数、退出、文本、文件和字节 I/O。系统分配器可以缓存一个不超过 1 MiB 的块。纯库可以用容器和文本计算，文件与控制台操作留给 CLI 或 C 宿主。
- JS 异步宿主功能 `索` 和内置 `求外` 仍通过 JS 目标运行。例如用 `ma run examples/日期.码` 调用历法模块。原生目标对可达的 JS 专属调用给出诊断。
- 原生端按常见的终端输出格式显示容器。复杂嵌套、极长内容和特殊字符的折行细节可能随 Node.js 版本变化。需要稳定交换格式时用明确的字段和字节协议。
