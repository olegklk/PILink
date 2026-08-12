# AGENTS.md — Project Schema

> This project follows the [Karpathy wiki pattern](https://gist.github.com/karpathy/442a6bf555914893e9891c11519de94f): raw sources → wiki → schema. The goal is to reduce token usage while improving answer quality through structured, interlinked knowledge.

---

## Three-Layer Architecture

| Layer | Location | Role | Read by agent | Write by agent |
|-------|----------|------|---------------|----------------|
| **Raw sources** (immutable) | Root dir: `anbernic_setup.md`, `TASKS/*.md`, `stt-comparator/src/*.rs`, `_stage/relay/*.py` | Source of truth, historical log | Yes (for deep-dive, NOT for routine queries) | Only when device config changes |
| **Wiki** (LLM-maintained) | `wiki/*.md` | Compiled, cross-referenced knowledge | Yes — **always read index.md first** | Yes — update on every insight |
| **Schema** (this file) | `AGENTS.md` | Instructions for the agent | No — consumed once at session start | Yes — evolve as new patterns emerge |

---

## Golden Rule: Token Efficiency

**Always read `wiki/index.md` first** before diving into any file. It is a <100-line navigator that tells you which wiki page to read (or not).

| Question type | What to read |
|---|---|
| "How do I SSH into Anbernic?" | `wiki/device_cheatsheet` (80 lines) — **NOT** `anbernic_setup.md` (860 lines) |
| How does PI RPC streaming work? | `wiki/pi_rpc_protocol` |
| What's the architecture of PI Link? | `wiki/pi_link_architecture` |
| What does PiRpcClient do internally? | `wiki/rpc_client_implementation` |
| What tasks are pending? | `wiki/tasks` |
| Deep history / raw config change | `anbernic_setup.md` (only when wiki doesn't cover it) |

**Token budget comparison:**
- Without wiki: reading `anbernic_setup.md` (860 lines) + `TASKS/INDEX.md` (~100 lines) = ~960 lines
- With wiki: `index.md` (80 lines) + 1 targeted page (~100 lines) = ~180 lines
- **Estimated savings: ~5× fewer tokens per request**

---

## Wiki Granularity Principle

**Many small files > few large files.** Each self-contained block of knowledge should be its own wiki page (~80–150 lines). This saves tokens: the agent reads only the page it needs, not a 400-line monolith containing 5 unrelated topics.

Rules:
- **Target size**: 80–150 lines per wiki page. If a page exceeds ~200 lines, consider splitting.
- **One topic per page**: A page covers one component, one protocol, one workflow. If it covers two unrelated things, split it.
- **Link aggressively**: Use `[[]]` wikilinks to connect pages. The graph structure replaces table-of-contents within a file.
- **Extract on growth**: When adding knowledge to a page that's already >150 lines, extract the new block into a separate page and link to it.
- **Keep the hub page**: After extraction, the parent page keeps a 1-2 sentence summary + `[[]]` link to the extracted page.

Example: Instead of one 350-line `ui_components.md` covering CursorList + ContextMenu + SessionViewHeader + VoiceInput, have:
- `ui_components.md` (~50 lines) — overview + links
- `cursor_list.md` (~80 lines) — algorithm, states
- `context_menu.md` (~100 lines) — widget pattern, InputActions
- `session_view_header.md` (~120 lines) — multi-zone layout
- `voice_input.md` (~100 lines) — STT timeout, layout, send fix

Token savings: reading 1 targeted page (100 lines) vs. the monolith (350 lines) = **3.5× fewer tokens**.

## Wiki Operations

### Ingest (add new knowledge)
When you discover something new during a task:
1. Write it to the appropriate wiki page (or create a new one if no page fits)
2. Update `wiki/index.md` with the new entry (one-line summary + tags)
3. Append to `wiki/log.md` with date, event, and summary
4. Cross-reference with `[[]]` wikilinks

### Query (answer a question)
1. Read `wiki/index.md` — this is your map
2. Identify the most relevant wiki page(s)
3. Read only those pages
4. If the answer requires raw sources, read them — but prefer wiki first
5. If the answer produces new useful knowledge, **ingest it back into wiki**

### Lint (health check)
Periodically check wiki for:
- Orphan pages (no inbound links)
- Stale information (superseded by newer commits)
- Contradictions between pages
- Missing pages (important concepts mentioned but not documented)

---

## Raw Source Rules

### `anbernic_setup.md`
- **Scope**: ONLY Anbernic device setup (USB CDC-NCM, SSH, SD cards, Sway, STT install, port config)
- **NOT in scope**: PI RPC protocol, architecture decisions, implementation details — those live in `wiki/`
- **Update rule**: Update date in header. Mark obsolete info as "Устарело: ...". Never silently delete sections.

### `TASKS/*.md`
- Each task is self-contained with acceptance criteria
- After completing a task, update its status in both `TASKS/0N-*.md` and `TASKS/INDEX.md`

---

## Wiki Maintenance Protocol

When starting a **task-oriented session**:
1. Read `wiki/index.md` to orient yourself
2. Read relevant wiki pages (NOT raw sources unless needed)
3. Track progress with TaskCreate/TaskUpdate
4. After completing significant work, update wiki pages:
   - Add new implementation details to relevant pages
   - Create new pages for new features
   - Update `wiki/log.md` with the commit hash and summary
   - Update `wiki/index.md` metrics

When discovering **new architectural knowledge**:
- Don't bury it in chat history — write it to wiki
- A single observation can become a wiki page that saves tokens for 100 future sessions

---

## Conventions

- Wiki pages use `---` YAML frontmatter with `title`, `tags`, `related`
- Wikilinks: `[[filename]]` (relative to wiki/) or `[[../path]]` for root files
- Commit message format: `feat(module): description` or `fix(module): description`
- Always commit after wiki restructuring

---

## Obsidian

Wiki vault: `wiki/` directory (Obsidian will open the whole project and use wiki/ as the knowledge hub).

Open vault:
```bash
open -a Obsidian "PIAssistent"
# Or via URI scheme:
open "obsidian://open?vault=PIAssistent&file=wiki/index"
```

Key Obsidian features we leverage:
- **Graph view** (Ctrl/Cmd+G) — visualize wiki connections
- **Backlinks** — see which pages reference the current one
- **Search** — Cmd+Shift+F for full-text search across wiki

---

## Task Observer

At the start of any task-oriented session, invoke the [task-observer](file:///Users/olegkolokolov/.pi/agent/skills/task-observer/SKILL.md) skill before beginning work. This captures skill improvement opportunities throughout the session.

When loading any skill, check the observation log for OPEN observations tagged to that skill and apply their insights.
