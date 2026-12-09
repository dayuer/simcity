//! 矩形最小费用指派（匈牙利算法，O(r²·c)），纯整数，结果和平台无关。
//! 调用方保证行数 ≤ 列数；每一行都会分到一个不同的列。
//! 「不想配」的边由调用方用一个比所有真实边都大的费用表示（见 dispatch.rs）。

/// `cost[i][j]`：第 i 行指派到第 j 列的费用。返回每一行分到的列。
pub fn solve_min(cost: &[Vec<i64>]) -> Vec<usize> {
    let n = cost.len();
    if n == 0 {
        return Vec::new();
    }
    let m = cost[0].len();
    assert!(n <= m, "km::solve_min 要求行数 ≤ 列数");
    const INF: i64 = i64::MAX / 4;
    // 1 基下标；p[j] = 第 j 列当前配给的行（0 = 没配）。
    let mut u = vec![0i64; n + 1];
    let mut v = vec![0i64; m + 1];
    let mut p = vec![0usize; m + 1];
    let mut way = vec![0usize; m + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0usize;
        let mut minv = vec![INF; m + 1];
        let mut used = vec![false; m + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let mut delta = INF;
            let mut j1 = 0usize;
            for j in 1..=m {
                if !used[j] {
                    let cur = cost[i0 - 1][j - 1] - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=m {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut ans = vec![0usize; n];
    for j in 1..=m {
        if p[j] != 0 {
            ans[p[j] - 1] = j - 1;
        }
    }
    ans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn total(cost: &[Vec<i64>], a: &[usize]) -> i64 {
        a.iter().enumerate().map(|(i, &j)| cost[i][j]).sum()
    }

    #[test]
    fn beats_greedy_on_crossing_case() {
        // 贪心让第 0 行拿走第 0 列（1），第 1 行只能拿第 1 列（10），总 11；
        // 最优是 0→1（2）、1→0（3），总 5。
        let c = vec![vec![1, 2], vec![3, 10]];
        let a = solve_min(&c);
        assert_eq!(a, vec![1, 0]);
        assert_eq!(total(&c, &a), 5);
    }

    #[test]
    fn rectangular_rows_fewer_than_cols() {
        let c = vec![vec![7, 3, 9], vec![2, 8, 4]];
        let a = solve_min(&c);
        assert_eq!(total(&c, &a), 5);
        assert_ne!(a[0], a[1]);
    }

    #[test]
    fn matches_brute_force_on_small_random_matrices() {
        let mut seed = 12345u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % 50) as i64
        };
        for _ in 0..200 {
            let r = 3;
            let c = 4;
            let m: Vec<Vec<i64>> = (0..r).map(|_| (0..c).map(|_| next()).collect()).collect();
            let a = solve_min(&m);
            let mut best = i64::MAX;
            for x in 0..c {
                for y in 0..c {
                    for z in 0..c {
                        if x != y && y != z && x != z {
                            best = best.min(m[0][x] + m[1][y] + m[2][z]);
                        }
                    }
                }
            }
            assert_eq!(total(&m, &a), best);
        }
    }

    #[test]
    fn empty_is_empty() {
        assert!(solve_min(&[]).is_empty());
    }
}
