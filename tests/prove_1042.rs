//! ADR 0094 段 1（Issue #1042）: 契約証明器の核の試験。
//!
//! 証明できる例・できない例（対象外・桁あふれ・時間切れ・空の前提）と、評価器（`ir_eval`）との差分試験。
//! 差分試験の主張: 「証明済み」の関数は、`requires` を満たす乱数の入力で `ensures` 違反の異常停止をしない。
//! 「反例」の入力は、評価器で `ensures` 違反の異常停止を再現する。

use sigil::exec::Arg;
use sigil::exec::{RunError, StopKind};
use sigil::ir_eval;
use sigil::prove::{prove_source, Options, Reason, Value, Verdict};
use std::time::Duration;

fn module(fns: &str) -> String {
    format!("module app.prove_test\n  targets server\n  trust none\n\n{fns}")
}

fn func(name: &str, params: &str, ret: &str, requires: &str, ensures: &str, body: &str) -> String {
    format!(
        "fn {name}({params}) -> {ret}\n  intent \"試験\"\n  requires {requires}\n  ensures {ensures}\n  effects none\n{{\n{body}\n}}\n\n"
    )
}

fn verdict(fns: &str, name: &str) -> Verdict {
    prove_source(&module(fns), name, &Options::default())
}

fn unverified(v: &Verdict) -> &Reason {
    match v {
        Verdict::Unverified(r) => r,
        other => panic!("Unverified のはずが {other:?}"),
    }
}

#[test]
fn proves_linear_and_branching_contracts() {
    let inc = func(
        "inc",
        "x: Int",
        "Int",
        "x < 1000",
        "result == x + 1",
        "  return x + 1;",
    );
    assert_eq!(verdict(&inc, "inc"), Verdict::Proved);

    let abs = func(
        "abs",
        "x: Int",
        "Int",
        "x > -1000000",
        "result >= 0 && (result == x || result == 0 - x)",
        "  if x < 0 {\n    return 0 - x;\n  } else {\n    return x;\n  }",
    );
    assert_eq!(verdict(&abs, "abs"), Verdict::Proved);

    let max = func(
        "max2",
        "a: Int, b: Int",
        "Int",
        "none",
        "result >= a && result >= b",
        "  if a > b {\n    return a;\n  }\n  return b;",
    );
    assert_eq!(verdict(&max, "max2"), Verdict::Proved);

    let sq = func(
        "sq",
        "x: Int",
        "Int",
        "x > -1000 && x < 1000",
        "result >= 0",
        "  let y = x * x;\n  return y;",
    );
    assert_eq!(verdict(&sq, "sq"), Verdict::Proved);

    let flag = func(
        "flag",
        "b: Bool, x: Int",
        "Int",
        "x > 0 && x < 100",
        "result > 0",
        "  if b {\n    return x;\n  }\n  return x + 1;",
    );
    assert_eq!(verdict(&flag, "flag"), Verdict::Proved);
}

#[test]
fn proves_with_callee_ensures() {
    let src = format!(
        "{}{}",
        func(
            "dbl",
            "x: Int",
            "Int",
            "x > 0 && x < 1000",
            "result == x + x",
            "  return x + x;"
        ),
        func(
            "quad",
            "x: Int",
            "Int",
            "x > 0 && x < 1000",
            "result == x + x + x + x",
            "  let a = dbl(x);\n  return dbl(a);"
        ),
    );
    // dbl(a) の requires（a < 1000）は quad の requires からは言えないが、部分正当性では
    // 「戻ったなら requires は成り立っていた」と仮定できるので証明される。
    assert_eq!(verdict(&src, "quad"), Verdict::Proved);
}

#[test]
fn finds_counterexample() {
    let bad = func(
        "bad",
        "x: Int",
        "Int",
        "x < 1000",
        "result > x",
        "  return x - 1;",
    );
    match verdict(&bad, "bad") {
        Verdict::CounterExample(args) => {
            assert_eq!(args.len(), 1);
            assert_eq!(args[0].0, "x");
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn overflow_is_not_proved() {
    let add = func(
        "add1",
        "x: Int",
        "Int",
        "none",
        "result == x + 1",
        "  return x + 1;",
    );
    assert_eq!(*unverified(&verdict(&add, "add1")), Reason::MayOverflow);
    // 乗算でも同じ。
    let mul = func(
        "mul2",
        "x: Int",
        "Int",
        "x > 0",
        "result > 0",
        "  return x * 2;",
    );
    assert_eq!(*unverified(&verdict(&mul, "mul2")), Reason::MayOverflow);
}

#[test]
fn out_of_scope_is_unverified_not_failed() {
    let div = func(
        "half",
        "x: Int",
        "Int",
        "x >= 0",
        "result >= 0",
        "  return x / 2;",
    );
    assert!(matches!(
        unverified(&verdict(&div, "half")),
        Reason::OutOfScope(_)
    ));
    // 0 除算を含む契約も対象外（Unverified。Failed にはしない）。
    let div0 = func(
        "quo",
        "x: Int, y: Int",
        "Int",
        "none",
        "result == x / y",
        "  return x / y;",
    );
    assert!(matches!(
        unverified(&verdict(&div0, "quo")),
        Reason::OutOfScope(_)
    ));

    let looped = func(
        "count",
        "n: Int",
        "Int",
        "n >= 0",
        "result == n",
        "  let mut i = 0;\n  while i < n {\n    i = i + 1;\n  }\n  return i;",
    );
    assert!(matches!(
        unverified(&verdict(&looped, "count")),
        Reason::OutOfScope(_)
    ));

    let old = func(
        "o",
        "x: Int",
        "Int",
        "none",
        "result == old(x)",
        "  return x;",
    );
    assert!(matches!(
        unverified(&verdict(&old, "o")),
        Reason::OutOfScope(_)
    ));

    let rec = func(
        "fact",
        "n: Int",
        "Int",
        "n >= 0 && n < 10",
        "result >= 1",
        "  if n == 0 {\n    return 1;\n  }\n  return fact(n - 1);",
    );
    assert!(matches!(
        unverified(&verdict(&rec, "fact")),
        Reason::OutOfScope(_)
    ));

    let eff = "fn p(x: Int) -> Int\n  intent \"t\"\n  requires none\n  ensures result == x\n  effects console\n{\n  return x;\n}\n";
    assert!(matches!(
        unverified(&verdict(eff, "p")),
        Reason::OutOfScope(_)
    ));

    let missing = verdict("", "nothing");
    assert!(matches!(unverified(&missing), Reason::OutOfScope(_)));
}

#[test]
fn no_ensures_is_no_contracts() {
    let f = func("id", "x: Int", "Int", "x > 0", "none", "  return x;");
    assert_eq!(*unverified(&verdict(&f, "id")), Reason::NoContracts);
}

#[test]
fn vacuous_requires_is_not_proved() {
    let f = func(
        "v",
        "x: Int",
        "Int",
        "x > 5 && x < 3",
        "result == 42",
        "  return x;",
    );
    assert_eq!(*unverified(&verdict(&f, "v")), Reason::VacuousRequires);
}

#[test]
fn timeout_and_resource_limit_are_unverified() {
    let f = func(
        "inc",
        "x: Int",
        "Int",
        "x < 1000",
        "result == x + 1",
        "  return x + 1;",
    );
    let src = module(&f);
    let zero = Options {
        timeout: Duration::ZERO,
        ..Options::default()
    };
    assert_eq!(
        prove_source(&src, "inc", &zero),
        Verdict::Unverified(Reason::Timeout)
    );
    let tiny = Options {
        max_steps: 0,
        ..Options::default()
    };
    assert_eq!(
        prove_source(&src, "inc", &tiny),
        Verdict::Unverified(Reason::ResourceLimit)
    );
}

// ---- レビュー指摘（PR #1043）の回帰試験 ----

/// P1(a): 入れ子の呼び出しの仮定は、外側の呼び出しが実行される経路の条件つきでだけ使える。
#[test]
fn nested_call_assumption_is_guarded_by_outer_condition() {
    let src = format!(
        "{}{}{}",
        func(
            "h",
            "x: Int",
            "Int",
            "x >= 100",
            "result == x",
            "  return x;"
        ),
        func(
            "g",
            "x: Int",
            "Int",
            "h(x) >= 0",
            "result == x",
            "  return x;"
        ),
        func(
            "f",
            "x: Int",
            "Int",
            "x >= 0",
            "result >= 100",
            "  if x >= 100 {\n    return g(x);\n  } else {\n    return x;\n  }"
        ),
    );
    // f(0) = 0 は ensures 違反。偽の Proved にしてはならない。
    assert_ne!(verdict(&src, "f"), Verdict::Proved);
    assert!(matches!(verdict(&src, "f"), Verdict::CounterExample(_)));
}

/// P1(b): 引数の演算の桁あふれは、その呼び出し自身の requires（戻った後にしか成り立たない）では示せない。
#[test]
fn later_call_assumption_cannot_discharge_earlier_overflow() {
    let src = format!(
        "{}{}",
        func(
            "g",
            "x: Int",
            "Int",
            "x < 100",
            "result == x",
            "  return x;"
        ),
        func(
            "f",
            "x: Int",
            "Int",
            "x >= 0",
            "result < 100",
            "  return g(x + 1);"
        ),
    );
    assert_ne!(verdict(&src, "f"), Verdict::Proved);
    assert_eq!(*unverified(&verdict(&src, "f")), Reason::MayOverflow);
}

/// P2: 係数が i128 の端になる制約でも落ちず、Unverified に倒れる。
#[test]
fn extreme_coefficients_do_not_panic() {
    let f = func(
        "big",
        "x: Int",
        "Int",
        "((x * 4611686018427387904) * 4611686018427387904) * (0 - 8) <= 0",
        "result == x",
        "  return x;",
    );
    assert!(matches!(verdict(&f, "big"), Verdict::Unverified(_)));
}

/// P2: requires の中の呼び出しで空虚になる場合も VacuousRequires。
#[test]
fn vacuous_requires_through_call_is_detected() {
    let src = format!(
        "{}{}",
        func(
            "g",
            "x: Int",
            "Int",
            "none",
            "result < 0",
            "  return 0 - 1;"
        ),
        func(
            "f",
            "x: Int",
            "Int",
            "g(x) > 0",
            "result == x",
            "  return x;"
        ),
    );
    assert_eq!(*unverified(&verdict(&src, "f")), Reason::VacuousRequires);
}

// ---- 差分試験 ----

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn int(&mut self) -> i64 {
        match self.next() % 6 {
            0 => (self.next() % 7) as i64 - 3,
            1 => (self.next() % 201) as i64 - 100,
            2 => (self.next() % 2001) as i64 - 1000,
            3 => i64::MAX - (self.next() % 3) as i64,
            4 => i64::MIN + (self.next() % 3) as i64,
            _ => self.next() as i64,
        }
    }
}

fn arg(v: &Value) -> Arg {
    match v {
        Value::Int(i) => Arg::Int(*i),
        Value::Bool(b) => Arg::Bool(*b),
    }
}

/// 評価器での 1 回の実行結果（`None` は正常終了）。
fn run(src: &str, name: &str, args: &[Arg]) -> Option<StopKind> {
    match ir_eval::run(src, name, args) {
        Ok(_) => None,
        Err(f) => match f.error {
            RunError::Stop(s) => Some(s.kind),
            other => panic!("異常停止以外の失敗: {other}"),
        },
    }
}

struct Case {
    name: &'static str,
    params: &'static [&'static str], // "x" は Int、"b" は Bool
    fns: String,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "inc",
            params: &["x"],
            fns: func(
                "inc",
                "x: Int",
                "Int",
                "x < 1000",
                "result == x + 1",
                "  return x + 1;",
            ),
        },
        Case {
            name: "abs",
            params: &["x"],
            fns: func(
                "abs",
                "x: Int",
                "Int",
                "x > -1000000",
                "result >= 0 && (result == x || result == 0 - x)",
                "  if x < 0 {\n    return 0 - x;\n  } else {\n    return x;\n  }",
            ),
        },
        Case {
            name: "max2",
            params: &["x", "x"],
            fns: func(
                "max2",
                "a: Int, b: Int",
                "Int",
                "none",
                "result >= a && result >= b",
                "  if a > b {\n    return a;\n  }\n  return b;",
            ),
        },
        Case {
            name: "sq",
            params: &["x"],
            fns: func(
                "sq",
                "x: Int",
                "Int",
                "x > -1000 && x < 1000",
                "result >= 0",
                "  return x * x;",
            ),
        },
        Case {
            name: "flag",
            params: &["b", "x"],
            fns: func(
                "flag",
                "b: Bool, x: Int",
                "Int",
                "x > 0 && x < 100",
                "result > 0",
                "  if b {\n    return x;\n  }\n  return x + 1;",
            ),
        },
        Case {
            name: "bad",
            params: &["x"],
            fns: func(
                "bad",
                "x: Int",
                "Int",
                "x < 1000",
                "result > x",
                "  return x - 1;",
            ),
        },
        Case {
            name: "add1",
            params: &["x"],
            fns: func(
                "add1",
                "x: Int",
                "Int",
                "none",
                "result == x + 1",
                "  return x + 1;",
            ),
        },
        Case {
            name: "lin",
            params: &["x", "x"],
            fns: func(
                "lin",
                "a: Int, b: Int",
                "Int",
                "a > 0 && b > 0 && a < 1000 && b < 1000",
                "result > a && result > b",
                "  let s = a + b;\n  return s;",
            ),
        },
        Case {
            name: "wrong_lin",
            params: &["x", "x"],
            fns: func(
                "wrong_lin",
                "a: Int, b: Int",
                "Int",
                "a > -10 && b > -10 && a < 100 && b < 100",
                "result > a && result > b",
                "  return a + b;",
            ),
        },
    ]
}

#[test]
fn differential_against_evaluator() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut proved = 0;
    let mut counterexamples = 0;
    for case in cases() {
        let src = module(&case.fns);
        let v = prove_source(&src, case.name, &Options::default());
        match &v {
            Verdict::Proved => {
                proved += 1;
                for _ in 0..8 {
                    let args: Vec<Arg> = case
                        .params
                        .iter()
                        .map(|p| {
                            if *p == "b" {
                                Arg::Bool(rng.next().is_multiple_of(2))
                            } else {
                                Arg::Int(rng.int())
                            }
                        })
                        .collect();
                    let stop = run(&src, case.name, &args);
                    assert_ne!(
                        stop,
                        Some(StopKind::EnsuresViolated),
                        "{}: 証明済みなのに ensures 違反: {args:?}",
                        case.name
                    );
                    // 部分正当性: requires を満たす入力では桁あふれの異常停止もない（証明条件 3）。
                    if stop != Some(StopKind::RequiresViolated) {
                        assert_eq!(stop, None, "{}: {args:?}", case.name);
                    }
                }
            }
            Verdict::CounterExample(inputs) => {
                counterexamples += 1;
                let args: Vec<Arg> = inputs.iter().map(|(_, v)| arg(v)).collect();
                assert_eq!(
                    run(&src, case.name, &args),
                    Some(StopKind::EnsuresViolated),
                    "{}: 反例が評価器で再現しない: {inputs:?}",
                    case.name
                );
            }
            Verdict::Unverified(Reason::MayOverflow) => {
                // 桁あふれがありうるという主張: 端の値で評価器が桁あふれで止まる例が実在する。
                let hit = [i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1]
                    .iter()
                    .any(|x| {
                        let args: Vec<Arg> = case.params.iter().map(|_| Arg::Int(*x)).collect();
                        run(&src, case.name, &args) == Some(StopKind::Overflow)
                    });
                assert!(
                    hit,
                    "{}: MayOverflow だが評価器で桁あふれが見つからない",
                    case.name
                );
            }
            other => panic!("{}: 想定外の判定 {other:?}", case.name),
        }
    }
    assert!(proved >= 5, "証明できた数が少ない: {proved}");
    assert!(counterexamples >= 2, "反例が少ない: {counterexamples}");
}
