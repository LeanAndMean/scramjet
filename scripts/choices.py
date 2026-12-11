#!/usr/bin/env python3
"""Lists the Choice: trailers no Reviewed: trailer covers, grouped by area, for /darkstar:steer.

A commit's choices are all reviewed when as many Reviewed: trailers name it as it has choices.
When fewer do, each review is matched to the choice sharing most of its words, and the rest are
listed. Areas come from the commit's subject first, then the choice's own words.

  choices.py              the live choices since docs/TASKS.md's Last steer:, by area
  choices.py --counts     how many in each area
  choices.py --since REV  from another commit
  choices.py --area WORD  only the areas whose name holds WORD (any case)
  choices.py --trailers OUTCOME
                          a Reviewed: trailer for each listed choice, ending in " — OUTCOME"
"""
import collections, os, re, subprocess, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))

# Listed most consequential first.
AREAS = [
    ('Sandbox, approvals and credentials', r'sandbox|bwrap|seatbelt|landlock|--ask|approv|credential|denyread|allowread|allowwrite|\breach\b|confine|integrity level|secret|protected name|request_permissions|redact|auth\.json|hide .*tokens'),
    ('Providers, models, sign-in and requests', r'provider|\bmodels?\b|/model|sign[- ]?in|log ?in|login|logout|catalog|openrouter|copilot|chatgpt|anthropic|gemini|openai|codex|retr(y|ies)|retry-after|stream|request|reasoning|thinking|effort|cache|api key|--api-key|overflow|ollama|llama\.cpp|vllm|lm studio|gpt-oss|https'),
    ('Commands, sets, next steps and skills', r'command set|\bsets?\b|next[- ]step|handoff|hand-off|autopilot|autonomy|\blint|skill|plugin|get_command|delegate|mach ?12|darkstar|directive|/reload|lifecycle|/bug|/goal|/loop|built-in commands|helpers|user-invocable|explore and general|commands?\b'),
    ('Claude Code compatibility and CLI options', r'claude code|-p run|--[a-z][a-z-]+|--help|-n and|-c,'),
    ('Sessions, compaction and disk', r'session|/resume|/tree|\bfork|\bclone\b|chain|compact|disk|/context|/system-prompt|transcript|worktree|leftovers'),
    ('Subagents', r'subagent|\bchild\b|children|dispatch'),
    ('MCP', r'\bmcp\b|mcp_|mcp server'),
    ('Hooks', r'\bhooks?\b|pretooluse|posttooluse|sessionstart|sessionend|subagentst|precompact|postcompact'),
    ('Tools and shells', r'\btools?\b|\bbash\b|\bshell|powershell|git bash|\bgrep\b|\bfind\b|\bedits?\b|read tool|\bwrite and edit|refused write|`!`|! command|!!|!command|\$ command|ripgrep|setsid|/proc|\bgit\b|timed-out|apply_patch|images? that read|files in pieces|run time'),
    ('ACP, RPC and editors', r'\bacp\b|\brpc\b|\bzed\b|jetbrains|flightdeck|\bwatch\b|editors\b'),
    ('Install, update, packages and platforms', r'install|update|package|release|version|windows|macos|mac\b|\bwsl\b|raspberry|aarch64|glibc|musl|mingw|terminal\.app|xquartz|import scramjet 1|scramjet 1|the command is scramjet|sigterm|sighup|ctrl-z run on'),
    ('Usage and cost', r'/usage|\busage\b|spend|cost|price|priced|quota|budget'),
    ('Settings', r'/settings|setting|config|modeloverrides|yaml'),
    ('Editor, keys, clipboard and selection', r'editor|hotkeys|keybinding|\bkeys\b|ctrl|alt\+|shift|escape|paste|copy|clipboard|selection|select|completion|complete|spell|misspell|typed|typing|composer|scroll|mouse|redo|undo|quote|going back|ask a question again|answer of your own'),
    ('Themes and the theme editor', r'theme|contrast|palette|osc 1[01]|colou?r|cyan'),
    ('Full screen, looks and display', r'look|bottom|panel|card|animation|banner|header|footer|ribbon|tint|bar\b|box|status|screen|display|show|render|markdown|wrap|row|column|width|spinner|progress|notice|error|escapes|lazy lines|styles|what.s new|changelog'),
    ('Documents, guides and tests', r'readme|guide|docs?\b|test|security\.md|privacy|tracked files'),
]
OTHER = 'Other'
# The narrower areas are tried first, so that a broad word such as "model" or "show" does not take them.
MATCHING = ['ACP, RPC and editors', 'Usage and cost', 'MCP', 'Hooks', 'Sandbox, approvals and credentials',
            'Subagents', 'Themes and the theme editor', 'Claude Code compatibility and CLI options',
            'Tools and shells', 'Commands, sets, next steps and skills', 'Sessions, compaction and disk',
            'Providers, models, sign-in and requests', 'Editor, keys, clipboard and selection',
            'Install, update, packages and platforms', 'Settings', 'Full screen, looks and display',
            'Documents, guides and tests']


def git(*words):
    return subprocess.run(['git', '-C', ROOT] + list(words), capture_output=True, text=True, check=True).stdout


def last_steer():
    for line in open(os.path.join(ROOT, 'docs', 'TASKS.md'), encoding='utf-8'):
        if line.startswith('Last steer:'):
            return line.split(':', 1)[1].strip()
    sys.exit('docs/TASKS.md names no Last steer:')


def words(text):
    return set(re.findall(r'[a-z0-9_./-]+', text.lower()))


def area(subject, text):
    for target in (subject, text):
        for name in MATCHING:
            if re.search(dict(AREAS)[name], target, re.I):
                return name
    return OTHER


def live(since):
    fmt = '%H%x01%h%x01%as%x01%s%x01%(trailers:key=Choice,valueonly,unfold)%x01%(trailers:key=Reviewed,valueonly,unfold)%x00'
    commits, reviews = [], collections.defaultdict(list)
    for record in git('log', '--reverse', '--format=' + fmt, f'{since}..HEAD').split('\0'):
        if not record.strip():
            continue
        full, short, date, subject, chosen, reviewed = record.strip('\n').split('\x01')
        commits.append((full, short, date, subject, [c.strip() for c in chosen.splitlines() if c.strip()]))
        for line in reviewed.splitlines():
            m = re.match(r'([0-9a-f]{7,40})\s+(.*)', line.strip())
            if m:
                reviews[m.group(1)].append(m.group(2).split(' — ')[0])
    by_commit = collections.defaultdict(list)
    for prefix, texts in reviews.items():
        for full, *_ in commits:
            if full.startswith(prefix):
                by_commit[full] += texts
                break
    for full, short, date, subject, chosen in commits:
        done = by_commit.get(full, [])
        if len(done) >= len(chosen):
            continue
        taken = set()
        pairs = sorted(((len(words(r) & words(c)) / max(1, len(words(r))), i, j)
                        for i, r in enumerate(done) for j, c in enumerate(chosen)), reverse=True)
        used = set()
        for _, i, j in pairs:
            if i not in used and j not in taken:
                used.add(i)
                taken.add(j)
        for j, text in enumerate(chosen):
            if j not in taken:
                yield short, date, subject, text


def main():
    args = sys.argv[1:]
    since = args[args.index('--since') + 1] if '--since' in args else last_steer()
    groups = collections.defaultdict(list)
    for short, date, subject, text in live(since):
        groups[area(subject, text)].append((short, date, subject, text))
    order = [name for name, _ in AREAS] + [OTHER]
    if '--area' in args:
        word = args[args.index('--area') + 1].lower()
        order = [name for name in order if word in name.lower()]
    if '--trailers' in args:
        outcome = args[args.index('--trailers') + 1]
        for name in order:
            for short, _, _, text in groups[name]:
                print(f'Reviewed: {short} {" ".join(text.split()[:14]).rstrip(",;:.")} — {outcome}')
        return
    total = sum(len(groups[name]) for name in order)
    if '--counts' in args:
        for name in order:
            if groups[name]:
                print(f'{len(groups[name]):5}  {name}')
        print(f'{total:5}  in all, since {since}')
        return
    print(f'# Choices awaiting review since {since}: {total}\n')
    for name in order:
        if not groups[name]:
            continue
        print(f'## {name} ({len(groups[name])})\n')
        previous = None
        for short, date, subject, text in groups[name]:
            if short != previous:
                print(f'{short} {date} {subject}')
                previous = short
            print(f'  - {text}')
        print()


if __name__ == '__main__':
    main()
