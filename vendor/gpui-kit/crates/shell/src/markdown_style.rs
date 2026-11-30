//! HERDR: a TextView's own colors (`markdown_style({...})`), laid over the theme's.
//!
//! A TextView takes its colors from the app theme. A mod that shows long text (a translation,
//! a document) can give it a look of its own: each role it names replaces the theme's, and the
//! rest stay as the theme draws them.

use gpui::{HighlightStyle, Hsla, StyleRefinement, Styled as _};
use gpui_base::TextViewStyle;
use serde::Deserialize;

/// The roles a script can color, each a `#rgb`, `#rrggbb` or `#rrggbbaa` literal.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MarkdownStyle {
    /// Body text.
    foreground: Option<String>,
    /// Quotes, level-6 headings and code-block language labels.
    muted: Option<String>,
    link: Option<String>,
    selection: Option<String>,
    /// Rules, quote bars, table and code-block borders.
    border: Option<String>,
    /// Behind inline code, and behind code blocks unless `code_block_background` says otherwise.
    code_background: Option<String>,
    /// Inline code's text.
    inline_code: Option<String>,
    code_block_background: Option<String>,
    code_block_foreground: Option<String>,
    /// Every heading, unless its level has its own (`heading_1` … `heading_6`).
    heading: Option<String>,
    heading_1: Option<String>,
    heading_2: Option<String>,
    heading_3: Option<String>,
    heading_4: Option<String>,
    heading_5: Option<String>,
    heading_6: Option<String>,
    table_head_background: Option<String>,
}

/// A parsed style: every color checked once, when the script sets it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MarkdownColors {
    foreground: Option<Hsla>,
    muted: Option<Hsla>,
    link: Option<Hsla>,
    selection: Option<Hsla>,
    border: Option<Hsla>,
    code_background: Option<Hsla>,
    inline_code: Option<Hsla>,
    code_block_background: Option<Hsla>,
    code_block_foreground: Option<Hsla>,
    headings: [Option<Hsla>; 6],
    table_head_background: Option<Hsla>,
}

impl MarkdownColors {
    /// Reads the JSON the prelude sends. A wrong key or color is an error, not a silent theme color.
    pub fn parse(json: &str) -> Result<Self, String> {
        let style: MarkdownStyle =
            serde_json::from_str(json).map_err(|error| format!("markdown_style: {error}"))?;
        let color = |name: &str, value: &Option<String>| -> Result<Option<Hsla>, String> {
            value
                .as_deref()
                .map(|text| {
                    text.strip_prefix('#')
                        .and_then(crate::value::parse_hex)
                        .ok_or_else(|| {
                            format!("markdown_style: {name} `{text}` is not a #rgb, #rrggbb or #rrggbbaa color")
                        })
                })
                .transpose()
        };
        let heading = color("heading", &style.heading)?;
        let levels = [
            ("heading_1", &style.heading_1),
            ("heading_2", &style.heading_2),
            ("heading_3", &style.heading_3),
            ("heading_4", &style.heading_4),
            ("heading_5", &style.heading_5),
            ("heading_6", &style.heading_6),
        ];
        let mut headings = [None; 6];
        for (slot, (name, value)) in headings.iter_mut().zip(levels) {
            *slot = color(name, value)?.or(heading);
        }
        Ok(Self {
            foreground: color("foreground", &style.foreground)?,
            muted: color("muted", &style.muted)?,
            link: color("link", &style.link)?,
            selection: color("selection", &style.selection)?,
            border: color("border", &style.border)?,
            code_background: color("code_background", &style.code_background)?,
            inline_code: color("inline_code", &style.inline_code)?,
            code_block_background: color("code_block_background", &style.code_block_background)?,
            code_block_foreground: color("code_block_foreground", &style.code_block_foreground)?,
            headings,
            table_head_background: color("table_head_background", &style.table_head_background)?,
        })
    }

    /// The theme's style with each named role replaced.
    pub fn apply(&self, mut style: TextViewStyle) -> TextViewStyle {
        if let Some(c) = self.foreground { style = style.with_foreground(c); }
        if let Some(c) = self.muted { style = style.with_muted_foreground(c); }
        if let Some(c) = self.link { style = style.with_link(c); }
        if let Some(c) = self.selection { style = style.with_selection(c); }
        if let Some(c) = self.border { style = style.with_border(c); }
        if let Some(c) = self.code_background { style = style.with_code_background(c); }
        if self.inline_code.is_some() || self.code_background.is_some() {
            let background = self.code_background.unwrap_or(style.code_background());
            style = style.with_inline_code(HighlightStyle {
                color: self.inline_code,
                background_color: Some(background),
                ..Default::default()
            });
        }
        if self.code_block_background.is_some() || self.code_block_foreground.is_some() {
            let mut block = style.code_block().clone();
            if let Some(c) = self.code_block_background { block = block.bg(c); }
            if let Some(c) = self.code_block_foreground { block = block.text_color(c); }
            style = style.with_code_block(block);
        }
        if self.headings.iter().any(Option::is_some) {
            let headings = self.headings;
            let theme_heading = style.clone();
            style = style.with_heading(move |level| {
                let mut refinement = theme_heading.heading(level);
                if let Some(c) = headings[usize::from(level.clamp(1, 6) - 1)] {
                    refinement = refinement.text_color(c);
                }
                refinement
            });
        }
        if let Some(c) = self.table_head_background {
            let head: StyleRefinement = style.table_head().clone().bg(c);
            style = style.with_table_head(head);
        }
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_roles_replace_the_theme_and_the_rest_stay() {
        let colors = MarkdownColors::parse(r##"{"link":"#ff0000","heading":"#00ff00","heading_1":"#0000ff"}"##)
            .expect("valid style");
        let base = TextViewStyle::default();
        let style = colors.apply(base.clone());
        assert_eq!(style.link(), gpui::rgb(0xff0000).into());
        assert_eq!(style.foreground(), base.foreground());
        assert_eq!(style.heading(1).text.color, Some(gpui::rgb(0x0000ff).into()));
        assert_eq!(style.heading(2).text.color, Some(gpui::rgb(0x00ff00).into()));
    }

    #[test]
    fn a_wrong_key_or_color_is_an_error() {
        assert!(MarkdownColors::parse(r##"{"linky":"#fff"}"##).is_err());
        assert!(MarkdownColors::parse(r##"{"link":"red"}"##).is_err());
    }
}
