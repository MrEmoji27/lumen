# contributing

lumen is one person's project. help is welcome. small things land fast, big things need a word first. be decent: [code of conduct](CODE_OF_CONDUCT.md).

## bugs and ideas

open an [issue](https://github.com/MrEmoji27/lumen/issues/new/choose). for a bug, say what you did, what you got, and paste what `lumen.exe --doctor` says. there are no addresses in it.

found a security hole? not in an issue. read [SECURITY.md](SECURITY.md).

## code

- **small fix:** send the pull request.
- **new feature, new dependency, big change:** open an issue first. i say no to a lot, and i'd rather say it before you did the work.
- one pull request does one thing.

you need windows 10 or 11, 64-bit, rust 1.98 or newer, and the visual studio c++ build tools.

```powershell
cargo build

# give every run its own data folder, so your real profile stays out of it
$env:LUMEN_DATA = Join-Path $env:TEMP ("lumen-" + [guid]::NewGuid().ToString("N"))
cargo test
target\debug\lumen.exe
```

the live suites drive a real, headless lumen, so they don't run by default:

```powershell
cargo test --test agent_smoke -- --ignored
```

## the rules

1. **memory is the point.** if your change can touch it, measure before and after with `tools/vs_brave.py` and put both numbers in the pull request. a change that costs memory needs a very good reason.
2. **nothing runs for nothing.** no polling, no repainting while idle. the loop sleeps until something happens.
3. **lumen draws its own interface.** no windows message boxes, no stock dialogs, no html. use the helpers in `src/chrome/`. it has to work in every layout and every look, so put a screenshot in the pull request, light and dark.
4. **private tabs leave nothing on disk.** not a history row, not a log line.
5. **a page never gets to act for the person.** it can't start a torrent, pay, send, delete or log in by itself.
6. **anything downloaded and run is checked first.** sha-256, and a mismatch is thrown away.
7. **no `unwrap()` on what can fail while it runs.** a broken file or a dead network is a normal day.
8. **few comments.** only where the code can't say why.

read `src/store.rs` and `src/blocker.rs` first. the rest looks like that.

## commits

`area: what changed`, lower case, one short sentence:

```
menus: a click beside them closes them
```

`cargo test` has to pass. github runs it again on your pull request.

wrote it with an ai? fine, so did i. but read every line, run it, and be able to say why it works.

## license

lumen is GPL-3.0. what you send in goes out under the same license. code from somewhere else has to allow that, and keeps its own license file next to it.
