# security

lumen's own code has never been audited. if you find a hole, tell me before you tell everyone.

## report it

**don't open an issue. issues are public.**

use the private form: [report a vulnerability](https://github.com/MrEmoji27/lumen/security/advisories/new). only you and i can read it.

put in:

- the version of lumen (settings > about) and of windows
- what someone could do with it
- the steps, or a small page that shows it

leave out passwords, cookies and anything else that is yours.

this is one person, so there's no promised deadline and no bounty. i read every report, i'll tell you what i find, and your name goes in the release notes if you want it there. please keep it quiet until the fix is out.

## which versions

the newest [release](https://github.com/MrEmoji27/lumen/releases/latest). fixes go in the next one, not into old ones.

## what counts

- a web page that gets at lumen itself, your files, or another profile
- a web page that gets to talk to the agent server on 127.0.0.1. it wants a token and checks who is asking.
- an agent that gets past a rule: your tabs when you didn't lend them, another agent's tabs, files outside the one folder it may read
- a private tab that leaves something on disk
- a download or an update that runs although its sha-256 is wrong
- a page that starts a torrent or opens another app without you saying yes

## what is known

- **the engine is microsoft's.** pages run in webview2, and windows keeps it updated. a hole in the engine goes to [microsoft](https://msrc.microsoft.com).
- **the locks are a convenience.** a locked tab and the secret downloads hide things from someone at your screen. the secret folder is hidden, not encrypted.
- **a page can talk a model into things.** that's true of every agent that reads the web, so don't point one at anything sensitive. if it gets past one of the rules above, that's a hole: report it.
- **the installer isn't signed yet.** the sha-256 of every file is in the release notes. check it.
