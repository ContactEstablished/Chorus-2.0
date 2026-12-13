# P20 — A calmer Chorus: screen audit

2026-12-12. Inputs: a code inventory of every surface (`src/app`, `src/shell`, `src/views`, `src/components`)
and a capture of the session screen in 0.2.1 (not committed). Status: **proposal for Matthew**. Nothing
changed yet.

**The goal.** Matthew: "there's just a lot going on … simplify and reduce distractions so that I can
focus more on what the models are doing and how they're interacting with one another." P19 makes the
coordinator board the main thing to look at, so this audit also clears space for it.

## 1. What the audit found

**The UI tells you the same thing many times.** On one session screen, while an agent works:

| Fact | Where it appears at once |
|---|---|
| "Working" | Header pill, Progress panel pill, turn divider ("In progress"), turn rail ("Working · 4 notes"), glance bar ("Now: The agent is working…"), hint under the composer ("The agent is working. Queue this…"), readiness box in Details. **Seven** |
| Session name | Strip tab, header, Progress panel title |
| Now / next | Progress panel ("Now: …"), glance bar ("Now …", Next chips), readiness box, card on Overview. Four sources that can disagree |
| Needs-you count | Rail Overview badge (7), bell (8, a different count: unread notifications), status bar ("7 need you"), Overview headline and pill, fleet strip, tray, taskbar. **Three different numbers on screen** |
| Folder, model, project | Header, Details facts, card, Sessions row |

**The Progress panel's bar is full while the work isn't.** A bar that doesn't mean "how far along"
teaches you to ignore bars, which is the opposite of what P19 needs.

**Everything is visible all the time.** 11 rail items, the projects list, a title bar with 3 controls,
a status bar with 6 facts, a session header with 10 controls, a pinned Progress panel, a glance bar,
a composer with two hint lines and two folds, and a Details panel with 5 sections.

**Some UI belongs to features that are off, paused or dead:**
- **Settings → Phone** (Telegram): switched off since D129.
- **Loop**: has a full rail item and 871 lines, but P15 is paused, and you said not to put stock in it.
- **"Phone:" checkbox** in the Loop editor: also Telegram.
- **`PhasePlaceholder.vue`**: nothing uses it.
- **Gemini and Aider agent tiles**: P14 is on hold, and their real turns are unverified.

**Things you can do from several places:**
- New project: 6 entry points.
- Manage a project: the rail menu and Settings → Projects.
- Away: the title bar, tray and Settings.
- Group by: Overview, Settings and the palette.
- Narrator on/off: the panel and Settings.

Several entry points are fine for actions (palette plus a button). Two full editors for the same thing are not.

## 2. Principles

1. **The screen is for watching agents work.** Anything that isn't the agents' work is one click away, not on screen.
2. **Say each fact once per screen,** in the place you'd look for it. Status lives in one pill.
3. **One attention number** in the app (Overview's badge). The tray and taskbar may repeat it outside the app.
4. **Only show a bar or percentage when it measures progress** (P19 Q7).
5. **Off, paused or unverified features leave the main UI.** Fail visible still applies: where they're
   kept, say why, in Settings.
6. **Configuration lives in Settings or a menu,** not on the work screens.

## 3. Proposal, screen by screen

Verdicts: **Keep**, **Merge** (into another surface), **Menu** (behind a ⋯ or a click), **Settings**, **Remove**.

### Rail (always visible)
| Item | Verdict |
|---|---|
| New session | Keep: the one primary button |
| New project | Remove the button. The Projects heading gets a **+** |
| Overview | Keep. It becomes "Home" once P19 lands, showing coordinators with their agents folded inside |
| Sessions | **Merge into Overview** as a List / Cards / Grid switch with search. Two lists of the same sessions is one too many |
| Bots, Automations, Notes, Documents | **Merge into one "Library" item** with four tabs. They're set up occasionally, not watched. In P19 C4, Notes also appears as each project's Context |
| Council | Keep, below a divider |
| Loop | **Remove from the rail** while P15 is paused. Reachable from the palette; back when P15 resumes |
| Settings | Keep, at the bottom |
| Projects list | Keep: name, colour, one attention dot. Drop the session count beside each one |

The rail goes from 11 items to 6: New session, Home, Library, Council, Settings, and Projects.

### Title bar and status bar (always visible)
| Item | Verdict |
|---|---|
| Search / command (Ctrl K) | Keep |
| Notification bell | Keep, but with **no number**: a dot when there's something unread. The number lives on Home |
| At desk / Away pill | **Menu**: move into the bell's panel, and keep it in the tray. It only matters when you're leaving |
| Status bar | **Remove**, except as a problem bar: "Back end not answering", or zoom not at 100% with Reset. Session counts duplicate Home; version and data folder move to Settings → About |

### Session screen
| Item | Verdict |
|---|---|
| Strip of sibling sessions | Keep. In P19 it becomes the coordinator's agents |
| Header | Keep only: back, agent logo, name, project chip, **the** status pill, Friendly/Raw, Details toggle |
| Path, @address, provider/model | **Details** panel (already in Facts) |
| Export, Lock, Restart, Close | **Menu** (⋯), except Close, which stays as an icon |
| "Add a note on what this session is for…" | Show only when there is a note; adding one is in the ⋯ menu |
| Progress panel | Keep, but one line by default: steps done of total, with the bar **only when there's a checklist** (principle 4); no name, no status pill. In P19, a coordinator's version of this space is the board |
| Turn divider | Time and duration; the end state only once the turn has ended (the header says it's working) |
| "What it did" fold | Keep |
| Glance bar ("Now …" + Next chips) | **Merge** with the Progress line: one "Now" for the session, and the Next chips beside the composer |
| Composer hints ("The agent is working. Queue…", Open Raw) | **Remove.** Queue and Send say what they do; Raw is in the header |
| "Recent delivery status" | **Details** panel |
| Details panel | Hidden by default. It keeps Facts and the prompt list. "Friendly capabilities" and "Fleet addresses" (diagnostics) move to a collapsed Diagnostics section at its foot |

### Home (today's Overview)
| Item | Verdict |
|---|---|
| Headline "N need you · N working · N total" | Keep. It's the one place for counts |
| Status pills with counts | Keep the pills, drop their counts (the headline has them) |
| Project chips | **Remove.** The rail's projects list does this |
| Group by | Keep on the page; remove it from Settings and the palette |
| Cards | Keep. In P19 a coordinator card shows its agents' bars inside |

### Settings
| Section | Verdict |
|---|---|
| Appearance, Projects, Providers, Keys and lock, Agents | Keep |
| Routing (five panels) | Keep, but move under an **Advanced** heading |
| Narrator | **Decide with P19** (below) |
| Council, MausBot | Keep |
| Phone (Telegram) | **Remove**, with the Loop's Phone checkbox. D129 kept the switch; nothing has used it since |
| Projects → project rows | Keep this as the **one** project editor; the rail's ⋯ menu offers Edit (opening it), Hide and Hand to MausBot |
| New: About | Version, data folder, dev badge |

### Outside the window
| Item | Verdict |
|---|---|
| Tray badge, taskbar count | Keep |
| Fleet strip | Keep, but **off by default** for new installs. It repeats Home for people who want it on top |
| Splash | Keep, **off by default** |

## 4. What the session screen would look like

```
┌ Chorus ───────────────────────────────────────────────────────────────── 🔍 Ctrl K   • ─ □ ✕ ┐
│ + New session │  ‹  ✳ Hazel   ■ Chorus            ● Working      Friendly | Raw   ⋯  ▯   ✕ │
│ ⌂ Home     7  │ ───────────────────────────────────────────────────────────────────────────  │
│ ▤ Library     │  4 of 7 steps ▓▓▓▓▓▓▓░░░░░  Now: running the store tests · 40 s              │
│ ⚖ Council     │ ───────────────────────────────────────────────────────────────────────────  │
│ ⚙ Settings    │                                         ┌ 1 - yes, agents are full… ┐       │
│               │                                         └───────────────────────────┘       │
│ PROJECTS    + │  │ What it did · 4 notes · 40 tool calls                                     │
│ ■ Chorus    • │  ✳ Reply …                                                                  │
│ ■ Vagus       │                                                                              │
│ ■ MyNotch     │  + Review   + Continue                                                       │
│ …             │  ┌──────────────────────────────────────────────────────────── Queue  Send ┐ │
│               │  │ Message the agent…                                         Attach        │ │
└───────────────┴──────────────────────────────────────────────────────────────────────────────┘
```

Status appears once, as the pill. Progress appears once, on the line under the header, and that line
is where P19's board goes for a coordinator.

## 5. Decisions for Matthew

| # | Question | Recommendation |
|---|---|---|
| A1 | Merge Sessions into Home (list/cards/grid switch)? | Yes |
| A2 | One "Library" for Bots, Automations, Notes and Documents? | Yes |
| A3 | Take Loop off the rail while P15 is paused? | Yes, still in the palette |
| A4 | Remove Telegram (Settings → Phone) now? | **Yes** (Matthew, 2026-12-12). Remove the UI; the back-end code stays switched off |
| A5 | Status bar only when something is wrong? | Yes |
| A6 | Narrator: P19's coordinator writes a summary every turn, and the narrator writes one too (from OpenRouter, at a cost). Keep both? | **Keep the narrator** (Matthew). One summary per session: direct sessions use the narrator, coordinators use their own `finish_turn` summary, workers get none (their report goes to the coordinator). Revisit after C2 |
| A7 | Fleet strip and splash | **Fleet strip: remove** (Matthew). **Splash: keep, on by default, and make it more animated** (Matthew loves it; a later polish task) |
| A8 | Hide unverified agents (Gemini, Aider) until P14 resumes? | **Yes, hide for now** (Matthew). Under "More agents (unverified)" in New session; revisit later |

## 6. Order of work

1. **Quick wins, no design risk:**
   - Remove the dead and duplicated pieces: Phone, the Loop rail item, `PhasePlaceholder`, the composer hints, the second status pill, the project chips, and the status bar except for problems.
   - The bell without a number.
   - Fix the Progress bar so it shows steps or nothing.
2. **Session screen:** the header ⋯ menu, the one-line Progress, the Now merge, and the Details clean-up.
3. **Navigation:** Home with List/Cards/Grid, Library, and the single project editor.
4. Then P19 C2 builds the board into the space step 2 leaves.

Each step is checked in the real app before the next one, as usual.

## 7. Target design and status (2026-12-12)
All eight decisions (A1 to A8) are settled; see §5. The mockups in `_docs/design/mockups/` confirm the
shape: a four-item rail plus Projects, no status bar, a dot on the bell, one status pill, Home with
List/Cards/Grid and grouped sections. The coordinator-specific changes to the mockups are in
`HANDOFF-P19-coordinator.md` §7. Later polish: a more animated splash (Matthew likes it, so it stays).

Quick-win branch `feat/p20-calmer`, step 1 of §6: see git log for what has landed.
