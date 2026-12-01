# Parallel work ownership

GitHub issues and the project boards are the progress and dependency source of
truth. This file records **who owns which files**, so that parallel agents never
edit the same code. It is not a task queue.

## Lanes

The GitHub issue is the lane list. A table in this file goes stale in a day.
Free-lane selection is the rule below.

Shared files: add one line per delivered item to [status](status.md), and
touch `Cargo.toml` or `src/lib.rs` only for the wiring your change needs. The
Gatekeeper reconciles conflicts in shared files during integration.

## Worktrees and delivery

- Before starting a requested feature, fix, or behavior change, create a
  GitHub issue or update the existing issue with the agreed scope and
  acceptance criteria. The Gatekeeper records the issue before assigning
  work and gives its number to the lane.
- Before assigning or reassigning an issue, follow
  [Free lanes](#free-lanes). Read its live GitHub description, acceptance
  criteria, and relevant follow-up decisions. Compare them with current
  master, prior deliveries, and dependencies. Update stale issue text and
  record the agreed criteria on GitHub before sending the lane prompt.
- Reference the issue in the branch, delivery, and relevant commits. The
  Gatekeeper records the merged revision, verification evidence, and any
  outstanding deliverables on the issue. Close it only after every
  applicable deliverable is complete and verified. Keep it open after a
  partial merge or while hardware testing, package acceptance, or later
  feedback is pending. An issue left open for that acceptance does not
  reserve the lane once the assigned implementation has been reviewed,
  merged and verified. See [Free lanes](#free-lanes).
- On a lane's first assignment, ask it to read `AGENTS.md` and
  `docs/parallel-work.md` from current `origin/master`. After that, request a
  reread when a relevant rule changes and name the changed file and commit.
  Use `git show origin/master:AGENTS.md` and
  `git show origin/master:docs/parallel-work.md` when the lane branch is older.
  Repeat the final report requirements in delivery and review follow-up prompts.
- Reply in plain language to questions, acknowledgements, progress requests,
  and blockers. Use the [completed handoff template](#completed-handoff-template)
  only when delivering finished work for Gatekeeper review.
- One worktree and branch per issue, created from `origin/master` under the
  ignored `.worktrees/` (for example
  `git worktree add .worktrees/212-detection -b lane1/212-detection origin/master`).
  Use the issue worktree for changes. Leave other agents' worktrees alone.
  Once the assigned implementation is reviewed, merged and verified, the
  Gatekeeper removes that disposable worktree and frees the lane immediately.
- Rebase onto `origin/master` before delivering.
- Run `cargo fmt --all -- --check`, `cargo clippy --offline --all-features
  --all-targets -- -D warnings` and `cargo test --offline --all-features`, plus
  the same Clippy and tests in `crates/line6-devices` and for
  `tools/variax-probe` when they are touched. Report the test counts before and
  after.
- Check the GUI-only binary and test targets with
  `RUSTFLAGS='-D warnings' cargo check --offline --no-default-features --features gui --all-targets`.
- Commit locally with focused commits. **No push, no PR and no GitHub posts.**
  A Gatekeeper (Claude Code or Codex) reviews, tests the merge result,
  pushes it to `origin/master` and updates the issues (see AGENTS.md).
- At delivery, check the worktree for tracked changes, untracked files, and
  ignored files that need to be kept. Stop worktree-local builds or watchers
  you started and move your shell to a stable directory outside the worktree.
  The final report must name the absolute path of the worktree you used and
  explicitly confirm that you have left it and stopped worktree-local jobs.
  Include the branch, commit, test counts, what changed, and device impact.
  List local files to keep, including owner tools, evidence and private inputs,
  and any shared build path you used. If you cannot leave safely, report why so
  the Gatekeeper can keep the worktree.
- For review changes, return to the same worktree named by the Gatekeeper,
  then repeat the delivery check and report.
- Keep one active implementation assignment per lane. An issue left open for
  acceptance is not that assignment once its implementation has been
  reviewed, merged and verified. Target 30–60 minutes of agent time per
  issue; after two review rounds, propose a split.

## Herdr handoffs for Gatekeepers

Lanes leave completion reports in their own panes using the
[fixed handoff headings](#completed-handoff-template). The Gatekeeper's
watcher signals when a lane may have delivered a report. Nobody types
into the Gatekeeper pane. The Gatekeeper reads the full report in the lane's
pane and reviews its evidence independently. The Herdr Dispatcher is
disabled. Review authority, required checks, and owner permissions come
from `AGENTS.md`.
Apply the [mandatory merge and handoff checklist](../AGENTS.md#mandatory-gatekeeper-merge-and-handoff-checklist-303)
in the same coordination cycle.

- [ ] Verify the assigned issue and exact commit, and confirm the lane has
  left the worktree and stopped its jobs. Verify the lane's current
  location in Herdr and record departure in the handoff before merging.
- [ ] Complete exact-head review and the required offline merge checks.
  Verify the integrated commit on `origin/master`. Update each linked
  GitHub issue with its merge and verification. Close each issue manually
  once its acceptance criteria are verified. Record any remaining criteria
  on the issue and update the ledgers as applicable.
- [ ] Preserve required evidence and owner outputs, verify and report their
  new paths, and confirm removal of the disposable worktree using
  [Worktree cleanup after merge](#worktree-cleanup-after-merge).
- [ ] Record the verified merge commit and lane release in the issue and
  Gatekeeper handoff. Follow [Free lanes](#free-lanes) to send a fresh
  assignment in the same cycle and verify its receipt.
- [ ] Record the previous issue and merge commit, cleanup and release, and
  the next issue, lane, and receipt evidence in the
  Gatekeeper handoff. If a step is blocked, record the concrete blocker and
  next action in the handoff and report them before ending the cycle.

When the owner must decide, approve, or review something, pause that
dependent action and continue unrelated authorized reviews. Use the current
chat when the owner is available here and Owner Inbox when the owner is
traveling. Track acceptance and runtime decisions on the issue.
Keep GitHub open until its applicable acceptance criteria are verified.
Keep one active Gatekeeper. When replacing the Gatekeeper, carry over pending
work and open owner conversations, including any Owner Inbox threads. See the
[archived watcher runbook](guides/herdr-handoff.md) only to reconcile past deliveries.

### Watching for deliveries

From the repository, run `python3 scripts/herdr_wait_agents.py --prefix
variax-lane --prefix variax-grok`, or give explicit agent names or pane IDs.
Claude Code can run it as a background task and is notified on exit. Codex
can run it in the foreground with `--timeout` or in a split pane and read
that pane after it exits. An event signals that the Gatekeeper should read
the full lane report and independently review its evidence.

For a Gatekeeper handover, the outgoing Gatekeeper rewrites the handoff,
stops its own watchers, and releases the role with
`herdr agent rename "$HERDR_PANE_ID" --clear`. The incoming Gatekeeper reads
the handoff, then runs `herdr agent rename "$HERDR_PANE_ID" variax-gatekeeper`.
If the name is still held, ask the owner to resolve it. After taking the
name, start the watcher and read every lane and research pane once for
reports left during the handover.

## Free lanes

Check the lane when a delivery is reviewed. The lane is free, and its
disposable worktree is removed, as soon as the assigned implementation has
been reviewed, merged and verified on `origin/master`. Free the lane
immediately. Track acceptance, package acceptance, and later feedback
on the issue while the original lane takes another job. A Herdr idle or
completion badge is a signal to verify the delivery. The badge alone does
not free the lane or assign the next issue.

Incomplete or unmerged implementation reserves the lane and worktree unless
the owner explicitly approves parking. Record what remains, the concrete blocker, and the next action on
the issue and in the Gatekeeper handoff. Tell the owner before leaving that
work pending and continue work within the approved scope.

As part of the same merge cycle, consult the active project assignments
and select one current open canonical issue whose remaining implementation
fits an eligible free lane. Check its live description, acceptance criteria,
recent decisions, current `origin/master`, dependencies, and other active
assignments. Correct stale criteria on GitHub before sending. Give each lane
at most one active implementation assignment. The implementation starts from
current `origin/master` in a fresh disposable worktree.

Verify the repository and named lane in Herdr. Confirm the lane has left
the issue worktree before sending `/new` by itself. Confirm the lane has
opened a fresh chat before sending the assignment directly. Record the issue,
lane, and receipt evidence in the handoff. Use the lane's acknowledgment or visible work on the assigned
issue as receipt evidence. Reconcile an uncertain send in the exact chat
before retrying. If no eligible issue is ready, the lane cannot receive
the message, or receipt cannot be verified, record
the concrete blocker and next action in the Gatekeeper handoff and report
them in the same cycle.

## Completed handoff template

Use these exact Markdown headings in this order for a completed delivery. Keep
each heading even if a section is empty. Write `None` or `Not applicable` as
appropriate. Use bullets, tables, and fenced command blocks within sections
when they help. Put recommendations under Remaining work.

```markdown
## Lane #<number>

### Result

- Issue, branch, commit, and what changed.

### Verification

- Checks performed, results and test counts, and any device activity.

### Remaining work

- Pending verification, blockers, or recommendations.

### Worktree handoff

- Absolute worktree path.
- Confirmation that you left it and stopped worktree-local jobs, or why you could not.
- Local files to keep and any shared build paths in use.
```

## Worktree cleanup after merge

Aim for about five implementation worktrees, one per active lane. A temporary
hardware test or review can require an additional checkout. Review existing
checkouts against their GitHub issues and current assignments. For each, check
whether the delivered commit is on verified `origin/master`. For a branch that
has not merged, compare its unique changes and source conflicts with current
work. Keep meaningful work for review. Retire a clean, superseded experiment
only after confirming it has no remaining purpose and preserving its branch.
An open issue awaiting feedback, package acceptance, or a hardware test does
not by itself need an implementation checkout. Once the assigned
implementation is on verified `origin/master`, remove that disposable
worktree and free its lane immediately. Track pending acceptance on the
issue. Incomplete or unmerged
implementation still reserves its lane and worktree.

Confirm the lane has left and no shell, build, watcher or other process is
using the worktree or its build path. Review tracked, untracked, and ignored
files. Keep a checkout whose implementation is incomplete or unmerged. Also
keep active, genuinely unfinished and protected hardware-test checkouts. Before
removing any other checkout, including the disposable worktree of a reviewed,
merged and verified implementation, sort a dirty tree. Move required private
evidence and owner-requested outputs to a stable, ignored directory under
`backups/` in the main checkout. Verify the files and report their new paths.
Discard rebuildable output, obsolete test binaries and checkout-only scratch
files. Shared build caches belong under the main checkout's ignored
`target/shared-builds/` directory.
For an old borrowed cache, stop its users, move only the cache they still
need, and tell them the new path before retiring the old checkout.

From outside the worktree, remove one verified worktree at a time with
`git worktree remove <validated-worktree-path>`, without force. For the
disposable worktree of an implementation that has been reviewed, merged and
verified, do this as soon as the lane has left and nothing is using it. If Git refuses, investigate
the reason and retry only after resolving it. Keep the branch and confirm the
worktree is gone from `git worktree list`.

## Boundaries

AGENTS.md governs hardware, gates and private data. In short: agents never run
the device tools or open USB, MIDI or audio devices; tests use fake transports
and injected sources and never read real `/proc` or `/sys`. Community members with supported
hardware can run the test cards under the existing disclaimer. Vendor packages, binaries, decompiled code, firmware, captures
and user data stay local and ignored. The UI art exception in AGENTS.md applies
to lane 2's `assets/ui/` only.

## Builds and scratch space

Use one stable `CARGO_TARGET_DIR` per build lane under the main checkout's
`target/shared-builds/`, for example `target/shared-builds/lane3`. Reuse it
across that lane's issues. Research lanes can omit a cache until they need
Cargo. Never copy a cache between worktrees or build into another issue
worktree. Report legacy cache dependencies so they can be moved after their
users have stopped.

Routine development and test builds use line-table debug information for
source locations in backtraces. Use `cargo build --profile debugging` or
`cargo test --profile debugging` for a debugger that needs full symbols.
Gatekeeper merge checks use `target/shared-builds/gatekeeper` with
`CARGO_INCREMENTAL=0`. Lane builds may keep incremental compilation for
repeated local work. Keep hardware-test executables and required reports in an
ignored release or evidence folder under `backups/`. Check for active Cargo
jobs before clearing any cache.

Do not build full copies of the project under `/tmp`. It is a
30 GB RAM disk shared by every agent, and a full link there crashed `rust-lld`
with SIGBUS on 2026-11-24 when it filled up. Delete your own scratch copies when
you finish.
