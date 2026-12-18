import struct
import sys

total = 0
with open(sys.argv[1], "rb") as source:
    while block := source.read(65536):
        total += sum(n for (n,) in struct.iter_unpack("<Q", block))
print(total)
