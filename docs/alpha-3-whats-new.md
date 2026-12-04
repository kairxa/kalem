# What's new in Kalem alpha.3

alpha.3 is a housekeeping release. Nearly all the work is under the hood (more tests, stricter checks, and tidier code), so there is little to see: one fix in Write, and one for a project whose folder goes away while it's open.

## Writing
- **Margin notes move with their line.** When an edit moves the text (pressing Enter, or adding or deleting a line above a comment, a footnote, or a Codex card in the margin), the note and its thin leader line now move with their line straight away. Before, they sometimes trailed behind and slid the last few pixels over about a third of a second. If Windows animation effects are off, they never slid, so you won't see a difference.

## Projects
- **No empty folder in its place.** Say you've typed in a project, and then its folder is moved or deleted outside Kalem while the project is still open (where Windows allows that). Before, closing the project, opening another one, or quitting brought back a near-empty folder with the old name at the old place. Now Kalem writes nothing there. The word counts from those last minutes of writing are not saved.
- **Out of Recent, with a clear message at start.** In that same case, the project now drops out of Welcome's Recent list once you close it. If you quit with it open and "Reopen the last project" is on, the next start says the project wasn't reopened because its folder wasn't found. Before, it said the project couldn't be reopened and pointed you to Recent, where the entry led to the empty folder.
