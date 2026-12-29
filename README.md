<h1 align="center">lumen</h1>

<p align="center"><b>a light browser for windows.</b><br>
it blocks ads, and tabs you're not using go to sleep, so your RAM stays free.</p>

<p align="center">
  <a href="../../releases/latest"><b>download for windows</b></a>
  &nbsp;·&nbsp; <a href="#the-numbers">the numbers</a>
  &nbsp;·&nbsp; <a href="#whats-in-it">what's in it</a>
  &nbsp;·&nbsp; <a href="#agents">agents</a>
  &nbsp;·&nbsp; <a href="docs/lumen.md">the long read</a>
</p>

<p align="center">
  <img src="docs/img/readme-signal-dark.png" width="860" alt="lumen's start page: tabs down the left, a big clock, a search bar, and 35 MB of memory in use">
</p>

**it does the basics:** browsing, video, downloads, reading.

pages run on webview2, the chromium engine windows already has, so sites work the way they do in edge. everything around the page is lumen's own, written in rust. your ai agent can drive it too.

<p align="center">
  <img src="docs/img/readme-demo.webp" width="860" alt="lumen in forty seconds: ten sites next to brave (1111 MB against 124 once you look away), tabs that fall asleep, a video that picks up where it stopped, two ai agents in their own tabs, the looks">
</p>

<p align="center"><sub>film: <a href="https://studio.blender.org/films/spring/">spring</a>, blender studio, CC BY 4.0. pages: wikipedia, CC BY-SA 4.0.</sub></p>

## the numbers

same laptop, fresh profiles, whole process tree, against the browser i used every day before this:

| | lumen, you look away | lumen, you use it | brave |
|---|---|---|---|
| nothing open | **36 MB** | 37 MB | 151 MB |
| one wikipedia tab | **49 MB** | 218 MB | 192 MB |
| ten sites, 6 min later | **124 MB** | 311 MB | 1111 MB |

the page you are reading costs what it costs in any chromium. lumen wins on everything you're not looking at: 15 seconds after your last click, or once another window is in front, the page on screen gives its memory back too.

how: hidden tabs freeze, then unload, and come back when you click them. a tab that gets heavy goes sooner. a tab that is playing or in a call is left alone.

one machine, measured on 0.6.7.2 with [`tools/vs_brave.py`](tools/vs_brave.py). on 0.8.0 i checked the wikipedia tab again: 50 MB once you look away, 171 to 218 while you read, brave 210 to 222. run it yourself. brave does a lot more than lumen does, so this is what each costs, not which is better.

## what's in it

**light**
- tabs that sleep on their own and show what they cost
- caps for memory, cpu, network and the video buffer, if you want them

**quiet**
- ads and trackers blocked with the full lists (easylist, easyprivacy, ublock), cookie banners hidden
- pop-ups and sneaky redirects stopped, sponsors skipped on youtube
- hide this: right-click any part of a page and it stays gone
- nothing plays until you click, if you want that
- a privacy report that only shows things it actually counted

**private**
- private tabs, and private tabs that close themselves after a time you pick
- encrypted dns: cloudflare, quad9, google, adguard, opendns or your own server
- lock a tab, or all of lumen, with windows hello
- never remember a site: one switch, and it leaves nothing in your history

**useful**
- downloads through aria2: many connections, resume, torrents, in the folder you pick. if the page shows a sha-256, the file is checked against it
- save the video or the audio of a page
- take a picture of a page: what you see, a part of it, or all of it, however long
- long videos pick up where you stopped, even after a restart
- videos, posts and maps from other sites can wait for a click. a youtube embed nobody watches costs 100 MB
- a tab over 500 MB says so. one click loads it again and puts you back at the same post
- a playing video can follow you in a small window when you leave its tab
- its own password manager: it asks before it saves, fills in only what you pick, makes strong ones, and keeps them in one file on your pc
- bring your passwords from another browser, in a .csv file
- sync between your pcs through a folder you already share: bookmarks, pinned tabs, settings, and passwords if you say so. encrypted with your passphrase, no server
- a backup of everything you set up, in one file
- offline translation, reader view, read aloud
- split view, workspaces, tab folders, pinned tabs, a command palette, your own userscripts

five looks: signal, glass, precise, ascii, where everything is typed, and sundial, a coloured wall with one light on it. any size from 90 to 150 %. four languages: english, spanish, portuguese, indonesian.

lumen's own interface works with a screen reader, by keyboard and with windows' contrast themes. what's still missing is in [accessibility](ACCESSIBILITY.md).

<p align="center">
  <img src="docs/img/readme-glass.png" width="420" alt="the glass look">
  <img src="docs/img/readme-precise.png" width="420" alt="the precise look">
</p>

## agents

lumen speaks MCP. point claude code, or any MCP client, at it and the model gets a real browser: its own tabs, its own profile, and none of yours unless you lend it one. ctrl+shift+h hands the page you're on to it. you can watch it work and take over at any point. logins, payments and messages are handed back to you.

```
claude mcp add -s user lumen -- %LOCALAPPDATA%\Programs\Lumen\lumen-agent.exe mcp
```

it's experimental: a page can try to talk a model into things, so don't point agents at anything sensitive. more in [docs/agents.md](docs/agents.md).

## install

grab the installer from [releases](../../releases/latest). no admin needed. windows 10 and 11, 64-bit. webview2 is already on every windows 11 machine; the installer fetches it on windows 10 if it's missing.

it isn't signed yet, so smartscreen will complain the first time: **more info**, then **run anyway**. the sha-256 of every file is in the release notes.

if something's off, `lumen.exe --doctor` checks the install and tells you what to fix.

## what it isn't

> [!WARNING]
> lumen covers the basics, not everything brave, edge, chrome or firefox do. it's one person's project and my daily driver, but some screens are rough and things will move around between versions.

- **not a security product.** pages run inside webview2, which windows keeps updated, but lumen's own code has never been audited. for banking and anything you can't afford to lose, use a mainstream browser.
- **no extensions, no accounts.**
- **your passwords are as safe as your windows account.** the file is sealed for your windows user, so it's useless on another pc, but a program you run as yourself can ask windows to open it. most browsers work the same way.
- **the locks are a convenience.** a locked tab or the secret downloads keep things out of sight of someone using lumen. the secret folder is hidden, not encrypted; anyone signed in to windows as you can still find it.
- **no mac, no linux.**
- **built with a lot of ai help.** i wrote it with claude doing much of the typing. it's tested, but bugs will be there, and settings may not survive every update.

## why it exists

i used a youtube music desktop client built the same way, rust around webview2, and it glitched constantly. fixing that itch turned into this: low memory, and a quiet place to read the web.

## your data

lumen keeps a usage journal on your pc: how fast pages loaded, memory, cpu, crashes and errors. sites are kept by name only, never a full address, a page title or anything you typed. private tabs leave nothing in it. it lives in `%APPDATA%\Lumen\journal` and **never leaves your pc on its own**: there is no telemetry. what lumen does fetch on its own is for you, not about you: filter lists, the newest version number (once a day, from github), site icons, sponsorblock segments, the checksum file next to a download, translation models and the helper tools (aria2, yt-dlp, ffmpeg) when first needed.

- **turn it off:** settings > privacy > keep a usage journal.
- **don't want the update check:** settings > about > look for updates once a day.
- **help make lumen better:** settings > about > share your numbers. it builds a report from the journal with every address and site name scrubbed out, shows you all of it, and sends only when you press send (through a small form service to my inbox). you can copy or save it instead and send it however you like.
- **found a bug:** settings > about > report a problem works the same way, or open an issue with the output of `lumen.exe --doctor`.

## build

```
cargo build --release
```

rust 1.98+, windows only. `cargo test` runs the unit tests; the live suites in `tests/` drive a headless lumen.

if lumen is useful to you, a star helps other people find it. bugs and ideas go in [issues](../../issues). want to help? [contributing](CONTRIBUTING.md) and the [code of conduct](CODE_OF_CONDUCT.md). using a screen reader or only the keyboard? read [accessibility](ACCESSIBILITY.md) first.

## license

GPL-3.0. third-party pieces (ublock scriptlets, dark reader, readability, dompurify, bergamot, lucide) keep their own licenses, next to them in `assets/`.
