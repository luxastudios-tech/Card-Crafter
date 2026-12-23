//! The match's seeded random generator (xorshift64*, the same algorithm the
//! Lua API uses). Its state lives in the match state so replays repeat every
//! shuffle and random choice exactly. Never part of a player's view.

/// Turn any seed into a valid generator state (xorshift needs non-zero).
pub fn seed(seed: u64) -> u64 {
    // SplitMix64 scramble so nearby seeds give unrelated sequences.
    let mut z = seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    (z ^ (z >> 31)).max(1)
}

/// The seed that puts the generator in `state`: `seed(unseed(s)) == s`.
/// Lets a match started from the middle of another roll the same dice.
pub fn unseed(state: u64) -> u64 {
    // Undo `z ^= z >> n` by repeating it until every bit is back.
    let unshift = |z: u64, n: u32| {
        let mut out = z;
        let mut done = n;
        while done < 64 {
            out = z ^ (out >> n);
            done += n;
        }
        out
    };
    let mut z = unshift(state, 31);
    z = z.wrapping_mul(0x3196_42B2_D24D_8EC3);
    z = unshift(z, 27);
    z = z.wrapping_mul(0x96DE_1B17_3F11_9089);
    unshift(z, 30).wrapping_sub(0x9E37_79B9_7F4A_7C15)
}

pub fn next(state: &mut u64) -> u64 {
    let mut x = (*state).max(1);
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

/// Uniform integer in `0..n` (0 when `n` is 0), without modulo bias.
pub fn below(state: &mut u64, n: u64) -> u64 {
    if n <= 1 {
        return 0;
    }
    let zone = u64::MAX - (u64::MAX % n);
    loop {
        let v = next(state);
        if v < zone {
            return v % n;
        }
    }
}

/// Fisher-Yates shuffle.
pub fn shuffle<T>(state: &mut u64, items: &mut [T]) {
    for i in (1..items.len()).rev() {
        let j = below(state, i as u64 + 1) as usize;
        items.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_seed_same_sequence() {
        let (mut a, mut b) = (seed(42), seed(42));
        let xs: Vec<u64> = (0..10).map(|_| below(&mut a, 100)).collect();
        let ys: Vec<u64> = (0..10).map(|_| below(&mut b, 100)).collect();
        assert_eq!(xs, ys);
        let mut c = seed(43);
        let zs: Vec<u64> = (0..10).map(|_| below(&mut c, 100)).collect();
        assert_ne!(xs, zs);
    }

    #[test]
    fn a_state_can_be_turned_back_into_its_seed() {
        let mut s = seed(1234);
        for _ in 0..500 {
            assert_eq!(seed(unseed(s)), s);
            next(&mut s);
        }
    }

    #[test]
    fn shuffle_keeps_every_item_and_covers_all_positions() {
        let mut s = seed(7);
        let mut seen_first = std::collections::HashSet::new();
        for _ in 0..200 {
            let mut v: Vec<u32> = (0..5).collect();
            shuffle(&mut s, &mut v);
            let mut sorted = v.clone();
            sorted.sort();
            assert_eq!(sorted, vec![0, 1, 2, 3, 4]);
            seen_first.insert(v[0]);
        }
        assert_eq!(seen_first.len(), 5);
        assert_eq!(below(&mut s, 0), 0);
        assert_eq!(seed(0), seed(0));
        assert_ne!(seed(0), 0);
    }
}
