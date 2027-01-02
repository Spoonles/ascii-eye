//! Random numbers in the same order as in the first versions of the programs (the generator of .NET):
//! the places of the stars and the fibres of the iris depend on it.

#[derive(Clone)]
pub struct Random {
    seeds: [i32; 56],
    next: usize,
    nextp: usize,
}

const BIG: i32 = i32::MAX;

impl Random {
    pub fn new(seed: i32) -> Random {
        let mut s = [0i32; 56];
        let mut mj = 161803398 - if seed == i32::MIN { BIG } else { seed.abs() };
        s[55] = mj;
        let mut mk = 1;
        for i in 1..55 {
            let ii = 21 * i % 55;
            s[ii] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk += BIG;
            }
            mj = s[ii];
        }
        for _ in 1..5 {
            for i in 1..56 {
                s[i] = s[i].wrapping_sub(s[1 + (i + 30) % 55]);
                if s[i] < 0 {
                    s[i] += BIG;
                }
            }
        }
        Random { seeds: s, next: 0, nextp: 21 }
    }

    /// 0..1
    pub fn real(&mut self) -> f64 {
        self.next = if self.next >= 55 { 1 } else { self.next + 1 };
        self.nextp = if self.nextp >= 55 { 1 } else { self.nextp + 1 };
        let mut v = self.seeds[self.next].wrapping_sub(self.seeds[self.nextp]);
        if v == BIG {
            v -= 1;
        }
        if v < 0 {
            v += BIG;
        }
        self.seeds[self.next] = v;
        v as f64 * (1.0 / BIG as f64)
    }

    /// 0..max-1
    pub fn below(&mut self, max: i32) -> i32 {
        (self.real() * max as f64) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::Random;

    #[test]
    fn same_as_dotnet() {
        // new Random(7).Next(1000000), five times
        let mut r = Random::new(7);
        let v: Vec<i32> = (0..5).map(|_| r.below(1_000_000)).collect();
        assert_eq!(v, EXPECTED);
    }
    const EXPECTED: [i32; 5] = include!("random_expected.in");
}
