# Lumen

A native Windows shell around WebView2, written in Rust, built to keep memory low. Version 0.8.8,
29 December 2026. Early, in daily use by one person, Windows only.

## Get it

`lumen-0.8.8-setup.exe` installs Lumen for your user, no admin needed, with a Start menu entry.
Or take `lumen-0.8.8-win64.zip`, unpack it anywhere and run `lumen.exe`; nothing to install.
Windows 10 or 11, 64-bit. Lumen is not signed yet, so the first time Windows may say it protected
your PC: click **More info**, then **Run anyway**. Lumen needs Microsoft WebView2, which Windows
nearly always has; the installer fetches it if not, and Lumen says so if it is missing. Your
things live in `%APPDATA%\Lumen`. Something wrong: `lumen.exe --doctor` checks the install and says what to fix, or Settings >
About > Report a problem.

## What it is

Lumen is a Windows program that shows web pages. It does not draw them. Pages are drawn by
Microsoft WebView2, the Chromium-based engine already installed on every Windows 11 machine.
Everything around the page is Lumen's own code: the window, the tabs, the sidebar, the content
blocker, the downloads and the memory policy. That part is about 68,000 lines of Rust.

A page in Lumen costs about what the same page costs in any Chromium-based program, because it is
the same engine. What Lumen controls is the rest: how heavy the shell is, how many renderer
processes run, and what happens to pages you are not looking at. That is where the numbers below
come from.

It is also a place for AI agents to work. Agents drive it over MCP, each in tabs and a profile of
its own.

## How it looks

Lumen draws its own window, so it can look like anything. Until 0.6.0 it looked like a settings
dialog. Now it has five looks, and each is a whole set: colours, type, corners and motion. Pick
one at first run, change it in Settings > Appearance.

<img class="shot" alt="Signal, light: the start page with the big clock, two number cards, the ink search bar and site cards" src="img/look-signal-light.png">

**Signal** is the default. Warm paper and black ink, labels in spaced monospace capitals, one red
signal. Light and dark.

<img class="shot" alt="Signal, dark" src="img/look-signal-dark.png">

**Glass** is a frosted sidebar over a colour wallpaper, the page a floating card, light type, no
monospace. **Precise** is near-black, hairlines, square-ish corners, one violet accent.

<img class="shot" alt="Glass: a violet and pink wallpaper under a translucent sidebar and cards" src="img/look-glass.png">

<img class="shot" alt="Precise: near-black, thin lines, violet accent" src="img/look-precise.png">

**ASCII** is typed. Every frame, button, switch and bar is made of characters on a grid. The clock is made of characters picked by their shape, and its colon lights the digits.
The mark before a tab is its memory, from `.` asleep to `@` over 900 MB. Dark, or light like the
striped paper of an old printer. Settings > Appearance has three switches for it: frames typed or
drawn as lines, the light of the clock, the marks. It moves when something happens: the clock's digits
turn, a card draws its frame, a closed tab crumbles, a light runs through a download. At rest it paints
nothing, and it costs no more than Signal: 20.4 MB idle against 20.7.

<img class="shot" alt="ASCII: the tabs, the clock, the search box and the sites, all made of typed characters on a dark ground" src="img/look-ascii.png">

**Sundial** is a wall in one colour with one light on it. A button stands out of the wall and throws a shadow. A field is
cut into it. The clock's colon is the pin of a sundial, and its shadow on the start page points at the hour. A tab stands as
tall as its memory, so a heavy one throws a long shadow. Four walls, Rosa, Ochre, Agave and Chalk, or a colour of your own;
the rest is worked out from that one colour, by day and by night. Settings > Appearance has three switches for it: the light
moves with the clock or stays, tabs stand by their memory or all the same, a line round everything you can press. At rest it
paints once a minute, to move the shadow.

<img class="shot" alt="Sundial: a pink wall, big dark digits, a blue colon whose long shadow crosses the search box and points between 9 and 10" src="img/look-sundial.png">

The rules all five keep:

- **You can read it.** Small text has a contrast of 4.5 to 1 or better, measured by a test. With a contrast theme on in
  Windows, every look gives up its own colours and wears those.
- **One accent, one meaning.** The accent colour marks something live: a working agent, a
  running Drive, a download, the clock's colon. Nothing else gets it. Buttons, chosen options and
  the current tab are ink.
- **Cards.** Every page is cards on the ground (in ASCII, lists under a ruled name): Settings, History, Downloads, Bookmarks, Site
  settings, Control, the Dashboard, the Privacy report, Drive. Every card that floats (tab search,
  the site card under the lock, address suggestions, an agent asking for you, a site asking for
  the camera, a message to an agent) is the same card.
- **Site icons**, kept on disk by site. A start-page tile without one asks that site for its own
  icon, once a run. No icon service ever sees the address.
- **Any size.** Settings, Appearance: the whole interface at 90, 100, 110, 125 or 150 %. Words, icons, rows, cards, all of
  it. Pages keep their own zoom.
- **Every layout.** Vertical (the sidebar), horizontal (a tab strip, like Chrome) and hybrid (the
  sidebar under a toolbar), compact or not, sidebar left or right. The page is a window of its
  own on top of Lumen's drawing, so a card that has to reach over it lifts Lumen's window above
  the page, cut down to its own strips and the card, and drops it back when the card closes.

<img class="shot" alt="The horizontal layout: a tab strip with the current tab as a black pill, the toolbar under it" src="img/look-horizontal.png">

The design was drawn first, as a page of mockups, and approved before a line of it was built.

## Spec

| Part | Detail |
|---|---|
| Language | Rust 1.98, edition 2024 |
| Runs on | Windows 10 and 11, x64 |
| Page engine | Microsoft WebView2 (Chromium), through wry 0.57 and webview2-com 0.39 |
| Window and interface | tao 0.37; every pixel drawn natively with Direct2D and DirectWrite, no HTML |
| Code | about 68,000 lines of Rust, tests included, one process for the shell |
| Binaries | `lumen.exe` 18.7 MB, `lumen-agent.exe` 2.1 MB (release, stripped); installer 8.1 MB |
| Tests | over 600 unit tests, plus live suites that drive a real headless Lumen |
| Content blocker | adblock-rust 0.13, EasyList, EasyPrivacy, uBlock lists; about 1.7 µs a request |
| Agent interface | MCP: an HTTP endpoint on localhost behind a token, and a stdio bridge; 49 tools |
| Scripts | Luau (sandboxed, through mlua), for scripts the person writes and agents run |
| Data | `%APPDATA%\Lumen`: settings, session, filters, history, the WebView2 profile |

What it is built from, all pinned, anything that runs checked by SHA-256 before it runs:

| Project | What it does in Lumen | License |
|---|---|---|
| adblock-rust (Brave) | Blocks ads and trackers; hides leftovers with CSS | MPL-2.0 |
| uBlock Origin 1.75.0 scriptlets | Strips ads out of YouTube's player data before the page reads it | GPL-3.0 |
| EasyList, EasyPrivacy, uBlock lists | The rules: ads, trackers, cookie banners, tracking parameters | CC BY-SA / GPL |
| URLhaus and phishing filter lists | Malware and phishing hosts, refreshed weekly | MIT |
| Dark Reader 4.9.133 | Dark pages for sites without a dark mode | MIT |
| Mozilla Readability 0.6.0, DOMPurify | Reader view, and article text for agents | Apache-2.0 / MPL-2.0 |
| Bergamot | Page translation on the PC | MPL-2.0 |
| aria2 1.37.0 | Downloads with up to 16 connections, torrents | GPL-2.0 |
| yt-dlp, FFmpeg | Saving the video on a page | Unlicense / GPL |
| AccessKit | Tells screen readers what Lumen draws | MIT / Apache-2.0 |
| argon2 | Turns the sync passphrase into a key | MIT / Apache-2.0 |
| wry, tao, windows-rs | The window, the WebView2 binding, every Win32 call | MIT / Apache-2.0 |

## Performance

All numbers are measurements on one laptop: release builds, a throwaway profile, and Task
Manager's "Memory" figure (private working set) unless a chart says otherwise.

### Against Brave

Same laptop, same pages, both browsers fresh (a throwaway profile each), muted, each with its own
blocking on (Brave's Shields, Lumen's blocker), and the number is the whole process tree of each:
every renderer, the GPU process, the rest. Made by a script, `tools/vs_brave.py`, which comes with the source.

| What is open | Lumen, you away 15 s | Lumen, you using it | Brave |
|---|---|---|---|
| Nothing (each browser's own start page) | 36 MB | 37 MB | 151 MB |
| One Wikipedia article | 49 MB | 218 MB | 192 MB |
| One YouTube video, playing | 327 MB | 653 MB | 600 MB |
| Ten common sites, 90 s after opening | 331 MB | 706 MB | 1,169 MB |
| The same ten, six and a half minutes later | 124 MB | 311 MB | 1,111 MB |

Brave was measured again beside each Lumen run, and its two runs differed by up to 10% (YouTube
553 MB and 600, ten sites 1,069 and 1,169). The table shows the run beside the first column; the
cover pairs the in-use column with the run beside it.

The honest reading. Lumen's own part is small: with nothing open it is a quarter of Brave, because
its interface is drawn natively and its start page needs no web engine at all. Many tabs is where it
wins most, because tabs you are not looking at are trimmed at once, frozen after five minutes and
unloaded after thirty. A single heavy page is a single heavy page: the engine is the same Chromium,
and while you scroll and click it costs about what it costs in Brave. Fifteen seconds after your
last click or key, or fifteen seconds after another window came to the front, the page on screen
is told to keep only what it needs, and that is where the first column comes from. The next click
or key, or Lumen coming back to the front, gives it all back at once. Nothing polls while you are
gone: Windows says when you are back.

### The shell

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/history-dark.svg">
  <img alt="Empty new tab went from 144 MB to 18 MB; one Wikipedia tab from 199 MB to 91 MB" src="img/history-light.svg">
</picture>

Replacing an interface written in HTML with one drawn natively took an empty window from 144 MB
in five processes to 18 MB in one. A later pass on the event loop and on sleeping tabs took one
Wikipedia tab from 117 MB to 91 MB, and its CPU from 0.47% to 0.16%.

| Step | Empty new tab | One Wikipedia tab |
|---|---|---|
| HTML interface | 144 MB | 199 MB |
| Native interface | 18 MB | 118 MB |
| Features added | 17 MB | 117 MB |
| Perf pass | 18 MB | 91 MB |

### Idle

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/idle-dark.svg">
  <img alt="Idle memory: 18.2 MB on 15 October, 24.6 MB at 0.2.0, 18.5 MB at 0.2.1" src="img/idle-light.svg">
</picture>

Idle memory crept up over three days of features. A count of the heap found almost all of the
growth in one allocation: the content blocker's compiled rules, built in a debug mode that keeps
every rule's text, only to tell an ad from a tracker in a report. 0.2.1 builds the rules lean and
answers that question with a 380 KB table of tracker host hashes. The malware and phishing lists
added in the same release hold 81,000 hosts the same way, for 0.5 MB. The redraw in 0.6 added
three looks, cards, icons and floating cards, and idle went down, not up: 18.7 MB.

| Build | Idle |
|---|---|
| 15 October | 18.2 MB |
| UI rework, wake fix, agent security | 21.3 MB |
| Pins, icons | 21.5 MB |
| Customize | 22.6 MB |
| 0.2.0 | 24.6 MB |
| 0.2.1 | 18.5 MB |
| 0.4.0 | 19.2 MB |
| 0.6.2, the redraw | 18.7 MB |

### Many tabs

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/tabs40-dark.svg">
  <img alt="Renderer processes 54 to 23; forty heavy tabs peak at 2.7 GB and settle at 1.1 GB" src="img/tabs40-light.svg">
</picture>

Two policies do this. One renderer per site instead of one per tab: forty tabs went from 54
renderer processes to 23, about 310 MB less. And tabs you are not looking at sleep: their caches
are trimmed after 30 seconds, they freeze after 5 minutes and unload after 30. Forty heavy tabs
peaked at 2.7 GB and settled at 1.1 GB, at 0.4% CPU.

### Video, and one trade-off

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/gpu-dark.svg">
  <img alt="GPU in the main process: 639 MB, 122% CPU, 6.8% dropped frames; separate GPU process: 726 MB, 75% CPU, no dropped frames" src="img/gpu-light.svg">
</picture>

By default WebView2's GPU work runs inside WebView2's main process: one process and about 90 MB
fewer. The cost shows in video: a 1080p video dropped 6 to 8% of its frames and used more CPU.
A setting moves the GPU work back to its own process when smooth video matters more than memory.

| | GPU in WebView2's main process | Separate GPU process |
|---|---|---|
| Private memory | 639 MB | 720 to 733 MB |
| CPU, one core | 118 to 127% | 70 to 80% |
| Dropped frames | 5.8 to 7.8% | 0% |
| Processes | 8 | 10 |

### Waking up

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="img/wakes-dark.svg">
  <img alt="Event-loop wakes per minute: 5,119 before the fix, 254 after, 165 while downloading, 94 idle" src="img/wakes-light.svg">
</picture>

A page that rewrote its title every 10 ms woke Lumen's event loop 8,531 times in 100 seconds. Now
the loop never waits for less than 50 ms, and it ignores events it never reads.

### Other measured numbers

| What | Number |
|---|---|
| One agent tab | about 85 MB |
| Agent tool call, a round trip to the window | 0.7 ms (35 ms before 0.4.0) |
| Agent: fill and send a form, ten-step workflow | 1.7 s and 2.6 s (5.7 s and 8.8 s before 0.4.0) |
| Agent: the ten-step workflow as a Luau script | 1 call and 580 bytes back, against 12 calls and 4 KB |
| Content blocker, per request | about 1.7 µs |
| Usage journal, on against off | under 0.1% CPU, under 1 MB |
| CPU cap set to 50% | 52% measured |
| Network cap set to 2048 KB/s | about 1,990 KB/s measured |
| A 100 MB download, before and after tuning aria2 | 17.8 s to 15.5 s mean (runs of the same build swung by 46%) |
| Servo, an experimental engine behind a build flag | renders Hacker News in 38 MB |
| Control's total against an outside measurement of the same moment | 269 MB to 269 |

## What it does

- Every piece of the interface is Lumen's own drawing, no stock Windows boxes: menus, forms,
  questions, the colour picker, file pickers, and a page's alerts, sign-ins, right-click menu and
  error page.
- Five looks (Signal, Glass, Precise, ASCII, Sundial), in vertical, horizontal or hybrid layouts. Colours,
  fonts, shapes, motion, clock and wallpaper can all be changed, and Settings has a search box.
- Content blocking for ads, trackers and cookie banners, on by default. The lock in the top bar
  opens the site card, with one switch that turns blocking off for that site alone; Settings >
  Site permissions lists every such site with a Reset on its row.
- Hide this: right-click a part of a page and it is gone for good. A red box shows what goes, Bigger
  and Smaller change it. The site card brings it back.
- Never remember a site: a switch on the site card. Its history, page words, icons and counts go, and
  none are written again. You stay signed in, so its cookies stay, and with them its name in WebView2's
  own files. WebView2 also keeps a history file; Lumen wipes that one at the next start.
- Nothing plays until you click, if you want that (Settings > Performance). A site you trust may start
  by itself: its card, Autoplay, Allow.
- Embeds wait for a click, if you want that (Settings > Performance). A video, a post or a map from
  another site is stopped before it loads and shows a button instead. Waiting costs about 5 MB. Loaded,
  measured in the background: YouTube 100 MB, a map 35, a post from X 20 to 50. One click loads that
  one, and a video plays at once. For YouTube the button shows the video's own picture, which comes
  from YouTube. Embeds inside another site's frame are left alone. A site can have its own answer.
- Userscripts: `*.user.js` files in Lumen's data folder, with Chrome-style `@match`
  patterns, run in your own tabs only.
- A blocked one can be opened once, let through until you close Lumen, or allowed for the site: on the note, or in the card by the address.
- Pop-ups blocked unless you clicked for them. A link you click opens, in the page or in a frame in it.
  Middle click and Ctrl+click open it behind, with Shift in front. A "Sign in with Google" window, and those of about
  twenty services like it, opens when you click. A page may not send you to another site on its
  own. A note says so, with **Allow** for that site; Settings > Privacy lists the sites you allow. Download pages that press an
  ad with your first click are stopped too: 20 of 20 tricks in the test, and 15 of 15 honest links still open.
  Malware and phishing sites get a warning page.
- A privacy report of what was blocked and what was done, with trends. Only counts, no estimates.
- Lock a tab with Windows Hello (right-click it), or all of Lumen (Settings > Privacy). A locked
  tab shows nothing of itself until your face, finger or PIN opens it.
- Secret downloads: a finished download can move to a hidden folder that opens with Windows Hello.
  Hidden, not encrypted.
- New tabs can open private by default (Settings > Privacy).
- Ctrl+Shift+E opens a private tab that closes itself, after 15 minutes or the time you pick.
- A video or recording over five minutes opens where you stopped, three seconds back so you catch
  the thread, on any site, and the last three wait on the start page. On YouTube Music it takes twenty, so songs start over. The list is
  `progress.json` on this PC, cleared with your history. Settings > Performance turns it off.
- Encrypted DNS for pages: Cloudflare, Quad9, Google, AdGuard, OpenDNS or your own server.
- Reader view, dark pages, translation on the PC, read aloud.
- Every download starts in the page and waits there until aria2 has the first bytes of the same file.
  If aria2 cannot get it, the page's own download goes on. Files under 1 MB stay with the page.
- Downloads through aria2, torrents, saving the video or just the sound on a page (right-click
  the tab). On YouTube and YouTube Music it saves the song that is playing, not the playlist in
  the address. A magnet you click starts at once; one a page starts on its own waits for you to
  press Resume.
- A download is checked against its page. The page shows a SHA-256 or SHA-512, or links to a checksum file: Lumen compares it
  when the file is here and says so on its row. A wrong one asks before it opens. It says the file is the one the page
  means, not that the page is honest. Off in Settings > Performance.
- The download folder is yours to choose, or Lumen asks for each file (Settings > Performance). It never
  writes over a file that is there.
- A PiP button on a tab that has sound, and a switch (Settings > Performance) that takes a playing video along
  when you leave its tab and puts it back when you return. A now-playing card in the footer with pause and
  next, and the keyboard's media keys acting on the tab that is playing.
- Hidden tabs sleep: trimmed, then frozen, then unloaded, never one with sound or in a call
  (a microphone, camera or call link that is live, talking or not). When Windows runs short of
  memory, the hidden tab looked at longest ago goes first, then a hidden pin, and if nothing can
  go, every hidden page is trimmed at once. A hidden tab over 500 MB unloads
  after 5 minutes. Freeze and unload times are yours to set, up to Never. On battery, battery
  saver makes the chrome move less; a leaf in the footer says so.
- Hover a tab and it says what it costs; one over 500 MB shows it all the time, and the figure is a
  button: the page loads again and you are back at the same post, also on an endless feed. A page
  with text you did not send is left alone.
- The address bar fills in the site you go to most as you type: `yout`, Enter, YouTube.
- Control (Shift+Esc) says what each tab costs right now: memory, CPU and network, and below
  them Lumen's own drawing, the shared browser processes and the download helper. The total is
  every process under Lumen, the number Task Manager gives and the one in the Brave comparison;
  the readout in the sidebar is the same walk. The tab you came from keeps its full memory
  while you look, so it is measured as it is in use, not shrunk by the looking. Network is
  averaged over five seconds, because pages fetch in bursts. Caps for RAM, CPU and bandwidth
  sit under the table. The dashboard puts the same live numbers on tiles, with tabs, downloads
  and what was blocked today.
- History you can search by what a page said.
- Pins, bookmarks with folders and import, a speed dial, workspaces, split view (two pages side
  by side: `Ctrl+\`, or right-click a tab, or type "split" in the command palette), tab search.
  A pin remembers the page it was made on: wander off and one click takes it home. Essentials
  are icons above the tabs, the same in every workspace. Each workspace can have its own colour.
- Tab folders: right-click a tab, Put in a new folder. Drag tabs in, out and between, or the whole folder. A click on
  its row shuts it: the tabs are gone from the list, and only the open one still shows. A link opened from a folder
  stays in it. The last tab out takes the folder with it. Every layout has them.
- The sidebar can hide until the mouse reaches the edge, and slide in over the page. The compact
  sidebar shows the memory number; past 1 GB it warms to red.
- Tabs nobody opened for a while can close themselves into an archive, under History. Off at
  first (Settings > Performance), because a half-filled form is not noticed yet. Ten heavy sites
  went from 709 MB to 237 MB. Pins, Essentials, playing, private, locked
  and agent tabs are never archived, and neither is a tab in a folder.
- It works without a mouse. F6 goes round the address bar, the tabs and the page; Tab goes to the next button, arrows
  inside a group, Enter presses, Shift+F10 opens the right-click menu. A ring shows where you are. Two things still need a mouse: the colour square, whose
  hex box does not, and dragging.
- Screen readers get every tab, button, switch and question, with its name and how it stands. Nobody who uses one every
  day has tried it yet; `ACCESSIBILITY.md` in the repo says what is missing.
- Ctrl+K opens a command palette over the sidebar: type and pick a command, a setting, an open
  tab, a bookmark or a page from history. Esc, a second Ctrl+K or a click beside it puts it away.
- A picture of the page (Ctrl+Shift+S, or right-click > Take a picture): what you see, a part you
  drag out, or the whole page from top to bottom. It lands in your downloads folder as a PNG and on
  the clipboard. Chromium draws pages up to 16,384 pixels tall, so Lumen takes a longer one in
  slices and joins them: a page of 30,000 pixels came out with every row in its place. Those are
  too big for the clipboard and are only saved. It stops at 120,000.
- A password manager of its own (Ctrl+Shift+P). Sign in somewhere and Lumen asks once, after the
  page let you in: Save, Not now, or Never for this site. Click a login field and a list opens under
  it with what you have for that site. Nothing goes into a page before you pick it. Ctrl+Shift+L
  puts in the one used last. On a sign-up page it makes a strong password and keeps it when you send
  the form.
- The passwords are one file on this PC, `passwords.lumen`, sealed by Windows for your user. No
  account, no server. On another PC, or for another Windows user, the file does not open. A program
  that runs as you can ask Windows to open it: that is how far this goes. To see, copy, change or
  export one, Windows Hello asks first, if it is set up. A copied one stays out of Windows' clipboard
  history and leaves the clipboard after a minute. An `https` password never goes into an `http` page.
- What WebView2 had saved moves over at the first start, and WebView2's own copy is wiped (a sealed
  spare stays in the data folder for 30 days). Others come in from the `.csv` file another browser or password manager exports. Private tabs fill in but
  never save. AI agents' tabs get neither.
- A backup (Settings > Backup and sync): one readable file with your settings, bookmarks, workspaces
  and their tabs, speed dial, zooms and hidden things. No passwords, no history, no cookies. Bringing
  it back adds the bookmarks and tabs to yours and replaces the settings; the old ones stay beside
  them in `settings-before-backup.json`. What starts programs, opens doors or names a folder on this
  PC never comes in from a file: the agent switches, the Drive command, permissions, DNS, the lock.
- Sync between your PCs, with no server and no account. Pick a folder they all see: a cloud drive, a
  network share, a stick you carry. Lumen makes a passphrase, you write it down, and the next PC asks
  for it once. It takes along bookmarks, pinned tabs, hidden things, look and settings. Passwords
  only if you switch them on. Open tabs stay on the PC they are open on.
  - Every PC writes one file of its own and reads the others, so no two ever write the same one. Of
    two changes to the same thing the newer one wins. Joining deletes nothing.
  - The files are AES-256-GCM. The key comes from the passphrase through Argon2id (64 MB, three
    passes), so guessing is slow. Who holds the folder sees how big the files are and when they
    change, and nothing else. A changed file does not open.
  - It looks once a minute while you are there, when you come back, when you leave, and when Lumen
    closes. When nothing changed, nothing is written.
  - If more than half of your bookmarks vanish from one PC at once, it asks you before it tells the
    others. Things you delete are remembered as gone for 180 days.
  - A site you told one PC never to remember is forgotten on all of them.
- Lumen's own words in English, Spanish, Portuguese and Indonesian (Settings > General). It starts
  in the language Windows is in.
- KeePass logins filled from a `.kdbx` file, kept in memory only, locked after 10 minutes.
- Can be set as Windows' default for web links.
- A usage journal on the PC (memory, CPU, slow sites, crashes) that sends nothing anywhere.
- Settings > About: what's new (the changelog, built in, a card per version), a problem report
  you read in full and send with one press, and who made Lumen. After a crash, the start page
  offers that report once.
- Updates: once a day Lumen asks GitHub for the newest version number, and says when there is one.
  Your click gets the setup file, checks its SHA-256, installs it and opens Lumen again with your
  tabs. The zip cannot replace itself: there the click opens the download page. Off in Settings > About.

## For AI agents

Any agent on the machine can drive Lumen through MCP: Claude Code, opencode, Codex, Cursor. One
program, `lumen-agent`, connects them. It finds Lumen and its token by itself, so an agent's
config holds a path, never a secret.

- An agent sees a page as a snapshot: every heading and control, each with a short ref like `e5`.
  It clicks and types by ref, with real input events.
- Every agent gets its own tabs and its own profile, with its own cookies and storage. One agent
  cannot see another's tabs, and none can see yours unless you lend one. In a tab you lent, you
  see the agent's cursor glide to each click with its name, and a pill with **Stop**.
- When a login, a captcha or a payment needs a person, the agent hands the tab over and waits. After a login
  it goes on by itself. Everything else waits for your Done.
- `lumen.exe --headless` runs Lumen off-screen: no focus, no taskbar button, no sound.
- Drive: type a task, press Run, and Lumen starts an agent CLI on it. The page shows the steps in
  plain words ("going to amazon.com", "typing ...") with how long each took, and what the agent
  says beside them. When a run ends, its last words and the pages it read stay on that page, as links. The pages of an
  agent you started elsewhere stay too. Up to 50 runs, on this PC only. Forget one, or all; clearing the history clears
  them. A site you told Lumen never to remember is never in there, and a run that went there keeps no words.

<img class="shot" alt="The Drive page: the task card with Run, six numbered steps with times, the last marked NOW, and the agent's words" src="img/look-drive.png">

- Agent tabs live on a stage: a window of their own, off every screen, where Chromium still counts
  them as visible. Clicks land, and nothing comes to the front. Click an agent's tab to watch it
  live; the agent keeps working.
- Replies say what happened: a failed page's HTTP status, what a click changed or that it changed
  nothing. Page text is fenced, so a page cannot pose as the person.
- Fewer calls: `browser_batch` (up to 20 calls in one), `browser_fill` (a whole form),
  `browser_table`, `browser_extract` (a repeating list as JSON), `browser_links`. And Luau scripts:
  the person puts `.luau` files in a folder, agents list and run them. Every call a script makes is
  checked as if the agent made it.

The first real test, on 18 October, found reading fast and clicking broken: in a background tab a
click did nothing and still answered "clicked". 0.3.0 fixed that with the stage, 0.4.0 made every
call faster.

## The plan

In order. Each step ships as its own version, with a line in the changelog (Settings > About > What's new).

1. **Honest replies and a smoke test.** A failed page says its HTTP status. A click says what it
   changed, or that nothing changed. Page text is marked as page text, so a page cannot pose as
   the person. Before every release, a live test clicks real buttons. *Done in 0.3.0.*
2. **The agent stage.** Agent tabs live in a window of their own, off every screen. WebView2 sees
   them as visible, so clicks land, and nothing comes to the front. *Done in 0.3.0.*
3. **Watching.** Click an agent's tab to see its live page, with the agent's own cursor in the
   accent colour. Your mouse cannot knock it off. *Done in 0.5.0.*
4. **Talking to an agent.** A text field to steer an agent now, queue its next task, or start a
   new one. *Done in 0.5.0.*
5. **Speed for agents.** Fewer calls and smaller replies: batches of steps, Luau scripts, and
   higher-level tools for forms and tables. *Done in 0.4.0.* Snapshots send only what changed
   (`diff`), and a ref keeps working while its element is in the page.
6. **Headless trims.** Measure first, then cut what an off-screen Lumen still does for nobody.
7. **The comparison.** *Started in 0.6.7.2*: Lumen against Brave, above, with the method in
   `tools/vs_brave.py`. Chrome and Edge next.
8. **An installer.** *Done in 0.6.7*: per user, no admin, WebView2 fetched when missing. Still
   to come: signed, so Windows does not warn about an unknown publisher. Updates came in 0.8.5.
9. **Source.** *Done*: public on GitHub, GPL-3.0, because uBlock's scriptlets are.

Next to think through with the person, before anything is built: a scraping tool baked into
Lumen, with room for the scraping tools people already use, and agents at scale, many of them
browsing at once.

Later, and only if they earn their memory: Servo for light sites, a local AI model reading the
page through Ollama, and an optional PDF editor that starts only when asked.

## Limits

- Windows only. WebView2 is the engine.
- No Chrome or Edge extensions: userscripts cover most of what people install them for,
  and ad blocking, dark pages, passwords and translation are built in.
  Anything else is not there.
- Early. Built in a few weeks by one person and Claude, with AI workers writing much of the code and
  every change reviewed before it landed. Expect rough edges.

The rule does not change: if a feature costs memory while you are not using it, it had better be
worth it.
