//! Sankey diagrams (`sankey-beta`), laid out and drawn here rather than by the Mermaid renderer.
//!
//! A Sankey is rows of `source,target,amount`. Every name is a node, drawn as a thin bar; every row
//! is a band from its source's bar to its target's, as wide as its amount. Nodes stand in columns
//! by how many steps they are from a node that nothing flows into, and a node that nothing leaves
//! goes in the last column. Within a column the bars are spaced apart and moved level with what
//! they are joined to, so bands cross as little as they can. Where bands leave or reach a bar they
//! are stacked in the order of the bars at their other end, so none overlaps another there.
//!
//! The drawing follows the page: its background and text are the page's, a band takes its
//! source's colour at half strength, and nothing is blended, so it reads the same on a light page
//! and a dark one.

use std::collections::HashMap;
use std::fmt::Write as _;

use crate::Palette;

/// The width of every drawing, in points. The window scales it to the room it has.
pub const WIDTH: f32 = 760.0;
/// The width of a node's bar.
pub const NODE_WIDTH: f32 = 12.0;
/// The gap between two bars in a column.
const NODE_GAP: f32 = 18.0;
/// The room above the first bar and below the last.
const MARGIN: f32 = 6.0;
/// How many times bars are moved level with what they are joined to.
const PASSES: usize = 24;
/// The size of a node's name.
const FONT_SIZE: f32 = 13.0;
/// How far a name stands from its bar.
const LABEL_GAP: f32 = 7.0;

/// Colours for the bars, in order of first mention: strong enough for a white page and a dark one.
const COLOURS: [&str; 10] = ["#F0509E", "#3CC8F0", "#8B5CF6", "#F5A524", "#1FBF8F", "#4F7CFF", "#F26B6B", "#C04FD8", "#7AC943", "#2BB3B1"];

/// A Sankey laid out on a drawing of `width` by `height`.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub node_width: f32,
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
}

/// One node: its name, its column, and its bar from `x` across and `y0` down to `y1`.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub column: usize,
    pub value: f64,
    pub x: f32,
    pub y0: f32,
    pub y1: f32,
}

/// One band, by the index of its two nodes, with the top of where it leaves its source's bar,
/// the top of where it reaches its target's, and its width.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub source: usize,
    pub target: usize,
    pub value: f64,
    pub source_y: f32,
    pub target_y: f32,
    pub width: f32,
}

/// Whether a diagram's source is a Sankey: its first line, after any front matter and comments,
/// is `sankey-beta` (or `sankey`).
pub fn is_sankey(source: &str) -> bool {
    body_lines(source).next().is_some_and(|(_, line)| {
        let word = line.split_whitespace().next().unwrap_or("");
        word.eq_ignore_ascii_case("sankey-beta") || word.eq_ignore_ascii_case("sankey")
    })
}

/// The lines that matter, numbered from 1 as the source is: without front matter, `%%` comments
/// and blank lines.
fn body_lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut lines = source.lines().enumerate().map(|(i, l)| (i + 1, l.trim())).peekable();
    // Front matter: `---` on the first line that is not blank, up to the next `---`.
    while let Some((_, l)) = lines.peek() {
        if l.is_empty() {
            lines.next();
        } else {
            break;
        }
    }
    if lines.peek().is_some_and(|(_, l)| *l == "---") {
        lines.next();
        for (_, l) in lines.by_ref() {
            if l == "---" {
                break;
            }
        }
    }
    lines.filter(|(_, l)| !l.is_empty() && !l.starts_with("%%"))
}

/// Splits one row of comma-separated values. A field in double quotes may hold commas, and `""`
/// inside it is one quote.
fn fields(line: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut chars = line.chars().peekable();
    loop {
        while chars.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
            chars.next();
        }
        let mut field = String::new();
        if chars.peek() == Some(&'"') {
            chars.next();
            loop {
                match chars.next() {
                    Some('"') if chars.peek() == Some(&'"') => {
                        chars.next();
                        field.push('"');
                    }
                    Some('"') => break,
                    Some(c) => field.push(c),
                    None => return None,
                }
            }
            while chars.peek().is_some_and(|c| *c == ' ' || *c == '\t') {
                chars.next();
            }
            match chars.next() {
                None => {
                    out.push(field);
                    return Some(out);
                }
                Some(',') => out.push(field),
                Some(_) => return None,
            }
        } else {
            let mut comma = false;
            for c in chars.by_ref() {
                if c == ',' {
                    comma = true;
                    break;
                }
                field.push(c);
            }
            out.push(field.trim().to_string());
            if !comma {
                return Some(out);
            }
        }
    }
}

/// Reads and lays out a Sankey, or says why it cannot be one.
pub fn layout(source: &str) -> Result<Layout, String> {
    let mut names: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut pairs: Vec<(usize, usize, f64)> = Vec::new();
    let mut lines = body_lines(source);
    lines.next(); // `sankey-beta`
    for (n, line) in lines {
        let row = fields(line)
            .filter(|f| f.len() == 3)
            .ok_or_else(|| format!("Line {n} needs a source, a target and an amount, with commas between them"))?;
        let value: f64 = row[2]
            .trim()
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite() && *v >= 0.0)
            .ok_or_else(|| format!("Line {n}: '{}' is not an amount of zero or more", row[2].trim()))?;
        if row[0].is_empty() || row[1].is_empty() {
            return Err(format!("Line {n} needs a source and a target"));
        }
        if row[0] == row[1] {
            return Err(format!("Line {n}: '{}' cannot flow into itself", row[0]));
        }
        let mut id = |name: &str| -> usize {
            *index.entry(name.to_string()).or_insert_with(|| {
                names.push(name.to_string());
                names.len() - 1
            })
        };
        let (s, t) = (id(&row[0]), id(&row[1]));
        if value <= 0.0 {
            continue;
        }
        match pairs.iter_mut().find(|(a, b, _)| *a == s && *b == t) {
            Some(p) => p.2 += value,
            None => pairs.push((s, t, value)),
        }
    }
    if pairs.is_empty() {
        return Err("The Sankey has no flows: write one per line as source,target,amount".to_string());
    }
    let count = names.len();

    // Columns: steps from a node nothing flows into, found in an order where every source comes
    // before its targets. A node left over has a loop through it.
    let mut incoming = vec![0usize; count];
    for &(_, t, _) in &pairs {
        incoming[t] += 1;
    }
    let mut depth = vec![0usize; count];
    let mut ready: Vec<usize> = (0..count).filter(|&i| incoming[i] == 0).collect();
    let mut seen = 0;
    while let Some(i) = ready.pop() {
        seen += 1;
        for &(s, t, _) in &pairs {
            if s == i {
                depth[t] = depth[t].max(depth[i] + 1);
                incoming[t] -= 1;
                if incoming[t] == 0 {
                    ready.push(t);
                }
            }
        }
    }
    if seen < count {
        return Err("The flows loop back on themselves; a Sankey must only flow forward".to_string());
    }
    let last = depth.iter().copied().max().unwrap_or(0);
    let column: Vec<usize> = (0..count).map(|i| if pairs.iter().any(|&(s, _, _)| s == i) { depth[i] } else { last }).collect();
    let columns = last + 1;

    let value: Vec<f64> = (0..count)
        .map(|i| {
            let into: f64 = pairs.iter().filter(|p| p.1 == i).map(|p| p.2).sum();
            let out: f64 = pairs.iter().filter(|p| p.0 == i).map(|p| p.2).sum();
            into.max(out)
        })
        .collect();

    // The height: enough for the busiest column to keep its bars apart and still show them.
    let per_column: Vec<Vec<usize>> = (0..columns).map(|c| (0..count).filter(|&i| column[i] == c).collect()).collect();
    let busiest = per_column.iter().map(Vec::len).max().unwrap_or(1);
    let height = (busiest as f32 * 46.0 + 2.0 * MARGIN).clamp(300.0, 640.0);
    let ky = per_column
        .iter()
        .filter(|ids| !ids.is_empty())
        .map(|ids| {
            let total: f64 = ids.iter().map(|&i| value[i]).sum();
            let room = height - 2.0 * MARGIN - (ids.len() as f32 - 1.0) * NODE_GAP;
            room / total as f32
        })
        .fold(f32::INFINITY, f32::min);
    if !(ky.is_finite() && ky > 0.0) {
        return Err("The Sankey has too many nodes in one column to draw".to_string());
    }

    let step = if columns > 1 { (WIDTH - NODE_WIDTH) / (columns - 1) as f32 } else { 0.0 };
    let mut nodes: Vec<Node> = (0..count)
        .map(|i| Node { name: names[i].clone(), column: column[i], value: value[i], x: column[i] as f32 * step, y0: 0.0, y1: value[i] as f32 * ky })
        .collect();
    // First places: each column stacked from the top in the order the names came, then centred.
    for ids in &per_column {
        let mut y = MARGIN;
        for &i in ids {
            let h = nodes[i].y1 - nodes[i].y0;
            nodes[i].y0 = y;
            nodes[i].y1 = y + h;
            y += h + NODE_GAP;
        }
        let spare = height - MARGIN - (y - NODE_GAP);
        for &i in ids {
            nodes[i].y0 += spare / 2.0;
            nodes[i].y1 += spare / 2.0;
        }
    }
    // Move each bar towards the middle of what it is joined to, a little less each pass, going
    // right and then left, and keep each column apart and inside the drawing.
    let centre = |n: &Node| (n.y0 + n.y1) / 2.0;
    for pass in 0..PASSES {
        let strength = 0.99_f32.powi(pass as i32) * 0.8;
        let forward = pass % 2 == 0;
        let order: Vec<usize> = if forward { (1..columns).collect() } else { (0..columns.saturating_sub(1)).rev().collect() };
        for c in order {
            for &i in &per_column[c] {
                let (mut sum, mut weight) = (0.0_f64, 0.0_f64);
                for &(s, t, v) in &pairs {
                    let other = if forward && t == i {
                        Some(s)
                    } else if !forward && s == i {
                        Some(t)
                    } else {
                        None
                    };
                    if let Some(o) = other {
                        sum += f64::from(centre(&nodes[o])) * v;
                        weight += v;
                    }
                }
                if weight > 0.0 {
                    let shift = ((sum / weight) as f32 - centre(&nodes[i])) * strength;
                    nodes[i].y0 += shift;
                    nodes[i].y1 += shift;
                }
            }
            spread(&mut nodes, &per_column[c], height);
        }
    }
    for ids in &per_column {
        spread(&mut nodes, ids, height);
    }

    // Bands: stacked where they leave a bar in the order of their targets, and where they reach
    // one in the order of their sources.
    let mut links: Vec<Link> =
        pairs.iter().map(|&(s, t, v)| Link { source: s, target: t, value: v, source_y: 0.0, target_y: 0.0, width: v as f32 * ky }).collect();
    for i in 0..count {
        let mut out: Vec<usize> = (0..links.len()).filter(|&k| links[k].source == i).collect();
        out.sort_by(|&a, &b| nodes[links[a].target].y0.total_cmp(&nodes[links[b].target].y0).then(a.cmp(&b)));
        let mut y = nodes[i].y0;
        for k in out {
            links[k].source_y = y;
            y += links[k].width;
        }
        let mut into: Vec<usize> = (0..links.len()).filter(|&k| links[k].target == i).collect();
        into.sort_by(|&a, &b| nodes[links[a].source].y0.total_cmp(&nodes[links[b].source].y0).then(a.cmp(&b)));
        let mut y = nodes[i].y0;
        for k in into {
            links[k].target_y = y;
            y += links[k].width;
        }
    }
    Ok(Layout { width: WIDTH, height, node_width: NODE_WIDTH, nodes, links })
}

/// Keeps the bars of one column apart by at least the gap and inside the drawing: pushed down
/// where they overlap, then back up from the bottom where the last runs off it.
fn spread(nodes: &mut [Node], ids: &[usize], height: f32) {
    let mut sorted = ids.to_vec();
    sorted.sort_by(|&a, &b| nodes[a].y0.total_cmp(&nodes[b].y0).then(a.cmp(&b)));
    let mut y = MARGIN;
    for &i in &sorted {
        let shift = y - nodes[i].y0;
        if shift > 0.0 {
            nodes[i].y0 += shift;
            nodes[i].y1 += shift;
        }
        y = nodes[i].y1 + NODE_GAP;
    }
    let mut bottom = height - MARGIN;
    for &i in sorted.iter().rev() {
        let shift = nodes[i].y1 - bottom;
        if shift > 0.0 {
            nodes[i].y0 -= shift;
            nodes[i].y1 -= shift;
        }
        bottom = nodes[i].y0 - NODE_GAP;
    }
}

/// Writes a name into SVG text.
fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Draws a Sankey as an SVG document in the page's colours, or says why it cannot.
pub fn draw(source: &str, palette: &Palette, font_family: &str) -> Result<String, String> {
    let l = layout(source)?;
    let colour = |i: usize| COLOURS[i % COLOURS.len()];
    let mut svg = String::new();
    let _ = write!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\"><rect width=\"{w}\" height=\"{h}\" fill=\"{bg}\"/>",
        w = l.width,
        h = l.height,
        bg = escape(&palette.background)
    );
    svg.push_str("<g fill-opacity=\"0.45\">");
    for k in &l.links {
        let (s, t) = (&l.nodes[k.source], &l.nodes[k.target]);
        let (x0, x1) = (s.x + l.node_width, t.x);
        let xm = (x0 + x1) / 2.0;
        let (a, b, w) = (k.source_y, k.target_y, k.width);
        let _ = write!(
            svg,
            "<path d=\"M{x0:.2},{a:.2} C{xm:.2},{a:.2} {xm:.2},{b:.2} {x1:.2},{b:.2} L{x1:.2},{b2:.2} C{xm:.2},{b2:.2} {xm:.2},{a2:.2} {x0:.2},{a2:.2} Z\" fill=\"{c}\"/>",
            b2 = b + w,
            a2 = a + w,
            c = colour(k.source)
        );
    }
    svg.push_str("</g><g>");
    for (i, n) in l.nodes.iter().enumerate() {
        let _ = write!(
            svg,
            "<rect x=\"{:.2}\" y=\"{:.2}\" width=\"{}\" height=\"{:.2}\" rx=\"2\" fill=\"{}\"/>",
            n.x,
            n.y0,
            l.node_width,
            (n.y1 - n.y0).max(1.0),
            colour(i)
        );
    }
    let last = l.nodes.iter().map(|n| n.column).max().unwrap_or(0);
    let _ = write!(svg, "</g><g font-family=\"{}\" font-size=\"{FONT_SIZE}\" fill=\"{}\">", escape(font_family), escape(&palette.text));
    for n in &l.nodes {
        let y = (n.y0 + n.y1) / 2.0 + FONT_SIZE * 0.35;
        let (x, anchor) = if n.column == last && last > 0 { (n.x - LABEL_GAP, "end") } else { (n.x + l.node_width + LABEL_GAP, "start") };
        let _ = write!(svg, "<text x=\"{x:.2}\" y=\"{y:.2}\" text-anchor=\"{anchor}\">{}</text>", escape(&n.name));
    }
    svg.push_str("</g></svg>");
    Ok(svg)
}
