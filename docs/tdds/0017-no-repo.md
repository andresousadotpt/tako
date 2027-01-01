# 0017 Arms with no repo

**Status:** Accepted · 2026-12-25

## Context

An arm works in any folder, and a session can start with no folder. [RFC 0002](../rfcs/0002-no-repo.md) says why, and @andresousadotpt accepted it on 2026-12-25. This TDD plans [#205](https://github.com/andresousadotpt/tako/issues/205) (a folder with no git) and [#206](https://github.com/andresousadotpt/tako/issues/206) (no folder). Language servers with no repo are in [TDD 0012](0012-editor.md#with-no-repo).

**Screens:** [210](../../design/previews/ship-a-feature/210-arm-in-your-folder.png) and [211](../../design/previews/ship-a-feature/211-no-folder.png), and the scratch card of [209](../../design/previews/editor/209-language-server-no-repo.png). Each has a dark one next to it.

**It follows:** [ADR 0004](../adrs/0004-code-views.md) (git runs as a program), [ADR 0013](../adrs/0013-permission-modes.md#modes) (the modes), and [ADR 0014](../adrs/0014-trust-sandbox.md) (trust and the sandbox).

**What tako has today:** an arm always has a [worktree](0005-agents.md#worktrees). One turn at a time writes a worktree, through a lock per path. The Diff tab reads `git diff` from the worktree's base commit.

## Goals

- An arm edits a **plain folder** (no repo, or a repo with no commit). You see the change in the Diff tab, and take it back with **Undo**.
- tako adds nothing to a plain folder until you say so.
- Two arms never write to the same folder at the same time.
- A session with no folder answers, writes examples, and runs them.
- The save before a turn takes under 1 second in a folder with 10,000 files, except the first one. The first one runs in the background when you open the session.

## Non-goals

- **Parallel arms that write in a plain folder.** **Make it a repo** gives you that.
- **Pull requests** with no repo.
- **A history of the folder.** The copies are for the session, and go with it.
- **Undo for what a command did outside the folder,** like an installed package.
- **Git submodules or Git LFS** in the copies.

## Design

The main idea: **tako's copies are a git repo that your folder doesn't know about.** Git can keep its data in one folder and read the files from another. So the Diff tab, the story, and the watcher work as they do in a worktree. They only get another place for git's data and another base.

### Parts

| Part         | Where                                                             | Job                                                                                    |
| ------------ | ----------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| Copies       | `takod/src/copies.rs`                                             | Make the hidden store, save the folder, and list what it leaves out                    |
| Diff         | `takod/src/copies/look.rs`, `takod/src/worktrees/plain_folder.rs` | Compare the folder with the base                                                       |
| Undo         | `takod/src/copies/undo.rs`, `takod/src/folder_methods.rs`         | Put files back, and redo                                                               |
| Place        | `takod/src/arms/place.rs`                                         | Where an arm works: a worktree, or your folder. A scratch folder counts as your folder |
| Write lock   | `takod/src/arms/write_lock.rs`                                    | One arm writes in a folder, and in the folders inside it                               |
| First commit | `takod/src/first_commit.rs`                                       | The files for **Make it a repo**, `git init`, `.gitignore`, and the first commit       |
| Scratch      | `takod/src/scratch.rs`                                            | Make, save, and delete a scratch folder                                                |
| The app      | `new_session/`, `side_pane.rs`, `parts/`                          | The screens                                                                            |

**`Place` is an enum,** and only its worktree case has a branch. So no code that removes a worktree, pushes, or opens a PR can get your folder by mistake: it doesn't compile.

### Where an arm works

| The folder                                                        | Place                        | Mode at the start                      |
| ----------------------------------------------------------------- | ---------------------------- | -------------------------------------- |
| In a repo with a commit                                           | A worktree, as today         | Your default, **Accept edits**         |
| A plain folder                                                    | The folder                   | **Ask**, for the whole session         |
| `~`, `~/Documents`, `~/Desktop`, `~/Downloads`, or `/` themselves | The folder                   | **Read only**, and you can't change it |
| A plain folder that's too big to copy                             | The folder                   | **Read only**, and you can't change it |
| None                                                              | The session's scratch folder | Your default, **Accept edits**         |

- **A repo with no commit is a plain folder, also with a remote,** like a fresh clone of an empty GitHub repo. With a remote, it has its repo ID and that repo's settings. After the first commit, a new arm gets a worktree. An arm that started in the folder goes on there.
- **You pick another mode as always.** tako never changes a mode you picked. When you add a plain folder to a session with your default mode, the session goes to **Ask**, and the mode picker shows it.
- **tako's own folder is Read only too:** `~/.tako`, a folder that holds it, and a folder inside it. So the copies never copy themselves. A session's own scratch folder is [the exception](#a-session-with-no-folder).
- **A session is Read only while one of its folders is.** A link to a big folder counts as that folder.
- **An agent with no Read only mode doesn't start a turn there.** Nor when that folder is one of its [other folders](#one-arm-writes-at-a-time). The error names the agent and the mode, as for any mode it doesn't offer.
- **A subfolder of a repo is in the repo,** as today.
- **Scratch folders never count as part of a repo.** If you keep `~/.tako` in git, git finds that repo from inside a scratch folder. So `takod` doesn't look for a repo there, and sets `GIT_CEILING_DIRECTORIES` for the agent and the shells.
- **The folder ID** ([TDD 0012](0012-editor.md#with-no-repo)), or the repo ID with a remote, fills each `repo` field of an arm. So no message changes for it.

### One arm writes at a time

- **The lock covers folders inside folders.** An arm in `~/course` and one in `~/course/week-1` wait for each other, also from two sessions.
- **An arm takes the lock for one turn,** before the save. It gives it back after the save at the end of the turn.
- **An arm can write in more than one folder.** Many agents also get the session's [other folders](0005-agents.md#sessions), and their sandbox lets them write there. So a turn takes the lock of its own folder and of each plain folder its agent got. That holds for an arm in a worktree too.
- **An agent gets only folders that `takod` can identify.** When git can't run, or a folder is gone, `takod` can't tell if it needs the lock and the copies. So the agent doesn't get it, until the arm starts again and `takod` can.
- **A folder counts from when the agent gets it.** An agent that takes no other folders never waits for them. One you add later counts when the agent session loads again.
- **All its locks, or none.** An arm has one place in line for all its folders, and starts when each one is free. So two arms never both wait for the other.
- **A Read only arm takes no lock** of a plain folder. Its mode counts at the start of its turn. If you or the agent pick a more open mode during the turn, it starts with the next turn. In a worktree, every turn takes the worktree's lock, as today.
- **The first arm to ask is the first to write.**
- **The waiting arm's chip** says "Waits for writer-1". A line under the chips says why. When several arms wait, it names the first pair, and each chip says who it waits for. An arm that works shows only the blue dot, as on [screens 1 and 105](../../design/previews/README.md), without "Working…".
- **An arm open in its own CLI** holds the lock of its folder until the CLI closes. See [below](#an-arm-in-its-own-cli).
- **You can always edit.** The lock is only for arms and for **Undo**.

#### An arm in its own CLI

For an arm that works in a plain folder, its CLI counts as one long turn. That holds for `tako attach` and for **Open in terminal**.

- **When it opens,** `takod` reads the agent's settings there again, and doesn't open it with settings you didn't trust. Then it takes the lock of the arm's folder and saves the folder. It never waits: if another arm writes there, the CLI doesn't open, and tako names that arm. If the save fails, the CLI doesn't open either.
- **While it's open,** the other arms that write there wait, and **Undo** is refused. The Diff tab shows the changes live.
- **When it closes,** `takod` saves the folder, then gives the lock back. What changed since the CLI opened counts as the arm's. What you changed before that stays yours, so **Undo** asks for it.
- **Its own folder only.** The CLI doesn't get the session's other folders, so the arm holds no lock there.
- **A folder where arms only read** gets the lock and no copy, because the CLI can write there with its own rules. The same goes for a folder that holds too much. The CLI opens as before.
- **After a restart of `takod`,** the arm takes the lock again before any arm or undo can start. The session file keeps the save from before the CLI, in the arm's `before_cli`. If the CLI ended in the meantime, `takod` saves the folder first, then gives the lock back.

### The copies

**Where:** `~/.tako/sessions/<session>/copies/<folder hash>/`, mode `0700`. It's a bare git repo with no remote. **Delete session** deletes it.

**A save** is a commit in the hidden store, with your folder as the work tree. `takod` lists the files itself and gives git the exact list, so nothing it leaves out gets in. When nothing changed, the last save counts. It runs at three moments:

1. **When you open the session,** in the background, so your first message doesn't wait for it.
2. **Before each turn** of an arm that can write: each plain folder the turn has the lock of.
3. **After each turn,** the same folders. So tako can tell the arm's change from yours.

**Another folder of the session has the same rules** as the arm's own. If it holds too much, arms only read in the session. If its save fails, the turn doesn't start.

**The first line in the thread** says "writer-1 changes the files in course directly", once per folder in a session. In the arm's own folder, it comes before the first turn that can write. In another folder, it comes after the first turn that changed something there, because most arms never touch it.

**Nothing from the folder runs, and no byte changes:**

- `GIT_CONFIG_NOSYSTEM` and an empty global config, so a git filter or a hook of yours never runs.
- The store's `info/attributes` has `* -text -eol -ident -filter -working-tree-encoding`. It wins over the folder's `.gitattributes`, so a file comes back byte for byte.
- The folder's own `.git` is left out, and stays as it is.

**What it leaves out:**

| Left out                                                                                                               | Shown in the Diff tab      |
| ---------------------------------------------------------------------------------------------------------------------- | -------------------------- |
| Files over 10 MB                                                                                                       | Yes, with the size         |
| Names that often hold secrets: `.env*`, `*.pem`, `*.key`, `id_rsa*`, `id_ed25519*`, `.npmrc`, `.netrc`, `credentials*` | Yes: "often holds secrets" |
| Files and folders tako can't read                                                                                      | Yes: "tako can't read it"  |
| Repos inside the folder                                                                                                | Yes: "a repo of its own"   |
| What the folder's `.gitignore` lists                                                                                   | No, as in a worktree       |
| `node_modules/`, `target/`, `.venv/`, `__pycache__/`, and `.DS_Store`                                                  | No                         |

- **Secret names count for files,** in any case, like `Server.PEM`. A folder named `credentials` is copied.
- **What `.gitignore` lists stays unnamed,** also when its name often holds secrets.
- **A file that was copied before keeps its last copy** when it gets too large, or when its folder becomes a repo. It stays copied when `.gitignore` lists it later.

**Limits:** 50,000 files or 1 GB. Files that tako names but doesn't copy count as files, not as bytes. Over one, arms only read there, and the thread says: "Arms only read in course, because it holds too much. Open a folder in it to let them write." When a later save fits, the session goes back to **Ask**. Counting stops at the limit, so it stays fast in a huge folder.

### The Diff tab

- **The base** is the save before the first turn of the session that could write there. The bar says "Since writer-1 started, at 14:02".
- **It shows each change since then,** also yours, as in a worktree.
- **A folder shows once an arm could write there.** Before that, it has no base.
- **Files tako doesn't copy** are named above the first file: 5 at most, then "and 7 more".
- **With no change,** the tab says "No changes" and "course is as it was at 14:02."
- **With more than one place,** the bar names the folder: "Since writer-1 started in course, at 14:02". A folder that only other arms can write in shows once something changed there.
- **There's no **Open PR**,** no merge order, and no Pull requests tab.
- **The story** uses the [order for a change with no story](0011-git.md#no-story-file). `takod` never reads `.tako/handoffs/story.yaml` from a plain folder: it's your file, not an arm's.

**`takod` compares the disk with the base** in a temporary copy of the store's index. So it writes nothing to the folder, runs nothing from it, and doesn't wait for a save.

**It looks only at what changed.** The first read lists the whole folder. After that, a file event reads only the paths it names, and the files that already changed. Over 500 paths, or when macOS lost events, it lists the whole folder again. Events in `node_modules/`, in the other folders it leaves out, and for files that `.gitignore` lists do nothing.

**When a read fails,** the tab keeps the older changes, as in a [worktree](0011-git.md#errors). `takod` tries again after 2 seconds, and waits twice as long each time, up to 60 seconds. A folder that now holds too much fails like this too: "The folder holds too much to compare."

### Undo

- **Undo** on a file puts back the file from the base: its bytes, and whether it runs as a program. A new file goes away, a deleted one comes back, and a renamed one gets its old name back. **Undo all** does it for every file.
- **Your own change asks first.** When [a file is yours](#which-files-are-yours), the card says "You changed it after writer-1. Undo also takes back your change." **Keep it** is the dark button. For **Undo all**, the card lists all these files, and **Keep them** leaves only those. Esc closes the card and changes nothing. ⏎ picks no button until you move to one with Tab.
- **Your answer counts for what the card showed.** `takod` looks again right before it writes. If you changed one of these files since the card opened, the card comes back.
- **A save comes first.** `takod` saves the folder before each undo. If that save fails, it changes nothing.
- **Redo** goes back to that save, until the next change. If something changed after the undo, **Redo** changes nothing and says so.
- **It takes the write lock,** and never waits for it. While an arm works, the buttons are gray. An arm that's open in a CLI blocks it too, because tako can't see when that arm writes.
- **When a file can't come back,** the others still do. The Diff tab names each one that didn't, and why. A second **Undo** tries again, and **Redo** still goes back to before the first one.

#### Which files are yours

**A file is yours when it changed while no arm of this session had a turn, and it hasn't been back at the base since.** So `takod` compares the save after one turn with the save before the next one, and the save after the last turn with the folder now.

- **An arm that changes your file after you** doesn't make it the arm's. The undo would take your edit back too. When an arm renames your file, the new name is yours.
- **What tako did isn't your change.** A file you undid is back at the base, so it isn't yours when an arm changes it again. After **Redo**, the same files are yours as before the undo. After **Keep them**, the files you kept stay yours.
- **Another session's arm** counts as you. So does another program.
- **An edit during a turn counts as the arm's,** because tako can't tell them apart.
- **A file of yours that an arm renames and mostly rewrites** counts as the arm's new file, because git doesn't see the rename. Undo doesn't ask, but **Redo** brings it back.
- **The card names an arm that wrote before your edit.** With several files after several arms, it names the first arm that could write there.

**The list is a file in the store,** next to the record of the base. It has each path with the arm before your edit, and the save it counts from. `takod` writes it after a turn that changed something. A turn with no change does nothing. A file that's back at the base leaves the list, so it never holds more than what differs from the base.

**When tako can't read the list, every file asks.** When the save after a turn failed, the files that turn changed ask too.

**An undo never leaves the folder:**

- **It never follows a link.** `takod` opens each folder on the way to a file one by one, and refuses a link. When an arm turned a folder into a link, undo removes the link and leaves what's behind it alone.
- **It never enters a repo inside the folder,** nor a folder named `.git`.
- **Each write is a new file next to the old one,** and one call swaps the two. Then `takod` checks the file it took out. If that isn't the one it saved, it swaps them back. So a change you make at that moment stays.
- **A disk that can't swap two files** gives an error for the files that changed. New and deleted files still work.

**A file tako has no copy of is never deleted, changed, or replaced,** also when it stands where another file must go. Next to the base, the store keeps a record of the folder at that moment: its folders, the files tako didn't copy, and the ID on disk of each copied file. `takod` deletes or replaces a file only when that record has its ID, or when the file was made after the base. So:

- A `.env` that an arm renamed to `notes.txt` stays. So does a file that came into the folder with an older date, like one from an archive. The Diff tab says "tako has no copy of it".
- When the record is lost, undo changes only links, and brings deleted files back.
- An empty folder goes away only when the record says it's new.

**A private file comes back private.** The record also has the permissions of each file and folder that other users couldn't read. Any other file that comes back gets the default permissions. The macOS tags and access lists of a deleted file don't come back. A file that's still there keeps its permissions, but a private one never comes back more open than it was. For **Redo**, `takod` makes the same record of the folder right before the undo.

### Make it a repo

1. **The card lists the files** of the first commit, by top folder. Files that often hold secrets, and files over 10 MB, aren't checked, but you can check them. These rows stay unchecked: a repo inside the folder, a file or folder tako can't read, and what tools make, like `node_modules/`.
2. **Skip git** closes the card, and so does Esc. Nothing changes, arms go on in your folder, and the button stays in the Diff tab. ⏎ picks no button until you move to one with Tab.
3. **Make it a repo** runs `git init`, adds what you left out to `.gitignore`, and commits the rest with your git name and email. In a repo with no commit, it skips `git init`.
4. **If something changed since the card opened,** `takod` makes nothing. The app reads the list again, and asks again. It keeps your answer for a row, unless the reason next to it changed.
5. **If git fails,** the card shows its output, with **Try again** and **Ask an agent**. `takod` removes the `.git` it made, and puts `.gitignore` back. The card says "Your files are as they were." only when `takod` says that git failed. After a timeout, `takod` can still make the repo. **Try again** then says that the folder already has its first commit.
6. **After it,** your trust and your language server choice move to the new repo ID, in each session with this folder. A new arm gets a worktree. An arm that started in the folder goes on there, because its agent can't move. Its bar, **Undo**, **Undo all**, and **Redo** stay, and they never change git.

The button is gray while an arm works. `takod` takes the write lock, and never waits for it. An arm that starts in the meantime waits.

**What the card shows is what git commits:**

- **git lists the files,** with your ignore files. So nothing is in the commit that `git add` would skip.
- **The revision** covers the name, size, times, and ID on disk of each file, the text of `.gitignore`, and the branch. `takod` compares it when you click, and again right before the repo appears.
- **At most 2,000 rows.** With more, or in a folder that holds too much, tako refuses. Then you make the first commit in a terminal.

**The repo appears in one step.** `takod` builds it in a new folder, `.tako-new-repo-…`, inside yours. Only when the commit is done, it moves the `.git` to its place, and only if that name is free. If `takod` stops halfway, that folder can stay behind. It holds nothing of yours that isn't also in your folder.

**In a repo with no commit,** `takod` builds the commit the same way. Then it adds the objects, swaps the index, and sets the branch. Your remotes, settings, and branch name stay. The index then has exactly the files of the commit, so files you staged but left out are no longer staged. If it fails, the old index comes back. Some objects can stay, and `git gc` removes them.

**No program runs:**

- No hook runs, not even one from `core.hooksPath` or your git config. No template from `init.templateDir`, and no fsmonitor. The commit isn't signed.
- No filter from `.gitattributes` runs. So a file for Git LFS goes in as it is.
- tako still uses your name and email, `init.defaultBranch`, `core.autocrlf`, and `core.eol`.

**`.gitignore` is only added to.** Each name is escaped, so it matches only that file or folder. A line can't hold a line break, so a `?` stands for it. If `.gitignore` is a link and tako must add to it, tako refuses.

**tako refuses these folders,** and says why:

- A folder inside another git repo. Make the first commit there.
- A `.git` that's a link or a file, or one whose parts are links. tako could write outside the folder.
- A repo that another git command works in.

### A session with no folder

- **`session.open` with no folders** always makes a new session, and `~/.tako/scratch/<session>/` for it, mode `0700`. It's the session's only folder until you add one. `session.get` and `session.list` say that it's a scratch folder.
- **It works like a plain folder:** one arm writes at a time, and the Diff tab and undo use tako's copies. The mode is different, and the thread doesn't say that arms write in your folder.
- **Only the session's own scratch folder isn't Read only.** When you open `~/.tako/scratch/`, another session's scratch folder, or a folder inside one, arms only read there.
- **When it's gone,** `takod` makes it again, empty, before an arm or a shell uses it.
- **When a link or a file took its place,** no arm or shell starts there. No copy, diff, or undo follows the link.
- **tako never looks for a repo there,** also after an arm runs `git init`. The folder has no branch and no **Make it a repo** until you save it as a folder.
- **File search** doesn't follow the `.gitignore` of a repo above it. Your last folder and `repo.list` leave scratch folders out.
- **A pull request session with no folder** gets no scratch folder. It waits until you pick the folder of its repo ([TDD 0011](0011-git.md)).
- **When you add a folder,** new arms work there. The scratch folder stays, and arms can use both. After your first folder, the thread of each arm says so in two gray lines.
- **Trust works as in any folder.** An arm can write an agent config like `.claude/settings.json` there. Then tako asks before the next agent starts with it.
- **What you learn there stays** when the session goes. Your answers and the [practice items](0022-learning-gates.md#practice-items) go to the files with no repo, and a note gets no repo. None of them names a file of the scratch folder.
- **Language servers** ask once for all scratch folders, and keep the answer in `~/.tako/repos/scratch/settings.yaml`. The code's own build scripts never run: `takod` refuses that choice, and ignores it in the file. The versions of program files that you accept count for all of them too.
- **Save as a folder** asks for a place, and moves the files there. The session's folder is then the new one, a plain folder in **Ask**. Each arm starts a new agent session there, with the end of its old thread. See [Save a scratch folder](#save-a-scratch-folder).
- **Delete session** lists the files first, and offers **Save as a folder…**, **Delete and lose files**, and **Cancel**. An empty scratch folder doesn't ask. See [Delete a scratch folder](#delete-a-scratch-folder).
- **Global errors** ([TDD 0010](0010-ask-an-agent.md#folder)) open in a session with no folder, not in `~/.tako`. There, an arm could change tako's own rules and trust.
- **An error in a scratch folder** also opens in a session with no folder, with a scratch folder of its own. The old one is Read only for it, and goes with its session. The message still names the old folder.
- **In a terminal,** `tako --no-folder` opens one. `tako` alone still opens the folder you're in.
- **New session starts with your last folder,** as today. With none, it starts with **in: No folder**, and **Send** works.
- **In the app,** a scratch folder has no badge and no branch. Where a name must be, tako says "the scratch folder", never the session's ID.
- **The Diff tab** with no folder of yours says "+42" alone when no line was removed. After **Undo all**, it says "The scratch folder is as it was at 14:02.", with **Redo**.
- **The Files tab** says "In this session's scratch folder", with one row per file, until you add a folder of yours. **Save as a folder…** is in its bar.

#### Delete a scratch folder

1. `session.delete` answers with error `-32024`. Its `scratch` lists the files. A folder that a tool made, like `node_modules`, is one row, and so is a folder that `takod` can't read. Empty folders and `.DS_Store` don't count as files.
2. The caller sends the `folder` and the `revision` back in `discard`, as for a worktree. When a file changed in between, `takod` asks again. It doesn't notice a change inside a folder that is one row.
3. `takod` stops the arms and the shells. It renames the folder to `scratch/.deleting-<session>`, and compares the files with the ones you saw.
4. It deletes the worktrees, the copies, and the session file. When one of them fails, the scratch folder gets its name back, with every file.
5. Only then does it delete the files.

When `takod` stops halfway, the next start settles it. If the session file is still there, the folder gets its name back. If it's gone, the files go. If `takod` can't tell, the files stay until a start that can. When a link took the folder's place, only the link goes.

#### Save a scratch folder

You pick a new name, or an empty folder. The app suggests a name from the session's title. **Save as a folder…** is gray while an arm works or is open in its CLI, and while a shell runs in the scratch folder. `takod` checks it too.

1. **The place.** `takod` refuses a folder with files, a file, a link, and a place in tako's own folder. It also refuses a folder where arms [only read](#where-an-arm-works), like Documents itself.
2. **The arms.** `takod` stops them, and keeps the end of each thread in the session file, 8,000 characters at most.
3. **The note.** It writes in the session file where the files go. Until the save ends, no arm, shell, or undo uses the scratch folder.
4. **The files.** On the same disk, `takod` renames the folder. The rename fails when something has that name, so it never overwrites a file. On another disk, it copies the files, and compares each name, link, permission, and byte.
5. **The session.** It writes the new folder to the session file. This is the moment the session moves.
6. **What's left.** The copies and what **Undo** goes back to are deleted. After a copy, `takod` deletes the scratch folder too, but only the files that are the same in the new place.
7. **The arms** that ran start again there. The end of the old thread goes above your next prompt, as data. The app doesn't show it to you.

- **When a step before 5 fails,** the files go back, and the session stays as it was.
- **When `takod` stops halfway,** the next start settles it. If the folder already has its new name, or the session moved, the save goes on. A copy that isn't done is deleted, but no file that `takod` didn't copy.
- **If `takod` can't tell,** both copies stay.
- **The mode** goes to **Ask**. A session in **Read only** stays there.
- **Trust is asked again,** as for any new folder.
- **After `git init` by an arm,** the new folder counts as a repo. `takod` allows [fewer git settings](0011-git.md#a-repo-in-a-folder-where-an-arm-worked) there, as in each folder where an arm works.
- **With a folder of yours in the session,** only the scratch folder moves. The other folder stays.
- **From the question before a delete,** the session is saved, and not deleted.
- **Unsaved text** of a file in the scratch folder asks first, as when you close the editor.
- **What a copy can't take,** like a socket or a file `takod` can't read, stops the save. So does a disk that keeps no permissions, like exFAT.
- **Paths don't change inside files.** A link or a Python environment with the scratch folder's full path breaks.

### Interfaces

| Method              | Params                                                                     | Returns                                                                                                               |
| ------------------- | -------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------- |
| `session.open`      | `folders` may be empty                                                     | As today, with `scratch`: the folder, or `null`                                                                       |
| `session.get`       | `session`                                                                  | As today, with `scratch`, and `only_reads`: the folder and why, or `null`. Each arm has `your_folder` and `waits_for` |
| `session.list`      | As today                                                                   | Each session also has `scratch`: the folder, or `null`                                                                |
| `arm.waits`         | Notification: `arm`, `waits_for`                                           |                                                                                                                       |
| `folder.undo`       | `session`, `folder`, `paths` or `null` for all, `lose_yours`, `keep_yours` | `files` and `not_put_back`, or error `-32035`                                                                         |
| `folder.redo`       | `session`, `folder`                                                        | The same                                                                                                              |
| `repo.first_commit` | `session`, `folder`                                                        | `rows`, `has_git`, and a `revision`                                                                                   |
| `repo.make`         | `session`, `folder`, `leave_out`, `revision`                               | `repo`, the new repo ID                                                                                               |
| `session.delete`    | As today. `discard` can hold the scratch folder and its `revision`         | As today, or error `-32024` with `scratch`: `folder`, `revision`, `files`, and `more_files`, or `null`                |
| `scratch.save_as`   | `session`, `to`                                                            | `folder`: the new one, or error `-32037`                                                                              |

**Only the app may call `folder.undo`, `folder.redo`, `repo.make`, and `scratch.save_as`,** after [the app check](0016-terminal.md#the-app-check), because they change your files, or write to a place on your disk.

- **`not_put_back`** has up to 100 files: `path`, and `why`: `changed_again`, `in_the_way` with `what`, `no_copy`, or `failed` with a `message`. `more_files` and `more_not_put_back` count the rest.
- **Error `-32035`** has `files`, `more_files`, `after` (the last arm that could write there), and `revision`. Send that `revision` as `lose_yours` to undo these files too. Send `keep_yours` to undo only the others. For `folder.redo`, there's no such answer.
- **A row of `repo.first_commit`** has `path`, `files`, `bytes`, and `why_not`: `often_holds_secrets`, `too_large`, `repo_of_its_own`, `cant_read`, `made_by_tools`, or `null` when it's checked. The path of a folder ends with `/`.
- **`leave_out`** has the `path` of each row that isn't checked. Rows you can't check stay out in any case.
- **Error `-32036`** means that something changed after `repo.first_commit`. Read the list again.
- **Error `-32037`** means that `scratch.save_as` can't use the place. It has `to`, and `why`: `not_empty`, `not_a_folder`, `holds_tako`, or `only_reads`.

The `folder` of `arm.started` is the worktree or the plain folder. `arm.update` with `_tako/writes_in_your_folder` is the first line in the thread. `_tako/folder_added`, with the `folder`, says that your first folder is in a session that had only a scratch folder. It goes into the thread of each arm. So does `_tako/saved_as_a_folder`, with the new `folder`. A failed save sends `arm.turn_failed` with `-32034`, and `arm.start_again` tries the turn again.

`worktree.watch`, `worktree.changed`, `diff.get`, and `story.get` work for a plain folder too. Its `Worktree` differs in these fields:

| Field           | What                                                                                                                                      |
| --------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `worktree`      | Your folder                                                                                                                               |
| `branch`        | `null`                                                                                                                                    |
| `since`         | `arm` and `at`: who started, and when. `started_again` is true after the copies broke. `null` in a worktree                               |
| `left_out`      | Up to 100 files tako doesn't copy: `path`, and `why`: `too_large` with its `bytes`, `often_holds_secrets`, `repo_of_its_own`, `cant_read` |
| `more_left_out` | How many more there are                                                                                                                   |
| `can_redo`      | True after an undo, until something changes                                                                                               |
| `can_be_a_repo` | True when tako can make the first commit                                                                                                  |

Two sessions can show the same plain folder, each since its own first write. So `diff.get` and an error's source name the `session` too. `PROTOCOL` goes up with each step that changes a message.

### Errors

| When                                         | What you see                                                                                                                                                                                 |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| The save before a turn fails                 | The turn doesn't start: "tako couldn't save a copy of course: No space left on device", with **Try again** and **Ask an agent**                                                              |
| The save after a turn fails                  | The same line, and the change still shows. The next save catches up                                                                                                                          |
| The save before a CLI fails                  | The CLI doesn't open, and tako says "tako couldn't save a copy of course: No space left on device"                                                                                           |
| The save after a CLI fails                   | Only the log says so, and the arm comes back. **Undo** then asks about what the CLI changed, as if it were yours                                                                             |
| The hidden store is broken                   | `git fsck` finds it after a save fails, and `takod` makes a new one. The Diff tab starts again from now: "tako's copies broke, so this starts at 14:31". The same when only the base is lost |
| The save before an undo fails                | Nothing changes: "tako couldn't save a copy of course: No space left on device"                                                                                                              |
| An arm or another undo has the folder        | Nothing changes, and tako says which                                                                                                                                                         |
| Some files don't come back                   | "tako didn't put back 2 files:", then each file and why: 5 at most, then "and 3 more files"                                                                                                  |
| Something changed after an undo              | **Redo** changes nothing: "Something changed after the undo, so tako can't redo it."                                                                                                         |
| Undo takes over 2 minutes to get ready       | Nothing changes, and tako says so                                                                                                                                                            |
| git fails in **Make it a repo**              | The card shows "tako couldn't make course a git repo" and git's output, with **Skip git**, **Ask an agent**, and **Try again**                                                               |
| git has no name or email for you             | The same card, with the two `git config` commands that set them                                                                                                                              |
| Something changed since the card opened      | The card asks again: "Something in course changed, so look at the files again."                                                                                                              |
| tako can't read the list for the card        | No card. The red box under the bar says why, with **Close**                                                                                                                                  |
| The folder is gone                           | As for a worktree that's gone ([TDD 0011](0011-git.md#errors)): "The folder is gone.", with **Ask an agent**                                                                                 |
| The place for **Save as a folder** has files | "~/code/btree isn't empty. Pick another place."                                                                                                                                              |
| The place isn't a folder, or is a link       | "~/code/btree isn't a folder. Pick another place."                                                                                                                                           |
| The place is in `~/.tako`                    | "~/.tako/btree is in tako's own folder. Pick another place."                                                                                                                                 |
| Arms only read in the place                  | "Arms only read in ~/Documents itself. Pick another place."                                                                                                                                  |
| An arm works                                 | "writer-1 is working on a prompt. Wait for it to end, or cancel it."                                                                                                                         |
| A shell runs in the scratch folder           | "A shell runs in the scratch folder. End it, then save."                                                                                                                                     |
| Something changes during a copy              | "tako couldn't save the scratch folder: something in it changed. Try again."                                                                                                                 |
| The disk is full, or a file can't be copied  | "tako couldn't save the scratch folder: notes.md: No space left on device"                                                                                                                   |
| You use the scratch folder during the save   | "tako saves the scratch folder. Try again when it's done."                                                                                                                                   |

## Options

**Where the copies live:**

| Option                              | Verdict                                                                                       |
| ----------------------------------- | --------------------------------------------------------------------------------------------- |
| **A hidden git repo in `~/.tako`**  | **Chosen.** The Diff tab, the story, and the watcher work as they are. OpenCode does the same |
| Copy the changed files ourselves    | No: we'd write our own diff base, renames, and links                                          |
| APFS clones of the whole folder     | No: fast on a Mac, but `node_modules` counts too, and Linux has no APFS                       |
| Only what the agent's edit tool did | No: it misses what a shell command changed. Claude Code has this limit                        |

**When the first save runs:**

| Option                     | Verdict                                                           |
| -------------------------- | ----------------------------------------------------------------- |
| **When the session opens** | **Chosen.** It takes 4 seconds for 10,000 files, and nobody waits |
| Before the first turn      | No: you'd wait for it                                             |

**An arm after Make it a repo:**

| Option                       | Verdict                                                          |
| ---------------------------- | ---------------------------------------------------------------- |
| **It goes on in the folder** | **Chosen.** Its agent session belongs to that folder             |
| It moves to a worktree       | No: the agent would lose its thread, just to have the same files |

## Checks

- **Speed,** measured with git 2.50.1 on an Apple M4 Pro, 10,000 files of 2 KB: the first save took 3.9 seconds. Later saves took 0.03 to 0.6 seconds. The store took 40 MB. `make check-speed` gets one check: a later save with 10,000 files stays under 1 second.
- **Security and privacy:**
    - The copies can hold private text, so the store is `0700`, stays on your Mac, and goes with the session.
    - The same rules, Keychain redaction, and deny rules hold as in a worktree.
    - A bot never works in a plain folder. It needs a worktree for its sandbox.
- **Tests:**
    - **A plain folder is never deleted.** Delete the session, clean up, and stop halfway: each file is still there, byte for byte.
    - **Nothing is added.** A list of the folder before and after a turn with no change is the same, handoff files and `.git` too.
    - **Undo** with Windows line endings, other encodings, scripts, links, a folder turned into a link, and a file you changed.
    - **Undo never loses a file.** A file tako didn't copy, also renamed or in the way. A change between the card and the click. A folder with no write permission. **Redo** after half an undo.
    - **Your files ask.** An edit before a later turn, also when an arm changed or renamed the file after it. After an undo, a redo, **Keep them**, and a restart of `takod`. With the list lost, or the store broken.
    - **Two arms** in one folder, in a folder inside it, or in each other's folders never write at the same time, and never both wait.
    - **An arm in its own CLI:** another arm waits, then goes on. The CLI never waits. A restart of `takod` with the CLI open, and with the CLI gone. A CLI that doesn't open. **Undo** after it, with an edit of yours from before.
    - **A tako home in a git repo:** an arm in a scratch folder still works in the scratch folder.
    - **A scratch folder:** an arm writes there, also after a restart of `takod`, and when the folder is gone. With a link in its place, nothing goes through the link.
    - **No folder in the app:** send with no folder, pick it in the menu, the palette, and a terminal, and add a folder later. An error in `~/.tako`, or in a scratch folder, opens a scratch folder of its own.
    - **Delete a scratch folder** with files, with none, and with a file that changes after the question. A delete that fails or stops halfway loses no file.
    - **Save as a folder,** with a rename and with a copy to another disk: odd names, links, a file `takod` can't read, a full disk, and a disk with no permissions. A stop of `takod` at each step. A file or a link that appears at the new place. A file that changes during the save.
    - **Make it a repo** commits exactly what's checked: with a secret file, a repo inside, odd names, and a file that appears or changes before or after the click. With no git name set, and with a git that fails at each step, the folder stays as it was. Hooks, filters, templates, and signing never run. The arm goes on there, and a new one gets a worktree.

## Plan

Each step leaves tako working.

| Step | What ships                                                                                                                                          |
| ---- | --------------------------------------------------------------------------------------------------------------------------------------------------- |
| 1    | **The copies.** The store, the save, what it leaves out, the limits, and their tests. Nothing calls it yet                                          |
| 2    | **An arm in a plain folder.** `Place`, the write lock, the modes, Read only in the biggest folders, the first line in the thread                    |
| 3    | **The Diff tab** there, with "Since writer-1 started" and the files tako doesn't copy                                                               |
| 4    | **Undo, Undo all, and Redo**                                                                                                                        |
| 5    | **The lock and the copies for an arm in its own CLI.** Then **Make it a repo** and **Skip git.** This closes #205                                   |
| 6    | **The scratch folder** in `takod`: open, delete, and the language server choice                                                                     |
| 7    | **No folder in the app:** the composer, the folder menu, the palette, the tabs, the question before a delete, `tako --no-folder`, and global errors |
| 8    | **Save as a folder.** This closes #206                                                                                                              |
| 9    | **Side-by-side check** of screens 209, 210, and 211, in light and dark, with `make previews`                                                        |

**A story file and handoffs:** arms write them in `.tako/handoffs/` of their worktree, never in a plain folder. There, tako asks no arm for a story file, and orders the files itself. Large output goes in the arm's message. When that makes the handoff too long, `takod` saves the whole message in the arm's temp folder.

**Docs that change with the build:** [Sessions](../product/sessions.md), TDD 0002 (methods and the error code), TDD 0003 (`copies/` and `scratch/`), TDD 0005 (where an arm works), TDD 0008, TDD 0009 (new parts), TDD 0010 (global errors), and TDD 0011 (the Diff tab).

## Open

What @andresousadotpt decided on 2026-12-25:

- **This TDD.**
- **RFC 0002** with its five suggestions.
- **Screens 209, 210, and 211.** On 210, the card for the first commit has **Skip git**, not Cancel.
- **What no screen shows in step 2:** gray modes with no reason. Read only in tako's own folder, with no line in the thread. The red error box with **Try again** and **Ask an agent** when a save fails. The line and the chips when several arms wait. The first line in the thread for another folder, after the turn.
- **What no screen shows in step 3:** the bar with the folder's name, with the day, and for copies that broke. The note with 5 files at most, and its reasons "a repo of its own" and "tako can't read it". The red bars "The folder is gone." and "The folder holds too much to compare."
- **What no screen shows in step 4:** **Redo** next to **Undo all**. The card "Undo all?" with its list, where **Keep them** undoes only the other files. The red box with **Close** for files that didn't come back, and for an undo that tako refuses. Gray undo buttons while an arm works. The bar with **Redo** above "No changes" when the session has several folders.
- **What no screen shows in step 5:**
    - **The button:** gray while an arm works. Next to **Redo**, or alone, under "No changes". One in each bar when the session has several folders.
    - **The card:** the reasons "A repo of its own", "tako can't read it", and "Made by tools". All gray while tako makes the repo. A list that scrolls after 10 rows. The orange line "Something in course changed, so look at the files again."
    - **The first line** "tako makes the first commit." for a repo with no commit. "course has no files yet, so the first commit is empty."
    - **The error state** of the card, with **Skip git**, **Ask an agent**, and **Try again**, also for a missing name and email.
    - **The red box** with **Close** when tako can't list the files.
- **After Make it a repo,** an arm that started in the folder keeps **Undo**, **Undo all**, and **Redo**.
- **A chip shows no "Working…",** only the dot.
- **An arm open in its own CLI** gets a save when it opens and closes, and holds the lock in between.

What @andresousadotpt decided on 2026-12-26:

- **What no screen shows in step 7:**
    - **The folder list of the palette** has **No folder** as its first row, with "Just ask or learn".
    - **The Files tab before the first change:** the bar, and under it "No changed files yet" with "When an arm writes an example, it shows here."
    - **A changed file in the Files tab** shows its lines as usual, like "+3 -1". So does the tab of the diff.
    - **The Diff tab after Undo all,** and "Since writer-1 started" with **Undo all** above the diff, as in a plain folder.
    - **The Terminal tab:** **New terminal in the scratch folder**, and "Scratch folder" in its menus.
    - **Always allow** says "Scratch folder" where it says "Repo: api" in a repo.
    - **The question before a delete** says "Its 1 file is only in tako's scratch folder. You lose it." for one file, and "and 3 more" after a long list. With changes in a repo too, the scratch files come first, as a question of their own.
- **What no screen shows in step 8:**
    - **The save panel** of macOS, which opens in your home folder with a name like "how-do-b-trees-work".
    - **Gray buttons:** **Save as a folder…** while an arm works, a shell runs there, or a save runs. **Delete and lose files** during a save.
    - **The red box:** in the **Files** tab under the bar, with **Close**. In the question before a delete, above the buttons, with no button of its own.
    - **The texts** in [Errors](#errors).
- **What screen 209 doesn't show about the card for scratch folders:**
    - **For TypeScript,** the last line says "Content mappers never run there."
    - **When tako can't save your answer,** the reason is in red above the buttons, with **Ask an agent**. Both answers stay, so you can try again.
    - **Program files** show as in the card for a folder. When one can run the folder's own code, the card says "It stays off here, because .cargo/config.toml can run the folder's own code." The button then says **Save**.
- **The side-by-side check of screens 209, 210, and 211 is signed off,** with these differences:
    - **Not built yet:** the "Loop: Auto" chip. Loops come in M4.
    - **"No problems" is green** in the status line, as in every other folder. For Rust, it says "No problems · cargo check is off" when `cargo check` is off.
- **The check mark in the folder menu** is blue, as in the rest of that menu. Screen 211 has it green.
- **A title that ends in "?"** gets no second one in the question before a delete.

## Sources

Read or run on 2026-12-25.

- tako's code at commit `3ae7d59`: `arms/workplace.rs`, `arms/runner.rs`, `worktrees.rs`, `git/changes.rs`, `session_delete.rs`, and `watcher.rs` in `takod`
- Three tests with git 2.50.1 on sample folders: a store outside the folder, its speed, a filter in `.gitattributes`, byte-for-byte undo, a folder turned into a link, a repo with no commit, and a scratch folder inside a repo
- Git, `--git-dir`, `--work-tree`, and `GIT_CEILING_DIRECTORIES`: https://git-scm.com/docs/git
- Git, `info/attributes` wins over `.gitattributes`: https://git-scm.com/docs/gitattributes
- OpenCode 2.6.7, its hidden store for undo: https://github.com/sst/opencode/blob/v2.6.7/packages/core/src/snapshot.ts
- Claude Code, what its undo misses: https://code.claude.com/docs/en/checkpointing
