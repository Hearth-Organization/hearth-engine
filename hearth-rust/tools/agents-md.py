#!/usr/bin/env python3
"""Makes AGENTS.md from CLAUDE.md, so ChatGPT (Codex, the ChatGPT app) works by exactly the same rules as Claude
(the owner, Dec 20, 2026: "get Hearth OS setup to were GPT can Control and do everything you can do as well").
Codex reads AGENTS.md; Claude reads CLAUDE.md. CLAUDE.md is the one source: AGENTS.md is a short note for the other AIs
followed by CLAUDE.md's full text, byte for byte, and a test fails when they differ.

  python3 hearth-rust/tools/agents-md.py          write AGENTS.md beside every CLAUDE.md this repo keeps for its AIs
  python3 hearth-rust/tools/agents-md.py --check  only say whether they match (exit 1 when not)
"""
import pathlib
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

HEAD = """<!-- Made from CLAUDE.md by hearth-rust/tools/agents-md.py: change CLAUDE.md, then run python3 hearth-rust/tools/agents-md.py. -->
# Rules for every AI working here (ChatGPT, Codex, Grok, Claude)

These are the owner's rules, the same for every AI. Where the text below says "Claude", it means you too. In
particular: commit only as `Dragongamer9 <Dragongamer9@users.noreply.github.com>` (set per command with
`git -c user.name=Dragongamer9 -c user.email=Dragongamer9@users.noreply.github.com commit ...`), with no AI author and
no Co-authored-by, Claude-Session, "Generated with" or other attribution lines; never pick a version number; never
handle secrets or sign in to accounts for the owner. The full text of CLAUDE.md follows.

---

"""


def pairs():
    """(CLAUDE.md, AGENTS.md) for the repo's own rules (test fixtures are left alone)."""
    c = ROOT / 'CLAUDE.md'
    return [(c, ROOT / 'AGENTS.md')] if c.is_file() else []


def wanted(claude: pathlib.Path) -> str:
    return HEAD + claude.read_text(encoding='utf-8')


def main(argv):
    check = '--check' in argv
    bad = []
    for claude, agents in pairs():
        want = wanted(claude)
        have = agents.read_text(encoding='utf-8') if agents.is_file() else None
        if have != want:
            bad.append(agents)
            if not check:
                agents.write_text(want, encoding='utf-8')
    if check and bad:
        print('AGENTS.md differs from CLAUDE.md: run python3 hearth-rust/tools/agents-md.py', *bad, sep='\n')
        return 1
    return 0


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
