# clitbl

An interactive TUI table viewer for piped command output. Renders whitespace-delimited data in a navigable table directly in your terminal, letting you select and copy individual cells or whole lines.

## How it works

`clitbl` reads lines from stdin, splits each line into columns on whitespace (preserving trailing content with spaces as a single tail column), and renders them as a scrollable table inline in the terminal. You navigate with arrow keys and either copy a cell to the clipboard or print a full line to stdout.

## Installation

```sh
cargo install --path .
```

## Usage

Pipe any command output into `clitbl`:

```sh
<command> | clitbl
```

### Keybindings

| Key | Action |
|-----|--------|
| `↑` / `↓` | Move between rows |
| `←` / `→` | Move between columns |
| `Enter` | Copy selected cell to clipboard and exit |
| `Esc` | Print selected line to stdout and exit |
| `q` / `Ctrl+C` | Quit without output |

## Examples

**Browse running processes and copy a PID:**
```sh
ps aux | clitbl
```

**Explore files — copy a path:**
```sh
ls -lh /var/log | clitbl
```

**Pick a git branch:**
```sh
git branch -a | clitbl
```

**Select a Docker container ID:**
```sh
docker ps | clitbl
```

**Chain with other commands via Esc (prints selected line to stdout):**
```sh
ps aux | clitbl | awk '{print $2}' | xargs kill
```

> Navigate to a process row, press `Esc` to emit that line, and the rest of the pipeline handles it.

## Column splitting

Lines are split on whitespace into up to 15 columns. Any content beyond the 15th token is kept together as the final column, so long paths or messages with internal spaces remain intact.
