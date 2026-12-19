# DotToRemote

DotToRemote is a Rust-first project to let separately authorized agents work with files, tools, and tasks on personal computers. Run it with `dotrm`.

## What is here now

- Stdio, HTTP and OpenAI Tunnel adapters.
- Profile-scoped permissions, credential storage, OAuth client controls, tool discovery, and process-local job handling.
- No verified per-Dot identity or per-project isolation inside a shared runtime. Do not share a broad profile between agents.

## Local development and quick start

Use an isolated test workspace and the pinned toolchain in `rust-toolchain.toml`. This snapshot requires pinned Git and registry dependencies. See [CONTRIBUTING](CONTRIBUTING.md) for the baseline gate and [CLI](docs/cli.md) for source-verified commands. After a successful `cargo build --locked`, `target/debug/dotrm --help` lists available options. For protocol tests, prefer the existing stdio test harness with temporary fixture directories and all network ingress disabled. To install your local build, run `./install.sh target/release/dotrm`. No release download is performed.

Start with `target/debug/dotrm doctor --json` to see build facts without reading a profile or contacting a service. Read the [measured developer baseline](docs/baseline.md) before claiming compatibility or performance. Read [Architecture](docs/architecture.md), [Integrations](docs/integrations.md), [Security](SECURITY.md), and the [development plan](PLAN.md). The included [agent skill draft](skills/dottoremote/SKILL.md) is for explicit use; it is not installed into ChatGPT or another client.

Licensed under the [Apache License 2.0](LICENSE). 
