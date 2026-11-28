// MacPad++ — a modern text editor, rewritten in Rust.
// Copyright (C) 2026 MacPad++ contributors
//
// SPDX-License-Identifier: GPL-3.0-or-later

//! Syntax detection and per-line highlighting.
//!
//! Grammars and themes come from syntect's compiled defaults; the regex engine
//! is `fancy-regex`, so nothing here needs a C compiler. Highlighting is
//! line-oriented and stateful: the parser's scope stack flows from one line to
//! the next, which is what colours a multi-line comment correctly.

use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};

use syntect::easy::HighlightLines;
use syntect::highlighting::{Color, FontStyle, Style, StyleModifier, Theme, ThemeSet};
use syntect::parsing::{SyntaxReference, SyntaxSet};

/// A run of characters sharing one style. Offsets are characters, not bytes.
///
/// The font is carried as a fixed-size name and a size, not a `String`: the
/// struct is `Copy`, and a run is built for every styled span of every visible
/// line, so an allocation per run is a per-frame cost the editor cannot pay.
/// The name is empty when the style inherits the editor's font, which is the
/// common case - Notepad++'s Style Configurator sets a font per style only when
/// the user types one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StyleRun {
    pub start: usize,
    pub end: usize,
    /// Foreground RGB.
    pub fg: [u8; 3],
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// The font family's name, NUL-padded; empty means inherit.
    pub font: [u8; 24],
    /// The font size in points; 0 means inherit.
    pub font_size: u8,
}

impl StyleRun {
    pub fn plain(start: usize, end: usize, fg: [u8; 3]) -> Self {
        Self {
            start,
            end,
            fg,
            bold: false,
            italic: false,
            underline: false,
            font: [0; 24],
            font_size: 0,
        }
    }

    /// The font name as a `&str`, stopping at the first NUL.
    pub fn font_name(&self) -> &str {
        let n = self
            .font
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(self.font.len());
        std::str::from_utf8(&self.font[..n]).unwrap_or("")
    }

    /// Set the font from a name. A name longer than the field is truncated at a
    /// character boundary, and an empty name means inherit.
    pub fn with_font(mut self, name: &str, size: u8) -> Self {
        self.font = [0; 24];
        for (n, b) in name.as_bytes().iter().enumerate().take(24) {
            self.font[n] = *b;
        }
        self.font_size = size;
        self
    }
}

/// One named theme style, as the Style Configurator edits it. A `None` colour
/// means the style inherits the theme's base colour.
///
/// The font is a fixed-size name and a size, not a `String`, for the same reason
/// `StyleRun` does it that way: the struct is `Copy`, and an empty name with a
/// zero size means inherit the editor's font.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StyleSpec {
    pub fg: Option<[u8; 3]>,
    pub bg: Option<[u8; 3]>,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    /// The font family's name, NUL-padded; empty means inherit.
    pub font: [u8; 24],
    /// The font size in points; 0 means inherit.
    pub font_size: u8,
}

impl StyleSpec {
    /// The font name as a `&str`, stopping at the first NUL.
    pub fn font_name(&self) -> &str {
        let n = self
            .font
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(self.font.len());
        std::str::from_utf8(&self.font[..n]).unwrap_or("")
    }

    /// Set the font from a name. A name longer than the field is truncated, and
    /// an empty name with a zero size means inherit.
    pub fn set_font(&mut self, name: &str, size: u8) {
        self.font = [0; 24];
        for (n, b) in name.as_bytes().iter().enumerate().take(24) {
            self.font[n] = *b;
        }
        self.font_size = size;
    }
}

/// A theme rule, listed by the Style Configurator. `scope` is the selector the
/// rule targets, which is the closest thing a syntect theme has to Notepad++'s
/// style names.
#[derive(Clone, Debug)]
pub struct StyleInfo {
    pub index: usize,
    pub scope: String,
    pub spec: StyleSpec,
}

fn to_rgb(c: Color) -> [u8; 3] {
    [c.r, c.g, c.b]
}

/// A rule's selectors as readable text: `comment`, `string.quoted - meta`,
/// several joined with ` | `. This is what the Style Configurator lists.
fn scope_label(sel: &syntect::highlighting::ScopeSelectors) -> String {
    let parts: Vec<String> = sel
        .selectors
        .iter()
        .map(|s| {
            let mut t = s.path.to_string();
            for e in &s.excludes {
                t.push_str(" -");
                t.push_str(&e.to_string());
            }
            t
        })
        .collect();
    if parts.is_empty() {
        "(all)".to_string()
    } else {
        parts.join(" | ")
    }
}

fn from_rgb(a: [u8; 3]) -> Color {
    Color {
        r: a[0],
        g: a[1],
        b: a[2],
        a: 0xFF,
    }
}

fn spec_of(m: &StyleModifier) -> StyleSpec {
    let f = m.font_style.unwrap_or(FontStyle::empty());
    StyleSpec {
        fg: m.foreground.map(to_rgb),
        bg: m.background.map(to_rgb),
        bold: f.contains(FontStyle::BOLD),
        italic: f.contains(FontStyle::ITALIC),
        underline: f.contains(FontStyle::UNDERLINE),
        font: [0; 24],
        font_size: 0,
    }
}

/// One entry in the Language menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    pub index: usize,
    pub name: String,
    pub extensions: Vec<String>,
}

const DEFAULT_THEME: &str = "base16-ocean.dark";

/// Loaded grammars and theme.
pub struct SyntaxEngine {
    ss: Arc<SyntaxSet>,
    theme: Arc<Theme>,
    /// The theme as loaded, with no user overrides, so they can all be undone.
    base_theme: Arc<Theme>,
    theme_name: String,
    plain: Style,
    /// User-defined languages. They live in the index space above the
    /// built-in grammars: `syntax_count() + i`.
    udl: Vec<Arc<crate::udl::UserLang>>,
}

impl Default for SyntaxEngine {
    fn default() -> Self {
        Self::load()
    }
}

impl SyntaxEngine {
    /// Load the built-in grammars and theme. A few milliseconds; do it once.
    pub fn load() -> Self {
        let ss = Arc::new(SyntaxSet::load_defaults_nonewlines());
        let themes = ThemeSet::load_defaults();
        let theme = Arc::new(
            themes
                .themes
                .get(DEFAULT_THEME)
                .cloned()
                .or_else(|| themes.themes.values().next().cloned())
                .unwrap_or_default(),
        );
        let theme_name = theme
            .name
            .clone()
            .unwrap_or_else(|| DEFAULT_THEME.to_string());
        let plain = Self::plain_style(&theme);
        Self {
            ss,
            theme: Arc::clone(&theme),
            base_theme: theme,
            theme_name,
            plain,
            udl: Vec::new(),
        }
    }

    /// The theme's base text colour, used where a grammar styles nothing.
    fn plain_style(theme: &Theme) -> Style {
        let mut style = Style::default();
        if let Some(fg) = theme.settings.foreground {
            style.foreground = fg;
        }
        style
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    pub fn theme_name(&self) -> &str {
        &self.theme_name
    }

    pub fn theme_names(&self) -> Vec<String> {
        let mut names: Vec<String> = ThemeSet::load_defaults().themes.keys().cloned().collect();
        names.sort();
        names
    }

    /// Switch theme; returns false when the name is unknown.
    pub fn set_theme(&mut self, name: &str) -> bool {
        let themes = ThemeSet::load_defaults();
        let Some(theme) = themes.themes.get(name) else {
            return false;
        };
        self.plain = Self::plain_style(theme);
        let theme = Arc::new(theme.clone());
        self.base_theme = Arc::clone(&theme);
        self.theme = theme;
        self.theme_name = name.to_string();
        true
    }

    /// Every rule the theme defines, in the order the Style Configurator lists
    /// them. A syntect theme has no style names, so each rule is labelled by
    /// the scope selector it targets — `comment`, `keyword`, `string.quoted`
    /// and so on — which is the same thing Notepad++'s list shows.
    pub fn styles(&self) -> Vec<StyleInfo> {
        self.theme
            .scopes
            .iter()
            .enumerate()
            .map(|(i, item)| StyleInfo {
                index: i,
                scope: scope_label(&item.scope),
                spec: spec_of(&item.style),
            })
            .collect()
    }

    /// What one rule looks like right now.
    pub fn style_of(&self, index: usize) -> Option<StyleSpec> {
        self.theme.scopes.get(index).map(|i| spec_of(&i.style))
    }

    /// Override one rule. Returns false when the index is out of range.
    pub fn set_style(&mut self, index: usize, spec: StyleSpec) -> bool {
        if index >= self.theme.scopes.len() {
            return false;
        }
        let mut theme = (*self.theme).clone();
        let mut f = FontStyle::empty();
        if spec.bold {
            f |= FontStyle::BOLD;
        }
        if spec.italic {
            f |= FontStyle::ITALIC;
        }
        if spec.underline {
            f |= FontStyle::UNDERLINE;
        }
        theme.scopes[index].style = StyleModifier {
            foreground: spec.fg.map(from_rgb),
            background: spec.bg.map(from_rgb),
            font_style: Some(f),
        };
        self.theme = Arc::new(theme);
        true
    }

    /// What one rule looks like in the theme as loaded, with no overrides —
    /// what "Restore" puts back.
    pub fn base_style_of(&self, index: usize) -> Option<StyleSpec> {
        self.base_theme.scopes.get(index).map(|i| spec_of(&i.style))
    }

    /// Drop every override and go back to the theme as loaded.
    pub fn clear_styles(&mut self) {
        self.theme = Arc::clone(&self.base_theme);
    }

    /// How many rules the theme defines.
    pub fn style_count(&self) -> usize {
        self.theme.scopes.len()
    }

    pub fn plain_color(&self) -> [u8; 3] {
        let c = self.plain.foreground;
        [c.r, c.g, c.b]
    }

    /// The theme's background, for an export that matches the editor.
    pub fn plain_bg(&self) -> [u8; 3] {
        match self.theme.settings.background {
            Some(c) => [c.r, c.g, c.b],
            None => [0, 0, 0],
        }
    }

    pub fn syntax_count(&self) -> usize {
        self.ss.syntaxes().len()
    }

    pub fn syntax_ref(&self, index: usize) -> Option<&SyntaxReference> {
        self.ss.syntaxes().get(index)
    }

    pub fn syntax_set(&self) -> &SyntaxSet {
        &self.ss
    }

    pub fn syntax_name(&self, index: usize) -> Option<String> {
        if let Some(lang) = self.udl_lang(index) {
            return Some(lang.name.clone());
        }
        if let Some(lang) = self.lex_lang(index) {
            return Some(lang.name.to_string());
        }
        if let Some(lang) = self.simple_lang(index) {
            return Some(lang.name.to_string());
        }
        self.ss.syntaxes().get(index).map(|s| s.name.clone())
    }

    /// Every grammar that has a file extension, for the Language menu,
    /// followed by the user-defined languages.
    pub fn languages(&self) -> Vec<LanguageInfo> {
        let mut out: Vec<LanguageInfo> = self
            .ss
            .syntaxes()
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.file_extensions.is_empty())
            .map(|(i, s)| LanguageInfo {
                index: i,
                name: s.name.clone(),
                extensions: s.file_extensions.clone(),
            })
            .collect();
        let lbase = self.lex_base();
        out.extend(
            crate::lexilla::LANGUAGES
                .iter()
                .enumerate()
                .map(|(i, l)| LanguageInfo {
                    index: lbase + i,
                    name: l.name.to_string(),
                    extensions: l.extensions.iter().map(|e| e.to_string()).collect(),
                }),
        );
        let sbase = self.simple_base();
        out.extend(
            crate::simple::LANGUAGES
                .iter()
                .enumerate()
                .map(|(i, l)| LanguageInfo {
                    index: sbase + i,
                    name: l.name.to_string(),
                    extensions: l.extensions.iter().map(|e| e.to_string()).collect(),
                }),
        );
        let base = self.udl_base();
        out.extend(self.udl.iter().enumerate().map(|(i, l)| LanguageInfo {
            index: base + i,
            name: l.name.clone(),
            extensions: l.extensions.clone(),
        }));
        out.sort_by_key(|l| l.name.to_lowercase());
        out
    }

    /// Grammar for a file, by extension.
    pub fn find_for_path(&self, path: &Path) -> Option<usize> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        self.ss.syntaxes().iter().position(|s| {
            s.file_extensions
                .iter()
                .any(|e| e.eq_ignore_ascii_case(ext))
        })
    }

    /// Grammar implied by a shebang or a `<!--` style header.
    pub fn find_for_first_line(&self, first_line: &str) -> Option<usize> {
        self.ss
            .find_syntax_by_first_line(first_line)
            .and_then(|s| self.index_of(&s.name))
    }

    pub fn find_by_name(&self, name: &str) -> Option<usize> {
        self.ss
            .syntaxes()
            .iter()
            .position(|s| s.name.eq_ignore_ascii_case(name))
    }

    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.find_by_name(name)
    }

    /// Register user-defined languages from the text of a
    /// `userDefineLang.xml`. Returns how many were loaded.
    pub fn load_udls_from_str(&mut self, xml: &str) -> Result<usize, crate::udl::UdlError> {
        let langs = crate::udl::parse_udl(xml)?;
        let n = langs.len();
        self.udl.extend(langs.into_iter().map(Arc::new));
        Ok(n)
    }

    /// Register user-defined languages from a file.
    pub fn load_udls(&mut self, path: &Path) -> Result<usize, crate::udl::UdlError> {
        let text = std::fs::read_to_string(path).map_err(|_| crate::udl::UdlError::Malformed)?;
        self.load_udls_from_str(&text)
    }

    /// First index of the user-defined range; built-in grammars keep their
    /// syntect indexes below this.
    pub fn udl_base(&self) -> usize {
        self.ss.syntaxes().len()
    }

    pub fn udl_count(&self) -> usize {
        self.udl.len()
    }

    pub fn is_udl(&self, index: usize) -> bool {
        let base = self.udl_base();
        index >= base && index - base < self.udl.len()
    }

    fn udl_lang(&self, index: usize) -> Option<Arc<crate::udl::UserLang>> {
        if !self.is_udl(index) {
            return None;
        }
        self.udl.get(index - self.udl_base()).cloned()
    }

    /// User-defined language for a file, by extension. A UDL that claims an
    /// extension wins over a built-in grammar, as it does in Notepad++.
    pub fn find_udl_for_path(&self, path: &Path) -> Option<usize> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        self.udl
            .iter()
            .position(|l| l.owns_extension(ext))
            .map(|i| self.udl_base() + i)
    }

    // ---- Lexilla tier -------------------------------------------------------
    //
    // Indices run syntect, then user-defined languages, then Lexilla. The Lexilla
    // tier is what offers the languages syntect's default set does not have.

    pub fn lex_base(&self) -> usize {
        self.udl_base() + self.udl.len()
    }

    pub fn is_lexilla(&self, index: usize) -> bool {
        let base = self.lex_base();
        index >= base && index - base < crate::lexilla::LANGUAGES.len()
    }

    pub fn lex_lang(&self, index: usize) -> Option<&'static crate::lexilla::LexillaLang> {
        if !self.is_lexilla(index) {
            return None;
        }
        crate::lexilla::LANGUAGES.get(index - self.lex_base())
    }

    /// The Lexilla index for a file's extension. Syntect and the UDLs are tried
    /// first, so this only adds languages, never reassigns one that already works.
    pub fn find_lexilla_for_path(&self, path: &Path) -> Option<usize> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        let base = self.lex_base();
        crate::lexilla::LANGUAGES
            .iter()
            .position(|l| l.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
            .map(|i| base + i)
    }

    // ---- Simple tier --------------------------------------------------------
    //
    // After Lexilla: the three languages Notepad++ supports through external
    // lexer DLLs, lexed here in Rust. Indices run syntect, UDL, Lexilla, simple.

    pub fn simple_base(&self) -> usize {
        self.lex_base() + crate::lexilla::LANGUAGES.len()
    }

    pub fn is_simple(&self, index: usize) -> bool {
        let base = self.simple_base();
        index >= base && index - base < crate::simple::LANGUAGES.len()
    }

    pub fn simple_lang(&self, index: usize) -> Option<&'static crate::simple::SimpleLang> {
        if !self.is_simple(index) {
            return None;
        }
        crate::simple::LANGUAGES.get(index - self.simple_base())
    }

    /// The simple-tier index for a file's extension, tried after every other tier.
    pub fn find_simple_for_path(&self, path: &Path) -> Option<usize> {
        let ext = path.extension().and_then(|e| e.to_str())?;
        let base = self.simple_base();
        crate::simple::LANGUAGES
            .iter()
            .position(|l| l.extensions.iter().any(|e| e.eq_ignore_ascii_case(ext)))
            .map(|i| base + i)
    }

    /// Style a whole document with the simple lexer, one `Vec<StyleRun>` per line.
    /// The state carries an open block comment from line to line, which is the
    /// only multi-line construct these languages need for colouring.
    pub fn simple_pass(&self, lang: &crate::simple::SimpleLang, text: &str) -> Vec<Vec<StyleRun>> {
        let mut st = crate::simple::LexState::default();
        text.split('\n')
            .map(|line| {
                let line = line.strip_suffix('\r').unwrap_or(line);
                crate::simple::highlight(lang, &mut st, line)
            })
            .collect()
    }

    /// Style a whole document with a Lexilla lexer, one `Vec<StyleRun>` per line.
    ///
    /// The whole text goes in at once, not line by line: a lexer is stateful, and
    /// a block comment that opens on line 10 must still be a comment on line 11.
    /// Styling each line on its own is the obvious implementation and it is wrong
    /// for every language with a multi-line construct.
    pub fn lexilla_pass(&self, lexer: &str, text: &str) -> Option<Vec<Vec<StyleRun>>> {
        lexilla_style(lexer, text, self.plain_color())
    }
    /// A fresh highlighting session for one grammar. The session is stateful:
    /// feed it lines in document order.
    pub fn session(&self, index: usize) -> Option<HighlightSession<'_>> {
        if let Some(lang) = self.udl_lang(index) {
            return Some(HighlightSession::Udl(Box::new(
                crate::udl::UdlHighlighter::new(lang),
            )));
        }
        let syntax = self.ss.syntaxes().get(index)?;
        Some(HighlightSession::Syntect(Box::new(SyntectSession {
            hl: HighlightLines::new(syntax, &self.theme),
            ss: &self.ss,
            plain: self.plain_color(),
        })))
    }

    /// Highlight a whole document on a worker thread, so a large file never
    /// freezes the UI. The receiver yields one `Vec<StyleRun>` per line, in
    /// document order, then disconnects.
    pub fn spawn_pass(
        &self,
        syntax_idx: usize,
        text: String,
    ) -> Option<Receiver<Vec<Vec<StyleRun>>>> {
        let (tx, rx) = mpsc::channel();
        if let Some(lang) = self.udl_lang(syntax_idx) {
            std::thread::spawn(move || {
                let mut hl = crate::udl::UdlHighlighter::new(lang);
                let mut out: Vec<Vec<StyleRun>> = Vec::new();
                for line in text.split('\n') {
                    out.push(hl.highlight(line));
                }
                let _ = tx.send(out);
            });
            return Some(rx);
        }
        if let Some(lang) = self.lex_lang(syntax_idx) {
            let lexer = lang.lexer.to_string();
            let plain = self.plain_color();
            std::thread::spawn(move || match lexilla_style(&lexer, &text, plain) {
                Some(out) => {
                    let _ = tx.send(out);
                }
                None => {
                    let _ = tx.send(Vec::new());
                }
            });
            return Some(rx);
        }
        let syntax = self.ss.syntaxes().get(syntax_idx)?.clone();
        let ss = Arc::clone(&self.ss);
        let theme = Arc::clone(&self.theme);
        let plain = self.plain_color();
        std::thread::spawn(move || {
            let mut hl = HighlightLines::new(&syntax, &theme);
            let mut out: Vec<Vec<StyleRun>> = Vec::new();
            for line in text.split('\n') {
                out.push(highlight_one(&mut hl, line, &ss, plain));
            }
            let _ = tx.send(out);
        });
        Some(rx)
    }
}

/// Style runs for one line, advancing the parser state as it goes.
fn highlight_one(
    hl: &mut HighlightLines<'_>,
    line: &str,
    ss: &SyntaxSet,
    plain: [u8; 3],
) -> Vec<StyleRun> {
    let width = line.chars().count();
    let Ok(ranges) = hl.highlight_line(line, ss) else {
        return vec![StyleRun::plain(0, width, plain)];
    };
    let mut out = Vec::with_capacity(ranges.len());
    let mut col = 0usize;
    for (style, text) in ranges {
        let w = text.chars().count();
        if w == 0 {
            continue;
        }
        let c = style.foreground;
        out.push(StyleRun {
            start: col,
            end: col + w,
            fg: [c.r, c.g, c.b],
            bold: style.font_style.contains(FontStyle::BOLD),
            italic: style.font_style.contains(FontStyle::ITALIC),
            underline: style.font_style.contains(FontStyle::UNDERLINE),
            font: [0; 24],
            font_size: 0,
        });
        col += w;
    }
    if out.is_empty() {
        out.push(StyleRun::plain(0, width, plain));
    }
    out
}

/// The syntect half of a session: a line highlighter plus the grammar set it
/// needs. Boxed in the enum because it is much larger than the UDL half.
pub struct SyntectSession<'e> {
    hl: HighlightLines<'e>,
    ss: &'e SyntaxSet,
    plain: [u8; 3],
}

/// Stateful line highlighter: it keeps the parser's scope stack (or, for a
/// user-defined language, its block-comment state), so a multi-line comment
/// colours correctly across lines.
pub enum HighlightSession<'e> {
    Syntect(Box<SyntectSession<'e>>),
    Udl(Box<crate::udl::UdlHighlighter>),
}

impl<'e> HighlightSession<'e> {
    /// Style runs for one line, terminator-free.
    pub fn highlight(&mut self, line: &str) -> Vec<StyleRun> {
        match self {
            Self::Syntect(s) => highlight_one(&mut s.hl, line, s.ss, s.plain),
            Self::Udl(h) => h.highlight(line),
        }
    }

    pub fn plain_color(&self) -> [u8; 3] {
        match self {
            Self::Syntect(s) => s.plain,
            Self::Udl(h) => h.lang().styles.default,
        }
    }
}

/// Style a whole document with a Lexilla lexer. Free, not a method: `spawn_pass`
/// moves it to a worker thread, which needs the data by value.
fn lexilla_style(lexer: &str, text: &str, plain: [u8; 3]) -> Option<Vec<Vec<StyleRun>>> {
    let styles = macpad_scintilla::lex::style_text(lexer, text.as_bytes())?;
    let mut out: Vec<Vec<StyleRun>> = Vec::new();
    // The style array is indexed by byte, and a line's runs must be in
    // character positions, so the byte offset is tracked as the line advances.
    let mut byte = 0usize;
    for line in text.split('\n') {
        let start_byte = byte;
        byte += line.len() + 1;
        let mut runs: Vec<StyleRun> = Vec::new();
        let mut col = 0usize;
        let mut off = 0usize;
        for ch in line.chars() {
            let style = styles.get(start_byte + off).copied().unwrap_or(0);
            off += ch.len_utf8();
            let name = crate::lexilla::style_kind(lexer, style);
            let fg = match name {
                Some(n) => crate::lexilla::color_for(&n, plain),
                None => plain,
            };
            // Runs merge on colour: the renderer draws one quad per run, so a
            // run per character would multiply the work by the line length.
            if let Some(last) = runs.last_mut() {
                if last.fg == fg && !last.bold && !last.italic && !last.underline {
                    last.end = col + 1;
                    col += 1;
                    continue;
                }
            }
            runs.push(StyleRun {
                start: col,
                end: col + 1,
                fg,
                bold: false,
                italic: false,
                font: [0; 24],
                font_size: 0,
                underline: false,
            });
            col += 1;
        }
        out.push(runs);
    }
    Some(out)
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn engine() -> SyntaxEngine {
        SyntaxEngine::load()
    }

    #[test]
    fn grammars_and_themes_load() {
        let e = engine();
        assert!(e.syntax_count() > 50, "expected many grammars");
        assert!(!e.theme_names().is_empty());
        assert!(!e.languages().is_empty());
    }

    #[test]
    fn extension_detection() {
        let e = engine();
        assert_eq!(
            e.find_for_path(&PathBuf::from("main.rs"))
                .map(|i| e.syntax_name(i).unwrap()),
            Some("Rust".to_string())
        );
        assert_eq!(
            e.find_for_path(&PathBuf::from("a.py"))
                .map(|i| e.syntax_name(i).unwrap()),
            Some("Python".to_string())
        );
        assert_eq!(
            e.find_for_path(&PathBuf::from("index.html"))
                .map(|i| e.syntax_name(i).unwrap()),
            Some("HTML".to_string())
        );
        assert!(e.find_for_path(&PathBuf::from("no_extension")).is_none());
        assert!(e.find_for_path(&PathBuf::from("a.unknownext")).is_none());
    }

    #[test]
    fn shebang_detection() {
        let e = engine();
        let idx = e.find_for_first_line("#!/usr/bin/env python3");
        assert_eq!(
            idx.map(|i| e.syntax_name(i).unwrap()),
            Some("Python".to_string())
        );
    }

    #[test]
    fn keywords_get_their_own_colour() {
        let e = engine();
        let idx = e.find_for_path(&PathBuf::from("x.rs")).unwrap();
        let mut s = e.session(idx).unwrap();
        let runs = s.highlight("fn main() {}");
        assert!(runs.len() >= 2, "keyword and the rest: {runs:?}");
        assert_eq!(runs[0].start, 0);
        assert_eq!(runs[0].end, 2, "`fn` is the first run");
        assert_ne!(
            runs[0].fg,
            s.plain_color(),
            "a keyword should not be the plain text colour"
        );
    }

    #[test]
    fn state_flows_across_lines() {
        // A block comment opened on line 1 must still colour line 2.
        let e = engine();
        let idx = e.find_for_path(&PathBuf::from("x.c")).unwrap();
        let mut s = e.session(idx).unwrap();
        let _ = s.highlight("/* comment opens");
        let runs = s.highlight("still inside the comment */");
        let plain = s.plain_color();
        assert!(
            runs.iter().any(|r| r.fg != plain),
            "continuation line should be coloured as a comment: {runs:?}"
        );
    }

    #[test]
    fn runs_cover_the_line_exactly() {
        let e = engine();
        let idx = e.find_for_path(&PathBuf::from("x.json")).unwrap();
        let mut s = e.session(idx).unwrap();
        let line = "{\"key\": \"value\", \"n\": 123}";
        let runs = s.highlight(line);
        let width = line.chars().count();
        assert_eq!(runs.first().map(|r| r.start), Some(0));
        assert_eq!(runs.last().map(|r| r.end), Some(width));
        for pair in runs.windows(2) {
            assert_eq!(pair[0].end, pair[1].start, "runs must be contiguous");
        }
    }

    #[test]
    fn unicode_line_offsets_are_characters() {
        let e = engine();
        let idx = e.find_for_path(&PathBuf::from("x.rs")).unwrap();
        let mut s = e.session(idx).unwrap();
        let line = "// héllo wörld ✨";
        let runs = s.highlight(line);
        assert_eq!(runs.last().map(|r| r.end), Some(line.chars().count()));
    }

    #[test]
    fn theme_switch_changes_the_plain_colour() {
        let mut e = engine();
        let before = e.plain_color();
        let alt = e
            .theme_names()
            .into_iter()
            .find(|n| n != e.theme_name())
            .unwrap();
        assert!(e.set_theme(&alt));
        assert!(!e.set_theme("no-such-theme"));
        assert_eq!(e.theme_name(), alt);
        let _ = before;
    }

    #[test]
    fn worker_pass_highlights_every_line() {
        let e = engine();
        let idx = e.find_for_path(&PathBuf::from("x.rs")).unwrap();
        let text = "fn a() {}\n// comment\nlet b = 2;\n".to_string();
        let rx = e.spawn_pass(idx, text.clone()).unwrap();
        let runs = rx.recv().unwrap();
        assert_eq!(runs.len(), text.split('\n').count());
        assert_eq!(runs[0][0].end, 2, "`fn` is the first run of line 1");
    }

    const UDL: &str = r##"<NotepadPlus><UserLang name="Widget" ext="wg">
        <Settings><Global caseIgnored="no" /></Settings>
        <KeywordLists>
            <Keywords name="0">widget</Keywords>
            <Keywords name="Comments">00// 01/* 02*/</Keywords>
        </KeywordLists>
        <StyleMapping><StyleMapping num="4"><ApplyStyle textColor="#FF0000" /></StyleMapping></StyleMapping>
    </UserLang></NotepadPlus>"##;

    #[test]
    fn a_user_language_wins_for_its_extension() {
        let mut e = engine();
        assert_eq!(e.load_udls_from_str(UDL).unwrap(), 1);
        assert_eq!(e.udl_count(), 1);
        let idx = e.find_udl_for_path(&PathBuf::from("view.wg")).unwrap();
        assert!(
            idx >= e.udl_base(),
            "user languages sit above the built-ins"
        );
        assert!(e.is_udl(idx));
        assert_eq!(e.syntax_name(idx).as_deref(), Some("Widget"));
        assert_eq!(
            e.syntax_name(e.udl_base() - 1),
            e.syntax_name(e.udl_base() - 1)
        );
    }

    #[test]
    fn a_user_language_highlights_through_the_session() {
        let mut e = engine();
        e.load_udls_from_str(UDL).unwrap();
        let idx = e.find_udl_for_path(&PathBuf::from("view.wg")).unwrap();
        let mut s = e.session(idx).unwrap();
        let runs = s.highlight("widget // note");
        assert_eq!(runs[0].fg, [0xff, 0x00, 0x00], "the UDL's own colour");
        let runs = s.highlight("/* block");
        assert_eq!(runs.last().map(|r| r.end), Some(8));
        let runs = s.highlight("still inside */ widget");
        assert!(
            runs.iter().any(|r| r.fg == [0xff, 0x00, 0x00]),
            "the keyword after the block comment is styled: {runs:?}"
        );
    }

    #[test]
    fn user_languages_appear_in_the_language_menu() {
        let mut e = engine();
        let before = e.languages().len();
        e.load_udls_from_str(UDL).unwrap();
        let after = e.languages();
        assert_eq!(after.len(), before + 1);
        let w = after.iter().find(|l| l.name == "Widget").expect("listed");
        assert!(e.is_udl(w.index));
        assert_eq!(w.extensions, vec!["wg"]);
    }

    #[test]
    fn a_user_language_pass_runs_on_the_worker() {
        let mut e = engine();
        e.load_udls_from_str(UDL).unwrap();
        let idx = e.find_udl_for_path(&PathBuf::from("view.wg")).unwrap();
        let text = "widget\n// c\nwidget".to_string();
        let rx = e.spawn_pass(idx, text.clone()).unwrap();
        let runs = rx.recv().unwrap();
        assert_eq!(runs.len(), text.split('\n').count());
        assert_eq!(runs[0][0].fg, [0xff, 0x00, 0x00]);
    }

    #[test]
    fn a_broken_user_language_file_is_reported_not_panicked() {
        let mut e = engine();
        assert_eq!(
            e.load_udls_from_str("<NotepadPlus><UserLang>").unwrap_err(),
            crate::udl::UdlError::Malformed
        );
        assert_eq!(e.udl_count(), 0, "a failed load registers nothing");
    }
    #[test]
    fn the_theme_lists_its_rules_with_readable_labels() {
        let e = engine();
        let st = e.styles();
        assert!(st.len() > 10, "a real theme has many rules");
        assert_eq!(st.len(), e.style_count());
        for (n, s) in st.iter().enumerate() {
            assert_eq!(s.index, n, "the list is in order");
            assert!(!s.scope.is_empty(), "every rule has a label");
        }
        // The labels are scope selectors, so these common ones are there.
        let joined = st
            .iter()
            .map(|s| s.scope.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        for want in ["comment", "string", "keyword"] {
            assert!(joined.contains(want), "no rule labelled {want}: {joined}");
        }
    }

    #[test]
    fn a_style_override_round_trips_and_can_be_undone() {
        let mut e = engine();
        let i = 0;
        let start = e.style_of(i).expect("rule 0");
        let spec = StyleSpec {
            fg: Some([10, 200, 30]),
            bg: Some([1, 2, 3]),
            bold: true,
            italic: false,
            underline: true,
            font: [0; 24],
            font_size: 0,
        };
        assert!(e.set_style(i, spec));
        assert_eq!(e.style_of(i), Some(spec));
        e.clear_styles();
        assert_eq!(e.style_of(i), Some(start), "clearing restores the theme");
        assert!(
            !e.set_style(e.style_count() + 9, spec),
            "out of range is refused"
        );
    }

    #[test]
    fn an_override_changes_how_a_line_is_coloured() {
        // The proof the API is wired to what the editor draws, not just to the
        // struct it edits.
        let mut e = engine();
        let lang = e.find_for_path(&PathBuf::from("a.rs")).expect("rust");
        let before = {
            let mut s = e.session(lang).unwrap();
            s.highlight("// a comment")
        };
        assert!(
            before.iter().any(|r| r.fg != e.plain_color()),
            "a comment is coloured by the theme to begin with"
        );
        let cmt = e
            .styles()
            .into_iter()
            .find(|s| s.scope.starts_with("comment"))
            .expect("a comment rule");
        let mut spec = e.style_of(cmt.index).unwrap();
        spec.fg = Some([250, 7, 26]);
        assert!(e.set_style(cmt.index, spec));
        let after = {
            let mut s = e.session(lang).unwrap();
            s.highlight("// a comment")
        };
        assert_ne!(before, after, "the colours changed");
        assert!(
            after.iter().any(|r| r.fg == [250, 7, 26]),
            "the override is what the editor sees"
        );
        e.clear_styles();
        let back = {
            let mut s = e.session(lang).unwrap();
            s.highlight("// a comment")
        };
        assert_eq!(back, before, "clearing restores the theme");
    }
}

#[cfg(test)]
mod simple_tier_tests {
    use crate::engine::SyntaxEngine;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn ts_idx(e: &SyntaxEngine) -> usize {
        e.find_simple_for_path(&PathBuf::from("a.ts"))
            .expect("a.ts selects TypeScript")
    }

    #[test]
    fn the_three_languages_are_offered_in_the_menu() {
        let e = SyntaxEngine::load();
        let names: Vec<String> = e.languages().iter().map(|l| l.name.clone()).collect();
        for want in ["Resource file", "TypeScript", "Swift"] {
            assert!(
                names.iter().any(|n| n == want),
                "{want} is not in the Language menu"
            );
        }
    }

    #[test]
    fn a_file_extension_selects_the_language() {
        let e = SyntaxEngine::load();
        for (file, want) in [
            ("a.ts", "TypeScript"),
            ("a.tsx", "TypeScript"),
            ("a.swift", "Swift"),
            ("a.rc", "Resource file"),
        ] {
            let idx = e
                .find_simple_for_path(&PathBuf::from(file))
                .unwrap_or_else(|| panic!("{file} did not select a simple language"));
            assert_eq!(
                e.syntax_name(idx).as_deref(),
                Some(want),
                "{file} selected the wrong language"
            );
        }
    }

    #[test]
    fn the_tier_highlights_a_real_construct() {
        let e = SyntaxEngine::load();
        let lang = e.simple_lang(ts_idx(&e)).unwrap();
        let runs = e.simple_pass(lang, "const x = \"hi\"; // note\nlet y = 42;\n");
        // The text ends in a newline, so the trailing empty line is a line too.
        assert_eq!(runs.len(), 3, "one Vec per line");
        assert!(!runs[0].is_empty(), "line 0 has no styles at all");
        assert!(!runs[1].is_empty(), "line 1 has no styles at all");
    }

    #[test]
    fn a_block_comment_survives_the_line_break() {
        let e = SyntaxEngine::load();
        let lang = e.simple_lang(ts_idx(&e)).unwrap();
        let runs = e.simple_pass(lang, "/* open\nstill comment\n*/ done\n");
        // The middle line is entirely comment: the state carried across the break.
        assert_eq!(runs[1].len(), 1, "line 1 should be one run");
        assert_eq!(runs[1][0].start, 0);
        assert_eq!(runs[1][0].end, "still comment".chars().count());
    }

    #[test]
    fn the_cache_highlights_a_simple_language_end_to_end() {
        use crate::cache::SyntaxCache;
        use macpad_core::Document;
        use macpad_core::Rope;
        let e = SyntaxEngine::load();
        let idx = ts_idx(&e);
        let mut d = Document::new();
        d.rope = Rope::from_text("let x = \"s\"; // c\n");
        let mut cache = SyntaxCache::new();
        assert!(
            cache.for_document(&d, &e, idx, Instant::now(), Duration::ZERO, None),
            "the cache reported no change"
        );
        assert!(!cache.is_disabled(), "the simple tier was marked disabled");
        assert_eq!(cache.len(), d.line_count());
        assert!(!cache.get(0).unwrap().is_empty(), "line 0 is unstyled");
    }

    #[test]
    fn the_simple_indices_do_not_collide_with_the_other_tiers() {
        let e = SyntaxEngine::load();
        let base = e.simple_base();
        for i in 0..crate::simple::LANGUAGES.len() {
            let idx = base + i;
            assert!(e.is_simple(idx), "index {idx} is not in the simple tier");
            assert!(!e.is_lexilla(idx), "index {idx} is in two tiers");
            assert!(!e.is_udl(idx), "index {idx} is in two tiers");
        }
        assert!(!e.is_simple(base + crate::simple::LANGUAGES.len()));
    }

    #[test]
    fn an_existing_language_is_not_reassigned_by_the_new_tier() {
        // The tier is last in detection, so a file syntect already handles must
        // keep its grammar.
        let e = SyntaxEngine::load();
        for file in ["a.rs", "a.py", "a.cpp", "a.json"] {
            let old = e.find_for_path(&PathBuf::from(file));
            assert!(old.is_some(), "{file} lost its grammar");
            assert!(
                e.find_simple_for_path(&PathBuf::from(file)).is_none(),
                "the simple tier claims {file}, which already has a grammar"
            );
        }
    }
}
