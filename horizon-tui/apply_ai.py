import re, subprocess, sys
from pathlib import Path

def get_clipboard():
    for cmd in [["wl-paste", "--no-newline"], ["xclip", "-o", "-selection", "clipboard"]]:
        try:
            return subprocess.check_output(cmd, text=True, stderr=subprocess.DEVNULL)
        except Exception:
            pass
    return sys.stdin.read()

text = get_clipboard()
pattern = re.compile(r"FILE:\s*(.+?)\n<<<< SEARCH\n(.*?)\n====\n(.*?)\n>>>> END", re.DOTALL)
blocks = pattern.findall(text)

if not blocks:
    print("No SEARCH/REPLACE blocks found in clipboard.")
    sys.exit(1)

for i, (file_path, search, replace) in enumerate(blocks, 1):
    p = Path(file_path.strip())
    if not p.exists():
        print(f"[{i}] [FAIL] File not found: {p}")
        continue
    content = p.read_text()
    matches = content.count(search)
    if matches == 0:
        print(f"[{i}] [FAIL] Search block not found in {p}")
        continue
    if matches > 1:
        print(f"[{i}] [FAIL] Ambiguous match ({matches} occurrences) in {p} — ask AI for more context lines")
        continue
    p.write_text(content.replace(search, replace, 1))
    print(f"[{i}] [OK] Updated {p}")
