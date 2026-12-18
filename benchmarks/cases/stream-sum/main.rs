use std::fs::File;
use std::io::{self, Read};

fn main() -> io::Result<()> {
    let mut file = File::open(std::env::args().nth(1).unwrap())?;
    let mut buf = [0; 65536];
    let mut sum = 0_u64;
    loop {
        let size = file.read(&mut buf)?;
        if size == 0 {
            break;
        }
        assert_eq!(size % 8, 0);
        for word in buf[..size].chunks_exact(8) {
            sum += u64::from_le_bytes(word.try_into().unwrap());
        }
    }
    println!("{sum}");
    Ok(())
}
