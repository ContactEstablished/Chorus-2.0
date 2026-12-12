# P19 — Project Coordinator: roadmap

Status: **proposed** 2026-12-12 (D142). Not started. This replaces the idea that sessions in a project
should "share memory" (Engram, parked): in Claude's redesigned Projects, threads know about each
other because **one coordinator holds the context and steers them**, not because they share a memory.

## 1. What Claude does, as of 2026-12-12

Sources: [Projects](https://code.claude.com/docs/en/claude-projects) (public beta),
[agent teams](https://code.claude.com/docs/en/agent-teams), [subagents](https://code.claude.com/docs/en/sub-agents),
[agent view](https://code.claude.com/docs/en/agent-view), [hooks](https://code.claude.com/docs/en/hooks),
[cross-session messaging](https://code.claude.com/docs/en/cross-session-messaging),
[memory](https://code.claude.com/docs/en/memory). Re-check before building; these move fast.

**Claude Projects (claude.ai/code, desktop Code tab, mobile; cloud only)**
- A project is **one conversation, the coordinator**. For each message it answers in place, sends the
  work to an existing thread in that area, or starts a new thread. Suggested threads can wait for the
  user's go-ahead. Limits such as "at most two threads" are instructions to it, not enforced caps.
- Each **thread** is its own session with its own context, on its own branch. Threads don't share a
  conversation. Every thread gets the project instructions (≤16,000 characters), project memory
  (`MEMORY.md`, read at start), each repo's `CLAUDE.md`, the **Context** files and the account's skills.
- A thread **reports back when it finishes**; the coordinator "sees what threads report back, not every
  step". The Overview groups threads: Ready for review, Waiting on you, Working, Landing, Idle, Resolved.
- The user can **steer one thread** in its own box, answer its permission prompts, or stop it.
- Changes to instructions or context reach **new** threads, not running ones. Pushing a change ("the
  launch moved to 21 December") to running threads is the coordinator messaging each of them.
- Settings: **Coordinator model**; **Threads model and effort**. A **Usage** tab shows tokens by thread.
  **Scheduled tasks** belong to the project.

**Claude Code's local mechanisms, and why Chorus doesn't adopt them as the coordinator**

| Mechanism | What it is | Fit for Chorus |
|---|---|---|
| Agent teams (experimental, `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS=1`) | A lead plus named teammates, a shared task list, mailboxes in `~/.claude/teams/`, hooks `TeammateIdle`/`TaskCreated`/`TaskCompleted` | Poor. In-process teammates share the lead's terminal, so their output is mixed in one PTY. Split panes need tmux or iTerm2, which native Windows doesn't have. The team files are not a stable contract. One team per session |
| Subagents (`.claude/agents/*.md`: `model`, `effort`, `tools`, `isolation: worktree`…) | Workers inside one session that report only to their caller | Good for work *inside* a thread. Not visible as sessions. `SubagentStart`/`SubagentStop` hooks could show them (C5) |
| Background sessions (`claude --bg`, `claude agents --json`) | Claude's own daemon runs sessions | Conflicts with "the back end owns sessions" and Job Objects |
| Cross-session messaging (`ListAgents`, `SendMessage`) | Plain-text messages between local sessions over a named pipe | Possible transport later. Chorus's own delivery already does this, with state |
| Workflows, Managed Agents | Scripted fan-out; hosted multi-agent API | Not interactive or not local |

**Conclusion:** mirror **Claude Projects' model** (one coordinator conversation, threads as full
sessions, reports, steering, per-role models, usage, schedules) and build it on Chorus's own parts.
Chorus already has nearly all of them:

| Claude Projects | Chorus today |
|---|---|
| Thread = its own session on its own branch | A session in a worktree (P5) |
| Thread state | Hooks to `/hook/{session}` (D36); Overview groups (P4); Friendly view (P6) |
| Coordinator's tools | Per-session MCP server at `/mcp/session/{session}`, authorised by the session's hook token, passed with `--mcp-config` (D135, `maus_send` today) |
| Message a running thread | Queued instructions, delivered at the next pause (P6) |
| Context tab, project instructions | Notes, injected with `--append-system-prompt-file` (D17, P8) |
| Models per role | Bots: agent, model, effort, permissions (P8) |
| Usage | `turn_usage` (0025); the Usage screen is P11, on hold |
| Scheduled tasks | Automations (D34) |
| Project memory | Claude Code's auto memory (D142), verified in C0 |

Where Chorus goes further than Claude: threads run locally against the real folder, can later be Codex
or opencode, and limits are **enforced**, not just suggested.

## 2. Shape

- **One standing coordinator per project.** It is a Claude Code session with role `coordinator`,
  started from the project's coordinator Bot in the project's folder and resumed with `--resume`, so
  the project *is* that conversation. It plans and delegates. By default it doesn't edit files: its
  permissions allow reading plus Chorus's tools (decision Q1).
- **Threads** are ordinary Chorus sessions with role `thread` and a `coordinator_id`, each in its own
  worktree, started from the project's thread Bot. Everything that works for a session today (Raw,
  Friendly, approvals, restart, close, diff summary) works for a thread.
- **Coordinator tools**, served on the coordinator session's existing MCP route and only for that role:
  - `start_thread(title, brief, model?, effort?)`: when "ask before starting threads" is on, this creates
    a *suggested* thread card and returns "waiting for approval"
  - `list_threads()`: id, title, state, age, last report headline
  - `read_thread(id)`: state, latest report, diff summary, open question if any
  - `send_to_thread(id, text)`: queued and delivered at the thread's next pause, persisted and scrubbed
  - `stop_thread(id)`
  
  Inputs are validated at the Rust boundary: the thread belongs to this coordinator, text sizes are
  bounded, and the caps are checked.
- **Reports back.** When a thread's turn ends (Stop hook) and it isn't waiting on the user, Chorus
  composes a report: the final assistant message, the diff summary and the state. Chorus persists it,
  scrubs it, and delivers it to the coordinator as a queued message. The coordinator sees reports, not
  every step, as in Claude.
- **States** mirror Claude's names on top of Chorus's attention model: Suggested, Working, Waiting on
  you, Ready for review (finished with changes), Idle, Resolved (closed or merged). Merging stays a user
  action in the existing worktree panel; "Landing" waits until Chorus has a merge flow.
- **Guards, enforced:** maximum concurrent threads per project (default 3), an optional token budget
  per coordinator run, and "ask before starting threads" (default on). Hitting a guard is shown in the
  UI and returned to the coordinator as a tool error, never silent.
- **Pure logic** goes in `chorus-core::coordinator`: tool argument parsing and validation, cap checks,
  report composition, the state mapping, and the coordinator's standing instructions. IO and wiring go
  in `src-tauri`.

## 3. Phases

Each phase is done when its exit criteria are **seen working in the real app**.

### C0 — Prerequisites and verification
1. **Engram removal shipped.** Run `engram disable <12 folders> --worktrees --yes`, then install 0.2.1.
   Exit: the app opens the existing database (migration 0035 applied), projects are intact, and no
   project dialog mentions Engram.
2. **Built-in memory verified in Chorus-launched sessions** (Claude Code 2.1.330). Record the results
   in LESSONS:
   - **T1 basic:** in a Chorus Claude session, ask it to "remember that the test word is heron". A file
     appears under `~/.claude/projects/<repo-key>/memory/` and `MEMORY.md` links it. A *new* Chorus
     session in the same project answers "what is the test word?" without searching.
   - **T2 worktrees:** a session in a Chorus worktree (`.chorus2/…`) of the same repo sees heron. The docs
     say memory is keyed on the git repository, but `~/.claude/projects` already holds a separate
     folder for a Chorus worktree (`P--Projects-ContactEstablished--chorus2-chorus-2-0-a6ae464a`), so
     this is an open question. If worktrees don't share memory, threads won't either, and C1 must fix it.
   - **T3 path aliases:** memory is keyed by the repo's absolute path. This repo's memories (4 files)
     sit under `C--Projects-ContactEstablished-Chorus-2-0` from when it lived on `C:\Projects`. Sessions
     at `P:\Projects\…` get an empty folder, so moving a project orphans its memory. Decide whether
     Chorus warns about this, or offers to move the memory, when a project's folder changes.
   - **T4 environment:** Chorus's allow-list environment (L13) passes `USERPROFILE`. Confirm a session
     has no `CLAUDE_CODE_DISABLE_AUTO_MEMORY`, `CLAUDE_CODE_SIMPLE` or `--bare`, and that `/memory`
     shows auto memory on.
   - **T5 concurrency:** two sessions open at once; memory written in one is visible to a session
     started *after* (not mid-session in the other; only `MEMORY.md` is read at start).
   - **T6 negative:** with auto memory switched off in `/memory`, Chorus shows that memory is off for
     that project (fail visible) instead of implying it works.
3. **Spike: can the coordinator drive tools reliably?** Use a throwaway MCP tool set on
   `/mcp/session/{id}` and a standing instruction. Check that Claude Code 2.1.330 calls `start_thread`
   for a two-part brief, that a report delivered as a queued message is read and acted on, and that
   `send_to_thread` to two threads reaches both. Write it up in `_docs/spikes/`.

### C1 — Threads in the back end
- Migration: `sessions.role` (`session`/`coordinator`/`thread`), `sessions.coordinator_id`, a
  `thread_reports` table, and per-project coordinator settings.
- Coordinator tools on the session MCP route; thread start from a Bot into a new worktree;
  report-on-Stop delivered to the coordinator; caps and budget.
- Unit tests in `chorus-core` for validation, caps, report composition and the state mapping.
- Exit: from a coordinator session in the Raw view, one prompt ("build A, B and C") starts three
  threads in three worktrees. Each one's finish reaches the coordinator as a report. One
  `send_to_thread` change reaches all three. A fourth thread is refused with a visible reason.

### C2 — The project as a conversation (UI)
- A Project view: the coordinator in the Friendly view, a threads rail with the states above, and
  suggested-thread cards with Start and Dismiss.
- Clicking a thread opens it to steer directly (an existing session view). Threads appear on the
  Overview grouped under their project.
- Exit: the brief → three threads → change one detail → all three updated loop, done entirely in the
  Project view, with one thread steered on its own without affecting the others.

### C3 — Models, limits and usage
- Project settings: coordinator Bot, thread Bot, model and effort for each (default: coordinator on the
  strongest Claude model at high effort, threads on Sonnet at low effort), max threads, ask before
  starting, and budget.
- A thin slice of P11: tokens per project, per coordinator run and per thread, from `turn_usage`.
  Subscription turns show tokens, not dollars (as D140).
- Exit: changing the thread model affects only new threads (as in Claude), and the usage numbers
  match the sessions' own totals.

### C4 — Context
- A Context panel per project showing what every thread inherits: Notes, the repo's `CLAUDE.md`, and
  auto memory's `MEMORY.md` (read-only, with "open folder"). Anything missing or switched off is shown
  with the reason.
- Notes can reference a file or folder outside the repo, injected by path with a size cap.
- Exit: a file added to Context is used by a thread started afterwards without being named in the
  brief.

### C5 — Later
- Codex and opencode threads (their event channels exist; check reports through each one).
- The coordinator proposes an Automation ("every Monday…"), which the user approves.
- Subagent visibility inside a thread, through `SubagentStart`/`SubagentStop` hooks.

## 4. Decisions for Matthew before C1

| # | Question | Recommendation |
|---|---|---|
| Q1 | May the coordinator edit files, or only plan and delegate? | Delegate only (read plus Chorus tools). It keeps the main checkout clean and matches Claude's coordinator |
| Q2 | One standing coordinator per project, or a new coordinator per piece of work? | One standing per project, resumed, as in Claude. "New conversation" can come later |
| Q3 | Ask before starting threads by default? | Yes while it's new; turn it off per project once trusted |
| Q4 | Default max threads and budget? | 3 threads; no budget by default, but usage always shown |
| Q5 | Claude-only threads first? | Yes. Codex and opencode in C5 |

## 5. Not in scope
- Running with the laptop shut (cloud). Chorus is local-first; use Claude's cloud Projects for that.
- The loop (P15) is not a dependency and is not reused here. If the coordinator proves itself, the
  loop could later become "a coordinator with a roadmap", but that is a separate decision.
- Shared memory between sessions beyond Claude Code's own auto memory (Engram stays parked, D142).
