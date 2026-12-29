# Changelog

One version number, in `Cargo.toml`. Every exe also carries the commit it was built from and
that commit's date: `lumen-agent --version`, the Settings page under its title, and the agent
door's server info all say it. `+dev` means the build had changes nobody committed.

Up to 0.6.7.8 Lumen stayed on the 0.6.7 line and grew parts. From 0.7.0 the numbers are plain:
a big batch of features bumps the middle one, everything else the last.

## 0.8.8 — not out yet

- **Sundial, a fifth look.** The window is a wall in one colour. Buttons stand out of it, fields are cut into it, and one light
  throws every shadow. The clock's colon is the pin: its shadow on the start page points at the hour. Rosa, Ochre, Agave, Chalk, or
  a colour of your own, by day and by night. A tab stands as tall as its memory. Settings > Appearance > Look.
- **Screen readers can read Lumen.** The pages always worked. The rest was one box with no name. Now every tab, button, switch, menu
  and question tells Windows its name, its kind and how it stands. Without a screen reader nothing of it is built.
- **Lumen by keyboard.** F6 goes round the address bar, the tabs and the page. Tab goes on to the next button, the arrows walk
  inside a group, Enter presses, Shift+F10 opens the right-click menu. A ring shows where you are, in every look.
  The colour square and dragging still need a mouse.
- **Windows' contrast themes.** Turn one on and Lumen wears its colours at once: no glass, no wallpaper, nothing dimmed.
- **Small print you can read.** The grey text measured 3.1 to 1 in Signal, 3.8 in Precise, 2.9 on Glass. Now 4.5 or better, and a
  sleeping tab too. A test holds it there.
- **Pop-ups from download pages.** Some file hosts lay an ad over the button and press it with your first click. 20 of 20 such tricks
  are stopped now, 6 before. Honest links that open a window still do: 15 of 15.
- **Pages that send you away.** A page full of ads could swap itself for another site while it was still loading, with no click from
  you. 7 of 11 such tricks got through. Now none do, and honest forwards still work: 7 of 7.
- **ASCII stands in one grid.** Letters, signs and frames used to start where they liked, half a character apart. Now the whole look
  shares its columns: the narrow sidebar, the lists, the settings, the cards. It holds at every text size and sidebar width.
- **The ASCII look moves, a little.** The clock's digits turn into the next ones. A card draws its own frame. The page's name is typed. A
  closed tab crumbles. The memory bar fills. A light runs through a download while bytes come in. Settings > Motion turns it off, and
  at rest it paints nothing.
- **The hidden sidebar comes when you call it.** Settings > Sidebar can hide it until the mouse reaches the edge. Over a web page
  the mouse never could: the page lay on top of the edge. Now it does not.
- **The x under a still mouse.** Close a tab and the next one slides under the mouse with its x ready, so you can close three in a row.
- **A headless Lumen stays behind.** An agent that started one took the keyboard from you for a moment. No more.
- **Closing with a download running asks first.** A download of the page's own was lost without a word. A second close goes.
- **Local addresses open.** `app.localhost:5173` and `devbox:3000` went to the search engine, and `0.0.0.0:3000` stayed blank.
- **Nothing cut off in Spanish, Portuguese and Indonesian** on the start page, the settings list and Control.
- **More ways to let one through.** The note over a blocked pop-up has Open once and Until I close. The card by the address has a switch for pop-ups and one for redirects.
- **WebView2 keeps less.** It no longer asks Microsoft which features to switch on, a crash of a page is not sent anywhere, its own copy of your history goes at every start, and it stores nothing you type into forms. What it had stored goes too. Its certificate and video-protection updates still come. Visited links are no longer coloured after a restart.
- **You choose what WebView2 gets.** Five switches in Settings > Privacy > Advanced: its history, form filling, SmartScreen, Microsoft's remote settings, crash reports. All off.
- **A new version is said where you are.** A note over the page, not only on the start page. Its X puts it off for a day. Lumen still asks GitHub once a day.
- **It brings what was built on 0.8.7.** The list is under 0.8.7, below "After it went out".

## 0.8.7 — 2026-12-28

Three new things, two holes shut, three small fixes.

More was built on 0.8.7 after it went out. That part is last in the list. The 0.8.7 you could download does not have it: it comes
with 0.8.8.

- **Hide this.** Right-click a part of a page, Hide this. A red box shows what goes. Bigger and Smaller change it. Hide it, and
  it is gone on that site for good. The site card brings it back.
- **Nothing plays until you click.** No sound, no video, not muted either. Settings > Performance, off until you turn it on. A site
  you trust may start by itself: its card, Autoplay, Allow.
- **Never remember this site.** A switch on the site card. Its history, the words of its pages, its icon and its counts go, and none
  are written again. You stay signed in, so its cookies stay.
- **A locked tab stays locked.** Four ways round it are shut: switch the workspace and back, close the tab and bring it back,
  Duplicate, the archive. Each gave the page back without Windows Hello.
- **A private tab stays private.** "Move to" another workspace wrote its address and title to disk. A private tab does not move now.
  If you ever did that: the tab is an ordinary one in that workspace. Close it there.
- **In the hybrid layout the sidebar button can be clicked.** It lay under the address bar.
- **A note on the start page shows at the bottom,** like everywhere else. It lay under the tiles.
- **Words in the small forms keep their tails.** The g and the y were cut off.

### After it went out

- **ASCII, a fourth look.** Every frame, button, switch and bar is typed. The clock is made of characters, and its colon lights the
  digits. The mark before a tab says what it weighs, from a dot asleep to @ over 900 MB. Dark or light. Settings > Appearance >
  Look. If you want real lines for the frames, there is a switch.
- **A password manager.** Sign in somewhere and Lumen asks once: Save, Not now, Never. Click a login field and pick. Nothing goes
  into a page before you pick it. Ctrl+Shift+P shows them all, with Windows Hello in front. One file on this PC, sealed by Windows.
  No account, no server.
- **Tab folders.** Right-click a tab, Put in a new folder. Drag tabs in and out. A click on the folder shuts it.
- **A backup in one file.** Settings, bookmarks, tabs, speed dial. No passwords, no history, no cookies.
- **Sync between your PCs.** Through a folder they all see. No server, no account, and what lies in the folder is encrypted.
  Passwords only if you switch them on.
- **A picture of the page.** Ctrl+Shift+S: what you see, a part, or all of it from top to bottom.
- **Hand the page to an agent.** Ctrl+Shift+H, say what should happen, press Enter. A private or a locked tab never goes.
- **What an agent brought back stays.** Its last words and the pages it read stay on the Drive page, as links.
- **Downloads are checked.** The page shows a SHA-256 or SHA-512: Lumen compares it and says so. A wrong one is red and asks before
  it opens.
- **Embeds wait for a click.** A video, a post or a map from another site shows a button instead of loading. Settings >
  Performance, off until you turn it on.
- **A heavy tab starts fresh.** Over 500 MB the tab shows its figure. Click it: the page loads again and you are at the same place.
- **Any size.** All of Lumen at 90 to 150 %. Settings > Appearance.
- **Split view can be found.** It was there: Ctrl+\, or right-click a tab. Now it is in the command palette too, and it no longer
  takes the start page for the other half.
- **A program you download says done.** An .exe or .msi could stand at 100 % for good: under 1 MB, in a private tab, or with aria2
  off. The file was whole all along.
- **A changed setting is not lost.** When a virus scanner or a backup held the file for a moment, the change was gone without a word.
- **Your font is in every text box.** The tab search, the palette and the message box had their own.
- **A small window puts a control under its words,** not over them.

## 0.8.6 — 2026-12-28

0.8.6 did not go out by itself. It came with 0.8.7.

Three new things, then the three fixes 0.8.5 promised, and what turned up behind them.

- **Keep watching when you leave the tab.** A video that plays with sound moves to a small window on top. Go back to its tab
  and it goes home. Its "back to tab" button brings the tab up, its X stops the video. A clip in a loop, a tiny one or a muted
  one stays where it is. Off until you turn it on: Settings > Performance.
- **Say where files go.** Settings > Performance > Download folder. If that folder is gone, a drive you pulled out, files go
  to Downloads. Or be asked for each file: a folder, a name, Save. Esc saves nothing. A file that is already there is never
  written over.
- **A login you do for an agent ends by itself.** You sign in, Lumen sees that the password box is gone and the tab is back
  where it started, and the agent goes on. No Done to press. Only a login: a payment, a message or a deletion still waits for you.
- **The small-window button on a tab works every time.** A page only allows it right after a click in the page, so five
  seconds later the button did nothing. Press it again and the video goes home.
- **A big file you save with "Save link as" goes to the folder you named.** It went to Downloads.
- **A page with no colours of its own can be read in the dark theme.** Black words on a nearly black page: that was Lumen's
  colour showing through. Now white comes under such a page, as its author expects, once it is there to see. Nothing flashes
  while a page loads. A page that asks for dark still gets dark.
- **A link inside a frame opens.** An embedded post, the title on a video player, a comment box, a mail in webmail: Lumen
  heard your clicks on the page, but not in the frames in it, so it took the new tab for an ad. Now each frame is heard for
  itself. An ad in a frame stays shut. In a mail it works at once, also right after another click.
- **A frame can send the page on, if you clicked a link in it.** That was stopped too.
- **Middle click and Ctrl+click open the tab behind.** You stay where you are. Several in a row stand in the order you clicked
  them. With Shift the new tab comes to the front.
- **No means no.** When an ad in a frame tried to take the whole page away, Lumen stopped it, but the ad's site had already
  got the question. Now nothing leaves.
- **An agent does not jump in front of you.** It clicked a link, a new tab opened, and that tab took your screen. Now it stays
  with the agent's other tabs.
- **Block means block.** Allow or Block for the camera and the rest, on a site's card or in Site settings, was forgotten at once, and the
  site could go on asking. Now the answer stays.
- **The narrow sidebar has a Reload button.** Every other layout had one. While a page loads it is a Stop button, like there.

## 0.8.5 — 2026-12-27

Downloads you can trust. Your passwords come with you, Lumen speaks four languages, and it tells you when there is a new Lumen.

- **A download no longer says the connection was cut.** You clicked a file, and Lumen put its error page over
  the site. The file came anyway, but who would know. Now the page stays where it is.
- **Two engines, one download.** aria2 is still first, with up to 16 connections. But the page's own download now
  waits until aria2 has the first bytes of the same file. If aria2 cannot get it (a one-time link, a form, a login,
  an antivirus that ate aria2), the page's own goes on from where it was. One folder, one list, one row.
- **It shows at once.** The row is there when you click, not when aria2 is ready. On a new PC aria2 had to
  be fetched first, and for up to 20 seconds nothing moved.
- **Cancel means gone.** The half file goes too. (A torrent's folder stays: you may keep other things in it.) A download goes on when you close its tab. If aria2 is stopped from
  outside, Lumen starts it again and picks the file up.
- **Windows checks what aria2 brings.** Files from aria2 did not carry the "from the internet" mark, so Windows
  never warned about a program it does not know. Now they do, like in any browser.
- **A slow line no longer ends a download.** aria2 was told to give up under 10 KB/s for each connection. On weak Wi-Fi,
  with many connections, that is every one of them, and the download died after 11 seconds. Now it goes on.
- **A private download stays private.** aria2 keeps a list of what it is fetching, and private files were on it, with their
  address and cookies, until they were done. Now a private tab downloads by itself, without aria2. Only a torrent
  you open from a private tab still goes through aria2, and is off its list when Lumen closes.
- **A button that answers nothing no longer brings up an error page.** Some sites do that for "log out" or "save".
- **A download from last time is in the list.** Close Lumen half way, open it, and aria2 went on without a word: no row, no
  Pause, no Cancel. Now the row is back.
- **Close Lumen and open it again at once: it opens.** With aria2 running, Lumen needs a few seconds to leave. A start in
  those seconds did nothing, and the link you clicked was lost. Now it waits its turn.
- **A failed download says why:** the disk is full, the connection was lost, the site refused it.

- **Bring your passwords.** Settings > Passwords > Import passwords takes the .csv file your old browser
  or password manager writes. Your pages close for a moment and come back. A login you already have stays
  as it was. Then Lumen offers to delete the file, because anyone who opens it can read all of it.
- **Lumen speaks Spanish, Portuguese and Indonesian.** It starts in the language Windows is in. Settings >
  General > Language changes it. Pages stay as they are. The changelog, the check-up and the reports stay
  in English. No native speaker has read the words yet. A bad one? Report it.
- **It looks for updates.** Once a day it asks GitHub one question: what is the newest version. It
  says nothing about you. GitHub sees your IP address, as any site does. A newer one shows on the
  start page and in Settings > About.
- **One click updates it.** Lumen gets the setup file, checks its SHA-256, closes, installs and opens
  again with your tabs. Private tabs close for good, and it says so first. Nothing installs until you click.
- **An agent keeps working through it.** Its bridge goes on with the old file and gets the new one next time.
- **Not from the setup file?** Then this copy cannot replace itself, and the click opens the download page.
- **You can turn it off:** Settings > About > Look for updates once a day. "Check now" works either way.
- **Lumen starts on a clean Windows.** It needed Microsoft's Visual C++ files, and a fresh PC may not
  have them: no window, only an error. Now they are inside `lumen.exe`. Nothing else to install.
- **"Sign in with Google" opens.** The pop-up blocker took the sign-in window for an ad, on every
  site, until you allowed that site. Now the windows of Google, Apple, Microsoft, GitHub, Discord,
  Facebook and a dozen more open when you click for them. Ad windows stay shut.
- **A login that opens an empty window first works too.** Many sites open the window, then tell it where to go.
  Lumen saw no address and shut it. Now the window waits out of sight until it has one. A login: you see it.
  Anything else: it is gone, and you never saw it.
- **Tracking tags do not leave at all.** A link that opens a new tab, or a link from a mail, went out once with its
  `utm_` tags before Lumen asked again without them. One time is enough: the site had them. Now the first request is
  the clean one. Same hole, same fix: the one try over plain http before https, and the one hit on a site from the danger list.
- **A form sent to an address with tags arrives.** The site got an empty request, and what you wrote was lost.
- **Middle click and Ctrl+click open a link to another site.** The pop-up blocker took the new tab for an ad, unless the
  link itself asked for one. Now the link you clicked opens, and only that one: an ad the page adds to your click stays shut.
- **A click beside a menu closes it.** The search, the command palette, the site card, the colours and the fonts too.
  Empty space, the page, or the same button again: gone. Escape still works. Words you typed in a form stay.
- **Shift+click on a link shows it again.** The page opens in a card over the one you read. For some versions the card
  could not be seen, and still took your keys. Click beside it and it goes.
- **A wallpaper costs about half.** A 4K picture was kept whole behind the start page. Now Lumen keeps
  what your screen can show: 39 MB with one, not 72, on a 1920 x 1080 screen. And each picture you
  tried stayed in memory until you closed Lumen, 32 MB a time. Now the old one goes.
- **Small things.** Every row of the command palette has an icon. "Fill from KeePass" says "KeePass" when there is no room.
  The icons in the top toolbar's address field sit in the middle. A few words were still English in the other languages.

## 0.8.2 — 2026-12-26

The Settings page. It was slow and it lied.

- **Settings is smooth.** A frame took 20 ms, now 4. It drew every row twice, once only to see how
  tall it was. You do not have to paint a thing to measure it.
- **Click About, About lights up.** The page cannot scroll any further down there, so the menu kept
  saying Keys. The row you click is the row that lights. In a search too.
- **The wheel scrolls the font list.** It moved the page behind it, and most fonts were out of reach.
- **Esc closes the font list,** not all of Settings.
- **Empty boxes say what they are for.** Search settings, Search bookmarks and Report a problem had
  a hint, and the text box lay on top of it.
- **Messages show at the bottom of the page.** "Back to the defaults" turned up in the row about
  your default browser.
- **A slider lets go when you do,** also outside the window.
- **The menu fits a small window.** About fell off the end.

## 0.8.1 — 2026-12-26

Bugs, and the time they cost.

- **The first page comes up in half a second, not two.** It waited for the ad blocker, and the ad
  blocker went to the network before it read what was already on the disk. The wait ran out, so that
  page also had no blocking. Disk first now, network after.
- **The window comes up before the page.** Click a link in another app with Lumen closed: you see
  Lumen in a fifth of a second, not after two and a half.
- **The malware list moves again.** It grew from 2.5 to 34 MB and Lumen refused anything over 4, so
  it stood still since October without a word. It holds 330,000 bad links now and costs no memory:
  they stay on the disk.
- **You can pick a look after installing.** The search box lay over the cards and took the clicks.
- **Copy says Copied.** Settings > AI agent, on the button. If another app holds the clipboard it
  says that instead.
- **No white line under a full window** when your taskbar hides itself.
- **The page fills its space** after the sidebar slides. It stopped ten pixels short.
- **Agents start in one second, not four,** when Lumen is closed. Opening a page and following a
  link are about 14% quicker, and the tool list is 14% shorter.
- **Agents see late pages.** `browser_navigate`, back, forward and reload came back before a page
  that loads its words late had any. They wait for them now, like `browser_open`.
- **`index=` and `limit=` work** in `lumen-agent` on the command line.

## 0.8.0 — 2026-12-23

- **Pick up where you stopped.** Pause a long video, close the tab, close Lumen: it opens again where
  you were, three seconds back so you catch the thread. The last three wait on the start page with how far you got. Over five minutes
  only, so songs and clips start over. Kept on this PC, never for a private tab, cleared with your
  history. Settings > Performance turns it off.
- **A paused video survives a sleeping tab.** Lumen unloads tabs you leave. A video in one now comes
  back to where it was, however short it is.
- **An agent does not lose Lumen any more.** Close Lumen and the agent's next call starts it again.
  Before, every call failed until the agent itself was restarted. A call that was cut off is never
  sent twice; the agent is told it may have happened.
- **An agent that only looks does not start Lumen.** Some clients ask for prompts and resources as
  they connect, and each time a hidden Lumen ran ten minutes for nothing.
- **`browser_status` shows an agent its own things only.** It used to list every open tab, private
  ones too, and every download, by title and address. Now it follows the same rule as the other
  tools: the agent's own tabs, a tab you lent it, and what it downloaded itself.
- **Quitting does not crash.** After you had watched an agent work, Lumen could crash as it closed.
  Your session was already saved by then, but Windows wrote it down as a crash.
- **"Blocked today" counts.** The number on the start page was always 0 unless the dashboard was
  open.
- **Agents hear what went wrong.** A ref that is gone answers in 0.3 s, not 5. A failed load says
  why, a misspelt tool gets the right name.
- **A private tab that closes itself.** Ctrl+Shift+E. It counts its minutes down in the tab list
  and goes when they are up, 15 unless you pick another time in Settings > Privacy. A page it
  opens goes with it. Right-click it to keep it, or to put a clock on a plain private tab.
- **Encrypted DNS.** Settings > Privacy: Cloudflare, Quad9, Google, AdGuard, OpenDNS or your own
  server. Pages only; downloads still ask Windows. If the server is down no page opens, and the
  error page says so.
- **The video buffer is yours to set.** Settings > Performance: how much of a playing video a page
  may keep. On a 16 Mbit/s test clip, all of Lumen: 308 MB as Chromium ships it, 259 at 100,
  199 at 60, 178 at 30.

## 0.7.0 — 2026-11-18

Built from two weeks of the usage journal: what Lumen did on this PC while it was used.

- **Nothing polls while you are away.** An idle window used to wake 72 times a minute, a check
  every second for your return and the memory number every five. Now it sleeps until 15 s after
  your last key or mouse move, and Windows tells it when you are back.
- **Music behind your work gets light.** The page on screen was trimmed only when there was no
  input anywhere for 15 s, so a YouTube Music tab behind the app you typed in stayed at 600 MB
  and more. Now it is also trimmed when another window has been in front for 15 s, and gets it
  all back when Lumen comes to the front.
- **Save audio.** Right-click a tab: "Save audio" saves the sound as m4a, as YouTube sent it,
  with the title and artist written in.
- **Saving from YouTube Music works.** It failed with "The playlist does not exist" when the
  address named a playlist, a mix or an album. Lumen now asks the player which song it is
  playing. yt-dlp is 2026.10.26.
- **Short of memory, Lumen does something.** When Windows says memory is low and no plain tab can
  be unloaded, a hidden pin goes (it keeps its pin), or every hidden page is trimmed at once.
- **A Windows shutdown is a clean exit.** The session is saved and the journal says so.
- **A crash says where.** A native crash writes the exception and the modules on the stack to
  the crash log, so the next one can be traced. Nothing is sent anywhere.
- **A frozen window leaves a note.** Stuck for 20 s, Lumen writes one line in the crash log and
  the journal saying what kind of work it was in. After an unclean exit the journal says whether
  Windows itself started again since.
- **The journal says more**: how many tabs are playing, whether you are away, and the heaviest
  site with its size. Private and agent tabs are never named.
- **The start page clock** repaints once a minute, on the minute, not every 10 s.

## 0.6.7.8 — 2026-10-25

- **A check-up.** `lumen.exe --doctor` checks the install: WebView2, the data folder, the
  filter lists, aria2, yt-dlp and FFmpeg, the disk, the agent door and the bridge. Each line
  says ok, a warning, or what to fix. The same check is in Settings > About, and an agent can
  ask for it with `browser_doctor`.
- **Things move a little.** Cards fade in and out, the report's bars grow, download bars
  glide. Short, and nothing moves when nothing changed.
- **The usage journal has a switch.** Settings > Privacy, "Keep a usage journal".
- **Share your numbers.** Settings > About builds a report from the journal with every address
  and site scrubbed out, shows all of it, and sends only when you press Send.
- **The credit can be hidden.** Settings > About.
- **The report has an icon for every row.**
- **A back button.** The pages Settings opens (site settings, what's new, the check-up, the
  problem report) have one at the top left, and Esc goes back to Settings too.

## 0.6.7.7 — 2026-10-25

- **The privacy report, redrawn.** The total blocked, one bar of what it
  was with each number under its name, then everything else Lumen did, one row each. Signal,
  Glass and Precise each draw it their own way. Every number is counted, none estimated: "data
  saved" and "time saved" are gone, here and on the dashboard.
- **Lock a tab with Windows Hello.** Right-click a tab, "Lock this tab": its page hides behind a
  lock until your face, finger or PIN opens it, and locks again when you leave. Its row says
  only "Locked tab". It stays locked after a restart.
- **Lock Lumen itself.** Settings > Privacy: Lumen opens behind a lock until Windows Hello says
  it is you.
- **Secret downloads.** "Hide in secret" on a finished download moves it out of your Downloads
  folder into a hidden one that opens with Windows Hello. Hidden, not encrypted.
- **A page cannot send you to another site on its own.** "Redirect blocked" with Go anyway and
  Allow on this site, like the pop-up blocker. The report counts them.
- **New tabs can open private.** Settings > Privacy, "Open new tabs as private".

## 0.6.7.6.1 — 2026-10-25

- **Tabs stop freezing too soon.** Battery saver used to cut the freeze to 1 minute and the
  unload to 10 on battery, whatever you had set. It only reduces motion now; your times are
  your times.
- **"Never" for both.** Settings > Performance: freeze and unload hidden tabs after a time from
  1 minute to 8 hours, or Never. With unloading on Never, heavy tabs stay too. Running out of
  memory still unloads one.

## 0.6.7.6 — 2026-10-25

- **Back on the 0.6.7 line.** 0.6.8 and 0.6.8.1 were numbered wrong; they are 0.6.7.5 and
  0.6.7.5.1 below. From here a batch of features bumps the fourth number, a fix adds a fifth.
- **A tab says what it costs.** Hover a tab and its memory sits beside the close button. A tab
  at 500 MB or more shows it all the time, in a muted red.
- **Heavy hidden tabs leave sooner.** A tab you are not looking at that holds more than 500 MB
  unloads after 5 minutes instead of your normal unload time. Never one playing sound, in a
  call, or pinned.
- **The download helper starts when you download.** aria2 used to run from the moment Lumen
  started, about 3 MB doing nothing. Now the first download, magnet or torrent starts it.
  Unfinished downloads and torrents to seed still start it with Lumen.
- **The start page is "Start"**, with a house, so it no longer looks like a second "New tab".
- **No red streak over the window buttons.** It was the first workspace's colour line; it now
  shows only when you have two or more workspaces.
- **The site menu counts what was blocked**: "23 blocked on this page".

## 0.6.7.5.1 — 2026-10-25

- Shipped by mistake as 0.6.8.1.

- **An agent can read the network of a tab you lend it.** Right-click a tab, "Let agents use
  this tab", and from that moment the agent sees the page's requests and what the server
  answered. Take the tab back and the record is gone. The page's own console lines stay
  private: catching them uses a switch a site can detect.
- **A tab nobody recorded says so.** It used to answer "no requests recorded", as if the
  page had been quiet.

## 0.6.7.5 — 2026-10-20

- Shipped by mistake as 0.6.8.

- **Pop-ups a page pushes on you stop.** A site that opens an ad window on your first click
  anywhere gets nothing; a link you click still opens its window. A note says "Pop-up blocked"
  with **Allow on <site>**. Settings > Privacy has the switch and the list of sites you allow.
- **A magnet you click starts at once.** One a page starts on its own still waits for you. The
  row has the torrent's name from the start and says "Finding peers for torrent info" instead
  of "0 B of 0 B". aria2 now shuts down properly, so it remembers the swarm: the next start
  finds peers in seconds instead of minutes.
- **The horizontal layout works.** The workspace chip no longer sits on the last tab, tabs get
  the room they have, and no half tab hangs off the end.
- **Memory in the compact sidebar.** Above downloads and settings. Past 1 GB it warms to red;
  past 2 GB it breathes.
- **Hide the sidebar until the mouse reaches the edge.** Settings > Sidebar. The page keeps its
  width; the sidebar slides in over it.
- **Essentials.** Right-click a tab, "Add to Essentials": an icon above the tabs, the same in
  every workspace.
- **A pin remembers its page.** Wander off and one click takes it back home.
- **A colour for each workspace.** Right-click a workspace, "Colour".
- **Tabs you have not opened for a while can close themselves into an archive**, under History.
  Off at first: turn it on in Settings > Performance (12 hours, 1 day, 1 week). Ten heavy sites
  went from 709 MB to 237 MB. Pins, Essentials, playing tabs, private tabs and agent tabs are
  never archived. A half-filled form is not noticed yet, so what you typed there goes with it.

## 0.6.7.4 — 2026-10-19

- **You see an agent at work in a tab you lent it.** "Let agents use this tab" used to hand the
  tab over blind: the agent clicked and typed and nothing showed. Now its cursor glides to each
  click and key, with its name, and the pill at the bottom says what it did last, as on an
  agent's own tab. No shield: it is your tab and your mouse stays yours. The pill's **Stop**
  takes the tab back from every agent. Eight seconds after the agent's last click or key, the
  cursor and the pill go.

## 0.6.7.3 — 2026-10-19

Control and the dashboard tell the truth, and keep up.

- **The total is the whole tree.** Memory, CPU and the process count now add up every process
  under Lumen, as Task Manager and `tools/vs_brave.py` do. WebView2's own list, which they used
  before, leaves out the crash reporter, the download helper and the browsers of strictly
  isolated agents. Checked against an outside measurement of the same moment: 269 MB to 269.
  The sidebar readout walks the same tree.
- **The tab you came from is not shrunk by looking.** Opening any page over the tabs gave the
  tab under it a low memory target at once, so Control showed a page in use at a tenth of its
  cost (GitHub: 12 MB, really 125). Under Control and the dashboard it now keeps its full target.
- **Agents' tabs in a browser of their own** are counted against their tabs, not lost.
- **Network counts every byte.** Chromium reports most chunks of a download as 0 bytes and the
  real size at the end; Control added the chunks only, about half the truth (Wikipedia: 417 KB
  of 876). It now adds what the chunks missed when a request finishes, and websocket frames.
  The rate is over the last five seconds: a video fetches in bursts and a one-second rate sat
  at nothing between them.
- **The dashboard is live.** Its tiles waited for some other repaint and showed old numbers.
- **CPU shows a dash, not 0%, until it has two readings**, and the second comes 0.4 s after the
  page opens instead of a full second.
- Opening Control no longer resets the agent kit's Network settings on an agent's tab, and
  closing it no longer turns the agent's Network domain off.

## 0.6.7.2 — 2026-10-19

Measured against Brave, on the same machine and the same pages, and made to win.

- **The page you are watching gives memory back.** Fifteen seconds after your last click or key,
  the page on screen is told to keep only what it needs (WebView2's low memory target); the next
  click or key gives it everything back within a second. Pages still load at full memory, video
  plays at full frame rate, and scrolling a trimmed page did not drop a frame in testing. Settings >
  Performance turns it off.
- **YouTube on hardware without AV1 decoding gets VP9.** This GPU decodes VP9 but not AV1, so AV1
  was decoded on the CPU, in the page's own memory. Lumen now tells YouTube AV1 is not on offer
  when the engine says it would not be efficient: about 50 MB less and half the CPU on a video.
- Against Brave (tools/vs_brave.py, fresh profiles, the whole process tree, private working set):
  nothing open 36 MB to Brave's 151; one Wikipedia article 49 to 192; one YouTube video 327 to
  600; ten sites 331 to 1169, and 124 to 1111 after six and a half minutes. Those are with you
  away from the keyboard for 15 s. While you scroll and click, a single heavy page costs about
  what it costs in Brave (YouTube 653 to 553, Wikipedia 218 to 193); the start page and many
  tabs still win (37 to 156, 706 to 1069, and 311 to 1057 after six and a half minutes).

## 0.6.7.1 — 2026-10-19

The first side-by-side test against Brave, on the same YouTube video, found Lumen using four
times the CPU. The cause was Lumen's own: one of its memory savings cost the graphics card's
video decoding.

- **Video decodes on the graphics card again.** "Graphics in the browser process" saved about
  55 MB, and it also sent every video to the CPU: on a 30-second YouTube test, 8.3% CPU and 93
  dropped frames with it, 4.3% and 11 without. It is off now, for everyone who had the old
  default, and its row in Settings says what it costs.
- **Menus and cards stay above a playing video.** A video repaints all the time and painted
  over the chrome's floating cards: the tab menu in the compact sidebar was cut off at the
  page's edge. Every page window clips its neighbours now.
- The close, sound and picture-in-picture buttons on the active tab no longer turn into a dark
  block under the pointer.
- Versions now have four numbers, 0.6.7.1 and on, while 0.6.7 is the one being shared.

## 0.6.7 — 2026-10-19

The one to hand to other people. Every piece of the interface is Lumen's own now, it installs
like a program, and it tells you when it cannot run.

- **All of it drawn by Lumen.** The colour picker, every form (add a tile, edit a bookmark, name
  a folder, save a look), every yes-or-no question, every right-click menu and every file picker
  are Lumen's own cards, in Lumen's look, light or dark. No grey Windows boxes left. A web page's
  right-click menu is Lumen's too, with WebView2's own items in it and two more: open the link in
  a private tab, search for what you selected.
- **Pages ask in Lumen's cards.** A page's alert, confirm, prompt and "leave this site?" come up
  over that page, naming the site. A page that keeps asking gets "Stop this page asking". A site
  that wants a user name and password gets a sign-in card. A page that cannot load gets Lumen's
  own error page that says why in plain words, with Try again. Where a link goes shows in a small
  pill at the foot of the page.
- **The address bar finishes the name.** Type `yout` and it fills in `youtube.com`, the site you
  go to most; Enter goes there. Backspace takes it away. The start page's box does the same.
- **Calls stay up.** A tab in a call (a live microphone, camera or screen share, or a call link
  that is up) is never put to sleep, talking or not. Discord froze when nobody spoke; it does not
  now. The tab shows a microphone.
- **Ads on YouTube's first page.** A YouTube tab that loaded the moment Lumen started (a restored
  tab, a link that opened Lumen) got its ads. The first page now waits for the blocker, at most
  1.5 s, about 0.1 s.
- **Less memory when it counts.** Hidden tabs get a low memory target the moment they hide. When
  Windows runs short of memory, the hidden tab you looked at longest ago is unloaded first, never
  one with sound, a call, a pin or a working agent. On battery, battery saver puts hidden tabs to
  sleep sooner and calms the motion; a leaf in the footer says so.
- **New:** a command palette on Ctrl+K; turning blocking off for one site from the lock; picture
  in picture, a now-playing card in the footer, and the media keys; userscripts (`*.user.js`);
  for agents, snapshots that send only what changed and `browser_extract`.
- **Shipping.** An installer (`lumen-0.6.7-setup.exe`, for your user, no admin; it fetches
  WebView2 if the PC has none) and a zip with a README. Without WebView2, Lumen says so in a
  window of its own and opens Microsoft's download page.

## 0.6.6 — 2026-10-18

The real YouTube fix.

- Hover previews would not play and videos froze on load: Lumen was refusing every request to
  google.com, including the script YouTube runs before it will hand over a video. The phishing
  list names single bad links on big sites (one Google Doc, one bit.ly link, `google.com/amp/...`),
  and Lumen read each such line as "this whole host is dangerous", then counted every subdomain
  under it too. That took down all of google.com, docs.google.com, accounts.google.com,
  sites.google.com, bit.ly, t.co and dropbox.com, ad blocking on or off. Now a host rule
  (`||evil.example^`) still blocks the host and what is under it, and a link rule blocks that
  link only (with or without its query), as URL hashes. It came in with the malware lists on
  18 October, the same day as the redraw.
- 0.6.5's list refresh stays (lists keep as long as they say), but it was not the cause.

## 0.6.5 — 2026-10-18

- YouTube videos failed with "An error occurred" and "Something went wrong" because the ad
  lists had gone stale. uBlock's quick-fixes list follows YouTube's player changes and says it
  keeps for 8 hours; Lumen refreshed every list every four days, and only when it started. Now
  each list keeps as long as its own `Expires:` line says (between 6 hours and 4 days), only the
  stale ones are fetched again, and a Lumen left running looks once an hour and rebuilds the
  matcher behind the one in use.

## 0.6.4 — 2026-10-18

Reports reach zemo.

- Report a problem has a box for what happened and a **Send to zemo** button. Send posts
  exactly the text on the page, with your words in it, to zemo's inbox (through Formspree).
  Nothing goes without the press; a report goes once; when it cannot go, the page says why and
  Copy still works.
- After a run that never closed properly (a crash, a kill, a power cut), the start page says so
  once and offers a report. Its x puts it away.
- The report's journal times are local time.

## 0.6.3 — 2026-10-18

For daily use.

- Every frame of the window drew in under a millisecond and then waited 16 to 40 ms for the
  screen's next refresh before Lumen could do anything else: pages, agent calls and your clicks
  queued behind it. It no longer waits (Windows composes the window, so nothing tears). A frame
  now costs about 1.5 ms all told.
- Settings > About: the version with **What's new**, **Report a problem**, and who made Lumen.
- What's new: the changelog is built into Lumen and shown as a page, a card per version. After
  an update the start page says so once, and opens it.
- Report a problem: a plain-text report you read in full first: version, Windows, WebView2,
  your look and layout, uptime, and the journal's recent starts, exits, crashes, errors and
  stalls. No addresses, no page titles, nothing typed into pages. Copy it, save it to
  Downloads, or open the page to send it to.
- Made by zemo, in Settings, linked to [the portfolio](https://portfolio.mremoji47.workers.dev/).
- The journal reports the first frame of a run as `ui_first`, on its own: it builds the GPU
  target and the fonts and was always "slow", which hid the real stalls in `ui_slow`.
- An MCP client talking to the door straight over HTTP was told "lumen-agent is older than
  Lumen: reconnect" at the top of every reply. Only lumen-agent says which build it is; a
  client that says nothing is not lumen-agent and is now told nothing.
- The live agent checklist passes all nine points. It had failed on that line since it was
  written, and a failed run left its Lumen running; it now stops it whatever happens.
- While a card floats over a page, a tab opened meanwhile no longer covers it.
- The start page's Ctrl L chip in Glass no longer wraps its L away.

## 0.6.2 — 2026-10-18

- Closing the start page no longer wakes a pinned tab. Pins restored at launch were never
  visited, so "the tab you were on before" had nothing to say, and the old fallback took the
  neighbour in the row: a pin, which then loaded. Now: the tab you were on before, else the
  nearest plain tab, else a pin that already has its page, else a fresh start page. A pin
  without its page is never where you land.
- Lumen's memory shows before any page has opened. It was measured through WebView2, which
  does not exist until the first page does, so a start page alone showed nothing.
- Every layout gets every card. Horizontal had no tab search, no message card, no "needs
  you" card, no site prompt and no address suggestions: they hung off a sidebar it does not
  have. Hybrid had no address suggestions. A compact sidebar squeezed the cards to its icon
  column; they now keep a readable width and grow over the page. The page is a window above
  the chrome, so while a card reaches over it the chrome rises above the page, cut down to
  its own strips and the cards, and sinks back when they close.
- The horizontal tab strip draws like the sidebar: pins as small cards, the current tab as
  the ink pill, quiet letter tiles.
- Drive scrolls under its task card instead of not at all; a step's time lands on its own
  step when an agent has several calls in the air; the settings search box hides under the
  font list.

## 0.6.1 — 2026-10-18

The rest of the redraw.

- Drive, as drawn: the task in a card with Run, Stop and "Pause and take over" by the title,
  the steps numbered in plain words ("going to amazon.com", "typing ...") with how long each
  took, the one going now marked NOW, and what the agent says in a card beside them.
- Settings has a search box. Sections keep only what matches; the menu dims the rest.
- Bookmarks and Site settings: cards, site icons, spaced labels, and Allow / Block / Ask as one
  segmented control.
- The floating cards (tab search, the site card under the lock, address suggestions, "needs
  you", a site asking for the camera, the message card) are one kind of card: soft shadow, pill
  fields and buttons, ink for the main button. Opaque in Glass, so nothing shows through.
- Start page tiles show the site's real icon. A site with none is asked for its own icon once
  per run, straight from the site; no icon service sees the address.
- Gone: Title weight, Tile size and Display font did nothing since 0.6.0; the looks own them.
  Clock face now does what it says: the look's clock, or the interface font at its size.

## 0.6.0 — 2026-10-18

Lumen, redrawn, to docs/design/lumen-ui.html.

- Three looks, each a whole set of colours, type, corners and motion: **Signal** (the default:
  warm paper and ink, monospace labels, one red signal; light and dark), **Glass** (a frosted
  sidebar over a colour wallpaper, the page a floating card) and **Precise** (near-black,
  hairlines, square-ish corners, one violet accent). Settings > Appearance picks one.
- First run: "Pick a look", Signal chosen. Anyone who already had Lumen never sees it.
- One accent, one meaning: something live (a working agent, a running Drive, the download
  badge, the clock's colon). Buttons, chosen options and the active tab are ink.
- One sans for everything; titles bold; labels, figures and addresses in monospace. The display
  serif is gone from the chrome.
- Sidebar: a pill address field, pinned tabs as cards, a TABS label with +, the active tab as a
  solid pill that slides, AI and PRIVATE as quiet tags, agent rows with Message and Stop, the
  footer's buttons on the left and the memory on the right.
- Start page: a big monospace clock, "blocked today" and Lumen's own memory as cards, an ink
  search bar, site cards with icon, name and address.
- Settings: an icon menu, every section a card. History, Downloads, Dashboard (one row per agent),
  Control and the Privacy report: cards, spaced labels, ink bars.
- Closing a tab goes back to the tab you were on before it, not to a pinned tab.
- Site icons are kept on disk by site, so tiles and History show them.

## 0.5.1 — 2026-10-18

- The message box is a card in Lumen's own look, over the sidebar: who it is for, the text,
  Steer now / Queue / New task as one segmented control (Tab switches), and Send (Enter). It
  replaces a stock Windows dialog that looked twenty years old. The watch pill's **Message** opens
  it too.
- The agent's cursor and the pill are drawn with Direct2D in windows with real transparency:
  smooth edges, a soft shadow, a ring that grows and fades on a click, text in Segoe UI Variable.
  They were GDI with a colour key: jagged edges and Windows XP buttons.
- The pill says what the agent is doing in words: `typing "Ada Lovelace"`, `clicking e13`,
  `going to httpbin.org`.

## 0.5.0 — 2026-10-18

- Watching: click an agent's tab and a shield goes over its page, so a stray click or scroll
  cannot knock the agent off. The agent's cursor is drawn over it in the agent's colour, with its
  name: it glides to every point the agent clicks, hovers or types at, and rings on a click. A
  pill at the bottom says the agent's last step and has **Take over**: the shield goes, the page
  is yours, the agent may only ask for it back, and **Give back** returns it.
- Talking to an agent: the send button on an agent's row in the sidebar opens a message.
  **Steer now** puts `[The person says, now: "..."]` at the top of that agent's next reply;
  **Queue** says it is for after the current task; **New task** starts a Drive run. A queued
  message to a Drive run starts the next run when this one ends. The row says what became of the
  message: waiting for its next call, delivered with which call, or dropped because the agent
  left. The MCP instructions tell every agent what those lines are.

## 0.4.2 — 2026-10-18

From a test drive on real pages (httpbin, Wikipedia):

- `browser_fill` sets time, date, colour and range inputs; typed keys never reached them.
- `browser_table` reads tables with header rows that span: each column gets one name
  (`Urban area / Population`), cells that span rows fill each row, footnote marks are dropped.
- A batch's step line says which tab an open made: `1 ok browser_open 812 ms: tab 3`.
- A snapshot cut at its line cap says so and points at `browser_snapshot`.

## 0.4.1 — 2026-10-18

- The version shows where people look: the Dashboard's header says `Lumen 0.4.1 (commit date)`,
  and Settings puts the number on a line of its own under its title, the commit and date under
  that. Before, it was one faint line that a long build stamp clipped.

## 0.4.0 — 2026-10-18

- Agents: every call is faster. The sidebar was redrawn on every agent call, about 35 ms each, and
  a tool makes several; now only a call that changes what the sidebar shows redraws it. A round
  trip to the window went from 35 ms to under 2 ms. Waiting for a page waits on WebView2's own
  start and finish of the navigation, not on fixed sleeps. On the agent bench, filling a form went
  from 5.7 s to 1.7 s and a ten-step workflow from 8.8 s to 2.6 s.
- Agents: `browser_batch` (up to 20 calls in one), `browser_fill` (a whole form, read back),
  `browser_table` and `browser_links`. Clicks and other actions answer with the controls in view.
- Scripts: Luau. The person puts `.luau` files in the scripts folder; agents list and run them with
  `browser_scripts` and `browser_script_run`. Each call a script makes is checked as if the agent
  made it. Sandboxed, 60 s, 32 MB, 200 calls. The ten-step workflow as a script: one call, 580
  bytes back, against twelve calls and 4 KB.
- The agent stage window is made with the first agent tab, not at start.
- `tests/agent_bench.rs`: fixed tasks on local pages, measured in calls, bytes and time.

## 0.3.0 — 2026-10-18

- Agents: the stage. Every agent tab's view lives in a second, off-screen tool window where
  Chromium keeps it visible, so clicks and keys land and no agent action can bring anything to
  the front: `browser_open` always opens in the background, and `browser_show` no longer
  activates anything. An agent tab idle for 30 s stops painting and wakes on the next call.
- Agents: the person can watch any agent tab. Click it in the sidebar: the same view moves into
  the window live (no reload) while the agent keeps working; leave it and the view goes back to
  the stage.
- Agents: `open` and `navigate` say a failed page's status on the first line (`HTTP 429 Too Many
  Requests`), and return only the controls in view, not the whole page.
- Agents: a click says what it changed — the page went somewhere, a new tab opened, the target is
  now checked, or how many changes the page made — or that nothing on the page changed.
- Agents: page text is fenced and marked as the page's own writing; a page cannot pose as the
  person. The bridge and Lumen compare build stamps, and a stale bridge is told to reconnect.
- Agents: a smoke suite drives a real headless Lumen against local pages (open, type, click,
  select, submit, the stage, watching), and `tools/release.ps1` runs it before every release
  build.

## 0.2.1 — 2026-10-18

- Memory: idle back from 24.6 MB to 18.5 MB. The ad blocker's matcher had been built in debug
  mode for the privacy report; a 380 KB tracker host table answers "ad or tracker" instead.
  Old matcher files (about 31 MB on disk) are deleted.
- Privacy report: three sections (blocked, saved, privacy stats) with trends against the period
  before. Pop-ups without a click are blocked, and so are hosts that `$popup` rules name.
  Malware and phishing sites (URLhaus and phishing lists, weekly, checked by SHA-256) get a
  warning page with Back and Continue. WebRTC no longer shows local IP addresses, and leaks,
  wrong KeePass passwords and https upgrades are counted. Those lists cost 0.5 MB: their 81,000
  hosts are kept as hashes.

## 0.2.0 — 2026-10-18

- Agents: per-agent profiles, frames, response bodies, saved state, record and replay, the Drive
  panel (type a task, an agent CLI runs it in Lumen).
- Agents: every click, type, hover and select works again. A missing brace in the element
  resolver had broken all of them. A test now checks those scripts parse.
- Look: customize everything (colours, fonts, shape, motion, clock), and vertical, horizontal and
  hybrid layouts.
- Sidebar: agent tabs grouped per agent, with a colour dot and a Stop for each agent.
- Footer: dashboard, Drive, downloads, settings. Bookmarks and the privacy report moved to the
  dashboard. The memory readout measures its room and shows whole or not at all.
- Versions: this file, and a build stamp in every exe.

## 0.1.0

Everything before numbering started.
