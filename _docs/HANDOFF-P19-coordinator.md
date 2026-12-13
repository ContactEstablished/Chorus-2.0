# P19 — Coordinator first: roadmap

Status: **proposed** 2026-12-12 (D142, D143). Not started.

**The goal (Matthew, 2026-12-12).** Unless told otherwise, every session Matthew starts in Chorus is a
conversation with a **coordinator**. The coordinator does no hands-on work itself. Agents it starts and
manages do the work and report back to it. It verifies each piece and sends it back for rework (to the
same agent or a new one) until it is satisfied, or until 5 attempts, when it asks Matthew whether to
carry on. Matthew sees all of this **as it happens, visually**: how many agents are running, what each
one is doing, how far along it is, and when the coordinator is verifying. Each turn ends with a summary,
high-level first and then in detail. Chorus should stop feeling like a long chain of messages.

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
| Project memory | Claude Code's auto memory, shared by worktrees (D142, L90) |

Where Chorus goes further than Claude: threads run locally against the real folder, can later be Codex
or opencode, and limits are **enforced**, not just suggested.

## 2. Shape

### Sessions
- **New session starts a coordinator by default.** It is a Claude Code session with role
  `coordinator`, started from the coordinator Bot. New session keeps a **Direct** choice for today's
  plain session, and Bots, Automations and the loop keep starting direct sessions unless they say
  otherwise. Each coordinator session is its own piece of work (there isn't one per project); Resume
  continues it.
- **Delegate only (Q1, decided).** The coordinator may read (Read, Grep, Glob) and use Chorus's
  tools. It has no edit and no shell tools. It answers questions itself ("what does this function
  do?"), because answering isn't work; anything that changes files goes to an agent.
- **Agents are full Chorus sessions,** not Claude Code's in-process subagents. Each runs in its own
  worktree, started from the worker Bot, with role `worker` and a `coordinator_id`. That is what makes
  them visible and steerable: each has its own state from hooks, its own checklist, Raw and Friendly
  views, approvals and a diff. Claude's subagents report only to their caller and can't be seen or
  steered (§1).

### Assignments: what Chorus tracks
An **assignment** is one piece of work the coordinator hands out: a one-line summary (shown on the
board), the brief, the agent working on it, its state, the attempt number and every review verdict.

```
Proposed ──(you: Start)──▶ Working ──(agent's turn ends)──▶ Reported ──▶ Verifying
                              ▲                                              │
                              └──── Rework (attempt n+1, same or new agent) ◀┤
                                                                              ├──▶ Accepted
           after attempt 5: Needs you ── Continue / Stop / I'll take it ◀────┘
```

- **Proposed** waits for your go-ahead (Q3, decided: ask first). The board shows proposals as cards
  with **Start**, **Start all** and **Dismiss**, so a five-part plan is one click, not five.
- **Chorus enforces the attempt limit, not the coordinator's good intentions.** A rework past attempt
  5 is refused by the tool. The assignment goes to **Needs you** with **Continue** (5 more),
  **Stop** or **I'll take it** (it becomes a direct session). The coordinator is told why.
- An agent that stops to ask a question or needs an approval shows **Waiting on you** on its card,
  and the coordinator is told it is waiting rather than finished.

### The coordinator's tools
Served on the coordinator session's existing MCP route (`/mcp/session/{id}`), for that role only.
Every input is validated at the Rust boundary (the assignment is this coordinator's, sizes are
bounded, caps are checked), and every text sent to an agent is persisted and scrubbed.

| Tool | Does |
|---|---|
| `propose(summary, brief)` | Creates an assignment in Proposed (or Working, if ask-first is off for the project) |
| `status()` | Every assignment: state, agent, progress, attempt, latest report headline |
| `read_report(id)` | The latest report: the agent's final message, diff summary, checklist and checks |
| `run_checks(id)` | Chorus runs the project's checks in the agent's worktree (P15's check runner and error signatures) and returns pass/fail with the tail of the output |
| `begin_review(id)` / `accept(id, note)` / `rework(id, reasons, new_agent?)` | The verification steps. They drive the board, and `rework` queues the reasons to the agent, or starts a new one with the brief plus the reasons |
| `message(id, text)` | Steers a working agent (delivered at its next pause) |
| `stop(id)` | Stops an agent |
| `finish_turn(headline, details)` | The end-of-turn summary (below) |

**Reports.** When a worker's turn ends and it isn't waiting on you, Chorus composes the report (final
message, diff summary, checklist, state), persists and scrubs it, and delivers it to the coordinator
as a queued message. The coordinator sees reports, not every step, as in Claude.

**End-of-turn summary.** The coordinator ends each turn by calling `finish_turn`. A Stop hook on the
coordinator blocks the turn from ending once if it hasn't (spike C0 confirms Claude Code 2.1.330 honours
this). Chorus shows it as a summary card: the headline points first, then the details, collapsed.

### What you see: the Coordinator board
The coordinator session's main view is a **board**, with the conversation beside it, not the other
way round.
- **Header:** "3 agents working · 1 verifying · 1 waiting on you" and an overall progress bar.
- **One card per assignment:** the summary, the agent's name and model, a state chip, a progress bar
  with "4 of 7 steps", attempt "2 of 5" when it's above 1, and, while Verifying, the review's live steps
  (checks running, then passed or failed, then the verdict).
- **Percent complete comes from a structured channel:** the agent's own checklist (TodoWrite and
  TaskCreate/TaskUpdate, which `progress.rs` already reads from hooks). The worker Bot's standing
  instructions tell agents to keep one. An agent with no checklist shows **No plan yet**, never a guessed
  number (fail visible). The overall bar counts accepted assignments as 100% and the rest by their
  checklists.
- A card opens that agent's session, to watch it or steer it directly.
- Summary cards from `finish_turn` sit in the conversation. Proposal and Needs-you cards sit on the board.
- Overview shows a coordinator as one card with its agents folded inside, not N separate sessions.

### Guards (enforced, shown, never silent)
At most 3 agents working at once per coordinator (a project setting), 5 attempts per assignment, ask
before starting (default on), and an optional token budget. Hitting one is shown on the board and
returned to the coordinator as a tool error.

### Where code goes
`chorus-core::coordinator`: assignment state machine, tool parsing and validation, caps, report and
summary composition, progress arithmetic, standing instructions. `src-tauri`: the tools on the MCP
route, starting workers, report delivery, check runs, the Stop hook, persistence. The UI only shows
state and sends your choices.

## 3. Phases

Each phase is done when its exit criteria are **seen working in the real app**.

### C0 — Prerequisites and spike
1. **Engram removal**: done 2026-12-12 (0.2.1 built; `engram disable` run on 12 folders). Install 0.2.1.
2. **Built-in memory**: T1, T2 and T4 passed (L90). T5 (two sessions at once) is low risk. T6 (memory
   switched off is shown) moves to C4.
3. **Spike: done 2026-12-12, passed** ([spikes/P19.md](spikes/P19.md)). Run headless against a
   throwaway MCP server rather than a dev build. Findings that change C1 are in its "What C1 takes" list.
   Original plan: It checks that
   Claude Code 2.1.330 as a coordinator:
   - turns a three-part brief into three `propose` calls instead of doing the work;
   - acts on a report delivered as a queued message: reviews it, calls `run_checks`, and accepts or
     sends it back;
   - calls `finish_turn`, and is blocked once by the Stop hook when it forgets;
   - respects being refused at attempt 6 and asks the user instead.
   It also checks that a worker keeps a TodoWrite checklist when its instructions ask it to, so the
   progress bar has something to show.

### C1 — Assignments in the back end
**Status 2026-12-12: built on `feat/p19-c1`, not yet seen working in the real app.** Back end complete
(migration 0036, `chorus_core::coordinator`, `src-tauri/src/coordinator/`), plus three small front-end
pieces so it can be tried: a Coordinator option in New session (Claude Code), a plain assignments panel
in a coordinator's session (C2 replaces it with the board), and Settings → Projects → Checks. Changes
from the plan below: checks are per project and set only by the user (`project_checks`, D145); rework
to a running agent is queued for its next pause, otherwise a new agent starts in a new worktree; a
report reaches a stopped coordinator as a summary row instead (fail visible).

- Migration: `sessions.role` (`direct`/`coordinator`/`worker`), `sessions.coordinator_id`;
  `assignments` (summary, brief, state, attempt, worker session); `assignment_events` (every state
  change, report and verdict, for the board and history).
- The tools, workers in worktrees, report delivery, the attempt limit, check runs, `finish_turn` and
  its Stop hook. Unit tests in `chorus-core` for the state machine, limits, validation and progress.
- Exit: from a coordinator in the Raw view, "build A, B and C" gives three proposals. Starting them
  runs three agents in three worktrees. Each report is verified with checks, one is sent back and then
  accepted, an assignment forced to fail reaches Needs you after 5 attempts, and the turn ends with a
  summary.

### C2 — The board, and coordinator first by default
- The Coordinator board, proposal and Needs-you cards, summary cards, Overview folding, and New
  session defaulting to a coordinator (with Direct beside it).
- Design it to the calmer UI direction (P20 below) from the start: the board is the main view, and
  the message thread is secondary.
- Exit: the C1 scenario followed entirely from the board without opening Raw. You can tell at a
  glance how many agents are running, what each is doing, how far along it is and what is being
  verified, and you can steer one agent directly.

### C3 — Models, limits and usage
- Coordinator Bot and worker Bot, with model and effort for each (default: coordinator on the strongest
  Claude model at high effort, workers on Sonnet at low effort), max agents, ask-first, and budget.
- Tokens per coordinator, per assignment and per agent, from `turn_usage` (a thin slice of P11).
  Coordinator first multiplies token use, so this is on the board's header, not hidden in settings.
- Exit: changing the worker model affects only new agents, and the usage numbers match the sessions'
  own totals.

### C4 — Context
- A Context panel showing what every agent inherits: Notes, `CLAUDE.md`, and auto memory's `MEMORY.md`
  (with T6: anything switched off is shown with the reason). Notes can reference files outside the repo.
- Exit: a file added to Context is used by an agent started afterwards without being named in its brief.

### C5 — Later
Codex and opencode agents; the coordinator proposing Automations; subagents inside an agent shown
through `SubagentStart`/`SubagentStop` hooks; a merge flow for accepted work.

## 4. Decisions

| # | Question | Answer |
|---|---|---|
| Q1 | May the coordinator edit files? | **No: delegate only** (Matthew, 2026-12-12). It reads and verifies through Chorus's tools |
| Q2 | One standing coordinator per project? | **No: every new session is its own coordinator** (follows from coordinator first) |
| Q3 | Ask before starting agents? | **Yes, by default** (Matthew, 2026-12-12), with Start all |
| Q4 | Limits | 3 agents working at once, 5 attempts then ask (Matthew), no default budget but usage always shown |
| Q5 | Claude-only agents first? | **Yes** (Matthew, 2026-12-12); Codex and opencode in C5 |
| Q6 | Agents as Chorus sessions rather than Claude's subagents? | **Yes: full Chorus sessions in their own worktrees** (Matthew, 2026-12-12) |
| Q7 | Percent from the agent's own checklist, "No plan yet" otherwise? | **Yes** (Matthew, 2026-12-12) |

## 5. Next, separately: P20 — a calmer Chorus
Matthew, 2026-12-12: there is too much going on in Chorus's UI. Simplify it and remove distractions so
the focus is on what the models are doing and how they interact. Not planned yet. Start with an audit of
every screen and panel (keep, merge, hide or remove) before C2's board is built, so the board lands in
the simpler layout instead of being added to the clutter.

## 6. Not in scope
- Running with the laptop shut (cloud). Chorus is local-first; use Claude's cloud Projects for that.
- The loop (P15) is not a dependency. Its check runner is reused, nothing else.
- Shared memory between sessions beyond Claude Code's own auto memory (Engram stays parked, D142).

## 7. Target design (mockups, 2026-12-12)
Six mockups drawn from this roadmap are in `_docs/design/mockups/` (`p19-01-board` to `p19-06-conversation`).
They are the visual target for C2. **Default layout is `p19-05-side-panel`** (board on the left,
conversation in a narrow column); the layout switches to `p19-06-conversation` (assignment strip on top)
when the window is narrow. Changes to make when building from them:

1. **Claude only in v1.** The mockups show Codex, Gemini and GPT models. Build the chips for Claude agents
   with real model names; the chip layout stays agent-neutral for later.
2. **Header counts must equal the cards.** Working, verifying, needs you and proposed are counted once each
   and add up to the number of unfinished cards.
3. **Approve shows the exact action** (command or file), never just "Allow writes to staging?".
4. **Start all** appears only with two or more proposals.
5. **No file path on a card.** Show "N files changed"; the list lives in Details.
6. **Header also carries** token usage (C3) and the agents-at-once limit ("2 of 3 agents").
7. **Overall bar** says how many assignments have no plan ("14 of 22 steps · 1 without a plan").
8. **Add what the mockups lack:** the coordinator thinking state, the Details panel, and Direct beside
   Coordinator on New session.
9. **One summary per session:** coordinators use `finish_turn`; direct sessions keep the narrator;
   workers get neither (A6).
