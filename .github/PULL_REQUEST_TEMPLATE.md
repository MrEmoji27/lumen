<!-- one pull request does one thing. new feature, new dependency or a big change: open an issue first. the rules are in CONTRIBUTING.md. -->

## what changed

<!-- one or two sentences. what does it do now that it didn't before? -->

## why

<!-- the problem, or the issue: fixes #123 -->

## how you checked it

<!-- what you ran, what you clicked, what you saw. windows version too. -->

## checks

- [ ] `cargo test` passes
- [ ] i ran it with its own `LUMEN_DATA`, not my real profile
- [ ] i read every line, and i can say why it works, whoever or whatever wrote it
- [ ] commits look like `area: what changed`

only what fits. delete the rest:

- [ ] **interface:** drawn by lumen, no windows dialogs. works in every layout and every look. screenshots below, light and dark
- [ ] **new words:** a line in `assets/lang/ui.txt`, all four languages
- [ ] **reachable by keyboard,** and nothing is said by colour alone
- [ ] **memory or idle:** measured before and after with `tools/vs_brave.py`. nothing polls or repaints while idle
- [ ] **private tabs:** still leave nothing on disk
- [ ] **pages and agents:** still can't pay, send, delete, log in or start a torrent by themselves
- [ ] **downloaded and run:** sha-256 checked, a mismatch is thrown away
- [ ] **code from somewhere else:** the license allows it, and its file is next to it

## numbers and screenshots

<!-- before | after -->
