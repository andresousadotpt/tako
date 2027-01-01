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
9. [11-diff-story-dark.png](11-diff-story-dark.png): the same in dark
10. [12-editor.png](12-editor.png): the editor with ghost predictions, dictation, and open in terminal
11. [50-review-card.png](50-review-card.png): edge case: you approve the push and the PRs
12. [51-no-gh.png](51-no-gh.png): edge case: `gh` is missing
13. [52-gh-signed-out.png](52-gh-signed-out.png): edge case: `gh` isn't signed in
14. [52-gh-signed-out-dark.png](52-gh-signed-out-dark.png): edge case: the same in dark
15. [53-diff-story-gitlab.png](53-diff-story-gitlab.png): edge case: the diff as a story, on GitLab
16. [54-possible-secret.png](54-possible-secret.png): edge case: a possible secret stops the push
17. [54-possible-secret-dark.png](54-possible-secret-dark.png): edge case: the same in dark
18. [55-delete-session.png](55-delete-session.png): edge case: delete a session with changes
19. [56-plan-skipped-step.png](56-plan-skipped-step.png): edge case: a step you skipped
20. [57-plan-edit-step.png](57-plan-edit-step.png): edge case: a step you edit
21. [58-plan-found.png](58-plan-found.png): edge case: what tako found in your prompt
22. [59-compare-folded.png](59-compare-folded.png): edge case: a right guess, folded
23. [60-compare-gap.png](60-compare-gap.png): edge case: a gap
24. [61-push-rejected.png](61-push-rejected.png): edge case: a rejected push
25. [62-second-pr-fails.png](62-second-pr-fails.png): edge case: the second of three PRs fails
26. [63-session-menu.png](63-session-menu.png): edge case: a session's right-click menu
27. [64-delete-ignored-files.png](64-delete-ignored-files.png): edge case: delete a session when only ignored files would be lost
28. [65-delete-folder-gone.png](65-delete-folder-gone.png): edge case: delete a session when a repo's folder is gone
29. [66-kept-branch.png](66-kept-branch.png): edge case: the note about a kept branch after a delete
30. [67-session-menu-arm-working.png](67-session-menu-arm-working.png): edge case: the same menu while an arm works
31. [85-delete-gone-and-changes.png](85-delete-gone-and-changes.png): edge case: delete a session when a repo's folder is gone and another repo has uncommitted changes
32. [86-worktree-kept.png](86-worktree-kept.png): edge case: after a merge, tako kept a worktree with an ignored file
33. [87-worktree-question.png](87-worktree-question.png): edge case: after a merge, a worktree has uncommitted changes
34. [95-delete-failed.png](95-delete-failed.png): edge case: git couldn't delete a worktree, so the session stays
35. [96-delete-failed-arm-working.png](96-delete-failed-arm-working.png): edge case: an arm started to work before the delete
36. [97-deleting.png](97-deleting.png): edge case: a delete is running
37. [98-delete-submodule-commits.png](98-delete-submodule-commits.png): edge case: delete a session when only commits in submodules would be lost
38. [99-delete-changes-and-submodules.png](99-delete-changes-and-submodules.png): edge case: delete a session with uncommitted changes and commits in submodules
39. [100-delete-gone-and-ignored-files.png](100-delete-gone-and-ignored-files.png): edge case: delete a session when a repo's folder is gone and the other repos have only ignored files
40. [101-files-tab.png](101-files-tab.png): the Files tab, with the mouse over a row
41. [102-files-with-no-lines.png](102-files-with-no-lines.png): edge case: what a file shows instead of a diff
42. [103-changed-words.png](103-changed-words.png): the changed words inside a line, in a diff as gpui-component draws it
43. [104-worktree-gone-and-too-many-files.png](104-worktree-gone-and-too-many-files.png): edge case: the right pane when a worktree is gone, and with more than 5,000 changed files
44. [105-narrow-thread.png](105-narrow-thread.png): edge case: a narrow window, with the thread open
45. [106-narrow-diff.png](106-narrow-diff.png): edge case: a narrow window, with the diff open
46. [107-worktree-submodule-commits.png](107-worktree-submodule-commits.png): edge case: after a merge, a submodule in a worktree has commits that aren't pushed
47. [109-new-session-no-folder.png](109-new-session-no-folder.png): edge case: a new session before you pick a folder
48. [110-folder-menu.png](110-folder-menu.png): edge case: the folder menu, with two folders in use
49. [122-no-changes-yet.png](122-no-changes-yet.png): edge case: the right pane with no changed files, while an arm works, with no arms yet, and in a narrow window
50. [122-no-changes-yet-dark.png](122-no-changes-yet-dark.png): edge case: the same in dark
51. [123-folder-menu-row.png](123-folder-menu-row.png): edge case: the row you're on in the folder menu, checked or not, in light and dark
52. [125-changes-cant-load.png](125-changes-cant-load.png): edge case: the Diff and Files tabs when tako can't load the changes, with and without details, and while it tries again
53. [125-changes-cant-load-dark.png](125-changes-cant-load-dark.png): edge case: the same in dark
54. [126-link-in-a-message.png](126-link-in-a-message.png): edge case: a link in the thread, and the box with its real address: a web link, a mail link, and one tako won't open
55. [126-link-in-a-message-dark.png](126-link-in-a-message-dark.png): edge case: the same in dark
56. [133-changes-cant-load-more.png](133-changes-cant-load-more.png): edge case: long git output, and a later load that fails while older changes are on screen
57. [133-changes-cant-load-more-dark.png](133-changes-cant-load-more-dark.png): edge case: the same in dark
58. [137-diff-story.png](137-diff-story.png): the diff as a story in the Diff tab, when no arm works
59. [137-diff-story-dark.png](137-diff-story-dark.png): the same in dark
60. [138-diff-story-states.png](138-diff-story-states.png): edge case: an open side effect, side effects with only a path, a long why, one why per repo, a missing section, no story, and a gone worktree
61. [138-diff-story-states-dark.png](138-diff-story-states-dark.png): edge case: the same in dark
62. [139-diff-story-narrow.png](139-diff-story-narrow.png): edge case: a narrow window, with the diff story open
63. [139-diff-story-narrow-dark.png](139-diff-story-narrow-dark.png): edge case: the same in dark
64. [164-review-card-another-project.png](164-review-card-another-project.png): edge case: the review card when the branch goes to another project, like your fork
65. [164-review-card-another-project-dark.png](164-review-card-another-project-dark.png): edge case: the same in dark
66. [165-review-card-states.png](165-review-card-states.png): edge case: why **Push and open** can't start, and a push to another host
67. [165-review-card-states-dark.png](165-review-card-states-dark.png): edge case: the same in dark
68. [166-push-stopped.png](166-push-stopped.png): edge case: a push while it runs, each way it can stop at the commit or the links, and the session in the sidebar
69. [166-push-stopped-dark.png](166-push-stopped-dark.png): edge case: the same in dark
70. [168-why-from-two-places.png](168-why-from-two-places.png): edge case: a why from the Writer in one repo, and one from your prompt in the other
71. [168-why-from-two-places-dark.png](168-why-from-two-places-dark.png): edge case: the same in dark
72. [169-plan-being-written.png](169-plan-being-written.png): edge case: the plan while the Splitter writes it, and when the Splitter stops
73. [169-plan-being-written-dark.png](169-plan-being-written-dark.png): edge case: the same in dark
74. [170-plan-waiting-states.png](170-plan-waiting-states.png): edge case: more states of the plan while it waits for you
75. [170-plan-waiting-states-dark.png](170-plan-waiting-states-dark.png): edge case: the same in dark
76. [171-plan-after-go.png](171-plan-after-go.png): edge case: more states of the plan after **Go**
77. [171-plan-after-go-dark.png](171-plan-after-go-dark.png): edge case: the same in dark
78. [172-plan-composer-off.png](172-plan-composer-off.png): edge case: a plan with the composer off
79. [172-plan-composer-off-dark.png](172-plan-composer-off-dark.png): edge case: the same in dark
80. [173-plan-narrow.png](173-plan-narrow.png): edge case: a narrow window, with the plan
81. [173-plan-narrow-dark.png](173-plan-narrow-dark.png): edge case: the same in dark
82. [174-loop-panel-narrow.png](174-loop-panel-narrow.png): edge case: a narrow window, with the loop panel
83. [174-loop-panel-narrow-dark.png](174-loop-panel-narrow-dark.png): edge case: the same in dark
84. [175-plan-smallest-two-panes.png](175-plan-smallest-two-panes.png): edge case: the plan in the smallest window with two panes
85. [175-plan-smallest-two-panes-dark.png](175-plan-smallest-two-panes-dark.png): edge case: the same in dark
86. [176-compare-states.png](176-compare-states.png): edge case: more states of the compare card: a surprise, several files, and a small thread
87. [176-compare-states-dark.png](176-compare-states-dark.png): edge case: the same in dark
88. [177-push-place-and-protection.png](177-push-place-and-protection.png): edge case: more reasons a push can't start, and a push URL that changed after you looked
89. [177-push-place-and-protection-dark.png](177-push-place-and-protection-dark.png): edge case: the same in dark
90. [178-one-prompt-two-repos.png](178-one-prompt-two-repos.png): edge case: one prompt for several repos
91. [178-one-prompt-two-repos-dark.png](178-one-prompt-two-repos-dark.png): edge case: the same in dark
92. [179-plan-no-steps.png](179-plan-no-steps.png): edge case: a plan with no steps, before and after **Go**
93. [179-plan-no-steps-dark.png](179-plan-no-steps-dark.png): edge case: the same in dark
94. [180-pin-line-gone.png](180-pin-line-gone.png): edge case: a pin whose line is gone from the diff
95. [180-pin-line-gone-dark.png](180-pin-line-gone-dark.png): edge case: the same in dark
96. [181-push-large-files.png](181-push-large-files.png): edge case: a push whose large files go to another server
97. [181-push-large-files-dark.png](181-push-large-files-dark.png): edge case: the same in dark
98. [182-protection-off-with-summary.png](182-protection-off-with-summary.png): edge case: the summary box when System Integrity Protection is off
99. [182-protection-off-with-summary-dark.png](182-protection-off-with-summary-dark.png): edge case: the same in dark
100. [184-plan-terminal-open.png](184-plan-terminal-open.png): edge case: a plan that waits, with a terminal open
101. [184-plan-terminal-open-dark.png](184-plan-terminal-open-dark.png): edge case: the same in dark
102. [185-plan-terminal-open-narrow.png](185-plan-terminal-open-narrow.png): edge case: a narrow window, with a plan that waits and a terminal open
103. [185-plan-terminal-open-narrow-dark.png](185-plan-terminal-open-narrow-dark.png): edge case: the same in dark
104. [186-loop-tab.png](186-loop-tab.png): edge case: the **Loop** tab, an arm that two repos swap, and an arm that a repo turned off
105. [186-loop-tab-dark.png](186-loop-tab-dark.png): edge case: the same in dark
106. [187-top-bar-no-room.png](187-top-bar-no-room.png): edge case: what the top bar shows when it runs out of room
107. [187-top-bar-no-room-dark.png](187-top-bar-no-room-dark.png): edge case: the same in dark
108. [188-push-changes.png](188-push-changes.png): edge case: new work on a branch with an open PR, and the card that asks before tako pushes it
109. [188-push-changes-dark.png](188-push-changes-dark.png): edge case: the same in dark
110. [189-no-host-to-use.png](189-no-host-to-use.png): edge case: a host tako doesn't know, a repo with no remote, and `gh` or `git` failing
111. [189-no-host-to-use-dark.png](189-no-host-to-use-dark.png): edge case: the same in dark
112. [192-after-a-merge.png](192-after-a-merge.png): edge case: new work on a branch whose PR is merged, so tako opens a new one
113. [192-after-a-merge-dark.png](192-after-a-merge-dark.png): edge case: the same in dark
114. [194-left-out-repo.png](194-left-out-repo.png): edge case: a PR for a repo you left out before
115. [194-left-out-repo-dark.png](194-left-out-repo-dark.png): edge case: the same in dark
116. [195-cancel-host-questions.png](195-cancel-host-questions.png): edge case: **Cancel** on the questions about an unknown host and a missing remote
117. [195-cancel-host-questions-dark.png](195-cancel-host-questions-dark.png): edge case: the same in dark
118. [197-pr-closed-or-merged.png](197-pr-closed-or-merged.png): edge case: a PR that was closed, or merged after you looked
119. [197-pr-closed-or-merged-dark.png](197-pr-closed-or-merged-dark.png): edge case: the same in dark
120. [199-pr-opened-again-or-ended.png](199-pr-opened-again-or-ended.png): edge case: a PR that was reopened after you looked, and the sidebar when a PR ends during the push
121. [199-pr-opened-again-or-ended-dark.png](199-pr-opened-again-or-ended-dark.png): edge case: the same in dark
122. [200-changes-not-shown.png](200-changes-not-shown.png): edge case: files that git counts lines for, but tako can't show
123. [200-changes-not-shown-dark.png](200-changes-not-shown-dark.png): edge case: the same in dark
124. [202-permission-several-files.png](202-permission-several-files.png): edge case: a permission prompt for several files, and for a long command
125. [202-permission-several-files-dark.png](202-permission-several-files-dark.png): edge case: the same in dark
126. [203-rename-session.png](203-rename-session.png): edge case: rename a session, and the states of its title
127. [203-rename-session-dark.png](203-rename-session-dark.png): edge case: the same in dark
128. [204-characters-in-a-diff.png](204-characters-in-a-diff.png): edge case: a row under a changed line shows its hidden characters
129. [204-characters-in-a-diff-dark.png](204-characters-in-a-diff-dark.png): edge case: the same in dark
130. [205-pull-requests-tab.png](205-pull-requests-tab.png): edge case: the session's PRs, with their states and checks
131. [205-pull-requests-tab-dark.png](205-pull-requests-tab-dark.png): edge case: the same in dark
132. [206-go-on-after-a-merge.png](206-go-on-after-a-merge.png): edge case: you write again after the PRs are merged
133. [206-go-on-after-a-merge-dark.png](206-go-on-after-a-merge-dark.png): edge case: the same in dark
134. [207-summary-check.png](207-summary-check.png): edge case: every state of the summary check
135. [207-summary-check-dark.png](207-summary-check-dark.png): edge case: the same in dark
136. [208-merged-with-no-pr.png](208-merged-with-no-pr.png): edge case: a branch that was merged in a repo with no PR
137. [208-merged-with-no-pr-dark.png](208-merged-with-no-pr-dark.png): edge case: the same in dark
138. [210-arm-in-your-folder.png](210-arm-in-your-folder.png): edge case: an arm works right in a folder with no git
139. [210-arm-in-your-folder-dark.png](210-arm-in-your-folder-dark.png): edge case: the same in dark
140. [211-no-folder.png](211-no-folder.png): edge case: a session with no folder
141. [211-no-folder-dark.png](211-no-folder-dark.png): edge case: the same in dark
142. [212-buttons-and-tab.png](212-buttons-and-tab.png): the focus ring on buttons and on a link in a message, when you use Tab
143. [212-buttons-and-tab-dark.png](212-buttons-and-tab-dark.png): the same in dark
144. [213-pull-request-story.png](213-pull-request-story.png): the diff story of someone else's pull request
145. [213-pull-request-story-dark.png](213-pull-request-story-dark.png): the same in dark
146. [214-git-hosts-last-states.png](214-git-hosts-last-states.png): edge case: a git host or a repo tako can't use, and two new lines in the review card
147. [214-git-hosts-last-states-dark.png](214-git-hosts-last-states-dark.png): edge case: the same in dark
148. [215-move-merge-order.png](215-move-merge-order.png): move a repo in "Merge in this order"
149. [215-move-merge-order-dark.png](215-move-merge-order-dark.png): the same in dark
150. [216-compare-loop-last-texts.png](216-compare-loop-last-texts.png): the last texts of the compare card and the Loop tab
151. [216-compare-loop-last-texts-dark.png](216-compare-loop-last-texts-dark.png): the same in dark
152. [237-activity.png](237-activity.png): what the arms did: the Activity list, its count, and the line above the PR summary
153. [237-activity-dark.png](237-activity-dark.png): the same in dark
154. [238-guess.png](238-guess.png): the guess: its card, the cover, the timer, and what stays after it
155. [238-guess-dark.png](238-guess-dark.png): the same in dark
156. [239-explain-back.png](239-explain-back.png): explain back, a blank in the diff, the retro, and what learning cost
157. [239-explain-back-dark.png](239-explain-back-dark.png): the same in dark
158. [240-keep-a-rule.png](240-keep-a-rule.png): keep a business rule: the card, the repo, the menu on a line, and what fails
159. [240-keep-a-rule-dark.png](240-keep-a-rule-dark.png): the same in dark
160. [242-not-checked.png](242-not-checked.png): the compare card when the Coach gave no verdict
161. [242-not-checked-dark.png](242-not-checked-dark.png): the same in dark
162. [244-easier-question.png](244-easier-question.png): the easier explain back and the easier guess, after many skips
163. [244-easier-question-dark.png](244-easier-question-dark.png): the same in dark
164. [271-smaller-part.png](271-smaller-part.png): one line to write, after you hand back many parts
165. [271-smaller-part-dark.png](271-smaller-part-dark.png): the same in dark
