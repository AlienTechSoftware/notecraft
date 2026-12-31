//! A Sankey diagram (`sankey-beta`) is laid out as columns of node bars joined by bands whose
//! width is the flow: each band leaves its source and reaches its target at its own place on the
//! bar, so no two bands on one side of a node overlap, and the bars of a column never overlap.
use notecraft_diagram::sankey::{Layout, layout};
use notecraft_diagram::{Palette, draw};

const HOME: &str = "sankey-beta
Solar panels,Electricity,42
Wind,Electricity,35
Gas,Electricity,28
Gas,Heating,40
Electricity,Lights and devices,48
Electricity,Kitchen,38
Electricity,Lost on the way,19
Heating,Rooms,30
Heating,Lost on the way,10
";

fn node(l: &Layout, name: &str) -> usize {
    l.nodes.iter().position(|n| n.name == name).unwrap_or_else(|| panic!("no node {name}"))
}

const EPS: f32 = 0.01;

#[test]
fn nodes_go_in_columns_by_how_far_they_are_from_a_source_and_ends_go_last() {
    let l = layout(HOME).unwrap();
    for name in ["Solar panels", "Wind", "Gas"] {
        assert_eq!(l.nodes[node(&l, name)].column, 0, "{name}");
    }
    for name in ["Electricity", "Heating"] {
        assert_eq!(l.nodes[node(&l, name)].column, 1, "{name}");
    }
    for name in ["Lights and devices", "Kitchen", "Lost on the way", "Rooms"] {
        assert_eq!(l.nodes[node(&l, name)].column, 2, "{name}");
    }
    // An end node joins the last column even when it is nearer the start.
    let l = layout("sankey-beta\nA,B,5\nB,C,3\nA,D,2\n").unwrap();
    assert_eq!(l.nodes[node(&l, "D")].column, 2);
    // Columns run left to right, evenly spaced, inside the drawing.
    let xs: Vec<f32> = (0..3).map(|c| l.nodes.iter().find(|n| n.column == c).unwrap().x).collect();
    assert!(xs[0] < xs[1] && xs[1] < xs[2]);
    assert!(xs[0] >= 0.0 && xs[2] + l.node_width <= l.width + EPS);
}

#[test]
fn a_bar_is_as_tall_as_the_larger_of_what_comes_in_and_what_goes_out() {
    let l = layout(HOME).unwrap();
    let ky = (l.nodes[node(&l, "Wind")].y1 - l.nodes[node(&l, "Wind")].y0) / 35.0;
    assert!(ky > 0.0);
    for (name, value) in [("Electricity", 105.0), ("Gas", 68.0), ("Heating", 40.0), ("Lost on the way", 29.0)] {
        let n = &l.nodes[node(&l, name)];
        assert!(((n.y1 - n.y0) - value * ky).abs() < 0.05, "{name}: {} vs {}", n.y1 - n.y0, value * ky);
    }
    for link in &l.links {
        assert!((link.width - link.value as f32 * ky).abs() < 0.05);
    }
}

#[test]
fn bands_stack_on_each_side_of_a_bar_without_overlapping_and_stay_on_it() {
    let l = layout(HOME).unwrap();
    for (i, n) in l.nodes.iter().enumerate() {
        for side in [true, false] {
            let mut spans: Vec<(f32, f32)> = l
                .links
                .iter()
                .filter(|k| if side { k.source == i } else { k.target == i })
                .map(|k| {
                    let top = if side { k.source_y } else { k.target_y };
                    (top, top + k.width)
                })
                .collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            for s in &spans {
                assert!(s.0 >= n.y0 - EPS && s.1 <= n.y1 + EPS, "{}: band {s:?} outside {}..{}", n.name, n.y0, n.y1);
            }
            for w in spans.windows(2) {
                assert!(w[1].0 >= w[0].1 - EPS, "{}: bands overlap {:?}", n.name, w);
            }
            // Bands start at the top of the bar and follow one another with no gap.
            if let Some(first) = spans.first() {
                assert!((first.0 - n.y0).abs() < EPS, "{}", n.name);
                for w in spans.windows(2) {
                    assert!((w[1].0 - w[0].1).abs() < EPS, "{}: gap {:?}", n.name, w);
                }
            }
        }
    }
}

#[test]
fn bars_in_a_column_never_overlap_and_stay_inside_the_drawing() {
    for source in [HOME, "sankey-beta\nA,X,1\nB,X,1\nC,X,1\nD,X,1\nE,X,1\nF,X,1\nG,X,1\nH,X,1\nX,Y,8\n"] {
        let l = layout(source).unwrap();
        let columns = l.nodes.iter().map(|n| n.column).max().unwrap() + 1;
        for c in 0..columns {
            let mut bars: Vec<(f32, f32)> = l.nodes.iter().filter(|n| n.column == c).map(|n| (n.y0, n.y1)).collect();
            bars.sort_by(|a, b| a.0.total_cmp(&b.0));
            for b in &bars {
                assert!(b.0 >= -EPS && b.1 <= l.height + EPS, "{b:?} outside 0..{}", l.height);
                assert!(b.1 > b.0);
            }
            for w in bars.windows(2) {
                assert!(w[1].0 >= w[0].1 + 1.0, "bars touch or overlap: {w:?}");
            }
        }
    }
}

#[test]
fn bands_cross_less_when_bars_line_up_with_what_feeds_them() {
    // Two separate flows: the bars of each should sit level with each other, not cross over.
    let l = layout("sankey-beta\nA,B,10\nC,D,10\n").unwrap();
    let (a, b, c, d) = (&l.nodes[node(&l, "A")], &l.nodes[node(&l, "B")], &l.nodes[node(&l, "C")], &l.nodes[node(&l, "D")]);
    assert_eq!(a.y0 < c.y0, b.y0 < d.y0, "the bands of A-B and C-D cross");
}

#[test]
fn quoted_names_may_hold_commas_and_quotes_and_comments_and_blank_lines_are_skipped() {
    let l = layout("sankey-beta\n%% energy\n\n\"Pumped, stored\",\"Say \"\"hi\"\"\",3.5\n").unwrap();
    assert_eq!(l.nodes[0].name, "Pumped, stored");
    assert_eq!(l.nodes[1].name, "Say \"hi\"");
    assert!((l.links[0].value - 3.5).abs() < 1e-9);
    // The same pair twice is one band with both amounts.
    let l = layout("sankey-beta\nA,B,2\nA,B,3\n").unwrap();
    assert_eq!(l.links.len(), 1);
    assert!((l.links[0].value - 5.0).abs() < 1e-9);
}

#[test]
fn what_cannot_be_a_sankey_says_why() {
    for (source, says) in [
        ("sankey-beta\nA,B\n", "line 2"),
        ("sankey-beta\nA,B,lots\n", "line 2"),
        ("sankey-beta\nA,B,-1\n", "line 2"),
        ("sankey-beta\nA,A,1\n", "itself"),
        ("sankey-beta\nA,B,1\nB,A,1\n", "loop"),
        ("sankey-beta\n", "no flows"),
    ] {
        let e = layout(source).err().unwrap_or_else(|| panic!("{source:?} was laid out"));
        assert!(e.to_lowercase().contains(says), "{source:?}: {e}");
        assert!(draw(source, &Palette::default()).is_err());
    }
}

#[test]
fn the_drawing_is_curved_bands_and_bars_in_the_pages_colours() {
    let dark = Palette { background: "#101418".into(), text: "#E8E6F0".into(), ..Palette::default() };
    let svg = draw(HOME, &dark).unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(!svg.contains("mix-blend-mode"), "a blend darkens the bands on a dark page");
    assert!(svg.contains("#E8E6F0"), "labels use the page's text colour");
    assert!(svg.contains("#101418"), "the background is the page's");
    for name in ["Solar panels", "Electricity", "Lights and devices", "Lost on the way"] {
        assert_eq!(svg.matches(&format!(">{name}<")).count(), 1, "{name} is labelled once");
    }
    // Nine flows (two from the same pair would be merged): nine filled, curved, closed bands.
    let bands: Vec<&str> = svg.split("<path ").skip(1).map(|b| b.split("/>").next().unwrap_or("")).collect();
    assert_eq!(bands.len(), 9);
    for b in bands {
        assert_eq!(b.matches(" C").count(), 2, "{b}");
        assert!(b.contains('Z'), "{b}");
    }
    assert_eq!(svg.matches("<rect ").count(), 1 + 9, "the background and one bar per node");
}

#[test]
fn names_are_written_safely_into_the_drawing() {
    let svg = draw("sankey-beta\n<b>&,x,1\n", &Palette::default()).unwrap();
    assert!(svg.contains("&lt;b&gt;&amp;"));
    assert!(!svg.contains("<b>"));
}

#[test]
fn other_diagrams_still_go_to_the_mermaid_renderer() {
    assert!(draw("pie title P\n  \"a\" : 1\n  \"b\" : 2", &Palette::default()).is_ok());
}
