---
name: ma-lang
description: Write, review, debug, and test programs in Ma (码语言, ma-lang). Use for .码 files, .ma files containing Ma source, and the ma CLI when targeting JavaScript, native executables, or C libraries.
---

# Ma (码)

Use UTF-8 in `.码` or `.ma` files. Preserve the requested function names, parameter order, field names, and output format. English identifiers work alongside Chinese keywords.

## Write a function

The first parameter becomes the current value `其`. Each step updates it, and the last value is returned. Bind a result with `value乃name`. Rebinding a name keeps its type. Use `返` for an early return.

```ma
立positiveTotal受rows
  筛之price大于0
  取price
  和
也

列(录price为5)与(录price为-2)与(录price为3)乃items
印求positiveTotal以items
```

This prints `8`. Inside `筛` (filter) and `映` (map), `其` is the element. `之price` reads its field, `取price` maps to that field, and `和` sums the resulting list. Keep per-element expressions synchronous and pure. Use `遍` for I/O.

- Write one step per line. Close multiline blocks with `也` on its own line. A line starting with `注` is a comment.
- Define a one-line function with `立add受a与b则a加b`. Call it with `求add以2与3`. Calls, lists and records share `与`, so group nested arguments as in `求和以(列1与2)`.
- Use `xs第0` for the first item, `xs之长` for length and `row之「user-id」` for a field containing punctuation. `否则` supplies a fallback only for `空`.
- Prefer library functions. Use `求频数以xs` for a frequency map. Use `求频排以xs` followed by `留3取键` for the three most frequent keys in first-seen tie order.

## Keep loop state explicit

```ma
立oddSum受n
  若n小于1则返0
  0乃total
  遍1至n步2得i
    total自加i
  也
  total
也
印求oddSum以5
```

This prints `9`. Each iteration starts with the loop's incoming `其`, and the loop preserves it on exit. Use a named accumulator for state across iterations. Ranges include reachable endpoints. Use a negative step to count down. A range directly after `遍` avoids building a list.

- Use `若n至少0则n否负n` for a two-way choice. Conditions require a boolean. A branch without `否` preserves the incoming `其`.
- Use `复n大于0` for a while loop. Update `n` inside the loop. Use `续` to continue and `止` to break.

Use `加 减 乘 除 余 幂` for arithmetic and `拼` for text. The single type `数` covers exact integers from −2⁶³ through 2⁶⁴−1 and doubles. Integer overflow raises an error. Division produces a double. Pass large exact integers from JS as `bigint` or parse decimal text with `化数`.

## Check the requested target

Use the installed `ma` or a project build such as `./target/release/ma`. Check `ma --help` for enabled features.

- Start with `ma check file.ma`. For definitions spread across files, pass the project directory. Use `ma check --all .` to include unused definitions. A single file loads only itself and the standard library.
- For a trusted program, use `ma run main.ma` with Node.js 20+ or `ma run --native main.ma` with a C toolchain. Pass program arguments after `--`. Use `ma build main.ma --release` for a standalone executable.
- For a function-only library, use `ma compile lib.ma -o lib.mjs` and import its named exports in a test driver. Use the JS target for `索` and `求外`. For C, declare exports with `出C`, run `ma build lib.ma --kind staticlib` and test against the generated header. Use `--no-alloc` when the caller requires allocation checks.
- Verify actual outputs, including relevant empty inputs, ties or numeric boundaries. Keep test drivers separate when the requested result is a library. Use `ma fmt file.ma` to preview formatting on stdout.

If `ma prompt` is available, request just the relevant card with `--core`, `--collections`, `--algorithm` or `--io`. These optional tools require the `agent-tools` Cargo feature.
