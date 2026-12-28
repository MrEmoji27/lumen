# accessibility

web pages in lumen work with a screen reader. lumen's own interface doesn't yet. this page says what works, what doesn't, and how to help, so you know before you install.

## the short version

| | |
|---|---|
| web pages with a screen reader | **yes.** the engine is chromium, through webview2, and windows gets the whole page: headings, links, buttons, fields |
| lumen's interface with a screen reader | **no.** the tabs, the menus, the settings and the questions are one box with no name |
| keyboard only | **partly.** there's a shortcut for the most used things, but you can't walk through the interface with tab or the arrows |
| less motion | **yes** |
| bigger text | **yes** |
| windows' contrast themes | **not in the interface** |

if you need a screen reader to use a browser, lumen isn't ready for you today. i'd rather say that here than let you find out.

## why the interface is silent

lumen draws every button itself, with direct2d. that's a big part of why it's small. but windows only knows about buttons it made, so somebody has to tell it: this is a tab, this is its name, this one is open. that's called ui automation, and lumen doesn't speak it yet.

checked on 29 december 2026, in windows' own accessibility tree: the page was there with its heading, link and button. next to it stood one pane with no name. that was lumen.

## what helps today

**keyboard.** the whole list is in settings > keys. the ones that get you furthest:

| | |
|---|---|
| `ctrl+k` | the command palette: type a command, a setting, an open tab, a bookmark. arrows and enter |
| `ctrl+l` | the address bar |
| `ctrl+shift+a` | search the open tabs |
| `ctrl+tab`, `ctrl+1` to `ctrl+9` | go to a tab |
| `ctrl+f` | find in the page |
| `ctrl+,` | settings. there's a search box, but the switches need a mouse |

**motion.** settings > motion. animations can be reduced or off. "follow windows" is on: turn off animations in windows and lumen stops moving too.

**reading.** `f9` opens the reader: just the text. `f7` there reads it aloud with windows' own voices. `f8` translates the page, on your pc. dark pages work on sites that have none.

**size.** `ctrl` with `+`, `-` or the wheel zooms a page, and lumen remembers it for each site. settings > appearance makes all of lumen bigger, 90 to 150%.

**sound.** nothing plays until you click, if you want that: settings > performance.

## what's missing

in the order i think matters most:

1. the interface tells windows what it's made of: tabs, buttons, menus, settings, questions
2. every button, menu and switch can be reached and pressed with the keyboard, and you can see where you are
3. the interface follows windows' contrast themes
4. somebody measured the contrast of every look. nobody has
5. somebody who uses a screen reader every day tried it. nobody has

no dates. this is one person's project, and a date would be a guess.

## tell me

something in the way? open an [issue](https://github.com/MrEmoji27/lumen/issues/new/choose). say what you wanted to do, what stopped you, and what you use: which screen reader, which keyboard or switch, which windows. you don't need to know the technical name for it.

a problem inside a web page usually belongs to that site. does the same page work in another chromium browser? then it's mine.

want to build a piece? number 1 is the big one, so open an issue before you start. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest.
