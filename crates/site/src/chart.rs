//! The leaderboard chart: score against wall-clock time, one dot per run, its
//! shape set by the run's runtime and version. Rendered as static SVG with an
//! HTML key; colours come from CSS variables in the page.

use crate::board::Entry;
use crate::html::escape;

const WIDTH: f64 = 720.0;
const HEIGHT: f64 = 380.0;
const LEFT: f64 = 56.0;
const RIGHT: f64 = 24.0;
const TOP: f64 = 16.0;
const BOTTOM: f64 = 48.0;
/// ponytail: labels are not collision-checked, so past this many models only the
/// hover tooltip and the table name the dots. Each model is labelled once, on its
/// best run; its other runs are told apart by hovering.
const MAX_LABELLED: usize = 8;
/// ponytail: one marker shape per runtime and version, in name order. Past this many
/// on one chart the shapes repeat, and only the key, the tooltip and the table tell
/// those runtimes apart. A colour per runtime is the upgrade path.
const SHAPES: usize = 4;

pub fn chart(entries: &[Entry]) -> String {
    let plot_w = WIDTH - LEFT - RIGHT;
    let plot_h = HEIGHT - TOP - BOTTOM;
    let bottom = HEIGHT - BOTTOM;
    let max_ms = entries.iter().map(|e| e.wall_ms).max().unwrap_or(0);
    // One unit for the whole axis, chosen from the slowest model.
    let (unit, unit_ms) = match max_ms {
        0..180_000 => ("seconds", 1000.0),
        180_000..10_800_000 => ("minutes", 60_000.0),
        _ => ("hours", 3_600_000.0),
    };
    let (step, end) = axis(max_ms as f64 / unit_ms);
    let x = |value: f64| LEFT + value / end * plot_w;
    let y = |score: f64| bottom - score * plot_h;

    let mut svg = format!(
        r#"<svg viewBox="0 0 {WIDTH} {HEIGHT}" role="img" aria-label="Score against time to finish, one dot per model. The table below has the same data.">"#
    );
    for percent in [0, 25, 50, 75, 100] {
        let gy = y(percent as f64 / 100.0);
        svg += &format!(
            r#"<line class="grid" x1="{LEFT}" x2="{}" y1="{gy}" y2="{gy}"/><text class="tick" x="{}" y="{}" text-anchor="end">{percent}%</text>"#,
            WIDTH - RIGHT,
            LEFT - 8.0,
            gy + 4.0
        );
    }
    let ticks = (end / step).round() as u32;
    for i in 0..=ticks {
        let value = i as f64 * step;
        // Trim float noise such as 0.30000000000000004.
        let label = format!("{value:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string();
        svg += &format!(
            r#"<text class="tick" x="{}" y="{}" text-anchor="middle">{label}</text>"#,
            x(value),
            bottom + 18.0
        );
    }
    svg += &format!(
        r#"<text class="axis" x="{}" y="{}" text-anchor="middle">Time to finish in {unit} (left is faster)</text>"#,
        LEFT + plot_w / 2.0,
        HEIGHT - 8.0
    );

    let mut models: Vec<&str> = entries.iter().map(|e| e.model.as_str()).collect();
    models.sort();
    models.dedup();
    let mut runtimes: Vec<&str> = entries.iter().map(|e| e.runtime.as_str()).collect();
    runtimes.sort();
    runtimes.dedup();
    let mut labelled: Vec<&str> = Vec::new();
    for entry in entries {
        let (cx, cy) = (x(entry.wall_ms as f64 / unit_ms), y(entry.score));
        let name = escape(&entry.model);
        let shape = runtimes.binary_search(&entry.runtime.as_str()).unwrap();
        svg += &format!(
            r#"<g class="point"><title>{name}: {:.0}% in {} on {}</title>{}<circle class="hit" cx="{cx}" cy="{cy}" r="14"/>"#,
            entry.score * 100.0,
            duration(entry.wall_ms),
            escape(&entry.runtime),
            marker(shape, cx, cy)
        );
        // Entries are best first, so a model's first dot is its best run.
        if models.len() <= MAX_LABELLED && !labelled.contains(&entry.model.as_str()) {
            labelled.push(&entry.model);
            // Keep the label inside the plot: flip it to the left of dots near the right edge.
            let (dx, anchor) = if cx > LEFT + plot_w * 0.7 {
                (-10.0, "end")
            } else {
                (10.0, "start")
            };
            svg += &format!(
                r#"<text class="label" x="{}" y="{}" text-anchor="{anchor}">{name}</text>"#,
                cx + dx,
                cy + 4.0
            );
        }
        svg += "</g>";
    }
    svg += "</svg>";
    if runtimes.len() > 1 {
        svg += "\n<ul class=\"key\">";
        for (shape, runtime) in runtimes.iter().enumerate() {
            svg += &format!(
                r#"<li><svg viewBox="-7 -7 14 14" aria-hidden="true">{}</svg> {}</li>"#,
                marker(shape, 0.0, 0.0),
                escape(runtime)
            );
        }
        svg += "</ul>";
    }
    svg
}

/// A dot centred on (`cx`, `cy`): a circle, square, triangle or diamond, all of
/// about the same visual weight.
fn marker(shape: usize, cx: f64, cy: f64) -> String {
    match shape % SHAPES {
        0 => format!(r#"<circle class="dot" cx="{cx}" cy="{cy}" r="5"/>"#),
        1 => format!(
            r#"<rect class="dot" x="{}" y="{}" width="9" height="9"/>"#,
            cx - 4.5,
            cy - 4.5
        ),
        2 => format!(
            r#"<path class="dot" d="M{cx} {}L{} {}L{} {}Z"/>"#,
            cy - 6.0,
            cx + 5.5,
            cy + 4.0,
            cx - 5.5,
            cy + 4.0
        ),
        _ => format!(
            r#"<path class="dot" d="M{cx} {}L{} {cy}L{cx} {}L{} {cy}Z"/>"#,
            cy - 6.0,
            cx + 6.0,
            cy + 6.0,
            cx - 6.0
        ),
    }
}

/// A round tick step and axis end that cover `max` in about five ticks.
pub fn axis(max: f64) -> (f64, f64) {
    if max <= 0.0 {
        return (0.2, 1.0);
    }
    let rough = max / 5.0;
    let magnitude = 10f64.powf(rough.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0]
        .into_iter()
        .map(|m| m * magnitude)
        .find(|s| *s >= rough * 0.999)
        .unwrap();
    // Round away float noise so ticks land on exact values.
    let round = |v: f64| (v * 1e6).round() / 1e6;
    (round(step), round((max / step - 1e-9).ceil() * step))
}

/// `42.3 s`, `12.5 min` or `3.2 h`, whichever reads best.
pub fn duration(ms: u64) -> String {
    match ms {
        0..180_000 => format!("{:.1} s", ms as f64 / 1000.0),
        180_000..10_800_000 => format!("{:.1} min", ms as f64 / 60_000.0),
        _ => format!("{:.1} h", ms as f64 / 3_600_000.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(model: &str, score: f64, wall_ms: u64) -> Entry {
        Entry {
            model: model.into(),
            score,
            wall_ms,
            output_tokens: 1,
            reasoning_tokens: None,
            started_at_unix: 0,
            runtime: "llama.cpp 1".into(),
        }
    }

    #[test]
    fn axis_steps_are_round_numbers() {
        assert_eq!(axis(47.0), (10.0, 50.0));
        assert_eq!(axis(100.0), (20.0, 100.0));
        assert_eq!(axis(7.3), (2.0, 8.0));
        assert_eq!(axis(0.4), (0.1, 0.4));
        assert_eq!(axis(0.0), (0.2, 1.0));
    }

    #[test]
    fn durations_pick_a_readable_unit() {
        assert_eq!(duration(42_300), "42.3 s");
        assert_eq!(duration(750_000), "12.5 min");
        assert_eq!(duration(11_520_000), "3.2 h");
    }

    #[test]
    fn draws_one_labelled_dot_per_model() {
        let svg = chart(&[entry("alpha", 0.9, 60_000), entry("beta", 0.5, 30_000)]);
        assert_eq!(svg.matches("<circle class=\"dot\"").count(), 2);
        assert!(svg.contains(">alpha</text>") && svg.contains(">beta</text>"));
        // Hover tooltip carries the exact values.
        assert!(
            svg.contains("<title>alpha: 90% in 60.0 s on llama.cpp 1</title>"),
            "{svg}"
        );
    }

    #[test]
    fn each_runtime_gets_its_own_marker_and_a_key_entry() {
        let on = |runtime: &str, wall_ms| Entry {
            runtime: runtime.into(),
            ..entry("alpha", 0.9, wall_ms)
        };
        let svg = chart(&[
            on("llama.cpp 2", 55_000),
            on("llama.cpp 1", 109_000),
            on("llama.cpp 1", 110_000),
        ]);
        let (plot, key) = svg.split_at(svg.find("<ul class=\"key\">").expect("a key"));
        assert_eq!(plot.matches("<circle class=\"dot\"").count(), 2, "{svg}");
        assert_eq!(plot.matches("<rect class=\"dot\"").count(), 1, "{svg}");
        // The model is still labelled once; the shape tells its runtimes apart.
        assert_eq!(plot.matches(">alpha</text>").count(), 1);
        let first = key.find("llama.cpp 1</li>").unwrap();
        let second = key.find("llama.cpp 2</li>").unwrap();
        assert!(first < second);
        assert!(key[..first].contains("<circle class=\"dot\""));
        assert!(key[first..second].contains("<rect class=\"dot\""));
    }

    #[test]
    fn one_runtime_needs_no_key() {
        let svg = chart(&[entry("alpha", 0.9, 60_000), entry("beta", 0.5, 30_000)]);
        assert!(!svg.contains("class=\"key\""));
    }

    #[test]
    fn markers_repeat_past_the_last_shape_but_every_runtime_is_in_the_key() {
        let many: Vec<_> = (0..SHAPES + 1)
            .map(|i| Entry {
                runtime: format!("rt{i}"),
                ..entry("m", 0.5, 1000 * (i as u64 + 1))
            })
            .collect();
        let svg = chart(&many);
        assert_eq!(svg.matches("<li>").count(), many.len());
        assert_eq!(svg.matches("<title>").count(), many.len());
    }

    #[test]
    fn faster_is_further_left_and_better_is_higher() {
        let svg = chart(&[entry("fast-good", 1.0, 10_000), entry("slow-bad", 0.0, 50_000)]);
        let at = |name: &str| {
            let dot = svg.split("<g class=\"point\">").find(|g| g.contains(name)).unwrap();
            let num = |attr: &str| {
                dot.split(&format!("{attr}=\""))
                    .nth(1)
                    .unwrap()
                    .split('"')
                    .next()
                    .unwrap()
                    .parse::<f64>()
                    .unwrap()
            };
            (num("cx"), num("cy"))
        };
        let (fast, slow) = (at("fast-good"), at("slow-bad"));
        assert!(fast.0 < slow.0 && fast.1 < slow.1);
        assert_eq!(fast.1, TOP);
        assert_eq!(slow.1, HEIGHT - BOTTOM);
    }

    #[test]
    fn repeated_runs_are_separate_dots_under_one_label() {
        let svg = chart(&[
            entry("alpha", 0.9, 60_000),
            entry("alpha", 0.9, 61_000),
            entry("alpha", 0.8, 59_000),
        ]);
        assert_eq!(svg.matches("<circle class=\"dot\"").count(), 3);
        assert_eq!(svg.matches("<title>alpha").count(), 3);
        assert_eq!(svg.matches(">alpha</text>").count(), 1);
    }

    #[test]
    fn crowded_charts_drop_direct_labels_but_keep_tooltips() {
        let many: Vec<_> = (0..MAX_LABELLED + 1)
            .map(|i| entry(&format!("m{i}"), 0.5, 1000 * (i as u64 + 1)))
            .collect();
        let svg = chart(&many);
        assert!(!svg.contains("class=\"label\""));
        assert_eq!(svg.matches("<title>").count(), many.len());
    }

    #[test]
    fn model_names_are_escaped() {
        let svg = chart(&[entry("<script>", 0.5, 1000)]);
        assert!(!svg.contains("<script>") && svg.contains("&lt;script&gt;"));
    }

    #[test]
    fn runtimes_are_escaped() {
        let svg = chart(&[
            entry("m", 0.5, 1000),
            Entry {
                runtime: "<script>".into(),
                ..entry("m", 0.5, 2000)
            },
        ]);
        assert!(!svg.contains("<script>"), "{svg}");
        assert_eq!(svg.matches("&lt;script&gt;").count(), 2, "tooltip and key: {svg}");
    }
}
