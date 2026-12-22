# Ship a feature across repos

Exports of the page "2 Ship a feature across repos" in [mockups.figcraft](../../mockups.figcraft). One task in two repos, from an empty chat to merged PRs.

1. [8-new-session.png](8-new-session.png): an empty chat; pick folders in the composer or the top bar
2. [36-model-picker.png](36-model-picker.png): pick the agent, the model, and the effort for this session
3. [10-plan.png](10-plan.png): the plan, the loop, and the arms before they start, each with its model
4. [1-workspace.png](1-workspace.png): the session while arms work, with a guess and an arm's context card
5. [37-permission-prompt.png](37-permission-prompt.png): an arm asks to run a command
6. [38-always-allow.png](38-always-allow.png): Always allow, with the rule ready to edit
7. [2-compare.png](2-compare.png): your guess next to what the arms did
8. [11-diff-story.png](11-diff-story.png): the diff as a story, your PR summary, and the merge order
9. [12-editor.png](12-editor.png): the editor with ghost predictions, dictation, and open in terminal
10. [50-review-card.png](50-review-card.png): edge case: you approve the push and the PRs
11. [51-no-gh.png](51-no-gh.png): edge case: `gh` is missing
12. [52-gh-signed-out.png](52-gh-signed-out.png): edge case: `gh` isn't signed in
13. [53-diff-story-gitlab.png](53-diff-story-gitlab.png): edge case: the diff as a story, on GitLab
14. [54-possible-secret.png](54-possible-secret.png): edge case: a possible secret stops the push
15. [55-delete-session.png](55-delete-session.png): edge case: delete a session with changes
16. [56-plan-skipped-step.png](56-plan-skipped-step.png): edge case: a step you skipped
17. [57-plan-edit-step.png](57-plan-edit-step.png): edge case: a step you edit
18. [58-plan-found.png](58-plan-found.png): edge case: what tako found in your prompt
19. [59-compare-folded.png](59-compare-folded.png): edge case: a right guess, folded
20. [60-compare-gap.png](60-compare-gap.png): edge case: a gap
21. [61-push-rejected.png](61-push-rejected.png): edge case: a rejected push
22. [62-second-pr-fails.png](62-second-pr-fails.png): edge case: the second of three PRs fails
23. [63-session-menu.png](63-session-menu.png): edge case: a session's right-click menu
24. [64-delete-ignored-files.png](64-delete-ignored-files.png): edge case: delete a session when only ignored files would be lost
25. [65-delete-folder-gone.png](65-delete-folder-gone.png): edge case: delete a session when a repo's folder is gone
26. [66-kept-branch.png](66-kept-branch.png): edge case: the note about a kept branch after a delete
27. [67-session-menu-arm-working.png](67-session-menu-arm-working.png): edge case: the same menu while an arm works
28. [85-delete-gone-and-changes.png](85-delete-gone-and-changes.png): edge case: delete a session when a repo's folder is gone and another repo has uncommitted changes
29. [86-worktree-kept.png](86-worktree-kept.png): edge case: after a merge, tako kept a worktree with an ignored file
30. [87-worktree-question.png](87-worktree-question.png): edge case: after a merge, a worktree has uncommitted changes
31. [95-delete-failed.png](95-delete-failed.png): edge case: git couldn't delete a worktree, so the session stays
32. [96-delete-failed-arm-working.png](96-delete-failed-arm-working.png): edge case: an arm started to work before the delete
33. [97-deleting.png](97-deleting.png): edge case: a delete is running
34. [98-delete-submodule-commits.png](98-delete-submodule-commits.png): edge case: delete a session when only commits in submodules would be lost
35. [99-delete-changes-and-submodules.png](99-delete-changes-and-submodules.png): edge case: delete a session with uncommitted changes and commits in submodules
36. [100-delete-gone-and-ignored-files.png](100-delete-gone-and-ignored-files.png): edge case: delete a session when a repo's folder is gone and the other repos have only ignored files
37. [101-files-tab.png](101-files-tab.png): the Files tab, with the mouse over a row
38. [102-files-with-no-lines.png](102-files-with-no-lines.png): edge case: what a file shows instead of a diff
39. [103-changed-words.png](103-changed-words.png): the changed words inside a line, in a diff as gpui-component draws it
40. [104-worktree-gone-and-too-many-files.png](104-worktree-gone-and-too-many-files.png): edge case: the right pane when a worktree is gone, and with more than 5,000 changed files
41. [105-narrow-thread.png](105-narrow-thread.png): edge case: a narrow window, with the thread open
42. [106-narrow-diff.png](106-narrow-diff.png): edge case: a narrow window, with the diff open
43. [107-worktree-submodule-commits.png](107-worktree-submodule-commits.png): edge case: after a merge, a submodule in a worktree has commits that aren't pushed
44. [109-new-session-no-folder.png](109-new-session-no-folder.png): edge case: a new session before you pick a folder
45. [110-folder-menu.png](110-folder-menu.png): edge case: the folder menu, with two folders in use
46. [122-no-changes-yet.png](122-no-changes-yet.png): edge case: the right pane with no changed files, while an arm works, with no arms yet, and in a narrow window
47. [122-no-changes-yet-dark.png](122-no-changes-yet-dark.png): edge case: the same in dark
48. [123-folder-menu-row.png](123-folder-menu-row.png): edge case: the row you're on in the folder menu, checked or not, in light and dark
49. [125-changes-cant-load.png](125-changes-cant-load.png): edge case: the Diff and Files tabs when tako can't load the changes, with and without details, and while it tries again
50. [125-changes-cant-load-dark.png](125-changes-cant-load-dark.png): edge case: the same in dark
51. [126-link-in-a-message.png](126-link-in-a-message.png): edge case: a link in the thread, and the box with its real address: a web link, a mail link, and one tako won't open
52. [126-link-in-a-message-dark.png](126-link-in-a-message-dark.png): edge case: the same in dark
53. [133-changes-cant-load-more.png](133-changes-cant-load-more.png): edge case: long git output, and a later load that fails while older changes are on screen
54. [133-changes-cant-load-more-dark.png](133-changes-cant-load-more-dark.png): edge case: the same in dark
