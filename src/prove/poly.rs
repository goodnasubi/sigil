//! 証明核の算術部分: 整数係数の多項式・否定を内側に寄せた論理式・Fourier–Motzkin による充足不能の判定。
//!
//! 判定は健全側にだけ倒す。「充足不能」と答えたときだけ信じてよく、それ以外は「分からない」である
//! （有理数の上で充足不能なら整数の上でも充足不能。整数の締め上げ（gcd）は有理数の充足不能を増やすだけで健全）。

use std::collections::BTreeMap;
use std::time::Instant;

/// 探索を止めた理由（証明の失敗ではなく、探索の打ち切り）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Timeout,
    ResourceLimit,
}

/// 多項式の項数の上限。
pub const MAX_TERMS: usize = 64;
/// 多項式の次数の上限。
pub const MAX_DEGREE: u32 = 6;
/// 論理式を選言標準形にしたときの選言項の上限。
const MAX_DISJUNCTS: usize = 512;
/// Fourier–Motzkin の途中の制約の数の上限。
const MAX_CONSTRAINTS: usize = 4000;

/// 単項式。`(変数, 指数)` を変数の昇順に並べる。空は定数 1。
pub type Mono = Vec<(u32, u32)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Poly(BTreeMap<Mono, i128>);

impl Poly {
    pub fn constant(c: i128) -> Poly {
        let mut m = BTreeMap::new();
        if c != 0 {
            m.insert(Vec::new(), c);
        }
        Poly(m)
    }

    pub fn var(v: u32) -> Poly {
        let mut m = BTreeMap::new();
        m.insert(vec![(v, 1)], 1);
        Poly(m)
    }

    pub fn as_const(&self) -> Option<i128> {
        match self.0.len() {
            0 => Some(0),
            1 => self.0.get(&Vec::new()).copied(),
            _ => None,
        }
    }

    pub fn neg(&self) -> Result<Poly, Stop> {
        Poly::constant(0).sub(self)
    }

    pub fn add(&self, o: &Poly) -> Result<Poly, Stop> {
        let mut m = self.0.clone();
        for (k, v) in &o.0 {
            let e = m.entry(k.clone()).or_insert(0);
            *e = e.checked_add(*v).ok_or(Stop::ResourceLimit)?;
            if *e == 0 {
                m.remove(k);
            }
        }
        if m.len() > MAX_TERMS {
            return Err(Stop::ResourceLimit);
        }
        Ok(Poly(m))
    }

    pub fn sub(&self, o: &Poly) -> Result<Poly, Stop> {
        let mut m = self.0.clone();
        for (k, v) in &o.0 {
            let e = m.entry(k.clone()).or_insert(0);
            *e = e.checked_sub(*v).ok_or(Stop::ResourceLimit)?;
            if *e == 0 {
                m.remove(k);
            }
        }
        if m.len() > MAX_TERMS {
            return Err(Stop::ResourceLimit);
        }
        Ok(Poly(m))
    }

    pub fn mul(&self, o: &Poly) -> Result<Poly, Stop> {
        let mut m: BTreeMap<Mono, i128> = BTreeMap::new();
        for (ka, va) in &self.0 {
            for (kb, vb) in &o.0 {
                let mono = mono_mul(ka, kb)?;
                let c = va.checked_mul(*vb).ok_or(Stop::ResourceLimit)?;
                let e = m.entry(mono.clone()).or_insert(0);
                *e = e.checked_add(c).ok_or(Stop::ResourceLimit)?;
                if *e == 0 {
                    m.remove(&mono);
                }
            }
        }
        if m.len() > MAX_TERMS {
            return Err(Stop::ResourceLimit);
        }
        Ok(Poly(m))
    }
}

fn mono_mul(a: &Mono, b: &Mono) -> Result<Mono, Stop> {
    let mut m: BTreeMap<u32, u32> = BTreeMap::new();
    for (v, e) in a.iter().chain(b.iter()) {
        *m.entry(*v).or_insert(0) += *e;
    }
    if m.values().sum::<u32>() > MAX_DEGREE {
        return Err(Stop::ResourceLimit);
    }
    Ok(m.into_iter().collect())
}

/// 否定を持たない論理式。原子は `多項式 <= 0`（整数なので `p > 0` は `1 - p <= 0`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Formula {
    True,
    False,
    Le(Poly),
    And(Vec<Formula>),
    Or(Vec<Formula>),
}

impl Formula {
    /// `p <= 0`。
    pub fn le(p: Poly) -> Formula {
        match p.as_const() {
            Some(c) if c <= 0 => Formula::True,
            Some(_) => Formula::False,
            None => Formula::Le(p),
        }
    }

    pub fn and(a: Formula, b: Formula) -> Formula {
        match (a, b) {
            (Formula::False, _) | (_, Formula::False) => Formula::False,
            (Formula::True, x) | (x, Formula::True) => x,
            (Formula::And(mut x), Formula::And(y)) => {
                x.extend(y);
                Formula::And(x)
            }
            (Formula::And(mut x), y) | (y, Formula::And(mut x)) => {
                x.push(y);
                Formula::And(x)
            }
            (x, y) => Formula::And(vec![x, y]),
        }
    }

    pub fn or(a: Formula, b: Formula) -> Formula {
        match (a, b) {
            (Formula::True, _) | (_, Formula::True) => Formula::True,
            (Formula::False, x) | (x, Formula::False) => x,
            (Formula::Or(mut x), Formula::Or(y)) => {
                x.extend(y);
                Formula::Or(x)
            }
            (Formula::Or(mut x), y) | (y, Formula::Or(mut x)) => {
                x.push(y);
                Formula::Or(x)
            }
            (x, y) => Formula::Or(vec![x, y]),
        }
    }

    pub fn not(&self) -> Result<Formula, Stop> {
        Ok(match self {
            Formula::True => Formula::False,
            Formula::False => Formula::True,
            // !(p <= 0) == p >= 1 == 1 - p <= 0
            Formula::Le(p) => Formula::le(Poly::constant(1).sub(p)?),
            Formula::And(v) => v
                .iter()
                .map(Formula::not)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .fold(Formula::False, Formula::or),
            Formula::Or(v) => v
                .iter()
                .map(Formula::not)
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .fold(Formula::True, Formula::and),
        })
    }
}

fn dnf(f: &Formula) -> Result<Vec<Vec<Poly>>, Stop> {
    match f {
        Formula::True => Ok(vec![vec![]]),
        Formula::False => Ok(vec![]),
        Formula::Le(p) => Ok(vec![vec![p.clone()]]),
        Formula::Or(v) => {
            let mut out = Vec::new();
            for x in v {
                out.extend(dnf(x)?);
                if out.len() > MAX_DISJUNCTS {
                    return Err(Stop::ResourceLimit);
                }
            }
            Ok(out)
        }
        Formula::And(v) => {
            let mut acc: Vec<Vec<Poly>> = vec![vec![]];
            for x in v {
                let d = dnf(x)?;
                if acc.len().saturating_mul(d.len()) > MAX_DISJUNCTS {
                    return Err(Stop::ResourceLimit);
                }
                let mut next = Vec::new();
                for a in &acc {
                    for b in &d {
                        let mut c = a.clone();
                        c.extend(b.iter().cloned());
                        next.push(c);
                    }
                }
                acc = next;
            }
            Ok(acc)
        }
    }
}

/// `sum(co[i] * x_i) <= c`。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Lin {
    co: BTreeMap<usize, i128>,
    c: i128,
}

pub struct Solver {
    deadline: Instant,
    steps: u64,
    max_steps: u64,
    /// 基本変数（引数・呼び出しの戻り値）の閉区間。
    pub bounds: Vec<(i128, i128)>,
}

impl Solver {
    pub fn new(deadline: Instant, max_steps: u64) -> Solver {
        Solver {
            deadline,
            steps: 0,
            max_steps,
            bounds: Vec::new(),
        }
    }

    fn tick(&mut self) -> Result<(), Stop> {
        self.steps += 1;
        if self.steps > self.max_steps {
            return Err(Stop::ResourceLimit);
        }
        self.check_time()
    }

    fn check_time(&self) -> Result<(), Stop> {
        if Instant::now() >= self.deadline {
            Err(Stop::Timeout)
        } else {
            Ok(())
        }
    }

    /// 連言 `fs` が充足不能なら `true`。`false` は「分からない」。
    pub fn unsat(&mut self, fs: &[Formula]) -> Result<bool, Stop> {
        self.check_time()?;
        let all = fs.iter().cloned().fold(Formula::True, Formula::and);
        for conj in dnf(&all)? {
            if !self.conj_unsat(&conj)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn conj_unsat(&mut self, polys: &[Poly]) -> Result<bool, Stop> {
        self.tick()?;
        let base = self.bounds.len();
        let mut monos: BTreeMap<Mono, usize> = BTreeMap::new();
        let mut cs: Vec<Lin> = Vec::new();
        for p in polys {
            let mut co = BTreeMap::new();
            let mut cst = 0i128;
            for (m, v) in &p.0 {
                if m.is_empty() {
                    cst = *v;
                } else if m.len() == 1 && m[0].1 == 1 {
                    co.insert(m[0].0 as usize, *v);
                } else {
                    let next = base + monos.len();
                    let id = *monos.entry(m.clone()).or_insert(next);
                    co.insert(id, *v);
                }
            }
            cs.push(Lin {
                co,
                c: cst.checked_neg().ok_or(Stop::ResourceLimit)?,
            });
        }
        // 1 変数だけの制約から、基本変数の区間を狭める（単項式の区間を実用的な幅にするため）。
        let mut bounds = self.bounds.clone();
        for c in &cs {
            if c.co.len() == 1 {
                let (v, a) = c.co.iter().next().map(|(v, a)| (*v, *a)).unwrap_or((0, 0));
                if v < base && a != 0 {
                    if a > 0 {
                        bounds[v].1 = bounds[v].1.min(c.c.div_euclid(a));
                    } else if let Some(na) = a.checked_neg() {
                        if let Some(b) = c.c.div_euclid(na).checked_neg() {
                            bounds[v].0 = bounds[v].0.max(b);
                        }
                    }
                }
            }
        }
        for (i, (lo, hi)) in bounds.iter().enumerate() {
            cs.push(Lin {
                co: BTreeMap::from([(i, 1)]),
                c: *hi,
            });
            cs.push(Lin {
                co: BTreeMap::from([(i, -1)]),
                c: -*lo,
            });
        }
        for (m, id) in &monos {
            if let Some((lo, hi)) = mono_interval(&bounds, m) {
                if let Some(nlo) = lo.checked_neg() {
                    cs.push(Lin {
                        co: BTreeMap::from([(*id, 1)]),
                        c: hi,
                    });
                    cs.push(Lin {
                        co: BTreeMap::from([(*id, -1)]),
                        c: nlo,
                    });
                }
            }
        }
        self.fm(cs)
    }
}

fn mono_interval(bounds: &[(i128, i128)], m: &Mono) -> Option<(i128, i128)> {
    {
        let mut acc = (1i128, 1i128);
        for (v, e) in m {
            let (lo, hi) = *bounds.get(*v as usize)?;
            let p = ipow(lo, hi, *e)?;
            let cands = [
                acc.0.checked_mul(p.0)?,
                acc.0.checked_mul(p.1)?,
                acc.1.checked_mul(p.0)?,
                acc.1.checked_mul(p.1)?,
            ];
            acc = (*cands.iter().min()?, *cands.iter().max()?);
        }
        Some(acc)
    }
}

impl Solver {
    fn fm(&mut self, mut cs: Vec<Lin>) -> Result<bool, Stop> {
        loop {
            let mut next = Vec::new();
            for c in cs {
                match norm(c)? {
                    Norm::Contra => return Ok(true),
                    Norm::Trivial => {}
                    Norm::Keep(c) => next.push(c),
                }
            }
            next.sort();
            next.dedup();
            cs = next;
            if cs.len() > MAX_CONSTRAINTS {
                return Err(Stop::ResourceLimit);
            }
            let mut counts: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
            for c in &cs {
                for (v, a) in &c.co {
                    let e = counts.entry(*v).or_insert((0, 0));
                    if *a > 0 {
                        e.0 += 1;
                    } else {
                        e.1 += 1;
                    }
                }
            }
            let Some((&x, _)) = counts.iter().min_by_key(|(_, (p, n))| p * n) else {
                return Ok(false);
            };
            let (mut pos, mut neg, mut rest) = (Vec::new(), Vec::new(), Vec::new());
            for c in cs {
                match c.co.get(&x) {
                    Some(a) if *a > 0 => pos.push(c),
                    Some(_) => neg.push(c),
                    None => rest.push(c),
                }
            }
            for p in &pos {
                for n in &neg {
                    self.tick()?;
                    rest.push(combine(p, n, x)?);
                }
            }
            cs = rest;
        }
    }
}

fn ipow(lo: i128, hi: i128, e: u32) -> Option<(i128, i128)> {
    let a = lo.checked_pow(e)?;
    let b = hi.checked_pow(e)?;
    if e % 2 == 1 {
        Some((a, b))
    } else if lo <= 0 && 0 <= hi {
        Some((0, a.max(b)))
    } else {
        Some((a.min(b), a.max(b)))
    }
}

enum Norm {
    Contra,
    Trivial,
    Keep(Lin),
}

fn norm(mut l: Lin) -> Result<Norm, Stop> {
    l.co.retain(|_, a| *a != 0);
    if l.co.is_empty() {
        return Ok(if l.c >= 0 {
            Norm::Trivial
        } else {
            Norm::Contra
        });
    }
    let mut g = 0i128;
    for a in l.co.values() {
        g = gcd(g, a.checked_abs().ok_or(Stop::ResourceLimit)?);
    }
    if g > 1 {
        for a in l.co.values_mut() {
            *a /= g;
        }
        l.c = l.c.div_euclid(g);
    }
    Ok(Norm::Keep(l))
}

fn gcd(a: i128, b: i128) -> i128 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// `p`（`x` の係数が正）と `n`（負）から `x` を消した制約。
fn combine(p: &Lin, n: &Lin, x: usize) -> Result<Lin, Stop> {
    let ap = p.co[&x];
    let an = n.co[&x].checked_neg().ok_or(Stop::ResourceLimit)?;
    let mut co: BTreeMap<usize, i128> = BTreeMap::new();
    for (v, a) in &p.co {
        if *v != x {
            let t = a.checked_mul(an).ok_or(Stop::ResourceLimit)?;
            let e = co.entry(*v).or_insert(0);
            *e = e.checked_add(t).ok_or(Stop::ResourceLimit)?;
        }
    }
    for (v, a) in &n.co {
        if *v != x {
            let t = a.checked_mul(ap).ok_or(Stop::ResourceLimit)?;
            let e = co.entry(*v).or_insert(0);
            *e = e.checked_add(t).ok_or(Stop::ResourceLimit)?;
        }
    }
    let c =
        p.c.checked_mul(an)
            .and_then(|a| n.c.checked_mul(ap).and_then(|b| a.checked_add(b)))
            .ok_or(Stop::ResourceLimit)?;
    Ok(Lin { co, c })
}
