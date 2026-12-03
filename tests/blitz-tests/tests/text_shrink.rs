//! `--text-shrink`: text too wide for its box is laid out smaller, down to a minimum size, and
//! only then left to overflow (or cut with a "…" by the `ellipsis` keyword).

use anyrender::render_to_buffer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig, node::TextLayout};
use blitz_html::{HtmlDocument, HtmlProvider};
use blitz_paint::paint_scene;
use blitz_traits::shell::{ColorScheme, Viewport};
use std::sync::Arc;

const LONG: &str = "The quick brown fox jumps over the lazy dog";
const FONT: &str = "font:16px monospace";
/// How far a line may run past its box and still fit (layout units, here CSS px).
const SLACK: f32 = 0.5;

/// A 100px wide `nowrap` box holding `text`, with `style` added.
fn nowrap_box(style: &str, text: &str) -> String {
    format!(
        "<body style='margin:0'><div id='test' style='width:100px; white-space:nowrap; \
         {FONT}; {style}'>{text}</div></body>"
    )
}

fn doc(html: &str) -> HtmlDocument {
    let mut doc = HtmlDocument::from_html(
        html,
        DocumentConfig {
            viewport: Some(Viewport::new(200, 60, 1.0, ColorScheme::Light)),
            html_parser_provider: Some(Arc::new(HtmlProvider) as _),
            ..Default::default()
        },
    );
    doc.resolve(0.0);
    doc
}

fn render(html: &str) -> Vec<u8> {
    render_doc(&mut doc(html))
}

fn render_doc(doc: &mut HtmlDocument) -> Vec<u8> {
    render_to_buffer::<VelloCpuImageRenderer, _>(
        |scene| paint_scene(scene, doc.as_mut(), 1.0, 200, 60, 0, 0),
        200,
        60,
    )
}

fn id(doc: &BaseDocument, selector: &str) -> blitz_dom::NodeId {
    doc.query_selector(selector).unwrap().unwrap()
}

fn inline<'a>(doc: &'a BaseDocument, selector: &str) -> &'a TextLayout {
    doc.get_node(id(doc, selector))
        .unwrap()
        .element_data()
        .unwrap()
        .inline_layout_data
        .as_ref()
        .unwrap()
}

fn font_scale(doc: &BaseDocument, selector: &str) -> Option<f32> {
    inline(doc, selector).font_scale
}

fn size(doc: &BaseDocument, selector: &str) -> taffy::Size<f32> {
    doc.get_node(id(doc, selector)).unwrap().final_layout().size
}

/// Whether the RGBA `buffer` (200px wide, transparent where nothing is painted) has any ink at
/// or right of column `x`.
fn has_ink_from(buffer: &[u8], x: usize) -> bool {
    let rows = buffer.len() / (200 * 4);
    (0..rows).any(|y| (x..200).any(|x| buffer[(y * 200 + x) * 4 + 3] != 0))
}

#[test]
fn an_overflowing_line_shrinks_to_fit() {
    let doc = doc(&nowrap_box("--text-shrink:2px", LONG));
    let text = inline(&doc, "#test");
    let scale = text.font_scale.unwrap();
    assert!(scale < 1.0 && scale > 0.125, "{scale}");
    assert!(
        text.layout.width() <= 100.0 + SLACK,
        "{}",
        text.layout.width()
    );
    assert!(text.layout.width() > 90.0, "{}", text.layout.width());
    assert!(text.overflow.is_none());
    // The box keeps its width and gets shorter with its line.
    assert_eq!(size(&doc, "#test").width, 100.0);
    let natural = self::doc(&nowrap_box("", LONG));
    assert!(size(&doc, "#test").height < size(&natural, "#test").height);
}

#[test]
fn text_fills_the_box_whatever_the_font() {
    // Text width is not proportional to font size where an `opsz` axis follows it (system-ui
    // is a variable font with one on macOS), and hinting rounds. The fit corrects for both.
    for family in ["monospace", "serif", "sans-serif", "system-ui"] {
        for px in [13, 24, 40] {
            let doc = doc(&format!(
                "<div id='test' style='width:100px; white-space:nowrap; font:{px}px {family}; \
                 --text-shrink:2px'>{LONG}</div>"
            ));
            let width = inline(&doc, "#test").layout.width();
            assert!(
                width <= 100.0 + SLACK && width > 98.0,
                "{px}px {family}: {width}"
            );
        }
    }
}

#[test]
fn the_paint_stays_inside_the_box() {
    // `--text-shrink` lays out smaller text, rather than scaling the painted line down.
    assert!(has_ink_from(&render(&nowrap_box("", LONG)), 101));
    assert!(!has_ink_from(
        &render(&nowrap_box("--text-shrink:2px", LONG)),
        101
    ));
}

#[test]
fn text_that_fits_is_untouched() {
    let html = nowrap_box("--text-shrink:2px ellipsis", "Fits");
    assert_eq!(font_scale(&doc(&html), "#test"), None);
    assert_eq!(render(&html), render(&nowrap_box("", "Fits")));
}

#[test]
fn none_invalid_and_unset_leave_text_alone() {
    let unset = render(&nowrap_box("", LONG));
    for value in [
        "none",
        "ellipsis",
        "12",
        "12em",
        "-4px",
        "4px clip",
        "4px ellipsis x",
    ] {
        let html = nowrap_box(&format!("--text-shrink:{value}"), LONG);
        assert_eq!(font_scale(&doc(&html), "#test"), None, "{value}");
        assert_eq!(render(&html), unset, "{value}");
    }
}

#[test]
fn the_minimum_holds() {
    for value in ["12px", "75%"] {
        let doc = doc(&nowrap_box(&format!("--text-shrink:{value}"), LONG));
        assert_eq!(font_scale(&doc, "#test"), Some(0.75), "{value}");
        // At the minimum, what still overflows is left to `text-overflow`, which is `clip`.
        let text = inline(&doc, "#test");
        assert!(text.layout.width() > 100.0);
        assert!(text.overflow.is_none());
    }
}

#[test]
fn a_minimum_above_the_font_size_does_not_shrink() {
    let doc = doc(&nowrap_box("--text-shrink:20px", LONG));
    assert_eq!(font_scale(&doc, "#test"), None);
}

#[test]
fn the_ellipsis_keyword_cuts_text_at_the_minimum() {
    let html = nowrap_box("--text-shrink:12px ellipsis", LONG);
    let doc = doc(&html);
    let text = inline(&doc, "#test");
    let overflow = text.overflow.as_deref().unwrap();
    assert_eq!(overflow.lines.len(), 1);
    // The marker is shaped at the size the text was shrunk to.
    assert_eq!(overflow.marker.runs[0].font_size, 12.0);

    // `overflow: visible`, yet nothing is painted past the box: the line is cut before the
    // marker, which ends at the box's edge.
    let without_keyword = render(&nowrap_box("--text-shrink:12px", LONG));
    let with_keyword = render(&html);
    assert!(has_ink_from(&without_keyword, 101));
    assert!(!has_ink_from(&with_keyword, 101));
    assert!(has_ink_from(&with_keyword, 90));
}

#[test]
fn text_overflow_cuts_text_at_the_minimum() {
    let doc = doc(&nowrap_box(
        "--text-shrink:12px; overflow:hidden; text-overflow:ellipsis",
        LONG,
    ));
    let overflow = inline(&doc, "#test").overflow.as_deref().unwrap();
    assert_eq!(overflow.marker.runs[0].font_size, 12.0);
}

#[test]
fn the_ellipsis_keyword_leaves_a_string_marker_alone() {
    let doc = doc(&nowrap_box(
        "--text-shrink:12px ellipsis; overflow:hidden; text-overflow:\"[...]\"",
        LONG,
    ));
    let marker = &inline(&doc, "#test").overflow.as_deref().unwrap().marker;
    let glyphs: usize = marker.runs.iter().map(|run| run.glyphs.len()).sum();
    assert_eq!(glyphs, 5);
}

#[test]
fn the_property_inherits_and_none_opts_out() {
    let doc = doc(&format!(
        "<body style='margin:0; --text-shrink:2px'>\
         <div id='a' style='width:100px; white-space:nowrap; {FONT}'>{LONG}</div>\
         <div style='--text-shrink:none'>\
         <div id='b' style='width:100px; white-space:nowrap; {FONT}'>{LONG}</div>\
         </div></body>"
    ));
    assert!(font_scale(&doc, "#a").is_some());
    assert_eq!(font_scale(&doc, "#b"), None);
}

#[test]
fn an_unbreakable_word_shrinks_its_paragraph() {
    let doc = doc(&format!(
        "<div id='test' style='width:100px; {FONT}; --text-shrink:2px'>\
         A pneumonoultramicroscopic word</div>"
    ));
    let text = inline(&doc, "#test");
    assert!(text.font_scale.is_some());
    assert!(text.layout.width() <= 100.0 + SLACK);
    assert!(text.layout.len() > 1);
}

#[test]
fn a_paragraph_that_wraps_is_not_shrunk() {
    let html = format!("<div id='test' style='width:100px; {FONT}'>{LONG}</div>");
    let shrinking = html.replace("'>", "; --text-shrink:2px'>");
    let doc = doc(&shrinking);
    assert_eq!(font_scale(&doc, "#test"), None);
    assert!(inline(&doc, "#test").layout.len() > 1);
    assert_eq!(render(&shrinking), render(&html));
}

#[test]
fn each_line_of_a_pre_block_fits_at_one_size() {
    let doc = doc(&format!(
        "<pre id='test' style='width:100px; margin:0; {FONT}; --text-shrink:2px'>\
         short\n{LONG}</pre>"
    ));
    let text = inline(&doc, "#test");
    assert!(text.font_scale.is_some());
    assert!(text.layout.width() <= 100.0 + SLACK);
}

#[test]
fn a_row_flex_item_shrinks_with_its_container() {
    let html = |shrink: &str| {
        format!(
            "<div style='display:flex; width:100px; {shrink}'>\
             <div id='test' style='white-space:nowrap; {FONT}'>{LONG}</div></div>"
        )
    };
    // Its automatic minimum width is its text at the minimum size, so it fits the container.
    let doc = doc(&html("--text-shrink:2px"));
    assert!(font_scale(&doc, "#test").is_some());
    assert!(size(&doc, "#test").width <= 100.0);
    let natural = self::doc(&html(""));
    assert!(size(&natural, "#test").width > 100.0);
}

#[test]
fn a_centred_column_flex_item_shrinks_with_its_container() {
    // The shape of a dashboard cell: a centred column, its value a `nowrap` line too wide for it.
    let html = |shrink: &str| {
        format!(
            "<div style='display:flex; flex-direction:column; align-items:center; \
             justify-content:space-evenly; width:120px; height:120px; {shrink}'>\
             <div id='label' style='white-space:nowrap; font:12px monospace'>Label</div>\
             <div id='test' style='white-space:nowrap; font:40px monospace'>unavailable</div>\
             </div>"
        )
    };
    let doc = doc(&html("--text-shrink:10px"));
    assert!(font_scale(&doc, "#test").is_some());
    assert!(size(&doc, "#test").width <= 120.0);
    assert!(inline(&doc, "#test").layout.width() <= 120.0 + SLACK);
    assert_eq!(font_scale(&doc, "#label"), None);
    let natural = self::doc(&html(""));
    assert!(size(&natural, "#test").width > 120.0);
}

/// A dashboard cell (as in `a_centred_column_flex_item_shrinks_with_its_container`) whose value
/// is still too wide at the minimum size.
fn cell_at_the_minimum(shrink: &str) -> String {
    format!(
        "<div style='display:flex; flex-direction:column; align-items:center; \
         width:120px; height:120px; --text-shrink:{shrink}'>\
         <div id='test' style='white-space:nowrap; font:40px monospace'>\
         Left open since yesterday evening</div></div>"
    )
}

#[test]
fn at_the_minimum_a_box_is_as_wide_as_its_text() {
    // Its min-content width is its text at the minimum size: the centred item overflows the
    // cell, and its text fits it.
    let doc = doc(&cell_at_the_minimum("10px"));
    assert_eq!(font_scale(&doc, "#test"), Some(0.25));
    let text = inline(&doc, "#test");
    assert!(size(&doc, "#test").width > 120.0);
    assert!(text.layout.width() <= size(&doc, "#test").width + SLACK);
    assert!(text.overflow.is_none());
}

#[test]
fn at_the_minimum_the_ellipsis_keyword_cuts_text_at_the_container() {
    // Text that may be cut has no min-content width: the item keeps to the cell, and its text is
    // cut there.
    let doc = doc(&cell_at_the_minimum("10px ellipsis"));
    assert_eq!(font_scale(&doc, "#test"), Some(0.25));
    assert_eq!(size(&doc, "#test").width, 120.0);
    assert_eq!(
        inline(&doc, "#test")
            .overflow
            .as_deref()
            .unwrap()
            .lines
            .len(),
        1
    );
}

#[test]
fn a_row_flex_item_cut_at_the_minimum_leaves_room_for_its_siblings() {
    // A departure board row: line number, destination, minutes.
    let doc = doc(
        "<div style='display:flex; gap:8px; width:200px; font:16px monospace; \
         --text-shrink:10px ellipsis'>\
         <span style='min-width:34px'>12</span>\
         <span id='test' style='flex:1; white-space:nowrap'>\
         Amsterdam Centraal via Utrecht and Amersfoort</span>\
         <span id='min' style='white-space:nowrap'>4 min</span></div>",
    );
    assert_eq!(font_scale(&doc, "#test"), Some(0.625));
    assert!(inline(&doc, "#test").overflow.is_some());
    assert_eq!(font_scale(&doc, "#min"), None);
    let min = doc.get_node(id(&doc, "#min")).unwrap();
    let right = min.final_layout().location.x + min.final_layout().size.width;
    assert!(right <= 200.0, "{right}");
}

#[test]
fn a_max_content_box_keeps_its_natural_size() {
    let doc = doc(&format!(
        "<div style='width:100px; --text-shrink:2px'>\
         <div id='test' style='width:max-content; white-space:nowrap; {FONT}'>{LONG}</div></div>"
    ));
    assert_eq!(font_scale(&doc, "#test"), None);
    assert!(size(&doc, "#test").width > 100.0);
}

#[test]
fn inline_blocks_keep_their_size() {
    let doc = doc(&nowrap_box(
        "--text-shrink:2px",
        &format!(
            "{LONG}<span id='box' style='display:inline-block; width:30px; height:10px'></span>"
        ),
    ));
    let text = inline(&doc, "#test");
    assert!(text.font_scale.is_some());
    assert_eq!(text.layout.len(), 1);
    assert!(text.layout.width() <= 100.0 + SLACK);
    assert_eq!(size(&doc, "#box").width, 30.0);
}

#[test]
fn a_flex_item_with_an_inline_block_shrinks() {
    // The item is measured at its min- and max-content sizes before it is laid out, while its
    // text is shrunk: measuring must leave the shrunk layout and its lines alone.
    let html = format!(
        "<div style='display:flex; width:100px; --text-shrink:2px'>\
         <div id='test' style='white-space:nowrap; {FONT}'>{LONG}\
         <span id='box' style='display:inline-block; width:30px; height:10px'></span></div>\
         </div>"
    );
    let mut doc = doc(&html);
    let check = |doc: &HtmlDocument| {
        let text = inline(doc, "#test");
        assert!(text.font_scale.is_some());
        assert_eq!(text.layout.len(), 1);
        assert!(text.layout.width() <= 100.0 + SLACK);
        assert!(size(doc, "#test").width <= 100.0);
        assert_eq!(size(doc, "#box").width, 30.0);
    };
    check(&doc);
    let first = render_doc(&mut doc);
    // Lay the container out again, from cached sizes where they apply.
    let test = id(&doc, "#test");
    doc.set_style_property(test, "padding-bottom", "1px");
    doc.resolve(0.0);
    doc.set_style_property(test, "padding-bottom", "0px");
    doc.resolve(0.0);
    check(&doc);
    assert_eq!(render_doc(&mut doc), first);
}

#[test]
fn widening_the_box_restores_the_natural_size() {
    let mut doc = doc(&nowrap_box("--text-shrink:2px", LONG));
    assert!(font_scale(&doc, "#test").is_some());
    let test = id(&doc, "#test");

    doc.set_style_property(test, "width", "1000px");
    doc.resolve(0.0);
    assert_eq!(font_scale(&doc, "#test"), None);

    doc.set_style_property(test, "width", "100px");
    doc.resolve(0.0);
    assert!(font_scale(&doc, "#test").is_some());
    assert!(inline(&doc, "#test").layout.width() <= 100.0 + SLACK);
}

#[test]
fn removing_the_property_restores_the_natural_size_at_the_next_layout() {
    let mut doc = doc(&nowrap_box("--text-shrink:2px", LONG));
    let test = id(&doc, "#test");
    doc.set_style_property(test, "--text-shrink", "none");
    doc.set_style_property(test, "width", "101px");
    doc.resolve(0.0);
    assert_eq!(font_scale(&doc, "#test"), None);
    assert!(inline(&doc, "#test").layout.width() > 101.0);
}

#[test]
fn changing_the_text_fits_it_again() {
    let mut doc = doc(&nowrap_box("--text-shrink:2px", LONG));
    let long_scale = font_scale(&doc, "#test").unwrap();
    let text_node = doc.get_node(id(&doc, "#test")).unwrap().children[0];

    doc.mutate().set_node_text(text_node, "Fits");
    doc.resolve(0.0);
    assert_eq!(font_scale(&doc, "#test"), None);

    doc.mutate()
        .set_node_text(text_node, &format!("{LONG}, twice"));
    doc.resolve(0.0);
    let longer_scale = font_scale(&doc, "#test").unwrap();
    assert!(longer_scale < long_scale);
    assert!(inline(&doc, "#test").layout.width() <= 100.0 + SLACK);
}

#[test]
fn laying_out_again_gives_the_same_paint() {
    let html = nowrap_box("--text-shrink:2px ellipsis", LONG);
    let mut doc = doc(&html);
    let first = render_doc(&mut doc);
    // A relayout at the same width, here forced by an unrelated change.
    let test = id(&doc, "#test");
    doc.set_style_property(test, "padding-bottom", "1px");
    doc.resolve(0.0);
    doc.set_style_property(test, "padding-bottom", "0px");
    doc.resolve(0.0);
    assert_eq!(render_doc(&mut doc), first);
}

#[test]
fn right_to_left_text_fits() {
    let doc = doc(&nowrap_box(
        "--text-shrink:2px ellipsis; direction:rtl",
        "\u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5e9}\u{5dc}\u{5d5}\u{5dd} \
         \u{5e2}\u{5d5}\u{5dc}\u{5dd} \u{5e9}\u{5dc}\u{5d5}\u{5dd} \u{5e2}\u{5d5}\u{5dc}\u{5dd}",
    ));
    let text = inline(&doc, "#test");
    assert!(text.layout.is_rtl());
    assert!(text.font_scale.is_some());
    assert!(text.layout.width() <= 100.0 + SLACK);
    assert!(text.overflow.is_none());
}

#[test]
fn shrunk_text_is_laid_out_as_if_authored_at_that_size() {
    // At the 12px minimum, 16px text is scaled by 0.75: so are its spacing, an absolute line
    // height and a `vertical-align` length.
    let text =
        "The quick brown <span style='vertical-align:8px'>fox</span> jumps over the lazy dog";
    let shrunk = nowrap_box(
        "--text-shrink:12px; letter-spacing:4px; word-spacing:8px; line-height:32px",
        text,
    );
    let authored = nowrap_box(
        "font-size:12px; letter-spacing:3px; word-spacing:6px; line-height:24px",
        &text.replace("8px", "6px"),
    );
    assert_eq!(font_scale(&doc(&shrunk), "#test"), Some(0.75));
    assert_eq!(render(&shrunk), render(&authored));
}

#[test]
fn line_height_shrinks_with_the_text() {
    for line_height in ["2", "32px"] {
        let doc = doc(&nowrap_box(
            &format!("--text-shrink:12px; line-height:{line_height}"),
            LONG,
        ));
        assert_eq!(font_scale(&doc, "#test"), Some(0.75));
        assert_eq!(size(&doc, "#test").height, 24.0, "{line_height}");
    }
}
