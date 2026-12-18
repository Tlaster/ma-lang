import sys

with open(sys.argv[1], encoding="utf-8") as source:
    lines = source.read().split("\n")
lines.sort()
print("\n".join(lines))
