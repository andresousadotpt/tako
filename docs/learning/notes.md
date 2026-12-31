# Notes

Write down anything you want to keep. A note is a Markdown file in `~/.tako/notes`. You own it, like the [learner model](model.md).

Notes are only notes. [Business knowledge](model.md#business-knowledge) and the [knowledge library](../product/workspace.md#knowledge-library) are separate things.

## Where notes come from

- **You.** Press ⌥⌘N in tako, or press ⌘K and type "note". From another app, press ⌥ Space and type "note". You can't dictate a note yet.
- **A session.** Send "save this", and tako saves the arm's last answer as a note. It costs no tokens. tako also saves your [retro](../loops/README.md#the-retro) line as a note.
- **A bot.** For example, a [bot](../product/bots/README.md) that writes a summary of each session as a note.

## Write in Markdown

A note is a full Markdown page: headings, lists, links, code blocks. Write a short line or a long page.

The first lines of the file say who wrote it, when, for which repo, and in which session. tako writes them for you. Everything below them is yours.

- **You read** a note with headings and lists, and no Markdown marks. Click in the text to write.
- **It saves on its own.** ⌘S saves at once.
- **Another app can change it too.** When it does and you have unsaved text, tako asks which one to keep. **Compare** shows both.

[Screen 265](../../design/previews/notes/265-write-a-note.png) shows how you write.

## Find your notes

Notes have their own page: a list on one side, the open note on the other.

- **Search** all your notes.
- **Filter** by who wrote it (you, a bot, tako), by repo, or by area.
- **⌘K** finds a note by its title.
- It works with thousands of notes, not only a few.

## Delete a note

Right-click a note and pick **Delete note**, or press ⌫ on it. tako doesn't ask. **Undo** stays in its place until you leave the page. After that, the file is in `~/.tako/notes/.trash` for 30 days.

## Where notes go

A note can link to an area, a repo, or nothing. Press **+ Link** to add a link. A note has at most one repo. When you make a note from a session, tako links it to the session's first repo.

- The [brain map](model.md#brain-map) can show only the areas with your own notes.
- Arms can search your notes, like the [knowledge library](../product/workspace.md#knowledge-library). [What arms see](#what-arms-see) says which ones.

## What arms see

An arm can search and read some of your notes while it works:

- **Notes linked to a repo of its session.** It never gets a note linked to another repo.
- **Notes with no repo.** Every arm can get these, so link a private note to its repo.
- **Never a note that tako can't read,** like one with a mistake in its first lines. tako can't tell which repo it's about.

tako removes the secrets it recognizes before an arm gets a note. It can miss one, so don't keep passwords in notes. What an arm reads goes to its agent's provider.

To keep more notes from every arm, add a [rule](../product/settings.md#agents-and-models) that denies reading them, like `read(~/.tako/notes/**)`. These limits count for what tako hands out. An arm's own tools follow your permission mode and rules, as for any file.

Bots get no notes yet.

## Your words first

Notes in your own words help you remember more (the generation effect). So tako keeps them apart:

- The UI marks notes that tako or a bot wrote.
- The brain map counts only yours when you pick **Only your own notes**.
