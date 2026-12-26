<p align="center">
  <img src="assets/logo.png" alt="Rustmark logo" width="220" />
</p>

# rustmark

Make any website AI-agent-readable: generates `/llms.txt`, `/llms-ctx.txt` and clean markdown for every page.

`rustmark` is a **1:1 Rust port created with AI** of the TypeScript library **site-to-md** (v0.2.0) created by **Dylan Feltus** ([Stratus Labs](https://stratuslabs.io)), released under the MIT license:

- Original project: https://github.com/dylanfeltus/site-to-md
- Author: Dylan Feltus <dylan@stratuslabs.io>

All credit for the original design, extraction pipeline, diagnostics, CLI behavior and test suite goes to the original author. This port keeps the same behavior and CLI flags while offering a native library and binary.

## Build

```bash
cargo build --release
# binary: target/release/rustmark
```

Or install locally:

```bash
cargo install --path .
```

## Usage

```bash
rustmark https://docs.mysite.com              # crawl a website
rustmark ./dist --out ./public                # process a local build
rustmark --serve "./start-server" --out ./public # boot, crawl and shut down
rustmark ./out --base-url https://mysite.com  # rewrite mirror links
rustmark https://mysite.com --report          # audit only, writes nothing
rustmark ./out --strict                       # fail if anything is lost
```

Full flag list: `rustmark --help`.

Config files are compatible with the original project: `rustmark.config.js`, `rustmark.config.mjs` and `.rustmark.json` are auto-detected, and `--config <path>` loads an explicit file. The CLI also keeps the original default output directory names.

### Library

```rust
use rustmark::{agent_ready, types::Config};

let cfg = Config {
    url: Some("https://docs.mysite.com".into()),
    out_dir: Some("./public".into()),
    ..Default::default()
};
let result = agent_ready(&cfg)?;
```

## Tests

```bash
cargo test
```

The `serve`/`cli` tests build a small Rust fixture server from `tests/servers/fixture.rs` automatically; no external runtime is required.

`tests/benchmark.rs` benchmarks local site processing in Rust:

```bash
cargo test --test benchmark -- --nocapture
```

## Credits and license

1:1 Rust port (created with AI) of [site-to-md](https://github.com/dylanfeltus/site-to-md) by Dylan Feltus (Stratus Labs). Original project and this port are licensed under the MIT license; see [LICENSE](LICENSE) for the original copyright notice.
