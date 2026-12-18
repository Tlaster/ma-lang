fn is_odd_prime(n: u64) -> bool {
    let mut d = 3;
    while d * d <= n {
        if n % d == 0 {
            return false;
        }
        d += 2;
    }
    true
}

fn main() {
    let limit: u64 = std::env::args().nth(1).unwrap().parse().unwrap();
    let (mut count, mut sum) = (1_u64, 2_u64);
    for n in (3..=limit).step_by(2) {
        if is_odd_prime(n) {
            count += 1;
            sum += n;
        }
    }
    println!("{count}\n{sum}");
}
