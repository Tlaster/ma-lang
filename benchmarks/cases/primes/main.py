import sys


def is_odd_prime(n):
    d = 3
    while d * d <= n:
        if n % d == 0:
            return False
        d += 2
    return True


def main(limit):
    count, total = 1, 2
    for n in range(3, limit + 1, 2):
        if is_odd_prime(n):
            count += 1
            total += n
    print(count)
    print(total)


main(int(sys.argv[1]))
