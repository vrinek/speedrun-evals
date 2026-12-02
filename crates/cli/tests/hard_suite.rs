//! Recomputes every answer in `benchmarks/hard.toml` from its prompt, so a wrong
//! answer or a typo in a prompt fails here instead of failing the models.

use speedrun_core::Suite;
use std::collections::{HashMap, VecDeque};

const SUITE: &str = include_str!("../../../benchmarks/hard.toml");

/// Every task in the suite, in order. Adding a task without a check below fails a test.
const CHECKED: &[&str] = &[
    "long-multiply",
    "power-mod",
    "digit-sum",
    "coin-ways",
    "days-between",
    "knights",
    "houses",
    "jugs",
    "roads",
    "python-default",
    "python-loop",
    "python-slices",
    "python-calls",
    "python-floor",
    "rust-shadow",
    "rust-wrap",
    "rust-sort",
    "rust-dedup",
    "js-coerce",
    "js-closure",
    "c-int",
    "c-pointer",
    "go-slices",
    "filter-words",
    "second-letters",
    "letter-count",
    "cipher",
    "ledger",
    "staff",
    "inventory",
];

fn prompt(id: &str) -> String {
    let suite = Suite::parse(SUITE).unwrap();
    let task = suite.tasks.into_iter().find(|t| t.id == id);
    task.unwrap_or_else(|| panic!("no task {id}")).prompt
}

fn check(id: &str, computed: impl ToString) {
    let suite = Suite::parse(SUITE).unwrap();
    let task = suite.tasks.iter().find(|t| t.id == id).unwrap();
    assert_eq!(task.answer, computed.to_string(), "{id}");
}

/// Every run of digits in the text, in order.
fn numbers(text: &str) -> Vec<u64> {
    text.split(|c: char| !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap())
        .collect()
}

/// The lines after the first blank line, up to the next blank line.
fn block(text: &str) -> Vec<&str> {
    text.lines()
        .skip_while(|l| !l.trim().is_empty())
        .skip(1)
        .take_while(|l| !l.trim().is_empty())
        .collect()
}

/// Asserts the prompt quotes `code` exactly, so the Rust model below it runs the same program.
fn quotes(id: &str, code: &str) {
    assert!(prompt(id).contains(code.trim()), "{id}: the prompt's program differs");
}

/// Every ordering of 0..5.
fn permutations() -> Vec<[usize; 5]> {
    let mut out = Vec::new();
    for n in 0..5usize.pow(5) {
        let p: [usize; 5] = std::array::from_fn(|i| n / 5usize.pow(i as u32) % 5);
        if (0..5).all(|v| p.contains(&v)) {
            out.push(p);
        }
    }
    out
}

#[test]
fn the_suite_is_hard_v1_and_every_task_is_checked() {
    let suite = Suite::parse(SUITE).unwrap();
    assert_eq!((suite.name.as_str(), suite.version), ("hard", 1));
    // Reasoning models were cut off at 4096 on the long tasks in a trial run.
    assert_eq!(suite.max_tokens, 8192);
    // Room for the longest prompt next to a full-length answer.
    assert_eq!(suite.context_tokens, 16384);
    let ids: Vec<_> = suite.tasks.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, CHECKED);
}

#[test]
fn every_answer_passes_its_own_check() {
    for task in Suite::parse(SUITE).unwrap().tasks {
        assert!(!task.answer.is_empty() && !task.answer.contains('\n'), "{}", task.id);
        assert!(task.passed(&format!("working\nANSWER: {}", task.answer)), "{}", task.id);
    }
}

#[test]
fn long_multiply() {
    let [a, b] = numbers(&prompt("long-multiply"))[..] else {
        panic!()
    };
    check("long-multiply", a * b);
}

#[test]
fn power_mod() {
    let [base, exp, modulus] = numbers(&prompt("power-mod"))[..] else {
        panic!()
    };
    check("power-mod", (0..exp).fold(1, |acc, _| acc * base % modulus));
}

#[test]
fn digit_sum() {
    let [from, to, sum] = numbers(&prompt("digit-sum"))[..] else {
        panic!()
    };
    let digit_sum = |n: u64| n.to_string().bytes().map(|b| u64::from(b - b'0')).sum::<u64>();
    check("digit-sum", (from..=to).filter(|&n| digit_sum(n) == sum).count());
}

#[test]
fn coin_ways() {
    let [total, coins @ ..] = &numbers(&prompt("coin-ways"))[..] else {
        panic!()
    };
    assert_eq!(coins.len(), 4);
    let total = *total as usize;
    let mut ways = vec![0u64; total + 1];
    ways[0] = 1;
    for &coin in coins {
        for amount in coin as usize..=total {
            ways[amount] += ways[amount - coin as usize];
        }
    }
    check("coin-ways", ways[total]);
}

#[test]
fn days_between() {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    // Days since 1 January of year 0, counting each year's days and months in full.
    fn day_number(day: u64, month: usize, year: u64) -> u64 {
        let leap = |y: u64| y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
        let years: u64 = (0..year).map(|y| if leap(y) { 366 } else { 365 }).sum();
        let lengths = [
            31,
            if leap(year) { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        years + lengths[..month].iter().sum::<u64>() + day
    }
    let text = prompt("days-between");
    let months: Vec<usize> = text
        .split(|c: char| !c.is_alphabetic())
        .filter_map(|w| MONTHS.iter().position(|m| *m == w))
        .collect();
    let nums = numbers(&text);
    let (&[d1, y1, d2, y2], &[m1, m2]) = (&nums[..], &months[..]) else {
        panic!()
    };
    check("days-between", day_number(d2, m2, y2) - day_number(d1, m1, y1));
}

#[test]
fn knights() {
    const NAMES: [&str; 6] = ["Ada", "Ben", "Cy", "Dee", "Eve", "Fay"];
    type Claim = fn([bool; 6]) -> bool;
    let statements: [(&str, Claim); 6] = [
        ("Ada: \"Ben and Fay are of different types.\"", |k| k[1] != k[5]),
        ("Ben: \"Exactly three of us six are knaves.\"", |k| {
            k.iter().filter(|&&x| !x).count() == 3
        }),
        ("Cy: \"Ada is a knave, or Eve is a knight, or both.\"", |k| {
            !k[0] || k[4]
        }),
        ("Dee: \"Cy and I are of different types.\"", |k| k[2] != k[3]),
        (
            "Eve: \"Ada and Fay are both knights, or Ben is a knave, or both.\"",
            |k| (k[0] && k[5]) || !k[1],
        ),
        ("Fay: \"Dee is a knave.\"", |k| !k[3]),
    ];
    let text = prompt("knights");
    for (quote, _) in &statements {
        assert!(text.contains(quote), "{quote}");
    }
    let solutions: Vec<[bool; 6]> = (0..64u32)
        .map(|n| std::array::from_fn(|i| n >> i & 1 == 1))
        .filter(|k: &[bool; 6]| statements.iter().enumerate().all(|(i, (_, claim))| claim(*k) == k[i]))
        .collect();
    assert_eq!(solutions.len(), 1, "{solutions:?}");
    let knights: Vec<_> = NAMES
        .iter()
        .zip(solutions[0])
        .filter(|(_, k)| *k)
        .map(|(n, _)| *n)
        .collect();
    check("knights", knights.join(","));
}

#[test]
fn houses() {
    const NAMES: [&str; 5] = ["Iris", "Jon", "Kai", "Lena", "Moe"];
    // Each array gives the house (0 to 4) of each person, pet or drink.
    struct Row {
        name: [usize; 5],
        pet: [usize; 5],
        drink: [usize; 5],
    }
    let (iris, jon, kai, lena, moe) = (0, 1, 2, 3, 4);
    let (cat, dog, _fish, hare, owl) = (0, 1, 2, 3, 4);
    let (coffee, juice, milk, tea, water) = (0, 1, 2, 3, 4);
    type Clue = Box<dyn Fn(&Row) -> bool>;
    let clues: Vec<(&str, Clue)> = vec![
        (
            "The milk drinker lives in house 3.",
            Box::new(move |r| r.drink[milk] == 2),
        ),
        ("Kai drinks coffee.", Box::new(move |r| r.name[kai] == r.drink[coffee])),
        (
            "The cat owner drinks tea.",
            Box::new(move |r| r.pet[cat] == r.drink[tea]),
        ),
        (
            "The juice drinker lives immediately to the right of the owl owner.",
            Box::new(move |r| r.drink[juice] == r.pet[owl] + 1),
        ),
        (
            "Jon does not live in house 1 or house 5.",
            Box::new(move |r| r.name[jon] != 0 && r.name[jon] != 4),
        ),
        (
            "The hare owner lives somewhere to the right of Moe.",
            Box::new(move |r| r.pet[hare] > r.name[moe]),
        ),
        ("Lena drinks water.", Box::new(move |r| r.name[lena] == r.drink[water])),
        (
            "The dog owner lives next to the coffee drinker.",
            Box::new(move |r| r.pet[dog].abs_diff(r.drink[coffee]) == 1),
        ),
        (
            "The tea drinker lives somewhere to the right of the juice drinker.",
            Box::new(move |r| r.drink[tea] > r.drink[juice]),
        ),
        ("Iris owns the dog.", Box::new(move |r| r.name[iris] == r.pet[dog])),
        (
            "Jon lives next to Lena.",
            Box::new(move |r| r.name[jon].abs_diff(r.name[lena]) == 1),
        ),
    ];
    let text = prompt("houses");
    let clue_lines = block(&text[text.find("\n\n").unwrap() + 1..]);
    assert_eq!(clue_lines, clues.iter().map(|(quote, _)| *quote).collect::<Vec<_>>());
    let perms = permutations();
    let mut solutions = Vec::new();
    for &name in &perms {
        for &pet in &perms {
            for &drink in &perms {
                let row = Row { name, pet, drink };
                if clues.iter().all(|(_, clue)| clue(&row)) {
                    solutions.push(name);
                }
            }
        }
    }
    assert_eq!(solutions.len(), 1);
    let by_house: Vec<_> = (0..5)
        .map(|house| NAMES[solutions[0].iter().position(|&h| h == house).unwrap()])
        .collect();
    check("houses", by_house.join(","));
}

#[test]
fn jugs() {
    let [small, large, target] = numbers(&prompt("jugs"))[..] else {
        panic!()
    };
    let mut steps = HashMap::from([((0, 0), 0)]);
    let mut queue = VecDeque::from([(0, 0)]);
    let answer = loop {
        let (a, b) = queue.pop_front().expect("target unreachable");
        if a == target || b == target {
            break steps[&(a, b)];
        }
        let into_b = a.min(large - b);
        let into_a = b.min(small - a);
        for next in [
            (small, b),
            (a, large),
            (0, b),
            (a, 0),
            (a - into_b, b + into_b),
            (a + into_a, b - into_a),
        ] {
            if !steps.contains_key(&next) {
                steps.insert(next, steps[&(a, b)] + 1);
                queue.push_back(next);
            }
        }
    };
    check("jugs", answer);
}

#[test]
fn roads() {
    let text = prompt("roads");
    assert!(text.contains("from A to D"));
    let lines = block(&text[text.find("\n\n").unwrap() + 1..]);
    assert_eq!(lines.len(), 20);
    let mut roads = Vec::new();
    for line in lines {
        let (route, minutes) = line.split_once(": ").unwrap();
        let minutes: u64 = minutes.strip_suffix(" minutes").unwrap().parse().unwrap();
        let words: Vec<&str> = route.split(' ').collect();
        match words[..] {
            ["Two-way", "road", "between", a, "and", b] => roads.extend([(a, b, minutes), (b, a, minutes)]),
            ["One-way", "road", "from", a, "to", b] => roads.push((a, b, minutes)),
            _ => panic!("unexpected road: {line}"),
        }
    }
    let mut best = HashMap::from([("A", 0)]);
    // Relax every road until nothing improves; fine for a graph this small.
    loop {
        let mut changed = false;
        for &(from, to, minutes) in &roads {
            if let Some(&d) = best.get(from)
                && best.get(to).is_none_or(|&old| d + minutes < old)
            {
                best.insert(to, d + minutes);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    check("roads", best["D"]);
}

#[test]
fn python_default() {
    quotes(
        "python-default",
        r#"
def push(item, bucket=[]):
    bucket.append(item)
    return len(bucket) * item

total = push(3) + push(4) + push(5, []) + push(6)
print(total)"#,
    );
    // The default list is created once and shared by every call that omits it.
    let mut shared = Vec::new();
    let mut push = |item: usize, bucket: Option<&mut Vec<usize>>| {
        let bucket = bucket.unwrap_or(&mut shared);
        bucket.push(item);
        bucket.len() * item
    };
    let total = push(3, None) + push(4, None) + push(5, Some(&mut Vec::new())) + push(6, None);
    check("python-default", total);
}

#[test]
fn python_loop() {
    quotes(
        "python-loop",
        r#"
x = 7
for i in range(1, 13):
    if x % 3 == 0:
        x = x // 3 + i
    elif x % 2 == 0:
        x = x // 2 + 3 * i
    else:
        x = 2 * x - i
print(x)"#,
    );
    let mut x: i64 = 7;
    for i in 1..13 {
        x = if x.rem_euclid(3) == 0 {
            x.div_euclid(3) + i
        } else if x.rem_euclid(2) == 0 {
            x.div_euclid(2) + 3 * i
        } else {
            2 * x - i
        };
        assert!(x > 0, "floor and Euclidean division differ below zero");
    }
    check("python-loop", x);
}

#[test]
fn python_slices() {
    quotes(
        "python-slices",
        r#"
s = "benchmarking"
t = s[::-1][2:9:2] + s[-4:] + s[1:6:3]
print(t.upper())"#,
    );
    let s: Vec<char> = "benchmarking".chars().collect();
    let reversed: Vec<char> = s.iter().rev().copied().collect();
    let mut t: String = (2..9).step_by(2).map(|i| reversed[i]).collect();
    t.extend(&s[s.len() - 4..]);
    t.extend((1..6).step_by(3).map(|i| s[i]));
    check("python-slices", t.to_uppercase());
}

#[test]
fn python_calls() {
    quotes(
        "python-calls",
        r#"
calls = 0

def f(n):
    global calls
    calls += 1
    if n < 3:
        return n
    return f(n - 1) + f(n - 3)

print(f(12), calls)"#,
    );
    fn f(n: u64, calls: &mut u64) -> u64 {
        *calls += 1;
        if n < 3 { n } else { f(n - 1, calls) + f(n - 3, calls) }
    }
    let mut calls = 0;
    let value = f(12, &mut calls);
    check("python-calls", format!("{value} {calls}"));
}

#[test]
fn python_floor() {
    quotes(
        "python-floor",
        r#"
vals = [-7 // 2, -7 % 3, 7 // -2, 7 % -3, round(2.5), round(3.5), int(-2.7)]
print(sum(vals))"#,
    );
    // Python's // rounds down and its % takes the sign of the divisor.
    let floor_div = |a: i64, b: i64| (a as f64 / b as f64).floor() as i64;
    let floor_mod = |a: i64, b: i64| a - b * floor_div(a, b);
    // Python's round() sends halves to the even neighbour; int() truncates.
    let vals = [
        floor_div(-7, 2),
        floor_mod(-7, 3),
        floor_div(7, -2),
        floor_mod(7, -3),
        2.5f64.round_ties_even() as i64,
        3.5f64.round_ties_even() as i64,
        (-2.7f64).trunc() as i64,
    ];
    check("python-floor", vals.iter().sum::<i64>());
}

// The Rust tasks run the very program the prompt shows.

#[test]
fn rust_shadow() {
    quotes(
        "rust-shadow",
        r#"
fn main() {
    let x = 5;
    let x = {
        let x = x * 2;
        x + 1
    };
    let mut v = vec![x; 3];
    for (i, e) in v.iter_mut().enumerate() {
        *e += i as i32 * x;
    }
    v.retain(|e| e % 2 == 1);
    println!("{}", v.iter().sum::<i32>());
}"#,
    );
    let x = 5;
    let x = {
        let x = x * 2;
        x + 1
    };
    let mut v = vec![x; 3];
    for (i, e) in v.iter_mut().enumerate() {
        *e += i as i32 * x;
    }
    v.retain(|e| e % 2 == 1);
    check("rust-shadow", v.iter().sum::<i32>());
}

#[test]
fn rust_wrap() {
    quotes(
        "rust-wrap",
        r#"
fn main() {
    let a: u8 = 250;
    let b = a.wrapping_add(10);
    let c = a.saturating_add(10);
    let d = (a as i8) as i32;
    let e = a.checked_mul(2).unwrap_or(7);
    println!("{}", b as i32 + c as i32 + d + e as i32);
}"#,
    );
    let a: u8 = 250;
    let b = a.wrapping_add(10);
    let c = a.saturating_add(10);
    let d = (a as i8) as i32;
    let e = a.checked_mul(2).unwrap_or(7);
    check("rust-wrap", b as i32 + c as i32 + d + e as i32);
}

#[test]
fn rust_sort() {
    quotes(
        "rust-sort",
        r#"
fn main() {
    let words = ["delta", "alpha", "echo", "bravo", "charlie"];
    let mut sorted = words.to_vec();
    sorted.sort_by_key(|w| (w.len(), *w));
    let s: String = sorted
        .iter()
        .zip(1..)
        .filter(|(_, i)| i % 2 == 1)
        .map(|(w, i)| w.chars().nth(i % 4).unwrap())
        .collect();
    println!("{s}");
}"#,
    );
    let words = ["delta", "alpha", "echo", "bravo", "charlie"];
    let mut sorted = words.to_vec();
    sorted.sort_by_key(|w| (w.len(), *w));
    let s: String = sorted
        .iter()
        .zip(1..)
        .filter(|(_, i)| i % 2 == 1)
        .map(|(w, i)| w.chars().nth(i % 4).unwrap())
        .collect();
    check("rust-sort", s);
}

#[test]
fn rust_dedup() {
    quotes(
        "rust-dedup",
        r#"
let mut v = vec![3, 1, 2, 1];
v.dedup();
v.sort();
println!("{:?}", v);"#,
    );
    let mut v = vec![3, 1, 2, 1];
    v.dedup();
    v.sort();
    check("rust-dedup", format!("{v:?}"));
}

// ponytail: the JavaScript, C and Go tasks are modelled in Rust, like the Python
// ones, so the test needs no other toolchain. Each program was also run once with
// the real one (node, gcc, go) when the task was written; do the same for new ones.

#[test]
fn js_coerce() {
    quotes(
        "js-coerce",
        r#"
const parts = [1 + "2", "3" * "4", [] + [], [10, 9, 1].sort()[0], typeof null, 0.1 + 0.2 === 0.3];
console.log(parts.join("|"));"#,
    );
    // sort() without a comparator orders by the elements' string forms.
    let mut by_text = [10, 9, 1];
    by_text.sort_by_key(|n| n.to_string());
    let parts = [
        format!("{}{}", 1, "2"), // number + string concatenates
        (3 * 4).to_string(),     // * turns both strings into numbers
        String::new(),           // two empty arrays become two empty strings
        by_text[0].to_string(),
        "object".to_string(),           // typeof null
        (0.1 + 0.2 == 0.3).to_string(), // doubles, as in JavaScript
    ];
    check("js-coerce", parts.join("|"));
}

#[test]
fn js_closure() {
    quotes(
        "js-closure",
        r#"
var fns = [];
for (var i = 0; i < 3; i++) {
  fns.push(() => i * 2);
}
for (let j = 0; j < 3; j++) {
  fns.push(() => j * 2);
}
console.log(fns.map((f) => f()).join(","));"#,
    );
    // `var i` is one variable, read after the loop has left it at 3; `let j` is a
    // fresh variable per iteration.
    let i = 3;
    let out: Vec<String> = (0..3)
        .map(|_| i * 2)
        .chain((0..3).map(|j| j * 2))
        .map(|n| n.to_string())
        .collect();
    check("js-closure", out.join(","));
}

#[test]
fn c_int() {
    quotes(
        "c-int",
        r#"
#include <stdio.h>

int main(void) {
    int a = 7, b = 2;
    unsigned char c = 250;
    c += 10;
    int d = a / b * b + a % b + (a > b) + (-a / b) + c;
    printf("%d\n", d);
    return 0;
}"#,
    );
    // Rust's integer / and % truncate toward zero, as C's do.
    let (a, b) = (7i32, 2i32);
    let c = 250u8.wrapping_add(10);
    check("c-int", a / b * b + a % b + (a > b) as i32 + (-a / b) + c as i32);
}

#[test]
fn c_pointer() {
    quotes(
        "c-pointer",
        r#"
#include <stdio.h>

int main(void) {
    int v[] = {4, 8, 15, 16, 23, 42};
    int *p = v + 1;
    int x = *p++;
    int y = *++p;
    int z = p[-2] + *(v + 5) - (int)(p - v);
    printf("%d %d %d\n", x, y, z);
    return 0;
}"#,
    );
    // The pointer is modelled as an index into v.
    let v = [4, 8, 15, 16, 23, 42];
    let mut p = 1;
    let x = v[p];
    p += 1;
    p += 1;
    let y = v[p];
    let z = v[p - 2] + v[5] - p as i32;
    check("c-pointer", format!("{x} {y} {z}"));
}

#[test]
fn go_slices() {
    quotes(
        "go-slices",
        "
package main

import \"fmt\"

func main() {
\ta := []int{1, 2, 3, 4, 5}
\tb := a[1:3]
\tb = append(b, 99)
\tb[0] = 7
\t_ = append(a[:1], 50)
\tfmt.Println(a, len(b), cap(b))
}",
    );
    // b shares a's array from index 1, so appending within its capacity (4) and
    // writing through it both change a. So does appending to a[:1].
    let mut a = [1, 2, 3, 4, 5];
    let (b_start, mut b_len, b_cap) = (1, 2, a.len() - 1);
    a[b_start + b_len] = 99;
    b_len += 1;
    a[b_start] = 7;
    a[1] = 50;
    let shown: Vec<String> = a.iter().map(|n| n.to_string()).collect();
    check("go-slices", format!("[{}] {b_len} {b_cap}", shown.join(" ")));
}

#[test]
fn filter_words() {
    let text = prompt("filter-words");
    let [list] = block(&text)[..] else { panic!() };
    let mut words: Vec<&str> = list.split(", ").filter(|w| w.matches('a').count() == 2).collect();
    words.sort_by_key(|w| (w.len(), *w));
    check("filter-words", words.join("-"));
}

#[test]
fn second_letters() {
    let text = prompt("second-letters");
    let [sentence] = block(&text)[..] else { panic!() };
    let letters: String = sentence
        .split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| w.len() >= 5)
        .map(|w| w.chars().nth(1).unwrap().to_ascii_lowercase())
        .collect();
    check("second-letters", letters);
}

#[test]
fn letter_count() {
    let text = prompt("letter-count");
    let [passage] = block(&text)[..] else { panic!() };
    check(
        "letter-count",
        passage.chars().filter(|c| c.eq_ignore_ascii_case(&'e')).count(),
    );
}

#[test]
fn cipher() {
    let text = prompt("cipher");
    let [coded] = block(&text)[..] else { panic!() };
    let decoded: String = coded
        .bytes()
        .rev()
        .map(|b| char::from((b - b'a' + 26 - 4) % 26 + b'a'))
        .collect();
    check("cipher", decoded);
}

#[test]
fn ledger() {
    let text = prompt("ledger");
    let mut balance: i64 = 0;
    let lines = block(&text);
    assert_eq!(lines.len(), 90);
    for line in lines {
        let [payer, "paid", payee, amount, "euros."] = line.split(' ').collect::<Vec<_>>()[..] else {
            panic!("unexpected payment: {line}")
        };
        let amount: i64 = amount.parse().unwrap();
        assert_ne!(payer, payee);
        if payer == "Dev" {
            balance -= amount;
        }
        if payee == "Dev" {
            balance += amount;
        }
    }
    check("ledger", balance);
}

#[test]
fn staff() {
    let text = prompt("staff");
    let lines = block(&text);
    assert_eq!(lines.len(), 60);
    let mut count = 0;
    for line in lines {
        let [_, office, role, joined] = line.split(", ").collect::<Vec<_>>()[..] else {
            panic!("unexpected employee: {line}")
        };
        let year: u32 = joined.strip_prefix("joined ").unwrap().parse().unwrap();
        assert!(["Porto", "Lisbon", "Braga"].contains(&office), "{line}");
        assert!(["engineer", "manager", "designer", "analyst"].contains(&role), "{line}");
        if office == "Porto" && year <= 2018 && role != "manager" {
            count += 1;
        }
    }
    check("staff", count);
}

#[test]
fn inventory() {
    let text = prompt("inventory");
    let first_line = text.lines().next().unwrap();
    let words: Vec<&str> = first_line.split(' ').collect();
    let start = words.iter().position(|w| w.trim_end_matches(',') == "nuts").unwrap() - 1;
    let mut nuts: i64 = words[start].parse().unwrap();
    let mut entries = Vec::new();
    for (i, line) in block(&text).into_iter().enumerate() {
        let words: Vec<&str> = line.split(' ').collect();
        assert_eq!(words[0], format!("#{:02}", i + 1), "entries are numbered in order");
        entries.push(words[1..].to_vec());
    }
    assert_eq!(entries.len(), 60);
    let voided: Vec<usize> = entries
        .iter()
        .filter(|e| e[0] == "void")
        .map(|e| e[1].trim_start_matches('#').parse().unwrap())
        .collect();
    for (i, entry) in entries.iter().enumerate() {
        if entry[0] == "void" {
            assert!(!voided.contains(&(i + 1)), "a void is never voided");
            continue;
        }
        if voided.contains(&(i + 1)) {
            continue;
        }
        let quantity: i64 = entry[1].parse().unwrap();
        if entry[2] == "nuts" {
            nuts += match entry[0] {
                "received" => quantity,
                "shipped" => -quantity,
                other => panic!("unexpected entry: {other}"),
            };
        }
    }
    check("inventory", nuts);
}
