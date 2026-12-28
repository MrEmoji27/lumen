# accessibility

web pages in lumen work with a screen reader. lumen's own interface learned to in 0.8.8, and **0.8.8 isn't out yet**. this page says what works in which version, what doesn't, and how to help, so you know before you install.

## the short version

| | 0.8.7, the one you can download | 0.8.8, built, not out yet |
|---|---|---|
| web pages with a screen reader | **yes** | **yes** |
| lumen's interface with a screen reader | **no.** one box with no name | **yes** |
| keyboard only | **partly.** shortcuts, but no way to walk | **yes,** and you see where you are |
| windows' contrast themes | **not in the interface** | **yes** |
| contrast of small text | not measured | measured: 4.5 to 1 or better |
| less motion | **yes** | **yes** |
| bigger text | pages yes, interface no | pages and interface |

if you need a screen reader to use a browser, wait for 0.8.8. and know this: a script checked it, i checked it, but nobody who uses a screen reader every day has tried it yet. that's the biggest hole on this page.

## how it works

lumen draws every button itself, with direct2d. that's a big part of why it's small. but windows only knows about buttons it made, so somebody has to tell it: this is a tab, this is its name, this one is open.

0.8.8 does that. while it draws, it writes down what it draws, and hands windows the list through ui automation: 380 things on the settings page, each with a name, a kind and a state. only when somebody asks. without a screen reader nothing is built, and it costs nothing. with one, 0.2 mb.

## walking with the keyboard

in 0.8.8:

| | |
|---|---|
| `f6`, `shift+f6` | address bar, tabs, page, and round again |
| `tab`, `shift+tab` | the next button. a group (the tabs, one choice of five) is one stop |
| arrows | inside a group, a list, or on a slider |
| `enter`, `space` | press it |
| `shift+f10`, or the menu key | its right-click menu |
| `delete` | close the tab you stand on |
| `home`, `end`, `page up`, `page down` | far jumps |
| `esc` | shut the card, or go back to the page |

a ring shows where you are, in every look. when a question opens, the keys go to it and stay there; when it shuts, they go back to where you were.

in every version:

| | |
|---|---|
| `ctrl+k` | the command palette: type a command, a setting, an open tab, a bookmark. arrows and enter |
| `ctrl+l` | the address bar |
| `ctrl+shift+a` | search the open tabs |
| `ctrl+tab`, `ctrl+1` to `ctrl+9` | go to a tab |
| `ctrl+f` | find in the page |
| `ctrl+,` | settings |

the whole list is in settings > keys.

## what else helps

**contrast.** turn on a contrast theme in windows and 0.8.8 wears its colours, right away: no glass, no wallpaper, nothing dimmed. without one, the small grey text of three looks got darker or lighter until it measured 4.5 to 1. a test keeps it there. colours you pick yourself are yours, nobody checks those.

**motion.** settings > motion. animations can be reduced or off. "follow windows" is on: turn off animations in windows and lumen stops moving too.

**reading.** `f9` opens the reader: just the text. `f7` there reads it aloud with windows' own voices. `f8` translates the page, on your pc. dark pages work on sites that have none.

**size.** `ctrl` with `+`, `-` or the wheel zooms a page, and lumen remembers it for each site. in 0.8.8, settings > appearance makes the interface 90 to 150%.

**sound.** nothing plays until you click, if you want that: settings > performance.

## what's missing

1. somebody who uses a screen reader every day, for a week. everything above is my reading of the rules, not your day
2. the colour square and the strip under it need a mouse. the box next to them takes a hex code
3. dragging has no key: putting a tab in another place, or a bookmark in a folder. the right-click menus do some of it
4. the changelog, the check-up and the reports are in english, whatever language lumen speaks
5. names in spanish, portuguese and indonesian were not checked by somebody who speaks them

no dates. this is one person's project, and a date would be a guess.

## tell me

something in the way? open an [issue](https://github.com/MrEmoji27/lumen/issues/new/choose). say what you wanted to do, what stopped you, and what you use: which screen reader, which keyboard or switch, which windows. you don't need to know the technical name for it.

a problem inside a web page usually belongs to that site. does the same page work in another chromium browser? then it's mine.

want to build a piece? open an issue first. [CONTRIBUTING.md](CONTRIBUTING.md) has the rest.
