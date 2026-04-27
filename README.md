# tokterm

A lightweight terminal multiplexer built for the AI era.

## Features

- 🔢 **Token Usage Monitoring** — Real-time token consumption tracking across all terminal panes
- 📝 **Conversation History** — Automatic recording of AI conversations with timestamps per window
- 🪶 **Lightweight** — Minimal resource footprint, fast startup
- 🖥️ **Multi-pane Management** — tmux/cmux-style window splitting and navigation
- 📊 **Usage Analytics** — Aggregated token stats, cost estimation, session summaries
- 🔌 **CLI Enhancement** — Fills gaps in existing AI CLI tools (context persistence, cross-session search, export)

## Installation

```bash
cargo install tokterm
```

## Quick Start

```bash
# Start a new tokterm session
tokterm new

# Split pane and start AI CLI
tokterm split --cmd "copilot"

# View token usage for all panes
tokterm stats
```

## Why tokterm?

Current AI CLI tools lack:
- Cross-session token budget tracking
- Conversation history persistence and search
- Multi-window awareness and coordination
- Lightweight multiplexing without heavy tmux dependency

tokterm bridges these gaps with a purpose-built terminal multiplexer for AI-assisted development workflows.

## License

MIT
