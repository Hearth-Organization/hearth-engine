<!-- Made from CLAUDE.md by hearth-rust/tools/agents-md.py: change CLAUDE.md, then run python3 hearth-rust/tools/agents-md.py. -->
# Rules for every AI working here (ChatGPT, Codex, Grok, Claude)

These are the owner's rules, the same for every AI. Where the text below says "Claude", it means you too. In
particular: commit only as `Dragongamer9 <Dragongamer9@users.noreply.github.com>` (set per command with
`git -c user.name=Dragongamer9 -c user.email=Dragongamer9@users.noreply.github.com commit ...`), with no AI author and
no Co-authored-by, Claude-Session, "Generated with" or other attribution lines; never pick a version number; never
handle secrets or sign in to accounts for the owner. The full text of CLAUDE.md follows.

---

# Working on Hearth Engine

Hearth Engine is the owner's own engine (forked from O3DE 26.10; see HEARTH.md). The Hearth work lives on
`hearth/main`, and the Rust engine in `hearth-rust/` is where new work goes. The owner is Dragongamer9.

## The owner's rules (always, for every AI)

1. **Dragongamer9 is the only contributor.** Commit as `Dragongamer9 <Dragongamer9@users.noreply.github.com>`, set per
   command (`git -c user.name=Dragongamer9 -c user.email=Dragongamer9@users.noreply.github.com commit ...`), with no AI
   author and no Co-authored-by, Claude-Session, "Generated with" or other attribution lines. Check the author on
   every commit.
2. **The owner picks every version number.** Never choose, bump or apply one; ask first.
3. **Branches**: work on `hearth/<name>` branches and open a pull request into `hearth/main`. The owner merges.
4. **Build and test in GitHub Actions.** Ask the owner every time before using the paid build machines (hearth-32,
   hearth-96).
5. **Never handle secrets or sign in to accounts** for the owner; he signs in himself.
6. **Nothing made lives only in a session**: everything made outside this repo (renders, mockup sources, notes) goes
   to the private repo `Hearth-Organization/hearth-workspace`, with its daily log, by that repo's own rules.
7. Write for the owner in plain language: what changed for him, not the plumbing.

`AGENTS.md` is this file for ChatGPT, Codex and Grok (the owner, Dec 20, 2026: GPT does everything Claude does), made
by `python3 hearth-rust/tools/agents-md.py`; run it after changing this file (the `AGENTS.md` check fails when they
differ).
