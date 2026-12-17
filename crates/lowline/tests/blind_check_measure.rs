//! How far the precision an engine promises stands from the one its suggestions really have, when people take some of
//! the wrong ones — by which settlements are counted ([`Counting`]) and how checks are drawn ([`lowline::Recheck`]).
//! A simulated form in a closed loop: what people save, wrong values too, is what the next suggestions rest on. The
//! engine is driven as a host drives it. A measurement, not a check: run it with
//! `cargo test --release --features gil --test blind_check_measure -- --ignored --nocapture` (tab-separated lines).
#![cfg(feature = "gil")]

use std::collections::BTreeMap;

use lowline::gil::{Counting, Engine, Tune};
use lowline::{Draft, Field, FieldKind, FieldValue, Form, Inference, Recheck, SettledBy};

const RECORDS: usize = 1500;
const SEEDS: u64 = 20;
/// Suggestions drawn to be checked before [`Arm::FirstOnly`] stops checking.
const FIRST: usize = 50;
/// Checks a field gathers before [`Arm::UntilChecked`] stops counting what was taken from a suggestion.
const UNTIL: usize = 20;
/// A run that showed fewer suggestions than this says too little to be averaged.
const ENOUGH: usize = 30;
const OWNERS: [&str; 4] = ["kim", "lee", "park", "choi"];

/// A fixed sequence in [0, 1), the same on every run.
struct Rolls(u64);

impl Rolls {
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Arm {
    /// Every value a person settled counts, taken ones too.
    Settled,
    /// Every value until the field has [`UNTIL`] checks, then as `Unprompted`.
    UntilChecked,
    /// Checks, weighted by how rarely they were drawn, and values written with nothing in view.
    Unprompted,
    /// As `Unprompted`, with every check said to have been drawn for certain.
    Unweighted,
    /// As `Unprompted`, the first suggestions all checked and none after.
    FirstOnly,
    /// As `Unprompted`, the threshold held at the low end of the interval over all answers.
    Pooled,
}

const ARMS: [Arm; 6] = [
    Arm::Settled,
    Arm::UntilChecked,
    Arm::Unprompted,
    Arm::Unweighted,
    Arm::FirstOnly,
    Arm::Pooled,
];

/// The people and the records: how often a customer's owner is the usual one, how often a wrong suggestion in view is
/// taken, and how often a person with nothing in view writes a wrong value.
#[derive(Clone, Copy, Debug)]
struct World {
    usual: f64,
    takes_wrong: f64,
    errs: f64,
}

#[derive(Clone, Copy, Debug, Default)]
struct Shown {
    count: usize,
    right: usize,
    promised: f64,
}

impl Shown {
    fn add(&mut self, promise: f64, right: bool) {
        self.count += 1;
        self.right += usize::from(right);
        self.promised += promise;
    }

    /// The precision promised, on average, less the precision there was.
    fn inflation(&self) -> f64 {
        (self.promised - self.right as f64) / self.count as f64
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Run {
    all: Shown,
    /// The suggestions shown while the field had fewer than [`UNTIL`] checks, and those after.
    before: Shown,
    after: Shown,
    first: Option<usize>,
    wrong_saved: usize,
}

fn other_than(value: usize, rolls: &mut Rolls) -> usize {
    (value + 1 + rolls.below(OWNERS.len() - 1)) % OWNERS.len()
}

fn run(arm: Arm, world: World, seed: u64) -> Run {
    let form = Form {
        fields: vec![
            Field::new("customer", FieldKind::Text),
            Field::choice("owner", OWNERS),
        ],
    };
    let tune = Tune {
        counting: match arm {
            Arm::Settled => Counting::Settled,
            Arm::UntilChecked => Counting::SettledUntilChecked { checks: UNTIL },
            _ => Counting::Unprompted,
        },
        rule: if arm == Arm::Pooled {
            gil::replay::ThresholdRule::Pooled
        } else {
            gil::replay::ThresholdRule::EveryBand
        },
        ..Tune::default()
    };
    let fields = form.resolve(Inference::ClosedChoices).unwrap();
    let mut engine = Engine::new("intake", fields, tune).unwrap();
    // The world's rolls are drawn alike in every arm, so the arms see the same customers and the same true owners.
    let mut world_rolls = Rolls(seed);
    let mut rolls = Rolls(seed ^ 0x9e37_79b9_7f4a_7c15);
    let mut records = Vec::new();
    let mut out = Run::default();
    let mut checks = 0;
    for i in 0..RECORDS {
        let customer = world_rolls.below(12);
        let usual = customer % OWNERS.len();
        let truth = if world_rolls.next() < world.usual {
            usual
        } else {
            other_than(usual, &mut world_rolls)
        };
        let id = format!("r{i}");
        let mut values = BTreeMap::from([(
            "customer".to_owned(),
            FieldValue::from(format!("c{customer}")),
        )]);
        let proposals = engine.propose(&id, &values, &BTreeMap::new()).unwrap();
        let proposal = &proposals[0];
        let mut draft = Draft::new();
        let alone = |rolls: &mut Rolls| {
            if rolls.next() < world.errs {
                other_than(truth, rolls)
            } else {
                truth
            }
        };
        let saved = match &proposal.suggestion {
            None => alone(&mut rolls),
            Some(suggestion) => {
                let rate = match arm {
                    Arm::FirstOnly if checks < FIRST => 1.0,
                    Arm::FirstOnly => 0.0,
                    _ => 0.05,
                };
                if let Some(probability) = (Recheck { rate }).draw(proposal, rolls.next()) {
                    let said = if arm == Arm::Unweighted {
                        1.0
                    } else {
                        probability
                    };
                    draft.hold_proposed(proposal, said);
                    checks += 1;
                    alone(&mut rolls)
                } else {
                    draft.show_proposed(proposal);
                    out.first.get_or_insert(i + 1);
                    let offered = OWNERS.iter().position(|o| *o == suggestion.value).unwrap();
                    let promise = proposal.promise.expect("an answer of the decider promises");
                    out.all.add(promise, offered == truth);
                    if checks < UNTIL {
                        out.before.add(promise, offered == truth);
                    } else {
                        out.after.add(promise, offered == truth);
                    }
                    if offered == truth || rolls.next() < world.takes_wrong {
                        offered
                    } else {
                        truth
                    }
                }
            }
        };
        out.wrong_saved += usize::from(saved != truth);
        values.insert("owner".to_owned(), FieldValue::from(OWNERS[saved]));
        records.push(
            engine
                .settle(&id, &values, &draft, SettledBy::Person, i as i64)
                .unwrap(),
        );
        if engine.stale().is_some() {
            engine.tune(&records);
        }
    }
    out
}

/// The mean over the runs that showed enough, and how many did.
fn mean(runs: &[Run], of: impl Fn(&Run) -> Shown) -> (String, usize) {
    let kept: Vec<f64> = runs
        .iter()
        .map(of)
        .filter(|s| s.count >= ENOUGH)
        .map(|s| s.inflation())
        .collect();
    let mean = kept.iter().sum::<f64>() / kept.len() as f64;
    (
        if kept.is_empty() {
            "-".to_owned()
        } else {
            format!("{mean:+.3}")
        },
        kept.len(),
    )
}

#[test]
#[ignore = "a measurement; run it with --ignored --nocapture"]
fn how_far_a_promise_stands_from_the_precision_there_is() {
    println!(
        "arm\tusual\ttakes_wrong\terrs\tinflation\truns\tbefore\truns\tafter\truns\tprecision\tshown\tfirst\twrong_saved"
    );
    for usual in [0.6, 0.75, 0.9] {
        for takes_wrong in [0.0, 0.3, 0.6] {
            for errs in [0.0, 0.1] {
                let world = World {
                    usual,
                    takes_wrong,
                    errs,
                };
                for arm in ARMS {
                    let runs: Vec<Run> = std::thread::scope(|scope| {
                        let handles: Vec<_> = (1..=SEEDS)
                            .map(|seed| scope.spawn(move || run(arm, world, seed)))
                            .collect();
                        handles.into_iter().map(|h| h.join().unwrap()).collect()
                    });
                    let (all, n) = mean(&runs, |r| r.all);
                    let (before, b) = mean(&runs, |r| r.before);
                    let (after, a) = mean(&runs, |r| r.after);
                    let shown: usize = runs.iter().map(|r| r.all.count).sum();
                    let right: usize = runs.iter().map(|r| r.all.right).sum();
                    let total = (RECORDS * runs.len()) as f64;
                    let mut firsts: Vec<usize> = runs.iter().filter_map(|r| r.first).collect();
                    firsts.sort_unstable();
                    println!(
                        "{arm:?}\t{usual}\t{takes_wrong}\t{errs}\t{all}\t{n}\t{before}\t{b}\t{after}\t{a}\t{}\t{:.3}\t{}\t{:.3}",
                        if shown == 0 {
                            "-".to_owned()
                        } else {
                            format!("{:.3}", right as f64 / shown as f64)
                        },
                        shown as f64 / total,
                        firsts
                            .get(firsts.len() / 2)
                            .map_or("-".to_owned(), |f| f.to_string()),
                        runs.iter().map(|r| r.wrong_saved).sum::<usize>() as f64 / total,
                    );
                }
            }
        }
    }
}
